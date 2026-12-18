//! The wallet store: the tables of data-model.md (Wallet store), with an atomic `transaction`, in memory and in an
//! encrypted SQLite file (contracts/interfaces.md, WalletStore). No table holds the recovery phrase (FR-002).

use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;

use alloy::primitives::{B256, Bytes};
use anoma_arm::Fr;
use anoma_arm::resource::Resource;
use anoma_bindings::deployments::{Deployment, HomeDeployment};
use anoma_intent::Terms;
use anoma_intent_pool::{Receipt, SubmissionType};

use crate::chain::{ChainCursor, Checkpoint};
use crate::derivation::DerivationSecret;
use crate::identity::{ExternalIdentity, Identifier, InternalIdentity, KeyEvent};
use crate::{SolverRef, TokenKind};

mod sqlcipher;

pub use sqlcipher::{
    SCHEMA_VERSION, STORE_HEADER_VERSION, SqlCipherStore, SqlCipherStoreError, SqlTx, StoreHeader,
    StoreHeaderError,
};

/// Keeps the data of the wallet on the device.
pub trait WalletStore {
    type Error: std::error::Error + Send + Sync + 'static;
    type Tx<'a>: StoreTx<Error = Self::Error>
    where
        Self: 'a;

    /// Runs `change` on the store, and keeps all of its writes or none: none if it returns an error.
    fn transaction<T, E: From<Self::Error>>(
        &mut self,
        change: impl FnOnce(&mut Self::Tx<'_>) -> Result<T, E>,
    ) -> Result<T, E>;
}

/// The reads and writes of the tables of the wallet store, in a transaction. Each `put` inserts a record or replaces
/// the record with the same key.
pub trait StoreTx {
    type Error: std::error::Error + Send + Sync + 'static;

    fn settings(&self) -> Result<Option<Settings>, Self::Error>;
    fn set_settings(&mut self, settings: &Settings) -> Result<(), Self::Error>;

    /// The identities, by index.
    fn identities(&self) -> Result<Vec<IdentityRecord>, Self::Error>;
    /// Keyed by the identity index.
    fn put_identity(&mut self, identity: &IdentityRecord) -> Result<(), Self::Error>;

    /// The key events of an identity, by sequence number.
    fn key_events(&self, identity: u32) -> Result<Vec<KeyEventRecord>, Self::Error>;
    /// Keyed by the identity and the sequence number.
    fn put_key_event(&mut self, key_event: &KeyEventRecord) -> Result<(), Self::Error>;

    /// The unpublished external identities of a key event, by index.
    fn unpublished_identities(
        &self,
        identity: u32,
        sequence_number: u64,
    ) -> Result<Vec<UnpublishedIdentityRecord>, Self::Error>;
    /// Keyed by the identity, the sequence number and the index.
    fn put_unpublished_identity(
        &mut self,
        unpublished: &UnpublishedIdentityRecord,
    ) -> Result<(), Self::Error>;

    /// The resources, by commitment.
    fn resources(&self) -> Result<Vec<ResourceRecord>, Self::Error>;
    /// Keyed by the commitment.
    fn put_resource(&mut self, resource: &ResourceRecord) -> Result<(), Self::Error>;
    /// Removes the resource with the commitment, after a reorg removed it from the chain. The removal of an unknown
    /// resource does nothing.
    fn remove_resource(&mut self, commitment: Fr) -> Result<(), Self::Error>;

    /// The intents, by ID.
    fn intents(&self) -> Result<Vec<IntentRecord>, Self::Error>;
    /// Keyed by the ID.
    fn put_intent(&mut self, intent: &IntentRecord) -> Result<(), Self::Error>;

    /// The transactions, by ID.
    fn transactions(&self) -> Result<Vec<TransactionRecord>, Self::Error>;
    /// Keyed by the ID.
    fn put_transaction(&mut self, transaction: &TransactionRecord) -> Result<(), Self::Error>;

    /// The fee policies, by kind.
    fn fee_policies(&self) -> Result<Vec<FeePolicy>, Self::Error>;
    /// Keyed by the kind.
    fn put_fee_policy(&mut self, policy: &FeePolicy) -> Result<(), Self::Error>;

    /// The cursor of the chain reader, after the events that the store holds.
    fn chain_cursor(&self) -> Result<Option<ChainCursor>, Self::Error>;
    fn set_chain_cursor(&mut self, cursor: &ChainCursor) -> Result<(), Self::Error>;
    /// The commitments of the settlement chain, in the order of the commitment tree.
    fn commitments(&self) -> Result<Vec<Fr>, Self::Error>;
    /// The nullifiers that the wallet saw on the settlement chain.
    fn nullifiers(&self) -> Result<BTreeSet<Fr>, Self::Error>;
    /// Appends the commitments and adds the nullifiers of a block.
    fn add_chain_events(
        &mut self,
        block: u64,
        commitments: &[Fr],
        nullifiers: &[Fr],
    ) -> Result<(), Self::Error>;
    /// Removes the commitments, the nullifiers and the checkpoints of the blocks from `block`, and the final block if it
    /// is at or after `block`, after a reorg.
    fn revert_chain_events(&mut self, block: u64) -> Result<(), Self::Error>;
    /// The checkpoints after the final block and before the cursor block, by block.
    fn checkpoints(&self) -> Result<Vec<Checkpoint>, Self::Error>;
    /// Adds the checkpoints. A checkpoint of a block that the store has replaces it.
    fn add_checkpoints(&mut self, checkpoints: &[Checkpoint]) -> Result<(), Self::Error>;
    fn final_block(&self) -> Result<Option<Checkpoint>, Self::Error>;
    /// Sets the final block and deletes the checkpoints at or before it.
    fn set_final_block(&mut self, final_block: &Checkpoint) -> Result<(), Self::Error>;

    /// The submissions, by blob hash.
    fn submissions(&self) -> Result<Vec<SubmissionRecord>, Self::Error>;
    /// Keyed by the blob hash.
    fn put_submission(&mut self, submission: &SubmissionRecord) -> Result<(), Self::Error>;

    /// The sequence number of the last solver announcement of the identity.
    fn announcement_sequence_number(&self, identity: u32) -> Result<Option<u64>, Self::Error>;
    fn set_announcement_sequence_number(
        &mut self,
        identity: u32,
        sequence_number: u64,
    ) -> Result<(), Self::Error>;
}

/// The chains of the wallet, set at its creation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub home: HomeDeployment,
    pub deployment: Deployment,
}

/// Whether an identity owns tokens or issues them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentityKind {
    Owner,
    Issuer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdentityRecord {
    /// The number of the identity in the wallet: for an owner identity, its number in the owner phrase. An issuer
    /// identity takes the next free number, and its keys are those of issuer identity 0 of its own phrase.
    pub index: u32,
    pub kind: IdentityKind,
    pub identifier: Identifier,
    pub inception: KeyEvent,
    /// The sequence number of the current key event.
    pub sequence_number: u64,
    /// Whether the account has code on the home chain.
    pub has_code: bool,
}

/// The state of a key event of a rotation (data-model, State transitions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyEventState {
    Signed,
    Submitted,
    OnChain,
    Superseded,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyEventRecord {
    pub identity: u32,
    /// The sequence number, the external identity and the next key digest.
    pub key_event: KeyEvent,
    pub internal_identity: InternalIdentity,
    pub derivation_secret: DerivationSecret,
    /// The signature of a rotation, so that the wallet can submit it again after a reorg; empty for the inception.
    pub signature: Bytes,
    pub state: KeyEventState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnpublishedIdentityRecord {
    pub identity: u32,
    pub sequence_number: u64,
    /// The index `j` below the derivation secret of the key event.
    pub index: u32,
    pub external_identity: ExternalIdentity,
    /// The intent that binds it.
    pub intent: Option<u64>,
}

/// The state of a resource of the wallet (data-model, State transitions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceState {
    Unspent,
    /// An open intent, a move or a transfer consumes it.
    Reserved,
    Spent,
    /// Another transaction put its nullifier on chain first.
    SpentByOther,
}

/// The external identity that owns a resource: the published one of a key event, or an unpublished one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResourceOwner {
    pub identity: u32,
    pub sequence_number: u64,
    /// The index of the unpublished external identity; `None` for the published one.
    pub unpublished: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceRecord {
    pub resource: Resource,
    pub commitment: Fr,
    pub nullifier: Fr,
    pub owner: ResourceOwner,
    pub state: ResourceState,
    /// The block where the wallet found it.
    pub block: u64,
}

/// The state of an intent (data-model, State transitions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntentState {
    Open,
    Settled,
    Void,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntentRecord {
    pub id: u64,
    pub terms: Terms,
    /// The unpublished external identity of the receiver, which the terms bind.
    pub receiver: ResourceOwner,
    /// The commitments of the offered resources.
    pub offered: Vec<Fr>,
    pub state: IntentState,
}

/// The kind of a transaction of the wallet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionKind {
    Transfer,
    Move,
    Mint,
}

/// The state of a transaction (data-model, State transitions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionState {
    Proved,
    InPool,
    Settled,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransactionRecord {
    pub id: u64,
    pub kind: TransactionKind,
    /// The commitments of the consumed resources.
    pub consumed: Vec<Fr>,
    /// The commitments of the created resources.
    pub created: Vec<Fr>,
    pub fee_kind: TokenKind,
    pub fee_quantity: u128,
    /// The block of the settlement chain at which the wallet sent it.
    pub sent_at_block: u64,
    /// The Unix time in seconds at which its last copy in a pool expires.
    pub expires_at: u64,
    pub state: TransactionState,
}

/// The fee of a move of one resource of a kind (FR-013).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeePolicy {
    pub kind: TokenKind,
    pub quantity: u128,
}

/// A submission that the wallet put in its pools (data-model, Submission record).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubmissionRecord {
    /// The SHA-256 hash of the blob: the key of the record.
    pub blob_hash: [u8; 32],
    /// The blob that the pools got, so that the wallet can send the same submission again.
    pub blob: Vec<u8>,
    pub submission_type: SubmissionType,
    pub is_open: bool,
    /// The chosen solvers. Empty only if the submission is open.
    pub solvers: Vec<SolverRef>,
    /// One for each pool that took the submission, with the id as `IntentPool::id_to_bytes` gives it.
    pub receipts: Vec<Receipt<Vec<u8>>>,
    pub state: SubmissionState,
    /// The Unix time in seconds at which the wallet sent it.
    pub created_at: u64,
    /// Set in the state `Settled`.
    pub settlement: Option<Settlement>,
    /// The record of the wallet that the submission carries.
    pub carries: Carried,
}

impl SubmissionRecord {
    /// The locator of each pool that the submission left at the Unix time `now`: the time is after the expiry of each
    /// of its receipts for that pool. Each locator comes once, in the order of the receipts.
    pub fn left_pools(&self, now: u64) -> Vec<&str> {
        let mut left: Vec<&str> = Vec::new();
        for receipt in &self.receipts {
            let pool = receipt.pool.as_str();
            let has_left = self
                .receipts
                .iter()
                .filter(|other| other.pool == pool)
                .all(|other| now > other.expires_at);
            if has_left && !left.contains(&pool) {
                left.push(pool);
            }
        }
        left
    }
}

/// The state of a submission (data-model, Submission record, State transitions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmissionState {
    Open,
    /// The commitments of its actions are on chain.
    Settled,
    /// A nullifier of its actions is on chain without its commitments.
    Void,
}

/// The block in which a submission settled, and the Unix time in seconds of the scan that saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settlement {
    pub block: u64,
    pub seen_at: u64,
}

/// The intent or the transaction that a submission carries, by its ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carried {
    Intent(u64),
    Transaction(u64),
}

/// A wallet store in memory, for unit tests. A transaction changes a copy of the tables, and keeps it only on success.
#[derive(Clone, Debug, Default)]
pub struct MemoryStore {
    tables: MemoryTables,
}

/// The tables of a `MemoryStore`.
#[derive(Clone, Debug, Default)]
pub struct MemoryTables {
    settings: Option<Settings>,
    identities: BTreeMap<u32, IdentityRecord>,
    key_events: BTreeMap<(u32, u64), KeyEventRecord>,
    unpublished_identities: BTreeMap<(u32, u64, u32), UnpublishedIdentityRecord>,
    resources: BTreeMap<Fr, ResourceRecord>,
    intents: BTreeMap<u64, IntentRecord>,
    transactions: BTreeMap<u64, TransactionRecord>,
    fee_policies: BTreeMap<TokenKind, FeePolicy>,
    chain_cursor: Option<ChainCursor>,
    /// Each commitment with its block, in order.
    commitments: Vec<(u64, Fr)>,
    nullifiers: BTreeMap<Fr, u64>,
    /// The hash of each checkpoint, by block.
    checkpoints: BTreeMap<u64, B256>,
    final_block: Option<Checkpoint>,
    submissions: BTreeMap<[u8; 32], SubmissionRecord>,
    announcement_sequence_numbers: BTreeMap<u32, u64>,
}

impl WalletStore for MemoryStore {
    type Error = Infallible;
    type Tx<'a> = MemoryTables;

    fn transaction<T, E: From<Infallible>>(
        &mut self,
        change: impl FnOnce(&mut MemoryTables) -> Result<T, E>,
    ) -> Result<T, E> {
        let mut tables = self.tables.clone();
        let result = change(&mut tables)?;
        self.tables = tables;
        Ok(result)
    }
}

impl StoreTx for MemoryTables {
    type Error = Infallible;

    fn settings(&self) -> Result<Option<Settings>, Infallible> {
        Ok(self.settings)
    }

    fn set_settings(&mut self, settings: &Settings) -> Result<(), Infallible> {
        self.settings = Some(*settings);
        Ok(())
    }

    fn identities(&self) -> Result<Vec<IdentityRecord>, Infallible> {
        Ok(self.identities.values().cloned().collect())
    }

    fn put_identity(&mut self, identity: &IdentityRecord) -> Result<(), Infallible> {
        self.identities.insert(identity.index, identity.clone());
        Ok(())
    }

    fn key_events(&self, identity: u32) -> Result<Vec<KeyEventRecord>, Infallible> {
        Ok(self
            .key_events
            .range((identity, 0)..=(identity, u64::MAX))
            .map(|(_, record)| record.clone())
            .collect())
    }

    fn put_key_event(&mut self, record: &KeyEventRecord) -> Result<(), Infallible> {
        self.key_events.insert(
            (record.identity, record.key_event.sequence_number),
            record.clone(),
        );
        Ok(())
    }

    fn unpublished_identities(
        &self,
        identity: u32,
        sequence_number: u64,
    ) -> Result<Vec<UnpublishedIdentityRecord>, Infallible> {
        Ok(self
            .unpublished_identities
            .range((identity, sequence_number, 0)..=(identity, sequence_number, u32::MAX))
            .map(|(_, record)| record.clone())
            .collect())
    }

    fn put_unpublished_identity(
        &mut self,
        record: &UnpublishedIdentityRecord,
    ) -> Result<(), Infallible> {
        self.unpublished_identities.insert(
            (record.identity, record.sequence_number, record.index),
            record.clone(),
        );
        Ok(())
    }

    fn resources(&self) -> Result<Vec<ResourceRecord>, Infallible> {
        Ok(self.resources.values().cloned().collect())
    }

    fn put_resource(&mut self, record: &ResourceRecord) -> Result<(), Infallible> {
        self.resources.insert(record.commitment, record.clone());
        Ok(())
    }

    fn remove_resource(&mut self, commitment: Fr) -> Result<(), Infallible> {
        self.resources.remove(&commitment);
        Ok(())
    }

    fn intents(&self) -> Result<Vec<IntentRecord>, Infallible> {
        Ok(self.intents.values().cloned().collect())
    }

    fn put_intent(&mut self, record: &IntentRecord) -> Result<(), Infallible> {
        self.intents.insert(record.id, record.clone());
        Ok(())
    }

    fn transactions(&self) -> Result<Vec<TransactionRecord>, Infallible> {
        Ok(self.transactions.values().cloned().collect())
    }

    fn put_transaction(&mut self, record: &TransactionRecord) -> Result<(), Infallible> {
        self.transactions.insert(record.id, record.clone());
        Ok(())
    }

    fn fee_policies(&self) -> Result<Vec<FeePolicy>, Infallible> {
        Ok(self.fee_policies.values().copied().collect())
    }

    fn put_fee_policy(&mut self, policy: &FeePolicy) -> Result<(), Infallible> {
        self.fee_policies.insert(policy.kind, *policy);
        Ok(())
    }

    fn chain_cursor(&self) -> Result<Option<ChainCursor>, Infallible> {
        Ok(self.chain_cursor)
    }

    fn set_chain_cursor(&mut self, cursor: &ChainCursor) -> Result<(), Infallible> {
        self.chain_cursor = Some(*cursor);
        Ok(())
    }

    fn commitments(&self) -> Result<Vec<Fr>, Infallible> {
        Ok(self
            .commitments
            .iter()
            .map(|&(_, commitment)| commitment)
            .collect())
    }

    fn nullifiers(&self) -> Result<BTreeSet<Fr>, Infallible> {
        Ok(self.nullifiers.keys().copied().collect())
    }

    fn add_chain_events(
        &mut self,
        block: u64,
        commitments: &[Fr],
        nullifiers: &[Fr],
    ) -> Result<(), Infallible> {
        self.commitments
            .extend(commitments.iter().map(|&commitment| (block, commitment)));
        self.nullifiers
            .extend(nullifiers.iter().map(|&nullifier| (nullifier, block)));
        Ok(())
    }

    fn revert_chain_events(&mut self, block: u64) -> Result<(), Infallible> {
        self.commitments.retain(|&(added, _)| added < block);
        self.nullifiers.retain(|_, added| *added < block);
        self.checkpoints.retain(|&checkpoint, _| checkpoint < block);
        self.final_block = self
            .final_block
            .filter(|final_block| final_block.block < block);
        Ok(())
    }

    fn checkpoints(&self) -> Result<Vec<Checkpoint>, Infallible> {
        Ok(self
            .checkpoints
            .iter()
            .map(|(&block, &hash)| Checkpoint { block, hash })
            .collect())
    }

    fn add_checkpoints(&mut self, checkpoints: &[Checkpoint]) -> Result<(), Infallible> {
        self.checkpoints.extend(
            checkpoints
                .iter()
                .map(|checkpoint| (checkpoint.block, checkpoint.hash)),
        );
        Ok(())
    }

    fn final_block(&self) -> Result<Option<Checkpoint>, Infallible> {
        Ok(self.final_block)
    }

    fn set_final_block(&mut self, final_block: &Checkpoint) -> Result<(), Infallible> {
        self.final_block = Some(*final_block);
        self.checkpoints
            .retain(|&checkpoint, _| checkpoint > final_block.block);
        Ok(())
    }

    fn submissions(&self) -> Result<Vec<SubmissionRecord>, Infallible> {
        Ok(self.submissions.values().cloned().collect())
    }

    fn put_submission(&mut self, submission: &SubmissionRecord) -> Result<(), Infallible> {
        self.submissions
            .insert(submission.blob_hash, submission.clone());
        Ok(())
    }

    fn announcement_sequence_number(&self, identity: u32) -> Result<Option<u64>, Infallible> {
        Ok(self.announcement_sequence_numbers.get(&identity).copied())
    }

    fn set_announcement_sequence_number(
        &mut self,
        identity: u32,
        sequence_number: u64,
    ) -> Result<(), Infallible> {
        self.announcement_sequence_numbers
            .insert(identity, sequence_number);
        Ok(())
    }
}

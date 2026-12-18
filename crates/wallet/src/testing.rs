//! The contract test suites of the wallet interfaces (contracts/interfaces.md, D15). Each suite takes the interface as a
//! generic parameter, so that each implementation passes the same tests: the memory implementations in the tests of
//! this crate, and the RPC implementations on anvil in `crates/integration-test`. A suite panics on a failed check.

use std::collections::BTreeSet;
use std::future::Future;

use alloy::primitives::{Address, B256, Bytes, U256};
use alloy::signers::SignerSync;
use alloy::signers::local::PrivateKeySigner;
use anoma_arm::Fr;
use anoma_arm::resource::Resource;
use anoma_bindings::deployments::{Deployment, HomeDeployment};
use anoma_discovery::GrumpkinSecretKeys;
use anoma_intent_pool::{
    ANNOUNCEMENT_VERSION, MinimumFee, Receipt, SolverAnnouncement, SubmissionType, WithdrawalToken,
};
use ark_ff::UniformRand;
use rand_core::OsRng;

use crate::chain::{
    ChainCursor, ChainReader, ChainUpdate, Checkpoint, ExecutedAction, MemoryChainReader,
    PayloadBlob, PayloadKind, ReadError,
};
use crate::derivation::RecoveryPhrase;
use crate::identity::{Identifier, IdentifierString, InternalIdentity, KeyEvent, SignedKeyEvent};
use crate::resolver::KeyStateReader;
use crate::store::{
    Carried, FeePolicy, IdentityKind, IdentityRecord, IntentRecord, IntentState, KeyEventRecord,
    KeyEventState, ResourceOwner, ResourceRecord, ResourceState, Settings, Settlement, StoreTx,
    SubmissionRecord, SubmissionState, TransactionKind, TransactionRecord, TransactionState,
    UnpublishedIdentityRecord, WalletStore,
};
use crate::submit::{KeyEventSubmitter, SubmitError};
use crate::{SolverRef, TokenKind};

/// The error of a suite: an error of the implementation under test.
pub type SuiteError = Box<dyn std::error::Error + Send + Sync>;

/// An identity of a new phrase, whose key events a test signs.
pub struct TestIdentity {
    phrase: RecoveryPhrase,
    home: HomeDeployment,
    pub identifier: Identifier,
}

impl TestIdentity {
    /// Identity 0 of a new phrase on the home chain of `home`.
    pub fn new(home: &HomeDeployment) -> Result<Self, SuiteError> {
        let phrase = RecoveryPhrase::generate();
        let mut identity = Self {
            phrase,
            home: *home,
            identifier: Identifier(Address::ZERO),
        };
        identity.identifier = identity.key_event(0)?.identifier(home);
        Ok(identity)
    }

    pub fn internal_identity(&self, sequence_number: u64) -> Result<InternalIdentity, SuiteError> {
        Ok(self.phrase.internal_identity(0, sequence_number)?)
    }

    /// Key event `sequence_number`, which commits to the owner key of the next one.
    pub fn key_event(&self, sequence_number: u64) -> Result<KeyEvent, SuiteError> {
        let next_key = self.internal_identity(sequence_number + 1)?;
        Ok(KeyEvent::new(
            sequence_number,
            &self.internal_identity(sequence_number)?.external_identity(),
            anoma_account::key_digest(next_key.owner_signing_key().verifying_key()),
        ))
    }

    /// The rotation to key event `sequence_number`, signed, with the inception if `with_inception`.
    pub fn rotation(
        &self,
        sequence_number: u64,
        with_inception: bool,
    ) -> Result<SignedKeyEvent, SuiteError> {
        Ok(SignedKeyEvent::sign(
            self.home.chain_id,
            self.identifier,
            with_inception.then(|| self.key_event(0)).transpose()?,
            self.key_event(sequence_number)?,
            &self.internal_identity(sequence_number)?,
        )?)
    }
}

/// A solver identity of a new phrase and its gas key, which sign the announcements of the solver.
pub struct TestSolver {
    pub identity: TestIdentity,
    pub gas_key: PrivateKeySigner,
    pub logic_refs: Vec<Fr>,
    pub minimum_fees: Vec<MinimumFee>,
}

impl TestSolver {
    /// Identity 0 of a new phrase on the home chain of `home`, with a new gas key, the logics and the minimum fees.
    pub fn new(
        home: &HomeDeployment,
        logic_refs: Vec<Fr>,
        minimum_fees: Vec<MinimumFee>,
    ) -> Result<Self, SuiteError> {
        Ok(Self {
            identity: TestIdentity::new(home)?,
            gas_key: PrivateKeySigner::random(),
            logic_refs,
            minimum_fees,
        })
    }

    /// The identifier string with the inception, which resolves before the account exists.
    pub fn identifier_string(&self) -> Result<IdentifierString, SuiteError> {
        Ok(IdentifierString {
            home_chain_id: self.identity.home.chain_id,
            identifier: self.identity.identifier,
            inception: Some(self.identity.key_event(0)?),
        })
    }

    /// The announcement of key event `key_event` for the deployment, with the sequence number and a creation time of
    /// 0, signed by the keys of that key event.
    pub fn announcement(
        &self,
        deployment: &Deployment,
        key_event: u64,
        sequence_number: u64,
    ) -> Result<SolverAnnouncement, SuiteError> {
        let mut announcement = SolverAnnouncement {
            version: ANNOUNCEMENT_VERSION,
            identifier: self.identifier_string()?.to_string(),
            key_event_sequence_number: key_event,
            payload_keys: self
                .identity
                .internal_identity(key_event)?
                .grumpkin_secret_keys()
                .public_keys(),
            settlement_chain: deployment.verifier.chain_id,
            verifier: Address::from(deployment.verifier.verifier),
            submitter: self.gas_key.address(),
            logic_refs: self.logic_refs.clone(),
            minimum_fees: self.minimum_fees.clone(),
            sequence_number,
            created_at: 0,
            owner_signature: Default::default(),
            submitter_signature: Default::default(),
        };
        self.sign(&mut announcement, key_event)?;
        Ok(announcement)
    }

    /// Signs the digest of the announcement with the owner key of key event `key_event` and with the gas key.
    pub fn sign(
        &self,
        announcement: &mut SolverAnnouncement,
        key_event: u64,
    ) -> Result<(), SuiteError> {
        let digest = announcement.digest();
        let owner = self.identity.internal_identity(key_event)?;
        announcement.owner_signature = anoma_account::sign_hash(owner.owner_signing_key(), digest)?
            .as_ref()
            .try_into()?;
        announcement.submitter_signature = self.gas_key.sign_hash_sync(&digest)?.as_bytes().into();
        Ok(())
    }
}

/// The `KeyStateReader` contract tests. `submitter` puts key events on the home chain that `reader` reads.
pub async fn key_state_reader<K: KeyStateReader, S: KeyEventSubmitter>(
    reader: &K,
    submitter: &S,
    home: &HomeDeployment,
) -> Result<(), SuiteError> {
    assert_eq!(
        reader.chain_id().await?,
        home.chain_id,
        "the chain ID of the home chain"
    );
    let identity = TestIdentity::new(home)?;
    assert_eq!(
        reader.key_events(identity.identifier).await?,
        [],
        "an address with no code gives no key event"
    );

    let first = identity.rotation(1, true)?;
    submitter.submit(&first).await?;
    let events = reader.key_events(identity.identifier).await?;
    assert_eq!(
        events.len(),
        2,
        "the created account gives its inception and the rotation"
    );
    assert_eq!(events[0].key_event, identity.key_event(0)?, "the inception");
    assert_eq!(
        events[0].signature,
        Bytes::new(),
        "the inception has no signature"
    );

    let second = identity.rotation(2, false)?;
    submitter.submit(&second).await?;
    let events = reader.key_events(identity.identifier).await?;
    assert_eq!(
        events
            .iter()
            .map(|event| &event.key_event)
            .collect::<Vec<_>>(),
        [&identity.key_event(0)?, &first.key_event, &second.key_event],
        "the rotated account gives each key event in order"
    );
    assert_eq!(events[1].signature, first.signature);
    assert_eq!(events[2].signature, second.signature);
    for event in &events {
        assert_eq!(
            (event.home_chain_id, event.identifier),
            (home.chain_id, identity.identifier)
        );
        assert_eq!(event.inception, None);
    }
    Ok(())
}

/// The `KeyEventSubmitter` contract tests. `reader` reads the home chain of `submitter`.
pub async fn key_event_submitter<K: KeyStateReader, S: KeyEventSubmitter<Error = SubmitError>>(
    reader: &K,
    submitter: &S,
    home: &HomeDeployment,
) -> Result<(), SuiteError> {
    let identity = TestIdentity::new(home)?;
    let first = identity.rotation(1, true)?;
    let submission = submitter.submit(&first).await?;
    assert!(
        submission.account_created,
        "a rotation of an account with no code creates the account"
    );
    assert_eq!(
        reader.key_events(identity.identifier).await?.len(),
        2,
        "and rotates it"
    );

    let again = submitter.submit(&first).await;
    assert!(
        matches!(
            again,
            Err(SubmitError::AlreadyApplied { sequence_number: 1 })
        ),
        "a second submission of the same key event: {again:?}"
    );

    let mut changed = identity.rotation(2, false)?;
    changed.key_event.next_key_digest = B256::repeat_byte(1);
    let result = submitter.submit(&changed).await;
    assert!(
        matches!(
            result,
            Err(SubmitError::InvalidRotationSignature { sequence_number: 2 })
        ),
        "a key event with a changed field: {result:?}"
    );

    let skipped = submitter.submit(&identity.rotation(3, false)?).await;
    assert!(
        matches!(
            skipped,
            Err(SubmitError::NextKeyMismatch { sequence_number: 3 })
        ),
        "a key event whose owner key is not the committed next key: {skipped:?}"
    );

    let other_chain = SignedKeyEvent {
        home_chain_id: home.chain_id + 1,
        ..identity.rotation(2, false)?
    };
    let result = submitter.submit(&other_chain).await;
    assert!(
        matches!(result, Err(SubmitError::WrongChain { .. })),
        "another home chain: {result:?}"
    );

    let other = TestIdentity::new(home)?;
    let result = submitter.submit(&other.rotation(1, false)?).await;
    assert!(
        matches!(result, Err(SubmitError::NoAccount)),
        "no code and no inception: {result:?}"
    );
    let mismatch = SignedKeyEvent {
        inception: Some(identity.key_event(0)?),
        ..other.rotation(1, false)?
    };
    let result = submitter.submit(&mismatch).await;
    assert!(
        matches!(result, Err(SubmitError::InceptionMismatch)),
        "the inception of another identifier: {result:?}"
    );

    let submission = submitter.submit(&identity.rotation(2, false)?).await?;
    assert!(!submission.account_created, "the account has code");
    assert_eq!(reader.key_events(identity.identifier).await?.len(), 3);
    Ok(())
}

/// A settlement chain on which a test adds blocks with events and makes reorgs, for the `ChainReader` tests.
pub trait SettlementChain {
    type Reader: ChainReader;

    fn reader(&self) -> &Self::Reader;

    fn deployment(&self) -> Deployment;

    /// Adds a block with at least one executed action and one payload blob.
    fn add_block(&mut self) -> impl Future<Output = Result<(), SuiteError>>;

    /// Replaces each block from `block` with a new block that has events, as a reorg does.
    fn replace_blocks_from(&mut self, block: u64) -> impl Future<Output = Result<(), SuiteError>>;
}

/// The `ChainReader` contract tests.
pub async fn chain_reader<C: SettlementChain>(chain: &mut C) -> Result<(), SuiteError> {
    let deployment = chain.deployment();
    assert_eq!(
        chain.reader().chain_id().await?,
        deployment.verifier.chain_id
    );
    let start = ChainCursor::start(deployment.deployment_block);
    chain.add_block().await?;
    chain.add_block().await?;
    let first = read(chain.reader(), start).await?;
    assert!(
        !first.actions.is_empty() && !first.payloads.is_empty(),
        "the events of the blocks"
    );
    chain.add_block().await?;
    let second = read(chain.reader(), first.cursor).await?;
    let whole = read(chain.reader(), start).await?;
    assert_eq!(
        [first.actions.as_slice(), &second.actions].concat(),
        whole.actions,
        "two reads with the cursor of the first give the actions of one read"
    );
    assert_eq!(
        [first.payloads.as_slice(), &second.payloads].concat(),
        whole.payloads
    );
    assert_eq!(whole.cursor, second.cursor);
    let event_blocks: BTreeSet<u64> = whole
        .actions
        .iter()
        .map(|action| action.block)
        .chain(whole.payloads.iter().map(|payload| payload.block))
        .collect();
    assert_eq!(
        whole
            .checkpoints
            .iter()
            .map(|checkpoint| checkpoint.block)
            .collect::<Vec<_>>(),
        event_blocks.into_iter().collect::<Vec<_>>(),
        "a checkpoint for each block of the events, in chain order"
    );
    for checkpoint in &whole.checkpoints {
        assert_eq!(
            chain.reader().block_hash(checkpoint.block).await?,
            Some(checkpoint.hash),
            "the hash of checkpoint {} is the hash of its block",
            checkpoint.block
        );
    }
    let nothing = read(chain.reader(), second.cursor).await?;
    assert_eq!(
        (nothing.actions.len(), nothing.payloads.len()),
        (0, 0),
        "no new block gives no event"
    );

    let newest = second.cursor.next_block - 1;
    let newest_hash = chain.reader().block_hash(newest).await?;
    let previous_hash = chain.reader().block_hash(newest - 1).await?;
    chain.replace_blocks_from(newest).await?;
    assert_ne!(
        chain.reader().block_hash(newest).await?,
        newest_hash,
        "a reorg of the newest block changes its hash"
    );
    assert_eq!(
        chain.reader().block_hash(newest - 1).await?,
        previous_hash,
        "a reorg of the newest block keeps the hash of the block before it"
    );
    let reorged = chain.reader().read(second.cursor).await;
    assert!(
        matches!(reorged, Err(ReadError::Reorged)),
        "a reorg gives Reorged"
    );
    let again = read(chain.reader(), first.cursor).await?;
    assert_ne!(
        again.cursor, second.cursor,
        "the new block has another hash"
    );

    let head = again.cursor.next_block - 1;
    assert_eq!(
        chain.reader().block_hash(head + 1).await?,
        None,
        "a block after the head has no hash"
    );
    let finalized = chain
        .reader()
        .finalized_block()
        .await?
        .ok_or("the chain reports no finalized block")?;
    assert!(
        finalized.block <= head,
        "the finalized block {} is at or before the head {head}",
        finalized.block
    );
    assert_eq!(
        chain.reader().block_hash(finalized.block).await?,
        Some(finalized.hash),
        "the hash of the finalized block is the hash of its block"
    );
    chain.replace_blocks_from(finalized.block).await?;
    assert_ne!(
        chain.reader().block_hash(finalized.block).await?,
        Some(finalized.hash),
        "a reorg of the finalized block changes its hash"
    );
    Ok(())
}

/// The events after `cursor` up to the head of the chain: the reads until the cursor stops changing, since a reader can
/// give a part of the events in one read.
async fn read<R: ChainReader>(reader: &R, cursor: ChainCursor) -> Result<ChainUpdate, SuiteError> {
    let mut whole = ChainUpdate {
        actions: Vec::new(),
        payloads: Vec::new(),
        cursor,
        checkpoints: Vec::new(),
    };
    loop {
        let update = reader
            .read(whole.cursor)
            .await
            .map_err(|error| match error {
                ReadError::Reorged => "an unexpected reorg".into(),
                ReadError::Reader(error) => Box::new(error) as SuiteError,
            })?;
        whole.actions.extend(update.actions);
        whole.payloads.extend(update.payloads);
        whole.checkpoints.extend(update.checkpoints);
        if update.cursor == whole.cursor {
            return Ok(whole);
        }
        whole.cursor = update.cursor;
    }
}

impl SettlementChain for (MemoryChainReader, Deployment) {
    type Reader = MemoryChainReader;

    fn reader(&self) -> &MemoryChainReader {
        &self.0
    }

    fn deployment(&self) -> Deployment {
        self.1
    }

    /// Adds a block, and makes the block two blocks before it finalized, as anvil with one slot in each epoch does.
    async fn add_block(&mut self) -> Result<(), SuiteError> {
        let number = self
            .0
            .push_block(vec![random_action()], vec![random_payload()]);
        self.0.set_finalized(number.checked_sub(2));
        Ok(())
    }

    async fn replace_blocks_from(&mut self, block: u64) -> Result<(), SuiteError> {
        let height = self.0.height();
        self.0.remove_blocks(block);
        for _ in block..height {
            self.add_block().await?;
        }
        Ok(())
    }
}

fn random_action() -> ExecutedAction {
    ExecutedAction {
        block: 0,
        nullifiers: vec![Fr::rand(&mut OsRng)],
        commitments: vec![Fr::rand(&mut OsRng)],
    }
}

fn random_payload() -> PayloadBlob {
    PayloadBlob {
        block: 0,
        kind: PayloadKind::Discovery,
        tag: Fr::rand(&mut OsRng),
        index: 0,
        bytes: vec![1, 2, 3],
    }
}

/// Why the store suite stops a transaction.
#[derive(Debug)]
enum Stop<E> {
    Store(E),
    /// The suite stops the transaction in the middle on purpose.
    Abort,
}

impl<E> From<E> for Stop<E> {
    fn from(error: E) -> Self {
        Self::Store(error)
    }
}

/// The records of each table, for the store tests.
pub struct StoreRecords {
    pub settings: Settings,
    pub identity: IdentityRecord,
    pub key_events: [KeyEventRecord; 2],
    pub unpublished: UnpublishedIdentityRecord,
    pub resource: ResourceRecord,
    pub intent: IntentRecord,
    pub transaction: TransactionRecord,
    pub fee_policy: FeePolicy,
    /// A settled submission with two solvers and two receipts.
    pub submission: SubmissionRecord,
    /// Of identity 0.
    pub announcement_sequence_number: u64,
}

impl StoreRecords {
    /// A record of each table, with the keys of identity 0 of a new phrase.
    pub fn new() -> Result<Self, SuiteError> {
        let phrase = RecoveryPhrase::generate();
        let home = HomeDeployment {
            chain_id: 1,
            factory: Address::repeat_byte(1),
            implementation: Address::repeat_byte(2),
        };
        let deployment = Deployment {
            verifier: anoma_arm::digest::Deployment {
                chain_id: 10,
                verifier: [3; 20],
            },
            deployment_block: 7,
        };
        let key_event = |sequence_number| -> Result<KeyEventRecord, SuiteError> {
            let internal_identity = phrase.internal_identity(0, sequence_number)?;
            Ok(KeyEventRecord {
                identity: 0,
                key_event: KeyEvent::new(
                    sequence_number,
                    &internal_identity.external_identity(),
                    B256::repeat_byte(4),
                ),
                internal_identity,
                derivation_secret: phrase.derivation_secret(0, sequence_number)?,
                signature: if sequence_number == 0 {
                    Bytes::new()
                } else {
                    Bytes::from(vec![5; 64])
                },
                state: KeyEventState::OnChain,
            })
        };
        let key_events = [key_event(0)?, key_event(1)?];
        let solver = IdentifierString {
            home_chain_id: home.chain_id,
            identifier: key_events[0].key_event.identifier(&home),
            inception: Some(key_events[0].key_event.clone()),
        };
        let owner = phrase.internal_identity(0, 0)?;
        let resource = Resource {
            logic_ref: Fr::from(11u64),
            label_ref: Fr::from(12u64),
            value_ref: owner.external_identity().owner_key_hash(),
            quantity: u128::MAX,
            nonce: Fr::from(13u64),
            nullifier_key_commitment: owner.nullifier_key().commitment(),
            is_ephemeral: false,
            rand_seed: Fr::from(14u64),
        };
        let kind = TokenKind {
            logic_ref: resource.logic_ref,
            label_ref: resource.label_ref,
        };
        let receiver = ResourceOwner {
            identity: 0,
            sequence_number: 1,
            unpublished: Some(2),
        };
        Ok(Self {
            settings: Settings { home, deployment },
            identity: IdentityRecord {
                index: 0,
                kind: IdentityKind::Owner,
                identifier: key_events[0].key_event.identifier(&home),
                inception: key_events[0].key_event.clone(),
                sequence_number: 1,
                has_code: false,
            },
            unpublished: UnpublishedIdentityRecord {
                identity: 0,
                sequence_number: 1,
                index: 2,
                external_identity: key_events[1]
                    .derivation_secret
                    .unpublished_identity(2)?
                    .external_identity(),
                intent: Some(3),
            },
            resource: ResourceRecord {
                resource,
                commitment: resource.commitment(),
                nullifier: resource.nullifier(owner.nullifier_key())?,
                owner: ResourceOwner {
                    identity: 0,
                    sequence_number: 0,
                    unpublished: None,
                },
                state: ResourceState::Reserved,
                block: 9,
            },
            intent: IntentRecord {
                id: 3,
                terms: anoma_intent::Terms {
                    want_logic_ref: Fr::from(21u64),
                    want_label_ref: Fr::from(22u64),
                    want_value_ref: Fr::from(23u64),
                    want_quantity: 24,
                    receiver_nullifier_key_commitment: Fr::from(25u64),
                    want_rand_seed: Fr::from(26u64),
                },
                receiver,
                offered: vec![resource.commitment()],
                state: IntentState::Open,
            },
            transaction: TransactionRecord {
                id: 4,
                kind: TransactionKind::Move,
                consumed: vec![resource.commitment()],
                created: vec![Fr::from(31u64), Fr::from(32u64)],
                fee_kind: kind,
                fee_quantity: 1,
                sent_at_block: 9,
                expires_at: 1_800_000_000,
                state: TransactionState::InPool,
            },
            fee_policy: FeePolicy { kind, quantity: 2 },
            submission: SubmissionRecord {
                blob_hash: [41; 32],
                blob: vec![42; 100],
                submission_type: SubmissionType::Fee,
                is_open: true,
                solvers: vec![
                    SolverRef::Keys(GrumpkinSecretKeys::random().public_keys()),
                    SolverRef::Identifier(solver),
                ],
                receipts: [("first", 43), ("second", 44)]
                    .map(|(pool, byte)| Receipt {
                        pool: pool.to_owned(),
                        id: vec![byte; 8],
                        expires_at: 1_800_000_000 + u64::from(byte),
                        withdrawal_token: WithdrawalToken::from_bytes([byte; 32]),
                    })
                    .into(),
                state: SubmissionState::Settled,
                created_at: 1_700_000_000,
                settlement: Some(Settlement {
                    block: 45,
                    seen_at: 1_700_000_046,
                }),
                carries: Carried::Transaction(4),
            },
            announcement_sequence_number: 7,
            key_events,
        })
    }
}

/// The `WalletStore` contract tests that need no second open of the store.
pub fn wallet_store<S: WalletStore>(store: &mut S) -> Result<(), SuiteError> {
    let records = StoreRecords::new()?;
    let empty = store.transaction(|tx| -> Result<_, S::Error> {
        Ok((
            tx.settings()?,
            tx.identities()?.len(),
            tx.resources()?.len(),
            tx.chain_cursor()?,
            tx.submissions()?.len(),
            tx.announcement_sequence_number(0)?,
            tx.checkpoints()?.len(),
            tx.final_block()?,
        ))
    })?;
    assert_eq!(
        empty,
        (None, 0, 0, None, 0, None, 0, None),
        "a new store is empty"
    );

    write_records(store, &records)?;
    check_records(store, &records)?;

    let changed = IdentityRecord {
        has_code: true,
        sequence_number: 2,
        ..records.identity.clone()
    };
    store.transaction(|tx| tx.put_identity(&changed))?;
    assert_eq!(
        store.transaction(|tx| tx.identities())?,
        std::slice::from_ref(&changed),
        "a put replaces the record"
    );

    let stopped = store.transaction(|tx| -> Result<(), Stop<S::Error>> {
        tx.put_fee_policy(&FeePolicy {
            quantity: 99,
            ..records.fee_policy
        })?;
        tx.put_identity(&records.identity)?;
        tx.add_chain_events(100, &[Fr::from(1u64)], &[])?;
        Err(Stop::Abort)
    });
    assert!(matches!(stopped, Err(Stop::Abort)));
    assert_eq!(
        store.transaction(|tx| tx.fee_policies())?,
        [records.fee_policy],
        "a stopped transaction writes nothing"
    );
    assert_eq!(store.transaction(|tx| tx.identities())?, [changed]);

    let open = SubmissionRecord {
        solvers: records.submission.solvers[..1].to_vec(),
        receipts: records.submission.receipts[1..].to_vec(),
        state: SubmissionState::Open,
        settlement: None,
        carries: Carried::Intent(3),
        ..records.submission.clone()
    };
    store.transaction(|tx| tx.put_submission(&open))?;
    assert_eq!(
        store.transaction(|tx| tx.submissions())?,
        [open],
        "a put replaces the solvers and the receipts of the record"
    );
    let next = records.announcement_sequence_number + 1;
    store.transaction(|tx| tx.set_announcement_sequence_number(0, next))?;
    assert_eq!(
        store.transaction(|tx| tx.announcement_sequence_number(0))?,
        Some(next),
        "a set replaces the sequence number"
    );

    store.transaction(|tx| -> Result<(), S::Error> {
        tx.remove_resource(records.resource.commitment)?;
        tx.remove_resource(Fr::from(77u64))
    })?;
    assert_eq!(
        store.transaction(|tx| tx.resources())?,
        [],
        "a removal removes the resource"
    );

    let cursor = ChainCursor {
        next_block: 12,
        last_block_hash: Some(B256::repeat_byte(6)),
    };
    let [first, second, third] = [1u64, 2, 3].map(Fr::from);
    store.transaction(|tx| -> Result<(), S::Error> {
        tx.add_chain_events(10, &[first, second], &[third])?;
        tx.add_chain_events(11, &[third], &[first])?;
        tx.set_chain_cursor(&cursor)
    })?;
    let chain = store.transaction(|tx| -> Result<_, S::Error> {
        Ok((tx.commitments()?, tx.nullifiers()?, tx.chain_cursor()?))
    })?;
    assert_eq!(
        chain,
        (
            vec![first, second, third],
            [first, third].into(),
            Some(cursor)
        )
    );
    store.transaction(|tx| tx.revert_chain_events(11))?;
    let chain = store
        .transaction(|tx| -> Result<_, S::Error> { Ok((tx.commitments()?, tx.nullifiers()?)) })?;
    assert_eq!(
        chain,
        (vec![first, second], [third].into()),
        "a revert removes the events of the later blocks"
    );
    checkpoints(store)
}

/// The `WalletStore` contract tests of the checkpoints and the final block.
fn checkpoints<S: WalletStore>(store: &mut S) -> Result<(), SuiteError> {
    let checkpoint = |block: u64| Checkpoint {
        block,
        hash: B256::from(U256::from(block)),
    };
    let chain = |store: &mut S| {
        store
            .transaction(|tx| -> Result<_, S::Error> { Ok((tx.checkpoints()?, tx.final_block()?)) })
    };
    store.transaction(|tx| tx.add_checkpoints(&[13, 11, 12].map(checkpoint)))?;
    assert_eq!(
        chain(store)?,
        (vec![checkpoint(11), checkpoint(12), checkpoint(13)], None),
        "the checkpoints come back by block"
    );
    let replaced = Checkpoint {
        hash: B256::repeat_byte(0xff),
        ..checkpoint(12)
    };
    store.transaction(|tx| tx.add_checkpoints(&[replaced]))?;
    assert_eq!(
        chain(store)?.0,
        [checkpoint(11), replaced, checkpoint(13)],
        "a checkpoint of a block that the store has replaces it"
    );
    store.transaction(|tx| tx.set_final_block(&checkpoint(12)))?;
    assert_eq!(
        chain(store)?,
        (vec![checkpoint(13)], Some(checkpoint(12))),
        "a final block deletes the checkpoints at or before it"
    );
    store.transaction(|tx| -> Result<(), S::Error> {
        tx.add_checkpoints(&[14, 15].map(checkpoint))?;
        tx.revert_chain_events(14)
    })?;
    assert_eq!(
        chain(store)?,
        (vec![checkpoint(13)], Some(checkpoint(12))),
        "a revert deletes the checkpoints from its block and keeps the earlier final block"
    );
    store.transaction(|tx| tx.revert_chain_events(12))?;
    assert_eq!(
        chain(store)?,
        (Vec::new(), None),
        "a revert deletes the final block at its block"
    );
    Ok(())
}

/// Writes a record of each table in one transaction.
pub fn write_records<S: WalletStore>(
    store: &mut S,
    records: &StoreRecords,
) -> Result<(), S::Error> {
    store.transaction(|tx| {
        tx.set_settings(&records.settings)?;
        tx.put_identity(&records.identity)?;
        // The second key event first: the store gives them by sequence number.
        tx.put_key_event(&records.key_events[1])?;
        tx.put_key_event(&records.key_events[0])?;
        tx.put_unpublished_identity(&records.unpublished)?;
        tx.put_resource(&records.resource)?;
        tx.put_intent(&records.intent)?;
        tx.put_transaction(&records.transaction)?;
        tx.put_fee_policy(&records.fee_policy)?;
        tx.put_submission(&records.submission)?;
        tx.set_announcement_sequence_number(0, records.announcement_sequence_number)
    })
}

/// Checks that the store gives the records that `write_records` wrote.
pub fn check_records<S: WalletStore>(
    store: &mut S,
    records: &StoreRecords,
) -> Result<(), S::Error> {
    store.transaction(|tx| {
        assert_eq!(tx.settings()?, Some(records.settings));
        assert_eq!(tx.identities()?, std::slice::from_ref(&records.identity));
        assert_eq!(tx.key_events(0)?, records.key_events);
        assert_eq!(tx.key_events(1)?, []);
        assert_eq!(
            tx.unpublished_identities(0, 1)?,
            std::slice::from_ref(&records.unpublished)
        );
        assert_eq!(tx.unpublished_identities(0, 0)?, []);
        assert_eq!(tx.resources()?, std::slice::from_ref(&records.resource));
        assert_eq!(tx.intents()?, std::slice::from_ref(&records.intent));
        assert_eq!(
            tx.transactions()?,
            std::slice::from_ref(&records.transaction)
        );
        assert_eq!(tx.fee_policies()?, [records.fee_policy]);
        assert_eq!(tx.submissions()?, std::slice::from_ref(&records.submission));
        assert_eq!(
            tx.announcement_sequence_number(0)?,
            Some(records.announcement_sequence_number)
        );
        assert_eq!(tx.announcement_sequence_number(1)?, None);
        Ok(())
    })
}

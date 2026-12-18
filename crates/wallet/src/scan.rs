//! The scan of the settlement chain for the resources of the wallet (FR-014, FR-015). The wallet reads every event of
//! the AnomaVerifier, keeps the commitment tree and the nullifiers, and finds its resources by trial decryption (D9).
//! The state of each resource, each transaction and each intent comes from the chain: the scan derives it again after
//! each read. The scan then reads the key events of each identity on the home chain, and moves the unspent resources
//! of earlier keys.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

use anoma_arm::Fr;
use anoma_arm::app_data::{AppData, Blob, DeletionCriterion};
use anoma_arm::resource::{RESOURCE_FIELDS, Resource};
use anoma_discovery::{Discovery, GrumpkinDiscovery};
use anoma_intent::Terms;
use anoma_intent_pool::IntentPool;

use crate::chain::{ChainCursor, ChainReader, ChainUpdate, Checkpoint, PayloadKind, ReadError};
use crate::identity::{InternalIdentity, SignedKeyEvent};
use crate::resolver::{KeyStateReader, check_key_events};
use crate::rotation::plan_earlier_moves;
use crate::store::{
    IdentityKind, IdentityRecord, IntentState, KeyEventState, ResourceOwner, ResourceRecord,
    ResourceState, StoreTx, TransactionKind, TransactionRecord, TransactionState, WalletStore,
};
use crate::submissions::derive_submission_states;
use crate::transaction::{UnmovedReason, UnmovedResource, current_key_event, kind_of, plan_move};
use crate::{Error, Stop, Wallet, transact};

/// What a scan found and changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScanReport {
    /// The new resources of the wallet, in chain order.
    pub found: Vec<ResourceRecord>,
    /// The commitments of the resources whose nullifier another transaction put on chain since the last scan.
    pub spent_by_other: Vec<Fr>,
    /// The IDs of the transactions that settled since the last scan.
    pub settled: Vec<u64>,
    /// The IDs of the transactions that failed since the last scan: another transaction spent a resource first.
    pub failed: Vec<u64>,
    /// The IDs of the intents that settled since the last scan.
    pub settled_intents: Vec<u64>,
    /// The IDs of the intents that became void since the last scan: another transaction consumed an offered resource
    /// first.
    pub void_intents: Vec<u64>,
    /// The IDs of the intents that a move of the wallet cancelled since the last scan: the move settled.
    pub cancelled_intents: Vec<u64>,
    /// Each transaction in the pool, with its age.
    pub pending: Vec<PendingTransaction>,
    /// The rewind of this scan, if a reorg made the wallet read blocks again.
    pub rewind: Option<Rewind>,
    /// The cursor after the scan.
    pub cursor: Option<ChainCursor>,
    /// The key events of the wallet that a key event of the home chain with the same sequence number replaced since
    /// the last scan, or that follow such a key event.
    pub superseded: Vec<KeyEventId>,
    /// The key events that left the home chain since the last scan. They are signed again, and the user can submit
    /// them again.
    pub reverted_key_events: Vec<KeyEventId>,
    /// The key events on the home chain after the latest key event of the wallet: another wallet of the identity made
    /// them, and `follow_rotation` takes them.
    pub other_key_events: Vec<KeyEventId>,
    /// The IDs of the moves that the scan sent: one for each unspent resource of a key event before the current one.
    pub moves: Vec<u64>,
    /// The unspent resources of earlier key events that the scan did not move.
    pub unmoved: Vec<UnmovedResource>,
}

/// The blocks that a scan read again after a reorg.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rewind {
    /// The first block that the wallet read again; the earliest one if the scan rewound more than one time.
    pub first_block: u64,
    /// Whether the chain had no checkpoint of the wallet, so that the wallet read again from the deployment block.
    pub from_deployment: bool,
}

/// A key event of an identity of the wallet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeyEventId {
    pub identity: u32,
    pub sequence_number: u64,
}

/// A transaction in the pool that has not settled (data-model, State transitions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingTransaction {
    pub id: u64,
    /// The number of blocks of the settlement chain since the wallet sent it.
    pub age: u64,
    /// Whether it left each pool. The user can then put it in the pools again with `resend_submission`.
    pub expired: bool,
}

/// A published or an unpublished external identity of the wallet, with the keys that find and spend its resources.
pub(crate) struct Receiver {
    pub(crate) owner: ResourceOwner,
    pub(crate) internal_identity: InternalIdentity,
}

impl<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> Wallet<S, K, C, P> {
    /// Reads the settlement chain after the cursor of the store, keeps its commitments and nullifiers, finds the new
    /// resources of the published external identity of each key event and of each unpublished external identity that
    /// an intent took (FR-025), and derives the state of each resource, each transaction and each intent. After a
    /// reorg, it reads again from the newest checkpoint that the chain still has.
    pub async fn scan(&mut self) -> Result<ScanReport, Error> {
        let start = ChainCursor::start(self.parts.deployment.deployment_block);
        let (mut cursor, receivers, mut known) = transact(&mut self.store, |tx| {
            let mut receivers = Vec::new();
            for identity in tx.identities()? {
                for key_event in tx.key_events(identity.index)? {
                    let sequence_number = key_event.key_event.sequence_number;
                    for unpublished in tx.unpublished_identities(identity.index, sequence_number)? {
                        receivers.push(Receiver {
                            owner: ResourceOwner {
                                identity: identity.index,
                                sequence_number,
                                unpublished: Some(unpublished.index),
                            },
                            internal_identity: key_event
                                .derivation_secret
                                .unpublished_identity(unpublished.index)
                                .map_err(|error| Stop::Wallet(error.into()))?,
                        });
                    }
                    receivers.push(Receiver {
                        owner: ResourceOwner {
                            identity: identity.index,
                            sequence_number,
                            unpublished: None,
                        },
                        internal_identity: key_event.internal_identity,
                    });
                }
            }
            let known: BTreeMap<Fr, u64> = tx
                .resources()?
                .iter()
                .map(|record| (record.commitment, record.block))
                .collect();
            Ok((tx.chain_cursor()?.unwrap_or(start), receivers, known))
        })?;
        let mut report = ScanReport::default();
        // The block of each commitment that this scan reads, for the submission records that settle.
        let mut blocks: BTreeMap<Fr, u64> = BTreeMap::new();
        loop {
            let update = match self.parts.chain.read(cursor).await {
                Ok(update) => update,
                Err(ReadError::Reorged) => {
                    let common = self.newest_common_checkpoint(cursor).await?;
                    let restart = common.map_or(start, |checkpoint| ChainCursor {
                        next_block: checkpoint.block + 1,
                        last_block_hash: Some(checkpoint.hash),
                    });
                    report.rewind = Some(Rewind {
                        first_block: report.rewind.map_or(restart.next_block, |rewind| {
                            rewind.first_block.min(restart.next_block)
                        }),
                        from_deployment: common.is_none()
                            || report.rewind.is_some_and(|rewind| rewind.from_deployment),
                    });
                    transact(&mut self.store, |tx| {
                        tx.revert_chain_events(restart.next_block)?;
                        Ok(tx.set_chain_cursor(&restart)?)
                    })?;
                    blocks.retain(|_, &mut block| block < restart.next_block);
                    cursor = restart;
                    continue;
                }
                Err(ReadError::Reader(error)) => return Err(Error::chain(error)),
            };
            let mut found = Vec::new();
            // The resources that a read after a rewind found again in another block (D10).
            let mut moved: BTreeMap<Fr, u64> = BTreeMap::new();
            for record in discover(&receivers, &update) {
                match known.insert(record.commitment, record.block) {
                    None => found.push(record),
                    Some(block) if block != record.block => {
                        moved.insert(record.commitment, record.block);
                    }
                    Some(_) => {}
                }
            }
            transact(&mut self.store, |tx| {
                for action in &update.actions {
                    tx.add_chain_events(action.block, &action.commitments, &action.nullifiers)?;
                }
                for record in &found {
                    tx.put_resource(record)?;
                }
                if !moved.is_empty() {
                    for record in tx.resources()? {
                        if let Some(&block) = moved.get(&record.commitment) {
                            tx.put_resource(&ResourceRecord { block, ..record })?;
                        }
                    }
                }
                tx.add_checkpoints(&update.checkpoints)?;
                Ok(tx.set_chain_cursor(&update.cursor)?)
            })?;
            for record in &mut report.found {
                if let Some(&block) = moved.get(&record.commitment) {
                    record.block = block;
                }
            }
            report.found.extend(found);
            for action in &update.actions {
                blocks.extend(
                    action
                        .commitments
                        .iter()
                        .map(|&commitment| (commitment, action.block)),
                );
            }
            let done = update.cursor == cursor;
            cursor = update.cursor;
            if done {
                break;
            }
        }
        self.move_final_block(cursor).await?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let changes = transact(&mut self.store, |tx| {
            let changes = derive_states(tx, cursor.next_block, now)?;
            derive_submission_states(tx, &blocks, cursor.next_block.saturating_sub(1), now)?;
            Ok(changes)
        })?;
        report
            .found
            .retain(|record| changes.present.contains(&record.commitment));
        for record in &mut report.found {
            if let Some(&state) = changes.states.get(&record.commitment) {
                record.state = state;
            }
        }
        report.spent_by_other = changes.spent_by_other;
        report.settled = changes.settled;
        report.failed = changes.failed;
        report.settled_intents = changes.settled_intents;
        report.void_intents = changes.void_intents;
        report.cancelled_intents = changes.cancelled_intents;
        report.pending = changes.pending;
        report.cursor = Some(cursor);
        self.read_home_chain(&mut report).await?;
        self.move_late_resources(&mut report).await?;
        Ok(report)
    }

    /// The newest checkpoint that the chain still has, after a read from `cursor` gave `Reorged`, or `None` if the chain has
    /// none (D3). The checkpoints from the newest are in the chain from one position on, so the search checks the
    /// positions 0, 1, 3, 7, … and then searches between the last two.
    async fn newest_common_checkpoint(
        &mut self,
        cursor: ChainCursor,
    ) -> Result<Option<Checkpoint>, Error> {
        let (stored, final_block) = transact(&mut self.store, |tx| {
            Ok((tx.checkpoints()?, tx.final_block()?))
        })?;
        // The chain no longer has the block before the cursor.
        let candidates: Vec<Checkpoint> = stored
            .into_iter()
            .rev()
            .filter(|checkpoint| checkpoint.block + 1 < cursor.next_block)
            .chain(final_block)
            .collect();
        let Some(last) = candidates.len().checked_sub(1) else {
            return Ok(None);
        };
        // Each candidate before `low` is not in the chain.
        let mut low = 0;
        let mut position = 0;
        let mut high = loop {
            if self.has_checkpoint(candidates[position]).await? {
                break position;
            }
            if position == last {
                return Ok(None);
            }
            low = position + 1;
            position = (2 * position + 1).min(last);
        };
        while low < high {
            let middle = low + (high - low) / 2;
            if self.has_checkpoint(candidates[middle]).await? {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        Ok(Some(candidates[high]))
    }

    /// Moves the final block to the finalized block of the chain, but not after the cursor block, and deletes the
    /// checkpoints at or before it (D4). The final block does not move backward, and it does not move if the chain no
    /// longer has the cursor block.
    async fn move_final_block(&mut self, cursor: ChainCursor) -> Result<(), Error> {
        let (Some(block), Some(hash)) = (cursor.next_block.checked_sub(1), cursor.last_block_hash)
        else {
            return Ok(());
        };
        let cursor_block = Checkpoint { block, hash };
        let Some(finalized) = self
            .parts
            .chain
            .finalized_block()
            .await
            .map_err(Error::chain)?
        else {
            return Ok(());
        };
        let moved = if finalized.block >= cursor_block.block {
            cursor_block
        } else {
            finalized
        };
        let final_block = transact(&mut self.store, |tx| Ok(tx.final_block()?))?;
        if final_block.is_some_and(|final_block| moved.block <= final_block.block) {
            return Ok(());
        }
        // The finalized block is in the chain that the wallet read only if that chain has the cursor block after the answer.
        if !self.has_checkpoint(cursor_block).await? {
            return Ok(());
        }
        transact(&mut self.store, |tx| Ok(tx.set_final_block(&moved)?))
    }

    /// Whether the chain still has the block of the checkpoint.
    async fn has_checkpoint(&self, checkpoint: Checkpoint) -> Result<bool, Error> {
        let hash = self
            .parts
            .chain
            .block_hash(checkpoint.block)
            .await
            .map_err(Error::chain)?;
        Ok(hash == Some(checkpoint.hash))
    }

    /// Reads the key events of each identity on the home chain, and derives the state of each key event of the wallet
    /// from them (data-model, State transitions). A key event that is on the home chain is on chain. A key event of
    /// the home chain with the same sequence number and other content supersedes the key event of the wallet and each
    /// later one. A key event that left the home chain is signed again.
    async fn read_home_chain(&mut self, report: &mut ScanReport) -> Result<(), Error> {
        for identity in self.identities()? {
            let on_chain = self
                .parts
                .key_states
                .key_events(identity.identifier)
                .await
                .map_err(Error::key_states)?;
            check_key_events(&self.parts.home, identity.identifier, &on_chain)?;
            let changes = transact(&mut self.store, |tx| {
                derive_key_event_states(tx, identity, &on_chain)
            })?;
            report.superseded.extend(changes.superseded);
            report.reverted_key_events.extend(changes.reverted);
            report.other_key_events.extend(changes.other);
        }
        Ok(())
    }

    /// Sends one move for each unspent resource of a key event before the current one, with the fee policy of its
    /// kind, to the solvers of `WalletParts::move_solvers` (FR-012, FR-013). A resource whose move the wallet cannot
    /// prove or put in a pool stays unspent, and the next scan moves it.
    async fn move_late_resources(&mut self, report: &mut ScanReport) -> Result<(), Error> {
        let planned = transact(&mut self.store, |tx| {
            let mut moves = Vec::new();
            for identity in tx.identities()? {
                if identity.kind == IdentityKind::Owner {
                    let earlier = plan_earlier_moves(tx, identity.index, false)?;
                    report.unmoved.extend(earlier.unmoved);
                    moves.extend(earlier.moves);
                }
            }
            Ok(moves)
        })?;
        let choice = self.parts.move_solvers.clone();
        // With no move to send, the scan reads no announcement of the pools.
        let payload_keys = if planned.is_empty() {
            Ok(Vec::new())
        } else {
            self.payload_keys(&choice)
                .await
                .map_err(|error| error.to_string())
        };
        for planned in planned {
            let sent = match (
                transact(&mut self.store, |tx| plan_move(tx, &planned)),
                &payload_keys,
            ) {
                (Ok(plan), Ok(keys)) => self
                    .send_move(&planned, &plan, keys, &choice)
                    .await
                    .map_err(|error| error.to_string()),
                (Err(error), _) => Err(error.to_string()),
                (_, Err(error)) => Err(error.clone()),
            };
            match sent {
                Ok(sent) => report.moves.push(sent.transaction),
                Err(error) => {
                    let resources = self.resources()?;
                    for commitment in &planned.consumed {
                        let Some(record) = resources
                            .iter()
                            .find(|record| record.commitment == *commitment)
                        else {
                            continue;
                        };
                        report.unmoved.push(UnmovedResource {
                            commitment: *commitment,
                            kind: kind_of(&record.resource),
                            reason: UnmovedReason::NotSent {
                                error: error.clone(),
                            },
                        });
                    }
                }
            }
        }
        Ok(())
    }
}

/// What `derive_key_event_states` found for one identity.
struct KeyEventChanges {
    superseded: Vec<KeyEventId>,
    reverted: Vec<KeyEventId>,
    other: Vec<KeyEventId>,
}

/// Sets the state of each key event of the identity from the checked key events of the home chain, and the current
/// sequence number of the identity: that of its latest key event that is not superseded.
fn derive_key_event_states<T: StoreTx>(
    tx: &mut T,
    identity: IdentityRecord,
    on_chain: &[SignedKeyEvent],
) -> Result<KeyEventChanges, Stop<T::Error>> {
    let id = |sequence_number| KeyEventId {
        identity: identity.index,
        sequence_number,
    };
    let mut changes = KeyEventChanges {
        superseded: Vec::new(),
        reverted: Vec::new(),
        other: Vec::new(),
    };
    let key_events = tx.key_events(identity.index)?;
    let mut superseded = false;
    for record in &key_events {
        let sequence_number = record.key_event.sequence_number;
        let chain_event = on_chain
            .iter()
            .find(|signed| signed.key_event.sequence_number == sequence_number);
        let state = match chain_event {
            Some(signed) if signed.key_event == record.key_event => KeyEventState::OnChain,
            Some(_) => KeyEventState::Superseded,
            None if superseded => KeyEventState::Superseded,
            None if record.state == KeyEventState::OnChain => KeyEventState::Signed,
            None => record.state,
        };
        superseded |= state == KeyEventState::Superseded;
        if state == record.state {
            continue;
        }
        match state {
            KeyEventState::Superseded => changes.superseded.push(id(sequence_number)),
            KeyEventState::Signed => changes.reverted.push(id(sequence_number)),
            KeyEventState::Submitted | KeyEventState::OnChain => {}
        }
        tx.put_key_event(&crate::store::KeyEventRecord {
            state,
            ..record.clone()
        })?;
    }
    let latest = key_events
        .iter()
        .map(|record| record.key_event.sequence_number)
        .max()
        .unwrap_or(0);
    changes.other = on_chain
        .iter()
        .map(|signed| signed.key_event.sequence_number)
        .filter(|&sequence_number| sequence_number > latest)
        .map(id)
        .collect();
    let key_events = tx.key_events(identity.index)?;
    let current = current_key_event::<T::Error>(&key_events, identity.index)
        .map_or(0, |record| record.key_event.sequence_number);
    let has_code = identity.has_code || !on_chain.is_empty();
    if current != identity.sequence_number || has_code != identity.has_code {
        tx.put_identity(&IdentityRecord {
            sequence_number: current,
            has_code,
            ..identity
        })?;
    }
    Ok(changes)
}

/// The resources of the receivers in the payloads of `update`: each resource whose plaintext a receiver decrypts,
/// whose commitment is the tag of the payload, and that the receiver can spend.
pub(crate) fn discover(receivers: &[Receiver], update: &ChainUpdate) -> Vec<ResourceRecord> {
    let mut app_data: BTreeMap<Fr, (u64, AppData)> = BTreeMap::new();
    for payload in &update.payloads {
        let (_, data) = app_data
            .entry(payload.tag)
            .or_insert_with(|| (payload.block, AppData::default()));
        let blobs = match payload.kind {
            PayloadKind::Discovery => &mut data.discovery_payload,
            PayloadKind::Resource => &mut data.resource_payload,
        };
        blobs.push(Blob {
            deletion_criterion: DeletionCriterion::Never,
            bytes: payload.bytes.clone(),
        });
    }
    let mut found = Vec::new();
    for (tag, (block, data)) in app_data {
        for receiver in receivers {
            let keys = receiver.internal_identity.grumpkin_secret_keys();
            let Some(plaintexts) = GrumpkinDiscovery.discover(&data, &keys) else {
                continue;
            };
            let resource = plaintexts.iter().find_map(|plaintext| {
                let fields: &[Fr; RESOURCE_FIELDS] = plaintext.as_slice().try_into().ok()?;
                Resource::from_fields(fields).ok()
            });
            let external_identity = receiver.internal_identity.external_identity();
            // A resource that the keys cannot spend, or whose payload is not its own, is not a resource of the wallet.
            let Some(resource) = resource.filter(|resource| {
                resource.commitment() == tag
                    && !resource.is_ephemeral
                    && resource.nullifier_key_commitment
                        == external_identity.nullifier_key_commitment
                    && resource.value_ref == external_identity.owner_key_hash()
            }) else {
                continue;
            };
            let Ok(nullifier) = resource.nullifier(receiver.internal_identity.nullifier_key())
            else {
                continue;
            };
            found.push(ResourceRecord {
                resource,
                commitment: tag,
                nullifier,
                owner: receiver.owner,
                state: ResourceState::Unspent,
                block,
            });
            break;
        }
    }
    found.sort_by_key(|record| record.block);
    found
}

/// What `derive_states` changed.
struct StateChanges {
    /// The commitments of the resources in the commitment tree.
    present: BTreeSet<Fr>,
    /// The state of each resource in the store.
    states: BTreeMap<Fr, ResourceState>,
    spent_by_other: Vec<Fr>,
    settled: Vec<u64>,
    failed: Vec<u64>,
    settled_intents: Vec<u64>,
    void_intents: Vec<u64>,
    cancelled_intents: Vec<u64>,
    pending: Vec<PendingTransaction>,
}

/// Derives the state of each transaction, each intent and each resource from the commitments and the nullifiers on
/// chain (data-model, State transitions):
///
/// - A proved transaction or a transaction in the pool settles when its created resources are on chain, and fails when
///   another transaction spends one of its consumed resources first. After a reorg, a settled transaction whose
///   created resources left the chain is in the pool again.
/// - An intent that is not cancelled settles when the wallet holds its filling resource: a resource of its receiver
///   with each field of its terms. Else an open intent is cancelled when a settled move of the wallet consumed an
///   offered resource, and becomes void when another transaction put the nullifier of an offered resource on chain. A
///   void intent stays void. After a reorg, a settled intent whose filling resource left the chain is open or void
///   again.
/// - A resource whose commitment left the chain is removed. A resource whose nullifier is on chain is spent if a
///   settled transaction or a settled intent of the wallet consumed it, or if it is spent already (the restore marks
///   so the resources spent before it), else spent by someone else. Else it is reserved if a proved transaction, a
///   transaction in the pool or an open intent consumes it, else unspent.
fn derive_states<T: StoreTx>(
    tx: &mut T,
    next_block: u64,
    now: u64,
) -> Result<StateChanges, Stop<T::Error>> {
    let commitments: BTreeSet<Fr> = tx.commitments()?.into_iter().collect();
    let nullifiers = tx.nullifiers()?;
    let resources = tx.resources()?;
    let nullifier_of: BTreeMap<Fr, Fr> = resources
        .iter()
        .map(|record| (record.commitment, record.nullifier))
        .collect();
    let mut transactions = tx.transactions()?;
    let mut changes = StateChanges {
        present: BTreeSet::new(),
        states: BTreeMap::new(),
        spent_by_other: Vec::new(),
        settled: Vec::new(),
        failed: Vec::new(),
        settled_intents: Vec::new(),
        void_intents: Vec::new(),
        cancelled_intents: Vec::new(),
        pending: Vec::new(),
    };
    for transaction in &mut transactions {
        if transaction.state == TransactionState::Failed {
            continue;
        }
        let state = if transaction
            .created
            .iter()
            .all(|created| commitments.contains(created))
        {
            TransactionState::Settled
        } else if transaction.consumed.iter().any(|consumed| {
            nullifier_of
                .get(consumed)
                .is_some_and(|nullifier| nullifiers.contains(nullifier))
        }) {
            TransactionState::Failed
        } else if transaction.state == TransactionState::Proved {
            // The wallet stopped before the pool took it, or the pool took it and the wallet did not see the reply.
            TransactionState::Proved
        } else {
            TransactionState::InPool
        };
        if state != transaction.state {
            match state {
                TransactionState::Settled => changes.settled.push(transaction.id),
                TransactionState::Failed => changes.failed.push(transaction.id),
                TransactionState::Proved | TransactionState::InPool => {}
            }
            transaction.state = state;
            tx.put_transaction(transaction)?;
        }
    }
    let consumed_by = |state: TransactionState| -> BTreeSet<Fr> {
        transactions
            .iter()
            .filter(|transaction| transaction.state == state)
            .flat_map(|transaction: &TransactionRecord| transaction.consumed.iter().copied())
            .collect()
    };
    let is_spent = |commitment: &Fr| {
        nullifier_of
            .get(commitment)
            .is_some_and(|nullifier| nullifiers.contains(nullifier))
    };
    let moved: BTreeSet<Fr> = transactions
        .iter()
        .filter(|transaction| {
            transaction.kind == TransactionKind::Move
                && transaction.state == TransactionState::Settled
        })
        .flat_map(|transaction| transaction.consumed.iter().copied())
        .collect();
    let mut intents = tx.intents()?;
    for intent in &mut intents {
        if intent.state == IntentState::Cancelled {
            continue;
        }
        let filled = resources.iter().any(|record| {
            record.owner == intent.receiver
                && commitments.contains(&record.commitment)
                && fills(&intent.terms, &record.resource)
        });
        let state = if filled {
            IntentState::Settled
        } else if intent.state == IntentState::Void {
            IntentState::Void
        } else if intent.offered.iter().any(|offered| moved.contains(offered)) {
            IntentState::Cancelled
        } else if intent.offered.iter().any(is_spent) {
            IntentState::Void
        } else {
            IntentState::Open
        };
        if state != intent.state {
            match state {
                IntentState::Settled => changes.settled_intents.push(intent.id),
                IntentState::Void => changes.void_intents.push(intent.id),
                IntentState::Cancelled => changes.cancelled_intents.push(intent.id),
                IntentState::Open => {}
            }
            intent.state = state;
            tx.put_intent(intent)?;
        }
    }
    let offered_by = |state: IntentState| {
        intents
            .iter()
            .filter(move |intent| intent.state == state)
            .flat_map(|intent| intent.offered.iter().copied())
    };
    let mut spending = consumed_by(TransactionState::Settled);
    spending.extend(offered_by(IntentState::Settled));
    let mut reserving = consumed_by(TransactionState::InPool);
    reserving.extend(consumed_by(TransactionState::Proved));
    reserving.extend(offered_by(IntentState::Open));
    for record in resources {
        if !commitments.contains(&record.commitment) {
            tx.remove_resource(record.commitment)?;
            continue;
        }
        changes.present.insert(record.commitment);
        let state = if nullifiers.contains(&record.nullifier) {
            if spending.contains(&record.commitment) || record.state == ResourceState::Spent {
                ResourceState::Spent
            } else {
                ResourceState::SpentByOther
            }
        } else if reserving.contains(&record.commitment) {
            ResourceState::Reserved
        } else {
            ResourceState::Unspent
        };
        changes.states.insert(record.commitment, state);
        if state != record.state {
            if state == ResourceState::SpentByOther {
                changes.spent_by_other.push(record.commitment);
            }
            tx.put_resource(&ResourceRecord { state, ..record })?;
        }
    }
    changes.pending = transactions
        .iter()
        .filter(|transaction| transaction.state == TransactionState::InPool)
        .map(|transaction| PendingTransaction {
            id: transaction.id,
            age: next_block.saturating_sub(transaction.sent_at_block),
            expired: now >= transaction.expires_at,
        })
        .collect();
    Ok(changes)
}

/// Whether `resource` is the resource that the terms want: each field but the nonce, which the action of the fill sets.
fn fills(terms: &Terms, resource: &Resource) -> bool {
    resource.logic_ref == terms.want_logic_ref
        && resource.label_ref == terms.want_label_ref
        && resource.value_ref == terms.want_value_ref
        && resource.quantity == terms.want_quantity
        && resource.nullifier_key_commitment == terms.receiver_nullifier_key_commitment
        && !resource.is_ephemeral
        && resource.rand_seed == terms.want_rand_seed
}

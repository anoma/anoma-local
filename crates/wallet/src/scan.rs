//! The scan of the settlement chain for the resources of the wallet (FR-014, FR-015). The wallet reads every event of
//! the AnomaVerifier, keeps the commitment tree and the nullifiers, and finds its resources by trial decryption (D9).
//! The state of each resource, each transaction and each intent comes from the chain: the scan derives it again after
//! each read.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

use anoma_arm::Fr;
use anoma_arm::app_data::{AppData, Blob, DeletionCriterion};
use anoma_arm::resource::{RESOURCE_FIELDS, Resource};
use anoma_discovery::{Discovery, GrumpkinDiscovery};
use anoma_intent::Terms;
use anoma_intent_pool::IntentPool;

use crate::chain::{ChainCursor, ChainReader, ChainUpdate, PayloadKind, ReadError};
use crate::identity::InternalIdentity;
use crate::resolver::KeyStateReader;
use crate::store::{
    IntentState, ResourceOwner, ResourceRecord, ResourceState, StoreTx, TransactionRecord,
    TransactionState, WalletStore,
};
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
    /// Each transaction in the pool, with its age.
    pub pending: Vec<PendingTransaction>,
    /// Whether a reorg made the scan read again from the deployment block.
    pub reorged: bool,
    /// The cursor after the scan.
    pub cursor: Option<ChainCursor>,
}

/// A transaction in the pool that has not settled (data-model, State transitions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingTransaction {
    pub id: u64,
    /// The number of blocks of the settlement chain since the wallet sent it.
    pub age: u64,
    /// Whether its pool entry has expired. The user can then send it again.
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
    /// reorg, it reads again from the deployment block.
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
            let known: BTreeSet<Fr> = tx
                .resources()?
                .iter()
                .map(|record| record.commitment)
                .collect();
            Ok((tx.chain_cursor()?.unwrap_or(start), receivers, known))
        })?;
        let mut report = ScanReport::default();
        loop {
            let update = match self.parts.chain.read(cursor).await {
                Ok(update) => update,
                Err(ReadError::Reorged) => {
                    // The store keeps the hash of no earlier block, so the wallet cannot find the last common block.
                    report.reorged = true;
                    transact(&mut self.store, |tx| {
                        tx.revert_chain_events(start.next_block)?;
                        Ok(tx.set_chain_cursor(&start)?)
                    })?;
                    cursor = start;
                    continue;
                }
                Err(ReadError::Reader(error)) => return Err(Error::chain(error)),
            };
            let found: Vec<ResourceRecord> = discover(&receivers, &update)
                .into_iter()
                .filter(|record| known.insert(record.commitment))
                .collect();
            transact(&mut self.store, |tx| {
                for action in &update.actions {
                    tx.add_chain_events(action.block, &action.commitments, &action.nullifiers)?;
                }
                for record in &found {
                    tx.put_resource(record)?;
                }
                Ok(tx.set_chain_cursor(&update.cursor)?)
            })?;
            report.found.extend(found);
            let done = update.cursor == cursor;
            cursor = update.cursor;
            if done {
                break;
            }
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let changes = transact(&mut self.store, |tx| {
            derive_states(tx, cursor.next_block, now)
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
        report.pending = changes.pending;
        report.cursor = Some(cursor);
        Ok(report)
    }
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
    pending: Vec<PendingTransaction>,
}

/// Derives the state of each transaction, each intent and each resource from the commitments and the nullifiers on
/// chain (data-model, State transitions):
///
/// - A proved transaction or a transaction in the pool settles when its created resources are on chain, and fails when
///   another transaction spends one of its consumed resources first. After a reorg, a settled transaction whose
///   created resources left the chain is in the pool again.
/// - An intent that is not cancelled settles when the wallet holds its filling resource: a resource of its receiver
///   with each field of its terms. Else an open intent becomes void when the nullifier of an offered resource is on
///   chain, and a void intent stays void. After a reorg, a settled intent whose filling resource left the chain is
///   open or void again.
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
        } else if intent.state == IntentState::Void || intent.offered.iter().any(is_spent) {
            IntentState::Void
        } else {
            IntentState::Open
        };
        if state != intent.state {
            match state {
                IntentState::Settled => changes.settled_intents.push(intent.id),
                IntentState::Void => changes.void_intents.push(intent.id),
                IntentState::Open | IntentState::Cancelled => {}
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

//! The restore of the identities and resources from the recovery phrase (data-model.md, Restore; research D7).

use std::collections::BTreeSet;

use alloy::primitives::{B256, Bytes};
use anoma_arm::Fr;
use anoma_intent_pool::IntentPool;

use crate::chain::{ChainCursor, ChainReader, ChainUpdate, ReadError};
use crate::derivation::RecoveryPhrase;
use crate::identity::{InternalIdentity, KeyEvent};
use crate::resolver::{KeyStateReader, check_key_events};
use crate::scan::{Receiver, discover};
use crate::store::{
    IdentityKind, IdentityRecord, KeyEventRecord, KeyEventState, ResourceOwner, ResourceRecord,
    ResourceState, StoreTx, UnpublishedIdentityRecord, WalletStore,
};
use crate::{Error, Stop, Wallet, transact};

/// The number of unused indexes in a row after which a restore stops: of the identities of a phrase, and of the
/// unpublished external identities of a key event (D7).
pub const GAP_LIMIT: u32 = 20;

/// What a restore found and kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RestoreReport {
    /// The restored identities, by index. Empty if no identity of the phrase is in use.
    pub identities: Vec<IdentityRecord>,
    /// The resources of the restored identities, with their states.
    pub resources: Vec<ResourceRecord>,
}

/// An identity of the phrase, with its key events and what the settlement chain holds for it.
struct FoundIdentity {
    identity: IdentityRecord,
    key_events: Vec<KeyEventRecord>,
    unpublished: Vec<UnpublishedIdentityRecord>,
    resources: Vec<ResourceRecord>,
}

impl FoundIdentity {
    /// Whether the identity has an account on the home chain or a resource on the settlement chain (D7).
    fn in_use(&self) -> bool {
        self.identity.has_code || !self.resources.is_empty()
    }
}

impl<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> Wallet<S, K, C, P> {
    /// Restores the identities of the phrase into a store with no identity and no chain data (FR-016, FR-017, FR-018).
    /// For each identity, it reads the key events on the home chain, derives each of them up to the latest sequence
    /// number, and finds the resources of each key event and of its unpublished external identities on the settlement
    /// chain. It stops after `GAP_LIMIT` unpublished external identities in a row with no resource.
    ///
    /// An owner phrase restores its identities from 0. The restore stops after `GAP_LIMIT` identities in a row with no
    /// account and no resource, and keeps the identities up to the last one in use; if none is in use, it keeps
    /// nothing. An issuer phrase restores its one identity, issuer identity 0, with no check of its use. A resource
    /// whose nullifier is on chain before the restore is spent.
    pub async fn restore(
        &mut self,
        phrase: &RecoveryPhrase,
        kind: IdentityKind,
    ) -> Result<RestoreReport, Error> {
        transact(&mut self.store, |tx| check_empty(tx))?;
        let chain = self.read_chain().await?;
        let restored = match kind {
            IdentityKind::Owner => self.find_owner_identities(phrase, &chain).await?,
            // The fee of a mint goes to the solver, so an issuer identity usually has no account and no resource, and
            // the gap check of D7 would skip it.
            IdentityKind::Issuer => vec![self.find_identity(phrase, kind, 0, &chain).await?],
        };
        if restored.is_empty() {
            return Ok(RestoreReport::default());
        }
        let nullifiers: BTreeSet<Fr> = chain
            .actions
            .iter()
            .flat_map(|action| action.nullifiers.iter().copied())
            .collect();
        transact(&mut self.store, |tx| {
            check_empty(tx)?;
            for action in &chain.actions {
                tx.add_chain_events(action.block, &action.commitments, &action.nullifiers)?;
            }
            tx.set_chain_cursor(&chain.cursor)?;
            for found in &restored {
                tx.put_identity(&found.identity)?;
                for key_event in &found.key_events {
                    tx.put_key_event(key_event)?;
                }
                for unpublished in &found.unpublished {
                    tx.put_unpublished_identity(unpublished)?;
                }
                for record in &found.resources {
                    // The wallet has no transaction of the earlier wallet, so it cannot tell who spent the resource.
                    let state = if nullifiers.contains(&record.nullifier) {
                        ResourceState::Spent
                    } else {
                        ResourceState::Unspent
                    };
                    tx.put_resource(&ResourceRecord {
                        state,
                        ..record.clone()
                    })?;
                }
            }
            Ok(())
        })?;
        self.scan().await?;
        let (identities, resources) = transact(&mut self.store, |tx| {
            Ok((tx.identities()?, tx.resources()?))
        })?;
        Ok(RestoreReport {
            identities,
            resources,
        })
    }

    /// The events of the settlement chain from the deployment block. After a reorg, it reads again from the deployment
    /// block.
    async fn read_chain(&self) -> Result<ChainUpdate, Error> {
        let start = ChainCursor::start(self.parts.deployment.deployment_block);
        let empty = ChainUpdate {
            actions: Vec::new(),
            payloads: Vec::new(),
            cursor: start,
            checkpoints: Vec::new(),
        };
        let mut chain = empty.clone();
        loop {
            match self.parts.chain.read(chain.cursor).await {
                Ok(update) => {
                    let done = update.cursor == chain.cursor;
                    chain.actions.extend(update.actions);
                    chain.payloads.extend(update.payloads);
                    chain.checkpoints.extend(update.checkpoints);
                    chain.cursor = update.cursor;
                    if done {
                        return Ok(chain);
                    }
                }
                Err(ReadError::Reorged) => chain = empty.clone(),
                Err(ReadError::Reader(error)) => return Err(Error::chain(error)),
            }
        }
    }

    /// The owner identities of the phrase from 0 up to the last one in use. It stops after `GAP_LIMIT` identities in a
    /// row that are not in use.
    async fn find_owner_identities(
        &self,
        phrase: &RecoveryPhrase,
        chain: &ChainUpdate,
    ) -> Result<Vec<FoundIdentity>, Error> {
        let mut restored = Vec::new();
        let mut unused = Vec::new();
        let mut index = 0;
        while unused.len() < GAP_LIMIT as usize {
            let found = self
                .find_identity(phrase, IdentityKind::Owner, index, chain)
                .await?;
            if found.in_use() {
                restored.append(&mut unused);
                restored.push(found);
            } else {
                unused.push(found);
            }
            index += 1;
        }
        Ok(restored)
    }

    /// Identity `index` of the kind of the phrase: its key events up to the latest one on the home chain, and the
    /// resources of each key event and of its unpublished external identities in `chain`. Each key event on the home
    /// chain must be the one that the phrase derives. The index is also the index of the identity in the wallet.
    async fn find_identity(
        &self,
        phrase: &RecoveryPhrase,
        kind: IdentityKind,
        index: u32,
        chain: &ChainUpdate,
    ) -> Result<FoundIdentity, Error> {
        let (_, inception) = derive_key_event(phrase, kind, index, 0)?;
        let identifier = inception.identifier(&self.parts.home);
        let on_chain = self
            .parts
            .key_states
            .key_events(identifier)
            .await
            .map_err(Error::key_states)?;
        let sequence_number = check_key_events(&self.parts.home, identifier, &on_chain)?
            .map_or(0, |key_state| key_state.sequence_number);
        let mut key_events = Vec::new();
        for (position, sequence_number) in (0..=sequence_number).enumerate() {
            let (internal_identity, key_event) =
                derive_key_event(phrase, kind, index, sequence_number)?;
            let (signature, state) = match on_chain.get(position) {
                Some(signed) if signed.key_event != key_event => {
                    return Err(Error::ForeignKeyEvent {
                        identifier,
                        sequence_number,
                    });
                }
                Some(signed) => (signed.signature.clone(), KeyEventState::OnChain),
                // The inception of an account with no code, as `create_identity` keeps it.
                None => (Bytes::new(), KeyEventState::Signed),
            };
            key_events.push(KeyEventRecord {
                identity: index,
                key_event,
                internal_identity,
                derivation_secret: phrase.derivation_secret(index, sequence_number)?,
                signature,
                state,
            });
        }
        let published: Vec<Receiver> = key_events
            .iter()
            .map(|record| Receiver {
                owner: ResourceOwner {
                    identity: index,
                    sequence_number: record.key_event.sequence_number,
                    unpublished: None,
                },
                internal_identity: record.internal_identity.clone(),
            })
            .collect();
        let mut resources = discover(&published, chain);
        let mut unpublished = Vec::new();
        for record in &key_events {
            let (records, found) = find_unpublished(record, chain)?;
            unpublished.extend(records);
            resources.extend(found);
        }
        Ok(FoundIdentity {
            identity: IdentityRecord {
                index,
                kind,
                identifier,
                inception,
                sequence_number,
                has_code: !on_chain.is_empty(),
            },
            key_events,
            unpublished,
            resources,
        })
    }
}

/// Fails with `StoreNotEmpty` if the store has an identity or chain data.
fn check_empty<T: StoreTx>(tx: &mut T) -> Result<(), Stop<T::Error>> {
    if tx.identities()?.is_empty() && tx.chain_cursor()?.is_none() {
        Ok(())
    } else {
        Err(Stop::Wallet(Error::StoreNotEmpty))
    }
}

/// Key event `sequence_number` of identity `identity` of the kind, and its internal identity. An owner key event
/// commits to the owner key of the next key event. An issuer key event has the owner key of role 5 and a zero next key
/// digest, as `create_issuer` makes it; no key event can follow it, so `check_key_events` gives no later one.
fn derive_key_event(
    phrase: &RecoveryPhrase,
    kind: IdentityKind,
    identity: u32,
    sequence_number: u64,
) -> Result<(InternalIdentity, KeyEvent), Error> {
    let (internal_identity, next_key_digest) = match kind {
        IdentityKind::Owner => {
            let next = phrase.internal_identity(identity, sequence_number + 1)?;
            (
                phrase.internal_identity(identity, sequence_number)?,
                anoma_account::key_digest(next.owner_signing_key().verifying_key()),
            )
        }
        IdentityKind::Issuer => (phrase.issuer_identity(identity)?, B256::ZERO),
    };
    let key_event = KeyEvent::new(
        sequence_number,
        &internal_identity.external_identity(),
        next_key_digest,
    );
    Ok((internal_identity, key_event))
}

/// The unpublished external identities of the key event up to the last one with a resource in `chain`, and their
/// resources. It stops after `GAP_LIMIT` indexes in a row with no resource.
fn find_unpublished(
    key_event: &KeyEventRecord,
    chain: &ChainUpdate,
) -> Result<(Vec<UnpublishedIdentityRecord>, Vec<ResourceRecord>), Error> {
    let sequence_number = key_event.key_event.sequence_number;
    let mut derived = Vec::new();
    let mut resources = Vec::new();
    let mut last_used: Option<u32> = None;
    let mut checked = 0;
    loop {
        let end = last_used.map_or(0, |index| index + 1) + GAP_LIMIT;
        if checked >= end {
            break;
        }
        let mut receivers = Vec::new();
        for index in checked..end {
            let internal_identity = key_event.derivation_secret.unpublished_identity(index)?;
            derived.push(internal_identity.clone());
            receivers.push(Receiver {
                owner: ResourceOwner {
                    identity: key_event.identity,
                    sequence_number,
                    unpublished: Some(index),
                },
                internal_identity,
            });
        }
        let found = discover(&receivers, chain);
        last_used = found
            .iter()
            .filter_map(|record| record.owner.unpublished)
            .max()
            .max(last_used);
        resources.extend(found);
        checked = end;
    }
    let records = (0..)
        .zip(derived)
        .take(last_used.map_or(0, |index| index as usize + 1))
        .map(|(index, internal_identity)| UnpublishedIdentityRecord {
            identity: key_event.identity,
            sequence_number,
            index,
            external_identity: internal_identity.external_identity(),
            intent: None,
        })
        .collect();
    Ok((records, resources))
}

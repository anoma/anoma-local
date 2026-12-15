//! The rotation of the keys of an identity and the moves of the resources of its earlier keys (FR-010, FR-011, FR-012,
//! FR-024). Only the recovery phrase derives the keys of a new key event: the store holds no key of a later key event,
//! so a copy of the store cannot rotate (SC-002).

use std::collections::BTreeMap;

use anoma_account::key_digest;
use anoma_intent_pool::IntentPool;

use crate::chain::ChainReader;
use crate::derivation::RecoveryPhrase;
use crate::identity::{InternalIdentity, KeyEvent, SignedKeyEvent};
use crate::resolver::KeyStateReader;
use crate::store::{
    IdentityKind, IdentityRecord, IntentState, KeyEventRecord, KeyEventState, ResourceState,
    StoreTx, TransactionState, WalletStore,
};
use crate::transaction::{
    Fee, Move, UnmovedReason, UnmovedResource, current_key_event, current_sequence_numbers, kind_of,
};
use crate::{Error, Stop, Wallet, transact};

/// Why the user rotates the keys of an identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RotationReason {
    /// A key may be in the hands of someone else: the moves also take the resources that open intents offer, and the
    /// intents are void.
    Theft,
    /// The open intents stay open, and the moves take only the unspent resources.
    Planned,
}

/// A rotation that the wallet signed and keeps, and the moves that it plans.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rotation {
    /// The new key event, for any party to submit to the home chain.
    pub signed: SignedKeyEvent,
    /// One move for each resource of an earlier key event that the wallet moves; `send_moves` sends them.
    pub moves: Vec<Move>,
    /// The open intents that offer a moved resource. They are void when the pool takes the move.
    pub voided_intents: Vec<u64>,
    /// The resources of earlier key events that the moves do not take.
    pub unmoved: Vec<UnmovedResource>,
}

/// The moves of the resources of the key events before the current one, with the fee policy of each kind.
pub(crate) struct EarlierMoves {
    pub(crate) moves: Vec<Move>,
    pub(crate) voided_intents: Vec<u64>,
    pub(crate) unmoved: Vec<UnmovedResource>,
}

impl<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> Wallet<S, K, C, P> {
    /// Derives key event `n + 1` of the identity from the phrase, signs it with its owner key, and keeps it with its
    /// keys as the current key event (FR-010, FR-011, FR-024, FR-027). The owner key of key event `n + 1` must be the
    /// key to which key event `n` committed, else the wallet writes nothing. The key event carries the inception while
    /// the account has no code. Returns the signed key event and the moves of the resources of the earlier keys.
    pub fn rotate(
        &mut self,
        identity: u32,
        phrase: &RecoveryPhrase,
        reason: RotationReason,
    ) -> Result<Rotation, Error> {
        let (record, current) = transact(&mut self.store, |tx| {
            let record = owner_identity(tx, identity)?;
            let key_events = tx.key_events(identity)?;
            let current = current_key_event(&key_events, identity)?.key_event.clone();
            Ok((record, current))
        })?;
        let sequence_number = current.sequence_number + 1;
        let owner = phrase.internal_identity(identity, sequence_number)?;
        if owner_digest(&owner) != current.next_key_digest {
            return Err(Error::WrongPhrase { identity });
        }
        let key_event = KeyEvent::new(
            sequence_number,
            &owner.external_identity(),
            owner_digest(&phrase.internal_identity(identity, sequence_number + 1)?),
        );
        let signed = SignedKeyEvent::sign(
            self.parts.home.chain_id,
            record.identifier,
            (!record.has_code).then(|| record.inception.clone()),
            key_event.clone(),
            &owner,
        )
        .map_err(|source| Error::Sign { identity, source })?;
        let key_event_record = KeyEventRecord {
            identity,
            key_event,
            internal_identity: owner,
            derivation_secret: phrase.derivation_secret(identity, sequence_number)?,
            signature: signed.signature.clone(),
            state: KeyEventState::Signed,
        };
        let planned = transact(&mut self.store, |tx| {
            tx.put_key_event(&key_event_record)?;
            tx.put_identity(&IdentityRecord {
                sequence_number,
                ..record
            })?;
            plan_earlier_moves(tx, identity, reason == RotationReason::Theft)
        })?;
        Ok(Rotation {
            signed,
            moves: planned.moves,
            voided_intents: planned.voided_intents,
            unmoved: planned.unmoved,
        })
    }
}

/// Plans one move for each unspent resource of a key event of `identity` before its current one, and with
/// `offered_too` also for each resource that an open intent offers. The fee of each move is the fee policy of the kind
/// of its resource; a resource of a kind with no fee policy, or with a quantity not above the fee, is not moved.
pub(crate) fn plan_earlier_moves<T: StoreTx>(
    tx: &T,
    identity: u32,
    offered_too: bool,
) -> Result<EarlierMoves, Stop<T::Error>> {
    let current = current_sequence_numbers(tx)?
        .get(&identity)
        .copied()
        .ok_or(Stop::Wallet(Error::UnknownIdentity { identity }))?;
    let policies: BTreeMap<_, _> = tx
        .fee_policies()?
        .into_iter()
        .map(|policy| (policy.kind, policy.quantity))
        .collect();
    let open_intents: Vec<_> = tx
        .intents()?
        .into_iter()
        .filter(|intent| intent.state == IntentState::Open)
        .collect();
    let in_flight: Vec<_> = tx
        .transactions()?
        .into_iter()
        .filter(|transaction| {
            matches!(
                transaction.state,
                TransactionState::Proved | TransactionState::InPool
            )
        })
        .flat_map(|transaction| transaction.consumed)
        .collect();
    let mut planned = EarlierMoves {
        moves: Vec::new(),
        voided_intents: Vec::new(),
        unmoved: Vec::new(),
    };
    for record in tx.resources()? {
        if record.owner.identity != identity || record.owner.sequence_number >= current {
            continue;
        }
        let offered_by: Vec<u64> = open_intents
            .iter()
            .filter(|intent| intent.offered.contains(&record.commitment))
            .map(|intent| intent.id)
            .collect();
        let movable = match record.state {
            ResourceState::Unspent => true,
            ResourceState::Reserved => {
                offered_too && !offered_by.is_empty() && !in_flight.contains(&record.commitment)
            }
            ResourceState::Spent | ResourceState::SpentByOther => false,
        };
        if !movable {
            continue;
        }
        let kind = kind_of(&record.resource);
        let fee = match policies.get(&kind) {
            None => Err(UnmovedReason::NoFeePolicy),
            Some(&fee) if fee >= record.resource.quantity => {
                Err(UnmovedReason::FeeNotBelowQuantity { fee })
            }
            Some(&fee) => Ok(fee),
        };
        let quantity = match fee {
            Ok(quantity) => quantity,
            Err(reason) => {
                planned.unmoved.push(UnmovedResource {
                    commitment: record.commitment,
                    kind,
                    reason,
                });
                continue;
            }
        };
        planned.moves.push(Move {
            consumed: vec![record.commitment],
            fee: Fee { kind, quantity },
        });
        for intent in offered_by {
            if !planned.voided_intents.contains(&intent) {
                planned.voided_intents.push(intent);
            }
        }
    }
    planned.voided_intents.sort_unstable();
    Ok(planned)
}

/// The owner identity with the index: `UnknownIdentity` if the wallet has none, `IssuerCannotRotate` for an issuer.
fn owner_identity<T: StoreTx>(tx: &T, identity: u32) -> Result<IdentityRecord, Stop<T::Error>> {
    let record = tx
        .identities()?
        .into_iter()
        .find(|record| record.index == identity)
        .ok_or(Stop::Wallet(Error::UnknownIdentity { identity }))?;
    if record.kind == IdentityKind::Issuer {
        return Err(Stop::Wallet(Error::IssuerCannotRotate { identity }));
    }
    Ok(record)
}

/// The digest of the owner key, to which the key event before it commits.
fn owner_digest(internal_identity: &InternalIdentity) -> alloy::primitives::B256 {
    key_digest(internal_identity.owner_signing_key().verifying_key())
}

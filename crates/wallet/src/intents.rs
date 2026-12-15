//! The intents of the wallet (FR-009, FR-025). Each intent binds a new unpublished external identity of the current
//! key event in its terms and its payload, so that no public data and no solver links it to the identifier. The
//! device proves the action that gives up the offered resources for the intent; the solver fills it.

use std::collections::BTreeMap;
use std::sync::Arc;

use alloy::primitives::U256;
use anoma_arm::Fr;
use anoma_arm::Scalar;
use anoma_arm::action::MAX_RESOURCES;
use anoma_arm::app_data::{AppData, DeletionCriterion};
use anoma_arm::resource::{NullifierKey, Resource};
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinPublicKeys};
use anoma_intent::{IntentLogic, IntentPayload, Offer, Terms};
use anoma_intent_pool::{IntentPool, Submission};
use anoma_prover::action::{self, ActionWitness, ProvedAction, ResourceWitness};
use anoma_prover::circuit_prover::CircuitProver;
use anoma_token::TokenLogic;
use ark_ff::UniformRand;
use rand_core::OsRng;

use crate::chain::ChainReader;
use crate::identity::{ExternalIdentity, InternalIdentity};
use crate::resolver::KeyStateReader;
use crate::store::{
    IntentRecord, IntentState, ResourceOwner, ResourceState, StoreTx, UnpublishedIdentityRecord,
    WalletStore,
};
use crate::transaction::{
    Fee, Forward, Move, SentMove, Spend, current_key_event, key_events, kind_of, plan_move, select,
    set_states, spends, token,
};
use crate::{Error, Stop, TokenKind, Wallet, transact};

/// A quantity of one kind of token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tokens {
    pub kind: TokenKind,
    pub quantity: u128,
}

/// An intent that the wallet put in the intent pool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreatedIntent<I> {
    /// The ID of the intent in the wallet store.
    pub intent: u64,
    /// The ID of the intent in the intent pool.
    pub pool_id: I,
    /// The unpublished external identity that the terms bind, and that gets the change.
    pub receiver: ResourceOwner,
    /// The commitments of the offered resources.
    pub offered: Vec<Fr>,
}

/// An intent that the device proved: its actions, and its payload for the solver.
struct ProvedIntent {
    actions: Vec<ProvedAction>,
    payload: IntentPayload<GrumpkinPublicKeys>,
}

impl<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> Wallet<S, K, C, P> {
    /// Creates an intent of identity `from` that gives up `offer` for `want`, and puts it in the intent pool (FR-009,
    /// FR-025). The terms and the payload bind the next unpublished external identity of the current key event, which
    /// also gets the change. The intent consumes the unspent resources of `from` with the largest quantities first,
    /// or, with `alternative_to`, the offered resources of that open intent: the first of the two that settles voids
    /// the other. The offered resources are reserved while the intent is open. The solver keeps what the offer gives
    /// beyond what the matched intents want.
    pub async fn create_intent(
        &mut self,
        from: u32,
        offer: Tokens,
        want: Tokens,
        alternative_to: Option<u64>,
    ) -> Result<CreatedIntent<P::SubmissionId>, Error> {
        let plan = transact(&mut self.store, |tx| {
            plan_intent(tx, from, offer, alternative_to)
        })?;
        let needed = plan.spends.len() + 1 + usize::from(plan.change > 0);
        if needed > MAX_RESOURCES {
            return Err(Error::TooManyResources {
                needed,
                max: MAX_RESOURCES,
            });
        }
        let external_identity = plan.receiver_keys.external_identity();
        let proved = prove_intent(
            self.parts.prover.as_ref(),
            &plan.spends,
            offer,
            want,
            plan.change,
            &external_identity,
            &self.parts.solver,
        )?;
        let offered: Vec<Fr> = plan
            .spends
            .iter()
            .map(|spend| spend.resource.commitment())
            .collect();
        let mut record = transact(&mut self.store, |tx| {
            let record = IntentRecord {
                id: tx
                    .intents()?
                    .iter()
                    .map(|intent| intent.id.saturating_add(1))
                    .max()
                    .unwrap_or(0),
                terms: proved.payload.terms,
                receiver: plan.receiver,
                offered: offered.clone(),
                state: IntentState::Open,
            };
            tx.put_unpublished_identity(&UnpublishedIdentityRecord {
                identity: plan.receiver.identity,
                sequence_number: plan.receiver.sequence_number,
                index: plan.index,
                external_identity,
                intent: Some(record.id),
            })?;
            tx.put_intent(&record)?;
            set_states(tx, &offered, ResourceState::Reserved)?;
            Ok(record)
        })?;
        let submitted = self
            .parts
            .pool
            .submit(&Submission::new(proved.actions))
            .await;
        if submitted.is_err() {
            // The unpublished external identity stays taken: the pool may hold the intent after all.
            record.state = IntentState::Void;
            transact(&mut self.store, |tx| {
                tx.put_intent(&record)?;
                let still_offered: Vec<Fr> = tx
                    .intents()?
                    .iter()
                    .filter(|intent| intent.state == IntentState::Open)
                    .flat_map(|intent| intent.offered.iter().copied())
                    .collect();
                let freed: Vec<Fr> = offered
                    .iter()
                    .copied()
                    .filter(|commitment| !still_offered.contains(commitment))
                    .collect();
                set_states(tx, &freed, ResourceState::Unspent)
            })?;
        }
        Ok(CreatedIntent {
            intent: record.id,
            pool_id: submitted.map_err(Error::pool)?.id,
            receiver: plan.receiver,
            offered,
        })
    }

    /// Sends a move of the offered resources of the open intent to the published external identity of the current key
    /// event, with the fee in the kind of the offer (FR-012). A solver can fill the intent until the move settles; the
    /// scan then sets the intent cancelled.
    pub async fn cancel_intent(
        &mut self,
        intent: u64,
        fee: u128,
    ) -> Result<SentMove<P::SubmissionId>, Error> {
        let (planned, plan) = transact(&mut self.store, |tx| {
            let record = tx
                .intents()?
                .into_iter()
                .find(|record| record.id == intent)
                .ok_or(Stop::Wallet(Error::UnknownIntent { intent }))?;
            if record.state != IntentState::Open {
                return Err(Stop::Wallet(Error::IntentNotOpen { intent }));
            }
            let &first = record
                .offered
                .first()
                .ok_or(Stop::Wallet(Error::EmptyMove))?;
            let kind = tx
                .resources()?
                .iter()
                .find(|resource| resource.commitment == first)
                .map(|resource| kind_of(&resource.resource))
                .ok_or(Stop::Wallet(Error::UnknownResource { commitment: first }))?;
            let planned = Move {
                consumed: record.offered,
                fee: Fee {
                    kind,
                    quantity: fee,
                },
            };
            let plan = plan_move(tx, &planned)?;
            Ok((planned, plan))
        })?;
        self.send_move(&planned, &plan).await
    }

    /// The intents of the wallet, by ID.
    pub fn intents(&mut self) -> Result<Vec<IntentRecord>, Error> {
        transact(&mut self.store, |tx| Ok(tx.intents()?))
    }
}

/// The resources that an intent consumes, its change, and the unpublished external identity that it binds.
struct IntentPlan {
    spends: Vec<Spend>,
    change: u128,
    receiver: ResourceOwner,
    /// The index of the unpublished external identity of the receiver.
    index: u32,
    receiver_keys: InternalIdentity,
}

/// Selects the resources of the offer, and takes the next unpublished external identity of the current key event of
/// `from`.
fn plan_intent<T: StoreTx>(
    tx: &mut T,
    from: u32,
    offer: Tokens,
    alternative_to: Option<u64>,
) -> Result<IntentPlan, Stop<T::Error>> {
    let key_events = key_events(tx, from)?;
    let key_event = current_key_event(&key_events, from)?;
    let sequence_number = key_event.key_event.sequence_number;
    let index = tx
        .unpublished_identities(from, sequence_number)?
        .iter()
        .map(|unpublished| unpublished.index.saturating_add(1))
        .max()
        .unwrap_or(0);
    let receiver_keys = key_event
        .derivation_secret
        .unpublished_identity(index)
        .map_err(|error| Stop::Wallet(error.into()))?;
    let resources = tx.resources()?;
    let candidates = match alternative_to {
        None => resources
            .into_iter()
            .filter(|record| {
                record.owner.identity == from && record.state == ResourceState::Unspent
            })
            .collect(),
        Some(intent) => {
            let other = tx
                .intents()?
                .into_iter()
                .find(|record| record.id == intent)
                .ok_or(Stop::Wallet(Error::UnknownIntent { intent }))?;
            if other.state != IntentState::Open {
                return Err(Stop::Wallet(Error::IntentNotOpen { intent }));
            }
            resources
                .into_iter()
                .filter(|record| {
                    record.owner.identity == from && other.offered.contains(&record.commitment)
                })
                .collect()
        }
    };
    let needs = BTreeMap::from([(offer.kind, U256::from(offer.quantity))]);
    let (selected, change) = select(candidates, &needs).map_err(Stop::Wallet)?;
    Ok(IntentPlan {
        spends: spends(tx, &key_events, &selected)?,
        change: change.get(&offer.kind).copied().unwrap_or(0),
        receiver: ResourceOwner {
            identity: from,
            sequence_number,
            unpublished: Some(index),
        },
        index,
        receiver_keys,
    })
}

/// Proves on the device the action that consumes the spends and creates the intent and the change, in this order. The
/// terms want `want` for `receiver`, and the payload for `solver` gives up `offer`; the change is the rest of the
/// spends, for `receiver`.
fn prove_intent(
    prover: &(dyn CircuitProver + Send + Sync),
    spends: &[Spend],
    offer: Tokens,
    want: Tokens,
    change: u128,
    receiver: &ExternalIdentity,
    solver: &GrumpkinPublicKeys,
) -> Result<ProvedIntent, Error> {
    let intent_logic_ref = prover
        .verification_key(anoma_intent::CIRCUIT)
        .map_err(Error::prover)?
        .hash;
    let terms = Terms {
        want_logic_ref: want.kind.logic_ref,
        want_label_ref: want.kind.label_ref,
        want_value_ref: receiver.owner_key_hash(),
        want_quantity: want.quantity,
        receiver_nullifier_key_commitment: receiver.nullifier_key_commitment,
        want_rand_seed: Fr::rand(&mut OsRng),
    };
    let intent_key = NullifierKey(Fr::rand(&mut OsRng));
    let intent = terms.intent(
        intent_logic_ref,
        intent_key,
        Fr::from(0u64),
        Fr::rand(&mut OsRng),
    );
    let mut created = vec![ResourceWitness::created(
        intent,
        Arc::new(IntentLogic { terms }),
    )];
    if change > 0 {
        created.push(ResourceWitness::created(
            token(offer.kind, change, receiver),
            Arc::new(TokenLogic::default()),
        ));
    }
    let rcv = Scalar::rand(&mut OsRng);
    let mut witness = ActionWitness::new(
        spends.iter().map(Spend::witness).chain(created).collect(),
        rcv,
    )
    .map_err(Error::prover)?;
    let intent: Resource = witness
        .created()
        .next()
        .map(|created| created.resource)
        .ok_or(Error::NoCreatedResource)?;
    let payload = IntentPayload {
        nonce: intent.nonce,
        rand_seed: intent.rand_seed,
        nullifier_key: intent_key,
        terms,
        offer: Offer {
            logic_ref: offer.kind.logic_ref,
            label_ref: offer.kind.label_ref,
            quantity: offer.quantity,
        },
        fee: None,
        rcv_total: rcv,
        receiver: receiver.grumpkin_public_keys(),
    };
    for (index, created) in witness.created_mut().enumerate() {
        created.app_data = if index == 0 {
            solver_app_data(&payload, solver)?
        } else {
            GrumpkinDiscovery
                .app_data(
                    &receiver.grumpkin_public_keys(),
                    &created.resource.to_fields(),
                    DeletionCriterion::Never,
                )
                .map_err(Error::discovery)?
        };
    }
    let partial = action::prove(&Forward(prover), &witness).map_err(Error::prover)?;
    Ok(ProvedIntent {
        actions: partial.actions,
        payload,
    })
}

/// The app data of the intent: the payload, encrypted to the solver. Its blobs have the deletion criterion
/// `Immediately`, so that the verifier emits no event for them.
fn solver_app_data(
    payload: &IntentPayload<GrumpkinPublicKeys>,
    solver: &GrumpkinPublicKeys,
) -> Result<AppData, Error> {
    GrumpkinDiscovery
        .app_data(solver, &payload.to_fields(), DeletionCriterion::Immediately)
        .map_err(Error::discovery)
}

//! A solver of intents. It finds the intents whose payloads are for its keys and the partial transactions whose fee
//! payloads are for its keys, checks their payloads and proofs, chooses with its matcher the ones that balance
//! together, and proves the actions that fill the intents and that create the surplus, which holds the fees, for the
//! external identity that the caller gives. The result is a balanced partial transaction, which the caller proves and
//! sends.

pub mod cp_sat;
pub mod matching;

use std::collections::BTreeSet;
use std::sync::Arc;

use anoma_arm::app_data::{AppData, DeletionCriterion};
use anoma_arm::resource::{NullifierKey, Resource};
use anoma_arm::{Fr, Scalar};
use anoma_discovery::Discovery;
use anoma_intent::{FeePayload, IntentPayload, Mismatch};
use anoma_intent_pool::{MinimumFee, PooledSubmission, SubmissionType};
use anoma_prover::PartialTransaction;
use anoma_prover::action::{self, ActionWitness, ProvedAction};
use anoma_prover::circuit_prover::{CircuitError, CircuitProver, VerificationKey};
use anoma_prover::resource_logic::ResourceLogic;
use ark_ff::UniformRand;
use rand_core::OsRng;

use crate::matching::{KindRef, Matcher, Order};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the matcher fails: {0}")]
    Matcher(Box<dyn std::error::Error + Send + Sync>),
    #[error(transparent)]
    Circuit(#[from] CircuitError),
    #[error(transparent)]
    Prove(#[from] anoma_prover::Error),
    #[error("cannot make the app data of a created resource: {0}")]
    Discovery(Box<dyn std::error::Error + Send + Sync>),
}

/// A solver: its discovery scheme and its secret keys in it, its matcher, the owner of its surplus, the logic of the
/// tokens that it trades, and its minimum fees.
pub struct Solver<D: Discovery, M> {
    pub discovery: D,
    /// The secret keys of the current key event of the identity of the solver.
    pub secret_keys: D::SecretKeys,
    /// The secret keys of the earlier key events of the identity, which the solver also tries (D7).
    pub earlier_keys: Vec<D::SecretKeys>,
    /// The open keys (D5), which the solver tries next to its own keys; `None` turns them off.
    pub open_keys: Option<D::SecretKeys>,
    pub matcher: M,
    pub surplus_owner: SurplusOwner<D::PublicKeys>,
    /// The only logic of the solver: it skips the submissions with another logic ref.
    pub token_logic: Arc<dyn ResourceLogic>,
    /// The smallest fee for each type of submission and kind, at most one entry for each pair. The solver skips each
    /// submission of a type and kind with no entry.
    pub minimum_fees: Vec<MinimumFee>,
}

/// The external identity for which the solver creates its surplus, which holds the fees: the key hash of its owner key,
/// which the token logic takes as the value ref, its nullifier key commitment, and its discovery public keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurplusOwner<K> {
    pub owner_key_hash: Fr,
    pub nullifier_key_commitment: Fr,
    pub public_keys: K,
}

/// What the solver does with the submissions. A submission that it neither fills nor skips balances with no other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Solution {
    /// The balanced partial transaction; `None` if the solver fills no submission.
    pub partial: Option<PartialTransaction>,
    /// The blob hashes of the filled submissions, in the order of the submissions.
    pub filled: Vec<[u8; 32]>,
    /// The blob hash of each skipped submission and the reason, in the order of the submissions.
    pub skipped: Vec<([u8; 32], SkipReason)>,
}

/// Why the solver skips a submission. No reason holds a key, so the caller can log it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// A nullifier of the actions is in the set of spent nullifiers.
    Spent,
    /// No payload of the submission is for the keys of the solver.
    NoPayload,
    /// The payload has this logic ref, which is not the logic of the solver.
    Logic(Fr),
    /// The payload does not describe the actions.
    Mismatch(Mismatch),
    /// A proof of the actions does not verify, which makes the proof of the whole settlement fail.
    Proof,
    /// A nullifier of the actions repeats in them or in an earlier submission, which makes the contract revert the
    /// whole transaction.
    RepeatedNullifier,
    /// The solver states no minimum fee for this type of submission and the kind of its fee.
    NoMinimumFee(SubmissionType, KindRef),
    /// The fee is below the minimum fee of the solver for this type of submission and the kind of the fee.
    BelowMinimumFee(SubmissionType, KindRef),
}

/// A submission that the solver can fill: the orders that its matcher fills together, the payload of an intent, and
/// the actions as the payload checked them.
struct Candidate<A> {
    /// The order of an intent and the order of its explicit fee, or the order of the fee of a partial transaction.
    orders: Vec<Order>,
    /// The payload of an intent, which the solver fills; `None` for a partial transaction that leaves a fee.
    intent: Option<IntentPayload<A>>,
    partial: PartialTransaction,
}

impl<D: Discovery, M: Matcher> Solver<D, M> {
    /// Fills the most of the submissions that balance together, and skips each submission with a nullifier in `spent`.
    /// Its actions of ephemeral resources show `commitment_tree_root`, a recent root of the chain.
    pub fn solve<Id>(
        &self,
        prover: &impl CircuitProver,
        submissions: &[PooledSubmission<Id>],
        commitment_tree_root: Fr,
        spent: &BTreeSet<Fr>,
    ) -> Result<Solution, Error> {
        let logic_keys = self.logic_keys(prover)?;
        let mut nullifiers = BTreeSet::new();
        let mut candidates = Vec::new();
        let mut skipped = Vec::new();
        for pooled in submissions {
            let blob_hash = pooled.submission.blob_hash();
            match self.accept(
                prover,
                &logic_keys,
                &pooled.submission.actions,
                spent,
                &mut nullifiers,
            ) {
                Ok(candidate) => candidates.push((blob_hash, candidate)),
                Err(reason) => skipped.push((blob_hash, reason)),
            }
        }
        let orders: Vec<Vec<Order>> = candidates
            .iter()
            .map(|(_, candidate)| candidate.orders.clone())
            .collect();
        let matching = self
            .matcher
            .choose(&orders)
            .map_err(|error| Error::Matcher(Box::new(error)))?;
        if matching.chosen.is_empty() {
            return Ok(Solution {
                partial: None,
                filled: Vec::new(),
                skipped,
            });
        }

        let intent_logic_ref = logic_keys[1].hash;
        let mut witnesses = Vec::new();
        for &index in &matching.chosen {
            if let Some(payload) = &candidates[index].1.intent {
                witnesses.push(self.fill(payload, intent_logic_ref, commitment_tree_root)?);
            }
        }
        for (&kind, &quantity) in &matching.surplus {
            witnesses.push(self.take_surplus(kind, quantity, commitment_tree_root)?);
        }
        let mut partial = PartialTransaction {
            actions: Vec::new(),
            rcv_total: Scalar::from(0u64),
        };
        for witness in &witnesses {
            partial = partial.compose(action::prove(prover, witness)?);
        }

        let mut filled = Vec::new();
        for (index, (blob_hash, candidate)) in candidates.into_iter().enumerate() {
            if matching.chosen.contains(&index) {
                partial = partial.compose(candidate.partial);
                filled.push(blob_hash);
            }
        }
        Ok(Solution {
            partial: Some(partial),
            filled,
            skipped,
        })
    }

    /// The verification keys of the logics that the solver fills: the token logic, then the intent logic.
    pub fn logic_keys(&self, prover: &impl CircuitProver) -> Result<[VerificationKey; 2], Error> {
        Ok([
            prover.verification_key(self.token_logic.circuit())?,
            prover.verification_key(anoma_intent::CIRCUIT)?,
        ])
    }

    /// The candidate of the actions of a submission, if their nullifiers are not in `spent` or in `seen`, a payload for
    /// the keys of the solver describes them, and their proofs verify; then it adds their nullifiers to `seen`.
    fn accept(
        &self,
        prover: &impl CircuitProver,
        logic_keys: &[VerificationKey; 2],
        actions: &[ProvedAction],
        spent: &BTreeSet<Fr>,
        seen: &mut BTreeSet<Fr>,
    ) -> Result<Candidate<D::PublicKeys>, SkipReason> {
        let nullifiers: Vec<Fr> = actions
            .iter()
            .flat_map(|proved| proved.action.nullifiers())
            .collect();
        if nullifiers.iter().any(|nullifier| spent.contains(nullifier)) {
            return Err(SkipReason::Spent);
        }
        let candidate = self.candidate(actions, logic_keys[0].hash, logic_keys[1].hash)?;
        if !actions
            .iter()
            .all(|proved| proved.verify(prover, logic_keys).is_ok())
        {
            return Err(SkipReason::Proof);
        }
        if !has_fresh_nullifiers(&nullifiers, seen) {
            return Err(SkipReason::RepeatedNullifier);
        }
        Ok(candidate)
    }

    /// The candidate of the actions with the first payload for the keys of the solver, of its earlier key events or for
    /// the open keys that describes them: the intent payloads first, then the fee payloads. If no payload describes them, the reason is that
    /// of the first payload.
    fn candidate(
        &self,
        actions: &[ProvedAction],
        token_logic_ref: Fr,
        intent_logic_ref: Fr,
    ) -> Result<Candidate<D::PublicKeys>, SkipReason> {
        let plaintexts: Vec<Vec<Fr>> = actions
            .iter()
            .flat_map(|proved| &proved.action.resources)
            .filter(|resource| !resource.is_consumed)
            .flat_map(|resource| {
                std::iter::once(&self.secret_keys)
                    .chain(&self.earlier_keys)
                    .chain(&self.open_keys)
                    .filter_map(|keys| self.discovery.discover(&resource.app_data, keys))
                    .flatten()
            })
            .collect();
        let intents = plaintexts
            .iter()
            .filter_map(|fields| IntentPayload::<D::PublicKeys>::from_fields(fields).ok())
            .map(|payload| {
                intent_candidate(
                    payload,
                    actions,
                    token_logic_ref,
                    intent_logic_ref,
                    &self.minimum_fees,
                )
            });
        let fees = plaintexts
            .iter()
            .filter_map(|fields| FeePayload::from_fields(fields).ok())
            .map(|fee| fee_candidate(&fee, actions, token_logic_ref, &self.minimum_fees));
        let mut first_reason = None;
        for result in intents.chain(fees) {
            match result {
                Ok(candidate) => return Ok(candidate),
                Err(reason) => {
                    first_reason.get_or_insert(reason);
                }
            }
        }
        Err(first_reason.unwrap_or(SkipReason::NoPayload))
    }

    /// The action that consumes the intent and creates the resource of its terms for its receiver.
    fn fill(
        &self,
        payload: &IntentPayload<D::PublicKeys>,
        intent_logic_ref: Fr,
        commitment_tree_root: Fr,
    ) -> Result<ActionWitness, Error> {
        let mut witness = anoma_intent::fill(
            &payload.intent(intent_logic_ref),
            payload.nullifier_key,
            &payload.terms,
            Arc::clone(&self.token_logic),
            commitment_tree_root,
            Scalar::rand(&mut OsRng),
        )?;
        for created in witness.created_mut() {
            created.app_data = self.app_data(&payload.receiver, &created.resource)?;
        }
        Ok(witness)
    }

    /// The action that creates the surplus of a kind for the surplus owner from an ephemeral resource of quantity 0.
    fn take_surplus(
        &self,
        kind: KindRef,
        quantity: u128,
        commitment_tree_root: Fr,
    ) -> Result<ActionWitness, Error> {
        let created = Resource {
            logic_ref: kind.logic_ref,
            label_ref: kind.label_ref,
            value_ref: self.surplus_owner.owner_key_hash,
            quantity,
            nonce: Fr::from(0u64),
            nullifier_key_commitment: self.surplus_owner.nullifier_key_commitment,
            is_ephemeral: false,
            rand_seed: Fr::rand(&mut OsRng),
        };
        let mut witness = ActionWitness::from_ephemeral(
            created,
            0,
            NullifierKey(Fr::rand(&mut OsRng)),
            Arc::clone(&self.token_logic),
            commitment_tree_root,
            Scalar::rand(&mut OsRng),
        )?;
        for created in witness.created_mut() {
            created.app_data = self.app_data(&self.surplus_owner.public_keys, &created.resource)?;
        }
        Ok(witness)
    }

    /// The app data that makes `created` discoverable for the receiver of `public_keys`, with its plaintext in events
    /// of the verifier, where the scan of the receiver finds it.
    fn app_data(&self, public_keys: &D::PublicKeys, created: &Resource) -> Result<AppData, Error> {
        self.discovery
            .app_data(public_keys, &created.to_fields(), DeletionCriterion::Never)
            .map_err(|error| Error::Discovery(Box::new(error)))
    }
}

/// The candidate of an intent payload whose logic refs are all `token_logic_ref`, that describes the actions, and whose
/// fee reaches the minimum fee for intents of its kind. An intent with no explicit fee leaves 0 of the kind of its offer.
fn intent_candidate<A>(
    payload: IntentPayload<A>,
    actions: &[ProvedAction],
    token_logic_ref: Fr,
    intent_logic_ref: Fr,
    minimum_fees: &[MinimumFee],
) -> Result<Candidate<A>, SkipReason> {
    if let Some(other) = [payload.offer.logic_ref, payload.terms.want_logic_ref]
        .into_iter()
        .chain(payload.fee.map(|fee| fee.logic_ref))
        .find(|&logic_ref| logic_ref != token_logic_ref)
    {
        return Err(SkipReason::Logic(other));
    }
    let partial = payload
        .check(actions, intent_logic_ref)
        .map_err(SkipReason::Mismatch)?;
    let (fee_kind, fee_quantity) = match payload.fee {
        Some(fee) => (
            KindRef {
                logic_ref: fee.logic_ref,
                label_ref: fee.label_ref,
            },
            fee.quantity.get(),
        ),
        None => (
            KindRef {
                logic_ref: payload.offer.logic_ref,
                label_ref: payload.offer.label_ref,
            },
            0,
        ),
    };
    check_minimum_fee(minimum_fees, SubmissionType::Intent, fee_kind, fee_quantity)?;
    let mut orders = vec![order(&payload)];
    orders.extend(payload.fee.map(|fee| {
        fee_order(
            KindRef {
                logic_ref: fee.logic_ref,
                label_ref: fee.label_ref,
            },
            fee.quantity.get(),
        )
    }));
    Ok(Candidate {
        orders,
        intent: Some(payload),
        partial,
    })
}

/// The candidate of a fee payload of `token_logic_ref` that describes the actions, and whose fee reaches the minimum
/// fee for fees of its kind.
fn fee_candidate<A>(
    fee: &FeePayload,
    actions: &[ProvedAction],
    token_logic_ref: Fr,
    minimum_fees: &[MinimumFee],
) -> Result<Candidate<A>, SkipReason> {
    if fee.logic_ref != token_logic_ref {
        return Err(SkipReason::Logic(fee.logic_ref));
    }
    let partial = fee.check(actions).map_err(SkipReason::Mismatch)?;
    let kind = KindRef {
        logic_ref: fee.logic_ref,
        label_ref: fee.label_ref,
    };
    check_minimum_fee(minimum_fees, SubmissionType::Fee, kind, fee.quantity)?;
    Ok(Candidate {
        orders: vec![fee_order(kind, fee.quantity)],
        intent: None,
        partial,
    })
}

/// Whether `quantity` of `kind` reaches the minimum fee for submissions of `submission_type`.
fn check_minimum_fee(
    minimum_fees: &[MinimumFee],
    submission_type: SubmissionType,
    kind: KindRef,
    quantity: u128,
) -> Result<(), SkipReason> {
    let minimum = minimum_fees
        .iter()
        .find(|minimum| {
            minimum.submission_type == submission_type
                && minimum.logic_ref == kind.logic_ref
                && minimum.label_ref == kind.label_ref
        })
        .ok_or(SkipReason::NoMinimumFee(submission_type, kind))?;
    if quantity < minimum.quantity {
        return Err(SkipReason::BelowMinimumFee(submission_type, kind));
    }
    Ok(())
}

/// Whether no nullifier repeats, in `nullifiers` or in `seen`; then it adds them to `seen`.
fn has_fresh_nullifiers(nullifiers: &[Fr], seen: &mut BTreeSet<Fr>) -> bool {
    let mut own = BTreeSet::new();
    let fresh = nullifiers
        .iter()
        .all(|&nullifier| !seen.contains(&nullifier) && own.insert(nullifier));
    if fresh {
        seen.append(&mut own);
    }
    fresh
}

/// The order of an intent: it gives the offer and wants the terms.
fn order<A>(payload: &IntentPayload<A>) -> Order {
    Order {
        give: KindRef {
            logic_ref: payload.offer.logic_ref,
            label_ref: payload.offer.label_ref,
        },
        give_quantity: payload.offer.quantity,
        want: KindRef {
            logic_ref: payload.terms.want_logic_ref,
            label_ref: payload.terms.want_label_ref,
        },
        want_quantity: payload.terms.want_quantity,
    }
}

/// The order of a fee: it gives the fee and wants zero of the same kind, so the constraint of each kind accepts it, and
/// the fee goes to the surplus (D4, and D8 of spec 001).
fn fee_order(kind: KindRef, quantity: u128) -> Order {
    Order {
        give: kind,
        give_quantity: quantity,
        want: kind,
        want_quantity: 0,
    }
}

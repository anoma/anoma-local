//! The transfers and moves of the wallet, as partial transactions that leave a fee (D8). The device makes only the leaf
//! proofs of each action: the compliance proof and the logic proofs. The solver makes the step, root and wrap proofs
//! (constitution IV).

use std::collections::BTreeMap;
use std::sync::Arc;

use alloy::primitives::U256;
use anoma_arm::belt::MembershipPath;
use anoma_arm::resource::Resource;
use anoma_arm::{Fr, Scalar};
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinPublicKeys};
use anoma_intent::FeePayload;
use anoma_intent_pool::IntentPool;
use anoma_prover::action::{self, ActionWitness, Membership, ProvedAction, ResourceWitness};
use anoma_prover::circuit_prover::{
    CircuitError, CircuitInputs, CircuitProver, Proof, Target, VerificationKey,
};
use anoma_prover::resource_logic::ResourceLogic;
use anoma_token::TokenLogic;
use ark_ff::UniformRand;
use rand_core::OsRng;

use crate::chain::ChainReader;
use crate::identity::InternalIdentity;
use crate::resolver::KeyStateReader;
use crate::store::WalletStore;
use crate::{Error, TokenKind, Wallet};

/// A token of the wallet that a partial transaction consumes, and what opens it.
#[derive(Clone, Debug)]
pub struct Spend {
    pub resource: Resource,
    /// The keys of the external identity that owns the token: its owner key signs the action, and its nullifier key
    /// opens the token.
    pub owner: InternalIdentity,
    /// The path of the commitment of the token in the commitment tree.
    pub path: MembershipPath,
}

/// A token that a partial transaction creates, and the public keys with which its receiver finds it.
#[derive(Clone, Copy, Debug)]
pub struct Output {
    pub resource: Resource,
    pub receiver: GrumpkinPublicKeys,
}

/// The kind and the quantity of the fee that a partial transaction leaves for the solver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fee {
    pub kind: TokenKind,
    pub quantity: u128,
}

/// A partial transaction that the device proved, and that leaves a fee.
#[derive(Clone, Debug)]
pub struct PartialWithFee {
    /// The actions with their leaf proofs, as the pool gets them.
    pub actions: Vec<ProvedAction>,
    /// The fee payload that the first created resource carries for the solver.
    pub fee: FeePayload,
    /// The created resources with the nonces of the action, in the order of the outputs.
    pub created: Vec<Resource>,
    /// The nullifiers of the consumed resources, in the order of the spends.
    pub nullifiers: Vec<Fr>,
}

/// Proves on the device one action that consumes the spends and creates the outputs, in this order. The quantity of
/// each kind that the spends consume must be the quantity that the outputs create, plus the fee for the kind of the
/// fee. Each created resource carries a discovery payload for its receiver, and the first also carries the fee payload
/// for `solver`.
pub fn prove_with_fee(
    prover: &(dyn CircuitProver + Send + Sync),
    spends: &[Spend],
    outputs: &[Output],
    fee: Fee,
    solver: &GrumpkinPublicKeys,
) -> Result<PartialWithFee, Error> {
    check_balance(spends, outputs, fee)?;
    if outputs.is_empty() {
        return Err(Error::NoCreatedResource);
    }
    let rcv = Scalar::rand(&mut OsRng);
    let created_logic: Arc<dyn ResourceLogic> = Arc::new(TokenLogic::default());
    let resources =
        spends
            .iter()
            .map(|spend| {
                let logic: Arc<dyn ResourceLogic> = Arc::new(TokenLogic {
                    signer: Some(Arc::new(spend.owner.owner_signing_key().clone())),
                });
                ResourceWitness::consumed(
                    spend.resource,
                    logic,
                    spend.owner.nullifier_key(),
                    Membership::Persistent(spend.path.clone()),
                )
            })
            .chain(outputs.iter().map(|output| {
                ResourceWitness::created(output.resource, Arc::clone(&created_logic))
            }))
            .collect();
    let mut witness = ActionWitness::new(resources, rcv).map_err(Error::prover)?;
    let payload = FeePayload {
        logic_ref: fee.kind.logic_ref,
        label_ref: fee.kind.label_ref,
        quantity: fee.quantity,
        rcv_total: rcv,
    };
    for (index, (created, output)) in witness.created_mut().zip(outputs).enumerate() {
        created.app_data = GrumpkinDiscovery
            .app_data(&output.receiver, &created.resource.to_fields())
            .map_err(Error::discovery)?;
        if index == 0 {
            payload
                .add_to(&mut created.app_data, &GrumpkinDiscovery, solver)
                .map_err(Error::discovery)?;
        }
    }
    let nullifiers = witness
        .resources
        .iter()
        .filter(|resource| resource.is_consumed())
        .map(|resource| resource.tag())
        .collect::<Result<_, _>>()
        .map_err(Error::prover)?;
    let partial = action::prove(&Forward(prover), &witness).map_err(Error::prover)?;
    Ok(PartialWithFee {
        actions: partial.actions,
        fee: payload,
        created: witness.created().map(|created| created.resource).collect(),
        nullifiers,
    })
}

impl<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> Wallet<S, K, C, P> {
    /// Proves the partial transaction on the device with the prover of the wallet, with the fee payload for the solver
    /// of the wallet, and puts its actions in the intent pool. Returns the ID in the pool and the partial transaction.
    pub async fn send_with_fee(
        &mut self,
        spends: &[Spend],
        outputs: &[Output],
        fee: Fee,
    ) -> Result<(P::IntentId, PartialWithFee), Error> {
        let partial = prove_with_fee(
            self.parts.prover.as_ref(),
            spends,
            outputs,
            fee,
            &self.parts.solver,
        )?;
        let id = self
            .parts
            .pool
            .submit(partial.actions.clone())
            .await
            .map_err(Error::pool)?;
        Ok((id, partial))
    }
}

/// Checks that the spends consume of each kind what the outputs create, plus the fee for the kind of the fee.
fn check_balance(spends: &[Spend], outputs: &[Output], fee: Fee) -> Result<(), Error> {
    // The sums of many quantities of 128 bits can need more bits.
    let mut kinds: BTreeMap<TokenKind, (U256, U256)> = BTreeMap::new();
    let kind = |resource: &Resource| TokenKind {
        logic_ref: resource.logic_ref,
        label_ref: resource.label_ref,
    };
    for spend in spends {
        kinds.entry(kind(&spend.resource)).or_default().0 += U256::from(spend.resource.quantity);
    }
    for output in outputs {
        kinds.entry(kind(&output.resource)).or_default().1 += U256::from(output.resource.quantity);
    }
    kinds.entry(fee.kind).or_default().1 += U256::from(fee.quantity);
    let saturated = |sum: U256| u128::try_from(sum).unwrap_or(u128::MAX);
    for (kind, (consumed, needed)) in kinds {
        if needed > consumed {
            return Err(Error::InsufficientFunds {
                kind,
                needed: saturated(needed),
                available: saturated(consumed),
            });
        }
        if consumed > needed {
            return Err(Error::Surplus {
                kind,
                quantity: saturated(consumed - needed),
            });
        }
    }
    Ok(())
}

/// Forwards to the shared prover of the wallet, because `action::prove` takes a prover of a known size.
struct Forward<'a>(&'a (dyn CircuitProver + Send + Sync));

impl CircuitProver for Forward<'_> {
    fn verification_key(&self, circuit: &str) -> Result<VerificationKey, CircuitError> {
        self.0.verification_key(circuit)
    }

    fn prove(
        &self,
        circuit: &str,
        inputs: &CircuitInputs,
        target: Target,
    ) -> Result<Proof, CircuitError> {
        self.0.prove(circuit, inputs, target)
    }

    fn verify(
        &self,
        circuit: &str,
        key: &VerificationKey,
        proof: &[Fr],
        public_inputs: &[Fr],
        target: Target,
    ) -> Result<(), CircuitError> {
        self.0.verify(circuit, key, proof, public_inputs, target)
    }
}

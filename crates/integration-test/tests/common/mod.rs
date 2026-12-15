//! The wallet of the end-to-end tests of the wallet, on the anvil chain with a pool in memory, and the steps of the
//! solver that settle its partial transactions.

#![allow(dead_code)]

use std::sync::Arc;
use std::time::Duration;

use anoma_arm::Fr;
use anoma_arm::app_data::DeletionCriterion;
use anoma_arm::resource::Resource;
use anoma_bindings::deployments::Deployment;
use anoma_discovery::{Discovery, GrumpkinDiscovery};
use anoma_groth16_wrap::Groth16Wrapper;
use anoma_integration_test::chain::Chain;
use anoma_integration_test::fixtures::{self, Party};
use anoma_intent_pool::{IntentPool, MemoryIntentPool, MemorySubmissionId, PooledSubmission};
use anoma_prover::action::ActionWitness;
use anoma_prover::circuit_prover::{
    CircuitError, CircuitInputs, CircuitProver, Proof, Target, VerificationKey,
};
use anoma_prover::cli_prover::CliProver;
use anoma_prover::{PartialTransaction, Transaction, transaction};
use anoma_solver::Solver;
use anoma_solver::cp_sat::CpSatMatcher;
use anoma_wallet::chain::RpcChainReader;
use anoma_wallet::identity::ExternalIdentity;
use anoma_wallet::resolver::RpcKeyStateReader;
use anoma_wallet::store::MemoryStore;
use anoma_wallet::{TokenKind, Wallet, WalletParts};
use anyhow::Context;

/// The block range of the readers.
const BLOCK_RANGE: u64 = 1_000;

/// The lifetime of the pool, longer than each test.
const POOL_LIFETIME: Duration = Duration::from_secs(3600);

pub type RpcWallet = Wallet<MemoryStore, RpcKeyStateReader, RpcChainReader, MemoryIntentPool>;

/// A wallet with a store in memory on the anvil chain, and a pool in memory for the solver.
pub async fn wallet(
    chain: &Chain,
    solver: &Solver<GrumpkinDiscovery, CpSatMatcher>,
) -> anyhow::Result<RpcWallet> {
    let parts = WalletParts {
        key_states: RpcKeyStateReader::new(chain.provider(), 0, BLOCK_RANGE),
        chain: RpcChainReader::new(chain.provider(), *chain.verifier.address(), BLOCK_RANGE),
        pool: MemoryIntentPool::new(POOL_LIFETIME),
        prover: Arc::new(SharedCliProver(fixtures::circuit_prover())),
        home: chain.home,
        deployment: Deployment {
            verifier: chain.deployment,
            deployment_block: 0,
        },
        solver: solver.secret_keys.public_keys(),
    };
    Ok(Wallet::create(MemoryStore::default(), parts).await?)
}

/// The pooled partial transactions `pool_ids` of the wallet, in this order.
pub async fn pooled(
    wallet: &RpcWallet,
    pool_ids: &[MemorySubmissionId],
) -> anyhow::Result<Vec<PooledSubmission<MemorySubmissionId>>> {
    let pool = wallet.parts().pool.submissions().await?;
    pool_ids
        .iter()
        .map(|id| {
            pool.iter()
                .find(|pooled| pooled.id == *id)
                .cloned()
                .with_context(|| format!("the pool has no partial transaction {id:?}"))
        })
        .collect()
}

/// Proves a balanced partial transaction and executes it.
pub async fn settle(
    chain: &Chain,
    wrapper: &Groth16Wrapper,
    partial: &PartialTransaction,
) -> anyhow::Result<Transaction> {
    let settlement = transaction::prove(
        fixtures::circuit_prover(),
        wrapper,
        partial,
        &chain.deployment,
    )?;
    chain.execute(&settlement).await?;
    Ok(settlement)
}

/// A token of `quantity` of `kind` for the external identity. The action that creates it sets its nonce.
pub fn token(kind: TokenKind, quantity: u128, owner: &ExternalIdentity) -> Resource {
    Resource {
        logic_ref: kind.logic_ref,
        label_ref: kind.label_ref,
        value_ref: owner.owner_key_hash(),
        quantity,
        nonce: Fr::from(0u64),
        nullifier_key_commitment: owner.nullifier_key_commitment,
        is_ephemeral: false,
        rand_seed: Fr::from(31u64),
    }
}

/// The mint of `issuer` that creates `created` for the external identity `owner`, with the discovery payload of the
/// owner. `rcv` makes the ephemeral resource and the rcv of the action.
pub fn mint(
    issuer: &Party,
    created: Resource,
    owner: &ExternalIdentity,
    rcv: u64,
) -> anyhow::Result<ActionWitness> {
    let mut mint = fixtures::mint(issuer, created, rcv)?;
    for created in mint.created_mut() {
        created.app_data = GrumpkinDiscovery.app_data(
            &owner.grumpkin_public_keys(),
            &created.resource.to_fields(),
            DeletionCriterion::Never,
        )?;
    }
    Ok(mint)
}

/// The prover of the fixtures, which the wallet shares.
struct SharedCliProver(&'static CliProver);

impl CircuitProver for SharedCliProver {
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

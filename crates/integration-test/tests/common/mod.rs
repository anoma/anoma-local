//! The wallet of the end-to-end tests of the wallet, on the anvil chain with a pool in memory, and the steps of the
//! solver that settle its partial transactions.

#![allow(dead_code)]

pub mod service;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use alloy::network::TransactionResponse;
use alloy::primitives::Address;
use alloy::providers::Provider;
use anoma_arm::Fr;
use anoma_arm::app_data::DeletionCriterion;
use anoma_arm::field::from_bytes;
use anoma_arm::resource::Resource;
use anoma_bindings::deployments::Deployment;
use anoma_bindings::generated::p256_account::P256Account;
use anoma_bindings::generated::p256_account_factory::P256AccountFactory;
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinSecretKeys};
use anoma_groth16_wrap::Groth16Wrapper;
use anoma_integration_test::chain::Chain;
use anoma_integration_test::fixtures::{self, Party};
use anoma_intent_pool::{
    IntentPool, MemoryIntentPool, MemorySubmissionId, MinimumFee, PooledSubmission, SubmissionType,
};
use anoma_prover::action::ActionWitness;
use anoma_prover::circuit_prover::{
    CircuitError, CircuitInputs, CircuitProver, Proof, Target, VerificationKey,
};
use anoma_prover::cli_prover::CliProver;
use anoma_prover::{PartialTransaction, Transaction, action, transaction};
use anoma_solver::cp_sat::CpSatMatcher;
use anoma_solver::{Solver, SurplusOwner};
use anoma_token::TokenLogic;
use anoma_wallet::chain::RpcChainReader;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::{ExternalIdentity, Identifier, KeyEvent, SignedKeyEvent};
use anoma_wallet::resolver::RpcKeyStateReader;
use anoma_wallet::store::MemoryStore;
use anoma_wallet::{SolverChoice, TokenKind, Wallet, WalletParts};
use anyhow::{Context, ensure};

/// The block range of the readers.
const BLOCK_RANGE: u64 = 1_000;

/// The lifetime of the pool, longer than each test.
const POOL_LIFETIME: Duration = Duration::from_secs(3600);

pub type RpcWallet<P = MemoryIntentPool> =
    Wallet<MemoryStore, RpcKeyStateReader, RpcChainReader, P>;

pub type RpcParts<P = MemoryIntentPool> = WalletParts<RpcKeyStateReader, RpcChainReader, P>;

pub type TestSolver = Solver<GrumpkinDiscovery, CpSatMatcher>;

/// A wallet with a store in memory on the anvil chain, and a pool in memory for the solver.
pub async fn wallet(chain: &Chain) -> anyhow::Result<RpcWallet> {
    wallet_with_pools(chain, vec![MemoryIntentPool::new(POOL_LIFETIME)]).await
}

/// A wallet with a store in memory on the anvil chain, and the pools.
pub async fn wallet_with_pools<P: IntentPool>(
    chain: &Chain,
    pools: Vec<P>,
) -> anyhow::Result<RpcWallet<P>> {
    Ok(Wallet::create(
        MemoryStore::default(),
        parts_with_pools(chain, chain, pools),
    )
    .await?)
}

/// The parts of a wallet with the factory of `home` and the verifier of `settlement`, and a new pool in memory. Its
/// scan sends no move.
pub fn parts(home: &Chain, settlement: &Chain) -> RpcParts {
    parts_with_pools(home, settlement, vec![MemoryIntentPool::new(POOL_LIFETIME)])
}

/// The parts of a wallet with the factory of `home`, the verifier of `settlement`, and the pools. Its scan sends no
/// move.
pub fn parts_with_pools<P: IntentPool>(
    home: &Chain,
    settlement: &Chain,
    pools: Vec<P>,
) -> RpcParts<P> {
    WalletParts {
        key_states: RpcKeyStateReader::new(home.provider(), 0, BLOCK_RANGE),
        chain: RpcChainReader::new(
            settlement.provider(),
            *settlement.verifier.address(),
            BLOCK_RANGE,
        ),
        pools,
        prover: Arc::new(SharedCliProver(fixtures::circuit_prover())),
        home: home.home,
        deployment: Deployment {
            verifier: settlement.deployment,
            deployment_block: 0,
        },
        move_solvers: SolverChoice::default(),
    }
}

/// The choice of the solver by its payload keys.
pub fn choice(solver: &TestSolver) -> SolverChoice {
    SolverChoice::keys(solver.secret_keys.public_keys())
}

/// A solver with new keys that gives each surplus to `surplus_owner`.
pub fn solver(surplus_owner: &Party) -> TestSolver {
    let secret_keys = GrumpkinSecretKeys::random();
    Solver {
        discovery: GrumpkinDiscovery,
        matcher: CpSatMatcher::default(),
        surplus_owner: SurplusOwner {
            owner_key_hash: surplus_owner.key_hash(),
            nullifier_key_commitment: surplus_owner.nullifier_key.commitment(),
            public_keys: secret_keys.public_keys(),
        },
        secret_keys,
        open_keys: None,
        earlier_keys: Vec::new(),
        token_logic: Arc::new(TokenLogic::default()),
        minimum_fees: Vec::new(),
    }
}

/// The minimum fee of `quantity` of `kind` for the partial transactions that leave a fee.
pub fn fee_minimum(kind: TokenKind, quantity: u128) -> MinimumFee {
    MinimumFee {
        submission_type: SubmissionType::Fee,
        logic_ref: kind.logic_ref,
        label_ref: kind.label_ref,
        quantity,
    }
}

/// The pooled submissions of the wallet with the blob hashes, in this order.
pub async fn pooled(
    wallet: &RpcWallet,
    blob_hashes: &[[u8; 32]],
) -> anyhow::Result<Vec<PooledSubmission<MemorySubmissionId>>> {
    let pool = wallet.parts().pools[0].submissions().await?;
    blob_hashes
        .iter()
        .map(|blob_hash| {
            pool.iter()
                .find(|pooled| pooled.submission.blob_hash() == *blob_hash)
                .cloned()
                .with_context(|| {
                    format!(
                        "the pool has no submission with blob hash {}",
                        alloy::hex::encode(blob_hash)
                    )
                })
        })
        .collect()
}

/// The balanced partial transaction of the solver that fills each of the pooled partial transactions.
pub async fn solve(
    chain: &Chain,
    solver: &TestSolver,
    pooled: &[PooledSubmission<MemorySubmissionId>],
) -> anyhow::Result<PartialTransaction> {
    let root = from_bytes(chain.verifier.latestCommitmentTreeRoot().call().await?.0)?;
    let solution = solver.solve(fixtures::circuit_prover(), pooled, root, &BTreeSet::new())?;
    ensure!(
        solution.filled.len() == pooled.len(),
        "the solver fills {} of {} partial transactions and skips {:?}",
        solution.filled.len(),
        pooled.len(),
        solution.skipped
    );
    solution
        .partial
        .context("the solver fills the partial transactions")
}

/// The sender of each transaction on the chain.
pub async fn senders(chain: &Chain) -> anyhow::Result<BTreeSet<Address>> {
    let provider = chain.provider();
    let mut senders = BTreeSet::new();
    for number in 0..=provider.get_block_number().await? {
        let block = provider
            .get_block_by_number(number.into())
            .full()
            .await?
            .with_context(|| format!("the chain has block {number}"))?;
        senders.extend(block.transactions.txns().map(TransactionResponse::from));
    }
    Ok(senders)
}

/// Creates the account of identity `identity` of the phrase on the home chain with its inception, and rotates it up to
/// key event `rotations`, each rotation signed with the owner key of its key event. Returns the identifier.
pub async fn put_key_events(
    chain: &Chain,
    phrase: &RecoveryPhrase,
    identity: u32,
    rotations: u64,
) -> anyhow::Result<Identifier> {
    let key_event = |sequence_number: u64| -> anyhow::Result<KeyEvent> {
        let next = phrase.internal_identity(identity, sequence_number + 1)?;
        Ok(KeyEvent::new(
            sequence_number,
            &phrase
                .internal_identity(identity, sequence_number)?
                .external_identity(),
            anoma_account::key_digest(next.owner_signing_key().verifying_key()),
        ))
    };
    let inception = key_event(0)?;
    let identifier = inception.identifier(&chain.home);
    let receipt = P256AccountFactory::new(chain.home.factory, chain.provider())
        .createAccount(
            anoma_account::factory_external_identity(&inception.external_identity),
            inception.next_key_digest,
        )
        .send()
        .await
        .context("send the account creation")?
        .get_receipt()
        .await?;
    ensure!(receipt.status(), "the account creation reverted");
    let account = P256Account::new(identifier.0, chain.provider());
    for sequence_number in 1..=rotations {
        let signed = SignedKeyEvent::sign(
            chain.home.chain_id,
            identifier,
            None,
            key_event(sequence_number)?,
            &phrase.internal_identity(identity, sequence_number)?,
        )?;
        let receipt = account
            .rotate(
                signed.key_event.external_identity,
                signed.key_event.next_key_digest,
                signed.signature,
            )
            .send()
            .await
            .with_context(|| format!("send rotation {sequence_number}"))?
            .get_receipt()
            .await?;
        ensure!(receipt.status(), "rotation {sequence_number} reverted");
    }
    Ok(identifier)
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

/// The token kind of an issuer.
pub fn kind(issuer: &Party) -> anyhow::Result<TokenKind> {
    Ok(TokenKind {
        logic_ref: fixtures::token_logic_ref()?,
        label_ref: issuer.key_hash(),
    })
}

/// One transaction that mints `quantity` tokens of each issuer for its owner, with the discovery payload of the owner.
pub async fn mint_each(
    chain: &Chain,
    wrapper: &Groth16Wrapper,
    mints: &[(&Party, &ExternalIdentity)],
    quantity: u128,
) -> anyhow::Result<()> {
    let mut partial = PartialTransaction {
        actions: Vec::new(),
        rcv_total: anoma_arm::Scalar::from(0u64),
    };
    for (rcv, (issuer, owner)) in (21u64..).zip(mints) {
        let witness = mint(issuer, token(kind(issuer)?, quantity, owner), owner, rcv)?;
        partial = partial.compose(action::prove(fixtures::circuit_prover(), &witness)?);
    }
    settle(chain, wrapper, &partial).await?;
    Ok(())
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

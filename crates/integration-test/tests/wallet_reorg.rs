//! The rewind of spec 004 end to end (quickstart.md, User Story 1): a wallet receives a resource on anvil, anvil
//! replaces the newest block, and the next scan reads again only from the block after the resource. The AnomaVerifier
//! has a mock Groth16 verifier, so that the test executes actions with no proof. Behind `slow-tests`: it needs forge
//! and anvil.

#![cfg(feature = "slow-tests")]

use std::sync::Arc;
use std::time::Duration;

use alloy::primitives::U256;
use alloy::providers::Provider;
use anoma_arm::Fr;
use anoma_arm::action::{Action, ResourceInstance};
use anoma_arm::app_data::DeletionCriterion;
use anoma_arm::field::from_bytes;
use anoma_arm::resource::Resource;
use anoma_bindings::deployments::Deployment;
use anoma_discovery::{Discovery, GrumpkinDiscovery};
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_intent_pool::MemoryIntentPool;
use anoma_prover::circuit_prover::{
    CircuitError, CircuitInputs, CircuitProver, Proof, Target, VerificationKey,
};
use anoma_wallet::chain::RpcChainReader;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::resolver::RpcKeyStateReader;
use anoma_wallet::scan::Rewind;
use anoma_wallet::store::MemoryStore;
use anoma_wallet::{SolverChoice, Wallet, WalletParts};
use anyhow::{Context, ensure};
use ark_ff::UniformRand;
use rand_core::OsRng;
use tempfile::TempDir;

/// The block range of the readers.
const BLOCK_RANGE: u64 = 1_000;

#[tokio::test]
async fn scan_after_a_reorg_of_the_newest_block_reads_again_from_the_block_after_the_resource()
-> anyhow::Result<()> {
    let work = TempDir::new()?;
    let chain = Chain::deploy_with_mock_verifier(work.path(), ANVIL_CHAIN_ID).await?;
    let mut wallet = Wallet::create(MemoryStore::default(), parts(&chain)).await?;
    let phrase = RecoveryPhrase::generate();
    wallet.create_identity(&phrase)?;
    let external_identity = phrase.internal_identity(0, 0)?.external_identity();
    let resource = Resource {
        logic_ref: Fr::rand(&mut OsRng),
        label_ref: Fr::rand(&mut OsRng),
        value_ref: external_identity.owner_key_hash(),
        quantity: 3,
        nonce: Fr::rand(&mut OsRng),
        nullifier_key_commitment: external_identity.nullifier_key_commitment,
        is_ephemeral: false,
        rand_seed: Fr::rand(&mut OsRng),
    };
    let created = ResourceInstance {
        is_consumed: false,
        tag: resource.commitment(),
        logic_ref: resource.logic_ref,
        commitment_tree_root: Fr::from(0u64),
        app_data: GrumpkinDiscovery.app_data(
            &external_identity.grumpkin_public_keys(),
            &resource.to_fields(),
            DeletionCriterion::Never,
        )?,
    };
    execute(&chain, created).await?;
    let resource_block = chain.provider().get_block_number().await?;
    let snapshot: U256 = chain
        .provider()
        .raw_request("evm_snapshot".into(), ())
        .await?;
    execute(&chain, other_created()).await?;
    let replaced = chain.provider().get_block_number().await?;
    ensure!(
        replaced == resource_block + 1,
        "the premise is that anvil mines one block for each transaction"
    );
    ensure!(
        wallet.scan().await?.found.len() == 1,
        "the wallet finds the resource before the reorg"
    );

    let reverted: bool = chain
        .provider()
        .raw_request("evm_revert".into(), (snapshot,))
        .await?;
    ensure!(reverted, "anvil reverts to the snapshot");
    execute(&chain, other_created()).await?;
    ensure!(
        chain.provider().get_block_number().await? == replaced,
        "the new branch has a block with the number of the replaced block"
    );
    let report = wallet.scan().await?;

    assert_eq!(
        report.rewind,
        Some(Rewind {
            first_block: resource_block + 1,
            from_deployment: false,
        }),
        "the newest checkpoint that the chain still has is the block of the resource"
    );
    let resources = wallet.resources()?;
    let [record] = resources.as_slice() else {
        anyhow::bail!("the resource stays in the wallet: {resources:?}")
    };
    assert_eq!(
        (record.commitment, record.block),
        (resource.commitment(), resource_block)
    );
    Ok(())
}

/// The parts of a wallet on `chain` as home chain and settlement chain. The wallet only scans, so it proves nothing.
fn parts(chain: &Chain) -> WalletParts<RpcKeyStateReader, RpcChainReader, MemoryIntentPool> {
    WalletParts {
        key_states: RpcKeyStateReader::new(chain.provider(), 0, BLOCK_RANGE),
        chain: RpcChainReader::new(chain.provider(), *chain.verifier.address(), BLOCK_RANGE),
        pools: vec![MemoryIntentPool::new(Duration::from_secs(3600))],
        prover: Arc::new(NoProver),
        home: chain.home,
        deployment: Deployment {
            verifier: chain.deployment,
            deployment_block: 0,
        },
        move_solvers: SolverChoice::default(),
    }
}

/// Executes in a new block an action that consumes a resource with a random tag and creates `created`.
async fn execute(chain: &Chain, created: ResourceInstance) -> anyhow::Result<()> {
    let root = chain.verifier.latestCommitmentTreeRoot().call().await?;
    let consumed = ResourceInstance {
        is_consumed: true,
        tag: Fr::rand(&mut OsRng),
        logic_ref: Fr::rand(&mut OsRng),
        commitment_tree_root: from_bytes(root.0)?,
        app_data: Default::default(),
    };
    chain
        .execute_unproved(&[Action {
            resources: vec![consumed, created],
        }])
        .await
        .context("execute the action with no proof")?;
    Ok(())
}

/// A created resource with a random tag and no payload, which no wallet finds.
fn other_created() -> ResourceInstance {
    ResourceInstance {
        is_consumed: false,
        tag: Fr::rand(&mut OsRng),
        logic_ref: Fr::rand(&mut OsRng),
        commitment_tree_root: Fr::from(0u64),
        app_data: Default::default(),
    }
}

/// A prover for a wallet that only scans: it makes and verifies no proof.
struct NoProver;

impl CircuitProver for NoProver {
    fn verification_key(&self, circuit: &str) -> Result<VerificationKey, CircuitError> {
        Err(refused(circuit))
    }

    fn prove(
        &self,
        circuit: &str,
        _inputs: &CircuitInputs,
        _target: Target,
    ) -> Result<Proof, CircuitError> {
        Err(refused(circuit))
    }

    fn verify(
        &self,
        circuit: &str,
        _key: &VerificationKey,
        _proof: &[Fr],
        _public_inputs: &[Fr],
        _target: Target,
    ) -> Result<(), CircuitError> {
        Err(refused(circuit))
    }
}

fn refused(circuit: &str) -> CircuitError {
    CircuitError::Rejected {
        circuit: circuit.to_owned(),
        reason: "a wallet that only scans proves nothing".to_owned(),
    }
}

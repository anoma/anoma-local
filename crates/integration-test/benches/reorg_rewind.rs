//! Measures, for SC-005, the scan after a reorg of the newest block on anvil, with one `ActionExecuted` and one
//! `DiscoveryPayload` event in each of 10,000 blocks: with the rewind to the newest checkpoint, and with a full read
//! from the deployment block. It prints both times as a Markdown table. A log contract stands in for the AnomaVerifier
//! (research D8), so the benchmark needs anvil and forge, and no proof.

use std::sync::Arc;
use std::time::{Duration, Instant};

use alloy::primitives::{Address, B256, Bytes, U256};
use alloy::providers::Provider;
use alloy::rpc::types::TransactionRequest;
use alloy::sol_types::SolEvent;
use anoma_arm::Fr;
use anoma_arm::app_data::DeletionCriterion;
use anoma_arm::field::to_bytes;
use anoma_arm::resource::Resource;
use anoma_bindings::deployments::Deployment;
use anoma_bindings::generated::anoma_verifier::AnomaVerifier::{ActionExecuted, DiscoveryPayload};
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinSecretKeys};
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

/// The blocks with events of SC-005.
const BLOCKS: u64 = 10_000;

/// The default block range of `anoma-wallet`.
const BLOCK_RANGE: u64 = 10_000;

/// The address of the log contract.
const LOG_ADDRESS: Address = Address::repeat_byte(0x42);

/// For the calldata `size_a ‖ topic_a ‖ topic_b0 ‖ topic_b1 ‖ data_a ‖ data_b`, each part before `data_a` one 32-byte
/// word and `size_a` the length of `data_a` in bytes, emits `LOG1(topic_a, data_a)` and then `LOG2(topic_b0, topic_b1, data_b)`.
const LOG_CONTRACT: [u8; 33] = [
    0x36, 0x60, 0x00, 0x60, 0x00, 0x37, // CALLDATACOPY(0, 0, CALLDATASIZE)
    0x60, 0x20, 0x51, 0x60, 0x00, 0x51, 0x60, 0x80, 0xa1, // LOG1(128, size_a, topic_a)
    0x60, 0x60, 0x51, 0x60, 0x40, 0x51, // topic_b1, topic_b0
    0x60, 0x00, 0x51, 0x60, 0x80, 0x01, // start_b = 128 + size_a
    0x80, 0x36, 0x03, 0x90, // CALLDATASIZE - start_b, start_b
    0xa2, 0x00, // LOG2(start_b, CALLDATASIZE - start_b, topic_b0, topic_b1), STOP
];

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let work = TempDir::new()?;
    let chain = Chain::deploy_with_mock_verifier(work.path(), ANVIL_CHAIN_ID).await?;
    let provider = chain.provider();
    provider
        .raw_request::<_, ()>(
            "anvil_setCode".into(),
            (LOG_ADDRESS, Bytes::from_static(&LOG_CONTRACT)),
        )
        .await?;
    // Anvil then mines a block only on `evm_mine`, so that each block has one transaction.
    provider
        .raw_request::<_, ()>("anvil_setAutomine".into(), (false,))
        .await?;
    let deployment_block = provider.get_block_number().await? + 1;
    // A discovery payload for other keys, so that the wallet decrypts each payload and finds nothing.
    let blob = other_discovery_blob()?;
    for _ in 1..BLOCKS {
        emit(&chain, &blob).await?;
    }
    let snapshot: U256 = provider.raw_request("evm_snapshot".into(), ()).await?;
    emit(&chain, &blob).await?;
    let newest = provider.get_block_number().await?;
    ensure!(
        newest + 1 - deployment_block == BLOCKS,
        "the chain has {BLOCKS} blocks from block {deployment_block}, not up to block {newest}"
    );

    let phrase = RecoveryPhrase::generate();
    let mut wallet =
        Wallet::create(MemoryStore::default(), parts(&chain, deployment_block)).await?;
    wallet.create_identity(&phrase)?;
    wallet.scan().await?;
    let reverted: bool = provider
        .raw_request("evm_revert".into(), (snapshot,))
        .await?;
    ensure!(reverted, "anvil reverts to the snapshot");
    emit(&chain, &blob).await?;

    let start = Instant::now();
    let report = wallet.scan().await?;
    let rewind = start.elapsed();
    ensure!(
        report.rewind
            == Some(Rewind {
                first_block: newest,
                from_deployment: false,
            }),
        "the wallet reads again only the newest block: {:?}",
        report.rewind
    );
    let mut new_wallet =
        Wallet::create(MemoryStore::default(), parts(&chain, deployment_block)).await?;
    new_wallet.create_identity(&phrase)?;
    let start = Instant::now();
    new_wallet.scan().await?;
    let full_read = start.elapsed();

    println!("| Scan after a reorg of the newest block, {BLOCKS} blocks with events | Time |");
    println!("| --- | --- |");
    println!("| Rewind to the newest checkpoint | {} |", seconds(rewind));
    println!(
        "| Full read from the deployment block | {} |",
        seconds(full_read)
    );
    Ok(())
}

/// The parts of a wallet with the log contract as the verifier of the deployment from `deployment_block`. The wallet
/// only scans, so it proves nothing.
fn parts(
    chain: &Chain,
    deployment_block: u64,
) -> WalletParts<RpcKeyStateReader, RpcChainReader, MemoryIntentPool> {
    WalletParts {
        key_states: RpcKeyStateReader::new(chain.provider(), 0, BLOCK_RANGE),
        chain: RpcChainReader::new(chain.provider(), LOG_ADDRESS, BLOCK_RANGE),
        pools: vec![MemoryIntentPool::new(Duration::from_secs(3600))],
        prover: Arc::new(NoProver),
        home: chain.home,
        deployment: Deployment {
            verifier: anoma_arm::digest::Deployment {
                chain_id: chain.deployment.chain_id,
                verifier: LOG_ADDRESS.into_array(),
            },
            deployment_block,
        },
        move_solvers: SolverChoice::default(),
    }
}

/// The discovery payload blob of a resource for new random keys.
fn other_discovery_blob() -> anyhow::Result<Bytes> {
    let resource = Resource {
        logic_ref: Fr::rand(&mut OsRng),
        label_ref: Fr::rand(&mut OsRng),
        value_ref: Fr::rand(&mut OsRng),
        quantity: 1,
        nonce: Fr::rand(&mut OsRng),
        nullifier_key_commitment: Fr::rand(&mut OsRng),
        is_ephemeral: false,
        rand_seed: Fr::rand(&mut OsRng),
    };
    let app_data = GrumpkinDiscovery.app_data(
        &GrumpkinSecretKeys::random().public_keys(),
        &resource.to_fields(),
        DeletionCriterion::Never,
    )?;
    let blob = app_data
        .discovery_payload
        .first()
        .context("the discovery app data has a payload blob")?;
    Ok(blob.bytes.clone().into())
}

/// Emits in a new block one `ActionExecuted` and one `DiscoveryPayload` event with random tags from the log contract.
async fn emit(chain: &Chain, blob: &Bytes) -> anyhow::Result<()> {
    let word = || B256::from(to_bytes(Fr::rand(&mut OsRng)));
    let tag = word();
    let action = ActionExecuted {
        nullifiers: vec![word()],
        consumedLogicRefs: vec![word()],
        commitments: vec![tag],
        createdLogicRefs: vec![word()],
    }
    .encode_log_data();
    let payload = DiscoveryPayload {
        tag,
        index: U256::ZERO,
        blob: blob.clone(),
    }
    .encode_log_data();
    let mut calldata = U256::from(action.data.len()).to_be_bytes::<32>().to_vec();
    for topic in action.topics().iter().chain(payload.topics()) {
        calldata.extend_from_slice(topic.as_slice());
    }
    calldata.extend_from_slice(&action.data);
    calldata.extend_from_slice(&payload.data);
    let pending = chain
        .provider()
        .send_transaction(
            TransactionRequest::default()
                .to(LOG_ADDRESS)
                .input(calldata.into()),
        )
        .await
        .context("send the transaction to the log contract")?;
    let mined: String = chain.provider().raw_request("evm_mine".into(), ()).await?;
    ensure!(mined == "0x0", "anvil mines a block: {mined}");
    let receipt = chain
        .provider()
        .get_transaction_receipt(*pending.tx_hash())
        .await?
        .context("the new block has the transaction")?;
    ensure!(receipt.status(), "the log contract does not revert");
    Ok(())
}

fn seconds(duration: Duration) -> String {
    format!("{:.3} s", duration.as_secs_f64())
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

//! A local anvil chain with the AnomaVerifier contract, the Groth16 verifier of the wrap keys and the
//! P256AccountFactory.

use std::path::Path;
use std::process::Command;

use alloy::network::TransactionBuilder;
use alloy::node_bindings::{Anvil, AnvilInstance};
use alloy::primitives::{Address, Bytes, U256};
use alloy::providers::{DynProvider, Provider, ProviderBuilder};
use alloy::rpc::types::{TransactionReceipt, TransactionRequest};
use alloy::signers::local::PrivateKeySigner;
use anoma_arm::action::Action;
use anoma_arm::digest::{self, Deployment};
use anoma_arm::field::to_bytes;
use anoma_bindings::conversion;
use anoma_bindings::deployments::HomeDeployment;
use anoma_bindings::generated::anoma_verifier::AnomaVerifier::{self, AnomaVerifierInstance};
use anoma_bindings::generated::anoma_verifier::IAnomaVerifier;
use anoma_bindings::generated::p256_account_factory::P256AccountFactory;
use anoma_groth16_wrap::{WrapKeys, solidity_verifier};
use anoma_prover::Transaction;
use anoma_prover::root_proof_wrapper::TransactionProof;
use anyhow::{Context, ensure};

/// The default chain ID of anvil.
pub const ANVIL_CHAIN_ID: u64 = 31_337;

/// The settings of the default profile in `contracts/foundry.toml` that change the bytecode.
const BYTECODE_SETTINGS: [&str; 7] = [
    "solc",
    "auto_detect_solc",
    "evm_version",
    "optimizer",
    "optimizer_runs",
    "via_ir",
    "bytecode_hash",
];

/// An anvil chain, which stops when this drops, and the AnomaVerifier and the P256AccountFactory on it.
pub struct Chain {
    anvil: AnvilInstance,
    pub verifier: AnomaVerifierInstance<DynProvider>,
    /// The chain ID and the address of the verifier, to which the proofs of its transactions are bound.
    pub deployment: Deployment,
    /// The chain ID and the addresses of the P256AccountFactory and of its implementation, for a test in which this
    /// chain is the home chain.
    pub home: HomeDeployment,
}

impl Chain {
    /// Spawns anvil with `chain_id`, compiles the Solidity verifier of `keys` with forge in `work`, and deploys it, the
    /// AnomaVerifier and the P256AccountFactory. Two chains with different chain IDs can run at the same time, as a
    /// home chain and a settlement chain.
    pub async fn deploy(keys: &WrapKeys, work: &Path, chain_id: u64) -> anyhow::Result<Self> {
        Self::deploy_with_groth16_verifier(&solidity_verifier(keys)?, work, chain_id, Anvil::new())
            .await
    }

    /// Deploys as `deploy` does, on `port` of an anvil that mines a block each `block_time` seconds, for a chain that
    /// other processes use: a solver service runs a round only at a new block.
    pub async fn deploy_on_port(
        keys: &WrapKeys,
        work: &Path,
        chain_id: u64,
        port: u16,
        block_time: u64,
    ) -> anyhow::Result<Self> {
        let anvil = Anvil::new().port(port).block_time(block_time);
        Self::deploy_with_groth16_verifier(&solidity_verifier(keys)?, work, chain_id, anvil).await
    }

    /// Spawns anvil as `deploy` does, with a Groth16 verifier that accepts as the proof of a transaction the ABI
    /// encoding of its public input, so that a test executes actions with no proof (`execute_unproved`).
    pub async fn deploy_with_mock_verifier(work: &Path, chain_id: u64) -> anyhow::Result<Self> {
        Self::deploy_with_groth16_verifier(MOCK_GROTH16_VERIFIER, work, chain_id, Anvil::new())
            .await
    }

    /// The provider of the chain, with the signer of the first anvil account.
    pub fn provider(&self) -> DynProvider {
        self.verifier.provider().clone()
    }

    /// A provider of the chain with another signer, as a party with its own account.
    pub fn provider_with(&self, signer: PrivateKeySigner) -> DynProvider {
        ProviderBuilder::new()
            .wallet(signer)
            .connect_http(self.anvil.endpoint_url())
            .erased()
    }

    /// The HTTP URL of the RPC of anvil.
    pub fn http_url(&self) -> String {
        self.anvil.endpoint()
    }

    /// The WebSocket URL of the RPC of anvil.
    pub fn ws_url(&self) -> String {
        self.anvil.ws_endpoint()
    }

    /// Gives `address` one ether with the anvil RPC, for the gas of a key that a test makes.
    pub async fn fund(&self, address: Address) -> anyhow::Result<()> {
        let ether = U256::from(10).pow(U256::from(18));
        self.provider()
            .raw_request::<_, ()>("anvil_setBalance".into(), (address, ether))
            .await?;
        Ok(())
    }

    /// Executes actions with the proof that the mock verifier of `deploy_with_mock_verifier` accepts.
    pub async fn execute_unproved(&self, actions: &[Action]) -> anyhow::Result<TransactionReceipt> {
        self.execute(&self.unproved(actions.to_vec())).await
    }

    /// The transaction of `actions` with the proof that the mock verifier of `deploy_with_mock_verifier` accepts.
    pub fn unproved(&self, actions: Vec<Action>) -> Transaction {
        let bound = self.deployment.bind(digest::action_digest(&actions));
        let proof = U256::from_be_bytes(to_bytes(bound)).to_be_bytes::<32>();
        Transaction {
            actions,
            proof: TransactionProof {
                bytes: proof.to_vec(),
                public_inputs: vec![bound],
            },
        }
    }

    async fn deploy_with_groth16_verifier(
        source: &str,
        work: &Path,
        chain_id: u64,
        anvil: Anvil,
    ) -> anyhow::Result<Self> {
        let anvil = anvil
            .chain_id(chain_id)
            // One slot in each epoch makes the finalized block two blocks before the head.
            .args(["--hardfork", "osaka", "--slots-in-an-epoch", "1"])
            .try_spawn()
            .context("spawn anvil")?;
        let signer: PrivateKeySigner = anvil.keys()[0].clone().into();
        // A test can revert anvil to a snapshot, which lowers the nonce of the account, so the provider asks for the
        // nonce of each transaction.
        let provider = ProviderBuilder::new()
            .disable_recommended_fillers()
            .with_gas_estimation()
            .with_simple_nonce_management()
            .fetch_chain_id()
            .wallet(signer)
            .connect_http(anvil.endpoint_url())
            .erased();

        let bytecode = compile_groth16_verifier(source, work)?;
        let receipt = provider
            .send_transaction(TransactionRequest::default().with_deploy_code(bytecode))
            .await?
            .get_receipt()
            .await?;
        let groth16_verifier: Address = receipt
            .contract_address
            .context("the deployment of the Groth16 verifier has no contract address")?;
        let anvil_chain_id = provider.get_chain_id().await?;
        ensure!(
            anvil_chain_id == chain_id,
            "anvil has the chain ID {anvil_chain_id}, not {chain_id}"
        );
        let verifier = AnomaVerifier::deploy(provider.clone(), groth16_verifier)
            .await
            .context("deploy the AnomaVerifier")?;
        let deployment = Deployment {
            chain_id,
            verifier: verifier.address().into_array(),
        };
        let factory = P256AccountFactory::deploy(provider)
            .await
            .context("deploy the P256AccountFactory")?;
        let home = HomeDeployment {
            chain_id,
            factory: *factory.address(),
            implementation: factory.IMPLEMENTATION().call().await?,
        };
        Ok(Self {
            anvil,
            verifier,
            deployment,
            home,
        })
    }

    /// Executes a transaction and returns its receipt; a reverted execution is an error.
    pub async fn execute(&self, transaction: &Transaction) -> anyhow::Result<TransactionReceipt> {
        self.send(conversion::transaction(
            &transaction.actions,
            &transaction.proof.bytes,
        ))
        .await
    }

    async fn send(
        &self,
        transaction: IAnomaVerifier::Transaction,
    ) -> anyhow::Result<TransactionReceipt> {
        let receipt = self
            .verifier
            .execute(transaction)
            .send()
            .await
            .context("send the transaction")?
            .get_receipt()
            .await?;
        ensure!(
            receipt.status(),
            "the execution of {} reverted",
            receipt.transaction_hash
        );
        Ok(receipt)
    }
}

/// A Groth16 verifier that accepts a proof only if it is the ABI encoding of the public input, as
/// `contracts/test/mocks/Groth16VerifierMock.m.sol`. Its name is the name of the generated verifier.
const MOCK_GROTH16_VERIFIER: &str = r#"// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

contract Verifier {
    error ProofInvalid();

    function verifyProof(bytes calldata proof, uint256[1] calldata input) external pure {
        if (keccak256(proof) != keccak256(abi.encode(input[0]))) revert ProofInvalid();
    }
}
"#;

/// Compiles the Groth16 verifier with the settings of the contracts and returns its creation code.
fn compile_groth16_verifier(source: &str, work: &Path) -> anyhow::Result<Bytes> {
    let project = work.join("groth16-verifier");
    std::fs::create_dir_all(project.join("src"))
        .with_context(|| format!("create {}", project.display()))?;
    std::fs::write(project.join("foundry.toml"), bytecode_settings()?)?;
    std::fs::write(project.join("src/Groth16Verifier.sol"), source)?;

    let forge = std::env::var_os("FORGE").unwrap_or_else(|| "forge".into());
    let output = Command::new(&forge)
        .args(["build", "--root"])
        .arg(&project)
        .output()
        .context("run forge build")?;
    ensure!(
        output.status.success(),
        "forge build of the Groth16 verifier failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let artifact = project.join("out/Groth16Verifier.sol/Verifier.json");
    let json: serde_json::Value = serde_json::from_slice(
        &std::fs::read(&artifact).with_context(|| format!("read {}", artifact.display()))?,
    )?;
    let object = json["bytecode"]["object"]
        .as_str()
        .with_context(|| format!("{} has no bytecode", artifact.display()))?;
    Ok(object.parse()?)
}

/// A `foundry.toml` with the bytecode settings of the contracts.
fn bytecode_settings() -> anyhow::Result<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contracts/foundry.toml");
    let config: toml::Table = std::fs::read_to_string(&path)
        .with_context(|| format!("read {}", path.display()))?
        .parse()?;
    let profile = config
        .get("profile")
        .and_then(|profiles| profiles.get("default"))
        .and_then(toml::Value::as_table)
        .with_context(|| format!("{} has no default profile", path.display()))?;
    let mut settings = toml::Table::new();
    for name in BYTECODE_SETTINGS {
        let value = profile
            .get(name)
            .with_context(|| format!("{} does not set {name}", path.display()))?;
        settings.insert(name.to_string(), value.clone());
    }
    let mut profiles = toml::Table::new();
    profiles.insert("default".to_string(), settings.into());
    let mut foundry = toml::Table::new();
    foundry.insert("profile".to_string(), profiles.into());
    Ok(toml::to_string(&foundry)?)
}

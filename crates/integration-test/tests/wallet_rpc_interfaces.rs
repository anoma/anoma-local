//! The contract test suites of `crates/wallet/src/testing.rs` for the RPC implementations of the wallet interfaces, on
//! anvil. The AnomaVerifier has a mock Groth16 verifier, so that the tests execute actions with no proof. Behind
//! `slow-tests`: it needs forge and anvil.

#![cfg(feature = "slow-tests")]

use alloy::primitives::U256;
use alloy::providers::Provider;
use anoma_arm::Fr;
use anoma_arm::action::{Action, ResourceInstance};
use anoma_arm::app_data::{AppData, Blob, DeletionCriterion};
use anoma_arm::field::from_bytes;
use anoma_bindings::deployments::Deployment;
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_wallet::chain::RpcChainReader;
use anoma_wallet::resolver::RpcKeyStateReader;
use anoma_wallet::submit::EthereumKeyEventSubmitter;
use anoma_wallet::testing::{self, SettlementChain, SuiteError};
use ark_ff::UniformRand;
use rand_core::OsRng;
use tempfile::TempDir;

/// The block range of the readers. It is small, so that the suites read the chain in several ranges.
const BLOCK_RANGE: u64 = 2;

#[tokio::test]
async fn rpc_key_state_reader_passes_the_key_state_reader_suite() -> Result<(), SuiteError> {
    let work = TempDir::new()?;
    let chain = Chain::deploy_with_mock_verifier(work.path(), ANVIL_CHAIN_ID).await?;
    let reader = RpcKeyStateReader::new(chain.provider(), 0, BLOCK_RANGE);
    let submitter = EthereumKeyEventSubmitter::new(chain.provider(), chain.home);
    testing::key_state_reader(&reader, &submitter, &chain.home).await
}

#[tokio::test]
async fn ethereum_key_event_submitter_passes_the_key_event_submitter_suite()
-> Result<(), SuiteError> {
    let work = TempDir::new()?;
    let chain = Chain::deploy_with_mock_verifier(work.path(), ANVIL_CHAIN_ID).await?;
    let reader = RpcKeyStateReader::new(chain.provider(), 0, BLOCK_RANGE);
    let submitter = EthereumKeyEventSubmitter::new(chain.provider(), chain.home);
    testing::key_event_submitter(&reader, &submitter, &chain.home).await
}

#[tokio::test]
async fn rpc_chain_reader_passes_the_chain_reader_suite() -> Result<(), SuiteError> {
    let work = TempDir::new()?;
    let chain = Chain::deploy_with_mock_verifier(work.path(), ANVIL_CHAIN_ID).await?;
    let reader = RpcChainReader::new(chain.provider(), *chain.verifier.address(), BLOCK_RANGE);
    let mut settlement = AnvilSettlement {
        chain,
        reader,
        snapshots: Vec::new(),
    };
    testing::chain_reader(&mut settlement).await
}

/// The AnomaVerifier on anvil, which executes an action with random tags in each new block. Anvil mines a block for
/// each transaction.
struct AnvilSettlement {
    chain: Chain,
    reader: RpcChainReader,
    /// Each block that `add_block` added, and the anvil snapshot before it, in order.
    snapshots: Vec<(u64, U256)>,
}

impl SettlementChain for AnvilSettlement {
    type Reader = RpcChainReader;

    fn reader(&self) -> &RpcChainReader {
        &self.reader
    }

    fn deployment(&self) -> Deployment {
        Deployment {
            verifier: self.chain.deployment,
            deployment_block: 0,
        }
    }

    async fn add_block(&mut self) -> Result<(), SuiteError> {
        let provider = self.chain.provider();
        let snapshot: U256 = provider.raw_request("evm_snapshot".into(), ()).await?;
        let root = self
            .chain
            .verifier
            .latestCommitmentTreeRoot()
            .call()
            .await?;
        let root = from_bytes(root.0)?;
        let blob = |bytes: Vec<u8>| Blob {
            deletion_criterion: DeletionCriterion::Never,
            bytes,
        };
        let action = Action {
            resources: vec![
                ResourceInstance {
                    is_consumed: true,
                    tag: Fr::rand(&mut OsRng),
                    logic_ref: Fr::rand(&mut OsRng),
                    commitment_tree_root: root,
                    app_data: AppData::default(),
                },
                ResourceInstance {
                    is_consumed: false,
                    tag: Fr::rand(&mut OsRng),
                    logic_ref: Fr::rand(&mut OsRng),
                    commitment_tree_root: Fr::from(0u64),
                    app_data: AppData {
                        discovery_payload: vec![blob(vec![1, 2, 3])],
                        resource_payload: vec![blob(vec![4, 5])],
                        ..AppData::default()
                    },
                },
            ],
        };
        self.chain.execute_unproved(&[action]).await?;
        self.snapshots
            .push((provider.get_block_number().await?, snapshot));
        Ok(())
    }

    async fn replace_blocks_from(&mut self, block: u64) -> Result<(), SuiteError> {
        let position = self
            .snapshots
            .iter()
            .position(|&(added, _)| added == block)
            .ok_or_else(|| format!("add_block did not add block {block}"))?;
        let (_, snapshot) = self.snapshots[position];
        let replaced = self.snapshots.len() - position;
        self.snapshots.truncate(position);
        let reverted: bool = self
            .chain
            .provider()
            .raw_request("evm_revert".into(), (snapshot,))
            .await?;
        if !reverted {
            return Err("anvil did not revert to the snapshot".into());
        }
        for _ in 0..replaced {
            self.add_block().await?;
        }
        Ok(())
    }
}

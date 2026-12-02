//! The contract test suites of `crates/wallet/src/testing.rs` for the RPC implementations of the wallet interfaces, on
//! anvil. The AnomaVerifier has a mock Groth16 verifier, so that the tests execute actions with no proof. Behind
//! `slow-tests`: it needs forge and anvil.

#![cfg(feature = "slow-tests")]

use alloy::primitives::{Address, U256};
use alloy::providers::{DynProvider, Provider};
use anoma_arm::Fr;
use anoma_arm::action::{Action, ResourceInstance};
use anoma_arm::app_data::{AppData, Blob, DeletionCriterion};
use anoma_arm::field::from_bytes;
use anoma_bindings::deployments::Deployment;
use anoma_bindings::generated::p256_account::P256Account;
use anoma_bindings::generated::p256_account_factory::P256AccountFactory;
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_wallet::chain::RpcChainReader;
use anoma_wallet::identity::SignedKeyEvent;
use anoma_wallet::resolver::RpcKeyStateReader;
use anoma_wallet::submit::{KeyEventSubmission, KeyEventSubmitter, SubmitError};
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
    let submitter = AnvilSubmitter {
        provider: chain.provider(),
        factory: chain.home.factory,
    };
    testing::key_state_reader(&reader, &submitter, &chain.home).await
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

/// Puts key events on anvil with `createAccount` of the factory and `rotate` of the account. It has no checks of its
/// own: the account checks each key event.
struct AnvilSubmitter {
    provider: DynProvider,
    factory: Address,
}

impl KeyEventSubmitter for AnvilSubmitter {
    type Error = SubmitError;

    async fn submit(&self, signed: &SignedKeyEvent) -> Result<KeyEventSubmission, SubmitError> {
        let transport = |error: alloy::contract::Error| SubmitError::Transport(Box::new(error));
        let pending = |error: alloy::providers::PendingTransactionError| {
            SubmitError::Transport(Box::new(error))
        };
        let mut submission = KeyEventSubmission::default();
        let code = self
            .provider
            .get_code_at(signed.identifier.0)
            .await
            .map_err(|error| SubmitError::Transport(Box::new(error)))?;
        if code.is_empty() {
            let inception = signed.inception.as_ref().ok_or(SubmitError::NoAccount)?;
            let receipt = P256AccountFactory::new(self.factory, self.provider.clone())
                .createAccount(
                    anoma_account::factory_external_identity(&inception.external_identity),
                    inception.next_key_digest,
                )
                .send()
                .await
                .map_err(transport)?
                .get_receipt()
                .await
                .map_err(pending)?;
            submission.account_created = true;
            submission.transactions.push(receipt.transaction_hash);
        }
        let key_event = &signed.key_event;
        let receipt = P256Account::new(signed.identifier.0, self.provider.clone())
            .rotate(
                key_event.external_identity.clone(),
                key_event.next_key_digest,
                signed.signature.clone(),
            )
            .send()
            .await
            .map_err(transport)?
            .get_receipt()
            .await
            .map_err(pending)?;
        if !receipt.status() {
            return Err(SubmitError::Transport(
                format!("the rotation {} reverted", receipt.transaction_hash).into(),
            ));
        }
        submission.transactions.push(receipt.transaction_hash);
        Ok(submission)
    }
}

/// The AnomaVerifier on anvil, which executes an action with random tags in each new block. Anvil mines a block for
/// each transaction.
struct AnvilSettlement {
    chain: Chain,
    reader: RpcChainReader,
    /// The anvil snapshot before each block that `add_block` added, in order.
    snapshots: Vec<U256>,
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
        self.snapshots.push(snapshot);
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
        Ok(())
    }

    async fn replace_last_block(&mut self) -> Result<(), SuiteError> {
        let snapshot = self.snapshots.pop().ok_or("no block to replace")?;
        let reverted: bool = self
            .chain
            .provider()
            .raw_request("evm_revert".into(), (snapshot,))
            .await?;
        if !reverted {
            return Err("anvil did not revert to the snapshot".into());
        }
        self.add_block().await
    }
}

//! The contract test suite of `crates/solver-service/src/testing.rs` for `AlloySubmitter`, on anvil. The AnomaVerifier
//! has a mock Groth16 verifier, so that the transactions of the tests need no proof. The gas key is a new key that each
//! test makes. Behind `slow-tests`: it needs forge and anvil.

#![cfg(feature = "slow-tests")]

use alloy::primitives::{Address, U256};
use alloy::providers::Provider;
use alloy::signers::local::PrivateKeySigner;
use anoma_arm::Fr;
use anoma_arm::action::{Action, ResourceInstance};
use anoma_arm::app_data::AppData;
use anoma_arm::digest::Deployment;
use anoma_arm::field::from_bytes;
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_prover::Transaction;
use anoma_solver_service::submitter::{AlloySubmitter, SubmitterError, TransactionSubmitter};
use anoma_solver_service::testing::{self, SuiteError};
use ark_ff::UniformRand;
use rand_core::OsRng;
use tempfile::TempDir;

#[tokio::test]
async fn alloy_submitter_passes_the_transaction_submitter_suite() -> Result<(), SuiteError> {
    let work = TempDir::new()?;
    let chain = Chain::deploy_with_mock_verifier(work.path(), ANVIL_CHAIN_ID).await?;
    let signer = PrivateKeySigner::random();
    fund(&chain, signer.address()).await?;
    let submitter = AlloySubmitter::new(chain.provider(), signer, chain.deployment).await?;
    testing::transaction_submitter(&submitter, &transaction(&chain).await?).await
}

#[tokio::test]
async fn alloy_submitter_errors_on_a_provider_of_another_chain() -> Result<(), SuiteError> {
    let work = TempDir::new()?;
    let chain = Chain::deploy_with_mock_verifier(work.path(), ANVIL_CHAIN_ID).await?;
    let expected = ANVIL_CHAIN_ID + 1;
    let deployment = Deployment {
        chain_id: expected,
        ..chain.deployment
    };
    let result =
        AlloySubmitter::new(chain.provider(), PrivateKeySigner::random(), deployment).await;
    assert!(
        matches!(
            result,
            Err(SubmitterError::WrongChain { expected: e, found: ANVIL_CHAIN_ID }) if e == expected
        ),
        "{result:?}"
    );
    Ok(())
}

#[tokio::test]
async fn alloy_submitter_send_errors_on_a_gas_address_with_no_funds() -> Result<(), SuiteError> {
    let work = TempDir::new()?;
    let chain = Chain::deploy_with_mock_verifier(work.path(), ANVIL_CHAIN_ID).await?;
    let signer = PrivateKeySigner::random();
    let address = signer.address();
    let balance = chain.provider().get_balance(address).await?;
    assert_eq!(balance, U256::ZERO, "a new key has no funds");
    let submitter = AlloySubmitter::new(chain.provider(), signer, chain.deployment).await?;

    let result = submitter.send(&transaction(&chain).await?).await;
    assert!(
        matches!(result, Err(SubmitterError::InsufficientFunds { address: a }) if a == address),
        "{result:?}"
    );
    Ok(())
}

/// Gives `address` one ether with the anvil RPC, for the gas of the tests.
async fn fund(chain: &Chain, address: Address) -> Result<(), SuiteError> {
    let ether = U256::from(10).pow(U256::from(18));
    chain
        .provider()
        .raw_request::<_, ()>("anvil_setBalance".into(), (address, ether))
        .await?;
    Ok(())
}

/// A transaction with one action that consumes a resource at the latest root and creates one, with new random tags.
async fn transaction(chain: &Chain) -> Result<Transaction, SuiteError> {
    let root = chain.verifier.latestCommitmentTreeRoot().call().await?;
    let resource = |is_consumed: bool, commitment_tree_root: Fr| ResourceInstance {
        is_consumed,
        tag: Fr::rand(&mut OsRng),
        logic_ref: Fr::rand(&mut OsRng),
        commitment_tree_root,
        app_data: AppData::default(),
    };
    let action = Action {
        resources: vec![
            resource(true, from_bytes(root.0)?),
            resource(false, Fr::from(0u64)),
        ],
    };
    Ok(chain.unproved(vec![action]))
}

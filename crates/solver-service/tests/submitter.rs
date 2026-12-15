//! The memory submitter passes the contract test suite of the transaction submitter, and holds, mines, drops and
//! reverts transactions as a test sets it.

use anoma_arm::Fr;
use anoma_arm::action::{Action, ResourceInstance};
use anoma_arm::app_data::AppData;
use anoma_bindings::generated::anoma_verifier::AnomaVerifier::{
    AnomaVerifierErrors, NonExistingRoot,
};
use anoma_prover::Transaction;
use anoma_prover::root_proof_wrapper::TransactionProof;
use anoma_solver_service::submitter::{
    MemorySubmitter, Revert, SentStatus, SubmitterError, TransactionSubmitter,
};
use anoma_solver_service::testing::{self, SuiteError};
use anoma_wallet::chain::MemoryChainReader;

/// The chain ID of the memory chain.
const CHAIN_ID: u64 = 10;

#[tokio::test]
async fn memory_submitter_passes_the_transaction_submitter_suite() -> Result<(), SuiteError> {
    let submitter = MemorySubmitter::new(MemoryChainReader::new(CHAIN_ID));
    testing::transaction_submitter(&submitter, &transaction(1)).await
}

#[tokio::test]
async fn memory_submitter_puts_a_sent_transaction_in_a_block_of_its_chain() -> anyhow::Result<()> {
    let chain = MemoryChainReader::new(CHAIN_ID);
    let submitter = MemorySubmitter::new(chain.clone());

    let hash = submitter.send(&transaction(1)).await?;

    assert_eq!(chain.height(), 1, "one block for the transaction");
    assert!(matches!(
        submitter.status(hash).await?,
        SentStatus::InBlock {
            block: 0,
            success: true,
            ..
        }
    ));
    assert_eq!(submitter.sent(), [transaction(1)]);
    Ok(())
}

#[tokio::test]
async fn memory_submitter_holds_a_transaction_until_mine_or_drop_pending() -> anyhow::Result<()> {
    let chain = MemoryChainReader::new(CHAIN_ID);
    let submitter = MemorySubmitter::new(chain.clone());
    submitter.hold(true);

    let mined = submitter.send(&transaction(1)).await?;
    assert_eq!(submitter.status(mined).await?, SentStatus::Pending);
    assert_eq!(chain.height(), 0, "a held transaction is in no block");
    submitter.mine().await?;
    assert!(matches!(
        submitter.status(mined).await?,
        SentStatus::InBlock { success: true, .. }
    ));

    let dropped = submitter.send(&transaction(2)).await?;
    submitter.drop_pending();
    assert_eq!(submitter.status(dropped).await?, SentStatus::Unknown);
    submitter.mine().await?;
    assert_eq!(chain.height(), 1, "a dropped transaction is in no block");
    Ok(())
}

#[tokio::test]
async fn memory_submitter_reverts_with_the_revert_that_the_test_sets() -> anyhow::Result<()> {
    let chain = MemoryChainReader::new(CHAIN_ID);
    let submitter = MemorySubmitter::new(chain.clone());
    let revert = Revert::Verifier(AnomaVerifierErrors::NonExistingRoot(NonExistingRoot {
        root: [7; 32].into(),
    }));
    submitter.set_revert(Some(revert.clone()));

    let estimate = submitter.estimate(&transaction(1)).await;
    assert!(
        matches!(&estimate, Err(SubmitterError::Reverts { error }) if *error == revert),
        "{estimate:?}"
    );
    let hash = submitter.send(&transaction(1)).await?;
    assert!(matches!(
        submitter.status(hash).await?,
        SentStatus::InBlock { success: false, .. }
    ));
    assert_eq!(chain.height(), 0, "a reverted transaction adds no block");

    submitter.set_revert(None);
    assert!(submitter.estimate(&transaction(1)).await.is_ok());
    Ok(())
}

#[tokio::test]
async fn memory_submitter_reverts_an_empty_transaction() -> anyhow::Result<()> {
    let submitter = MemorySubmitter::new(MemoryChainReader::new(CHAIN_ID));
    let empty = Transaction {
        actions: Vec::new(),
        ..transaction(1)
    };

    let estimate = submitter.estimate(&empty).await;

    assert!(
        matches!(
            estimate,
            Err(SubmitterError::Reverts {
                error: Revert::Verifier(AnomaVerifierErrors::EmptyTransactionNotAllowed(_))
            })
        ),
        "{estimate:?}"
    );
    Ok(())
}

/// A transaction of one action that consumes the resource of the nullifier `seed` and creates one resource. The memory
/// chain checks no proof.
fn transaction(seed: u64) -> Transaction {
    let resource = |is_consumed: bool, tag: u64| ResourceInstance {
        is_consumed,
        tag: Fr::from(tag),
        logic_ref: Fr::from(0u64),
        commitment_tree_root: Fr::from(0u64),
        app_data: AppData::default(),
    };
    Transaction {
        actions: vec![Action {
            resources: vec![resource(true, seed), resource(false, seed + 1000)],
        }],
        proof: TransactionProof {
            bytes: Vec::new(),
            public_inputs: Vec::new(),
        },
    }
}

//! The contract test suite of the transaction submitter (contracts/interfaces.md, TransactionSubmitter; 001 D15). The
//! suite takes the submitter as a generic parameter, so that each implementation passes the same tests: the memory
//! submitter in the tests of this crate, and the alloy submitter on anvil in `crates/integration-test`. It panics on a
//! failed check.

use std::time::Duration;

use alloy::primitives::keccak256;
use anoma_bindings::generated::anoma_verifier::AnomaVerifier::AnomaVerifierErrors;
use anoma_prover::Transaction;

use crate::submitter::{Revert, SentStatus, SubmitterError, TransactionSubmitter};

/// The error of a suite: an error of the implementation under test.
pub type SuiteError = Box<dyn std::error::Error + Send + Sync>;

/// How long the suite waits for a sent transaction to be in a block.
const BLOCK_TIMEOUT: Duration = Duration::from_secs(30);

/// The `TransactionSubmitter` contract tests. `transaction` is a valid transaction whose nullifiers the settlement chain
/// does not have.
pub async fn transaction_submitter<T: TransactionSubmitter<Error = SubmitterError>>(
    submitter: &T,
    transaction: &Transaction,
) -> Result<(), SuiteError> {
    let estimate = submitter.estimate(transaction).await?;
    assert!(estimate > 0, "a valid transaction has a gas estimate");

    let hash = submitter.send(transaction).await?;
    let status = in_block(submitter, hash).await?;
    assert!(
        matches!(status, SentStatus::InBlock { success: true, gas_used, .. } if gas_used > 0),
        "the sent transaction executes in a block: {status:?}"
    );

    let again = submitter.estimate(transaction).await;
    assert!(
        matches!(
            again,
            Err(SubmitterError::Reverts {
                error: Revert::Verifier(AnomaVerifierErrors::PreExistingNullifier(_))
            })
        ),
        "a transaction with a spent nullifier reverts with PreExistingNullifier: {again:?}"
    );

    let unknown = keccak256(b"the hash of no transaction");
    assert_eq!(
        submitter.status(unknown).await?,
        SentStatus::Unknown,
        "the status of a hash that the submitter never sent"
    );

    let digest = keccak256(b"the digest of an announcement");
    let signature = submitter.sign_announcement(digest).await?;
    assert_eq!(
        signature.recover_address_from_prehash(&digest)?,
        submitter.submitter(),
        "the signature of an announcement recovers the gas address"
    );
    Ok(())
}

/// The status of the sent transaction once it is no longer pending.
async fn in_block<T: TransactionSubmitter<Error = SubmitterError>>(
    submitter: &T,
    hash: alloy::primitives::TxHash,
) -> Result<SentStatus, SuiteError> {
    let start = tokio::time::Instant::now();
    loop {
        let status = submitter.status(hash).await?;
        if status != SentStatus::Pending {
            return Ok(status);
        }
        if start.elapsed() > BLOCK_TIMEOUT {
            return Err(format!("transaction {hash} is pending after {BLOCK_TIMEOUT:?}").into());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

//! Why a round of the solver service stops. An error of one pool does not stop a round: the report of the round has it.

use crate::submitter::SubmitterError;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the wallet of the solver fails: {0}")]
    Wallet(#[from] anoma_wallet::Error),
    #[error("the solver fails: {0}")]
    Solver(#[from] anoma_solver::Error),
    #[error("the transaction does not prove: {0}")]
    Prove(#[from] anoma_prover::Error),
    #[error(transparent)]
    Submitter(#[from] SubmitterError),
    #[error("the identity {identity} of the wallet of the solver has no current key event")]
    NoKeyEvent { identity: u32 },
    #[error("the owner key does not sign the announcement: {0}")]
    OwnerSignature(#[source] anoma_account::Error),
}

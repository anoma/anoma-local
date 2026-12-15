//! The trait of an intent pool, which holds submissions until the chain executes a transaction that fills them, and a
//! pool in memory. A submission is the proved actions of an unbalanced partial transaction. A pool checks no proof and
//! no payload; a solver checks what it takes.

mod announcement;
mod encoding;
mod memory;
mod submission;
#[cfg(feature = "testing")]
pub mod testing;

use std::fmt::Debug;
use std::future::Future;

use anoma_prover::action::ProvedAction;

pub use announcement::{
    ANNOUNCEMENT_VERSION, AnnouncementError, MinimumFee, SolverAnnouncement, SubmissionType,
};
pub use memory::{MemoryIntentPool, MemorySubmissionId};
pub use submission::{SUBMISSION_VERSION, Submission};

/// A submission in a pool: its id in the pool, and its proved actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PooledSubmission<Id> {
    pub id: Id,
    pub actions: Vec<ProvedAction>,
}

/// Holds the submissions that parties make, for the solvers.
pub trait IntentPool {
    type SubmissionId: Copy + Ord + Debug;
    type Error: std::error::Error + Send + Sync + 'static;

    fn submit(
        &mut self,
        actions: Vec<ProvedAction>,
    ) -> impl Future<Output = Result<Self::SubmissionId, Self::Error>> + Send;

    /// All submissions of the pool, in the order of submission.
    fn submissions(
        &self,
    ) -> impl Future<Output = Result<Vec<PooledSubmission<Self::SubmissionId>>, Self::Error>> + Send;

    /// Removes a submission, once the chain executes a transaction that fills it. The removal of an unknown submission
    /// does nothing.
    fn remove(
        &mut self,
        id: Self::SubmissionId,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
}

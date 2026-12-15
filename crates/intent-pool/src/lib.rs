//! The trait of an intent pool, which holds submissions and solver announcements for its lifetime, and a pool in
//! memory. A submission is the proved actions of an intent or of a partial transaction that leaves a fee. A pool checks
//! no proof, no payload and no signature; the solver and the wallet check what they read.

mod announcement;
mod encoding;
mod memory;
mod receipt;
mod submission;
#[cfg(feature = "testing")]
pub mod testing;

use std::fmt::Debug;
use std::future::Future;
use std::time::Duration;

pub use announcement::{
    ANNOUNCEMENT_VERSION, AnnouncementError, MinimumFee, SolverAnnouncement, SubmissionType,
};
pub use memory::{ManualClock, MemoryIntentPool, MemorySubmissionId};
pub use receipt::{Receipt, WithdrawalToken};
pub use submission::{SUBMISSION_VERSION, Submission};

/// A submission as a pool lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PooledSubmission<Id> {
    /// Unique in the pool.
    pub id: Id,
    pub submission: Submission,
    /// The end of its pool lifetime, in Unix seconds.
    pub expires_at: u64,
}

/// Holds the submissions of the creators and the announcements of the solvers, for the lifetime of the pool.
pub trait IntentPool {
    type SubmissionId: Clone + Ord + Debug + Send;
    type Error: std::error::Error + Send + Sync + 'static;

    /// How long the pool keeps a submission or an announcement.
    fn lifetime(&self) -> Duration;

    /// The id as bytes, as the wallet store keeps it in a receipt.
    fn id_to_bytes(id: &Self::SubmissionId) -> Vec<u8>;

    /// The id of the bytes that `id_to_bytes` gives, or `None` if they are no id of this pool.
    fn id_from_bytes(bytes: &[u8]) -> Option<Self::SubmissionId>;

    /// Puts a submission in the pool. The receipt holds the withdrawal token, a secret of the creator.
    fn submit(
        &mut self,
        submission: &Submission,
    ) -> impl Future<Output = Result<Receipt<Self::SubmissionId>, Self::Error>> + Send;

    /// The live submissions: not expired, not withdrawn, and with a blob that decodes, oldest first.
    fn submissions(
        &self,
    ) -> impl Future<Output = Result<Vec<PooledSubmission<Self::SubmissionId>>, Self::Error>> + Send;

    /// Asks the pool to drop the submission of the receipt. A solver that has it can still fill it. A receipt of another
    /// pool, or a second withdrawal, does nothing.
    fn withdraw(
        &mut self,
        receipt: &Receipt<Self::SubmissionId>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Puts an announcement in the pool, in place of the earlier ones of the same identifier where the transport can.
    fn announce(
        &mut self,
        announcement: &SolverAnnouncement,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// The live announcements as the pool has them, with no check of their signatures.
    fn announcements(
        &self,
    ) -> impl Future<Output = Result<Vec<SolverAnnouncement>, Self::Error>> + Send;
}

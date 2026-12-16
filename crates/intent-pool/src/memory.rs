//! An intent pool in memory, for tests and for a solver that gets its submissions directly.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rand_core::{OsRng, RngCore};
use zeroize::Zeroize;

use crate::{
    IntentPool, PooledSubmission, Receipt, SolverAnnouncement, Submission, WithdrawalToken,
};

/// The locator in each receipt of a memory pool. Two memory pools tell their receipts apart by the withdrawal token.
const LOCATOR: &str = "memory";

/// The number of a submission in a memory pool, in the order of submission.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemorySubmissionId(u64);

/// A pool that keeps the blob of each submission until the end of its pool lifetime, or until its withdrawal, and the
/// latest announcement of each identifier until the end of its pool lifetime.
#[derive(Clone, Debug)]
pub struct MemoryIntentPool {
    lifetime: Duration,
    clock: Clock,
    submissions: BTreeMap<MemorySubmissionId, Stored>,
    next_id: u64,
    /// The latest announcement of each identifier, with the end of its pool lifetime.
    announcements: BTreeMap<String, (SolverAnnouncement, u64)>,
}

/// A Unix time in seconds that the caller sets. The clones share the time.
#[derive(Clone, Debug)]
pub struct ManualClock(Arc<AtomicU64>);

#[derive(Clone, Debug)]
enum Clock {
    System,
    Manual(ManualClock),
}

#[derive(Clone, Debug)]
struct Stored {
    blob: Vec<u8>,
    expires_at: u64,
    withdrawal_token: WithdrawalToken,
}

impl IntentPool for MemoryIntentPool {
    type SubmissionId = MemorySubmissionId;
    type Error = Infallible;

    fn lifetime(&self) -> Duration {
        self.lifetime
    }

    fn id_to_bytes(id: &MemorySubmissionId) -> Vec<u8> {
        id.0.to_be_bytes().to_vec()
    }

    fn id_from_bytes(bytes: &[u8]) -> Option<MemorySubmissionId> {
        Some(MemorySubmissionId(u64::from_be_bytes(
            bytes.try_into().ok()?,
        )))
    }

    async fn submit(
        &mut self,
        submission: &Submission,
    ) -> Result<Receipt<MemorySubmissionId>, Infallible> {
        let id = MemorySubmissionId(self.next_id);
        self.next_id += 1;
        let expires_at = self.clock.now().saturating_add(self.lifetime.as_secs());
        let withdrawal_token = random_token();
        self.submissions.insert(
            id,
            Stored {
                blob: submission.to_blob(),
                expires_at,
                withdrawal_token: withdrawal_token.clone(),
            },
        );
        Ok(Receipt {
            pool: LOCATOR.to_owned(),
            id,
            expires_at,
            withdrawal_token,
        })
    }

    /// The live submissions whose blobs decode, in the order of submission. A submission is live until the time is after
    /// its expiry.
    async fn submissions(&self) -> Result<Vec<PooledSubmission<MemorySubmissionId>>, Infallible> {
        let now = self.clock.now();
        Ok(self
            .submissions
            .iter()
            .filter(|(_, stored)| now <= stored.expires_at)
            .filter_map(|(&id, stored)| {
                Some(PooledSubmission {
                    id,
                    submission: Submission::from_blob(&stored.blob)?,
                    expires_at: stored.expires_at,
                })
            })
            .collect())
    }

    /// Drops the submission if the withdrawal token of the receipt is its token.
    async fn withdraw(&mut self, receipt: &Receipt<MemorySubmissionId>) -> Result<(), Infallible> {
        let holds_token = self
            .submissions
            .get(&receipt.id)
            .is_some_and(|stored| stored.withdrawal_token == receipt.withdrawal_token);
        if receipt.pool == LOCATOR && holds_token {
            self.submissions.remove(&receipt.id);
        }
        Ok(())
    }

    async fn announce(&mut self, announcement: &SolverAnnouncement) -> Result<(), Infallible> {
        let expires_at = self.clock.now().saturating_add(self.lifetime.as_secs());
        self.announcements.insert(
            announcement.identifier.clone(),
            (announcement.clone(), expires_at),
        );
        Ok(())
    }

    /// The latest announcement of each identifier, until the time is after the end of its pool lifetime.
    async fn announcements(&self) -> Result<Vec<SolverAnnouncement>, Infallible> {
        let now = self.clock.now();
        Ok(self
            .announcements
            .values()
            .filter(|(_, expires_at)| now <= *expires_at)
            .map(|(announcement, _)| announcement.clone())
            .collect())
    }
}

impl MemoryIntentPool {
    /// A pool that reads the system clock.
    pub fn new(lifetime: Duration) -> Self {
        Self::with(lifetime, Clock::System)
    }

    /// A pool that reads the clock that the caller sets.
    pub fn with_clock(lifetime: Duration, clock: ManualClock) -> Self {
        Self::with(lifetime, Clock::Manual(clock))
    }

    fn with(lifetime: Duration, clock: Clock) -> Self {
        Self {
            lifetime,
            clock,
            submissions: BTreeMap::new(),
            next_id: 0,
            announcements: BTreeMap::new(),
        }
    }
}

impl ManualClock {
    pub fn new(now: u64) -> Self {
        Self(Arc::new(AtomicU64::new(now)))
    }

    pub fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }

    /// Moves the time forward by the whole seconds of the duration.
    pub fn advance(&self, duration: Duration) {
        self.0.fetch_add(duration.as_secs(), Ordering::SeqCst);
    }
}

impl Clock {
    fn now(&self) -> u64 {
        match self {
            Self::System => SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |time| time.as_secs()),
            Self::Manual(clock) => clock.now(),
        }
    }
}

fn random_token() -> WithdrawalToken {
    let mut bytes = [0; 32];
    OsRng.fill_bytes(&mut bytes);
    let token = WithdrawalToken::from_bytes(bytes);
    bytes.zeroize();
    token
}

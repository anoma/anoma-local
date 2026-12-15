//! The contract tests of `IntentPool` for the memory pool, with a clock that the tests move.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anoma_intent_pool::testing::{self, Pools, SuiteError, action};
use anoma_intent_pool::{IntentPool, ManualClock, MemoryIntentPool, Submission};

/// The time at the start of each test, in Unix seconds.
const START: u64 = 1_796_100_000;

/// Memory pools that read one manual clock.
struct MemoryPools {
    clock: ManualClock,
}

impl Pools for MemoryPools {
    type Pool = MemoryIntentPool;

    async fn pool(&mut self, lifetime: Duration) -> Result<MemoryIntentPool, SuiteError> {
        Ok(MemoryIntentPool::with_clock(lifetime, self.clock.clone()))
    }

    fn now(&self) -> u64 {
        self.clock.now()
    }

    async fn pass(&mut self, duration: Duration) {
        self.clock.advance(duration);
    }
}

fn pools() -> MemoryPools {
    MemoryPools {
        clock: ManualClock::new(START),
    }
}

#[tokio::test]
async fn submit_gives_a_receipt_that_expires_after_the_lifetime() -> Result<(), SuiteError> {
    testing::submit_gives_a_receipt_that_expires_after_the_lifetime(&mut pools()).await
}

#[tokio::test]
async fn submit_gives_each_submission_another_withdrawal_token() -> Result<(), SuiteError> {
    testing::submit_gives_each_submission_another_withdrawal_token(&mut pools()).await
}

#[tokio::test]
async fn submissions_gives_each_submitted_blob_back_once() -> Result<(), SuiteError> {
    testing::submissions_gives_each_submitted_blob_back_once(&mut pools()).await
}

#[tokio::test]
async fn submissions_leaves_out_a_submission_after_its_expiry() -> Result<(), SuiteError> {
    testing::submissions_leaves_out_a_submission_after_its_expiry(&mut pools()).await
}

#[tokio::test]
async fn submissions_leaves_out_a_blob_with_another_version() -> Result<(), SuiteError> {
    testing::submissions_leaves_out_a_blob_with_another_version(&mut pools()).await
}

#[tokio::test]
async fn withdraw_drops_the_submission_and_a_second_withdraw_does_nothing() -> Result<(), SuiteError>
{
    testing::withdraw_drops_the_submission_and_a_second_withdraw_does_nothing(&mut pools()).await
}

#[tokio::test]
async fn withdraw_with_a_receipt_of_another_pool_does_nothing() -> Result<(), SuiteError> {
    testing::withdraw_with_a_receipt_of_another_pool_does_nothing(&mut pools()).await
}

#[tokio::test]
async fn withdraw_with_the_id_from_its_bytes_drops_the_submission() -> Result<(), SuiteError> {
    testing::withdraw_with_the_id_from_its_bytes_drops_the_submission(&mut pools()).await
}

#[tokio::test]
async fn announcements_gives_an_announcement_back() -> Result<(), SuiteError> {
    testing::announcements_gives_an_announcement_back(&mut pools()).await
}

#[tokio::test]
async fn announcements_leaves_out_an_announcement_after_the_lifetime() -> Result<(), SuiteError> {
    testing::announcements_leaves_out_an_announcement_after_the_lifetime(&mut pools()).await
}

#[tokio::test]
async fn announce_replaces_the_earlier_announcement_of_the_identifier() -> Result<(), SuiteError> {
    let mut pool = MemoryIntentPool::new(Duration::from_secs(60));
    let (earlier, later) = (testing::announcement(1), testing::announcement(2));
    assert_eq!(
        earlier.identifier, later.identifier,
        "both announcements are of one identifier"
    );

    pool.announce(&earlier).await?;
    pool.announce(&later).await?;

    assert_eq!(pool.announcements().await?, [later]);
    Ok(())
}

#[tokio::test]
async fn submissions_lists_a_submission_at_its_expiry() -> Result<(), SuiteError> {
    let clock = ManualClock::new(START);
    let lifetime = Duration::from_secs(60);
    let mut pool = MemoryIntentPool::with_clock(lifetime, clock.clone());
    let receipt = pool.submit(&Submission::new(vec![action(0)])).await?;

    clock.advance(lifetime);

    assert_eq!(clock.now(), receipt.expires_at, "the time is the expiry");
    assert_eq!(pool.submissions().await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn new_reads_the_system_clock() -> Result<(), SuiteError> {
    let lifetime = Duration::from_secs(60);
    let mut pool = MemoryIntentPool::new(lifetime);
    let now = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|time| time.as_secs())
    };

    let before = now()?;
    let receipt = pool.submit(&Submission::new(vec![action(0)])).await?;
    let after = now()?;

    assert!(
        (before + lifetime.as_secs()..=after + lifetime.as_secs()).contains(&receipt.expires_at),
        "the receipt expires at {}, and the pool took the submission between {before} and {after}",
        receipt.expires_at
    );
    Ok(())
}

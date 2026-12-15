#![allow(dead_code)]

use std::time::Duration;

use anoma_nostr_intent_pool::NostrIntentPool;
use nostr_sdk::local_relay::LocalRelay;

/// The lifetime of the submissions of a pool that no test lets expire.
pub const LIFETIME: Duration = Duration::from_secs(3600);

pub async fn pool(relay: &LocalRelay, blossom: &str) -> anyhow::Result<NostrIntentPool> {
    Ok(NostrIntentPool::connect(&[relay.url().await], blossom.to_string(), LIFETIME).await?)
}

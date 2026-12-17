//! The pool against a relay and a Blossom server in this process: the contract tests of `IntentPool`, and the events
//! and the blobs of the Nostr pool.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use anoma_integration_test::pool::{
    RELAY_EVENT_LIMIT, blossom, blossom_refusing_deletions, false_blossom, relay, relay_refusing,
};
use anoma_intent_pool::testing::{self, Pools, SuiteError, action};
use anoma_intent_pool::{
    ANNOUNCEMENT_VERSION, IntentPool, Receipt, SUBMISSION_VERSION, Submission, WithdrawalToken,
};
use anoma_nostr_intent_pool::{
    ANNOUNCEMENT_KIND, Error, NostrIntentPool, PoolLocator, SUBMISSION_KIND,
};
use anyhow::Context;
use blossom_rs::{BlossomClient, Signer};
use nostr::event::{Event, EventBuilder, EventId, FinalizeEvent, IntoEventBuilder, Kind, Tag};
use nostr::filter::Filter;
use nostr::key::{Keys, SecretKey};
use nostr::nips::nip09::EventDeletionRequest;
use nostr::types::{RelayUrl, Timestamp};
use nostr_sdk::client::Client;
use nostr_sdk::local_relay::LocalRelay;

/// Nostr pools, each on a relay and a Blossom server of its own, that read the system clock.
#[derive(Default)]
struct NostrPools {
    relays: Vec<LocalRelay>,
}

impl Pools for NostrPools {
    type Pool = NostrIntentPool;

    async fn pool(&mut self, lifetime: Duration) -> Result<NostrIntentPool, SuiteError> {
        let relay = relay().await?;
        let pool = NostrIntentPool::connect(&[relay.url().await], blossom().await?, lifetime)
            .await?
            .with_announcement_keys(Keys::generate());
        self.relays.push(relay);
        Ok(pool)
    }

    fn now(&self) -> u64 {
        Timestamp::now().as_secs()
    }

    async fn pass(&mut self, duration: Duration) {
        tokio::time::sleep(duration).await;
    }
}

#[tokio::test]
async fn submit_gives_a_receipt_that_expires_after_the_lifetime() -> Result<(), SuiteError> {
    testing::submit_gives_a_receipt_that_expires_after_the_lifetime(&mut NostrPools::default())
        .await
}

#[tokio::test]
async fn submit_gives_each_submission_another_withdrawal_token() -> Result<(), SuiteError> {
    testing::submit_gives_each_submission_another_withdrawal_token(&mut NostrPools::default()).await
}

#[tokio::test]
async fn submissions_gives_each_submitted_blob_back_once() -> Result<(), SuiteError> {
    testing::submissions_gives_each_submitted_blob_back_once(&mut NostrPools::default()).await
}

#[tokio::test]
async fn submissions_leaves_out_a_submission_after_its_expiry() -> Result<(), SuiteError> {
    testing::submissions_leaves_out_a_submission_after_its_expiry(&mut NostrPools::default()).await
}

#[tokio::test]
async fn submissions_leaves_out_a_blob_with_another_version() -> Result<(), SuiteError> {
    testing::submissions_leaves_out_a_blob_with_another_version(&mut NostrPools::default()).await
}

#[tokio::test]
async fn withdraw_drops_the_submission_and_a_second_withdraw_does_nothing() -> Result<(), SuiteError>
{
    testing::withdraw_drops_the_submission_and_a_second_withdraw_does_nothing(
        &mut NostrPools::default(),
    )
    .await
}

#[tokio::test]
async fn withdraw_with_a_receipt_of_another_pool_does_nothing() -> Result<(), SuiteError> {
    testing::withdraw_with_a_receipt_of_another_pool_does_nothing(&mut NostrPools::default()).await
}

#[tokio::test]
async fn withdraw_with_the_id_from_its_bytes_drops_the_submission() -> Result<(), SuiteError> {
    testing::withdraw_with_the_id_from_its_bytes_drops_the_submission(&mut NostrPools::default())
        .await
}

#[tokio::test]
async fn announcements_gives_an_announcement_back() -> Result<(), SuiteError> {
    testing::announcements_gives_an_announcement_back(&mut NostrPools::default()).await
}

#[tokio::test]
async fn announcements_leaves_out_an_announcement_after_the_lifetime() -> Result<(), SuiteError> {
    testing::announcements_leaves_out_an_announcement_after_the_lifetime(&mut NostrPools::default())
        .await
}

#[tokio::test]
async fn announce_publishes_an_addressable_event_of_the_announcement_keys() -> anyhow::Result<()> {
    let relay = relay().await?;
    let keys = Keys::generate();
    let mut pool = common::pool(&relay, &blossom().await?)
        .await?
        .with_announcement_keys(keys.clone());
    let announcement = testing::announcement(1);

    let before = Timestamp::now();
    pool.announce(&announcement).await?;
    let after = Timestamp::now();

    let events = client(&relay)
        .await?
        .fetch_events(Filter::new().kind(ANNOUNCEMENT_KIND))
        .await?;
    assert_eq!(events.len(), 1);
    let event = events
        .iter()
        .next()
        .context("the relay holds the announcement")?;
    assert!(ANNOUNCEMENT_KIND.is_addressable());
    assert_eq!(event.pubkey, keys.public_key());
    assert_eq!(event.content, announcement.to_json());
    let tags: Vec<(&str, Option<&str>)> = event
        .tags
        .iter()
        .map(|tag| (tag.kind(), tag.content()))
        .collect();
    assert_eq!(tags.len(), 3, "{tags:?}");
    assert_eq!(tags[0], ("d", Some(announcement.identifier.as_str())));
    assert_eq!(
        tags[1],
        ("v", Some(ANNOUNCEMENT_VERSION.to_string().as_str()))
    );
    let expiration = event.tags.expiration().context("the event expires")?;
    assert!(
        (before + common::LIFETIME..=after + common::LIFETIME).contains(&expiration),
        "the announcement expires at the end of the pool lifetime"
    );
    Ok(())
}

#[tokio::test]
async fn announce_replaces_the_earlier_announcement_of_the_identifier_and_the_key()
-> anyhow::Result<()> {
    let relay = relay().await?;
    let blossom = blossom().await?;
    let keys = Keys::generate();
    let (earlier, later) = (testing::announcement(1), testing::announcement(2));
    common::pool(&relay, &blossom)
        .await?
        .with_announcement_keys(keys.clone())
        .announce(&earlier)
        .await?;

    common::pool(&relay, &blossom)
        .await?
        .with_announcement_keys(keys)
        .announce(&later)
        .await?;

    assert_eq!(
        common::pool(&relay, &blossom)
            .await?
            .announcements()
            .await?,
        [later]
    );
    Ok(())
}

#[tokio::test]
async fn announce_replaces_an_earlier_announcement_with_a_later_creation_time() -> anyhow::Result<()>
{
    let relay = relay().await?;
    let blossom = blossom().await?;
    let keys = Keys::generate();
    let (earlier, later) = (testing::announcement(1), testing::announcement(2));
    let ahead = Timestamp::now() + Duration::from_secs(60);
    let event = EventBuilder::new(ANNOUNCEMENT_KIND, earlier.to_json())
        .tag(Tag::identifier(&earlier.identifier))
        .tag(Tag::custom("v", [earlier.version.to_string()]))
        .tag(Tag::expiration(ahead + common::LIFETIME))
        .custom_created_at(ahead)
        .finalize(&keys)?;
    client(&relay).await?.send_event(&event).await?;
    assert_eq!(
        common::pool(&relay, &blossom)
            .await?
            .announcements()
            .await?,
        [earlier],
        "the relay holds the earlier announcement with the later creation time"
    );

    common::pool(&relay, &blossom)
        .await?
        .with_announcement_keys(keys)
        .announce(&later)
        .await?;

    assert_eq!(
        common::pool(&relay, &blossom)
            .await?
            .announcements()
            .await?,
        [later]
    );
    Ok(())
}

#[tokio::test]
async fn announce_without_announcement_keys_fails() -> anyhow::Result<()> {
    let relay = relay().await?;
    let mut pool = common::pool(&relay, &blossom().await?).await?;

    let result = pool.announce(&testing::announcement(1)).await;

    assert!(
        matches!(result, Err(Error::NoAnnouncementKeys)),
        "{result:?}"
    );
    Ok(())
}

#[tokio::test]
async fn announcements_skips_an_event_that_is_not_an_announcement_of_its_identifier()
-> anyhow::Result<()> {
    let relay = relay().await?;
    let pool = common::pool(&relay, &blossom().await?).await?;
    let announcement = testing::announcement(1);
    let expiration = Timestamp::now() + common::LIFETIME;
    let event = |content: String, identifier: &str| {
        EventBuilder::new(ANNOUNCEMENT_KIND, content)
            .tag(Tag::identifier(identifier))
            .tag(Tag::custom("v", [ANNOUNCEMENT_VERSION.to_string()]))
            .tag(Tag::expiration(expiration))
            .finalize(&Keys::generate())
    };
    let other_identifier = "anoma:1:eip155:31337:0x3C44CdDdB6a900fa2b585dd299e03d12FA4293BC";
    assert_ne!(announcement.identifier, other_identifier);

    for event in [
        event(announcement.to_json(), &announcement.identifier)?,
        event(announcement.to_json(), other_identifier)?,
        event("{}".into(), &announcement.identifier)?,
    ] {
        client(&relay).await?.send_event(&event).await?;
    }

    assert_eq!(pool.announcements().await?, [announcement]);
    Ok(())
}

#[tokio::test]
async fn submissions_lists_the_submissions_that_another_pool_put_on_the_relays()
-> anyhow::Result<()> {
    let relay = relay().await?;
    let blossom = blossom().await?;
    let mut party = common::pool(&relay, &blossom).await?;
    let solver = common::pool(&relay, &blossom).await?;
    let submissions = [
        Submission::new(vec![action(0)]),
        Submission::new(vec![action(1), action(2)]),
    ];
    let base64_length = submissions[0].to_blob().len().div_ceil(3) * 4;
    assert!(
        base64_length > RELAY_EVENT_LIMIT,
        "one action in base64 is larger than the relay takes in an event"
    );

    let mut submitted = BTreeMap::new();
    for submission in &submissions {
        submitted.insert(party.submit(submission).await?.id, submission.clone());
    }

    let listed: BTreeMap<_, _> = solver
        .submissions()
        .await?
        .into_iter()
        .map(|pooled| (pooled.id, pooled.submission))
        .collect();
    assert_eq!(listed, submitted);
    Ok(())
}

#[tokio::test]
async fn submit_signs_each_submission_with_the_key_of_its_token_and_tags_only_the_blob()
-> anyhow::Result<()> {
    let relay = relay().await?;
    let blossom = blossom().await?;
    let mut party = common::pool(&relay, &blossom).await?;
    let submission = Submission::new(vec![action(0)]);
    let receipts: BTreeMap<EventId, Receipt<EventId>> = [
        party.submit(&submission).await?,
        party.submit(&submission).await?,
    ]
    .into_iter()
    .map(|receipt| (receipt.id, receipt))
    .collect();

    let events = client(&relay)
        .await?
        .fetch_events(Filter::new().kind(SUBMISSION_KIND))
        .await?;

    assert_eq!(events.len(), receipts.len());
    let authors: BTreeSet<_> = events.iter().map(|event| event.pubkey).collect();
    assert_eq!(
        authors.len(),
        receipts.len(),
        "no two submissions share a key"
    );
    let blob_hash = hex::encode(submission.blob_hash());
    let version = SUBMISSION_VERSION.to_string();
    for event in &events {
        let receipt = &receipts[&event.id];
        assert_eq!(
            event.pubkey,
            key(&receipt.withdrawal_token)?.public_key(),
            "the withdrawal token is the key of the event"
        );
        assert_eq!(event.content, "");
        let tags: Vec<(&str, Option<&str>)> = event
            .tags
            .iter()
            .map(|tag| (tag.kind(), tag.content()))
            .collect();
        let expiration = receipt.expires_at.to_string();
        assert_eq!(
            tags,
            [
                ("x", Some(blob_hash.as_str())),
                ("v", Some(version.as_str())),
                ("expiration", Some(expiration.as_str())),
            ]
        );
    }
    Ok(())
}

#[tokio::test]
async fn submit_deletes_the_blob_if_no_relay_takes_the_submission_event() -> anyhow::Result<()> {
    let (relay, _) = relay_refusing(SUBMISSION_KIND).await?;
    let blossom = blossom().await?;
    let mut party = common::pool(&relay, &blossom).await?;
    let submission = Submission::new(vec![action(0)]);

    let refused = party.submit(&submission).await;

    assert!(
        matches!(refused, Err(Error::NotAccepted { .. })),
        "{refused:?}"
    );
    assert!(
        !blob_exists(&blossom, &submission).await?,
        "the blob is deleted"
    );
    Ok(())
}

#[tokio::test]
async fn withdraw_with_a_receipt_of_an_earlier_run_withdraws_from_all_pools_and_deletes_the_blob()
-> anyhow::Result<()> {
    let relay = relay().await?;
    let blossom = blossom().await?;
    let solver = common::pool(&relay, &blossom).await?;
    let withdrawn_submission = Submission::new(vec![action(0)]);
    let (withdrawn, kept) = {
        let mut earlier_run = common::pool(&relay, &blossom).await?;
        (
            earlier_run.submit(&withdrawn_submission).await?,
            earlier_run
                .submit(&Submission::new(vec![action(1)]))
                .await?,
        )
    };
    assert_eq!(
        listed(&solver).await?,
        [withdrawn.id, kept.id].into(),
        "the solver lists both submissions"
    );

    common::pool(&relay, &blossom)
        .await?
        .withdraw(&withdrawn)
        .await?;

    assert_eq!(listed(&solver).await?, [kept.id].into());
    assert!(
        !blob_exists(&blossom, &withdrawn_submission).await?,
        "the blob is deleted"
    );
    Ok(())
}

#[tokio::test]
async fn withdraw_with_a_receipt_of_a_pool_on_the_same_relay_and_another_blossom_server_does_nothing()
-> anyhow::Result<()> {
    let relay = relay().await?;
    let (blossom, other_blossom) = (blossom().await?, blossom().await?);
    let mut party = common::pool(&relay, &blossom).await?;
    let submission = Submission::new(vec![action(0)]);
    let receipt = party.submit(&submission).await?;

    common::pool(&relay, &other_blossom)
        .await?
        .withdraw(&receipt)
        .await?;

    assert_eq!(listed(&party).await?, [receipt.id].into());
    assert!(blob_exists(&blossom, &submission).await?, "the blob stays");
    Ok(())
}

#[tokio::test]
async fn withdraw_with_a_receipt_of_the_pool_in_another_spelling_drops_the_submission()
-> anyhow::Result<()> {
    let relay = relay().await?;
    let blossom = blossom().await?;
    let mut party = common::pool(&relay, &blossom).await?;
    let submission = Submission::new(vec![action(0)]);
    let receipt = party.submit(&submission).await?;
    let spelling = PoolLocator {
        relays: vec![RelayUrl::parse(&format!("{}/", relay.url().await))?],
        blossom_server: format!("{blossom}/"),
    };
    assert_ne!(
        receipt.pool,
        spelling.to_string(),
        "the receipt names the pool in another spelling"
    );

    NostrIntentPool::connect(&spelling.relays, spelling.blossom_server, common::LIFETIME)
        .await?
        .withdraw(&receipt)
        .await?;

    assert_eq!(listed(&party).await?, BTreeSet::new());
    assert!(
        !blob_exists(&blossom, &submission).await?,
        "the blob is deleted"
    );
    Ok(())
}

#[tokio::test]
async fn withdraw_again_after_a_refused_blob_deletion_deletes_the_blob_and_publishes_the_deletion_request()
-> anyhow::Result<()> {
    let relay = relay().await?;
    let (blossom, refusal) = blossom_refusing_deletions().await?;
    let mut party = common::pool(&relay, &blossom).await?;
    let submission = Submission::new(vec![action(0)]);
    let receipt = party.submit(&submission).await?;
    let refused = party.withdraw(&receipt).await;
    assert!(matches!(refused, Err(Error::Delete { .. })), "{refused:?}");
    assert!(
        blob_exists(&blossom, &submission).await?,
        "the refused withdrawal leaves the blob"
    );
    assert_eq!(
        deletion_requests(&relay).await?,
        0,
        "the refused withdrawal publishes no deletion request"
    );

    refusal.end();
    party.withdraw(&receipt).await?;

    assert!(
        !blob_exists(&blossom, &submission).await?,
        "the blob is deleted"
    );
    assert_eq!(deletion_requests(&relay).await?, 1);
    Ok(())
}

#[tokio::test]
async fn withdraw_again_after_a_refused_deletion_request_publishes_it() -> anyhow::Result<()> {
    let (relay, refusal) = relay_refusing(Kind::EventDeletion).await?;
    let blossom = blossom().await?;
    let mut party = common::pool(&relay, &blossom).await?;
    let submission = Submission::new(vec![action(0)]);
    let receipt = party.submit(&submission).await?;
    let refused = party.withdraw(&receipt).await;
    assert!(
        matches!(refused, Err(Error::NotAccepted { .. })),
        "{refused:?}"
    );
    assert!(
        !blob_exists(&blossom, &submission).await?,
        "the refused withdrawal deletes the blob"
    );
    assert_eq!(
        deletion_requests(&relay).await?,
        0,
        "the relay holds no deletion request"
    );

    refusal.end();
    party.withdraw(&receipt).await?;

    assert_eq!(deletion_requests(&relay).await?, 1);
    Ok(())
}

#[tokio::test]
async fn withdraw_again_after_a_refused_deletion_request_publishes_it_when_another_submission_shares_the_blob()
-> anyhow::Result<()> {
    let (relay, refusal) = relay_refusing(Kind::EventDeletion).await?;
    let blossom = blossom().await?;
    let mut party = common::pool(&relay, &blossom).await?;
    let submission = Submission::new(vec![action(0)]);
    let receipt = party.submit(&submission).await?;
    let kept = party.submit(&submission).await?;
    let refused = party.withdraw(&receipt).await;
    assert!(
        matches!(refused, Err(Error::NotAccepted { .. })),
        "{refused:?}"
    );

    refusal.end();
    party.withdraw(&receipt).await?;

    assert_eq!(listed(&party).await?, [kept.id].into());
    assert!(
        blob_exists(&blossom, &submission).await?,
        "the other submission keeps the blob"
    );
    Ok(())
}

#[tokio::test]
async fn withdraw_with_a_token_that_is_not_the_key_of_the_submission_does_nothing()
-> anyhow::Result<()> {
    let relay = relay().await?;
    let blossom = blossom().await?;
    let mut party = common::pool(&relay, &blossom).await?;
    let submission = Submission::new(vec![action(0)]);
    let receipt = party.submit(&submission).await?;
    let forged = Receipt {
        withdrawal_token: WithdrawalToken::from_bytes(
            Keys::generate().secret_key().to_secret_bytes(),
        ),
        ..receipt.clone()
    };

    common::pool(&relay, &blossom)
        .await?
        .withdraw(&forged)
        .await?;

    assert_eq!(listed(&party).await?, [receipt.id].into());
    assert!(blob_exists(&blossom, &submission).await?, "the blob stays");
    Ok(())
}

#[tokio::test]
async fn submissions_leaves_out_an_event_with_another_version_tag() -> anyhow::Result<()> {
    let relay = relay().await?;
    let blossom = blossom().await?;
    let pool = common::pool(&relay, &blossom).await?;
    let blob = Submission::new(vec![action(0)]).to_blob();
    upload(&blossom, &blob).await?;
    let current = submission(&Keys::generate(), &blob)?;
    let other_version = submission_of_version(&Keys::generate(), &blob, SUBMISSION_VERSION + 1)?;

    for event in [&current, &other_version] {
        client(&relay).await?.send_event(event).await?;
    }

    assert_eq!(listed(&pool).await?, [current.id].into());
    Ok(())
}

#[tokio::test]
async fn submissions_skips_a_submission_that_a_deletion_request_on_another_relay_withdraws()
-> anyhow::Result<()> {
    let (keeping, deleting) = (relay().await?, relay().await?);
    let blossom = blossom().await?;
    let keys = Keys::generate();
    let blob = Submission::new(vec![action(0)]).to_blob();
    upload(&blossom, &blob).await?;
    let submission = submission(&keys, &blob)?;
    for relay in [&keeping, &deleting] {
        client(relay).await?.send_event(&submission).await?;
    }
    let relays = [keeping.url().await, deleting.url().await];
    let solver = NostrIntentPool::connect(&relays, blossom, common::LIFETIME).await?;
    assert_eq!(
        listed(&solver).await?,
        [submission.id].into(),
        "the solver lists the submission"
    );

    client(&deleting)
        .await?
        .send_event(&deletion(&keys, submission.id)?)
        .await?;

    assert_eq!(
        client(&keeping)
            .await?
            .fetch_events(Filter::new().kind(SUBMISSION_KIND))
            .await?
            .len(),
        1,
        "one relay still holds the submission"
    );
    assert_eq!(listed(&solver).await?, BTreeSet::new());
    Ok(())
}

#[tokio::test]
async fn submissions_ignores_a_deletion_request_of_another_key() -> anyhow::Result<()> {
    // A relay refuses a deletion request for an event of another key that it holds, but not one for an event that it
    // does not hold.
    let (holding, other) = (relay().await?, relay().await?);
    let blossom = blossom().await?;
    let mut party = common::pool(&holding, &blossom).await?;
    let id = party.submit(&Submission::new(vec![action(0)])).await?.id;
    let relays = [holding.url().await, other.url().await];
    let solver = NostrIntentPool::connect(&relays, blossom, common::LIFETIME).await?;

    client(&other)
        .await?
        .send_event(&deletion(&Keys::generate(), id)?)
        .await?;

    assert_eq!(
        client(&other)
            .await?
            .fetch_events(Filter::new().kind(Kind::EventDeletion))
            .await?
            .len(),
        1,
        "a relay of the solver holds the deletion request"
    );
    assert_eq!(listed(&solver).await?, [id].into());
    Ok(())
}

#[tokio::test]
async fn submissions_skips_a_submission_whose_blob_does_not_have_its_hash() -> anyhow::Result<()> {
    let relay = relay().await?;
    let blob = Submission::new(vec![action(0)]).to_blob();
    let mut other_blob = blob.clone();
    other_blob.push(0);
    let blossom = false_blossom(other_blob.leak()).await?;
    let pool = common::pool(&relay, &blossom).await?;

    let submission = submission(&Keys::generate(), &blob)?;
    client(&relay).await?.send_event(&submission).await?;
    assert_eq!(
        client(&relay)
            .await?
            .fetch_events(Filter::new().kind(SUBMISSION_KIND))
            .await?
            .len(),
        1,
        "the relay holds the submission"
    );

    assert_eq!(listed(&pool).await?, BTreeSet::new());
    Ok(())
}

/// A submission event of the keys that names the blob, as the pool publishes it.
fn submission(keys: &Keys, blob: &[u8]) -> anyhow::Result<Event> {
    submission_of_version(keys, blob, SUBMISSION_VERSION)
}

/// A submission event of the keys that names the blob, with the version in its `v` tag.
fn submission_of_version(keys: &Keys, blob: &[u8], version: u8) -> anyhow::Result<Event> {
    let submission =
        Submission::from_blob(blob).ok_or_else(|| anyhow::anyhow!("the blob does not decode"))?;
    Ok(EventBuilder::new(SUBMISSION_KIND, "")
        .tag(Tag::custom("x", [hex::encode(submission.blob_hash())]))
        .tag(Tag::custom("v", [version.to_string()]))
        .tag(Tag::expiration(Timestamp::now() + common::LIFETIME))
        .finalize(keys)?)
}

/// A deletion request of the keys for the submission event, as the pool publishes it.
fn deletion(keys: &Keys, id: EventId) -> anyhow::Result<Event> {
    Ok(EventDeletionRequest::new()
        .id(id)
        .into_event_builder()
        .tag(Tag::custom("k", [SUBMISSION_KIND.as_u16().to_string()]))
        .finalize(keys)?)
}

/// The Nostr key of a withdrawal token.
fn key(token: &WithdrawalToken) -> anyhow::Result<Keys> {
    Ok(Keys::new(SecretKey::from_slice(token.as_bytes())?))
}

async fn upload(blossom: &str, blob: &[u8]) -> anyhow::Result<()> {
    BlossomClient::new(vec![blossom.to_owned()], Signer::generate())
        .upload(blob, "application/octet-stream")
        .await
        .map_err(anyhow::Error::msg)?;
    Ok(())
}

async fn blob_exists(blossom: &str, submission: &Submission) -> anyhow::Result<bool> {
    BlossomClient::new(vec![blossom.to_owned()], Signer::generate())
        .exists(&hex::encode(submission.blob_hash()))
        .await
        .map_err(anyhow::Error::msg)
}

/// A client of the relay with no key of its own.
async fn client(relay: &LocalRelay) -> anyhow::Result<Client> {
    let client = Client::default();
    client.add_relay(relay.url().await).await?;
    client.connect().and_wait(Duration::from_secs(10)).await;
    Ok(client)
}

/// The number of deletion requests on the relay.
async fn deletion_requests(relay: &LocalRelay) -> anyhow::Result<usize> {
    Ok(client(relay)
        .await?
        .fetch_events(Filter::new().kind(Kind::EventDeletion))
        .await?
        .len())
}

async fn listed(pool: &NostrIntentPool) -> anyhow::Result<BTreeSet<EventId>> {
    Ok(pool
        .submissions()
        .await?
        .into_iter()
        .map(|submission| submission.id)
        .collect())
}

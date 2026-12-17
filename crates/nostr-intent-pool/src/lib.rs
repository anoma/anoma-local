//! An intent pool on Nostr relays. Each submission is an event signed with a new key, so the submissions of one party
//! do not share a key. The event names the SHA-256 hash of a blob on a Blossom server, and the blob holds the proved
//! actions: an action of two resources is about 51 KB, more than many relays take in an event. The pool checks no proof
//! and no payload; a solver checks what it lists.
//!
//! The secret key of a submission event is the withdrawal token, so the pool keeps no state of its submissions. A
//! withdrawal deletes the blob and publishes a NIP-09 deletion request. Neither a withdrawal nor an expiration stops a
//! solver that holds the actions: only the nullifiers on the chain do.
//!
//! An announcement is an addressable event of a Nostr key that the solver keeps, so a relay keeps only the latest
//! announcement of each key and identifier.

mod blossom;
mod event;
mod locator;

use std::collections::HashMap;
use std::time::Duration;

use anoma_intent_pool::{
    IntentPool, PooledSubmission, Receipt, SolverAnnouncement, Submission, WithdrawalToken,
};
use blossom_rs::BlossomClient;
use nostr::event::{Event, EventId};
use nostr::filter::Filter;
use nostr::key::{Keys, SecretKey};
use nostr::types::{RelayUrl, Timestamp};
use nostr_sdk::client::Client;

pub use event::{ANNOUNCEMENT_KIND, SUBMISSION_KIND};
pub use locator::{LocatorError, PoolLocator};

/// How long the pool waits for a relay to connect, to answer a query, or to accept an event.
const TIMEOUT: Duration = Duration::from_secs(10);

/// The content type of a blob.
const BLOB_TYPE: &str = "application/octet-stream";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Relay(#[from] nostr_sdk::error::Error),
    #[error("cannot sign the event: {0}")]
    Sign(#[from] nostr::error::Error),
    #[error("no relay accepts event {id}: {failures:?}")]
    NotAccepted {
        id: EventId,
        failures: HashMap<RelayUrl, String>,
    },
    #[error("the Blossom server does not store blob {blob_hash}: {reason}")]
    Upload { blob_hash: String, reason: String },
    #[error("the Blossom server does not delete blob {blob_hash}: {reason}")]
    Delete { blob_hash: String, reason: String },
    #[error("the pool has no Nostr key to sign an announcement")]
    NoAnnouncementKeys,
}

/// The relays and the Blossom server of the pool, and the key of the announcements.
pub struct NostrIntentPool {
    client: Client,
    locator: PoolLocator,
    blossom_server: String,
    /// Downloads with one new key, which the Blossom server sees in each request of this pool.
    downloader: BlossomClient,
    lifetime: Duration,
    announcement_keys: Option<Keys>,
}

impl IntentPool for NostrIntentPool {
    type SubmissionId = EventId;
    type Error = Error;

    fn lifetime(&self) -> Duration {
        self.lifetime
    }

    fn id_to_bytes(id: &EventId) -> Vec<u8> {
        id.as_bytes().to_vec()
    }

    fn id_from_bytes(bytes: &[u8]) -> Option<EventId> {
        EventId::from_slice(bytes).ok()
    }

    /// Stores the blob with a new key, then publishes a submission event of that key that names the blob. The secret key
    /// is the withdrawal token. If no relay takes the event, it tries to delete the blob before it gives the error.
    async fn submit(&mut self, submission: &Submission) -> Result<Receipt<EventId>, Error> {
        let keys = Keys::generate();
        let blob_hash = submission.blob_hash();
        let expiration = Timestamp::now() + self.lifetime;
        let event = event::submission(&keys, blob_hash, submission.version, expiration)?;
        let blob_hash = hex::encode(blob_hash);
        blossom::client(&self.blossom_server, keys.clone())
            .upload(&submission.to_blob(), BLOB_TYPE)
            .await
            .map_err(|reason| Error::Upload {
                blob_hash: blob_hash.clone(),
                reason,
            })?;
        if let Err(error) = self.publish(&event).await {
            // The error drops the key, so no withdrawal can delete the blob later; the publish error is the one to give.
            let _ = self.delete_blob(&keys, blob_hash).await;
            return Err(error);
        }
        Ok(Receipt {
            pool: self.locator.to_string(),
            id: event.id,
            expires_at: expiration.as_secs(),
            withdrawal_token: WithdrawalToken::from_bytes(keys.secret_key().to_secret_bytes()),
        })
    }

    /// The submissions of version 1 on the relays, without the expired and the withdrawn ones, oldest first by the
    /// creation time of their events. It skips a submission whose blob it cannot download, or whose blob does not decode.
    async fn submissions(&self) -> Result<Vec<PooledSubmission<EventId>>, Error> {
        let events = self
            .client
            .fetch_events(event::filters())
            .timeout(TIMEOUT)
            .await?;
        let mut submissions = Vec::new();
        for (event, expiration) in event::live(events, Timestamp::now()) {
            if let Some(submission) = self.submission(&event).await {
                submissions.push(PooledSubmission {
                    id: event.id,
                    submission,
                    expires_at: expiration.as_secs(),
                });
            }
        }
        Ok(submissions)
    }

    /// Deletes the blob, then publishes a deletion request of the key of the token. It does nothing with a receipt of
    /// another pool, if the relays hold no submission event of that key with the id of the receipt, or if they hold its
    /// deletion request already. After an error at either step, a later withdrawal does both steps.
    async fn withdraw(&mut self, receipt: &Receipt<EventId>) -> Result<(), Error> {
        if receipt.pool.parse::<PoolLocator>().ok().as_ref() != Some(&self.locator) {
            return Ok(());
        }
        let Ok(secret_key) = SecretKey::from_slice(receipt.withdrawal_token.as_bytes()) else {
            return Ok(());
        };
        let keys = Keys::new(secret_key);
        let events = self
            .client
            .fetch_events(event::filters_of(receipt.id, keys.public_key()))
            .timeout(TIMEOUT)
            .await?;
        let Some(blob_hash) = event::not_withdrawn(events, receipt.id)
            .and_then(|submission| event::blob_hash(&submission))
        else {
            return Ok(());
        };
        self.delete_blob(&keys, hex::encode(blob_hash)).await?;
        self.publish(&event::deletion(&keys, receipt.id)?).await
    }

    /// Publishes an addressable event of the announcement keys. It fails if the pool has none.
    async fn announce(&mut self, announcement: &SolverAnnouncement) -> Result<(), Error> {
        let keys = self
            .announcement_keys
            .as_ref()
            .ok_or(Error::NoAnnouncementKeys)?;
        let created_at = self
            .announcement_time(keys, &announcement.identifier)
            .await?;
        let expiration = Timestamp::now() + self.lifetime;
        self.publish(&event::announcement(
            keys,
            announcement,
            created_at,
            expiration,
        )?)
        .await
    }

    /// The announcements on the relays that are not expired and that read as an announcement of version 1, oldest
    /// first.
    async fn announcements(&self) -> Result<Vec<SolverAnnouncement>, Error> {
        let events = self
            .client
            .fetch_events(Filter::new().kind(ANNOUNCEMENT_KIND))
            .timeout(TIMEOUT)
            .await?;
        Ok(event::announcements(events, Timestamp::now()))
    }
}

impl NostrIntentPool {
    /// Connects to the relays. Each submission that the pool makes expires `lifetime` after it.
    pub async fn connect(
        relays: &[RelayUrl],
        blossom_server: String,
        lifetime: Duration,
    ) -> Result<Self, Error> {
        let client = Client::default();
        for relay in relays {
            client.add_relay(relay).await?;
        }
        client.connect().and_wait(TIMEOUT).await;
        let locator = PoolLocator {
            relays: relays.to_vec(),
            blossom_server: blossom_server.clone(),
        };
        Ok(Self {
            client,
            locator,
            downloader: blossom::client(&blossom_server, Keys::generate()),
            blossom_server,
            lifetime,
            announcement_keys: None,
        })
    }

    /// The pool, with the Nostr key that signs its announcements.
    pub fn with_announcement_keys(mut self, keys: Keys) -> Self {
        self.announcement_keys = Some(keys);
        self
    }

    /// The creation time of a new announcement of the key and the identifier: now, or one second after the latest such
    /// announcement on the relays. A relay keeps only the addressable event with the latest creation time, in whole
    /// seconds, and of two with the same time the one with the lower id.
    async fn announcement_time(&self, keys: &Keys, identifier: &str) -> Result<Timestamp, Error> {
        let events = self
            .client
            .fetch_events(
                Filter::new()
                    .kind(ANNOUNCEMENT_KIND)
                    .author(keys.public_key())
                    .identifier(identifier),
            )
            .timeout(TIMEOUT)
            .await?;
        Ok(events
            .iter()
            .map(|event| event.created_at + Duration::from_secs(1))
            .fold(Timestamp::now(), Ord::max))
    }

    /// Deletes the blob of the key. A Blossom server can refuse a second deletion of a key, so a blob that the server
    /// does not list for the key counts as deleted.
    async fn delete_blob(&self, keys: &Keys, blob_hash: String) -> Result<(), Error> {
        let blossom = blossom::client(&self.blossom_server, keys.clone());
        let Err(reason) = blossom.delete(&blob_hash).await else {
            return Ok(());
        };
        let listed = blossom.list(&keys.public_key().to_hex()).await;
        if listed.is_ok_and(|blobs| blobs.iter().all(|blob| blob.sha256 != blob_hash)) {
            return Ok(());
        }
        Err(Error::Delete { blob_hash, reason })
    }

    /// Sends the event to all relays, and fails if no relay accepts it.
    async fn publish(&self, event: &Event) -> Result<(), Error> {
        let output = self.client.send_event(event).ok_timeout(TIMEOUT).await?;
        if output.success.is_empty() {
            return Err(Error::NotAccepted {
                id: event.id,
                failures: output.failed,
            });
        }
        Ok(())
    }

    /// The submission of the blob of a submission event, if the blob decodes. `BlossomClient::download` rejects a blob
    /// whose SHA-256 hash is not the one that the event names.
    async fn submission(&self, event: &Event) -> Option<Submission> {
        let blob_hash = event::blob_hash(event)?;
        let blob = self
            .downloader
            .download(&hex::encode(blob_hash))
            .await
            .ok()?;
        Submission::from_blob(&blob)
    }
}

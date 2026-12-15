//! The Nostr events of the pool. A submission event has no content: an `x` tag names the SHA-256 hash of its blob, and
//! a NIP-40 tag its expiration. A NIP-09 deletion request of its author withdraws it.

use std::collections::BTreeSet;

use nostr::event::{Event, EventBuilder, EventId, FinalizeEvent, IntoEventBuilder, Kind, Tag};
use nostr::filter::{Filter, SingleLetterTag};
use nostr::key::{Keys, PublicKey};
use nostr::nips::nip09::EventDeletionRequest;
use nostr::types::Timestamp;

/// The kind of a submission event. It is a regular kind, so a relay keeps each event, and no NIP assigns it.
pub const SUBMISSION_KIND: Kind = Kind::Custom(4_211);

/// The tag of the blob hash, as Blossom and NIP-94 name it.
const BLOB_HASH: &str = "x";

/// The tag of the kinds that a deletion request withdraws.
const KIND: &str = "k";

pub(crate) fn submission(
    keys: &Keys,
    blob_hash: [u8; 32],
    expiration: Timestamp,
) -> Result<Event, nostr::error::Error> {
    EventBuilder::new(SUBMISSION_KIND, "")
        .tag(Tag::custom(BLOB_HASH, [hex::encode(blob_hash)]))
        .tag(Tag::expiration(expiration))
        .finalize(keys)
}

pub(crate) fn deletion(keys: &Keys, id: EventId) -> Result<Event, nostr::error::Error> {
    EventDeletionRequest::new()
        .id(id)
        .into_event_builder()
        .tag(Tag::custom(KIND, [SUBMISSION_KIND.as_u16().to_string()]))
        .finalize(keys)
}

/// The filters of the submission events and of the deletion requests that withdraw submission events.
pub(crate) fn filters() -> [Filter; 2] {
    [
        Filter::new().kind(SUBMISSION_KIND),
        Filter::new().kind(Kind::EventDeletion).custom_tag(
            SingleLetterTag::LOWERCASE_K,
            SUBMISSION_KIND.as_u16().to_string(),
        ),
    ]
}

/// The submission events that are not expired at `now` and that no deletion request of their author names, oldest
/// first.
pub(crate) fn live(events: impl IntoIterator<Item = Event>, now: Timestamp) -> Vec<Event> {
    let (submissions, deletions): (Vec<Event>, Vec<Event>) = events
        .into_iter()
        .partition(|event| event.kind == SUBMISSION_KIND);
    let deleted: BTreeSet<(PublicKey, EventId)> = deletions
        .iter()
        .filter(|deletion| deletion.kind == Kind::EventDeletion)
        .flat_map(|deletion| deletion.tags.event_ids().map(|id| (deletion.pubkey, id)))
        .collect();
    let mut live: Vec<Event> = submissions
        .into_iter()
        .filter(|submission| {
            !submission.is_expired_at(now) && !deleted.contains(&(submission.pubkey, submission.id))
        })
        .collect();
    live.sort_by_key(|submission| (submission.created_at, submission.id));
    live
}

/// The blob hash of a submission event, if it has one `x` tag with 64 hexadecimal digits.
pub(crate) fn blob_hash(submission: &Event) -> Option<[u8; 32]> {
    let mut tags = submission.tags.iter().filter(|tag| tag.kind() == BLOB_HASH);
    let (Some(tag), None) = (tags.next(), tags.next()) else {
        return None;
    };
    let mut hash = [0; 32];
    hex::decode_to_slice(tag.content()?, &mut hash).ok()?;
    Some(hash)
}

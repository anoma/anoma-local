//! The Nostr events of the pool (contracts/formats.md, Nostr events). A submission event has no content: an `x` tag names
//! the SHA-256 hash of its blob, a `v` tag the version of the blob, and a NIP-40 tag its expiration. A NIP-09 deletion
//! request of its author withdraws it. An announcement event holds the JSON of the announcement, with a `d` tag of its
//! identifier, a `v` tag of its version and a NIP-40 tag.

use std::collections::BTreeSet;

use anoma_intent_pool::{SUBMISSION_VERSION, SolverAnnouncement};
use nostr::event::{Event, EventBuilder, EventId, FinalizeEvent, IntoEventBuilder, Kind, Tag};
use nostr::filter::{Filter, SingleLetterTag};
use nostr::key::{Keys, PublicKey};
use nostr::nips::nip09::EventDeletionRequest;
use nostr::types::Timestamp;

/// The kind of a submission event. It is a regular kind, so a relay keeps each event, and no NIP assigns it.
pub const SUBMISSION_KIND: Kind = Kind::Custom(4_211);

/// The kind of an announcement event. It is an addressable kind, so a relay keeps the latest event of each key and `d`
/// tag.
pub const ANNOUNCEMENT_KIND: Kind = Kind::Custom(34_211);

/// The tag of the blob hash, as Blossom and NIP-94 name it.
const BLOB_HASH: &str = "x";

/// The tag of the version of the blob or of the announcement.
const VERSION: &str = "v";

/// The tag of the kinds that a deletion request withdraws.
const KIND: &str = "k";

pub(crate) fn submission(
    keys: &Keys,
    blob_hash: [u8; 32],
    version: u8,
    expiration: Timestamp,
) -> Result<Event, nostr::error::Error> {
    EventBuilder::new(SUBMISSION_KIND, "")
        .tag(Tag::custom(BLOB_HASH, [hex::encode(blob_hash)]))
        .tag(Tag::custom(VERSION, [version.to_string()]))
        .tag(Tag::expiration(expiration))
        .finalize(keys)
}

pub(crate) fn announcement(
    keys: &Keys,
    announcement: &SolverAnnouncement,
    created_at: Timestamp,
    expiration: Timestamp,
) -> Result<Event, nostr::error::Error> {
    EventBuilder::new(ANNOUNCEMENT_KIND, announcement.to_json())
        .tag(Tag::identifier(&announcement.identifier))
        .tag(Tag::custom(VERSION, [announcement.version.to_string()]))
        .tag(Tag::expiration(expiration))
        .custom_created_at(created_at)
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
    [Filter::new().kind(SUBMISSION_KIND), deletions_filter()]
}

/// The filters of one submission event of the author, and of the deletion requests of the author.
pub(crate) fn filters_of(id: EventId, author: PublicKey) -> [Filter; 2] {
    [
        Filter::new().kind(SUBMISSION_KIND).id(id).author(author),
        deletions_filter().author(author),
    ]
}

/// The submission events of version 1 that are not expired at `now` and that no deletion request of their author names,
/// oldest first, with their expirations.
pub(crate) fn live(
    events: impl IntoIterator<Item = Event>,
    now: Timestamp,
) -> Vec<(Event, Timestamp)> {
    let (submissions, deleted) = split(events);
    let mut live: Vec<(Event, Timestamp)> = submissions
        .into_iter()
        .filter(|submission| {
            version(submission) == Some(SUBMISSION_VERSION)
                && !deleted.contains(&(submission.pubkey, submission.id))
        })
        .filter_map(|submission| {
            let expiration = submission.tags.expiration()?;
            (now <= expiration).then_some((submission, expiration))
        })
        .collect();
    live.sort_by_key(|(submission, _)| (submission.created_at, submission.id));
    live
}

/// The announcements of the events that are not expired at `now`, whose content is an announcement of version 1, and
/// whose `d` tag is its identifier, oldest first.
pub(crate) fn announcements(
    events: impl IntoIterator<Item = Event>,
    now: Timestamp,
) -> Vec<SolverAnnouncement> {
    let mut events: Vec<Event> = events
        .into_iter()
        .filter(|event| {
            event.kind == ANNOUNCEMENT_KIND
                && event
                    .tags
                    .expiration()
                    .is_some_and(|expiration| now <= expiration)
        })
        .collect();
    events.sort_by_key(|event| (event.created_at, event.id));
    events
        .into_iter()
        .filter_map(|event| {
            let announcement = SolverAnnouncement::from_json(&event.content).ok()?;
            (event.tags.identifier().as_deref() == Some(announcement.identifier.as_str()))
                .then_some(announcement)
        })
        .collect()
}

/// The submission event that no deletion request of its author names, if the events hold it.
pub(crate) fn not_withdrawn(events: impl IntoIterator<Item = Event>, id: EventId) -> Option<Event> {
    let (submissions, deleted) = split(events);
    submissions
        .into_iter()
        .find(|submission| submission.id == id && !deleted.contains(&(submission.pubkey, id)))
}

/// The blob hash of a submission event, if it has one `x` tag with 64 hexadecimal digits.
pub(crate) fn blob_hash(submission: &Event) -> Option<[u8; 32]> {
    let tag = single(submission, BLOB_HASH)?;
    let mut hash = [0; 32];
    hex::decode_to_slice(tag.content()?, &mut hash).ok()?;
    Some(hash)
}

fn deletions_filter() -> Filter {
    Filter::new().kind(Kind::EventDeletion).custom_tag(
        SingleLetterTag::LOWERCASE_K,
        SUBMISSION_KIND.as_u16().to_string(),
    )
}

/// The submission events, and the pairs of author and event id that a deletion request of the author names.
fn split(events: impl IntoIterator<Item = Event>) -> (Vec<Event>, BTreeSet<(PublicKey, EventId)>) {
    let (submissions, deletions): (Vec<Event>, Vec<Event>) = events
        .into_iter()
        .partition(|event| event.kind == SUBMISSION_KIND);
    let deleted = deletions
        .iter()
        .filter(|deletion| deletion.kind == Kind::EventDeletion)
        .flat_map(|deletion| deletion.tags.event_ids().map(|id| (deletion.pubkey, id)))
        .collect();
    (submissions, deleted)
}

/// The version that the one `v` tag of a submission event names.
fn version(submission: &Event) -> Option<u8> {
    single(submission, VERSION)?.content()?.parse().ok()
}

/// The tag of the kind, if the event has exactly one.
fn single<'event>(event: &'event Event, kind: &str) -> Option<&'event Tag> {
    let mut tags = event.tags.iter().filter(|tag| tag.kind() == kind);
    match (tags.next(), tags.next()) {
        (Some(tag), None) => Some(tag),
        _ => None,
    }
}

//! The submission blob of version 1 (contracts/formats.md, Submission blob): the version byte, then the encoding of the
//! proved actions.

use anoma_arm::Point;
use anoma_arm::field::coordinates;
use anoma_intent_pool::testing::action;
use anoma_intent_pool::{SUBMISSION_VERSION, Submission};
use ark_ec::AffineRepr;
use sha2::{Digest, Sha256};

/// The first resource of the first action follows the version, the count of the actions and the count of its resources.
const FIRST_RESOURCE: usize = 1 + 8 + 8;

#[test]
fn to_blob_writes_the_version_1_first() {
    let blob = Submission::new(vec![action(0)]).to_blob();

    assert_eq!(SUBMISSION_VERSION, 1);
    assert_eq!(blob[0], SUBMISSION_VERSION);
}

#[test]
fn from_blob_reads_the_submission_of_to_blob() {
    let mut larger = action(1);
    let created = larger.action.resources[1].clone();
    larger.action.resources.push(created);
    let logic_proof = larger.logic_proofs[1].clone();
    larger.logic_proofs.push(logic_proof);
    larger.delta = Point::zero();
    let submission = Submission::new(vec![action(0), larger]);
    assert_ne!(
        submission.actions[0].action.resources.len(),
        submission.actions[1].action.resources.len(),
        "the actions have different numbers of resources"
    );

    assert_eq!(
        Submission::from_blob(&submission.to_blob()),
        Some(submission)
    );
}

#[test]
fn blob_hash_is_the_sha256_hash_of_the_blob() {
    let submission = Submission::new(vec![action(0)]);

    assert_eq!(
        submission.blob_hash(),
        <[u8; 32]>::from(Sha256::digest(submission.to_blob()))
    );
}

#[test]
fn from_blob_rejects_another_version() {
    let blob = Submission::new(vec![action(0)]).to_blob();
    assert!(
        Submission::from_blob(&blob).is_some(),
        "the blob decodes unchanged"
    );
    let mut flipped = blob.clone();
    flipped[0] ^= 0xff;
    let version_2 = Submission {
        version: 2,
        ..Submission::new(vec![action(0)])
    };

    assert_eq!(Submission::from_blob(&flipped), None);
    assert_eq!(Submission::from_blob(&version_2.to_blob()), None);
}

#[test]
fn from_blob_rejects_a_blob_with_no_action() {
    let blob = Submission::new(Vec::new()).to_blob();

    assert_eq!(Submission::from_blob(&blob), None);
}

#[test]
fn from_blob_rejects_an_empty_blob() {
    assert_eq!(Submission::from_blob(&[]), None);
}

#[test]
fn from_blob_rejects_truncated_and_extended_bytes() {
    let blob = Submission::new(vec![action(0)]).to_blob();
    assert!(
        Submission::from_blob(&blob).is_some(),
        "the blob decodes unchanged"
    );

    assert_eq!(Submission::from_blob(&blob[..blob.len() - 1]), None);
    assert_eq!(
        Submission::from_blob(&[blob.as_slice(), &[0]].concat()),
        None
    );
}

#[test]
fn from_blob_rejects_a_flag_other_than_0_and_1() {
    let mut blob = Submission::new(vec![action(0)]).to_blob();
    assert!(
        Submission::from_blob(&blob).is_some(),
        "the blob decodes unchanged"
    );
    assert_eq!(blob[FIRST_RESOURCE], 1, "the first resource is consumed");
    blob[FIRST_RESOURCE] ^= 0xff;

    assert_eq!(Submission::from_blob(&blob), None);
}

#[test]
fn from_blob_rejects_a_field_element_above_the_modulus() {
    let mut blob = Submission::new(vec![action(0)]).to_blob();
    assert!(
        Submission::from_blob(&blob).is_some(),
        "the blob decodes unchanged"
    );
    // The tag of the first resource follows its flag.
    blob[FIRST_RESOURCE + 1..FIRST_RESOURCE + 1 + 32].fill(0xff);

    assert_eq!(Submission::from_blob(&blob), None);
}

#[test]
fn from_blob_rejects_an_unknown_deletion_criterion() {
    let mut blob = Submission::new(vec![action(0)]).to_blob();
    assert!(
        Submission::from_blob(&blob).is_some(),
        "the blob decodes unchanged"
    );
    // The first blob of the first resource follows its flag, three field elements and the blob count.
    let criterion = FIRST_RESOURCE + 1 + 3 * 32 + 8;
    assert_eq!(blob[criterion], 0, "the first blob is deleted immediately");
    blob[criterion] ^= 0xff;

    assert_eq!(Submission::from_blob(&blob), None);
}

#[test]
fn from_blob_rejects_a_delta_off_the_curve() {
    let mut action = action(0);
    let (x, y) = coordinates(action.delta);
    action.delta = Point::new_unchecked(x, y + y);
    assert!(!action.delta.is_on_curve(), "the delta is off the curve");

    assert_eq!(
        Submission::from_blob(&Submission::new(vec![action]).to_blob()),
        None
    );
}

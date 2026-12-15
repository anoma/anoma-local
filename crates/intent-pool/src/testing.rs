//! The contract tests of `IntentPool` (contracts/interfaces.md), and actions of the sizes of the circuits. Each test
//! takes the pools as a generic parameter, so that each implementation passes the same tests: the memory pool in the
//! tests of this crate, and the Nostr pool in the tests of `anoma-nostr-intent-pool`. A test panics on a failed check.

use std::collections::BTreeMap;
use std::future::Future;
use std::slice;
use std::time::Duration;

use alloy_primitives::{Address, FixedBytes};
use anoma_arm::action::{Action, ResourceInstance};
use anoma_arm::app_data::{AppData, Blob, DeletionCriterion};
use anoma_arm::{Fr, Point};
use anoma_discovery::GrumpkinSecretKeys;
use anoma_prover::action::{LogicProof, ProvedAction};
use anoma_prover::circuit_prover::{Proof, VerificationKey};
use ark_ec::AffineRepr;

use crate::{
    ANNOUNCEMENT_VERSION, IntentPool, MinimumFee, Receipt, SUBMISSION_VERSION, SolverAnnouncement,
    Submission, SubmissionType,
};

/// The error of a contract test: an error of the pool under test.
pub type SuiteError = Box<dyn std::error::Error + Send + Sync>;

/// The lifetime of a pool whose submissions no test lets expire.
const LIFETIME: Duration = Duration::from_secs(3600);

/// The lifetime of a pool whose submissions a test lets expire.
const SHORT_LIFETIME: Duration = Duration::from_secs(1);

/// New pools of one implementation, and the time that they read.
pub trait Pools {
    type Pool: IntentPool;

    /// A new pool with the lifetime. It shares no submission and no announcement with another pool.
    fn pool(&mut self, lifetime: Duration) -> impl Future<Output = Result<Self::Pool, SuiteError>>;

    /// The time of the pools, in Unix seconds.
    fn now(&self) -> u64;

    /// Moves the time of the pools forward by the duration.
    fn pass(&mut self, duration: Duration) -> impl Future<Output = ()>;
}

pub async fn submit_gives_a_receipt_that_expires_after_the_lifetime<P: Pools>(
    pools: &mut P,
) -> Result<(), SuiteError> {
    let mut pool = pools.pool(LIFETIME).await?;
    assert_eq!(pool.lifetime(), LIFETIME);

    let before = pools.now();
    let receipt = pool.submit(&submission(0)).await?;
    let after = pools.now();

    let lifetime = LIFETIME.as_secs();
    assert!(
        (before + lifetime..=after + lifetime).contains(&receipt.expires_at),
        "the receipt expires at {}, and the pool took the submission between {before} and {after}",
        receipt.expires_at
    );
    Ok(())
}

pub async fn submit_gives_each_submission_another_withdrawal_token<P: Pools>(
    pools: &mut P,
) -> Result<(), SuiteError> {
    let mut pool = pools.pool(LIFETIME).await?;
    let submission = submission(0);

    let first = pool.submit(&submission).await?;
    let second = pool.submit(&submission).await?;

    assert_ne!(first.id, second.id);
    assert_ne!(first.withdrawal_token, second.withdrawal_token);
    Ok(())
}

pub async fn submissions_gives_each_submitted_blob_back_once<P: Pools>(
    pools: &mut P,
) -> Result<(), SuiteError> {
    let mut pool = pools.pool(LIFETIME).await?;
    let submissions = [submission(0), Submission::new(vec![action(1), action(2)])];
    let mut submitted = BTreeMap::new();
    for submission in &submissions {
        let receipt = pool.submit(submission).await?;
        submitted.insert(receipt.id, (submission.to_blob(), receipt.expires_at));
    }

    let listed = pool.submissions().await?;

    assert_eq!(
        listed.len(),
        submissions.len(),
        "the pool lists each submission once"
    );
    let listed: BTreeMap<_, _> = listed
        .into_iter()
        .map(|pooled| (pooled.id, (pooled.submission.to_blob(), pooled.expires_at)))
        .collect();
    assert_eq!(listed, submitted);
    Ok(())
}

pub async fn submissions_leaves_out_a_submission_after_its_expiry<P: Pools>(
    pools: &mut P,
) -> Result<(), SuiteError> {
    let mut pool = pools.pool(SHORT_LIFETIME).await?;
    let receipt = pool.submit(&submission(0)).await?;
    assert_eq!(
        ids(&pool).await?,
        slice::from_ref(&receipt.id),
        "the pool lists the submission before its expiry"
    );

    // The expiry is in whole seconds, so it passes within one more second.
    pools.pass(SHORT_LIFETIME + Duration::from_secs(1)).await;

    assert!(
        pools.now() > receipt.expires_at,
        "the time is after the expiry"
    );
    assert_eq!(ids(&pool).await?, []);
    Ok(())
}

pub async fn submissions_leaves_out_a_blob_with_another_version<P: Pools>(
    pools: &mut P,
) -> Result<(), SuiteError> {
    let mut pool = pools.pool(LIFETIME).await?;
    let mut other_version = submission(0);
    other_version.version = SUBMISSION_VERSION + 1;

    pool.submit(&other_version).await?;
    let current = pool.submit(&submission(1)).await?;

    assert_eq!(ids(&pool).await?, [current.id]);
    Ok(())
}

pub async fn withdraw_drops_the_submission_and_a_second_withdraw_does_nothing<P: Pools>(
    pools: &mut P,
) -> Result<(), SuiteError> {
    let mut pool = pools.pool(LIFETIME).await?;
    let withdrawn = pool.submit(&submission(0)).await?;
    let kept = pool.submit(&submission(1)).await?;
    assert_eq!(
        ids(&pool).await?.len(),
        2,
        "the pool lists both submissions"
    );

    pool.withdraw(&withdrawn).await?;
    assert_eq!(ids(&pool).await?, slice::from_ref(&kept.id));

    pool.withdraw(&withdrawn).await?;
    assert_eq!(ids(&pool).await?, [kept.id]);
    Ok(())
}

pub async fn withdraw_with_the_id_from_its_bytes_drops_the_submission<P: Pools>(
    pools: &mut P,
) -> Result<(), SuiteError> {
    let mut pool = pools.pool(LIFETIME).await?;
    let receipt = pool.submit(&submission(0)).await?;
    assert_eq!(
        P::Pool::id_from_bytes(&[]),
        None,
        "no bytes are no id of the pool"
    );

    let id = P::Pool::id_from_bytes(&P::Pool::id_to_bytes(&receipt.id))
        .ok_or("the bytes of an id give no id")?;
    assert_eq!(id, receipt.id);
    pool.withdraw(&Receipt { id, ..receipt }).await?;

    assert_eq!(ids(&pool).await?, []);
    Ok(())
}

pub async fn withdraw_with_a_receipt_of_another_pool_does_nothing<P: Pools>(
    pools: &mut P,
) -> Result<(), SuiteError> {
    let mut pool = pools.pool(LIFETIME).await?;
    let mut other = pools.pool(LIFETIME).await?;
    let receipt = pool.submit(&submission(0)).await?;
    let own = other.submit(&submission(1)).await?;

    other.withdraw(&receipt).await?;

    assert_eq!(ids(&pool).await?, [receipt.id]);
    assert_eq!(ids(&other).await?, [own.id]);
    Ok(())
}

pub async fn announcements_gives_an_announcement_back<P: Pools>(
    pools: &mut P,
) -> Result<(), SuiteError> {
    let mut pool = pools.pool(LIFETIME).await?;
    let announcement = announcement(1);

    pool.announce(&announcement).await?;

    assert_eq!(pool.announcements().await?, [announcement]);
    Ok(())
}

pub async fn announcements_leaves_out_an_announcement_after_the_lifetime<P: Pools>(
    pools: &mut P,
) -> Result<(), SuiteError> {
    let mut pool = pools.pool(SHORT_LIFETIME).await?;
    pool.announce(&announcement(1)).await?;
    assert_eq!(
        pool.announcements().await?.len(),
        1,
        "the pool lists the announcement before the end of its lifetime"
    );

    // The end of the lifetime is in whole seconds, so it passes within one more second.
    pools.pass(SHORT_LIFETIME + Duration::from_secs(1)).await;

    assert_eq!(pool.announcements().await?, []);
    Ok(())
}

/// An announcement of a solver with new payload keys. The pool checks no signature, so the signatures are not valid.
pub fn announcement(sequence_number: u64) -> SolverAnnouncement {
    let logic_ref = Fr::from(1);
    SolverAnnouncement {
        version: ANNOUNCEMENT_VERSION,
        identifier: "anoma:1:eip155:31337:0x70997970C51812dc3A010C7d01b50e0d17dc79C8".into(),
        key_event_sequence_number: 0,
        payload_keys: GrumpkinSecretKeys::random().public_keys(),
        settlement_chain: 31_337,
        verifier: Address::repeat_byte(0x11),
        submitter: Address::repeat_byte(0x22),
        logic_refs: vec![logic_ref],
        minimum_fees: vec![MinimumFee {
            submission_type: SubmissionType::Intent,
            logic_ref,
            label_ref: Fr::from(2),
            quantity: 0,
        }],
        sequence_number,
        created_at: 1_796_100_000,
        owner_signature: FixedBytes::repeat_byte(0x33),
        submitter_signature: FixedBytes::repeat_byte(0x44),
    }
}

/// A submission of one action.
fn submission(index: u64) -> Submission {
    Submission::new(vec![action(index)])
}

/// The ids of the live submissions of the pool.
async fn ids<Pool: IntentPool>(pool: &Pool) -> Result<Vec<Pool::SubmissionId>, SuiteError> {
    Ok(pool
        .submissions()
        .await?
        .into_iter()
        .map(|pooled| pooled.id)
        .collect())
}

/// The fields of a leaf proof and of a logic key of the circuits: 14,656 and 3,680 bytes, as bb writes them.
pub const PROOF_FIELDS: usize = 458;
pub const KEY_FIELDS: usize = 115;

/// The public inputs of a compliance unit: four for each resource, then the two coordinates of the delta.
const COMPLIANCE_INPUTS_PER_RESOURCE: usize = 4;

/// The public inputs of a logic: the tag, the flag, the action tree root and the app data hash.
const LOGIC_INPUTS: usize = 4;

/// More field values than one action takes, so that no two actions share a value.
const FIELD_STRIDE: u64 = 1 << 16;

/// An action that consumes one resource and creates one, with proofs and keys of the sizes of the circuits. Each field
/// of each action has its own value, so a decoding that moves a field changes the action. The pool checks no proof.
pub fn action(index: u64) -> ProvedAction {
    let start = index * FIELD_STRIDE;
    let mut next = start;
    let mut fields = |count: usize| -> Vec<Fr> {
        let fields = (next..next + count as u64).map(Fr::from).collect();
        next += count as u64;
        fields
    };
    let blob = |deletion_criterion, bytes: &[u8]| Blob {
        deletion_criterion,
        bytes: bytes.to_vec(),
    };
    let app_data = [
        AppData {
            resource_payload: vec![blob(DeletionCriterion::Immediately, b"consumed")],
            ..AppData::default()
        },
        AppData {
            resource_payload: vec![blob(DeletionCriterion::Never, b"resource")],
            discovery_payload: vec![blob(DeletionCriterion::Never, b"discovery")],
            external_payload: vec![blob(DeletionCriterion::Immediately, b"external")],
            application_payload: vec![
                blob(DeletionCriterion::Never, b""),
                blob(DeletionCriterion::Immediately, b"application"),
            ],
        },
    ];
    let resources: Vec<ResourceInstance> = app_data
        .into_iter()
        .zip([true, false])
        .map(|(app_data, is_consumed)| ResourceInstance {
            is_consumed,
            tag: fields(1)[0],
            logic_ref: fields(1)[0],
            commitment_tree_root: fields(1)[0],
            app_data,
        })
        .collect();
    let compliance_proof = Proof {
        fields: fields(PROOF_FIELDS),
        public_inputs: fields(COMPLIANCE_INPUTS_PER_RESOURCE * resources.len() + 2),
    };
    let logic_proofs = resources
        .iter()
        .map(|_| LogicProof {
            verification_key: VerificationKey {
                fields: fields(KEY_FIELDS),
                hash: fields(1)[0],
            },
            proof: Proof {
                fields: fields(PROOF_FIELDS),
                public_inputs: fields(LOGIC_INPUTS),
            },
        })
        .collect();
    assert!(
        next - start <= FIELD_STRIDE,
        "an action takes at most {FIELD_STRIDE} field values"
    );
    ProvedAction {
        action: Action { resources },
        delta: Point::generator(),
        compliance_proof,
        logic_proofs,
    }
}

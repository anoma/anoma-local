//! The fee payload of version 1 (contracts/formats.md, Fee payload): its fields, its errors and its blobs.

use anoma_arm::action::{Action, ResourceInstance};
use anoma_arm::app_data::{AppData, Blob, DeletionCriterion};
use anoma_arm::delta::{ResourceDelta, unit_delta};
use anoma_arm::hash::{Domain, hash};
use anoma_arm::kind::Kind;
use anoma_arm::{Fr, Scalar};
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinSecretKeys};
use anoma_intent::{FeePayload, FeePayloadError, Mismatch};
use anoma_prover::action::{LogicProof, ProvedAction};
use anoma_prover::circuit_prover::Proof;

fn fee_payload() -> FeePayload {
    FeePayload {
        logic_ref: Fr::from(1u64),
        label_ref: Fr::from(2u64),
        quantity: 3,
        // The largest rcv sum has a nonzero high limb.
        rcv_total: -Scalar::from(1u64),
    }
}

#[test]
fn to_fields_writes_the_six_fields_of_version_1_in_their_order() {
    let fields = fee_payload().to_fields();
    let expected_tag = hash(Domain::FeePayload, &[Fr::from(1u64)]);
    assert_eq!(fields.len(), 6);
    assert_eq!(fields[0], expected_tag, "the tag and the version");
    assert_eq!(fields[1], Fr::from(1u64), "the logic ref");
    assert_eq!(fields[2], Fr::from(2u64), "the label ref");
    assert_eq!(fields[3], Fr::from(3u64), "the fee quantity");
    assert_eq!(
        (fields[4], fields[5]),
        anoma_arm::field::scalar_limbs(-Scalar::from(1u64)),
        "the low and the high 128 bits of the rcv sum"
    );
}

#[test]
fn from_fields_gives_the_fee_payload_that_to_fields_wrote() {
    for rcv_total in [Scalar::from(0u64), Scalar::from(5u64), -Scalar::from(1u64)] {
        let payload = FeePayload {
            rcv_total,
            ..fee_payload()
        };
        assert_eq!(FeePayload::from_fields(&payload.to_fields()), Ok(payload));
    }
}

#[test]
fn from_fields_rejects_a_wrong_tag_or_an_unknown_version_and_names_the_version() {
    let tag_of_version = |version: u64| hash(Domain::FeePayload, &[Fr::from(version)]);
    let cases = [
        ("version 2", tag_of_version(2)),
        ("version 0", tag_of_version(0)),
        ("tag of the terms", hash(Domain::Terms, &[Fr::from(1u64)])),
        ("zero", Fr::from(0u64)),
    ];
    for (name, tag) in cases {
        let mut fields = fee_payload().to_fields();
        fields[0] = tag;
        let error = FeePayload::from_fields(&fields).expect_err(name);
        assert_eq!(error, FeePayloadError::Tag, "{name}");
        assert!(error.to_string().contains("version 1"), "{name}: {error}");
    }
}

#[test]
fn from_fields_rejects_a_field_out_of_its_range_or_another_length() {
    let mut quantity = fee_payload().to_fields();
    quantity[3] = Fr::from(u128::MAX) + Fr::from(1u64);
    let mut rcv_high = fee_payload().to_fields();
    rcv_high[5] = Fr::from(u128::MAX) + Fr::from(1u64);
    let mut extra = fee_payload().to_fields();
    extra.push(Fr::from(0u64));
    let cases = [
        ("quantity", quantity, FeePayloadError::Quantity),
        ("rcv high limb", rcv_high, FeePayloadError::RcvTotal),
        ("extra field", extra, FeePayloadError::Length(7)),
        (
            "missing field",
            fee_payload().to_fields()[..5].to_vec(),
            FeePayloadError::Length(5),
        ),
        ("no field", Vec::new(), FeePayloadError::Length(0)),
    ];
    for (name, fields, expected) in cases {
        assert_eq!(FeePayload::from_fields(&fields), Err(expected), "{name}");
    }
}

#[test]
fn add_to_adds_blobs_for_the_solver_that_are_deleted_immediately() {
    let solver = GrumpkinSecretKeys::random();
    let receiver = GrumpkinSecretKeys::random();
    let receiver_plaintext = vec![Fr::from(42u64)];
    let mut app_data = GrumpkinDiscovery
        .app_data(
            &receiver.public_keys(),
            &receiver_plaintext,
            DeletionCriterion::Never,
        )
        .expect("the Grumpkin discovery does not fail");
    let receiver_blobs = app_data.clone();

    fee_payload()
        .add_to(&mut app_data, &GrumpkinDiscovery, &solver.public_keys())
        .expect("the Grumpkin discovery does not fail");

    let added = |all: &[Blob], before: &[Blob]| all[before.len()..].to_vec();
    let added_resource = added(&app_data.resource_payload, &receiver_blobs.resource_payload);
    let added_discovery = added(
        &app_data.discovery_payload,
        &receiver_blobs.discovery_payload,
    );
    assert_eq!(added_resource.len(), 1, "one resource blob for the solver");
    assert_eq!(
        added_discovery.len(),
        1,
        "one discovery blob for the solver"
    );
    for blob in added_resource.iter().chain(&added_discovery) {
        assert_eq!(blob.deletion_criterion, DeletionCriterion::Immediately);
    }
    assert_eq!(
        app_data.resource_payload[..1],
        receiver_blobs.resource_payload[..],
        "the blobs of the receiver stay first"
    );
    assert_eq!(
        app_data.external_payload,
        AppData::default().external_payload
    );

    assert_eq!(
        GrumpkinDiscovery.discover(&app_data, &solver),
        Some(vec![fee_payload().to_fields()]),
        "the solver reads only the fee payload"
    );
    assert_eq!(
        GrumpkinDiscovery.discover(&app_data, &receiver),
        Some(vec![receiver_plaintext]),
        "the receiver reads only its plaintext"
    );
}

/// An action that consumes `consumed` and creates `created` of the kind of the fee, with `rcv` and empty proofs.
fn moving_action(consumed: u128, created: u128, rcv: Scalar) -> ProvedAction {
    let payload = fee_payload();
    let base = Kind::new(payload.logic_ref, payload.label_ref).base;
    let resource = |is_consumed, tag| ResourceInstance {
        is_consumed,
        tag,
        logic_ref: payload.logic_ref,
        commitment_tree_root: Fr::from(0u64),
        app_data: AppData::default(),
    };
    let delta = |quantity, is_consumed| ResourceDelta {
        kind_base: base,
        quantity,
        is_consumed,
    };
    ProvedAction {
        action: Action {
            resources: vec![
                resource(true, Fr::from(10u64)),
                resource(false, Fr::from(11u64)),
            ],
        },
        delta: unit_delta(&[delta(consumed, true), delta(created, false)], rcv),
        compliance_proof: Proof::default(),
        logic_proofs: vec![LogicProof::default(); 2],
    }
}

#[test]
fn check_gives_the_actions_whose_delta_is_the_fee_plus_the_rcv_sum() -> Result<(), Mismatch> {
    let payload = fee_payload();
    // Two actions whose rcv values sum to the rcv sum of the payload, and which leave the fee together.
    let actions = [
        moving_action(5, 4, Scalar::from(2u64)),
        moving_action(7, 5, payload.rcv_total - Scalar::from(2u64)),
    ];
    assert_eq!(
        payload.quantity,
        (5 - 4) + (7 - 5),
        "the premise is that the actions leave the fee"
    );

    let partial = payload.check(&actions)?;

    assert_eq!(partial.actions, actions);
    assert_eq!(partial.rcv_total, payload.rcv_total);
    Ok(())
}

#[test]
fn check_errors_on_a_delta_that_is_not_the_fee() {
    let payload = fee_payload();
    let cases = [
        ("less than the fee", moving_action(5, 3, payload.rcv_total)),
        ("more than the fee", moving_action(5, 1, payload.rcv_total)),
        (
            "another rcv",
            moving_action(5, 2, payload.rcv_total + Scalar::from(1u64)),
        ),
    ];
    for (name, action) in cases {
        assert_eq!(payload.check(&[action]), Err(Mismatch::FeeDelta), "{name}");
    }
    let other_kind = FeePayload {
        label_ref: Fr::from(9u64),
        ..payload
    };
    assert_eq!(
        other_kind.check(&[moving_action(5, 2, payload.rcv_total)]),
        Err(Mismatch::FeeDelta),
        "another kind"
    );
}

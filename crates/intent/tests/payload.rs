//! The intent payload of version 1 (contracts/formats.md, Intent payload): its fields, its errors and its delta check.

use std::num::NonZeroU128;

use anoma_arm::action::{Action, ResourceInstance};
use anoma_arm::app_data::AppData;
use anoma_arm::delta::{ResourceDelta, unit_delta};
use anoma_arm::field::scalar_limbs;
use anoma_arm::hash::{Domain, hash};
use anoma_arm::kind::Kind;
use anoma_arm::resource::NullifierKey;
use anoma_arm::{Fr, Scalar};
use anoma_discovery::{DiscoveryPublicKeys, GrumpkinPublicKeys, GrumpkinSecretKeys};
use anoma_intent::{ExplicitFee, IntentPayload, IntentPayloadError, Mismatch, Offer, Terms};
use anoma_prover::action::{LogicProof, ProvedAction};
use anoma_prover::circuit_prover::Proof;

const INTENT_LOGIC_REF: u64 = 9;

/// The index of the first field of the explicit fee.
const FEE_FIELDS: usize = 13;

/// An intent payload that leaves no explicit fee.
fn payload() -> IntentPayload<GrumpkinPublicKeys> {
    let terms = Terms {
        want_logic_ref: Fr::from(1u64),
        want_label_ref: Fr::from(2u64),
        want_value_ref: Fr::from(13u64),
        want_quantity: 4,
        receiver_nullifier_key_commitment: NullifierKey(Fr::from(3u64)).commitment(),
        want_rand_seed: Fr::from(14u64),
    };
    let nullifier_key = NullifierKey(Fr::from(5u64));
    IntentPayload {
        nonce: Fr::from(6u64),
        rand_seed: Fr::from(7u64),
        nullifier_key,
        terms,
        offer: Offer {
            logic_ref: Fr::from(1u64),
            label_ref: Fr::from(8u64),
            quantity: 4,
        },
        fee: None,
        // The largest rcv sum has a nonzero high limb.
        rcv_total: -Scalar::from(1u64),
        receiver: GrumpkinSecretKeys::random().public_keys(),
    }
}

/// An intent payload that leaves an explicit fee of a third kind.
fn payload_with_fee() -> IntentPayload<GrumpkinPublicKeys> {
    IntentPayload {
        fee: Some(ExplicitFee {
            logic_ref: Fr::from(1u64),
            label_ref: Fr::from(15u64),
            quantity: NonZeroU128::new(2).expect("2 is above 0"),
        }),
        ..payload()
    }
}

/// The share of `quantity` of the offered kind in the delta of the actions.
fn offer_delta(payload: &IntentPayload<GrumpkinPublicKeys>, quantity: u128) -> ResourceDelta {
    ResourceDelta {
        kind_base: Kind::new(payload.offer.logic_ref, payload.offer.label_ref).base,
        quantity,
        is_consumed: true,
    }
}

/// The share of a fee of `quantity` of the kind of `logic_ref` and `label_ref` in the delta of the actions.
fn fee_delta(logic_ref: Fr, label_ref: Fr, quantity: u128) -> ResourceDelta {
    ResourceDelta {
        kind_base: Kind::new(logic_ref, label_ref).base,
        quantity,
        is_consumed: true,
    }
}

/// The action that creates the intent of the payload, with the delta of `consumed` and of the intent, and empty proofs.
fn giving_action(
    payload: &IntentPayload<GrumpkinPublicKeys>,
    consumed: &[ResourceDelta],
) -> ProvedAction {
    let intent = payload.intent(Fr::from(INTENT_LOGIC_REF));
    let resource = |is_consumed, tag, logic_ref| ResourceInstance {
        is_consumed,
        tag,
        logic_ref,
        commitment_tree_root: Fr::from(0u64),
        app_data: AppData::default(),
    };
    let mut deltas = consumed.to_vec();
    deltas.push(ResourceDelta {
        kind_base: Kind::new(intent.logic_ref, intent.label_ref).base,
        quantity: intent.quantity,
        is_consumed: false,
    });
    ProvedAction {
        action: Action {
            resources: vec![
                resource(true, Fr::from(12u64), payload.offer.logic_ref),
                resource(false, intent.commitment(), intent.logic_ref),
            ],
        },
        delta: unit_delta(&deltas, payload.rcv_total),
        compliance_proof: Proof::default(),
        logic_proofs: vec![LogicProof::default(); 2],
    }
}

#[test]
fn to_fields_writes_the_fields_of_version_1_in_their_order() {
    let payload = payload_with_fee();
    let fee = payload.fee.expect("the payload has a fee");
    let terms = payload.terms;

    let fields = payload.to_fields();

    assert_eq!(
        fields[0],
        hash(Domain::IntentPayload, &[Fr::from(1u64)]),
        "the tag and the version"
    );
    assert_eq!(
        fields[1..4],
        [payload.nonce, payload.rand_seed, payload.nullifier_key.0],
        "the fields of the intent"
    );
    assert_eq!(
        fields[4..10],
        [
            terms.want_logic_ref,
            terms.want_label_ref,
            terms.want_value_ref,
            Fr::from(terms.want_quantity),
            terms.receiver_nullifier_key_commitment,
            terms.want_rand_seed,
        ],
        "the terms"
    );
    assert_eq!(
        fields[10..13],
        [
            payload.offer.logic_ref,
            payload.offer.label_ref,
            Fr::from(payload.offer.quantity),
        ],
        "the offer"
    );
    assert_eq!(
        fields[FEE_FIELDS..FEE_FIELDS + 3],
        [fee.logic_ref, fee.label_ref, Fr::from(fee.quantity.get())],
        "the explicit fee"
    );
    assert_eq!(
        (fields[16], fields[17]),
        scalar_limbs(payload.rcv_total),
        "the low and the high 128 bits of the rcv sum"
    );
    assert_eq!(
        fields[18..],
        payload.receiver.to_fields(),
        "the keys of the receiver"
    );
}

#[test]
fn to_fields_writes_three_zeros_for_no_explicit_fee() {
    let fields = payload().to_fields();

    assert_eq!(fields[FEE_FIELDS..FEE_FIELDS + 3], [Fr::from(0u64); 3]);
}

#[test]
fn from_fields_gives_the_payload_that_to_fields_wrote() {
    for payload in [payload(), payload_with_fee()] {
        assert_eq!(
            IntentPayload::from_fields(&payload.to_fields()),
            Ok(payload)
        );
    }
}

#[test]
fn from_fields_rejects_a_tag_of_another_version_and_names_the_version() {
    let tag_of_version = |version: u64| hash(Domain::IntentPayload, &[Fr::from(version)]);
    let cases = [
        ("version 2", tag_of_version(2)),
        ("version 0", tag_of_version(0)),
        (
            "tag of the fee payload",
            hash(Domain::FeePayload, &[Fr::from(1u64)]),
        ),
        ("zero", Fr::from(0u64)),
    ];
    for (name, tag) in cases {
        let mut fields = payload().to_fields();
        fields[0] = tag;
        let error = IntentPayload::<GrumpkinPublicKeys>::from_fields(&fields).expect_err(name);
        assert_eq!(error, IntentPayloadError::Tag, "{name}");
        assert!(error.to_string().contains("version 1"), "{name}: {error}");
    }
}

#[test]
fn from_fields_rejects_a_fee_quantity_of_0_with_a_logic_ref_or_a_label_ref() {
    for kind_field in [FEE_FIELDS, FEE_FIELDS + 1] {
        let mut fields = payload().to_fields();
        fields[kind_field] = Fr::from(1u64);

        assert_eq!(
            IntentPayload::<GrumpkinPublicKeys>::from_fields(&fields),
            Err(IntentPayloadError::Fee),
            "field {kind_field}"
        );
    }
}

#[test]
fn from_fields_reads_a_fee_of_the_zero_kind_with_a_quantity() {
    let mut fields = payload_with_fee().to_fields();
    fields[FEE_FIELDS..FEE_FIELDS + 2].fill(Fr::from(0u64));

    let fee = IntentPayload::<GrumpkinPublicKeys>::from_fields(&fields)
        .map(|payload| payload.fee)
        .expect("the format allows a fee of the kind (0, 0)");

    assert_eq!(
        fee.map(|fee| (fee.logic_ref, fee.label_ref)),
        Some((Fr::from(0u64), Fr::from(0u64)))
    );
}

#[test]
fn from_fields_rejects_a_quantity_at_2_to_the_128() {
    let two_to_the_128 = Fr::from(u128::MAX) + Fr::from(1u64);
    let quantities = [
        ("wanted quantity", 7),
        ("offered quantity", 12),
        ("fee quantity", FEE_FIELDS + 2),
    ];
    for (name, index) in quantities {
        let mut fields = payload_with_fee().to_fields();
        fields[index] = two_to_the_128;

        assert_eq!(
            IntentPayload::<GrumpkinPublicKeys>::from_fields(&fields),
            Err(IntentPayloadError::Quantity),
            "{name}"
        );
    }
}

#[test]
fn from_fields_rejects_an_rcv_limb_at_2_to_the_128() {
    let mut fields = payload().to_fields();
    fields[17] = Fr::from(u128::MAX) + Fr::from(1u64);

    assert_eq!(
        IntentPayload::<GrumpkinPublicKeys>::from_fields(&fields),
        Err(IntentPayloadError::RcvTotal)
    );
}

#[test]
fn from_fields_rejects_an_extra_field_and_a_missing_field() {
    let mut extra = payload().to_fields();
    extra.push(Fr::from(0u64));
    let mut missing = payload().to_fields();
    missing.pop();
    for (name, fields) in [("extra", extra), ("missing", missing)] {
        assert_eq!(
            IntentPayload::<GrumpkinPublicKeys>::from_fields(&fields),
            Err(IntentPayloadError::Receiver),
            "{name}"
        );
    }
    assert_eq!(
        IntentPayload::<GrumpkinPublicKeys>::from_fields(&payload().to_fields()[..17]),
        Err(IntentPayloadError::Length(17))
    );
}

#[test]
fn check_gives_the_actions_that_give_up_the_offer_for_the_intent() -> Result<(), Mismatch> {
    let payload = payload();
    let actions = [giving_action(
        &payload,
        &[offer_delta(&payload, payload.offer.quantity)],
    )];

    let partial = payload.check(&actions, Fr::from(INTENT_LOGIC_REF))?;

    assert_eq!(partial.actions, actions);
    assert_eq!(partial.rcv_total, payload.rcv_total);
    Ok(())
}

#[test]
fn check_gives_the_actions_that_give_up_the_offer_and_the_fee_for_the_intent()
-> Result<(), Mismatch> {
    let payload = payload_with_fee();
    let fee = payload.fee.expect("the payload has a fee");
    let actions = [giving_action(
        &payload,
        &[
            offer_delta(&payload, payload.offer.quantity),
            fee_delta(fee.logic_ref, fee.label_ref, fee.quantity.get()),
        ],
    )];

    let partial = payload.check(&actions, Fr::from(INTENT_LOGIC_REF))?;

    assert_eq!(partial.actions, actions);
    Ok(())
}

#[test]
fn check_errors_on_a_delta_without_the_fee_or_with_another_fee() {
    let payload = payload_with_fee();
    let fee = payload.fee.expect("the payload has a fee");
    let offer = offer_delta(&payload, payload.offer.quantity);
    let cases = [
        ("no fee", vec![offer]),
        (
            "a larger fee",
            vec![
                offer,
                fee_delta(fee.logic_ref, fee.label_ref, fee.quantity.get() + 1),
            ],
        ),
        (
            "a fee of another kind",
            vec![
                offer,
                fee_delta(
                    fee.logic_ref,
                    fee.label_ref + Fr::from(1u64),
                    fee.quantity.get(),
                ),
            ],
        ),
    ];
    for (name, consumed) in cases {
        let actions = [giving_action(&payload, &consumed)];

        assert_eq!(
            payload.check(&actions, Fr::from(INTENT_LOGIC_REF)),
            Err(Mismatch::Delta),
            "{name}"
        );
    }
}

#[test]
fn check_errors_on_a_fee_that_the_payload_does_not_name() {
    let payload = payload();
    let fee = payload_with_fee().fee.expect("the payload has a fee");
    let actions = [giving_action(
        &payload,
        &[
            offer_delta(&payload, payload.offer.quantity),
            fee_delta(fee.logic_ref, fee.label_ref, fee.quantity.get()),
        ],
    )];

    assert_eq!(
        payload.check(&actions, Fr::from(INTENT_LOGIC_REF)),
        Err(Mismatch::Delta)
    );
}

#[test]
fn check_errors_on_an_action_that_gives_up_less_than_the_offer() {
    let payload = payload();
    let actions = [giving_action(
        &payload,
        &[offer_delta(&payload, payload.offer.quantity - 1)],
    )];

    assert_eq!(
        payload.check(&actions, Fr::from(INTENT_LOGIC_REF)),
        Err(Mismatch::Delta)
    );
}

#[test]
fn check_errors_on_actions_that_do_not_create_the_intent() {
    let payload = payload();
    let mut action = giving_action(&payload, &[offer_delta(&payload, payload.offer.quantity)]);

    action.action.resources[1].tag += Fr::from(1u64);

    assert_eq!(
        payload.check(&[action], Fr::from(INTENT_LOGIC_REF)),
        Err(Mismatch::NotCreated)
    );
}

#[test]
fn check_errors_on_an_intent_of_another_logic() {
    let payload = payload();
    let actions = [giving_action(
        &payload,
        &[offer_delta(&payload, payload.offer.quantity)],
    )];

    assert_eq!(
        payload.check(&actions, Fr::from(INTENT_LOGIC_REF + 1)),
        Err(Mismatch::NotCreated)
    );
}

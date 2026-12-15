//! The solver announcement of version 1 (contracts/formats.md, Solver announcement): its JSON document and the EIP-712
//! digest that the owner key and the gas address of the solver sign.

use alloy_primitives::{Address, FixedBytes, address, b256};
use anoma_arm::field::to_hex;
use anoma_arm::{Fr, Scalar};
use anoma_discovery::GrumpkinPublicKeys;
use anoma_discovery::encryption::{PublicKey, SecretKey};
use anoma_intent_pool::{
    ANNOUNCEMENT_VERSION, AnnouncementError, MinimumFee, SolverAnnouncement, SubmissionType,
};
use serde_json::{Value, json};

/// The largest integer that each JSON reader keeps exactly, 2^53 - 1.
const MAX_SAFE_INTEGER: u128 = (1 << 53) - 1;

#[test]
fn from_json_reads_the_announcement_of_to_json() {
    let announcement = announcement();

    assert_eq!(
        SolverAnnouncement::from_json(&announcement.to_json()),
        Ok(announcement)
    );
}

#[test]
fn to_json_writes_the_fields_of_version_1() {
    let announcement = announcement();
    let [discovery_x, discovery_y] = announcement.payload_keys.discovery_key.coordinates();
    let [encryption_x, encryption_y] = announcement.payload_keys.encryption_key.coordinates();

    let json = parse(&announcement.to_json());

    assert_eq!(ANNOUNCEMENT_VERSION, 1);
    assert_eq!(json["version"], 1);
    assert_eq!(json["identifier"], announcement.identifier);
    assert_eq!(json["keyEventSequenceNumber"], 2);
    assert_eq!(
        json["payloadKeys"],
        json!({
            "discoveryKey": { "x": to_hex(discovery_x), "y": to_hex(discovery_y) },
            "encryptionKey": { "x": to_hex(encryption_x), "y": to_hex(encryption_y) },
        })
    );
    assert_eq!(json["settlementChain"], "eip155:31337");
    assert_eq!(address_of(&json["verifier"]), announcement.verifier);
    assert_eq!(address_of(&json["submitter"]), announcement.submitter);
    assert_eq!(
        json["logicRefs"],
        json!([to_hex(Fr::from(0x11)), to_hex(Fr::from(0x22))])
    );
    assert_eq!(json["minimumFees"][0]["submissionType"], "intent");
    assert_eq!(json["minimumFees"][0]["logicRef"], to_hex(Fr::from(0x11)));
    assert_eq!(json["minimumFees"][0]["labelRef"], to_hex(Fr::from(0x33)));
    assert_eq!(json["minimumFees"][1]["submissionType"], "fee");
    assert_eq!(json["sequenceNumber"], 7);
    assert_eq!(json["createdAt"], 1_796_100_000);
    assert_eq!(
        json["ownerSignature"],
        announcement.owner_signature.to_string()
    );
    assert_eq!(
        json["submitterSignature"],
        announcement.submitter_signature.to_string()
    );
}

#[test]
fn to_json_writes_a_quantity_above_the_largest_safe_integer_as_a_decimal_string() {
    let announcement = announcement();
    let quantity = announcement.minimum_fees[1].quantity;
    assert!(
        quantity > MAX_SAFE_INTEGER,
        "the quantity is above the largest safe integer of JSON"
    );

    let json = parse(&announcement.to_json());

    assert_eq!(json["minimumFees"][0]["quantity"], "0");
    assert_eq!(json["minimumFees"][1]["quantity"], quantity.to_string());
    assert_eq!(
        SolverAnnouncement::from_json(&json.to_string()).map(|read| read.minimum_fees[1].quantity),
        Ok(quantity)
    );
}

#[test]
fn from_json_rejects_another_version() {
    let next = u64::from(ANNOUNCEMENT_VERSION) + 1;

    let error = SolverAnnouncement::from_json(&with(|json| {
        json["version"] = next.into();
        json["fieldOfVersion2"] = 0.into();
    }));

    assert_eq!(error, Err(AnnouncementError::UnsupportedVersion(next)));
}

#[test]
fn from_json_rejects_an_unknown_field() {
    assert_eq!(
        SolverAnnouncement::from_json(&with(|json| json["extra"] = 0.into())),
        Err(AnnouncementError::UnknownField("/extra".into()))
    );
    assert_eq!(
        SolverAnnouncement::from_json(&with(
            |json| json["payloadKeys"]["discoveryKey"]["z"] = 0.into()
        )),
        Err(AnnouncementError::UnknownField(
            "/payloadKeys/discoveryKey/z".into()
        ))
    );
    assert_eq!(
        SolverAnnouncement::from_json(&with(|json| json["minimumFees"][1]["extra"] = 0.into())),
        Err(AnnouncementError::UnknownField(
            "/minimumFees/1/extra".into()
        ))
    );
}

#[test]
fn from_json_rejects_a_missing_field() {
    let error = SolverAnnouncement::from_json(&with(|json| {
        json.as_object_mut()
            .expect("the announcement is a JSON object")
            .remove("submitter");
    }));

    assert!(
        matches!(error, Err(AnnouncementError::Malformed(_))),
        "{error:?}"
    );
}

#[test]
fn from_json_rejects_a_quantity_that_is_not_a_decimal_string() {
    for quantity in [json!(1000), json!("01000"), json!("+1000"), json!("1e3")] {
        let error = SolverAnnouncement::from_json(&with(|json| {
            json["minimumFees"][1]["quantity"] = quantity.clone()
        }));

        assert!(
            matches!(error, Err(AnnouncementError::Malformed(_))),
            "quantity {quantity}: {error:?}"
        );
    }
}

#[test]
fn from_json_rejects_a_payload_key_off_the_curve() {
    let [x, y] = announcement().payload_keys.discovery_key.coordinates();
    let off = y + Fr::from(1);
    assert!(
        PublicKey::from_coordinates(x, off).is_none(),
        "the changed point is off the curve"
    );

    let error = SolverAnnouncement::from_json(&with(|json| {
        json["payloadKeys"]["discoveryKey"]["y"] = to_hex(off).into();
    }));

    assert!(
        matches!(error, Err(AnnouncementError::Malformed(_))),
        "{error:?}"
    );
}

#[test]
fn from_json_rejects_a_logic_ref_above_the_field_modulus() {
    let error = SolverAnnouncement::from_json(&with(|json| {
        json["logicRefs"][0] = format!("0x{}", "ff".repeat(32)).into();
    }));

    assert!(
        matches!(error, Err(AnnouncementError::Malformed(_))),
        "{error:?}"
    );
}

#[test]
fn from_json_rejects_a_settlement_chain_that_is_not_caip2() {
    for chain in ["31337", "eip155:", "eip155:031337", "cosmos:31337"] {
        let error =
            SolverAnnouncement::from_json(&with(|json| json["settlementChain"] = chain.into()));

        assert!(
            matches!(error, Err(AnnouncementError::Malformed(_))),
            "chain {chain}: {error:?}"
        );
    }
}

/// `cast keccak` and `cast abi-encode` computed this digest step by step, and `cast wallet sign --data` with the same
/// key gives the same signature for the typed data of the announcement as for this digest.
#[test]
fn digest_is_the_eip712_digest_that_cast_computes() {
    assert_eq!(
        announcement().digest(),
        b256!("0xeebc09c149b0524a8d79eebc0029fb5c1c454ae4e32c24fc092b52172a22276c")
    );
}

#[test]
fn digest_does_not_sign_the_signatures() {
    let announcement = announcement();
    let mut changed = announcement.clone();
    changed.owner_signature[0] ^= 0xff;
    changed.submitter_signature[0] ^= 0xff;

    assert_eq!(changed.digest(), announcement.digest());
}

/// The fixed announcement of the digest test: the discovery key has the secret key 1, the encryption key the secret
/// key 2, and the second minimum fee has the largest quantity.
fn announcement() -> SolverAnnouncement {
    let public_key = |secret: u64| {
        SecretKey::from_scalar(Scalar::from(secret))
            .expect("the secret key is not zero")
            .public_key()
    };
    SolverAnnouncement {
        version: ANNOUNCEMENT_VERSION,
        identifier: "anoma:1:eip155:31337:0x70997970C51812dc3A010C7d01b50e0d17dc79C8".into(),
        key_event_sequence_number: 2,
        payload_keys: GrumpkinPublicKeys {
            discovery_key: public_key(1),
            encryption_key: public_key(2),
        },
        settlement_chain: 31337,
        verifier: address!("0x5FbDB2315678afecb367f032d93F642f64180aa3"),
        submitter: address!("0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266"),
        logic_refs: vec![Fr::from(0x11), Fr::from(0x22)],
        minimum_fees: vec![
            MinimumFee {
                submission_type: SubmissionType::Intent,
                logic_ref: Fr::from(0x11),
                label_ref: Fr::from(0x33),
                quantity: 0,
            },
            MinimumFee {
                submission_type: SubmissionType::Fee,
                logic_ref: Fr::from(0x22),
                label_ref: Fr::from(0x44),
                quantity: u128::MAX,
            },
        ],
        sequence_number: 7,
        created_at: 1_796_100_000,
        owner_signature: FixedBytes::repeat_byte(0xa1),
        submitter_signature: FixedBytes::repeat_byte(0xb2),
    }
}

/// The JSON of the fixed announcement, after a change.
fn with(change: impl FnOnce(&mut Value)) -> String {
    let mut json = parse(&announcement().to_json());
    change(&mut json);
    json.to_string()
}

fn parse(json: &str) -> Value {
    serde_json::from_str(json).expect("to_json writes JSON")
}

fn address_of(value: &Value) -> Address {
    value
        .as_str()
        .and_then(|text| text.parse().ok())
        .unwrap_or_else(|| panic!("{value} is not an address"))
}

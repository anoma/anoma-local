//! The solver announcement of version 1: the signed record of a solver in a pool. The pool checks no signature; the
//! wallet checks the announcements that it reads.

use alloy_primitives::{Address, B256, FixedBytes};
use alloy_sol_types::{SolStruct, eip712_domain};
use anoma_arm::Fr;
use anoma_arm::field::{from_bytes, to_bytes};
use anoma_discovery::GrumpkinPublicKeys;
use anoma_discovery::encryption::PublicKey;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The version of the announcements that this crate writes and reads.
pub const ANNOUNCEMENT_VERSION: u8 = 1;

/// The name of the EIP-712 domain of an announcement.
const DOMAIN_NAME: &str = "anoma-local solver announcement";

/// The record of a solver: its identity, its keys, its deployment and the submissions that it fills.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolverAnnouncement {
    pub version: u8,
    /// The identifier string of the identity of the solver.
    pub identifier: String,
    /// The sequence number of the current key event of the identity.
    pub key_event_sequence_number: u64,
    /// The discovery key and the encryption key of that key event.
    pub payload_keys: GrumpkinPublicKeys,
    /// The chain ID of the settlement chain of the deployment.
    pub settlement_chain: u64,
    /// The AnomaVerifier of the deployment.
    pub verifier: Address,
    /// The gas address of the solver.
    pub submitter: Address,
    /// The logics that the solver fills.
    pub logic_refs: Vec<Fr>,
    pub minimum_fees: Vec<MinimumFee>,
    /// Grows with each announcement of the identity.
    pub sequence_number: u64,
    /// Unix time in seconds.
    pub created_at: u64,
    /// `r ‖ s` of ECDSA on P-256, with low `s`, by the owner key of the key event, over SHA-256 of the digest.
    pub owner_signature: FixedBytes<64>,
    /// `r ‖ s ‖ v` of ECDSA on secp256k1 of the digest, by the gas address.
    pub submitter_signature: FixedBytes<65>,
}

/// The smallest fee that a solver takes for one type of submission and one kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MinimumFee {
    pub submission_type: SubmissionType,
    pub logic_ref: Fr,
    pub label_ref: Fr,
    pub quantity: u128,
}

/// The type of a submission, as a minimum fee names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubmissionType {
    /// The proved actions of an intent.
    Intent,
    /// A partial transaction that leaves a fee.
    Fee,
}

/// Why a text is not a solver announcement of version 1.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AnnouncementError {
    #[error("the solver announcement has version {0}; this reader reads version 1")]
    UnsupportedVersion(u64),
    #[error("the solver announcement has the unknown field {0}")]
    UnknownField(String),
    #[error("the solver announcement is not a JSON document of version 1: {0}")]
    Malformed(String),
}

impl SolverAnnouncement {
    /// The EIP-712 digest that the owner key and the gas address sign. It binds the announcement to the settlement
    /// chain and the verifier.
    pub fn digest(&self) -> B256 {
        let domain = eip712_domain! {
            name: DOMAIN_NAME,
            version: "1",
            chain_id: self.settlement_chain,
            verifying_contract: self.verifier,
        };
        let [discovery_key_x, discovery_key_y] = self.payload_keys.discovery_key.coordinates();
        let [encryption_key_x, encryption_key_y] = self.payload_keys.encryption_key.coordinates();
        eip712::SolverAnnouncement {
            identifier: self.identifier.clone(),
            keyEventSequenceNumber: self.key_event_sequence_number,
            discoveryKeyX: bytes(discovery_key_x),
            discoveryKeyY: bytes(discovery_key_y),
            encryptionKeyX: bytes(encryption_key_x),
            encryptionKeyY: bytes(encryption_key_y),
            submitter: self.submitter,
            logicRefs: self.logic_refs.iter().copied().map(bytes).collect(),
            minimumFees: self
                .minimum_fees
                .iter()
                .map(|fee| eip712::MinimumFee {
                    submissionType: match fee.submission_type {
                        SubmissionType::Intent => 0,
                        SubmissionType::Fee => 1,
                    },
                    logicRef: bytes(fee.logic_ref),
                    labelRef: bytes(fee.label_ref),
                    quantity: fee.quantity,
                })
                .collect(),
            sequenceNumber: self.sequence_number,
            createdAt: self.created_at,
        }
        .eip712_signing_hash(&domain)
    }

    /// The JSON document of the announcement.
    pub fn to_json(&self) -> String {
        serde_json::to_string(&Document::from(self))
            .expect("the document has only strings, numbers, arrays and objects")
    }

    /// The announcement of a JSON document of version 1. It checks the version before the other fields, and rejects
    /// an unknown field, a missing field and a value out of its range. It checks no signature.
    pub fn from_json(json: &str) -> Result<Self, AnnouncementError> {
        let value: Value = serde_json::from_str(json).map_err(malformed)?;
        if let Some(version) = value.get("version").and_then(Value::as_u64)
            && version != u64::from(ANNOUNCEMENT_VERSION)
        {
            return Err(AnnouncementError::UnsupportedVersion(version));
        }
        let document = Document::deserialize(&value).map_err(malformed)?;
        let known = serde_json::to_value(&document).map_err(malformed)?;
        if let Some(path) = unknown_field(&value, &known) {
            return Err(AnnouncementError::UnknownField(path));
        }
        document.try_into()
    }
}

/// The EIP-712 types of contracts/formats.md (Solver announcement).
mod eip712 {
    alloy_sol_types::sol! {
        struct MinimumFee {
            uint8 submissionType;
            bytes32 logicRef;
            bytes32 labelRef;
            uint128 quantity;
        }

        struct SolverAnnouncement {
            string identifier;
            uint64 keyEventSequenceNumber;
            bytes32 discoveryKeyX;
            bytes32 discoveryKeyY;
            bytes32 encryptionKeyX;
            bytes32 encryptionKeyY;
            address submitter;
            bytes32[] logicRefs;
            MinimumFee[] minimumFees;
            uint64 sequenceNumber;
            uint64 createdAt;
        }
    }
}

/// The JSON document of an announcement of version 1.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Document {
    version: u8,
    identifier: String,
    key_event_sequence_number: u64,
    payload_keys: PayloadKeysDocument,
    settlement_chain: String,
    verifier: Address,
    submitter: Address,
    logic_refs: Vec<B256>,
    minimum_fees: Vec<MinimumFeeDocument>,
    sequence_number: u64,
    created_at: u64,
    owner_signature: FixedBytes<64>,
    submitter_signature: FixedBytes<65>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PayloadKeysDocument {
    discovery_key: PointDocument,
    encryption_key: PointDocument,
}

#[derive(Serialize, Deserialize)]
struct PointDocument {
    x: B256,
    y: B256,
}

/// A minimum fee, with the quantity as a decimal string, since it can be above the largest safe integer of JSON.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MinimumFeeDocument {
    submission_type: SubmissionType,
    logic_ref: B256,
    label_ref: B256,
    quantity: String,
}

impl From<&SolverAnnouncement> for Document {
    fn from(announcement: &SolverAnnouncement) -> Self {
        Self {
            version: announcement.version,
            identifier: announcement.identifier.clone(),
            key_event_sequence_number: announcement.key_event_sequence_number,
            payload_keys: PayloadKeysDocument {
                discovery_key: point_document(&announcement.payload_keys.discovery_key),
                encryption_key: point_document(&announcement.payload_keys.encryption_key),
            },
            settlement_chain: format!("eip155:{}", announcement.settlement_chain),
            verifier: announcement.verifier,
            submitter: announcement.submitter,
            logic_refs: announcement.logic_refs.iter().copied().map(bytes).collect(),
            minimum_fees: announcement
                .minimum_fees
                .iter()
                .map(|fee| MinimumFeeDocument {
                    submission_type: fee.submission_type,
                    logic_ref: bytes(fee.logic_ref),
                    label_ref: bytes(fee.label_ref),
                    quantity: fee.quantity.to_string(),
                })
                .collect(),
            sequence_number: announcement.sequence_number,
            created_at: announcement.created_at,
            owner_signature: announcement.owner_signature,
            submitter_signature: announcement.submitter_signature,
        }
    }
}

impl TryFrom<Document> for SolverAnnouncement {
    type Error = AnnouncementError;

    fn try_from(document: Document) -> Result<Self, AnnouncementError> {
        Ok(Self {
            version: document.version,
            identifier: document.identifier,
            key_event_sequence_number: document.key_event_sequence_number,
            payload_keys: GrumpkinPublicKeys {
                discovery_key: point(&document.payload_keys.discovery_key, "the discovery key")?,
                encryption_key: point(&document.payload_keys.encryption_key, "the encryption key")?,
            },
            settlement_chain: chain_id(&document.settlement_chain)?,
            verifier: document.verifier,
            submitter: document.submitter,
            logic_refs: document
                .logic_refs
                .iter()
                .enumerate()
                .map(|(index, logic_ref)| field(*logic_ref, &format!("logic ref {index}")))
                .collect::<Result<_, _>>()?,
            minimum_fees: document
                .minimum_fees
                .iter()
                .enumerate()
                .map(|(index, fee)| minimum_fee(fee, index))
                .collect::<Result<_, _>>()?,
            sequence_number: document.sequence_number,
            created_at: document.created_at,
            owner_signature: document.owner_signature,
            submitter_signature: document.submitter_signature,
        })
    }
}

/// The JSON Pointer of the first field of the input that the known document does not have.
fn unknown_field(input: &Value, known: &Value) -> Option<String> {
    match (input, known) {
        (Value::Object(input), Value::Object(known)) => input.iter().find_map(|(key, value)| {
            let token = key.replace('~', "~0").replace('/', "~1");
            match known.get(key) {
                None => Some(format!("/{token}")),
                Some(known) => unknown_field(value, known).map(|path| format!("/{token}{path}")),
            }
        }),
        (Value::Array(input), Value::Array(known)) => {
            input
                .iter()
                .zip(known)
                .enumerate()
                .find_map(|(index, (value, known))| {
                    unknown_field(value, known).map(|path| format!("/{index}{path}"))
                })
        }
        _ => None,
    }
}

fn malformed(error: serde_json::Error) -> AnnouncementError {
    AnnouncementError::Malformed(error.to_string())
}

fn bytes(field: Fr) -> B256 {
    B256::from(to_bytes(field))
}

fn field(bytes: B256, name: &str) -> Result<Fr, AnnouncementError> {
    from_bytes(bytes.0).map_err(|_| {
        AnnouncementError::Malformed(format!("{name} {bytes} is not below the field modulus"))
    })
}

fn point_document(key: &PublicKey) -> PointDocument {
    let [x, y] = key.coordinates();
    PointDocument {
        x: bytes(x),
        y: bytes(y),
    }
}

fn point(document: &PointDocument, name: &str) -> Result<PublicKey, AnnouncementError> {
    let x = field(document.x, &format!("the x coordinate of {name}"))?;
    let y = field(document.y, &format!("the y coordinate of {name}"))?;
    PublicKey::from_coordinates(x, y)
        .ok_or_else(|| AnnouncementError::Malformed(format!("{name} is not a point on Grumpkin")))
}

/// The chain ID of a CAIP-2 ID `eip155:<decimal chain ID>`, with no sign and no leading zero.
fn chain_id(text: &str) -> Result<u64, AnnouncementError> {
    text.strip_prefix("eip155:")
        .and_then(|reference| {
            reference
                .parse::<u64>()
                .ok()
                .filter(|id| id.to_string() == reference)
        })
        .ok_or_else(|| {
            AnnouncementError::Malformed(format!(
                "the settlement chain {text} is not eip155:<decimal chain ID>"
            ))
        })
}

fn minimum_fee(
    document: &MinimumFeeDocument,
    index: usize,
) -> Result<MinimumFee, AnnouncementError> {
    let quantity = document
        .quantity
        .parse::<u128>()
        .ok()
        .filter(|quantity| quantity.to_string() == document.quantity)
        .ok_or_else(|| {
            AnnouncementError::Malformed(format!(
                "the quantity {} of minimum fee {index} is not a decimal number below 2^128 with no sign and no \
                 leading zero",
                document.quantity
            ))
        })?;
    Ok(MinimumFee {
        submission_type: document.submission_type,
        logic_ref: field(
            document.logic_ref,
            &format!("the logic ref of minimum fee {index}"),
        )?,
        label_ref: field(
            document.label_ref,
            &format!("the label ref of minimum fee {index}"),
        )?,
        quantity,
    })
}

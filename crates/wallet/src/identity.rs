//! The internal and external identities, the key events, the key state, the identifier and the identifier string
//! (data-model.md; contracts/formats.md, Identifier string and Signed key event).

use std::fmt;
use std::str::FromStr;

use alloy::primitives::{Address, B256, Bytes, U256};
use alloy::sol_types::SolValue;
use anoma_arm::Fr;
use anoma_arm::field::{from_bytes, to_bytes};
use anoma_arm::resource::NullifierKey;
use anoma_bindings::deployments::HomeDeployment;
use anoma_bindings::generated::p256_account::IP256Account as account;
use anoma_discovery::encryption::{PublicKey, SecretKey};
use anoma_discovery::{GrumpkinPublicKeys, GrumpkinSecretKeys};
use anoma_intent_pool::IntentPool;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use p256::ecdsa::{SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use crate::chain::ChainReader;
use crate::derivation::RecoveryPhrase;
use crate::resolver::KeyStateReader;
use crate::store::{
    IdentityKind, IdentityRecord, KeyEventRecord, KeyEventState, StoreTx, WalletStore,
};
use crate::{Error, Wallet, transact};

/// The version of the identifier string that this wallet writes and reads.
pub const IDENTIFIER_STRING_VERSION: u64 = 1;

/// The version of the signed key event that this wallet writes and reads.
pub const SIGNED_KEY_EVENT_VERSION: u64 = 1;

/// The length of an inception: `abi.encode(ExternalIdentity, bytes32)`, eight words.
const INCEPTION_LENGTH: usize = 8 * 32;

/// The secret keys of one key event. Only the device holds them. `Debug` shows no key, and the keys zeroize on drop.
#[derive(Clone, PartialEq, Eq)]
pub struct InternalIdentity {
    owner_signing_key: SigningKey,
    nullifier_key: NullifierKey,
    discovery_secret_key: SecretKey,
    decryption_key: SecretKey,
}

/// The public keys of one key event, which a sender binds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExternalIdentity {
    pub owner_key: VerifyingKey,
    pub nullifier_key_commitment: Fr,
    pub discovery_key: PublicKey,
    pub encryption_key: PublicKey,
}

/// Why the external identity of a key event is not valid (data-model, External identity).
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ExternalIdentityError {
    #[error("the owner key is not a point of P-256 other than the identity")]
    OwnerKey,
    #[error("the nullifier key commitment is not below the modulus of the BN254 scalar field")]
    NullifierKeyCommitment,
    #[error(
        "the discovery key is not a point of Grumpkin with coordinates below the modulus, other than infinity"
    )]
    DiscoveryKey,
    #[error(
        "the encryption key is not a point of Grumpkin with coordinates below the modulus, other than infinity"
    )]
    EncryptionKey,
}

/// A key event as the account holds it: the sequence number, the external identity, and the digest of the next owner
/// key. Its external identity is in the form of the contract, and `ExternalIdentity::from_contract` checks it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub sequence_number: u64,
    pub external_identity: account::ExternalIdentity,
    /// `SHA-256(x ‖ y)` of the owner key of the next key event; zero for an issuer identity.
    pub next_key_digest: B256,
}

/// The result of the checked key events of an identity: the current external identity, the next key digest, and the
/// sequence number of the latest key event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyState {
    pub sequence_number: u64,
    pub external_identity: ExternalIdentity,
    pub next_key_digest: B256,
}

/// The address of the account of an identity on the home chain: the CREATE2 address of its inception (D3, D14).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Identifier(pub Address);

/// The text that a user gives to a sender: the home chain, the identifier and, until the inception is on the home
/// chain, the inception (contracts/formats.md, Identifier string, version 1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdentifierString {
    pub home_chain_id: u64,
    pub identifier: Identifier,
    /// The inception key event, with the sequence number 0.
    pub inception: Option<KeyEvent>,
}

/// Why a text is not an identifier string of version 1.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum IdentifierStringError {
    #[error(
        "the identifier string is not of the form anoma:<version>:eip155:<chain ID>:<identifier> with an optional \
         :<inception>"
    )]
    Malformed,
    #[error("identifier string version {0} is not supported; this wallet reads version 1")]
    UnsupportedVersion(String),
    #[error("the home chain {0} of the identifier string is not eip155:<decimal chain ID>")]
    InvalidHomeChain(String),
    #[error(
        "the identifier {0} is not an address of 40 hexadecimal digits after 0x with the EIP-55 checksum"
    )]
    InvalidChecksum(String),
    #[error("the inception of the identifier string is not valid: {0}")]
    InvalidInception(InceptionError),
}

/// Why the inception of an identifier string is not valid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InceptionError {
    #[error("it is not base64url with no padding")]
    NotBase64,
    #[error("it has {0} bytes, and an inception has 256")]
    Length(usize),
    #[error(transparent)]
    ExternalIdentity(#[from] ExternalIdentityError),
}

/// A key event that the owner key of the key event signed, for the party that submits it to the home chain
/// (contracts/formats.md, Signed key event, version 1). It holds no secret. The inception that the chain emits at the
/// creation of the account has the sequence number 0 and an empty signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedKeyEvent {
    pub home_chain_id: u64,
    pub identifier: Identifier,
    /// The inception, if the account has no code yet: the submitter creates the account with it first (FR-026).
    pub inception: Option<KeyEvent>,
    pub key_event: KeyEvent,
    /// The 64 bytes `r ‖ s`, with low `s`, of the rotation message of `key_event`.
    pub signature: Bytes,
}

/// Why a text is not a signed key event of version 1.
#[derive(Debug, thiserror::Error)]
pub enum SignedKeyEventError {
    #[error("the signed key event is not a JSON object with a version")]
    NoVersion,
    #[error("signed key event version {0} is not supported; this wallet reads version 1")]
    UnsupportedVersion(String),
    #[error("the signed key event of version 1 is not valid: {0}")]
    Invalid(#[source] serde_json::Error),
    #[error("the home chain {0} of the signed key event is not eip155:<decimal chain ID>")]
    InvalidHomeChain(String),
    #[error(
        "the identifier {0} is not an address of 40 hexadecimal digits after 0x with the EIP-55 checksum"
    )]
    InvalidChecksum(String),
}

impl InternalIdentity {
    pub fn new(
        owner_signing_key: SigningKey,
        nullifier_key: NullifierKey,
        discovery_secret_key: SecretKey,
        decryption_key: SecretKey,
    ) -> Self {
        Self {
            owner_signing_key,
            nullifier_key,
            discovery_secret_key,
            decryption_key,
        }
    }

    pub fn owner_signing_key(&self) -> &SigningKey {
        &self.owner_signing_key
    }

    pub fn nullifier_key(&self) -> NullifierKey {
        self.nullifier_key
    }

    pub fn discovery_secret_key(&self) -> &SecretKey {
        &self.discovery_secret_key
    }

    pub fn decryption_key(&self) -> &SecretKey {
        &self.decryption_key
    }

    /// The secret keys of the Grumpkin discovery: the discovery secret key and the decryption key.
    pub fn grumpkin_secret_keys(&self) -> GrumpkinSecretKeys {
        GrumpkinSecretKeys {
            discovery_key: self.discovery_secret_key.clone(),
            encryption_key: self.decryption_key.clone(),
        }
    }

    pub fn external_identity(&self) -> ExternalIdentity {
        ExternalIdentity {
            owner_key: *self.owner_signing_key.verifying_key(),
            nullifier_key_commitment: self.nullifier_key.commitment(),
            discovery_key: self.discovery_secret_key.public_key(),
            encryption_key: self.decryption_key.public_key(),
        }
    }
}

impl Drop for InternalIdentity {
    /// The signing key and the Grumpkin keys zeroize themselves.
    fn drop(&mut self) {
        self.nullifier_key.0.zeroize();
    }
}

impl fmt::Debug for InternalIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("InternalIdentity(<redacted>)")
    }
}

impl ExternalIdentity {
    /// The external identity of the form of the contract, after the checks of data-model.md.
    pub fn from_contract(
        identity: &account::ExternalIdentity,
    ) -> Result<Self, ExternalIdentityError> {
        let point = |point: &account::GrumpkinPoint, error| {
            let coordinate = |value: U256| from_bytes::<Fr>(value.to_be_bytes()).ok();
            PublicKey::from_coordinates(
                coordinate(point.x).ok_or(error)?,
                coordinate(point.y).ok_or(error)?,
            )
            .ok_or(error)
        };
        Ok(Self {
            owner_key: anoma_account::verifying_key(&identity.ownerKey)
                .map_err(|_| ExternalIdentityError::OwnerKey)?,
            nullifier_key_commitment: from_bytes(identity.nullifierKeyCommitment.0)
                .map_err(|_| ExternalIdentityError::NullifierKeyCommitment)?,
            discovery_key: point(&identity.discoveryKey, ExternalIdentityError::DiscoveryKey)?,
            encryption_key: point(
                &identity.encryptionKey,
                ExternalIdentityError::EncryptionKey,
            )?,
        })
    }

    /// The external identity in the form of the contract.
    pub fn to_contract(&self) -> account::ExternalIdentity {
        let point = |key: &PublicKey| {
            let [x, y] = key
                .coordinates()
                .map(|value| U256::from_be_bytes(to_bytes(value)));
            account::GrumpkinPoint { x, y }
        };
        account::ExternalIdentity {
            ownerKey: anoma_account::public_key(&self.owner_key),
            nullifierKeyCommitment: B256::from(to_bytes(self.nullifier_key_commitment)),
            discoveryKey: point(&self.discovery_key),
            encryptionKey: point(&self.encryption_key),
        }
    }

    /// The public keys that the Grumpkin discovery makes the app data of a resource for.
    pub fn grumpkin_public_keys(&self) -> GrumpkinPublicKeys {
        GrumpkinPublicKeys {
            discovery_key: self.discovery_key,
            encryption_key: self.encryption_key,
        }
    }

    /// The value ref of a token for this external identity: the hash of its owner key.
    pub fn owner_key_hash(&self) -> Fr {
        anoma_token::public_key_hash(&self.owner_key)
    }
}

impl KeyEvent {
    pub fn new(
        sequence_number: u64,
        external_identity: &ExternalIdentity,
        next_key_digest: B256,
    ) -> Self {
        Self {
            sequence_number,
            external_identity: external_identity.to_contract(),
            next_key_digest,
        }
    }

    /// `abi.encode(externalIdentity, nextKeyDigest)`, the bytes from which the factory computes the salt.
    pub fn inception_bytes(&self) -> Vec<u8> {
        (self.external_identity.clone(), self.next_key_digest).abi_encode_params()
    }

    /// The inception of the bytes that `inception_bytes` wrote, after the checks of its external identity.
    pub fn from_inception_bytes(bytes: &[u8]) -> Result<Self, InceptionError> {
        if bytes.len() != INCEPTION_LENGTH {
            return Err(InceptionError::Length(bytes.len()));
        }
        let (external_identity, next_key_digest) =
            <(account::ExternalIdentity, B256)>::abi_decode_params(bytes)
                .map_err(|_| InceptionError::Length(bytes.len()))?;
        ExternalIdentity::from_contract(&external_identity)?;
        Ok(Self {
            sequence_number: 0,
            external_identity,
            next_key_digest,
        })
    }

    /// The identifier of the account whose inception is this key event.
    pub fn identifier(&self, home: &HomeDeployment) -> Identifier {
        Identifier(anoma_account::account_address(
            home.factory,
            home.implementation,
            &self.external_identity,
            self.next_key_digest,
        ))
    }
}

impl fmt::Display for Identifier {
    /// The address with the EIP-55 checksum.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.to_checksum(None))
    }
}

impl FromStr for Identifier {
    type Err = IdentifierStringError;

    /// An address of 40 hexadecimal digits after `0x` with the EIP-55 checksum.
    fn from_str(text: &str) -> Result<Self, IdentifierStringError> {
        parse_checksummed(text)
            .map(Self)
            .ok_or_else(|| IdentifierStringError::InvalidChecksum(text.to_string()))
    }
}

impl IdentifierString {
    /// Checks that the string names the home chain of `home` and that the CREATE2 address of its inception, if it has
    /// one, is the identifier.
    pub fn check(&self, home: &HomeDeployment) -> Result<(), Error> {
        if self.home_chain_id != home.chain_id {
            return Err(Error::WrongHomeChain {
                expected: home.chain_id,
                found: self.home_chain_id,
            });
        }
        match &self.inception {
            Some(inception) if inception.identifier(home) != self.identifier => {
                Err(Error::InceptionMismatch {
                    identifier: self.identifier,
                })
            }
            _ => Ok(()),
        }
    }
}

impl fmt::Display for IdentifierString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "anoma:{IDENTIFIER_STRING_VERSION}:{}:{}",
            caip2(self.home_chain_id),
            self.identifier
        )?;
        if let Some(inception) = &self.inception {
            write!(
                f,
                ":{}",
                URL_SAFE_NO_PAD.encode(inception.inception_bytes())
            )?;
        }
        Ok(())
    }
}

impl FromStr for IdentifierString {
    type Err = IdentifierStringError;

    fn from_str(text: &str) -> Result<Self, IdentifierStringError> {
        let parts: Vec<&str> = text.split(':').collect();
        let (version, namespace, chain_id, identifier, inception) = match parts[..] {
            ["anoma", version, namespace, chain_id, identifier] => {
                (version, namespace, chain_id, identifier, None)
            }
            ["anoma", version, namespace, chain_id, identifier, inception] => {
                (version, namespace, chain_id, identifier, Some(inception))
            }
            ["anoma", version, ..] if version != IDENTIFIER_STRING_VERSION.to_string() => {
                return Err(IdentifierStringError::UnsupportedVersion(
                    version.to_string(),
                ));
            }
            _ => return Err(IdentifierStringError::Malformed),
        };
        if version != IDENTIFIER_STRING_VERSION.to_string() {
            return Err(IdentifierStringError::UnsupportedVersion(
                version.to_string(),
            ));
        }
        let home_chain = format!("{namespace}:{chain_id}");
        let home_chain_id =
            parse_caip2(&home_chain).ok_or(IdentifierStringError::InvalidHomeChain(home_chain))?;
        let identifier = identifier.parse()?;
        let inception = inception
            .map(|inception| {
                let bytes = URL_SAFE_NO_PAD.decode(inception).map_err(|_| {
                    IdentifierStringError::InvalidInception(InceptionError::NotBase64)
                })?;
                KeyEvent::from_inception_bytes(&bytes)
                    .map_err(IdentifierStringError::InvalidInception)
            })
            .transpose()?;
        Ok(Self {
            home_chain_id,
            identifier,
            inception,
        })
    }
}

impl SignedKeyEvent {
    /// The key event of `identifier`, signed with the owner key of `owner`, the internal identity of the key event.
    pub fn sign(
        home_chain_id: u64,
        identifier: Identifier,
        inception: Option<KeyEvent>,
        key_event: KeyEvent,
        owner: &InternalIdentity,
    ) -> Result<Self, anoma_account::Error> {
        let signature = anoma_account::sign_rotation(
            owner.owner_signing_key(),
            identifier.0,
            U256::from(key_event.sequence_number),
            &key_event.external_identity,
            key_event.next_key_digest,
        )?;
        Ok(Self {
            home_chain_id,
            identifier,
            inception,
            key_event,
            signature,
        })
    }

    /// The JSON document of version 1.
    pub fn to_json(&self) -> String {
        let document = SignedKeyEventJson {
            version: SIGNED_KEY_EVENT_VERSION,
            home_chain: caip2(self.home_chain_id),
            identifier: self.identifier.to_string(),
            inception: self.inception.as_ref().map(|inception| InceptionJson {
                external_identity: (&inception.external_identity).into(),
                next_key_digest: inception.next_key_digest,
            }),
            rotation: RotationJson {
                sequence_number: self.key_event.sequence_number,
                external_identity: (&self.key_event.external_identity).into(),
                next_key_digest: self.key_event.next_key_digest,
                signature: self.signature.clone(),
            },
        };
        serde_json::to_string_pretty(&document)
            .expect("the document has only strings, numbers and objects")
    }

    /// The signed key event of a JSON document of version 1. It rejects another version, a missing field and an
    /// unknown field, with an error that names it.
    pub fn from_json(text: &str) -> Result<Self, SignedKeyEventError> {
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(SignedKeyEventError::Invalid)?;
        let version = value.get("version").ok_or(SignedKeyEventError::NoVersion)?;
        if version.as_u64() != Some(SIGNED_KEY_EVENT_VERSION) {
            return Err(SignedKeyEventError::UnsupportedVersion(version.to_string()));
        }
        let document: SignedKeyEventJson =
            serde_json::from_value(value).map_err(SignedKeyEventError::Invalid)?;
        let home_chain_id = parse_caip2(&document.home_chain)
            .ok_or_else(|| SignedKeyEventError::InvalidHomeChain(document.home_chain.clone()))?;
        let identifier = parse_checksummed(&document.identifier)
            .map(Identifier)
            .ok_or_else(|| SignedKeyEventError::InvalidChecksum(document.identifier.clone()))?;
        Ok(Self {
            home_chain_id,
            identifier,
            inception: document.inception.map(|inception| KeyEvent {
                sequence_number: 0,
                external_identity: inception.external_identity.into(),
                next_key_digest: inception.next_key_digest,
            }),
            key_event: KeyEvent {
                sequence_number: document.rotation.sequence_number,
                external_identity: document.rotation.external_identity.into(),
                next_key_digest: document.rotation.next_key_digest,
            },
            signature: document.rotation.signature,
        })
    }
}

/// The JSON document of a signed key event of version 1.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SignedKeyEventJson {
    version: u64,
    home_chain: String,
    identifier: String,
    inception: Option<InceptionJson>,
    rotation: RotationJson,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct InceptionJson {
    external_identity: ExternalIdentityJson,
    next_key_digest: B256,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RotationJson {
    sequence_number: u64,
    external_identity: ExternalIdentityJson,
    next_key_digest: B256,
    signature: Bytes,
}

/// An external identity in JSON, with each 32-byte value as 64 hexadecimal digits after `0x`.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ExternalIdentityJson {
    owner_key: PointJson,
    nullifier_key_commitment: B256,
    discovery_key: PointJson,
    encryption_key: PointJson,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PointJson {
    x: B256,
    y: B256,
}

impl From<&account::ExternalIdentity> for ExternalIdentityJson {
    fn from(identity: &account::ExternalIdentity) -> Self {
        let point = |point: &account::GrumpkinPoint| PointJson {
            x: point.x.into(),
            y: point.y.into(),
        };
        Self {
            owner_key: PointJson {
                x: identity.ownerKey.x,
                y: identity.ownerKey.y,
            },
            nullifier_key_commitment: identity.nullifierKeyCommitment,
            discovery_key: point(&identity.discoveryKey),
            encryption_key: point(&identity.encryptionKey),
        }
    }
}

impl From<ExternalIdentityJson> for account::ExternalIdentity {
    fn from(identity: ExternalIdentityJson) -> Self {
        let point = |point: PointJson| account::GrumpkinPoint {
            x: point.x.into(),
            y: point.y.into(),
        };
        Self {
            ownerKey: account::PublicKey {
                x: identity.owner_key.x,
                y: identity.owner_key.y,
            },
            nullifierKeyCommitment: identity.nullifier_key_commitment,
            discoveryKey: point(identity.discovery_key),
            encryptionKey: point(identity.encryption_key),
        }
    }
}

/// The CAIP-2 ID of an EVM chain.
pub fn caip2(chain_id: u64) -> String {
    format!("eip155:{chain_id}")
}

/// The chain ID of a CAIP-2 ID `eip155:<decimal chain ID>`, with no sign and no leading zero.
pub fn parse_caip2(text: &str) -> Option<u64> {
    let reference = text.strip_prefix("eip155:")?;
    let chain_id: u64 = reference.parse().ok()?;
    (chain_id.to_string() == reference).then_some(chain_id)
}

/// The address of `0x` and 40 hexadecimal digits with the EIP-55 checksum.
fn parse_checksummed(text: &str) -> Option<Address> {
    let digits = text.strip_prefix("0x")?;
    if digits.len() != 40 {
        return None;
    }
    let address: Address = text.parse().ok()?;
    (address.to_checksum(None) == text).then_some(address)
}

/// A new identity of the wallet: its number in the phrase and its identifier string, with the inception.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewIdentity {
    pub index: u32,
    pub identifier_string: IdentifierString,
}

/// The inception of owner identity `index` of the phrase: key event 0, which commits to the owner key of key event 1.
pub(crate) fn owner_inception(
    phrase: &RecoveryPhrase,
    index: u32,
) -> Result<(InternalIdentity, KeyEvent), Error> {
    let internal_identity = phrase.internal_identity(index, 0)?;
    let next = phrase.internal_identity(index, 1)?;
    let inception = KeyEvent::new(
        0,
        &internal_identity.external_identity(),
        anoma_account::key_digest(next.owner_signing_key().verifying_key()),
    );
    Ok((internal_identity, inception))
}

impl<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> Wallet<S, K, C, P> {
    /// Creates the owner identity with the next free index of the phrase, and keeps its inception and its keys. It
    /// sends no transaction and keeps no copy of the phrase (FR-001, FR-003, FR-005, FR-026). If the wallet has owner
    /// identities, the phrase must derive the first of them.
    pub fn create_identity(&mut self, phrase: &RecoveryPhrase) -> Result<NewIdentity, Error> {
        let identities = self.identities()?;
        if let Some(first) = identities
            .iter()
            .find(|record| record.kind == IdentityKind::Owner)
        {
            let (_, inception) = owner_inception(phrase, first.index)?;
            if inception.identifier(&self.parts.home) != first.identifier {
                return Err(Error::WrongPhrase {
                    identity: first.index,
                });
            }
        }
        let index = identities
            .iter()
            .map(|record| record.index.saturating_add(1))
            .max()
            .unwrap_or(0);
        let (internal_identity, inception) = owner_inception(phrase, index)?;
        let identifier = inception.identifier(&self.parts.home);
        let derivation_secret = phrase.derivation_secret(index, 0)?;
        let identity = IdentityRecord {
            index,
            kind: IdentityKind::Owner,
            identifier,
            inception: inception.clone(),
            sequence_number: 0,
            has_code: false,
        };
        // The inception needs no signature: the identifier commits to it.
        let key_event = KeyEventRecord {
            identity: index,
            key_event: inception.clone(),
            internal_identity,
            derivation_secret,
            signature: Bytes::new(),
            state: KeyEventState::Signed,
        };
        transact(&mut self.store, |tx| {
            tx.put_identity(&identity)?;
            Ok(tx.put_key_event(&key_event)?)
        })?;
        Ok(NewIdentity {
            index,
            identifier_string: IdentifierString {
                home_chain_id: self.parts.home.chain_id,
                identifier,
                inception: Some(inception),
            },
        })
    }

    /// The identities of the wallet, by index.
    pub fn identities(&mut self) -> Result<Vec<IdentityRecord>, Error> {
        transact(&mut self.store, |tx| Ok(tx.identities()?))
    }

    /// The identity with the index.
    pub fn identity(&mut self, identity: u32) -> Result<IdentityRecord, Error> {
        self.identities()?
            .into_iter()
            .find(|record| record.index == identity)
            .ok_or(Error::UnknownIdentity { identity })
    }

    /// The identifier string of an identity: with the inception while the account has no code on the home chain
    /// (FR-003, FR-026). The wallet asks the home chain whether the account has code. An identifier string with the
    /// inception is valid in either case (FR-006), so if the home chain does not answer, the string keeps the
    /// inception.
    pub async fn identifier_string(&mut self, identity: u32) -> Result<IdentifierString, Error> {
        let mut record = self.identity(identity)?;
        if !record.has_code
            && let Ok(key_events) = self.parts.key_states.key_events(record.identifier).await
            && !key_events.is_empty()
        {
            record.has_code = true;
            transact(&mut self.store, |tx| Ok(tx.put_identity(&record)?))?;
        }
        Ok(IdentifierString {
            home_chain_id: self.parts.home.chain_id,
            identifier: record.identifier,
            inception: (!record.has_code).then(|| record.inception.clone()),
        })
    }
}

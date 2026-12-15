//! The recovery phrase, the SLIP-0010 derivation on P-256, and the reduction of each key into its field (data-model,
//! Derivation layout). Each step of each path is hardened, so a leaked child key gives no parent and no sibling (D5).

use std::fmt;
use std::str::FromStr;

use anoma_arm::resource::NullifierKey;
use anoma_arm::{Fr, Scalar};
use anoma_discovery::encryption::SecretKey;
use ark_ff::PrimeField;
use bip0032::curve::nist256p1::{Nist256p1Curve, P256Backend};
use bip0032::slip10::{Slip10MasterKey, Slip10NonHardenedDerivation};
use bip0032::{ChildNumber, ExtendedPrivateKey};
use bip39::{Language, Mnemonic};
use hmac::{Hmac, KeyInit, Mac};
use p256::ecdsa::SigningKey;
use p256::elliptic_curve::PrimeField as _;
use p256::{FieldBytes, NonZeroScalar};
use rand_core::{OsRng, RngCore};
use sha2::Sha512;
use zeroize::Zeroizing;

use crate::identity::InternalIdentity;

/// The purpose of the layout version 1: ASCII `anom`. A new layout takes a new purpose (FR-017).
pub const PURPOSE: u32 = 0x616E_6F6D;

/// The number of words of a recovery phrase.
pub const PHRASE_WORDS: usize = 24;

/// The first hardened index of SLIP-0010; each index of the layout is below it.
const HARDENED: u32 = 1 << 31;

/// The domain tags of the reductions, one for each role.
const NULLIFIER_KEY_TAG: &[u8] = b"anoma-local-v1-nullifier-key";
const DISCOVERY_KEY_TAG: &[u8] = b"anoma-local-v1-discovery-key";
const DECRYPTION_KEY_TAG: &[u8] = b"anoma-local-v1-decryption-key";

type Curve = Nist256p1Curve<P256Backend>;

/// The role of a node below an identity: the third step of `m / PURPOSE' / identity' / role' / index'`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    OwnerKey = 0,
    NullifierKey = 1,
    DiscoveryKey = 2,
    DecryptionKey = 3,
    DerivationSecret = 4,
    IssuerKey = 5,
}

/// Why a text is not a recovery phrase.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PhraseError {
    #[error("the recovery phrase has {0} words, and a recovery phrase has 24")]
    WordCount(usize),
    #[error("word {0} of the recovery phrase is not in the BIP-39 English word list")]
    UnknownWord(usize),
    #[error("the checksum of the recovery phrase is wrong")]
    Checksum,
}

/// Why the layout gives no key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DerivationError {
    #[error("the index {0} is not below 2^31, the first hardened index of SLIP-0010")]
    IndexTooLarge(u64),
    #[error("the {0:?} key reduces to zero, which is no Grumpkin key")]
    ZeroKey(Role),
    #[error("the derivation secret is not a P-256 key")]
    InvalidDerivationSecret,
}

/// A BIP-39 mnemonic of 24 English words with the empty passphrase. `Display` is the only way to show it, and it
/// zeroizes its words on drop.
#[derive(Clone, PartialEq, Eq)]
pub struct RecoveryPhrase(Mnemonic);

/// The node key and the chain code of `m / PURPOSE' / identity' / 4' / n'`. It gives the unpublished external
/// identities of key event `n` with no recovery phrase (D6). It zeroizes its bytes on drop.
#[derive(Clone, PartialEq, Eq)]
pub struct DerivationSecret(Node);

/// A node of the derivation tree: its P-256 key and its chain code.
#[derive(Clone, PartialEq, Eq)]
struct Node {
    key: Zeroizing<[u8; 32]>,
    chain_code: Zeroizing<[u8; 32]>,
}

impl RecoveryPhrase {
    /// A new phrase from 256 bits of entropy of the operating system.
    pub fn generate() -> Self {
        let mut entropy = Zeroizing::new([0; 32]);
        OsRng.fill_bytes(entropy.as_mut());
        Self(Mnemonic::from_entropy(entropy.as_ref()).expect("32 bytes are a valid entropy length"))
    }

    /// The internal identity of key event `sequence_number` of owner identity `identity`.
    pub fn internal_identity(
        &self,
        identity: u32,
        sequence_number: u64,
    ) -> Result<InternalIdentity, DerivationError> {
        let index = index(sequence_number)?;
        let parent = self.identity_node(identity)?;
        internal_identity(
            &parent.child(Role::OwnerKey as u32)?.child(index)?,
            [Role::NullifierKey, Role::DiscoveryKey, Role::DecryptionKey]
                .map(|role| parent.child(role as u32).and_then(|node| node.child(index))),
        )
    }

    /// The internal identity of issuer identity `identity`: the owner key of role 5 at index 0, and the other keys of
    /// key event 0. An issuer identity has no next key.
    pub fn issuer_identity(&self, identity: u32) -> Result<InternalIdentity, DerivationError> {
        let parent = self.identity_node(identity)?;
        internal_identity(
            &parent.child(Role::IssuerKey as u32)?.child(0)?,
            [Role::NullifierKey, Role::DiscoveryKey, Role::DecryptionKey]
                .map(|role| parent.child(role as u32).and_then(|node| node.child(0))),
        )
    }

    /// The derivation secret of key event `sequence_number` of identity `identity`.
    pub fn derivation_secret(
        &self,
        identity: u32,
        sequence_number: u64,
    ) -> Result<DerivationSecret, DerivationError> {
        let node = self
            .identity_node(identity)?
            .child(Role::DerivationSecret as u32)?
            .child(index(sequence_number)?)?;
        Ok(DerivationSecret(Node::from_extended(&node)))
    }

    /// The node `m / PURPOSE' / identity'`, with SLIP-0010 of `bip0032`.
    fn identity_node(&self, identity: u32) -> Result<Extended, DerivationError> {
        let seed = Zeroizing::new(self.0.to_seed_normalized(""));
        let master = ExtendedPrivateKey::<Curve>::new_slip10(seed.as_ref())
            .expect("the SLIP-0010 master key retries until it is valid");
        Extended(master)
            .child(PURPOSE)?
            .child(index(identity.into())?)
    }
}

impl FromStr for RecoveryPhrase {
    type Err = PhraseError;

    /// The phrase of 24 English words that have a valid checksum, separated by white space.
    fn from_str(words: &str) -> Result<Self, PhraseError> {
        let count = words.split_whitespace().count();
        if count != PHRASE_WORDS {
            return Err(PhraseError::WordCount(count));
        }
        let normalized = Zeroizing::new(words.split_whitespace().collect::<Vec<_>>().join(" "));
        Mnemonic::parse_in(Language::English, normalized.as_str())
            .map(Self)
            .map_err(|error| match error {
                bip39::Error::UnknownWord(index) => PhraseError::UnknownWord(index + 1),
                bip39::Error::BadWordCount(count) => PhraseError::WordCount(count),
                _ => PhraseError::Checksum,
            })
    }
}

impl fmt::Display for RecoveryPhrase {
    /// The 24 words, separated by spaces.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl fmt::Debug for RecoveryPhrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RecoveryPhrase(<redacted>)")
    }
}

impl DerivationSecret {
    /// The derivation secret of its node key and chain code, as the wallet store holds them.
    pub fn from_bytes(key: [u8; 32], chain_code: [u8; 32]) -> Result<Self, DerivationError> {
        let (key, chain_code) = (Zeroizing::new(key), Zeroizing::new(chain_code));
        p256::SecretKey::from_bytes(&FieldBytes::from(*key))
            .map_err(|_| DerivationError::InvalidDerivationSecret)?;
        Ok(Self(Node { key, chain_code }))
    }

    /// The node key and the chain code.
    pub fn to_bytes(&self) -> (Zeroizing<[u8; 32]>, Zeroizing<[u8; 32]>) {
        (self.0.key.clone(), self.0.chain_code.clone())
    }

    /// The hardened child `index'` of the node of the derivation secret, with SLIP-0010 for NIST P-256.
    pub fn hardened_child(&self, index: u32) -> Result<Self, DerivationError> {
        Ok(Self(self.0.hardened_child(index_u32(index)?)))
    }

    /// The internal identity of the unpublished external identity `index`: its keys are at `D / index' / role'`.
    pub fn unpublished_identity(&self, index: u32) -> Result<InternalIdentity, DerivationError> {
        let parent = self.0.hardened_child(index_u32(index)?);
        internal_identity(
            &parent.hardened_child(Role::OwnerKey as u32),
            [Role::NullifierKey, Role::DiscoveryKey, Role::DecryptionKey]
                .map(|role| Ok(parent.hardened_child(role as u32))),
        )
    }
}

impl fmt::Debug for DerivationSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DerivationSecret(<redacted>)")
    }
}

/// An extended key of `bip0032`, whose children the layout derives with SLIP-0010.
struct Extended(ExtendedPrivateKey<Curve>);

impl Extended {
    fn child(&self, index: u32) -> Result<Self, DerivationError> {
        let child = ChildNumber::new(index, true)
            .map_err(|_| DerivationError::IndexTooLarge(index.into()))?;
        Ok(Self(
            self.0
                .derive_slip10_child(child)
                .expect("SLIP-0010 retries until the child key is valid"),
        ))
    }
}

/// The keys of a node of `bip0032` and of a node of `Node::hardened_child` are the same type, so one function
/// reduces both.
trait NodeKey {
    fn node_key(&self) -> Zeroizing<[u8; 32]>;
}

impl NodeKey for Extended {
    fn node_key(&self) -> Zeroizing<[u8; 32]> {
        self.0.to_bytes()
    }
}

impl NodeKey for Node {
    fn node_key(&self) -> Zeroizing<[u8; 32]> {
        self.key.clone()
    }
}

impl Node {
    fn from_extended(node: &Extended) -> Self {
        Self {
            key: node.0.to_bytes(),
            chain_code: Zeroizing::new(node.0.chain_code()),
        }
    }

    /// The hardened child `index'` with the private key derivation of SLIP-0010 for NIST P-256. `bip0032` cannot make
    /// an extended key of a stored node key and chain code, so the wallet derives the children of a derivation secret
    /// here, as `bip0032` does: it retries if the tweak is zero or not below the group order, or if the child key is
    /// zero. The tests check it against `bip0032`.
    fn hardened_child(&self, index: u32) -> Self {
        let number = (index | HARDENED).to_be_bytes();
        let parent = NonZeroScalar::from_repr(FieldBytes::from(*self.key))
            .expect("a node key is a nonzero scalar");
        let mut data = Zeroizing::new([0; 37]);
        data[1..33].copy_from_slice(self.key.as_ref());
        data[33..].copy_from_slice(&number);
        loop {
            let mut mac = <Hmac<Sha512> as KeyInit>::new_from_slice(self.chain_code.as_ref())
                .expect("HMAC takes a key of any length");
            mac.update(data.as_ref());
            let output = Zeroizing::new(<[u8; 64]>::from(mac.finalize().into_bytes()));
            let (left, right) = output.split_at(32);
            let tweak = Option::<NonZeroScalar>::from(NonZeroScalar::from_repr(FieldBytes::from(
                <[u8; 32]>::try_from(left).expect("the left half has 32 bytes"),
            )));
            if let Some(tweak) = tweak {
                let child = Zeroizing::new(*tweak.as_ref() + *parent.as_ref());
                if let Some(child) = Option::<NonZeroScalar>::from(NonZeroScalar::new(*child)) {
                    return Self {
                        key: Zeroizing::new(child.to_repr().into()),
                        chain_code: Zeroizing::new(
                            right.try_into().expect("the right half has 32 bytes"),
                        ),
                    };
                }
            }
            data[0] = 0x01;
            data[1..33].copy_from_slice(right);
        }
    }
}

/// The internal identity of the owner node and of the nodes of the nullifier, discovery and decryption keys.
fn internal_identity<N: NodeKey, M: NodeKey>(
    owner: &N,
    [nullifier, discovery, decryption]: [Result<M, DerivationError>; 3],
) -> Result<InternalIdentity, DerivationError> {
    let owner_signing_key = SigningKey::from_bytes(&FieldBytes::from(*owner.node_key()))
        .expect("a node key is a nonzero scalar below the order of P-256");
    let grumpkin_key =
        |node: &M, tag, role| grumpkin_secret_key(reduce::<Scalar>(tag, &node.node_key()), role);
    Ok(InternalIdentity::new(
        owner_signing_key,
        NullifierKey(reduce::<Fr>(NULLIFIER_KEY_TAG, &nullifier?.node_key())),
        grumpkin_key(&discovery?, DISCOVERY_KEY_TAG, Role::DiscoveryKey)?,
        grumpkin_key(&decryption?, DECRYPTION_KEY_TAG, Role::DecryptionKey)?,
    ))
}

/// The Grumpkin secret key of the reduced key of `role`. A zero has a negligible probability, and it is an error.
pub fn grumpkin_secret_key(scalar: Scalar, role: Role) -> Result<SecretKey, DerivationError> {
    SecretKey::from_scalar(scalar).ok_or(DerivationError::ZeroKey(role))
}

/// `HMAC-SHA512(key = tag, message = node key)`, read as a big-endian integer of 512 bits and reduced modulo the order
/// of the field.
pub fn reduce<F: PrimeField>(tag: &[u8], node_key: &[u8; 32]) -> F {
    let mut mac =
        <Hmac<Sha512> as KeyInit>::new_from_slice(tag).expect("HMAC takes a key of any length");
    mac.update(node_key);
    let output = Zeroizing::new(<[u8; 64]>::from(mac.finalize().into_bytes()));
    F::from_be_bytes_mod_order(output.as_ref())
}

/// The hardened index of a sequence number or an identity number.
fn index(value: u64) -> Result<u32, DerivationError> {
    u32::try_from(value)
        .ok()
        .filter(|&index| index < HARDENED)
        .ok_or(DerivationError::IndexTooLarge(value))
}

fn index_u32(value: u32) -> Result<u32, DerivationError> {
    index(value.into())
}

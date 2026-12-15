//! The client of the P256Account contract: the key digests, the rotation messages, the signatures of a P-256 key and
//! the address of an account. The key signs a message with ECDSA over SHA-256, as the token logic signs.

use alloy::primitives::{Address, B256, Bytes, U256, hex, keccak256};
use alloy::sol_types::{SolStruct, SolValue};
use anoma_bindings::generated::p256_account::IP256Account::{
    ExternalIdentity, GrumpkinPoint, PublicKey,
};
use anoma_bindings::generated::p256_account_factory::IP256Account as factory;
use p256::ecdsa::signature::{self, Keypair, Signer, Verifier};
use p256::ecdsa::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};

/// The types of the rotation message, with the names and the field order of the contract, so that alloy computes
/// their EIP-712 type hashes and encoded data.
mod message {
    alloy::sol! {
        struct PublicKey {
            bytes32 x;
            bytes32 y;
        }

        struct GrumpkinPoint {
            uint256 x;
            uint256 y;
        }

        struct ExternalIdentity {
            PublicKey ownerKey;
            bytes32 nullifierKeyCommitment;
            GrumpkinPoint discoveryKey;
            GrumpkinPoint encryptionKey;
        }

        struct Rotation {
            address account;
            uint256 sequenceNumber;
            ExternalIdentity externalIdentity;
            bytes32 nextKeyDigest;
        }
    }
}

/// The init code of an EIP-1167 clone before the address of the implementation, as `Clones.cloneDeterministic` of
/// OpenZeppelin deploys it.
const CLONE_INIT_CODE_PREFIX: [u8; 20] = hex!("3d602d80600a3d3981f3363d3d373d3d3d363d73");

/// The init code of an EIP-1167 clone after the address of the implementation.
const CLONE_INIT_CODE_SUFFIX: [u8; 15] = hex!("5af43d82803e903d91602b57fd5bf3");

/// The errors of the signatures and the keys of an account.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The coordinates of an owner key are not a point of P-256.
    #[error("the owner key is not a point of P-256")]
    InvalidPublicKey,
    /// The signing key is not the owner key of the external identity of the rotation.
    #[error("the signing key is not the owner key of the external identity of the rotation")]
    NotTheOwnerKey,
    /// The signature is not 64 bytes `r ‖ s` with low `s` by the owner key over the rotation message.
    #[error("the rotation signature is not a signature of the owner key over the rotation message")]
    InvalidRotationSignature,
    /// The signature is not 64 bytes `r ‖ s` with low `s` by the owner key over the hash.
    #[error("the signature is not a signature of the owner key over the hash")]
    InvalidSignature,
    /// The signer did not sign the message.
    #[error("the signer did not sign the message")]
    Signature(#[source] signature::Error),
}

/// The key as the contract takes it: the big-endian coordinates of its point.
pub fn public_key(key: &VerifyingKey) -> PublicKey {
    let point = key.to_sec1_point(false);
    let bytes = point.as_bytes();
    PublicKey {
        x: B256::from_slice(&bytes[1..33]),
        y: B256::from_slice(&bytes[33..65]),
    }
}

/// The key of the coordinates that the contract holds, if they are a point of P-256.
pub fn verifying_key(key: &PublicKey) -> Result<VerifyingKey, Error> {
    let bytes = [&[0x04], key.x.as_slice(), key.y.as_slice()].concat();
    VerifyingKey::from_sec1_bytes(&bytes).map_err(|_| Error::InvalidPublicKey)
}

/// The digest of a key, to which an account commits for its next key: the SHA-256 hash of `x ‖ y`.
pub fn key_digest(key: &VerifyingKey) -> B256 {
    let PublicKey { x, y } = public_key(key);
    let digest: [u8; 32] = Sha256::new()
        .chain_update(x)
        .chain_update(y)
        .finalize()
        .into();
    B256::from(digest)
}

/// The external identity as the factory bindings take it, which have their own types of the same structs.
pub fn factory_external_identity(
    external_identity: &ExternalIdentity,
) -> factory::ExternalIdentity {
    let ExternalIdentity {
        ownerKey,
        nullifierKeyCommitment,
        discoveryKey,
        encryptionKey,
    } = external_identity;
    let point = |point: &GrumpkinPoint| factory::GrumpkinPoint {
        x: point.x,
        y: point.y,
    };
    factory::ExternalIdentity {
        ownerKey: factory::PublicKey {
            x: ownerKey.x,
            y: ownerKey.y,
        },
        nullifierKeyCommitment: *nullifierKeyCommitment,
        discoveryKey: point(discoveryKey),
        encryptionKey: point(encryptionKey),
    }
}

/// The address of the account of an inception, which `getAddress` of the factory gives: the CREATE2 address of an
/// EIP-1167 clone of `implementation` from `factory`, with the salt `keccak256(abi.encode(externalIdentity,
/// nextKeyDigest))`.
pub fn account_address(
    factory: Address,
    implementation: Address,
    external_identity: &ExternalIdentity,
    next_key_digest: B256,
) -> Address {
    let salt = keccak256((external_identity.clone(), next_key_digest).abi_encode_params());
    let init_code = [
        CLONE_INIT_CODE_PREFIX.as_slice(),
        implementation.as_slice(),
        CLONE_INIT_CODE_SUFFIX.as_slice(),
    ]
    .concat();
    factory.create2(salt, keccak256(init_code))
}

/// The message that the owner key of a new key event signs to rotate the key state of `account` to the key event:
/// the EIP-712 type hash and encoded data of the `Rotation`, with no domain. `sequence_number` counts this rotation.
pub fn rotation_message(
    account: Address,
    sequence_number: U256,
    external_identity: &ExternalIdentity,
    next_key_digest: B256,
) -> Vec<u8> {
    let ExternalIdentity {
        ownerKey,
        nullifierKeyCommitment,
        discoveryKey,
        encryptionKey,
    } = external_identity;
    let point = |point: &GrumpkinPoint| message::GrumpkinPoint {
        x: point.x,
        y: point.y,
    };
    let rotation = message::Rotation {
        account,
        sequenceNumber: sequence_number,
        externalIdentity: message::ExternalIdentity {
            ownerKey: message::PublicKey {
                x: ownerKey.x,
                y: ownerKey.y,
            },
            nullifierKeyCommitment: *nullifierKeyCommitment,
            discoveryKey: point(discoveryKey),
            encryptionKey: point(encryptionKey),
        },
        nextKeyDigest: next_key_digest,
    };
    [
        rotation.eip712_type_hash().as_slice(),
        &rotation.eip712_encode_data(),
    ]
    .concat()
}

/// Signs the rotation of the key state of `account` to a new key event with the owner key of its external identity.
pub fn sign_rotation<S>(
    owner_key: &S,
    account: Address,
    sequence_number: U256,
    external_identity: &ExternalIdentity,
    next_key_digest: B256,
) -> Result<Bytes, Error>
where
    S: Signer<Signature> + Keypair<VerifyingKey = VerifyingKey> + ?Sized,
{
    if public_key(&owner_key.verifying_key()) != external_identity.ownerKey {
        return Err(Error::NotTheOwnerKey);
    }
    sign(
        owner_key,
        &rotation_message(account, sequence_number, external_identity, next_key_digest),
    )
}

/// Checks a rotation signature as `rotate` of the account checks it: 64 bytes `r ‖ s` with low `s` by the owner key
/// of the external identity over the rotation message.
pub fn verify_rotation(
    account: Address,
    sequence_number: U256,
    external_identity: &ExternalIdentity,
    next_key_digest: B256,
    signature: &[u8],
) -> Result<(), Error> {
    let key = verifying_key(&external_identity.ownerKey)?;
    let signature =
        Signature::from_slice(signature).map_err(|_| Error::InvalidRotationSignature)?;
    if signature.normalize_s() != signature {
        return Err(Error::InvalidRotationSignature);
    }
    let message = rotation_message(account, sequence_number, external_identity, next_key_digest);
    key.verify(&message, &signature)
        .map_err(|_| Error::InvalidRotationSignature)
}

/// Signs the 32 bytes of a hash: a user operation hash, or an ERC-1271 hash after the nested EIP-712 steps of ERC-7739.
pub fn sign_hash<S: Signer<Signature> + ?Sized>(signer: &S, hash: B256) -> Result<Bytes, Error> {
    sign(signer, hash.as_slice())
}

/// Checks a signature of `sign_hash`: 64 bytes `r ‖ s` with low `s` by the owner key over the 32 bytes of the hash.
pub fn verify_hash(owner_key: &PublicKey, hash: B256, signature: &[u8]) -> Result<(), Error> {
    let key = verifying_key(owner_key)?;
    let signature = Signature::from_slice(signature).map_err(|_| Error::InvalidSignature)?;
    if signature.normalize_s() != signature {
        return Err(Error::InvalidSignature);
    }
    key.verify(hash.as_slice(), &signature)
        .map_err(|_| Error::InvalidSignature)
}

/// The 64 bytes `r ‖ s` of a signature over a message, with the low `s` that the account accepts.
pub fn sign<S: Signer<Signature> + ?Sized>(signer: &S, message: &[u8]) -> Result<Bytes, Error> {
    let signature = signer
        .try_sign(message)
        .map_err(Error::Signature)?
        .normalize_s();
    Ok(Bytes::copy_from_slice(&signature.to_bytes()))
}

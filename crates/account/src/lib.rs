//! The client of the P256Account contract: the key digests, the rotation messages and the signatures of a P-256 key,
//! which signs a message with ECDSA over SHA-256, as keriox and the token logic sign.

use alloy::primitives::{Address, B256, Bytes, U256};
use alloy::sol;
use alloy::sol_types::SolStruct;
use anoma_bindings::generated::p256_account::IP256Account::PublicKey;
use p256::ecdsa::signature::{self, Signer};
use p256::ecdsa::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};

sol! {
    /// A rotation, whose message is the type hash and the ABI encoding of its fields.
    struct Rotation {
        address account;
        uint256 sequenceNumber;
        bytes32 nextKeyDigest;
    }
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

/// The message that the next key signs to rotate the key of `account`, where `sequence_number` counts this rotation.
pub fn rotation_message(account: Address, sequence_number: U256, next_key_digest: B256) -> Vec<u8> {
    let rotation = Rotation {
        account,
        sequenceNumber: sequence_number,
        nextKeyDigest: next_key_digest,
    };
    [
        rotation.eip712_type_hash().as_slice(),
        &rotation.eip712_encode_data(),
    ]
    .concat()
}

/// Signs a rotation of the key of `account` with the next key.
pub fn sign_rotation<S: Signer<Signature> + ?Sized>(
    next_key: &S,
    account: Address,
    sequence_number: U256,
    new_next_key_digest: B256,
) -> Result<Bytes, signature::Error> {
    sign(
        next_key,
        &rotation_message(account, sequence_number, new_next_key_digest),
    )
}

/// Signs the 32 bytes of a hash: a user operation hash, or an ERC-1271 hash after the nested EIP-712 steps of ERC-7739.
pub fn sign_hash<S: Signer<Signature> + ?Sized>(
    signer: &S,
    hash: B256,
) -> Result<Bytes, signature::Error> {
    sign(signer, hash.as_slice())
}

/// The 64 bytes `r ‖ s` of a signature over a message, with the low `s` that the account accepts.
pub fn sign<S: Signer<Signature> + ?Sized>(
    signer: &S,
    message: &[u8],
) -> Result<Bytes, signature::Error> {
    let signature = signer.try_sign(message)?.normalize_s();
    Ok(Bytes::copy_from_slice(&signature.to_bytes()))
}

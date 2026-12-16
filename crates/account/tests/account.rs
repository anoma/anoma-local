//! The keys, the account addresses, the rotation messages and the signatures of `anoma-account` against the values and
//! the encodings of the contracts (contracts/account.md). The known answers come from the forge tests of the factory.

use alloy::primitives::{Address, B256, U256, address, b256, keccak256, uint};
use alloy::sol_types::SolValue;
use anoma_account::{
    Error, account_address, factory_external_identity, key_digest, public_key, rotation_message,
    sign, sign_hash, sign_rotation, verify_hash, verify_rotation, verifying_key,
};
use anoma_bindings::generated::p256_account::IP256Account::{
    ExternalIdentity, GrumpkinPoint, PublicKey,
};
use anyhow::{Context, Result, ensure};
use p256::ecdsa::signature::{self, Keypair, Signer, Verifier};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};

/// The modulus of the BN254 scalar field.
const FIELD_MODULUS: U256 =
    uint!(21888242871839275222246405745257275088548364400416034343698204186575808495617_U256);

/// The y coordinate of the Grumpkin generator `(1, y)`.
const GRUMPKIN_GENERATOR_Y: U256 = uint!(0x2cf135e7506a45d632d270d45f1181294833fc48d823f272c_U256);

/// The order of the P-256 group.
const P256_ORDER: U256 =
    uint!(0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551_U256);

/// The nullifier key commitment of the forge tests: `keccak256("nullifier key")` modulo the BN254 scalar field.
const NULLIFIER_KEY_COMMITMENT: B256 =
    b256!("1bc463978b7c8b154646bad02549eda9542d36baea31f79e7fb2742524225efd");

/// The digest of the P-256 key of the secret scalar 2 in the forge tests.
const NEXT_KEY_DIGEST: B256 =
    b256!("d07aeb134840b15242e12d4a06ce3ab493cbd020ebc3bd5aaecd822f51e0c3d8");

/// The factory that the forge test contract deploys first.
const FACTORY: Address = address!("5615dEB798BB3E4dFa0139dFa1b3D433Cc23b72f");

/// The implementation that `FACTORY` deploys in its constructor.
const IMPLEMENTATION: Address = address!("104fBc016F4bb334D775a19E8A6510109AC63E00");

/// The address that `getAddress` of `FACTORY` gives for `external_identity()` and `NEXT_KEY_DIGEST`.
const ACCOUNT: Address = address!("F1aCd7CB00D9C12aFF1bd8a99e5395013a1A2929");

/// The rotation type of the contract, with the types that it references.
const ROTATION_TYPE: &str = "Rotation(address account,uint256 sequenceNumber,ExternalIdentity externalIdentity,\
    bytes32 nextKeyDigest)ExternalIdentity(PublicKey ownerKey,bytes32 nullifierKeyCommitment,\
    GrumpkinPoint discoveryKey,GrumpkinPoint encryptionKey)GrumpkinPoint(uint256 x,uint256 y)\
    PublicKey(bytes32 x,bytes32 y)";

/// The external identity type of the contract, with the types that it references.
const EXTERNAL_IDENTITY_TYPE: &str = "ExternalIdentity(PublicKey ownerKey,bytes32 nullifierKeyCommitment,\
    GrumpkinPoint discoveryKey,GrumpkinPoint encryptionKey)GrumpkinPoint(uint256 x,uint256 y)\
    PublicKey(bytes32 x,bytes32 y)";

/// The account of the rotations of the tests.
const ROTATED_ACCOUNT: Address = address!("00000000000000000000000000000000000000a1");

/// A signer that fails, with the verifying key of the secret scalar 1.
struct FailingSigner(VerifyingKey);

impl Signer<Signature> for FailingSigner {
    fn try_sign(&self, _message: &[u8]) -> Result<Signature, signature::Error> {
        Err(signature::Error::new())
    }
}

impl Keypair for FailingSigner {
    type VerifyingKey = VerifyingKey;

    fn verifying_key(&self) -> VerifyingKey {
        self.0
    }
}

#[test]
fn public_key_of_the_secret_scalar_1_is_the_generator_of_p256() -> Result<()> {
    let generator = PublicKey {
        x: b256!("6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296"),
        y: b256!("4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5"),
    };
    let key = signing_key(1)?;
    ensure!(public_key(key.verifying_key()) == generator);
    ensure!(verifying_key(&generator)? == *key.verifying_key());
    Ok(())
}

#[test]
fn key_digest_is_the_digest_of_the_forge_tests() -> Result<()> {
    ensure!(key_digest(signing_key(2)?.verifying_key()) == NEXT_KEY_DIGEST);
    Ok(())
}

#[test]
fn verifying_key_rejects_a_point_off_the_curve() -> Result<()> {
    let generator = public_key(signing_key(1)?.verifying_key());
    let cases = [
        (
            "y changed",
            PublicKey {
                y: !generator.y,
                ..generator
            },
        ),
        ("zero", PublicKey::default()),
        (
            "x above the field",
            PublicKey {
                x: B256::repeat_byte(0xff),
                ..generator
            },
        ),
    ];
    for (name, key) in cases {
        ensure!(
            matches!(verifying_key(&key), Err(Error::InvalidPublicKey)),
            "{name}: the key is valid"
        );
    }
    Ok(())
}

#[test]
fn account_address_is_the_address_of_get_address() -> Result<()> {
    let address = account_address(
        FACTORY,
        IMPLEMENTATION,
        &external_identity()?,
        NEXT_KEY_DIGEST,
    );
    ensure!(address == ACCOUNT, "{address} is not {ACCOUNT}");
    Ok(())
}

#[test]
fn account_address_binds_the_factory_the_implementation_and_each_field_of_the_inception()
-> Result<()> {
    let identity = external_identity()?;
    let other = Address::repeat_byte(0x11);
    let mut cases = vec![
        (
            "factory",
            other,
            IMPLEMENTATION,
            identity.clone(),
            NEXT_KEY_DIGEST,
        ),
        (
            "implementation",
            FACTORY,
            other,
            identity.clone(),
            NEXT_KEY_DIGEST,
        ),
        (
            "next key digest",
            FACTORY,
            IMPLEMENTATION,
            identity.clone(),
            !NEXT_KEY_DIGEST,
        ),
    ];
    for (name, changed) in changed_identities(&identity) {
        cases.push((name, FACTORY, IMPLEMENTATION, changed, NEXT_KEY_DIGEST));
    }
    for (name, factory, implementation, identity, next_key_digest) in cases {
        ensure!(
            account_address(factory, implementation, &identity, next_key_digest) != ACCOUNT,
            "{name}: the address does not change"
        );
    }
    Ok(())
}

#[test]
fn factory_external_identity_keeps_each_field() -> Result<()> {
    let identity = external_identity()?;
    ensure!(factory_external_identity(&identity).abi_encode() == identity.abi_encode());
    Ok(())
}

#[test]
fn rotation_message_is_the_encoding_of_the_contract() -> Result<()> {
    let identity = external_identity()?;
    let sequence_number = U256::from(7);

    let point_type_hash = keccak256("GrumpkinPoint(uint256 x,uint256 y)");
    let hash_point =
        |point: &GrumpkinPoint| keccak256((point_type_hash, point.x, point.y).abi_encode_params());
    let owner_key_hash = keccak256(
        (
            keccak256("PublicKey(bytes32 x,bytes32 y)"),
            identity.ownerKey.x,
            identity.ownerKey.y,
        )
            .abi_encode_params(),
    );
    let identity_hash = keccak256(
        (
            keccak256(EXTERNAL_IDENTITY_TYPE),
            owner_key_hash,
            identity.nullifierKeyCommitment,
            hash_point(&identity.discoveryKey),
            hash_point(&identity.encryptionKey),
        )
            .abi_encode_params(),
    );
    let expected = (
        keccak256(ROTATION_TYPE),
        ROTATED_ACCOUNT,
        sequence_number,
        identity_hash,
        NEXT_KEY_DIGEST,
    )
        .abi_encode_params();

    ensure!(
        rotation_message(ROTATED_ACCOUNT, sequence_number, &identity, NEXT_KEY_DIGEST) == expected
    );
    Ok(())
}

#[test]
fn rotation_message_binds_each_field() -> Result<()> {
    let identity = external_identity()?;
    let message = rotation_message(ROTATED_ACCOUNT, U256::ONE, &identity, NEXT_KEY_DIGEST);
    let mut cases = vec![
        (
            "account",
            Address::repeat_byte(0x11),
            U256::ONE,
            identity.clone(),
            NEXT_KEY_DIGEST,
        ),
        (
            "sequence number",
            ROTATED_ACCOUNT,
            U256::from(2),
            identity.clone(),
            NEXT_KEY_DIGEST,
        ),
        (
            "next key digest",
            ROTATED_ACCOUNT,
            U256::ONE,
            identity.clone(),
            !NEXT_KEY_DIGEST,
        ),
    ];
    for (name, changed) in changed_identities(&identity) {
        cases.push((name, ROTATED_ACCOUNT, U256::ONE, changed, NEXT_KEY_DIGEST));
    }
    for (name, account, sequence_number, identity, next_key_digest) in cases {
        ensure!(
            rotation_message(account, sequence_number, &identity, next_key_digest) != message,
            "{name}: the message does not change"
        );
    }
    Ok(())
}

#[test]
fn sign_rotation_gives_a_low_s_signature_of_the_owner_key_over_the_message() -> Result<()> {
    let key = signing_key(1)?;
    let identity = external_identity()?;
    // The deterministic nonces give a high `s` for some of the messages.
    for sequence_number in (1..=8).map(U256::from) {
        let signature = sign_rotation(
            &key,
            ROTATED_ACCOUNT,
            sequence_number,
            &identity,
            NEXT_KEY_DIGEST,
        )?;
        let parsed = Signature::from_slice(&signature).context("parse the signature")?;
        ensure!(
            parsed.normalize_s() == parsed,
            "{sequence_number}: the s is high"
        );
        let message =
            rotation_message(ROTATED_ACCOUNT, sequence_number, &identity, NEXT_KEY_DIGEST);
        key.verifying_key()
            .verify(&message, &parsed)
            .with_context(|| format!("{sequence_number}: verify over the message"))?;
        verify_rotation(
            ROTATED_ACCOUNT,
            sequence_number,
            &identity,
            NEXT_KEY_DIGEST,
            &signature,
        )?;
    }
    Ok(())
}

#[test]
fn sign_rotation_rejects_a_key_that_is_not_the_owner_key() -> Result<()> {
    let result = sign_rotation(
        &signing_key(2)?,
        ROTATED_ACCOUNT,
        U256::ONE,
        &external_identity()?,
        NEXT_KEY_DIGEST,
    );
    ensure!(matches!(result, Err(Error::NotTheOwnerKey)), "{result:?}");
    Ok(())
}

#[test]
fn verify_rotation_rejects_each_field_changed_after_the_signature() -> Result<()> {
    let identity = external_identity()?;
    let signature = sign_rotation(
        &signing_key(1)?,
        ROTATED_ACCOUNT,
        U256::ONE,
        &identity,
        NEXT_KEY_DIGEST,
    )?;
    let mut owner_changed = identity.clone();
    owner_changed.ownerKey = public_key(signing_key(2)?.verifying_key());
    let mut nullifier_changed = identity.clone();
    nullifier_changed.nullifierKeyCommitment = !nullifier_changed.nullifierKeyCommitment;
    let mut discovery_changed = identity.clone();
    discovery_changed.discoveryKey.y = FIELD_MODULUS - GRUMPKIN_GENERATOR_Y;
    let mut encryption_changed = identity.clone();
    encryption_changed.encryptionKey.y = GRUMPKIN_GENERATOR_Y;
    let cases = [
        (
            "account",
            Address::repeat_byte(0x11),
            U256::ONE,
            identity.clone(),
            NEXT_KEY_DIGEST,
        ),
        (
            "sequence number",
            ROTATED_ACCOUNT,
            U256::from(2),
            identity.clone(),
            NEXT_KEY_DIGEST,
        ),
        (
            "next key digest",
            ROTATED_ACCOUNT,
            U256::ONE,
            identity.clone(),
            !NEXT_KEY_DIGEST,
        ),
        (
            "owner key",
            ROTATED_ACCOUNT,
            U256::ONE,
            owner_changed,
            NEXT_KEY_DIGEST,
        ),
        (
            "nullifier key commitment",
            ROTATED_ACCOUNT,
            U256::ONE,
            nullifier_changed,
            NEXT_KEY_DIGEST,
        ),
        (
            "discovery key",
            ROTATED_ACCOUNT,
            U256::ONE,
            discovery_changed,
            NEXT_KEY_DIGEST,
        ),
        (
            "encryption key",
            ROTATED_ACCOUNT,
            U256::ONE,
            encryption_changed,
            NEXT_KEY_DIGEST,
        ),
    ];
    for (name, account, sequence_number, identity, next_key_digest) in cases {
        let result = verify_rotation(
            account,
            sequence_number,
            &identity,
            next_key_digest,
            &signature,
        );
        ensure!(
            matches!(result, Err(Error::InvalidRotationSignature)),
            "{name}: {result:?}"
        );
    }
    Ok(())
}

#[test]
fn verify_rotation_rejects_a_signature_that_the_account_rejects() -> Result<()> {
    let identity = external_identity()?;
    let signature = sign_rotation(
        &signing_key(1)?,
        ROTATED_ACCOUNT,
        U256::ONE,
        &identity,
        NEXT_KEY_DIGEST,
    )?;
    let low_s = U256::from_be_slice(&signature[32..]);
    let high_s = [
        &signature[..32],
        &(P256_ORDER - low_s).to_be_bytes::<32>()[..],
    ]
    .concat();
    let appended = [&signature[..], &[0]].concat();
    let by_another_key = sign(
        &signing_key(2)?,
        &rotation_message(ROTATED_ACCOUNT, U256::ONE, &identity, NEXT_KEY_DIGEST),
    )?;
    let cases: [(&str, &[u8]); 5] = [
        ("high s", &high_s),
        ("appended byte", &appended),
        ("empty", &[]),
        ("zero", &[0; 64]),
        ("another key", &by_another_key),
    ];
    for (name, signature) in cases {
        let result = verify_rotation(
            ROTATED_ACCOUNT,
            U256::ONE,
            &identity,
            NEXT_KEY_DIGEST,
            signature,
        );
        ensure!(
            matches!(result, Err(Error::InvalidRotationSignature)),
            "{name}: {result:?}"
        );
    }
    Ok(())
}

#[test]
fn verify_rotation_rejects_an_owner_key_off_the_curve() -> Result<()> {
    let mut identity = external_identity()?;
    let signature = sign_rotation(
        &signing_key(1)?,
        ROTATED_ACCOUNT,
        U256::ONE,
        &identity,
        NEXT_KEY_DIGEST,
    )?;
    identity.ownerKey.y = !identity.ownerKey.y;
    let result = verify_rotation(
        ROTATED_ACCOUNT,
        U256::ONE,
        &identity,
        NEXT_KEY_DIGEST,
        &signature,
    );
    ensure!(matches!(result, Err(Error::InvalidPublicKey)), "{result:?}");
    Ok(())
}

#[test]
fn sign_hash_signs_the_32_bytes_of_the_hash() -> Result<()> {
    let key = signing_key(1)?;
    let hash = keccak256("user operation");
    let signature = sign_hash(&key, hash)?;
    let parsed = Signature::from_slice(&signature).context("parse the signature")?;
    key.verifying_key()
        .verify(hash.as_slice(), &parsed)
        .context("verify over the hash")?;
    Ok(())
}

#[test]
fn verify_hash_accepts_a_signature_of_sign_hash() -> Result<()> {
    let key = signing_key(1)?;
    let hash = keccak256("announcement");
    let signature = sign_hash(&key, hash)?;
    verify_hash(&public_key(key.verifying_key()), hash, &signature)?;
    Ok(())
}

#[test]
fn verify_hash_rejects_a_signature_that_the_account_rejects() -> Result<()> {
    let key = signing_key(1)?;
    let owner_key = public_key(key.verifying_key());
    let hash = keccak256("announcement");
    let signature = sign_hash(&key, hash)?;
    verify_hash(&owner_key, hash, &signature).context("the unchanged signature")?;
    let low_s = U256::from_be_slice(&signature[32..]);
    let high_s = [
        &signature[..32],
        &(P256_ORDER - low_s).to_be_bytes::<32>()[..],
    ]
    .concat();
    let appended = [&signature[..], &[0]].concat();
    let by_another_key = sign_hash(&signing_key(2)?, hash)?;
    let over_another_hash = sign_hash(&key, keccak256("another announcement"))?;
    let cases: [(&str, &[u8]); 6] = [
        ("high s", &high_s),
        ("appended byte", &appended),
        ("empty", &[]),
        ("zero", &[0; 64]),
        ("another key", &by_another_key),
        ("another hash", &over_another_hash),
    ];
    for (name, signature) in cases {
        let result = verify_hash(&owner_key, hash, signature);
        ensure!(
            matches!(result, Err(Error::InvalidSignature)),
            "{name}: {result:?}"
        );
    }
    Ok(())
}

#[test]
fn each_signature_returns_the_error_of_the_signer() -> Result<()> {
    let signer = FailingSigner(*signing_key(1)?.verifying_key());
    let results = [
        ("sign", sign(&signer, b"message")),
        ("sign_hash", sign_hash(&signer, B256::ZERO)),
        (
            "sign_rotation",
            sign_rotation(
                &signer,
                ROTATED_ACCOUNT,
                U256::ONE,
                &external_identity()?,
                NEXT_KEY_DIGEST,
            ),
        ),
    ];
    for (name, result) in results {
        ensure!(
            matches!(result, Err(Error::Signature(_))),
            "{name}: {result:?}"
        );
    }
    Ok(())
}

/// The P-256 key of a secret scalar.
fn signing_key(scalar: u64) -> Result<SigningKey> {
    SigningKey::from_slice(&U256::from(scalar).to_be_bytes::<32>())
        .with_context(|| format!("derive the key of the scalar {scalar}"))
}

/// The external identity of the forge tests: the key of the secret scalar 1, the Grumpkin generator as the discovery
/// key and its negation as the encryption key.
fn external_identity() -> Result<ExternalIdentity> {
    Ok(ExternalIdentity {
        ownerKey: public_key(signing_key(1)?.verifying_key()),
        nullifierKeyCommitment: NULLIFIER_KEY_COMMITMENT,
        discoveryKey: GrumpkinPoint {
            x: U256::ONE,
            y: GRUMPKIN_GENERATOR_Y,
        },
        encryptionKey: GrumpkinPoint {
            x: U256::ONE,
            y: FIELD_MODULUS - GRUMPKIN_GENERATOR_Y,
        },
    })
}

/// A change of one field of an external identity.
type Change = fn(&mut ExternalIdentity);

/// The external identity with each of its seven fields changed alone.
fn changed_identities(identity: &ExternalIdentity) -> Vec<(&'static str, ExternalIdentity)> {
    let changes: [(&str, Change); 7] = [
        ("owner key x", |identity| {
            identity.ownerKey.x = !identity.ownerKey.x
        }),
        ("owner key y", |identity| {
            identity.ownerKey.y = !identity.ownerKey.y
        }),
        ("nullifier key commitment", |identity| {
            identity.nullifierKeyCommitment = !identity.nullifierKeyCommitment;
        }),
        ("discovery key x", |identity| {
            identity.discoveryKey.x = U256::from(2)
        }),
        ("discovery key y", |identity| {
            identity.discoveryKey.y = U256::from(3)
        }),
        ("encryption key x", |identity| {
            identity.encryptionKey.x = U256::from(4)
        }),
        ("encryption key y", |identity| {
            identity.encryptionKey.y = U256::from(5)
        }),
    ];
    changes
        .into_iter()
        .map(|(name, change)| {
            let mut changed = identity.clone();
            change(&mut changed);
            (name, changed)
        })
        .collect()
}

//! The identity types: the checks of an external identity, the redacted secrets, the identifier string and the signed
//! key event (data-model.md; contracts/formats.md).

use alloy::primitives::{Bytes, U256, address, b256};
use anoma_arm::field::to_bytes;
use anoma_bindings::deployments::HomeDeployment;
use anoma_bindings::generated::p256_account::IP256Account as account;
use anoma_wallet::Error;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::{
    ExternalIdentity, ExternalIdentityError, Identifier, IdentifierString, IdentifierStringError,
    InceptionError, KeyEvent, SignedKeyEvent, SignedKeyEventError,
};
use ark_ff::{BigInteger, PrimeField};

/// The factory and the implementation of `forge test`, as in the tests of `anoma-account`.
const HOME: HomeDeployment = HomeDeployment {
    chain_id: 31_337,
    factory: address!("0x5615dEB798BB3E4dFa0139dFa1b3D433Cc23b72f"),
    implementation: address!("0x104fBc016F4bb334D775a19E8A6510109AC63E00"),
};

fn phrase() -> RecoveryPhrase {
    let words = [["abandon"; 23].as_slice(), &["art"]].concat().join(" ");
    words
        .parse()
        .expect("the phrase of the BIP-39 test vectors is valid")
}

/// The inception of identity `identity` of the phrase, with the digest of the owner key of key event 1.
fn inception(identity: u32) -> anyhow::Result<KeyEvent> {
    let phrase = phrase();
    let next_key = phrase.internal_identity(identity, 1)?;
    Ok(KeyEvent::new(
        0,
        &phrase.internal_identity(identity, 0)?.external_identity(),
        anoma_account::key_digest(next_key.owner_signing_key().verifying_key()),
    ))
}

/// The modulus of the BN254 scalar field, in which each coordinate of a Grumpkin point is.
fn modulus() -> U256 {
    U256::from_be_slice(&anoma_arm::Fr::MODULUS.to_bytes_be())
}

type Change = fn(&mut account::ExternalIdentity);

#[test]
fn from_contract_gives_the_external_identity_that_to_contract_wrote() -> anyhow::Result<()> {
    let identity = phrase().internal_identity(0, 0)?.external_identity();
    assert_eq!(
        ExternalIdentity::from_contract(&identity.to_contract())?,
        identity
    );
    Ok(())
}

#[test]
fn from_contract_fails_each_check_of_the_external_identity_alone() -> anyhow::Result<()> {
    let valid = phrase()
        .internal_identity(0, 0)?
        .external_identity()
        .to_contract();
    let cases: [(&str, Change, ExternalIdentityError); 8] = [
        (
            "an owner key off the curve",
            |identity| identity.ownerKey.x.0[31] ^= 1,
            ExternalIdentityError::OwnerKey,
        ),
        (
            "the owner key (0, 0), as the identity has no coordinates",
            |identity| {
                identity.ownerKey = account::PublicKey::default();
            },
            ExternalIdentityError::OwnerKey,
        ),
        (
            "a nullifier key commitment of the modulus",
            |identity| identity.nullifierKeyCommitment = modulus().into(),
            ExternalIdentityError::NullifierKeyCommitment,
        ),
        (
            "a discovery key off the curve",
            |identity| identity.discoveryKey.y += U256::from(1),
            ExternalIdentityError::DiscoveryKey,
        ),
        (
            "a discovery key at infinity",
            |identity| identity.discoveryKey = account::GrumpkinPoint::default(),
            ExternalIdentityError::DiscoveryKey,
        ),
        (
            "a discovery key with x plus the modulus, which is on the curve modulo the modulus",
            |identity| identity.discoveryKey.x += modulus(),
            ExternalIdentityError::DiscoveryKey,
        ),
        (
            "an encryption key off the curve",
            |identity| identity.encryptionKey.x += U256::from(1),
            ExternalIdentityError::EncryptionKey,
        ),
        (
            "an encryption key with y plus the modulus",
            |identity| identity.encryptionKey.y += modulus(),
            ExternalIdentityError::EncryptionKey,
        ),
    ];
    for (name, change, expected) in cases {
        let mut identity = valid.clone();
        change(&mut identity);
        assert_eq!(
            ExternalIdentity::from_contract(&identity).err(),
            Some(expected),
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn debug_of_each_secret_type_shows_no_secret() -> anyhow::Result<()> {
    let phrase = phrase();
    let identity = phrase.internal_identity(0, 0)?;
    let secret = phrase.derivation_secret(0, 0)?;
    let (secret_key, chain_code) = secret.to_bytes();
    let secrets = [
        hex::encode(identity.owner_signing_key().to_bytes()),
        hex::encode(to_bytes(identity.nullifier_key().0)),
        hex::encode(to_bytes(identity.discovery_secret_key().scalar())),
        hex::encode(to_bytes(identity.decryption_key().scalar())),
        hex::encode(*secret_key),
        hex::encode(*chain_code),
    ];
    for debug in [
        format!("{identity:?}"),
        format!("{secret:?}"),
        format!("{phrase:?}"),
    ] {
        for secret in &secrets {
            assert!(!debug.to_lowercase().contains(&secret[..16]), "{debug}");
        }
        assert!(!debug.contains("abandon"), "{debug}");
    }
    Ok(())
}

#[test]
fn identifier_string_round_trips_with_and_without_the_inception() -> anyhow::Result<()> {
    let inception = inception(0)?;
    let identifier = inception.identifier(&HOME);
    for with_inception in [Some(inception), None] {
        let string = IdentifierString {
            home_chain_id: HOME.chain_id,
            identifier,
            inception: with_inception,
        };
        let text = string.to_string();
        assert!(
            text.starts_with(&format!("anoma:1:eip155:31337:{identifier}")),
            "{text}"
        );
        assert_eq!(
            text.split(':').count(),
            5 + usize::from(string.inception.is_some())
        );
        let parsed: IdentifierString = text.parse()?;
        assert_eq!(parsed, string);
        parsed.check(&HOME)?;
    }
    Ok(())
}

#[test]
fn identifier_string_errors_name_what_is_wrong() -> anyhow::Result<()> {
    let inception = inception(0)?;
    let identifier = inception.identifier(&HOME);
    let valid = IdentifierString {
        home_chain_id: HOME.chain_id,
        identifier,
        inception: Some(inception.clone()),
    }
    .to_string();
    let parts: Vec<String> = valid.split(':').map(str::to_string).collect();
    let with = |index: usize, value: &str| {
        let mut parts = parts.clone();
        parts[index] = value.to_string();
        parts.join(":")
    };
    let mut invalid_owner_key = inception.clone();
    invalid_owner_key.external_identity.ownerKey = account::PublicKey::default();
    let invalid_owner_key = base64_url(&invalid_owner_key.inception_bytes());
    let cases = [
        (
            "another version",
            with(1, "2"),
            IdentifierStringError::UnsupportedVersion("2".into()),
        ),
        (
            "another version with fewer parts",
            "anoma:2:x".into(),
            IdentifierStringError::UnsupportedVersion("2".into()),
        ),
        (
            "another prefix",
            with(0, "anomo"),
            IdentifierStringError::Malformed,
        ),
        (
            "no identifier",
            parts[..4].join(":"),
            IdentifierStringError::Malformed,
        ),
        (
            "another namespace",
            with(2, "cosmos"),
            IdentifierStringError::InvalidHomeChain("cosmos:31337".into()),
        ),
        (
            "a leading zero",
            with(3, "031337"),
            IdentifierStringError::InvalidHomeChain("eip155:031337".into()),
        ),
        (
            "a lowercase identifier",
            with(4, &parts[4].to_lowercase()),
            IdentifierStringError::InvalidChecksum(parts[4].to_lowercase()),
        ),
        (
            "a short identifier",
            with(4, &parts[4][..41]),
            IdentifierStringError::InvalidChecksum(parts[4][..41].into()),
        ),
        (
            "an inception that is not base64url",
            with(5, "a+b"),
            IdentifierStringError::InvalidInception(InceptionError::NotBase64),
        ),
        (
            "an inception of another length",
            with(5, &parts[5][..340]),
            IdentifierStringError::InvalidInception(InceptionError::Length(255)),
        ),
        (
            "an inception with an invalid external identity",
            with(5, &invalid_owner_key),
            IdentifierStringError::InvalidInception(InceptionError::ExternalIdentity(
                ExternalIdentityError::OwnerKey,
            )),
        ),
    ];
    for (name, text, expected) in cases {
        let error = text.parse::<IdentifierString>().expect_err(name);
        assert_eq!(error, expected, "{name}");
    }

    let other_home = HomeDeployment {
        chain_id: 1,
        ..HOME
    };
    let parsed: IdentifierString = valid.parse()?;
    assert!(
        matches!(
            parsed.check(&other_home),
            Err(Error::WrongHomeChain {
                expected: 1,
                found: 31_337
            })
        ),
        "another home chain"
    );
    let mismatch = IdentifierString {
        inception: Some(self::inception(1)?),
        ..parsed
    };
    assert!(
        matches!(mismatch.check(&HOME), Err(Error::InceptionMismatch { identifier: found }) if found == identifier),
        "the inception of another identity"
    );
    Ok(())
}

fn base64_url(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

#[test]
fn identifier_from_str_needs_the_checksum() -> anyhow::Result<()> {
    let identifier = Identifier(HOME.factory);
    assert_eq!(identifier.to_string().parse::<Identifier>()?, identifier);
    assert!(
        "0x5615deb798bb3e4dfa0139dfa1b3d433cc23b72f"
            .parse::<Identifier>()
            .is_err()
    );
    Ok(())
}

/// A signed rotation to key event 1 of identity 0, with its inception.
fn signed_key_event() -> anyhow::Result<SignedKeyEvent> {
    let phrase = phrase();
    let inception = inception(0)?;
    let identifier = inception.identifier(&HOME);
    let next_key = phrase.internal_identity(0, 2)?;
    let key_event = KeyEvent::new(
        1,
        &phrase.internal_identity(0, 1)?.external_identity(),
        anoma_account::key_digest(next_key.owner_signing_key().verifying_key()),
    );
    let signature = anoma_account::sign_rotation(
        phrase.internal_identity(0, 1)?.owner_signing_key(),
        identifier.0,
        U256::from(key_event.sequence_number),
        &key_event.external_identity,
        key_event.next_key_digest,
    )?;
    Ok(SignedKeyEvent {
        home_chain_id: HOME.chain_id,
        identifier,
        inception: Some(inception),
        key_event,
        signature,
    })
}

#[test]
fn signed_key_event_round_trips_as_json_of_version_1() -> anyhow::Result<()> {
    let signed = signed_key_event()?;
    let json = signed.to_json();
    let value: serde_json::Value = serde_json::from_str(&json)?;
    assert_eq!(value["version"], 1);
    assert_eq!(value["homeChain"], "eip155:31337");
    assert_eq!(value["identifier"], signed.identifier.to_string());
    let x = value["rotation"]["externalIdentity"]["discoveryKey"]["x"]
        .as_str()
        .unwrap_or_default();
    assert_eq!(
        x.len(),
        66,
        "each 32-byte value is 64 hexadecimal digits after 0x: {x}"
    );
    assert_eq!(SignedKeyEvent::from_json(&json)?, signed);

    let without_inception = SignedKeyEvent {
        inception: None,
        ..signed
    };
    assert_eq!(
        SignedKeyEvent::from_json(&without_inception.to_json())?,
        without_inception
    );
    Ok(())
}

#[test]
fn signed_key_event_from_json_rejects_another_version_and_names_a_wrong_field() -> anyhow::Result<()>
{
    let json: serde_json::Value = serde_json::from_str(&signed_key_event()?.to_json())?;
    let with = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut json = json.clone();
        change(&mut json);
        json.to_string()
    };
    let error = SignedKeyEvent::from_json(&with(&|json| json["version"] = 2.into()))
        .expect_err("version 2");
    assert!(
        matches!(&error, SignedKeyEventError::UnsupportedVersion(version) if version == "2"),
        "{error}"
    );
    assert!(error.to_string().contains("version 2"), "{error}");

    let error = SignedKeyEvent::from_json(&with(&|json| json["rotation"]["extra"] = 1.into()))
        .expect_err("extra");
    assert!(
        error.to_string().contains("extra"),
        "an unknown field: {error}"
    );

    let error = SignedKeyEvent::from_json(&with(&|json| {
        json["rotation"]
            .as_object_mut()
            .map(|rotation| rotation.remove("signature"));
    }))
    .expect_err("no signature");
    assert!(
        error.to_string().contains("signature"),
        "a missing field: {error}"
    );

    let error = SignedKeyEvent::from_json(&with(&|json| json["homeChain"] = "eip155:".into()))
        .expect_err("chain");
    assert!(
        matches!(error, SignedKeyEventError::InvalidHomeChain(_)),
        "{error}"
    );

    let lowercase = json["identifier"]
        .as_str()
        .unwrap_or_default()
        .to_lowercase();
    let error =
        SignedKeyEvent::from_json(&with(&|json| json["identifier"] = lowercase.clone().into()))
            .expect_err("checksum");
    assert!(
        matches!(error, SignedKeyEventError::InvalidChecksum(_)),
        "{error}"
    );

    assert!(matches!(
        SignedKeyEvent::from_json("{}"),
        Err(SignedKeyEventError::NoVersion)
    ));
    Ok(())
}

#[test]
fn signed_key_event_signature_verifies_with_the_rotation_message() -> anyhow::Result<()> {
    let signed = signed_key_event()?;
    anoma_account::verify_rotation(
        signed.identifier.0,
        U256::from(signed.key_event.sequence_number),
        &signed.key_event.external_identity,
        signed.key_event.next_key_digest,
        &signed.signature,
    )?;
    let mut forged = signed.key_event.clone();
    forged.next_key_digest =
        b256!("0x0000000000000000000000000000000000000000000000000000000000000001");
    assert!(
        anoma_account::verify_rotation(
            signed.identifier.0,
            U256::from(forged.sequence_number),
            &forged.external_identity,
            forged.next_key_digest,
            &signed.signature,
        )
        .is_err()
    );
    assert_ne!(signed.signature, Bytes::new());
    Ok(())
}

//! The key of the gas address, read from a private-key file and from an encrypted keystore.

use alloy::signers::local::PrivateKeySigner;
use anoma_solver_service::submitter::{GasKeyError, read_keystore, read_private_key_file};
use rand_core::OsRng;
use tempfile::TempDir;

#[test]
fn read_private_key_file_reads_the_key_with_and_without_the_hex_prefix() -> anyhow::Result<()> {
    let work = TempDir::new()?;
    let signer = PrivateKeySigner::random();
    let digits = alloy::hex::encode(signer.to_bytes());
    for (name, text) in [
        ("prefixed.key", format!("0x{digits}\n")),
        ("bare.key", format!("{digits}\n")),
    ] {
        let path = work.path().join(name);
        std::fs::write(&path, text)?;
        assert_eq!(
            read_private_key_file(&path)?.address(),
            signer.address(),
            "the key of {name}"
        );
    }
    Ok(())
}

#[test]
fn read_private_key_file_errors_on_a_short_key_and_does_not_show_it() -> anyhow::Result<()> {
    let work = TempDir::new()?;
    let digits = alloy::hex::encode(PrivateKeySigner::random().to_bytes());
    let short = &digits[..digits.len() - 1];
    let path = work.path().join("gas.key");
    std::fs::write(&path, short)?;

    let error = read_private_key_file(&path).expect_err("63 hex digits are not a private key");
    assert!(matches!(error, GasKeyError::PrivateKey { .. }), "{error}");
    assert!(
        !error.to_string().contains(short) && !format!("{error:?}").contains(short),
        "the error does not show the content of the file: {error}"
    );
    Ok(())
}

#[test]
fn read_keystore_decrypts_the_key_only_with_its_password() -> anyhow::Result<()> {
    let work = TempDir::new()?;
    let signer = PrivateKeySigner::random();
    let password = b"the password of the keystore";
    PrivateKeySigner::encrypt_keystore(
        work.path(),
        &mut OsRng,
        signer.to_bytes(),
        password,
        Some("gas.json"),
    )?;
    let path = work.path().join("gas.json");

    assert_eq!(read_keystore(&path, password)?.address(), signer.address());
    let error = read_keystore(&path, b"another password")
        .expect_err("another password does not decrypt the keystore");
    assert!(matches!(error, GasKeyError::Keystore { .. }), "{error}");
    Ok(())
}

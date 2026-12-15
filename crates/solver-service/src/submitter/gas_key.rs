//! The key of the gas address, from a private-key file or from an encrypted JSON keystore (Web3 Secret Storage).

use std::path::{Path, PathBuf};

use alloy::signers::local::{LocalSignerError, PrivateKeySigner};
use zeroize::Zeroizing;

/// Why the key of the gas address does not load. No variant holds the key, the content of the file or the password.
#[derive(Debug, thiserror::Error)]
pub enum GasKeyError {
    #[error("cannot read the key file {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("the private-key file {path} does not hold one secp256k1 private key as 64 hex digits")]
    PrivateKey { path: PathBuf },
    #[error("cannot decrypt the keystore {path}: {source}")]
    Keystore {
        path: PathBuf,
        source: LocalSignerError,
    },
}

/// The key in a file of 64 hex digits, with or without `0x`, and with white space around it.
pub fn read_private_key_file(path: &Path) -> Result<PrivateKeySigner, GasKeyError> {
    let text = std::fs::read_to_string(path).map_err(|source| GasKeyError::Read {
        path: path.to_owned(),
        source,
    })?;
    let text = Zeroizing::new(text);
    let digits = text.trim();
    let digits = digits.strip_prefix("0x").unwrap_or(digits);
    let mut key = Zeroizing::new([0u8; 32]);
    alloy::hex::decode_to_slice(digits, key.as_mut_slice())
        .ok()
        .and_then(|()| PrivateKeySigner::from_slice(key.as_slice()).ok())
        .ok_or_else(|| GasKeyError::PrivateKey {
            path: path.to_owned(),
        })
}

/// The key in an encrypted JSON keystore, decrypted with `password`.
pub fn read_keystore(path: &Path, password: &[u8]) -> Result<PrivateKeySigner, GasKeyError> {
    PrivateKeySigner::decrypt_keystore(path, password).map_err(|source| GasKeyError::Keystore {
        path: path.to_owned(),
        source,
    })
}

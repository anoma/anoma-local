//! A submission and its blob of version 1 (contracts/formats.md, Submission blob): the version byte, then the encoding
//! of the proved actions.

use anoma_prover::action::ProvedAction;
use sha2::{Digest, Sha256};

use crate::encoding;

/// The version of the submission blob that this crate writes and reads.
pub const SUBMISSION_VERSION: u8 = 1;

/// The proved actions of one intent or of one partial transaction that leaves a fee. The payloads for the solvers are in
/// the app data of the created resources, so the proofs bind them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Submission {
    pub version: u8,
    pub actions: Vec<ProvedAction>,
}

impl Submission {
    /// A submission of the version that this crate writes.
    pub fn new(actions: Vec<ProvedAction>) -> Self {
        Self {
            version: SUBMISSION_VERSION,
            actions,
        }
    }

    /// The version byte, then the encoding of the actions.
    pub fn to_blob(&self) -> Vec<u8> {
        let mut blob = vec![self.version];
        blob.extend(encoding::to_bytes(&self.actions));
        blob
    }

    /// The submission of a blob, if the blob has the version that this crate reads, then exactly the encoding of at least
    /// one action.
    pub fn from_blob(blob: &[u8]) -> Option<Self> {
        let (&version, actions) = blob.split_first()?;
        if version != SUBMISSION_VERSION {
            return None;
        }
        let actions = encoding::from_bytes(actions)?;
        (!actions.is_empty()).then(|| Self::new(actions))
    }

    /// The SHA-256 hash of the blob, which identifies the submission across pools.
    pub fn blob_hash(&self) -> [u8; 32] {
        Sha256::digest(self.to_blob()).into()
    }
}

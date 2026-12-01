//! The submission of a signed key event to the home chain (contracts/interfaces.md, KeyEventSubmitter).

use std::future::Future;

use alloy::primitives::{B256, Bytes, U256};
use anoma_bindings::deployments::HomeDeployment;
use sha2::{Digest, Sha256};

use crate::identity::{KeyEvent, SignedKeyEvent};
use crate::resolver::MemoryKeyStateReader;

/// Puts a signed key event on chain, and pays its gas. It sends the key event as it is: it cannot change it, because
/// the owner key of the key event signed it.
pub trait KeyEventSubmitter {
    type Error: std::error::Error + Send + Sync + 'static;

    /// Creates the account with the inception if it has no code, then makes the rotation.
    fn submit(
        &self,
        key_event: &SignedKeyEvent,
    ) -> impl Future<Output = Result<KeyEventSubmission, Self::Error>> + Send;
}

/// What a submission did on the home chain.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyEventSubmission {
    /// Whether the submission created the account with the inception.
    pub account_created: bool,
    /// The hashes of the transactions that the submitter sent, in order.
    pub transactions: Vec<B256>,
}

/// Why a submitter does not put a key event on chain. The first errors are the reverts of the account.
#[derive(Debug, thiserror::Error)]
pub enum SubmitError {
    #[error(
        "the owner key of key event {sequence_number} is not the next key to which the account committed, or the \
         account has another sequence number"
    )]
    NextKeyMismatch { sequence_number: u64 },
    #[error(
        "the signature of key event {sequence_number} is not one of its owner key over its rotation message"
    )]
    InvalidRotationSignature { sequence_number: u64 },
    #[error("the owner key of key event {sequence_number} is not a point of P-256")]
    InvalidPublicKey { sequence_number: u64 },
    #[error("the key state of the account already has key event {sequence_number}")]
    AlreadyApplied { sequence_number: u64 },
    #[error(
        "the submitter is on the chain eip155:{found}, and the key event is for the home chain eip155:{expected}"
    )]
    WrongChain { expected: u64, found: u64 },
    #[error("the CREATE2 address of the inception is not the identifier of the key event")]
    InceptionMismatch,
    #[error("the account has no code, and the signed key event has no inception to create it")]
    NoAccount,
    #[error("the home chain fails: {0}")]
    Transport(Box<dyn std::error::Error + Send + Sync>),
}

/// A submitter to a home chain in memory, with the checks of the factory and of `rotate` of the account.
#[derive(Clone, Debug)]
pub struct MemoryKeyEventSubmitter {
    home: HomeDeployment,
    chain: MemoryKeyStateReader,
}

impl MemoryKeyEventSubmitter {
    /// A submitter to the home chain of `chain`, whose factory and implementation `home` names.
    pub fn new(home: HomeDeployment, chain: &MemoryKeyStateReader) -> Self {
        Self {
            home,
            chain: chain.clone(),
        }
    }
}

impl KeyEventSubmitter for MemoryKeyEventSubmitter {
    type Error = SubmitError;

    async fn submit(&self, signed: &SignedKeyEvent) -> Result<KeyEventSubmission, SubmitError> {
        let mut chain = self.chain.lock();
        if signed.home_chain_id != chain.chain_id {
            return Err(SubmitError::WrongChain {
                expected: signed.home_chain_id,
                found: chain.chain_id,
            });
        }
        let events = chain.accounts.entry(signed.identifier).or_default();
        let mut submission = KeyEventSubmission::default();
        if events.is_empty() {
            let inception = signed.inception.as_ref().ok_or(SubmitError::NoAccount)?;
            if inception.identifier(&self.home) != signed.identifier {
                return Err(SubmitError::InceptionMismatch);
            }
            anoma_account::verifying_key(&inception.external_identity.ownerKey)
                .map_err(|_| SubmitError::InvalidPublicKey { sequence_number: 0 })?;
            events.push(SignedKeyEvent {
                inception: None,
                key_event: inception.clone(),
                signature: Bytes::new(),
                ..signed.clone()
            });
            submission.account_created = true;
        }

        let current = events.last().expect("an account has its inception");
        let key_event = &signed.key_event;
        let sequence_number = key_event.sequence_number;
        if sequence_number <= current.key_event.sequence_number {
            return Err(SubmitError::AlreadyApplied { sequence_number });
        }
        let owner_key = &key_event.external_identity.ownerKey;
        let digest: [u8; 32] = Sha256::new()
            .chain_update(owner_key.x)
            .chain_update(owner_key.y)
            .finalize()
            .into();
        if B256::from(digest) != current.key_event.next_key_digest {
            return Err(SubmitError::NextKeyMismatch { sequence_number });
        }
        anoma_account::verifying_key(owner_key)
            .map_err(|_| SubmitError::InvalidPublicKey { sequence_number })?;
        // The account signs the next sequence number, whatever the key event says.
        let next = current.key_event.sequence_number + 1;
        anoma_account::verify_rotation(
            signed.identifier.0,
            U256::from(next),
            &key_event.external_identity,
            key_event.next_key_digest,
            &signed.signature,
        )
        .map_err(|_| SubmitError::InvalidRotationSignature { sequence_number })?;
        events.push(SignedKeyEvent {
            inception: None,
            key_event: KeyEvent {
                sequence_number: next,
                ..key_event.clone()
            },
            ..signed.clone()
        });
        Ok(submission)
    }
}

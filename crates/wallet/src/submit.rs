//! The submission of a signed key event to the home chain (contracts/interfaces.md, KeyEventSubmitter).

use std::future::Future;

use alloy::contract::SolCallBuilder;
use alloy::primitives::{B256, Bytes, U256};
use alloy::providers::{DynProvider, Provider};
use alloy::rpc::types::TransactionReceipt;
use alloy::sol_types::SolCall;
use anoma_bindings::deployments::HomeDeployment;
use anoma_bindings::generated::p256_account::P256Account::{self, P256AccountErrors};
use anoma_bindings::generated::p256_account_factory::P256AccountFactory;
use anoma_intent_pool::IntentPool;
use sha2::{Digest, Sha256};

use crate::chain::ChainReader;
use crate::identity::{KeyEvent, SignedKeyEvent};
use crate::resolver::{KeyStateReader, MemoryKeyStateReader};
use crate::store::{IdentityRecord, KeyEventRecord, KeyEventState, StoreTx, WalletStore};
use crate::{Error, Wallet, transact};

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

impl<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> Wallet<S, K, C, P> {
    /// Sends the signed key event through the submitter (FR-026, FR-027). If the key event is one of the wallet, the
    /// wallet keeps it as submitted, and its account as one with code.
    pub async fn submit_key_event<T: KeyEventSubmitter>(
        &mut self,
        signed: &SignedKeyEvent,
        submitter: &T,
    ) -> Result<KeyEventSubmission, Error> {
        let submission = submitter
            .submit(signed)
            .await
            .map_err(|error| Error::Submitter(Box::new(error)))?;
        transact(&mut self.store, |tx| {
            let Some(identity) = tx
                .identities()?
                .into_iter()
                .find(|identity| identity.identifier == signed.identifier)
            else {
                return Ok(());
            };
            for record in tx.key_events(identity.index)? {
                if record.key_event == signed.key_event && record.state == KeyEventState::Signed {
                    tx.put_key_event(&KeyEventRecord {
                        state: KeyEventState::Submitted,
                        ..record
                    })?;
                }
            }
            Ok(tx.put_identity(&IdentityRecord {
                has_code: true,
                ..identity
            })?)
        })?;
        Ok(submission)
    }
}

/// A submitter to the home chain on an Ethereum RPC. Its provider signs with any funded account, which pays the gas
/// (FR-027). It checks the key state of the account first, and decodes each revert of the account with the bindings.
#[derive(Clone, Debug)]
pub struct EthereumKeyEventSubmitter {
    provider: DynProvider,
    home: HomeDeployment,
}

impl EthereumKeyEventSubmitter {
    /// A submitter with the provider of the home chain of `home`, whose signer pays the gas.
    pub fn new(provider: DynProvider, home: HomeDeployment) -> Self {
        Self { provider, home }
    }
}

impl KeyEventSubmitter for EthereumKeyEventSubmitter {
    type Error = SubmitError;

    async fn submit(&self, signed: &SignedKeyEvent) -> Result<KeyEventSubmission, SubmitError> {
        let chain_id = self.provider.get_chain_id().await.map_err(transport)?;
        if signed.home_chain_id != chain_id {
            return Err(SubmitError::WrongChain {
                expected: signed.home_chain_id,
                found: chain_id,
            });
        }
        if self.home.chain_id != chain_id {
            return Err(SubmitError::WrongChain {
                expected: self.home.chain_id,
                found: chain_id,
            });
        }
        let sequence_number = signed.key_event.sequence_number;
        let mut submission = KeyEventSubmission::default();
        let code = self
            .provider
            .get_code_at(signed.identifier.0)
            .await
            .map_err(transport)?;
        if code.is_empty() {
            let inception = signed.inception.as_ref().ok_or(SubmitError::NoAccount)?;
            if inception.identifier(&self.home) != signed.identifier {
                return Err(SubmitError::InceptionMismatch);
            }
            let factory = P256AccountFactory::new(self.home.factory, self.provider.clone());
            let create = factory.createAccount(
                anoma_account::factory_external_identity(&inception.external_identity),
                inception.next_key_digest,
            );
            let receipt = send(create, 0).await?;
            submission.account_created = true;
            submission.transactions.push(receipt.transaction_hash);
        }

        let account = P256Account::new(signed.identifier.0, self.provider.clone());
        let key_state = account.getKeyState().call().await.map_err(transport)?;
        if key_state.sequenceNumber >= U256::from(sequence_number) {
            return Err(SubmitError::AlreadyApplied { sequence_number });
        }
        let key_event = &signed.key_event;
        let rotate = account.rotate(
            key_event.external_identity.clone(),
            key_event.next_key_digest,
            signed.signature.clone(),
        );
        let receipt = send(rotate, sequence_number).await?;
        submission.transactions.push(receipt.transaction_hash);
        Ok(submission)
    }
}

/// Sends the call of a key event after a call that checks it, and waits for its receipt. A revert of the account is the
/// error of the bindings, for key event `sequence_number`.
async fn send<C: SolCall>(
    call: SolCallBuilder<&DynProvider, C>,
    sequence_number: u64,
) -> Result<TransactionReceipt, SubmitError> {
    call.call()
        .await
        .map_err(|error| revert(&error, sequence_number))?;
    let receipt = call
        .send()
        .await
        .map_err(|error| revert(&error, sequence_number))?
        .get_receipt()
        .await
        .map_err(transport)?;
    if !receipt.status() {
        return Err(SubmitError::Transport(
            format!(
                "the transaction {} of key event {sequence_number} reverted",
                receipt.transaction_hash
            )
            .into(),
        ));
    }
    Ok(receipt)
}

/// The error of a revert of the account, or a transport error.
fn revert(error: &alloy::contract::Error, sequence_number: u64) -> SubmitError {
    match error.as_decoded_interface_error::<P256AccountErrors>() {
        Some(P256AccountErrors::NextKeyMismatch(_)) => {
            SubmitError::NextKeyMismatch { sequence_number }
        }
        Some(P256AccountErrors::InvalidRotationSignature(_)) => {
            SubmitError::InvalidRotationSignature { sequence_number }
        }
        Some(P256AccountErrors::InvalidPublicKey(_)) => {
            SubmitError::InvalidPublicKey { sequence_number }
        }
        _ => SubmitError::Transport(error.to_string().into()),
    }
}

fn transport(error: impl std::error::Error + Send + Sync + 'static) -> SubmitError {
    SubmitError::Transport(Box::new(error))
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

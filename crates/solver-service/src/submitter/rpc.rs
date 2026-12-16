//! A submitter to the settlement chain through an alloy provider, with a local signer of the gas address.

use alloy::primitives::{Address, B256, Signature, TxHash};
use alloy::providers::{DynProvider, Provider, ProviderBuilder};
use alloy::signers::Signer;
use alloy::signers::local::PrivateKeySigner;
use alloy::transports::{RpcError, TransportErrorKind};
use anoma_arm::digest::Deployment;
use anoma_bindings::conversion;
use anoma_bindings::generated::anoma_verifier::AnomaVerifier::{
    self, AnomaVerifierErrors, AnomaVerifierInstance,
};
use anoma_bindings::generated::anoma_verifier::IAnomaVerifier;
use anoma_prover::Transaction;

use super::{Revert, SentStatus, SubmitterError, TransactionSubmitter};

/// Sends transactions to the AnomaVerifier of a deployment, and signs them and the announcements with the gas key.
#[derive(Clone, Debug)]
pub struct AlloySubmitter {
    signer: PrivateKeySigner,
    verifier: AnomaVerifierInstance<DynProvider>,
}

impl AlloySubmitter {
    /// A submitter to the AnomaVerifier of `deployment` through `provider`, whose chain must be the settlement chain of
    /// the deployment. It asks the RPC for the nonce and the fees of each transaction.
    pub async fn new(
        provider: DynProvider,
        signer: PrivateKeySigner,
        deployment: Deployment,
    ) -> Result<Self, SubmitterError> {
        let found = provider.get_chain_id().await.map_err(transport)?;
        if found != deployment.chain_id {
            return Err(SubmitterError::WrongChain {
                expected: deployment.chain_id,
                found,
            });
        }
        let provider = ProviderBuilder::new()
            .disable_recommended_fillers()
            .with_gas_estimation()
            .with_simple_nonce_management()
            .with_chain_id(deployment.chain_id)
            .wallet(signer.clone())
            .connect_provider(provider)
            .erased();
        Ok(Self {
            signer,
            verifier: AnomaVerifier::new(Address::from(deployment.verifier), provider),
        })
    }

    /// The submitter error of a failed call to the verifier: its revert, or the error of the RPC.
    fn call_error(&self, error: alloy::contract::Error) -> SubmitterError {
        if let Some(error) = error.as_decoded_interface_error::<AnomaVerifierErrors>() {
            return SubmitterError::Reverts {
                error: Revert::Verifier(error),
            };
        }
        if let Some(data) = error.as_revert_data() {
            return SubmitterError::Reverts {
                error: Revert::Other(data),
            };
        }
        match error {
            alloy::contract::Error::TransportError(error) if insufficient_funds(&error) => {
                SubmitterError::InsufficientFunds {
                    address: self.submitter(),
                }
            }
            error => SubmitterError::Transport(Box::new(error)),
        }
    }
}

impl TransactionSubmitter for AlloySubmitter {
    type Error = SubmitterError;

    fn submitter(&self) -> Address {
        self.signer.address()
    }

    async fn estimate(&self, transaction: &Transaction) -> Result<u64, SubmitterError> {
        self.verifier
            .execute(encode(transaction))
            .from(self.submitter())
            .estimate_gas()
            .await
            .map_err(|error| self.call_error(error))
    }

    async fn send(&self, transaction: &Transaction) -> Result<TxHash, SubmitterError> {
        let pending = self
            .verifier
            .execute(encode(transaction))
            .from(self.submitter())
            .send()
            .await
            .map_err(|error| self.call_error(error))?;
        Ok(*pending.tx_hash())
    }

    async fn status(&self, hash: TxHash) -> Result<SentStatus, SubmitterError> {
        let provider = self.verifier.provider();
        if let Some(receipt) = provider
            .get_transaction_receipt(hash)
            .await
            .map_err(transport)?
            && let Some(block) = receipt.block_number
        {
            return Ok(SentStatus::InBlock {
                block,
                success: receipt.status(),
                gas_used: receipt.gas_used,
            });
        }
        let known = provider
            .get_transaction_by_hash(hash)
            .await
            .map_err(transport)?
            .is_some();
        Ok(if known {
            SentStatus::Pending
        } else {
            SentStatus::Unknown
        })
    }

    async fn sign_announcement(&self, digest: B256) -> Result<Signature, SubmitterError> {
        Ok(self.signer.sign_hash(&digest).await?)
    }
}

fn encode(transaction: &Transaction) -> IAnomaVerifier::Transaction {
    conversion::transaction(&transaction.actions, &transaction.proof.bytes)
}

fn transport(error: RpcError<TransportErrorKind>) -> SubmitterError {
    SubmitterError::Transport(Box::new(error))
}

/// Whether the RPC refuses the transaction because the gas address cannot pay its gas. JSON-RPC has no code for this
/// error, so the message decides, as geth, reth and anvil write it.
fn insufficient_funds(error: &RpcError<TransportErrorKind>) -> bool {
    error.as_error_resp().is_some_and(|response| {
        response
            .message
            .to_ascii_lowercase()
            .contains("insufficient funds")
    })
}

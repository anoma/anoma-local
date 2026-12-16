//! The submitter of the transactions of the solver (contracts/interfaces.md, TransactionSubmitter): it sends a proved
//! transaction to the AnomaVerifier and pays its gas from the gas address of the solver.

mod gas_key;
mod memory;
mod rpc;

use std::fmt;
use std::future::Future;

use alloy::primitives::{Address, B256, Bytes, Signature, TxHash};
use anoma_bindings::generated::anoma_verifier::AnomaVerifier::AnomaVerifierErrors;
use anoma_prover::Transaction;

pub use gas_key::{GasKeyError, read_keystore, read_private_key_file};
pub use memory::MemorySubmitter;
pub use rpc::AlloySubmitter;

/// Sends proved transactions to the AnomaVerifier of the deployment, and pays their gas.
pub trait TransactionSubmitter {
    type Error: std::error::Error + Send + Sync + 'static;

    /// The address that pays the gas, as the announcement names it.
    fn submitter(&self) -> Address;

    /// The gas of the transaction at the latest block, or `Reverts` with the decoded error of the verifier.
    fn estimate(
        &self,
        transaction: &Transaction,
    ) -> impl Future<Output = Result<u64, Self::Error>> + Send;

    /// Sends the transaction, and returns its hash without waiting for a block.
    fn send(
        &self,
        transaction: &Transaction,
    ) -> impl Future<Output = Result<TxHash, Self::Error>> + Send;

    /// The status of a sent transaction: pending, in a block, or unknown to the RPC.
    fn status(&self, hash: TxHash) -> impl Future<Output = Result<SentStatus, Self::Error>> + Send;

    /// Signs the EIP-712 digest of an announcement with the key of the gas address.
    fn sign_announcement(
        &self,
        digest: B256,
    ) -> impl Future<Output = Result<Signature, Self::Error>> + Send;
}

/// The status of a sent transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SentStatus {
    /// The RPC knows the transaction, and no block holds it.
    Pending,
    /// A block holds the transaction. `success` is false if the execution reverted.
    InBlock {
        block: u64,
        success: bool,
        gas_used: u64,
    },
    /// The RPC does not know the transaction: it left the mempool, or the submitter never sent it.
    Unknown,
}

/// Why a submitter does not estimate, send or sign. No variant holds a key.
#[derive(Debug, thiserror::Error)]
pub enum SubmitterError {
    #[error("the AnomaVerifier reverts the transaction: {error}")]
    Reverts { error: Revert },
    #[error(
        "the RPC is on the chain eip155:{found}, and the settlement chain of the deployment is eip155:{expected}"
    )]
    WrongChain { expected: u64, found: u64 },
    #[error("the gas address {address} has too little of the native asset to pay the gas")]
    InsufficientFunds { address: Address },
    #[error("the key of the gas address does not sign: {0}")]
    Sign(#[from] alloy::signers::Error),
    #[error("the settlement chain fails: {0}")]
    Transport(Box<dyn std::error::Error + Send + Sync>),
}

/// The revert of a transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Revert {
    /// An error of the AnomaVerifier, decoded with the bindings.
    Verifier(AnomaVerifierErrors),
    /// Revert data that is not an error of the AnomaVerifier, for example an error of its Groth16 verifier.
    Other(Bytes),
}

impl fmt::Display for Revert {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Verifier(error) => write!(formatter, "{error:?}"),
            Self::Other(data) => write!(formatter, "the revert data {data}"),
        }
    }
}

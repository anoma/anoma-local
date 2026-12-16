//! A submitter to a settlement chain in memory, for unit tests.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use alloy::primitives::{Address, B256, Signature, TxHash, keccak256};
use alloy::signers::Signer;
use alloy::signers::local::PrivateKeySigner;
use alloy::sol_types::SolValue;
use anoma_arm::Fr;
use anoma_arm::app_data::DeletionCriterion;
use anoma_bindings::conversion;
use anoma_bindings::generated::anoma_verifier::AnomaVerifier::{
    AnomaVerifierErrors, EmptyTransactionNotAllowed, PreExistingNullifier,
};
use anoma_prover::Transaction;
use anoma_wallet::chain::{
    ChainCursor, ChainReader, ExecutedAction, MemoryChainReader, PayloadBlob, PayloadKind,
    ReadError,
};

use super::{Revert, SentStatus, SubmitterError, TransactionSubmitter};

/// The gas that the memory chain gives for each action, since it runs no EVM.
pub const GAS_PER_ACTION: u64 = 100_000;

/// Sends transactions to a settlement chain in memory: a block of the `MemoryChainReader` for each executed
/// transaction. It checks the nullifiers as the AnomaVerifier does, and no proof. A test sets whether the sent
/// transactions wait for `mine`, and a revert of each estimate and send.
#[derive(Clone, Debug)]
pub struct MemorySubmitter {
    signer: PrivateKeySigner,
    chain: MemoryChainReader,
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Default)]
struct State {
    sent: Vec<Sent>,
    holds: bool,
    revert: Option<Revert>,
}

#[derive(Debug)]
struct Sent {
    hash: TxHash,
    transaction: Transaction,
    status: SentStatus,
}

impl MemorySubmitter {
    /// A submitter to `chain` with a new gas key. Each sent transaction goes into a block at once.
    pub fn new(chain: MemoryChainReader) -> Self {
        Self {
            signer: PrivateKeySigner::random(),
            chain,
            state: Arc::default(),
        }
    }

    /// Whether the sent transactions stay pending until `mine`.
    pub fn hold(&self, holds: bool) {
        self.lock().holds = holds;
    }

    /// Puts each pending transaction in a block, in the order of sending.
    pub async fn mine(&self) -> Result<(), SubmitterError> {
        let pending: Vec<usize> = self
            .lock()
            .sent
            .iter()
            .enumerate()
            .filter(|(_, sent)| sent.status == SentStatus::Pending)
            .map(|(index, _)| index)
            .collect();
        for index in pending {
            let transaction = self.lock().sent[index].transaction.clone();
            let status = self.execute(&transaction).await?;
            self.lock().sent[index].status = status;
        }
        Ok(())
    }

    /// Drops each pending transaction, as a mempool that forgets them: their status becomes unknown.
    pub fn drop_pending(&self) {
        for sent in &mut self.lock().sent {
            if sent.status == SentStatus::Pending {
                sent.status = SentStatus::Unknown;
            }
        }
    }

    /// Makes each later estimate and send revert with `revert`, or, with `None`, check the transaction again.
    pub fn set_revert(&self, revert: Option<Revert>) {
        self.lock().revert = revert;
    }

    /// The sent transactions, in the order of sending.
    pub fn sent(&self) -> Vec<Transaction> {
        self.lock()
            .sent
            .iter()
            .map(|sent| sent.transaction.clone())
            .collect()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The revert of the transaction on the chain as it is now: the revert that the test set, an empty transaction, or
    /// a nullifier that the chain or the transaction already has.
    async fn check(&self, transaction: &Transaction) -> Result<Option<Revert>, SubmitterError> {
        if let Some(revert) = self.lock().revert.clone() {
            return Ok(Some(revert));
        }
        if transaction.actions.is_empty() {
            return Ok(Some(Revert::Verifier(
                AnomaVerifierErrors::EmptyTransactionNotAllowed(EmptyTransactionNotAllowed {}),
            )));
        }
        let mut nullifiers = self.nullifiers().await?;
        for nullifier in transaction
            .actions
            .iter()
            .flat_map(|action| action.nullifiers())
        {
            if !nullifiers.insert(nullifier) {
                return Ok(Some(Revert::Verifier(
                    AnomaVerifierErrors::PreExistingNullifier(PreExistingNullifier {
                        nullifier: conversion::word(nullifier),
                    }),
                )));
            }
        }
        Ok(None)
    }

    /// Puts the transaction in a block if it does not revert, and gives its status.
    async fn execute(&self, transaction: &Transaction) -> Result<SentStatus, SubmitterError> {
        let gas_used = gas(transaction);
        if self.check(transaction).await?.is_some() {
            return Ok(SentStatus::InBlock {
                block: self.chain.height(),
                success: false,
                gas_used,
            });
        }
        let mut executed = Vec::new();
        let mut payloads = Vec::new();
        for action in &transaction.actions {
            executed.push(ExecutedAction {
                block: 0,
                nullifiers: action.nullifiers().collect(),
                commitments: action.commitments().collect(),
            });
            for resource in &action.resources {
                for (kind, blobs) in [
                    (PayloadKind::Discovery, &resource.app_data.discovery_payload),
                    (PayloadKind::Resource, &resource.app_data.resource_payload),
                ] {
                    let emitted = blobs
                        .iter()
                        .filter(|blob| blob.deletion_criterion == DeletionCriterion::Never);
                    payloads.extend(emitted.enumerate().map(|(index, blob)| PayloadBlob {
                        block: 0,
                        kind,
                        tag: resource.tag,
                        index: index as u64,
                        bytes: blob.bytes.clone(),
                    }));
                }
            }
        }
        Ok(SentStatus::InBlock {
            block: self.chain.push_block(executed, payloads),
            success: true,
            gas_used,
        })
    }

    async fn nullifiers(&self) -> Result<BTreeSet<Fr>, SubmitterError> {
        let update = self
            .chain
            .read(ChainCursor::start(0))
            .await
            .map_err(|error| match error {
                ReadError::Reorged => SubmitterError::Transport("the memory chain reorged".into()),
                ReadError::Reader(error) => match error {},
            })?;
        Ok(update
            .actions
            .into_iter()
            .flat_map(|action| action.nullifiers)
            .collect())
    }
}

impl TransactionSubmitter for MemorySubmitter {
    type Error = SubmitterError;

    fn submitter(&self) -> Address {
        self.signer.address()
    }

    async fn estimate(&self, transaction: &Transaction) -> Result<u64, SubmitterError> {
        match self.check(transaction).await? {
            Some(error) => Err(SubmitterError::Reverts { error }),
            None => Ok(gas(transaction)),
        }
    }

    /// Records the transaction and, unless the submitter holds it, puts it in a block. A reverted transaction is in a
    /// block too, as on a chain.
    async fn send(&self, transaction: &Transaction) -> Result<TxHash, SubmitterError> {
        let hash = {
            let state = self.lock();
            let encoded = conversion::transaction(&transaction.actions, &transaction.proof.bytes);
            keccak256(
                [
                    encoded.abi_encode(),
                    state.sent.len().to_be_bytes().to_vec(),
                ]
                .concat(),
            )
        };
        let status = if self.lock().holds {
            SentStatus::Pending
        } else {
            self.execute(transaction).await?
        };
        self.lock().sent.push(Sent {
            hash,
            transaction: transaction.clone(),
            status,
        });
        Ok(hash)
    }

    async fn status(&self, hash: TxHash) -> Result<SentStatus, SubmitterError> {
        Ok(self
            .lock()
            .sent
            .iter()
            .find(|sent| sent.hash == hash)
            .map_or(SentStatus::Unknown, |sent| sent.status))
    }

    async fn sign_announcement(&self, digest: B256) -> Result<Signature, SubmitterError> {
        Ok(self.signer.sign_hash(&digest).await?)
    }
}

fn gas(transaction: &Transaction) -> u64 {
    GAS_PER_ACTION.saturating_mul(transaction.actions.len() as u64)
}

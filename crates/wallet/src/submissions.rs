//! The submissions of the wallet (research D9, D10): the payload blobs for the chosen solvers, a copy in each pool, and
//! the record of each submission, whose state the scan derives from the chain.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

use anoma_arm::Fr;
use anoma_arm::app_data::{AppData, DeletionCriterion};
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinPublicKeys};
use anoma_intent_pool::{IntentPool, Receipt, Submission, SubmissionType};

use crate::chain::ChainReader;
use crate::intents::Tokens;
use crate::resolver::KeyStateReader;
use crate::store::{Carried, Settlement, StoreTx, SubmissionRecord, SubmissionState, WalletStore};
use crate::{Error, SolverChoice, Stop, Wallet, transact};

/// A submission that the wallet put in its pools.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SentSubmission {
    /// The key of its record.
    pub blob_hash: [u8; 32],
    /// The latest end of the pool lifetime of its copies, in Unix seconds.
    pub expires_at: u64,
    /// The index of each pool that refused it, with the error of the pool.
    pub refused: Vec<(usize, String)>,
}

/// What a submission gives up and wants, as its payload states it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disclosed {
    /// An intent, with an intent payload.
    Intent {
        offer: Tokens,
        want: Tokens,
        fee: Option<Tokens>,
    },
    /// A transfer, a move or a mint, with a fee payload.
    Fee(Tokens),
}

/// The text that the wallet shows before it sends an open submission: what each party that reads the pools then reads
/// in its payload (FR-025).
pub fn open_disclosure(disclosed: &Disclosed) -> String {
    let tokens =
        |tokens: &Tokens| format!("{} tokens of the kind {}", tokens.quantity, tokens.kind);
    let mut text = String::from(
        "Each party that reads the pools can read the payload of an open submission, and any solver can fill it.\n",
    );
    match disclosed {
        Disclosed::Intent { offer, want, fee } => {
            text.push_str("The payload of this intent shows:\n");
            text.push_str(&format!(
                "- the terms: it wants {}, for a new unpublished external identity of yours;\n",
                tokens(want)
            ));
            text.push_str(&format!("- the offer: it gives up {};\n", tokens(offer)));
            text.push_str(
                "- the receiver: the discovery key and the encryption key of that unpublished external identity;\n",
            );
            text.push_str(&match fee {
                Some(fee) => format!("- the fee: it leaves {} for the solver.\n", tokens(fee)),
                None => "- the fee: none.\n".to_owned(),
            });
        }
        Disclosed::Fee(fee) => {
            text.push_str("The payload of this partial transaction shows:\n");
            text.push_str(&format!(
                "- the fee: it leaves {} for the solver.\n",
                tokens(fee)
            ));
            text.push_str("It has no terms and no offer, and it does not name the receiver.\n");
        }
    }
    text
}

impl<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> Wallet<S, K, C, P> {
    /// The records of the submissions, by blob hash.
    pub fn submissions(&mut self) -> Result<Vec<SubmissionRecord>, Error> {
        transact(&mut self.store, |tx| Ok(tx.submissions()?))
    }

    /// Puts the blob of the open submission `blob_hash` again in each pool of the wallet, and adds the receipt of each
    /// pool that takes it to the record. The state does not change (FR-003). If no pool takes it, the record does not
    /// change and the error of the first pool comes back.
    pub async fn resend_submission(
        &mut self,
        blob_hash: [u8; 32],
    ) -> Result<SentSubmission, Error> {
        let mut record = self.submission(blob_hash)?;
        if record.state != SubmissionState::Open {
            return Err(Error::SubmissionClosed {
                blob_hash,
                state: record.state,
            });
        }
        let submission = Submission::from_blob(&record.blob).ok_or_else(|| {
            Error::Store(
                format!(
                    "the stored blob of the submission {} does not decode",
                    alloy::hex::encode(blob_hash)
                )
                .into(),
            )
        })?;
        let (receipts, refused) = self.put_in_pools(&submission).await?;
        let expires_at = receipts
            .iter()
            .map(|receipt| receipt.expires_at)
            .max()
            .unwrap_or_default();
        record
            .receipts
            .extend(receipts.into_iter().map(stored_receipt::<P>));
        transact(&mut self.store, |tx| {
            tx.put_submission(&record)?;
            if let Carried::Transaction(id) = record.carries
                && let Some(mut transaction) = tx
                    .transactions()?
                    .into_iter()
                    .find(|transaction| transaction.id == id)
            {
                transaction.expires_at = transaction.expires_at.max(expires_at);
                tx.put_transaction(&transaction)?;
            }
            Ok(())
        })?;
        Ok(SentSubmission {
            blob_hash,
            expires_at,
            refused: refused
                .into_iter()
                .map(|(pool, error)| (pool, error.to_string()))
                .collect(),
        })
    }

    /// Asks each pool of the wallet to drop the submission `blob_hash`, with each receipt of its record. A solver that
    /// has the submission can still fill it, and the state does not change (FR-005). Gives the index and the error of
    /// each pool that fails.
    pub async fn withdraw_submission(
        &mut self,
        blob_hash: [u8; 32],
    ) -> Result<Vec<(usize, String)>, Error> {
        let record = self.submission(blob_hash)?;
        let receipts: Vec<Receipt<P::SubmissionId>> = record
            .receipts
            .iter()
            .filter_map(|receipt| {
                Some(Receipt {
                    pool: receipt.pool.clone(),
                    id: P::id_from_bytes(&receipt.id)?,
                    expires_at: receipt.expires_at,
                    withdrawal_token: receipt.withdrawal_token.clone(),
                })
            })
            .collect();
        let mut failed = Vec::new();
        for (index, pool) in self.parts.pools.iter_mut().enumerate() {
            for receipt in &receipts {
                // A pool does nothing with a receipt of another pool.
                if let Err(error) = pool.withdraw(receipt).await {
                    failed.push((index, Error::pool(error).to_string()));
                    break;
                }
            }
        }
        Ok(failed)
    }

    /// The record of the submission `blob_hash`.
    fn submission(&mut self, blob_hash: [u8; 32]) -> Result<SubmissionRecord, Error> {
        transact(&mut self.store, |tx| Ok(tx.submissions()?))?
            .into_iter()
            .find(|record| record.blob_hash == blob_hash)
            .ok_or(Error::UnknownSubmission { blob_hash })
    }

    /// Puts the submission in each pool and writes its record, with the receipt of each pool that takes it. If no pool
    /// takes it, it writes no record and gives the error of the first pool.
    pub(crate) async fn send(
        &mut self,
        submission: &Submission,
        submission_type: SubmissionType,
        choice: &SolverChoice,
        carries: Carried,
    ) -> Result<SentSubmission, Error> {
        let (receipts, refused) = self.put_in_pools(submission).await?;
        let blob_hash = submission.blob_hash();
        let expires_at = receipts
            .iter()
            .map(|receipt| receipt.expires_at)
            .max()
            .unwrap_or_default();
        let record = SubmissionRecord {
            blob_hash,
            blob: submission.to_blob(),
            submission_type,
            is_open: choice.open,
            solvers: choice.solvers.clone(),
            receipts: receipts.into_iter().map(stored_receipt::<P>).collect(),
            state: SubmissionState::Open,
            created_at: unix_now(),
            settlement: None,
            carries,
        };
        transact(&mut self.store, |tx| Ok(tx.put_submission(&record)?))?;
        Ok(SentSubmission {
            blob_hash,
            expires_at,
            refused: refused
                .into_iter()
                .map(|(pool, error)| (pool, error.to_string()))
                .collect(),
        })
    }

    /// Puts the submission in each pool. Gives the receipt of each pool that takes it, in the order of the pools, and
    /// the index and the error of each pool that refuses it. If no pool takes it, it gives the error of the first pool.
    pub(crate) async fn put_in_pools(
        &mut self,
        submission: &Submission,
    ) -> Result<(Vec<Receipt<P::SubmissionId>>, Vec<(usize, Error)>), Error> {
        let mut receipts = Vec::new();
        let mut refused = Vec::new();
        for (index, pool) in self.parts.pools.iter_mut().enumerate() {
            match pool.submit(submission).await {
                Ok(receipt) => receipts.push(receipt),
                Err(error) => refused.push((index, Error::pool(error))),
            }
        }
        if receipts.is_empty() {
            return Err(refused
                .into_iter()
                .next()
                .map_or(Error::NoPool, |(_, error)| error));
        }
        Ok((receipts, refused))
    }
}

/// The receipt as the wallet store keeps it, with the id as bytes.
fn stored_receipt<P: IntentPool>(receipt: Receipt<P::SubmissionId>) -> Receipt<Vec<u8>> {
    Receipt {
        id: P::id_to_bytes(&receipt.id),
        pool: receipt.pool,
        expires_at: receipt.expires_at,
        withdrawal_token: receipt.withdrawal_token,
    }
}

/// Adds the payload to the app data: for each of the keys, a discovery blob and a resource blob with the deletion
/// criterion `Immediately`, after the blobs that are there (contracts/formats.md, Payload blobs).
pub(crate) fn add_payload(
    app_data: &mut AppData,
    payload: &[Fr],
    keys: &[GrumpkinPublicKeys],
) -> Result<(), Error> {
    for keys in keys {
        let blobs = GrumpkinDiscovery
            .app_data(keys, payload, DeletionCriterion::Immediately)
            .map_err(Error::discovery)?;
        let lists = [
            (&mut app_data.resource_payload, blobs.resource_payload),
            (&mut app_data.discovery_payload, blobs.discovery_payload),
            (&mut app_data.external_payload, blobs.external_payload),
            (&mut app_data.application_payload, blobs.application_payload),
        ];
        for (list, blobs) in lists {
            list.extend(blobs);
        }
    }
    Ok(())
}

/// Sets the state of each submission record from the chain that the store holds: `Settled` when the commitments of
/// its actions are on chain, `Void` when a nullifier of its actions is on chain without them, and `Open` otherwise, so
/// that a reorg opens it again. `blocks` holds the block of each commitment that the scan read; a commitment that it
/// did not read settled at or before `last_block`.
pub(crate) fn derive_submission_states<T: StoreTx>(
    tx: &mut T,
    blocks: &BTreeMap<Fr, u64>,
    last_block: u64,
    now: u64,
) -> Result<(), Stop<T::Error>> {
    let commitments: BTreeSet<Fr> = tx.commitments()?.into_iter().collect();
    let nullifiers = tx.nullifiers()?;
    for mut record in tx.submissions()? {
        // The wallet wrote the blob, so it decodes; a record whose blob does not decode keeps its state.
        let Some(submission) = Submission::from_blob(&record.blob) else {
            continue;
        };
        let created: Vec<Fr> = submission
            .actions
            .iter()
            .flat_map(|action| action.action.commitments())
            .collect();
        let settled = !created.is_empty()
            && created
                .iter()
                .all(|commitment| commitments.contains(commitment));
        let spent = submission
            .actions
            .iter()
            .flat_map(|action| action.action.nullifiers())
            .any(|nullifier| nullifiers.contains(&nullifier));
        let (state, settlement) = if settled {
            let settlement = record.settlement.unwrap_or(Settlement {
                block: blocks.get(&created[0]).copied().unwrap_or(last_block),
                seen_at: now,
            });
            (SubmissionState::Settled, Some(settlement))
        } else if spent {
            (SubmissionState::Void, None)
        } else {
            (SubmissionState::Open, None)
        };
        if (state, settlement) != (record.state, record.settlement) {
            record.state = state;
            record.settlement = settlement;
            tx.put_submission(&record)?;
        }
    }
    Ok(())
}

/// The Unix time in seconds.
pub(crate) fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

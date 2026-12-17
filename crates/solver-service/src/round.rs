//! The rounds of the solver service (research D6). A round reads the submissions of the pools, scans the wallet of the
//! identity of the solver, checks and chooses the submissions with the solver, proves the transaction, scans again,
//! estimates the gas and sends the transaction. A round blocks its thread while it verifies and proves.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use alloy::primitives::{Address, TxHash};
use anoma_arm::Fr;
use anoma_discovery::{GrumpkinDiscovery, GrumpkinPublicKeys, GrumpkinSecretKeys};
use anoma_intent_pool::{IntentPool, MinimumFee, PooledSubmission};
use anoma_prover::root_proof_wrapper::RootProofWrapper;
use anoma_prover::transaction;
use anoma_solver::cp_sat::CpSatMatcher;
use anoma_solver::{SkipReason, Solver, SurplusOwner};
use anoma_token::TokenLogic;
use anoma_wallet::Wallet;
use anoma_wallet::chain::ChainReader;
use anoma_wallet::identity::IdentifierString;
use anoma_wallet::resolver::KeyStateReader;
use anoma_wallet::store::{KeyEventRecord, WalletStore};

use crate::checked::CheckedProver;
use crate::error::Error;
use crate::submitter::{Revert, SentStatus, SubmitterError, TransactionSubmitter};

/// The solver service: the wallet of its identity, the pools that it reads, the wrapper of the root proof, the
/// submitter of its transactions, and what it keeps between rounds (data-model, State of the solver service).
pub struct SolverService<S, K, C, P, Q, W, T>
where
    S: WalletStore,
    K: KeyStateReader,
    C: ChainReader,
    P: IntentPool,
{
    pub(crate) wallet: Wallet<S, K, C, P>,
    pub(crate) identity: u32,
    pub(crate) pools: Vec<Q>,
    wrapper: W,
    pub(crate) submitter: T,
    pub(crate) options: RoundOptions,
    pub(crate) prover: CheckedProver,
    in_flight: Vec<InFlight>,
    last_inputs: Option<Inputs>,
    /// The time of the next announcement, in Unix seconds, or none before the first one.
    pub(crate) next_announcement: Option<u64>,
}

/// The options of the rounds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoundOptions {
    /// The smallest fee for each type of submission and kind. The solver skips a kind with no entry.
    pub minimum_fees: Vec<MinimumFee>,
    /// Whether the solver reads the open submissions (D5).
    pub open: bool,
    /// The largest blob that a round reads, in bytes.
    pub max_submission_bytes: usize,
    /// The most submissions that a round reads, after it drops the copies.
    pub max_submissions: usize,
    /// The longest time that CP-SAT searches for the choice of a round. If the limit stops the search, the round fills
    /// the best choice that CP-SAT found, or no submission if it found none.
    pub matcher_time_limit: Duration,
}

/// What a round did. It holds no payload, no key and no token, so it is the log line of the round.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoundReport {
    /// The submissions that the pools listed.
    pub listed: usize,
    /// The listed submissions with the blob hash of an earlier one.
    pub copies: usize,
    /// The submissions with a blob above the largest size, which the round does not check.
    pub too_large: usize,
    /// The submissions above the largest number, which the round does not check.
    pub over_limit: usize,
    /// The submissions that the round checks.
    pub read: usize,
    /// The error of each pool that fails, with the index of the pool.
    pub pool_errors: Vec<(usize, String)>,
    /// False if the round found no new submission and no new nullifier, and so solved nothing.
    pub solved: bool,
    /// The number of skipped submissions for each reason.
    pub skipped: BTreeMap<&'static str, usize>,
    pub filled: usize,
    /// The hash of the sent transaction.
    pub sent: Option<TxHash>,
    /// Why the round sent no transaction for the filled submissions.
    pub not_sent: Option<NotSent>,
}

/// Why a round sends no transaction for the submissions that it filled (FR-014).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotSent {
    /// A nullifier of the transaction is on chain at the second scan.
    Spent,
    /// The AnomaVerifier reverts the transaction.
    Reverts(Revert),
}

/// The identity of a solver, as a wallet chooses it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolverIdentity {
    /// The index of the identity in the wallet store of the solver.
    pub index: u32,
    pub identifier_string: IdentifierString,
    pub payload_keys: GrumpkinPublicKeys,
    pub gas_address: Address,
}

/// A sent transaction that is not in a block yet (data-model, State of the solver service.in_flight).
#[derive(Clone, Debug)]
struct InFlight {
    hash: TxHash,
    nullifiers: BTreeSet<Fr>,
}

/// What a round solves for. A round with the inputs of the last round that solved proves nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Inputs {
    blob_hashes: Vec<[u8; 32]>,
    spent: BTreeSet<Fr>,
}

impl<S, K, C, P, Q, W, T> SolverService<S, K, C, P, Q, W, T>
where
    S: WalletStore,
    K: KeyStateReader,
    C: ChainReader,
    P: IntentPool,
    Q: IntentPool,
    W: RootProofWrapper,
    T: TransactionSubmitter<Error = SubmitterError>,
{
    /// A service on the wallet of the solver, for its identity `identity`. It verifies and proves with the prover of
    /// the wallet, for the deployment of the wallet.
    pub fn new(
        wallet: Wallet<S, K, C, P>,
        identity: u32,
        pools: Vec<Q>,
        wrapper: W,
        submitter: T,
        options: RoundOptions,
    ) -> Self {
        let prover = CheckedProver::new(Arc::clone(&wallet.parts().prover));
        Self {
            wallet,
            identity,
            pools,
            wrapper,
            submitter,
            options,
            prover,
            in_flight: Vec::new(),
            last_inputs: None,
            next_announcement: None,
        }
    }

    /// One round, as research D6 lists its steps. It sends at most one transaction.
    pub async fn round(&mut self) -> Result<RoundReport, Error> {
        let mut report = RoundReport::default();
        self.prover.next_round();
        let submissions = self.read_pools(&mut report).await;
        self.update_in_flight().await?;
        self.wallet.scan().await?;
        let mut spent = self.wallet.nullifiers()?;
        spent.extend(
            self.in_flight
                .iter()
                .flat_map(|sent| sent.nullifiers.iter().copied()),
        );
        let inputs = Inputs {
            blob_hashes: submissions
                .iter()
                .map(|pooled| pooled.submission.blob_hash())
                .collect(),
            spent,
        };
        if self.last_inputs.as_ref() == Some(&inputs) {
            return Ok(report);
        }
        report.solved = true;

        let solver = self.solver()?;
        let root = self.wallet.commitment_tree_root()?;
        let solution = solver.solve(&self.prover, &submissions, root, &inputs.spent)?;
        for (_, reason) in &solution.skipped {
            *report.skipped.entry(label(reason)).or_default() += 1;
        }
        report.filled = solution.filled.len();
        let Some(partial) = solution.partial else {
            self.last_inputs = Some(inputs);
            return Ok(report);
        };
        let transaction = transaction::prove(
            &self.prover,
            &self.wrapper,
            &partial,
            &self.wallet.parts().deployment.verifier,
        )?;

        let nullifiers: BTreeSet<Fr> = transaction
            .actions
            .iter()
            .flat_map(|action| action.nullifiers())
            .collect();
        self.wallet.scan().await?;
        if !self.wallet.nullifiers()?.is_disjoint(&nullifiers) {
            report.not_sent = Some(NotSent::Spent);
            return Ok(report);
        }
        let sent = match self.submitter.estimate(&transaction).await {
            Ok(_) => self.submitter.send(&transaction).await,
            Err(error) => Err(error),
        };
        match sent {
            Ok(hash) => {
                self.in_flight.push(InFlight { hash, nullifiers });
                report.sent = Some(hash);
            }
            Err(SubmitterError::Reverts { error }) => {
                report.not_sent = Some(NotSent::Reverts(error))
            }
            Err(error) => return Err(error.into()),
        }
        self.last_inputs = Some(inputs);
        Ok(report)
    }

    /// The identity of the solver: its identifier string, the payload keys of its current key event, and its gas
    /// address. A wallet chooses the solver by them.
    pub async fn identity(&mut self) -> Result<SolverIdentity, Error> {
        let (current, _) = self.key_events()?;
        Ok(SolverIdentity {
            index: self.identity,
            identifier_string: self.wallet.identifier_string(self.identity).await?,
            payload_keys: current
                .internal_identity
                .grumpkin_secret_keys()
                .public_keys(),
            gas_address: self.submitter.submitter(),
        })
    }

    /// The hashes of the sent transactions that are not in a block yet.
    pub fn in_flight(&self) -> Vec<TxHash> {
        self.in_flight.iter().map(|sent| sent.hash).collect()
    }

    /// The submissions of the pools: one of each blob hash, none above the largest size, and at most the largest
    /// number, in the order of the pools and of their lists.
    async fn read_pools(&self, report: &mut RoundReport) -> Vec<PooledSubmission<Q::SubmissionId>> {
        let mut blob_hashes = BTreeSet::new();
        let mut submissions = Vec::new();
        for (index, pool) in self.pools.iter().enumerate() {
            let listed = match pool.submissions().await {
                Ok(listed) => listed,
                Err(error) => {
                    report.pool_errors.push((index, error.to_string()));
                    continue;
                }
            };
            for pooled in listed {
                report.listed += 1;
                if !blob_hashes.insert(pooled.submission.blob_hash()) {
                    report.copies += 1;
                } else if pooled.submission.to_blob().len() > self.options.max_submission_bytes {
                    report.too_large += 1;
                } else if submissions.len() >= self.options.max_submissions {
                    report.over_limit += 1;
                } else {
                    submissions.push(pooled);
                }
            }
        }
        report.read = submissions.len();
        submissions
    }

    /// Drops each sent transaction that is in a block, or that the RPC no longer knows.
    async fn update_in_flight(&mut self) -> Result<(), Error> {
        let mut pending = Vec::with_capacity(self.in_flight.len());
        for sent in &self.in_flight {
            pending.push(self.submitter.status(sent.hash).await? == SentStatus::Pending);
        }
        let mut pending = pending.into_iter();
        self.in_flight
            .retain(|_| pending.next().unwrap_or_default());
        Ok(())
    }

    /// The solver of the current key event of the identity. It also reads the payloads for the keys of the earlier key
    /// events (D7), and for the open keys unless the options turn them off.
    pub(crate) fn solver(&mut self) -> Result<Solver<GrumpkinDiscovery, CpSatMatcher>, Error> {
        let (current, earlier) = self.key_events()?;
        let external = current.internal_identity.external_identity();
        Ok(Solver {
            discovery: GrumpkinDiscovery,
            secret_keys: current.internal_identity.grumpkin_secret_keys(),
            earlier_keys: earlier
                .iter()
                .map(|record| record.internal_identity.grumpkin_secret_keys())
                .collect(),
            open_keys: self.options.open.then(GrumpkinSecretKeys::open),
            matcher: CpSatMatcher {
                time_limit: self.options.matcher_time_limit,
            },
            surplus_owner: SurplusOwner {
                owner_key_hash: external.owner_key_hash(),
                nullifier_key_commitment: external.nullifier_key_commitment,
                public_keys: external.grumpkin_public_keys(),
            },
            token_logic: Arc::new(TokenLogic::default()),
            minimum_fees: self.options.minimum_fees.clone(),
        })
    }

    /// The current key event of the identity, and its earlier key events.
    pub(crate) fn key_events(&mut self) -> Result<(KeyEventRecord, Vec<KeyEventRecord>), Error> {
        let current = self.wallet.identity(self.identity)?.sequence_number;
        let (earlier, current): (Vec<_>, Vec<_>) = self
            .wallet
            .key_events(self.identity)?
            .into_iter()
            .filter(|record| record.key_event.sequence_number <= current)
            .partition(|record| record.key_event.sequence_number < current);
        let current = current.into_iter().next().ok_or(Error::NoKeyEvent {
            identity: self.identity,
        })?;
        Ok((current, earlier))
    }
}

impl fmt::Display for RoundReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "listed {}, copies {}, too large {}, over the limit {}, read {}",
            self.listed, self.copies, self.too_large, self.over_limit, self.read
        )?;
        if !self.solved {
            write!(formatter, "; no new submission and no new nullifier")?;
        }
        for (reason, count) in &self.skipped {
            write!(formatter, "; skipped {count}: {reason}")?;
        }
        write!(formatter, "; filled {}", self.filled)?;
        if let Some(hash) = self.sent {
            write!(formatter, "; sent {hash}")?;
        }
        match &self.not_sent {
            Some(NotSent::Spent) => write!(
                formatter,
                "; sent nothing: a nullifier is on chain at the second scan"
            )?,
            Some(NotSent::Reverts(error)) => {
                write!(
                    formatter,
                    "; sent nothing: the verifier reverts with {error}"
                )?;
            }
            None => {}
        }
        for (index, error) in &self.pool_errors {
            write!(formatter, "; pool {index} fails: {error}")?;
        }
        Ok(())
    }
}

/// The name of a skip reason in the report, with no value of the submission.
fn label(reason: &SkipReason) -> &'static str {
    match reason {
        SkipReason::Spent => "spent",
        SkipReason::NoPayload => "no payload",
        SkipReason::Logic(_) => "other logic",
        SkipReason::Mismatch(_) => "payload mismatch",
        SkipReason::Proof => "invalid proof",
        SkipReason::RepeatedNullifier => "repeated nullifier",
        SkipReason::NoMinimumFee(..) => "no minimum fee",
        SkipReason::BelowMinimumFee(..) => "below the minimum fee",
    }
}

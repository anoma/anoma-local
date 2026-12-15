//! The solver announcements of the wallet (research D8): the four checks of an announcement that a wallet reads, and
//! the sequence numbers of the announcements of a solver identity.

use std::collections::BTreeMap;

use alloy::primitives::{Address, Signature};
use anoma_discovery::GrumpkinPublicKeys;
use anoma_intent_pool::{ANNOUNCEMENT_VERSION, IntentPool, SolverAnnouncement, SubmissionType};

use crate::chain::ChainReader;
use crate::identity::{Identifier, IdentifierString};
use crate::intents::Tokens;
use crate::resolver::KeyStateReader;
use crate::store::{StoreTx, SubmissionState, WalletStore};
use crate::{Error, SolverChoice, SolverRef, Wallet, transact};

/// Why the wallet does not keep a solver announcement: the errors of a reader in contracts/formats.md (Solver
/// announcement) that come after the parse, in the order of the checks of research D8.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AnnouncementCheckError {
    #[error("it has version {0}, and the wallet reads version {ANNOUNCEMENT_VERSION}")]
    UnsupportedVersion(u8),
    #[error("it names another settlement chain or verifier than the deployment of the wallet")]
    WrongDeployment,
    #[error("its submitter signature is not a signature of the gas address {0}")]
    InvalidSubmitterSignature(Address),
    #[error("its identifier does not resolve on the home chain: {0}")]
    NotResolvable(String),
    #[error(
        "it names key event {announced}, and the current key event of the identity is {current}"
    )]
    StaleKeyEvent { announced: u64, current: u64 },
    #[error("its payload keys are not those of the current key event of the identity")]
    PayloadKeysMismatch,
    #[error("its owner signature is not a signature of the owner key of the current key event")]
    InvalidOwnerSignature,
}

/// A solver that the user chose by its identifier string and that does not take the fee: its latest valid announcement
/// names no minimum fee for the type of the submission and the kind of the fee, or a higher one (FR-021, FR-028).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeeWarning {
    pub solver: IdentifierString,
    /// The minimum fee of the solver for the type and the kind; none if the solver does not take the kind.
    pub minimum: Option<u128>,
}

/// The submissions of one chosen solver (data-model, Solver record).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolverRecord {
    /// The solver as the first of its submissions names it.
    pub solver: SolverRef,
    /// By creation time.
    pub submissions: Vec<SolverSubmission>,
}

/// A submission of a solver record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolverSubmission {
    pub blob_hash: [u8; 32],
    pub state: SubmissionState,
    pub created_at: u64,
    /// The seconds from the creation to the scan that saw the settlement, for a settled submission.
    pub time_to_settle: Option<u64>,
}

/// The latest announcement of each identifier: the valid one with the highest sequence number, or the reason of the
/// announcement with the highest sequence number if none is valid.
type Announced = BTreeMap<Identifier, Result<SolverAnnouncement, AnnouncementCheckError>>;

/// Whether two references name one solver: the same payload keys, or the same identifier on the same home chain.
fn same_solver(first: &SolverRef, second: &SolverRef) -> bool {
    match (first, second) {
        (SolverRef::Keys(first), SolverRef::Keys(second)) => first == second,
        (SolverRef::Identifier(first), SolverRef::Identifier(second)) => {
            (first.home_chain_id, first.identifier) == (second.home_chain_id, second.identifier)
        }
        _ => false,
    }
}

/// The latest valid announcement of the identifier string on the home chain.
fn announcement<'a>(
    announced: &'a Announced,
    identifier_string: &IdentifierString,
    home_chain_id: u64,
) -> Result<&'a SolverAnnouncement, Error> {
    if identifier_string.home_chain_id != home_chain_id {
        return Err(Error::WrongHomeChain {
            expected: home_chain_id,
            found: identifier_string.home_chain_id,
        });
    }
    match announced.get(&identifier_string.identifier) {
        Some(Ok(announcement)) => Ok(announcement),
        Some(Err(reason)) => Err(Error::InvalidAnnouncement {
            identifier: identifier_string.to_string(),
            reason: reason.clone(),
        }),
        None => Err(Error::UnknownSolver {
            identifier: identifier_string.to_string(),
        }),
    }
}

impl<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> Wallet<S, K, C, P> {
    /// The valid announced solvers of all pools: for each identifier, the valid announcement with the highest sequence
    /// number. The wallet resolves each announced identifier, so the home chain does not learn which solver the user
    /// chooses (D8). A pool that fails stops it.
    pub async fn solvers(&self) -> Result<Vec<SolverAnnouncement>, Error> {
        Ok(self
            .announced()
            .await?
            .into_values()
            .filter_map(Result::ok)
            .collect())
    }

    /// The payload keys of each chosen solver, then the open keys if the choice is open. A choice with no solver that
    /// is not open gives `NoSolver`. For a solver chosen by its identifier string, the keys come from its latest valid
    /// announcement; the wallet then checks every announcement of the pools, so that the home chain does not learn
    /// which solver the user chooses (D8).
    pub async fn payload_keys(
        &self,
        choice: &SolverChoice,
    ) -> Result<Vec<GrumpkinPublicKeys>, Error> {
        if choice.solvers.is_empty() && !choice.open {
            return Err(Error::NoSolver);
        }
        let by_identifier = choice
            .solvers
            .iter()
            .any(|solver| matches!(solver, SolverRef::Identifier(_)));
        let announced = if by_identifier {
            self.announced().await?
        } else {
            Announced::new()
        };
        let mut keys = Vec::with_capacity(choice.solvers.len() + 1);
        for solver in &choice.solvers {
            keys.push(match solver {
                SolverRef::Keys(solver_keys) => *solver_keys,
                SolverRef::Identifier(identifier_string) => {
                    announcement(&announced, identifier_string, self.parts.home.chain_id)?
                        .payload_keys
                }
            });
        }
        keys.extend(choice.open.then(GrumpkinPublicKeys::open));
        Ok(keys)
    }

    /// A warning for each solver that the user chose by its identifier string and whose latest valid announcement does
    /// not take `fee` for a submission of the type, in the order of the choice. A solver that the user chose by its
    /// payload keys has no announcement to compare.
    pub async fn fee_warnings(
        &self,
        choice: &SolverChoice,
        submission_type: SubmissionType,
        fee: Tokens,
    ) -> Result<Vec<FeeWarning>, Error> {
        let named: Vec<&IdentifierString> = choice
            .solvers
            .iter()
            .filter_map(|solver| match solver {
                SolverRef::Identifier(identifier_string) => Some(identifier_string),
                SolverRef::Keys(_) => None,
            })
            .collect();
        if named.is_empty() {
            return Ok(Vec::new());
        }
        let announced = self.announced().await?;
        let mut warnings = Vec::new();
        for identifier_string in named {
            let announcement =
                announcement(&announced, identifier_string, self.parts.home.chain_id)?;
            let minimum = announcement
                .minimum_fees
                .iter()
                .find(|minimum| {
                    minimum.submission_type == submission_type
                        && minimum.logic_ref == fee.kind.logic_ref
                        && minimum.label_ref == fee.kind.label_ref
                })
                .map(|minimum| minimum.quantity);
            if minimum.is_none_or(|minimum| fee.quantity < minimum) {
                warnings.push(FeeWarning {
                    solver: identifier_string.clone(),
                    minimum,
                });
            }
        }
        Ok(warnings)
    }

    /// For each chosen solver, its submissions with their states and the time to settle of each settled one (FR-029). A
    /// solver chosen by its identifier string is one solver, with the inception in the string or not.
    pub fn solver_records(&mut self) -> Result<Vec<SolverRecord>, Error> {
        let mut submissions = self.submissions()?;
        submissions.sort_by_key(|record| (record.created_at, record.blob_hash));
        let mut records: Vec<SolverRecord> = Vec::new();
        for submission in &submissions {
            let time_to_settle = submission
                .settlement
                .filter(|_| submission.state == SubmissionState::Settled)
                .map(|settlement| settlement.seen_at.saturating_sub(submission.created_at));
            for solver in &submission.solvers {
                let entry = SolverSubmission {
                    blob_hash: submission.blob_hash,
                    state: submission.state,
                    created_at: submission.created_at,
                    time_to_settle,
                };
                match records
                    .iter_mut()
                    .find(|record| same_solver(&record.solver, solver))
                {
                    Some(record) => record.submissions.push(entry),
                    None => records.push(SolverRecord {
                        solver: solver.clone(),
                        submissions: vec![entry],
                    }),
                }
            }
        }
        Ok(records)
    }

    /// Checks an announcement with the four checks of research D8: the version and the deployment, the submitter
    /// signature, the key state of the identifier on the home chain, and the owner signature. A failed check gives
    /// `InvalidAnnouncement`.
    pub async fn check_announcement(&self, announcement: &SolverAnnouncement) -> Result<(), Error> {
        let invalid = |reason| Error::InvalidAnnouncement {
            identifier: announcement.identifier.clone(),
            reason,
        };
        if announcement.version != ANNOUNCEMENT_VERSION {
            return Err(invalid(AnnouncementCheckError::UnsupportedVersion(
                announcement.version,
            )));
        }
        let deployment = self.parts.deployment.verifier;
        if announcement.settlement_chain != deployment.chain_id
            || announcement.verifier != Address::from(deployment.verifier)
        {
            return Err(invalid(AnnouncementCheckError::WrongDeployment));
        }
        let digest = announcement.digest();
        let gas_address = Signature::from_raw(announcement.submitter_signature.as_slice())
            .ok()
            .and_then(|signature| signature.recover_address_from_prehash(&digest).ok());
        if gas_address != Some(announcement.submitter) {
            return Err(invalid(AnnouncementCheckError::InvalidSubmitterSignature(
                announcement.submitter,
            )));
        }
        let not_resolvable = |error: &dyn std::fmt::Display| {
            invalid(AnnouncementCheckError::NotResolvable(error.to_string()))
        };
        let identifier_string: IdentifierString = announcement
            .identifier
            .parse()
            .map_err(|error| not_resolvable(&error))?;
        let key_state = match self.resolve(&identifier_string).await {
            Ok(key_state) => key_state,
            Err(error @ Error::KeyStates(_)) => return Err(error),
            Err(error) => return Err(not_resolvable(&error)),
        };
        if announcement.key_event_sequence_number != key_state.sequence_number {
            return Err(invalid(AnnouncementCheckError::StaleKeyEvent {
                announced: announcement.key_event_sequence_number,
                current: key_state.sequence_number,
            }));
        }
        let external_identity = &key_state.external_identity;
        if announcement.payload_keys != external_identity.grumpkin_public_keys() {
            return Err(invalid(AnnouncementCheckError::PayloadKeysMismatch));
        }
        anoma_account::verify_hash(
            &anoma_account::public_key(&external_identity.owner_key),
            digest,
            announcement.owner_signature.as_slice(),
        )
        .map_err(|_| invalid(AnnouncementCheckError::InvalidOwnerSignature))
    }

    /// The sequence number of the next announcement of the identity as a solver: 0 at first, then one more each time.
    /// The store keeps the last one, so the number grows after a restart and after an announcement that no pool took.
    pub fn next_announcement_sequence_number(&mut self, identity: u32) -> Result<u64, Error> {
        self.identity(identity)?;
        transact(&mut self.store, |tx| {
            let next = tx
                .announcement_sequence_number(identity)?
                .map_or(0, |last| last + 1);
            tx.set_announcement_sequence_number(identity, next)?;
            Ok(next)
        })
    }

    /// The latest announcement of each identifier in the pools. It leaves out an announcement whose identifier does
    /// not parse, because no choice can name it.
    async fn announced(&self) -> Result<Announced, Error> {
        let mut announcements = Vec::new();
        for pool in &self.parts.pools {
            announcements.extend(pool.announcements().await.map_err(Error::pool)?);
        }
        announcements.sort_by(|first, second| {
            second
                .sequence_number
                .cmp(&first.sequence_number)
                .then_with(|| first.to_json().cmp(&second.to_json()))
        });
        announcements.dedup();
        let mut announced = Announced::new();
        for announcement in announcements {
            let Ok(identifier_string) = announcement.identifier.parse::<IdentifierString>() else {
                continue;
            };
            let identifier = identifier_string.identifier;
            if let Some(Ok(_)) = announced.get(&identifier) {
                continue;
            }
            let checked = match self.check_announcement(&announcement).await {
                Ok(()) => Ok(announcement),
                Err(Error::InvalidAnnouncement { reason, .. }) => Err(reason),
                Err(error) => return Err(error),
            };
            // The reason of the announcement with the highest sequence number stays until a valid one comes.
            if checked.is_ok() || !announced.contains_key(&identifier) {
                announced.insert(identifier, checked);
            }
        }
        Ok(announced)
    }
}

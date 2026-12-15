//! The solver announcements of the wallet (research D8): the four checks of an announcement that a wallet reads, and
//! the sequence numbers of the announcements of a solver identity.

use std::collections::BTreeMap;

use alloy::primitives::{Address, Signature};
use anoma_intent_pool::{ANNOUNCEMENT_VERSION, IntentPool, SolverAnnouncement};

use crate::chain::ChainReader;
use crate::identity::{Identifier, IdentifierString};
use crate::resolver::KeyStateReader;
use crate::store::{StoreTx, WalletStore};
use crate::{Error, Wallet, transact};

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

/// The latest announcement of each identifier: the valid one with the highest sequence number, or the reason of the
/// announcement with the highest sequence number if none is valid.
type Announced = BTreeMap<Identifier, Result<SolverAnnouncement, AnnouncementCheckError>>;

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

//! The announcement of the solver (research D8): the identity, the payload keys of its current key event, the
//! deployment, the gas address, the logics and the minimum fees, signed by the owner key and by the gas key.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use alloy::primitives::FixedBytes;
use anoma_intent_pool::{ANNOUNCEMENT_VERSION, IntentPool, SolverAnnouncement};
use anoma_prover::root_proof_wrapper::RootProofWrapper;
use anoma_wallet::chain::ChainReader;
use anoma_wallet::resolver::KeyStateReader;
use anoma_wallet::store::WalletStore;

use crate::error::Error;
use crate::round::SolverService;
use crate::submitter::{SubmitterError, TransactionSubmitter};

/// What an announcement did. It holds no key, so it is the log line of the announcement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnnouncementReport {
    pub sequence_number: u64,
    /// The error of each pool that fails, with the index of the pool.
    pub pool_errors: Vec<(usize, String)>,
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
    /// Builds the announcement of the current key event of the identity, signs it with the owner key and the gas key,
    /// and puts it in each pool. An error of one pool does not stop the others.
    pub async fn announce(&mut self) -> Result<AnnouncementReport, Error> {
        let created_at = unix_now();
        // Also after an error, so that a run does not repeat a failed announcement at once.
        self.next_announcement = self
            .pools
            .iter()
            .map(|pool| pool.lifetime().as_secs())
            .min()
            .map(|lifetime| created_at + (lifetime / 2).max(1));
        let (current, _) = self.key_events()?;
        let logic_refs = self
            .solver()?
            .logic_keys(&self.prover)?
            .map(|key| key.hash)
            .to_vec();
        let identifier = self
            .wallet
            .identifier_string(self.identity)
            .await?
            .to_string();
        let deployment = self.wallet.parts().deployment.verifier;
        let sequence_number = self
            .wallet
            .next_announcement_sequence_number(self.identity)?;
        let mut announcement = SolverAnnouncement {
            version: ANNOUNCEMENT_VERSION,
            identifier,
            key_event_sequence_number: current.key_event.sequence_number,
            payload_keys: current
                .internal_identity
                .grumpkin_secret_keys()
                .public_keys(),
            settlement_chain: deployment.chain_id,
            verifier: deployment.verifier.into(),
            submitter: self.submitter.submitter(),
            logic_refs,
            minimum_fees: self.options.minimum_fees.clone(),
            sequence_number,
            created_at,
            owner_signature: FixedBytes::ZERO,
            submitter_signature: FixedBytes::ZERO,
        };
        let digest = announcement.digest();
        let owner_signature =
            anoma_account::sign_hash(current.internal_identity.owner_signing_key(), digest)
                .map_err(Error::OwnerSignature)?;
        announcement.owner_signature = FixedBytes::try_from(owner_signature.as_ref())
            .map_err(|_| Error::OwnerSignature(anoma_account::Error::InvalidSignature))?;
        announcement.submitter_signature =
            FixedBytes::from(self.submitter.sign_announcement(digest).await?.as_bytes());

        let mut report = AnnouncementReport {
            sequence_number,
            pool_errors: Vec::new(),
        };
        for (index, pool) in self.pools.iter_mut().enumerate() {
            if let Err(error) = pool.announce(&announcement).await {
                report.pool_errors.push((index, error.to_string()));
            }
        }
        Ok(report)
    }

    /// The time of the next announcement, in Unix seconds: half of the shortest pool lifetime, and at least one second,
    /// after the start of the last one. It is none before the first announcement, and with no pool.
    pub fn next_announcement(&self) -> Option<u64> {
        self.next_announcement
    }
}

impl fmt::Display for AnnouncementReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "announced sequence number {}",
            self.sequence_number
        )?;
        for (pool, error) in &self.pool_errors {
            write!(formatter, ", pool {pool} fails: {error}")?;
        }
        Ok(())
    }
}

/// The Unix time in seconds.
fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

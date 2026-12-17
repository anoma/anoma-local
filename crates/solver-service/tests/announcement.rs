//! The announcement of the solver (research D8), on the memory parts of the wallet, with pools in memory and the
//! memory submitter. The prover gives a verification key for each circuit and proves nothing.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use alloy::primitives::{Address, Signature};
use anoma_arm::Fr;
use anoma_intent_pool::{
    ANNOUNCEMENT_VERSION, IntentPool, MemoryIntentPool, MinimumFee, SolverAnnouncement,
    SubmissionType,
};
use anoma_prover::circuit_prover::{
    CircuitError, CircuitInputs, CircuitProver, Proof, Target, VerificationKey,
};
use anoma_solver::cp_sat::TIME_LIMIT;
use anoma_solver_service::round::{RoundOptions, SolverService};
use anoma_solver_service::submitter::{MemorySubmitter, TransactionSubmitter};
use anoma_wallet::chain::MemoryChainReader;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::resolver::MemoryKeyStateReader;
use anoma_wallet::store::{MemoryStore, SqlCipherStore, WalletStore};
use anoma_wallet::{SolverChoice, Wallet, WalletParts};
use anyhow::Context;
use common::{DEPLOYMENT, HOME, LIFETIME, MockWrapper, TestPool};

const SECRET: &[u8] = b"the store secret of the solver";

#[tokio::test]
async fn announce_puts_the_keys_of_the_current_key_event_the_deployment_and_the_gas_address_in_each_pool()
-> anyhow::Result<()> {
    let logic_refs = [anoma_token::CIRCUIT, anoma_intent::CIRCUIT].map(KeyProver::logic_ref);
    assert_ne!(
        logic_refs[0], logic_refs[1],
        "the key prover gives each logic another hash"
    );
    let phrase = RecoveryPhrase::generate();
    let mut setup = Setup::new(MemoryStore::default(), &phrase, 2).await?;
    let identity = setup.service.identity().await?;

    setup.service.announce().await?;

    let [first, second] = [setup.announcement(0).await?, setup.announcement(1).await?];
    assert_eq!(second, first, "each pool has the same announcement");
    assert_eq!(first.version, ANNOUNCEMENT_VERSION);
    assert_eq!(first.identifier, identity.identifier_string.to_string());
    assert_eq!(first.key_event_sequence_number, 0);
    assert_eq!(
        first.payload_keys,
        phrase
            .internal_identity(identity.index, 0)?
            .grumpkin_secret_keys()
            .public_keys()
    );
    assert_eq!(first.settlement_chain, DEPLOYMENT.verifier.chain_id);
    assert_eq!(first.verifier, Address::from(DEPLOYMENT.verifier.verifier));
    assert_eq!(first.submitter, setup.submitter.submitter());
    assert_eq!(first.logic_refs, logic_refs);
    assert_eq!(first.minimum_fees, minimum_fees());
    Ok(())
}

#[tokio::test]
async fn announce_signs_the_digest_with_the_owner_key_of_the_current_key_event_and_with_the_gas_key()
-> anyhow::Result<()> {
    let phrase = RecoveryPhrase::generate();
    let mut setup = Setup::new(MemoryStore::default(), &phrase, 1).await?;
    let index = setup.service.identity().await?.index;

    setup.service.announce().await?;

    let announcement = setup.announcement(0).await?;
    let digest = announcement.digest();
    let owner_key = anoma_account::public_key(
        phrase
            .internal_identity(index, 0)?
            .owner_signing_key()
            .verifying_key(),
    );
    anoma_account::verify_hash(&owner_key, digest, announcement.owner_signature.as_slice())
        .context("the owner signature")?;
    let gas_address = Signature::from_raw(announcement.submitter_signature.as_slice())?
        .recover_address_from_prehash(&digest)
        .context("the submitter signature")?;
    assert_eq!(gas_address, setup.submitter.submitter());
    Ok(())
}

#[tokio::test]
async fn announce_grows_the_sequence_number_with_each_announcement_and_after_a_restart()
-> anyhow::Result<()> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("wallet.db");
    let phrase = RecoveryPhrase::generate();
    let mut setup = Setup::new(SqlCipherStore::create(&path, SECRET)?, &phrase, 1).await?;

    let mut sequence_numbers = Vec::new();
    for _ in 0..2 {
        setup.service.announce().await?;
        sequence_numbers.push(setup.announcement(0).await?.sequence_number);
    }
    drop(setup);
    let mut restarted = Setup::reopen(&path, 1).await?;
    restarted.service.announce().await?;
    sequence_numbers.push(restarted.announcement(0).await?.sequence_number);

    let first = sequence_numbers[0];
    assert_eq!(sequence_numbers, [first, first + 1, first + 2]);
    Ok(())
}

#[tokio::test]
async fn announce_puts_the_announcement_in_the_other_pools_and_reports_a_pool_that_fails()
-> anyhow::Result<()> {
    let phrase = RecoveryPhrase::generate();
    let mut setup = Setup::new(MemoryStore::default(), &phrase, 2).await?;
    setup.pools[0].fails.store(true, Ordering::SeqCst);

    let report = setup.service.announce().await?;

    assert_eq!(report.pool_errors, [(0, "the test pool fails".to_owned())]);
    let announcement = setup.announcement(1).await?;
    assert_eq!(report.sequence_number, announcement.sequence_number);
    setup.pools[0].fails.store(false, Ordering::SeqCst);
    assert_eq!(setup.pools[0].announcements().await?, []);
    Ok(())
}

#[tokio::test]
async fn next_announcement_is_half_of_the_pool_lifetime_after_the_last_announcement()
-> anyhow::Result<()> {
    let phrase = RecoveryPhrase::generate();
    let mut setup = Setup::new(MemoryStore::default(), &phrase, 1).await?;
    assert_eq!(
        setup.service.next_announcement(),
        None,
        "no announcement is due before the first one"
    );

    setup.service.announce().await?;

    let created_at = setup.announcement(0).await?.created_at;
    assert_eq!(
        setup.service.next_announcement(),
        Some(created_at + LIFETIME.as_secs() / 2)
    );
    Ok(())
}

type TestService<S> = SolverService<
    S,
    MemoryKeyStateReader,
    MemoryChainReader,
    MemoryIntentPool,
    TestPool,
    MockWrapper,
    MemorySubmitter,
>;

/// The service on a wallet with identity 0 of a phrase, and the handles of its submitter and its pools.
struct Setup<S: WalletStore> {
    service: TestService<S>,
    submitter: MemorySubmitter,
    pools: Vec<TestPool>,
}

impl<S: WalletStore> Setup<S> {
    /// A service on a new wallet in the store, with the first identity of the phrase.
    async fn new(store: S, phrase: &RecoveryPhrase, pools: usize) -> anyhow::Result<Self> {
        let mut wallet = Wallet::create(store, parts()).await?;
        let identity = wallet.create_identity(phrase)?.index;
        Ok(Self::with_wallet(wallet, identity, pools))
    }

    fn with_wallet(
        wallet: Wallet<S, MemoryKeyStateReader, MemoryChainReader, MemoryIntentPool>,
        identity: u32,
        pools: usize,
    ) -> Self {
        let submitter = MemorySubmitter::new(wallet.parts().chain.clone());
        let pools: Vec<TestPool> = (0..pools).map(|_| TestPool::default()).collect();
        let options = RoundOptions {
            minimum_fees: minimum_fees(),
            open: false,
            max_submission_bytes: usize::MAX,
            max_submissions: usize::MAX,
            matcher_time_limit: TIME_LIMIT,
        };
        Self {
            service: SolverService::new(
                wallet,
                identity,
                pools.clone(),
                MockWrapper,
                submitter.clone(),
                options,
            ),
            submitter,
            pools,
        }
    }

    /// The only announcement of the pool.
    async fn announcement(&self, pool: usize) -> anyhow::Result<SolverAnnouncement> {
        let mut announcements = self.pools[pool].announcements().await?;
        anyhow::ensure!(
            announcements.len() == 1,
            "pool {pool} has {} announcements",
            announcements.len()
        );
        Ok(announcements.remove(0))
    }
}

impl Setup<SqlCipherStore> {
    /// A service on the wallet of the store file, with new pools and a new submitter.
    async fn reopen(path: &Path, pools: usize) -> anyhow::Result<Self> {
        let mut wallet = Wallet::open(SqlCipherStore::open(path, SECRET)?, parts()).await?;
        let identity = wallet
            .identities()?
            .first()
            .context("the store has an identity")?
            .index;
        Ok(Self::with_wallet(wallet, identity, pools))
    }
}

fn parts() -> WalletParts<MemoryKeyStateReader, MemoryChainReader, MemoryIntentPool> {
    WalletParts {
        key_states: MemoryKeyStateReader::new(HOME.chain_id),
        chain: MemoryChainReader::new(DEPLOYMENT.verifier.chain_id),
        pools: Vec::new(),
        prover: Arc::new(KeyProver),
        home: HOME,
        deployment: DEPLOYMENT,
        move_solvers: SolverChoice::default(),
    }
}

/// The minimum fees of the service: one of each type of submission.
fn minimum_fees() -> Vec<MinimumFee> {
    [SubmissionType::Intent, SubmissionType::Fee]
        .into_iter()
        .zip(1u128..)
        .map(|(submission_type, quantity)| MinimumFee {
            submission_type,
            logic_ref: KeyProver::logic_ref(anoma_token::CIRCUIT),
            label_ref: Fr::from(7u64),
            quantity,
        })
        .collect()
}

/// Gives a verification key for each circuit, whose hash is the length of the circuit name, and proves nothing.
struct KeyProver;

impl KeyProver {
    fn logic_ref(circuit: &str) -> Fr {
        Fr::from(circuit.len() as u64)
    }
}

impl CircuitProver for KeyProver {
    fn verification_key(&self, circuit: &str) -> Result<VerificationKey, CircuitError> {
        Ok(VerificationKey {
            fields: Vec::new(),
            hash: Self::logic_ref(circuit),
        })
    }

    fn prove(
        &self,
        circuit: &str,
        _inputs: &CircuitInputs,
        _target: Target,
    ) -> Result<Proof, CircuitError> {
        Err(CircuitError::Rejected {
            circuit: circuit.to_owned(),
            reason: "the key prover proves nothing".to_owned(),
        })
    }

    fn verify(
        &self,
        circuit: &str,
        _key: &VerificationKey,
        _proof: &[Fr],
        _public_inputs: &[Fr],
        _target: Target,
    ) -> Result<(), CircuitError> {
        Err(CircuitError::Rejected {
            circuit: circuit.to_owned(),
            reason: "the key prover verifies no proof".to_owned(),
        })
    }
}

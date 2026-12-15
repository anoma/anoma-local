//! The rounds of the solver service (research D6), on the memory parts of the wallet, with pools in memory and the
//! memory submitter. The intents have real proofs. The wrap of the root proof is a mock, because the memory submitter
//! checks no proof. Behind `slow-tests`: it needs nargo and bb.

#![cfg(feature = "slow-tests")]

use std::convert::Infallible;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use alloy::primitives::{Bytes, address};
use anoma_arm::Fr;
use anoma_bindings::deployments::{Deployment, HomeDeployment};
use anoma_discovery::{GrumpkinPublicKeys, GrumpkinSecretKeys};
use anoma_integration_test::fixtures::{self, Party, belt, token};
use anoma_intent_pool::{
    IntentPool, MemoryIntentPool, MemorySubmissionId, MinimumFee, PooledSubmission, Receipt,
    SolverAnnouncement, Submission, SubmissionType,
};
use anoma_prover::circuit_prover::{
    CircuitError, CircuitInputs, CircuitProver, Proof, Target, VerificationKey,
};
use anoma_prover::root_proof_wrapper::{RootProofWrapper, TransactionProof};
use anoma_solver_service::round::{NotSent, RoundOptions, SolverService};
use anoma_solver_service::submitter::{MemorySubmitter, Revert};
use anoma_wallet::chain::{ExecutedAction, MemoryChainReader};
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::resolver::MemoryKeyStateReader;
use anoma_wallet::store::MemoryStore;
use anoma_wallet::{SolverChoice, Wallet, WalletParts};
use anyhow::Context;

const HOME: HomeDeployment = HomeDeployment {
    chain_id: 31_337,
    factory: address!("0x5615dEB798BB3E4dFa0139dFa1b3D433Cc23b72f"),
    implementation: address!("0x104fBc016F4bb334D775a19E8A6510109AC63E00"),
};

const DEPLOYMENT: Deployment = Deployment {
    verifier: anoma_arm::digest::Deployment {
        chain_id: 10,
        verifier: [1; 20],
    },
    deployment_block: 0,
};

/// The lifetime of the pools, longer than each test.
const LIFETIME: Duration = Duration::from_secs(3600);

/// The largest blob and the most submissions of the tests that do not test the limits.
const NO_LIMIT: usize = usize::MAX;

#[tokio::test(flavor = "multi_thread")]
async fn round_reads_no_blob_above_the_largest_size_and_no_more_than_the_largest_number()
-> anyhow::Result<()> {
    let keys = Keys::new()?;
    let swap = Swap::new(&keys.public)?;
    let smallest = [&swap.alice, &swap.bob]
        .map(|submission| submission.to_blob().len())
        .into_iter()
        .min()
        .context("the swap has two submissions")?;

    let mut setup = Setup::new(&keys, 1, smallest - 1, NO_LIMIT).await?;
    setup.submit(0, &[&swap.alice, &swap.bob]).await?;
    let report = setup.service.round().await?;
    assert_eq!(
        (report.listed, report.too_large, report.read, report.filled),
        (2, 2, 0, 0)
    );
    assert_eq!(
        setup.prover.verifications(),
        0,
        "the round checks no blob above the largest size"
    );

    let mut setup = Setup::new(&keys, 1, NO_LIMIT, 1).await?;
    setup.submit(0, &[&swap.alice, &swap.bob]).await?;
    let report = setup.service.round().await?;
    assert_eq!(
        (report.listed, report.over_limit, report.read, report.filled),
        (2, 1, 1, 0)
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn round_fills_each_blob_hash_of_the_pools_once_and_verifies_each_submission_one_time()
-> anyhow::Result<()> {
    let keys = Keys::new()?;
    let swap = Swap::new(&keys.public)?;
    let mut setup = Setup::new(&keys, 3, NO_LIMIT, NO_LIMIT).await?;
    setup.pools[2].fails.store(true, Ordering::SeqCst);
    let mut reports = Vec::new();

    setup.submit(0, &[&swap.alice]).await?;
    let report = setup.service.round().await?;
    assert_eq!(
        (report.listed, report.read, report.filled, report.sent),
        (1, 1, 0, None)
    );
    assert_eq!(
        report.pool_errors,
        [(2, "the test pool fails".to_owned())],
        "an error of one pool does not stop the round"
    );
    let alice_verifications = setup.prover.verifications();
    assert!(alice_verifications > 0);
    reports.push(report);

    setup.submit(0, &[&swap.bob]).await?;
    setup.submit(1, &[&swap.alice, &swap.bob]).await?;
    let report = setup.service.round().await?;
    assert_eq!(
        (report.listed, report.copies, report.read, report.filled),
        (4, 2, 2, 2)
    );
    let hash = report.sent.context("the round sends the transaction")?;
    assert_eq!(setup.submitter.sent().len(), 1);
    assert_eq!(
        swap.alice.actions.len(),
        swap.bob.actions.len(),
        "the submissions of Alice and Bob have the same number of proofs"
    );
    assert_eq!(
        setup.prover.verifications(),
        2 * alice_verifications,
        "the second round verifies the submission of Bob and not the one of Alice"
    );
    reports.push(report);

    let report = setup.service.round().await?;
    assert!(report.solved, "the transaction put new nullifiers on chain");
    assert_eq!(report.skipped.get("spent"), Some(&2));
    assert_eq!((report.filled, report.sent), (0, None));
    reports.push(report);

    let report = setup.service.round().await?;
    assert!(
        !report.solved,
        "a round with no new submission and no new nullifier solves nothing"
    );
    reports.push(report);

    for report in &reports {
        let line = report.to_string();
        let without_hash = line.replace(&hash.to_string(), "");
        assert!(
            !has_hex_word(&without_hash),
            "the log line of a round holds no payload, key or token: {line}"
        );
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn round_sends_nothing_if_a_nullifier_is_on_chain_at_the_second_scan() -> anyhow::Result<()> {
    let keys = Keys::new()?;
    let swap = Swap::new(&keys.public)?;
    let mut setup = Setup::new(&keys, 1, NO_LIMIT, NO_LIMIT).await?;
    setup.submit(0, &[&swap.alice, &swap.bob]).await?;
    let nullifier = swap.alice.actions[0]
        .action
        .nullifiers()
        .next()
        .context("the action of Alice consumes her apples")?;
    let chain = setup.chain.clone();
    setup.prover.before_step(move || {
        chain.push_block(
            vec![ExecutedAction {
                block: 0,
                nullifiers: vec![nullifier],
                commitments: Vec::new(),
            }],
            Vec::new(),
        );
    });

    let report = setup.service.round().await?;

    assert_eq!(report.filled, 2);
    assert_eq!(report.not_sent, Some(NotSent::Spent));
    assert_eq!(setup.submitter.sent(), []);
    let report = setup.service.round().await?;
    assert_eq!(report.skipped.get("spent"), Some(&1));
    assert_eq!(report.filled, 0);
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn round_sends_nothing_if_the_estimate_reverts() -> anyhow::Result<()> {
    let keys = Keys::new()?;
    let swap = Swap::new(&keys.public)?;
    let mut setup = Setup::new(&keys, 1, NO_LIMIT, NO_LIMIT).await?;
    setup.submit(0, &[&swap.alice, &swap.bob]).await?;
    let revert = Revert::Other(Bytes::from_static(b"the test reverts"));
    setup.submitter.set_revert(Some(revert.clone()));

    let report = setup.service.round().await?;

    assert_eq!(report.filled, 2);
    assert_eq!(report.not_sent, Some(NotSent::Reverts(revert)));
    assert_eq!(setup.submitter.sent(), []);
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn round_uses_no_nullifier_in_flight_until_its_transaction_is_in_a_block_or_unknown()
-> anyhow::Result<()> {
    let keys = Keys::new()?;
    let swap = Swap::new(&keys.public)?;
    let mut setup = Setup::new(&keys, 1, NO_LIMIT, NO_LIMIT).await?;
    setup.submit(0, &[&swap.alice, &swap.bob]).await?;
    setup.submitter.hold(true);

    let first = setup
        .service
        .round()
        .await?
        .sent
        .context("the first send")?;
    assert_eq!(setup.service.in_flight(), [first]);

    let report = setup.service.round().await?;
    assert_eq!(report.skipped.get("spent"), Some(&2));
    assert_eq!(report.sent, None);
    assert_eq!(setup.service.in_flight(), [first]);

    setup.submitter.drop_pending();
    let second =
        setup.service.round().await?.sent.context(
            "the round fills the submissions again once the first transaction is unknown",
        )?;
    assert_ne!(second, first);
    assert_eq!(setup.service.in_flight(), [second]);

    setup.submitter.mine().await?;
    let report = setup.service.round().await?;
    assert!(setup.service.in_flight().is_empty());
    assert_eq!(report.skipped.get("spent"), Some(&2));
    assert_eq!(report.sent, None);
    Ok(())
}

/// The keys of the identity 0 of a phrase, which the wallet of the solver creates.
struct Keys {
    phrase: RecoveryPhrase,
    public: GrumpkinPublicKeys,
}

impl Keys {
    fn new() -> anyhow::Result<Self> {
        let phrase = RecoveryPhrase::generate();
        let public = phrase
            .internal_identity(0, 0)?
            .grumpkin_secret_keys()
            .public_keys();
        Ok(Self { phrase, public })
    }
}

/// Two intents that balance together, with payloads for the keys of the solver: Alice gives 4 apples for 3 bananas,
/// and Bob gives 3 bananas for 4 apples.
struct Swap {
    alice: Submission,
    bob: Submission,
}

impl Swap {
    fn new(solver: &GrumpkinPublicKeys) -> anyhow::Result<Self> {
        let [alice, bob] = [1u64, 2].map(Party::new);
        let [apple, banana] = issuers();
        let (apples, bananas) = (4, 3);
        let mints = [
            fixtures::mint(&apple, token(&apple, apples, &alice, 11)?, 21)?,
            fixtures::mint(&banana, token(&banana, bananas, &bob, 12)?, 22)?,
        ];
        let belt = belt(&mints)?;
        let propose = |index: usize, owner: &Party, want: (&Party, u128), seed: u64| {
            fixtures::propose(
                fixtures::first_created(&mints[index])?,
                owner,
                belt.path(index)?,
                fixtures::terms(want.0, want.1, owner, seed)?,
                None,
                GrumpkinSecretKeys::random().public_keys(),
                solver,
                seed,
            )
        };
        Ok(Self {
            alice: Submission::new(propose(0, &alice, (&banana, bananas), 101)?),
            bob: Submission::new(propose(1, &bob, (&apple, apples), 102)?),
        })
    }
}

/// The issuers of apples and bananas.
fn issuers() -> [Party; 2] {
    [1001, 1002].map(Party::new)
}

type TestService = SolverService<
    MemoryStore,
    MemoryKeyStateReader,
    MemoryChainReader,
    MemoryIntentPool,
    TestPool,
    MockWrapper,
    MemorySubmitter,
>;

/// The service on a new wallet with the identity of `keys`, and the handles of its parts.
struct Setup {
    service: TestService,
    prover: Arc<CountingProver>,
    chain: MemoryChainReader,
    submitter: MemorySubmitter,
    pools: Vec<TestPool>,
}

impl Setup {
    async fn new(
        keys: &Keys,
        pools: usize,
        max_submission_bytes: usize,
        max_submissions: usize,
    ) -> anyhow::Result<Self> {
        let prover = Arc::new(CountingProver::default());
        let chain = MemoryChainReader::new(DEPLOYMENT.verifier.chain_id);
        let parts = WalletParts {
            key_states: MemoryKeyStateReader::new(HOME.chain_id),
            chain: chain.clone(),
            pools: Vec::<MemoryIntentPool>::new(),
            prover: prover.clone(),
            home: HOME,
            deployment: DEPLOYMENT,
            move_solvers: SolverChoice::default(),
        };
        let mut wallet = Wallet::create(MemoryStore::default(), parts).await?;
        let identity = wallet.create_identity(&keys.phrase)?.index;
        let submitter = MemorySubmitter::new(chain.clone());
        let pools: Vec<TestPool> = (0..pools).map(|_| TestPool::default()).collect();
        let mut minimum_fees = Vec::new();
        for issuer in issuers() {
            minimum_fees.push(MinimumFee {
                submission_type: SubmissionType::Intent,
                logic_ref: fixtures::token_logic_ref()?,
                label_ref: issuer.key_hash(),
                quantity: 0,
            });
        }
        let options = RoundOptions {
            minimum_fees,
            open: false,
            max_submission_bytes,
            max_submissions,
        };
        Ok(Self {
            service: SolverService::new(
                wallet,
                identity,
                pools.clone(),
                MockWrapper,
                submitter.clone(),
                options,
            ),
            prover,
            chain,
            submitter,
            pools,
        })
    }

    async fn submit(&mut self, pool: usize, submissions: &[&Submission]) -> anyhow::Result<()> {
        for submission in submissions {
            self.pools[pool].submit(submission).await?;
        }
        Ok(())
    }
}

/// Whether the text has a run of 64 hex digits, as a key, a token, a hash or a field element has.
fn has_hex_word(text: &str) -> bool {
    text.split(|character: char| !character.is_ascii_hexdigit())
        .any(|word| word.len() >= 64)
}

/// Proves and verifies with the circuit prover of the fixtures. It counts the verifications, and calls a hook before
/// the first step proof, which comes after the solver has checked and filled the submissions.
#[derive(Default)]
struct CountingProver {
    verifications: AtomicUsize,
    before_step: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl CountingProver {
    fn verifications(&self) -> usize {
        self.verifications.load(Ordering::SeqCst)
    }

    fn before_step(&self, hook: impl FnOnce() + Send + 'static) {
        *self.hook() = Some(Box::new(hook));
    }

    fn hook(&self) -> MutexGuard<'_, Option<Box<dyn FnOnce() + Send>>> {
        self.before_step
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl CircuitProver for CountingProver {
    fn verification_key(&self, circuit: &str) -> Result<VerificationKey, CircuitError> {
        fixtures::circuit_prover().verification_key(circuit)
    }

    fn prove(
        &self,
        circuit: &str,
        inputs: &CircuitInputs,
        target: Target,
    ) -> Result<Proof, CircuitError> {
        if target == Target::Step
            && let Some(hook) = self.hook().take()
        {
            hook();
        }
        fixtures::circuit_prover().prove(circuit, inputs, target)
    }

    fn verify(
        &self,
        circuit: &str,
        key: &VerificationKey,
        proof: &[Fr],
        public_inputs: &[Fr],
        target: Target,
    ) -> Result<(), CircuitError> {
        self.verifications.fetch_add(1, Ordering::SeqCst);
        fixtures::circuit_prover().verify(circuit, key, proof, public_inputs, target)
    }
}

/// Gives the public inputs of the root proof with an empty proof, which the memory submitter does not check.
struct MockWrapper;

impl RootProofWrapper for MockWrapper {
    type Error = Infallible;

    fn wrap(&self, root_proof: &Proof) -> Result<TransactionProof, Infallible> {
        Ok(TransactionProof {
            bytes: Vec::new(),
            public_inputs: root_proof.public_inputs.clone(),
        })
    }
}

/// A pool in memory that the test and the service share. It fails while `fails` is set.
#[derive(Clone)]
struct TestPool {
    pool: Arc<Mutex<MemoryIntentPool>>,
    fails: Arc<AtomicBool>,
}

impl Default for TestPool {
    fn default() -> Self {
        Self {
            pool: Arc::new(Mutex::new(MemoryIntentPool::new(LIFETIME))),
            fails: Arc::default(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("the test pool fails")]
struct PoolFails;

impl TestPool {
    /// A copy of the pool, so that no lock is held across an await.
    fn copy(&self) -> Result<MemoryIntentPool, PoolFails> {
        if self.fails.load(Ordering::SeqCst) {
            return Err(PoolFails);
        }
        Ok(self
            .pool
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone())
    }

    fn replace(&self, pool: MemoryIntentPool) {
        *self.pool.lock().unwrap_or_else(PoisonError::into_inner) = pool;
    }
}

impl IntentPool for TestPool {
    type SubmissionId = MemorySubmissionId;
    type Error = PoolFails;

    fn lifetime(&self) -> Duration {
        LIFETIME
    }

    fn id_to_bytes(id: &MemorySubmissionId) -> Vec<u8> {
        MemoryIntentPool::id_to_bytes(id)
    }

    fn id_from_bytes(bytes: &[u8]) -> Option<MemorySubmissionId> {
        MemoryIntentPool::id_from_bytes(bytes)
    }

    async fn submit(
        &mut self,
        submission: &Submission,
    ) -> Result<Receipt<MemorySubmissionId>, PoolFails> {
        let mut pool = self.copy()?;
        let Ok(receipt) = pool.submit(submission).await;
        self.replace(pool);
        Ok(receipt)
    }

    async fn submissions(&self) -> Result<Vec<PooledSubmission<MemorySubmissionId>>, PoolFails> {
        let Ok(submissions) = self.copy()?.submissions().await;
        Ok(submissions)
    }

    async fn withdraw(&mut self, receipt: &Receipt<MemorySubmissionId>) -> Result<(), PoolFails> {
        let mut pool = self.copy()?;
        let Ok(()) = pool.withdraw(receipt).await;
        self.replace(pool);
        Ok(())
    }

    async fn announce(&mut self, announcement: &SolverAnnouncement) -> Result<(), PoolFails> {
        let mut pool = self.copy()?;
        let Ok(()) = pool.announce(announcement).await;
        self.replace(pool);
        Ok(())
    }

    async fn announcements(&self) -> Result<Vec<SolverAnnouncement>, PoolFails> {
        let Ok(announcements) = self.copy()?.announcements().await;
        Ok(announcements)
    }
}

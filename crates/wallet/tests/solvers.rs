//! The solver announcements of the wallet (research D8), with the memory implementations: the four checks of each
//! announcement, the latest valid announcement of each identifier, and the sequence numbers of the solver side.

mod common;

use std::convert::Infallible;
use std::sync::{Arc, Mutex, PoisonError};

use alloy::primitives::Address;
use alloy::signers::SignerSync;
use alloy::signers::local::PrivateKeySigner;
use anoma_arm::Fr;
use anoma_arm::resource::Resource;
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinPublicKeys, GrumpkinSecretKeys};
use anoma_intent_pool::{
    ANNOUNCEMENT_VERSION, IntentPool, MemoryIntentPool, MinimumFee, SolverAnnouncement,
    SubmissionType,
};
use anoma_wallet::chain::MemoryChainReader;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::{Identifier, IdentifierString, SignedKeyEvent};
use anoma_wallet::intents::Tokens;
use anoma_wallet::resolver::{KeyStateReader, MemoryKeyStateReader};
use anoma_wallet::solvers::{AnnouncementCheckError, FeeWarning, SolverRecord, SolverSubmission};
use anoma_wallet::store::{
    Carried, MemoryStore, Settlement, StoreTx, SubmissionRecord, SubmissionState, WalletStore,
};
use anoma_wallet::submit::{KeyEventSubmitter, MemoryKeyEventSubmitter};
use anoma_wallet::testing::{SuiteError, TestSolver};
use anoma_wallet::{Error, SolverChoice, SolverRef, TokenKind, Wallet, WalletParts};
use anyhow::Context;
use common::{DEPLOYMENT, HOME, RecordingProver};

#[tokio::test]
async fn check_announcement_accepts_an_announcement_of_the_current_key_event()
-> Result<(), SuiteError> {
    let solver = solver()?;
    let wallet = wallet(Vec::new()).await?;

    wallet
        .check_announcement(&solver.announcement(&DEPLOYMENT, 0, 1)?)
        .await?;

    rotate(&wallet, &solver).await?;
    wallet
        .check_announcement(&solver.announcement(&DEPLOYMENT, 1, 2)?)
        .await
        .context("an announcement of the key event after a rotation")?;
    Ok(())
}

#[tokio::test]
async fn check_announcement_gives_the_error_of_each_failed_check() -> Result<(), SuiteError> {
    let solver = solver()?;
    let wallet = wallet(Vec::new()).await?;
    let valid = solver.announcement(&DEPLOYMENT, 0, 1)?;
    wallet
        .check_announcement(&valid)
        .await
        .context("the unchanged announcement")?;

    let signed =
        |change: &dyn Fn(&mut SolverAnnouncement)| -> Result<SolverAnnouncement, SuiteError> {
            let mut announcement = valid.clone();
            change(&mut announcement);
            solver.sign(&mut announcement, 0)?;
            Ok(announcement)
        };
    let mut other_gas_key = valid.clone();
    other_gas_key.submitter_signature = PrivateKeySigner::random()
        .sign_hash_sync(&valid.digest())?
        .as_bytes()
        .into();
    let mut changed_owner_signature = valid.clone();
    changed_owner_signature.owner_signature[0] ^= 0xff;
    let mut other_owner_key = valid.clone();
    solver.sign(&mut other_owner_key, 1)?;
    other_owner_key.submitter_signature = valid.submitter_signature;
    let no_inception = IdentifierString {
        inception: None,
        ..solver.identifier_string()?
    };
    let cases = [
        (
            "another version",
            signed(&|announcement| announcement.version = ANNOUNCEMENT_VERSION + 1)?,
            AnnouncementCheckError::UnsupportedVersion(ANNOUNCEMENT_VERSION + 1),
        ),
        (
            "another settlement chain",
            signed(&|announcement| announcement.settlement_chain += 1)?,
            AnnouncementCheckError::WrongDeployment,
        ),
        (
            "another verifier",
            signed(&|announcement| announcement.verifier = Address::repeat_byte(0x77))?,
            AnnouncementCheckError::WrongDeployment,
        ),
        (
            "a submitter signature of another gas key",
            other_gas_key,
            AnnouncementCheckError::InvalidSubmitterSignature(valid.submitter),
        ),
        (
            "an identifier with no inception and no account",
            signed(&|announcement| announcement.identifier = no_inception.to_string())?,
            AnnouncementCheckError::NotResolvable(
                Error::NotResolvable {
                    identifier: no_inception.identifier,
                }
                .to_string(),
            ),
        ),
        (
            "other payload keys",
            signed(&|announcement| {
                announcement.payload_keys = GrumpkinSecretKeys::random().public_keys();
            })?,
            AnnouncementCheckError::PayloadKeysMismatch,
        ),
        (
            "a changed owner signature",
            changed_owner_signature,
            AnnouncementCheckError::InvalidOwnerSignature,
        ),
        (
            "an owner signature of another key event",
            other_owner_key,
            AnnouncementCheckError::InvalidOwnerSignature,
        ),
    ];
    for (name, announcement, expected) in cases {
        let result = wallet.check_announcement(&announcement).await;
        assert!(
            matches!(
                &result,
                Err(Error::InvalidAnnouncement { identifier, reason })
                    if *identifier == announcement.identifier && *reason == expected
            ),
            "{name}: {result:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn check_announcement_gives_stale_key_event_for_a_key_event_before_the_current_one()
-> Result<(), SuiteError> {
    let solver = solver()?;
    let wallet = wallet(Vec::new()).await?;
    let announcement = solver.announcement(&DEPLOYMENT, 0, 1)?;

    rotate(&wallet, &solver).await?;

    let result = wallet.check_announcement(&announcement).await;
    assert!(
        matches!(
            result,
            Err(Error::InvalidAnnouncement {
                reason: AnnouncementCheckError::StaleKeyEvent {
                    announced: 0,
                    current: 1
                },
                ..
            })
        ),
        "{result:?}"
    );
    Ok(())
}

#[tokio::test]
async fn solvers_gives_the_valid_announcement_with_the_highest_sequence_number_of_each_identifier()
-> Result<(), SuiteError> {
    let [first, second] = [solver()?, solver()?];
    let mut forged = first.announcement(&DEPLOYMENT, 0, 9)?;
    forged.owner_signature[0] ^= 0xff;
    // A memory pool keeps the last announcement of each identifier, so each announcement of `first` has a pool.
    let mut pools = [pool(), pool(), pool()];
    for (pool, announcement) in [
        (0, first.announcement(&DEPLOYMENT, 0, 1)?),
        (1, first.announcement(&DEPLOYMENT, 0, 2)?),
        (2, forged),
        (0, second.announcement(&DEPLOYMENT, 0, 5)?),
        (1, second.announcement(&DEPLOYMENT, 0, 5)?),
    ] {
        pools[pool].announce(&announcement).await?;
    }
    let wallet = wallet(Vec::from(pools)).await?;

    let mut solvers = wallet.solvers().await?;

    solvers.sort_by_key(|announcement| announcement.sequence_number);
    assert_eq!(
        solvers,
        [
            first.announcement(&DEPLOYMENT, 0, 2)?,
            second.announcement(&DEPLOYMENT, 0, 5)?
        ],
        "the forged announcement with a higher sequence number does not win, and a copy in two pools counts once"
    );
    Ok(())
}

#[tokio::test]
async fn solvers_leaves_out_an_identifier_whose_announcements_are_all_stale()
-> Result<(), SuiteError> {
    let solver = solver()?;
    let mut pool = pool();
    pool.announce(&solver.announcement(&DEPLOYMENT, 0, 1)?)
        .await?;
    let wallet = wallet(vec![pool]).await?;
    assert_eq!(
        wallet.solvers().await?.len(),
        1,
        "the announcement is valid before the rotation"
    );

    rotate(&wallet, &solver).await?;

    assert_eq!(wallet.solvers().await?, []);
    Ok(())
}

#[tokio::test]
async fn payload_keys_gives_the_announced_keys_of_a_solver_chosen_by_its_identifier_string()
-> Result<(), SuiteError> {
    let solver = solver()?;
    let mut pool = pool();
    pool.announce(&solver.announcement(&DEPLOYMENT, 0, 1)?)
        .await?;
    let wallet = wallet(vec![pool]).await?;
    let without_inception = IdentifierString {
        inception: None,
        ..solver.identifier_string()?
    };
    let other = GrumpkinSecretKeys::random().public_keys();
    let choice = SolverChoice {
        solvers: vec![
            SolverRef::Identifier(without_inception),
            SolverRef::Keys(other),
        ],
        open: true,
    };

    let keys = wallet.payload_keys(&choice).await?;

    assert_eq!(
        keys,
        [
            solver
                .identity
                .internal_identity(0)?
                .grumpkin_secret_keys()
                .public_keys(),
            other,
            GrumpkinPublicKeys::open()
        ]
    );
    Ok(())
}

#[tokio::test]
async fn payload_keys_gives_unknown_solver_for_an_identifier_with_no_valid_announcement()
-> Result<(), SuiteError> {
    let solver = solver()?;
    let wallet = wallet(vec![pool()]).await?;
    let named = solver.identifier_string()?;

    let result = wallet.payload_keys(&by_identifier(&named)).await;

    assert!(
        matches!(&result, Err(Error::UnknownSolver { identifier }) if *identifier == named.to_string()),
        "{result:?}"
    );
    Ok(())
}

#[tokio::test]
async fn payload_keys_gives_the_reason_of_a_named_solver_whose_latest_announcement_fails_a_check()
-> Result<(), SuiteError> {
    let solver = solver()?;
    let mut pool = pool();
    pool.announce(&solver.announcement(&DEPLOYMENT, 0, 1)?)
        .await?;
    let wallet = wallet(vec![pool]).await?;
    rotate(&wallet, &solver).await?;

    let result = wallet
        .payload_keys(&by_identifier(&solver.identifier_string()?))
        .await;

    assert!(
        matches!(
            result,
            Err(Error::InvalidAnnouncement {
                reason: AnnouncementCheckError::StaleKeyEvent {
                    announced: 0,
                    current: 1
                },
                ..
            })
        ),
        "{result:?}"
    );
    Ok(())
}

#[tokio::test]
async fn payload_keys_reads_the_key_state_of_each_announced_identifier_for_a_choice_by_identifier()
-> Result<(), SuiteError> {
    let [first, second] = [solver()?, solver()?];
    let mut pool = pool();
    for solver in [&first, &second] {
        pool.announce(&solver.announcement(&DEPLOYMENT, 0, 1)?)
            .await?;
    }
    let key_states = RecordingKeyStates {
        reader: MemoryKeyStateReader::new(HOME.chain_id),
        read: Arc::default(),
    };
    let parts = WalletParts {
        key_states: key_states.clone(),
        chain: MemoryChainReader::new(DEPLOYMENT.verifier.chain_id),
        pools: vec![pool],
        prover: Arc::new(RecordingProver::default()),
        home: HOME,
        deployment: DEPLOYMENT,
        move_solvers: SolverChoice::default(),
    };
    let wallet = Wallet::create(MemoryStore::default(), parts).await?;

    wallet
        .payload_keys(&SolverChoice::keys(
            GrumpkinSecretKeys::random().public_keys(),
        ))
        .await?;
    assert_eq!(
        key_states.read(),
        [],
        "a choice by payload keys reads no key state"
    );
    wallet
        .payload_keys(&by_identifier(&first.identifier_string()?))
        .await?;

    let mut expected = [first.identity.identifier, second.identity.identifier];
    expected.sort();
    assert_eq!(
        key_states.read(),
        expected,
        "the home chain does not learn which solver the user chooses"
    );
    Ok(())
}

#[tokio::test]
async fn create_intent_encrypts_the_payload_to_a_solver_chosen_by_its_identifier_and_keeps_the_identifier()
-> Result<(), SuiteError> {
    let solver = solver()?;
    let mut pool = pool();
    pool.announce(&solver.announcement(&DEPLOYMENT, 0, 1)?)
        .await?;
    let mut wallet = funded_wallet(vec![pool]).await?;
    let choice = by_identifier(&solver.identifier_string()?);

    let created = wallet
        .create_intent(0, apples(OFFER), apples(1), None, None, &choice)
        .await?;

    let record = wallet
        .submissions()?
        .into_iter()
        .find(|record| record.blob_hash == created.submission.blob_hash)
        .context("the wallet keeps a record of the submission")?;
    assert_eq!(record.solvers, choice.solvers);
    let pooled = wallet.parts().pools[0].submissions().await?;
    let keys = solver.identity.internal_identity(0)?.grumpkin_secret_keys();
    let readable = pooled[0]
        .submission
        .actions
        .iter()
        .flat_map(|proved| &proved.action.resources)
        .filter(|resource| !resource.is_consumed)
        .filter(|resource| {
            GrumpkinDiscovery
                .discover(&resource.app_data, &keys)
                .is_some()
        })
        .count();
    assert_eq!(readable, 1, "the announced keys read the intent payload");
    Ok(())
}

#[tokio::test]
async fn fee_warnings_names_each_chosen_solver_whose_minimum_fee_is_above_the_fee_or_that_has_none()
-> Result<(), SuiteError> {
    let ten = solver_with(vec![fee_minimum(10)])?;
    let five = solver_with(vec![fee_minimum(5)])?;
    let none = solver_with(Vec::new())?;
    let mut pool = pool();
    for solver in [&ten, &five, &none] {
        pool.announce(&solver.announcement(&DEPLOYMENT, 0, 1)?)
            .await?;
    }
    let wallet = wallet(vec![pool]).await?;
    let mut solvers = Vec::new();
    for solver in [&ten, &five, &none] {
        solvers.push(SolverRef::Identifier(solver.identifier_string()?));
    }
    solvers.push(SolverRef::Keys(GrumpkinSecretKeys::random().public_keys()));
    let choice = SolverChoice {
        solvers,
        open: false,
    };
    let warning = |solver: &TestSolver, minimum| -> Result<FeeWarning, SuiteError> {
        Ok(FeeWarning {
            solver: solver.identifier_string()?,
            minimum,
        })
    };

    let cases = [
        (
            SubmissionType::Fee,
            7,
            vec![warning(&ten, Some(10))?, warning(&none, None)?],
        ),
        (SubmissionType::Fee, 10, vec![warning(&none, None)?]),
        (
            SubmissionType::Intent,
            10,
            vec![
                warning(&ten, None)?,
                warning(&five, None)?,
                warning(&none, None)?,
            ],
        ),
    ];
    for (submission_type, quantity, expected) in cases {
        assert_eq!(
            wallet
                .fee_warnings(&choice, submission_type, apples(quantity))
                .await?,
            expected,
            "{submission_type:?} with a fee of {quantity}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn solver_records_gives_the_submissions_of_each_chosen_solver_with_their_states_and_times_to_settle()
-> Result<(), SuiteError> {
    let named = solver()?.identifier_string()?;
    let named_without_inception = IdentifierString {
        inception: None,
        ..named.clone()
    };
    let by_keys = SolverRef::Keys(GrumpkinSecretKeys::random().public_keys());
    let created_at = 1_000;
    let time_to_settle = 50;
    let record = |byte: u8, solvers: Vec<SolverRef>, state, settlement| SubmissionRecord {
        blob_hash: [byte; 32],
        blob: vec![byte],
        submission_type: SubmissionType::Intent,
        is_open: false,
        solvers,
        receipts: Vec::new(),
        state,
        created_at: created_at + u64::from(byte),
        settlement,
        carries: Carried::Intent(u64::from(byte)),
    };
    let records = [
        record(
            1,
            vec![SolverRef::Identifier(named.clone())],
            SubmissionState::Settled,
            Some(Settlement {
                block: 9,
                seen_at: created_at + 1 + time_to_settle,
            }),
        ),
        record(
            2,
            vec![SolverRef::Identifier(named.clone()), by_keys.clone()],
            SubmissionState::Void,
            None,
        ),
        record(
            3,
            vec![SolverRef::Identifier(named_without_inception)],
            SubmissionState::Open,
            None,
        ),
        record(4, Vec::new(), SubmissionState::Open, None),
    ];
    let (mut store, parts) = wallet(Vec::new()).await?.into_parts();
    store.transaction(|tx| {
        records
            .iter()
            .try_for_each(|record| tx.put_submission(record))
    })?;
    let mut wallet = Wallet::open(store, parts).await?;

    let solver_records = wallet.solver_records()?;

    let submission = |byte: u8, state, time_to_settle| SolverSubmission {
        blob_hash: [byte; 32],
        state,
        created_at: created_at + u64::from(byte),
        time_to_settle,
    };
    assert_eq!(
        solver_records,
        [
            SolverRecord {
                solver: SolverRef::Identifier(named),
                submissions: vec![
                    submission(1, SubmissionState::Settled, Some(time_to_settle)),
                    submission(2, SubmissionState::Void, None),
                    submission(3, SubmissionState::Open, None),
                ],
            },
            SolverRecord {
                solver: by_keys,
                submissions: vec![submission(2, SubmissionState::Void, None)],
            },
        ],
        "one record for each chosen solver, whether its identifier string has the inception or not"
    );
    Ok(())
}

#[tokio::test]
async fn next_announcement_sequence_number_grows_for_each_identity_apart() -> Result<(), SuiteError>
{
    let mut wallet = wallet(Vec::new()).await?;
    let phrase = RecoveryPhrase::generate();
    let first = wallet.create_identity(&phrase)?.index;
    let second = wallet.create_identity(&phrase)?.index;

    let numbers = [
        wallet.next_announcement_sequence_number(first)?,
        wallet.next_announcement_sequence_number(first)?,
        wallet.next_announcement_sequence_number(second)?,
        wallet.next_announcement_sequence_number(first)?,
    ];

    assert_eq!(numbers, [0, 1, 0, 2]);
    let unknown = second + 1;
    let result = wallet.next_announcement_sequence_number(unknown);
    assert!(
        matches!(result, Err(Error::UnknownIdentity { identity }) if identity == unknown),
        "{result:?}"
    );
    Ok(())
}

type TestWallet = Wallet<MemoryStore, MemoryKeyStateReader, MemoryChainReader, MemoryIntentPool>;

const OFFER: u128 = 5;

/// The choice of one solver by its identifier string.
fn by_identifier(identifier_string: &IdentifierString) -> SolverChoice {
    SolverChoice {
        solvers: vec![SolverRef::Identifier(identifier_string.clone())],
        open: false,
    }
}

fn apples(quantity: u128) -> Tokens {
    Tokens {
        kind: TokenKind {
            logic_ref: common::token_logic_ref(),
            label_ref: Fr::from(5u64),
        },
        quantity,
    }
}

/// A new wallet with the pools and identity 0, which holds a token of `OFFER` apples.
async fn funded_wallet(pools: Vec<MemoryIntentPool>) -> Result<TestWallet, SuiteError> {
    let mut wallet = wallet(pools).await?;
    let phrase = RecoveryPhrase::generate();
    wallet.create_identity(&phrase)?;
    let owner = phrase.internal_identity(0, 0)?.external_identity();
    let token = Resource {
        logic_ref: apples(OFFER).kind.logic_ref,
        label_ref: apples(OFFER).kind.label_ref,
        value_ref: owner.owner_key_hash(),
        quantity: OFFER,
        nonce: Fr::from(1u64),
        nullifier_key_commitment: owner.nullifier_key_commitment,
        is_ephemeral: false,
        rand_seed: Fr::from(2u64),
    };
    common::receive(&wallet.parts().chain, &token, &owner.grumpkin_public_keys())?;
    wallet.scan().await?;
    Ok(wallet)
}

/// A key state reader of a memory home chain that records the identifier of each read, in order.
#[derive(Clone)]
struct RecordingKeyStates {
    reader: MemoryKeyStateReader,
    read: Arc<Mutex<Vec<Identifier>>>,
}

impl RecordingKeyStates {
    fn read(&self) -> Vec<Identifier> {
        let mut read = self
            .read
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        read.sort();
        read.dedup();
        read
    }
}

impl KeyStateReader for RecordingKeyStates {
    type Error = Infallible;

    async fn chain_id(&self) -> Result<u64, Infallible> {
        self.reader.chain_id().await
    }

    async fn key_events(&self, identifier: Identifier) -> Result<Vec<SignedKeyEvent>, Infallible> {
        self.read
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(identifier);
        self.reader.key_events(identifier).await
    }
}

/// A new wallet on the memory chains of the tests, with the pools.
async fn wallet(pools: Vec<MemoryIntentPool>) -> Result<TestWallet, SuiteError> {
    Ok(Wallet::create(
        MemoryStore::default(),
        common::parts_with_pools(Arc::new(RecordingProver::default()), pools),
    )
    .await?)
}

/// A solver with the logics of the tests and a minimum fee of 10 apples for a fee payload.
fn solver() -> Result<TestSolver, SuiteError> {
    solver_with(vec![fee_minimum(10)])
}

fn solver_with(minimum_fees: Vec<MinimumFee>) -> Result<TestSolver, SuiteError> {
    TestSolver::new(
        &HOME,
        vec![common::token_logic_ref(), common::intent_logic_ref()],
        minimum_fees,
    )
}

/// A minimum fee in apples for a fee payload.
fn fee_minimum(quantity: u128) -> MinimumFee {
    MinimumFee {
        submission_type: SubmissionType::Fee,
        logic_ref: apples(0).kind.logic_ref,
        label_ref: apples(0).kind.label_ref,
        quantity,
    }
}

fn pool() -> MemoryIntentPool {
    MemoryIntentPool::new(common::POOL_LIFETIME)
}

/// Creates the account of the solver on the home chain of the wallet, with its key event 1.
async fn rotate(wallet: &TestWallet, solver: &TestSolver) -> Result<(), SuiteError> {
    MemoryKeyEventSubmitter::new(HOME, &wallet.parts().key_states)
        .submit(&solver.identity.rotation(1, true)?)
        .await?;
    Ok(())
}

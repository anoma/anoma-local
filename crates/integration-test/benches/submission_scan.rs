//! Measures, for SC-008, the time and the bytes for one solver to read and check 10, 100 and 1,000 submissions from a
//! relay and a Blossom server in this process, and prints them as a Markdown table. It needs the compiled circuits,
//! nargo and bb, as the slow tests do.
//!
//! The relay takes the events of one client at any rate, and it gives all submissions for a filter with no limit. With
//! its defaults, it takes 60 events a minute from one client, and gives 500 events for such a filter.
//!
//! The benchmark proves `PROVED` intents for the keys of the solver, which no two of them fill together. The pool holds
//! them and copies of them with another first compliance proof field, so that each submission has its own blob. A
//! solver with other keys reads no payload of them, so it verifies no proof. The solver of the intents checks the proved
//! intents again and again: it verifies each proof of each copy before it finds the repeated nullifier.
//!
//! The benchmark also prints the blob of the largest action that a wallet sends: one token split into
//! `MAX_RESOURCES - 1` tokens, each with the discovery app data of its receiver.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anoma_arm::Fr;
use anoma_arm::action::MAX_RESOURCES;
use anoma_arm::app_data::DeletionCriterion;
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinSecretKeys};
use anoma_integration_test::fixtures::{self, Party, token};
use anoma_integration_test::pool::{self, RELAY_EVENT_LIMIT};
use anoma_intent_pool::{IntentPool, MinimumFee, PooledSubmission, Submission, SubmissionType};
use anoma_nostr_intent_pool::NostrIntentPool;
use anoma_prover::action::{self, Membership};
use anoma_solver::cp_sat::CpSatMatcher;
use anoma_solver::{SkipReason, Solver, SurplusOwner};
use anoma_token::TokenLogic;
use anyhow::{Context, ensure};
use nostr_sdk::local_relay::{LocalRelay, RateLimit};

/// The intents that the benchmark proves.
const PROVED: usize = 10;

/// The numbers of submissions of SC-008.
const COUNTS: [usize; 3] = [10, 100, 1_000];

/// How long the pool keeps each submission, longer than the benchmark.
const POOL_LIFETIME: Duration = Duration::from_secs(3600);

/// The tokens of each intent offer and want.
const QUANTITY: u128 = 4;

type BenchSolver = Solver<GrumpkinDiscovery, CpSatMatcher>;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let prover = fixtures::circuit_prover();
    let [apple, banana, sally] = [1001u64, 1002, 1003].map(Party::new);
    let owners: Vec<Party> = (1..=PROVED as u64).map(Party::new).collect();
    let [solver, other_solver] = [new_solver(&apple, &sally)?, new_solver(&apple, &sally)?];

    // Each owner gives up apples for bananas, so no two intents fill each other and the solver proves no fill. The last
    // mint is the token of the largest action.
    let splitter = Party::new(PROVED as u64 + 1);
    let mut mints = owners
        .iter()
        .zip(1u64..)
        .map(|(owner, seed)| fixtures::mint(&apple, token(&apple, QUANTITY, owner, seed)?, seed))
        .collect::<anyhow::Result<Vec<_>>>()?;
    let split_quantity = (MAX_RESOURCES - 1) as u128;
    mints.push(fixtures::mint(
        &apple,
        token(&apple, split_quantity, &splitter, 50)?,
        50,
    )?);
    let belt = fixtures::belt(&mints)?;
    let mut proved = Vec::with_capacity(PROVED);
    for (index, (owner, mint)) in owners.iter().zip(&mints).enumerate() {
        let seed = 100 + index as u64;
        proved.push(Submission::new(fixtures::propose(
            fixtures::first_created(mint)?,
            owner,
            belt.path(index)?,
            fixtures::terms(&banana, QUANTITY, owner, seed)?,
            None,
            GrumpkinSecretKeys::random().public_keys(),
            &[solver.secret_keys.public_keys()],
            seed,
        )?));
    }
    let blob_bytes = proved[0].to_blob().len();
    let receiver_keys = GrumpkinSecretKeys::random().public_keys();
    let created = (0..MAX_RESOURCES as u64 - 1)
        .map(|index| token(&apple, 1, &sally, 60 + index))
        .collect::<anyhow::Result<Vec<_>>>()?;
    let mut largest = fixtures::split(
        fixtures::first_created(&mints[PROVED])?,
        splitter.token_logic(),
        splitter.nullifier_key,
        Membership::Persistent(belt.path(PROVED)?),
        &created,
        sally.token_logic(),
        70,
    )?;
    for created in largest.created_mut() {
        created.app_data = GrumpkinDiscovery.app_data(
            &receiver_keys,
            &created.resource.to_fields(),
            DeletionCriterion::Never,
        )?;
    }
    let largest_bytes = Submission::new(action::prove(prover, &largest)?.actions)
        .to_blob()
        .len();

    println!("Blob of one intent: {blob_bytes} bytes.");
    println!("Blob of one action of {MAX_RESOURCES} resources: {largest_bytes} bytes.");
    println!();
    println!(
        "| Submissions | Read | Downloaded bytes | Read time | Check time, for another solver | Check time, for the solver |"
    );
    println!("| --- | --- | --- | --- | --- | --- |");
    for count in COUNTS {
        let relay = relay().await?;
        let blossom = pool::blossom().await?;
        let mut creator =
            NostrIntentPool::connect(&[relay.url().await], blossom.clone(), POOL_LIFETIME).await?;
        for copy in 0..count {
            creator
                .submit(&distinct(&proved[copy % PROVED], copy / PROVED))
                .await?;
        }
        let reader = NostrIntentPool::connect(&[relay.url().await], blossom, POOL_LIFETIME).await?;

        let started = Instant::now();
        let read = reader.submissions().await?;
        let read_time = started.elapsed();
        let downloaded: usize = read
            .iter()
            .map(|pooled| pooled.submission.to_blob().len())
            .sum();

        let started = Instant::now();
        let solution = other_solver.solve(prover, &read, belt.root(), &BTreeSet::new())?;
        let other_time = started.elapsed();
        ensure!(
            solution.filled.is_empty() && solution.skipped.len() == read.len(),
            "the other solver skips each submission: {:?}",
            solution.skipped
        );

        let repeated = repeated(&read, &proved, count)?;
        let started = Instant::now();
        let solution = solver.solve(prover, &repeated, belt.root(), &BTreeSet::new())?;
        let own_time = started.elapsed();
        let repeated_nullifiers = solution
            .skipped
            .iter()
            .filter(|(_, reason)| *reason == SkipReason::RepeatedNullifier)
            .count();
        ensure!(
            solution.filled.is_empty() && repeated_nullifiers == count - PROVED,
            "the solver verifies each copy and fills no intent: {:?}",
            solution.skipped
        );

        println!(
            "| {count} | {} | {downloaded} | {} | {} | {} |",
            read.len(),
            seconds(read_time),
            seconds(other_time),
            seconds(own_time)
        );
    }
    Ok(())
}

/// A relay in this process that takes events of the size of the relay of the tests, at any rate, and that gives all
/// submissions of the benchmark for a filter.
async fn relay() -> anyhow::Result<LocalRelay> {
    let largest_count = COUNTS[COUNTS.len() - 1];
    let relay = LocalRelay::builder()
        .max_event_size(RELAY_EVENT_LIMIT)
        .rate_limit(RateLimit {
            notes_per_minute: u32::MAX,
            ..RateLimit::default()
        })
        .default_filter_limit(largest_count)
        .max_filter_limit(largest_count)
        .max_query_results(largest_count)
        .build();
    relay.run().await?;
    Ok(relay)
}

/// A solver with new keys that fills the tokens of `issuer` for no fee, and that creates its surplus for `owner`.
fn new_solver(issuer: &Party, owner: &Party) -> anyhow::Result<BenchSolver> {
    let keys = GrumpkinSecretKeys::random();
    Ok(Solver {
        discovery: GrumpkinDiscovery,
        surplus_owner: SurplusOwner {
            owner_key_hash: owner.key_hash(),
            nullifier_key_commitment: owner.nullifier_key.commitment(),
            public_keys: keys.public_keys(),
        },
        secret_keys: keys,
        earlier_keys: Vec::new(),
        open_keys: None,
        matcher: CpSatMatcher::default(),
        token_logic: Arc::new(TokenLogic::default()),
        minimum_fees: vec![MinimumFee {
            submission_type: SubmissionType::Intent,
            logic_ref: fixtures::token_logic_ref()?,
            label_ref: issuer.key_hash(),
            quantity: 0,
        }],
    })
}

/// The submission with `change` added to its first compliance proof field; with a change of 0, the submission itself.
fn distinct(submission: &Submission, change: usize) -> Submission {
    let mut distinct = submission.clone();
    distinct.actions[0].compliance_proof.fields[0] += Fr::from(change as u64);
    distinct
}

/// `count` submissions for the solver: the proved intents again and again, as the pool gives them.
fn repeated<Id: Clone>(
    read: &[PooledSubmission<Id>],
    proved: &[Submission],
    count: usize,
) -> anyhow::Result<Vec<PooledSubmission<Id>>> {
    let pooled = proved
        .iter()
        .map(|submission| {
            read.iter()
                .find(|pooled| pooled.submission == *submission)
                .cloned()
                .context("the pool gives each proved intent")
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    Ok(pooled.into_iter().cycle().take(count).collect())
}

fn seconds(duration: Duration) -> String {
    format!("{:.2} s", duration.as_secs_f64())
}

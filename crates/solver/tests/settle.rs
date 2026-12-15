//! The solver settles intents from an intent pool: Alice gives 4 apples for 4 bananas, Bob gives 7 bananas for 3
//! apples, and Carol gives 5 cherries for 10 apples, which no one offers. Behind `slow-tests`: it needs nargo, bb,
//! forge and anvil, and the first run makes the Groth16 setup.

#![cfg(feature = "slow-tests")]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anoma_arm::Fr;
use anoma_arm::belt::MembershipPath;
use anoma_discovery::{GrumpkinDiscovery, GrumpkinSecretKeys};
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::{self, Party, belt, received, received_token, token};
use anoma_intent_pool::{
    IntentPool, MemoryIntentPool, MemorySubmissionId, PooledSubmission, Submission,
};
use anoma_prover::action::{self, ActionWitness, ProvedAction};
use anoma_prover::transaction;
use anoma_solver::Solver;
use anoma_solver::cp_sat::CpSatMatcher;
use anoma_token::TokenLogic;
use anyhow::Context;
use tempfile::TempDir;

#[tokio::test(flavor = "multi_thread")]
async fn solve_settles_the_intents_that_balance_together_and_leaves_the_others_in_the_pool()
-> anyhow::Result<()> {
    let prover = fixtures::circuit_prover();
    let wrapper =
        fixtures::groth16_wrapper(&PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wrap-keys"))?;
    let work = TempDir::new()?;
    let chain = Chain::deploy(&wrapper.keys, work.path(), ANVIL_CHAIN_ID).await?;
    let [alice, bob, carol, sally] = [1u64, 2, 3, 4].map(Party::new);
    let [apple, banana, cherry] = issuers();
    let [alice_keys, bob_keys, carol_keys] = std::array::from_fn(|_| GrumpkinSecretKeys::random());
    let solver = solver(&sally);

    let mints = [
        fixtures::mint(&apple, token(&apple, 4, &alice, 11)?, 21)?,
        fixtures::mint(&banana, token(&banana, 7, &bob, 12)?, 22)?,
        fixtures::mint(&cherry, token(&cherry, 5, &carol, 13)?, 23)?,
    ];
    let mut minted = action::prove(prover, &mints[0])?;
    for mint in &mints[1..] {
        minted = minted.compose(action::prove(prover, mint)?);
    }
    chain
        .execute(&transaction::prove(
            prover,
            &wrapper,
            &minted,
            &chain.deployment,
        )?)
        .await?;
    let belt = belt(&mints)?;

    // Each party proves the action that gives up its minted token for an intent, and submits it to the pool.
    let mut pool = MemoryIntentPool::new(Duration::from_secs(3600));
    let alice_intent = pool
        .submit(&Submission::new(propose(
            &mints[0],
            belt.path(0)?,
            &alice,
            (&banana, 4),
            &alice_keys,
            &solver,
            101,
        )?))
        .await?;
    let bob_intent = pool
        .submit(&Submission::new(propose(
            &mints[1],
            belt.path(1)?,
            &bob,
            (&apple, 3),
            &bob_keys,
            &solver,
            102,
        )?))
        .await?;
    let carol_intent = pool
        .submit(&Submission::new(propose(
            &mints[2],
            belt.path(2)?,
            &carol,
            (&apple, 10),
            &carol_keys,
            &solver,
            103,
        )?))
        .await?;

    let solution = solver
        .solve(prover, &pool.submissions().await?, belt.root())?
        .context("the solver fills no intent")?;
    assert_eq!(solution.filled, [alice_intent.id, bob_intent.id]);
    assert_eq!(
        ids(&pool).await?,
        [alice_intent.id, bob_intent.id, carol_intent.id],
        "the filled intents stay in the pool until the chain executes the settlement"
    );

    assert!(
        solution
            .partial
            .actions
            .iter()
            .flat_map(|proved| &proved.action.resources)
            .filter(|resource| resource.is_consumed)
            .all(|resource| resource.commitment_tree_root == belt.root()),
        "no action shows whether its consumed resource is ephemeral"
    );

    let settlement = transaction::prove(prover, &wrapper, &solution.partial, &chain.deployment)?;
    chain.execute(&settlement).await?;
    for receipt in [&alice_intent, &bob_intent] {
        pool.withdraw(receipt).await?;
    }
    assert_eq!(ids(&pool).await?, [carol_intent.id]);
    assert_eq!(
        received(&settlement.actions, &alice_keys),
        [received_token(&banana, 4, &alice)]
    );
    assert_eq!(
        received(&settlement.actions, &bob_keys),
        [received_token(&apple, 3, &bob)]
    );
    let mut surplus = [
        received_token(&apple, 1, &sally),
        received_token(&banana, 3, &sally),
    ];
    surplus.sort();
    assert_eq!(
        received(&settlement.actions, &solver.secret_keys),
        surplus,
        "the solver keeps the surplus"
    );
    assert_eq!(received(&settlement.actions, &carol_keys), []);
    Ok(())
}

#[test]
fn solve_fills_a_copied_intent_once() -> anyhow::Result<()> {
    let [alice, bob, sally] = [1u64, 2, 4].map(Party::new);
    let [apple, banana, _] = issuers();
    let solver = solver(&sally);
    let (apples, wanted_bananas, bananas, wanted_apples) = (4, 3, 7, 3);
    let mints = [
        fixtures::mint(&apple, token(&apple, apples, &alice, 11)?, 21)?,
        fixtures::mint(&banana, token(&banana, bananas, &bob, 12)?, 22)?,
    ];
    let belt = belt(&mints)?;
    let alice_actions = propose(
        &mints[0],
        belt.path(0)?,
        &alice,
        (&banana, wanted_bananas),
        &GrumpkinSecretKeys::random(),
        &solver,
        101,
    )?;
    let bob_actions = propose(
        &mints[1],
        belt.path(1)?,
        &bob,
        (&apple, wanted_apples),
        &GrumpkinSecretKeys::random(),
        &solver,
        102,
    )?;
    // Anyone can submit the actions of Alice again; a fill of both copies would consume her apples twice.
    let intents = [
        intent("alice", alice_actions.clone()),
        intent("bob", bob_actions),
        intent("copy of alice", alice_actions),
    ];
    assert!(
        bananas >= 2 * wanted_bananas && 2 * apples >= wanted_apples,
        "the premise is that both copies and the intent of Bob balance together"
    );

    let solution = solver
        .solve(fixtures::circuit_prover(), &intents, belt.root())?
        .context("the solver fills no intent")?;
    assert_eq!(solution.filled, ["alice", "bob"]);
    Ok(())
}

#[test]
fn solve_skips_an_intent_with_an_invalid_proof() -> anyhow::Result<()> {
    let [alice, bob, dave, sally] = [1u64, 2, 5, 4].map(Party::new);
    let [apple, banana, _] = issuers();
    let solver = solver(&sally);
    let (apples, bananas) = (4, 7);
    let (alice_wants, bob_wants, dave_wants) = (4, 3, 3);
    let mints = [
        fixtures::mint(&apple, token(&apple, apples, &alice, 11)?, 21)?,
        fixtures::mint(&banana, token(&banana, bananas, &bob, 12)?, 22)?,
        fixtures::mint(&apple, token(&apple, apples, &dave, 14)?, 24)?,
    ];
    let belt = belt(&mints)?;
    let alice_actions = propose(
        &mints[0],
        belt.path(0)?,
        &alice,
        (&banana, alice_wants),
        &GrumpkinSecretKeys::random(),
        &solver,
        101,
    )?;
    let bob_actions = propose(
        &mints[1],
        belt.path(1)?,
        &bob,
        (&apple, bob_wants),
        &GrumpkinSecretKeys::random(),
        &solver,
        102,
    )?;
    let mut dave_actions = propose(
        &mints[2],
        belt.path(2)?,
        &dave,
        (&banana, dave_wants),
        &GrumpkinSecretKeys::random(),
        &solver,
        105,
    )?;
    assert!(
        2 * apples >= bob_wants && bananas >= alice_wants + dave_wants,
        "the premise is that the intents of Alice, Bob and Dave balance together"
    );

    let proof = &mut dave_actions[0].compliance_proof.fields;
    let middle = proof.len() / 2;
    proof[middle] += Fr::from(1u64);
    let intents = [
        intent("alice", alice_actions),
        intent("bob", bob_actions),
        intent("dave", dave_actions),
    ];

    let solution = solver
        .solve(fixtures::circuit_prover(), &intents, belt.root())?
        .context("the solver fills no intent")?;
    assert_eq!(solution.filled, ["alice", "bob"]);
    Ok(())
}

#[test]
fn solve_skips_an_intent_whose_payload_is_for_another_solver() -> anyhow::Result<()> {
    let [alice, bob, dave, sally, trent] = [1u64, 2, 5, 4, 6].map(Party::new);
    let [apple, banana, _] = issuers();
    let other_solver = solver(&trent);
    let solver = solver(&sally);
    let (apples, bananas) = (4, 7);
    let (alice_wants, bob_wants, dave_wants) = (4, 3, 3);
    let mints = [
        fixtures::mint(&apple, token(&apple, apples, &alice, 11)?, 21)?,
        fixtures::mint(&banana, token(&banana, bananas, &bob, 12)?, 22)?,
        fixtures::mint(&apple, token(&apple, apples, &dave, 14)?, 24)?,
    ];
    let belt = belt(&mints)?;
    let intents = [
        intent(
            "alice",
            propose(
                &mints[0],
                belt.path(0)?,
                &alice,
                (&banana, alice_wants),
                &GrumpkinSecretKeys::random(),
                &solver,
                101,
            )?,
        ),
        intent(
            "bob",
            propose(
                &mints[1],
                belt.path(1)?,
                &bob,
                (&apple, bob_wants),
                &GrumpkinSecretKeys::random(),
                &solver,
                102,
            )?,
        ),
        intent(
            "dave",
            propose(
                &mints[2],
                belt.path(2)?,
                &dave,
                (&banana, dave_wants),
                &GrumpkinSecretKeys::random(),
                &other_solver,
                105,
            )?,
        ),
    ];
    assert!(
        2 * apples >= bob_wants && bananas >= alice_wants + dave_wants,
        "the premise is that the intents of Alice, Bob and Dave balance together"
    );

    let solution = solver
        .solve(fixtures::circuit_prover(), &intents, belt.root())?
        .context("the solver fills no intent")?;
    assert_eq!(solution.filled, ["alice", "bob"]);
    Ok(())
}

/// The submission of an intent that a test names, as a pool gives it.
fn intent(name: &'static str, actions: Vec<ProvedAction>) -> PooledSubmission<&'static str> {
    PooledSubmission {
        id: name,
        submission: Submission::new(actions),
        expires_at: u64::MAX,
    }
}

/// The ids of the intents in the pool.
async fn ids(pool: &MemoryIntentPool) -> anyhow::Result<Vec<MemorySubmissionId>> {
    Ok(pool
        .submissions()
        .await?
        .iter()
        .map(|intent| intent.id)
        .collect())
}

/// The issuers of apples, bananas and cherries.
fn issuers() -> [Party; 3] {
    [1001, 1002, 1003].map(Party::new)
}

/// A solver that trades tokens of the token logic and keeps its surplus for `owner`.
fn solver(owner: &Party) -> Solver<GrumpkinDiscovery, CpSatMatcher> {
    Solver {
        discovery: GrumpkinDiscovery,
        secret_keys: GrumpkinSecretKeys::random(),
        matcher: CpSatMatcher,
        owner: owner.nullifier_key,
        owner_value_ref: owner.key_hash(),
        token_logic: Arc::new(TokenLogic::default()),
    }
}

/// The proved action of `owner` that gives up the token of `mint` at `path` for an intent that wants `want`, an issuer
/// and a quantity, for the keys of `receiver`. The payload is for the keys of the solver.
fn propose(
    mint: &ActionWitness,
    path: MembershipPath,
    owner: &Party,
    (want_issuer, want_quantity): (&Party, u128),
    receiver: &GrumpkinSecretKeys,
    solver: &Solver<GrumpkinDiscovery, CpSatMatcher>,
    seed: u64,
) -> anyhow::Result<Vec<ProvedAction>> {
    fixtures::propose(
        fixtures::first_created(mint)?,
        owner,
        path,
        fixtures::terms(want_issuer, want_quantity, owner, seed)?,
        receiver.public_keys(),
        &solver.secret_keys.public_keys(),
        seed,
    )
}

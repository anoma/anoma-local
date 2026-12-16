//! The solver settles intents from an intent pool: Alice gives 4 apples for 4 bananas, Bob gives 7 bananas for 3
//! apples, and Carol gives 5 cherries for 10 apples, which no one offers. Behind `slow-tests`: it needs nargo, bb,
//! forge and anvil, and the first run makes the Groth16 setup.

#![cfg(feature = "slow-tests")]

mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;

use anoma_arm::Fr;
use anoma_discovery::GrumpkinSecretKeys;
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::{self, Party, belt, received, received_token, token};
use anoma_intent_pool::{IntentPool, MemoryIntentPool, Submission};
use anoma_prover::action;
use anoma_prover::transaction;
use anoma_solver::SkipReason;
use anyhow::Context;
use common::{blob_hash, issuers, pooled, propose, solver};
use tempfile::TempDir;

#[tokio::test(flavor = "multi_thread")]
async fn solve_settles_the_intents_that_balance_together_and_skips_them_once_they_are_spent()
-> anyhow::Result<()> {
    let prover = fixtures::circuit_prover();
    let wrapper =
        fixtures::groth16_wrapper(&PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wrap-keys"))?;
    let work = TempDir::new()?;
    let chain = Chain::deploy(&wrapper.keys, work.path(), ANVIL_CHAIN_ID).await?;
    let [alice, bob, carol, sally] = [1u64, 2, 3, 4].map(Party::new);
    let [apple, banana, cherry] = issuers();
    let [alice_keys, bob_keys, carol_keys, sally_keys] =
        std::array::from_fn(|_| GrumpkinSecretKeys::random());
    let solver = solver(&sally, &sally_keys)?;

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
    let submissions = [
        propose(
            &mints[0],
            belt.path(0)?,
            &alice,
            (&banana, 4),
            &alice_keys,
            None,
            &solver,
            101,
        )?,
        propose(
            &mints[1],
            belt.path(1)?,
            &bob,
            (&apple, 3),
            &bob_keys,
            None,
            &solver,
            102,
        )?,
        propose(
            &mints[2],
            belt.path(2)?,
            &carol,
            (&apple, 10),
            &carol_keys,
            None,
            &solver,
            103,
        )?,
    ]
    .map(Submission::new);
    let mut pool = MemoryIntentPool::new(Duration::from_secs(3600));
    for submission in &submissions {
        pool.submit(submission).await?;
    }
    let [alice_intent, bob_intent, _] = submissions.each_ref().map(Submission::blob_hash);

    let solution = solver.solve(
        prover,
        &pool.submissions().await?,
        belt.root(),
        &BTreeSet::new(),
    )?;
    assert_eq!(solution.filled, [alice_intent, bob_intent]);
    assert_eq!(solution.skipped, []);
    let partial = solution.partial.context("the solver fills no intent")?;
    assert!(
        partial
            .actions
            .iter()
            .flat_map(|proved| &proved.action.resources)
            .filter(|resource| resource.is_consumed)
            .all(|resource| resource.commitment_tree_root == belt.root()),
        "no action shows whether its consumed resource is ephemeral"
    );

    let settlement = transaction::prove(prover, &wrapper, &partial, &chain.deployment)?;
    chain.execute(&settlement).await?;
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
        received(&settlement.actions, &sally_keys),
        surplus,
        "the surplus is for the external identity that the caller gives"
    );
    assert_eq!(received(&settlement.actions, &solver.secret_keys), []);
    assert_eq!(received(&settlement.actions, &carol_keys), []);

    let spent: BTreeSet<Fr> = settlement
        .actions
        .iter()
        .flat_map(|action| action.nullifiers())
        .collect();
    let again = solver.solve(prover, &pool.submissions().await?, belt.root(), &spent)?;
    assert_eq!(
        again.skipped,
        [
            (alice_intent, SkipReason::Spent),
            (bob_intent, SkipReason::Spent)
        ]
    );
    assert!(
        again.partial.is_none(),
        "the intent of Carol stays unfilled"
    );
    Ok(())
}

#[test]
fn solve_skips_a_submission_with_a_nullifier_in_the_spent_set() -> anyhow::Result<()> {
    let [alice, bob, dave, sally] = [1u64, 2, 5, 4].map(Party::new);
    let [apple, banana, _] = issuers();
    let solver = solver(&sally, &GrumpkinSecretKeys::random())?;
    let (apples, bananas, wanted) = (4, 7, 3);
    let mints = [
        fixtures::mint(&apple, token(&apple, apples, &alice, 11)?, 21)?,
        fixtures::mint(&banana, token(&banana, bananas, &bob, 12)?, 22)?,
        fixtures::mint(&apple, token(&apple, apples, &dave, 14)?, 24)?,
    ];
    let belt = belt(&mints)?;
    let [alice_actions, bob_actions, dave_actions] = [
        (0, &alice, (&banana, wanted), 101),
        (1, &bob, (&apple, wanted), 102),
        (2, &dave, (&banana, wanted), 105),
    ]
    .map(|(index, owner, want, seed)| {
        propose(
            &mints[index],
            belt.path(index)?,
            owner,
            want,
            &GrumpkinSecretKeys::random(),
            None,
            &solver,
            seed,
        )
    });
    let [alice_actions, bob_actions, dave_actions] = [alice_actions?, bob_actions?, dave_actions?];
    assert!(
        apples >= wanted && bananas >= 2 * wanted,
        "the premise is that the intent of Bob balances with the intent of Alice or of Dave"
    );
    let spent =
        BTreeSet::from([fixtures::first_created(&mints[0])?.nullifier(alice.nullifier_key)?]);

    let solution = solver.solve(
        fixtures::circuit_prover(),
        &[
            pooled("alice", alice_actions.clone()),
            pooled("bob", bob_actions.clone()),
            pooled("dave", dave_actions.clone()),
        ],
        belt.root(),
        &spent,
    )?;

    assert_eq!(
        solution.skipped,
        [(blob_hash(&alice_actions), SkipReason::Spent)]
    );
    assert_eq!(
        solution.filled,
        [blob_hash(&bob_actions), blob_hash(&dave_actions)]
    );
    Ok(())
}

#[test]
fn solve_skips_a_submission_with_a_logic_outside_its_logics() -> anyhow::Result<()> {
    let [alice, bob, sally] = [1u64, 2, 4].map(Party::new);
    let [apple, banana, _] = issuers();
    let solver = solver(&sally, &GrumpkinSecretKeys::random())?;
    let mints = [
        fixtures::mint(&apple, token(&apple, 4, &alice, 11)?, 21)?,
        fixtures::mint(&banana, token(&banana, 7, &bob, 12)?, 22)?,
    ];
    let belt = belt(&mints)?;
    let other_logic = fixtures::intent_logic_ref()?;
    assert_ne!(other_logic, fixtures::token_logic_ref()?);
    let alice_actions = fixtures::propose(
        fixtures::first_created(&mints[0])?,
        &alice,
        belt.path(0)?,
        anoma_intent::Terms {
            want_logic_ref: other_logic,
            ..fixtures::terms(&banana, 3, &alice, 101)?
        },
        None,
        GrumpkinSecretKeys::random().public_keys(),
        &[solver.secret_keys.public_keys()],
        101,
    )?;
    let bob_actions = propose(
        &mints[1],
        belt.path(1)?,
        &bob,
        (&apple, 4),
        &GrumpkinSecretKeys::random(),
        None,
        &solver,
        102,
    )?;

    let solution = solver.solve(
        fixtures::circuit_prover(),
        &[
            pooled("alice", alice_actions.clone()),
            pooled("bob", bob_actions),
        ],
        belt.root(),
        &BTreeSet::new(),
    )?;

    assert_eq!(
        solution.skipped,
        [(blob_hash(&alice_actions), SkipReason::Logic(other_logic))]
    );
    assert!(solution.partial.is_none());
    Ok(())
}

#[test]
fn solve_fills_a_copied_intent_once() -> anyhow::Result<()> {
    let [alice, bob, sally] = [1u64, 2, 4].map(Party::new);
    let [apple, banana, _] = issuers();
    let solver = solver(&sally, &GrumpkinSecretKeys::random())?;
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
        None,
        &solver,
        101,
    )?;
    let bob_actions = propose(
        &mints[1],
        belt.path(1)?,
        &bob,
        (&apple, wanted_apples),
        &GrumpkinSecretKeys::random(),
        None,
        &solver,
        102,
    )?;
    // Anyone can submit the actions of Alice again; a fill of both copies would consume her apples twice.
    let submissions = [
        pooled("alice", alice_actions.clone()),
        pooled("bob", bob_actions.clone()),
        pooled("copy of alice", alice_actions.clone()),
    ];
    assert!(
        bananas >= 2 * wanted_bananas && 2 * apples >= wanted_apples,
        "the premise is that both copies and the intent of Bob balance together"
    );

    let solution = solver.solve(
        fixtures::circuit_prover(),
        &submissions,
        belt.root(),
        &BTreeSet::new(),
    )?;

    assert_eq!(
        solution.filled,
        [blob_hash(&alice_actions), blob_hash(&bob_actions)]
    );
    assert_eq!(
        solution.skipped,
        [(blob_hash(&alice_actions), SkipReason::RepeatedNullifier)]
    );
    Ok(())
}

#[test]
fn solve_skips_an_intent_with_an_invalid_proof() -> anyhow::Result<()> {
    let [alice, bob, dave, sally] = [1u64, 2, 5, 4].map(Party::new);
    let [apple, banana, _] = issuers();
    let solver = solver(&sally, &GrumpkinSecretKeys::random())?;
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
        None,
        &solver,
        101,
    )?;
    let bob_actions = propose(
        &mints[1],
        belt.path(1)?,
        &bob,
        (&apple, bob_wants),
        &GrumpkinSecretKeys::random(),
        None,
        &solver,
        102,
    )?;
    let mut dave_actions = propose(
        &mints[2],
        belt.path(2)?,
        &dave,
        (&banana, dave_wants),
        &GrumpkinSecretKeys::random(),
        None,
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
    let submissions = [
        pooled("alice", alice_actions.clone()),
        pooled("bob", bob_actions.clone()),
        pooled("dave", dave_actions.clone()),
    ];

    let solution = solver.solve(
        fixtures::circuit_prover(),
        &submissions,
        belt.root(),
        &BTreeSet::new(),
    )?;

    assert_eq!(
        solution.filled,
        [blob_hash(&alice_actions), blob_hash(&bob_actions)]
    );
    assert_eq!(
        solution.skipped,
        [(blob_hash(&dave_actions), SkipReason::Proof)]
    );
    Ok(())
}

#[test]
fn solve_skips_an_intent_whose_payload_is_for_another_solver() -> anyhow::Result<()> {
    let [alice, bob, dave, sally, trent] = [1u64, 2, 5, 4, 6].map(Party::new);
    let [apple, banana, _] = issuers();
    let other_solver = solver(&trent, &GrumpkinSecretKeys::random())?;
    let solver = solver(&sally, &GrumpkinSecretKeys::random())?;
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
        None,
        &solver,
        101,
    )?;
    let bob_actions = propose(
        &mints[1],
        belt.path(1)?,
        &bob,
        (&apple, bob_wants),
        &GrumpkinSecretKeys::random(),
        None,
        &solver,
        102,
    )?;
    let dave_actions = propose(
        &mints[2],
        belt.path(2)?,
        &dave,
        (&banana, dave_wants),
        &GrumpkinSecretKeys::random(),
        None,
        &other_solver,
        105,
    )?;
    assert!(
        2 * apples >= bob_wants && bananas >= alice_wants + dave_wants,
        "the premise is that the intents of Alice, Bob and Dave balance together"
    );

    let solution = solver.solve(
        fixtures::circuit_prover(),
        &[
            pooled("alice", alice_actions.clone()),
            pooled("bob", bob_actions.clone()),
            pooled("dave", dave_actions.clone()),
        ],
        belt.root(),
        &BTreeSet::new(),
    )?;

    assert_eq!(
        solution.filled,
        [blob_hash(&alice_actions), blob_hash(&bob_actions)]
    );
    assert_eq!(
        solution.skipped,
        [(blob_hash(&dave_actions), SkipReason::NoPayload)]
    );
    Ok(())
}

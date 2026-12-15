//! The solver takes the explicit fee of an intent (D4) and creates it for the external identity that the caller gives
//! (D7). It fills a submission only if its fee reaches the minimum fee of the solver for its type and kind (FR-013,
//! FR-028). Behind `slow-tests`: it needs nargo and bb.

#![cfg(feature = "slow-tests")]

mod common;

use std::collections::BTreeSet;
use std::num::NonZeroU128;

use anoma_arm::Fr;
use anoma_arm::action::Action;
use anoma_discovery::GrumpkinSecretKeys;
use anoma_integration_test::fixtures::{self, Party, belt, received, received_token, token};
use anoma_intent_pool::SubmissionType;
use anoma_prover::PartialTransaction;
use anoma_prover::action::ProvedAction;
use anoma_solver::{SkipReason, Solution};
use anyhow::Context;
use common::{TestSolver, blob_hash, issuers, kind, minimum_fee, pooled, propose, solver};

#[test]
fn solve_fills_an_intent_with_an_explicit_fee_and_creates_the_fee_for_the_surplus_owner()
-> anyhow::Result<()> {
    let [alice, bob, sally] = [1u64, 2, 4].map(Party::new);
    let [apple, banana, _] = issuers();
    let [alice_keys, bob_keys, sally_keys] = std::array::from_fn(|_| GrumpkinSecretKeys::random());
    let solver = solver(&sally, &sally_keys)?;
    let (offered_apples, fee, bananas) = (4, 1, 3);
    let mints = [
        fixtures::mint(&apple, token(&apple, offered_apples + fee, &alice, 11)?, 21)?,
        fixtures::mint(&banana, token(&banana, bananas, &bob, 12)?, 22)?,
    ];
    let belt = belt(&mints)?;
    let alice_actions = propose(
        &mints[0],
        belt.path(0)?,
        &alice,
        (&banana, bananas),
        &alice_keys,
        Some(NonZeroU128::new(fee).context("the fee is above 0")?),
        &solver,
        101,
    )?;
    let bob_actions = propose(
        &mints[1],
        belt.path(1)?,
        &bob,
        (&apple, offered_apples),
        &bob_keys,
        None,
        &solver,
        102,
    )?;

    let solution = solver.solve(
        fixtures::circuit_prover(),
        &[
            pooled("alice", alice_actions.clone()),
            pooled("bob", bob_actions.clone()),
        ],
        belt.root(),
        &BTreeSet::new(),
    )?;

    assert_eq!(solution.skipped, []);
    assert_eq!(
        solution.filled,
        [blob_hash(&alice_actions), blob_hash(&bob_actions)]
    );
    let partial = solution.partial.context("the solver fills no intent")?;
    assert!(partial.is_balanced());
    let actions = actions(&partial);
    assert_eq!(
        received(&actions, &alice_keys),
        [received_token(&banana, bananas, &alice)]
    );
    assert_eq!(
        received(&actions, &bob_keys),
        [received_token(&apple, offered_apples, &bob)]
    );
    assert_eq!(
        received(&actions, &sally_keys),
        [received_token(&apple, fee, &sally)],
        "the fee is the only surplus, and it is for the external identity that the caller gives"
    );
    Ok(())
}

#[test]
fn solve_fills_no_intent_with_an_explicit_fee_whose_terms_no_other_intent_meets()
-> anyhow::Result<()> {
    let [alice, bob, sally] = [1u64, 2, 4].map(Party::new);
    let [apple, banana, _] = issuers();
    let solver = solver(&sally, &GrumpkinSecretKeys::random())?;
    let (offered_apples, fee, bananas) = (4, 1, 3);
    let mints = [
        fixtures::mint(&apple, token(&apple, offered_apples + fee, &alice, 11)?, 21)?,
        fixtures::mint(&banana, token(&banana, bananas, &bob, 12)?, 22)?,
    ];
    let belt = belt(&mints)?;
    let alice_actions = propose(
        &mints[0],
        belt.path(0)?,
        &alice,
        (&banana, bananas + 1),
        &GrumpkinSecretKeys::random(),
        Some(NonZeroU128::new(fee).context("the fee is above 0")?),
        &solver,
        101,
    )?;
    let bob_actions = propose(
        &mints[1],
        belt.path(1)?,
        &bob,
        (&apple, offered_apples),
        &GrumpkinSecretKeys::random(),
        None,
        &solver,
        102,
    )?;

    let solution = solver.solve(
        fixtures::circuit_prover(),
        &[pooled("alice", alice_actions), pooled("bob", bob_actions)],
        belt.root(),
        &BTreeSet::new(),
    )?;

    assert_eq!(solution.skipped, []);
    assert_eq!(solution.filled, Vec::<[u8; 32]>::new());
    assert!(
        solution.partial.is_none(),
        "the solver takes no fee of an intent that it does not fill"
    );
    Ok(())
}

#[test]
fn solve_fills_intents_with_no_explicit_fee_when_the_minimum_fee_for_intents_of_their_offers_is_0()
-> anyhow::Result<()> {
    let [apple, banana, _] = issuers();
    let mut solver = solver(&Party::new(4), &GrumpkinSecretKeys::random())?;
    let swap = swap(&solver, None)?;
    solver.minimum_fees = vec![
        minimum_fee(SubmissionType::Intent, &apple, 0)?,
        minimum_fee(SubmissionType::Intent, &banana, 0)?,
    ];

    let solution = swap.solve(&solver)?;

    assert_eq!(solution.skipped, []);
    assert_eq!(
        solution.filled,
        [blob_hash(&swap.alice), blob_hash(&swap.bob)]
    );
    assert!(
        solution
            .partial
            .context("the solver fills no intent")?
            .is_balanced()
    );
    Ok(())
}

#[test]
fn solve_skips_an_intent_whose_explicit_fee_is_below_the_minimum_fee_for_intents_of_that_kind()
-> anyhow::Result<()> {
    let [apple, banana, _] = issuers();
    let mut solver = solver(&Party::new(4), &GrumpkinSecretKeys::random())?;
    let fee = NonZeroU128::new(1).context("the fee is above 0")?;
    let swap = swap(&solver, Some(fee))?;
    solver.minimum_fees = vec![
        minimum_fee(SubmissionType::Intent, &apple, fee.get() + 1)?,
        minimum_fee(SubmissionType::Intent, &banana, 0)?,
    ];

    let solution = swap.solve(&solver)?;

    assert_eq!(
        solution.skipped,
        [(
            blob_hash(&swap.alice),
            SkipReason::BelowMinimumFee(SubmissionType::Intent, kind(&apple)?)
        )]
    );
    assert_eq!(solution.filled, Vec::<[u8; 32]>::new());
    assert!(
        solution.partial.is_none(),
        "the intent of Bob balances with no other intent"
    );
    Ok(())
}

#[test]
fn solve_skips_an_intent_of_a_kind_with_no_minimum_fee_for_intents() -> anyhow::Result<()> {
    let [apple, banana, _] = issuers();
    let mut solver = solver(&Party::new(4), &GrumpkinSecretKeys::random())?;
    let swap = swap(&solver, None)?;
    solver.minimum_fees = vec![
        minimum_fee(SubmissionType::Intent, &apple, 0)?,
        minimum_fee(SubmissionType::Fee, &banana, 0)?,
    ];

    let solution = swap.solve(&solver)?;

    assert_eq!(
        solution.skipped,
        [(
            blob_hash(&swap.bob),
            SkipReason::NoMinimumFee(SubmissionType::Intent, kind(&banana)?)
        )],
        "a minimum fee for fees of a kind is no minimum fee for intents of that kind"
    );
    assert_eq!(solution.filled, Vec::<[u8; 32]>::new());
    assert!(solution.partial.is_none());
    Ok(())
}

/// The intents of a swap that balance together, with payloads for the keys of a solver: Alice gives 4 apples for 3
/// bananas, and Bob gives 3 bananas for 4 apples.
struct Swap {
    alice: Vec<ProvedAction>,
    bob: Vec<ProvedAction>,
    root: Fr,
}

impl Swap {
    fn solve(&self, solver: &TestSolver) -> anyhow::Result<Solution> {
        Ok(solver.solve(
            fixtures::circuit_prover(),
            &[
                pooled("alice", self.alice.clone()),
                pooled("bob", self.bob.clone()),
            ],
            self.root,
            &BTreeSet::new(),
        )?)
    }
}

/// The swap, in which Alice also leaves `fee` apples as the explicit fee of her intent.
fn swap(solver: &TestSolver, fee: Option<NonZeroU128>) -> anyhow::Result<Swap> {
    let [alice, bob] = [1u64, 2].map(Party::new);
    let [apple, banana, _] = issuers();
    let (offered_apples, bananas) = (4, 3);
    let fee_quantity = fee.map_or(0, NonZeroU128::get);
    let mints = [
        fixtures::mint(
            &apple,
            token(&apple, offered_apples + fee_quantity, &alice, 11)?,
            21,
        )?,
        fixtures::mint(&banana, token(&banana, bananas, &bob, 12)?, 22)?,
    ];
    let belt = belt(&mints)?;
    Ok(Swap {
        alice: propose(
            &mints[0],
            belt.path(0)?,
            &alice,
            (&banana, bananas),
            &GrumpkinSecretKeys::random(),
            fee,
            solver,
            101,
        )?,
        bob: propose(
            &mints[1],
            belt.path(1)?,
            &bob,
            (&apple, offered_apples),
            &GrumpkinSecretKeys::random(),
            None,
            solver,
            102,
        )?,
        root: belt.root(),
    })
}

/// The actions of the partial transaction, as the chain gets them.
fn actions(partial: &PartialTransaction) -> Vec<Action> {
    partial
        .actions
        .iter()
        .map(|proved| proved.action.clone())
        .collect()
}

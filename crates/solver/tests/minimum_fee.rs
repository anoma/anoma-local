//! The solver takes the explicit fee of an intent (D4) and creates it for the external identity that the caller gives
//! (D7). Behind `slow-tests`: it needs nargo and bb.

#![cfg(feature = "slow-tests")]

mod common;

use std::collections::BTreeSet;
use std::num::NonZeroU128;

use anoma_arm::action::Action;
use anoma_discovery::GrumpkinSecretKeys;
use anoma_integration_test::fixtures::{self, Party, belt, received, received_token, token};
use anoma_prover::PartialTransaction;
use anyhow::Context;
use common::{blob_hash, issuers, pooled, propose, solver};

#[test]
fn solve_fills_an_intent_with_an_explicit_fee_and_creates_the_fee_for_the_surplus_owner()
-> anyhow::Result<()> {
    let [alice, bob, sally] = [1u64, 2, 4].map(Party::new);
    let [apple, banana, _] = issuers();
    let [alice_keys, bob_keys, sally_keys] = std::array::from_fn(|_| GrumpkinSecretKeys::random());
    let solver = solver(&sally, &sally_keys);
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
    let solver = solver(&sally, &GrumpkinSecretKeys::random());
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

/// The actions of the partial transaction, as the chain gets them.
fn actions(partial: &PartialTransaction) -> Vec<Action> {
    partial
        .actions
        .iter()
        .map(|proved| proved.action.clone())
        .collect()
}

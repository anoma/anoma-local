//! The solver reads the payloads for the open keys next to the payloads for its own keys (D5), unless the caller turns
//! the open keys off. Behind `slow-tests`: it needs nargo and bb.

#![cfg(feature = "slow-tests")]

mod common;

use std::collections::BTreeSet;

use anoma_discovery::{GrumpkinPublicKeys, GrumpkinSecretKeys};
use anoma_integration_test::fixtures::{self, Party, belt, token};
use anoma_prover::action::ProvedAction;
use anoma_solver::{SkipReason, Solution};
use anyhow::Context;
use common::{TestSolver, blob_hash, issuers, pooled, solver};

#[test]
fn solve_fills_an_open_intent_and_an_intent_for_its_keys_in_one_call() -> anyhow::Result<()> {
    let mut solver = solver(&Party::new(4), &GrumpkinSecretKeys::random())?;
    solver.open_keys = Some(GrumpkinSecretKeys::open());
    let swap = OpenSwap::new(&solver)?;

    let solution = swap.solve(&solver)?;

    assert_eq!(solution.skipped, []);
    assert_eq!(
        solution.filled,
        [blob_hash(&swap.open), blob_hash(&swap.chosen)]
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
fn solve_skips_an_open_intent_with_the_open_keys_turned_off() -> anyhow::Result<()> {
    let solver = solver(&Party::new(4), &GrumpkinSecretKeys::random())?;
    assert!(
        solver.open_keys.is_none(),
        "the solver of the tests has the open keys turned off"
    );
    let swap = OpenSwap::new(&solver)?;

    let solution = swap.solve(&solver)?;

    assert_eq!(
        solution.skipped,
        [(blob_hash(&swap.open), SkipReason::NoPayload)]
    );
    assert!(solution.partial.is_none());
    Ok(())
}

/// A swap of two intents that balance together: Alice gives 4 apples for 3 bananas in an open intent, and Bob gives 3
/// bananas for 4 apples in an intent for the keys of the solver.
struct OpenSwap {
    open: Vec<ProvedAction>,
    chosen: Vec<ProvedAction>,
    root: anoma_arm::Fr,
}

impl OpenSwap {
    fn new(solver: &TestSolver) -> anyhow::Result<Self> {
        let [alice, bob] = [1u64, 2].map(Party::new);
        let [apple, banana, _] = issuers();
        let (apples, bananas) = (4, 3);
        let mints = [
            fixtures::mint(&apple, token(&apple, apples, &alice, 11)?, 21)?,
            fixtures::mint(&banana, token(&banana, bananas, &bob, 12)?, 22)?,
        ];
        let belt = belt(&mints)?;
        let open = fixtures::propose(
            fixtures::first_created(&mints[0])?,
            &alice,
            belt.path(0)?,
            fixtures::terms(&banana, bananas, &alice, 101)?,
            None,
            GrumpkinSecretKeys::random().public_keys(),
            &GrumpkinPublicKeys::open(),
            101,
        )?;
        let chosen = fixtures::propose(
            fixtures::first_created(&mints[1])?,
            &bob,
            belt.path(1)?,
            fixtures::terms(&apple, apples, &bob, 102)?,
            None,
            GrumpkinSecretKeys::random().public_keys(),
            &solver.secret_keys.public_keys(),
            102,
        )?;
        Ok(Self {
            open,
            chosen,
            root: belt.root(),
        })
    }

    fn solve(&self, solver: &TestSolver) -> anyhow::Result<Solution> {
        Ok(solver.solve(
            fixtures::circuit_prover(),
            &[
                pooled("open", self.open.clone()),
                pooled("chosen", self.chosen.clone()),
            ],
            self.root,
            &BTreeSet::new(),
        )?)
    }
}

//! The solver reads the payloads for the open keys next to the payloads for its own keys (D5), unless the caller turns
//! the open keys off. Behind `slow-tests`: it needs nargo and bb.

#![cfg(feature = "slow-tests")]

mod common;

use anoma_discovery::{GrumpkinPublicKeys, GrumpkinSecretKeys};
use anoma_integration_test::fixtures::Party;
use anoma_solver::SkipReason;
use anyhow::Context;
use common::{Swap, blob_hash, solver};

#[test]
fn solve_fills_an_open_intent_and_an_intent_for_its_keys_in_one_call() -> anyhow::Result<()> {
    let mut solver = solver(&Party::new(4), &GrumpkinSecretKeys::random())?;
    solver.open_keys = Some(GrumpkinSecretKeys::open());
    let swap = Swap::new(
        &GrumpkinPublicKeys::open(),
        &solver.secret_keys.public_keys(),
    )?;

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
fn solve_skips_an_open_intent_with_the_open_keys_turned_off() -> anyhow::Result<()> {
    let solver = solver(&Party::new(4), &GrumpkinSecretKeys::random())?;
    assert!(
        solver.open_keys.is_none(),
        "the solver of the tests has the open keys turned off"
    );
    let swap = Swap::new(
        &GrumpkinPublicKeys::open(),
        &solver.secret_keys.public_keys(),
    )?;

    let solution = swap.solve(&solver)?;

    assert_eq!(
        solution.skipped,
        [(blob_hash(&swap.alice), SkipReason::NoPayload)]
    );
    assert!(solution.partial.is_none());
    Ok(())
}

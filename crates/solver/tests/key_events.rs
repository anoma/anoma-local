//! The solver reads the payloads for the keys of the earlier key events of its identity next to the payloads for its
//! current keys (D7), so a rotation leaves no submission unread. Behind `slow-tests`: it needs nargo and bb.

#![cfg(feature = "slow-tests")]

mod common;

use anoma_discovery::GrumpkinSecretKeys;
use anoma_integration_test::fixtures::Party;
use anyhow::Context;
use common::{Swap, blob_hash, solver};

#[test]
fn solve_fills_an_intent_for_the_keys_of_an_earlier_key_event() -> anyhow::Result<()> {
    let mut solver = solver(&Party::new(4), &GrumpkinSecretKeys::random())?;
    let earlier = GrumpkinSecretKeys::random();
    let swap = Swap::new(&earlier.public_keys(), &solver.secret_keys.public_keys())?;
    solver.earlier_keys = vec![earlier];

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

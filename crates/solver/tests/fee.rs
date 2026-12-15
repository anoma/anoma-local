//! The solver takes the fee of a partial transaction with a fee payload for its keys (D8): Alice moves 3 of her 4
//! apples to Bob and leaves 1 apple as the fee. Behind `slow-tests`: it needs nargo, bb, forge and anvil, and the first
//! run makes the Groth16 setup.

#![cfg(feature = "slow-tests")]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anoma_arm::Scalar;
use anoma_arm::app_data::DeletionCriterion;
use anoma_arm::belt::MembershipPath;
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinSecretKeys};
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::{
    self, Party, belt, received, received_token, token, token_logic_ref,
};
use anoma_intent::FeePayload;
use anoma_intent_pool::{IntentPool, MemoryIntentPool, PooledSubmission, Submission};
use anoma_prover::action::{self, ActionWitness, Membership, ProvedAction};
use anoma_prover::transaction;
use anoma_solver::Solver;
use anoma_solver::cp_sat::CpSatMatcher;
use anoma_token::TokenLogic;
use anyhow::Context;
use tempfile::TempDir;

/// The apples of Alice.
const APPLES: u128 = 4;

/// The lifetime of the pool, longer than each test.
const POOL_LIFETIME: Duration = Duration::from_secs(3600);

/// The apples that Alice moves to Bob.
const MOVED: u128 = 3;

/// The apples that Alice leaves as the fee.
const FEE: u128 = APPLES - MOVED;

/// A change of one field of a fee payload.
type Change = fn(&mut FeePayload);

#[tokio::test(flavor = "multi_thread")]
async fn solve_takes_the_fee_with_its_surplus_action_and_the_chain_executes_the_transaction()
-> anyhow::Result<()> {
    let prover = fixtures::circuit_prover();
    let wrapper =
        fixtures::groth16_wrapper(&PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wrap-keys"))?;
    let work = TempDir::new()?;
    let chain = Chain::deploy(&wrapper.keys, work.path(), ANVIL_CHAIN_ID).await?;
    let [alice, bob, sally, apple] = [1u64, 2, 4, 1001].map(Party::new);
    let bob_keys = GrumpkinSecretKeys::random();
    let solver = solver(&sally);

    let mints = [fixtures::mint(
        &apple,
        token(&apple, APPLES, &alice, 11)?,
        21,
    )?];
    chain
        .execute(&transaction::prove(
            prover,
            &wrapper,
            &action::prove(prover, &mints[0])?,
            &chain.deployment,
        )?)
        .await?;
    let belt = belt(&mints)?;

    let (actions, fee) = move_with_fee(
        &mints[0],
        belt.path(0)?,
        &alice,
        (&bob, &bob_keys),
        &solver,
        FEE,
        101,
    )?;
    let mut pool = MemoryIntentPool::new(POOL_LIFETIME);
    let id = pool.submit(&Submission::new(actions)).await?.id;

    let solution = solver
        .solve(prover, &pool.submissions().await?, belt.root())?
        .context("the solver takes no fee")?;
    assert_eq!(solution.filled, [id]);
    assert!(solution.partial.is_balanced());
    assert!(
        fee.check(&actions_of(&pool, id).await?).is_ok(),
        "the premise is that the delta of the move is its fee"
    );

    let settlement = transaction::prove(prover, &wrapper, &solution.partial, &chain.deployment)?;
    chain.execute(&settlement).await?;
    assert_eq!(
        received(&settlement.actions, &bob_keys),
        [received_token(&apple, MOVED, &bob)]
    );
    assert_eq!(
        received(&settlement.actions, &solver.secret_keys),
        [received_token(&apple, FEE, &sally)],
        "the solver keeps the fee"
    );
    Ok(())
}

#[test]
fn solve_skips_a_partial_transaction_whose_delta_is_not_its_fee() -> anyhow::Result<()> {
    let [alice, bob, sally, apple] = [1u64, 2, 4, 1001].map(Party::new);
    let solver = solver(&sally);
    let mints = [fixtures::mint(
        &apple,
        token(&apple, APPLES, &alice, 11)?,
        21,
    )?];
    let belt = belt(&mints)?;
    let bob_keys = GrumpkinSecretKeys::random();

    let wrong_fees: [(&str, Change); 3] = [
        ("a larger fee", |fee| fee.quantity += 1),
        ("another kind", |fee| {
            fee.label_ref += anoma_arm::Fr::from(1u64)
        }),
        ("another rcv sum", |fee| fee.rcv_total += Scalar::from(1u64)),
    ];
    for (name, change) in wrong_fees {
        let (actions, _) = move_with_fee_payload(
            &mints[0],
            belt.path(0)?,
            &alice,
            (&bob, &bob_keys),
            &solver,
            FEE,
            101,
            change,
        )?;
        let pooled = [pooled(name, actions)];
        let solution = solver.solve(fixtures::circuit_prover(), &pooled, belt.root())?;
        assert!(solution.is_none(), "{name}: the solver takes the fee");
    }
    Ok(())
}

#[test]
fn solve_skips_a_fee_payload_for_another_solver() -> anyhow::Result<()> {
    let [alice, bob, sally, trent, apple] = [1u64, 2, 4, 6, 1001].map(Party::new);
    let other_solver = solver(&trent);
    let solver = solver(&sally);
    let mints = [fixtures::mint(
        &apple,
        token(&apple, APPLES, &alice, 11)?,
        21,
    )?];
    let belt = belt(&mints)?;
    let (actions, _) = move_with_fee(
        &mints[0],
        belt.path(0)?,
        &alice,
        (&bob, &GrumpkinSecretKeys::random()),
        &other_solver,
        FEE,
        101,
    )?;

    let pooled = [pooled("alice", actions)];
    let solution = solver.solve(fixtures::circuit_prover(), &pooled, belt.root())?;
    assert!(
        solution.is_none(),
        "the solver takes the fee of another solver"
    );
    Ok(())
}

/// The proved move of `owner`: it consumes the token of `mint` at `path` and creates the same kind for `receiver`, less
/// `fee`, with the fee payload for the keys of `solver` in the app data of the created token. `seed` makes the rcv.
fn move_with_fee(
    mint: &ActionWitness,
    path: MembershipPath,
    owner: &Party,
    receiver: (&Party, &GrumpkinSecretKeys),
    solver: &Solver<GrumpkinDiscovery, CpSatMatcher>,
    fee: u128,
    seed: u64,
) -> anyhow::Result<(Vec<ProvedAction>, FeePayload)> {
    move_with_fee_payload(mint, path, owner, receiver, solver, fee, seed, |_| {})
}

/// `move_with_fee` with a change of the fee payload after the actions.
#[expect(
    clippy::too_many_arguments,
    reason = "each argument is a part of the move"
)]
fn move_with_fee_payload(
    mint: &ActionWitness,
    path: MembershipPath,
    owner: &Party,
    (receiver, receiver_keys): (&Party, &GrumpkinSecretKeys),
    solver: &Solver<GrumpkinDiscovery, CpSatMatcher>,
    fee: u128,
    seed: u64,
    change: impl FnOnce(&mut FeePayload),
) -> anyhow::Result<(Vec<ProvedAction>, FeePayload)> {
    let consumed = fixtures::first_created(mint)?;
    let issuer_key_hash = consumed.label_ref;
    let created = anoma_arm::resource::Resource {
        value_ref: receiver.key_hash(),
        quantity: consumed.quantity - fee,
        nullifier_key_commitment: receiver.nullifier_key.commitment(),
        rand_seed: anoma_arm::Fr::from(seed),
        ..consumed
    };
    let mut witness = fixtures::action(
        consumed,
        owner.token_logic(),
        owner.nullifier_key,
        Membership::Persistent(path),
        created,
        Arc::new(TokenLogic::default()),
        seed,
    )?;
    let mut payload = FeePayload {
        logic_ref: token_logic_ref()?,
        label_ref: issuer_key_hash,
        quantity: fee,
        rcv_total: Scalar::from(seed),
    };
    change(&mut payload);
    let solver_keys = solver.secret_keys.public_keys();
    for created in witness.created_mut() {
        created.app_data = GrumpkinDiscovery.app_data(
            &receiver_keys.public_keys(),
            &created.resource.to_fields(),
            DeletionCriterion::Never,
        )?;
        payload.add_to(&mut created.app_data, &GrumpkinDiscovery, &solver_keys)?;
    }
    Ok((
        action::prove(fixtures::circuit_prover(), &witness)?.actions,
        payload,
    ))
}

/// The proved actions of a pooled partial transaction.
async fn actions_of(
    pool: &MemoryIntentPool,
    id: anoma_intent_pool::MemorySubmissionId,
) -> anyhow::Result<Vec<ProvedAction>> {
    pool.submissions()
        .await?
        .into_iter()
        .find(|pooled| pooled.id == id)
        .map(|pooled| pooled.submission.actions)
        .context("the pool has no such partial transaction")
}

/// The submission of a partial transaction that a test names, as a pool gives it.
fn pooled(name: &'static str, actions: Vec<ProvedAction>) -> PooledSubmission<&'static str> {
    PooledSubmission {
        id: name,
        submission: Submission::new(actions),
        expires_at: u64::MAX,
    }
}

/// A solver with new keys that trades tokens of the token logic and keeps its surplus for `owner`.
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

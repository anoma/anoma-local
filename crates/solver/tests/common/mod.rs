//! The parties, the solver and the submissions of the solver tests.

#![allow(dead_code, reason = "each test file uses a part of the helpers")]

use std::num::NonZeroU128;
use std::sync::Arc;

use anoma_arm::belt::MembershipPath;
use anoma_discovery::{GrumpkinDiscovery, GrumpkinSecretKeys};
use anoma_integration_test::fixtures::{self, Party};
use anoma_intent_pool::{PooledSubmission, Submission};
use anoma_prover::action::{ActionWitness, ProvedAction};
use anoma_solver::cp_sat::CpSatMatcher;
use anoma_solver::{Solver, SurplusOwner};
use anoma_token::TokenLogic;

pub type TestSolver = Solver<GrumpkinDiscovery, CpSatMatcher>;

/// The issuers of apples, bananas and cherries.
pub fn issuers() -> [Party; 3] {
    [1001, 1002, 1003].map(Party::new)
}

/// A solver with new keys that trades tokens of the token logic, and that creates its surplus and the fees for the
/// external identity of `owner` with the payload keys of `owner_keys`.
pub fn solver(owner: &Party, owner_keys: &GrumpkinSecretKeys) -> TestSolver {
    Solver {
        discovery: GrumpkinDiscovery,
        secret_keys: GrumpkinSecretKeys::random(),
        matcher: CpSatMatcher,
        surplus_owner: SurplusOwner {
            owner_key_hash: owner.key_hash(),
            nullifier_key_commitment: owner.nullifier_key.commitment(),
            public_keys: owner_keys.public_keys(),
        },
        token_logic: Arc::new(TokenLogic::default()),
    }
}

/// The submission of the actions as a pool gives it, with the name that a test gives it as its id.
pub fn pooled(name: &'static str, actions: Vec<ProvedAction>) -> PooledSubmission<&'static str> {
    PooledSubmission {
        id: name,
        submission: Submission::new(actions),
        expires_at: u64::MAX,
    }
}

/// The blob hash of the submission of the actions.
pub fn blob_hash(actions: &[ProvedAction]) -> [u8; 32] {
    Submission::new(actions.to_vec()).blob_hash()
}

/// The proved action of `owner` that gives up the token of `mint` at `path` for an intent that wants `want`, an issuer
/// and a quantity, for the keys of `receiver`. It leaves `fee` of the token as the explicit fee. The payload is for the
/// keys of the solver.
#[expect(
    clippy::too_many_arguments,
    reason = "each argument is a part of the intent"
)]
pub fn propose(
    mint: &ActionWitness,
    path: MembershipPath,
    owner: &Party,
    (want_issuer, want_quantity): (&Party, u128),
    receiver: &GrumpkinSecretKeys,
    fee: Option<NonZeroU128>,
    solver: &TestSolver,
    seed: u64,
) -> anyhow::Result<Vec<ProvedAction>> {
    fixtures::propose(
        fixtures::first_created(mint)?,
        owner,
        path,
        fixtures::terms(want_issuer, want_quantity, owner, seed)?,
        fee,
        receiver.public_keys(),
        &solver.secret_keys.public_keys(),
        seed,
    )
}

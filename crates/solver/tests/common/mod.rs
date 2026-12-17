//! The parties, the solver and the submissions of the solver tests.

#![allow(dead_code, reason = "each test file uses a part of the helpers")]

use std::collections::BTreeSet;
use std::num::NonZeroU128;
use std::sync::Arc;

use anoma_arm::app_data::DeletionCriterion;
use anoma_arm::belt::MembershipPath;
use anoma_arm::{Fr, Scalar};
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinPublicKeys, GrumpkinSecretKeys};
use anoma_integration_test::fixtures::{self, Party, token_logic_ref};
use anoma_intent::FeePayload;
use anoma_intent_pool::{MinimumFee, PooledSubmission, Submission, SubmissionType};
use anoma_prover::action::{self, ActionWitness, Membership, ProvedAction};
use anoma_solver::cp_sat::CpSatMatcher;
use anoma_solver::matching::KindRef;
use anoma_solver::{Solution, Solver, SurplusOwner};
use anoma_token::TokenLogic;

pub type TestSolver = Solver<GrumpkinDiscovery, CpSatMatcher>;

/// The issuers of apples, bananas and cherries.
pub fn issuers() -> [Party; 3] {
    [1001, 1002, 1003].map(Party::new)
}

/// A solver with new keys that trades tokens of the token logic, and that creates its surplus and the fees for the
/// external identity of `owner` with the payload keys of `owner_keys`. Its minimum fee is 0 for each type of
/// submission and each kind of the issuers. It has the open keys turned off.
pub fn solver(owner: &Party, owner_keys: &GrumpkinSecretKeys) -> anyhow::Result<TestSolver> {
    let mut minimum_fees = Vec::new();
    for submission_type in [SubmissionType::Intent, SubmissionType::Fee] {
        for issuer in &issuers() {
            minimum_fees.push(minimum_fee(submission_type, issuer, 0)?);
        }
    }
    Ok(Solver {
        discovery: GrumpkinDiscovery,
        secret_keys: GrumpkinSecretKeys::random(),
        earlier_keys: Vec::new(),
        open_keys: None,
        matcher: CpSatMatcher::default(),
        surplus_owner: SurplusOwner {
            owner_key_hash: owner.key_hash(),
            nullifier_key_commitment: owner.nullifier_key.commitment(),
            public_keys: owner_keys.public_keys(),
        },
        token_logic: Arc::new(TokenLogic::default()),
        minimum_fees,
    })
}

/// The kind of the tokens of `issuer`.
pub fn kind(issuer: &Party) -> anyhow::Result<KindRef> {
    Ok(KindRef {
        logic_ref: fixtures::token_logic_ref()?,
        label_ref: issuer.key_hash(),
    })
}

/// The minimum fee of `quantity` tokens of `issuer` for the submissions of `submission_type`.
pub fn minimum_fee(
    submission_type: SubmissionType,
    issuer: &Party,
    quantity: u128,
) -> anyhow::Result<MinimumFee> {
    let kind = kind(issuer)?;
    Ok(MinimumFee {
        submission_type,
        logic_ref: kind.logic_ref,
        label_ref: kind.label_ref,
        quantity,
    })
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
        &[solver.secret_keys.public_keys()],
        seed,
    )
}

/// The proved move of `owner`: it consumes the token of `mint` at `path` and creates the same kind for `receiver`, less
/// `fee`, with the fee payload for the keys of `solver` in the app data of the created token. `seed` makes the rcv.
pub fn move_with_fee(
    mint: &ActionWitness,
    path: MembershipPath,
    owner: &Party,
    receiver: (&Party, &GrumpkinSecretKeys),
    solver: &TestSolver,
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
pub fn move_with_fee_payload(
    mint: &ActionWitness,
    path: MembershipPath,
    owner: &Party,
    (receiver, receiver_keys): (&Party, &GrumpkinSecretKeys),
    solver: &TestSolver,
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

/// Two intents that balance together: Alice gives 4 apples for 3 bananas, with her payload for `alice_solver`, and Bob
/// gives 3 bananas for 4 apples, with his payload for `bob_solver`.
pub struct Swap {
    pub alice: Vec<ProvedAction>,
    pub bob: Vec<ProvedAction>,
    pub root: Fr,
}

impl Swap {
    pub fn new(
        alice_solver: &GrumpkinPublicKeys,
        bob_solver: &GrumpkinPublicKeys,
    ) -> anyhow::Result<Self> {
        let [alice, bob] = [1u64, 2].map(Party::new);
        let [apple, banana, _] = issuers();
        let (apples, bananas) = (4, 3);
        let mints = [
            fixtures::mint(&apple, fixtures::token(&apple, apples, &alice, 11)?, 21)?,
            fixtures::mint(&banana, fixtures::token(&banana, bananas, &bob, 12)?, 22)?,
        ];
        let belt = fixtures::belt(&mints)?;
        let alice_actions = fixtures::propose(
            fixtures::first_created(&mints[0])?,
            &alice,
            belt.path(0)?,
            fixtures::terms(&banana, bananas, &alice, 101)?,
            None,
            GrumpkinSecretKeys::random().public_keys(),
            &[*alice_solver],
            101,
        )?;
        let bob_actions = fixtures::propose(
            fixtures::first_created(&mints[1])?,
            &bob,
            belt.path(1)?,
            fixtures::terms(&apple, apples, &bob, 102)?,
            None,
            GrumpkinSecretKeys::random().public_keys(),
            &[*bob_solver],
            102,
        )?;
        Ok(Self {
            alice: alice_actions,
            bob: bob_actions,
            root: belt.root(),
        })
    }

    /// The solution of `solver` for the two intents, with no spent nullifier.
    pub fn solve(&self, solver: &TestSolver) -> anyhow::Result<Solution> {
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

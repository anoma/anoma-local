//! Measures the gas that a wrap, a transfer and an unwrap without fees, a transfer with change, and a split of one token
//! into three use on anvil with the Osaka hardfork, and prints it as a Markdown table. The created persistent tokens carry discovery app data for
//! their owners. A second table gives, for SC-009, the gas and the calldata bytes of a settlement of 2 and of 8 intents
//! by a solver, with the payload of each intent for one chosen solver and for two. It needs the compiled circuits, nargo,
//! bb, forge and anvil, as the slow tests do.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use alloy::consensus::Transaction as _;
use alloy::primitives::{Address, TxHash};
use alloy::providers::Provider;
use anoma_arm::app_data::DeletionCriterion;
use anoma_arm::belt::Belt;
use anoma_arm::resource::{NullifierKey, Resource};
use anoma_arm::{Fr, Scalar};
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinPublicKeys, GrumpkinSecretKeys};
use anoma_groth16_wrap::Groth16Wrapper;
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::{self, Party, token};
use anoma_intent_pool::{MinimumFee, PooledSubmission, Submission, SubmissionType};
use anoma_prover::PartialTransaction;
use anoma_prover::action::{self, ActionWitness, Membership};
use anoma_prover::transaction;
use anoma_solver::cp_sat::CpSatMatcher;
use anoma_solver::{Solver, SurplusOwner};
use anoma_token::TokenLogic;
use anyhow::{Context, ensure};
use tempfile::TempDir;

/// The base cost of a transaction.
const BASE_GAS: u64 = 21_000;

/// The tokens that each intent of a settlement gives up.
const OFFERED: u128 = 4;

/// The tokens that each intent of a settlement wants. The solver keeps the rest of each offer.
const WANTED: u128 = 3;

/// The numbers of intents of the settlements of SC-009.
const SETTLED_INTENTS: [usize; 2] = [2, 8];

type BenchSolver = Solver<GrumpkinDiscovery, CpSatMatcher>;

/// The commitment tree of the chain, as the executed transactions of the benchmark build it.
#[derive(Default)]
struct Tree {
    belt: Belt,
    leaves: usize,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let wrapper =
        fixtures::groth16_wrapper(&PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wrap-keys"))?;
    let work = TempDir::new()?;
    let chain = Chain::deploy(&wrapper.keys, work.path(), ANVIL_CHAIN_ID).await?;
    let groth16_verifier = chain.verifier.GROTH16_VERIFIER().call().await?;
    let [alice, bob, issuer] = [1u64, 2, 1001].map(Party::new);
    let [alice_keys, bob_keys] = [(); 2].map(|()| GrumpkinSecretKeys::random());
    let mut tree = Tree::default();

    // Four tokens of Alice, which the transfer, the unwrap, the transfer with change and the split consume.
    let held: Vec<ActionWitness> = [11, 12, 13, 14]
        .into_iter()
        .map(|seed| fixtures::mint(&issuer, token(&issuer, 5, &alice, seed)?, seed + 10))
        .collect::<anyhow::Result<_>>()?;
    execute(&chain, &wrapper, &mut tree, &held).await?;
    let held_tokens = held
        .iter()
        .map(fixtures::first_created)
        .collect::<anyhow::Result<Vec<_>>>()?;
    let spend = |index: usize, created: Resource, rcv: u64, tree: &Tree| {
        fixtures::action(
            held_tokens[index],
            alice.token_logic(),
            alice.nullifier_key,
            Membership::Persistent(tree.belt.path(index)?),
            created,
            bob.token_logic(),
            rcv,
        )
    };

    let mut executed = Vec::new();
    let wrap = [discoverable(
        fixtures::mint(&issuer, token(&issuer, 5, &alice, 15)?, 25)?,
        &alice_keys,
    )?];
    executed.push(("Wrap", execute(&chain, &wrapper, &mut tree, &wrap).await?));
    let transfer = [discoverable(
        spend(0, token(&issuer, 5, &bob, 16)?, 26, &tree)?,
        &bob_keys,
    )?];
    executed.push((
        "Transfer",
        execute(&chain, &wrapper, &mut tree, &transfer).await?,
    ));
    let ephemeral = Resource {
        is_ephemeral: true,
        ..token(&issuer, 5, &alice, 17)?
    };
    let unwrap = [spend(1, ephemeral, 27, &tree)?];
    executed.push((
        "Unwrap",
        execute(&chain, &wrapper, &mut tree, &unwrap).await?,
    ));
    // The change comes from an ephemeral token of quantity 0, which needs no signature.
    let change = ActionWitness::from_ephemeral(
        token(&issuer, 2, &alice, 18)?,
        0,
        NullifierKey(Fr::from(28u64)),
        alice.token_logic(),
        tree.belt.root(),
        Scalar::from(28u64),
    )?;
    let transfer_with_change = [
        discoverable(
            spend(2, token(&issuer, 3, &bob, 19)?, 29, &tree)?,
            &bob_keys,
        )?,
        discoverable(change, &alice_keys)?,
    ];
    executed.push((
        "Transfer with change",
        execute(&chain, &wrapper, &mut tree, &transfer_with_change).await?,
    ));
    let split = [discoverable(
        fixtures::split(
            held_tokens[3],
            alice.token_logic(),
            alice.nullifier_key,
            Membership::Persistent(tree.belt.path(3)?),
            &[
                token(&issuer, 1, &bob, 20)?,
                token(&issuer, 2, &bob, 21)?,
                token(&issuer, 2, &bob, 22)?,
            ],
            bob.token_logic(),
            30,
        )?,
        &bob_keys,
    )?];
    executed.push((
        "Split into three",
        execute(&chain, &wrapper, &mut tree, &split).await?,
    ));

    // SC-009: the solver settles 2 and 8 intents, half of them apples for bananas and half bananas for apples.
    let [apple, banana, sally] = [1002u64, 1003, 1004].map(Party::new);
    let solver = settlement_solver(&sally, [&apple, &banana])?;
    let payload_keys = [
        solver.secret_keys.public_keys(),
        GrumpkinSecretKeys::random().public_keys(),
    ];
    let mut settlements = Vec::new();
    for count in SETTLED_INTENTS {
        for (chosen, keys) in [
            ("one solver", &payload_keys[..1]),
            ("two solvers", &payload_keys[..]),
        ] {
            let hash = settle(
                &chain,
                &wrapper,
                &mut tree,
                &solver,
                [&apple, &banana],
                count,
                keys,
            )
            .await?;
            settlements.push((format!("{count} intents, {chosen}"), hash));
        }
    }

    print_table(&chain, &executed, groth16_verifier).await?;
    println!();
    print_table(&chain, &settlements, groth16_verifier).await
}

/// Prints the gas of each named transaction as a column of a Markdown table.
async fn print_table(
    chain: &Chain,
    executed: &[(impl AsRef<str>, TxHash)],
    groth16_verifier: Address,
) -> anyhow::Result<()> {
    let mut gas = Vec::new();
    for (name, hash) in executed {
        gas.push((
            name.as_ref(),
            Gas::of(chain, *hash, groth16_verifier).await?,
        ));
    }
    println!(
        "| Gas | {} |",
        gas.iter()
            .map(|(name, _)| *name)
            .collect::<Vec<_>>()
            .join(" | ")
    );
    println!("| --- |{}", " --- |".repeat(gas.len()));
    let columns: Vec<_> = gas.iter().map(|(_, gas)| gas.rows()).collect();
    for row in 0..columns[0].len() {
        let values: Vec<String> = columns
            .iter()
            .map(|column| column[row].1.to_string())
            .collect();
        println!("| {} | {} |", columns[0][row].0, values.join(" | "));
    }
    Ok(())
}

/// Mints a token for each of `count` new owners, the first half apples and the second half bananas, proves the intent of
/// each owner, which gives up its token for the other kind with the payload for each of `payload_keys`, and executes the
/// transaction in which the solver fills them. Returns the hash of that transaction.
async fn settle(
    chain: &Chain,
    wrapper: &Groth16Wrapper,
    tree: &mut Tree,
    solver: &BenchSolver,
    [apple, banana]: [&Party; 2],
    count: usize,
    payload_keys: &[GrumpkinPublicKeys],
) -> anyhow::Result<TxHash> {
    let first_leaf = tree.leaves;
    // The seeds of the earlier settlements are below the first leaf of this one.
    let seed = |index: usize| 10_000 + (first_leaf + index) as u64;
    let issuers = |index: usize| {
        if index < count / 2 {
            (apple, banana)
        } else {
            (banana, apple)
        }
    };
    let owners: Vec<Party> = (0..count).map(|index| Party::new(seed(index))).collect();
    let mints = owners
        .iter()
        .enumerate()
        .map(|(index, owner)| {
            let (offered, _) = issuers(index);
            fixtures::mint(
                offered,
                token(offered, OFFERED, owner, seed(index))?,
                seed(index),
            )
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    execute(chain, wrapper, tree, &mints).await?;
    let mut pooled = Vec::with_capacity(count);
    for (index, (owner, mint)) in owners.iter().zip(&mints).enumerate() {
        let (_, wanted) = issuers(index);
        let actions = fixtures::propose(
            fixtures::first_created(mint)?,
            owner,
            tree.belt.path(first_leaf + index)?,
            fixtures::terms(wanted, WANTED, owner, seed(index))?,
            None,
            GrumpkinSecretKeys::random().public_keys(),
            payload_keys,
            seed(index),
        )?;
        pooled.push(PooledSubmission {
            id: index,
            submission: Submission::new(actions),
            expires_at: u64::MAX,
        });
    }
    let solution = solver.solve(
        fixtures::circuit_prover(),
        &pooled,
        tree.belt.root(),
        &BTreeSet::new(),
    )?;
    ensure!(
        solution.filled.len() == count,
        "the solver fills each intent: {:?}",
        solution.skipped
    );
    let partial = solution.partial.context("the solver fills no intent")?;
    execute_partial(chain, wrapper, tree, &partial).await
}

/// A solver with new keys that fills the intents of tokens of `issuers` for no fee, and that creates its surplus for
/// `owner`.
fn settlement_solver(owner: &Party, issuers: [&Party; 2]) -> anyhow::Result<BenchSolver> {
    let keys = GrumpkinSecretKeys::random();
    let minimum_fees = issuers
        .iter()
        .map(|issuer| {
            Ok(MinimumFee {
                submission_type: SubmissionType::Intent,
                logic_ref: fixtures::token_logic_ref()?,
                label_ref: issuer.key_hash(),
                quantity: 0,
            })
        })
        .collect::<anyhow::Result<_>>()?;
    Ok(Solver {
        discovery: GrumpkinDiscovery,
        surplus_owner: SurplusOwner {
            owner_key_hash: owner.key_hash(),
            nullifier_key_commitment: owner.nullifier_key.commitment(),
            public_keys: keys.public_keys(),
        },
        secret_keys: keys,
        earlier_keys: Vec::new(),
        open_keys: None,
        matcher: CpSatMatcher::default(),
        token_logic: Arc::new(TokenLogic::default()),
        minimum_fees,
    })
}

/// The gas of an executed transaction.
struct Gas {
    total: u64,
    calldata_bytes: u64,
    /// The calldata cost of EIP-2028; EIP-7623 makes the transaction pay more only if its execution uses little gas.
    calldata: u64,
    groth16_verifier: u64,
}

impl Gas {
    /// The rows of the table: their names and values.
    fn rows(&self) -> [(&'static str, u64); 6] {
        [
            ("Calldata bytes", self.calldata_bytes),
            ("Base cost", BASE_GAS),
            ("Calldata", self.calldata),
            ("Groth16 verifier call", self.groth16_verifier),
            (
                "Rest of the AnomaVerifier",
                self.total - BASE_GAS - self.calldata - self.groth16_verifier,
            ),
            ("**Total**", self.total),
        ]
    }

    async fn of(chain: &Chain, hash: TxHash, groth16_verifier: Address) -> anyhow::Result<Self> {
        let provider = chain.verifier.provider();
        let receipt = provider
            .get_transaction_receipt(hash)
            .await?
            .with_context(|| format!("no receipt for {hash}"))?;
        let transaction = provider
            .get_transaction_by_hash(hash)
            .await?
            .with_context(|| format!("no transaction {hash}"))?;
        let input = transaction.input();
        let zero_bytes = input.iter().filter(|&&byte| byte == 0).count() as u64;
        let trace: serde_json::Value = provider
            .raw_request(
                "debug_traceTransaction".into(),
                (hash, serde_json::json!({ "tracer": "callTracer" })),
            )
            .await?;
        let groth16_verifier = trace["calls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|call| {
                call["to"]
                    .as_str()
                    .is_some_and(|to| to.eq_ignore_ascii_case(&groth16_verifier.to_string()))
            })
            .map(gas_used)
            .sum::<anyhow::Result<u64>>()?;
        Ok(Self {
            total: receipt.gas_used,
            calldata_bytes: input.len() as u64,
            calldata: 4 * zero_bytes + 16 * (input.len() as u64 - zero_bytes),
            groth16_verifier,
        })
    }
}

/// The action with app data that makes its created resource discoverable for the receiver of `keys`.
fn discoverable(
    mut witness: ActionWitness,
    keys: &GrumpkinSecretKeys,
) -> anyhow::Result<ActionWitness> {
    for created in witness.created_mut() {
        created.app_data = GrumpkinDiscovery.app_data(
            &keys.public_keys(),
            &created.resource.to_fields(),
            DeletionCriterion::Never,
        )?;
    }
    Ok(witness)
}

/// Proves and executes the transaction of the actions, adds their commitments to `tree`, and returns its hash.
async fn execute(
    chain: &Chain,
    wrapper: &Groth16Wrapper,
    tree: &mut Tree,
    witnesses: &[ActionWitness],
) -> anyhow::Result<TxHash> {
    let prover = fixtures::circuit_prover();
    let partial = witnesses
        .iter()
        .map(|witness| action::prove(prover, witness))
        .reduce(|composed, proved| Ok(composed?.compose(proved?)))
        .context("the transaction has no action")??;
    execute_partial(chain, wrapper, tree, &partial).await
}

/// Proves and executes the transaction of the partial transaction, adds its commitments to `tree`, and returns its hash.
async fn execute_partial(
    chain: &Chain,
    wrapper: &Groth16Wrapper,
    tree: &mut Tree,
    partial: &PartialTransaction,
) -> anyhow::Result<TxHash> {
    let transaction = transaction::prove(
        fixtures::circuit_prover(),
        wrapper,
        partial,
        &chain.deployment,
    )?;
    let receipt = chain.execute(&transaction).await?;
    let commitments: Vec<Fr> = partial
        .actions
        .iter()
        .flat_map(|proved| proved.action.commitments())
        .collect();
    tree.belt.append(&commitments)?;
    tree.leaves += commitments.len();
    Ok(receipt.transaction_hash)
}

/// The gas that a call of a `callTracer` trace uses, which the trace gives as a hexadecimal string.
fn gas_used(call: &serde_json::Value) -> anyhow::Result<u64> {
    let hex = call["gasUsed"]
        .as_str()
        .with_context(|| format!("the call {call} has no gas"))?;
    Ok(u64::from_str_radix(hex.trim_start_matches("0x"), 16)?)
}

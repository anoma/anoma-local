//! Measures the times of D13 of spec 001 on anvil and prints them as Markdown tables: each step from the start of a
//! rotation for a theft to the scan that finds its moves settled, for 1, 8 and 32 tokens (SC-008), then the scan time of
//! the whole settlement chain against the number of discovery keys, and the restore time of an identity that rotated
//! three times. It needs the compiled circuits, nargo, bb, forge and anvil, as the slow tests do.

#[path = "../tests/common/mod.rs"]
mod common;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use anoma_arm::action::MAX_RESOURCES;
use anoma_arm::app_data::DeletionCriterion;
use anoma_arm::belt::Belt;
use anoma_arm::resource::{NullifierKey, Resource};
use anoma_arm::{Fr, Scalar};
use anoma_discovery::{Discovery, GrumpkinDiscovery};
use anoma_groth16_wrap::Groth16Wrapper;
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::{self, Party};
use anoma_prover::PartialTransaction;
use anoma_prover::action::{self, Membership};
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::ExternalIdentity;
use anoma_wallet::rotation::RotationReason;
use anoma_wallet::store::{IdentityKind, StoreTx, UnpublishedIdentityRecord, WalletStore};
use anoma_wallet::submit::EthereumKeyEventSubmitter;
use anoma_wallet::{TokenKind, Wallet};
use anyhow::{Context, ensure};
use tempfile::TempDir;

/// The numbers of tokens that a rotation moves (SC-008).
const TOKEN_COUNTS: [usize; 3] = [1, 8, 32];

/// The numbers of discovery keys of the identity that scans: the key of its inception and its unpublished external
/// identities.
const KEY_COUNTS: [u32; 4] = [1, 10, 100, 1_000];

/// The rotations of the identity that the restore restores.
const ROTATIONS: u64 = 3;

/// The quantity of each minted token.
const QUANTITY: u128 = 10;

/// The fee of each move.
const FEE: u128 = 1;

/// The number of times that each scan and the restore run. The table shows the median.
const ROUNDS: usize = 3;

/// The steps of a rotation, in their order.
const STEPS: [&str; 6] = [
    "Sign the key event and plan the moves",
    "Create the account and rotate it on the home chain",
    "Prove the moves and put them in the pool",
    "Solve: check the moves and prove the action of the fees",
    "Prove the settlement and execute it",
    "Scan",
];

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let wrapper =
        fixtures::groth16_wrapper(&PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wrap-keys"))?;
    let work = TempDir::new()?;
    // The settlement chain is the home chain.
    let chain = Chain::deploy(&wrapper.keys, work.path(), ANVIL_CHAIN_ID).await?;
    let [sally, apple] = [4u64, 1001].map(Party::new);
    let kind = TokenKind {
        logic_ref: fixtures::token_logic_ref()?,
        label_ref: apple.key_hash(),
    };
    let mut solver = common::solver(&sally);
    solver.minimum_fees = vec![common::fee_minimum(kind, FEE)];

    // One transaction mints the tokens of each rotation for key event 0 of its identity, and a token for each key event
    // of the identity that the restore finds.
    let rotating = TOKEN_COUNTS.map(|_| RecoveryPhrase::generate());
    let restored = RecoveryPhrase::generate();
    let mut owners = Vec::new();
    for (phrase, count) in rotating.iter().zip(TOKEN_COUNTS) {
        let owner = phrase.internal_identity(0, 0)?.external_identity();
        owners.extend(std::iter::repeat_n(owner, count));
    }
    for sequence_number in 0..=ROTATIONS {
        owners.push(
            restored
                .internal_identity(0, sequence_number)?
                .external_identity(),
        );
    }
    mint(&chain, &wrapper, &apple, kind, &owners).await?;
    common::put_key_events(&chain, &restored, 0, ROTATIONS).await?;

    let mut rotations = Vec::new();
    for (phrase, count) in rotating.iter().zip(TOKEN_COUNTS) {
        rotations.push(
            rotate(&chain, &wrapper, &solver, phrase, kind, count)
                .await
                .with_context(|| format!("rotate the keys of an identity with {count} tokens"))?,
        );
    }

    // The scans and the restore read the whole settlement chain after the rotations.
    let mut scans = Vec::new();
    for keys in KEY_COUNTS {
        let mut times = Vec::new();
        for _ in 0..ROUNDS {
            times.push(
                scan(&chain, keys)
                    .await
                    .with_context(|| format!("scan with {keys} discovery keys"))?,
            );
        }
        scans.push((keys, median(times)));
    }
    let mut restores = Vec::new();
    for _ in 0..ROUNDS {
        restores.push(
            restore(&chain, &restored)
                .await
                .context("restore the identity that rotated three times")?,
        );
    }
    let created = created_resources(&chain).await?;

    println!(
        "| Step of a rotation, time (s) | {} |",
        TOKEN_COUNTS.map(tokens).join(" | ")
    );
    println!("| --- |{}", " --- |".repeat(TOKEN_COUNTS.len()));
    for (step, name) in STEPS.iter().enumerate() {
        let times = rotations.iter().map(|times| seconds(times[step]));
        println!("| {name} | {} |", times.collect::<Vec<_>>().join(" | "));
    }
    let totals = rotations.iter().map(|times| seconds(times.iter().sum()));
    println!("| **Total** | {} |", totals.collect::<Vec<_>>().join(" | "));
    println!();
    println!(
        "| Read of the settlement chain with {created} created resources, median of {ROUNDS} | Time (s) |"
    );
    println!("| --- | --- |");
    for (keys, time) in scans {
        let noun = if keys == 1 { "key" } else { "keys" };
        println!("| Scan with {keys} discovery {noun} | {} |", seconds(time));
    }
    println!(
        "| Restore of an identity that rotated {ROTATIONS} times, with a token for each key event | {} |",
        seconds(median(restores))
    );
    Ok(())
}

/// One transaction that mints a token of `QUANTITY` of `issuer` for each owner, with the discovery payload of the owner.
/// Each action creates at most `MAX_RESOURCES - 1` tokens from one ephemeral token.
async fn mint(
    chain: &Chain,
    wrapper: &Groth16Wrapper,
    issuer: &Party,
    kind: TokenKind,
    owners: &[ExternalIdentity],
) -> anyhow::Result<()> {
    let mut partial = PartialTransaction {
        actions: Vec::new(),
        rcv_total: Scalar::from(0u64),
    };
    for (rcv, owners) in (21u64..).zip(owners.chunks(MAX_RESOURCES - 1)) {
        let created: Vec<Resource> = owners
            .iter()
            .map(|owner| common::token(kind, QUANTITY, owner))
            .collect();
        let source = NullifierKey(Fr::from(rcv));
        let ephemeral = Resource {
            quantity: created.iter().map(|token| token.quantity).sum(),
            nullifier_key_commitment: source.commitment(),
            is_ephemeral: true,
            ..created[0]
        };
        let mut witness = fixtures::split(
            ephemeral,
            issuer.token_logic(),
            source,
            Membership::Ephemeral {
                root: Belt::default().root(),
            },
            &created,
            issuer.token_logic(),
            rcv,
        )?;
        for (created, owner) in witness.created_mut().zip(owners) {
            created.app_data = GrumpkinDiscovery.app_data(
                &owner.grumpkin_public_keys(),
                &created.resource.to_fields(),
                DeletionCriterion::Never,
            )?;
        }
        partial = partial.compose(action::prove(fixtures::circuit_prover(), &witness)?);
    }
    common::settle(chain, wrapper, &partial).await?;
    Ok(())
}

/// The time of each step of a rotation for a theft of identity 0 of the phrase, which holds `tokens` tokens: from the
/// start of the rotation to the scan that finds each move settled. The submitter creates the account, then rotates it.
async fn rotate(
    chain: &Chain,
    wrapper: &Groth16Wrapper,
    solver: &common::TestSolver,
    phrase: &RecoveryPhrase,
    kind: TokenKind,
    tokens: usize,
) -> anyhow::Result<[Duration; STEPS.len()]> {
    let mut wallet = common::wallet(chain).await?;
    wallet.create_identity(phrase)?;
    let found = wallet.scan().await?.found.len();
    ensure!(
        found == tokens,
        "the wallet finds {found} of {tokens} tokens"
    );
    wallet.set_fee_policy(kind, FEE)?;
    let submitter = EthereumKeyEventSubmitter::new(chain.provider(), chain.home);

    let mut times = [Duration::ZERO; STEPS.len()];
    let mut start = Instant::now();
    let rotation = wallet.rotate(0, phrase, RotationReason::Theft)?;
    times[0] = lap(&mut start);
    wallet
        .submit_key_event(&rotation.signed, &submitter)
        .await?;
    times[1] = lap(&mut start);
    let sent = wallet
        .send_moves(&rotation.moves, &common::choice(solver))
        .await?;
    times[2] = lap(&mut start);
    let blob_hashes: Vec<_> = sent.iter().map(|sent| sent.submission.blob_hash).collect();
    let partial =
        common::solve(chain, solver, &common::pooled(&wallet, &blob_hashes).await?).await?;
    times[3] = lap(&mut start);
    common::settle(chain, wrapper, &partial).await?;
    times[4] = lap(&mut start);
    let settled = wallet.scan().await?.settled.len();
    times[5] = lap(&mut start);

    ensure!(
        rotation.moves.len() == tokens && settled == tokens,
        "the rotation makes {} moves and the scan finds {settled} settled, not one for each of the {tokens} tokens",
        rotation.moves.len()
    );
    Ok(times)
}

/// The time of a scan of the whole settlement chain by a new wallet with an identity of a new phrase, which has `keys`
/// discovery keys: the key of its inception and `keys - 1` unpublished external identities.
async fn scan(chain: &Chain, keys: u32) -> anyhow::Result<Duration> {
    let phrase = RecoveryPhrase::generate();
    let mut wallet = common::wallet(chain).await?;
    wallet.create_identity(&phrase)?;
    let derivation_secret = phrase.derivation_secret(0, 0)?;
    let unpublished = (0..keys - 1)
        .map(|index| {
            Ok(UnpublishedIdentityRecord {
                identity: 0,
                sequence_number: 0,
                index,
                external_identity: derivation_secret
                    .unpublished_identity(index)?
                    .external_identity(),
                intent: None,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    let (mut store, parts) = wallet.into_parts();
    store.transaction(|tx| {
        unpublished
            .iter()
            .try_for_each(|record| tx.put_unpublished_identity(record))
    })?;
    let mut wallet = Wallet::open(store, parts).await?;

    let start = Instant::now();
    let found = wallet.scan().await?.found.len();
    let elapsed = start.elapsed();
    ensure!(found == 0, "the identity of a new phrase has no resource");
    Ok(elapsed)
}

/// The time of the restore of the identity of the phrase into a new wallet. The identity rotated `ROTATIONS` times and
/// has a token for each key event.
async fn restore(chain: &Chain, phrase: &RecoveryPhrase) -> anyhow::Result<Duration> {
    let mut wallet = common::wallet(chain).await?;
    let start = Instant::now();
    let report = wallet.restore(phrase, IdentityKind::Owner).await?;
    let elapsed = start.elapsed();
    let sequence_numbers: Vec<u64> = report
        .identities
        .iter()
        .map(|identity| identity.sequence_number)
        .collect();
    ensure!(
        sequence_numbers == [ROTATIONS] && report.resources.len() == ROTATIONS as usize + 1,
        "the restore finds identities with the sequence numbers {sequence_numbers:?} and {} resources",
        report.resources.len()
    );
    Ok(elapsed)
}

/// The number of resources that the settlement chain created: the commitments that a new wallet reads.
async fn created_resources(chain: &Chain) -> anyhow::Result<usize> {
    let mut wallet = common::wallet(chain).await?;
    wallet.scan().await?;
    let (mut store, _) = wallet.into_parts();
    Ok(store.transaction(|tx| tx.commitments())?.len())
}

/// The time since `start`, and sets `start` to now.
fn lap(start: &mut Instant) -> Duration {
    let now = Instant::now();
    let elapsed = now - *start;
    *start = now;
    elapsed
}

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times[times.len() / 2]
}

fn seconds(time: Duration) -> String {
    format!("{:.2}", time.as_secs_f64())
}

fn tokens(count: usize) -> String {
    if count == 1 {
        "1 token".to_string()
    } else {
        format!("{count} tokens")
    }
}

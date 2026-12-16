//! User Story 3 end to end (quickstart.md, Rotation, scenario 6): after a planned rotation with an open intent, the
//! intent stays open and a solver fills it (SC-011), and the other resource moves to the new keys in the same
//! transaction. The fill arrives at the unpublished external identity of the earlier key, and the scan moves it. Behind
//! `slow-tests`: it needs nargo, bb, forge and anvil, and the first run makes the Groth16 setup.

#![cfg(feature = "slow-tests")]

mod common;

use std::path::PathBuf;

use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::{self, Party};
use anoma_intent_pool::{MinimumFee, SubmissionType};
use anoma_prover::{PartialTransaction, action};
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::intents::Tokens;
use anoma_wallet::rotation::RotationReason;
use anoma_wallet::store::{IntentState, MemoryStore};
use anoma_wallet::submit::EthereumKeyEventSubmitter;
use anoma_wallet::transaction::{Balance, Fee, Move};
use anoma_wallet::{TokenKind, Wallet, WalletParts};
use anyhow::Context;
use common::RpcWallet;
use tempfile::TempDir;

/// The apples that the intent offers, and the other apples of the identity.
const OFFERED: u128 = 4;
const OTHER: u128 = 3;

/// The bananas that the intent wants, which the counterparty offers.
const WANTED: u128 = 2;

/// The fee of each move.
const FEE: u128 = 1;

#[tokio::test(flavor = "multi_thread")]
async fn after_a_planned_rotation_the_open_intent_settles_and_the_other_resources_move()
-> anyhow::Result<()> {
    let prover = fixtures::circuit_prover();
    let wrapper =
        fixtures::groth16_wrapper(&PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wrap-keys"))?;
    let work = TempDir::new()?;
    // The settlement chain is the home chain.
    let chain = Chain::deploy(&wrapper.keys, work.path(), ANVIL_CHAIN_ID).await?;
    let [sally, apple_issuer, banana_issuer] = [4u64, 1001, 1002].map(Party::new);
    let mut solver = common::solver(&sally);
    let choice = common::choice(&solver);
    let (phrase, counterparty_phrase) = (RecoveryPhrase::generate(), RecoveryPhrase::generate());
    // The scan of the wallet sends the move of a late resource to the solver.
    let mut wallet = Wallet::create(
        MemoryStore::default(),
        WalletParts {
            move_solvers: choice.clone(),
            ..common::parts(&chain, &chain)
        },
    )
    .await?;
    let mut counterparty = common::wallet(&chain).await?;
    wallet.create_identity(&phrase)?;
    counterparty.create_identity(&counterparty_phrase)?;
    let [apple, banana] = [&apple_issuer, &banana_issuer].map(|issuer| {
        fixtures::token_logic_ref().map(|logic_ref| TokenKind {
            logic_ref,
            label_ref: issuer.key_hash(),
        })
    });
    let (apple, banana) = (apple?, banana?);

    // One transaction mints the apples of the identity and the bananas of the counterparty.
    let owner = phrase.internal_identity(0, 0)?.external_identity();
    let counterparty_owner = counterparty_phrase
        .internal_identity(0, 0)?
        .external_identity();
    let mut mints = PartialTransaction {
        actions: Vec::new(),
        rcv_total: anoma_arm::Scalar::from(0u64),
    };
    for (rcv, (issuer, kind, quantity, owner)) in (21u64..).zip([
        (&apple_issuer, apple, OFFERED, &owner),
        (&apple_issuer, apple, OTHER, &owner),
        (&banana_issuer, banana, WANTED, &counterparty_owner),
    ]) {
        let mint = common::mint(issuer, common::token(kind, quantity, owner), owner, rcv)?;
        mints = mints.compose(action::prove(prover, &mint)?);
    }
    common::settle(&chain, &wrapper, &mints).await?;
    wallet.scan().await?;
    counterparty.scan().await?;

    // The intent takes the largest resources first, so it offers the resource of 4 apples.
    let intent = wallet
        .create_intent(
            0,
            tokens(apple, OFFERED),
            tokens(banana, WANTED),
            None,
            None,
            &choice,
        )
        .await?;
    let other = wallet
        .resources()?
        .into_iter()
        .find(|record| !intent.offered.contains(&record.commitment))
        .context("the identity has a resource that the intent does not offer")?;
    assert_eq!(
        other.resource.quantity, OTHER,
        "the premise is that the intent offers the resource of 4 apples"
    );
    wallet.set_fee_policy(apple, FEE)?;
    wallet.set_fee_policy(banana, FEE)?;
    // The solver fills the intents of the kinds with no fee, and the moves with the fee of the policy.
    solver.minimum_fees = [apple, banana]
        .into_iter()
        .flat_map(|kind| {
            [
                MinimumFee {
                    submission_type: SubmissionType::Intent,
                    logic_ref: kind.logic_ref,
                    label_ref: kind.label_ref,
                    quantity: 0,
                },
                common::fee_minimum(kind, FEE),
            ]
        })
        .collect();

    let rotation = wallet.rotate(0, &phrase, RotationReason::Planned)?;
    assert_eq!(
        rotation.moves,
        [Move {
            consumed: vec![other.commitment],
            fee: Fee {
                kind: apple,
                quantity: FEE,
            },
        }],
        "a planned rotation moves only the resources that no open intent offers"
    );
    assert_eq!(rotation.voided_intents, Vec::<u64>::new());
    wallet
        .submit_key_event(
            &rotation.signed,
            &EthereumKeyEventSubmitter::new(chain.provider(), chain.home),
        )
        .await?;
    let sent = wallet.send_moves(&rotation.moves, &choice).await?;
    wallet.scan().await?;
    assert_eq!(intent_state(&mut wallet, intent.intent)?, IntentState::Open);

    // SC-011: the solver fills the intent with the intent of the counterparty, and settles the move in the same
    // transaction.
    let counter = counterparty
        .create_intent(
            0,
            tokens(banana, WANTED),
            tokens(apple, OFFERED),
            None,
            None,
            &choice,
        )
        .await?;
    let mut pooled = common::pooled(
        &wallet,
        &[intent.submission.blob_hash, sent[0].submission.blob_hash],
    )
    .await?;
    pooled.extend(common::pooled(&counterparty, &[counter.submission.blob_hash]).await?);
    common::settle(
        &chain,
        &wrapper,
        &common::solve(&chain, &solver, &pooled).await?,
    )
    .await?;

    let report = wallet.scan().await?;
    assert_eq!(report.settled_intents, [intent.intent]);
    assert_eq!(report.settled, [sent[0].transaction]);
    assert_eq!(counterparty.scan().await?.settled_intents, [counter.intent]);
    let fill = report
        .found
        .iter()
        .find(|record| record.resource.label_ref == banana.label_ref)
        .context("the wallet finds the fill of the intent")?;
    assert_eq!(
        (fill.owner.sequence_number, fill.owner.unpublished.is_some()),
        (0, true),
        "the fill arrives at the unpublished external identity of key event 0"
    );
    let [late_move] = report.moves.as_slice() else {
        anyhow::bail!("the scan moves the fill to the new keys: {report:?}")
    };
    let record = wallet
        .transactions()?
        .into_iter()
        .find(|record| record.id == *late_move)
        .context("the wallet keeps the move of the fill")?;
    assert_eq!(record.consumed, [fill.commitment]);
    let balances = wallet.balances(Some(0))?;
    assert_eq!(
        balances.get(&apple),
        Some(&Balance {
            unspent: OTHER - FEE,
            spent: OFFERED + OTHER,
            ..Balance::default()
        })
    );
    assert_eq!(
        balances.get(&banana),
        Some(&Balance {
            reserved: WANTED,
            ..Balance::default()
        })
    );
    Ok(())
}

fn intent_state(wallet: &mut RpcWallet, intent: u64) -> anyhow::Result<IntentState> {
    wallet
        .intents()?
        .into_iter()
        .find(|record| record.id == intent)
        .map(|record| record.state)
        .context("the wallet has the intent")
}

fn tokens(kind: TokenKind, quantity: u128) -> Tokens {
    Tokens { kind, quantity }
}

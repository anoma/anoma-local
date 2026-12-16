//! User Story 2 end to end (quickstart.md, End-to-end checks): a wallet puts 8 intents that balance in pairs and 8
//! transfers that leave a fee in a pool for one solver, with a transfer whose resource another wallet of the identity
//! spent, a transfer with a changed proof, and a transfer whose fee is below the minimum fee. The solver service settles
//! the 16 valid submissions in one transaction (SC-003) and keeps the fees. The AnomaVerifier reverts a transaction
//! with a nullifier that is on chain, so the receipt that shows success shows that the transaction holds no nullifier
//! that was on chain at the second scan (SC-004). The transfer below the minimum fee stays open, and the wallet shows
//! it as not settled. Behind `slow-tests`: it needs nargo, bb, forge and anvil, and the first run makes the Groth16
//! setup.

#![cfg(feature = "slow-tests")]

mod common;

use std::collections::BTreeMap;

use anoma_arm::Fr;
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::Party;
use anoma_intent_pool::{IntentPool, MinimumFee, SubmissionType};
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::intents::Tokens;
use anoma_wallet::store::SubmissionState;
use anoma_wallet::transaction::Fee;
use anoma_wallet::{SolverChoice, TokenKind};
use anyhow::Context;
use common::service::{self, LocalPool};
use tempfile::TempDir;

/// The kinds of tokens of the intents; intent `i` gives up kind `i` for kind `i ^ 1`.
const KINDS: usize = 8;

/// The transfers that leave a fee and settle.
const TRANSFERS: usize = 8;

/// The tokens of each resource that a mint gives.
const MINTED: u128 = 5;

/// The tokens that each intent gives up and wants.
const OFFERED: u128 = 3;

/// The tokens that each transfer gives to the receiver.
const TRANSFERRED: u128 = 3;

/// The minimum fee of the solver for a transfer, and the fee of each transfer that settles.
const FEE: u128 = 2;

#[tokio::test(flavor = "multi_thread")]
async fn the_solver_service_settles_eight_intents_and_eight_transfers_that_leave_a_fee()
-> anyhow::Result<()> {
    let wrapper = service::wrapper()?;
    let work = TempDir::new()?;
    // The settlement chain is the home chain.
    let chain = Chain::deploy(&wrapper.keys, work.path(), ANVIL_CHAIN_ID).await?;
    let pool = LocalPool::new().await?;
    // Issuer `KINDS` issues the kind of the transfer whose resource another wallet spends.
    let issuers: Vec<Party> = (0..=KINDS as u64)
        .map(|index| Party::new(1001 + index))
        .collect();
    let kinds = issuers
        .iter()
        .map(common::kind)
        .collect::<anyhow::Result<Vec<_>>>()?;
    let spent_kind = kinds[KINDS];
    let minimum_fees = kinds[..KINDS]
        .iter()
        .map(|kind| (SubmissionType::Intent, kind, 0))
        .chain([
            (SubmissionType::Fee, &kinds[0], FEE),
            (SubmissionType::Fee, &spent_kind, FEE),
        ])
        .map(|(submission_type, kind, quantity)| MinimumFee {
            submission_type,
            logic_ref: kind.logic_ref,
            label_ref: kind.label_ref,
            quantity,
        })
        .collect();
    let solver_phrase = RecoveryPhrase::generate();
    let mut service = service::service(
        &chain,
        &solver_phrase,
        vec![pool.connect().await?],
        minimum_fees,
        false,
    )
    .await?;
    let choice = SolverChoice::keys(service.identity().await?.payload_keys);

    // Alice and her second wallet of the same phrase, and Mallory, whose wallet puts its submissions in a pool in
    // memory, from which the test takes one to change.
    let phrase = RecoveryPhrase::generate();
    let mut alice = common::wallet_with_pools(&chain, vec![pool.connect().await?]).await?;
    alice.create_identity(&phrase)?;
    let receiver = alice.create_identity(&phrase)?;
    let mut twin = common::wallet_with_pools(&chain, vec![pool.connect().await?]).await?;
    twin.create_identity(&phrase)?;
    let mallory_phrase = RecoveryPhrase::generate();
    let mut mallory = common::wallet(&chain).await?;
    mallory.create_identity(&mallory_phrase)?;
    let owner = phrase.internal_identity(0, 0)?.external_identity();
    let mallory_owner = mallory_phrase.internal_identity(0, 0)?.external_identity();
    // One resource of each kind for the intents, one of kind 0 for each transfer and for the transfer below the minimum
    // fee, one of the spent kind, and one of kind 0 for Mallory.
    let mut mints: Vec<(&Party, _)> = issuers[..KINDS]
        .iter()
        .map(|issuer| (issuer, &owner))
        .collect();
    mints.extend((0..=TRANSFERS).map(|_| (&issuers[0], &owner)));
    mints.push((&issuers[KINDS], &owner));
    mints.push((&issuers[0], &mallory_owner));
    common::mint_each(&chain, &wrapper, &mints, MINTED).await?;
    alice.scan().await?;
    twin.scan().await?;
    mallory.scan().await?;

    // The second wallet spends the resource of the spent kind, and Alice does not scan before she sends it too.
    let fee_of = |kind: TokenKind, quantity: u128| Fee { kind, quantity };
    let twin_transfer = twin
        .transfer(
            0,
            &receiver.identifier_string,
            spent_kind,
            MINTED - FEE,
            fee_of(spent_kind, FEE),
            &choice,
        )
        .await?;
    let report = service::round(&mut service, &chain).await?;
    assert_eq!(
        (report.filled, report.sent.is_some()),
        (1, true),
        "{report:?}"
    );
    assert_eq!(twin.scan().await?.settled, [twin_transfer.transaction]);

    let mut intents = Vec::new();
    for (index, kind) in kinds[..KINDS].iter().enumerate() {
        intents.push(
            alice
                .create_intent(
                    0,
                    tokens(*kind, OFFERED),
                    tokens(kinds[index ^ 1], OFFERED),
                    None,
                    None,
                    &choice,
                )
                .await?,
        );
    }
    let mut transfers = Vec::new();
    for _ in 0..TRANSFERS {
        transfers.push(
            alice
                .transfer(
                    0,
                    &receiver.identifier_string,
                    kinds[0],
                    TRANSFERRED,
                    fee_of(kinds[0], FEE),
                    &choice,
                )
                .await?,
        );
    }
    let below = alice
        .transfer(
            0,
            &receiver.identifier_string,
            kinds[0],
            TRANSFERRED,
            fee_of(kinds[0], FEE - 1),
            &choice,
        )
        .await?;
    let spent = alice
        .transfer(
            0,
            &receiver.identifier_string,
            spent_kind,
            MINTED - FEE,
            fee_of(spent_kind, FEE),
            &choice,
        )
        .await?;
    let mallory_transfer = mallory
        .transfer(
            0,
            &receiver.identifier_string,
            kinds[0],
            TRANSFERRED,
            fee_of(kinds[0], FEE),
            &choice,
        )
        .await?;
    let mut changed = mallory.parts().pools[0]
        .submissions()
        .await?
        .into_iter()
        .find(|pooled| pooled.submission.blob_hash() == mallory_transfer.submission.blob_hash)
        .context("the pool of Mallory has the transfer")?
        .submission;
    changed.actions[0].compliance_proof.fields[0] += Fr::from(1u64);
    pool.connect().await?.submit(&changed).await?;

    // SC-003 and SC-004.
    let report = service::round(&mut service, &chain).await?;
    assert_eq!(
        report.read,
        1 + KINDS + TRANSFERS + 3,
        "the round reads each submission: {report:?}"
    );
    assert_eq!(
        report.skipped,
        BTreeMap::from([
            ("below the minimum fee", 1),
            ("invalid proof", 1),
            ("spent", 2)
        ]),
        "the settled transfer of the second wallet, and the transfer of its resource, are spent"
    );
    assert_eq!(report.filled, KINDS + TRANSFERS, "{report:?}");
    assert!(report.sent.is_some(), "{report:?}");

    let scan = alice.scan().await?;
    let mut settled_intents = scan.settled_intents.clone();
    settled_intents.sort();
    assert_eq!(
        settled_intents,
        intents
            .iter()
            .map(|intent| intent.intent)
            .collect::<Vec<_>>()
    );
    let mut settled = scan.settled.clone();
    settled.sort();
    assert_eq!(
        settled,
        transfers
            .iter()
            .map(|transfer| transfer.transaction)
            .collect::<Vec<_>>()
    );
    assert_eq!(scan.failed, [spent.transaction]);
    let below_state = alice
        .submissions()?
        .into_iter()
        .find(|record| record.blob_hash == below.submission.blob_hash)
        .map(|record| record.state);
    assert_eq!(
        below_state,
        Some(SubmissionState::Open),
        "the transfer below the minimum fee is not settled"
    );
    let received = alice.balances(Some(receiver.index))?;
    assert_eq!(
        received.get(&kinds[0]).map(|balance| balance.unspent),
        Some(TRANSFERRED * TRANSFERS as u128)
    );
    assert_eq!(
        received.get(&spent_kind).map(|balance| balance.unspent),
        Some(MINTED - FEE)
    );

    let mut solver_view = common::wallet(&chain).await?;
    solver_view.create_identity(&solver_phrase)?;
    solver_view.scan().await?;
    let fees = solver_view.balances(Some(0))?;
    assert_eq!(
        fees.get(&kinds[0]).map(|balance| balance.unspent),
        Some(FEE * TRANSFERS as u128),
        "the solver identity keeps the fee of each transfer"
    );
    assert_eq!(
        fees.get(&spent_kind).map(|balance| balance.unspent),
        Some(FEE)
    );
    Ok(())
}

fn tokens(kind: TokenKind, quantity: u128) -> Tokens {
    Tokens { kind, quantity }
}

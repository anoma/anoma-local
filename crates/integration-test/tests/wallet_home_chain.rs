//! FR-028 end to end (quickstart.md, Home chain): the factory is on a home chain, and the verifier is on a separate
//! settlement chain with another chain ID. A sender on the settlement chain sends tokens to one identifier before and
//! after a rotation on the home chain. Each resource binds the external identity that is current on the home chain, and
//! the settlement chain has no account of the identity (SC-014). Behind `slow-tests`: it needs nargo, bb, forge and
//! anvil, and the first run makes the Groth16 setup.

#![cfg(feature = "slow-tests")]

mod common;

use std::path::PathBuf;

use alloy::providers::Provider;
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::{self, Party};
use anoma_prover::action;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::rotation::RotationReason;
use anoma_wallet::store::MemoryStore;
use anoma_wallet::submit::EthereumKeyEventSubmitter;
use anoma_wallet::transaction::Fee;
use anoma_wallet::{TokenKind, Wallet};
use tempfile::TempDir;

/// The chain ID of the home chain, which is not the chain ID of the settlement chain.
const HOME_CHAIN_ID: u64 = ANVIL_CHAIN_ID + 1;

/// The tokens that the mint gives to the sender, and the two transfers to the identity.
const MINTED: u128 = 20;
const BEFORE: u128 = 5;
const AFTER: u128 = 6;

/// The fee of each transfer and of the move.
const FEE: u128 = 1;

#[tokio::test(flavor = "multi_thread")]
async fn transfers_on_the_settlement_chain_bind_the_key_state_of_the_home_chain()
-> anyhow::Result<()> {
    let prover = fixtures::circuit_prover();
    let wrapper =
        fixtures::groth16_wrapper(&PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wrap-keys"))?;
    let (home_work, settlement_work) = (TempDir::new()?, TempDir::new()?);
    let home = Chain::deploy_with_mock_verifier(home_work.path(), HOME_CHAIN_ID).await?;
    let settlement = Chain::deploy(&wrapper.keys, settlement_work.path(), ANVIL_CHAIN_ID).await?;
    let [sally, apple] = [4u64, 1001].map(Party::new);
    let mut solver = common::solver(&sally);
    let choice = common::choice(&solver);
    let (phrase, sender_phrase) = (RecoveryPhrase::generate(), RecoveryPhrase::generate());
    let mut wallet =
        Wallet::create(MemoryStore::default(), common::parts(&home, &settlement)).await?;
    let mut sender =
        Wallet::create(MemoryStore::default(), common::parts(&home, &settlement)).await?;
    let identity = wallet.create_identity(&phrase)?;
    sender.create_identity(&sender_phrase)?;
    let kind = TokenKind {
        logic_ref: fixtures::token_logic_ref()?,
        label_ref: apple.key_hash(),
    };
    let fee = Fee {
        kind,
        quantity: FEE,
    };
    solver.minimum_fees = vec![common::fee_minimum(kind, FEE)];
    let sender_owner = sender_phrase.internal_identity(0, 0)?.external_identity();
    let mint = common::mint(
        &apple,
        common::token(kind, MINTED, &sender_owner),
        &sender_owner,
        21,
    )?;
    common::settle(&settlement, &wrapper, &action::prove(prover, &mint)?).await?;
    sender.scan().await?;

    // Before the rotation, the transfer binds the external identity of the inception.
    let before = sender
        .transfer(0, &identity.identifier_string, kind, BEFORE, fee, &choice)
        .await?;
    let pooled = common::pooled(&sender, &[before.submission.blob_hash]).await?;
    common::settle(
        &settlement,
        &wrapper,
        &common::solve(&settlement, &solver, &pooled).await?,
    )
    .await?;
    sender.scan().await?;
    let report = wallet.scan().await?;
    assert_eq!(
        report
            .found
            .iter()
            .map(|record| (record.owner.sequence_number, record.resource.value_ref))
            .collect::<Vec<_>>(),
        [(
            0,
            phrase
                .internal_identity(0, 0)?
                .external_identity()
                .owner_key_hash()
        )]
    );

    // The rotation is on the home chain only.
    wallet.set_fee_policy(kind, FEE)?;
    let rotation = wallet.rotate(identity.index, &phrase, RotationReason::Planned)?;
    let submission = wallet
        .submit_key_event(
            &rotation.signed,
            &EthereumKeyEventSubmitter::new(home.provider(), home.home),
        )
        .await?;
    assert!(submission.account_created);
    let moved = wallet.send_moves(&rotation.moves, &choice).await?;

    // After the rotation, the same identifier string resolves to key event 1 on the home chain.
    let after = sender
        .transfer(0, &identity.identifier_string, kind, AFTER, fee, &choice)
        .await?;
    let mut pooled = common::pooled(&sender, &[after.submission.blob_hash]).await?;
    pooled.extend(common::pooled(&wallet, &[moved[0].submission.blob_hash]).await?);
    common::settle(
        &settlement,
        &wrapper,
        &common::solve(&settlement, &solver, &pooled).await?,
    )
    .await?;
    let report = wallet.scan().await?;
    let new_owner = phrase
        .internal_identity(0, 1)?
        .external_identity()
        .owner_key_hash();
    let mut found: Vec<_> = report
        .found
        .iter()
        .map(|record| {
            (
                record.owner.sequence_number,
                record.resource.value_ref,
                record.resource.quantity,
            )
        })
        .collect();
    found.sort_by_key(|(_, _, quantity)| *quantity);
    assert_eq!(
        found,
        [(1, new_owner, BEFORE - FEE), (1, new_owner, AFTER)],
        "the transfer and the move bind the external identity of key event 1 on the home chain"
    );

    // SC-014: the account of the identity is on the home chain only, and it sends no transaction on either chain.
    let identifier = identity.identifier_string.identifier.0;
    assert!(!home.provider().get_code_at(identifier).await?.is_empty());
    assert!(
        settlement
            .provider()
            .get_code_at(identifier)
            .await?
            .is_empty()
    );
    for chain in [&home, &settlement] {
        assert!(!common::senders(chain).await?.contains(&identifier));
    }
    Ok(())
}

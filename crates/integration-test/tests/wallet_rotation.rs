//! User Story 3 end to end (quickstart.md, Rotation): a thief copies the wallet store, and the user rotates the keys of
//! the identity for a theft with the recovery phrase. The copy cannot rotate or set keys (SC-002). A party with no link
//! to the identity creates the account and rotates it, in that order, and pays the gas. The moves settle through the
//! solver, and no account of the identity sends a transaction (SC-007). A late resource of the earlier key moves too. A
//! new transfer to the old identifier string binds the new external identity (SC-005), and no earlier key spends a
//! moved resource (SC-004). Behind `slow-tests`: it needs nargo, bb, forge and anvil, and the first run makes the
//! Groth16 setup.

#![cfg(feature = "slow-tests")]

mod common;

use std::path::PathBuf;

use alloy::primitives::{B256, U256};
use alloy::providers::Provider;
use alloy::signers::local::PrivateKeySigner;
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::{self, Party};
use anoma_intent_pool::IntentPool;
use anoma_prover::{PartialTransaction, action};
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::{KeyEvent, SignedKeyEvent};
use anoma_wallet::rotation::RotationReason;
use anoma_wallet::store::{KeyEventState, MemoryStore, StoreTx, WalletStore};
use anoma_wallet::submit::{EthereumKeyEventSubmitter, SubmitError};
use anoma_wallet::transaction::{Balance, Fee};
use anoma_wallet::{Error, TokenKind, Wallet, WalletParts};
use anyhow::Context;
use tempfile::TempDir;

/// The quantities of the two resources that the mint gives to the identity before the rotation.
const MINTED: [u128; 2] = [10, 4];

/// The quantity of the resource that a mint gives to the earlier key after the rotation.
const LATE: u128 = 7;

/// The tokens that the sender has, and those that it transfers to the identity after the rotation.
const SENDER_MINTED: u128 = 20;
const TRANSFERRED: u128 = 6;

/// The fee of each move and of the transfer.
const FEE: u128 = 1;

#[tokio::test(flavor = "multi_thread")]
async fn a_rotation_after_a_theft_moves_the_tokens_and_the_copy_of_the_store_spends_nothing()
-> anyhow::Result<()> {
    let prover = fixtures::circuit_prover();
    let wrapper =
        fixtures::groth16_wrapper(&PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wrap-keys"))?;
    let work = TempDir::new()?;
    // The settlement chain is the home chain.
    let chain = Chain::deploy(&wrapper.keys, work.path(), ANVIL_CHAIN_ID).await?;
    let [sally, apple] = [4u64, 1001].map(Party::new);
    let mut solver = common::solver(&sally);
    let choice = common::choice(&solver);
    let (phrase, sender_phrase) = (RecoveryPhrase::generate(), RecoveryPhrase::generate());
    // The scan of the wallet sends the move of a late resource to the solver.
    let mut wallet = Wallet::create(
        MemoryStore::default(),
        WalletParts {
            move_solvers: choice.clone(),
            ..common::parts(&chain, &chain)
        },
    )
    .await?;
    let mut sender = common::wallet(&chain).await?;
    let identity = wallet.create_identity(&phrase)?;
    sender.create_identity(&sender_phrase)?;
    let identifier = identity.identifier_string.identifier;
    let kind = TokenKind {
        logic_ref: fixtures::token_logic_ref()?,
        label_ref: apple.key_hash(),
    };

    // One transaction mints two resources for key event 0 of the identity and one for the sender.
    let (earlier, sender_owner) = (
        phrase.internal_identity(0, 0)?.external_identity(),
        sender_phrase.internal_identity(0, 0)?.external_identity(),
    );
    let mut mints = PartialTransaction {
        actions: Vec::new(),
        rcv_total: anoma_arm::Scalar::from(0u64),
    };
    for (rcv, (quantity, owner)) in (21u64..).zip([
        (MINTED[0], &earlier),
        (MINTED[1], &earlier),
        (SENDER_MINTED, &sender_owner),
    ]) {
        let mint = common::mint(&apple, common::token(kind, quantity, owner), owner, rcv)?;
        mints = mints.compose(action::prove(prover, &mint)?);
    }
    common::settle(&chain, &wrapper, &mints).await?;
    assert_eq!(wallet.scan().await?.found.len(), MINTED.len());
    assert_eq!(sender.scan().await?.found.len(), 1);

    // SC-002: the thief has a full copy of the store and no phrase.
    let mut thief = Wallet::open(wallet.store().clone(), common::parts(&chain, &chain)).await?;
    let result = thief.rotate(0, &RecoveryPhrase::generate(), RotationReason::Theft);
    assert!(
        matches!(result, Err(Error::WrongPhrase { identity: 0 })),
        "{result:?}"
    );
    let stolen = thief.store().clone().transaction(|tx| tx.key_events(0))?;
    assert_eq!(
        stolen.len(),
        1,
        "the copy holds no key of a later key event"
    );
    let gas_payer = funded_signer(&chain).await?;
    let submitter =
        EthereumKeyEventSubmitter::new(chain.provider_with(gas_payer.clone()), chain.home);

    // The user rotates for a theft, and a party with no link to the identity submits the key event.
    wallet.set_fee_policy(kind, FEE)?;
    solver.minimum_fees = vec![common::fee_minimum(kind, FEE)];
    let rotation = wallet.rotate(0, &phrase, RotationReason::Theft)?;
    assert_eq!(
        rotation.moves.len(),
        MINTED.len(),
        "one move for each resource"
    );
    let submission = wallet
        .submit_key_event(&rotation.signed, &submitter)
        .await?;
    assert!(submission.account_created);
    let provider = chain.provider();
    let mut senders = Vec::new();
    for hash in &submission.transactions {
        let receipt = provider
            .get_transaction_receipt(*hash)
            .await?
            .context("the home chain has the transaction of the submission")?;
        senders.push(receipt.from);
    }
    assert_eq!(
        senders,
        [gas_payer.address(), gas_payer.address()],
        "the party that pays the gas creates the account, then rotates it"
    );
    let key_state = wallet.resolve(&identity.identifier_string).await?;
    assert_eq!(
        (key_state.sequence_number, key_state.external_identity),
        (1, phrase.internal_identity(0, 1)?.external_identity()),
        "the identifier stays the same, and the key state shows the new keys"
    );

    // SC-002: the thief signs the next key event with the keys of the copy, and the account rejects it. Senders bind the
    // external identity of key event 1.
    let forged = SignedKeyEvent::sign(
        ANVIL_CHAIN_ID,
        identifier,
        None,
        KeyEvent::new(
            2,
            &stolen[0].internal_identity.external_identity(),
            B256::ZERO,
        ),
        &stolen[0].internal_identity,
    )?;
    let result = thief.submit_key_event(&forged, &submitter).await;
    assert!(
        matches!(&result, Err(Error::Submitter(error)) if matches!(
            error.downcast_ref::<SubmitError>(),
            Some(SubmitError::NextKeyMismatch { sequence_number: 2 })
        )),
        "{result:?}"
    );
    assert_eq!(
        wallet
            .resolve(&identity.identifier_string)
            .await?
            .sequence_number,
        1
    );

    // The moves settle through the solver, in one transaction with a late mint for the earlier key.
    let sent = wallet.send_moves(&rotation.moves, &choice).await?;
    let blob_hashes: Vec<_> = sent.iter().map(|sent| sent.submission.blob_hash).collect();
    let moves = common::solve(
        &chain,
        &solver,
        &common::pooled(&wallet, &blob_hashes).await?,
    )
    .await?;
    let late_mint = common::mint(&apple, common::token(kind, LATE, &earlier), &earlier, 31)?;
    common::settle(
        &chain,
        &wrapper,
        &moves.compose(action::prove(prover, &late_mint)?),
    )
    .await?;
    let report = wallet.scan().await?;
    let mut settled = report.settled.clone();
    settled.sort();
    assert_eq!(
        settled,
        sent.iter().map(|sent| sent.transaction).collect::<Vec<_>>()
    );
    let [late_move] = report.moves.as_slice() else {
        anyhow::bail!("the scan moves the late resource: {report:?}")
    };

    // SC-005: the sender sends to the identifier string with the inception, and the token binds key event 1. The solver
    // settles the transfer and the move of the late resource in one transaction.
    let transfer = sender
        .transfer(
            0,
            &identity.identifier_string,
            kind,
            TRANSFERRED,
            Fee {
                kind,
                quantity: FEE,
            },
            &choice,
        )
        .await?;
    let late: Vec<_> = wallet.parts().pools[0]
        .submissions()
        .await?
        .into_iter()
        .filter(|pooled| !blob_hashes.contains(&pooled.submission.blob_hash()))
        .collect();
    assert_eq!(
        late.len(),
        1,
        "the premise is that the pool holds one move besides those of the rotation"
    );
    let mut pooled = common::pooled(&sender, &[transfer.submission.blob_hash]).await?;
    pooled.extend(late);
    common::settle(
        &chain,
        &wrapper,
        &common::solve(&chain, &solver, &pooled).await?,
    )
    .await?;
    let report = wallet.scan().await?;
    assert_eq!(report.settled, [*late_move]);
    let mut found: Vec<_> = report
        .found
        .iter()
        .map(|record| (record.owner.sequence_number, record.resource.quantity))
        .collect();
    found.sort();
    assert_eq!(
        found,
        [(1, LATE - FEE), (1, TRANSFERRED)],
        "the transfer and the moved late resource bind key event 1"
    );
    assert_eq!(
        wallet.balances(Some(0))?.get(&kind),
        Some(&Balance {
            unspent: MINTED[0] + MINTED[1] + LATE - 3 * FEE + TRANSFERRED,
            spent: MINTED[0] + MINTED[1] + LATE,
            ..Balance::default()
        })
    );
    assert_eq!(
        wallet
            .store()
            .clone()
            .transaction(|tx| tx.key_events(0))?
            .iter()
            .map(|record| record.state)
            .collect::<Vec<_>>(),
        [KeyEventState::OnChain, KeyEventState::OnChain]
    );

    // SC-007: no account of the identity sends a transaction.
    let senders = common::senders(&chain).await?;
    assert!(
        senders.contains(&gas_payer.address()),
        "the premise is that the senders include the party that pays the gas"
    );
    assert!(!senders.contains(&identifier.0));

    // SC-004: no earlier key spends a moved resource. The copy of the store sees each resource spent by someone else.
    assert_eq!(wallet.exposed_resources()?.exposed, []);
    let report = thief.scan().await?;
    assert_eq!(report.spent_by_other.len(), MINTED.len() + 1);
    let result = thief
        .transfer(
            0,
            &identity.identifier_string,
            kind,
            1,
            Fee { kind, quantity: 0 },
            &choice,
        )
        .await;
    assert!(
        matches!(result, Err(Error::InsufficientFunds { available: 0, .. })),
        "{result:?}"
    );
    Ok(())
}

/// A new account with ether for gas, which has no link to the identity.
async fn funded_signer(chain: &Chain) -> anyhow::Result<PrivateKeySigner> {
    let signer = PrivateKeySigner::random();
    chain
        .provider()
        .raw_request::<_, ()>(
            "anvil_setBalance".into(),
            (signer.address(), U256::from(10u64).pow(U256::from(18u64))),
        )
        .await?;
    Ok(signer)
}

//! User Story 4 end to end (quickstart.md, Restore): an identity rotates three times and holds a token under each of
//! its four owner keys. A new wallet restores it from the recovery phrase alone and spends each token in one transfer
//! through a solver (SC-001). A phrase with no use restores nothing. Behind `slow-tests`: it needs nargo, bb, forge and
//! anvil, and the first run makes the Groth16 setup.

#![cfg(feature = "slow-tests")]

mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use alloy::providers::Provider;
use anoma_arm::field::from_bytes;
use anoma_bindings::generated::p256_account::P256Account;
use anoma_bindings::generated::p256_account_factory::P256AccountFactory;
use anoma_discovery::{GrumpkinDiscovery, GrumpkinSecretKeys};
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::{self, Party};
use anoma_intent_pool::IntentPool;
use anoma_prover::{PartialTransaction, action, transaction};
use anoma_solver::cp_sat::CpSatMatcher;
use anoma_solver::{Solver, SurplusOwner};
use anoma_token::TokenLogic;
use anoma_wallet::TokenKind;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::{Identifier, KeyEvent, SignedKeyEvent};
use anoma_wallet::store::{
    IdentityKind, KeyEventState, ResourceOwner, ResourceState, StoreTx, WalletStore,
};
use anoma_wallet::transaction::{Balance, Fee};
use anyhow::{Context, ensure};
use tempfile::TempDir;

/// The rotations of the identity: it has four owner keys.
const ROTATIONS: u64 = 3;

/// The tokens that the solver keeps from the transfer.
const FEE: u128 = 1;

#[tokio::test(flavor = "multi_thread")]
async fn a_new_wallet_restores_an_identity_that_rotated_three_times_and_spends_each_token()
-> anyhow::Result<()> {
    let prover = fixtures::circuit_prover();
    let wrapper =
        fixtures::groth16_wrapper(&PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wrap-keys"))?;
    let work = TempDir::new()?;
    // The settlement chain is the home chain.
    let chain = Chain::deploy(&wrapper.keys, work.path(), ANVIL_CHAIN_ID).await?;
    let apple = Party::new(1001);
    let mut solver = solver();
    let phrase = RecoveryPhrase::generate();
    let identifier = {
        // The earlier wallet. The test drops it, as the loss of the device does.
        let mut earlier = common::wallet(&chain, &solver).await?;
        earlier
            .create_identity(&phrase)?
            .identifier_string
            .identifier
    };
    assert_eq!(
        put_key_events(&chain, &phrase, 0, ROTATIONS).await?,
        identifier
    );

    // One mint transaction gives a token to each owner key. The token of key event `n` has the quantity `n + 1`.
    let kind = TokenKind {
        logic_ref: fixtures::token_logic_ref()?,
        label_ref: apple.key_hash(),
    };
    solver.minimum_fees = vec![common::fee_minimum(kind, FEE)];
    let mut mints = PartialTransaction {
        actions: Vec::new(),
        rcv_total: anoma_arm::Scalar::from(0u64),
    };
    let mut minted = 0;
    for sequence_number in 0..=ROTATIONS {
        let owner = phrase
            .internal_identity(0, sequence_number)?
            .external_identity();
        let quantity = u128::from(sequence_number) + 1;
        let mint = common::mint(
            &apple,
            common::token(kind, quantity, &owner),
            &owner,
            21 + sequence_number,
        )?;
        mints = mints.compose(action::prove(prover, &mint)?);
        minted += quantity;
    }
    chain
        .execute(&transaction::prove(
            prover,
            &wrapper,
            &mints,
            &chain.deployment,
        )?)
        .await?;

    let mut restored = common::wallet(&chain, &solver).await?;
    let report = restored.restore(&phrase, IdentityKind::Owner).await?;

    let [identity] = report.identities.as_slice() else {
        anyhow::bail!("the restore finds one identity: {report:?}")
    };
    assert_eq!(
        (
            identity.index,
            identity.identifier,
            identity.sequence_number,
            identity.has_code
        ),
        (0, identifier, ROTATIONS, true)
    );
    let mut owners: Vec<(ResourceOwner, u128, ResourceState)> = report
        .resources
        .iter()
        .map(|record| (record.owner, record.resource.quantity, record.state))
        .collect();
    owners.sort_by_key(|&(owner, ..)| owner.sequence_number);
    assert_eq!(
        owners,
        (0..=ROTATIONS)
            .map(|sequence_number| (
                ResourceOwner {
                    identity: 0,
                    sequence_number,
                    unpublished: None,
                },
                u128::from(sequence_number) + 1,
                ResourceState::Unspent
            ))
            .collect::<Vec<_>>(),
        "a token under each of the four owner keys"
    );
    assert_eq!(
        restored.identifier_string(0).await?.inception,
        None,
        "the account has code, so the identifier string has no inception"
    );

    // One transfer spends each token: each owner key signs for its own token.
    let receiver_phrase = RecoveryPhrase::generate();
    let mut receiver = common::wallet(&chain, &solver).await?;
    let receiver_identity = receiver.create_identity(&receiver_phrase)?;
    let sent = restored
        .transfer(
            0,
            &receiver_identity.identifier_string,
            kind,
            minted - FEE,
            Fee {
                kind,
                quantity: FEE,
            },
        )
        .await?;
    let pooled = restored.parts().pool.submissions().await?;
    let root = from_bytes(chain.verifier.latestCommitmentTreeRoot().call().await?.0)?;
    let solution = solver.solve(prover, &pooled, root, &BTreeSet::new())?;
    let partial = solution
        .partial
        .context("the solver takes the fee of the transfer")?;
    chain
        .execute(&transaction::prove(
            prover,
            &wrapper,
            &partial,
            &chain.deployment,
        )?)
        .await?;

    assert_eq!(restored.scan().await?.settled, [sent.transaction]);
    assert_eq!(
        restored.balances(Some(0))?.get(&kind),
        Some(&Balance {
            spent: minted,
            ..Balance::default()
        }),
        "the transfer spent each token"
    );
    receiver.scan().await?;
    assert_eq!(
        receiver.balances(Some(receiver_identity.index))?.get(&kind),
        Some(&Balance {
            unspent: minted - FEE,
            ..Balance::default()
        })
    );
    let (mut store, _) = restored.into_parts();
    let key_events = store.transaction(|tx| tx.key_events(0))?;
    assert_eq!(
        key_events
            .iter()
            .map(|record| (record.key_event.sequence_number, record.state))
            .collect::<Vec<_>>(),
        (0..=ROTATIONS)
            .map(|sequence_number| (sequence_number, KeyEventState::OnChain))
            .collect::<Vec<_>>()
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phrase_with_no_use_restores_nothing_and_creates_nothing() -> anyhow::Result<()> {
    let work = TempDir::new()?;
    let chain = Chain::deploy_with_mock_verifier(work.path(), ANVIL_CHAIN_ID).await?;
    let solver = solver();
    // Another phrase has an account on the home chain.
    put_key_events(&chain, &RecoveryPhrase::generate(), 0, 1).await?;
    let provider = chain.provider();
    let block = provider.get_block_number().await?;

    let mut wallet = common::wallet(&chain, &solver).await?;
    let report = wallet
        .restore(&RecoveryPhrase::generate(), IdentityKind::Owner)
        .await?;

    assert_eq!(report.identities, []);
    assert_eq!(report.resources, []);
    assert_eq!(
        provider.get_block_number().await?,
        block,
        "the restore sends no transaction"
    );
    let (mut store, _) = wallet.into_parts();
    let (identities, cursor) = store.transaction(|tx| {
        Ok::<_, std::convert::Infallible>((tx.identities()?, tx.chain_cursor()?))
    })?;
    assert_eq!(identities, []);
    assert_eq!(cursor, None, "the store keeps no chain data");
    Ok(())
}

/// A solver whose surplus goes to a party of the test.
fn solver() -> Solver<GrumpkinDiscovery, CpSatMatcher> {
    let sally = Party::new(4);
    let solver_keys = GrumpkinSecretKeys::random();
    Solver {
        discovery: GrumpkinDiscovery,
        matcher: CpSatMatcher,
        surplus_owner: SurplusOwner {
            owner_key_hash: sally.key_hash(),
            nullifier_key_commitment: sally.nullifier_key.commitment(),
            public_keys: solver_keys.public_keys(),
        },
        secret_keys: solver_keys,
        open_keys: None,
        earlier_keys: Vec::new(),
        token_logic: Arc::new(TokenLogic::default()),
        minimum_fees: Vec::new(),
    }
}

/// Creates the account of identity `identity` of the phrase on the home chain with its inception, and rotates it up to
/// key event `rotations`, each rotation signed with the owner key of its key event. Returns the identifier.
async fn put_key_events(
    chain: &Chain,
    phrase: &RecoveryPhrase,
    identity: u32,
    rotations: u64,
) -> anyhow::Result<Identifier> {
    let key_event = |sequence_number: u64| -> anyhow::Result<KeyEvent> {
        let next = phrase.internal_identity(identity, sequence_number + 1)?;
        Ok(KeyEvent::new(
            sequence_number,
            &phrase
                .internal_identity(identity, sequence_number)?
                .external_identity(),
            anoma_account::key_digest(next.owner_signing_key().verifying_key()),
        ))
    };
    let inception = key_event(0)?;
    let identifier = inception.identifier(&chain.home);
    let receipt = P256AccountFactory::new(chain.home.factory, chain.provider())
        .createAccount(
            anoma_account::factory_external_identity(&inception.external_identity),
            inception.next_key_digest,
        )
        .send()
        .await
        .context("send the account creation")?
        .get_receipt()
        .await?;
    ensure!(receipt.status(), "the account creation reverted");
    let account = P256Account::new(identifier.0, chain.provider());
    for sequence_number in 1..=rotations {
        let signed = SignedKeyEvent::sign(
            chain.home.chain_id,
            identifier,
            None,
            key_event(sequence_number)?,
            &phrase.internal_identity(identity, sequence_number)?,
        )?;
        let receipt = account
            .rotate(
                signed.key_event.external_identity,
                signed.key_event.next_key_digest,
                signed.signature,
            )
            .send()
            .await
            .with_context(|| format!("send rotation {sequence_number}"))?
            .get_receipt()
            .await?;
        ensure!(receipt.status(), "rotation {sequence_number} reverted");
    }
    Ok(identifier)
}

//! User Story 1 end to end (quickstart.md, Receive): a wallet gives an identifier string with the inception, a second
//! wallet gets tokens from a mint and transfers some of them through a solver to that string, and the first wallet finds
//! them. The identity of the first wallet sends no transaction, and its account has no code (SC-013). Behind
//! `slow-tests`: it needs nargo, bb, forge and anvil, and the first run makes the Groth16 setup.

#![cfg(feature = "slow-tests")]

mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use alloy::providers::Provider;
use anoma_arm::Fr;
use anoma_arm::field::from_bytes;
use anoma_discovery::{GrumpkinDiscovery, GrumpkinSecretKeys};
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::{self, Party, received};
use anoma_intent_pool::{IntentPool, MinimumFee, SubmissionType};
use anoma_prover::{action, transaction};
use anoma_solver::cp_sat::CpSatMatcher;
use anoma_solver::{Solver, SurplusOwner};
use anoma_token::TokenLogic;
use anoma_wallet::TokenKind;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::transaction::{Balance, Fee};
use anyhow::Context;
use tempfile::TempDir;

/// The tokens that the mint gives to the sender.
const MINTED: u128 = 10;

/// The tokens that the sender transfers to the receiver.
const TRANSFERRED: u128 = 6;

/// The tokens that the sender leaves for the solver.
const FEE: u128 = 1;

#[tokio::test(flavor = "multi_thread")]
async fn a_wallet_receives_tokens_at_an_identifier_string_with_the_inception() -> anyhow::Result<()>
{
    let prover = fixtures::circuit_prover();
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
    let solver_keys = GrumpkinSecretKeys::random();
    let solver = Solver {
        discovery: GrumpkinDiscovery,
        matcher: CpSatMatcher::default(),
        surplus_owner: SurplusOwner {
            owner_key_hash: sally.key_hash(),
            nullifier_key_commitment: sally.nullifier_key.commitment(),
            public_keys: solver_keys.public_keys(),
        },
        secret_keys: solver_keys,
        earlier_keys: Vec::new(),
        open_keys: None,
        token_logic: Arc::new(TokenLogic::default()),
        minimum_fees: vec![MinimumFee {
            submission_type: SubmissionType::Fee,
            logic_ref: kind.logic_ref,
            label_ref: kind.label_ref,
            quantity: FEE,
        }],
    };
    let (receiver_phrase, sender_phrase) = (RecoveryPhrase::generate(), RecoveryPhrase::generate());
    let mut receiver = common::wallet(&chain).await?;
    let mut sender = common::wallet(&chain).await?;
    let identity = receiver.create_identity(&receiver_phrase)?;
    sender.create_identity(&sender_phrase)?;

    // The mint gives the tokens to the published external identity of the sender, with its discovery payload.
    let sender_identity = sender_phrase.internal_identity(0, 0)?.external_identity();
    let mint = common::mint(
        &apple,
        common::token(kind, MINTED, &sender_identity),
        &sender_identity,
        21,
    )?;
    chain
        .execute(&transaction::prove(
            prover,
            &wrapper,
            &action::prove(prover, &mint)?,
            &chain.deployment,
        )?)
        .await?;
    assert_eq!(
        sender.scan().await?.found.len(),
        1,
        "the sender finds the minted tokens"
    );

    let sent = sender
        .transfer(
            0,
            &identity.identifier_string,
            kind,
            TRANSFERRED,
            Fee {
                kind,
                quantity: FEE,
            },
            &common::choice(&solver),
        )
        .await?;
    let pooled = sender.parts().pools[0].submissions().await?;
    let root = from_bytes(chain.verifier.latestCommitmentTreeRoot().call().await?.0)?;
    assert_eq!(
        pooled
            .iter()
            .map(|pooled| pooled.submission.blob_hash())
            .collect::<Vec<_>>(),
        [sent.submission.blob_hash],
        "the premise is that the pool holds only the transfer"
    );
    let solution = solver.solve(prover, &pooled, root, &BTreeSet::new())?;
    assert_eq!(solution.filled, [pooled[0].submission.blob_hash()]);
    let partial = solution
        .partial
        .context("the solver takes the fee of the transfer")?;
    let settlement = transaction::prove(prover, &wrapper, &partial, &chain.deployment)?;
    chain.execute(&settlement).await?;
    assert_eq!(
        received(&settlement.actions, &solver.secret_keys),
        [(apple.key_hash(), FEE, sally.nullifier_key.commitment())],
        "the solver keeps the fee"
    );

    let report = receiver.scan().await?;
    assert_eq!(
        report
            .found
            .iter()
            .map(|record| (record.owner.identity, record.resource.quantity))
            .collect::<Vec<_>>(),
        [(identity.index, TRANSFERRED)]
    );
    assert_eq!(
        receiver.balances(Some(identity.index))?.get(&kind),
        Some(&Balance {
            unspent: TRANSFERRED,
            ..Balance::default()
        })
    );
    assert_eq!(sender.scan().await?.settled, [sent.transaction]);
    assert_eq!(
        sender.balances(Some(0))?.get(&kind),
        Some(&Balance {
            unspent: MINTED - TRANSFERRED - FEE,
            spent: MINTED,
            ..Balance::default()
        })
    );

    // SC-013: the identity sent no transaction, and its account has no code.
    let provider = chain.provider();
    let account = identity.identifier_string.identifier.0;
    assert_eq!(provider.get_transaction_count(account).await?, 0);
    assert!(provider.get_code_at(account).await?.is_empty());
    assert!(
        receiver
            .identifier_string(identity.index)
            .await?
            .inception
            .is_some(),
        "the identifier string keeps the inception"
    );

    // A second identity of the same phrase has another identifier and no key in common with the first.
    let second = receiver.create_identity(&receiver_phrase)?;
    assert_ne!(
        second.identifier_string.identifier,
        identity.identifier_string.identifier
    );
    let keys = |index| -> anyhow::Result<Vec<Fr>> {
        let external_identity = receiver_phrase
            .internal_identity(index, 0)?
            .external_identity();
        let public_keys = external_identity.grumpkin_public_keys();
        let [discovery, encryption] =
            [public_keys.discovery_key, public_keys.encryption_key].map(|key| key.coordinates());
        Ok([
            vec![
                external_identity.owner_key_hash(),
                external_identity.nullifier_key_commitment,
            ],
            discovery.to_vec(),
            encryption.to_vec(),
        ]
        .concat())
    };
    let (first_keys, second_keys) = (keys(identity.index)?, keys(second.index)?);
    assert!(
        first_keys.iter().all(|key| !second_keys.contains(key)),
        "the identities have no key in common"
    );
    Ok(())
}

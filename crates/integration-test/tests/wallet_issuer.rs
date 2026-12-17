//! User Story 5 end to end: an issuer identity of its own phrase mints tokens at two times through a solver, all of the
//! tokens have one kind (SC-006), and a rotation of the account of the issuer reverts with `NextKeyMismatch`, because
//! the issuer identity commits to no next key (FR-018). Behind `slow-tests`: it needs nargo, bb, forge and anvil, and
//! the first run makes the Groth16 setup.

#![cfg(feature = "slow-tests")]

mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use alloy::primitives::{B256, U256};
use anoma_account::{factory_external_identity, key_digest, sign_rotation};
use anoma_arm::field::from_bytes;
use anoma_bindings::generated::p256_account::P256Account;
use anoma_bindings::generated::p256_account_factory::P256AccountFactory;
use anoma_discovery::{GrumpkinDiscovery, GrumpkinSecretKeys};
use anoma_groth16_wrap::Groth16Wrapper;
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::{self, Party, received};
use anoma_intent_pool::IntentPool;
use anoma_prover::transaction::{self, Transaction};
use anoma_solver::cp_sat::CpSatMatcher;
use anoma_solver::{Solver, SurplusOwner};
use anoma_token::TokenLogic;
use anoma_wallet::TokenKind;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::issuer::ISSUER_WARNING;
use anoma_wallet::transaction::Balance;
use anyhow::{Context, ensure};
use common::RpcWallet;
use tempfile::TempDir;

/// The tokens of the first mint.
const FIRST: u128 = 10;

/// The tokens of the second mint.
const SECOND: u128 = 4;

/// The tokens of each mint that the issuer leaves for the solver.
const FEE: u128 = 1;

#[tokio::test(flavor = "multi_thread")]
async fn an_issuer_mints_tokens_of_one_kind_at_two_times_and_its_account_cannot_rotate()
-> anyhow::Result<()> {
    let wrapper =
        fixtures::groth16_wrapper(&PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wrap-keys"))?;
    let work = TempDir::new()?;
    // The settlement chain is the home chain.
    let chain = Chain::deploy(&wrapper.keys, work.path(), ANVIL_CHAIN_ID).await?;
    let sally = Party::new(4);
    let solver_keys = GrumpkinSecretKeys::random();
    let mut solver = Solver {
        discovery: GrumpkinDiscovery,
        matcher: CpSatMatcher::default(),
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
    };
    let (issuer_phrase, owner_phrase) = (RecoveryPhrase::generate(), RecoveryPhrase::generate());
    let mut issuer = common::wallet(&chain).await?;
    let mut owner = common::wallet(&chain).await?;
    let new_issuer = issuer.create_issuer(&issuer_phrase)?;
    assert_eq!(new_issuer.warning, ISSUER_WARNING);
    let identity = owner.create_identity(&owner_phrase)?;
    let kind = owner.token_kind(&new_issuer.identifier_string).await?;
    solver.minimum_fees = vec![common::fee_minimum(kind, FEE)];

    for quantity in [FIRST, SECOND] {
        // The issuer reads the chain first, so that the ephemeral token of the mint shows the latest root.
        issuer.scan().await?;
        let sent = issuer
            .mint(
                new_issuer.index,
                &identity.identifier_string,
                quantity,
                FEE,
                &common::choice(&solver),
            )
            .await?;
        assert_eq!(sent.kind, kind);
        let settlement = settle(
            &chain,
            &wrapper,
            &solver,
            &issuer,
            sent.submission.blob_hash,
        )
        .await?;
        assert_eq!(
            received(&settlement.actions, &solver.secret_keys),
            [(kind.label_ref, FEE, sally.nullifier_key.commitment())],
            "the solver keeps the fee in the kind of the issuer"
        );
        assert_eq!(issuer.scan().await?.settled, [sent.transaction]);
    }

    // SC-006: the tokens of both mints have one kind, the kind of the identifier string of the issuer.
    let report = owner.scan().await?;
    let found: Vec<(TokenKind, u128, u64)> = report
        .found
        .iter()
        .map(|record| {
            (
                TokenKind {
                    logic_ref: record.resource.logic_ref,
                    label_ref: record.resource.label_ref,
                },
                record.resource.quantity,
                record.block,
            )
        })
        .collect();
    let [
        (first_kind, FIRST, first_block),
        (second_kind, SECOND, second_block),
    ] = found[..]
    else {
        anyhow::bail!("the owner finds the tokens of the two mints: {found:?}")
    };
    assert!(first_block < second_block, "the mints are at two times");
    assert_eq!((first_kind, second_kind), (kind, kind));
    assert_eq!(
        owner.balances(Some(identity.index))?,
        [(
            kind,
            Balance {
                unspent: FIRST + SECOND,
                ..Balance::default()
            }
        )]
        .into()
    );

    // Anyone can create the account of the issuer with its inception, which commits to the next key digest zero.
    let inception = new_issuer
        .identifier_string
        .inception
        .clone()
        .context("the identifier string of a new issuer identity has the inception")?;
    assert_eq!(inception.next_key_digest, B256::ZERO);
    let provider = chain.provider();
    let created = P256AccountFactory::new(chain.home.factory, provider.clone())
        .createAccount(
            factory_external_identity(&inception.external_identity),
            inception.next_key_digest,
        )
        .send()
        .await?
        .get_receipt()
        .await?;
    ensure!(created.status(), "the creation of the account reverted");
    let address = new_issuer.identifier_string.identifier.0;
    let account = P256Account::new(address, provider);

    // FR-018: no key has the digest zero, so a rotation to any key reverts, also to the issuer key itself.
    for (name, key) in [
        ("the issuer key", issuer_phrase.issuer_identity(0)?),
        (
            "the owner key of key event 1 of the phrase",
            issuer_phrase.internal_identity(0, 1)?,
        ),
    ] {
        let new_identity = key.external_identity().to_contract();
        let next_key_digest = key_digest(
            issuer_phrase
                .internal_identity(0, 2)?
                .owner_signing_key()
                .verifying_key(),
        );
        let signature = sign_rotation(
            key.owner_signing_key(),
            address,
            U256::ONE,
            &new_identity,
            next_key_digest,
        )?;
        let rotation = account
            .rotate(new_identity, next_key_digest, signature)
            .send()
            .await;
        let error = rotation
            .err()
            .with_context(|| format!("{name}: the rotation does not revert"))?;
        let mismatch = error
            .as_decoded_error::<P256Account::NextKeyMismatch>()
            .with_context(|| format!("{name}: the rotation reverts with {error}"))?;
        assert_eq!(mismatch.nextKeyDigest, B256::ZERO, "{name}");
        assert_eq!(
            mismatch.newKeyDigest,
            key_digest(key.owner_signing_key().verifying_key()),
            "{name}"
        );
    }
    let key_state = account.getKeyState().call().await?;
    assert_eq!(key_state.sequenceNumber, U256::ZERO);
    assert_eq!(key_state.nextKeyDigest, B256::ZERO);
    assert_eq!(key_state.externalIdentity, inception.external_identity);

    // With the account on the home chain, the identifier string has no inception and gives the same kind.
    let identifier_string = issuer.identifier_string(new_issuer.index).await?;
    assert_eq!(identifier_string.inception, None);
    assert_eq!(owner.token_kind(&identifier_string).await?, kind);
    Ok(())
}

/// The solver fills the submission of the wallet with the blob hash alone, and the chain executes the settlement.
async fn settle(
    chain: &Chain,
    wrapper: &Groth16Wrapper,
    solver: &Solver<GrumpkinDiscovery, CpSatMatcher>,
    wallet: &RpcWallet,
    blob_hash: [u8; 32],
) -> anyhow::Result<Transaction> {
    let pooled: Vec<_> = wallet.parts().pools[0]
        .submissions()
        .await?
        .into_iter()
        .filter(|pooled| pooled.submission.blob_hash() == blob_hash)
        .collect();
    let root = from_bytes(chain.verifier.latestCommitmentTreeRoot().call().await?.0)?;
    let prover = fixtures::circuit_prover();
    let solution = solver.solve(prover, &pooled, root, &BTreeSet::new())?;
    assert_eq!(solution.filled, [pooled[0].submission.blob_hash()]);
    let partial = solution
        .partial
        .context("the solver takes the fee of the mint")?;
    let settlement = transaction::prove(prover, wrapper, &partial, &chain.deployment)?;
    chain.execute(&settlement).await?;
    Ok(settlement)
}

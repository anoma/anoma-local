//! User Story 4 end to end (quickstart.md, End-to-end checks): two solvers with different minimum fees announce
//! themselves in a pool of a relay and a Blossom server. The wallet lists both, with their keys, logics, minimum fees
//! and addresses, and leaves out a third announcement that names the address of the first solver, which did not sign
//! it. Two wallets choose the first solver of the list by its identifier string, and their intents settle in one
//! transaction with the surplus for the solver identity (SC-001). An intent for both solvers settles one time. The
//! wallet shows which submissions for the first solver settled and which stay open (SC-013). The second solver rotates
//! and announces again, and the wallet lists only its new keys. Behind `slow-tests`: it needs nargo, bb, forge and
//! anvil, and the first run makes the Groth16 setup.

#![cfg(feature = "slow-tests")]

mod common;

use alloy::primitives::FixedBytes;
use alloy::signers::local::PrivateKeySigner;
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::Party;
use anoma_intent_pool::{IntentPool, MemoryIntentPool, MinimumFee, SubmissionType};
use anoma_nostr_intent_pool::NostrIntentPool;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::IdentifierString;
use anoma_wallet::intents::Tokens;
use anoma_wallet::rotation::RotationReason;
use anoma_wallet::store::SubmissionState;
use anoma_wallet::submit::EthereumKeyEventSubmitter;
use anoma_wallet::{SolverChoice, SolverRef, TokenKind};
use anyhow::Context;
use common::service::{self, LocalPool};
use nostr_sdk::prelude::Keys;
use tempfile::TempDir;

/// The tokens of each resource that a mint gives.
const MINTED: u128 = 5;

/// The tokens that each intent gives up.
const OFFERED: u128 = 4;

/// The tokens that each intent wants. The solver keeps the rest of each offer.
const WANTED: u128 = 3;

/// The minimum fee of the first solver for a partial transaction that leaves a fee of the first kind. The second solver
/// asks for one more.
const FEE_MINIMUM: u128 = 1;

#[tokio::test(flavor = "multi_thread")]
async fn the_wallet_lists_the_announced_solvers_and_the_chosen_solver_settles_the_intents()
-> anyhow::Result<()> {
    let wrapper = service::wrapper()?;
    let work = TempDir::new()?;
    // The settlement chain is the home chain.
    let chain = Chain::deploy(&wrapper.keys, work.path(), ANVIL_CHAIN_ID).await?;
    let pool = LocalPool::new().await?;
    let issuers = [Party::new(1001), Party::new(1002)];
    let [apple, banana] = [common::kind(&issuers[0])?, common::kind(&issuers[1])?];
    let phrases = [RecoveryPhrase::generate(), RecoveryPhrase::generate()];
    let fees = [FEE_MINIMUM, FEE_MINIMUM + 1].map(|fee| minimum_fees(apple, banana, fee));
    // The second solver keeps its Nostr key after the rotation, so that its new announcement replaces the earlier one.
    let [first_nostr, second_nostr] = [Keys::generate(), Keys::generate()];
    let mut first = service::service(
        &chain,
        &phrases[0],
        vec![announcing(&pool, &first_nostr).await?],
        fees[0].clone(),
        false,
    )
    .await?;
    let mut second = service::service(
        &chain,
        &phrases[1],
        vec![announcing(&pool, &second_nostr).await?],
        fees[1].clone(),
        false,
    )
    .await?;
    for service in [&mut first, &mut second] {
        let report = service.announce().await?;
        assert!(report.pool_errors.is_empty(), "{report}");
    }
    let first_identity = first.identity().await?;
    let second_identity = second.identity().await?;

    // A third solver announces in another pool. Its announcement, signed again by its owner, names the address of the
    // first solver, which did not sign it.
    let other_pool = LocalPool::new().await?;
    let third_phrase = RecoveryPhrase::generate();
    let mut third = service::service(
        &chain,
        &third_phrase,
        vec![announcing(&other_pool, &Keys::generate()).await?],
        fees[0].clone(),
        false,
    )
    .await?;
    third.announce().await?;
    let [mut forged] = other_pool
        .connect()
        .await?
        .announcements()
        .await?
        .try_into()
        .map_err(|announcements| {
            anyhow::anyhow!("the other pool holds one announcement: {announcements:?}")
        })?;
    forged.submitter = first_identity.gas_address;
    let owner_signature = anoma_account::sign_hash(
        third_phrase.internal_identity(0, 0)?.owner_signing_key(),
        forged.digest(),
    )?;
    forged.owner_signature = FixedBytes::try_from(owner_signature.as_ref())?;
    announcing(&pool, &Keys::generate())
        .await?
        .announce(&forged)
        .await?;

    let mut alice = common::wallet_with_pools(&chain, vec![pool.connect().await?]).await?;
    let mut bob = common::wallet_with_pools(&chain, vec![pool.connect().await?]).await?;
    let (alice_phrase, bob_phrase) = (RecoveryPhrase::generate(), RecoveryPhrase::generate());
    alice.create_identity(&alice_phrase)?;
    bob.create_identity(&bob_phrase)?;
    let alice_owner = alice_phrase.internal_identity(0, 0)?.external_identity();
    let bob_owner = bob_phrase.internal_identity(0, 0)?.external_identity();
    common::mint_each(
        &chain,
        &wrapper,
        &[
            (&issuers[0], &alice_owner),
            (&issuers[0], &alice_owner),
            (&issuers[0], &alice_owner),
            (&issuers[1], &bob_owner),
            (&issuers[1], &bob_owner),
        ],
        MINTED,
    )
    .await?;
    alice.scan().await?;
    bob.scan().await?;

    // US4 scenarios 1 and 2: the wallet lists both solvers, and not the announcement that the first solver did not sign.
    let listed = alice.solvers().await?;
    assert_eq!(listed.len(), 2, "two solvers and no third: {listed:?}");
    for (identity, minimum_fees) in [(&first_identity, &fees[0]), (&second_identity, &fees[1])] {
        let announcement = listed
            .iter()
            .find(|announcement| announcement.identifier == identity.identifier_string.to_string())
            .with_context(|| format!("the wallet lists {}", identity.identifier_string))?;
        assert_eq!(
            (
                announcement.payload_keys,
                announcement.submitter,
                &announcement.minimum_fees
            ),
            (identity.payload_keys, identity.gas_address, minimum_fees)
        );
        assert!(
            announcement.logic_refs.contains(&apple.logic_ref),
            "the solver fills the token logic"
        );
    }

    // Two wallets choose the first solver by its identifier string, and its round settles both intents (SC-001).
    let first_ref = SolverRef::Identifier(first_identity.identifier_string.to_string().parse()?);
    let for_first = SolverChoice {
        solvers: vec![first_ref.clone()],
        open: false,
    };
    let alice_swap = alice
        .create_intent(
            0,
            tokens(apple, OFFERED),
            tokens(banana, WANTED),
            None,
            None,
            &for_first,
        )
        .await?;
    let bob_swap = bob
        .create_intent(
            0,
            tokens(banana, OFFERED),
            tokens(apple, WANTED),
            None,
            None,
            &for_first,
        )
        .await?;
    let report = service::round(&mut second, &chain).await?;
    assert_eq!(
        (report.read, report.filled, report.sent),
        (2, 0, None),
        "the second solver reads no payload of the intents: {report:?}"
    );
    let report = service::round(&mut first, &chain).await?;
    assert_eq!(report.filled, 2, "{report:?}");
    assert!(report.sent.is_some(), "{report:?}");
    assert_eq!(alice.scan().await?.settled_intents, [alice_swap.intent]);
    assert_eq!(bob.scan().await?.settled_intents, [bob_swap.intent]);
    for kind in [apple, banana] {
        assert_eq!(
            unspent(&chain, &phrases[0], kind).await?,
            OFFERED - WANTED,
            "the identity of the first solver receives the surplus of each kind"
        );
    }

    // US4 scenario 4: both solvers fill two intents for both of them, and one fill settles.
    let for_both = SolverChoice {
        solvers: vec![
            first_ref.clone(),
            SolverRef::Identifier(second_identity.identifier_string.to_string().parse()?),
        ],
        open: false,
    };
    let alice_both = alice
        .create_intent(
            0,
            tokens(apple, OFFERED),
            tokens(banana, WANTED),
            None,
            None,
            &for_both,
        )
        .await?;
    let bob_both = bob
        .create_intent(
            0,
            tokens(banana, OFFERED),
            tokens(apple, WANTED),
            None,
            None,
            &for_both,
        )
        .await?;
    let (first_report, second_report) = tokio::join!(first.round(), second.round());
    let reports = [first_report?, second_report?];
    let mut settled = 0;
    for report in &reports {
        assert_eq!(
            report.filled, 2,
            "each solver fills both intents: {report:?}"
        );
        match report.sent {
            Some(hash) => settled += usize::from(service::receipt(&chain, hash).await?.status()),
            None => assert!(
                report.not_sent.is_some(),
                "a solver that fills and sends nothing says why: {report:?}"
            ),
        }
    }
    assert_eq!(settled, 1, "one fill settles: {reports:?}");
    assert_eq!(alice.scan().await?.settled_intents, [alice_both.intent]);
    assert_eq!(bob.scan().await?.settled_intents, [bob_both.intent]);
    assert_eq!(
        alice
            .balances(Some(0))?
            .get(&banana)
            .map(|balance| balance.unspent),
        Some(2 * WANTED),
        "the creator receives what the terms of each intent want one time"
    );

    // US4 scenario 5 (SC-013): the wallet shows which submissions for the first solver settled, after how long, and
    // which stay open.
    let alice_open = alice
        .create_intent(
            0,
            tokens(apple, OFFERED),
            tokens(banana, WANTED),
            None,
            None,
            &for_first,
        )
        .await?;
    alice.scan().await?;
    let records = alice.solver_records()?;
    let record = records
        .iter()
        .find(|record| record.solver == first_ref)
        .context("the wallet keeps a record of the first solver")?;
    let shown: Vec<_> = record
        .submissions
        .iter()
        .map(|submission| {
            (
                submission.blob_hash,
                submission.state,
                submission.time_to_settle.is_some(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            (
                alice_swap.submission.blob_hash,
                SubmissionState::Settled,
                true
            ),
            (
                alice_both.submission.blob_hash,
                SubmissionState::Settled,
                true
            ),
            (
                alice_open.submission.blob_hash,
                SubmissionState::Open,
                false
            ),
        ]
    );

    // US4 scenario 3: the operator rotates the identity of the second solver with a wallet of its phrase, submits the
    // key event and starts the service again. After the new announcement, the wallet lists only the new keys.
    let mut rotated = common::wallet_with_pools(&chain, Vec::<MemoryIntentPool>::new()).await?;
    rotated.create_identity(&phrases[1])?;
    let rotation = rotated.rotate(0, &phrases[1], RotationReason::Planned)?;
    let gas_payer = PrivateKeySigner::random();
    chain.fund(gas_payer.address()).await?;
    let submitter = EthereumKeyEventSubmitter::new(chain.provider_with(gas_payer), chain.home);
    rotated
        .submit_key_event(&rotation.signed, &submitter)
        .await?;
    rotated.scan().await?;
    let mut second_again = service::service_on(
        &chain,
        rotated,
        vec![announcing(&pool, &second_nostr).await?],
        fees[1].clone(),
        false,
    )
    .await?;
    let rotated_identity = second_again.identity().await?;
    assert_ne!(
        rotated_identity.payload_keys, second_identity.payload_keys,
        "the premise: the rotation gives new payload keys"
    );
    let report = second_again.announce().await?;
    assert!(report.pool_errors.is_empty(), "{report}");
    let listed = alice.solvers().await?;
    assert_eq!(listed.len(), 2, "{listed:?}");
    let announcement = listed
        .iter()
        .find(|announcement| {
            announcement
                .identifier
                .parse::<IdentifierString>()
                .is_ok_and(|listed| {
                    listed.identifier == second_identity.identifier_string.identifier
                })
        })
        .context("the wallet lists the second solver")?;
    assert_eq!(
        (
            announcement.key_event_sequence_number,
            announcement.payload_keys
        ),
        (1, rotated_identity.payload_keys)
    );
    Ok(())
}

/// A client of the pool that signs the announcements with `keys`.
async fn announcing(pool: &LocalPool, keys: &Keys) -> anyhow::Result<NostrIntentPool> {
    Ok(pool.connect().await?.with_announcement_keys(keys.clone()))
}

/// The minimum fees of a solver: no fee for an intent of either kind, and `fee` for a partial transaction that leaves a
/// fee of the first kind.
fn minimum_fees(first: TokenKind, second: TokenKind, fee: u128) -> Vec<MinimumFee> {
    let intent = |kind: TokenKind| MinimumFee {
        submission_type: SubmissionType::Intent,
        logic_ref: kind.logic_ref,
        label_ref: kind.label_ref,
        quantity: 0,
    };
    vec![
        intent(first),
        intent(second),
        common::fee_minimum(first, fee),
    ]
}

/// The unspent tokens of the kind of identity 0 of the phrase, which a new wallet finds on the chain.
async fn unspent(chain: &Chain, phrase: &RecoveryPhrase, kind: TokenKind) -> anyhow::Result<u128> {
    let mut wallet = common::wallet(chain).await?;
    wallet.create_identity(phrase)?;
    wallet.scan().await?;
    Ok(wallet
        .balances(Some(0))?
        .get(&kind)
        .map_or(0, |balance| balance.unspent))
}

fn tokens(kind: TokenKind, quantity: u128) -> Tokens {
    Tokens { kind, quantity }
}

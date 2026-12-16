//! User Story 5 end to end (quickstart.md, End-to-end checks): pools and solvers of more than one operator, on relays
//! and Blossom servers in this process. A user gives an intent to a second solver of a new pool, and the first solver
//! still fills its copy: only one fill settles. The wallet changes to the new pool and the new solver with its parts
//! only, and a swap settles (SC-005). A pool drops a submission after its short lifetime, the wallet puts it in the pool
//! again, and it settles (SC-006). A user whose transfer no solver takes runs a solver of the user's own identity, with
//! a funded gas address and no open submissions, and the transfer settles (SC-007). The operator of the second solver
//! moves its surplus to another identity with a transfer, and the transfer settles (FR-027). Behind `slow-tests`: it
//! needs nargo, bb, forge and anvil, and the first run makes the Groth16 setup.

#![cfg(feature = "slow-tests")]

mod common;

use std::time::Duration;

use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::Party;
use anoma_intent_pool::{IntentPool, MinimumFee, SubmissionType};
use anoma_nostr_intent_pool::NostrIntentPool;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::intents::Tokens;
use anoma_wallet::transaction::Fee;
use anoma_wallet::{SolverChoice, SolverRef, TokenKind, Wallet};
use common::RpcWallet;
use common::service::{self, LocalPool};
use tempfile::TempDir;

/// The tokens of each resource that a mint gives.
const MINTED: u128 = 5;

/// The tokens that each intent of a swap gives up.
const OFFERED: u128 = 5;

/// The tokens that each intent of a swap wants. The solver keeps the rest of each offer.
const WANTED: u128 = 3;

/// The minimum fee of each solver for a transfer of its kind, and the fee of each transfer.
const FEE: u128 = 1;

/// The lifetime of the pool client that drops a submission.
const SHORT_LIFETIME: Duration = Duration::from_secs(2);

#[tokio::test(flavor = "multi_thread")]
async fn a_wallet_changes_to_a_new_pool_and_solver_and_a_user_runs_a_solver_for_own_submissions()
-> anyhow::Result<()> {
    let wrapper = service::wrapper()?;
    let work = TempDir::new()?;
    // The settlement chain is the home chain.
    let chain = Chain::deploy(&wrapper.keys, work.path(), ANVIL_CHAIN_ID).await?;
    let first_pool = LocalPool::new().await?;
    let new_pool = LocalPool::new().await?;
    let issuers = [Party::new(1001), Party::new(1002), Party::new(1003)];
    let [apple, banana, cherry] = [
        common::kind(&issuers[0])?,
        common::kind(&issuers[1])?,
        common::kind(&issuers[2])?,
    ];
    // The two operators take no fee in cherry.
    let operator_fees = minimum_fees(&[
        (SubmissionType::Intent, apple, 0),
        (SubmissionType::Intent, banana, 0),
        (SubmissionType::Fee, apple, FEE),
    ]);
    let first_phrase = RecoveryPhrase::generate();
    let mut first = service::service(
        &chain,
        &first_phrase,
        vec![first_pool.connect().await?],
        operator_fees.clone(),
        true,
    )
    .await?;
    let second_phrase = RecoveryPhrase::generate();
    let mut second = service::service(
        &chain,
        &second_phrase,
        vec![new_pool.connect().await?],
        operator_fees,
        true,
    )
    .await?;
    let first_keys = first.identity().await?.payload_keys;
    let second_keys = second.identity().await?.payload_keys;

    let alice_phrase = RecoveryPhrase::generate();
    let bob_phrase = RecoveryPhrase::generate();
    let carol_phrase = RecoveryPhrase::generate();
    let mut alice = common::wallet_with_pools(&chain, vec![first_pool.connect().await?]).await?;
    let mut bob = common::wallet_with_pools(
        &chain,
        vec![first_pool.connect().await?, new_pool.connect().await?],
    )
    .await?;
    let mut carol = common::wallet_with_pools(&chain, vec![new_pool.connect().await?]).await?;
    let alice_identity = alice.create_identity(&alice_phrase)?;
    bob.create_identity(&bob_phrase)?;
    carol.create_identity(&carol_phrase)?;
    let [alice_owner, bob_owner, carol_owner] =
        [&alice_phrase, &bob_phrase, &carol_phrase].map(|phrase| {
            phrase
                .internal_identity(0, 0)
                .map(|identity| identity.external_identity())
        });
    let (alice_owner, bob_owner, carol_owner) = (alice_owner?, bob_owner?, carol_owner?);
    let mut mints = vec![(&issuers[0], &alice_owner); 3];
    mints.extend([(&issuers[1], &bob_owner); 3]);
    mints.push((&issuers[2], &carol_owner));
    common::mint_each(&chain, &wrapper, &mints, MINTED).await?;
    alice.scan().await?;
    bob.scan().await?;
    carol.scan().await?;

    // US5 scenario 2: the first solver does not fill the intent of Alice, and she gives it to the second solver of the
    // new pool. The first solver still fills its copy, and the copy of the second solver is then spent.
    let alice_first = alice
        .create_intent(
            0,
            tokens(apple, OFFERED),
            tokens(banana, WANTED),
            None,
            None,
            &SolverChoice::keys(first_keys),
        )
        .await?;
    let report = service::round(&mut first, &chain).await?;
    assert_eq!((report.filled, report.sent), (0, None), "{report:?}");
    alice = with_pools(alice, vec![new_pool.connect().await?]).await?;
    let alice_second = alice
        .create_intent(
            0,
            tokens(apple, OFFERED),
            tokens(banana, WANTED),
            None,
            Some(alice_first.intent),
            &SolverChoice::keys(second_keys),
        )
        .await?;
    let bob_both = bob
        .create_intent(
            0,
            tokens(banana, OFFERED),
            tokens(apple, WANTED),
            None,
            None,
            &SolverChoice {
                solvers: vec![SolverRef::Keys(first_keys), SolverRef::Keys(second_keys)],
                open: false,
            },
        )
        .await?;
    let report = service::round(&mut first, &chain).await?;
    assert_eq!(report.filled, 2, "{report:?}");
    let report = service::round(&mut second, &chain).await?;
    assert_eq!(report.skipped.get("spent"), Some(&2), "{report:?}");
    assert_eq!((report.filled, report.sent), (0, None), "{report:?}");
    let scan = alice.scan().await?;
    assert_eq!(scan.settled_intents, [alice_first.intent]);
    assert_eq!(scan.void_intents, [alice_second.intent]);
    assert_eq!(bob.scan().await?.settled_intents, [bob_both.intent]);

    // SC-005: with the new pool and the second solver, a swap settles.
    let for_second = SolverChoice::keys(second_keys);
    let alice_swap = alice
        .create_intent(
            0,
            tokens(apple, OFFERED),
            tokens(banana, WANTED),
            None,
            None,
            &for_second,
        )
        .await?;
    let bob_swap = bob
        .create_intent(
            0,
            tokens(banana, OFFERED),
            tokens(apple, WANTED),
            None,
            None,
            &for_second,
        )
        .await?;
    let report = service::round(&mut second, &chain).await?;
    assert_eq!(report.filled, 2, "{report:?}");
    assert_eq!(alice.scan().await?.settled_intents, [alice_swap.intent]);
    assert_eq!(bob.scan().await?.settled_intents, [bob_swap.intent]);

    // SC-006: a client with a short lifetime puts the intent in the new pool, which drops it. The wallet puts it in
    // the pool again, and it settles.
    alice = with_pools(
        alice,
        vec![new_pool.connect_with_lifetime(SHORT_LIFETIME).await?],
    )
    .await?;
    let dropped = alice
        .create_intent(
            0,
            tokens(apple, OFFERED),
            tokens(banana, WANTED),
            None,
            None,
            &for_second,
        )
        .await?;
    tokio::time::sleep(SHORT_LIFETIME + Duration::from_secs(1)).await;
    let observer = new_pool.connect().await?;
    assert!(
        observer
            .submissions()
            .await?
            .iter()
            .all(|pooled| pooled.submission.blob_hash() != dropped.submission.blob_hash),
        "the pool drops the submission after its lifetime"
    );
    alice = with_pools(alice, vec![new_pool.connect().await?]).await?;
    alice
        .resend_submission(dropped.submission.blob_hash)
        .await?;
    let bob_counter = bob
        .create_intent(
            0,
            tokens(banana, OFFERED),
            tokens(apple, WANTED),
            None,
            None,
            &for_second,
        )
        .await?;
    let report = service::round(&mut second, &chain).await?;
    assert_eq!(report.filled, 2, "{report:?}");
    assert_eq!(alice.scan().await?.settled_intents, [dropped.intent]);
    assert_eq!(bob.scan().await?.settled_intents, [bob_counter.intent]);

    // SC-007: no operator takes a fee in cherry. Carol runs a solver of her own identity for her transfer, with no
    // open submissions.
    let mut own = service::service(
        &chain,
        &carol_phrase,
        vec![new_pool.connect().await?],
        minimum_fees(&[(SubmissionType::Fee, cherry, FEE)]),
        false,
    )
    .await?;
    let own_keys = own.identity().await?.payload_keys;
    let transfer = carol
        .transfer(
            0,
            &alice_identity.identifier_string,
            cherry,
            MINTED - FEE,
            Fee {
                kind: cherry,
                quantity: FEE,
            },
            &SolverChoice {
                solvers: vec![SolverRef::Keys(second_keys), SolverRef::Keys(own_keys)],
                open: false,
            },
        )
        .await?;
    let report = service::round(&mut second, &chain).await?;
    assert_eq!(report.skipped.get("no minimum fee"), Some(&1), "{report:?}");
    assert_eq!(report.sent, None, "{report:?}");
    let report = service::round(&mut own, &chain).await?;
    assert_eq!(report.filled, 1, "{report:?}");
    assert_eq!(carol.scan().await?.settled, [transfer.transaction]);
    alice.scan().await?;
    assert_eq!(
        alice
            .balances(Some(0))?
            .get(&cherry)
            .map(|balance| balance.unspent),
        Some(MINTED - FEE)
    );

    // FR-027: the operator of the second solver moves its surplus of apples to another identity, through its solver.
    let mut operator = common::wallet_with_pools(&chain, vec![new_pool.connect().await?]).await?;
    operator.create_identity(&second_phrase)?;
    let other = operator.create_identity(&second_phrase)?;
    operator.scan().await?;
    let surplus = 2 * (OFFERED - WANTED);
    assert_eq!(
        operator
            .balances(Some(0))?
            .get(&apple)
            .map(|balance| balance.unspent),
        Some(surplus),
        "the second solver keeps the surplus of two swaps"
    );
    let moved = operator
        .transfer(
            0,
            &other.identifier_string,
            apple,
            surplus - FEE,
            Fee {
                kind: apple,
                quantity: FEE,
            },
            &for_second,
        )
        .await?;
    let report = service::round(&mut second, &chain).await?;
    assert_eq!(report.filled, 1, "{report:?}");
    assert_eq!(operator.scan().await?.settled, [moved.transaction]);
    assert_eq!(
        operator
            .balances(Some(other.index))?
            .get(&apple)
            .map(|balance| balance.unspent),
        Some(surplus - FEE)
    );
    Ok(())
}

/// The wallet with the same store and other pools.
async fn with_pools(
    wallet: RpcWallet<NostrIntentPool>,
    pools: Vec<NostrIntentPool>,
) -> anyhow::Result<RpcWallet<NostrIntentPool>> {
    let (store, mut parts) = wallet.into_parts();
    parts.pools = pools;
    Ok(Wallet::open(store, parts).await?)
}

fn minimum_fees(entries: &[(SubmissionType, TokenKind, u128)]) -> Vec<MinimumFee> {
    entries
        .iter()
        .map(|(submission_type, kind, quantity)| MinimumFee {
            submission_type: *submission_type,
            logic_ref: kind.logic_ref,
            label_ref: kind.label_ref,
            quantity: *quantity,
        })
        .collect()
}

fn tokens(kind: TokenKind, quantity: u128) -> Tokens {
    Tokens { kind, quantity }
}

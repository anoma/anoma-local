//! User Story 1 end to end (quickstart.md, End-to-end checks): Alice and Bob, with no native asset, each put an intent
//! in a pool of a relay and a Blossom server for one solver that they choose by its payload keys. The solver service
//! settles both intents in one transaction, each creator receives what its terms want, and the solver identity receives
//! the surplus. An intent stays open until a balancing intent arrives. The service skips an intent with a changed proof
//! and an intent whose explicit fee is below its minimum fee, and fills no intent a second time. A party with each
//! submission and no key of the solver reads no payload (SC-002). Behind `slow-tests`: it needs nargo, bb, forge and
//! anvil, and the first run makes the Groth16 setup.

#![cfg(feature = "slow-tests")]

mod common;

use std::collections::BTreeMap;

use anoma_arm::Fr;
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinPublicKeys, GrumpkinSecretKeys};
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::Party;
use anoma_intent::IntentPayload;
use anoma_intent_pool::{IntentPool, MinimumFee, PooledSubmission, SubmissionType};
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::ExternalIdentity;
use anoma_wallet::intents::Tokens;
use anoma_wallet::store::IntentState;
use anoma_wallet::{SolverChoice, TokenKind};
use anyhow::Context;
use common::service::{self, LocalPool};
use tempfile::TempDir;

/// The tokens of each resource that a mint gives.
const MINTED: u128 = 5;

/// The tokens that each intent of the swap gives up.
const OFFERED: u128 = 4;

/// The tokens that each intent of the swap wants. The solver keeps the rest of each offer.
const WANTED: u128 = 3;

/// The minimum fee of the solver for an intent whose fee is of the fee kind.
const FEE_MINIMUM: u128 = 2;

#[tokio::test(flavor = "multi_thread")]
async fn the_solver_service_settles_two_intents_for_its_payload_keys_in_one_transaction()
-> anyhow::Result<()> {
    let wrapper = service::wrapper()?;
    let work = TempDir::new()?;
    // The settlement chain is the home chain.
    let chain = Chain::deploy(&wrapper.keys, work.path(), ANVIL_CHAIN_ID).await?;
    let pool = LocalPool::new().await?;
    let issuers = [Party::new(1001), Party::new(1002), Party::new(1003)];
    let [apple, banana, fee] = [
        common::kind(&issuers[0])?,
        common::kind(&issuers[1])?,
        common::kind(&issuers[2])?,
    ];
    let solver_phrase = RecoveryPhrase::generate();
    let minimum_fees = [(apple, 0), (banana, 0), (fee, FEE_MINIMUM)]
        .map(|(kind, quantity)| MinimumFee {
            submission_type: SubmissionType::Intent,
            logic_ref: kind.logic_ref,
            label_ref: kind.label_ref,
            quantity,
        })
        .to_vec();
    let mut service = service::service(
        &chain,
        &solver_phrase,
        vec![pool.connect().await?],
        minimum_fees,
        false,
    )
    .await?;
    let choice = SolverChoice::keys(service.identity().await?.payload_keys);

    let mut alice = common::wallet_with_pools(&chain, vec![pool.connect().await?]).await?;
    let mut bob = common::wallet_with_pools(&chain, vec![pool.connect().await?]).await?;
    // The wallet of Mallory puts its submissions in a pool in memory, from which the test takes one to change.
    let mut mallory = common::wallet(&chain).await?;
    let alice_phrase = RecoveryPhrase::generate();
    let bob_phrase = RecoveryPhrase::generate();
    let mallory_phrase = RecoveryPhrase::generate();
    alice.create_identity(&alice_phrase)?;
    bob.create_identity(&bob_phrase)?;
    mallory.create_identity(&mallory_phrase)?;
    let [alice_identity, bob_identity, mallory_identity] =
        [&alice_phrase, &bob_phrase, &mallory_phrase].map(published);
    let (alice_identity, bob_identity, mallory_identity) =
        (alice_identity?, bob_identity?, mallory_identity?);
    common::mint_each(
        &chain,
        &wrapper,
        &[
            (&issuers[0], &alice_identity),
            (&issuers[0], &alice_identity),
            (&issuers[2], &alice_identity),
            (&issuers[1], &bob_identity),
            (&issuers[0], &mallory_identity),
        ],
        MINTED,
    )
    .await?;
    alice.scan().await?;
    bob.scan().await?;
    mallory.scan().await?;

    // An intent that no other intent balances stays open.
    let alice_swap = alice
        .create_intent(
            0,
            tokens(apple, OFFERED),
            tokens(banana, WANTED),
            None,
            None,
            &choice,
        )
        .await?;
    let report = service::round(&mut service, &chain).await?;
    assert_eq!(
        (report.read, report.filled, report.sent),
        (1, 0, None),
        "no intent balances the intent of Alice: {report:?}"
    );

    // An intent with a changed proof, an intent with a fee below the minimum fee, and the intent that balances the
    // intent of Alice.
    let mallory_swap = mallory
        .create_intent(
            0,
            tokens(apple, OFFERED),
            tokens(banana, WANTED),
            None,
            None,
            &choice,
        )
        .await?;
    let mut changed = mallory.parts().pools[0]
        .submissions()
        .await?
        .into_iter()
        .find(|pooled| pooled.submission.blob_hash() == mallory_swap.submission.blob_hash)
        .context("the pool of Mallory has the intent")?
        .submission;
    changed.actions[0].compliance_proof.fields[0] += Fr::from(1u64);
    let mut observer = pool.connect().await?;
    observer.submit(&changed).await?;
    let below = alice
        .create_intent(
            0,
            tokens(apple, 1),
            tokens(banana, 1),
            Some(tokens(fee, FEE_MINIMUM - 1)),
            None,
            &choice,
        )
        .await?;
    let bob_swap = bob
        .create_intent(
            0,
            tokens(banana, OFFERED),
            tokens(apple, WANTED),
            None,
            None,
            &choice,
        )
        .await?;

    let report = service::round(&mut service, &chain).await?;
    assert_eq!(report.read, 4, "{report:?}");
    assert_eq!(
        report.skipped,
        BTreeMap::from([("below the minimum fee", 1), ("invalid proof", 1)])
    );
    assert_eq!(report.filled, 2, "{report:?}");
    assert!(report.sent.is_some(), "{report:?}");
    assert_eq!(alice.scan().await?.settled_intents, [alice_swap.intent]);
    assert_eq!(bob.scan().await?.settled_intents, [bob_swap.intent]);
    for (wallet_balance, kind) in [
        (alice.balances(Some(0))?.get(&banana).copied(), "banana"),
        (bob.balances(Some(0))?.get(&apple).copied(), "apple"),
    ] {
        assert_eq!(
            wallet_balance.map(|balance| balance.unspent),
            Some(WANTED),
            "the creator receives the {kind} tokens that its terms want"
        );
    }
    assert_eq!(
        alice
            .intents()?
            .iter()
            .find(|intent| intent.id == below.intent)
            .map(|intent| intent.state),
        Some(IntentState::Open),
        "the intent with a fee below the minimum fee stays open"
    );
    let mut solver_view = common::wallet(&chain).await?;
    solver_view.create_identity(&solver_phrase)?;
    solver_view.scan().await?;
    let solver_balances = solver_view.balances(Some(0))?;
    for kind in [apple, banana] {
        assert_eq!(
            solver_balances.get(&kind).map(|balance| balance.unspent),
            Some(OFFERED - WANTED),
            "the solver identity receives the surplus of {kind}"
        );
    }

    // The settled intents stay in the pool, and the service does not fill them again.
    let report = service::round(&mut service, &chain).await?;
    assert!(report.solved, "the settlement put new nullifiers on chain");
    assert_eq!(report.skipped.get("spent"), Some(&2), "{report:?}");
    assert_eq!((report.filled, report.sent), (0, None), "{report:?}");

    // SC-002: the solver reads the payload of each intent, and no other party reads one.
    let pooled = observer.submissions().await?;
    assert_eq!(pooled.len(), 4, "the pool has each submission");
    let solver_keys = solver_phrase
        .internal_identity(0, 0)?
        .grumpkin_secret_keys();
    for created in [&alice_swap, &below, &bob_swap] {
        let submission = pooled
            .iter()
            .find(|pooled| pooled.submission.blob_hash() == created.submission.blob_hash)
            .context("the pool has the intent")?;
        assert_eq!(
            payloads(submission, &solver_keys).len(),
            1,
            "the solver reads the payload of the intent"
        );
    }
    for (party, keys) in [
        ("a stranger", GrumpkinSecretKeys::random()),
        (
            "Alice",
            alice_phrase.internal_identity(0, 0)?.grumpkin_secret_keys(),
        ),
        (
            "Bob",
            bob_phrase.internal_identity(0, 0)?.grumpkin_secret_keys(),
        ),
    ] {
        for submission in &pooled {
            assert_eq!(
                payloads(submission, &keys),
                [],
                "{party} reads a payload of {}",
                alloy::hex::encode(submission.submission.blob_hash())
            );
        }
    }
    Ok(())
}

/// The external identity 0 of the phrase, which its identifier string publishes.
fn published(phrase: &RecoveryPhrase) -> anyhow::Result<ExternalIdentity> {
    Ok(phrase.internal_identity(0, 0)?.external_identity())
}

fn tokens(kind: TokenKind, quantity: u128) -> Tokens {
    Tokens { kind, quantity }
}

/// The intent payloads in the created resources of the submission that `keys` reads.
fn payloads<I>(
    pooled: &PooledSubmission<I>,
    keys: &GrumpkinSecretKeys,
) -> Vec<IntentPayload<GrumpkinPublicKeys>> {
    pooled
        .submission
        .actions
        .iter()
        .flat_map(|proved| &proved.action.resources)
        .filter(|resource| !resource.is_consumed)
        .filter_map(|resource| GrumpkinDiscovery.discover(&resource.app_data, keys))
        .flatten()
        .filter_map(|fields| IntentPayload::from_fields(&fields).ok())
        .collect()
}

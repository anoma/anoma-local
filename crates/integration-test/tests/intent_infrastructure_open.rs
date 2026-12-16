//! User Story 3 end to end (quickstart.md, End-to-end checks): open submissions in a pool of a relay and a Blossom
//! server. A solver that the wallets never chose, and that has no key of them, fills an open intent with an open intent
//! of another wallet, and takes the fee of an open transfer (SC-011). An open intent and an intent for a chosen solver
//! settle in one transaction of that solver. Two solvers that fill the same open intents race: one fill settles, and the
//! creator receives what the terms want one time (SC-012). Behind `slow-tests`: it needs nargo, bb, forge and anvil, and
//! the first run makes the Groth16 setup.

#![cfg(feature = "slow-tests")]

mod common;

use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::Party;
use anoma_intent_pool::{MinimumFee, SubmissionType};
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::intents::Tokens;
use anoma_wallet::transaction::Fee;
use anoma_wallet::{SolverChoice, TokenKind};
use common::service::{self, LocalPool};
use tempfile::TempDir;

/// The tokens of each resource that a mint gives.
const MINTED: u128 = 5;

/// The tokens that each intent gives up and wants.
const OFFERED: u128 = 3;

/// The tokens that the open transfer gives to the receiver.
const TRANSFERRED: u128 = 3;

/// The minimum fee of each solver for a transfer, and the fee of the open transfer.
const FEE: u128 = 1;

#[tokio::test(flavor = "multi_thread")]
async fn a_solver_that_no_wallet_chose_fills_open_submissions_and_one_of_two_fills_settles()
-> anyhow::Result<()> {
    let wrapper = service::wrapper()?;
    let work = TempDir::new()?;
    // The settlement chain is the home chain.
    let chain = Chain::deploy(&wrapper.keys, work.path(), ANVIL_CHAIN_ID).await?;
    let pool = LocalPool::new().await?;
    let issuers = [Party::new(1001), Party::new(1002)];
    let [apple, banana] = [common::kind(&issuers[0])?, common::kind(&issuers[1])?];
    let minimum_fees = [
        (SubmissionType::Intent, apple, 0),
        (SubmissionType::Intent, banana, 0),
        (SubmissionType::Fee, apple, FEE),
    ]
    .map(|(submission_type, kind, quantity)| MinimumFee {
        submission_type,
        logic_ref: kind.logic_ref,
        label_ref: kind.label_ref,
        quantity,
    })
    .to_vec();
    let chosen_phrase = RecoveryPhrase::generate();
    let other_phrase = RecoveryPhrase::generate();
    let mut chosen = service::service(
        &chain,
        &chosen_phrase,
        vec![pool.connect().await?],
        minimum_fees.clone(),
        true,
    )
    .await?;
    let mut other = service::service(
        &chain,
        &other_phrase,
        vec![pool.connect().await?],
        minimum_fees,
        true,
    )
    .await?;
    let for_chosen = SolverChoice::keys(chosen.identity().await?.payload_keys);
    let open = SolverChoice {
        solvers: Vec::new(),
        open: true,
    };

    let mut alice = common::wallet_with_pools(&chain, vec![pool.connect().await?]).await?;
    let mut bob = common::wallet_with_pools(&chain, vec![pool.connect().await?]).await?;
    let alice_phrase = RecoveryPhrase::generate();
    let bob_phrase = RecoveryPhrase::generate();
    alice.create_identity(&alice_phrase)?;
    let bob_identity = bob.create_identity(&bob_phrase)?;
    let alice_owner = alice_phrase.internal_identity(0, 0)?.external_identity();
    let bob_owner = bob_phrase.internal_identity(0, 0)?.external_identity();
    // Alice has an apple resource for each intent and for the transfer, and Bob a banana resource for each intent.
    let mut mints = vec![(&issuers[0], &alice_owner); 4];
    mints.extend([(&issuers[1], &bob_owner); 3]);
    common::mint_each(&chain, &wrapper, &mints, MINTED).await?;
    alice.scan().await?;
    bob.scan().await?;
    let swap = |offer: TokenKind, want: TokenKind| (tokens(offer, OFFERED), tokens(want, OFFERED));

    // SC-011: the other solver fills two open intents and takes the fee of an open transfer.
    let (offer, want) = swap(apple, banana);
    let alice_open = alice
        .create_intent(0, offer, want, None, None, &open)
        .await?;
    let (offer, want) = swap(banana, apple);
    let bob_open = bob.create_intent(0, offer, want, None, None, &open).await?;
    let transfer = alice
        .transfer(
            0,
            &bob_identity.identifier_string,
            apple,
            TRANSFERRED,
            Fee {
                kind: apple,
                quantity: FEE,
            },
            &open,
        )
        .await?;
    let report = service::round(&mut other, &chain).await?;
    assert_eq!(report.filled, 3, "{report:?}");
    let scan = alice.scan().await?;
    assert_eq!(scan.settled_intents, [alice_open.intent]);
    assert_eq!(scan.settled, [transfer.transaction]);
    assert_eq!(bob.scan().await?.settled_intents, [bob_open.intent]);
    assert_eq!(
        alice
            .balances(Some(0))?
            .get(&banana)
            .map(|balance| balance.unspent),
        Some(OFFERED),
        "the creator of the open intent receives what its terms want"
    );
    assert_eq!(
        unspent(&chain, &other_phrase, apple).await?,
        FEE,
        "the other solver keeps the fee"
    );

    // An open intent and an intent for the chosen solver settle in one transaction.
    let (offer, want) = swap(apple, banana);
    let alice_open = alice
        .create_intent(0, offer, want, None, None, &open)
        .await?;
    let (offer, want) = swap(banana, apple);
    let bob_chosen = bob
        .create_intent(0, offer, want, None, None, &for_chosen)
        .await?;
    let report = service::round(&mut chosen, &chain).await?;
    assert_eq!(report.filled, 2, "{report:?}");
    assert_eq!(alice.scan().await?.settled_intents, [alice_open.intent]);
    assert_eq!(bob.scan().await?.settled_intents, [bob_chosen.intent]);

    // SC-012: both solvers fill the same two open intents, and one fill settles.
    let (offer, want) = swap(apple, banana);
    let alice_open = alice
        .create_intent(0, offer, want, None, None, &open)
        .await?;
    let (offer, want) = swap(banana, apple);
    let bob_open = bob.create_intent(0, offer, want, None, None, &open).await?;
    let received_before = alice
        .balances(Some(0))?
        .get(&banana)
        .map_or(0, |balance| balance.unspent);
    let (first, second) = tokio::join!(chosen.round(), other.round());
    let reports = [first?, second?];
    let mut settled = 0;
    for report in &reports {
        assert_eq!(
            report.filled, 2,
            "each solver fills both open intents: {report:?}"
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
    assert_eq!(alice.scan().await?.settled_intents, [alice_open.intent]);
    assert_eq!(bob.scan().await?.settled_intents, [bob_open.intent]);
    assert_eq!(
        alice
            .balances(Some(0))?
            .get(&banana)
            .map(|balance| balance.unspent),
        Some(received_before + OFFERED),
        "the creator receives what the terms want one time"
    );
    Ok(())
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

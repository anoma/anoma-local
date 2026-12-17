//! User Story 2 end to end (quickstart.md, Intents): one identity opens eight intents over eight kinds of tokens and
//! makes one transfer while they are open. The intents fill each other in pairs, and the solver settles the pairs and
//! the transfer in a random order, one transaction each (SC-003). No key in a payload is a key of a published external
//! identity (SC-012). Of two intents that offer the same tokens, one settles and the wallet shows the other as void.
//! Behind `slow-tests`: it needs nargo, bb, forge and anvil, and the first run makes the Groth16 setup.

#![cfg(feature = "slow-tests")]

mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use anoma_arm::Fr;
use anoma_arm::field::from_bytes;
use anoma_discovery::{
    Discovery, DiscoveryPublicKeys, GrumpkinDiscovery, GrumpkinPublicKeys, GrumpkinSecretKeys,
};
use anoma_groth16_wrap::Groth16Wrapper;
use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures::{self, Party};
use anoma_intent::IntentPayload;
use anoma_intent_pool::{MinimumFee, SubmissionType};
use anoma_prover::{PartialTransaction, action};
use anoma_solver::cp_sat::CpSatMatcher;
use anoma_solver::{Solver, SurplusOwner};
use anoma_token::TokenLogic;
use anoma_wallet::TokenKind;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::ExternalIdentity;
use anoma_wallet::intents::Tokens;
use anoma_wallet::store::IntentState;
use anoma_wallet::transaction::{Balance, Fee};
use anyhow::Context;
use common::RpcWallet;
use rand_core::{OsRng, RngCore};
use tempfile::TempDir;

/// The kinds of tokens of the intents; intent `i` gives up kind `i` for kind `i ^ 1`.
const KINDS: usize = 8;

/// The tokens of each resource that a mint gives to identity 0.
const MINTED: u128 = 5;

/// The tokens that each intent gives up and wants.
const OFFERED: u128 = 3;

/// The tokens of kind 0 that identity 0 transfers to identity 1.
const TRANSFERRED: u128 = 3;

/// The tokens that the transfer leaves for the solver.
const FEE: u128 = 1;

#[tokio::test(flavor = "multi_thread")]
async fn a_wallet_settles_eight_intents_and_a_transfer_in_any_order() -> anyhow::Result<()> {
    let wrapper =
        fixtures::groth16_wrapper(&PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wrap-keys"))?;
    let work = TempDir::new()?;
    // The settlement chain is the home chain.
    let chain = Chain::deploy(&wrapper.keys, work.path(), ANVIL_CHAIN_ID).await?;
    let issuers: Vec<Party> = (0..KINDS as u64)
        .map(|index| Party::new(1001 + index))
        .collect();
    let kinds = issuers
        .iter()
        .map(|issuer| {
            Ok(TokenKind {
                logic_ref: fixtures::token_logic_ref()?,
                label_ref: issuer.key_hash(),
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    let sally = Party::new(4);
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
        minimum_fees: kinds
            .iter()
            .map(|kind| (SubmissionType::Intent, kind, 0))
            .chain([(SubmissionType::Fee, &kinds[0], FEE)])
            .map(|(submission_type, kind, quantity)| MinimumFee {
                submission_type,
                logic_ref: kind.logic_ref,
                label_ref: kind.label_ref,
                quantity,
            })
            .collect(),
    };
    let phrase = RecoveryPhrase::generate();
    let mut wallet = common::wallet(&chain).await?;
    let choice = common::choice(&solver);
    wallet.create_identity(&phrase)?;
    let receiver = wallet.create_identity(&phrase)?;
    let published = [0, receiver.index]
        .into_iter()
        .map(|index| Ok(phrase.internal_identity(index, 0)?.external_identity()))
        .collect::<anyhow::Result<Vec<ExternalIdentity>>>()?;

    // One mint transaction gives identity 0 one resource of each kind, and a second resource of kind 0 for the
    // transfer.
    let mut mints = PartialTransaction {
        actions: Vec::new(),
        rcv_total: anoma_arm::Scalar::from(0u64),
    };
    for (rcv, (issuer, kind)) in
        (21u64..).zip(issuers.iter().zip(&kinds).chain([(&issuers[0], &kinds[0])]))
    {
        let mint = common::mint(
            issuer,
            common::token(*kind, MINTED, &published[0]),
            &published[0],
            rcv,
        )?;
        mints = mints.compose(action::prove(fixtures::circuit_prover(), &mint)?);
    }
    common::settle(&chain, &wrapper, &mints).await?;
    assert_eq!(
        wallet.scan().await?.found.len(),
        KINDS + 1,
        "identity 0 finds each minted resource"
    );

    // Eight intents and one transfer are open at the same time.
    let mut intents = Vec::new();
    for (index, kind) in kinds.iter().enumerate() {
        intents.push(
            wallet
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
    let sent = wallet
        .transfer(
            0,
            &receiver.identifier_string,
            kinds[0],
            TRANSFERRED,
            Fee {
                kind: kinds[0],
                quantity: FEE,
            },
            &choice,
        )
        .await?;

    // SC-012: the solver finds no key of a published external identity in a payload, and no key that two payloads
    // share.
    let mut payload_keys = Vec::new();
    for intent in &intents {
        payload_keys.extend(keys_of_payload(
            &payload(&wallet, intent.submission.blob_hash, &solver.secret_keys).await?,
        ));
    }
    for identity in &published {
        assert!(
            keys_of_identity(identity)
                .iter()
                .all(|key| !payload_keys.contains(key)),
            "a payload binds a key of a published external identity"
        );
    }
    assert_eq!(
        payload_keys.iter().collect::<BTreeSet<_>>().len(),
        payload_keys.len(),
        "two payloads share a key"
    );

    // SC-003: the solver settles the pairs of intents and the transfer in a random order, one transaction each.
    let mut rounds: Vec<Round> = intents
        .chunks(2)
        .map(|pair| Round {
            blob_hashes: pair
                .iter()
                .map(|intent| intent.submission.blob_hash)
                .collect(),
            intents: pair.iter().map(|intent| intent.intent).collect(),
            transactions: Vec::new(),
        })
        .chain([Round {
            blob_hashes: vec![sent.submission.blob_hash],
            intents: Vec::new(),
            transactions: vec![sent.transaction],
        }])
        .collect();
    shuffle(&mut rounds);
    eprintln!(
        "the solver settles the rounds in the order {:?}",
        rounds
            .iter()
            .map(|round| round
                .blob_hashes
                .iter()
                .map(alloy::hex::encode)
                .collect::<Vec<_>>())
            .collect::<Vec<_>>()
    );
    for round in &mut rounds {
        shuffle(&mut round.blob_hashes);
        let filled = solve(&chain, &wrapper, &solver, &wallet, &round.blob_hashes).await?;
        assert_eq!(
            filled.iter().collect::<BTreeSet<_>>(),
            round.blob_hashes.iter().collect::<BTreeSet<_>>(),
            "the solver fills each partial transaction of the round"
        );
        let report = wallet.scan().await?;
        let mut settled_intents = report.settled_intents.clone();
        settled_intents.sort();
        assert_eq!(settled_intents, round.intents);
        assert_eq!(report.settled, round.transactions);
        assert_eq!(report.void_intents, Vec::<u64>::new());
    }
    assert!(
        wallet
            .intents()?
            .iter()
            .all(|intent| intent.state == IntentState::Settled),
        "each intent settles"
    );
    let balances = wallet.balances(Some(0))?;
    for (index, kind) in kinds.iter().enumerate() {
        // Each intent keeps its change and gets the offer of the other intent of its pair.
        let expected = if index == 0 {
            Balance {
                unspent: MINTED + MINTED - TRANSFERRED - FEE,
                spent: MINTED + MINTED,
                ..Balance::default()
            }
        } else {
            Balance {
                unspent: MINTED,
                spent: MINTED,
                ..Balance::default()
            }
        };
        assert_eq!(
            balances.get(kind),
            Some(&expected),
            "the balance of kind {index}"
        );
    }
    assert_eq!(
        wallet.balances(Some(receiver.index))?.get(&kinds[0]),
        Some(&Balance {
            unspent: TRANSFERRED,
            ..Balance::default()
        })
    );

    // Of two intents that offer the same tokens, the solver fills the one that it takes first, and the wallet shows the
    // other as void. They give up the tokens of kind 1 that the fill of intent 0 gave to its unpublished external
    // identity.
    let first = wallet
        .create_intent(
            0,
            tokens(kinds[1], OFFERED),
            tokens(kinds[0], OFFERED),
            None,
            None,
            &choice,
        )
        .await?;
    let alternative = wallet
        .create_intent(
            0,
            tokens(kinds[1], OFFERED),
            tokens(kinds[0], OFFERED),
            None,
            Some(first.intent),
            &choice,
        )
        .await?;
    assert_eq!(alternative.offered, first.offered);
    let counter = wallet
        .create_intent(
            0,
            tokens(kinds[0], OFFERED),
            tokens(kinds[1], OFFERED),
            None,
            None,
            &choice,
        )
        .await?;
    let mut blob_hashes = vec![
        first.submission.blob_hash,
        alternative.submission.blob_hash,
        counter.submission.blob_hash,
    ];
    shuffle(&mut blob_hashes);
    eprintln!(
        "the solver takes the intents in the order {:?}",
        blob_hashes
            .iter()
            .map(alloy::hex::encode)
            .collect::<Vec<_>>()
    );
    let filled = solve(&chain, &wrapper, &solver, &wallet, &blob_hashes).await?;
    let (winner, loser) = if filled.contains(&first.submission.blob_hash) {
        (&first, &alternative)
    } else {
        (&alternative, &first)
    };
    assert_eq!(
        filled.iter().collect::<BTreeSet<_>>(),
        BTreeSet::from([&winner.submission.blob_hash, &counter.submission.blob_hash])
    );
    let report = wallet.scan().await?;
    let mut settled_intents = report.settled_intents.clone();
    settled_intents.sort();
    let mut expected = vec![winner.intent, counter.intent];
    expected.sort();
    assert_eq!(settled_intents, expected);
    assert_eq!(report.void_intents, [loser.intent]);
    assert_eq!(
        wallet
            .intents()?
            .iter()
            .find(|intent| intent.id == loser.intent)
            .map(|intent| intent.state),
        Some(IntentState::Void)
    );
    Ok(())
}

/// The partial transactions that the solver settles in one transaction, and what the scan reports as settled then.
struct Round {
    blob_hashes: Vec<[u8; 32]>,
    /// The intents, by ID in the wallet store, in order.
    intents: Vec<u64>,
    transactions: Vec<u64>,
}

/// Gives the solver the pooled partial transactions `blob_hashes`, in this order, and settles its solution. Returns what
/// it filled.
async fn solve(
    chain: &Chain,
    wrapper: &Groth16Wrapper,
    solver: &Solver<GrumpkinDiscovery, CpSatMatcher>,
    wallet: &RpcWallet,
    blob_hashes: &[[u8; 32]],
) -> anyhow::Result<Vec<[u8; 32]>> {
    let pooled = common::pooled(wallet, blob_hashes).await?;
    let root = from_bytes(chain.verifier.latestCommitmentTreeRoot().call().await?.0)?;
    let solution = solver.solve(fixtures::circuit_prover(), &pooled, root, &BTreeSet::new())?;
    let partial = solution
        .partial
        .context("the solver fills the partial transactions")?;
    common::settle(chain, wrapper, &partial).await?;
    Ok(pooled
        .iter()
        .map(|pooled| pooled.submission.blob_hash())
        .filter(|blob_hash| solution.filled.contains(blob_hash))
        .collect())
}

/// The payload of a pooled intent, as the solver decrypts it.
async fn payload(
    wallet: &RpcWallet,
    blob_hash: [u8; 32],
    solver: &GrumpkinSecretKeys,
) -> anyhow::Result<IntentPayload<GrumpkinPublicKeys>> {
    common::pooled(wallet, &[blob_hash])
        .await?
        .iter()
        .flat_map(|pooled| &pooled.submission.actions)
        .flat_map(|proved| &proved.action.resources)
        .filter(|resource| !resource.is_consumed)
        .filter_map(|resource| GrumpkinDiscovery.discover(&resource.app_data, solver))
        .flatten()
        .find_map(|fields| IntentPayload::from_fields(&fields).ok())
        .with_context(|| {
            format!(
                "the solver finds no payload in {}",
                alloy::hex::encode(blob_hash)
            )
        })
}

/// The keys that a payload binds: the receiver of its terms, and the keys of its receiver.
fn keys_of_payload(payload: &IntentPayload<GrumpkinPublicKeys>) -> Vec<Fr> {
    [
        vec![
            payload.terms.want_value_ref,
            payload.terms.receiver_nullifier_key_commitment,
        ],
        payload.receiver.to_fields(),
    ]
    .concat()
}

/// The keys of an external identity, in the forms that a payload binds them.
fn keys_of_identity(identity: &ExternalIdentity) -> Vec<Fr> {
    [
        vec![identity.owner_key_hash(), identity.nullifier_key_commitment],
        identity.grumpkin_public_keys().to_fields(),
    ]
    .concat()
}

fn tokens(kind: TokenKind, quantity: u128) -> Tokens {
    Tokens { kind, quantity }
}

/// Puts `items` in a random order.
fn shuffle<T>(items: &mut [T]) {
    for last in (1..items.len()).rev() {
        let index = OsRng.next_u64() % (last as u64 + 1);
        items.swap(last, index as usize);
    }
}

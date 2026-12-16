//! The tests of User Story 3 on the memory chains: the rotation with the recovery phrase, its key event on the home
//! chain, and the moves of the resources of the earlier keys.

mod common;

use std::sync::Arc;
use std::time::Duration;

use alloy::primitives::B256;
use anoma_arm::Fr;
use anoma_arm::resource::Resource;
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinSecretKeys};
use anoma_intent::FeePayload;
use anoma_intent_pool::{IntentPool, ManualClock, MemoryIntentPool};
use anoma_wallet::chain::MemoryChainReader;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::{ExternalIdentity, KeyEvent, SignedKeyEvent};
use anoma_wallet::intents::Tokens;
use anoma_wallet::resolver::MemoryKeyStateReader;
use anoma_wallet::rotation::RotationReason;
use anoma_wallet::scan::KeyEventId;
use anoma_wallet::store::{
    IntentState, KeyEventRecord, KeyEventState, MemoryStore, ResourceState, StoreTx,
    TransactionKind, TransactionState, WalletStore,
};
use anoma_wallet::submit::{KeyEventSubmitter, MemoryKeyEventSubmitter, SubmitError};
use anoma_wallet::transaction::{Balance, Fee, Move, UnmovedReason, UnmovedResource};
use anoma_wallet::{Error, SolverChoice, TokenKind, Wallet};
use anyhow::Context;
use common::{HOME, RecordingProver};

type TestWallet = Wallet<MemoryStore, MemoryKeyStateReader, MemoryChainReader, MemoryIntentPool>;

/// A wallet with identity 0 on the memory chains, with the phrase of the identity, handles to its chains, and the keys
/// of its solver, which also gets the moves of the scan.
struct Setup {
    wallet: TestWallet,
    phrase: RecoveryPhrase,
    home: MemoryKeyStateReader,
    chain: MemoryChainReader,
    solver: GrumpkinSecretKeys,
    choice: SolverChoice,
}

impl Setup {
    async fn new() -> anyhow::Result<Self> {
        Self::with_pool(MemoryIntentPool::new(common::POOL_LIFETIME)).await
    }

    async fn with_pool(pool: MemoryIntentPool) -> anyhow::Result<Self> {
        let solver = GrumpkinSecretKeys::random();
        let choice = SolverChoice::keys(solver.public_keys());
        let mut parts = common::parts_with_pools(Arc::new(RecordingProver::default()), vec![pool]);
        parts.move_solvers = choice.clone();
        let (home, chain) = (parts.key_states.clone(), parts.chain.clone());
        let phrase = RecoveryPhrase::generate();
        let mut wallet = Wallet::create(MemoryStore::default(), parts).await?;
        wallet.create_identity(&phrase)?;
        Ok(Self {
            wallet,
            phrase,
            home,
            chain,
            solver,
            choice,
        })
    }

    /// A wallet on the same chains and the same pool lifetime, on a copy of the store of this wallet.
    async fn open_copy(&self) -> anyhow::Result<TestWallet> {
        let mut parts = common::parts(Arc::new(RecordingProver::default()));
        parts.move_solvers = self.choice.clone();
        parts.key_states = self.home.clone();
        parts.chain = self.chain.clone();
        Ok(Wallet::open(self.wallet.store().clone(), parts).await?)
    }

    fn submitter(&self) -> MemoryKeyEventSubmitter {
        MemoryKeyEventSubmitter::new(HOME, &self.home)
    }

    /// The published external identity of key event `sequence_number` of identity 0.
    fn published(&self, sequence_number: u64) -> anyhow::Result<ExternalIdentity> {
        Ok(self
            .phrase
            .internal_identity(0, sequence_number)?
            .external_identity())
    }

    /// Puts in a new block a token of `quantity` of `kind` for `owner`, with its payloads for `owner`, and returns it.
    fn receive(
        &self,
        owner: &ExternalIdentity,
        kind: TokenKind,
        quantity: u128,
        seed: u64,
    ) -> anyhow::Result<Resource> {
        let resource = Resource {
            logic_ref: kind.logic_ref,
            label_ref: kind.label_ref,
            value_ref: owner.owner_key_hash(),
            quantity,
            nonce: Fr::from(seed),
            nullifier_key_commitment: owner.nullifier_key_commitment,
            is_ephemeral: false,
            rand_seed: Fr::from(seed + 1),
        };
        common::receive(&self.chain, &resource, &owner.grumpkin_public_keys())?;
        Ok(resource)
    }

    /// Puts the actions of the pooled submission with the blob hash in a new block, as the AnomaVerifier executes them.
    async fn execute(&self, blob_hash: [u8; 32]) -> anyhow::Result<()> {
        let pooled = self.wallet.parts().pools[0].submissions().await?;
        let submission = pooled
            .into_iter()
            .find(|pooled| pooled.submission.blob_hash() == blob_hash)
            .context("the pool has the submission")?;
        let actions: Vec<_> = submission
            .submission
            .actions
            .into_iter()
            .map(|proved| proved.action)
            .collect();
        common::execute(&self.chain, &actions);
        Ok(())
    }

    /// The created resources of the pooled submission with the blob hash that the keys of `owner` find, in order.
    async fn created_for(
        &self,
        blob_hash: [u8; 32],
        owner: &GrumpkinSecretKeys,
    ) -> anyhow::Result<Vec<Resource>> {
        let pooled = self.wallet.parts().pools[0].submissions().await?;
        let submission = pooled
            .into_iter()
            .find(|pooled| pooled.submission.blob_hash() == blob_hash)
            .context("the pool has the submission")?;
        let mut found = Vec::new();
        for proved in &submission.submission.actions {
            for instance in proved.action.resources.iter().filter(|r| !r.is_consumed) {
                for fields in GrumpkinDiscovery
                    .discover(&instance.app_data, owner)
                    .unwrap_or_default()
                {
                    if let Ok(fields) = <&[Fr; 8]>::try_from(fields.as_slice())
                        && let Ok(resource) = Resource::from_fields(fields)
                        && resource.commitment() == instance.tag
                    {
                        found.push(resource);
                    }
                }
            }
        }
        Ok(found)
    }

    /// The key events of identity 0 in the store of `wallet`.
    fn key_events(wallet: &TestWallet) -> anyhow::Result<Vec<KeyEventRecord>> {
        let mut store = wallet.store().clone();
        Ok(store.transaction(|tx| tx.key_events(0))?)
    }

    fn key_event_state(&self, sequence_number: u64) -> anyhow::Result<KeyEventState> {
        Self::key_events(&self.wallet)?
            .into_iter()
            .find(|record| record.key_event.sequence_number == sequence_number)
            .map(|record| record.state)
            .context("the wallet has the key event")
    }

    fn balance(&mut self, kind: TokenKind) -> anyhow::Result<Balance> {
        Ok(self
            .wallet
            .balances(Some(0))?
            .get(&kind)
            .copied()
            .unwrap_or_default())
    }

    fn intent_state(&mut self, intent: u64) -> anyhow::Result<IntentState> {
        self.wallet
            .intents()?
            .into_iter()
            .find(|record| record.id == intent)
            .map(|record| record.state)
            .context("the wallet has the intent")
    }

    fn transaction_state(&mut self, transaction: u64) -> anyhow::Result<TransactionState> {
        self.wallet
            .transactions()?
            .into_iter()
            .find(|record| record.id == transaction)
            .map(|record| record.state)
            .context("the wallet has the transaction")
    }
}

fn kind(label: u64) -> TokenKind {
    TokenKind {
        logic_ref: common::token_logic_ref(),
        label_ref: Fr::from(label),
    }
}

fn apple() -> TokenKind {
    kind(5)
}

fn banana() -> TokenKind {
    kind(6)
}

fn fee(kind: TokenKind, quantity: u128) -> Fee {
    Fee { kind, quantity }
}

fn tokens(kind: TokenKind, quantity: u128) -> Tokens {
    Tokens { kind, quantity }
}

/// The digest of the owner key of key event `sequence_number` of identity 0 of the phrase.
fn key_digest(phrase: &RecoveryPhrase, sequence_number: u64) -> anyhow::Result<B256> {
    Ok(anoma_account::key_digest(
        phrase
            .internal_identity(0, sequence_number)?
            .owner_signing_key()
            .verifying_key(),
    ))
}

#[tokio::test]
async fn rotate_with_a_wrong_phrase_gives_wrong_phrase_before_any_write() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let before = (
        Setup::key_events(&setup.wallet)?,
        setup.wallet.identities()?,
    );

    let result = setup
        .wallet
        .rotate(0, &RecoveryPhrase::generate(), RotationReason::Theft);

    assert!(
        matches!(result, Err(Error::WrongPhrase { identity: 0 })),
        "{result:?}"
    );
    assert_eq!(
        (
            Setup::key_events(&setup.wallet)?,
            setup.wallet.identities()?
        ),
        before,
        "the wallet keeps nothing"
    );
    Ok(())
}

#[tokio::test]
async fn rotate_keeps_the_new_key_event_and_no_key_of_a_later_one() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;

    let rotation = setup
        .wallet
        .rotate(0, &setup.phrase, RotationReason::Planned)?;

    let next = setup.phrase.internal_identity(0, 1)?;
    let expected = KeyEvent::new(1, &next.external_identity(), key_digest(&setup.phrase, 2)?);
    assert_eq!(rotation.signed.key_event, expected);
    let key_events = Setup::key_events(&setup.wallet)?;
    assert_eq!(
        key_events
            .iter()
            .map(|record| (record.key_event.sequence_number, record.state))
            .collect::<Vec<_>>(),
        [(0, KeyEventState::Signed), (1, KeyEventState::Signed)]
    );
    assert_eq!(key_events[1].internal_identity, next);
    assert_eq!(
        key_events[1].derivation_secret,
        setup.phrase.derivation_secret(0, 1)?
    );
    let later = setup.phrase.internal_identity(0, 2)?;
    assert!(
        key_events
            .iter()
            .all(|record| record.internal_identity != later),
        "the store holds no key of key event 2"
    );
    assert_eq!(setup.wallet.identity(0)?.sequence_number, 1);
    Ok(())
}

#[tokio::test]
async fn a_copy_of_the_store_cannot_rotate_or_set_keys() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let mut copy = setup.open_copy().await?;

    let result = copy.rotate(0, &RecoveryPhrase::generate(), RotationReason::Theft);
    assert!(
        matches!(result, Err(Error::WrongPhrase { identity: 0 })),
        "{result:?}"
    );

    // The thief signs a key event with the keys of the store: the owner key of key event 0 is not the next key.
    let stolen = Setup::key_events(&copy)?
        .into_iter()
        .next()
        .context("the copy has key event 0")?;
    let identifier_string = setup.wallet.identifier_string(0).await?;
    let forged = SignedKeyEvent::sign(
        HOME.chain_id,
        identifier_string.identifier,
        identifier_string.inception.clone(),
        KeyEvent::new(1, &stolen.internal_identity.external_identity(), B256::ZERO),
        &stolen.internal_identity,
    )?;
    let result = copy.submit_key_event(&forged, &setup.submitter()).await;
    assert!(
        matches!(&result, Err(Error::Submitter(error)) if matches!(
            error.downcast_ref::<SubmitError>(),
            Some(SubmitError::NextKeyMismatch { sequence_number: 1 })
        )),
        "{result:?}"
    );
    assert_eq!(
        setup
            .wallet
            .resolve(&identifier_string)
            .await?
            .external_identity,
        setup.published(0)?,
        "senders bind the external identity of the latest key event"
    );
    assert_eq!(
        Setup::key_events(&copy)?.len(),
        1,
        "the copy holds no key of a later key event"
    );
    Ok(())
}

#[tokio::test]
async fn rotate_signs_a_key_event_that_any_party_submits() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let identifier_string = setup.wallet.identifier_string(0).await?;

    let rotation = setup
        .wallet
        .rotate(0, &setup.phrase, RotationReason::Theft)?;
    assert_eq!(
        rotation.signed.inception, identifier_string.inception,
        "the account has no code, so the key event carries the inception"
    );
    let submission = setup
        .wallet
        .submit_key_event(&rotation.signed, &setup.submitter())
        .await?;

    assert!(submission.account_created);
    assert_eq!(setup.key_event_state(1)?, KeyEventState::Submitted);
    let key_state = setup.wallet.resolve(&identifier_string).await?;
    assert_eq!(
        (key_state.sequence_number, key_state.external_identity),
        (1, setup.published(1)?),
        "the identifier stays the same, and the key state shows the new keys"
    );
    assert_eq!(
        setup.wallet.identifier_string(0).await?.inception,
        None,
        "the account has code"
    );
    Ok(())
}

#[tokio::test]
async fn rotate_makes_one_move_for_each_resource_of_an_earlier_key() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let owner = setup.published(0)?;
    let first = setup.receive(&owner, apple(), 10, 1)?;
    let second = setup.receive(&owner, apple(), 4, 3)?;
    let third = setup.receive(&owner, banana(), 7, 5)?;
    setup.wallet.scan().await?;
    setup.wallet.set_fee_policy(apple(), 1)?;
    setup.wallet.set_fee_policy(banana(), 2)?;

    let rotation = setup
        .wallet
        .rotate(0, &setup.phrase, RotationReason::Theft)?;

    let mut moves = rotation.moves.clone();
    moves.sort_by_key(|planned| planned.consumed.clone());
    let mut expected = vec![
        Move {
            consumed: vec![first.commitment()],
            fee: fee(apple(), 1),
        },
        Move {
            consumed: vec![second.commitment()],
            fee: fee(apple(), 1),
        },
        Move {
            consumed: vec![third.commitment()],
            fee: fee(banana(), 2),
        },
    ];
    expected.sort_by_key(|planned| planned.consumed.clone());
    assert_eq!(moves, expected);
    assert_eq!(rotation.voided_intents, Vec::<u64>::new());
    assert_eq!(rotation.unmoved, []);
    Ok(())
}

#[tokio::test]
async fn rotate_reports_the_resources_with_no_fee_policy_or_a_fee_not_below_their_quantity()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let owner = setup.published(0)?;
    let small = setup.receive(&owner, apple(), 2, 1)?;
    let unpriced = setup.receive(&owner, banana(), 7, 3)?;
    setup.wallet.scan().await?;
    setup.wallet.set_fee_policy(apple(), 2)?;

    let rotation = setup
        .wallet
        .rotate(0, &setup.phrase, RotationReason::Planned)?;

    assert_eq!(rotation.moves, []);
    let mut unmoved = rotation.unmoved.clone();
    unmoved.sort_by_key(|resource| resource.commitment);
    let mut expected = vec![
        UnmovedResource {
            commitment: small.commitment(),
            kind: apple(),
            reason: UnmovedReason::FeeNotBelowQuantity { fee: 2 },
        },
        UnmovedResource {
            commitment: unpriced.commitment(),
            kind: banana(),
            reason: UnmovedReason::NoFeePolicy,
        },
    ];
    expected.sort_by_key(|resource| resource.commitment);
    assert_eq!(unmoved, expected);
    Ok(())
}

#[tokio::test]
async fn a_theft_rotation_moves_the_resources_of_open_intents_and_lists_the_voided_intents()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let owner = setup.published(0)?;
    // The intent takes the largest resources first, so it offers the resource of 4 and not the one of 3.
    let offered = setup.receive(&owner, apple(), 4, 1)?;
    let other = setup.receive(&owner, apple(), 3, 3)?;
    setup.wallet.scan().await?;
    let intent = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 4),
            tokens(banana(), 2),
            None,
            None,
            &setup.choice,
        )
        .await?;
    assert_eq!(
        intent.offered,
        [offered.commitment()],
        "the premise is that the intent offers the resource of 4"
    );
    setup.wallet.set_fee_policy(apple(), 1)?;

    let rotation = setup
        .wallet
        .rotate(0, &setup.phrase, RotationReason::Theft)?;

    let mut consumed: Vec<Fr> = rotation
        .moves
        .iter()
        .flat_map(|planned| planned.consumed.clone())
        .collect();
    consumed.sort();
    let mut expected = vec![offered.commitment(), other.commitment()];
    expected.sort();
    assert_eq!(consumed, expected);
    assert_eq!(rotation.voided_intents, [intent.intent]);

    setup
        .wallet
        .send_moves(&rotation.moves, &setup.choice)
        .await?;
    assert_eq!(setup.intent_state(intent.intent)?, IntentState::Void);
    Ok(())
}

#[tokio::test]
async fn a_planned_rotation_leaves_the_resources_of_open_intents() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let owner = setup.published(0)?;
    let offered = setup.receive(&owner, apple(), 4, 1)?;
    let other = setup.receive(&owner, apple(), 3, 3)?;
    setup.wallet.scan().await?;
    let intent = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 4),
            tokens(banana(), 2),
            None,
            None,
            &setup.choice,
        )
        .await?;
    assert_eq!(
        intent.offered,
        [offered.commitment()],
        "the premise is that the intent offers the resource of 4"
    );
    setup.wallet.set_fee_policy(apple(), 1)?;

    let rotation = setup
        .wallet
        .rotate(0, &setup.phrase, RotationReason::Planned)?;

    assert_eq!(
        rotation.moves,
        [Move {
            consumed: vec![other.commitment()],
            fee: fee(apple(), 1),
        }]
    );
    assert_eq!(rotation.voided_intents, Vec::<u64>::new());
    setup
        .wallet
        .send_moves(&rotation.moves, &setup.choice)
        .await?;
    setup.wallet.scan().await?;
    assert_eq!(setup.intent_state(intent.intent)?, IntentState::Open);
    assert_eq!(setup.balance(apple())?.reserved, 4 + 3);
    Ok(())
}

#[tokio::test]
async fn send_moves_creates_the_quantities_less_the_fee_for_the_current_external_identity()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let owner = setup.published(0)?;
    let resource = setup.receive(&owner, apple(), 10, 1)?;
    setup.wallet.scan().await?;
    setup.wallet.set_fee_policy(apple(), 1)?;
    let rotation = setup
        .wallet
        .rotate(0, &setup.phrase, RotationReason::Theft)?;

    let sent = setup
        .wallet
        .send_moves(&rotation.moves, &setup.choice)
        .await?;

    let [sent] = sent.as_slice() else {
        anyhow::bail!("one move")
    };
    assert_eq!(sent.consumed, [resource.commitment()]);
    let keys = setup.phrase.internal_identity(0, 1)?.grumpkin_secret_keys();
    let created = setup.created_for(sent.submission.blob_hash, &keys).await?;
    let new = setup.published(1)?;
    assert_eq!(
        created
            .iter()
            .map(|created| (
                created.quantity,
                created.value_ref,
                created.nullifier_key_commitment
            ))
            .collect::<Vec<_>>(),
        [(10 - 1, new.owner_key_hash(), new.nullifier_key_commitment)]
    );
    assert_eq!(
        created.iter().map(Resource::commitment).collect::<Vec<_>>(),
        sent.created
    );
    let pooled = setup.wallet.parts().pools[0].submissions().await?;
    let actions = &pooled[0].submission.actions;
    let fee_payload = actions
        .iter()
        .flat_map(|proved| &proved.action.resources)
        .filter_map(|instance| GrumpkinDiscovery.discover(&instance.app_data, &setup.solver))
        .flatten()
        .find_map(|fields| FeePayload::from_fields(&fields).ok())
        .context("the solver finds the fee payload")?;
    assert_eq!(fee_payload.quantity, 1);
    assert!(
        fee_payload.check(actions).is_ok(),
        "the delta is the fee plus the rcv sum"
    );
    assert_eq!(setup.balance(apple())?.reserved, 10);
    let record = setup
        .wallet
        .transactions()?
        .into_iter()
        .find(|record| record.id == sent.transaction)
        .context("the wallet keeps the move")?;
    assert_eq!(
        (record.kind, record.state, record.expires_at),
        (
            TransactionKind::Move,
            TransactionState::InPool,
            pooled[0].expires_at
        ),
        "the wallet keeps the expiry of the pool entry"
    );

    setup.execute(sent.submission.blob_hash).await?;
    let report = setup.wallet.scan().await?;
    assert_eq!(report.settled, [sent.transaction]);
    assert_eq!(
        setup.balance(apple())?,
        Balance {
            unspent: 10 - 1,
            spent: 10,
            ..Balance::default()
        }
    );
    Ok(())
}

#[tokio::test]
async fn send_moves_joins_resources_in_one_move_with_the_fee_in_another_token() -> anyhow::Result<()>
{
    let mut setup = Setup::new().await?;
    let owner = setup.published(0)?;
    let apples = setup.receive(&owner, apple(), 3, 1)?;
    let bananas = setup.receive(&owner, banana(), 5, 3)?;
    setup.wallet.scan().await?;
    setup
        .wallet
        .rotate(0, &setup.phrase, RotationReason::Theft)?;

    let sent = setup
        .wallet
        .send_moves(
            &[Move {
                consumed: vec![apples.commitment(), bananas.commitment()],
                fee: fee(banana(), 2),
            }],
            &setup.choice,
        )
        .await?;

    let keys = setup.phrase.internal_identity(0, 1)?.grumpkin_secret_keys();
    let mut created: Vec<(Fr, u128)> = setup
        .created_for(sent[0].submission.blob_hash, &keys)
        .await?
        .iter()
        .map(|created| (created.label_ref, created.quantity))
        .collect();
    created.sort();
    assert_eq!(
        created,
        [(apple().label_ref, 3), (banana().label_ref, 5 - 2)],
        "the apples move whole, and the bananas leave the fee"
    );
    Ok(())
}

#[tokio::test]
async fn send_moves_of_a_spent_or_unknown_resource_gives_an_error_and_sends_nothing()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let owner = setup.published(0)?;
    let resource = setup.receive(&owner, apple(), 3, 1)?;
    let spent = setup.receive(&owner, apple(), 4, 3)?;
    setup.wallet.scan().await?;
    common::spend(
        &setup.chain,
        spent.nullifier(setup.phrase.internal_identity(0, 0)?.nullifier_key())?,
    );
    setup.wallet.scan().await?;

    let unknown = Fr::from(77u64);
    let result = setup
        .wallet
        .send_moves(
            &[Move {
                consumed: vec![resource.commitment(), unknown],
                fee: fee(apple(), 1),
            }],
            &setup.choice,
        )
        .await;
    assert!(
        matches!(result, Err(Error::UnknownResource { commitment }) if commitment == unknown),
        "{result:?}"
    );
    let result = setup
        .wallet
        .send_moves(
            &[Move {
                consumed: vec![spent.commitment()],
                fee: fee(apple(), 1),
            }],
            &setup.choice,
        )
        .await;
    assert!(
        matches!(result, Err(Error::ResourceSpent { commitment }) if commitment == spent.commitment()),
        "{result:?}"
    );
    let result = setup
        .wallet
        .send_moves(
            &[Move {
                consumed: Vec::new(),
                fee: fee(apple(), 1),
            }],
            &setup.choice,
        )
        .await;
    assert!(matches!(result, Err(Error::EmptyMove)), "{result:?}");
    assert_eq!(setup.wallet.parts().pools[0].submissions().await?, []);
    Ok(())
}

#[tokio::test]
async fn exposed_resources_lists_the_resources_of_earlier_keys_and_those_spent_by_someone_else()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let owner = setup.published(0)?;
    let kept = setup.receive(&owner, apple(), 10, 1)?;
    let taken = setup.receive(&owner, apple(), 4, 3)?;
    setup.wallet.scan().await?;
    setup.wallet.set_fee_policy(apple(), 1)?;
    assert_eq!(
        setup.wallet.exposed_resources()?.exposed,
        [],
        "the premise is that no earlier key exists before the rotation"
    );
    let rotation = setup
        .wallet
        .rotate(0, &setup.phrase, RotationReason::Theft)?;
    let sent = setup
        .wallet
        .send_moves(&rotation.moves, &setup.choice)
        .await?;

    let mut exposed: Vec<Fr> = setup
        .wallet
        .exposed_resources()?
        .exposed
        .iter()
        .map(|record| record.commitment)
        .collect();
    exposed.sort();
    let mut expected = vec![kept.commitment(), taken.commitment()];
    expected.sort();
    assert_eq!(
        exposed, expected,
        "an earlier key can spend both until the moves settle"
    );

    // A thief with the earlier key spends one resource first, and its move fails.
    common::spend(
        &setup.chain,
        taken.nullifier(setup.phrase.internal_identity(0, 0)?.nullifier_key())?,
    );
    let move_of = |commitment: Fr| {
        sent.iter()
            .find(|sent| sent.consumed == [commitment])
            .context("a move of the resource")
    };
    let (kept_move, taken_move) = (move_of(kept.commitment())?, move_of(taken.commitment())?);
    setup.execute(kept_move.submission.blob_hash).await?;
    let report = setup.wallet.scan().await?;

    assert_eq!(report.settled, [kept_move.transaction]);
    assert_eq!(report.failed, [taken_move.transaction]);
    assert_eq!(report.spent_by_other, [taken.commitment()]);
    let exposure = setup.wallet.exposed_resources()?;
    assert_eq!(
        exposure.exposed,
        [],
        "no earlier key spends a moved resource"
    );
    assert_eq!(
        exposure
            .spent_by_other
            .iter()
            .map(|record| record.commitment)
            .collect::<Vec<_>>(),
        [taken.commitment()]
    );
    Ok(())
}

#[tokio::test]
async fn scan_moves_a_late_resource_of_an_earlier_key_with_the_fee_policy_of_its_kind()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.wallet.set_fee_policy(apple(), 1)?;
    setup
        .wallet
        .rotate(0, &setup.phrase, RotationReason::Theft)?;
    let old = setup.published(0)?;
    let late = setup.receive(&old, apple(), 8, 1)?;
    let unpriced = setup.receive(&old, banana(), 5, 3)?;

    let report = setup.wallet.scan().await?;

    let [moved] = report.moves.as_slice() else {
        anyhow::bail!("one move: {report:?}")
    };
    let record = setup
        .wallet
        .transactions()?
        .into_iter()
        .find(|record| record.id == *moved)
        .context("the wallet keeps the move")?;
    assert_eq!(
        (
            record.kind,
            record.consumed,
            record.fee_kind,
            record.fee_quantity
        ),
        (TransactionKind::Move, vec![late.commitment()], apple(), 1)
    );
    assert_eq!(
        report.unmoved,
        [UnmovedResource {
            commitment: unpriced.commitment(),
            kind: banana(),
            reason: UnmovedReason::NoFeePolicy,
        }]
    );
    Ok(())
}

#[tokio::test]
async fn scan_with_no_solver_for_the_moves_reports_a_late_resource_as_not_sent_and_keeps_it_unspent()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.wallet.set_fee_policy(apple(), 1)?;
    setup
        .wallet
        .rotate(0, &setup.phrase, RotationReason::Theft)?;
    let late = setup.receive(&setup.published(0)?, apple(), 8, 1)?;
    let mut parts = common::parts(Arc::new(RecordingProver::default()));
    parts.key_states = setup.home.clone();
    parts.chain = setup.chain.clone();
    assert_eq!(parts.move_solvers, SolverChoice::default(), "the premise");
    let mut wallet = Wallet::open(setup.wallet.store().clone(), parts).await?;

    let report = wallet.scan().await?;

    assert!(report.moves.is_empty(), "{report:?}");
    assert_eq!(
        report.unmoved,
        [UnmovedResource {
            commitment: late.commitment(),
            kind: apple(),
            reason: UnmovedReason::NotSent {
                error: Error::NoSolver.to_string(),
            },
        }]
    );
    assert_eq!(wallet.transactions()?, []);
    let state = wallet
        .resources()?
        .into_iter()
        .find(|record| record.commitment == late.commitment())
        .map(|record| record.state);
    assert_eq!(state, Some(ResourceState::Unspent));
    Ok(())
}

#[tokio::test]
async fn scan_reports_the_age_of_each_open_move_and_whether_its_pool_entry_expired()
-> anyhow::Result<()> {
    // The pool clock is at the start of the Unix time, so each entry expired long before the time of the scan.
    let clock = ManualClock::new(1);
    let mut setup =
        Setup::with_pool(MemoryIntentPool::with_clock(Duration::from_secs(60), clock)).await?;
    let owner = setup.published(0)?;
    setup.receive(&owner, apple(), 10, 1)?;
    setup.wallet.scan().await?;
    setup.wallet.set_fee_policy(apple(), 1)?;
    let rotation = setup
        .wallet
        .rotate(0, &setup.phrase, RotationReason::Theft)?;
    let sent = setup
        .wallet
        .send_moves(&rotation.moves, &setup.choice)
        .await?;
    let blocks = 3;
    for _ in 0..blocks {
        common::spend(&setup.chain, Fr::from(1000u64 + setup.chain.height()));
    }

    let report = setup.wallet.scan().await?;

    let [pending] = report.pending.as_slice() else {
        anyhow::bail!("one pending move: {report:?}")
    };
    assert_eq!(
        (pending.id, pending.age, pending.expired),
        (sent[0].transaction, blocks, true)
    );
    Ok(())
}

#[tokio::test]
async fn of_two_moves_of_the_same_resources_one_settles_and_the_other_fails() -> anyhow::Result<()>
{
    let mut setup = Setup::new().await?;
    let owner = setup.published(0)?;
    let resource = setup.receive(&owner, apple(), 10, 1)?;
    setup.wallet.scan().await?;
    setup.wallet.set_fee_policy(apple(), 1)?;
    let rotation = setup
        .wallet
        .rotate(0, &setup.phrase, RotationReason::Theft)?;
    let first = setup
        .wallet
        .send_moves(&rotation.moves, &setup.choice)
        .await?;

    // No solver takes the fee of 1, so the user sends a new move of the same resource with a higher fee.
    let second = setup
        .wallet
        .send_moves(
            &[Move {
                consumed: vec![resource.commitment()],
                fee: fee(apple(), 2),
            }],
            &setup.choice,
        )
        .await?;
    setup.execute(second[0].submission.blob_hash).await?;
    let report = setup.wallet.scan().await?;

    assert_eq!(report.settled, [second[0].transaction]);
    assert_eq!(report.failed, [first[0].transaction]);
    assert_eq!(
        setup.transaction_state(first[0].transaction)?,
        TransactionState::Failed
    );
    assert_eq!(setup.balance(apple())?.unspent, 10 - 2);
    Ok(())
}

#[tokio::test]
async fn a_key_event_that_a_reorg_removes_goes_back_to_signed_and_is_submitted_again()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let rotation = setup
        .wallet
        .rotate(0, &setup.phrase, RotationReason::Planned)?;
    setup
        .wallet
        .submit_key_event(&rotation.signed, &setup.submitter())
        .await?;
    setup.wallet.scan().await?;
    assert_eq!(setup.key_event_state(1)?, KeyEventState::OnChain);

    setup.home.remove_from(rotation.signed.identifier, 1);
    let report = setup.wallet.scan().await?;

    let reverted = KeyEventId {
        identity: 0,
        sequence_number: 1,
    };
    assert_eq!(report.reverted_key_events, [reverted]);
    assert_eq!(setup.key_event_state(1)?, KeyEventState::Signed);
    setup
        .wallet
        .submit_key_event(&rotation.signed, &setup.submitter())
        .await?;
    setup.wallet.scan().await?;
    assert_eq!(setup.key_event_state(1)?, KeyEventState::OnChain);
    Ok(())
}

#[tokio::test]
async fn a_key_event_of_another_wallet_with_the_same_sequence_number_supersedes_the_key_event()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let rotation = setup
        .wallet
        .rotate(0, &setup.phrase, RotationReason::Planned)?;

    // Another key event 1 with the committed owner key and another nullifier key commitment.
    let next = setup.phrase.internal_identity(0, 1)?;
    let mut other = rotation.signed.key_event.clone();
    other.external_identity.nullifierKeyCommitment = B256::with_last_byte(9);
    let other = SignedKeyEvent::sign(
        HOME.chain_id,
        rotation.signed.identifier,
        rotation.signed.inception.clone(),
        other,
        &next,
    )?;
    setup.submitter().submit(&other).await?;
    let report = setup.wallet.scan().await?;

    let superseded = KeyEventId {
        identity: 0,
        sequence_number: 1,
    };
    assert_eq!(report.superseded, [superseded]);
    assert_eq!(setup.key_event_state(1)?, KeyEventState::Superseded);
    assert_eq!(
        setup.wallet.identity(0)?.sequence_number,
        0,
        "the current key event of the wallet is key event 0 again"
    );
    Ok(())
}

#[tokio::test]
async fn cancel_intent_moves_the_offered_resources_and_the_intent_is_cancelled_when_the_move_settles()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.receive(&setup.published(0)?, apple(), 4, 1)?;
    setup.wallet.scan().await?;
    let intent = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 4),
            tokens(banana(), 2),
            None,
            None,
            &setup.choice,
        )
        .await?;

    let sent = setup
        .wallet
        .cancel_intent(intent.intent, 1, &setup.choice)
        .await?;

    assert_eq!(sent.consumed, intent.offered);
    setup.wallet.scan().await?;
    assert_eq!(
        setup.intent_state(intent.intent)?,
        IntentState::Open,
        "a solver can still fill the intent until the move settles"
    );
    setup.execute(sent.submission.blob_hash).await?;
    let report = setup.wallet.scan().await?;
    assert_eq!(report.settled, [sent.transaction]);
    assert_eq!(report.cancelled_intents, [intent.intent]);
    assert_eq!(report.void_intents, Vec::<u64>::new());
    assert_eq!(setup.intent_state(intent.intent)?, IntentState::Cancelled);
    assert_eq!(setup.balance(apple())?.unspent, 4 - 1);
    Ok(())
}

#[tokio::test]
async fn cancel_intent_of_an_unknown_intent_or_one_that_is_not_open_gives_an_error()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let offered = setup.receive(&setup.published(0)?, apple(), 4, 1)?;
    setup.wallet.scan().await?;
    let intent = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 4),
            tokens(banana(), 2),
            None,
            None,
            &setup.choice,
        )
        .await?;
    common::spend(
        &setup.chain,
        offered.nullifier(setup.phrase.internal_identity(0, 0)?.nullifier_key())?,
    );
    setup.wallet.scan().await?;
    assert_eq!(
        setup.intent_state(intent.intent)?,
        IntentState::Void,
        "the premise is that another transaction consumed the offered resource"
    );

    let result = setup
        .wallet
        .cancel_intent(intent.intent, 1, &setup.choice)
        .await;
    assert!(
        matches!(result, Err(Error::IntentNotOpen { intent: id }) if id == intent.intent),
        "{result:?}"
    );
    let unknown = intent.intent + 1;
    let result = setup.wallet.cancel_intent(unknown, 1, &setup.choice).await;
    assert!(
        matches!(result, Err(Error::UnknownIntent { intent: id }) if id == unknown),
        "{result:?}"
    );
    Ok(())
}

//! The tests of User Story 2 on the memory chains: each intent binds a new unpublished external identity, its payload
//! describes its actions, and the scan finds the resources of the unpublished external identities and settles or
//! voids the intents.

mod common;

use std::collections::BTreeSet;
use std::num::NonZeroU128;
use std::sync::Arc;
use std::time::Duration;

use anoma_arm::Fr;
use anoma_arm::action::{Action, MAX_RESOURCES, ResourceInstance};
use anoma_arm::app_data::{AppData, DeletionCriterion};
use anoma_arm::resource::Resource;
use anoma_discovery::{
    Discovery, DiscoveryPublicKeys, GrumpkinDiscovery, GrumpkinPublicKeys, GrumpkinSecretKeys,
};
use anoma_intent::{ExplicitFee, IntentPayload, Offer};
use anoma_intent_pool::{
    IntentPool, MemoryIntentPool, MemorySubmissionId, PooledSubmission, Receipt,
    SolverAnnouncement, Submission,
};
use anoma_prover::action::ProvedAction;
use anoma_prover::circuit_prover::Target;
use anoma_wallet::chain::MemoryChainReader;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::{ExternalIdentity, InternalIdentity};
use anoma_wallet::intents::Tokens;
use anoma_wallet::resolver::MemoryKeyStateReader;
use anoma_wallet::store::{IntentState, MemoryStore, ResourceOwner};
use anoma_wallet::transaction::{Balance, Fee};
use anoma_wallet::{Error, SolverChoice, TokenKind, Wallet};
use anyhow::Context;
use common::RecordingProver;

type TestWallet = Wallet<MemoryStore, MemoryKeyStateReader, MemoryChainReader, MemoryIntentPool>;

/// A wallet with identity 0 on the memory chains, with the phrase of its identities, a handle to its chain, its
/// recording prover and the keys of its solver.
struct Setup {
    wallet: TestWallet,
    phrase: RecoveryPhrase,
    chain: MemoryChainReader,
    prover: Arc<RecordingProver>,
    solver: GrumpkinSecretKeys,
    /// The choice of `solver`.
    choice: SolverChoice,
}

impl Setup {
    async fn new() -> anyhow::Result<Self> {
        let prover = Arc::new(RecordingProver::default());
        let solver = GrumpkinSecretKeys::random();
        let parts = common::parts(prover.clone());
        let chain = parts.chain.clone();
        let phrase = RecoveryPhrase::generate();
        let mut wallet = Wallet::create(MemoryStore::default(), parts).await?;
        wallet.create_identity(&phrase)?;
        Ok(Self {
            wallet,
            phrase,
            chain,
            prover,
            choice: SolverChoice::keys(solver.public_keys()),
            solver,
        })
    }

    /// The published external identity of key event 0 of identity `identity`.
    fn published(&self, identity: u32) -> anyhow::Result<ExternalIdentity> {
        Ok(self
            .phrase
            .internal_identity(identity, 0)?
            .external_identity())
    }

    /// The unpublished external identity `index` of key event 0 of identity 0.
    fn unpublished(&self, index: u32) -> anyhow::Result<InternalIdentity> {
        Ok(self
            .phrase
            .derivation_secret(0, 0)?
            .unpublished_identity(index)?)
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

    /// The actions of the pooled submission with the blob hash.
    async fn actions(&self, blob_hash: [u8; 32]) -> anyhow::Result<Vec<ProvedAction>> {
        self.wallet.parts().pools[0]
            .submissions()
            .await?
            .into_iter()
            .find(|intent| intent.submission.blob_hash() == blob_hash)
            .map(|intent| intent.submission.actions)
            .context("the pool has the intent")
    }

    /// The payload of the pooled intent, as the solver decrypts it.
    async fn payload(
        &self,
        blob_hash: [u8; 32],
    ) -> anyhow::Result<IntentPayload<GrumpkinPublicKeys>> {
        self.actions(blob_hash)
            .await?
            .iter()
            .flat_map(|proved| &proved.action.resources)
            .filter(|resource| !resource.is_consumed)
            .filter_map(|resource| GrumpkinDiscovery.discover(&resource.app_data, &self.solver))
            .flatten()
            .find_map(|fields| IntentPayload::from_fields(&fields).ok())
            .context("the solver finds the payload of the intent")
    }

    /// Puts in a new block the actions of the pooled intent and the action of the solver that fills it, as `fill` of
    /// `anoma-intent` builds it: it consumes the intent and creates the resource of its terms for the receiver of the
    /// payload. Returns that resource.
    async fn fill(&self, blob_hash: [u8; 32]) -> anyhow::Result<Resource> {
        let payload = self.payload(blob_hash).await?;
        let intent_nullifier = payload
            .intent(common::intent_logic_ref())
            .nullifier(payload.nullifier_key)?;
        let filling = payload.terms.filling_resource(intent_nullifier);
        let mut actions: Vec<Action> = self
            .actions(blob_hash)
            .await?
            .into_iter()
            .map(|proved| proved.action)
            .collect();
        actions.push(Action {
            resources: vec![
                ResourceInstance {
                    is_consumed: true,
                    tag: intent_nullifier,
                    logic_ref: common::intent_logic_ref(),
                    commitment_tree_root: Fr::from(0u64),
                    app_data: AppData::default(),
                },
                common::created(&filling, &payload.receiver)?,
            ],
        });
        common::execute(&self.chain, &actions);
        Ok(filling)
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

fn cherry() -> TokenKind {
    kind(7)
}

fn tokens(kind: TokenKind, quantity: u128) -> Tokens {
    Tokens { kind, quantity }
}

/// The public keys that the payload binds: the owner key hash and the nullifier key commitment of the terms, and the
/// coordinates of the discovery key and the encryption key of the receiver.
fn payload_keys(payload: &IntentPayload<GrumpkinPublicKeys>) -> Vec<Fr> {
    [
        vec![
            payload.terms.want_value_ref,
            payload.terms.receiver_nullifier_key_commitment,
        ],
        payload.receiver.to_fields(),
    ]
    .concat()
}

/// The public keys of the external identity, as `payload_keys` takes them.
fn identity_keys(identity: &ExternalIdentity) -> Vec<Fr> {
    [
        vec![identity.owner_key_hash(), identity.nullifier_key_commitment],
        identity.grumpkin_public_keys().to_fields(),
    ]
    .concat()
}

#[tokio::test]
async fn create_intent_binds_a_new_unpublished_external_identity_for_each_intent()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let owner = setup.published(0)?;
    let intents = 3;
    for seed in 0..intents {
        setup.receive(&owner, apple(), 4, 2 * u64::from(seed))?;
    }
    setup.wallet.scan().await?;

    let mut keys = Vec::new();
    for index in 0..intents {
        let created = setup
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
            created.receiver,
            ResourceOwner {
                identity: 0,
                sequence_number: 0,
                unpublished: Some(index),
            }
        );
        let payload = setup.payload(created.submission.blob_hash).await?;
        let receiver = setup.unpublished(index)?.external_identity();
        assert_eq!(
            payload_keys(&payload),
            identity_keys(&receiver),
            "the terms and the payload bind the unpublished external identity {index} of the derivation secret"
        );
        keys.extend(payload_keys(&payload));
    }
    assert_eq!(
        keys.iter().collect::<BTreeSet<_>>().len(),
        keys.len(),
        "no two intents share a key"
    );
    Ok(())
}

#[tokio::test]
async fn create_intent_binds_no_key_of_a_published_external_identity() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.wallet.create_identity(&setup.phrase)?;
    for identity in [0, 1] {
        setup.receive(&setup.published(identity)?, apple(), 4, identity.into())?;
    }
    setup.wallet.scan().await?;

    let mut keys = Vec::new();
    for identity in [0, 1] {
        let created = setup
            .wallet
            .create_intent(
                identity,
                tokens(apple(), 4),
                tokens(banana(), 2),
                None,
                None,
                &setup.choice,
            )
            .await?;
        keys.extend(payload_keys(
            &setup.payload(created.submission.blob_hash).await?,
        ));
    }

    let published: BTreeSet<Fr> = [setup.published(0)?, setup.published(1)?]
        .iter()
        .flat_map(identity_keys)
        .collect();
    assert!(
        keys.iter().all(|key| !published.contains(key)),
        "a key of a payload is a key of a published external identity"
    );
    Ok(())
}

#[tokio::test]
async fn create_intent_pools_an_intent_whose_payload_describes_its_actions() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let (held, offered, wanted) = (10, 4, 3);
    let token = setup.receive(&setup.published(0)?, apple(), held, 1)?;
    setup.wallet.scan().await?;

    let created = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), offered),
            tokens(banana(), wanted),
            None,
            None,
            &setup.choice,
        )
        .await?;

    assert_eq!(created.offered, [token.commitment()]);
    let payload = setup.payload(created.submission.blob_hash).await?;
    assert_eq!(
        payload.offer,
        Offer {
            logic_ref: apple().logic_ref,
            label_ref: apple().label_ref,
            quantity: offered,
        }
    );
    assert_eq!(
        (
            payload.terms.want_logic_ref,
            payload.terms.want_label_ref,
            payload.terms.want_quantity
        ),
        (banana().logic_ref, banana().label_ref, wanted)
    );
    assert_eq!(payload.fee, None, "the intent leaves no explicit fee");
    let actions = setup.actions(created.submission.blob_hash).await?;
    assert!(
        payload.check(&actions, common::intent_logic_ref()).is_ok(),
        "the delta of the actions is the offer minus the intent"
    );

    let [proved] = actions.as_slice() else {
        anyhow::bail!("one action")
    };
    let [consumed, intent, change] = proved.action.resources.as_slice() else {
        anyhow::bail!("the token, the intent and the change")
    };
    let owner = setup.phrase.internal_identity(0, 0)?;
    assert_eq!(consumed.tag, token.nullifier(owner.nullifier_key())?);
    assert_eq!(
        intent.tag,
        payload.intent(common::intent_logic_ref()).commitment()
    );
    assert!(
        [
            &intent.app_data.discovery_payload,
            &intent.app_data.resource_payload
        ]
        .into_iter()
        .flatten()
        .all(|blob| blob.deletion_criterion == DeletionCriterion::Immediately),
        "the verifier emits no event for the payload of the solver"
    );
    let receiver = setup.unpublished(0)?;
    let plaintexts = GrumpkinDiscovery
        .discover(&change.app_data, &receiver.grumpkin_secret_keys())
        .context("the unpublished external identity of the intent finds the change")?;
    let [plaintext] = plaintexts.as_slice() else {
        anyhow::bail!("one plaintext")
    };
    let change_resource = Resource::from_fields(
        plaintext
            .as_slice()
            .try_into()
            .context("a resource has eight fields")?,
    )?;
    assert_eq!(change.tag, change_resource.commitment());
    assert_eq!(
        (
            change_resource.label_ref,
            change_resource.quantity,
            change_resource.value_ref
        ),
        (
            apple().label_ref,
            held - offered,
            receiver.external_identity().owner_key_hash()
        )
    );
    Ok(())
}

#[tokio::test]
async fn create_intent_with_an_explicit_fee_gives_up_the_offer_and_the_fee_and_states_the_fee_in_the_payload()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let (held, offered, fee) = (10, 4, 2);
    setup.receive(&setup.published(0)?, apple(), held, 1)?;
    setup.wallet.scan().await?;

    let created = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), offered),
            tokens(banana(), 3),
            Some(tokens(apple(), fee)),
            None,
            &setup.choice,
        )
        .await?;

    let payload = setup.payload(created.submission.blob_hash).await?;
    assert_eq!(
        payload.fee,
        Some(ExplicitFee {
            logic_ref: apple().logic_ref,
            label_ref: apple().label_ref,
            quantity: NonZeroU128::new(fee).context("the fee is above 0")?,
        })
    );
    let actions = setup.actions(created.submission.blob_hash).await?;
    assert!(
        payload.check(&actions, common::intent_logic_ref()).is_ok(),
        "the delta of the actions is the offer plus the fee minus the intent"
    );
    let filling = setup.fill(created.submission.blob_hash).await?;
    setup.wallet.scan().await?;
    assert_eq!(setup.intent_state(created.intent)?, IntentState::Settled);
    assert_eq!(
        setup.balance(apple())?.unspent,
        held - offered - fee,
        "the change is what the offer and the fee leave"
    );
    assert_eq!(setup.balance(banana())?.unspent, filling.quantity);
    Ok(())
}

#[tokio::test]
async fn create_intent_with_an_explicit_fee_of_another_kind_keeps_the_change_of_each_kind()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let (apples, offered, cherries, fee) = (10, 4, 5, 2);
    let owner = setup.published(0)?;
    let apple_token = setup.receive(&owner, apple(), apples, 1)?;
    let cherry_token = setup.receive(&owner, cherry(), cherries, 3)?;
    setup.wallet.scan().await?;

    let created = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), offered),
            tokens(banana(), 3),
            Some(tokens(cherry(), fee)),
            None,
            &setup.choice,
        )
        .await?;

    assert_eq!(
        created.offered.iter().collect::<BTreeSet<_>>(),
        BTreeSet::from([&apple_token.commitment(), &cherry_token.commitment()]),
        "the intent gives up the resources of the offer and of the fee"
    );
    assert_eq!(setup.balance(cherry())?.reserved, cherries);
    let payload = setup.payload(created.submission.blob_hash).await?;
    let actions = setup.actions(created.submission.blob_hash).await?;
    assert!(
        payload.check(&actions, common::intent_logic_ref()).is_ok(),
        "the delta of the actions is the offer plus the fee minus the intent"
    );
    setup.fill(created.submission.blob_hash).await?;
    setup.wallet.scan().await?;
    assert_eq!(setup.balance(apple())?.unspent, apples - offered);
    assert_eq!(setup.balance(cherry())?.unspent, cherries - fee);
    Ok(())
}

#[tokio::test]
async fn create_intent_with_an_explicit_fee_of_0_leaves_no_fee() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.receive(&setup.published(0)?, apple(), 10, 1)?;
    setup.wallet.scan().await?;

    let created = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 4),
            tokens(banana(), 3),
            Some(tokens(cherry(), 0)),
            None,
            &setup.choice,
        )
        .await?;

    assert_eq!(setup.payload(created.submission.blob_hash).await?.fee, None);
    Ok(())
}

#[tokio::test]
async fn create_intent_with_too_little_for_the_offer_and_the_fee_gives_insufficient_funds()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let (held, offered) = (10, 9);
    setup.receive(&setup.published(0)?, apple(), held, 1)?;
    setup.wallet.scan().await?;
    let fee = held - offered + 1;

    let result = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), offered),
            tokens(banana(), 3),
            Some(tokens(apple(), fee)),
            None,
            &setup.choice,
        )
        .await;

    assert!(
        matches!(result, Err(Error::InsufficientFunds { needed, available, .. }) if needed == offered + fee && available == held),
        "{result:?}"
    );
    Ok(())
}

#[tokio::test]
async fn create_intent_makes_only_leaf_proofs_on_the_device() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.receive(&setup.published(0)?, apple(), 10, 1)?;
    setup.wallet.scan().await?;

    setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 4),
            tokens(banana(), 3),
            None,
            None,
            &setup.choice,
        )
        .await?;

    assert_eq!(
        setup.prover.proofs(),
        [
            ("compliance_3".to_owned(), Target::Leaf),
            (anoma_token::CIRCUIT.to_owned(), Target::Leaf),
            (anoma_intent::CIRCUIT.to_owned(), Target::Leaf),
            (anoma_token::CIRCUIT.to_owned(), Target::Leaf),
        ],
        "the device makes the compliance proof and a logic proof for each resource, and no step or root proof"
    );
    Ok(())
}

#[tokio::test]
async fn create_intent_reserves_the_offered_resources() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.wallet.create_identity(&setup.phrase)?;
    setup.receive(&setup.published(0)?, apple(), 10, 1)?;
    setup.wallet.scan().await?;

    setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 4),
            tokens(banana(), 3),
            None,
            None,
            &setup.choice,
        )
        .await?;

    assert_eq!(
        setup.balance(apple())?,
        Balance {
            reserved: 10,
            ..Balance::default()
        }
    );
    let to = setup.wallet.identifier_string(1).await?;
    let transfer = setup
        .wallet
        .transfer(
            0,
            &to,
            apple(),
            1,
            Fee {
                kind: apple(),
                quantity: 1,
            },
            &setup.choice,
        )
        .await;
    assert!(
        matches!(transfer, Err(Error::InsufficientFunds { available: 0, .. })),
        "a transfer does not consume a resource of an open intent: {transfer:?}"
    );
    Ok(())
}

#[tokio::test]
async fn create_intent_with_too_little_gives_insufficient_funds_and_takes_no_unpublished_external_identity()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let owner = setup.published(0)?;
    setup.receive(&owner, apple(), 3, 1)?;
    setup.wallet.scan().await?;

    let result = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 4),
            tokens(banana(), 3),
            None,
            None,
            &setup.choice,
        )
        .await;

    assert!(
        matches!(result, Err(Error::InsufficientFunds { kind, needed: 4, available: 3 }) if kind == apple()),
        "{result:?}"
    );
    assert_eq!(setup.prover.proofs(), [], "the wallet proves nothing");
    assert_eq!(setup.wallet.parts().pools[0].submissions().await?, []);
    assert_eq!(setup.wallet.intents()?, []);

    setup.receive(&owner, apple(), 1, 3)?;
    setup.wallet.scan().await?;
    let created = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 4),
            tokens(banana(), 3),
            None,
            None,
            &setup.choice,
        )
        .await?;
    assert_eq!(created.receiver.unpublished, Some(0));
    Ok(())
}

#[tokio::test]
async fn create_intent_with_more_resources_than_an_action_takes_gives_too_many_resources()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let owner = setup.published(0)?;
    for seed in 0..MAX_RESOURCES as u64 {
        setup.receive(&owner, apple(), 1, 2 * seed)?;
    }
    setup.wallet.scan().await?;

    let result = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), MAX_RESOURCES as u128),
            tokens(banana(), 3),
            None,
            None,
            &setup.choice,
        )
        .await;

    assert!(
        matches!(result, Err(Error::TooManyResources { needed, max: MAX_RESOURCES }) if needed == MAX_RESOURCES + 1),
        "the tokens and the intent: {result:?}"
    );
    assert_eq!(setup.balance(apple())?.unspent, MAX_RESOURCES as u128);
    Ok(())
}

#[tokio::test]
async fn create_intent_from_an_unknown_identity_gives_unknown_identity() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;

    let result = setup
        .wallet
        .create_intent(
            3,
            tokens(apple(), 1),
            tokens(banana(), 1),
            None,
            None,
            &setup.choice,
        )
        .await;

    assert!(
        matches!(result, Err(Error::UnknownIdentity { identity: 3 })),
        "{result:?}"
    );
    Ok(())
}

#[tokio::test]
async fn create_intent_as_an_alternative_offers_the_resources_of_the_other_intent()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.receive(&setup.published(0)?, apple(), 5, 1)?;
    setup.wallet.scan().await?;
    let first = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 5),
            tokens(banana(), 2),
            None,
            None,
            &setup.choice,
        )
        .await?;

    let alternative = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 4),
            tokens(cherry(), 1),
            None,
            Some(first.intent),
            &setup.choice,
        )
        .await?;

    assert_eq!(alternative.offered, first.offered);
    assert_eq!(alternative.receiver.unpublished, Some(1));
    let payload = setup.payload(alternative.submission.blob_hash).await?;
    assert!(
        payload
            .check(
                &setup.actions(alternative.submission.blob_hash).await?,
                common::intent_logic_ref()
            )
            .is_ok(),
        "the alternative leaves the rest of the resource as change"
    );
    assert_eq!(
        setup.balance(apple())?.reserved,
        5,
        "both intents reserve the same resource"
    );
    Ok(())
}

#[tokio::test]
async fn create_intent_as_an_alternative_to_an_unknown_intent_gives_unknown_intent()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;

    let result = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 1),
            tokens(banana(), 1),
            None,
            Some(7),
            &setup.choice,
        )
        .await;

    assert!(
        matches!(result, Err(Error::UnknownIntent { intent: 7 })),
        "{result:?}"
    );
    Ok(())
}

#[tokio::test]
async fn create_intent_as_an_alternative_to_a_settled_intent_gives_intent_not_open()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.receive(&setup.published(0)?, apple(), 5, 1)?;
    setup.wallet.scan().await?;
    let first = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 5),
            tokens(banana(), 2),
            None,
            None,
            &setup.choice,
        )
        .await?;
    setup.fill(first.submission.blob_hash).await?;
    setup.wallet.scan().await?;

    let result = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 5),
            tokens(cherry(), 1),
            None,
            Some(first.intent),
            &setup.choice,
        )
        .await;

    assert!(
        matches!(result, Err(Error::IntentNotOpen { intent }) if intent == first.intent),
        "{result:?}"
    );
    Ok(())
}

#[tokio::test]
async fn create_intent_whose_submission_fails_is_void_and_frees_its_resources() -> anyhow::Result<()>
{
    let choice = SolverChoice::keys(GrumpkinSecretKeys::random().public_keys());
    let parts = common::parts_with_pools(Arc::new(RecordingProver::default()), vec![FailingPool]);
    let chain = parts.chain.clone();
    let phrase = RecoveryPhrase::generate();
    let mut wallet = Wallet::create(MemoryStore::default(), parts).await?;
    wallet.create_identity(&phrase)?;
    let owner = phrase.internal_identity(0, 0)?.external_identity();
    let token = Resource {
        logic_ref: apple().logic_ref,
        label_ref: apple().label_ref,
        value_ref: owner.owner_key_hash(),
        quantity: 5,
        nonce: Fr::from(1u64),
        nullifier_key_commitment: owner.nullifier_key_commitment,
        is_ephemeral: false,
        rand_seed: Fr::from(2u64),
    };
    common::receive(&chain, &token, &owner.grumpkin_public_keys())?;
    wallet.scan().await?;

    let result = wallet
        .create_intent(
            0,
            tokens(apple(), 5),
            tokens(banana(), 2),
            None,
            None,
            &choice,
        )
        .await;

    assert!(matches!(result, Err(Error::Pool(_))), "{result:?}");
    let [record] = wallet.intents()?.try_into().map_err(|intents| {
        anyhow::anyhow!("the wallet keeps the intent of the failed submission: {intents:?}")
    })?;
    assert_eq!(record.state, IntentState::Void);
    assert_eq!(
        wallet
            .balances(Some(0))?
            .get(&apple())
            .map(|balance| balance.unspent),
        Some(5)
    );
    Ok(())
}

#[tokio::test]
async fn scan_finds_a_resource_of_an_unpublished_external_identity() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.receive(&setup.published(0)?, apple(), 5, 1)?;
    setup.wallet.scan().await?;
    setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 5),
            tokens(banana(), 2),
            None,
            None,
            &setup.choice,
        )
        .await?;
    let token = setup.receive(&setup.unpublished(0)?.external_identity(), cherry(), 7, 3)?;

    let report = setup.wallet.scan().await?;

    let [found] = report.found.as_slice() else {
        anyhow::bail!("the scan finds the token: {report:?}")
    };
    assert_eq!(found.resource, token);
    assert_eq!(
        found.owner,
        ResourceOwner {
            identity: 0,
            sequence_number: 0,
            unpublished: Some(0),
        }
    );
    assert_eq!(setup.balance(cherry())?.unspent, 7);
    Ok(())
}

#[tokio::test]
async fn scan_settles_an_intent_whose_filling_resource_is_on_chain() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let (held, offered, wanted) = (10, 4, 3);
    setup.receive(&setup.published(0)?, apple(), held, 1)?;
    setup.wallet.scan().await?;
    let created = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), offered),
            tokens(banana(), wanted),
            None,
            None,
            &setup.choice,
        )
        .await?;
    assert_eq!(
        setup.wallet.scan().await?.settled_intents,
        Vec::<u64>::new(),
        "the intent is open until its fill is on chain"
    );

    let filling = setup.fill(created.submission.blob_hash).await?;
    let report = setup.wallet.scan().await?;

    assert_eq!(report.settled_intents, [created.intent]);
    assert_eq!(report.void_intents, Vec::<u64>::new());
    let mut found: Vec<_> = report
        .found
        .iter()
        .map(|record| {
            (
                record.resource.label_ref,
                record.resource.quantity,
                record.owner,
            )
        })
        .collect();
    found.sort_by_key(|&(label_ref, ..)| label_ref);
    assert_eq!(
        found,
        [
            (apple().label_ref, held - offered, created.receiver),
            (banana().label_ref, wanted, created.receiver),
        ],
        "the change and the filling resource, for the unpublished external identity of the intent"
    );
    assert!(report.found.iter().any(|record| record.resource == filling));
    assert_eq!(setup.intent_state(created.intent)?, IntentState::Settled);
    assert_eq!(
        setup.balance(apple())?,
        Balance {
            unspent: held - offered,
            spent: held,
            ..Balance::default()
        }
    );
    assert_eq!(setup.balance(banana())?.unspent, wanted);
    assert_eq!(
        setup.wallet.scan().await?.settled_intents,
        Vec::<u64>::new(),
        "a later scan reports it no more"
    );
    Ok(())
}

#[tokio::test]
async fn scan_keeps_open_an_intent_whose_receiver_gets_another_resource_of_the_wanted_kind_and_quantity()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.receive(&setup.published(0)?, apple(), 5, 1)?;
    setup.wallet.scan().await?;
    let wanted = 2;
    let created = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 5),
            tokens(banana(), wanted),
            None,
            None,
            &setup.choice,
        )
        .await?;
    let receiver = setup.unpublished(0)?.external_identity();
    let token = setup.receive(&receiver, banana(), wanted, 3)?;
    assert_ne!(
        token.rand_seed,
        setup
            .payload(created.submission.blob_hash)
            .await?
            .terms
            .want_rand_seed,
        "the premise is that the token is not the filling resource"
    );

    let report = setup.wallet.scan().await?;

    assert_eq!(report.found.len(), 1, "the wallet finds the token");
    assert_eq!(report.settled_intents, Vec::<u64>::new());
    assert_eq!(setup.intent_state(created.intent)?, IntentState::Open);
    Ok(())
}

#[tokio::test]
async fn scan_voids_an_intent_whose_offered_resource_someone_else_consumes_first()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let token = setup.receive(&setup.published(0)?, apple(), 5, 1)?;
    setup.wallet.scan().await?;
    let created = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 5),
            tokens(banana(), 2),
            None,
            None,
            &setup.choice,
        )
        .await?;

    let owner = setup.phrase.internal_identity(0, 0)?;
    common::spend(&setup.chain, token.nullifier(owner.nullifier_key())?);
    let report = setup.wallet.scan().await?;

    assert_eq!(report.void_intents, [created.intent]);
    assert_eq!(report.spent_by_other, [token.commitment()]);
    assert_eq!(setup.intent_state(created.intent)?, IntentState::Void);
    assert_eq!(
        setup.balance(apple())?,
        Balance {
            spent_by_other: 5,
            ..Balance::default()
        }
    );
    Ok(())
}

#[tokio::test]
async fn scan_voids_the_alternative_of_an_intent_that_settles() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.receive(&setup.published(0)?, apple(), 5, 1)?;
    setup.wallet.scan().await?;
    let first = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 5),
            tokens(banana(), 2),
            None,
            None,
            &setup.choice,
        )
        .await?;
    let alternative = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 5),
            tokens(cherry(), 1),
            None,
            Some(first.intent),
            &setup.choice,
        )
        .await?;

    setup.fill(alternative.submission.blob_hash).await?;
    let report = setup.wallet.scan().await?;

    assert_eq!(report.settled_intents, [alternative.intent]);
    assert_eq!(report.void_intents, [first.intent]);
    assert_eq!(
        report.spent_by_other,
        [],
        "the wallet consumed the resource"
    );
    assert_eq!(setup.intent_state(first.intent)?, IntentState::Void);
    assert_eq!(
        setup.balance(apple())?,
        Balance {
            spent: 5,
            ..Balance::default()
        }
    );
    assert_eq!(setup.balance(cherry())?.unspent, 1);
    Ok(())
}

#[tokio::test]
async fn scan_after_a_reorg_opens_again_an_intent_whose_fill_left_the_chain() -> anyhow::Result<()>
{
    let mut setup = Setup::new().await?;
    setup.receive(&setup.published(0)?, apple(), 5, 1)?;
    setup.wallet.scan().await?;
    let created = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 5),
            tokens(banana(), 2),
            None,
            None,
            &setup.choice,
        )
        .await?;
    let fill_block = setup.chain.height();
    setup.fill(created.submission.blob_hash).await?;
    setup.wallet.scan().await?;
    assert_eq!(setup.intent_state(created.intent)?, IntentState::Settled);

    setup.chain.remove_blocks(fill_block);
    setup.receive(&setup.published(0)?, cherry(), 1, 3)?;
    let report = setup.wallet.scan().await?;

    assert!(report.rewind.is_some());
    assert_eq!(setup.intent_state(created.intent)?, IntentState::Open);
    assert_eq!(
        setup.balance(apple())?,
        Balance {
            reserved: 5,
            ..Balance::default()
        }
    );
    assert_eq!(setup.balance(banana())?, Balance::default());
    Ok(())
}

#[tokio::test]
async fn transfer_spends_the_resources_of_an_unpublished_external_identity() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.wallet.create_identity(&setup.phrase)?;
    setup.receive(&setup.published(0)?, apple(), 5, 1)?;
    setup.wallet.scan().await?;
    let created = setup
        .wallet
        .create_intent(
            0,
            tokens(apple(), 5),
            tokens(banana(), 3),
            None,
            None,
            &setup.choice,
        )
        .await?;
    let filling = setup.fill(created.submission.blob_hash).await?;
    setup.wallet.scan().await?;
    let to = setup.wallet.identifier_string(1).await?;

    let sent = setup
        .wallet
        .transfer(
            0,
            &to,
            banana(),
            2,
            Fee {
                kind: banana(),
                quantity: 1,
            },
            &setup.choice,
        )
        .await?;

    let [proved] = setup
        .actions(sent.submission.blob_hash)
        .await?
        .try_into()
        .map_err(|actions: Vec<_>| anyhow::anyhow!("one action, got {}", actions.len()))?;
    let owner = setup.unpublished(0)?;
    assert_eq!(
        proved.action.nullifiers().collect::<Vec<_>>(),
        [filling.nullifier(owner.nullifier_key())?]
    );
    assert_eq!(
        setup.balance(banana())?,
        Balance {
            reserved: 3,
            ..Balance::default()
        }
    );
    Ok(())
}

/// An intent pool whose submissions fail.
struct FailingPool;

impl IntentPool for FailingPool {
    type SubmissionId = MemorySubmissionId;
    type Error = std::io::Error;

    fn lifetime(&self) -> Duration {
        Duration::from_secs(3600)
    }

    fn id_to_bytes(id: &MemorySubmissionId) -> Vec<u8> {
        MemoryIntentPool::id_to_bytes(id)
    }

    fn id_from_bytes(bytes: &[u8]) -> Option<MemorySubmissionId> {
        MemoryIntentPool::id_from_bytes(bytes)
    }

    async fn submit(
        &mut self,
        _: &Submission,
    ) -> Result<Receipt<MemorySubmissionId>, std::io::Error> {
        Err(std::io::Error::other("the relay does not answer"))
    }

    async fn submissions(
        &self,
    ) -> Result<Vec<PooledSubmission<MemorySubmissionId>>, std::io::Error> {
        Ok(Vec::new())
    }

    async fn withdraw(&mut self, _: &Receipt<MemorySubmissionId>) -> Result<(), std::io::Error> {
        Ok(())
    }

    async fn announce(&mut self, _: &SolverAnnouncement) -> Result<(), std::io::Error> {
        Ok(())
    }

    async fn announcements(&self) -> Result<Vec<SolverAnnouncement>, std::io::Error> {
        Ok(Vec::new())
    }
}

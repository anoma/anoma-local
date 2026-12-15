//! The tests of User Story 4 on the memory chains: the restore of each identity of an owner phrase, with its key events,
//! its unpublished external identities and its resources, and the gaps of research D7.

mod common;

use std::sync::Arc;

use alloy::primitives::Bytes;
use anoma_arm::Fr;
use anoma_arm::resource::Resource;
use anoma_discovery::GrumpkinSecretKeys;
use anoma_intent_pool::MemoryIntentPool;
use anoma_wallet::chain::MemoryChainReader;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::{Identifier, InternalIdentity, KeyEvent, SignedKeyEvent};
use anoma_wallet::resolver::{KeyStateReader, MemoryKeyStateReader};
use anoma_wallet::restore::GAP_LIMIT;
use anoma_wallet::store::{
    IdentityKind, KeyEventState, MemoryStore, ResourceOwner, ResourceState, StoreTx, WalletStore,
};
use anoma_wallet::{Error, TokenKind, Wallet};
use common::{HOME, RecordingProver};

type TestWallet = Wallet<MemoryStore, MemoryKeyStateReader, MemoryChainReader, MemoryIntentPool>;

/// An empty wallet on the memory chains, a phrase that another wallet used, and handles to the chains.
struct Setup {
    wallet: TestWallet,
    phrase: RecoveryPhrase,
    key_states: MemoryKeyStateReader,
    chain: MemoryChainReader,
    kind: TokenKind,
    /// The seed of the nonce of the next resource, so that each resource has its own commitment.
    seed: u64,
}

impl Setup {
    async fn new() -> anyhow::Result<Self> {
        let parts = common::parts(
            Arc::new(RecordingProver::default()),
            GrumpkinSecretKeys::random().public_keys(),
        );
        let (key_states, chain) = (parts.key_states.clone(), parts.chain.clone());
        Ok(Self {
            wallet: Wallet::create(MemoryStore::default(), parts).await?,
            phrase: RecoveryPhrase::generate(),
            key_states,
            chain,
            kind: TokenKind {
                logic_ref: common::token_logic_ref(),
                label_ref: Fr::from(5u64),
            },
            seed: 1,
        })
    }

    /// The internal identity of key event `sequence_number` of identity `identity`.
    fn internal_identity(
        &self,
        identity: u32,
        sequence_number: u64,
    ) -> anyhow::Result<InternalIdentity> {
        Ok(self.phrase.internal_identity(identity, sequence_number)?)
    }

    /// The internal identity of the unpublished external identity `index` of key event `sequence_number`.
    fn unpublished_identity(
        &self,
        identity: u32,
        sequence_number: u64,
        index: u32,
    ) -> anyhow::Result<InternalIdentity> {
        Ok(self
            .phrase
            .derivation_secret(identity, sequence_number)?
            .unpublished_identity(index)?)
    }

    /// Key event `sequence_number` of identity `identity`, which commits to the owner key of the next one.
    fn key_event(&self, identity: u32, sequence_number: u64) -> anyhow::Result<KeyEvent> {
        let next = self.internal_identity(identity, sequence_number + 1)?;
        Ok(KeyEvent::new(
            sequence_number,
            &self
                .internal_identity(identity, sequence_number)?
                .external_identity(),
            anoma_account::key_digest(next.owner_signing_key().verifying_key()),
        ))
    }

    fn identifier(&self, identity: u32) -> anyhow::Result<Identifier> {
        Ok(self.key_event(identity, 0)?.identifier(&HOME))
    }

    /// Puts on the home chain the account of identity `identity` with its inception and the rotations up to key event
    /// `sequence_number`, each signed with its owner key.
    fn put_account(&self, identity: u32, sequence_number: u64) -> anyhow::Result<()> {
        let identifier = self.identifier(identity)?;
        self.key_states.push(SignedKeyEvent {
            home_chain_id: HOME.chain_id,
            identifier,
            inception: None,
            key_event: self.key_event(identity, 0)?,
            signature: Bytes::new(),
        });
        for rotation in 1..=sequence_number {
            self.key_states.push(SignedKeyEvent::sign(
                HOME.chain_id,
                identifier,
                None,
                self.key_event(identity, rotation)?,
                &self.internal_identity(identity, rotation)?,
            )?);
        }
        Ok(())
    }

    /// Puts in a new block a token of `quantity` for `owner`, with its payloads for `owner`, and returns it.
    fn receive(&mut self, owner: &InternalIdentity, quantity: u128) -> anyhow::Result<Resource> {
        let external_identity = owner.external_identity();
        let resource = Resource {
            logic_ref: self.kind.logic_ref,
            label_ref: self.kind.label_ref,
            value_ref: external_identity.owner_key_hash(),
            quantity,
            nonce: Fr::from(self.seed),
            nullifier_key_commitment: external_identity.nullifier_key_commitment,
            is_ephemeral: false,
            rand_seed: Fr::from(self.seed + 1),
        };
        self.seed += 2;
        common::receive(
            &self.chain,
            &resource,
            &external_identity.grumpkin_public_keys(),
        )?;
        Ok(resource)
    }

    /// The owners of the resources of the store, in the order of their quantities.
    fn owners(&mut self) -> anyhow::Result<Vec<ResourceOwner>> {
        let mut resources = transact(&mut self.wallet, |tx| tx.resources())?;
        resources.sort_by_key(|record| record.resource.quantity);
        Ok(resources.into_iter().map(|record| record.owner).collect())
    }
}

/// Runs a read of the store of the wallet.
fn transact<T>(
    wallet: &mut TestWallet,
    read: impl FnOnce(&mut <MemoryStore as WalletStore>::Tx<'_>) -> Result<T, std::convert::Infallible>,
) -> anyhow::Result<T> {
    let mut store = wallet.store().clone();
    Ok(store.transaction(read)?)
}

fn published(identity: u32, sequence_number: u64) -> ResourceOwner {
    ResourceOwner {
        identity,
        sequence_number,
        unpublished: None,
    }
}

fn unpublished(identity: u32, sequence_number: u64, index: u32) -> ResourceOwner {
    ResourceOwner {
        identity,
        sequence_number,
        unpublished: Some(index),
    }
}

#[tokio::test]
async fn restore_derives_each_key_event_up_to_the_sequence_number_on_the_home_chain()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let rotations = 3;
    setup.put_account(0, rotations)?;
    // The quantity of the token of key event `n` is `n + 1`, so that the owners come in the order of the key events.
    for sequence_number in 0..=rotations {
        let owner = setup.internal_identity(0, sequence_number)?;
        setup.receive(&owner, u128::from(sequence_number) + 1)?;
    }

    let report = setup
        .wallet
        .restore(&setup.phrase, IdentityKind::Owner)
        .await?;

    let [identity] = report.identities.as_slice() else {
        anyhow::bail!("the restore finds one identity: {report:?}")
    };
    assert_eq!(
        (
            identity.index,
            identity.kind,
            identity.identifier,
            identity.sequence_number,
            identity.has_code
        ),
        (
            0,
            IdentityKind::Owner,
            setup.identifier(0)?,
            rotations,
            true
        )
    );
    assert_eq!(identity.inception, setup.key_event(0, 0)?);
    let key_events = transact(&mut setup.wallet, |tx| tx.key_events(0))?;
    assert_eq!(
        key_events.len(),
        usize::try_from(rotations)? + 1,
        "the key events up to the sequence number on the home chain, and no later one"
    );
    let on_chain = setup.key_states.key_events(setup.identifier(0)?).await?;
    for (sequence_number, record) in (0..).zip(&key_events) {
        assert_eq!(record.key_event, setup.key_event(0, sequence_number)?);
        assert_eq!(
            record.internal_identity,
            setup.internal_identity(0, sequence_number)?
        );
        assert_eq!(
            record.derivation_secret,
            setup.phrase.derivation_secret(0, sequence_number)?
        );
        assert_eq!(
            record.signature,
            on_chain[usize::try_from(sequence_number)?].signature,
            "the signature of the key event on the home chain"
        );
        assert_eq!(record.state, KeyEventState::OnChain);
    }
    assert_eq!(
        setup.owners()?,
        (0..=rotations)
            .map(|sequence_number| published(0, sequence_number))
            .collect::<Vec<_>>(),
        "the token of each key event"
    );
    assert_eq!(report.resources.len(), usize::try_from(rotations)? + 1);
    assert!(
        report
            .resources
            .iter()
            .all(|record| record.state == ResourceState::Unspent)
    );
    Ok(())
}

#[tokio::test]
async fn restore_finds_an_identity_that_received_resources_with_no_account() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let owner = setup.internal_identity(2, 0)?;
    setup.receive(&owner, 7)?;

    let report = setup
        .wallet
        .restore(&setup.phrase, IdentityKind::Owner)
        .await?;

    assert_eq!(
        report
            .identities
            .iter()
            .map(|identity| (identity.index, identity.sequence_number, identity.has_code))
            .collect::<Vec<_>>(),
        [(0, 0, false), (1, 0, false), (2, 0, false)],
        "the identities up to the last one in use, as create_identity made them"
    );
    for identity in &report.identities {
        assert_eq!(identity.identifier, setup.identifier(identity.index)?);
        let key_events = transact(&mut setup.wallet, |tx| tx.key_events(identity.index))?;
        let [inception] = key_events.as_slice() else {
            anyhow::bail!("an identity with no account has only its inception: {key_events:?}")
        };
        assert_eq!(inception.key_event, setup.key_event(identity.index, 0)?);
        assert_eq!(
            inception.state,
            KeyEventState::Signed,
            "the state that create_identity gives"
        );
    }
    assert_eq!(setup.owners()?, [published(2, 0)]);
    let identifier_string = setup.wallet.identifier_string(2).await?;
    assert_eq!(
        identifier_string.inception,
        Some(setup.key_event(2, 0)?),
        "the identifier string has the inception while the account has no code"
    );
    Ok(())
}

#[tokio::test]
async fn restore_stops_after_twenty_identities_in_a_row_with_no_account_and_no_resource()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let last_found = GAP_LIMIT;
    let first_lost = last_found + GAP_LIMIT + 1;
    let owner = setup.internal_identity(0, 0)?;
    setup.receive(&owner, 1)?;
    // An account with no resource is in use.
    setup.put_account(last_found, 0)?;
    let lost = setup.internal_identity(first_lost, 0)?;
    setup.receive(&lost, 2)?;

    let report = setup
        .wallet
        .restore(&setup.phrase, IdentityKind::Owner)
        .await?;

    assert_eq!(
        report
            .identities
            .iter()
            .map(|identity| identity.index)
            .collect::<Vec<_>>(),
        (0..=last_found).collect::<Vec<_>>(),
        "a gap of {} identities is not too long, a gap of {GAP_LIMIT} is",
        GAP_LIMIT - 1
    );
    assert!(report.identities[usize::try_from(last_found)?].has_code);
    assert_eq!(setup.owners()?, [published(0, 0)]);
    Ok(())
}

#[tokio::test]
async fn restore_stops_after_twenty_unpublished_external_identities_in_a_row_with_no_resource()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.put_account(0, 1)?;
    let last_found = GAP_LIMIT;
    let first_lost = last_found + GAP_LIMIT + 1;
    for (quantity, index) in [(1, 0), (2, last_found), (3, first_lost)] {
        let owner = setup.unpublished_identity(0, 0, index)?;
        setup.receive(&owner, quantity)?;
    }
    // The gaps of each key event are apart.
    let owner = setup.unpublished_identity(0, 1, 3)?;
    setup.receive(&owner, 4)?;

    setup
        .wallet
        .restore(&setup.phrase, IdentityKind::Owner)
        .await?;

    assert_eq!(
        setup.owners()?,
        [
            unpublished(0, 0, 0),
            unpublished(0, 0, last_found),
            unpublished(0, 1, 3)
        ]
    );
    let first = transact(&mut setup.wallet, |tx| tx.unpublished_identities(0, 0))?;
    assert_eq!(
        first.iter().map(|record| record.index).collect::<Vec<_>>(),
        (0..=last_found).collect::<Vec<_>>(),
        "the unpublished external identities up to the last one in use, which the scan reads and a new intent follows"
    );
    for record in &first {
        assert_eq!(
            record.external_identity,
            setup
                .unpublished_identity(0, 0, record.index)?
                .external_identity()
        );
        assert_eq!(record.intent, None, "the restore knows no intent");
    }
    let second = transact(&mut setup.wallet, |tx| tx.unpublished_identities(0, 1))?;
    assert_eq!(
        second.iter().map(|record| record.index).collect::<Vec<_>>(),
        [0, 1, 2, 3]
    );
    Ok(())
}

#[tokio::test]
async fn restore_marks_a_resource_spent_before_it_as_spent_and_a_later_spend_as_spent_by_other()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let owner = setup.internal_identity(0, 0)?;
    let spent = setup.receive(&owner, 1)?;
    let kept = setup.receive(&owner, 2)?;
    common::spend(&setup.chain, spent.nullifier(owner.nullifier_key())?);

    let report = setup
        .wallet
        .restore(&setup.phrase, IdentityKind::Owner)
        .await?;

    let states = |records: &[anoma_wallet::store::ResourceRecord]| {
        let mut states: Vec<(u128, ResourceState)> = records
            .iter()
            .map(|record| (record.resource.quantity, record.state))
            .collect();
        states.sort_by_key(|&(quantity, _)| quantity);
        states
    };
    assert_eq!(
        states(&report.resources),
        [
            (spent.quantity, ResourceState::Spent),
            (kept.quantity, ResourceState::Unspent)
        ],
        "the restore has no transaction of the earlier wallet, so it does not blame another party"
    );
    let report = setup.wallet.scan().await?;
    assert_eq!(report.spent_by_other, [], "a later scan keeps the state");

    common::spend(&setup.chain, kept.nullifier(owner.nullifier_key())?);
    let report = setup.wallet.scan().await?;

    assert_eq!(report.spent_by_other, [kept.commitment()]);
    let resources = transact(&mut setup.wallet, |tx| tx.resources())?;
    assert_eq!(
        states(&resources),
        [
            (spent.quantity, ResourceState::Spent),
            (kept.quantity, ResourceState::SpentByOther)
        ]
    );
    Ok(())
}

#[tokio::test]
async fn restore_with_a_phrase_that_has_no_use_restores_nothing_and_creates_nothing()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let other = RecoveryPhrase::generate().internal_identity(0, 0)?;
    setup.receive(&other, 3)?;

    let report = setup
        .wallet
        .restore(&setup.phrase, IdentityKind::Owner)
        .await?;

    assert_eq!(report.identities, []);
    assert_eq!(report.resources, []);
    let (identities, resources, cursor) = transact(&mut setup.wallet, |tx| {
        Ok((tx.identities()?, tx.resources()?, tx.chain_cursor()?))
    })?;
    assert_eq!(identities, []);
    assert_eq!(resources, []);
    assert_eq!(cursor, None, "the store keeps no chain data");
    let report = setup
        .wallet
        .restore(&setup.phrase, IdentityKind::Owner)
        .await?;
    assert_eq!(
        report.identities,
        [],
        "the store is still empty, so a restore can run again"
    );
    Ok(())
}

#[tokio::test]
async fn restore_into_a_store_with_an_identity_gives_store_not_empty() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.wallet.create_identity(&setup.phrase)?;

    let result = setup
        .wallet
        .restore(&setup.phrase, IdentityKind::Owner)
        .await;

    assert!(matches!(result, Err(Error::StoreNotEmpty)), "{result:?}");
    assert_eq!(setup.wallet.identities()?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn restore_into_a_store_with_chain_data_gives_store_not_empty() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let owner = setup.internal_identity(0, 0)?;
    setup.receive(&owner, 1)?;
    setup.wallet.scan().await?;

    let result = setup
        .wallet
        .restore(&setup.phrase, IdentityKind::Owner)
        .await;

    assert!(matches!(result, Err(Error::StoreNotEmpty)), "{result:?}");
    assert_eq!(setup.wallet.identities()?, []);
    Ok(())
}

#[tokio::test]
async fn restore_with_a_key_event_that_the_phrase_does_not_derive_gives_foreign_key_event()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.put_account(0, 0)?;
    // The committed owner key signs a key event whose other keys the phrase does not derive.
    let mut key_event = setup.key_event(0, 1)?;
    key_event.external_identity.nullifierKeyCommitment =
        alloy::primitives::B256::from(anoma_arm::field::to_bytes(Fr::from(9u64)));
    setup.key_states.push(SignedKeyEvent::sign(
        HOME.chain_id,
        setup.identifier(0)?,
        None,
        key_event,
        &setup.internal_identity(0, 1)?,
    )?);

    let result = setup
        .wallet
        .restore(&setup.phrase, IdentityKind::Owner)
        .await;

    assert!(
        matches!(
            result,
            Err(Error::ForeignKeyEvent {
                sequence_number: 1,
                ..
            })
        ),
        "{result:?}"
    );
    assert_eq!(setup.wallet.identities()?, [], "the restore keeps nothing");
    Ok(())
}

#[tokio::test]
async fn restore_reads_the_blocks_after_its_first_read_in_the_scan() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let owner = setup.internal_identity(0, 0)?;
    setup.receive(&owner, 1)?;
    setup
        .wallet
        .restore(&setup.phrase, IdentityKind::Owner)
        .await?;
    let later = setup.receive(&owner, 2)?;

    let report = setup.wallet.scan().await?;

    assert_eq!(
        report
            .found
            .iter()
            .map(|record| record.resource)
            .collect::<Vec<_>>(),
        [later],
        "the scan continues after the blocks that the restore read"
    );
    Ok(())
}

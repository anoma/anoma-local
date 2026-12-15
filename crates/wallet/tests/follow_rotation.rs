//! The tests of a rotation that another wallet of the same identity made: the scan reports its key event, and
//! `follow_rotation` with the phrase checks it, keeps it and moves the resources of the earlier keys.

mod common;

use std::sync::Arc;

use alloy::primitives::B256;
use anoma_arm::Fr;
use anoma_arm::resource::Resource;
use anoma_discovery::GrumpkinSecretKeys;
use anoma_intent_pool::MemoryIntentPool;
use anoma_wallet::chain::MemoryChainReader;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::{ExternalIdentity, SignedKeyEvent};
use anoma_wallet::resolver::MemoryKeyStateReader;
use anoma_wallet::rotation::RotationReason;
use anoma_wallet::scan::KeyEventId;
use anoma_wallet::store::{KeyEventRecord, KeyEventState, MemoryStore, StoreTx, WalletStore};
use anoma_wallet::submit::{KeyEventSubmitter, MemoryKeyEventSubmitter};
use anoma_wallet::transaction::{Fee, Move};
use anoma_wallet::{Error, SolverChoice, TokenKind, Wallet};
use common::{HOME, Parts, RecordingProver};

type TestWallet = Wallet<MemoryStore, MemoryKeyStateReader, MemoryChainReader, MemoryIntentPool>;

/// Two wallets of identity 0 of one phrase on the same memory chains, as after a restore on a second device.
struct Setup {
    wallet: TestWallet,
    other: TestWallet,
    phrase: RecoveryPhrase,
    home: MemoryKeyStateReader,
    chain: MemoryChainReader,
}

impl Setup {
    async fn new() -> anyhow::Result<Self> {
        let first = parts();
        let (home, chain) = (first.key_states.clone(), first.chain.clone());
        let mut second = parts();
        second.key_states = home.clone();
        second.chain = chain.clone();
        let phrase = RecoveryPhrase::generate();
        let mut wallet = Wallet::create(MemoryStore::default(), first).await?;
        let mut other = Wallet::create(MemoryStore::default(), second).await?;
        wallet.create_identity(&phrase)?;
        other.create_identity(&phrase)?;
        Ok(Self {
            wallet,
            other,
            phrase,
            home,
            chain,
        })
    }

    fn submitter(&self) -> MemoryKeyEventSubmitter {
        MemoryKeyEventSubmitter::new(HOME, &self.home)
    }

    /// The other wallet rotates identity 0 and submits the key event.
    async fn rotate_in_the_other_wallet(&mut self) -> anyhow::Result<SignedKeyEvent> {
        let rotation = self
            .other
            .rotate(0, &self.phrase, RotationReason::Planned)?;
        self.other
            .submit_key_event(&rotation.signed, &self.submitter())
            .await?;
        Ok(rotation.signed)
    }

    fn published(&self, sequence_number: u64) -> anyhow::Result<ExternalIdentity> {
        Ok(self
            .phrase
            .internal_identity(0, sequence_number)?
            .external_identity())
    }

    /// Puts in a new block a token of `quantity` for `owner`, with its payloads for `owner`, and returns it.
    fn receive(&self, owner: &ExternalIdentity, quantity: u128) -> anyhow::Result<Resource> {
        let resource = Resource {
            logic_ref: apple().logic_ref,
            label_ref: apple().label_ref,
            value_ref: owner.owner_key_hash(),
            quantity,
            nonce: Fr::from(1u64),
            nullifier_key_commitment: owner.nullifier_key_commitment,
            is_ephemeral: false,
            rand_seed: Fr::from(2u64),
        };
        common::receive(&self.chain, &resource, &owner.grumpkin_public_keys())?;
        Ok(resource)
    }

    /// The key events of identity 0 in the store of the first wallet.
    fn key_events(&self) -> anyhow::Result<Vec<KeyEventRecord>> {
        let mut store = self.wallet.store().clone();
        Ok(store.transaction(|tx| tx.key_events(0))?)
    }
}

fn parts() -> Parts {
    common::parts(Arc::new(RecordingProver::default()))
}

fn apple() -> TokenKind {
    TokenKind {
        logic_ref: common::token_logic_ref(),
        label_ref: Fr::from(5u64),
    }
}

#[tokio::test]
async fn scan_reports_a_key_event_on_the_home_chain_that_the_wallet_did_not_make()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    assert_eq!(setup.wallet.scan().await?.other_key_events, []);

    setup.rotate_in_the_other_wallet().await?;
    let report = setup.wallet.scan().await?;

    assert_eq!(
        report.other_key_events,
        [KeyEventId {
            identity: 0,
            sequence_number: 1,
        }]
    );
    assert_eq!(setup.wallet.identity(0)?.sequence_number, 0);
    Ok(())
}

#[tokio::test]
async fn follow_rotation_keeps_the_key_event_of_the_home_chain_and_moves_the_resources_of_the_earlier_keys()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let resource = setup.receive(&setup.published(0)?, 10)?;
    setup.wallet.scan().await?;
    setup.wallet.set_fee_policy(apple(), 1)?;
    let signed = setup.rotate_in_the_other_wallet().await?;

    let followed = setup.wallet.follow_rotation(0, &setup.phrase).await?;

    assert_eq!(followed.sequence_numbers, [1]);
    assert_eq!(
        followed.moves,
        [Move {
            consumed: vec![resource.commitment()],
            fee: Fee {
                kind: apple(),
                quantity: 1,
            },
        }]
    );
    let key_events = setup.key_events()?;
    assert_eq!(
        key_events
            .iter()
            .map(|record| (&record.key_event, record.state))
            .collect::<Vec<_>>(),
        [
            (&key_events[0].key_event, key_events[0].state),
            (&signed.key_event, KeyEventState::OnChain)
        ]
    );
    assert_eq!(
        key_events[1].internal_identity,
        setup.phrase.internal_identity(0, 1)?
    );
    assert_eq!(setup.wallet.identity(0)?.sequence_number, 1);
    assert_eq!(setup.wallet.scan().await?.other_key_events, []);

    let sent = setup
        .wallet
        .send_moves(
            &followed.moves,
            &SolverChoice::keys(GrumpkinSecretKeys::random().public_keys()),
        )
        .await?;
    assert_eq!(sent.len(), 1);
    Ok(())
}

#[tokio::test]
async fn follow_rotation_with_a_key_event_that_the_phrase_does_not_derive_gives_foreign_key_event()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let identifier_string = setup.wallet.identifier_string(0).await?;
    // Someone with the owner key of key event 1 signs a key event 1 with another nullifier key commitment.
    let next = setup.phrase.internal_identity(0, 1)?;
    let mut key_event = setup
        .other
        .rotate(0, &setup.phrase, RotationReason::Planned)?
        .signed
        .key_event;
    key_event.external_identity.nullifierKeyCommitment = B256::with_last_byte(9);
    let foreign = SignedKeyEvent::sign(
        HOME.chain_id,
        identifier_string.identifier,
        identifier_string.inception,
        key_event,
        &next,
    )?;
    setup.submitter().submit(&foreign).await?;
    let before = setup.key_events()?;

    let result = setup.wallet.follow_rotation(0, &setup.phrase).await;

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
    assert_eq!(setup.key_events()?, before, "the wallet keeps nothing");
    Ok(())
}

#[tokio::test]
async fn follow_rotation_with_the_phrase_of_another_identity_gives_wrong_phrase()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.rotate_in_the_other_wallet().await?;

    let result = setup
        .wallet
        .follow_rotation(0, &RecoveryPhrase::generate())
        .await;

    assert!(
        matches!(result, Err(Error::WrongPhrase { identity: 0 })),
        "{result:?}"
    );
    assert_eq!(setup.key_events()?.len(), 1);
    Ok(())
}

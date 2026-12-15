//! The tests of User Story 1 on the memory chains: identities, identifier strings, resolution, scan, balances and
//! transfers.

mod common;

use std::sync::Arc;

use alloy::primitives::Bytes;
use anoma_arm::Fr;
use anoma_arm::app_data::DeletionCriterion;
use anoma_arm::resource::Resource;
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinSecretKeys};
use anoma_intent_pool::{IntentPool, MemoryIntentPool, MemorySubmissionId};
use anoma_wallet::chain::{ExecutedAction, MemoryChainReader, PayloadBlob, PayloadKind};
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::{
    Identifier, IdentifierString, InternalIdentity, KeyEvent, SignedKeyEvent,
};
use anoma_wallet::resolver::{self, KeyStateReader, MemoryKeyStateReader};
use anoma_wallet::store::MemoryStore;
use anoma_wallet::transaction::{Balance, Fee};
use anoma_wallet::{Error, TokenKind, Wallet};
use common::{HOME, RecordingProver};

type TestWallet = Wallet<MemoryStore, MemoryKeyStateReader, MemoryChainReader, MemoryIntentPool>;

/// A wallet on the memory chains, with the phrase of its identities and handles to its chains.
struct Setup {
    wallet: TestWallet,
    phrase: RecoveryPhrase,
    key_states: MemoryKeyStateReader,
    chain: MemoryChainReader,
    kind: TokenKind,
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
        })
    }

    /// Creates the identities 0 to `count - 1`.
    fn create_identities(&mut self, count: u32) -> anyhow::Result<()> {
        for _ in 0..count {
            self.wallet.create_identity(&self.phrase)?;
        }
        Ok(())
    }

    /// The internal identity of key event `sequence_number` of identity `identity`.
    fn internal_identity(
        &self,
        identity: u32,
        sequence_number: u64,
    ) -> anyhow::Result<InternalIdentity> {
        Ok(self.phrase.internal_identity(identity, sequence_number)?)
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

    /// Puts the inception of identity `identity` on the home chain, as the creation of its account emits it.
    fn put_inception(&self, identity: u32) -> anyhow::Result<()> {
        self.key_states.push(SignedKeyEvent {
            home_chain_id: HOME.chain_id,
            identifier: self.identifier(identity)?,
            inception: None,
            key_event: self.key_event(identity, 0)?,
            signature: Bytes::new(),
        });
        Ok(())
    }

    /// The rotation of identity `identity` to key event `sequence_number`, signed with its owner key.
    fn rotation(&self, identity: u32, sequence_number: u64) -> anyhow::Result<SignedKeyEvent> {
        Ok(SignedKeyEvent::sign(
            HOME.chain_id,
            self.identifier(identity)?,
            None,
            self.key_event(identity, sequence_number)?,
            &self.internal_identity(identity, sequence_number)?,
        )?)
    }

    /// Puts in a new block a token of `quantity` for `owner`, with its payloads for `owner`, and returns it.
    fn receive(
        &self,
        owner: &InternalIdentity,
        quantity: u128,
        seed: u64,
    ) -> anyhow::Result<Resource> {
        let external_identity = owner.external_identity();
        let resource = Resource {
            logic_ref: self.kind.logic_ref,
            label_ref: self.kind.label_ref,
            value_ref: external_identity.owner_key_hash(),
            quantity,
            nonce: Fr::from(seed),
            nullifier_key_commitment: external_identity.nullifier_key_commitment,
            is_ephemeral: false,
            rand_seed: Fr::from(seed + 1),
        };
        let app_data = GrumpkinDiscovery.app_data(
            &external_identity.grumpkin_public_keys(),
            &resource.to_fields(),
            DeletionCriterion::Never,
        )?;
        let commitment = resource.commitment();
        let mut payloads = Vec::new();
        for (kind, blobs) in [
            (PayloadKind::Discovery, &app_data.discovery_payload),
            (PayloadKind::Resource, &app_data.resource_payload),
        ] {
            payloads.extend(blobs.iter().enumerate().map(|(index, blob)| PayloadBlob {
                block: 0,
                kind,
                tag: commitment,
                index: index as u64,
                bytes: blob.bytes.clone(),
            }));
        }
        self.chain.push_block(
            vec![ExecutedAction {
                block: 0,
                nullifiers: Vec::new(),
                commitments: vec![commitment],
            }],
            payloads,
        );
        Ok(resource)
    }

    /// Puts in a new block an action of another party that spends the resource of `owner`.
    fn spend_by_other(&self, owner: &InternalIdentity, resource: &Resource) -> anyhow::Result<()> {
        self.chain.push_block(
            vec![ExecutedAction {
                block: 0,
                nullifiers: vec![resource.nullifier(owner.nullifier_key())?],
                commitments: Vec::new(),
            }],
            Vec::new(),
        );
        Ok(())
    }

    /// Puts the actions of the pooled intent in a new block, as the AnomaVerifier executes them: the nullifiers, the
    /// commitments, and the payload blobs that are never deleted.
    async fn execute(&self, id: MemorySubmissionId) -> anyhow::Result<()> {
        let intents = self.wallet.parts().pool.submissions().await?;
        let intent = intents
            .into_iter()
            .find(|intent| intent.id == id)
            .ok_or_else(|| anyhow::anyhow!("the pool has the intent"))?;
        let mut actions = Vec::new();
        let mut payloads = Vec::new();
        for proved in &intent.submission.actions {
            actions.push(ExecutedAction {
                block: 0,
                nullifiers: proved.action.nullifiers().collect(),
                commitments: proved.action.commitments().collect(),
            });
            for resource in &proved.action.resources {
                for (kind, blobs) in [
                    (PayloadKind::Discovery, &resource.app_data.discovery_payload),
                    (PayloadKind::Resource, &resource.app_data.resource_payload),
                ] {
                    let kept = blobs
                        .iter()
                        .filter(|blob| blob.deletion_criterion == DeletionCriterion::Never);
                    payloads.extend(kept.enumerate().map(|(index, blob)| PayloadBlob {
                        block: 0,
                        kind,
                        tag: resource.tag,
                        index: index as u64,
                        bytes: blob.bytes.clone(),
                    }));
                }
            }
        }
        self.chain.push_block(actions, payloads);
        Ok(())
    }

    fn fee(&self, quantity: u128) -> Fee {
        Fee {
            kind: self.kind,
            quantity,
        }
    }

    fn balance(&mut self, identity: Option<u32>) -> anyhow::Result<Balance> {
        Ok(self
            .wallet
            .balances(identity)?
            .get(&self.kind)
            .copied()
            .unwrap_or_default())
    }
}

/// A key state reader whose provider fails.
struct FailingReader;

impl KeyStateReader for FailingReader {
    type Error = std::io::Error;

    async fn chain_id(&self) -> Result<u64, std::io::Error> {
        Ok(HOME.chain_id)
    }

    async fn key_events(&self, _: Identifier) -> Result<Vec<SignedKeyEvent>, std::io::Error> {
        Err(std::io::Error::other("the provider does not answer"))
    }
}

#[tokio::test]
async fn create_identity_takes_the_next_free_index_sends_nothing_and_keeps_no_phrase()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let first = setup.wallet.create_identity(&setup.phrase)?;
    let second = setup.wallet.create_identity(&setup.phrase)?;

    assert_eq!((first.index, second.index), (0, 1));
    assert_eq!(first.identifier_string.identifier, setup.identifier(0)?);
    assert_eq!(second.identifier_string.identifier, setup.identifier(1)?);
    assert_eq!(
        first.identifier_string.inception,
        Some(setup.key_event(0, 0)?),
        "the identifier string has the inception"
    );
    assert_eq!(setup.wallet.identities()?.len(), 2);
    assert_eq!(
        setup.wallet.parts().pool.submissions().await?,
        [],
        "the pool has no intent"
    );
    assert_eq!(setup.chain.height(), 0, "the settlement chain has no block");
    assert_eq!(
        setup.key_states.key_events(setup.identifier(0)?).await?,
        [],
        "the home chain has no account"
    );
    assert!(
        !format!("{:?}", setup.wallet.store()).contains(&setup.phrase.to_string()),
        "the store keeps no phrase"
    );
    Ok(())
}

#[tokio::test]
async fn create_identity_with_another_phrase_gives_wrong_phrase() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.create_identities(1)?;

    let result = setup.wallet.create_identity(&RecoveryPhrase::generate());

    assert!(
        matches!(result, Err(Error::WrongPhrase { identity: 0 })),
        "{result:?}"
    );
    assert_eq!(setup.wallet.identities()?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn identifier_string_has_the_inception_while_the_account_has_no_code() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.create_identities(1)?;
    assert_eq!(
        setup.wallet.identifier_string(0).await?.inception,
        Some(setup.key_event(0, 0)?)
    );

    setup.put_inception(0)?;
    let identifier_string = setup.wallet.identifier_string(0).await?;

    assert_eq!(identifier_string.inception, None, "the account has code");
    assert_eq!(identifier_string.identifier, setup.identifier(0)?);
    assert!(setup.wallet.identity(0)?.has_code);
    Ok(())
}

#[tokio::test]
async fn resolve_uses_the_key_events_on_the_home_chain_and_ignores_the_inception()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.create_identities(1)?;
    let with_inception = setup.wallet.identifier_string(0).await?;
    setup.put_inception(0)?;
    setup.key_states.push(setup.rotation(0, 1)?);

    let key_state = setup.wallet.resolve(&with_inception).await?;

    assert_eq!(key_state.sequence_number, 1);
    assert_eq!(
        key_state.external_identity,
        setup.internal_identity(0, 1)?.external_identity(),
        "the external identity of the rotation, not of the inception"
    );
    assert_eq!(
        key_state.next_key_digest,
        setup.key_event(0, 1)?.next_key_digest
    );
    Ok(())
}

#[tokio::test]
async fn resolve_with_no_account_uses_the_inception() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.create_identities(1)?;

    let identifier_string = setup.wallet.identifier_string(0).await?;
    let key_state = setup.wallet.resolve(&identifier_string).await?;

    assert_eq!(key_state.sequence_number, 0);
    assert_eq!(
        key_state.external_identity,
        setup.internal_identity(0, 0)?.external_identity()
    );
    Ok(())
}

#[tokio::test]
async fn resolve_with_a_bad_signature_gives_invalid_key_event() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.create_identities(1)?;
    let identifier_string = setup.wallet.identifier_string(0).await?;
    setup.put_inception(0)?;
    let mut rotation = setup.rotation(0, 1)?;
    let mut signature = rotation.signature.to_vec();
    signature[10] ^= 1;
    rotation.signature = signature.into();
    setup.key_states.push(rotation);

    let result = setup.wallet.resolve(&identifier_string).await;

    assert!(
        matches!(
            result,
            Err(Error::InvalidKeyEvent {
                sequence_number: 1,
                ..
            })
        ),
        "{result:?}"
    );
    Ok(())
}

#[tokio::test]
async fn resolve_with_a_wrong_digest_of_the_owner_key_gives_invalid_key_event() -> anyhow::Result<()>
{
    let mut setup = Setup::new().await?;
    setup.create_identities(1)?;
    let identifier_string = setup.wallet.identifier_string(0).await?;
    setup.put_inception(0)?;
    // The owner key of key event 2 signs a key event 1: the inception committed to another owner key.
    let other = setup.internal_identity(0, 2)?;
    let key_event = KeyEvent::new(
        1,
        &other.external_identity(),
        setup.key_event(0, 2)?.next_key_digest,
    );
    setup.key_states.push(SignedKeyEvent::sign(
        HOME.chain_id,
        setup.identifier(0)?,
        None,
        key_event,
        &other,
    )?);

    let result = setup.wallet.resolve(&identifier_string).await;

    assert!(
        matches!(
            result,
            Err(Error::InvalidKeyEvent {
                sequence_number: 1,
                ..
            })
        ),
        "{result:?}"
    );
    Ok(())
}

#[tokio::test]
async fn resolve_with_a_provider_that_holds_back_the_last_key_event_gives_the_earlier_key_state()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.create_identities(1)?;
    let identifier_string = setup.wallet.identifier_string(0).await?;
    // The home chain has the key events 0, 1 and 2, and the provider gives only 0 and 1.
    let held_back = setup.rotation(0, 2)?;
    setup.put_inception(0)?;
    setup.key_states.push(setup.rotation(0, 1)?);

    let key_state = setup.wallet.resolve(&identifier_string).await?;

    assert_eq!(
        key_state.sequence_number, 1,
        "a provider cannot fake a key event, but it can hold one back"
    );
    assert_ne!(
        key_state.external_identity.to_contract(),
        held_back.key_event.external_identity
    );
    Ok(())
}

#[tokio::test]
async fn resolve_on_another_home_chain_gives_wrong_home_chain() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.create_identities(1)?;
    let identifier_string = IdentifierString {
        home_chain_id: 1,
        ..setup.wallet.identifier_string(0).await?
    };

    let result = setup.wallet.resolve(&identifier_string).await;

    assert!(
        matches!(
            result,
            Err(Error::WrongHomeChain {
                expected: 31_337,
                found: 1
            })
        ),
        "{result:?}"
    );
    Ok(())
}

#[tokio::test]
async fn resolve_with_the_inception_of_another_identity_gives_inception_mismatch()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.create_identities(2)?;
    let identifier_string = IdentifierString {
        inception: Some(setup.key_event(1, 0)?),
        ..setup.wallet.identifier_string(0).await?
    };

    let result = setup.wallet.resolve(&identifier_string).await;

    assert!(
        matches!(result, Err(Error::InceptionMismatch { .. })),
        "{result:?}"
    );
    Ok(())
}

#[tokio::test]
async fn resolve_with_no_account_and_no_inception_gives_not_resolvable() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.create_identities(1)?;
    let identifier_string = IdentifierString {
        inception: None,
        ..setup.wallet.identifier_string(0).await?
    };

    let result = setup.wallet.resolve(&identifier_string).await;

    assert!(
        matches!(result, Err(Error::NotResolvable { .. })),
        "{result:?}"
    );
    Ok(())
}

#[tokio::test]
async fn resolve_stops_when_the_key_state_reader_fails_and_does_not_use_the_inception()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.create_identities(1)?;
    let identifier_string = setup.wallet.identifier_string(0).await?;

    let result = resolver::resolve(&FailingReader, &HOME, &identifier_string).await;

    assert!(matches!(result, Err(Error::KeyStates(_))), "{result:?}");
    Ok(())
}

#[tokio::test]
async fn scan_finds_a_resource_of_the_wallet_and_marks_a_spent_one() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.create_identities(1)?;
    let owner = setup.internal_identity(0, 0)?;
    let resource = setup.receive(&owner, 10, 1)?;
    setup.receive(&RecoveryPhrase::generate().internal_identity(0, 0)?, 20, 3)?;

    let report = setup.wallet.scan().await?;

    let [found] = report.found.as_slice() else {
        anyhow::bail!("the scan finds only the resource of the wallet: {report:?}")
    };
    assert_eq!(found.resource, resource);
    assert_eq!(found.commitment, resource.commitment());
    assert_eq!(found.nullifier, resource.nullifier(owner.nullifier_key())?);
    assert_eq!((found.owner.identity, found.owner.sequence_number), (0, 0));
    assert_eq!(setup.balance(None)?.unspent, 10);

    setup.spend_by_other(&owner, &resource)?;
    let report = setup.wallet.scan().await?;

    assert_eq!(report.found, []);
    assert_eq!(report.spent_by_other, [resource.commitment()]);
    assert_eq!(
        setup.balance(None)?,
        Balance {
            spent_by_other: 10,
            ..Balance::default()
        }
    );
    assert_eq!(
        setup.wallet.scan().await?.spent_by_other,
        [],
        "a later scan reports it no more"
    );
    Ok(())
}

#[tokio::test]
async fn scan_after_a_reorg_removes_the_resources_that_left_the_chain() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.create_identities(1)?;
    let owner = setup.internal_identity(0, 0)?;
    setup.receive(&owner, 10, 1)?;
    setup.wallet.scan().await?;
    setup.chain.remove_blocks(0);
    let kept = setup.receive(&owner, 4, 5)?;

    let report = setup.wallet.scan().await?;

    assert!(report.reorged);
    assert_eq!(
        report
            .found
            .iter()
            .map(|record| record.resource)
            .collect::<Vec<_>>(),
        [kept]
    );
    assert_eq!(setup.balance(None)?.unspent, 4);
    Ok(())
}

#[tokio::test]
async fn balances_sum_each_state_and_each_identity_apart() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.create_identities(2)?;
    let (first, second) = (
        setup.internal_identity(0, 0)?,
        setup.internal_identity(1, 0)?,
    );
    let spent = setup.receive(&first, 3, 1)?;
    setup.receive(&first, 10, 3)?;
    setup.receive(&first, 4, 5)?;
    setup.receive(&second, 7, 7)?;
    setup.wallet.scan().await?;
    setup.spend_by_other(&first, &spent)?;
    setup.wallet.scan().await?;
    let to = setup.wallet.identifier_string(1).await?;
    setup
        .wallet
        .transfer(0, &to, setup.kind, 9, setup.fee(1))
        .await?;

    assert_eq!(
        setup.balance(Some(0))?,
        Balance {
            unspent: 4,
            reserved: 10,
            spent: 0,
            spent_by_other: 3,
        }
    );
    assert_eq!(
        setup.balance(Some(1))?,
        Balance {
            unspent: 7,
            ..Balance::default()
        }
    );
    assert_eq!(setup.balance(None)?.unspent, 11);
    assert!(matches!(
        setup.wallet.balances(Some(2)),
        Err(Error::UnknownIdentity { identity: 2 })
    ));
    Ok(())
}

#[tokio::test]
async fn transfer_settles_with_the_token_for_the_receiver_and_the_change_for_the_sender()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.create_identities(2)?;
    let owner = setup.internal_identity(0, 0)?;
    setup.receive(&owner, 10, 1)?;
    setup.receive(&owner, 4, 3)?;
    setup.wallet.scan().await?;
    let to = setup.wallet.identifier_string(1).await?;

    let sent = setup
        .wallet
        .transfer(0, &to, setup.kind, 6, setup.fee(1))
        .await?;

    assert_eq!(sent.created.len(), 2, "the token and the change");
    let report = setup.wallet.scan().await?;
    assert_eq!(
        report
            .pending
            .iter()
            .map(|pending| pending.id)
            .collect::<Vec<_>>(),
        [sent.transaction]
    );
    assert_eq!(report.settled, Vec::<u64>::new());

    setup.execute(sent.pool_id).await?;
    let report = setup.wallet.scan().await?;

    assert_eq!(report.settled, [sent.transaction]);
    assert_eq!(report.pending, []);
    let mut found: Vec<_> = report
        .found
        .iter()
        .map(|record| {
            (
                record.owner.identity,
                record.resource.quantity,
                record.commitment,
            )
        })
        .collect();
    found.sort();
    assert_eq!(found, [(0, 3, sent.created[1]), (1, 6, sent.created[0])]);
    assert_eq!(
        setup.balance(Some(0))?,
        Balance {
            unspent: 4 + 3,
            spent: 10,
            ..Balance::default()
        }
    );
    assert_eq!(setup.balance(Some(1))?.unspent, 6);
    Ok(())
}

#[tokio::test]
async fn transfer_fails_when_another_transaction_spends_a_consumed_resource_first()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.create_identities(2)?;
    let owner = setup.internal_identity(0, 0)?;
    setup.receive(&owner, 10, 1)?;
    let taken = setup.receive(&owner, 4, 3)?;
    setup.wallet.scan().await?;
    let to = setup.wallet.identifier_string(1).await?;
    let sent = setup
        .wallet
        .transfer(0, &to, setup.kind, 13, setup.fee(1))
        .await?;
    assert_eq!(setup.balance(Some(0))?.reserved, 14);

    setup.spend_by_other(&owner, &taken)?;
    let report = setup.wallet.scan().await?;

    assert_eq!(report.failed, [sent.transaction]);
    assert_eq!(report.spent_by_other, [taken.commitment()]);
    assert_eq!(
        setup.balance(Some(0))?,
        Balance {
            unspent: 10,
            spent_by_other: 4,
            ..Balance::default()
        },
        "the other consumed resource is unspent again"
    );
    Ok(())
}

#[tokio::test]
async fn transfer_with_too_little_gives_insufficient_funds_and_sends_nothing() -> anyhow::Result<()>
{
    let mut setup = Setup::new().await?;
    setup.create_identities(2)?;
    setup.receive(&setup.internal_identity(0, 0)?, 5, 1)?;
    setup.wallet.scan().await?;
    let to = setup.wallet.identifier_string(1).await?;

    let result = setup
        .wallet
        .transfer(0, &to, setup.kind, 5, setup.fee(1))
        .await;

    assert!(
        matches!(
            result,
            Err(Error::InsufficientFunds {
                needed: 6,
                available: 5,
                ..
            })
        ),
        "{result:?}"
    );
    assert_eq!(setup.wallet.parts().pool.submissions().await?, []);
    assert_eq!(setup.balance(Some(0))?.unspent, 5);
    Ok(())
}

#[tokio::test]
async fn transfer_from_an_unknown_identity_gives_unknown_identity() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.create_identities(1)?;
    let to = setup.wallet.identifier_string(0).await?;

    let result = setup
        .wallet
        .transfer(3, &to, setup.kind, 1, setup.fee(1))
        .await;

    assert!(
        matches!(result, Err(Error::UnknownIdentity { identity: 3 })),
        "{result:?}"
    );
    Ok(())
}

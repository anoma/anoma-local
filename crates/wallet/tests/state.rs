//! The chain state and the key events that the store of a wallet holds, which a service on the wallet reads.

mod common;

use std::collections::BTreeSet;
use std::sync::Arc;

use anoma_arm::Fr;
use anoma_arm::belt::Belt;
use anoma_discovery::GrumpkinSecretKeys;
use anoma_intent_pool::MemoryIntentPool;
use anoma_wallet::chain::{ExecutedAction, MemoryChainReader};
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::resolver::MemoryKeyStateReader;
use anoma_wallet::store::MemoryStore;
use anoma_wallet::{Error, Wallet};
use common::RecordingProver;

type TestWallet = Wallet<MemoryStore, MemoryKeyStateReader, MemoryChainReader, MemoryIntentPool>;

async fn wallet() -> anyhow::Result<(TestWallet, MemoryChainReader)> {
    let parts = common::parts(
        Arc::new(RecordingProver::default()),
        GrumpkinSecretKeys::random().public_keys(),
    );
    let chain = parts.chain.clone();
    Ok((Wallet::create(MemoryStore::default(), parts).await?, chain))
}

#[tokio::test]
async fn nullifiers_and_commitment_tree_root_give_the_chain_state_of_the_last_scan()
-> anyhow::Result<()> {
    let (mut wallet, chain) = wallet().await?;
    assert_eq!(wallet.nullifiers()?, BTreeSet::new());
    assert_eq!(wallet.commitment_tree_root()?, Belt::default().root());

    let commitments = [Fr::from(11u64), Fr::from(12u64)];
    let nullifier = Fr::from(21u64);
    chain.push_block(
        vec![ExecutedAction {
            block: 0,
            nullifiers: vec![nullifier],
            commitments: commitments.to_vec(),
        }],
        Vec::new(),
    );
    assert_eq!(
        wallet.nullifiers()?,
        BTreeSet::new(),
        "the store has the events of the block only after a scan"
    );

    wallet.scan().await?;
    let mut belt = Belt::default();
    belt.append(&commitments)?;
    assert_eq!(wallet.nullifiers()?, BTreeSet::from([nullifier]));
    assert_eq!(wallet.commitment_tree_root()?, belt.root());
    Ok(())
}

#[tokio::test]
async fn key_events_gives_the_inception_of_a_new_identity_with_its_keys() -> anyhow::Result<()> {
    let (mut wallet, _) = wallet().await?;
    let phrase = RecoveryPhrase::generate();
    let identity = wallet.create_identity(&phrase)?.index;

    let key_events = wallet.key_events(identity)?;

    let keys: Vec<_> = key_events
        .iter()
        .map(|record| {
            (
                record.key_event.sequence_number,
                record.internal_identity.external_identity(),
            )
        })
        .collect();
    assert_eq!(
        keys,
        [(
            0,
            phrase.internal_identity(identity, 0)?.external_identity()
        )]
    );
    let unknown = identity + 1;
    assert!(matches!(
        wallet.key_events(unknown),
        Err(Error::UnknownIdentity { identity }) if identity == unknown
    ));
    Ok(())
}

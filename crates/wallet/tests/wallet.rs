//! `Wallet::create` and `Wallet::open` (contracts/library.md, FR-002).

mod common;

use std::sync::Arc;

use alloy::primitives::Address;
use anoma_discovery::GrumpkinSecretKeys;
use anoma_wallet::chain::MemoryChainReader;
use anoma_wallet::error::ChainRole;
use anoma_wallet::resolver::MemoryKeyStateReader;
use anoma_wallet::store::{MemoryStore, Settings, StoreTx, WalletStore};
use anoma_wallet::{Error, Wallet};
use common::{DEPLOYMENT, HOME, Parts, RecordingProver};

fn parts() -> Parts {
    common::parts(
        Arc::new(RecordingProver::default()),
        GrumpkinSecretKeys::random().public_keys(),
    )
}

fn settings(store: &mut MemoryStore) -> anyhow::Result<Option<Settings>> {
    Ok(store.transaction(|tx| tx.settings())?)
}

#[tokio::test]
async fn create_writes_the_deployments_and_open_gives_the_wallet() -> anyhow::Result<()> {
    let (mut store, parts) = Wallet::create(MemoryStore::default(), parts())
        .await?
        .into_parts();
    assert_eq!(
        settings(&mut store)?,
        Some(Settings {
            home: HOME,
            deployment: DEPLOYMENT,
        })
    );
    let wallet = Wallet::open(store, parts).await?;
    assert_eq!(wallet.parts().home, HOME);
    assert_eq!(wallet.parts().deployment, DEPLOYMENT);
    Ok(())
}

#[tokio::test]
async fn create_on_a_store_with_a_wallet_gives_wallet_exists() -> anyhow::Result<()> {
    let (store, _) = Wallet::create(MemoryStore::default(), parts())
        .await?
        .into_parts();
    let created = Wallet::create(store, parts()).await;
    assert!(matches!(created, Err(Error::WalletExists)));
    Ok(())
}

#[tokio::test]
async fn create_with_an_rpc_of_another_chain_gives_wrong_chain_and_writes_nothing()
-> anyhow::Result<()> {
    let mut store = MemoryStore::default();
    let home_rpc = Parts {
        key_states: MemoryKeyStateReader::new(1),
        ..parts()
    };
    let created = Wallet::create(store.clone(), home_rpc).await;
    assert!(matches!(
        created,
        Err(Error::WrongChain {
            role: ChainRole::Home,
            expected: 31_337,
            found: 1,
        })
    ));
    let settlement_rpc = Parts {
        chain: MemoryChainReader::new(11),
        ..parts()
    };
    let created = Wallet::create(store.clone(), settlement_rpc).await;
    assert!(matches!(
        created,
        Err(Error::WrongChain {
            role: ChainRole::Settlement,
            expected: 10,
            found: 11,
        })
    ));
    assert_eq!(settings(&mut store)?, None);
    Ok(())
}

#[tokio::test]
async fn open_on_a_store_with_no_wallet_gives_no_wallet() {
    let opened = Wallet::open(MemoryStore::default(), parts()).await;
    assert!(matches!(opened, Err(Error::NoWallet)));
}

#[tokio::test]
async fn open_with_other_deployments_gives_other_deployment() -> anyhow::Result<()> {
    let (store, _) = Wallet::create(MemoryStore::default(), parts())
        .await?
        .into_parts();
    let mut other_home = parts();
    other_home.home.factory = Address::repeat_byte(9);
    let opened = Wallet::open(store.clone(), other_home).await;
    assert!(matches!(
        opened,
        Err(Error::OtherDeployment {
            role: ChainRole::Home
        })
    ));

    let mut other_deployment = parts();
    other_deployment.deployment.deployment_block = 5;
    let opened = Wallet::open(store, other_deployment).await;
    assert!(matches!(
        opened,
        Err(Error::OtherDeployment {
            role: ChainRole::Settlement
        })
    ));
    Ok(())
}

#[tokio::test]
async fn open_with_an_rpc_of_another_chain_gives_wrong_chain() -> anyhow::Result<()> {
    let (store, _) = Wallet::create(MemoryStore::default(), parts())
        .await?
        .into_parts();
    let settlement_rpc = Parts {
        chain: MemoryChainReader::new(11),
        ..parts()
    };
    let opened = Wallet::open(store, settlement_rpc).await;
    assert!(matches!(
        opened,
        Err(Error::WrongChain {
            role: ChainRole::Settlement,
            ..
        })
    ));
    Ok(())
}

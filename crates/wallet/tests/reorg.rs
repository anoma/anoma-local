//! The scan tests of spec 004 on the memory chains: the rewind to the newest checkpoint that the chain still has after
//! a reorg (US1), the final block (US2), and an earlier store and an RPC that is behind (US3).

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use anoma_arm::Fr;
use anoma_arm::resource::Resource;
use anoma_intent_pool::MemoryIntentPool;
use anoma_wallet::chain::{
    ChainCursor, ChainReader, ChainUpdate, Checkpoint, ExecutedAction, MemoryChainReader, ReadError,
};
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::resolver::MemoryKeyStateReader;
use anoma_wallet::scan::Rewind;
use anoma_wallet::store::{
    IdentityKind, MemoryStore, ResourceRecord, SqlCipherStore, StoreHeader, StoreTx, WalletStore,
};
use anoma_wallet::{SolverChoice, TokenKind, Wallet, WalletParts};
use common::{DEPLOYMENT, HOME, POOL_LIFETIME, RecordingProver};

type TestWallet = Wallet<MemoryStore, MemoryKeyStateReader, CountingReader, MemoryIntentPool>;

/// A chain reader that counts the calls of the memory reader that it wraps, and the blocks of the events of its reads.
#[derive(Clone, Debug)]
struct CountingReader {
    inner: MemoryChainReader,
    calls: Arc<Mutex<Calls>>,
    /// A block from which the next call of `finalized_block` first replaces the blocks, as a reorg between the last
    /// read and the answer of the finalized block does.
    reorg_before_finalized: Arc<Mutex<Option<u64>>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Calls {
    reads: u64,
    block_hashes: u64,
    finalized_blocks: u64,
    /// The blocks of the events that the reads gave.
    event_blocks: BTreeSet<u64>,
}

impl CountingReader {
    fn new(inner: MemoryChainReader) -> Self {
        Self {
            inner,
            calls: Arc::default(),
            reorg_before_finalized: Arc::default(),
        }
    }

    fn calls(&self) -> std::sync::MutexGuard<'_, Calls> {
        self.calls.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn take_calls(&self) -> Calls {
        std::mem::take(&mut *self.calls())
    }
}

impl ChainReader for CountingReader {
    type Error = Infallible;

    async fn chain_id(&self) -> Result<u64, Infallible> {
        self.inner.chain_id().await
    }

    async fn read(&self, cursor: ChainCursor) -> Result<ChainUpdate, ReadError<Infallible>> {
        let update = self.inner.read(cursor).await;
        let mut calls = self.calls();
        calls.reads += 1;
        if let Ok(update) = &update {
            calls
                .event_blocks
                .extend(update.actions.iter().map(|action| action.block));
            calls
                .event_blocks
                .extend(update.payloads.iter().map(|payload| payload.block));
        }
        update
    }

    async fn block_hash(&self, number: u64) -> Result<Option<alloy::primitives::B256>, Infallible> {
        self.calls().block_hashes += 1;
        self.inner.block_hash(number).await
    }

    async fn finalized_block(&self) -> Result<Option<Checkpoint>, Infallible> {
        self.calls().finalized_blocks += 1;
        let reorg = self
            .reorg_before_finalized
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(block) = reorg {
            let height = self.inner.height();
            self.inner.remove_blocks(block);
            for _ in block..height {
                self.inner.push_block(Vec::new(), Vec::new());
            }
        }
        self.inner.finalized_block().await
    }
}

/// A wallet with one identity on the memory chains, the phrase of the identity, and handles to the chains.
struct Setup {
    wallet: TestWallet,
    phrase: RecoveryPhrase,
    chain: MemoryChainReader,
    reader: CountingReader,
    kind: TokenKind,
    /// The seed of the nonce of the next resource, so that each resource has its own commitment.
    seed: u64,
}

impl Setup {
    async fn new() -> anyhow::Result<Self> {
        Self::with_store(MemoryStore::default()).await
    }

    /// A setup whose wallet opens `store`, or creates a wallet in it if it has none.
    async fn with_store(store: MemoryStore) -> anyhow::Result<Self> {
        let chain = MemoryChainReader::new(DEPLOYMENT.verifier.chain_id);
        let reader = CountingReader::new(chain.clone());
        let phrase = RecoveryPhrase::generate();
        let mut wallet = Wallet::create(store, parts(reader.clone())).await?;
        wallet.create_identity(&phrase)?;
        Ok(Self {
            wallet,
            phrase,
            chain,
            reader,
            kind: TokenKind {
                logic_ref: common::token_logic_ref(),
                label_ref: Fr::from(5u64),
            },
            seed: 1,
        })
    }

    /// Puts in a new block a token of `quantity` for the published external identity of the wallet, and returns it.
    fn receive(&mut self, quantity: u128) -> anyhow::Result<Resource> {
        let external_identity = self.phrase.internal_identity(0, 0)?.external_identity();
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
        self.receive_again(&resource)?;
        Ok(resource)
    }

    /// Puts in a new block an action that creates `resource` again, as a transaction that a new branch includes.
    fn receive_again(&self, resource: &Resource) -> anyhow::Result<()> {
        let keys = self
            .phrase
            .internal_identity(0, 0)?
            .external_identity()
            .grumpkin_public_keys();
        common::receive(&self.chain, resource, &keys)
    }

    /// Replaces each block from `block` with an empty block.
    fn replace_with_empty_blocks(&self, block: u64) {
        let height = self.chain.height();
        self.chain.remove_blocks(block);
        for _ in block..height {
            self.chain.push_block(Vec::new(), Vec::new());
        }
    }

    /// The resources of the wallet, by commitment.
    fn resources(&mut self) -> anyhow::Result<BTreeMap<Fr, ResourceRecord>> {
        Ok(self
            .wallet
            .resources()?
            .into_iter()
            .map(|record| (record.commitment, record))
            .collect())
    }

    /// The checkpoints and the final block of the store.
    fn checkpoints(&self) -> anyhow::Result<(Vec<Checkpoint>, Option<Checkpoint>)> {
        let mut store = self.wallet.store().clone();
        Ok(store.transaction(|tx| -> Result<_, Infallible> {
            Ok((tx.checkpoints()?, tx.final_block()?))
        })?)
    }

    /// The checkpoint of block `block` of the chain as it is now.
    async fn checkpoint(&self, block: u64) -> anyhow::Result<Checkpoint> {
        let hash = self
            .chain
            .block_hash(block)
            .await?
            .ok_or_else(|| anyhow::anyhow!("the chain has block {block}"))?;
        Ok(Checkpoint { block, hash })
    }

    /// Checks SC-004: the store keeps no checkpoint at or before the final block.
    fn assert_no_checkpoint_at_or_before_the_final_block(&self) -> anyhow::Result<()> {
        let (checkpoints, final_block) = self.checkpoints()?;
        if let Some(final_block) = final_block {
            assert!(
                checkpoints
                    .iter()
                    .all(|checkpoint| checkpoint.block > final_block.block),
                "{checkpoints:?} after the final block {final_block:?}"
            );
        }
        Ok(())
    }

    /// Checks SC-001: the chain events and the resources equal those of a wallet that restores from the phrase on the
    /// chain as it is now.
    async fn assert_same_as_a_restore(&mut self) -> anyhow::Result<()> {
        let mut restored = Wallet::create(
            MemoryStore::default(),
            parts(CountingReader::new(self.chain.clone())),
        )
        .await?;
        restored.restore(&self.phrase, IdentityKind::Owner).await?;
        assert_eq!(
            chain_events(self.wallet.store())?,
            chain_events(restored.store())?,
            "the commitments and the nullifiers equal those of a restore"
        );
        let restored: BTreeMap<Fr, ResourceRecord> = restored
            .resources()?
            .into_iter()
            .map(|record| (record.commitment, record))
            .collect();
        assert_eq!(
            self.resources()?,
            restored,
            "the resources equal those of a restore"
        );
        Ok(())
    }
}

/// The parts of a wallet on the memory home chain of `HOME` and the settlement chain of `reader`.
fn parts(
    reader: CountingReader,
) -> WalletParts<MemoryKeyStateReader, CountingReader, MemoryIntentPool> {
    WalletParts {
        key_states: MemoryKeyStateReader::new(HOME.chain_id),
        chain: reader,
        pools: vec![MemoryIntentPool::new(POOL_LIFETIME)],
        prover: Arc::new(RecordingProver::default()),
        home: HOME,
        deployment: DEPLOYMENT,
        move_solvers: SolverChoice::default(),
    }
}

/// The commitments and the nullifiers of a store.
fn chain_events(store: &MemoryStore) -> anyhow::Result<(Vec<Fr>, BTreeSet<Fr>)> {
    let mut store = store.clone();
    Ok(store
        .transaction(|tx| -> Result<_, Infallible> { Ok((tx.commitments()?, tx.nullifiers()?)) })?)
}

#[tokio::test]
async fn scan_after_a_reorg_of_the_newest_block_reads_again_only_after_the_newest_checkpoint()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let kept = [setup.receive(1)?, setup.receive(2)?];
    let replaced = setup.receive(3)?;
    let newest = setup.chain.height() - 1;
    setup.wallet.scan().await?;
    setup.chain.remove_blocks(newest);
    let new_branch = setup.receive(4)?;
    assert_eq!(
        setup.chain.height() - 1,
        newest,
        "the new branch has a block with the same number"
    );
    setup.reader.take_calls();

    let report = setup.wallet.scan().await?;

    assert_eq!(
        report.rewind,
        Some(Rewind {
            first_block: newest,
            from_deployment: false
        }),
        "the newest checkpoint that the chain still has is the block before the newest block"
    );
    assert_eq!(
        setup.reader.take_calls().event_blocks,
        [newest].into(),
        "the scan reads no event of a block that the chain still has (SC-002)"
    );
    assert_eq!(
        report
            .found
            .iter()
            .map(|record| record.resource)
            .collect::<Vec<_>>(),
        [new_branch],
        "the scan finds the resource of the new block with the same number"
    );
    let resources = setup.resources()?;
    assert!(
        kept.iter()
            .all(|resource| resources.contains_key(&resource.commitment()))
    );
    assert!(
        !resources.contains_key(&replaced.commitment()),
        "the resource of the replaced block is gone"
    );
    setup.assert_same_as_a_restore().await
}

#[tokio::test]
async fn scan_after_a_reorg_removes_a_resource_whose_block_left_the_chain() -> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let kept = setup.receive(1)?;
    let removed = setup.receive(2)?;
    let removed_block = setup.chain.height() - 1;
    setup.wallet.scan().await?;
    setup.replace_with_empty_blocks(removed_block);

    let report = setup.wallet.scan().await?;

    assert_eq!(
        report.rewind,
        Some(Rewind {
            first_block: removed_block,
            from_deployment: false
        })
    );
    assert_eq!(
        setup.resources()?.into_keys().collect::<Vec<_>>(),
        [kept.commitment()]
    );
    assert_eq!(
        setup
            .wallet
            .balances(None)?
            .get(&setup.kind)
            .map(|balance| balance.unspent),
        Some(kept.quantity),
        "the balance does not count the removed resource {removed:?}"
    );
    setup.assert_same_as_a_restore().await
}

#[tokio::test]
async fn scan_after_a_reorg_gives_a_resource_found_again_the_block_of_the_new_branch()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.receive(1)?;
    let moved = setup.receive(2)?;
    let old_block = setup.chain.height() - 1;
    setup.wallet.scan().await?;
    setup.replace_with_empty_blocks(old_block);
    setup.receive_again(&moved)?;
    let new_block = setup.chain.height() - 1;
    assert_ne!(
        old_block, new_block,
        "the new branch includes the action in a later block"
    );

    let report = setup.wallet.scan().await?;

    assert!(report.rewind.is_some());
    assert_eq!(
        setup
            .resources()?
            .get(&moved.commitment())
            .map(|record| record.block),
        Some(new_block),
        "the record has the block of the new branch (D10)"
    );
    setup.assert_same_as_a_restore().await
}

#[tokio::test]
async fn scan_after_a_reorg_of_every_block_reads_again_from_the_deployment_block()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.receive(1)?;
    setup.receive(2)?;
    setup.wallet.scan().await?;
    setup.replace_with_empty_blocks(DEPLOYMENT.deployment_block);
    let received = setup.receive(3)?;

    let report = setup.wallet.scan().await?;

    assert_eq!(
        report.rewind,
        Some(Rewind {
            first_block: DEPLOYMENT.deployment_block,
            from_deployment: true
        }),
        "the chain has no checkpoint of the wallet"
    );
    assert_eq!(
        setup.resources()?.into_keys().collect::<Vec<_>>(),
        [received.commitment()]
    );
    setup.assert_same_as_a_restore().await
}

#[tokio::test]
async fn scan_after_a_deep_reorg_checks_a_number_of_blocks_that_grows_with_the_logarithm_of_the_checkpoints()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    let checkpoints: u32 = 64;
    for quantity in 0..checkpoints {
        setup.receive(u128::from(quantity) + 1)?;
    }
    setup.wallet.scan().await?;
    let reorged = 5;
    setup.replace_with_empty_blocks(reorged);
    setup.reader.take_calls();

    let report = setup.wallet.scan().await?;

    assert_eq!(
        report.rewind.map(|rewind| rewind.first_block),
        Some(reorged)
    );
    // The search checks the positions 0, 1, 3, 7, … up to one past the answer, then searches between the last two.
    let bound = 2 * u64::from(checkpoints.ilog2() + 1);
    let checks = setup.reader.take_calls().block_hashes;
    assert!(
        checks <= bound,
        "{checks} checks of block hashes, at most {bound}"
    );
    setup.assert_same_as_a_restore().await
}

#[tokio::test]
async fn scan_sets_the_final_block_to_the_finalized_block_and_deletes_the_checkpoints_at_or_before_it()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    for quantity in 1..=5 {
        setup.receive(quantity)?;
    }
    let newest = setup.chain.height() - 1;
    let finalized = newest - 2;
    setup.chain.set_finalized(Some(finalized));

    setup.wallet.scan().await?;

    let (checkpoints, final_block) = setup.checkpoints()?;
    assert_eq!(final_block, Some(setup.checkpoint(finalized).await?));
    assert_eq!(
        checkpoints
            .iter()
            .map(|checkpoint| checkpoint.block)
            .collect::<Vec<_>>(),
        (finalized + 1..=newest).collect::<Vec<_>>(),
        "the store keeps the checkpoints after the final block (SC-004)"
    );
    setup.assert_same_as_a_restore().await
}

#[tokio::test]
async fn scan_sets_the_final_block_to_the_cursor_block_if_the_finalized_block_is_at_or_after_it()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    setup.receive(1)?;
    setup.receive(2)?;
    let newest = setup.chain.height() - 1;
    setup.chain.set_finalized(Some(newest));

    let report = setup.wallet.scan().await?;

    let cursor_block = setup.checkpoint(newest).await?;
    assert_eq!(
        report.cursor,
        Some(ChainCursor {
            next_block: newest + 1,
            last_block_hash: Some(cursor_block.hash),
        }),
        "the premise is that the cursor block is the newest block"
    );
    assert_eq!(setup.checkpoints()?, (Vec::new(), Some(cursor_block)));
    setup.assert_same_as_a_restore().await
}

#[tokio::test]
async fn scan_after_a_reorg_of_every_block_after_the_final_block_reads_again_from_the_block_after_it()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    for quantity in 1..=5 {
        setup.receive(quantity)?;
    }
    let finalized = setup.chain.height() - 3;
    setup.chain.set_finalized(Some(finalized));
    setup.wallet.scan().await?;
    setup.replace_with_empty_blocks(finalized + 1);

    let report = setup.wallet.scan().await?;

    assert_eq!(
        report.rewind,
        Some(Rewind {
            first_block: finalized + 1,
            from_deployment: false
        })
    );
    setup.assert_no_checkpoint_at_or_before_the_final_block()?;
    setup.assert_same_as_a_restore().await
}

#[tokio::test]
async fn scan_after_a_reorg_of_the_final_block_reads_again_from_the_deployment_block()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    for quantity in 1..=5 {
        setup.receive(quantity)?;
    }
    let finalized = setup.chain.height() - 3;
    setup.chain.set_finalized(Some(finalized));
    setup.wallet.scan().await?;
    setup.replace_with_empty_blocks(finalized);

    let report = setup.wallet.scan().await?;

    assert_eq!(
        report.rewind,
        Some(Rewind {
            first_block: DEPLOYMENT.deployment_block,
            from_deployment: true
        })
    );
    setup.assert_no_checkpoint_at_or_before_the_final_block()?;
    setup.assert_same_as_a_restore().await
}

#[tokio::test]
async fn scan_keeps_the_final_block_when_the_reader_reports_an_earlier_finalized_block()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    for quantity in 1..=5 {
        setup.receive(quantity)?;
    }
    let finalized = setup.chain.height() - 2;
    setup.chain.set_finalized(Some(finalized));
    setup.wallet.scan().await?;
    let kept = setup.checkpoints()?.1;
    assert_eq!(
        kept,
        Some(setup.checkpoint(finalized).await?),
        "the premise is a final block"
    );
    setup.receive(6)?;
    setup.chain.set_finalized(Some(finalized - 2));

    setup.wallet.scan().await?;

    assert_eq!(
        setup.checkpoints()?.1,
        kept,
        "the final block does not move backward"
    );
    setup.assert_no_checkpoint_at_or_before_the_final_block()?;
    setup.assert_same_as_a_restore().await
}

#[tokio::test]
async fn scan_keeps_each_checkpoint_when_the_reader_reports_no_finalized_block()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    for quantity in 1..=5 {
        setup.receive(quantity)?;
    }
    let newest = setup.chain.height() - 1;
    setup.chain.set_finalized(None);
    setup.wallet.scan().await?;
    let (checkpoints, final_block) = setup.checkpoints()?;
    assert_eq!(
        (checkpoints.len() as u64, final_block),
        (newest + 1, None),
        "the store keeps a checkpoint for each block with events"
    );
    setup.replace_with_empty_blocks(newest);

    let report = setup.wallet.scan().await?;

    assert_eq!(report.rewind.map(|rewind| rewind.first_block), Some(newest));
    setup.assert_same_as_a_restore().await
}

#[tokio::test]
async fn scan_does_not_move_the_final_block_after_a_reorg_before_the_answer_of_the_finalized_block()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    for quantity in 1..=5 {
        setup.receive(quantity)?;
    }
    let newest = setup.chain.height() - 1;
    let finalized = newest - 2;
    setup.chain.set_finalized(Some(finalized));
    *setup
        .reader
        .reorg_before_finalized
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(finalized + 1);

    setup.wallet.scan().await?;

    assert_eq!(
        setup.checkpoints()?.1,
        None,
        "the chain no longer has the cursor block after the answer"
    );
    let report = setup.wallet.scan().await?;
    assert_eq!(
        report.rewind,
        Some(Rewind {
            first_block: finalized + 1,
            from_deployment: false
        }),
        "the next scan rewinds"
    );
    assert_eq!(
        setup.checkpoints()?.1,
        Some(setup.checkpoint(finalized).await?)
    );
    setup.assert_no_checkpoint_at_or_before_the_final_block()?;
    setup.assert_same_as_a_restore().await
}

#[tokio::test]
async fn scan_after_a_reorg_of_the_newest_block_makes_the_same_calls_for_100_and_10000_blocks_before_the_final_block()
-> anyhow::Result<()> {
    let mut calls = Vec::new();
    for before_final in [100u64, 10_000] {
        let mut setup = Setup::new().await?;
        for block in 0..before_final {
            setup.chain.push_block(
                vec![ExecutedAction {
                    block: 0,
                    nullifiers: Vec::new(),
                    commitments: vec![Fr::from(block)],
                }],
                Vec::new(),
            );
        }
        setup.chain.set_finalized(Some(before_final - 1));
        for quantity in 1..=3 {
            setup.receive(quantity)?;
        }
        setup.wallet.scan().await?;
        setup.replace_with_empty_blocks(setup.chain.height() - 1);
        setup.reader.take_calls();

        let report = setup.wallet.scan().await?;

        assert_eq!(
            report.rewind.map(|rewind| rewind.first_block),
            Some(before_final + 2)
        );
        let Calls {
            reads,
            block_hashes,
            finalized_blocks,
            ..
        } = setup.reader.take_calls();
        calls.push((reads, block_hashes, finalized_blocks));
    }
    assert_eq!(
        calls[0], calls[1],
        "the calls do not grow with the blocks before the final block (SC-003)"
    );
    Ok(())
}

/// The secret of the `SqlCipherStore` of the tests.
const SECRET: &[u8] = b"correct horse battery staple";

/// A wallet with the identity of `setup` on a `SqlCipherStore` of schema version 2 that scanned the chain of `setup`, as
/// an earlier version of the wallet left it, opened again with this version.
async fn wallet_of_schema_2(
    setup: &Setup,
    path: &Path,
) -> anyhow::Result<Wallet<SqlCipherStore, MemoryKeyStateReader, CountingReader, MemoryIntentPool>>
{
    let mut wallet = Wallet::create(
        SqlCipherStore::create(path, SECRET)?,
        parts(setup.reader.clone()),
    )
    .await?;
    wallet.create_identity(&setup.phrase)?;
    wallet.scan().await?;
    let (store, parts) = wallet.into_parts();
    drop(store);
    let key =
        StoreHeader::from_json(&std::fs::read_to_string(StoreHeader::path(path))?)?.key(SECRET)?;
    let connection = rusqlite::Connection::open(path)?;
    connection.execute_batch(&format!("PRAGMA key = \"x'{}'\";", hex::encode(*key)))?;
    // Schema 3 adds only the tables of the checkpoints.
    connection.execute_batch(
        "DROP TABLE checkpoints; DROP TABLE final_block; PRAGMA user_version = 2;",
    )?;
    drop(connection);
    Ok(Wallet::open(SqlCipherStore::open(path, SECRET)?, parts).await?)
}

#[tokio::test]
async fn scan_of_a_store_of_schema_2_continues_from_its_cursor_and_adds_checkpoints()
-> anyhow::Result<()> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("wallet.db");
    let mut setup = Setup::new().await?;
    let mut received = vec![setup.receive(1)?, setup.receive(2)?];
    let mut wallet = wallet_of_schema_2(&setup, &path).await?;
    received.push(setup.receive(3)?);
    let newest = setup.chain.height() - 1;
    setup.reader.take_calls();

    let report = wallet.scan().await?;

    assert_eq!(report.rewind, None);
    assert_eq!(
        setup.reader.take_calls().event_blocks,
        [newest].into(),
        "the scan reads only the block after the cursor"
    );
    assert_eq!(
        wallet
            .resources()?
            .iter()
            .map(|record| record.commitment)
            .collect::<BTreeSet<_>>(),
        received.iter().map(Resource::commitment).collect()
    );
    let (mut store, _) = wallet.into_parts();
    let checkpoints = store.transaction(|tx| -> Result<_, anyhow::Error> {
        Ok((tx.checkpoints()?, tx.final_block()?))
    })?;
    assert_eq!(checkpoints, (vec![setup.checkpoint(newest).await?], None));
    Ok(())
}

#[tokio::test]
async fn scan_of_a_store_of_schema_2_whose_cursor_block_left_the_chain_reads_again_from_the_deployment_block()
-> anyhow::Result<()> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("wallet.db");
    let mut setup = Setup::new().await?;
    let kept = setup.receive(1)?;
    setup.receive(2)?;
    let newest = setup.chain.height() - 1;
    let mut wallet = wallet_of_schema_2(&setup, &path).await?;
    setup.replace_with_empty_blocks(newest);

    let report = wallet.scan().await?;

    assert_eq!(
        report.rewind,
        Some(Rewind {
            first_block: DEPLOYMENT.deployment_block,
            from_deployment: true
        }),
        "the store of schema 2 has no checkpoint"
    );
    assert_eq!(
        wallet
            .resources()?
            .iter()
            .map(|record| record.commitment)
            .collect::<Vec<_>>(),
        [kept.commitment()]
    );
    Ok(())
}

#[tokio::test]
async fn scan_with_a_reader_whose_chain_ends_before_the_cursor_rewinds_to_the_newest_checkpoint_that_it_has()
-> anyhow::Result<()> {
    let mut setup = Setup::new().await?;
    for quantity in 1..=5 {
        setup.receive(quantity)?;
    }
    setup.wallet.scan().await?;
    let height = setup.chain.height() - 2;
    setup.chain.remove_blocks(height);

    let report = setup.wallet.scan().await?;

    assert_eq!(
        report.rewind,
        Some(Rewind {
            first_block: height,
            from_deployment: false
        }),
        "the newest checkpoint that the reader has is its newest block"
    );
    setup.assert_same_as_a_restore().await
}

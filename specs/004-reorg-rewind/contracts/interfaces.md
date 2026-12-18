# Interfaces: Rewind to the Last Common Block After a Reorg

This file gives only the changes to the interfaces of spec 001 (`specs/001-identity-and-keys/contracts/interfaces.md`). The code writes each async method as `fn …(…) -> impl Future<Output = …> + Send`, as today.

## ChainReader

```rust
pub trait ChainReader {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn chain_id(&self) -> Result<u64, Self::Error>;

    /// The events after `cursor`, in chain order, the cursor after them, and a checkpoint for each block of the events.
    async fn read(&self, cursor: ChainCursor) -> Result<ChainUpdate, ReadError<Self::Error>>;

    /// The hash of the block with the number, or `None` if the chain of the reader has no such block.
    async fn block_hash(&self, number: u64) -> Result<Option<B256>, Self::Error>;

    /// The newest finalized block of the chain, or `None` if the chain reports none.
    async fn finalized_block(&self) -> Result<Option<Checkpoint>, Self::Error>;
}

/// A block that the wallet read, and its hash.
pub struct Checkpoint {
    pub block: u64,
    pub hash: B256,
}

pub struct ChainUpdate {
    pub actions: Vec<ExecutedAction>,
    pub payloads: Vec<PayloadBlob>,
    pub cursor: ChainCursor,
    /// One for each block with an action or a payload of this update, in chain order.
    pub checkpoints: Vec<Checkpoint>,
}
```

- Guarantees, added to those of spec 001:
  - The hash of each checkpoint is the hash of its block in the chain that gave the events (D1).
  - `read` checks the block before the cursor after it reads the events, so the events and the cursor are of the chain that has that block (D9).
  - `block_hash` and `finalized_block` name no resource and no event. `block_hash` gets only the numbers of checkpoints (FR-005).
  - An RPC that answers `null` for the `finalized` tag gives `Ok(None)`. Another error of the RPC is an error of the reader (D1).
- Reorgs: on `ReadError::Reorged`, the wallet finds the newest checkpoint that the chain still has, removes the chain events after it, and reads again from the block after it. If the chain has none, it reads again from the deployment block (D3). This replaces the paragraph Reorgs of spec 001.
- `MemoryChainReader` gets `set_finalized(Option<u64>)`, which sets the finalized block to the block with the number, or to none. A new chain reports none. `remove_blocks` keeps its meaning, so a test can make a chain that ends before the cursor of a wallet.
- `CliChain` of the command-line wallet forwards `block_hash` and `finalized_block` to `RpcChainReader`, and fails with the missing option `--rpc-url` when it has no RPC.

### Contract tests

`anoma_wallet::testing::chain_reader` keeps its cases and adds those of D7:

1. The checkpoints of a read are the blocks of its events, and their hashes are the hashes that `block_hash` gives.
2. After the newest block is replaced, `block_hash` of that block changes, and `block_hash` of the block before it does not.
3. After the blocks from the finalized block are replaced, `block_hash` of the finalized block changes.
4. `block_hash` of a block after the head of the chain is `None`.
5. The finalized block is at or before the head, and its hash is the hash that `block_hash` gives.

`SettlementChain` gets `replace_blocks_from(block)`, which replaces each block from `block` with a new block that has events. The case of a chain with no finalized block runs on `MemoryChainReader`, and for `RpcChainReader` in a unit test with the mock transport of alloy (`alloy::transports::mock::Asserter`), which answers `null` (D7).

## StoreTx

```rust
pub trait StoreTx {
    // … the methods of spec 001 and spec 002 …

    /// The checkpoints after the final block and before the cursor block, by block.
    fn checkpoints(&self) -> Result<Vec<Checkpoint>, Self::Error>;
    /// Adds the checkpoints. A checkpoint of a block that the store has replaces it.
    fn add_checkpoints(&mut self, checkpoints: &[Checkpoint]) -> Result<(), Self::Error>;
    fn final_block(&self) -> Result<Option<Checkpoint>, Self::Error>;
    /// Sets the final block and deletes the checkpoints at or before it.
    fn set_final_block(&mut self, final_block: &Checkpoint) -> Result<(), Self::Error>;
    /// Removes the commitments, the nullifiers and the checkpoints of the blocks from `block`, and the final block if it
    /// is at or after `block`, after a reorg.
    fn revert_chain_events(&mut self, block: u64) -> Result<(), Self::Error>;
}
```

- `MemoryTables` and `SqlTx` implement the methods. `SqlTx` uses the tables of data-model.md (D5).
- `set_final_block` does not check that the final block moves forward: the scan checks it (FR-008).
- Contract tests: `anoma_wallet::testing::wallet_store` adds the cases: the checkpoints come back by block; `set_final_block` deletes the checkpoints at or before it; `revert_chain_events` deletes the checkpoints from the block and the final block at or after the block, and keeps the others. The migration test opens a store of each earlier schema version and finds no checkpoint and no final block.

## ScanReport

```rust
pub struct ScanReport {
    // … the fields of spec 001 and spec 002, without `reorged` …

    /// The rewind of this scan, if a reorg made the wallet read blocks again.
    pub rewind: Option<Rewind>,
}

pub struct Rewind {
    /// The first block that the wallet read again; the earliest one if the scan rewound more than one time.
    pub first_block: u64,
    /// Whether the chain had no checkpoint of the wallet, so that the wallet read again from the deployment block.
    pub from_deployment: bool,
}
```

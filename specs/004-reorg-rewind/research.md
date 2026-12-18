# Research: Rewind to the Last Common Block After a Reorg

Each decision states its rationale, its costs and its rejected options (constitution, Governance). The code is on `next` at `b9085cc`; Part B of spec 002 (`claude/intent-part-b-e96db5`) adds schema version 2 of the wallet store.

## D1: The chain reader gives the block hashes, the hash of a block, and the finalized block

**Decision**: `ChainReader` gets two methods and one field:

- `ChainUpdate::checkpoints`: the number and the hash of each block of the update in which the reader found an event of the verifier, in chain order.
- `block_hash(number)`: the hash of the block with this number, or `None` if the chain of the reader has no such block.
- `finalized_block()`: the number and the hash of the newest finalized block, or `None` if the chain reports none.

`RpcChainReader` takes the checkpoints from the `blockHash` of each log of `eth_getLogs`, `block_hash` from `eth_getBlockByNumber(number, false)`, and the finalized block from `eth_getBlockByNumber("finalized", false)`. A `null` answer is `None`. An error of the RPC is an error of the reader.

**Rationale**:

- The logs already carry the block hash, so the checkpoints cost no request. `RpcChainReader` already has a private `block_hash` (`crates/wallet/src/chain.rs:257`).
- The execution-apis specification defines the `finalized` tag, and an RPC that cannot resolve it answers as for an unknown block, that is `null` ([BlockTag](https://github.com/ethereum/execution-apis/blob/main/src/schemas/block.yaml)).
- The wallet compares the hashes on the device. So the requests name only a block number, and only the blocks of FR-005. The spec asks that the reader tells whether the chain still has a block with a given hash: the wallet gets that answer when it compares `block_hash(number)` with the hash.

**Costs**: Every implementation of `ChainReader` changes, and the contract tests grow (D7). Each scan makes one more request, for the finalized block, and one more if the finalized block moved past the final block of the wallet, for the hash of the cursor block (D4).

**Alternatives considered**:

- **`contains(checkpoint) -> bool` in place of `block_hash`**: rejected. It hides the same request behind a narrower answer, and the contract tests then cannot check that the hash of a checkpoint is the hash of its block.
- **An error of the RPC on the `finalized` tag as "no finalized block"**: rejected. A transport error would then look like a chain with no finality, and the wallet would keep checkpoints that it could delete. The scan fails, as for any other error of the reader.
- **The `safe` tag**: rejected. A safe block can still leave the chain without a fault of the consensus.

## D2: A checkpoint for each block with an event, the cursor block, and the final block

**Decision**: The wallet keeps a checkpoint for each block after its final block in which it read an event of the verifier (from `ChainUpdate::checkpoints`), and the final block. The block before the cursor is always the newest checkpoint; the cursor already holds its hash, so the store does not keep it twice.

**Rationale**:

- FR-002 and FR-005: each wallet reads every event of the verifier, so the blocks with events are the same for each wallet, and a check of them tells the provider nothing about the user.
- Each block with an event already gives the store a nullifier (spec, Assumptions), so the checkpoints grow slower than the chain events that the store keeps.

**Costs**: A reorg of blocks with no event, after the newest block with an event, reads again from that block. Those blocks have no event, so the read is one `eth_getLogs` range.

**Alternatives considered**:

- **A checkpoint at the end of each read**: rejected. The end of a read depends on when the user scans, so the checks would name blocks that only this wallet names (FR-005).
- **A checkpoint for each block**: rejected. The store would grow with the chain, not with the events.

## D3: Find the newest checkpoint that the chain still has with a galloping search

**Decision**: On `ReadError::Reorged`, the chain no longer has the block before the cursor. The wallet lists its other checkpoints from the newest to the oldest: the stored checkpoints before the cursor block, then the final block. It checks the checkpoints at the positions 0, 1, 3, 7, … (each step doubles), until the chain has one. Then it does a binary search between that position and the one before it. A checkpoint is in the chain if `block_hash(block)` equals its hash. If the chain has none, the wallet reads again from the deployment block (FR-004).

**Rationale**:

- The chain is a hash chain. If the chain has a checkpoint, it has each earlier checkpoint, so the result of the check changes only one time along the list.
- A reorg of the newest block, which is the usual case, costs one or two checks. A deep reorg costs a number of checks that grows with the logarithm of the number of checkpoints.
- A reorg during the search can give a wrong position. The rewind then sets the cursor to that checkpoint, and the next read checks the hash of the cursor block again. So a wrong position gives one more `Reorged` and one more search, never a kept event of a block that left the chain (spec, Edge Cases).

**Costs**: About twenty lines more than a linear walk.

**Alternatives considered**:

- **A linear walk from the newest checkpoint**: rejected. A reorg below many checkpoints, for example an RPC that is far behind, costs one request for each checkpoint.
- **A binary search over all checkpoints**: rejected. A reorg of the newest block then costs as many checks as a deep reorg.

## D4: Move the final block after the reads, and check the cursor block after the answer of the finalized block

**Decision**: After the reads of a scan, the wallet asks for the finalized block `F` with hash `h`. If `F` is after its final block, it checks that the chain still has the cursor block (`block_hash`). If yes, the new final block is the cursor block if `F` is at or after it, else block `F` with hash `h`. The wallet then deletes its checkpoints before the new final block, in the same store transaction. If the chain does not have the cursor block, the wallet moves no final block in this scan; the next scan sees the reorg and rewinds.

**Rationale**:

- FR-009: the check of the newest checkpoint comes after the answer of the finalized block. A reorg between the last read and the answer of the finalized block then keeps the final block where it is, and it cannot pair the events of one branch with the hash of another.
- FR-007 and FR-008: the final block is the newest block that the wallet read at or before `F`, and it moves only forward.

**Costs**: Two requests in each scan in which `F` moves. A reorg after the last read delays the move of the final block to the next scan.

**Alternatives considered**:

- **Move the final block before the reads**: rejected. The final block would lag one scan behind for no gain, and the check would still be needed.
- **Trust `F` without the check of the newest checkpoint**: rejected. A reorg between the requests could keep an event of a block that left the chain (spec, Threat Model).

## D5: Two new tables in a new schema version of the wallet store

**Decision**: A new migration adds `checkpoints (block BLOB PRIMARY KEY, hash BLOB NOT NULL)` and `final_block (id INTEGER PRIMARY KEY CHECK (id = 0), block BLOB NOT NULL, hash BLOB NOT NULL)`. It is schema version 3, after version 2 of Part B of spec 002. `revert_chain_events(block)` also deletes the checkpoints from `block`, and the final block if it is at or after `block`.

**Rationale**:

- Constitution XI: the migration chain in `crates/wallet/src/store/sqlcipher.rs` opens each earlier version. An earlier store has no checkpoint, and its cursor is its first checkpoint (FR-013), so the migration copies no data.
- Block numbers are big-endian blobs, as in `commitments` and `nullifiers`, so SQLite orders them byte by byte (`sqlcipher.rs:944`).
- The deletion of the checkpoints in `revert_chain_events` keeps the events and the checkpoints of one block together in each store transaction.

**Costs**: A new schema version; a store of this version does not open in an earlier wallet, as with each migration.

**Alternatives considered**:

- **The final block as two new columns of `chain_cursor`**: rejected. `ALTER TABLE` gives nullable columns that the code must treat as a pair.
- **The checkpoints as a column of `commitments`**: rejected. A block with only payloads and no commitment would have no row.

## D6: The scan report states the first block that the wallet read again

**Decision**: `ScanReport::reorged: bool` becomes `ScanReport::rewind: Option<Rewind>`, with `Rewind { first_block: u64, from_deployment: bool }`. If a scan rewinds more than one time, the report keeps the earliest first block. The command-line wallet prints "the chain had a reorg: the wallet read it again from block N" or "… from the deployment block", and its JSON keeps `reorged` and adds `rewindFrom` and `rewindFromDeployment`.

**Rationale**: FR-012. The JSON keeps the key that scripts may read today.

**Costs**: Each caller of `ScanReport::reorged` changes; the callers are in `crates/wallet-cli` and in the tests.

**Alternatives considered**: **Only a new key in the JSON and no change to `ScanReport`**: rejected. The library would hide what the command-line wallet shows.

## D7: The contract tests of the chain reader, and where each case of FR-014 runs

**Decision**: `anoma_wallet::testing::chain_reader` checks, for each implementation:

1. The checkpoints of a read are the hashes that `block_hash` gives for those blocks.
2. After a reorg of the newest block, `block_hash` of that block changes, and `block_hash` of the block before it does not.
3. After a reorg that replaces the final block, `block_hash` of the final block changes.
4. `block_hash` of a block after the head of the chain is `None`, as for an RPC whose chain ends before the cursor.
5. The finalized block is at or before the head, and its hash is the hash that `block_hash` gives.
6. A chain that reports no finalized block gives `None`.

`SettlementChain` gets `replace_blocks_from(block)` for the cases. On anvil, the test chain starts with `--slots-in-an-epoch 1`, so that the finalized block is two blocks before the head. anvil always reports a finalized block, so case 6 runs on the memory reader, and for `RpcChainReader` in a unit test with the mock transport of alloy (`alloy::transports::mock::Asserter` and `ProviderBuilder::connect_mocked_client`), which answers `null`. The scan cases of FR-014 (a reorg after the final block, a reorg of the final block, no finalized block, an RPC behind the cursor) run as wallet tests over `MemoryChainReader`, and one end-to-end test runs a reorg after the final block on anvil.

**Rationale**:

- Constitution VI: each implementation passes the same tests.
- anvil 1.10.1 reports `finalized` as the head minus twice the slots of an epoch, and the default is 32 slots: at head 100 it reported block 36 (`--slots-in-an-epoch` default), and with `--slots-in-an-epoch 1` at head 10 it reported block 8. Before that distance, it reports block 0 (measured on 2026-12-16).
- The scan cases need no proof, so the memory reader runs them fast (constitution IX, the test pyramid).

**Costs**: The anvil test chain needs the option `--slots-in-an-epoch 1`.

**Alternatives considered**: **All cases of FR-014 on anvil**: rejected. anvil cannot withhold the finalized block, and each case on anvil needs settled transactions with proofs.

## D8: The benchmark of SC-005 emits verifier events without proofs

**Decision**: A benchmark `reorg_rewind` in `crates/integration-test` puts a small log contract on anvil with `anvil_setCode`. The contract writes the calldata as one log. The benchmark sends one `ActionExecuted` event and one `DiscoveryPayload` event in each of 10,000 blocks, with the contract as the verifier of the deployment. It then scans with a new wallet, replaces the newest block, and measures the scan after the reorg with this feature and with a full read from the deployment block. It prints both times as a Markdown table, and `research.md` records them with the device and the date.

**Rationale**: SC-005 needs a chain of at least 10,000 blocks with an event in each block. The reader filters by the address of the verifier and decodes the events, so a log contract gives the reader the same input as the AnomaVerifier.

**Costs**: The benchmark does not run the proofs, so it measures the reads, the trial decryption and the store, not a settlement.

**Alternatives considered**: **10,000 settled transactions with proofs**: rejected. Each transaction takes seconds of proving.

**Result** (`cargo bench -p anoma-integration-test --features slow-tests --bench reorg_rewind`, one run on an Apple M5 Pro with 64 GB, macOS 27.2.1, anvil on the same device, 18 December 2026):

| Scan after a reorg of the newest block, 10,000 blocks with events | Time |
| --- | --- |
| Rewind to the newest checkpoint | 0.005 s |
| Full read from the deployment block | 0.568 s |

The anvil RPC is local, so the times do not include the network time of a remote RPC.

## D9: The reader checks the block before the cursor after the logs, not before them

**Decision**: `RpcChainReader::read` asks for the hash of the block before the cursor after it reads the logs and the hash of the last block of the range, not before. If the chain no longer has that block, the read gives `ReadError::Reorged`.

**Rationale**:

- Today the reader checks the block before the cursor first, then reads the hash of the last block of the range, the logs, and that hash again (`crates/wallet/src/chain.rs:270-309`). A reorg that replaces the block before the cursor after the first check gives logs and a new cursor of the new branch, and the store keeps the events of the old branch before the cursor. The next read checks the new cursor, which the chain has, so no read sees the reorg. FR-006 then fails.
- With the check last, the chain at the end of the read has the block before the cursor. If the chain still has the last block of the range, the logs and the old events are of one branch. If it does not, the next read gives `Reorged`, and the rewind (D3) removes the events of the range, since their checkpoints are not in the chain.

**Costs**: None: the read makes the same requests in another order.

**Alternatives considered**: **Check the block before the cursor two times, before and after**: rejected. The first check adds a request and no guarantee.

## D10: A resource that the wallet finds again after a rewind gets the block of the new branch

**Decision**: When the scan reads again after a rewind and finds a resource whose record the store has with a block at or after the first block that it read again, it keeps the record and sets its block to the block of the new branch.

**Rationale**: FR-006 compares the wallet with a restored wallet, and `ResourceRecord::block` is part of the record (`crates/wallet/src/store.rs:197`). Today the scan skips a commitment that the store has (`known` in `crates/wallet/src/scan.rs`), so a transaction that the new branch includes in another block keeps the block of the old branch. The full read of today has the same gap.

**Costs**: One compare for each resource that the scan finds.

**Alternatives considered**: **Delete the records of the resources at or after the first block in the transaction of the rewind**: rejected. The record keeps the state that the wallet set, for example `Spent`, and the state derivation reads it (`crates/wallet/src/scan.rs:551-556`).

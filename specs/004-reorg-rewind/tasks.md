---

description: "Task list of the feature Rewind to the Last Common Block After a Reorg"
---

# Tasks: Rewind to the Last Common Block After a Reorg

**Input**: Design documents from `specs/004-reorg-rewind/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: Constitution IX asks for full unit test coverage of new code, contract tests for each interface (VI) and end-to-end tests. The spec gives an independent test for each user story, and quickstart.md names the test files. So each phase starts with its tests. Write them first, and check that they fail before the implementation.

**Organization**: The tasks are in groups for each user story, so that each story can be built and tested alone.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (other files, no dependency on an open task).
- **[Story]**: The user story of the task (US1 to US3).
- Each task names its files. Paths are from the repository root.

## Conventions for each task

- Rust code follows `conventions:rust-blockchain-conventions`: `thiserror` in libraries, `anyhow` with context in tests, rstest cases, one-line docs.
- A task is done when `just all-check` passes. The tasks behind `slow-tests` also need `just crates-test-slow -p <crate>`.
- The cargo environment: `ORTOOLS_PREFIX=$HOME/.ortools/v9.15.6755`, `PROTOC=$ORTOOLS_PREFIX/bin/protoc`, `CARGO_NET_OFFLINE=true`. This feature adds no new external crate (plan.md, Technical Context).
- The rewind requests name only the blocks of FR-005: no log line, error or request names a resource of the user (constitution III).

## Facts on `next` that change the plan

- Part B of spec 002 is on `next`: `crates/wallet/src/store/sqlcipher.rs` has `MIGRATIONS = [SCHEMA_1, SCHEMA_2]`. So the migration of this feature is schema version 3 (D5). Step 1 of the plan's Order of Work is done.
- A third `ChainReader` implementation exists: `CliChain` in `crates/wallet-cli/src/parts.rs`. It forwards to `RpcChainReader`, or fails with `PartError::Missing("--rpc-url")` when offline. plan.md and contracts/interfaces.md do not name it.
- The scan keeps a map `blocks` of the commitment to its block, for the submission records that settle (`crates/wallet/src/scan.rs`). A rewind clears it today. After this feature, a rewind keeps the entries before the first block that it reads again.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: The design documents match `next`, and the glossary has the terms of this feature.

- [X] T001 [P] Update `specs/004-reorg-rewind/plan.md` and `specs/004-reorg-rewind/research.md` (D5) to state schema version 3, and add `CliChain` in `crates/wallet-cli/src/parts.rs` to the source tree of plan.md and to the implementations in `specs/004-reorg-rewind/contracts/interfaces.md`
- [X] T002 [P] Add the terms reorg, checkpoint, final block and rewind to `CONTEXT.md`, with the definitions of the spec, Key Entities (constitution VIII)

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: The reader and the store interfaces of contracts/interfaces.md, with their contract tests on each implementation. Every user story needs them.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete.

### Tests for the interfaces (write first, check that they fail)

- [X] T003 [P] Add `replace_blocks_from(block)` to the trait `SettlementChain` and the cases 1 to 5 of contracts/interfaces.md, Contract tests, to `chain_reader` in `crates/wallet/src/testing.rs`. Write `replace_last_block` as `replace_blocks_from` of the last block. The memory implementation in the same file sets a finalized block with `set_finalized`, so that case 5 runs on it. Add a test in `crates/wallet/tests/interfaces.rs` that a `MemoryChainReader` with no finalized block gives `None` (D7, case 6)
- [X] T004 Add the store cases of contracts/interfaces.md, StoreTx, to `wallet_store` in `crates/wallet/src/testing.rs`: the checkpoints come back by block; `set_final_block` deletes the checkpoints at or before it; `revert_chain_events` deletes the checkpoints from the block and the final block at or after the block, and keeps the others. Add a test in `crates/wallet/tests/interfaces.rs` that opens a store of schema version 1 and of version 2 and finds no checkpoint and no final block
- [X] T005 [P] Add unit tests of `RpcChainReader` with the mock transport of alloy (`alloy::transports::mock::Asserter`, `ProviderBuilder::connect_mocked_client`) in `crates/wallet/src/chain.rs`: a `null` answer for the `finalized` tag gives `Ok(None)`, an error of the RPC gives an error of the reader, and a `null` answer for a block number gives `block_hash` `None` (D1, D7)

### The chain reader (D1, D2, D9)

- [X] T006 Add `Checkpoint` (data-model.md, `Checkpoint.block` and `Checkpoint.hash`), `ChainUpdate::checkpoints`, `ChainReader::block_hash` and `ChainReader::finalized_block` to `crates/wallet/src/chain.rs`, with the docs of contracts/interfaces.md
- [X] T007 Implement the new methods on `MemoryChainReader` in `crates/wallet/src/chain.rs`: a checkpoint for each block of the events of a read, in chain order; `block_hash` of each block that the chain has; `set_finalized(Option<u64>)`, with no finalized block on a new chain. `remove_blocks` keeps its meaning (depends on T006)
- [X] T008 Implement the new methods on `RpcChainReader` in `crates/wallet/src/chain.rs`: the checkpoints from the `blockHash` of each log; `block_hash` from `eth_getBlockByNumber(number, false)`; `finalized_block` from `eth_getBlockByNumber("finalized", false)`, with `null` as `None`. Move the check of the block before the cursor to after the logs and the hash of the last block of the range (D9) (depends on T006)
- [X] T009 Implement `block_hash` and `finalized_block` on `CliChain` in `crates/wallet-cli/src/parts.rs`: forward to `RpcChainReader`, or fail with `PartError::Missing("--rpc-url")` when offline (depends on T006)
- [X] T010 [P] Start the anvil of the test chain with `--slots-in-an-epoch 1` in `crates/integration-test/src/chain.rs`, and implement `replace_blocks_from` on `AnvilSettlement` in `crates/integration-test/tests/wallet_rpc_interfaces.rs` with `evm_snapshot` and `evm_revert`, as `replace_last_block` does today (D7) (depends on T003)

### The wallet store (D5)

- [X] T011 Add the methods `checkpoints`, `add_checkpoints`, `final_block` and `set_final_block` to `StoreTx`, and implement them on `MemoryTables`, in `crates/wallet/src/store.rs`. `revert_chain_events` also deletes the checkpoints from the block and the final block if it is at or after the block (data-model.md, State changes of the `chain` part) (depends on T006)
- [X] T012 Add `SCHEMA_3` with the tables of data-model.md (`Checkpoint`, table `checkpoints`; `Final block`, table `final_block`) to `MIGRATIONS`, and implement the new `StoreTx` methods and the change of `revert_chain_events` on `SqlTx`, in `crates/wallet/src/store/sqlcipher.rs`. Block numbers are 8 big-endian bytes, as in `commitments` (depends on T011)

**Checkpoint**: `cargo test -p anoma-wallet --test interfaces` and `cargo test -p anoma-wallet --lib chain` pass. `just crates-test-slow --test wallet_rpc_interfaces` passes on anvil.

---

## Phase 3: User Story 1 - Recover from a reorg of recent blocks without a full read (Priority: P1) 🎯 MVP

**Goal**: After a reorg, the wallet removes only the events of the blocks that left the chain, reads again from the newest checkpoint that the chain still has, and reports the first block that it read again.

**Independent Test**: In a test chain, the wallet scans, the test replaces the newest block, and the wallet scans again. The test counts the blocks that the wallet reads again and compares the state of the wallet with that of a wallet that restores from the same recovery phrase on the new chain.

### Tests for User Story 1 (write first, check that they fail)

- [X] T013 [US1] Create `crates/wallet/tests/reorg.rs` with a counting reader that wraps `MemoryChainReader` and counts the calls of each method and the blocks that each read gives. Add the scan tests of US1.1 to US1.4 (quickstart.md, User Story 1). Each test also checks SC-001: the resources, balances, transactions, intents, commitments and nullifiers equal those of a wallet that restores from the same recovery phrase on the new chain. Each test of a reorg after the newest checkpoint also checks SC-002: no event of a block that the chain still has is removed or read again
- [X] T014 [P] [US1] Add a unit test of `scan_output` to `crates/wallet-cli/src/main.rs` (the tests of `crates/wallet-cli/tests/cli.rs` run with no chain) that the output of `anoma-wallet scan` after a reorg has `the chain had a reorg: the wallet read it again from block <N>`, and that `--json` gives `reorged`, `rewindFrom` and `rewindFromDeployment` (contracts/cli.md)
- [X] T015 [P] [US1] Create the end-to-end test `crates/integration-test/tests/wallet_reorg.rs` behind `slow-tests`: the wallet receives a resource, a reorg replaces the newest block after the final block, and the wallet scans again. The report states the first block that the wallet read again, and the resource stays (quickstart.md, User Story 1)

### Implementation for User Story 1

- [X] T016 [US1] Replace `ScanReport::reorged` with `ScanReport::rewind: Option<Rewind>` (data-model.md, `Rewind.first_block` and `Rewind.from_deployment`) in `crates/wallet/src/scan.rs`, and change the callers in `crates/wallet/tests/receive.rs`, `crates/wallet/tests/intents.rs` and `crates/wallet/tests/submissions.rs` (D6)
- [X] T017 [US1] Add the checkpoints of each read to the store in the transaction of the read, in `crates/wallet/src/scan.rs` (data-model.md, State changes, Read) (depends on T016)
- [X] T018 [US1] On `ReadError::Reorged`, search the checkpoints in `crates/wallet/src/scan.rs` (D3): list the stored checkpoints before the cursor block from the newest, then the final block; check the positions 0, 1, 3, 7, … with `block_hash` until the chain has one, then search between it and the position before. Revert the chain events after the checkpoint that it finds and set the cursor to the block after it, or read again from the deployment block if the chain has none (FR-001, FR-004, data-model.md, State changes). Keep the entries of `blocks` before the first block that the scan reads again. Report the earliest first block if the scan rewinds more than one time (depends on T017)
- [X] T019 [US1] When the scan finds a resource again after a rewind and the store has its record with a block at or after the first block that it read again, set the block of the record to the block of the new branch, in `crates/wallet/src/scan.rs` (D10) (depends on T018)
- [X] T020 [P] [US1] Print the rewind lines of contracts/cli.md, and add `rewindFrom` and `rewindFromDeployment` to the JSON of `scan`, in `crates/wallet-cli/src/main.rs` (depends on T016)

**Checkpoint**: `cargo test -p anoma-wallet --test reorg`, `cargo test -p anoma-wallet-cli` and `just crates-test-slow --test wallet_reorg` pass. The MVP is complete.

---

## Phase 4: User Story 2 - Treat final blocks as final, and keep few checkpoints (Priority: P2)

**Goal**: The wallet follows the finalized block of the RPC with its final block, and deletes the checkpoints before it.

**Independent Test**: In a test chain with a final block, the wallet scans and the test counts its checkpoints. The test then replaces all blocks after the final block, and the wallet scans again.

### Tests for User Story 2 (write first, check that they fail)

- [X] T021 [US2] Add the scan tests of US2.1 to US2.5 to `crates/wallet/tests/reorg.rs`, and a test of FR-009 with a reader that replaces the cursor block between the last read and the answer of the finalized block: the final block does not move in that scan, and the next scan rewinds (quickstart.md, User Story 2). Each test checks SC-001 and SC-004
- [X] T022 [US2] Add the test of SC-003 to `crates/wallet/tests/reorg.rs`: on a chain with 100 blocks and on a chain with 10,000 blocks before the final block, with the same blocks after it, the counting reader counts the same calls in the scan after a reorg of the newest block

### Implementation for User Story 2

- [X] T023 [US2] After the reads of a scan, in `crates/wallet/src/scan.rs` (D4): ask for the finalized block `F`. If `F` is after the final block of the wallet, check with `block_hash` that the chain still has the cursor block. If it has, set the final block (data-model.md, `Final block.block` and `Final block.hash`) to the cursor block if `F` is at or after it, else to `F`, and delete the older checkpoints in the same store transaction. Never move the final block backward (FR-007 to FR-011)

**Checkpoint**: `cargo test -p anoma-wallet --test reorg` passes with the tests of US1 and US2.

---

## Phase 5: User Story 3 - Keep an existing wallet store, and change the RPC (Priority: P3)

**Goal**: A store of an earlier version opens and scans, and a change to an RPC that is behind costs a rewind, not a full read.

**Independent Test**: The test opens a wallet store from before this feature and scans. It then gives the wallet a reader whose chain ends some blocks before the cursor of the wallet, and scans again.

### Tests for User Story 3 (write first, check that they fail)

- [X] T024 [US3] Add the scan tests of US3.1 to US3.3 to `crates/wallet/tests/reorg.rs` (quickstart.md, User Story 3): a `SqlCipherStore` of schema version 2 continues from its cursor and adds checkpoints; a store of schema version 2 whose cursor block left the chain reads again from the deployment block; a reader whose chain ends before the cursor (`MemoryChainReader::remove_blocks`) gives a rewind to the newest checkpoint that this reader has

### Implementation for User Story 3

- [X] T025 [US3] Fix in `crates/wallet/src/scan.rs` and `crates/wallet/src/store/sqlcipher.rs` each gap that T024 finds. If T024 passes on the code of US1 and US2, mark this task done with no change (FR-013)

**Checkpoint**: All tests of `crates/wallet/tests/reorg.rs` pass.

---

## Phase 6: Polish & Cross-Cutting Concerns

- [X] T026 [P] Create the benchmark `crates/integration-test/benches/reorg_rewind.rs` and its `[[bench]]` entry with `required-features = ["slow-tests"]` in `crates/integration-test/Cargo.toml` (D8): put a log contract on anvil with `anvil_setCode`, emit one `ActionExecuted` and one `DiscoveryPayload` event in each of 10,000 blocks, and measure the scan after a reorg of the newest block with the rewind and with a full read from the deployment block. Print both times as a Markdown table
- [X] T027 Run `cargo bench -p anoma-integration-test --features slow-tests --bench reorg_rewind`, and record the table with the device and the date in D8 of `specs/004-reorg-rewind/research.md` (SC-005) (depends on T026)
- [X] T028 [P] Replace the paragraph Reorgs of `specs/001-identity-and-keys/contracts/interfaces.md` with a pointer to `specs/004-reorg-rewind/contracts/interfaces.md`, and update the row `ChainReader` of `README.md` to name the finalized block and the block hashes
- [X] T029 Run every scenario of `specs/004-reorg-rewind/quickstart.md`, `just all-check` and `just crates-test-slow -p anoma-wallet -p anoma-integration-test`

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: no dependencies.
- **Foundational (Phase 2)**: after Setup. Blocks all user stories.
- **User Story 1 (Phase 3)**: after Phase 2.
- **User Story 2 (Phase 4)**: after Phase 2. Its tests use the checkpoints and the rewind of US1, so it starts after T018.
- **User Story 3 (Phase 5)**: after US1. US3.1 checks that the scan adds checkpoints, and US3.3 checks the rewind.
- **Polish (Phase 6)**: after the user stories. T026 can start after Phase 2.

### Within Phase 2

- T003 and T004 both change `crates/wallet/src/testing.rs` and `crates/wallet/tests/interfaces.rs`, so they run one after the other. T005 runs in parallel with them.
- T006 comes before T007, T008, T009 and T011. T007 and T008 change the same file, so they run one after the other.
- T012 comes after T011. T010 comes after T003.

### Within Each User Story

- The tests come first and fail before the implementation.
- In `crates/wallet/src/scan.rs`, the tasks run in order: T016, T017, T018, T019, then T023.

### Parallel Opportunities

- T001 and T002.
- T003 (then T004) and T005.
- T009 and T010 after T006 and T003.
- T014, T015 and T020 with the scan work of US1.
- T026 and T028 with any user story.

---

## Parallel Example: Phase 2

```text
Task: "T003 the ChainReader contract cases and replace_blocks_from in crates/wallet/src/testing.rs"
Task: "T005 the RpcChainReader unit tests with the mock transport in crates/wallet/src/chain.rs"
```

## Parallel Example: User Story 1

```text
Task: "T014 the scan output test in crates/wallet-cli/src/main.rs"
Task: "T015 the end-to-end test in crates/integration-test/tests/wallet_reorg.rs"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Phase 1 and Phase 2.
2. Phase 3: the rewind to the newest checkpoint, the report and the command-line output.
3. Stop and check: `cargo test -p anoma-wallet --test reorg`. Without US2, the checkpoints grow by at most one for each block with an event (spec, Assumptions).

### Incremental Delivery

1. US1: the rewind. A reorg of the newest block no longer costs a full read.
2. US2: the final block. The number of checkpoints stays bounded.
3. US3: the tests of earlier stores and of an RPC that is behind.
4. Polish: the benchmark of SC-005 and the pointers in spec 001 and the README.

---

## Notes

- One change in each commit, signed, with a lowercase conventional prefix (`~/Projects/Anoma/CLAUDE.md`, anoma-local).
- `[P]` tasks change other files and depend on no open task.
- Check that the tests fail before the implementation.

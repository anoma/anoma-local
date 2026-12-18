# Implementation Plan: Rewind to the Last Common Block After a Reorg

**Branch**: `heueristik/reorg-rewind-plan` | **Date**: 2026-12-16 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/004-reorg-rewind/spec.md`

## Summary

After a reorg, the wallet reads again from the newest checkpoint that the chain still has, not from the deployment block. It keeps a checkpoint for each block after its final block in which it read an event of the verifier, and a final block that follows the finalized block of the RPC.

The design in short (each decision is in [research.md](research.md)):

- The chain reader gives a checkpoint for each block of its events, the hash of a block by number, and the finalized block. The RPC reader takes the checkpoints from the logs, so they cost no request (D1, D2).
- On `Reorged`, the wallet searches its checkpoints from the newest with steps that double, then with a binary search, and reverts the chain events after the checkpoint that it finds (D3).
- After the reads, the wallet asks for the finalized block, checks that the chain still has the cursor block, and then moves its final block and deletes the older checkpoints (D4).
- The wallet store gets two tables in a new schema version, and `revert_chain_events` also removes the checkpoints (D5).
- The scan report states the first block that the wallet read again (D6).
- Two fixes that FR-006 needs: the RPC reader checks the block before the cursor after the logs (D9), and a resource found again after a rewind gets the block of the new branch (D10).

## Technical Context

**Language/Version**: Rust stable, edition 2024 (`Cargo.toml`). No Solidity and no Noir change.

**Primary Dependencies**: in the workspace already: `alloy` 2.6.1 (with its mock transport for the unit tests of the RPC reader), `rusqlite` 0.43.0 with SQLCipher, `tokio`, `thiserror`. New: none.

**Storage**: the wallet store of spec 001. Schema version 3 adds the tables `checkpoints` and `final_block` (D5). Version 2 is the version of Part B of spec 002.

**Testing**: `cargo test`. Unit and scan tests on `MemoryChainReader` and `MemoryStore` in `crates/wallet/tests/reorg.rs`. The contract tests of `ChainReader` and `WalletStore` on each implementation (D7). One end-to-end test on anvil behind `slow-tests`. The anvil fixture starts with `--slots-in-an-epoch 1`, so that it reports a finalized block two blocks before the head (D7, measured with anvil 1.10.1).

**Target Platform**: arm64 macOS and Linux, as in spec 001. Any EVM settlement chain whose RPC answers `eth_getLogs` and `eth_getBlockByNumber` with the `finalized` tag.

**Project Type**: changes to the wallet library and the command-line wallet of spec 001.

**Performance Goals**: no time target. SC-003: the scan after a reorg of the newest block makes the same number of reader calls for 100 and for 10,000 blocks before the final block. SC-005: the benchmark `reorg_rewind` measures the scan after a reorg on a chain of 10,000 blocks with and without the rewind, and research.md records both times (D8). The plan has no measured time yet: the benchmark is a task.

**Constraints**: the rewind requests name only the blocks of FR-005 (constitution III). Each step of the `chain` part is one store transaction. A store of each earlier schema version opens (constitution XI).

**Scale/Scope**: without a finalized block, one checkpoint for each block with an event; with one, only the blocks after the final block (spec, Assumptions).

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Check | Result |
| --- | --- | --- |
| I. Permissionless | Any RPC of the chain works. A change to an RPC that is behind costs a rewind to the newest checkpoint that it has, not a full read (US3.3). | Pass |
| II. Composability | No change to resources, intents or the verifier. | Pass |
| III. Information flow | The reader still reads every event in whole block ranges. The rewind asks only for the hashes of blocks with an event of the verifier, of the cursor block and of the final block, which each wallet with the same reads names (FR-005, D1, D2). The checkpoints stay on the device, in the encrypted store. | Pass |
| IV. Client-side proving | No change. | Pass |
| V. Verification | No change to the verifier or its gas. | Pass |
| VI. Interfaces | `ChainReader` and `StoreTx` change ([contracts/interfaces.md](contracts/interfaces.md)). Each implementation passes the same contract tests, with the cases of FR-014 (D7). | Pass |
| VII. Simplicity | Two reader methods, one field, two tables. No new crate and no new dependency. The search is a galloping search because a linear walk makes a deep reorg cost one request for each checkpoint (D3). | Pass |
| VIII. Legibility | `CONTEXT.md` gets the terms reorg, checkpoint, final block and rewind, and the code uses them. | Pass |
| IX. Tests | Unit tests for each step and error path, contract tests for each interface, scan tests for each acceptance scenario, one end-to-end test on anvil, and the benchmark of SC-005 ([quickstart.md](quickstart.md)). | Pass |
| X. Security | The spec has the threat model. A false finalized block or a reorg of a final block can only make the wallet read again from the deployment block (D4). No new secret and no new primitive. | Pass |
| XI. Compatibility | The migration adds empty tables. The cursor of an earlier store is its first checkpoint (FR-013, D5). The JSON of `scan` keeps the key `reorged` (D6). | Pass |
| Scope | One settlement chain, as in spec 001. The home chain is out of scope (spec, Non-goals). | Pass |
| Governance | The spec says that the reader tells whether the chain still has a block with a given hash; the reader gives `block_hash`, and the wallet compares (D1). D9 and D10 fix two gaps that FR-006 forbids. | Pass |

Re-check after Phase 1: the data model and the contracts add no mechanism beyond research.md, and no MUST is violated. The result stays the same.

## Project Structure

### Documentation (this feature)

```text
specs/004-reorg-rewind/
├── plan.md              # This file
├── research.md          # D1 to D10
├── data-model.md        # Checkpoint, final block, rewind, the state changes of the chain part
├── quickstart.md        # Validation scenarios for each user story
├── contracts/
│   ├── interfaces.md    # ChainReader, StoreTx, ScanReport
│   └── cli.md           # The output of anoma-wallet scan
├── checklists/
│   └── requirements.md
└── tasks.md             # /speckit-tasks makes it
```

### Source Code (repository root)

```text
crates/
├── wallet/
│   ├── src/chain.rs             # Checkpoint; ChainReader::block_hash and finalized_block; ChainUpdate::checkpoints;
│   │                            #   MemoryChainReader::set_finalized; the order of the checks of RpcChainReader::read (D9)
│   ├── src/scan.rs              # The search and the rewind (D3), the move of the final block (D4), Rewind (D6),
│   │                            #   the block of a resource found again (D10)
│   ├── src/store.rs             # The StoreTx methods of the checkpoints and the final block; MemoryTables
│   ├── src/store/sqlcipher.rs   # The migration with the two tables (D5)
│   ├── src/testing.rs           # The new ChainReader and WalletStore contract cases; SettlementChain::replace_blocks_from
│   └── tests/reorg.rs           # New: the scan tests of each acceptance scenario and of SC-001, SC-002, SC-003, SC-004
├── wallet-cli/src/main.rs       # The text and the JSON of scan (contracts/cli.md)
├── wallet-cli/src/parts.rs      # CliChain: block_hash and finalized_block
└── integration-test/
    ├── src/chain.rs             # anvil with --slots-in-an-epoch 1
    ├── tests/wallet_rpc_interfaces.rs   # replace_blocks_from on anvil
    ├── tests/wallet_reorg.rs    # New: the end-to-end test of US1 on anvil, behind slow-tests
    └── benches/reorg_rewind.rs  # New: SC-005 (D8)

CONTEXT.md                       # The terms reorg, checkpoint, final block, rewind
specs/001-identity-and-keys/contracts/interfaces.md   # A pointer from the paragraph Reorgs to this feature
```

**Structure Decision**: all changes go into the crates of spec 001. No new crate.

## Order of Work

1. Part B of spec 002 is on `next`, so the migration takes schema version 3.
2. The reader: `Checkpoint`, the two methods, the field, D9, and the contract tests on both readers.
3. The store: the migration, the methods, and their contract tests.
4. The scan: the search, the rewind, the final block, the report, D10, and `tests/reorg.rs`.
5. The command-line wallet, `CONTEXT.md`, the end-to-end test, and the benchmark. Record the times of SC-005 in research.md.

## Complexity Tracking

No departure from the constitution.

# Quickstart: Validate the Rewind to the Last Common Block

Each scenario names the test that proves it. The tests do not exist yet: `/speckit-tasks` lists them. The fast tests run with `just crates-test`. The tests on anvil run with `just crates-test-slow`, because `wallet_rpc_interfaces.rs` and the end-to-end tests are behind the feature `slow-tests`.

## Prerequisites

- The toolchain of the repository: `just crates-tooling`.
- anvil 1.10.1 or later for the tests on anvil (spec, Assumptions).

## User Story 1: a reorg of recent blocks

Run `cargo test -p anoma-wallet --test reorg`.

| Scenario | Expected result |
| --- | --- |
| Replace the newest block after a scan (US1.1) | The report has `rewind = Some(Rewind { first_block: <newest checkpoint before the cursor block> + 1, from_deployment: false })`. The memory reader counts no read of an earlier block. |
| Remove the block of a received resource (US1.2) | The resource is not in the wallet, and the balance does not count it. |
| Remove the block of a settled transaction and of an intent fill (US1.3) | The transaction is pending and the intent is open. |
| Add a block on the new branch with the same numbers (US1.4) | The wallet finds the events of the new block, and a resource found again has the block of the new branch (D10). |
| Each case above | The state equals that of a wallet that restores from the same recovery phrase on the new chain (SC-001). |
| Replace the newest block on a chain with 100 and on one with 10,000 blocks before the final block | The counting reader counts the same calls in the scan after the reorg (SC-003). |

On anvil, run `just crates-test-slow --test wallet_reorg`: the wallet receives a resource, a reorg replaces the newest block after the final block, and the wallet scans again. Expected: the report states the first block that it read again, and the resource stays.

## User Story 2: the final block

Run `cargo test -p anoma-wallet --test reorg`.

| Scenario | Expected result |
| --- | --- |
| Scan with a finalized block (US2.1) | No checkpoint before the final block (SC-004). |
| Replace every block after the final block (US2.2) | `first_block` is the block after the final block. |
| Replace the final block (US2.3) | `from_deployment` is true. |
| The reader reports an earlier finalized block (US2.4) | The final block of the wallet stays. |
| The reader reports no finalized block (US2.5) | No checkpoint is deleted, and a reorg still rewinds to the newest checkpoint that the chain has. |
| A reorg after the last read and before the answer of the finalized block (FR-009) | The final block does not move in this scan. The next scan rewinds. |

## User Story 3: an earlier store and another RPC

| Scenario | Command | Expected result |
| --- | --- | --- |
| Open a store of each earlier schema version and scan (US3.1) | `cargo test -p anoma-wallet --test interfaces` and `--test reorg` | The scan continues from the cursor of the store and adds checkpoints. |
| The cursor block of an earlier store left the chain (US3.2) | `cargo test -p anoma-wallet --test reorg` | `from_deployment` is true. |
| A reader whose chain ends before the cursor (US3.3) | `cargo test -p anoma-wallet --test reorg` | `first_block` is the block after the newest checkpoint that this reader has. |

## Contract tests (FR-014)

- `cargo test -p anoma-wallet --test interfaces`: the `ChainReader` cases of contracts/interfaces.md on `MemoryChainReader`, and the `WalletStore` cases on `MemoryStore` and `SqlCipherStore`.
- `just crates-test-slow --test wallet_rpc_interfaces`: the same `ChainReader` cases on `RpcChainReader` and anvil.
- `cargo test -p anoma-wallet --lib chain`: `RpcChainReader` with the mock transport answers `None` for a `null` finalized block, and fails for an error of the RPC.

## Benchmark (SC-005)

Run `cargo bench -p anoma-integration-test --features slow-tests --bench reorg_rewind`, as the other benches of the crate. It prints a Markdown table with the time of the scan after a reorg of the newest block on a chain of 10,000 blocks, with the rewind and with a full read from the deployment block (D8). Copy the table into research.md with the device and the date.

## Command-line wallet (FR-012)

`cargo test -p anoma-wallet-cli`: after a reorg, `anoma-wallet scan` prints `the chain had a reorg: the wallet read it again from block <N>`, and `--json` gives `reorged`, `rewindFrom` and `rewindFromDeployment` (contracts/cli.md).

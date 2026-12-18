# Data Model: Rewind to the Last Common Block After a Reorg

The terms are those of the spec, Key Entities. This file adds the fields, the rules and the state changes. The `chain` part of the wallet store is in spec 001, data-model.md.

## Checkpoint

| Field | Type | Rule |
| --- | --- | --- |
| `block` | `u64` | A block that the wallet read, after its final block. Unique. |
| `hash` | `B256` | The hash of `block` that the reader gave with its events (D1). |

- Source: `ChainUpdate::checkpoints` of each read, which names each block with an event of the verifier (D2).
- The store keeps one row for each block. A read gives each block one time, so no row changes.
- The block before the cursor is also a checkpoint, but the store keeps it in the cursor, not in this table.
- Store table `checkpoints (block BLOB PRIMARY KEY, hash BLOB NOT NULL)`, with `block` as 8 big-endian bytes (D5).

## Final block

| Field | Type | Rule |
| --- | --- | --- |
| `block` | `u64` | The newest block that the wallet read at or before the finalized block of the RPC (FR-007). |
| `hash` | `B256` | The hash of `block`. |

- At most one. A new wallet, a restored wallet and a store from before this feature have none.
- It only moves forward (FR-008), and only after the check of D4 (FR-009).
- Store table `final_block (id INTEGER PRIMARY KEY CHECK (id = 0), block BLOB NOT NULL, hash BLOB NOT NULL)` (D5).

## Cursor

No change: `ChainCursor { next_block, last_block_hash }` of spec 001. The block before the cursor is the newest checkpoint.

## Rewind

Not stored. `ScanReport::rewind: Option<Rewind>` reports it (D6):

| Field | Type | Rule |
| --- | --- | --- |
| `first_block` | `u64` | The first block that the wallet read again: the block after the checkpoint that the search found, or the deployment block. The earliest one if a scan rewinds more than one time. |
| `from_deployment` | `bool` | True if the chain had no checkpoint of the wallet (FR-004). |

## Validation rules

- Each checkpoint is after the final block and before the cursor block. The wallet deletes a checkpoint at or before the final block when the final block moves (FR-010).
- The final block is before the cursor.
- The commitments and nullifiers of a block are in the store only if the store has a checkpoint for the block, or the block is at or before the final block, or the store is from before this feature and the block is at or before its first cursor (FR-013).

## State changes of the `chain` part

All changes of one step are in one store transaction.

| Step | Change |
| --- | --- |
| Read | Add the commitments and nullifiers of the update, add its checkpoints, set the cursor (as today, plus the checkpoints). |
| Reorg found, checkpoint `c` in the chain | `revert_chain_events(c.block + 1)`, which also deletes the checkpoints from `c.block + 1` and the final block if it is at or after `c.block + 1`. Set the cursor to `(c.block + 1, c.hash)`. |
| Reorg found, no checkpoint in the chain | `revert_chain_events(deployment_block)`, which deletes every checkpoint and the final block. Set the cursor to the start cursor. |
| Final block moves to `f` | Set the final block to `f`. Delete the checkpoints at or before `f.block`. |

The state derivation of the wallet (resources, transactions, intents) does not change: it runs after the reads, from the chain events in the store, as today.

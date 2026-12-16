# Feature Specification: Rewind to the Last Common Block After a Reorg

**Feature Branch**: `heueristik/reorg-rewind`

**Created**: 2026-12-16

**Status**: Draft

**Input**: User description: "The wallet rewinds to the last common block after a reorg, not to the deployment block. It keeps the hashes of the blocks after the finalized block in the wallet store. On Reorged, it walks back to the newest stored block that the chain still has, reverts the chain events after it, and reads again from there. It takes the finalized block of the RPC as the settled tip and deletes older hashes. Today a reorg of one block makes a full rescan from the deployment block (crates/wallet/src/scan.rs, crates/wallet/src/chain.rs). Idea from Zinder FollowBlocks Rewind/Settle."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Recover from a reorg of recent blocks without a full read (Priority: P1)

A user scans the settlement chain with the wallet. The chain then replaces some of its newest blocks, as a reorg does. At the next scan, the wallet removes only the events of the blocks that left the chain, reads again only the blocks after the newest checkpoint that the chain still has, and shows the correct resources, transactions and intents. It does not read the chain again from the deployment block.

**Why this priority**: Reorgs of one or two blocks are normal on an EVM chain. Today each one makes the wallet read every event again from the deployment block, and that read grows with the history of the chain (spec 001, research D9, Costs).

**Independent Test**: In a test chain, the wallet scans, the test replaces the newest block, and the wallet scans again. The test counts the blocks that the wallet reads again and compares the state of the wallet with the state of a wallet that restores from the same recovery phrase on the new chain.

**Acceptance Scenarios**:

1. **Given** a wallet that read the chain up to its newest block, with a resource that it received in an earlier block, **When** a reorg replaces the newest block and the wallet scans, **Then** the wallet reads again only the blocks after the newest checkpoint that the chain still has, keeps the resource without a new read of its block, and the scan report states the reorg and the first block that it read again.
2. **Given** a wallet that found a resource in a block, **When** a reorg removes that block and the wallet scans, **Then** the resource is no longer in the wallet and the balance no longer counts it, as today.
3. **Given** a transaction or an intent fill of the wallet that settled in a block, **When** a reorg removes that block and the wallet scans, **Then** the transaction is pending again and the intent is open again, as today.
4. **Given** a reorg that a new block on the other branch follows, **When** the wallet scans, **Then** it finds the events of the new branch, also the events in blocks with the same numbers as the removed blocks.

---

### User Story 2 - Treat final blocks as final, and keep few checkpoints (Priority: P2)

The RPC of the settlement chain reports a finalized block: the chain does not replace it or an earlier block. The wallet takes the newest finalized block that it has read as its final block, keeps it as a checkpoint, and deletes its checkpoints before it. So the number of checkpoints does not grow with the history of the chain, and a reorg never makes the wallet read again a block at or before its final block.

**Why this priority**: Without a bound, the wallet keeps a checkpoint for each block with an event forever. The final block gives the bound, and it is also the block to which the wallet can always rewind.

**Independent Test**: In a test chain with a final block, the wallet scans and the test counts its checkpoints. The test then replaces all blocks after the final block, and the wallet scans again.

**Acceptance Scenarios**:

1. **Given** an RPC that reports a finalized block, **When** the wallet scans, **Then** it keeps no checkpoint before its final block.
2. **Given** a reorg that replaces every block after the final block, **When** the wallet scans, **Then** it keeps the events up to its final block and reads again from the block after it.
3. **Given** a reorg that replaces the final block or an earlier block, **When** the wallet scans, **Then** it reads again from the deployment block, and the scan report states that it did.
4. **Given** an RPC that reports an earlier finalized block than the final block of the wallet, **When** the wallet scans, **Then** the final block of the wallet stays.
5. **Given** an RPC that reports no finalized block, **When** the wallet scans, **Then** it deletes no checkpoint, and a reorg still makes it read again only from the newest checkpoint that the chain still has.

---

### User Story 3 - Keep an existing wallet store, and change the RPC (Priority: P3)

A user updates the wallet and keeps the wallet store of the earlier version. Later the user changes to another RPC of the same chain, which can be some blocks behind the first one. The wallet opens the store, scans, and does not read the chain again from the deployment block only because the new RPC is behind.

**Why this priority**: The constitution requires that a new version reads the data of each earlier version (constitution XI). A change of provider is a right of the user (constitution I), and it must not cost a full read.

**Independent Test**: The test opens a wallet store from before this feature and scans. It then gives the wallet a reader whose chain ends some blocks before the cursor of the wallet, and scans again.

**Acceptance Scenarios**:

1. **Given** a wallet store from before this feature, **When** the wallet opens it and scans, **Then** it continues from its cursor, and after the scan it keeps checkpoints as this feature requires.
2. **Given** a wallet store from before this feature whose cursor block left the chain, **When** the wallet scans, **Then** it reads again from the deployment block, as today, because the store has no earlier checkpoint.
3. **Given** a wallet that changes to an RPC whose chain ends before the cursor of the wallet, **When** the wallet scans, **Then** it reads again only from the newest checkpoint that this RPC has, not from the deployment block.

---

### Edge Cases

- A reorg happens while the wallet looks for the newest checkpoint that the chain still has: the wallet looks again, and its state after the scan matches the chain that the RPC shows at the end of the scan.
- A reorg happens during a read of events: the read gives no events and keeps the cursor, as today (spec 001, contracts/interfaces.md), and the next read sees the reorg.
- The finalized block of the RPC moves past checkpoints that left the chain while the wallet was offline: before the wallet moves its final block forward, it checks that the chain still has its newest checkpoint. If not, it handles the reorg first.
- The RPC reports a final block after the newest block that the wallet has read: the final block of the wallet is the newest block that it has read at or before the finalized block of the RPC.
- The wallet is new or restores from a recovery phrase: it has no checkpoint, reads from the deployment block, and keeps checkpoints from the first scan on.
- A reorg replaces only blocks in which the wallet read no event: the wallet removes no event.
- The reorg on the new branch has fewer blocks than the old branch: the wallet reads again from the newest checkpoint that the chain still has, and waits for no block.

## Requirements *(mandatory)*

### Functional Requirements

Rewind:

- **FR-001**: After a reorg, the wallet MUST find the newest checkpoint that the chain still has, remove the chain events of the blocks after it, and read again from the block after it.
- **FR-002**: The wallet MUST keep a checkpoint for each block after its final block in which it read an event of the verifier, for the block before its cursor, and for its final block.
- **FR-003**: After a reorg after the final block, the wallet MUST NOT remove or read again an event of a block that the chain still has.
- **FR-004**: If the chain has none of the checkpoints of the wallet, the wallet MUST remove all chain events and read again from the deployment block, as today.
- **FR-005**: The requests that find the newest checkpoint that the chain still has MUST name only blocks that each wallet with the same reads names: blocks with an event of the verifier, the block before the cursor and the final block. So they show the provider no resource of the user (constitution III).
- **FR-006**: After the scan that follows a reorg, the resources, the balances, the transactions and the intents of the wallet MUST be the same as those of a wallet that restores from the same recovery phrase on the chain after the reorg.

Final block:

- **FR-007**: The final block of the wallet MUST be the newest block that the wallet has read at or before the newest finalized block that the RPC of the settlement chain reports.
- **FR-008**: The final block of the wallet MUST NOT move backward. If the RPC reports an earlier finalized block, the wallet keeps its final block.
- **FR-009**: The wallet MUST move its final block forward only while the chain still has its newest checkpoint. If the chain does not have it, the wallet MUST handle the reorg first (FR-001).
- **FR-010**: After it moves its final block forward, the wallet MUST delete its checkpoints before the final block.
- **FR-011**: If the RPC reports no finalized block, the wallet MUST keep its final block and delete no checkpoint.

Report, compatibility and interfaces:

- **FR-012**: The scan report MUST state whether a reorg happened, the first block that the wallet read again, and whether the wallet read again from the deployment block. The command-line wallet MUST show the same.
- **FR-013**: The wallet MUST open and scan a wallet store from before this feature. The cursor of the store is its first checkpoint, and FR-003 holds only for the blocks that the wallet reads after the update (constitution XI).
- **FR-014**: Each implementation of the chain reader MUST pass the same contract tests, and these tests MUST cover a reorg after the final block, a reorg of the final block, an RPC with no finalized block, and an RPC whose chain ends before the cursor (constitution VI).

### Changes to Existing Behaviour

- After a reorg, the wallet reads again from the newest checkpoint that the chain still has. Today it removes all chain events and reads again from the deployment block (spec 001, contracts/interfaces.md, Reorgs; research D9, Costs).
- The scan report states the first block that the wallet read again. Today it states only that a reorg made the wallet read again from the deployment block, and the command-line wallet prints that sentence.
- The chain reader of spec 001 reports the finalized block, tells whether the chain still has a block with a given hash, and gives the hash of each block whose events it gives. Its contract tests get the cases of FR-014.
- The `chain` part of the wallet store (spec 001, data-model.md) keeps the checkpoints and the final block. Spec 001 research D9 names checkpoints of final blocks as work for a later feature: this feature adds them.
- `CONTEXT.md` gets the terms reorg, checkpoint and final block.
- No other tested behaviour changes. The wallet still reads every event in whole block ranges. The reads of the home chain and the indexer stay as they are.

### Key Entities

- **Checkpoint**: a block number and the hash of that block, from a read of the wallet. The wallet keeps one for each block after its final block in which it read an event of the verifier, for the block before its cursor, and for its final block.
- **Final block**: the newest block that the wallet has read at or before the finalized block of the RPC, with its hash. The chain does not replace it. It never moves backward, and it is always a checkpoint.
- **Cursor**: the next block to read and the hash of the block before it (spec 001). The block before the cursor is the newest checkpoint.
- **Reorg**: a change of the chain that replaces one or more blocks that the wallet read.
- **Rewind**: the removal of the chain events after the newest checkpoint that the chain still has, and the read again from the block after it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In the tests, after each reorg, the resources, balances, transactions, intents, commitments and nullifiers of the wallet are the same as those of a wallet that restores from the same recovery phrase on the chain after the reorg.
- **SC-002**: In the tests, after a reorg after the final block, the wallet removes and reads again no event of a block that the chain still has.
- **SC-003**: The number of requests to the provider in the scan after a reorg of the newest block is the same for a test chain with 100 blocks before the final block and for a test chain with 10,000 blocks before the final block, with the same blocks after the final block.
- **SC-004**: In the tests with an RPC that reports a finalized block, the wallet keeps no checkpoint before its final block after each scan.
- **SC-005**: On a test chain of at least 10,000 blocks with an event in each block, the time of the scan after a reorg of the newest block is measured with and without this feature, and the plan reports both.

## Threat Model

Adversaries and what they control:

- The provider of the RPC of the settlement chain: it gives the events, the block hashes and the finalized block, and it sees the network address and the time of each request. It can give false answers, hold back blocks, or show a chain that is behind.
- A block producer, or the consensus of the chain: it can replace blocks after the finalized block. A fault of the consensus can replace a finalized block.

Guarantees:

- After each scan, the state of the wallet matches a full read of the chain that the RPC shows: the wallet keeps no event of a block that left that chain.
- The requests of a rewind show the provider no resource of the user: they name only blocks that each wallet with the same reads names (FR-005).
- A false finalized block, or a reorg of a finalized block, can only make the wallet read again from the deployment block (FR-004, FR-009). It cannot make the wallet keep an event of a block that left the chain.

Accepted risks:

- The wallet trusts the RPC for the events and the finalized block, as in spec 001 (research D9). The RPC can give false events, hold back events, or report a false finalized block to make the wallet read the chain again.
- The provider sees when the wallet checks blocks after a reorg, as it sees each read today.

Non-goals:

- A check of blocks or events against block headers or the consensus of the chain, for example with a light client.
- The reorgs of the home chain. The wallet reads all key events of each identity at each scan, with no cursor (spec 001).
- A display of whether a resource or a transaction is final.

## Assumptions

- The RPCs of the settlement chains report a finalized block. The Ethereum JSON-RPC specification defines the `finalized` block tag as a block that only a manual intervention of the community can replace, and answers as for an unknown block when it cannot resolve the tag ([execution-apis, BlockTag](https://github.com/ethereum/execution-apis/blob/main/src/schemas/block.yaml)).
- anvil reports a finalized block, so the end-to-end tests have one: anvil 1.10.1 with its default settings reported block 36 as finalized after 100 mined blocks (measured on 2026-12-16).
- Each action has a consumed resource, so each block with an event of the verifier gives the store at least one nullifier. The wallet keeps at most one checkpoint for each such block, and two more. So without a finalized block, the checkpoints grow slower than the chain events that the store keeps already.
- The users are developers and early users who run the stack, as in spec 001 and spec 002, so the spec uses the terms of `CONTEXT.md` and of spec 001.
- The idea comes from Zinder, the indexer of the Zcash Foundation: its block stream sends a rewind to the exact common ancestor, and a settled tip below which no block is replaced ([wallet data plane](https://zinder.zfnd.org/docs/architecture/wallet-data-plane.html), [ADR-0010](https://github.com/ZcashFoundation/zinder/blob/main/docs/adrs/0010-reorg-window-and-displaced-blocks.md)). This spec takes only the idea, not code.
- Out of scope: a reader of the chain through the indexer, a wallet birthday, and the reads of the home chain.

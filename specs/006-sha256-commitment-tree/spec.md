# Feature Specification: SHA-256 and the Growing-Depth Commitment Tree

**Feature Branch**: `heueristik/sha256-growing-tree`

**Created**: 2026-12-18

**Status**: Parked on 2026-12-18. The stack keeps Poseidon2 and the Merkle Mountain Belt until the prover switch of the roadmap (step 6), which takes up this spec. The reasons are in [research.md](research.md), D13.

**Input**: User description: "SHA-256 and the growing-depth commitment tree, step 1 of specs/jolt-roadmap.md: a protocol change that replaces Poseidon2 with SHA-256 in each hash of the resource machine that a proof or the AnomaVerifier computes (commitment, nullifier, nullifier key commitment, rcm, psi, nonce, the nullifier chain, kind, action tree, terms of intent_logic, public key hash of token_logic, and the commitment tree nodes), and replaces the Merkle Mountain Belt with the growing-depth Merkle tree of merkle-accumulators, as pa-evm does. The proof system stays UltraHonk with the Groth16 wrap; the Grumpkin delta and P-256 stay; the discovery encryption and the hash of the circuit keys of the step and root circuits stay Poseidon2. A new AnomaVerifier deployment with a migration path, measured gas of execute and of the append, and measured proving times on the reference device."

This spec is step 1 of [the plan to move all proofs to Jolt](../jolt-roadmap.md). It changes the resource format, the public inputs and the verifier contract, so it is a protocol change (constitution, Governance).

Terms used in this spec:

- **Statement hash**: a hash that a proof checks or that the AnomaVerifier computes, and whose value goes into a resource, a tag, a root or a public input. The list is in Key Entities.
- **Growing-depth tree**: a binary Merkle tree that adds leaves from left to right and adds one level each time it is full, so that its depth is the bit length of its leaf count: 1 leaf gives depth 1, and 2^32 − 1 leaves give depth 32. pa-evm uses a tree of this kind (`contracts/src/libs/MerkleTree.sol` of anoma/pa-evm at `701a468`), and the `merkle-accumulators` packages that anoma-local already uses have it for Solidity and Rust.
- **Maximum depth**: the largest depth of the commitment tree that the compliance proof accepts.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Use each flow of the stack with the new statement (Priority: P1)

A user wraps, transfers, splits and unwraps tokens, makes and settles intents, restores a wallet and rotates a key, as today. Under the new AnomaVerifier, each statement hash is SHA-256 and the commitment tree is the growing-depth tree. The user sees no other change.

**Why this priority**: The change is worth nothing if a flow breaks. Each flow that works today must work after the change.

**Independent Test**: Deploy the new AnomaVerifier on a local chain and run the slow tests of the crates, which run each flow end to end.

**Acceptance Scenarios**:

1. **Given** the new AnomaVerifier on a local chain, **When** each slow test of the crates runs, **Then** each one passes.
2. **Given** a token that a transaction created, **When** its owner spends it with a membership path to a historical root, **Then** the AnomaVerifier accepts the transaction.
3. **Given** a membership path to a root that the AnomaVerifier never had, **When** the owner submits the spend, **Then** the AnomaVerifier rejects it.
4. **Given** a resource whose commitment is not in the tree, **When** a user tries to prove its consumption with any path, **Then** no proof verifies.

---

### User Story 2 - Compute each statement hash the same way in each part (Priority: P1)

The Rust library, the circuits and the contract compute the same value for each statement hash and for each tree root. A reviewer checks this with fixed test values that each part must give.

**Why this priority**: A value that one part computes differently makes a resource that no one can spend, or a proof that the contract rejects.

**Independent Test**: Run the fast tests of the Rust library, the circuits and the contracts. Each part checks the same fixed values for each statement hash, each tree root and each membership path.

**Acceptance Scenarios**:

1. **Given** fixed inputs for each statement hash, **When** the Rust library and the circuits compute it, **Then** both give the fixed value of the test.
2. **Given** a list of commitments, **When** the contract and the Rust library append them, **Then** both give the same root after each append, also for random lists and lengths in a fuzz test.
3. **Given** a commitment and its membership path from the Rust library, **When** the compliance circuit checks the path, **Then** the root is the root of the contract, for each depth from 1 to the maximum depth.
4. **Given** two statement hashes of different domains, **When** both get the same inputs, **Then** they give different values.

---

### User Story 3 - Measure gas and proving time before and after (Priority: P1)

A maintainer runs the gas and proving-time benchmarks of the repository before and after the change, on the reference device, and records both tables in the research of this spec.

**Why this priority**: The constitution requires the gas of each change to the verifier (V) and the proving time of each change to a circuit (IV). The plan accepts more proving time for less gas, so both numbers decide whether the change is worth it.

**Independent Test**: Run the gas benchmark and the proving-time benchmark on the earlier commit and on this one, on the reference device.

**Acceptance Scenarios**:

1. **Given** the earlier commit and this one, **When** the maintainer runs the execution gas benchmark on each, **Then** the research shows the gas of each row before and after.
2. **Given** a tree of 2^20 commitments, **When** the benchmark appends one commitment, **Then** the research shows its gas.
3. **Given** the earlier commit and this one, **When** the maintainer runs the proving-time benchmark on the reference device, **Then** the research shows the median time and the peak memory of each proof before and after.
4. **Given** a compliance unit of 8 consumed persistent resources, each with a path at the maximum depth, **When** the maintainer proves it on the reference device, **Then** the research shows its time and peak memory.

---

### User Story 4 - Move from an earlier AnomaVerifier (Priority: P2)

A holder of tokens under an earlier AnomaVerifier moves them to the new one. The holder unwraps them under the earlier AnomaVerifier with the earlier wallet version, and wraps them under the new one with this version.

**Why this priority**: The constitution requires a migration path for a new deployment (XI). No AnomaVerifier holds resources outside tests (Assumptions), so the path is a procedure and not a mechanism.

**Independent Test**: On a local chain with both AnomaVerifiers, unwrap a token under the earlier one and wrap it under the new one, as the README describes.

**Acceptance Scenarios**:

1. **Given** a wallet store of the earlier version, **When** this version opens it, **Then** it opens, and the wallet shows no resource of the earlier AnomaVerifier as spendable under the new one.
2. **Given** a token under the earlier AnomaVerifier, **When** its holder follows the README, **Then** the holder has the same quantity of the same ERC-20 token under the new AnomaVerifier.

---

### Edge Cases

- **Empty tree**: the root of the tree with no commitments is a fixed value, and the contract adds it to the historical roots at deployment, as today.
- **Full tree**: an append that would make the depth larger than the maximum depth makes the contract revert, so that no transaction creates a resource that no proof can consume.
- **Depth of the root**: the depth of a membership path is the depth of the tree at the root that the path leads to, not the age of the resource. The root is a public input, so the depth shows nothing that the root does not show.
- **Second preimage**: a commitment must never read as an inner node of the tree. A node hash and a commitment have different domains (User Story 2, scenario 4).
- **The empty leaf**: an append of the empty leaf of the tree makes the contract revert, as the `merkle-accumulators` tree does. The empty leaf is a hash of its own domain, so no commitment equals it.
- **A value outside the field**: each statement hash gives a value below 2^253, so it is always a field element of the BN254 scalar field, as the action digest is today. The contract keeps its check that each leaf is in that field.
- **A path of the wrong length**: a path that is shorter or longer than the depth of its root does not lead to that root, because a commitment and a node hash have different domains, so a commitment cannot read as a node.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Each statement hash MUST be SHA-256 (FIPS 180-4) of its domain tag and its inputs, and MUST give the low 253 bits of the SHA-256 output as its value, the rule of the action digest and the application data hash today.
- **FR-002**: Each statement hash MUST keep its own domain tag, so that no two statement hashes give the same value for the same inputs.
- **FR-003**: The Rust library, the circuits and the contract (where it computes the hash) MUST give the same value for each statement hash, and tests MUST check fixed values in each part.
- **FR-004**: The commitment tree MUST be the growing-depth tree, with SHA-256 node hashes under FR-001 and FR-002.
- **FR-005**: The maximum depth MUST be 32. The compliance proof MUST accept a membership path of each depth from 1 to the maximum depth.
- **FR-006**: The contract MUST revert on an append that would make the leaf count 2^32 or more, which is a depth of 33 or more.
- **FR-007**: The contract MUST keep its events and its views: `CommitmentTreeRootAdded`, `commitmentCount`, `isCommitmentTreeRootHistorical` and `latestCommitmentTreeRoot`, with the same meaning. The indexer MUST work with no change.
- **FR-008**: The wallet MUST compute the root and the membership path of each commitment of the growing-depth tree from the commitments that it reads.
- **FR-009**: These hashes MUST stay Poseidon2: the shared key, the keystream and the ciphertext tag of the discovery encryption, the tags of the fee payload and of the intent payload, and the hash of the circuit keys of the step and root circuits.
- **FR-010**: The proof system, the Groth16 wrap, the Grumpkin delta and the P-256 signature of the token logic MUST NOT change.
- **FR-011**: The change MUST come with new circuit keys, a new Groth16 verifier and a new AnomaVerifier, and their creation code hashes MUST be in `contracts/creation-code-hashes.json`.
- **FR-012**: A wallet store of the earlier version MUST open in this version (constitution XI), and the wallet MUST NOT offer a resource of an earlier AnomaVerifier as an input of a transaction under the new one.
- **FR-013**: The README MUST describe the move of a token from an earlier AnomaVerifier to the new one: an unwrap under the earlier one with the earlier wallet version, then a wrap under the new one.
- **FR-014**: The gas snapshot of the contracts MUST report an append of one commitment to a tree of 2^20 commitments, and the research MUST record each row of the execution gas table and of the proving-time table on the earlier commit and on this one.
- **FR-015**: The proving-time benchmark MUST report a compliance unit of 8 consumed persistent resources with paths at the maximum depth.

### Changes to Existing Behaviour

- Every commitment, nullifier, nullifier key commitment, kind base, action tree root, terms hash and public key hash gets a new value. So the label ref and the value ref of each token change, and a token under the new AnomaVerifier is of another kind than the same token under an earlier one.
- The commitment tree is the growing-depth tree, not the Merkle Mountain Belt. A membership path has the depth of its root, at most 32 hashes, not 67.
- `CONTEXT.md`: the entries "Merkle Mountain Belt" and "Membership path" change, and the README row of `crates/arm` names the tree.
- The compliance, logic, step and root circuits, their keys, the Groth16 verifier and the AnomaVerifier change. The test deployment gets new addresses.
- There is one compliance circuit for each count of consumed and created resources, 36 instead of 8, and an action lists its consumed resources first (research D6).
- The AnomaVerifier gets `VERSION()`, and a wallet makes no proof for an AnomaVerifier of another major version (research D9).
- The leaf proofs take longer and need more memory (User Story 3). The plan accepts this until step 6 of the roadmap.

### Key Entities

- **Statement hash**: one domain tag and its inputs. The statement hashes and where each one runs:

| Domain | Value | Computed in |
|---|---|---|
| Commitment | the commitment of a resource | wallet, compliance proof |
| Nullifier | the nullifier of a resource | wallet, compliance proof |
| Nullifier key | the nullifier key commitment | wallet, compliance proof, logic proofs |
| Rcm, Psi | the randomness of a commitment and of a nullifier | wallet, compliance proof |
| Nonce, Nullifiers | the nonce of a created resource, from the consumed nullifiers | wallet, compliance proof |
| Kind | the x coordinate of the kind base | wallet, compliance proof |
| Action tree | the nodes of the tree of the tags of an action | wallet, step proof |
| Tree node | the nodes of the commitment tree | wallet, compliance proof, contract |
| Terms | the terms of an intent | wallet, intent logic proof |
| Public key | the hash of a P-256 key | wallet, token logic proof |

- **Commitment tree**: the growing-depth tree of all commitments of one AnomaVerifier, with its leaf count and the left sibling of each level.
- **Historical root**: a root that the contract had at some time, as today.
- **Membership path**: the siblings from a commitment to a historical root, one for each level of the tree at that root.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Each slow test of the crates passes against the new AnomaVerifier, and `just all-check` passes.
- **SC-002**: An append of one commitment to a tree of 2^20 commitments costs at most 50,000 gas. For scale: the belt with Poseidon2 costs 246,937 gas today, and the growing-depth tree with keccak256 costs 29,221 (merkle-accumulators v0.1.0, `contracts/snapshots/AppendGasBenchmark.json`).
- **SC-003**: No row of the execution gas table costs more gas than on the earlier commit.
- **SC-004**: The research records the median time and the peak memory of each leaf proof on the reference device, before and after, with the worst case of FR-015.
- **SC-005**: Each statement hash, each root and each membership path has the same fixed test value in the Rust library, the circuits and the contract.
- **SC-006**: A token moves from an earlier AnomaVerifier to the new one with the steps of the README, with no loss of quantity.

## Threat Model

Constitution X requires this section.

**Adversaries**:

- A user who tries to consume a resource that is not in the tree, or to consume one resource twice.
- A user who tries to make two resources with one commitment, or one resource with two nullifiers.
- An observer of the chain and of the intent pools who tries to link a nullifier to a commitment, or to learn a resource from its commitment.
- An attacker with a quantum computer, now or later.

**What each controls**: the inputs of its own proofs and transactions; it reads all public data. It does not control the hash function.

**Guarantees**:

- **Binding**: each guarantee that rests today on the collision resistance of Poseidon2 rests after the change on that of SHA-256 truncated to 253 bits. A generic collision search costs about 2^126.5 hash calls for a 253-bit output, and about 2^126.8 for a value of the BN254 scalar field, the output of Poseidon2 today. SHA-256 is a NIST standard with a much longer public analysis than Poseidon2. So the change does not weaken this guarantee (constitution X).
- **Hiding**: a commitment hides its resource behind `rcm`, and a nullifier behind the nullifier key and `psi`, as today. Both rest on SHA-256 as a random function instead of Poseidon2.
- **Tree**: a membership path proves that its commitment is a leaf of the tree at its root, by the collision resistance of the node hash. The domain tags keep a commitment from reading as an inner node.
- **Quantum attacker**: a hash keeps its guarantees against a quantum computer, with a lower security level (Grover's algorithm for preimages, and quantum collision search). This is the same for Poseidon2 and SHA-256. This change does not touch the curves (FR-010).

**Accepted risks**:

- The leaf proofs take longer and need more memory until the roadmap moves them to Jolt (User Story 3).
- The 253-bit truncation costs about 0.3 bits of generic collision resistance against a value of the BN254 scalar field.

**Non-goals**: the curves of the stack (BN254, Grumpkin, P-256), the discovery encryption, and the proof system. The roadmap handles them in later steps.

## Assumptions

- No AnomaVerifier holds resources outside tests. The committed Groth16 verifier is for tests only (README, Deployment). So the migration path is a procedure (User Story 4).
- The maximum depth 32 allows 2^32 − 1 (4,294,967,295) commitments for each AnomaVerifier.
- The `merkle-accumulators` packages at version 0.1.0, which anoma-local already uses, have the growing-depth tree for Solidity and Rust, with a node hash that a user of the package sets (`GrowingDepthMerkleTree.sol` and `growing_depth_tree.rs`).
- The EVM computes SHA-256 with its precompile at address `0x02`. Each settlement chain of anoma-local has this precompile, since it is part of the EVM from its start.
- The reference device is the Apple M5 Pro with 64 GB of memory (spec 001, research D13).
- Out of scope: the Jolt guest program of spec 005, which must prove this statement after this change (roadmap, step 0).

# Research: SHA-256 and the Growing-Depth Commitment Tree

Each decision gives its rationale, its costs and the options that it rejects (constitution, Governance).

## Measurements of the planning

All gate counts come from `bb gates` (bb 6.1.0, nargo 1.0.0) on a copy of `circuits/` at `ee8aaad`, on 2026-12-18. The copy "SHA-256" changes two things only: `arm::hash::hash` computes the statement hash of D1, and `MAX_PATH_LENGTH` is 32. The circuit-key hash stays Poseidon2 (D3). The copy keeps the belt's path code, which computes the same number of node hashes as a path of the growing-depth tree. The scratch circuits are outside the repository.

| Circuit | Gates now (Poseidon2, path 67) | Gates with SHA-256, path 32 |
|---|---|---|
| compliance_1 | 10,933 | 438,505 |
| compliance_2 | 18,357 | 874,371 |
| compliance_3 | 25,789 | 1,310,242 |
| compliance_4 | 33,224 | 1,746,117 |
| compliance_8 | 62,961 | 3,489,610 |
| token_logic | 52,416 | 135,999 |
| intent_logic | 4,182 | 138,164 |
| first_step_8 | 6,928,297 | 6,986,538 |
| next_step_8 | 7,672,421 | 7,730,660 |
| root | 691,119 | 691,119 |

A compliance circuit of SHA-256 with a fixed pattern of consumed and created resources (D6). Each slot gets its flag as a constant, so the compiler keeps one branch of each slot:

| Unit (consumed, created) | Flow | Gates, today's circuit of that size | Gates, split circuit |
|---|---|---|---|
| 1, 1 | transfer, unwrap | 874,371 | 445,964 |
| 1, 2 | transfer with change | 1,310,242 | 494,934 |
| 1, 3 | split into three | 1,746,117 | 543,906 |
| 2, 2 | | 1,746,117 | 888,370 |
| 4, 4 | | 3,489,610 | 1,773,181 |
| 8, 0 | worst case (FR-015) | 3,489,610 | 3,150,605 |

The depth of the path, with SHA-256:

| Circuit | Depth 16 | Depth 24 | Depth 32 |
|---|---|---|---|
| compliance_1 | 295,413 | 366,959 | 438,505 |
| compliance_2 | 588,187 | 731,279 | 874,371 |
| compliance_8 | 2,344,874 | 2,917,242 | 3,489,610 |

From these tables: one level of the path costs 8,943 gates in each slot that can be consumed. A slot that can be consumed costs about 394,000 gates (pattern 8, 0), and of these the path of 32 levels is about 286,000. A slot that can only be created costs about 49,000 gates.

Proving time on the reference device, for the scratch path circuits of the hash benchmark (`bb prove --write_vk`, target `noir-recursive`, median of 3 runs):

| Circuit | Gates | Time | Peak memory |
|---|---|---|---|
| 1 path of 32 SHA-256 nodes (two compressions each) | 508,887 | 1.21 s | 927 MB |
| 1 path of 67 SHA-256 nodes | 1,062,412 | 2.40 s | 2,134 MB |
| 8 paths of 32 SHA-256 nodes | 4,051,601 | 8.65 s | 6,757 MB |

These runs give 2.1 to 2.4 µs and 1.7 to 2.1 KB for each gate. The planning uses this ratio only to estimate the order of a proving time. User Story 3 measures the real circuits. An estimate in this research always says "estimate".

## D1. The encoding of a statement hash

**Decision**: A statement hash is SHA-256 (FIPS 180-4) of one domain byte, then each input as 32 big-endian bytes. Its value is the low 253 bits of the 32-byte output, read big-endian. This is the rule of `low_253_bits` in `crates/arm/src/field.rs` and `circuits/crates/arm/src/digest.nr`.

**Rationale**:

- Each domain has a fixed number of inputs, so the byte string of a domain has one length, and one byte string comes from one list of inputs.
- A value below 2^253 is a BN254 scalar field element, so it fits a public input of UltraHonk, a leaf of the tree, and an x coordinate on Grumpkin.
- One domain byte instead of 32 saves one SHA-256 block for an odd number of inputs. A message of L bytes takes ceil((L + 9) / 64) blocks. The nullifier key commitment takes 33 bytes and one block, not 64 bytes and two. The kind takes 97 bytes and two blocks, not 128 and three.

| Domain | Inputs | Bytes | Blocks |
|---|---|---|---|
| Commitment | 8 | 257 | 5 |
| Nullifier, Public key | 4 | 129 | 3 |
| Nullifier key | 1 | 33 | 1 |
| Rcm, Psi, Nonce, Nullifiers, Action tree, Tree node | 2 | 65 | 2 |
| Kind | 3 | 97 | 2 |
| Terms | 6 | 193 | 4 |
| Empty leaf | 0 | 1 | 1 |

**Costs**: 253 bits give about 2^126.5 hash calls for a generic collision search, against about 2^126.8 for a value of the BN254 scalar field today (spec, Threat Model).

**Alternatives**:

- A 32-byte domain tag: rejected. It costs one more block for each odd number of inputs.
- The bare SHA-256 compression with a domain-specific start value: rejected. It halves the blocks of a node hash, but the EVM computes only the full SHA-256, at address `0x02`. A compression in Solidity costs much more gas than the precompile.
- The full 256-bit output as two field elements: rejected. It doubles the public inputs and the leaves, and the contract keeps one field element for each leaf.

## D2. The domains

**Decision**: The statement hashes keep the domain numbers of today. The domain 9 is renamed from "belt node" (`MMB_NODE`, `BeltNode`) to "tree node" (`TREE_NODE`, `TreeNode`). A new domain 19, "empty leaf", gives the empty leaf of the tree (D4). The Rust library has two domain types: `Domain` for the statement hashes and `Poseidon2Domain` for the hashes of D3. Each number has one meaning in both types.

**Rationale**: Two types make it impossible to hash a statement with Poseidon2, or a discovery key with SHA-256. Unique numbers keep a value of one domain from ever matching a value of another, also across the two hash functions.

**Alternatives**: One enum with a hash function per value: rejected. The hash function would be a runtime choice, and a call with the wrong domain would compile.

## D3. The hashes that stay Poseidon2

**Decision**: These hashes stay Poseidon2:

- The shared key, the keystream and the ciphertext tag of the discovery encryption (domains 12, 13 and 14). Only Rust computes them (`crates/discovery/src/encryption.rs`).
- The hash of the circuit keys (domain 16), in the step and root circuits and in `crates/prover`.
- The tags of the fee payload and of the intent payload (domains 17 and 18). Only Rust computes them, and no proof or contract does (`crates/arm/src/hash.rs`).

**Rationale**:

- No proof of the device and no contract computes these hashes, so SHA-256 gains nothing for the gas or for Jolt.
- The discovery encryption and the payloads are formats that other versions read (constitution XI). A change needs its own version, and the roadmap replaces the encryption later ("Not in this plan").
- The circuit-key hash runs in the step and root circuits, which do not take witness data. Step 6 of the roadmap replaces these circuits.

**Costs**: The stack keeps two hash functions until step 6 of the roadmap.

**Alternatives**: SHA-256 for the circuit-key hash: rejected. It hashes 52 key hashes in each step circuit (D6), about 1,700 bytes and 27 blocks of SHA-256, for no gain.

The spec's FR-009 did not list the payload tags. The planning adds them.

## D4. The commitment tree

**Decision**: The contract and the wallet use `GrowingDepthMerkleTree` of `merkle-accumulators` 0.1.0, which the repository already pins for Solidity (`contracts/dependencies/merkle-accumulators-0.1.0`) and Rust (`crates/arm`). Both sides set the same four hooks:

- The node hash: the statement hash of the domain "tree node" (D1).
- The empty leaf: the statement hash of the domain "empty leaf" with no inputs. The library requires a value that no application uses as a leaf and that is not zero.
- The table of empty subtree roots: 33 values, for the levels 0 to 32, as a constant in the code of the contract. The library says that a table saves gas for an expensive node hash. A test checks the table against the Rust library.
- The leaf check: the contract keeps `LeafNotInField` for a leaf at or above the BN254 prime, and adds the full tree of D5.

**Rationale**:

- One library on both sides lets a differential test compare each root (FR-003).
- A commitment is a statement hash of the domain "commitment", and a node and the empty leaf have other domains. So no commitment reads as a node or as the empty leaf, unless SHA-256 has a collision (spec, Edge Cases). The library's warning about leaves that are the hash of 64 bytes does not apply: its default node hash has no domain byte.
- The root of the empty tree is the empty leaf, not zero. A created resource carries the root zero (`circuits/crates/compliance`), so zero stays a value that no tree has.

**Costs**: The append computes the root of each new tree: one node hash for each level of the depth, and the tree adds about one stored subtree root for each leaf.

**Alternatives**:

- The Merkle Mountain Belt with SHA-256: rejected. Its path has up to 2 × 32 + 3 = 67 nodes (`circuits/crates/arm/src/mmb.nr`), more than twice the 32 of the tree, and with SHA-256 each node costs 8,943 gates (Measurements). The belt saves gas only for an expensive node hash, which the precompile is not.
- A tree of a fixed depth of 32: rejected. Each append hashes 32 levels at any size of the tree.

## D5. The maximum depth

**Decision**: The maximum depth is 32, so the tree holds 2^32 − 1 commitments (spec, FR-005). The contract reverts with `CommitmentTreeFull` on an append that would make 2^32 or more leaves.

**Rationale**: A full tree forces a new deployment and the move of each resource (constitution XI). Each level costs 8,943 gates in each slot that can be consumed. So the depth 24 would save 71,544 gates of each such slot, about 16% of a transfer (pattern 1, 1), and would hold only 16,777,215 commitments. With Jolt (roadmap, step 6), the cost follows the depth of the root and not the maximum.

**Alternatives**:

- Depth 24: rejected for the capacity.
- Compliance circuits for ranges of depth, for example up to 20, 26 and 32: rejected for now. The root is public, so the range shows nothing new. But each range multiplies the 36 compliance circuits of D6. A later change can add them if the measurements of User Story 3 ask for them.

## D6. Compliance circuits by the number of consumed resources

**Decision**: The compliance circuits are `compliance_<consumed>_<created>`, one for each count of consumed resources from 1 to 8 and created resources from 0 to 8 − consumed. That is 36 circuits instead of 8. In `compliance_<c>_<k>`, the slots 0 to c − 1 are consumed and the slots c to c + k − 1 are created, and the circuit checks each flag `is_consumed` of its public input against this pattern. An action lists its consumed resources first, each group in the order of the caller. The step circuit of an action of n resources counts the consumed flags of the public input and checks the compliance key hash for that count.

**Rationale**:

- In today's circuit, each slot computes the checks of a consumed and of a created resource, because a Noir `if` on an input constrains both branches. With SHA-256 the consumed branch costs about 394,000 gates. A split circuit computes it only for the consumed slots. The compliance proof of a transfer with change shrinks from 1,310,242 gates to 494,934 (Measurements).
- The contract must know which tags are nullifiers and which are commitments, so the flags `is_consumed` are public today. The pattern and the order show nothing that the public input does not show.
- The order is free: today the caller of `Action::new` (`crates/prover/src/action.rs`) gives the order, and the nonces of the created resources follow their order among the created ones. A stable sort keeps that order.

**Costs**: 36 compliance circuits and keys instead of 8. The circuit-key hash covers 52 key hashes instead of 24. `just circuits-variants` generates the circuits, so the work is in the generator, the step circuit, the root keys and `crates/prover`.

**Alternatives**:

- One circuit for each size, as today: rejected. It costs 2 to 3.2 times the gates of the split circuit for the common flows.
- A split by ephemeral and persistent resources: rejected. It would show which consumed resources are ephemeral, for example a wrap or an intent, which no one sees today.
- A separate proof for each membership path: rejected. Each extra proof adds a recursive check to the step circuit. For scale: the root circuit, which checks one proof, has 691,119 gates.

## D7. The leaf proofs and their cost

**Decision**: The plan accepts the cost of the Measurements: the compliance proof of a transfer grows from 18,357 to 445,964 gates with D6, the token logic from 52,416 to 135,999, and the intent logic from 4,182 to 138,164. The step circuits grow by about 58,000 gates for the action tree. The root circuit does not change.

**Rationale**: The roadmap accepts more proving time for less gas and for a hash that Jolt proves fast (roadmap, step 1). An estimate from the ratio of the Measurements: the compliance proof of a transfer takes about 1.0 s, the worst case (8, 0) about 7 s and 5 to 6.5 GB on the reference device. User Story 3 measures the real numbers.

**Costs**: An action that consumes many resources needs much memory. A wallet can split such a consumption into more actions of one transaction, because only the transaction must balance. This plan does not change the selection of resources.

## D8. The gas of the append

**Decision**: A Foundry test puts a tree of 2^20 leaves into storage with `vm.store`, appends one commitment and records the gas in the gas snapshot of the contracts. `just contracts-gas-snapshot` covers `CommitmentTree` from now on. `just crates-execution-gas` reports each flow before and after.

**Rationale**: The growing-depth tree stores only its leaf count and one subtree root for each level, so a test can set the state of a large tree without 2^20 appends. The benchmark of merkle-accumulators uses 2^20 leaves, so the numbers compare. The spec's FR-014 asked the execution gas benchmark of the crates for the append. The planning moves that row to the gas snapshot of the contracts, which measures the contract alone.

**Costs**: The test depends on the storage layout of the library at 0.1.0. A change of the pin must update it.

**Alternatives**: 2^20 real appends on anvil: rejected for the time.

## D9. The version of the AnomaVerifier

**Decision**: The AnomaVerifier gets `VERSION()`, which returns `"2.0.0"`, as `P256Account` does. The wallet reads it before it proves a transaction. If the call fails or gives another major version, the wallet refuses to prove and names the move of the README. The store does not change.

**Rationale**:

- Constitution XI requires a version for each interface that more than one version reads. A wallet store holds the AnomaVerifier that it got at its creation, so a store of the earlier version names the earlier AnomaVerifier.
- A wallet of this version computes SHA-256 statement hashes, and the earlier AnomaVerifier checks proofs of Poseidon2 hashes. Without the check, the wallet would make proofs that the earlier AnomaVerifier rejects.
- No public chain has an AnomaVerifier (`DEPLOYMENTS` in `crates/bindings/src/deployments.rs` is empty), and the committed Groth16 verifier is for tests only (README, Deployment). So no resource on chain must move, as in spec 001 (research, "needs no migration"). The move of the README is the path for any test deployment.

**Alternatives**:

- A statement version in the store: rejected. The store would need a migration, and the AnomaVerifier is the party that decides which proofs it accepts.
- A check of the runtime code hash: rejected. A deployment with other constructor arguments has the same statement but can have another code.

## D10. Fixed test values

**Decision**: A Rust test prints and checks one fixed value for each statement hash, the empty leaf, the table of empty subtree roots, the root after 1, 2, 3 and 5 appends, and one membership path at each depth from 1 to 4. The Noir tests and the Solidity tests check the same values as constants. This is the pattern of `node_hash_matches_the_commitment_tree_contract` and `kind_base_accepts_the_witness_of_the_rust_library`. The differential fuzz test `contracts/test/CommitmentTree.differential.t.sol` compares the contract and the Rust tree through FFI. The FFI crate `crates/belt-ffi` becomes `crates/tree-ffi`.

**Rationale**: SC-005 requires the same values in the three parts. Fixed values find a difference in the encoding of D1. The fuzz test finds a difference in the tree for each length.

## D11. The order of the work

**Decision**: One branch, in this order:

1. Rust: the statement hash, the two domain types, the tree, and the fixed values (D1, D2, D3, D4, D10).
2. Noir: the statement hash, the path of the tree, and the split compliance circuits with their generator, step circuits and root keys (D5, D6).
3. Solidity: the tree hooks, the full-tree check, `VERSION()` and the gas test (D4, D5, D8, D9).
4. The prover and the wallet: the resource order, the tree, the compliance circuit names, and the version check (D6, D9).
5. The keys, the Groth16 verifier, the code hashes and the test deployment (FR-011).
6. The measurements of User Story 3, recorded in this research.
7. `CONTEXT.md`, the README and the roadmap.

**Rationale**: Each step builds on the values of the step before it. The tests of the crates pass only when all parts agree, so the change lands as one pull request with one commit for each change.

## D12. The method of the measurement

**Decision**: The baseline is `next` at `d779a51`, the base of this branch. On the reference device (spec 001, research D13), the maintainer runs `just crates-prove-times`, `just crates-execution-gas` and `just contracts-gas-snapshot` on the baseline and on this branch, and records both tables in this research, with the date and the commit. `crates/integration-test/benches/prove_times.rs` gets the worst case of FR-015: an action of 8 consumed persistent resources, each with a path at the depth 32.

**Rationale**: The constitution requires the proving time of each circuit change (IV) and the gas of each verifier change (V), each with a source.

## D13. Park the change until the prover switch

**Decision**: The stack keeps Poseidon2 and the Merkle Mountain Belt until the prover switch (roadmap, step 6). The new statement hashes and the new tree come with the Jolt guest programs, in one protocol change.

**Rationale**:

- The right hash depends on the proof system. Poseidon2 costs few gates in UltraHonk, and SHA-256 has inlines in Jolt. With SHA-256 under UltraHonk, the compliance proof of a transfer grows from 18,357 to 445,964 gates even with D6, and the token logic from 52,416 to 135,999 (Measurements).
- Step 6 replaces the Noir circuits with Rust guest programs. The SHA-256 code in Noir, the 36 compliance circuits of D6 and the key selection of the step circuits exist only for UltraHonk.
- The gas gain has no user yet. No public chain has an AnomaVerifier (D9), so no one pays the gas of an append today.
- The tree cannot change alone. With Poseidon2 nodes, an append to the growing-depth tree costs 783,747 gas, against 174,480 to 246,937 for the belt (merkle-accumulators v0.1.0, `contracts/snapshots/AppendGasBenchmark.json`). The gas gain needs a node hash that is cheap on the EVM, and that node hash is the path that costs about 286,000 gates in each consumed slot.
- The prover switch needs a new AnomaVerifier anyway, so the hash change needs no migration of its own.

**What stays valid for the prover switch**: D1 (the encoding), D2 (the domains), D3 (the hashes that stay Poseidon2, to check again then), D4 (the tree and its hooks), D5 (the maximum depth), D8 (the gas test), D9 (the version), D10 (the fixed values) and the Measurements. A guest program in Rust can use the statement hash of `crates/arm` directly.

**What does not apply under Jolt**: D6 and D7. A guest program computes the path only for a consumed persistent resource, so it needs no split by consumed count. The proving times of D7 are those of UltraHonk.

**Costs**: Until the prover switch, an append costs the gas of the belt with Poseidon2, and the Jolt guest of spec 005 proves a statement that the stack does not use yet.

**Alternatives**:

- The change now, as planned: rejected for the reasons above.
- The growing-depth tree with Poseidon2 nodes now: rejected. It costs more gas than the belt.
- SHA-256 for the tree nodes only, Poseidon2 for the other hashes: rejected. The path is about 286,000 of the about 394,000 gates of a consumed slot, so this keeps most of the cost of the proof.

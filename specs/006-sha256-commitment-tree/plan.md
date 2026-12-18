# Implementation Plan: SHA-256 and the Growing-Depth Commitment Tree

**Branch**: `heueristik/sha256-growing-tree` | **Date**: 2026-12-18 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/006-sha256-commitment-tree/spec.md`

## Summary

This plan is parked (research D13). The prover switch of the roadmap takes it up. Then the decisions D6 and D7, which apply only to UltraHonk, no longer apply.


The feature replaces Poseidon2 with SHA-256 in each statement hash, and the Merkle Mountain Belt with the growing-depth Merkle tree of `merkle-accumulators`. It is step 1 of [the plan to move all proofs to Jolt](../jolt-roadmap.md). The proof system, the Grumpkin delta and P-256 do not change.

The design in short (each decision is in [research.md](research.md)):

- A statement hash is SHA-256 of one domain byte and its inputs as 32-byte words, cut to the low 253 bits, the rule of the action digest today (D1). The domains keep their numbers. Rust gets two domain types, so that no call can pick the wrong hash function (D2).
- The discovery encryption, the payload tags and the circuit-key hash stay Poseidon2: no proof of the device and no contract computes them (D3).
- The contract and the wallet use `GrowingDepthMerkleTree` of `merkle-accumulators` 0.1.0, with a SHA-256 node hash, a SHA-256 empty leaf and a table of 33 empty subtree roots (D4). The maximum depth is 32, and one depth serves all circuits (D5).
- The compliance circuits split by the number of consumed and created resources: 36 circuits instead of 8. A created slot then has no path. This cuts the compliance proof of a transfer from 874,371 to 445,964 gates, and of a transfer with change from 1,310,242 to 494,934 (D6, measured).
- The AnomaVerifier gets `VERSION()`. A wallet refuses to prove for an AnomaVerifier of another major version, and the README describes the move of a token (D9).

The measurements of the planning show the cost: the leaf proofs grow from tens of thousands of gates to hundreds of thousands (research, Measurements). The roadmap accepts this until the prover switch (step 6).

## Technical Context

**Language/Version**: Noir with nargo 1.0.0 and bb 6.1.0, Rust edition 2024, Solidity 0.8.38 for the EVM version Osaka. The Go code of `crates/groth16-wrap` does not change; it gets new keys.

**Primary Dependencies**: `noir-lang/sha256` v0.3.0 and `sha2`, which the circuits and `crates/arm` already use for the action digest. `merkle-accumulators` 0.1.0, which the contracts and `crates/arm` already pin. The SHA-256 precompile at address `0x02`. `CommitmentTree` no longer uses `Poseidon2T4` of `privacy-boost-protocol`. The tests of the contracts still use it until they change, and then the remapping goes.

**Storage**: The wallet store does not change (D9). The contract stores the leaf count and one subtree root for each level instead of the belt.

**Testing**: `cargo test` with fixed values for each statement hash (D10). `nargo test` with the same values. `forge test`: unit tests, the differential fuzz test against `crates/tree-ffi`, and a gas test (D8). The slow tests of the crates for each flow.

**Target Platform**: The user's device for the leaf proofs (reference device: the Apple M5 Pro with 64 GB). EVM chains with the precompiles of Osaka.

**Project Type**: A protocol change across the circuits, the library, the contract, the prover and the wallet.

**Performance Goals**: An append to a tree of 2^20 leaves costs at most 50,000 gas (SC-002). No flow costs more gas than on `next` (SC-003).

**Constraints**: The compliance proof of a transfer has 445,964 gates, an estimate of about 1.0 s on the reference device. The worst case (8 consumed, 0 created) has 3,150,605 gates, an estimate of about 7 s and 5 to 6.5 GB (research D7). User Story 3 measures the real numbers.

**Scale/Scope**: 2^32 − 1 commitments for each AnomaVerifier. 36 compliance circuits and 52 key hashes. 26 Rust files mention the belt today.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Check | Result |
| --- | --- | --- |
| I. Permissionless | No service, no key, no operator. | Pass |
| II. Composability | All applications still share one verifier, one commitment tree and one nullifier set. An action lists its consumed resources first, which any builder can do (D6). | Pass |
| III. Information flow | Each value that becomes public was public before: the flags `is_consumed`, and so the pattern of D6, and the root, which shows the depth of a path (D5). The split by ephemeral resources is rejected because it would show which resources are ephemeral (D6). | Pass |
| IV. Client-side proving | The device makes each proof with witness data, as before. Research D12 measures each proof before and after on the reference device. | Pass |
| V. Verification | A new immutable deployment. Research D8 and D12 measure the gas of the append and of each flow. | Pass |
| VI. Interfaces | [contracts/statement-hash.md](contracts/statement-hash.md), [contracts/commitment-tree.md](contracts/commitment-tree.md) and [contracts/compliance-circuits.md](contracts/compliance-circuits.md). The trait `CircuitProver` does not change. | Pass |
| VII. Simplicity | Two hash functions stay, one for each concern (D3). The 36 compliance circuits are one mechanism, generated as today, with more variants (D6). | Pass, with Complexity Tracking |
| VIII. Legibility | `CONTEXT.md` gets the terms "statement hash", "growing-depth tree" and "empty leaf", and loses "Merkle Mountain Belt". The README describes the move of a token (FR-013). | Pass |
| IX. Tests | Fixed values in each part, a differential fuzz test of the tree, a gas test, and the slow tests of each flow (D10). | Pass |
| X. Security | The spec has the threat model. SHA-256 is a reviewed primitive, and the libraries are those that the stack already uses. The construction of D1 is the rule of the action digest, and its rationale is in D1. No guarantee gets weaker (spec, Threat Model). | Pass |
| XI. Compatibility | The AnomaVerifier gets a version (D9). No public chain has an AnomaVerifier, so no resource on chain must move. The README describes the move for a test deployment (D9). | Pass |
| Governance | A protocol change with its own spec and a new deployment. Each number names its measurement. Each decision is in research.md with its costs and the rejected options. | Pass |

Re-check after Phase 1: the data model and the contracts add `VERSION()`, `CommitmentTreeFull` and the circuit names, each from a decision. No MUST is broken. The result stays the same.

## Project Structure

### Documentation (this feature)

```text
specs/006-sha256-commitment-tree/
├── spec.md
├── plan.md               # this file
├── research.md           # D1 to D12 and the measurements of the planning
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── statement-hash.md
│   ├── commitment-tree.md
│   └── compliance-circuits.md
├── checklists/
│   └── requirements.md
└── tasks.md              # by /speckit-tasks, not by this command
```

### Source Code (repository root)

```text
crates/
├── arm/src/hash.rs            # statement hash (SHA-256), Domain, Poseidon2Domain
├── arm/src/belt.rs            # becomes tree.rs: the SHA-256 node hasher and the tree
├── arm/tests/statement_hash.rs
├── belt-ffi/                  # becomes tree-ffi/
├── discovery/src/encryption.rs  # calls the Poseidon2 hash by its new name
├── intent/src/                # payload tags: the Poseidon2 hash by its new name
├── prover/src/action.rs       # resource order, compliance_circuit(consumed, created)
├── prover/src/transaction.rs  # 52 circuit keys
├── prover/src/inputs.rs       # the path of 32
├── wallet/src/                # the tree, the version check
└── integration-test/benches/  # the worst case of FR-015
circuits/
├── crates/arm/src/hash.nr     # statement hash, poseidon2_hash
├── crates/arm/src/mmb.nr      # becomes tree.nr: the path of 32
├── crates/compliance/         # the pattern check of D6
├── crates/step/, crates/root/ # key selection by consumed count, 52 keys
└── variants/                  # 36 compliance circuits, generated
contracts/
├── src/CommitmentTree.sol     # GrowingDepthMerkleTree with SHA-256 hooks
├── src/AnomaVerifier.sol      # VERSION(), the append
├── src/interfaces/IAnomaVerifier.sol
├── src/Groth16Verifier.sol    # regenerated
├── creation-code-hashes.json
└── test/                      # unit, differential, gas
justfile                       # tree-ffi, the gas snapshot of CommitmentTree
CONTEXT.md, README.md
```

**Structure Decision**: No new crate, folder or workspace. `crates/belt-ffi` is renamed to `crates/tree-ffi`, and the files of the belt are renamed to name the tree.

## Complexity Tracking

| Departure | Why Needed | Simpler Alternative Rejected Because |
| --- | --- | --- |
| 36 compliance circuits instead of 8 (D6). | With SHA-256 the consumed branch of a slot costs about 394,000 gates, and today each slot computes it. The split gives 2 to 3.2 times fewer gates for the common flows. | One circuit for each size: 874,371 instead of 445,964 gates for a transfer, measured. |
| Two hash functions in the stack (D3). | The statement hashes need SHA-256 for the gas and for Jolt. The discovery encryption and the payloads are formats that need their own version to change. | SHA-256 everywhere: a format change of the discovery encryption with no gain, before the roadmap replaces that encryption. |

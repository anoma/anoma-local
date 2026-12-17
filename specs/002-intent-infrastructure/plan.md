# Implementation Plan: Intent Infrastructure

**Branch**: `heueristik/intent-infrastructure-spec` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/002-intent-infrastructure/spec.md`

## Summary

The feature makes the intent pools and the solvers of the stack ready for users and operators. A wallet puts intents and partial transactions that leave a fee in any number of pools, for chosen solvers or open to each party. A solver service reads the pools, fills what balances, takes its surplus and its fees for an identity of spec 001, proves and submits the transaction, and pays the gas. Solvers announce themselves in the pools, and wallets check each announcement against the key state of the solver identity.

The design in short (each decision is in [research.md](research.md)):

- One pool interface carries submissions and solver announcements. A submission is the proved actions, with a version, and its payloads are in the app data, where the proofs bind them (D2, D3).
- The intent payload gets a tag, a version and an optional explicit fee. The fee payload stays as spec 001 defines it (D1, D4).
- An open submission encrypts its payload to the key pair whose secret key is 1, so each party reads it with the same code (D5).
- The solver service runs one round for each new block of the settlement chain, which can be a chain cheaper than Ethereum mainnet. It reads the chain with the wallet of its identity, checks the nullifiers again after the proofs, and keeps no state of filled submissions (D6, D7).
- An announcement names the identity of the solver and its gas address. The owner key of the identity and the gas address sign one EIP-712 digest (D8).
- The wallet keeps a record of each submission, sends it again only with a dedicated command, and shows for each chosen solver what it settled (D9, D10).
- The payloads for solvers use the deletion criterion `Immediately`, so the verifier emits no event for them (D11).

## Technical Context

**Language/Version**: Rust stable, edition 2024. Solidity and Noir do not change (FR-023).

**Primary Dependencies**:

- In the workspace already: `alloy` 2.6.1 (with `sol!` EIP-712 structs and the local signers), `nostr` 0.45.7, `nostr-sdk` 0.45.6, `blossom-rs` 0.6.1, `cp_sat` 0.4.1, `p256` 0.14.0, `tokio` 1.54.1, `serde_json`, `thiserror`, `anyhow`.
- From spec 001: `anoma-wallet` and `clap`. The user allowed their download on 2026-11-30.
- New: none.

**Storage**: the wallet store of spec 001 for the user and for the solver, with a new `submissions` table (D9). Pools keep their data on their transport: Nostr relays and a Blossom server for the first pool.

**Testing**: `cargo test` for unit tests and the contract tests of each interface. The contract tests of `IntentPool` run on `MemoryIntentPool` and on `NostrIntentPool` with a local relay and a local Blossom server, as `crates/nostr-intent-pool/tests` does today. The end-to-end tests run behind `slow-tests` on anvil, with the real prover and the Groth16 wrap.

**Target Platform**: arm64 macOS and Linux, as in spec 001. The solver needs about 8 GB of memory for the wrap setup (`README.md`, Checks). The settlement chain is any EVM chain on which the AnomaVerifier is deployed, usually one with lower fees than Ethereum mainnet, such as a rollup; the home chain of the identities stays Ethereum (001 D14). The contracts compile for the Osaka EVM (`contracts/foundry.toml`), so a settlement chain must support that version, which is a matter of the deployment, not of this feature.

**Project Type**: Rust libraries, a service binary `anoma-solver`, and new commands of the command-line wallet of spec 001.

**Performance Goals**: no target. SC-008 measures the time and the bytes to read and check 10, 100 and 1,000 submissions. SC-009 measures the gas and the calldata bytes of 2 and 8 submissions, because a rollup also charges for the data that it posts to Ethereum (D12).

**Constraints**: no change to the resource format, the circuits, the public inputs or the verifier (FR-023); each payload, submission and announcement has a version (FR-011); no secret in a log or an error (constitution X); no pool and no solver holds an administrator key (FR-022).

**Scale/Scope**: any number of pools, solvers and submissions. Each solver limits what it reads with `--max-submission-bytes` and `--max-submissions` (D6), and how long CP-SAT searches for the choice of a round with `--matcher-time-limit` (D15). One settlement chain for each deployment (spec 001).

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Check | Result |
| --- | --- | --- |
| I. Permissionless | Any party runs a pool (`NostrIntentPool` on any relays) or a solver (`anoma-solver`). A wallet changes pools and solvers with its options only. No component has an administrator key. Announcements need no registry (D8). | Pass |
| II. Composability | The pool lifetime is a rule of the pool, not of the protocol. A submission stays fillable until its resources are spent, and the wallet sends it again with a command (D9). Open submissions compose with any solver (D5). | Pass |
| III. Information flow | Only the chosen solvers read a payload; an open submission is the creator's choice, after a warning (D10). The pool sees only the actions, which the chain shows later. Each submission has a new pool key, and the withdrawal token is a per-submission secret (D2). The wallet resolves every announced solver, so the home-chain provider does not learn the user's choice (D8). The solver records stay on the device (D9). The payloads stay in the transaction input on chain: this plan added that accepted risk to the spec (D11). Network: the wallet and the solver talk only to the pools and RPCs that their operators choose. | Pass |
| IV. Client-side proving | The device proves each action that consumes or creates a resource of the user. The solver proves the fills from what the payload gives by design (FR-008, FR-015): the intent, its nullifier key and the terms, which are no key and no resource of the creator. It proves its own surplus and fees on its own machine, and the step, root and wrap proofs, whose inputs are proofs. No circuit changes. | Pass |
| V. Verification | The verifier does not change. SC-009 measures the gas of the transactions of the solver (D12). | Pass |
| VI. Interfaces | `IntentPool` changes and `TransactionSubmitter` is new ([contracts/interfaces.md](contracts/interfaces.md)). The solver uses `ChainReader` and `WalletStore` of spec 001. Each implementation passes the same contract tests (001 D15). | Pass |
| VII. Simplicity | One pool interface for submissions and announcements (D2), one encryption for chosen and open payloads (D5), one chain reader for wallets and solvers (D6), one key management for users and solvers (D7). No protocol change. | Pass |
| VIII. Legibility | `CONTEXT.md` gets the terms of the spec, and the code follows them (D13). | Pass |
| IX. Tests | Unit tests for each behaviour and error path, contract tests for each interface, and end-to-end tests for each user story ([quickstart.md](quickstart.md)). | Pass |
| X. Security | The spec has the threat model. The primitives are reviewed: ECDSA on P-256 and secp256k1, EIP-712, and the ECIES on Grumpkin that exists. The open key pair is a public key by design, not a new construction (D5). The withdrawal token and the gas key are secrets: their types redact `Debug` and zeroize on drop. | Pass, with one entry in Complexity Tracking |
| XI. Compatibility | Versions for the submission blob, the intent payload, the announcement and the Nostr events (D3, D4, D8). The fee payload keeps version 1 (D1). No deployment holds a payload or a blob without a version, so no reader needs them. | Pass |
| Scope | One settlement chain. The announcement names it, and a wallet rejects an announcement of another deployment (D8). | Pass |
| Governance | The changes of tested behaviour are in the spec: the trait of the pool, the payload, the solver service. This plan added to the spec that the payloads for solvers no longer appear in the events of the verifier (D11), and that the wallet takes more than one pool and solver. | Pass |

Re-check after Phase 1: the data model and the contracts add no mechanism and no MUST violation. The result stays the same.

## Project Structure

### Documentation (this feature)

```text
specs/002-intent-infrastructure/
├── plan.md              # This file
├── research.md          # D1 to D14
├── data-model.md        # Entities, states and validation rules
├── quickstart.md        # Validation scenarios for each user story
├── contracts/
│   ├── formats.md       # The submission blob, the intent payload, the announcement, the Nostr events
│   ├── interfaces.md    # IntentPool and TransactionSubmitter
│   ├── library.md       # The new operations of the wallet library, and the solver service
│   └── cli.md           # The new commands of anoma-wallet, and anoma-solver
├── checklists/
│   └── requirements.md
└── tasks.md             # /speckit-tasks makes it
```

### Source Code (repository root)

```text
crates/
├── arm/                # Changed: the hash domain IntentPayload
├── discovery/          # Changed: the open keys (D5); app_data takes the deletion criterion (D11)
├── intent/             # Changed: the intent payload, version 1, with the explicit fee (D4)
├── intent-pool/        # Changed: the IntentPool trait with receipts, withdrawal and announcements (D2); MemoryIntentPool;
│                       #   the shared contract tests behind the `testing` feature
├── nostr-intent-pool/  # Changed: the blob version (D3), the withdrawal token, the announcement events (D8)
├── solver/             # Changed: open payloads, the explicit fee, the minimum fees, PooledSubmission
├── solver-service/     # New: anoma-solver-service, the service and the binary `anoma-solver`
│   ├── src/
│   │   ├── lib.rs
│   │   ├── round.rs           # One round: read, check, choose, prove, check again, send (D6)
│   │   ├── submitter.rs       # TransactionSubmitter and its implementation with alloy
│   │   ├── announcement.rs    # Build and sign the announcement (D8)
│   │   ├── config.rs          # The options of the service
│   │   └── main.rs            # The binary
│   └── tests/
├── wallet/             # From spec 001; changed: submissions table, resend, withdraw, solver list and records,
│                       #   announcement checks (D8, D9, D10)
├── wallet-cli/         # From spec 001; changed: the new commands and options
└── integration-test/
    ├── tests/intent_infrastructure_*.rs   # End-to-end tests of each user story, behind `slow-tests`
    └── benches/submission_scan.rs         # SC-008; execution_gas.rs gets the cases of SC-009

CONTEXT.md              # The terms of D13
README.md               # The layout and components tables
```

**Structure Decision**: one new crate, `crates/solver-service`, next to the crates that it links. `crates/solver` stays a library with no network and no chain. The wallet changes go into the crates that spec 001 adds.

## Order of Work

1. The parts with no dependency on spec 001 (D14): `crates/arm`, `crates/discovery`, `crates/intent`, `crates/intent-pool`, `crates/nostr-intent-pool`, `crates/solver`. The tasks of spec 001 that change `crates/intent`, `crates/solver` and `crates/discovery` (the fee payload and the renames of 001 D12) come before them.
2. The parts that need the wallet library of spec 001: `crates/solver-service`, the wallet operations and commands, and the end-to-end tests.

## Complexity Tracking

| Departure | Why Needed | Simpler Alternative Rejected Because |
| --- | --- | --- |
| The solver tries two key pairs on each payload with the scalar multiplication of arkworks, which does not take constant time (constitution X, SHOULD). | This feature uses the discovery scheme as it is (FR-023). The open key is public, and the keys of the solver stay on its machine, so only an adversary that measures that machine can use the timing. | A constant-time scalar multiplication on Grumpkin is a change of the discovery crate, apart from this feature, as spec 001 also records. |

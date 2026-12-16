# Implementation Plan: Identity and Keys

**Branch**: `heueristik/identity-spec` | **Date**: 2026-11-30 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/001-identity-and-keys/spec.md`

## Summary

The feature adds a wallet library and its command-line wallet. A user creates identities from one BIP-39 recovery phrase, receives tokens at an identifier that does not change, spends tokens and keeps any number of intents open, rotates the keys after a theft, restores every key from the phrase, and issues tokens of a kind that never changes.

The design in short (each decision is in [research.md](research.md)):

- The identifier is the address of the `P256Account` of the identity. The account is the key event log on chain: its key state grows from the owner key to the whole external identity, and only the committed next owner key can rotate it (D2, D3, D4). The wallet does not use keriox (D2).
- The account can stay counterfactual: until the first rotation, the identifier string carries the inception key event, and the CREATE2 address proves it (D3).
- The key events of each identity are on one home chain, Ethereum. The identity is the same on each settlement chain, and a sender resolves it from the home chain with no bridge (D14).
- SLIP-0010 on P-256, every step hardened, derives each key from the phrase. The keys on the other fields come from HMAC-SHA512 of a node key, reduced into the field. A derivation secret for each key event gives the unpublished external identities of the intents (D5, D6).
- Each transaction of the wallet, a move or a transfer, is an unbalanced partial transaction that leaves a fee. A solver takes the fee and submits the transaction, so no account of the identity sends it (D8).
- The wallet store is SQLite in WAL mode, encrypted with SQLCipher and a key that Argon2id derives from the store secret (D10).

## Technical Context

**Language/Version**: Rust stable, edition 2024; Solidity 0.8.38 with the Osaka EVM for the change of the account; Noir and the circuits do not change (FR-023).

**Primary Dependencies**:

- In the workspace already: `alloy` 2.6.1, `p256` 0.14.0, `ark-ff`, `ark-ec`, `ark-bn254` and `ark-grumpkin` 0.6.0, `sha2`, `hmac`, `zeroize` 1.9.2, `bip39` 2.2.2 (in `Cargo.lock` through `nostr`), `base64` 0.22.1 (in `Cargo.lock`), `tokio`, `thiserror`, `anyhow`, `serde`.
- New: `bip0032` 0.2.2 for SLIP-0010 on P-256 (D5), `rusqlite` 0.43.0 with the feature `bundled-sqlcipher-vendored-openssl` (D10), `argon2` 0.6.0 (D10), and `clap` 4.6.10 with the features `derive` and `env` and `rpassword` 7.5.5 for the command-line wallet (D16). `CARGO_NET_OFFLINE=true` is set in this environment, so the user must allow the first fetch. Each new crate goes into `[workspace.dependencies]` with the first crate that uses it, because cargo 1.100.1 warns on an unused workspace dependency.

**Storage**: one SQLite file in WAL mode for each wallet, encrypted with SQLCipher (D10). The dev profile compiles `argon2` and `blake2` with `opt-level = 3`, so that Argon2id with 64 MiB does not slow the tests that open a store. The key state is in the `P256Account` on the home chain (D14).

**Testing**: `cargo test` for unit and contract tests of each interface; `forge test` for the account and its factory; the end-to-end tests behind `slow-tests` on anvil, with the real prover and the Groth16 wrap. One end-to-end test runs two anvil chains: a home chain and a separate settlement chain (SC-014).

**Target Platform**: arm64 macOS (CI runs on `macos-latest`) and Linux. The reference device for the measurements is the Apple M5 Pro with 64 GB of memory that runs `just crates-prove-times`.

**Project Type**: a Rust library with a command-line wallet, as `cast wallet` is. No daemon.

**Performance Goals**: no target. SC-008 measures the time from the start of a rotation to the settlement of its moves for 1, 8 and 32 tokens on the reference device. The plan also measures the restore time and the time to scan the discovery blobs against the number of keys (D6), and the gas of the inception and of a rotation (D4).

**Constraints**: no secret in a log, an error or on the screen (FR-021); no change to the resource format, the circuits, the public inputs or the verifier (FR-023); each format has a version (FR-022); a later wallet restores from a phrase of an earlier one (FR-017).

**Scale/Scope**: any number of identities for each phrase and of unpublished external identities for each key event. A restore stops after a run of 20 unused identities or unpublished external identities (D7). Sync at scale is a later feature (spec, Assumptions).

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Check | Result |
| --- | --- | --- |
| I. Permissionless | The account has no owner and no upgrade. Any party submits a key event (FR-027), any solver submits a move, and any RPC of the home chain resolves an identifier, with no bridge (D14). | Pass |
| II. Composability | Plain keys: an action needs no state that another open action consumes (FR-009). No intent, move or transfer expires. | Pass |
| III. Information flow | Resources stay shielded. Each intent binds an unpublished external identity (FR-025). The fee payload hides the receiver of a move from the solver (D8). The chain reader reads the events in bulk, so the provider learns no resource of the user (D9). The provider learns which identifiers the user resolves: an accepted risk of the spec. Network: the wallet talks only to the RPCs and the pool that the user chooses (`--rpc-url`, `--home-rpc-url`, `--pool-relay`, `--pool-blossom`), so they are peers that the user trusts; each one sees the network address and the time of the requests that it gets. The wallet never connects to the solver: `--solver` gives only its public keys. A transport that hides the network address is the network layer of a later feature (spec, Non-goals). | Pass |
| IV. Client-side proving | The device makes each leaf proof. The solver makes only the step, root and wrap proofs, whose inputs are proofs. No circuit changes, so no proving time changes. | Pass |
| V. Verification | The verifier does not change. The account is not the verifier; its gas is measured anyway (D4). | Pass |
| VI. Interfaces | New interfaces in [contracts/](contracts/): `KeyStateReader`, `KeyEventSubmitter`, `ChainReader`, `WalletStore`, and the wallet library. Each implementation passes the same contract tests. | Pass |
| VII. Simplicity | One key event log on one home chain, with no keriox and no copy on other chains (D2, D14), one transaction path for moves and transfers (D8), no protocol change. | Pass |
| VIII. Legibility | `CONTEXT.md` gets the identity terms, and the rename of `GrumpkinAddress` and `ReceiverAddress` follows it (D12). | Pass |
| IX. Tests | Unit tests for each behaviour and error path, known-answer tests for the derivation, contract tests for each interface, and end-to-end tests for each user story. | Pass |
| X. Security | The spec has the threat model. The primitives are reviewed: BIP-39, SLIP-0010, HMAC-SHA512, Argon2id, SQLCipher, ECDSA on P-256. The derivation layout is a new construction with its rationale in D5. Secret types redact `Debug` and zeroize on drop. | Pass, with one entry in Complexity Tracking |
| XI. Compatibility | Versions for the key state, the identifier string, the fee payload, the wallet store and the derivation layout (D11). No `P256Account` is deployed and the account is not on `main`, so its change needs no migration. | Pass |
| Scope | Each deployment of the stack settles on one settlement chain. The home chain holds only the key events, which only wallets read. No resource, transaction or contract depends on two chains, so this is not a transaction across controllers, which the constitution defers (D14). | Pass |
| Governance | The change of the `P256Account` is tested behaviour, so the spec must name it in "Changes to Existing Behaviour". This plan adds that line to the spec. | Pass after the spec edit |

Re-check after Phase 1: the data model and the contracts add no mechanism and no MUST violation. The result stays the same.

## Project Structure

### Documentation (this feature)

```text
specs/001-identity-and-keys/
├── plan.md              # This file
├── research.md          # D1 to D16
├── data-model.md        # Entities, formats and state transitions
├── quickstart.md        # Validation scenarios for each user story
├── contracts/
│   ├── account.md       # The ABI change of the P256Account and its factory
│   ├── formats.md       # The identifier string, the signed key event, the fee payload, the deployment file, the store header
│   ├── interfaces.md    # KeyStateReader, KeyEventSubmitter, ChainReader, WalletStore
│   ├── library.md       # The operations of the wallet library
│   └── cli.md           # The commands of the command-line wallet
├── checklists/
│   └── requirements.md
└── tasks.md             # /speckit-tasks makes it
```

### Source Code (repository root)

```text
contracts/
├── src/
│   ├── P256Account.sol            # The key state becomes the external identity; the rotation message covers it
│   ├── P256AccountFactory.sol     # The salt commits to the whole inception key event
│   └── interfaces/
│       ├── IP256Account.sol       # ExternalIdentity, GrumpkinPoint, the new KeyState and events
│       └── IP256AccountFactory.sol
└── test/
    ├── P256Account.unit.t.sol
    └── P256AccountFactory.unit.t.sol

crates/
├── account/            # Changed: the key state types, the rotation message of the whole key event, the CREATE2 address
├── bindings/           # Regenerated with `just contracts-gen-bindings`
│   └── src/deployments.rs     # New: the deployments by chain ID, and the deployment file
├── discovery/          # Changed: the rename of GrumpkinAddress and ReceiverAddress (D12)
├── intent/             # Changed: the rename; new: the fee payload (D8)
├── solver/             # Changed: takes the fee of a partial transaction with a fee payload (D8)
├── wallet/             # New: anoma-wallet, the library
│   ├── src/
│   │   ├── lib.rs
│   │   ├── error.rs           # The errors of the operations, with no secret (FR-021)
│   │   ├── derivation.rs      # Recovery phrase, SLIP-0010, hash to field, the layout
│   │   ├── identity.rs        # Identity, key event, internal and external identity, identifier string
│   │   ├── resolver.rs        # KeyStateReader and the resolution of an identifier
│   │   ├── chain.rs           # ChainReader and its implementation on an Ethereum RPC
│   │   ├── store.rs           # WalletStore, StoreTx, the records and the store in memory
│   │   ├── store/sqlcipher.rs # The SQLCipher implementation, its schema and the store header
│   │   ├── scan.rs            # The scan of the settlement chain and the states of the resources, transactions and intents
│   │   ├── submit.rs          # KeyEventSubmitter and its implementation with an Ethereum account
│   │   ├── transaction.rs     # Transfers and moves as partial transactions with a fee
│   │   ├── intents.rs         # Intents that bind unpublished external identities
│   │   ├── rotation.rs        # The rotation, its reason and its moves
│   │   ├── restore.rs         # The restore from the phrase
│   │   ├── issuer.rs          # The issuer identity and the mint
│   │   └── testing.rs         # The contract test suites of the interfaces, behind the `testing` feature (D15)
│   └── tests/                 # Contract tests of each interface, and unit tests across modules
├── wallet-cli/         # New: the `anoma-wallet` command, on the library only (FR-020)
│   ├── src/main.rs            # The commands and the global options
│   ├── src/parts.rs           # The parts of the wallet that the options give
│   └── tests/cli.rs           # Exit codes, one-line errors, and no secret from an option
└── integration-test/
    ├── tests/wallet_*.rs      # End-to-end tests of each user story, behind `slow-tests`
    └── benches/rotation_times.rs  # SC-008

CONTEXT.md              # The identity terms; "address" becomes "external identity"
README.md               # The layout and components tables
```

**Structure Decision**: one new library crate and one new binary crate in the existing workspace, next to the crates they use. The library depends on `anoma-arm`, `anoma-prover`, `anoma-token`, `anoma-intent`, `anoma-discovery`, `anoma-intent-pool`, `anoma-account` and `anoma-bindings`, and not on `anoma-solver`, which links OR-Tools.

## Complexity Tracking

| Departure | Why Needed | Simpler Alternative Rejected Because |
| --- | --- | --- |
| The chain reader on an Ethereum RPC reads every commitment and nullifier, but "The Stack" says that the wallet does not need them. | The wallet needs membership paths, and it must not tell the provider which resources it owns. Sync at scale is a later feature (spec, Assumptions). The `ChainReader` interface lets that feature replace this implementation (D9). | Queries for single nullifiers or paths tell the provider which resources the user owns (constitution III). |
| Trial decryption uses the scalar multiplication of arkworks, which does not take constant time (constitution X, SHOULD). The wallet tries more keys than before: one set for each key event and each unpublished external identity. | This feature uses the discovery scheme as it is (FR-023). The keys stay on the device, so only an adversary that measures the device can use the timing. | A constant-time scalar multiplication on Grumpkin is a change of the discovery crate, apart from this feature. |

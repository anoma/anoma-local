---

description: "Task list of the feature Intent Infrastructure"
---

# Tasks: Intent Infrastructure

**Input**: Design documents from `specs/002-intent-infrastructure/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: Constitution IX asks for full unit test coverage of new code, contract tests for each interface (VI) and end-to-end tests. The spec gives an independent test for each user story, and quickstart.md names the test files. So each phase starts with its tests. Write them first, and check that they fail before the implementation.

**Organization**: The tasks are in groups for each user story, so that each story can be built and tested alone.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (other files, no dependency on an open task).
- **[Story]**: The user story of the task (US1 to US5).
- Each task names its files. Paths are from the repository root.

## Conventions for each task

- Rust code follows `conventions:rust-blockchain-conventions`: contract values only from `anoma-bindings`, `thiserror` in libraries, `anyhow` with context in tests, rstest cases, one-line docs.
- A task is done when `just all-check` passes. The tasks behind `slow-tests` also need `just crates-test-slow -p <crate>`.
- The cargo environment: `ORTOOLS_PREFIX=$HOME/.ortools/v9.15.6755`, `PROTOC=$ORTOOLS_PREFIX/bin/protoc`, `CARGO_NET_OFFLINE=true`. This feature adds no new external crate (plan.md, Technical Context).
- A secret type (the withdrawal token, the gas key) redacts `Debug` and zeroizes on drop. No log line, error or output holds a payload, a key or a token (constitution X).

## Prerequisites from spec 001 (research D14)

- **Part A** (Phases 1 and 2, the tasks with no wallet path): needs the 001 tasks that change the same crates: T016 (renames of the discovery types), T018 to T022 (the fee payload and the fee in the solver).
- **Part B** (each task with a path in `crates/wallet`, `crates/wallet-cli` or `crates/solver-service`, and the end-to-end tests): needs the wallet library of spec 001 through its User Story 2: T001 to T050 of `specs/001-identity-and-keys/tasks.md`. Some tasks need later 001 tasks: T038 needs the moves (001 T059) and the mint (001 T070); T040 needs `cancel_intent` (001 T060); T044 needs the rotation (001 T057, T058).

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: The new crate and the shared test helpers.

- [X] T001 Create the crate `anoma-solver-service` with the binary `anoma-solver` in `crates/solver-service/Cargo.toml`, `crates/solver-service/src/lib.rs` and `crates/solver-service/src/main.rs`, with the modules `round`, `submitter`, `announcement`, `config`, `error` and `testing` (plan.md, Source Code), a feature `testing` for the contract test suite of `TransactionSubmitter` (001 D15) and a feature `slow-tests`. Add it to the workspace members and to `[workspace.dependencies]` in `Cargo.toml`. This task is in Part B, because the crate depends on `anoma-wallet`.
- [X] T002 [P] Move the local Nostr relay and the in-memory Blossom server of `crates/nostr-intent-pool/tests/common/mod.rs` into `crates/integration-test/src/pool.rs`, so that the end-to-end tests and the benchmark can start them. Keep `crates/nostr-intent-pool/tests` working through the new module or through a copy behind its dev-dependencies, whichever does not make `anoma-nostr-intent-pool` depend on `anoma-integration-test` at build time.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: The names, the formats, the pool interface, the solver library and the wallet records. Each user story needs them.

**⚠️ CRITICAL**: No user story can start before this phase is complete.

### Names and glossary (D13)

- [X] T003 Rename `PooledIntent` to `PooledSubmission`, `IntentPool::intents` to `submissions`, `IntentPool::IntentId` to `SubmissionId` and `INTENT_KIND` to `SUBMISSION_KIND` in `crates/intent-pool`, `crates/nostr-intent-pool`, `crates/solver` and their tests, with no change of behaviour.
- [X] T004 [P] Update `CONTEXT.md` (D13): the intent pool holds **submissions**, and the glossary gets the submission, the open submission, the open keys, the fee payload, the solver announcement, the pool lifetime, the withdrawal token and the gas address, as `specs/002-intent-infrastructure/spec.md` (Key Entities) and research.md define them.

### Formats (D3, D4, D11, contracts/formats.md)

- [X] T005 [P] Add the value `IntentPayload` to the hash domain in `crates/arm/src/hash.rs`, with a test of its value in `crates/arm/tests/vectors.rs`.
- [X] T006 [P] Write the tests of the deletion criterion in `crates/discovery/tests/discover.rs`: `Discovery::app_data` with `Immediately` gives blobs with `Immediately`, and with `Never` blobs with `Never`; `discover` reads both.
- [X] T007 Change `Discovery::app_data` in `crates/discovery/src/lib.rs` and `crates/discovery/src/grumpkin.rs` to take the deletion criterion (D11), and pass `Never` at each existing caller in `crates/solver/src/lib.rs`, `crates/integration-test/src/fixtures.rs` and `crates/integration-test/benches/execution_gas.rs`, so that the created resources for receivers keep their events.
- [X] T008 [P] Write the tests of the intent payload in `crates/intent/tests/payload.rs`, as `contracts/formats.md` (Intent payload, version 1) defines it: the payload round-trips with `data-model.md` Intent payload.fee as `None` and as a kind and a quantity; a tag of another version, a fee quantity of 0 with a nonzero kind, and a quantity at or above 2^128 are rejected; `check` accepts the delta of the offer plus the fee minus the intent, and rejects the delta without the fee and the delta with another fee.
- [X] T009 Implement the intent payload, version 1, in `crates/intent/src/payload.rs` (D4): the tag `Poseidon2(IntentPayload, 1)`, the fields of `contracts/formats.md` (`data-model.md` Intent payload.nonce, Intent payload.rand_seed, Intent payload.nullifier_key, Intent payload.terms, Intent payload.offer, Intent payload.fee, Intent payload.rcv_total and Intent payload.receiver), and the delta check of `contracts/formats.md`. Update `crates/integration-test/src/fixtures.rs` to make payloads of version 1 with the deletion criterion `Immediately`.
- [X] T010 [P] Write the tests of the submission blob in `crates/nostr-intent-pool/tests/encoding.rs`: `data-model.md` Submission.version is the first byte, a blob with another first byte gives `None`, and a blob with no action gives `None` (`data-model.md` Submission.actions).
- [X] T011 Implement the submission blob, version 1, in `crates/nostr-intent-pool/src/encoding.rs` (D3): the byte `0x01` before the encoding of the actions, and the checks of T010.

### The pool interface (D2, contracts/interfaces.md)

- [X] T012 Add the type `SolverAnnouncement` in `crates/intent-pool/src/announcement.rs`, as `contracts/formats.md` (Solver announcement, version 1) defines its JSON, with the fields `data-model.md` Solver announcement.version, Solver announcement.identifier, Solver announcement.keyEventSequenceNumber, Solver announcement.payloadKeys, Solver announcement.settlementChain, Solver announcement.verifier, Solver announcement.submitter, Solver announcement.logicRefs, Solver announcement.minimumFees, Solver announcement.sequenceNumber, Solver announcement.createdAt, Solver announcement.ownerSignature and Solver announcement.submitterSignature. Add its EIP-712 digest with `alloy-sol-types` and the parse errors `UnsupportedVersion` and `UnknownField`. Write the tests in `crates/intent-pool/tests/announcement.rs`: the JSON round-trips; an unknown version and an unknown field are rejected; a quantity above the largest safe integer of JSON round-trips as a decimal string; the digest of a fixed announcement equals a value that `cast` computes, written in the test.
- [X] T013 Write the contract test suite of `IntentPool` in `crates/intent-pool/src/testing.rs`, behind the feature `testing`, as `contracts/interfaces.md` lists the contract tests, with a generic pool and a way for the test to move the time past the lifetime. Check `data-model.md` Receipt.expires_at against `lifetime()`, and that two receipts have different `data-model.md` Receipt.withdrawal_token values.
- [X] T014 Change the trait `IntentPool` in `crates/intent-pool/src/lib.rs` to the interface of `contracts/interfaces.md`: `lifetime`, `submit` with a `Receipt`, `submissions` with `data-model.md` PooledSubmission.id, PooledSubmission.submission and PooledSubmission.expires_at, `withdraw`, `announce` and `announcements`; remove `remove`. Add `Submission`, `Receipt` (`data-model.md` Receipt.pool, Receipt.id, Receipt.expires_at and Receipt.withdrawal_token) and `WithdrawalToken`.
- [X] T015 Implement the new trait for `MemoryIntentPool` in `crates/intent-pool/src/memory.rs`, with a clock that the tests can set, and run the suite of T013 for it in `crates/intent-pool/tests/pool.rs`.
- [X] T016 Implement the new trait for `NostrIntentPool` in `crates/nostr-intent-pool/src/lib.rs` and `crates/nostr-intent-pool/src/event.rs`, as `contracts/formats.md` (Nostr events) defines the events: the `v` tag on a submission; the secret key of the event as the withdrawal token in the receipt, so that `withdraw` works from a later run with no state in the pool; the NIP-09 withdrawal and the deletion of the blob; announcements as addressable events of kind 34211 with the `d`, `v` and `expiration` tags, signed by a Nostr key that the caller gives. Test that a submission event has only the `x`, `v` and `expiration` tags, and that two submissions have different event keys (FR-004). Run the suite of T013 for it in `crates/nostr-intent-pool/tests/pool.rs` with the local relay and Blossom server.

### The solver library (D4, D7, contracts/library.md)

- [X] T017 [P] Write the tests of the solver library in `crates/solver/tests/settle.rs` (`slow-tests`) and `crates/solver/tests/minimum_fee.rs`: `solve` takes `PooledSubmission`s and a set of spent nullifiers, and skips each submission with a nullifier in that set; it reads intent payloads of version 1 with and without `data-model.md` Intent payload.fee; it creates the surplus and the fees for the external identity that the caller gives; it skips a submission with a logic ref outside its logics, with that reason; it returns the reason for each skipped submission and the blob hashes of the filled ones.
- [X] T018 Change `Solver` and `Solver::solve` in `crates/solver/src/lib.rs` and `crates/solver/src/cp_sat.rs` as `contracts/library.md` (The solver library) states, except the minimum fees and the open keys: the spent set, the intent payload of version 1 with the explicit fee as one more order that gives the fee and wants zero (D4), the surplus and the fees for a given external identity (D7) in place of `owner` and `owner_value_ref`, the skip of a logic outside its logics, and the skip reasons.

### The submitter (D6, contracts/interfaces.md)

- [X] T019 Write the contract test suite of `TransactionSubmitter` in `crates/solver-service/src/testing.rs`, behind the feature `testing`, as `contracts/interfaces.md` lists the contract tests.
- [X] T020 Implement the trait `TransactionSubmitter`, `SentStatus` and `MemorySubmitter` in `crates/solver-service/src/submitter.rs`, and run the suite of T019 for `MemorySubmitter` in `crates/solver-service/tests/submitter.rs`.
- [X] T021 Implement `AlloySubmitter` in `crates/solver-service/src/submitter.rs`: an alloy provider of the settlement chain, a local signer from a keystore or a private-key file, the errors of `contracts/interfaces.md` with the reverts decoded by `anoma-bindings`, and `sign_announcement` as EIP-712 signs. Run the suite of T019 for it on anvil in `crates/integration-test/tests/alloy_submitter.rs` (`slow-tests`).

### The wallet records and parts (D9, D10, contracts/library.md)

- [X] T022 Write the unit tests of the submission records in `crates/wallet/tests/submissions.rs` with the memory implementations: a store with the schema of spec 001 migrates, keeps its data and gets the new `user_version`; a send with an empty `SolverChoice` gives `NoSolver`; a sent submission has a record with one receipt for each pool; the scan sets `data-model.md` Submission record.state to `settled` when the commitments of its actions are on chain and to `void` when a nullifier of its actions is on chain without its commitments, and back to `open` after a reorg; `data-model.md` Submission record.solvers is empty only if `data-model.md` Submission record.is_open; the withdrawal token is in no `Debug` output and no error.
- [X] T023 Add the table `submissions` to the schema in `crates/wallet/src/store.rs`, with a migration from the schema of spec 001 (`PRAGMA user_version`), and the reads and writes of `WalletStore` for it, with the fields `data-model.md` Submission record.blob_hash, Submission record.blob, Submission record.type, Submission record.is_open, Submission record.solvers, Submission record.receipts, Submission record.state, Submission record.created_at, Submission record.settled_block, Submission record.settled_at and Submission record.intent (or `transaction`).
- [X] T024 Change `WalletParts` in `crates/wallet/src/lib.rs` to take a list of pools and add `SolverChoice` and `SolverRef` (`contracts/library.md`, The wallet library), and add the errors `NoSolver` and `UnknownSubmission` to `crates/wallet/src/error.rs`.
- [X] T025 Add the module `crates/wallet/src/submissions.rs`: one function that encrypts a payload to each chosen solver and, if open, to the open keys, with the deletion criterion `Immediately` (`contracts/formats.md`, Payload blobs), puts the submission in each pool and writes its record with the receipts. Extend `Wallet::scan` in `crates/wallet/src/scan.rs` to set the state of each record as T022 tests it.
- [X] T026 Change the global options of `crates/wallet-cli/src/main.rs` as `contracts/cli.md` (Global options) states: `--pool <RELAYS>@<BLOSSOM>`, which the user can repeat, in place of `--pool-relay` and `--pool-blossom`, and `--solver`, which the user can repeat. Update `crates/wallet-cli/tests/cli.rs`: a command that sends a submission with no `--pool` or with no `--solver` and no `--open` is a usage error.

**Checkpoint**: The formats, the pool, the solver library, the submitter and the wallet records are ready. The user stories can start.

---

## Phase 3: User Story 1 - Swap tokens through a solver that the user chooses (Priority: P1) 🎯 MVP

**Goal**: Two users with no native asset swap tokens through one solver service that they choose by its keys; the solver keeps the surplus.

**Independent Test**: `intent_infrastructure_swap.rs`: two wallets put an intent for the same solver in one pool; one round of the solver service settles both; each wallet shows what it wanted, and the solver identity holds the surplus.

### Tests for User Story 1

- [X] T027 [P] [US1] Write the end-to-end test `crates/integration-test/tests/intent_infrastructure_swap.rs` (`slow-tests`), as the row of quickstart.md and the US1 scenarios 1 to 7 describe it: the wallets choose the solver by its payload keys; a party with each submission and no solver key decrypts no payload (SC-002); an intent with no explicit fee settles with a minimum fee of 0, and an intent whose explicit fee is below the minimum stays open; a submission with a changed proof is skipped, and the others settle; a filled intent is not filled again.
- [X] T028 [P] [US1] Write the tests of one round in `crates/solver-service/tests/round.rs` (`slow-tests`), with `MemoryIntentPool`, `MemorySubmitter` and the memory parts of the wallet: the round keeps one submission of each blob hash across two pools; it reads no blob above `--max-submission-bytes` and no more than `--max-submissions` submissions, and counts the rest in the `RoundReport`; it verifies each blob one time (`data-model.md` State of the solver service.checked); it sends nothing if a nullifier is spent at the second scan or if the estimate reverts; it does not use a nullifier in `data-model.md` State of the solver service.in_flight, and it clears it when the status is in a block or unknown; an error of one pool does not stop the round; the `RoundReport` has the counts; no log line holds a payload, a key or a token.
- [X] T029 [P] [US1] Extend `crates/solver/tests/minimum_fee.rs`: an intent with no explicit fee is filled when the minimum fee for intents of its kind is 0; an intent whose explicit fee is below the minimum for intents of that kind is skipped; a kind with no entry is skipped (`data-model.md` Solver announcement.minimumFees).

### Implementation for User Story 1

- [X] T030 [US1] Add the minimum fees to `Solver` in `crates/solver/src/lib.rs`: a minimum for each pair of submission type and kind, as `data-model.md` Solver announcement.minimumFees defines the entry, and the skip of FR-013 and FR-028 with its reason.
- [X] T031 [US1] Implement `SolverService::round` in `crates/solver-service/src/round.rs`, as research D6 lists its seven steps: read the pools, scan the wallet of the identity, check, skip, choose and prove with `anoma_prover::transaction::prove` and the `Groth16Wrapper`, scan again and estimate, send, and keep `data-model.md` State of the solver service.checked and State of the solver service.in_flight. A round with no new submission and no new nullifier proves nothing.
- [X] T032 [US1] Implement the options of `anoma-solver run` in `crates/solver-service/src/config.rs` and `crates/solver-service/src/main.rs`, as `contracts/cli.md` (The solver) lists them, except the announcement options: open the wallet store of the identity (D7), read the gas key from its file, start a round at each new block of the settlement chain after the previous round, with a subscription on a WebSocket URL and the block watcher of alloy with `--poll-interval` otherwise, and stop on SIGINT or SIGTERM. Print the payload keys of the identity at the start, so that a wallet can choose the solver by its keys. Write the tests of the options and the exit codes in `crates/solver-service/tests/cli.rs`.
- [X] T033 [US1] Change `Wallet::create_intent` in `crates/wallet/src/intents.rs` to make the intent payload of version 1 with the optional `data-model.md` Intent payload.fee and to send it through `crates/wallet/src/submissions.rs` with a `SolverChoice` (T025).
- [X] T034 [US1] Add `--fee <ISSUER>:<N>` to the command `intent new` in `crates/wallet-cli/src/main.rs`, as `contracts/cli.md` states, with a test in `crates/wallet-cli/tests/cli.rs`.

**Checkpoint**: A swap through a chosen solver settles with no native asset for the users. `intent_infrastructure_swap.rs` passes.

---

## Phase 4: User Story 2 - Send a transaction that leaves a fee (Priority: P2)

**Goal**: Transfers, moves and mints settle through the solver for their fees, also composed with intents.

**Independent Test**: `intent_infrastructure_fee.rs`: a wallet with no native asset sends a transfer that leaves a fee; the solver submits it; the receiver gets the tokens and the solver identity the fee.

### Tests for User Story 2

- [X] T035 [P] [US2] Write the end-to-end test `crates/integration-test/tests/intent_infrastructure_fee.rs` (`slow-tests`), as the row of quickstart.md and the US2 scenarios 1 to 4 describe it: 8 intents that balance and 8 transfers that leave a fee, one submission with a changed proof and one whose resource is already spent; the 16 valid ones settle (SC-003); a transfer below the minimum fee stays open and the wallet shows it as not settled; no sent transaction holds a nullifier that was on chain at the second scan (SC-004).
- [X] T036 [P] [US2] Extend `crates/solver/tests/minimum_fee.rs`: a partial transaction that leaves a fee below the minimum for that type and kind is skipped, and one at the minimum is filled; the minimums for intents and for fees of one kind are separate.

### Implementation for User Story 2

- [X] T037 [US2] Apply the minimum fees of type `fee` to the fee payloads in `crates/solver/src/lib.rs`, with the entry of `data-model.md` Solver announcement.minimumFees.
- [X] T038 [US2] Change `Wallet::transfer`, `Wallet::send_moves` and `Wallet::mint` in `crates/wallet/src/transaction.rs` and `crates/wallet/src/issuer.rs` to send through `crates/wallet/src/submissions.rs` with a `SolverChoice`, with the fee payload and the deletion criterion `Immediately` (`contracts/formats.md`, Payload blobs).

**Checkpoint**: Transfers and intents compose in one transaction. US1 still passes.

---

## Phase 5: User Story 3 - Let any party fill a submission (Priority: P3)

**Goal**: A creator makes a submission open; any solver reads and fills it with no key from the creator.

**Independent Test**: `intent_infrastructure_open.rs`: a solver that the wallet never chose fills an open intent and an open transfer.

### Tests for User Story 3

- [X] T039 [P] [US3] Write the end-to-end test `crates/integration-test/tests/intent_infrastructure_open.rs` (`slow-tests`), as the row of quickstart.md and the US3 scenarios 1 to 5 describe it: a second solver fills an open intent and an open transfer (SC-011); an open intent and an intent for a chosen solver settle in one transaction; two solvers on one open intent give one settled fill, and the creator receives what the terms want one time (SC-012).
- [X] T040 [P] [US3] Write the unit tests of the open keys: in `crates/discovery/tests/discover.rs`, the open keys have the secret key 1, their public keys are the generator, and a payload for them decrypts with `GrumpkinSecretKeys::open()`; in `crates/solver/tests/open.rs`, the solver reads an open payload and a payload for its keys in one call, and with the open keys turned off it skips the open one; in `crates/wallet/tests/submissions.rs`, `open_disclosure` names the terms, the offer, the receiver and the fee, and an open cancel of an intent (001 T060) works.

### Implementation for User Story 3

- [X] T041 [US3] Add `GrumpkinSecretKeys::open()` and the open public keys to `crates/discovery/src/grumpkin.rs` and `crates/discovery/src/encryption.rs` (D5), with a constructor of a `SecretKey` from the scalar 1 that only this function uses.
- [X] T042 [US3] Make `Solver::solve` in `crates/solver/src/lib.rs` try the open keys next to its own keys, unless they are turned off, and add `--no-open` to `crates/solver-service/src/config.rs`.
- [X] T043 [US3] Add `SolverChoice.open` and `Wallet::open_disclosure` to `crates/wallet/src/submissions.rs`, and add `--open` and `--yes` to `crates/wallet-cli/src/main.rs`: the command shows the disclosure and asks for a confirmation before it sends an open submission (FR-025). Extend `crates/wallet-cli/tests/cli.rs`: with no terminal and no `--yes`, the command refuses to send.

**Checkpoint**: Open submissions settle through any solver. US1 and US2 still pass.

---

## Phase 6: User Story 4 - Find a solver and choose it (Priority: P4)

**Goal**: Solvers announce themselves in the pools; the wallet checks, lists and chooses them, and keeps a record of each chosen solver.

**Independent Test**: `intent_infrastructure_announce.rs`: two solvers with different fees announce; the wallet lists both; the user chooses one, and only that solver fills the intent.

### Tests for User Story 4

- [X] T044 [P] [US4] Write the end-to-end test `crates/integration-test/tests/intent_infrastructure_announce.rs` (`slow-tests`), as the row of quickstart.md and the US4 scenarios 1 to 5 describe it: two solvers announce; two wallets choose the first solver from `solver list`, and their intents settle in one transaction, with the surplus for the solver identity (SC-001); a third announcement names the address of the first solver and is not listed; a rotation of a solver and its new announcement show only the new keys; an intent for two chosen solvers settles one time; `solver records` shows the settled and the open submissions of a chosen solver (SC-013).
- [X] T045 [P] [US4] Write the unit tests of the announcement checks in `crates/wallet/tests/solvers.rs`, with the memory implementations: each error of `contracts/formats.md` (Solver announcement) for its case; the latest valid `data-model.md` Solver announcement.sequenceNumber of an identifier wins; an announcement whose `data-model.md` Solver announcement.keyEventSequenceNumber is not the current key event gives `StaleKeyEvent`; the wallet resolves each announced identifier, not only the chosen one; `fee_warnings` names each chosen solver whose minimum is above the fee; a `SolverRef` with an identifier that no valid announcement names gives `UnknownSolver`; a named solver whose latest announcement fails a check gives `InvalidAnnouncement` with that reason; `solver_records` gives the states and the times to settle of `data-model.md` Solver record.
- [X] T046 [P] [US4] Write the tests of the announcement of the solver in `crates/solver-service/tests/announcement.rs`: the announcement holds the payload keys and the sequence number of the current key event, the settlement chain and the verifier of the deployment, and the gas address; both signatures verify; the `sequenceNumber` grows with each announcement; the next announcement is due at half of the pool lifetime (`data-model.md` State of the solver service.next_announcement).

### Implementation for User Story 4

- [X] T047 [US4] Implement `SolverService::announce` in `crates/solver-service/src/announcement.rs` (D8): build the announcement from the identity, the options and the minimum fees, sign the EIP-712 digest with the owner key through `anoma_account::sign_hash` and with the gas address through `TransactionSubmitter::sign_announcement`, and put it in each pool. Keep the last `sequenceNumber` in the wallet store of the solver.
- [X] T048 [US4] Add the command `anoma-solver announce`, the announcement at the start of `run`, the announcement each time half of the pool lifetime passes, and `--nostr-key-file` to `crates/solver-service/src/main.rs` and `crates/solver-service/src/config.rs`, as `contracts/cli.md` states.
- [X] T049 [US4] Implement `Wallet::solvers` and `Wallet::fee_warnings` in `crates/wallet/src/solvers.rs`: the four checks of research D8 with the resolver of spec 001, the errors of `contracts/formats.md`, and the latest announcement of each identifier. Add the errors `UnknownSolver` and `InvalidAnnouncement` to `crates/wallet/src/error.rs`.
- [X] T050 [US4] Accept the identifier string of an announced solver in `SolverRef` in `crates/wallet/src/lib.rs` and in `--solver` in `crates/wallet-cli/src/main.rs`, and show the fee warnings before a send, with a confirmation unless `--yes` is given.
- [X] T051 [US4] Implement `Wallet::solver_records` in `crates/wallet/src/solvers.rs` as the view of `data-model.md` Solver record, and add the commands `solver list` and `solver records` to `crates/wallet-cli/src/main.rs`, with tests in `crates/wallet-cli/tests/cli.rs`.

**Checkpoint**: The wallet finds, checks and chooses solvers, and shows what each chosen solver settled. US1 to US3 still pass.

---

## Phase 7: User Story 5 - Run a pool or a solver, and change to another one (Priority: P5)

**Goal**: Any party runs a pool or a solver; a wallet changes to them with its options only; a submission that left a pool goes back with a command.

**Independent Test**: `intent_infrastructure_operator.rs`: a new operator starts a pool and a solver; a wallet changes to them with options only, and a swap settles.

### Tests for User Story 5

- [X] T052 [P] [US5] Write the end-to-end test `crates/integration-test/tests/intent_infrastructure_operator.rs` (`slow-tests`), as the row of quickstart.md and the US5 scenarios 1 to 4 describe it: a new pool and a new solver with options only (SC-005); a pool with a short lifetime drops a submission, `submission resend` puts it back, and it settles (SC-006); a user runs `anoma-solver` with `--no-open` and a funded gas address for the user's own submissions, and they settle (SC-007); the operator moves the surplus and the fees from the solver store to another identity with a transfer of spec 001, and the transfer settles (FR-027); a first solver can still fill its copy of an intent that the user gave to a second solver, and only one fill settles.
- [X] T053 [P] [US5] Extend `crates/wallet/tests/submissions.rs`: `resend_submission` puts the same blob in the named pools and keeps the new receipts; it refuses a record in the state `settled` or `void` with `SubmissionClosed`; `resend_submission` and `withdraw_submission` with an unknown blob hash give `UnknownSubmission`; `withdraw_submission` calls `withdraw` of each pool with its receipt and keeps the state `open`; `submissions` shows which pools a submission left by `data-model.md` Receipt.expires_at; no other operation puts a submission in a pool again (FR-003).

### Implementation for User Story 5

- [X] T054 [US5] Implement `Wallet::submissions`, `Wallet::resend_submission` and `Wallet::withdraw_submission` in `crates/wallet/src/submissions.rs`, and add the error `SubmissionClosed` to `crates/wallet/src/error.rs`.
- [X] T055 [US5] Add the commands `submission list`, `submission resend` and `submission withdraw` to `crates/wallet-cli/src/main.rs`, as `contracts/cli.md` states, with tests in `crates/wallet-cli/tests/cli.rs`. `submission withdraw` prints that a solver that has the submission can still fill it.

**Checkpoint**: Each user story works alone and with the others.

---

## Phase 8: Polish & Cross-Cutting Concerns

**Purpose**: The measurements, the documents and the final checks.

- [X] T056 [P] Write the benchmark `crates/integration-test/benches/submission_scan.rs` (`slow-tests`) for SC-008 (D12): the time and the bytes for one solver to read and check 10, 100 and 1,000 submissions from the local relay and Blossom server on the reference device, printed as a Markdown table. Register it in `crates/integration-test/Cargo.toml`.
- [X] T057 [P] Extend the benchmark `crates/integration-test/benches/execution_gas.rs` for SC-009 (D12): the gas and the calldata bytes of a transaction with 2 and with 8 submissions, with one chosen solver and with two.
- [X] T058 Run both benchmarks on the reference device, report their tables in D12 of `specs/002-intent-infrastructure/research.md`, and set the defaults of `--max-submission-bytes` and `--max-submissions` in `crates/solver-service/src/config.rs` from the first table, with the rationale in D12.
- [X] T059 [P] Update `README.md`: the crate `crates/solver-service` in the layout table, `TransactionSubmitter` and the changed `IntentPool` in the components table, and how to run `anoma-solver` with a local relay and Blossom server.
- [X] T060 [P] Check SC-010: `git diff --exit-code next -- contracts/src circuits` shows no change, and record the result in the pull request.
- [X] T061 Run the manual walk-through of `specs/002-intent-infrastructure/quickstart.md` on anvil, and fix each step whose output differs from the expected output there.
- [X] T062 Give `CpSatMatcher` in `crates/solver/src/cp_sat.rs` a time limit, and `anoma-solver` the option `--matcher-time-limit` (D15). At the limit, the round fills the best choice that CP-SAT found, or no submission if it found none, and gives no error. Write the benchmark `crates/solver/benches/matcher_times.rs` (`just crates-matcher-times`), run it on the reference device, and set the default from its table in D15.

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: T002 needs no task. T001 is in Part B (Prerequisites from spec 001).
- **Foundational (Phase 2)**: after T002. The tasks of Part A need no other Setup task. T019 to T026 also need T001. It blocks each user story. Its tasks without a wallet or solver-service path are Part A.
- **User Stories (Phases 3 to 7)**: after Foundational, in the order of their priorities, or in parallel by different people.
- **Polish (Phase 8)**: after the user stories that it measures: T056 and T057 need US1 and US2.

### User Story Dependencies

- **US1 (P1)**: after Foundational. No dependency on other stories.
- **US2 (P2)**: after Foundational. It shares `crates/solver/src/lib.rs` with US1 (T030, T037), so T037 comes after T030.
- **US3 (P3)**: after Foundational. T042 changes `crates/solver/src/lib.rs` after T030 and T037.
- **US4 (P4)**: after Foundational. Its end-to-end test chooses solvers from announcements, and it uses the solver of US1.
- **US5 (P5)**: after Foundational and T042 (`--no-open`). Its end-to-end test uses the swap of US1.

### Within Phases 1 and 2

- T003 comes first, because it renames what the other tasks change.
- T005, T006, T008 and T010 can run together. T007 after T006, T009 after T005 and T008, T011 after T010.
- T012 before T014; T013 after T014's types exist; T015 and T016 after T013 and T014.
- T017 and T018 after T009 and T014.
- T019 to T021 after T001 and T014.
- T022 to T026 after T014 and T009, in Part B.

### Within Each User Story

- The tests come first and fail before the implementation.
- Tasks on the same file run in the order of their IDs: `crates/solver/src/lib.rs` (T018, T030, T037, T042), `crates/wallet/src/submissions.rs` (T025, T043, T054), `crates/wallet-cli/src/main.rs` (T026, T034, T043, T050, T051, T055), `crates/solver-service/src/config.rs` (T032, T042, T048, T058), `crates/wallet/src/solvers.rs` (T049, T051), `crates/wallet/src/error.rs` (T024, T049, T054).

### Parallel Opportunities

- In Phase 2: T004, T005, T006, T008 and T010; then T017 and T019.
- The test tasks of each story ([P]) run together.
- With more than one person, US2 to US5 can start after Foundational. They meet in `crates/solver/src/lib.rs` and `crates/wallet-cli/src/main.rs`, in the order of the IDs.

---

## Parallel Example: Phase 2

```bash
Task: "Update CONTEXT.md (D13)"
Task: "Add the value IntentPayload to the hash domain in crates/arm/src/hash.rs"
Task: "Write the tests of the deletion criterion in crates/discovery/tests/discover.rs"
Task: "Write the tests of the intent payload in crates/intent/tests/payload.rs"
Task: "Write the tests of the submission blob in crates/nostr-intent-pool/tests/encoding.rs"
```

## Parallel Example: User Story 1

```bash
Task: "Write the end-to-end test crates/integration-test/tests/intent_infrastructure_swap.rs"
Task: "Write the tests of one round in crates/solver-service/tests/round.rs"
Task: "Extend crates/solver/tests/minimum_fee.rs"
```

## Parallel Example: User Story 4

```bash
Task: "Write the end-to-end test crates/integration-test/tests/intent_infrastructure_announce.rs"
Task: "Write the unit tests of the announcement checks in crates/wallet/tests/solvers.rs"
Task: "Write the tests of the announcement of the solver in crates/solver-service/tests/announcement.rs"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. The prerequisites from spec 001: Part A first, then Part B.
2. Phase 1: Setup.
3. Phase 2: Foundational. Part A can go to `next` before the wallet library of spec 001 is complete.
4. Phase 3: US1.
5. **Stop and check**: `intent_infrastructure_swap.rs` passes, and two users with no native asset swap through a solver service.

### Incremental Delivery

1. Setup and Foundational: the formats, the pool, the solver library, the submitter and the wallet records.
2. US1: swap through a chosen solver (MVP).
3. US2: transactions that leave a fee.
4. US3: open submissions.
5. US4: announcements and solver records.
6. US5: operators, resend and withdrawal.
7. Polish: measurements and documents.

Each step ends with `just all-check` and the slow tests of its story, and it keeps the earlier stories working.

---

## Notes

- [P] tasks touch other files and need no open task.
- The [Story] label maps a task to its user story.
- Commit after each task or each group of tasks, signed, with a subject only.
- No new crate needs a `[patch]` with a path.
- A production deployment needs a settlement chain that supports the Osaka EVM, the multi-party setup of the verifying keys and an independent security review (constitution X). They are not tasks of this feature.

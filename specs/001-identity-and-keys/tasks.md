---

description: "Task list of the feature Identity and Keys"
---

# Tasks: Identity and Keys

**Input**: Design documents from `specs/001-identity-and-keys/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: Constitution IX asks for full unit test coverage of new code, contract tests for each interface (VI) and end-to-end tests. The spec gives an independent test for each user story, and quickstart.md names the test files. So each phase starts with its tests. Write them first, and check that they fail before the implementation.

**Organization**: The tasks are in groups for each user story, so that each story can be built and tested alone.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (other files, no dependency on an open task).
- **[Story]**: The user story of the task (US1 to US5).
- Each task names its files. Paths are from the repository root.

## Conventions for each task

- Rust code follows `conventions:rust-blockchain-conventions`: contract values only from `anoma-bindings`, `thiserror` in the library, `anyhow` with context in tests, rstest cases, one-line docs.
- Solidity code follows `conventions:solidity-foundry-conventions`.
- A task is done when `just all-check` passes. The tasks behind `slow-tests` also need `just crates-test-slow -p anoma-integration-test`.
- The cargo environment: `ORTOOLS_PREFIX=$HOME/.ortools/v9.15.6755`, `PROTOC=$ORTOOLS_PREFIX/bin/protoc`, `CARGO_NET_OFFLINE=true` after T001.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: The new dependencies and the two new crates.

- [X] T001 Add `bip0032` 0.2.2, `bip39` 2.2.2 with the feature `zeroize`, `rusqlite` 0.43.0 with the feature `bundled-sqlcipher-vendored-openssl`, `argon2` 0.6.0, `clap` with the feature `derive`, and a crate for a terminal prompt with no echo to `[workspace.dependencies]` in `Cargo.toml`, in alphabetical order with no comments (plan.md, Technical Context). The fetch needs the network: ask the user first, because `CARGO_NET_OFFLINE=true` is set. Commit the change of `Cargo.lock`. Each crate goes into `[workspace.dependencies]` with the task that first uses it, because cargo 1.100.1 warns on an unused workspace dependency (plan.md, Technical Context).
- [X] T002 Record the versions of `clap` and of the prompt crate, with their rationale, costs and rejected options, as decision D16 in `specs/001-identity-and-keys/research.md`, and add both to the Technical Context in `specs/001-identity-and-keys/plan.md` (constitution, Governance).
- [X] T003 Create the crate `anoma-wallet` in `crates/wallet/Cargo.toml` and `crates/wallet/src/lib.rs`, with the dependencies of the Structure Decision in plan.md (not `anoma-solver`), a feature `testing` for the contract test suites (D15), and the modules `derivation`, `identity`, `resolver`, `chain`, `scan`, `store`, `submit`, `transaction`, `intents`, `rotation`, `restore`, `issuer`, `error` and `testing`.
- [X] T004 [P] Create the crate `anoma-wallet-cli` with the binary `anoma-wallet` in `crates/wallet-cli/Cargo.toml` and `crates/wallet-cli/src/main.rs`: the global options and the exit codes of `specs/001-identity-and-keys/contracts/cli.md`, with no command yet.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: The account change, the renames, the fee payload, and the types, interfaces and store of the wallet. Each user story needs them.

**⚠️ CRITICAL**: No user story can start before this phase is complete.

### The account and its factory (D3, D4, contracts/account.md)

- [X] T005 [P] Write the forge tests of the account in `contracts/test/P256Account.unit.t.sol`, as the Contract tests of `contracts/account.md` list them: `initialize` sets the key state and emits `KeyStateSet` with an empty signature; `rotate` emits its signature in `KeyStateSet`; `rotate` with each field of the external identity changed after the signature reverts with `InvalidRotationSignature`; a zero `nextKeyDigest` makes `rotate` revert with `NextKeyMismatch`; an owner key that is not on P-256 reverts with `InvalidPublicKey`; `VERSION()` is `"2.0.0"`; `test_rotate_applies_the_same_rotation_on_another_chain` stays. Use external identities that follow `data-model.md` External identity.owner_key, External identity.nullifier_key_commitment, External identity.discovery_key and External identity.encryption_key.
- [X] T006 [P] Write the forge tests of the factory in `contracts/test/P256AccountFactory.unit.t.sol`: the salt changes if any field of the inception changes; `getAddress` equals the address that `createAccount` returns; a second `createAccount` of the same inception returns the existing account.
- [X] T007 Change `contracts/src/interfaces/IP256Account.sol` and `contracts/src/interfaces/IP256AccountFactory.sol` to the interface in `contracts/account.md`: `GrumpkinPoint`, `ExternalIdentity`, the new `KeyState`, `KeyStateSet`, `initialize`, `rotate`, `getKeyState`, `VERSION`, `createAccount`, `getAddress` and `IMPLEMENTATION`.
- [X] T008 Change `contracts/src/P256Account.sol`: the key state holds the whole external identity; `rotate` checks the next key digest and the signature of the new owner key over the EIP-712 `Rotation` message of `contracts/account.md`, with no domain, and emits the signature in `KeyStateSet`; a zero next key digest blocks each rotation (`data-model.md` Key event.next_key_digest); `VERSION()` returns `"2.0.0"`.
- [X] T009 Change `contracts/src/P256AccountFactory.sol`: the salt is `keccak256(abi.encode(externalIdentity, nextKeyDigest))` of the inception (D3), and `createAccount` returns the existing account if the address has code.
- [X] T010 Add a forge gas snapshot of `createAccount` and `rotate` (D4, D13): a recipe `contracts-gas-snapshot-check` in `justfile` that runs `forge snapshot --check` for the tests of the account and the factory, part of `contracts-check`, and the committed snapshot file `contracts/.gas-snapshot`. Add the step `just contracts-gas-snapshot-check` after `just contracts-test` in `.github/workflows/contracts.yml`, so that CI checks the committed snapshot (constitution, Governance).
- [X] T011 Regenerate the bindings with `just contracts-gen-bindings` into `crates/bindings/src/generated/`, and check that `just bindings-check` passes.
- [X] T012 Change `crates/account/src/lib.rs`: conversions of the external identity to the binding types, `rotation_message` and `sign_rotation` of the whole key event as `contracts/account.md` defines the message, and an offline CREATE2 address of an inception from the factory and implementation addresses. Add unit tests of each function and error path in `crates/account/tests/account.rs`.
- [X] T013 Change `crates/integration-test/tests/p256_account.rs` (`slow-tests`): a rotation that `anoma-account` signs succeeds on anvil, and the offline CREATE2 address equals `getAddress` (`contracts/account.md`, Contract tests).
- [X] T014 Add `crates/bindings/src/deployments.rs`: `HomeDeployment` (chain ID, factory address, implementation address) and `Deployment` (the `anoma_arm::digest::Deployment` of the verifier and its deployment block), a map of each type by chain ID with no entry until a contract is deployed, and the read of a deployment file for `--deployment` as `contracts/formats.md` (Deployment file, version 1) defines it. Add unit tests in `crates/bindings/tests/deployments.rs`: a known chain ID gives its deployment, an unknown chain ID gives none, and a deployment file with an unknown version or a missing field is an error.
- [X] T015 Extend `crates/integration-test/src/chain.rs`: `Chain::deploy` also deploys `P256AccountFactory` and gives its `HomeDeployment`, and it takes a chain ID for anvil (`--chain-id`), so that a separate settlement chain can run next to the home chain (SC-014).

### Renames and glossary (D12)

- [X] T016 Rename `GrumpkinAddress` to `GrumpkinPublicKeys`, the trait `ReceiverAddress` to `DiscoveryPublicKeys`, `Discovery::Address` to `Discovery::PublicKeys` and `Discovery::address` to `Discovery::public_keys` in `crates/discovery/src/lib.rs`, `crates/discovery/src/grumpkin.rs`, `crates/discovery/src/encryption.rs` and their users in `crates/discovery/tests/`, `crates/intent/`, `crates/solver/` and `crates/integration-test/`, and in `README.md`. The field `receiver` of the intent payload keeps its name.
- [X] T017 [P] Update `CONTEXT.md` (D12): the **address** of a receiver becomes its **external identity**, and the glossary gets the terms of the Key Entities of `specs/001-identity-and-keys/spec.md`, the home chain, the settlement chain and the fee payload.

### The fee payload and the solver (D8, contracts/formats.md)

- [X] T018 [P] Add the value `FeePayload` to the hash domain in `crates/arm/src/hash.rs`, with a test of its value in `crates/arm/tests/vectors.rs`.
- [X] T019 Write the tests of the fee payload in `crates/intent/tests/fee_payload.rs`: the six fields of `contracts/formats.md` (Fee payload, version 1) round trip; a wrong tag or an unknown version is an error that names the version; the blobs for the solver keys have the deletion criterion `Immediately`.
- [X] T020 Implement the fee payload in `crates/intent/src/fee_payload.rs` and export it from `crates/intent/src/lib.rs`, as `contracts/formats.md` (Fee payload, version 1) defines it.
- [X] T021 Write the tests of the fee in `crates/solver/tests/fee.rs`: the solver accepts a partial transaction with a fee payload only if the delta of its actions is the fee quantity times the kind base plus the rcv sum times the generator; it takes the fee with its surplus action and submits the transaction; a wrong delta is rejected; the tests in `crates/solver/tests/settle.rs` and `crates/solver/tests/cp_sat.rs` still pass.
- [X] T022 Implement the fee in `crates/solver/src/lib.rs` and `crates/solver/src/cp_sat.rs`: read the fee payload, check the delta, and take the fee with `Solver::take_surplus` as an order that gives the fee and wants zero of the same kind (D8). The matcher in `crates/solver/src/matching.rs` does not change.

### Wallet types (D5, D6, D11, contracts/formats.md)

- [X] T023 [P] Implement `anoma_wallet::Error` in `crates/wallet/src/error.rs` with the variants of `contracts/library.md` (Errors). No variant holds a secret, and each `Display` names the item that failed (FR-021).
- [X] T024 [P] Write the derivation tests in `crates/wallet/tests/derivation.rs`: the four SLIP-0010 NIST P-256 test vectors; known-answer tests of the keys of each role, of key events 0 to 3 and of unpublished external identities 0 to 2 (D11); a phrase with a wrong checksum, a word outside the list or a length other than 24 words is rejected; a zero Grumpkin reduction is an error.
- [X] T025 Implement `crates/wallet/src/derivation.rs`: `RecoveryPhrase` (24 words, empty passphrase, `generate`, `Display` as the only way to show it, zeroize on drop); the path of `data-model.md` Derivation layout.PURPOSE, Derivation layout.identity, Derivation layout.role and Derivation layout.index with each step hardened; the reduction with HMAC-SHA512 and the domain tag of each role into `data-model.md` Internal identity.owner_signing_key, Internal identity.nullifier_key, Internal identity.discovery_secret_key and Internal identity.decryption_key; the `data-model.md` Derivation secret of each key event; the unpublished external identity `j` at `D / j' / role'` (D6).
- [X] T026 [P] Write the tests of the identity types in `crates/wallet/tests/identity.rs`: each check of the external identity of data-model.md fails alone; the `Debug` output of each secret type shows no secret; the identifier string round trips with and without the inception, and each error of `contracts/formats.md` (Identifier string) occurs; the signed key event round trips as JSON, and an unknown version is rejected.
- [X] T027 Implement `crates/wallet/src/identity.rs`: `InternalIdentity` with the fields of `data-model.md` Internal identity, with redacted `Debug` and zeroize on drop; `ExternalIdentity` with `data-model.md` External identity.owner_key, External identity.nullifier_key_commitment, External identity.discovery_key and External identity.encryption_key, and the validation of data-model.md; `KeyEvent` with `data-model.md` Key event.sequence_number, Key event.external_identity and Key event.next_key_digest; `KeyState` as `data-model.md` Key state defines it; `Identifier` and `IdentifierString` as `data-model.md` Identifier and identifier string and `contracts/formats.md` (Identifier string, version 1) define them, with the CAIP-2 home chain, the EIP-55 checksum, the base64url inception and the CREATE2 check through `anoma-account`; `SignedKeyEvent` version 1 with `homeChain`.

### Wallet interfaces and store (D4, D9, D10, contracts/interfaces.md)

- [X] T028 Write the contract test suites of `KeyStateReader`, `KeyEventSubmitter`, `ChainReader` and `WalletStore` as generic functions in `crates/wallet/src/testing.rs` (feature `testing`, D15), as `contracts/interfaces.md` lists them, and run them for each memory implementation in `crates/wallet/tests/interfaces.rs`.
- [X] T029 [P] Implement the trait `KeyStateReader` with `key_events` and `MemoryKeyStateReader` in `crates/wallet/src/resolver.rs`; the reader gives the key events of an account as the home chain has them and does not check them (`contracts/interfaces.md`).
- [X] T030 [P] Implement the trait `KeyEventSubmitter`, `KeyEventSubmission`, the errors of `contracts/interfaces.md` and `MemoryKeyEventSubmitter` in `crates/wallet/src/submit.rs`.
- [X] T031 [P] Implement the trait `ChainReader`, `ChainCursor` with the hash of its block, `ChainUpdate`, the error `Reorged` and `MemoryChainReader` in `crates/wallet/src/chain.rs`.
- [X] T032 Implement the trait `WalletStore` with an atomic `transaction` and `MemoryStore` in `crates/wallet/src/store.rs`, with the tables `data-model.md` Wallet store.settings, Wallet store.identities (with Wallet store.identities.kind `owner` or `issuer`), Wallet store.key_events, Wallet store.unpublished_identities, Wallet store.resources, Wallet store.intents, Wallet store.transactions (with Wallet store.transactions.kind `transfer`, `move` or `mint`), Wallet store.fee_policies and Wallet store.chain. No table holds the recovery phrase (FR-002).
- [X] T033 Implement `SqlCipherStore` in `crates/wallet/src/store.rs` (D10): SQLite in WAL mode, the header of `contracts/formats.md` (Wallet store header, version 1), the raw SQLCipher key from Argon2id with 3 passes, 4 lanes and 64 MiB, `WrongSecret` with no other detail, and `PRAGMA user_version` with a migration of each earlier schema. Run the `WalletStore` suite for it in `crates/wallet/tests/interfaces.rs`, with the test that reads the raw bytes of the file and finds no key and no resource in clear.
- [X] T034 Implement `Wallet<S, K, C, P>`, `WalletParts` with `home: HomeDeployment`, `deployment: Deployment` and `solver`, `Wallet::create` and `Wallet::open` in `crates/wallet/src/lib.rs` (`contracts/library.md`). `Wallet::create` writes `data-model.md` Wallet store.settings, and a mismatch with the chain ID of either RPC is an error. Add unit tests in `crates/wallet/tests/wallet.rs`.
- [X] T035 Implement the partial transaction with a fee in `crates/wallet/src/transaction.rs` (D8): the device proves each action with the `CircuitProver` of `WalletParts`, the first created resource carries the fee payload for `WalletParts.solver`, and the transaction goes to the `IntentPool`. Add unit tests in `crates/wallet/tests/transaction.rs`: the delta is the fee plus the rcv sum, and no proof leaves the device except the leaf proofs (constitution IV).

**Checkpoint**: The account, the renames, the solver fee and the wallet core are done. The user stories can start.

---

## Phase 3: User Story 1 - Create an identity and receive tokens (Priority: P1) 🎯 MVP

**Goal**: A user creates an identity from a new phrase and receives tokens at its identifier, with no funds and no transaction of its own.

**Independent Test**: Create an identity in an empty wallet with no funds, send tokens to its identifier string from a second wallet, and check the balance in the first wallet (`wallet_receive.rs`).

### Tests for User Story 1

- [X] T036 [P] [US1] Write the end-to-end test `crates/integration-test/tests/wallet_receive.rs` (`slow-tests`), as the row of quickstart.md and the acceptance scenarios 1 to 4 of US1 describe it: the second wallet gets tokens from the mint fixtures of `crates/integration-test/src/fixtures.rs`, transfers through a solver to the identifier string with the inception, and the first wallet shows the tokens; no transaction came from the identity, and the account has no code (SC-013); a second identity of the same phrase has another identifier and no key in common with the first.
- [X] T037 [P] [US1] Write `crates/integration-test/tests/wallet_rpc_interfaces.rs` (`slow-tests`): run the suites of `crates/wallet/src/testing.rs` for `RpcKeyStateReader` and `RpcChainReader` on anvil, with a reorg from an anvil snapshot and revert.
- [X] T038 [P] [US1] Write the unit tests `crates/wallet/tests/receive.rs`: `create_identity` takes the next free index, sends nothing and stores no phrase; `identifier_string` has the inception while the account has no code; `resolve` uses the key events on the home chain if the account has code and ignores the inception; a key event with a bad signature or a wrong digest of its owner key gives `InvalidKeyEvent`; a provider that leaves out the last key event gives the earlier key state; `WrongHomeChain`, `InceptionMismatch` and `NotResolvable` occur; an error of the `KeyStateReader` stops `resolve` with no use of the inception; `scan` finds a resource for the published external identity and marks a spent one; `balances` sums each state apart.

### Implementation for User Story 1

- [X] T039 [US1] Implement `RpcKeyStateReader` (`eth_getLogs` of `KeyStateSet` with the account address on the home chain, from the deployment block of the factory, and `WrongChain`), the check of the key events of `data-model.md` Key state, and `Wallet::resolve` with the five steps of `contracts/formats.md` (Identifier string) in `crates/wallet/src/resolver.rs` (FR-006, FR-028).
- [X] T040 [P] [US1] Implement `RpcChainReader` in `crates/wallet/src/chain.rs` (D9): `eth_getLogs` of `ActionExecuted`, `DiscoveryPayload` and `ResourcePayload` of the verifier in block ranges from the deployment block, events in chain order, and `Reorged` if the block of the cursor is no longer in the chain. It keeps `data-model.md` Wallet store.chain and asks for no single path or nullifier.
- [X] T041 [US1] Implement `Wallet::create_identity` and `Wallet::identifier_string` in `crates/wallet/src/identity.rs`: the identity with the next free index, its inception in `data-model.md` Wallet store.identities and Wallet store.key_events, and no transaction (FR-001, FR-003, FR-005, FR-026).
- [X] T042 [US1] Implement `Wallet::scan` for the published external identity of each key event in `crates/wallet/src/scan.rs`: read the `ChainReader`, keep the commitment tree with `anoma_arm::belt::Belt`, find resources with `GrumpkinDiscovery`, and keep them in `data-model.md` Wallet store.resources with the Resource transitions of data-model.md (found, unspent, spent by someone else). Return a report.
- [X] T043 [US1] Implement `Wallet::balances` and `Wallet::transfer` in `crates/wallet/src/transaction.rs`: resolve `to`, bind its external identity as data-model.md External identity defines the resource (value ref, nullifier key commitment, app data), send the partial transaction with its fee, and keep it in `data-model.md` Wallet store.transactions with the Transaction transitions of data-model.md. `InsufficientFunds` names the kind, the need and the quantity there (FR-007, FR-008, FR-013).
- [X] T044 [US1] Add the commands `identity new`, `identity add`, `identity list`, `identity show`, `resolve`, `scan`, `balance` and `transfer` of `contracts/cli.md` in `crates/wallet-cli/src/main.rs`. Each command calls one operation of the library (FR-020). The phrase and the store secret come only from a prompt with no echo or from a file (FR-021), and `identity new` shows the phrase one time.
- [X] T045 [US1] Write the tests of the commands in `crates/wallet-cli/tests/cli.rs`, with the binary at `env!("CARGO_BIN_EXE_anoma-wallet")`: the exit codes 0, 1 and 2; no option or environment variable takes a secret; `identity new` with `--store-secret-file` prints the phrase one time and the identifier string; an error prints one line that names the failed item.

**Checkpoint**: US1 works alone. A user receives tokens at an identifier with no funds.

---

## Phase 4: User Story 2 - Spend tokens with many intents open (Priority: P2)

**Goal**: Any number of intents and transfers of one identity stay open at the same time, and no intent links to the identifier.

**Independent Test**: Create intents over different tokens of one identity, make a transfer while the intents are open, and let a solver fill the intents in any order (`wallet_intents.rs`).

### Tests for User Story 2

- [X] T046 [P] [US2] Write the end-to-end test `crates/integration-test/tests/wallet_intents.rs` (`slow-tests`): eight intents over different tokens and one transfer of one identity, filled by the solver in a random order, each settles (SC-003); no key in a payload matches a published external identity (SC-012); of two intents on the same token, one settles and the wallet shows the other as void (US2, scenario 3).
- [X] T047 [P] [US2] Write the unit tests `crates/wallet/tests/intents.rs`: each intent binds a new `j`, and no two intents share a key (FR-025); no key of an intent is a key of the published external identity; `scan` finds the resources of the unpublished external identities; an intent becomes settled or void as data-model.md (State transitions, Intent) says.

### Implementation for User Story 2

- [X] T048 [US2] Implement `Wallet::create_intent` in `crates/wallet/src/intents.rs`: take the next `j` in `data-model.md` Wallet store.unpublished_identities, derive the unpublished external identity of the current key event (D6), bind it in the terms and the payload with `anoma-intent`, reserve the offered resources, keep the intent in `data-model.md` Wallet store.intents, and put it in the pool (FR-009, FR-025).
- [X] T049 [US2] Extend `Wallet::scan` in `crates/wallet/src/scan.rs`: find the resources of the unpublished external identities of each key event, and settle or void the intents and the transactions with the Intent and Transaction transitions of data-model.md.
- [X] T050 [US2] Add the commands `intent new` and `intent list` of `contracts/cli.md` in `crates/wallet-cli/src/main.rs`. Extend `crates/wallet-cli/tests/cli.rs` with a test of each new command: its exit code, its one-line error, and no secret taken from an option or an environment variable.

**Checkpoint**: US1 and US2 work alone.

---

## Phase 5: User Story 3 - Rotate the keys after a theft and keep the tokens (Priority: P3)

**Goal**: The user rotates with the recovery phrase, any party submits the rotation, and the wallet moves the tokens to the new keys through solvers. The identity stays the same on each chain (FR-028).

**Independent Test**: Copy the wallet store, rotate with the recovery phrase, and check that the copy cannot rotate, that the tokens move to the new keys, and that a new transfer binds the new external identity (`wallet_rotation.rs`).

### Tests for User Story 3

- [X] T051 [P] [US3] Write the end-to-end test `crates/integration-test/tests/wallet_rotation.rs` (`slow-tests`), as the row of quickstart.md and the US3 scenarios 1 to 5, 8 and 9 describe it: the copy of the store cannot rotate or set keys (SC-002); a party with no link to the identity creates the account and rotates it in that order; the moves settle through the solver, and no account of the identity sends a transaction (SC-007); a new transfer binds the new external identity, also with the old identifier string (SC-005); after the moves, no earlier key spends a moved resource (SC-004).
- [X] T052 [P] [US3] Write the end-to-end test `crates/integration-test/tests/wallet_planned_rotation.rs` (`slow-tests`): after a planned rotation with open intents, the intents stay open and settle (SC-011), and the other resources move (US3, scenario 6).
- [X] T053 [P] [US3] Write the end-to-end test `crates/integration-test/tests/wallet_home_chain.rs` (`slow-tests`) with two anvil chains of different chain IDs from `crates/integration-test/src/chain.rs`: the factory is on the home chain and the verifier on the settlement chain; a sender on the settlement chain sends tokens to one identifier before and after a rotation on the home chain; each resource binds the external identity that is current on the home chain, and the settlement chain has no account of the identity (FR-028, SC-014).
- [X] T054 [P] [US3] Add the `KeyEventSubmitter` suite for `EthereumKeyEventSubmitter` on anvil to `crates/integration-test/tests/wallet_rpc_interfaces.rs` (`slow-tests`): a rotation of an account with no code creates and rotates it; a second submission gives `AlreadyApplied`; a changed field gives `InvalidRotationSignature`; a provider of another chain gives `WrongChain`.
- [X] T055 [P] [US3] Write the unit tests `crates/wallet/tests/rotation.rs`: a wrong phrase gives `WrongPhrase` before any write; after a rotation the store holds no key of a later key event; a copy of the store cannot rotate (FR-011); a theft rotation moves the resources of open intents and lists the voided intents, and a planned rotation leaves them (FR-012); one move for each resource by default; a late resource of an earlier key moves with the fee policy of its kind, or gives `NoFeePolicy` (FR-014); `exposed_resources` lists each resource that an earlier key can spend and each resource spent by someone else (FR-015); a key event that a reorg removes goes back to signed and is submitted again; a key event of another wallet with the same sequence number becomes superseded; the scan report gives the age in blocks of each open move and whether its pool entry has expired; of two moves of the same resources, one settles and the wallet marks the other as failed.
- [X] T056 [P] [US3] Write the unit tests `crates/wallet/tests/follow_rotation.rs`: the scan reports a key event on the home chain that the wallet did not make; with the phrase, `follow_rotation` derives the same key event, keeps it and moves the resources of the earlier keys; a key event that the phrase does not derive gives `ForeignKeyEvent`, and the wallet keeps nothing; a phrase of another identity gives `WrongPhrase`.

### Implementation for User Story 3

- [X] T057 [US3] Implement `EthereumKeyEventSubmitter` and `Wallet::submit_key_event` in `crates/wallet/src/submit.rs`: on the home chain, `createAccount` with the inception if the account has no code, then `rotate`; decode the reverts with the bindings; `AlreadyApplied` and `WrongChain` (FR-026, FR-027).
- [X] T058 [US3] Implement `Wallet::rotate` in `crates/wallet/src/rotation.rs`, as data-model.md (Rotation) describes it: check the phrase, derive key event `n + 1` with `data-model.md` Key event.sequence_number and Key event.next_key_digest from the owner key of `n + 2`, sign with `anoma-account`, keep it in `data-model.md` Wallet store.key_events with the Key event transitions of data-model.md, and return the signed key event and the moves for the reason (FR-010, FR-011, FR-012, FR-024).
- [X] T059 [US3] Implement the moves in `crates/wallet/src/transaction.rs`: `Wallet::send_moves`, one move for each resource by default and joined moves on request (D8), `Wallet::set_fee_policy` with `data-model.md` Wallet store.fee_policies, `Wallet::exposed_resources`, and the send again of a move whose pool entry expired or the replacement of a move by a new move of the same resources with a higher fee, with the block of submission and the pool expiry of each transaction in `data-model.md` Wallet store.transactions (FR-013, FR-015).
- [X] T060 [US3] Implement `Wallet::cancel_intent` in `crates/wallet/src/intents.rs`: a move of the offered resources; the intent is cancelled when the move settles (data-model.md, State transitions, Intent).
- [X] T061 [US3] Extend `Wallet::scan` in `crates/wallet/src/scan.rs`: find the late resources of each earlier key event and move them with the fee policy of their kind, report `NoFeePolicy`, report the resources that someone else spent first, mark a key event as superseded if the home chain has another one with its sequence number, and report each later key event on the home chain that the wallet did not make (FR-014, FR-015).
- [X] T062 [US3] Implement `Wallet::follow_rotation` in `crates/wallet/src/rotation.rs`: for each key event on the home chain after the last one in the store, derive it from the phrase, check that it equals the key event on the home chain (`data-model.md` Key event.external_identity and Key event.next_key_digest), keep it in `data-model.md` Wallet store.key_events, and move the resources of the earlier keys. A key event that the phrase does not derive means that someone else has the phrase: `ForeignKeyEvent`, and the wallet keeps nothing.
- [X] T063 [US3] Add the commands `rotate`, `key-event submit` (with `--keystore` or `--private-key-file` and `--home-rpc-url`, and no wallet store), `move list`, `move send`, `fee-policy set`, `intent cancel` and `identity follow` of `contracts/cli.md` in `crates/wallet-cli/src/main.rs`. Extend `crates/wallet-cli/tests/cli.rs` with a test of each new command: its exit code, its one-line error, and no secret taken from an option or an environment variable.

**Checkpoint**: US1 to US3 work alone, also with a settlement chain apart from the home chain.

---

## Phase 6: User Story 4 - Restore every key from the recovery phrase (Priority: P4)

**Goal**: From the phrase alone, the wallet restores each identity with its current and earlier keys.

**Independent Test**: Rotate an identity several times with tokens under each key, delete the wallet, restore from the phrase alone, and spend each token (`wallet_restore.rs`).

### Tests for User Story 4

- [X] T064 [P] [US4] Write the end-to-end test `crates/integration-test/tests/wallet_restore.rs` (`slow-tests`): rotate three times with tokens under each key, delete the store, restore from the phrase, and spend each token of the four owner keys (SC-001); a phrase with no use restores nothing and creates nothing (US4, scenario 2).
- [X] T065 [P] [US4] Write the unit tests `crates/wallet/tests/restore.rs` with the memory implementations: the restore stops after 20 identities in a row with no account and no resource, and after 20 unpublished external identities in a row with no resource (D7); it finds an identity that received resources with no account; it derives each key event up to the sequence number on the home chain; it refuses a store that is not empty.

### Implementation for User Story 4

- [X] T066 [US4] Implement `Wallet::restore` for an owner phrase in `crates/wallet/src/restore.rs`, as data-model.md (Restore) describes it: read the key state on the home chain, derive each key event, scan the settlement chain for each key event and its unpublished external identities, and use the gaps of D7 (FR-016, FR-017).
- [X] T067 [US4] Add the command `restore` of `contracts/cli.md` in `crates/wallet-cli/src/main.rs`. Extend `crates/wallet-cli/tests/cli.rs` with a test of it: its exit code, its one-line error, and the phrase only from a prompt or a file.

**Checkpoint**: US1 to US4 work alone.

---

## Phase 7: User Story 5 - Issue tokens of a kind that never changes (Priority: P5)

**Goal**: An issuer identity from its own phrase mints tokens of one kind, and no one can rotate it.

**Independent Test**: Create an issuer identity, mint at two times, check that both mints have one kind and that the issuer cannot rotate (`wallet_issuer.rs`).

### Tests for User Story 5

- [X] T068 [P] [US5] Write the end-to-end test `crates/integration-test/tests/wallet_issuer.rs` (`slow-tests`): create an issuer, mint at two times, and check that both mints have one kind (SC-006); a rotation of the issuer account reverts with `NextKeyMismatch`.
- [X] T069 [P] [US5] Write the unit tests `crates/wallet/tests/issuer.rs`: the issuer key comes from role 5 at index 0; an owner phrase never gives it; the next key digest is zero; `create_issuer` returns the warning of FR-019; `rotate` of an issuer gives `IssuerCannotRotate`; `restore` with the kind issuer restores the issuer identity.

### Implementation for User Story 5

- [X] T070 [US5] Implement `Wallet::create_issuer` and `Wallet::mint` in `crates/wallet/src/issuer.rs`: the issuer identity with `data-model.md` Wallet store.identities.kind `issuer` and a zero `data-model.md` Key event.next_key_digest, the warning of FR-019, and a mint as a partial transaction with a fee of `data-model.md` Wallet store.transactions.kind `mint` (FR-018, FR-019).
- [X] T071 [US5] Extend `Wallet::restore` in `crates/wallet/src/restore.rs` with the kind issuer: role 5 for the owner key and a zero next key digest (data-model.md, Restore).
- [X] T072 [US5] Add the commands `issuer new`, `mint` and `restore --issuer` of `contracts/cli.md` in `crates/wallet-cli/src/main.rs`. Extend `crates/wallet-cli/tests/cli.rs` with a test of each new command: its exit code, its one-line error, the warning of FR-019 for `issuer new`, and no secret taken from an option or an environment variable.

**Checkpoint**: All user stories work alone.

---

## Phase 8: Polish & Cross-Cutting Concerns

**Purpose**: Measurements, documentation and the final checks.

- [X] T073 [P] Add the benchmark `crates/integration-test/benches/rotation_times.rs` with its `[[bench]]` entry (`required-features = ["slow-tests"]`) in `crates/integration-test/Cargo.toml` and a recipe `crates-rotation-times` in `justfile` (D13): the time from the start of a rotation to the settlement of its moves for 1, 8 and 32 tokens (SC-008), the scan time against the number of discovery keys, and the restore time of an identity that rotated three times, printed as a Markdown table.
- [ ] T074 Run `just crates-rotation-times` and the gas snapshot on the reference device, and record the tables with the device and the date in D13 and D4 of `specs/001-identity-and-keys/research.md`.
- [X] T075 [P] Write a test in `crates/wallet/tests/secrets.rs` that formats each `Error` variant and each secret type with `Display` and `Debug` and finds no byte of the test secrets in the output (FR-021).
- [X] T076 [P] Update `README.md`: the layout and components tables with `anoma-wallet` and `anoma-wallet-cli`, and the use of the command-line wallet.
- [X] T077 [P] Update the Project Structure in `specs/001-identity-and-keys/plan.md` with the files that the tasks added: `crates/wallet/src/error.rs`, `crates/wallet/src/scan.rs`, `crates/wallet/src/testing.rs` and `crates/bindings/src/deployments.rs`.
- [ ] T078 Run the checks and the walk-through of `specs/001-identity-and-keys/quickstart.md`: `just all-check`, `just crates-test-slow -p anoma-integration-test`, and the manual walk-through on anvil.
  - Done on anvil with the contracts of `contracts/src` deployed: `identity new`, `issuer new`, `rotate 0 --reason theft --out` of an identity with no resources, `key-event submit` (the relayer creates the account and rotates it), `resolve` (sequence 1), `scan`, `restore` (identity 0 at sequence 1, with its account) and `restore --issuer` (the identifier that `issuer new` showed).
  - `just crates-test-slow -p anoma-integration-test` passes (the recipe runs the slow tests of the whole workspace). `just all-check` passes up to `indexer-check`, which needs pnpm 9.15.9 and the packages of `indexer/pnpm-lock.yaml`: neither is on this machine.
  - Left: `indexer-check`, and the steps that need a solver and an intent pool (`transfer`, `scan` with a balance of 5, `rotate` with moves, and `scan` after the rotation). Spec 002 adds the solver and the local pool: run these steps after its branch is in `next` and `next` is merged into this branch.

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: no dependency. T001 needs the user's permission for the fetch.
- **Foundational (Phase 2)**: needs Setup. It blocks each user story.
- **User stories (Phases 3 to 7)**: each needs Foundational.
- **Polish (Phase 8)**: T073 and T074 need US3 and US4. The other Polish tasks need the stories that they describe.

### User Story Dependencies

- **US1 (P1)**: only Foundational. The other stories use its `resolve`, `scan`, `transfer` and the RPC implementations.
- **US2 (P2)**: needs US1 (`scan`, the transfer of scenario 2).
- **US3 (P3)**: needs US1. T052 and T060 also need the intents of US2. T053 needs the separate settlement chain of T015.
- **US4 (P4)**: needs US1 and the rotation of US3, because the restore must find the keys of earlier key events.
- **US5 (P5)**: needs US1. T071 needs T066 of US4.

### Within Phases 1 and 2

- T001 → T002 → T003 and T004.
- T005 and T006 → T007 → T008 and T009 → T010 → T011 → T012 → T013.
- T011 → T014 → T015.
- T016 → T019 → T020 (both touch `crates/intent`); T016 → T021 → T022 (both touch `crates/solver`).
- T024 → T025; T026 → T027; T025 → T027.
- T028 → T029, T030, T031 → T032 → T033 → T034 → T035.

### Within Each User Story

- The tests come first and must fail before the implementation.
- The interfaces before the operations, the operations before the commands.
- Tasks on the same file run in the order of their IDs: `scan.rs` (T042, T049, T061), `transaction.rs` (T035, T043, T059), `intents.rs` (T048, T060), `rotation.rs` (T058, T062), `restore.rs` (T066, T071), `crates/wallet-cli/src/main.rs` (T044, T050, T063, T067, T072) and `crates/integration-test/tests/wallet_rpc_interfaces.rs` (T037, T054).

### Parallel Opportunities

- Phase 1: T004 next to T003.
- Phase 2: T005 and T006; T017 and T018 next to the account tasks; T023, T024 and T026; T029, T030 and T031.
- Each story: all test tasks marked [P].
- After US1: US2 and the parts of US3 and US5 that do not need US2 can run in parallel.

---

## Parallel Example: Phase 2

```bash
Task: "Write the forge tests of the account in contracts/test/P256Account.unit.t.sol"
Task: "Write the forge tests of the factory in contracts/test/P256AccountFactory.unit.t.sol"
Task: "Update CONTEXT.md (D12)"
Task: "Add the value FeePayload to the hash domain in crates/arm/src/hash.rs"
Task: "Write the derivation tests in crates/wallet/tests/derivation.rs"
```

## Parallel Example: User Story 1

```bash
Task: "Write the end-to-end test crates/integration-test/tests/wallet_receive.rs"
Task: "Write crates/integration-test/tests/wallet_rpc_interfaces.rs"
Task: "Write the unit tests crates/wallet/tests/receive.rs"
```

## Parallel Example: User Story 3

```bash
Task: "Write the end-to-end test crates/integration-test/tests/wallet_rotation.rs"
Task: "Write the end-to-end test crates/integration-test/tests/wallet_planned_rotation.rs"
Task: "Write the end-to-end test crates/integration-test/tests/wallet_home_chain.rs"
Task: "Write the unit tests crates/wallet/tests/rotation.rs"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Phase 1: Setup.
2. Phase 2: Foundational. It is the largest phase, because the account change, the renames and the solver fee are prerequisites of each story.
3. Phase 3: US1.
4. **Stop and check**: `wallet_receive.rs` passes, and a user receives tokens at an identifier with no funds.

### Incremental Delivery

1. Setup and Foundational: the account, the renames, the fee and the wallet core.
2. US1: receive (MVP).
3. US2: intents.
4. US3: rotation, with the home chain on a separate chain.
5. US4: restore.
6. US5: issuer.
7. Polish: measurements and documentation.

Each step ends with `just all-check` and the slow tests of its story, and it keeps the earlier stories working.

---

## Notes

- [P] tasks touch other files and need no open task.
- The [Story] label maps a task to its user story.
- Commit after each task or each group of tasks, signed, with a subject only.
- Each new crate needs no `[patch]` with a path.
- The independent review of the derivation (constitution X, D5) and the multi-party setup of the verifying keys are needed before a production deployment. They are not tasks of this feature.

---

description: "Task list of the feature Prove the Token Logic With the Jolt zkVM in Its Own Workspace"
---

# Tasks: Prove the Token Logic With the Jolt zkVM in Its Own Workspace

**Input**: Design documents from `specs/005-jolt-prover/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: Constitution IX asks for full unit test coverage of new code. The spec gives an independent test for each user story, and FR-010 and FR-014 name the fast and the slow tests. So each story has its tests, written before the code.

**Organization**: The tasks are in groups for each user story, so that each story can be built and tested alone.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (other files, no dependency on an open task).
- **[Story]**: The user story of the task (US1 to US3).
- Each task names its files. Paths are from the repository root.

## Conventions for each task

- Rust code follows `conventions:code-style` and `conventions:rust-blockchain-conventions`: `thiserror` in the library crates, `anyhow` with context in tests and binaries, rstest cases, one-line docs.
- Each Cargo command in `jolt/` runs with `--locked`, and no task runs `cargo update` (research D4). A task that must change `jolt/Cargo.lock` says so.
- A task is done when `just all-check` passes. A task of the slow tests also needs `just jolt-test-slow`.
- The pinned revision is `a065660bbb3780b71292a04c9d8520a0dbac2303` (research D2). Every Jolt dependency uses the URL `https://www.github.com/a16z/jolt` (research D3).
- One change in each commit, signed with `git commit -S`, with no trailer.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: The workspace, its pins and its crates in the layout of arm-risc0 (research D14).

- [ ] T001 Create `jolt/rust-toolchain.toml` with channel 1.99.1, profile minimal, the components cargo, rustc, clippy and rustfmt, and the target `riscv64imac-unknown-none-elf` (research D9)
- [ ] T002 Create the workspace manifest `jolt/Cargo.toml`: resolver 3, edition 2024, members `arm_core`, `arm_gadgets`, `arm`, `arm_circuits/token_logic`, `arm_circuits/token_logic/witness`, `arm_circuits/token_logic/guest` and `arm_tests`; workspace dependencies on the Jolt crates of plan.md at the pinned revision from `https://www.github.com/a16z/jolt`; the `[patch.crates-io]` of `ark-ff`, `ark-ec`, `ark-serialize` and `ark-bn254` on branch `dev/twist-shout` (research D4); the `[patch."https://github.com/a16z/jolt"]` of the eight crates of research D3, with one comment line that explains the second URL; the profiles `guest` and `test` of the Jolt manifest at the pinned revision
- [ ] T003 [P] Create the `no_std` crates `anoma-rm-jolt-core` in `jolt/arm_core/`, `anoma-rm-jolt-gadgets` in `jolt/arm_gadgets/` and `token-logic-witness` in `jolt/arm_circuits/token_logic/witness/`, each with a feature `host` that turns on the features `host` of `jolt-inlines-sha2` and `jolt-inlines-p256`; and the guest crate `token-logic-guest` in `jolt/arm_circuits/token_logic/guest/Cargo.toml`, `src/lib.rs` and `src/main.rs`, after `examples/mdoc-verify/guest` of the pinned revision, with a `#[jolt::provable]` entry point `token_logic` with the witness and the output of contracts/guest-program.md and a body that panics
- [ ] T004 [P] Create the prover crate `anoma-rm-jolt` in `jolt/arm/Cargo.toml` and `jolt/arm/src/lib.rs`, with the features `zk` and `akita` that turn on the features of the same name in `jolt-prover` and `jolt-verifier` (research D5); the crate `token-logic` in `jolt/arm_circuits/token_logic/`; and the test crate `anoma-rm-jolt-tests` in `jolt/arm_tests/` with the feature `slow-tests`. Both forward `zk` and `akita` to `anoma-rm-jolt`
- [ ] T005 Write `jolt/Cargo.lock` with `cargo generate-lockfile` in `jolt/` (this task makes the lock file). Check that it has one copy of each Jolt crate, one copy of each arkworks crate and no crate at `b30f2fe`. If the result differs from the probe, update research D3 and D4 first
- [ ] T006 Add the variables `jolt_rev` and `jolt_prefix` (default `~/.jolt/<jolt_rev>`, overridden by `JOLT_PREFIX`) and the recipe `jolt-tooling` to `justfile`: it runs `cargo install --git https://github.com/a16z/jolt --rev {{ jolt_rev }} --locked jolt --root {{ jolt_prefix }}` from `jolt/` when `{{ jolt_prefix }}/bin/jolt` does not exist, and does nothing else (contracts/recipes.md)

**Checkpoint**: `cargo check --locked` passes in `jolt/` for each of the four feature sets of `anoma-rm-jolt`.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: The test fixtures and the dependency checks that User Story 2 and User Story 3 need.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete

- [ ] T007 Add `sha2` 0.11.1 and `p256` as dependencies of `jolt/arm_tests/Cargo.toml` and check them with `cargo check --locked --tests --features host -p anoma-rm-jolt-tests` (research D7). This task changes `jolt/Cargo.lock`
- [ ] T008 [P] Write the test fixtures in `jolt/arm_tests/src/fixtures.rs`: the owner key, the issuer key and their signatures, `NULLIFIER_KEY` 42, `ACTION_TREE_ROOT` 77, and the owned and the ephemeral token, as `circuits/crates/token_logic/src/main.nr` defines them, plus a function that signs any root with a test key through `p256`
- [ ] T009 [P] Write the reference statement hash in `jolt/arm_tests/src/reference.rs`: SHA-256 with `sha2` of one domain byte and the inputs as 32 big-endian bytes, cut to the low 253 bits, and the derived values of data-model.md, Derived values (spec 006, research D1; research D7)

**Checkpoint**: Foundation ready. The user stories can start.

---

## Phase 3: User Story 1 - Build Jolt as part of anoma-local (Priority: P1) 🎯 MVP

**Goal**: One command installs the pinned tools, and one command checks the workspace. `all-check` and CI run it. The main workspace does not change.

**Independent Test**: On a machine without the Jolt tools, `just jolt-tooling` and `just jolt-check` pass, a second `just jolt-tooling` does nothing, and `git diff next -- Cargo.lock` is empty (quickstart.md, steps 1 to 3).

### Tests for User Story 1

- [ ] T010 [US1] Add the checks of the lock file to `justfile` as the recipe `jolt-lock-check`: `jolt/Cargo.lock` has no duplicate name among the `jolt-*`, `akita-*` and `ark-*` packages, and the revision of its Jolt packages is `jolt_rev`. It fails with a message that names the crate or the revision

### Implementation for User Story 1

- [ ] T011 [US1] Add the recipes `jolt-fmt-check`, `jolt-lint` (clippy with `--all-targets --no-deps -- -Dwarnings` for each of the four feature sets of research D5), `jolt-build` (the host for each feature set, then the guest program through `jolt-host` with `JOLT_PATH={{ jolt_prefix }}/bin/jolt`) and `jolt-test` (`cargo nextest run --locked` of the fast tests) to `justfile`. Each recipe that needs the `jolt` binary fails with a message that names `just jolt-tooling` when it is missing (FR-004)
- [ ] T012 [US1] Add `jolt-check: jolt-fmt-check jolt-lock-check jolt-lint jolt-build jolt-test` to `justfile`, and add `jolt-check` to `all-check`
- [ ] T013 [US1] Add a host operation `build` that builds the guest program with `jolt_host::Program` and returns it with its preprocessing for the proof mode of the build, in `jolt/arm/src/lib.rs` and `jolt/arm/src/mode.rs`, with the error cases of contracts/guest-program.md; and a fast test in `jolt/arm_tests/tests/build.rs` that builds the guest program
- [ ] T014 [US1] Create `.github/workflows/jolt.yml` with the job `Jolt Check` of contracts/recipes.md: triggers, `ubuntu-latest`, `contents: read`, checkout without persisted credentials, just and cargo-nextest, the toolchain of `jolt/rust-toolchain.toml`, the cache of `{{ jolt_prefix }}` keyed by `jolt_rev`, the Rust cache of `jolt/` with the key `jolt`, saved only on `next` and, until `jolt/` is on `next`, on the pull request of `heueristik/jolt-workspace`, then `just jolt-tooling` and `just jolt-check`
- [ ] T015 [US1] Check SC-006: `git diff next -- Cargo.lock` is empty, and `cargo tree --workspace` at the root names no `anoma-rm-jolt*` and no `token-logic*` crate. Note the result in the description of the pull request

**Checkpoint**: User Story 1 works alone: the workspace builds and CI checks it.

---

## Phase 4: User Story 2 - Prove and verify the statement of the token logic (Priority: P1)

**Goal**: The guest program checks the statement of `token_logic` with the same values, and the host proves and verifies it in each proof mode.

**Independent Test**: `just jolt-test` runs each case of acceptance scenarios 1 to 6 as plain code, and `just jolt-test-slow` proves and verifies them in the four proof modes (quickstart.md, steps 2 and 4).

### Tests for User Story 2

> Write these tests first, and check that they fail before the implementation.

- [ ] T016 [P] [US2] Write `jolt/arm_tests/tests/statement_hash.rs`: for the fixtures and for 100 random inputs from a fixed seed, each hash of `arm_core` equals the hash of the reference of T009: the statement hash for each domain of data-model.md, Derived values, and the derived values `rcm`, `psi`, commitment, nullifier key commitment, nullifier and key hash of data-model.md, Derived values
- [ ] T017 [P] [US2] Write `jolt/arm_tests/tests/statement.rs` with one rstest case of `TokenLogicWitness::constrain()` for each accepted and each rejected case of spec, User Story 2, scenarios 1 to 6: the key hash `0x1a94…f71d` of the owner, an owned token, an ephemeral token, quantity 0 without a signature, a created token, a persistent token that its issuer signs, an ephemeral token that its owner signs, a signature over the root 78, a tag of another token, a nullifier key that does not open the commitment of data-model.md `Private inputs.token.nullifier_key_commitment`, and a signature whose s is the group order minus the s of the owner signature (data-model.md `Private inputs.signature`)
- [ ] T018 [P] [US2] Write the field tests in `jolt/arm_tests/tests/field.rs`: the modulus minus 1 decodes, the modulus and `0xff…ff` fail (data-model.md, Field element), and the decoding of the public values and private inputs follows data-model.md `Public values` and `Private inputs` (`token.quantity` as u128, `token.is_ephemeral` as bool, `signer.x` and `signer.y` as 32 big-endian bytes)
- [ ] T019 [US2] Write the slow tests in `jolt/arm_tests/tests/prove.rs` behind the feature `slow-tests`, for the proof mode of the build: each accepted case of T017 proves and verifies; each change of one value of the instance (data-model.md `Public values`) makes `verify` fail; each rejected case of T017 gives no proof; a proof with the panic flag set fails `verify`; and all accepted consumed cases have the same trace length and RAM size (FR-011, FR-014, SC-003, SC-004)

### Implementation for User Story 2

- [ ] T020 [US2] Write the domains of data-model.md, Derived values, as constants in `jolt/arm_core/src/hash.rs`, with the numbers of `crates/arm/src/hash.rs`
- [ ] T021 [P] [US2] Implement the decoding of field elements with the modulus check in `jolt/arm_core/src/field.rs` (data-model.md, Field element)
- [ ] T022 [US2] Implement the statement hash with `Sha256::digest` of `jolt-inlines-sha2` in `jolt/arm_core/src/hash.rs` (research D7)
- [ ] T023 [US2] Implement the commitment, the nullifier key commitment and the nullifier in `jolt/arm_core/src/resource.rs`, after `circuits/crates/arm/src/resource.nr` (data-model.md, Derived values; check 2 of the run outcome)
- [ ] T024 [US2] Implement the key hash, the rule on s and the ECDSA check on P-256 over the SHA-256 hash of the root in `jolt/arm_gadgets/src/authority.rs`, with `jolt-inlines-sha2` and `jolt-inlines-p256` (data-model.md `Private inputs.signer.x`, `Private inputs.signer.y`, `Private inputs.signature`; FR-009)
- [ ] T025 [US2] Write the `LogicInstance` in `jolt/arm_core/src/logic_instance.rs` and the trait `LogicCircuit` in `jolt/arm_core/src/resource_logic.rs`; implement `TokenLogicWitness` and its `constrain()` with the checks of data-model.md, Run outcome, in `jolt/arm_circuits/token_logic/witness/src/lib.rs`; and make the entry point `token_logic` in `jolt/arm_circuits/token_logic/guest/src/lib.rs` read the witness as untrusted advice, call `constrain()` and return the instance (research D6, D14)
- [ ] T026 [US2] Implement the witness as untrusted advice and the output as the instance in `jolt/arm/src/io.rs` (data-model.md `Public values`, `Private inputs`), the fixed trace length and RAM size with `ProverConfig::from_padded_dimensions` in `jolt/arm/src/config.rs` (research D8), and the operations `prove` and `verify` of contracts/guest-program.md in `jolt/arm/src/lib.rs` and `jolt/arm/src/mode.rs`, after `crates/jolt-prover/tests/zk_e2e.rs` and `crates/jolt-prover/tests/akita_zk_e2e.rs` of the pinned revision. `verify` rejects a set panic flag, an output that is not the given instance, and a trace length or RAM size other than the fixed values
- [ ] T027 [US2] Add the recipe `jolt-test-slow` to `justfile`: `cargo nextest run --locked --release -p anoma-rm-jolt-tests --features slow-tests` once for each of the four feature sets of research D5
- [ ] T028 [US2] Add the job `Jolt Slow Tests` to `.github/workflows/jolt.yml`: only on a push to `main` and on a pull request into `main`, with the same setup as `Jolt Check`, then `just jolt-test-slow` (contracts/recipes.md)

**Checkpoint**: User Stories 1 and 2 work: the fast tests check the statement, and the slow tests prove it in the four proof modes.

---

## Phase 5: User Story 3 - Measure the proof modes on the reference device (Priority: P2)

**Goal**: One command prints the measurement table of FR-015, and the research records it next to UltraHonk.

**Independent Test**: `just jolt-prove-times` prints a row for each proof mode and thread count, with each value (quickstart.md, step 5).

### Tests for User Story 3

- [ ] T029 [US3] Write a fast test in `jolt/arm_circuits/token_logic/tests/measurement_row.rs` that runs the row format of the measurement binary on fixed values and checks the columns of data-model.md, Measurement row

### Implementation for User Story 3

- [ ] T030 [US3] Implement the measurement in `jolt/arm_circuits/token_logic/src/lib.rs` and the binary `prove_times` in `jolt/arm_circuits/token_logic/src/main.rs` after research D11, with the fixture of a consumed persistent token from `anoma-rm-jolt-tests`, and contracts/guest-program.md: build, trace and preprocess once, prove and verify three times, the medians, the cycles and the fixed trace length, the peak memory with `libc::getrusage` (bytes on macOS, KiB on Linux), the proof size under `bincode` with the standard configuration, and the thread count from `RAYON_NUM_THREADS`
- [ ] T031 [US3] Add the recipe `jolt-prove-times` to `justfile`: it prints the header with the device (`sysctl -n machdep.cpu.brand_string` on macOS, `/proc/cpuinfo` on Linux), the memory, the date and `jolt_rev`, then runs `prove_times` in release for each of the four feature sets, with all threads and with `RAYON_NUM_THREADS=1`
- [ ] T032 [US3] Run `just jolt-prove-times` and `just crates-prove-times` on the reference device, and record the table, the UltraHonk row of the logic proof of the consumed token, the device and the date in the Results section of `specs/005-jolt-prover/research.md` (SC-005)

**Checkpoint**: All user stories work.

---

## Phase 6: Polish & Cross-Cutting Concerns

**Purpose**: Documentation, the CI times and the final check.

- [ ] T033 [P] Write `jolt/README.md`: in the first paragraph, that the workspace is an experiment that no part of the stack uses (research D13); the proof modes and what each assumes (research D12); the commands of contracts/recipes.md; and the reason for the second URL (research D3)
- [ ] T034 [P] Add the row for `jolt/` to the components table of `README.md`, and the Jolt tools to its section on tools
- [ ] T035 [P] Add the terms zkVM, guest program and proof mode to the section Proofs of `CONTEXT.md`, as the spec defines them
- [ ] T036 Record in the Results section of `specs/005-jolt-prover/research.md` the time of `just jolt-tooling`, and the time of the job `Jolt Check` with no cache and with the cache of an earlier run, from the runs of the pull request (SC-001)
- [ ] T037 Run each step of `specs/005-jolt-prover/quickstart.md` on the reference device, and run `just all-check`

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: no dependency. T005 needs T002 to T004.
- **Foundational (Phase 2)**: needs Phase 1. T007 needs T005.
- **User Story 1 (Phase 3)**: needs Phase 1. It does not need Phase 2.
- **User Story 2 (Phase 4)**: needs Phase 2 and T011 to T013 of User Story 1 (the recipes and the operation `build`).
- **User Story 3 (Phase 5)**: needs the operations `prove` and `verify` of T026.
- **Polish (Phase 6)**: T033 to T035 can start after Phase 1. T036 needs a pull request with T014. T037 needs all tasks.

### Within User Story 2

- T016 to T019 (tests) before T020 to T026.
- T020 before T022. T021 and T022 before T023. T023 and T024 before T025. T025 before T026.
- T019 and T026 before T027 and T028.

### Parallel Opportunities

- T003 and T004.
- T008 and T009.
- T016, T017 and T018.
- T021 with T020.
- T033, T034 and T035.

## Parallel Example: User Story 2

```text
Task: "T016 [US2] Write jolt/arm_tests/tests/statement_hash.rs"
Task: "T017 [US2] Write jolt/arm_tests/tests/statement.rs"
Task: "T018 [US2] Write jolt/arm_tests/tests/field.rs"
```

## Implementation Strategy

### MVP First (User Story 1)

1. Phase 1: the workspace, the lock file and `jolt-tooling`.
2. Phase 3: the recipes, the guest build and CI. The guest program has an empty body.
3. Stop and check: quickstart.md, steps 1 to 3. This gives the build that the user asked for.

### Incremental Delivery

1. Setup and User Story 1: the workspace builds in CI.
2. Phase 2 and User Story 2: the statement, the fast tests and the slow tests of the four proof modes.
3. User Story 3: the measurement and the results.
4. Polish: documentation and CI times.

Each step is one or more commits on the branch `heueristik/jolt-workspace`. Its pull request into `next` stays open until the prover switch (spec, Assumptions).

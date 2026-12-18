# Implementation Plan: Prove the Token Logic With the Jolt zkVM in Its Own Workspace

**Branch**: `heueristik/jolt-workspace` | **Date**: 2026-12-18 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/005-jolt-prover/spec.md`

## Summary

The feature adds the folder `jolt/`: an own Cargo workspace that builds the Jolt zkVM at a pinned revision, a guest program that checks the statement of `token_logic`, and a host that proves and verifies it in four proof modes. Recipes, `all-check` and a CI workflow build and test it. The code stays on the branch `heueristik/jolt-workspace`, with an open pull request into `next`, until the prover switch (spec, Assumptions). A measurement gives the cycles, the prove time, the peak memory and the proof size of each proof mode on the reference device. Nothing of the stack changes.

The design in short (each decision is in [research.md](research.md)):

- `jolt/` has its own lock file and toolchain, so the patches that Jolt needs do not reach the main workspace (D1).
- The pin is the branch `whiteout/e2e`, the only revision with Akita and Whiteout (D2).
- One copy of each Jolt crate needs a second URL for the Jolt repository and a patch that maps the Jolt crates of Akita to it. A probe resolved and type-checked this layout on 2026-12-18 (D3). The arkworks patch names the branch that Jolt names, and the lock file pins the commit (D4).
- The host uses the low-level Jolt API, one build for each proof mode (D5). The guest program is a `no_std` crate. Its public values are its inputs, its private inputs are untrusted advice, and a failed check panics (D6).
- The guest program computes the statement hashes of spec 006 (SHA-256), the statement of the prover switch, with the SHA-256 inline of Jolt. Tests compare them with a reference that uses `sha2` (D7).
- Each proof uses one trace length and one RAM size, so a proof does not show a skipped signature check (D8).

## Technical Context

**Language/Version**: Rust 1.99.1, edition 2024, from `jolt/rust-toolchain.toml` (D9). The guest program builds for `riscv64imac-unknown-none-elf`. Noir, Solidity and the main crates do not change (FR-002).

**Primary Dependencies**:

- New, from GitHub, pinned by the lock file: a16z/jolt at `a065660` (`jolt-sdk`, `jolt-host`, `jolt-program`, `jolt-witness`, `jolt-prover`, `jolt-verifier`, `jolt-inlines-sha2`, `jolt-inlines-p256` and the crates that they use), LayerZero-Labs/akita at `5658dae`, and a16z/arkworks-algebra on `dev/twist-shout` at `c9058af` (D2, D3, D4). The user allowed the download of Jolt, Akita and the branch of #2603 for a measurement in this session, and chose the layout `jolt/` on 2026-12-18.
- New, from crates.io: `postcard` and `serde` (input encoding, as the guests of Jolt), `bincode` (proof size, D11), `libc` (peak memory, D11), `rand` (random test inputs), `p256` (test signatures, already in the main workspace), `sha2` 0.11.1 (the reference of the statement hash, already in the main workspace, D7).
- From the repository: no crate.

**Storage**: none.

**Testing**: `cargo nextest` for the fast tests of the guest crate (plain code with the feature `host`) and of the host. The slow tests prove and verify in release, one run for each proof mode (FR-014). Fixtures: the keys, signatures and resources of the Noir tests of `token_logic`.

**Target Platform**: arm64 macOS and Linux x86_64 (CI on `ubuntu-latest`). The reference device for the measurement is the Apple M5 Pro with 64 GB of memory (spec 001, research D13).

**Project Type**: a Rust workspace with one guest crate (library and RISC-V binary), one host crate (library, measurement binary, tests), recipes and one CI workflow.

**Performance Goals**: no target. FR-015 measures each proof mode, and the research records it next to UltraHonk (SC-005). For scale only: the Whiteout paper proves an mDOC statement with two P-256 checks in 4.35 s on one thread of an Apple M4 Max (Table 8).

**Constraints**: no change to the main workspace, its lock file, the circuits, the contracts or the indexer (FR-002); each pin by revision or by the lock file (FR-003); one copy of each Jolt and arkworks crate (D3, D4); clippy with no warning in each proof mode (FR-005).

**Scale/Scope**: one guest program, four proof modes, one measurement table.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Check | Result |
| --- | --- | --- |
| I. Permissionless | No service, no key, no operator. | Pass |
| II. Composability | The verifier, the commitment tree and the nullifier set do not change. | Pass |
| III. Information flow | The private inputs are untrusted advice (D6). Each proof of a consumed token shows the same trace length and RAM size (FR-011, D8). Only Akita with Whiteout keeps the privacy of a recorded proof without a hardness assumption (D12). No Jolt proof leaves the device. | Pass |
| IV. Client-side proving | The measurement gives the prove time of each proof mode on the reference device, with all threads and with one thread (FR-015). | Pass |
| V. Verification | The AnomaVerifier does not change. No Jolt proof goes on chain, so there is no gas to report. | Pass |
| VI. Interfaces | [contracts/guest-program.md](contracts/guest-program.md) defines the guest program, the host and the measurement binary; [contracts/recipes.md](contracts/recipes.md) defines the recipes and CI. The host is not an implementation of `CircuitProver`, because no caller of the stack uses it (spec, Non-goals). | Pass |
| VII. Simplicity | A second proof system in the repository is a second mechanism for leaf proofs. It is an experiment that no part of the stack calls, and the folder, its recipes and its workflow remove it. | Pass, with Complexity Tracking |
| VIII. Legibility | `jolt/README.md` states the aim and that no part of the stack uses the workspace (D13). `CONTEXT.md` gets the terms zkVM, guest program and proof mode. The manifest explains the second URL in one comment line (D3). | Pass |
| IX. Tests | Fast tests for each check and each failure of the guest program, also for each hash against a reference with `sha2` (D7). Slow tests for each proof mode (FR-014). | Pass |
| X. Security | The spec has the threat model. The feature adds no cryptography to the stack (D13). The prover does not run in constant time, an accepted risk of the spec, and the workspace makes no proof for a user. The statement hash uses the SHA-256 inline of Jolt, and tests compare it with the `sha2` crate (D7). | Pass |
| XI. Compatibility | No format that more than one party or version reads. | Pass |
| Governance | The spec states the changes of tested behaviour: the `justfile`, a workflow, `README.md`, `CONTEXT.md`. Each decision is in research.md, with its sources. The workspace commits no built artifact (no ELF, no key), so the rebuild check does not apply. `jolt-check` is in `all-check`; `jolt-test-slow` runs in CI only for `main`, as `groth16-verifier-check` (D10). The licenses: Jolt Apache-2.0 and MIT (`LICENSE-APACHE`, `LICENSE-MIT`), Akita Apache-2.0 (GitHub), the arkworks fork Apache-2.0 and MIT. `sha2` is Apache-2.0 or MIT. | Pass |

Re-check after Phase 1: the data model and the contracts add no mechanism and no MUST violation. The verify operation checks the trace length and the RAM size of D8, so FR-011 holds also for a proof that another prover made. The result stays the same.

## Project Structure

### Documentation (this feature)

```text
specs/005-jolt-prover/
├── plan.md              # This file
├── research.md          # D1–D13 and the results
├── data-model.md        # Inputs, derived values, proof modes, measurement row
├── quickstart.md        # Commands that check the feature
├── contracts/
│   ├── guest-program.md # Guest program, host, measurement binary
│   └── recipes.md       # Recipes and CI
├── checklists/
│   └── requirements.md
└── tasks.md             # Made by /speckit-tasks
```

### Source Code (repository root)

```text
jolt/
├── Cargo.toml               # Workspace: members, [patch.crates-io] for arkworks (D4), [patch."https://github.com/a16z/jolt"] (D3)
├── Cargo.lock
├── rust-toolchain.toml      # 1.99.1, riscv64imac-unknown-none-elf (D9)
├── README.md                # Aim, status, commands, the second URL
├── token-logic/             # anoma-jolt-token-logic: the guest program
│   ├── Cargo.toml           # features: guest (no_std build), host (inlines on the host)
│   ├── src/
│   │   ├── lib.rs           # #[jolt::provable] token_logic, the checks as plain functions
│   │   ├── main.rs          # The RISC-V binary
│   │   ├── field.rs         # Field elements: decoding with the modulus check
│   │   ├── hash.rs          # The statement hash of spec 006 and its domains (D7)
│   │   ├── resource.rs      # Commitment, nullifier key commitment, nullifier
│   │   └── signer.rs        # Key hash, low-s rule, ECDSA on P-256 over SHA-256
│   └── tests/
│       ├── fixtures/mod.rs  # The keys, signatures and resources of the Noir tests
│       ├── reference/mod.rs # The statement hash with `sha2`
│       ├── statement.rs     # Each accepted and each rejected case as plain code
│       └── statement_hash.rs  # Each hash against the reference
└── host/                    # anoma-jolt-host
    ├── Cargo.toml           # features: zk, akita (D5), slow-tests
    ├── src/
    │   ├── lib.rs           # build, prove, verify (contracts/guest-program.md)
    │   ├── mode.rs          # The proof mode of the build
    │   ├── inputs.rs        # Encoding of the public values and the private inputs
    │   ├── config.rs        # The fixed trace length and RAM size (D8)
    │   └── bin/prove_times.rs  # The measurement (D11)
    └── tests/
        └── prove.rs         # Slow tests (FR-014)
.github/workflows/jolt.yml
justfile                     # jolt-* recipes, all-check
README.md                    # Row for jolt/, Jolt tools
CONTEXT.md                   # zkVM, guest program, proof mode
```

**Structure Decision**: One workspace with two crates, the guest program and the host, as the examples of Jolt (`examples/mdoc-verify`). The guest crate holds all checks, so the fast tests need no prover. The host holds everything that depends on the proof mode.

## Complexity Tracking

| Departure | Why Needed | Simpler Alternative Rejected Because |
| --- | --- | --- |
| A second proof system for leaf proofs in the repository (constitution VII). | The project needs measured numbers for a leaf proof without BN254 pairings before a spec can change the leaf proofs. | A measurement outside the repository: the user wants Jolt built as part of anoma-local, and CI keeps the setup working. |
| The arkworks patch names a branch, and the lock file pins the commit (repository rule: pin by git revision). | Cargo joins only identical git references, and Jolt names the branch (D4). | A patch by revision: two copies of `ark-ff`, measured in the probe. |
| The Jolt crates come from `https://www.github.com/a16z/jolt` (D3). | Akita pins another Jolt revision, and Cargo refuses a patch to the same URL. | A fork of Akita: a new repository to maintain. It stays the fallback. |

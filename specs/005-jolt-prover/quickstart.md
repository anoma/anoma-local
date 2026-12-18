# Quickstart: Prove the Token Logic With the Jolt zkVM

This guide checks the feature from a clean checkout. [contracts/recipes.md](contracts/recipes.md) defines each recipe.

## Prerequisites

- rustup, just and cargo-nextest, as for the main crates.
- Network access for the first run: rustup installs Rust 1.99.1 and the RISC-V target, and Cargo fetches Jolt, Akita and the arkworks fork from GitHub.
- Disk space for four release builds of the Jolt prover.

## 1. Install the tools

```bash
just jolt-tooling
```

Expected: the `jolt` binary is in `~/.jolt/<jolt_rev>/bin`. A second run prints nothing and exits with 0 (spec, User Story 1, scenario 2).

## 2. Run the Jolt check

```bash
just jolt-check
```

Expected: format, lint for the four proof modes, build of the host and the guest program, the fast tests and the checks of the lock file all pass (User Story 1, scenario 1; User Story 2, scenario 1; FR-010).

## 3. Check that the main workspace did not change

```bash
git diff next -- Cargo.lock
```

```bash
just crates-check
```

Expected: no change of `Cargo.lock`, and the crate check builds no crate of `jolt/` (SC-006).

## 4. Run the slow tests

```bash
just jolt-test-slow
```

Expected: in each of the four proof modes, each accepted case proves and verifies, each changed public value and each rejected case fails, and the accepted consumed cases have the same trace length and RAM size (SC-003, SC-004).

## 5. Measure on the reference device

```bash
just jolt-prove-times
```

```bash
just crates-prove-times
```

Expected: the first prints a Markdown table with one row for each proof mode and thread count (FR-015). The second prints the UltraHonk times; the row of the logic proof of the consumed token goes next to the table in the Results section of [research.md](research.md) (SC-005).

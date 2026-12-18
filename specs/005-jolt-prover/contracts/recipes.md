# Contract: Recipes and CI

**Decisions**: D9, D10, D11 in [research.md](../research.md)

## Recipes of the `justfile`

| Recipe | What it does | Fails when |
| --- | --- | --- |
| `jolt-tooling` | Installs the `jolt` binary at `jolt_rev` in `$JOLT_PREFIX` (default `~/.jolt/<jolt_rev>`) when it is not there. rustup installs the toolchain of `jolt/rust-toolchain.toml` on the first command in `jolt/`. | The download or the build of the binary fails. |
| `jolt-fmt-check` | Checks the format of the crates in `jolt/`. | A file is not formatted. |
| `jolt-lint` | Runs clippy with `-Dwarnings` for each of the four feature sets of D5. | A warning or an error. |
| `jolt-build` | Builds the host for each proof mode and builds the guest program with the `jolt` binary. | A build fails, or the `jolt` binary is missing: the error names `just jolt-tooling`. |
| `jolt-test` | Runs the fast tests: the checks of the guest program as plain code, and the tests of the host that make no proof. | A test fails. |
| `jolt-check` | Runs `jolt-fmt-check`, `jolt-lint`, `jolt-build`, `jolt-test`, and the checks of `jolt/Cargo.lock`: one copy of each Jolt and arkworks crate, and the Jolt revision equal to `jolt_rev`. | One of these fails. |
| `jolt-test-slow` | Runs the slow tests in release, once for each proof mode (FR-014). | A test fails. |
| `jolt-prove-times` | Prints the measurement table of FR-015 with the device, the date and `jolt_rev`. | A proof does not verify. |

`all-check` runs `jolt-check` after its other checks. Each recipe runs Cargo with `--locked` (D4).

## Workflow `.github/workflows/jolt.yml`

| Trigger | Job | Recipe |
| --- | --- | --- |
| Push to `main` or `next`; pull request that changes `jolt/**`, the `justfile` or the workflow | `Jolt Check` | `just jolt-tooling`, then `just jolt-check` |
| Push to `main`; pull request into `main` | `Jolt Slow Tests` | `just jolt-tooling`, then `just jolt-test-slow` |

- Runner: `ubuntu-latest`.
- Caches: the `jolt` binary, keyed by `jolt_rev`; the Rust build of `jolt/`, saved only on `next`. Until `jolt/` is on `next`, the runs of the pull request of `heueristik/jolt-workspace` save it.
- Permissions: `contents: read`. Checkout without persisted credentials, as in the other workflows.

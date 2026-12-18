# Research: Prove the Token Logic With the Jolt zkVM in Its Own Workspace

Each decision states its rationale, its costs and its rejected options (constitution, Governance). Each number names its measurement or its source. "The pinned revision" is commit `a065660bbb3780b71292a04c9d8520a0dbac2303` of a16z/jolt (D2).

## D1. Layout: an own Cargo workspace `jolt/`

**Decision**: The Jolt code is in the folder `jolt/` of the repository, as its own Cargo workspace with its own `Cargo.lock` and `rust-toolchain.toml`. The main workspace (`Cargo.toml` at the root, `members = ["crates/*"]`) does not change. The user chose this layout on 2026-12-18.

**Rationale**:

- Jolt needs Rust 1.99.1 and the RISC-V targets (`rust-toolchain.toml` of the pinned revision). The main workspace has no toolchain file and builds with the stable toolchain.
- Jolt needs a `[patch.crates-io]` of the arkworks crates 0.5, such as `ark-ff`, to the fork a16z/arkworks-algebra (D4). In the main workspace, `ruint` uses `ark-ff` 0.5.0 (`Cargo.lock` of `next`), so the same patch at the root would change a crate of the stack, which FR-002 forbids.
- Jolt needs a patch of its own git source (D3). That patch must not reach the main workspace either.
- `just crates-check` and the crates workflow stay as fast as before, because they do not build Jolt.

**Costs**:

- A second lock file, a second toolchain and a second CI cache.
- A crate of the main workspace, such as `crates/prover`, cannot call the Jolt host. A later spec that puts Jolt leaf proofs into the stack must move the code into the main workspace (with the patches of D3 and D4) or call the host as a separate process.

**Rejected**:

- Crates `crates/jolt-*` in the main workspace: the patches of D3 and D4 and the toolchain pin would apply to each crate of the stack, and each crate check would build Jolt.
- A separate repository: the user wants Jolt built as part of anoma-local.
- A git submodule of a16z/jolt with path patches into it: the repository rules forbid a committed `[patch]` to a path.

## D2. The Jolt revision: the branch `whiteout/e2e`

**Decision**: The workspace pins commit `a065660` of the branch `whiteout/e2e`, the head of draft pull request [a16z/jolt#2603](https://github.com/a16z/jolt/pull/2603) on 2026-12-18 (`gh api repos/a16z/jolt/pulls/2603`: draft, open, not merged, updated 2026-12-16, base `8441104` of main). When #2603 merges, a new feature moves the pin to main and measures again.

**Rationale**: Only this branch builds Akita with Whiteout. On main `b272601` (2026-12-18), `crates/jolt-prover/src/lib.rs` stops the build when both `akita` and `zk` are on. On the branch, the feature list of `crates/jolt-prover/Cargo.toml` states that `akita` with `zk` uses Whiteout, and `crates/jolt-prover/tests/akita_zk_e2e.rs` proves and verifies guests in this mode. The branch is also the code that the Whiteout paper measures (`scripts/whiteout-bench/README.md` of the branch).

**Costs**:

- Its owners can rewrite a draft branch. If the pinned commit leaves GitHub, a build with an empty cache fails (spec, Edge Cases).
- The API of the branch can change before the merge, so the move to main can need changes in the host.
- The branch starts at main `8441104`, so it does not have the later changes of main.
- The branch has no Metal prover for Akita. That prover is open pull request [a16z/jolt#2584](https://github.com/a16z/jolt/pull/2584), which is not merged and is for Akita without zero knowledge (its description, read on 2026-12-18). So the measurement of User Story 3 uses the CPU only, and cannot check the figure of 40 million cycles per second with Apple Metal from the announcement of 2026-12-17. The user chose the CPU only on 2026-12-18: a Metal measurement waits until the Metal prover makes zero-knowledge proofs.

**Rejected**:

- Main `b272601`: it measures three proof modes, not the one mode that meets both aims (spec, Key Entities).
- Two pins, main for the Dory proof modes and the branch for Akita: one lock file cannot hold two revisions of the same crates without the patch problem of D3, and two workspaces double the setup.

## D3. One copy of each Jolt crate

**Decision**: Every dependency on a Jolt crate uses the URL `https://www.github.com/a16z/jolt` at the pinned revision. A `[patch."https://github.com/a16z/jolt"]` maps the Jolt crates that Akita uses (`jolt-algebra`, `jolt-claim-expr`, `jolt-field`, `jolt-poly`, `jolt-sumcheck`, `jolt-transcript`, `jolt-utils`, `jolt-zk`) to the same URL and revision.

**Rationale**: Akita `5658dae` (the revision that the branch pins) takes `jolt-sumcheck` from `https://github.com/a16z/jolt` at revision `b30f2fe` (`Cargo.toml` of LayerZero-Labs/akita at `5658dae`). Jolt shares the types of these crates with Akita, and its own workspace joins the two copies with a path patch to its own folders (`Cargo.toml` of the pinned revision: "so both sides resolve a single package identity and share the same Rust types"). A workspace outside the Jolt repository cannot use these paths. Measurements in a probe workspace with cargo 1.99.1 on 2026-12-18:

1. Without a patch, the lock file had two copies of eight crates: one at `a065660` and one at `b30f2fe`.
2. A patch to `https://github.com/a16z/jolt` at `a065660` fails: "patch for `jolt-algebra` points to the same source, but patches must point to different sources". Cargo compares the canonical URL, which does not include the revision.
3. A patch to `https://www.github.com/a16z/jolt` resolves, because Cargo treats it as a different URL, and GitHub serves the same repository. With the direct dependencies still on the first URL, seven other crates had two copies, one for each URL.
4. With every Jolt dependency on the second URL, the lock file had one copy of each Jolt crate and no crate at `b30f2fe`.
5. With this lock file and the arkworks patch of D4, `cargo check --locked` of a crate that depends on `jolt-prover` with the features `akita`, `zk` and `prover-fixtures` passed in 24 s on the reference device. This is a type check of the Akita and Whiteout code, not a build of the four proof modes or a proof.

A git revision names the content, so the second URL gives the same code as the first.

**Costs**:

- The build depends on the redirect of GitHub from `www.github.com` and on the rule of Cargo that makes the two URLs different. If one of them changes, the resolution fails, and the build stops. It cannot build other code.
- A reader must know why the URL has `www.` The manifest has a one-line comment, and this decision has the reason.
- The patch list must name each Jolt crate that Akita uses. A new pin can need a longer list. Two copies of a crate show in the lock file, and the Jolt check fails on them (D10).

**Rejected**:

- A fork of Akita under the anoma organisation that takes the Jolt crates at the pinned revision: it is clean for Cargo, but it needs a new repository and its maintenance. It stays the fallback if the redirect stops.
- A wait for upstream: the problem stays while Akita pins another Jolt revision than the one that a downstream workspace uses. A report to a16z/jolt is a follow-up.
- A vendored copy of Jolt: about 54 MB of source (shallow clone of the branch, 2026-12-18) in the repository.

## D4. One copy of each arkworks crate

**Decision**: The `[patch.crates-io]` of `ark-ff`, `ark-ec`, `ark-serialize` and `ark-bn254` names `https://github.com/a16z/arkworks-algebra` with `branch = "dev/twist-shout"`, as the manifest of the pinned revision does. It leaves out `ark-bls12-381`, which no crate of the workspace uses (Cargo warned that the patch was not used). The committed `Cargo.lock` pins the commit, and each recipe runs Cargo with `--locked`.

**Rationale**: The Jolt manifest declares `jolt-optimizations` on that branch, and the arkworks crates of the fork depend on each other inside the same repository. Cargo joins only identical git references. In the probe workspace, a patch with `rev = "b8f0f51"` gave two copies of nine arkworks crates: one from the revision and one from the branch. With the branch, the lock file had one copy of each, at `c9058af`, the head of the branch on 2026-12-18. The lock file of the pinned revision has `b8f0f51` for most of these crates and `c9058af` for `ark-bls12-381` and `jolt-optimizations`. The two commits differ by one commit that changes `ff/src/fields/models/fp/montgomery_backend.rs` and tests (`gh api repos/a16z/arkworks-algebra/compare/b8f0f51...c9058af`).

**Costs**:

- The repository rules ask for a pin by git revision. Here the lock file pins the commit, and the manifest names a branch. `cargo update` can move the commit, so the recipes never run it, and a change of the lock file is a reviewed change (Complexity Tracking).
- The workspace uses `c9058af` for all arkworks crates, not the mix of the Jolt lock file. The tests of this feature, not the tests of Jolt, cover this combination.

**Rejected**:

- A patch by revision: two copies of `ark-ff`, as measured.
- A patch of the arkworks git source to a second URL, as in D3: it adds a second use of that method for no gain.

## D5. The host: the low-level Jolt API, one build for each proof mode

**Decision**: The prover crate `anoma-rm-jolt` calls `jolt-host`, `jolt-program`, `jolt-witness`, `jolt-prover` and `jolt-verifier` directly. It has the features `zk` and `akita`, which turn on the features of the same name in `jolt-prover` and `jolt-verifier`. The four proof modes are the four feature sets: none (Dory), `zk` (Dory with BlindFold), `akita` (Akita), `akita,zk` (Akita with Whiteout).

**Rationale**:

- Jolt selects the protocol at compile time: "One compiled prover produces exactly one protocol — there is no runtime mode flag" (`crates/jolt-prover/Cargo.toml` of the pinned revision, feature `zk`).
- The host helpers of `#[jolt::provable]` do not exist with `akita`: the feature "compiles out the Dory host helpers" (`jolt-sdk/Cargo.toml` of the pinned revision).
- The tests of Jolt prove and verify with this API in each proof mode: `crates/jolt-prover/tests/zk_e2e.rs` (Dory with BlindFold, `jolt_prover::dory::prove`, `jolt_verifier::verify`), `crates/jolt-prover/tests/akita_zk_e2e.rs` (Akita and Akita with Whiteout, `jolt_prover::akita::prove`, `zk::prove`, `zk::verify_akita_zk`), and `crates/jolt-prover/tests/e2e_matrix.rs`.
- Akita reads its schedule files from `crates/jolt-akita/schedules` next to the crate (`env!("CARGO_MANIFEST_DIR")` in `crates/jolt-akita-verifier/src/schedule_artifacts.rs`), so they are in the git checkout of Cargo. The variable `JOLT_AKITA_SCHEDULE_DIR` can name another folder.

**Costs**:

- Four builds of the Jolt prover, one for each proof mode. The lint and the slow tests run four times.
- The low-level API is not a stable interface, so a new pin can need changes in the host.

**Rejected**:

- The host helpers of `jolt-sdk`: no Akita.
- The profile tool of `jolt-prover` (`src/profile.rs`): it proves fixed workloads only.

## D6. The guest program: witness in, instance out

**Decision**: The guest crate `token-logic-guest` is a `no_std` library with a binary, as the guest `examples/mdoc-verify/guest` of the pinned revision. Its entry point `token_logic` has the attribute `#[jolt::provable]`. It reads the `TokenLogicWitness` as one `jolt::UntrustedAdvice` argument, calls `constrain()`, and returns the `LogicInstance`, the four public values, as its output. The guest programs of arm-risc0 commit their instance in the same way (D14). A failed check panics. The prover crate accepts only proofs whose panic flag is not set and whose output is the instance that the caller gives (FR-012).

**Rationale**:

- The inputs and the output of a provable function are public, and untrusted advice is private. The program input and output of Jolt holds the inputs, the outputs and the panic flag (`common/src/jolt_device.rs`). The test `akita_zk_private_advice_marginals` of `crates/jolt-prover/tests/akita_zk_e2e.rs` checks the privacy of untrusted advice with Whiteout.
- A run that panics ends at `ebreak`, and the proof proves the public panic flag (`crates/jolt-prover/tests/support/mod.rs`, field `panics`). The verify function of `jolt-sdk` takes the panic flag as an input (`jolt-sdk/macros/src/lib.rs`). So the verifier, not the prover, rejects a run with a failed check.
- The inlines `jolt-inlines-sha2` and `jolt-inlines-p256` give SHA-256 and ECDSA on P-256. With their feature `host`, they run as plain code on the host (`jolt-inlines/p256/src/sdk.rs`: "`ark_secp256r1` arithmetic on host builds"), so the fast tests run the checks without a proof (FR-010).
- The guest program checks that s is at most half of the group order before it calls the ECDSA check, because the circuit accepts only a low s (`circuits/crates/token_logic/src/public_key.nr`).

**Costs**: A `no_std` guest needs its own encoding of the inputs (data-model.md) and its own statement hash (D7).

**Rejected**:

- A guest with the standard library: it needs the ZeroOS toolchain, a further download (`crates/jolt-host/src/program.rs`: target `riscv64imac-zero-linux-musl`).
- Trusted advice for the private inputs: a third party commits to trusted advice before the proof, which the token logic does not need.
- The four public values as inputs of the provable function (the first version of this plan): it proves the same statement, but the compliance guest of the prover switch computes its instance, as in arm-risc0, and one shape for all guest programs is simpler.

## D7. Field elements and the statement hash in the guest program

**Decision**: The guest program computes each hash with the statement hash of spec 006 (research D1 and D2): SHA-256 of one domain byte and the inputs as 32 big-endian bytes, cut to the low 253 bits, with the domain numbers of `crates/arm/src/hash.rs`. It calls `Sha256::digest` of `jolt-inlines-sha2`. Each field element of the inputs must be below the modulus of the BN254 scalar field, which the guest checks as a comparison of bytes. The fast tests compare each hash with a reference in the tests, which uses the `sha2` crate, on the fixtures and on random inputs.

This decision changed on 2026-12-18. The first version of this plan gave the guest its own Poseidon2, so that each value equals the value of the circuit. Then spec 006 was parked: the stack keeps Poseidon2 until the prover switch, and the switch brings SHA-256 (spec 006, research D13; `specs/jolt-roadmap.md`, step 1).

**Rationale**:

- The prover switch proves the statement of spec 006. A guest with Poseidon2 measures a statement that the stack will not prove with Jolt.
- Jolt has an inline for SHA-256 and none for Poseidon2 (folder `jolt-inlines` of the pinned revision: bigint, blake2, blake3, grumpkin, keccak256, ntt, p256, secp256k1, sha2). The guest already needs the SHA-256 inline for the signed digest (D5).
- The guest needs no arithmetic in the BN254 field: the hash works on bytes, and the modulus check is a comparison of bytes.
- `sha2` is the crate that `crates/arm` uses for the action digest, so the reference uses a reviewed library (constitution X).
- One encoding for each field element keeps a public value from having two forms.

**Costs**:

- The tags and the key hashes of the guest differ from those of the circuit. The measurement compares the same checks with two hash functions, not the same values. For scale: with the statement hash of spec 006, `token_logic` has 135,999 gates in UltraHonk instead of 52,416 (spec 006, research, Measurements).
- `anoma-arm` cannot be the reference while spec 006 is parked: it has no SHA-256 statement hash.

**Rejected**:

- Poseidon2 in the guest, with its own permutation and the constants of `bn254_blackbox_solver` 1.0.0: the decision of the first version of this plan. It measures a statement that the prover switch does not prove, and it needs about 300 lines of hash code and a script for the constants.
- A dependency of the guest on `anoma-arm`: it needs the standard library, and it has no SHA-256 statement hash.

## D8. The same trace length and RAM size for each consumed token

**Decision**: The host builds the prover configuration with `ProverConfig::from_padded_dimensions`, with one trace length and one RAM size for all runs of the guest program: the trace length is the maximum padded trace length of the guest program, and the RAM size covers the memory layout of the guest program. The slow tests check that the proofs of all accepted consumed cases have the same trace length and RAM size (SC-004).

**Rationale**: A run for a quantity of 0 skips the signature check. `ProverConfig::derive_from_dimensions` takes the smallest power of two that holds the run (`crates/jolt-prover/src/config.rs` of the pinned revision), so a shorter run can give a smaller trace length. The comment of `padded_trace_length` states that "the verifier accepts any power of two up to `max_padded_trace_length`", and `from_padded_dimensions` is public. So the host can prove each run with the same values, and the prover pads the shorter runs.

**Costs**: A proof for a quantity of 0 costs as much as a proof with a signature. A RAM size that covers the whole memory layout can be larger than the run needs, which adds prover work. The measurement shows the cost.

**Rejected**:

- Extra work in the guest program for a quantity of 0, for example a check of a fixed signature: the number of cycles of the P-256 check depends on the values, so near a power of two the trace length can still differ.
- A proof that shows the shorter run: it shows that the quantity is 0, which the UltraHonk proof does not show.

## D9. The pinned tools

**Decision**:

- `jolt/rust-toolchain.toml` is the file of the pinned revision with the target `riscv64imac-unknown-none-elf` only: channel 1.99.1, profile minimal, components cargo, rustc, clippy and rustfmt. rustup installs it on the first command in `jolt/`.
- The `justfile` has the variable `jolt_rev`. The recipe `jolt-tooling` runs `cargo install --git https://github.com/a16z/jolt --rev {{ jolt_rev }} --locked jolt --root <prefix>` from `jolt/`, if the binary is not there. The prefix is `$JOLT_PREFIX`, by default `~/.jolt/<jolt_rev>`. The recipes give its `bin/jolt` to the host as `JOLT_PATH`, which `crates/jolt-host/src/program.rs` reads.
- The Jolt check fails if `jolt_rev` is not the revision of the Jolt crates in `jolt/Cargo.lock`.

**Rationale**: The host builds the guest program with the `jolt` binary (`crates/jolt-host/src/program.rs`: `JOLT_PATH`, else `jolt` on the path). The same revision for the binary and the crates removes a source of mismatch. The prefix keeps the binary out of `~/.cargo/bin`, as the recipe `crates-tooling` keeps OR-Tools in its own prefix.

**Costs**: A first `jolt-tooling` builds the binary from source. The plan reports its time with the CI time (SC-001).

**Rejected**: `cargo install` without `--rev` (not pinned), and the binary in `~/.cargo/bin` (one version for all projects).

## D10. Recipes and CI

**Decision**:

- Recipes: `jolt-tooling`, `jolt-fmt-check`, `jolt-lint` (clippy with `-Dwarnings` for each of the four feature sets), `jolt-build`, `jolt-test` (the fast tests), `jolt-check` (the four recipes before it and the checks of the lock file), `jolt-test-slow` (the slow tests for each proof mode, in release) and `jolt-prove-times` (FR-015). `all-check` runs `jolt-check`.
- The checks of the lock file: one copy of each Jolt crate and of each arkworks crate (D3, D4), and the revision of D9.
- `.github/workflows/jolt.yml`: on a push to `main` or `next` and on a pull request that changes `jolt/**`, the `justfile` or the workflow. The job `Jolt Check` runs `just jolt-check` on `ubuntu-latest`, with the cache of the `jolt` binary keyed by `jolt_rev` and a Rust cache for `jolt/` that only `next` saves, as in the other workflows. Until `jolt/` is on `next`, the runs of the open pull request of `heueristik/jolt-workspace` save this cache, because no run on `next` makes it. The job `Jolt Slow Tests` runs `just jolt-test-slow` only on a push to `main` and on a pull request into `main`, as `groth16-verifier.yml` runs `just groth16-verifier-check`.

**Rationale**: `groth16-verifier.yml` keeps slow checks off `next`. `groth16-verifier-check` is not in `all-check` either, so `jolt-test-slow` follows the same rule.

**Costs**: The Jolt check lints four builds of the prover on each pull request that changes `jolt/`. SC-001 measures the time.

**Rejected**: The slow tests on each pull request (time), and a macOS runner (the other workflows use `ubuntu-latest`).

## D11. The measurement

**Decision**: The binary `prove_times` of the crate `token-logic` proves the statement for a consumed persistent token with a signature of its owner. It builds the guest program, traces it and preprocesses once, then proves and verifies three times, as the benchmark `crates/integration-test/benches/prove_times.rs` does (`ROUNDS = 3`). It prints one Markdown row with the values of data-model.md. The recipe `jolt-prove-times` runs it for each proof mode, once with all threads and once with `RAYON_NUM_THREADS=1`, and prints the table with the device, the date and `jolt_rev`. The peak memory is the maximum resident set size of the process (`getrusage`), so each row runs in its own process. The proof size is the length of the proof under `bincode` with the standard configuration, as the profile tool of Jolt measures it (`crates/jolt-prover/src/profile.rs`). The UltraHonk time comes from the row of the same consumed token in the output of `just crates-prove-times` on the same device.

**Rationale**: One process for each row keeps the peak memory of one proof mode apart from the others. Three runs and the median follow the existing benchmark. The serialization of Jolt keeps the proof sizes comparable with the numbers of Jolt and of the Whiteout paper.

**Costs**: The peak memory includes the build of the guest program, the trace and the preprocessing, not only the prove call. The table states this.

**Rejected**: Criterion benchmarks (no need for statistics beyond the median of three runs), and `/usr/bin/time` (its flags differ between macOS and Linux).

## D12. What each proof mode shows, and what it assumes

| Proof mode | What a proof shows | Soundness rests on | Zero knowledge rests on |
|---|---|---|---|
| Dory | the public values, the trace length, the RAM size, and messages that depend on the witness | hardness assumptions in the pairing groups of BN254 ([Lee21](https://eprint.iacr.org/2020/1274)) and Fiat-Shamir | none: not zero-knowledge |
| Dory with BlindFold | the public values, the trace length, the RAM size | the same as Dory | the discrete logarithm assumption ([Jolt book, BlindFold](https://jolt.a16zcrypto.com/how/blindfold.html)); the pinned code commits on BN254 (`Pedersen<Bn254G1>` in `crates/jolt-prover/tests/zk_e2e.rs`) |
| Akita | the public values, the trace length, the RAM size, and messages that depend on the witness | Module-SIS ([Jolt book, Akita](https://jolt.a16zcrypto.com/how/akita.html)) and Fiat-Shamir | none: not zero-knowledge |
| Akita with Whiteout | the public values, the trace length, the RAM size (Whiteout paper, §1.1) | Module-SIS, proved in the classical random oracle model (Whiteout paper, §5.3) | nothing: statistical (Whiteout paper, §5.4) |

So only Akita with Whiteout keeps the privacy of a recorded proof if BN254 breaks, and only the two Akita proof modes keep their soundness. The prover of Akita with Whiteout does not run in constant time as a whole (Whiteout paper, §6.2).

## D13. Constitution X and an unaudited library

**Decision**: The feature adds no cryptography to the stack. No part of the stack calls the Jolt workspace (FR-002), so the rule "Cryptography MUST use reviewed primitives and libraries" applies to the later spec that puts a Jolt proof into the stack, not to this measurement. The spec states the threat model, and the accepted risks name the missing audit.

**Rationale**: Jolt names no audit (`SECURITY.md` and README of a16z/jolt), and Whiteout is a draft. A measurement does not need a reviewed library, and a leaf proof of a user does.

**Costs**: A reader of the repository can take the Jolt workspace for a part of the stack. `jolt/README.md` states in its first paragraph that it is an experiment that no part of the stack uses.

**Rejected**: No experiment until Jolt has an audit: then the project has no numbers to decide whether an audit of Jolt is worth its cost.

## D14. Crates as in arm-risc0

**Decision**: The workspace takes the layout of [anoma/arm-risc0](https://github.com/anoma/arm-risc0) (main, read on 2026-12-18), the zkVM implementation of the resource machine with RISC Zero:

- `arm_core` (`anoma-rm-jolt-core`): the types and the checks that need no prover: field elements, the statement hash, the resource, the `LogicInstance` and the trait `LogicCircuit`, whose `constrain()` checks a witness and gives its instance. It is `no_std`, and of Jolt it uses only the SHA-256 inline.
- `arm_gadgets` (`anoma-rm-jolt-gadgets`): checks that more than one logic can use. Here it is the P-256 check of `token_logic`.
- `arm` (`anoma-rm-jolt`): build, prove and verify for the proof mode of the build, generic over the witness and the instance. It re-exports `arm_core`.
- `arm_circuits/token_logic`: the witness crate `token-logic-witness` with `TokenLogicWitness` and its `LogicCircuit`, the guest program `token-logic-guest`, and the crate `token-logic` with the measurement binary.
- `arm_tests` (`anoma-rm-jolt-tests`): the fixtures, the reference statement hash, the fast tests and the slow tests.

**Rationale**:

- arm-risc0 separates the checks (`arm_core`), the checks that logics share (`arm_gadgets`), the prover (`arm`), one folder for each guest program (`arm_circuits/`) and the test crates (`arm_tests/`). Each of its guest programs reads its witness, calls `constrain()` and commits the instance (`arm_circuits/trivial_logic/methods/guest/src/main.rs`). With the same layout, the prover switch adds the compliance, the other logics and the aggregation as more folders of `arm_circuits/`, and they share `arm_core`, `arm_gadgets` and `arm`.
- The checks are plain Rust in libraries, so the fast tests run them without a prover (FR-010), and the guest program has no check of its own.
- `arm_core` does not use P-256, as `arm_core` of arm-risc0 does not use k256 (its README). So a guest program with no signature does not build the P-256 code.

**Costs**: seven crates for one guest program, where Jolt's examples use two. The folder names repeat `crates/arm` of the stack, which is a different crate with the Poseidon2 hashes; the crate names start with `anoma-rm-jolt` to keep them apart.

**Rejected**:

- Two crates, a guest crate with all checks and a host, as `examples/mdoc-verify` of Jolt (the first version of this plan): the compliance and the other logics of the prover switch could not share the checks and the prover without a move.
- The crates of arm-risc0 as dependencies: they have another resource format, with other hash inputs and a delta on secp256k1 (the `k256` patch of its guest programs). The prover switch can choose that format. This feature measures the statement of spec 006.

## Results

The implementation fills this section: the time of the Jolt check in CI with no cache and with the cache of an earlier run, the time of `jolt-tooling`, and the measurement table of FR-015 next to the UltraHonk row, with the device, the date and `jolt_rev`.

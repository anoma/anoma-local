# Feature Specification: Prove the Token Logic With the Jolt zkVM in Its Own Workspace

**Feature Branch**: `heueristik/jolt-workspace`

**Created**: 2026-12-18

**Status**: Draft

**Input**: User description: "Jolt as its own Cargo workspace jolt/ in anoma-local: a pinned dependency on the Jolt zkVM (a16z/jolt), its Rust toolchain and RISC-V targets, its arkworks patch, a pinned jolt CLI install, just recipes and a CI workflow, and a first guest with the checks of token_logic for a consumed token, with a test that proves and verifies it and a measurement of cycles, prove time, peak memory and proof size for Dory, Dory with BlindFold zero knowledge, and Akita. An experiment towards client-side leaf proofs without BN254 pairings; no change to the AnomaVerifier, the circuits or the main crates."

## User Scenarios & Testing *(mandatory)*

Jolt is a zkVM: a prover that proves that a RISC-V program, the **guest program**, ran on given inputs and gave a given output. The **host** is the program on the device that runs the prover and the verifier. A **proof mode** is one configuration of the Jolt prover (Key Entities).

### User Story 1 - Build Jolt as part of anoma-local (Priority: P1)

A developer of anoma-local clones the repository. One command installs the pinned tools that Jolt needs. A second command builds the Jolt code of the repository and its guest program, and runs the fast checks. `just all-check` and CI run the same checks. The main crates, the circuits, the contracts and the indexer do not depend on Jolt, and their build does not change.

**Why this priority**: The other stories need this build. A pinned build that CI checks makes the measurements repeatable, and its isolation keeps the experiment from breaking the stack.

**Independent Test**: On a machine without the Jolt tools, run the install command and the Jolt check. Then run the crate check, and compare the lock file of the main workspace before and after the feature.

**Acceptance Scenarios**:

1. **Given** a checkout and the tools from the install command, **When** the developer runs the Jolt check, **Then** it checks the format, runs the linter with no warning for each proof mode, builds the host and the guest program, and runs the fast tests.
2. **Given** that the install command ran once, **When** it runs again, **Then** it installs nothing and succeeds.
3. **Given** a checkout, **When** the developer runs the crate check, **Then** it builds no crate of the Jolt workspace, and the lock file of the main workspace contains no Jolt crate.
4. **Given** a pull request into `next` that changes the Jolt workspace, its workflow or the `justfile`, **When** CI runs, **Then** it runs the Jolt check. Once `jolt/` is on `next`, a push to `next` also runs it, so that pull requests can read its build cache, as the other workflows do.
5. **Given** two builds of the same commit, **When** each builds the guest program, **Then** both use the same revisions of Jolt and of the crates that it patches, the same Rust toolchain and the same Jolt command-line tool.

---

### User Story 2 - Prove and verify the statement of the token logic (Priority: P1)

The guest program checks the statement of `token_logic` with the same inputs and the same checks. It computes each hash with the statement hash of spec 006 (SHA-256), not with the Poseidon2 hash of the circuit, because the prover switch of the roadmap proves that statement (`specs/jolt-roadmap.md`, step 1). So its tags and key hashes differ from those of the circuit. For a consumed token, it checks that the tag is the nullifier of the token. For a consumed token whose quantity is not 0, it also checks that the signer is the owner of a persistent token or the issuer of an ephemeral token, and that the P-256 signature of the signer over the action tree root is valid. For a created token, it checks nothing, as the circuit. The public values are the four public inputs of `token_logic`: the tag, the consumed flag, the action tree root and the app data hash. The token, the nullifier key, the signer and the signature are private inputs. The host proves the statement in each proof mode and verifies the proof.

**Why this priority**: A measurement of a program that does not check what the circuit checks gives no comparison. The statement hashes of spec 006 let a later spec use the guest program as a leaf proof after the prover switch.

**Independent Test**: The fast tests run the checks of the guest program as plain code, with the fixtures and the failure cases of the Noir tests of `token_logic`. The slow tests prove and verify the same cases in each proof mode.

**Acceptance Scenarios**:

1. **Given** the owner key of the fixtures of `token_logic`, **When** the code of the guest program computes its key hash, **Then** the value is `0x1a945289c5a69d8dd037b389472c3f11cab387f68209ba3a663c9b4739e1f71d`, the statement hash of the domain "public key" of spec 006 (research D1), which Python's `hashlib` gave on 2026-12-18.
2. **Given** a consumed persistent token, its nullifier key and a signature of its owner over the action tree root, **When** the host proves in a proof mode and verifies, **Then** the proof verifies with the nullifier of the token as the tag, the consumed flag set, the action tree root and the app data hash as public values.
3. **Given** a consumed ephemeral token and a signature of its issuer, **When** the host proves and verifies, **Then** the proof verifies.
4. **Given** a consumed token of quantity 0 and no signature, **When** the host proves and verifies, **Then** the proof verifies.
5. **Given** a created token, **When** the host proves and verifies, **Then** the proof verifies, and the guest program checks nothing.
6. **Given** an input that a Noir test of `token_logic` rejects (a persistent token that its issuer signs, an ephemeral token that its owner signs, a signature over another action tree root, a tag of another token), a nullifier key that does not open the nullifier key commitment of the token, as the `arm` library of the circuits requires, or a signature with a high s, **When** the host tries to prove, **Then** it gives no proof that verifies.
7. **Given** a proof that verifies, **When** the verifier gets one public value changed, **Then** the proof does not verify.

---

### User Story 3 - Measure the proof modes on the reference device (Priority: P2)

A developer runs one command on the reference device. For a consumed persistent token with a signature of its owner, the command proves and verifies the statement in each proof mode. It prints a Markdown table with the cycles of the guest program, the trace length that the proof shows, the prove time and the peak memory with all threads and with one thread, the proof size and the verify time. The research of this feature records the table next to the time of the UltraHonk logic proof of the same token from the existing benchmark, on the same device.

**Why this priority**: Constitution IV requires the proving time on a reference device. A later spec decides with these numbers whether leaf proofs move to Jolt.

**Independent Test**: Run the measurement and the existing benchmark `just crates-prove-times` on the reference device, and check that the table has each value for each proof mode.

**Acceptance Scenarios**:

1. **Given** the reference device and the tools from the install command, **When** the developer runs the measurement, **Then** the table has one row for each of the four proof modes, and each row has each value.
2. **Given** the table and the output of `just crates-prove-times` from the same device, **When** the plan records them, **Then** the research of this feature gives both with the device, the date, the Jolt revision and the number of runs of each value.

---

### Edge Cases

- A consumed token of quantity 0 needs no signature check, so its run is shorter. A Jolt proof shows the number of cycles and the memory size, each rounded up to a power of two (Whiteout paper, §1.1). Each proof of a consumed token shows the same values, so it does not show whether the quantity is 0 (FR-011).
- A failed check: a Jolt proof can prove a run that ends in a failed check. The host accepts a proof only as a proof of a run with no failed check (FR-012).
- A run that is longer than the maximum trace length of the guest program: the Jolt prover stops with an error and gives no proof.
- A new pin of Jolt that cannot build one of the four proof modes: the Jolt check fails, and the pin does not change until the four proof modes build.
- The pinned revision is on a branch that its owners can rewrite (Assumptions). If the revision is no longer on GitHub, a build with no cache fails when it fetches Jolt. The fix is a new pin and a new measurement.
- A developer without the RISC-V target or the Jolt command-line tool runs the Jolt check: the check stops with an error that names the install command.

## Requirements *(mandatory)*

### Functional Requirements

Workspace and build:

- **FR-001**: The Jolt code MUST be in one folder, `jolt/`, with its own dependency lock file, its own pinned Rust toolchain and its own RISC-V targets.
- **FR-002**: No crate of the main workspace, no circuit, no contract and no indexer code MAY depend on code in `jolt/`. The lock file of the main workspace MUST NOT change.
- **FR-003**: Each external input of the Jolt build MUST be pinned: the Jolt crates by git revision, each other crate by the committed lock file, the Rust toolchain by version, and the Jolt command-line tool by git revision with its lock file. The Jolt check MUST use the lock file as it is. No pin MAY point to a path outside the repository.
- **FR-004**: One command MUST install the pinned tools that the Jolt build needs. When the tools are installed already, it MUST install nothing. When a pinned tool is missing, the Jolt check MUST stop with an error that names this command.
- **FR-005**: One command MUST run the Jolt check: the format check, the linter with no warning for each proof mode, the build of the host and of the guest program, and the fast tests. `just all-check` MUST run it.
- **FR-006**: CI MUST run the Jolt check on each pull request that changes `jolt/`, its workflow or the `justfile`, and on each push to `next` and `main`. CI MUST run the slow tests of FR-014 only on pushes to `main` and on pull requests into `main`, as it runs the check of the Groth16 verifier.

Statement:

- **FR-007**: The guest program MUST check the statement of `token_logic`, with the same four public values in the same order and the same private inputs.
- **FR-008**: The guest program MUST compute the commitment, the nullifier and the key hash with the statement hash of spec 006 (research D1 and D2): SHA-256 of one domain byte and the inputs as 32 big-endian bytes, cut to the low 253 bits, with the domain numbers of `crates/arm/src/hash.rs`. The hash uses no curve point and no pairing.
- **FR-009**: The guest program MUST accept a signature only under the rule of the circuit: an ECDSA signature on P-256 with a low s, over the SHA-256 hash of the 32 big-endian bytes of the action tree root (`circuits/crates/token_logic/src/public_key.nr`).
- **FR-010**: The fast tests MUST run the checks of the guest program as plain code, with each case of acceptance scenarios 1 to 6 of User Story 2.
- **FR-011**: For each consumed token, a proof MUST show the same trace length and the same memory size, so that it does not show whether the quantity is 0 or whether the token is ephemeral.
- **FR-012**: The host MUST accept a proof only as a proof of a run with no failed check and with the given public values.

Proof modes and measurement:

- **FR-013**: The host MUST prove and verify in four proof modes: Dory, Dory with BlindFold, Akita, and Akita with Whiteout. The four proof modes MUST build from the same pinned Jolt revision.
- **FR-014**: The slow tests MUST, in each proof mode, prove and verify each accepted case of User Story 2, check that each changed public value makes the proof fail, and check FR-011.
- **FR-015**: One command MUST measure each proof mode on a consumed persistent token with a signature of its owner and print a Markdown table: the cycles of the guest program, the rounded trace length that the proof shows, the prove time and the peak memory of the proving process with all threads and with one thread, the proof size in bytes and the verify time. Each time MUST be the median of at least three runs, and the table MUST state the number of runs.

### Changes to Existing Behaviour

These changes stay on the branch `heueristik/jolt-workspace` until the prover switch (Assumptions).

- The `justfile` gets the recipes that install the Jolt tools, run the Jolt check, run the slow Jolt tests and run the measurement. `all-check` also runs the Jolt check.
- CI gets one workflow for the Jolt check and the slow Jolt tests.
- The components table of `README.md` gets a row for `jolt/`, and its section on tools names the Jolt tools.
- `CONTEXT.md` gets the terms zkVM, guest program and proof mode.
- No other tested behaviour changes. A leaf proof of the stack stays a ZK UltraHonk proof, and the AnomaVerifier, the circuits, the resource format and the public inputs stay as they are.

### Key Entities

- **Jolt workspace**: the folder `jolt/` with the host, the guest program and their pinned tools, in the layout of arm-risc0 (plan).
- **Guest program**: the RISC-V program that checks the statement of `token_logic`. It reads the public values and the private inputs, gives the public values as its output, and a run with a failed check ends in a failure that the proof shows.
- **Host**: the program that builds the inputs, runs the prover of a proof mode and verifies the proof.
- **Proof mode**: one configuration of the Jolt prover:
  - **Dory**: the Dory commitment scheme, which uses pairings over BN254. Its proofs are not zero-knowledge.
  - **Dory with BlindFold**: Dory with the BlindFold zero-knowledge protocol. Its proofs are zero-knowledge, and it uses pairings over BN254.
  - **Akita**: the Akita commitment scheme, which uses lattices and no curve. Its proofs are not zero-knowledge.
  - **Akita with Whiteout**: Akita with the Whiteout zero-knowledge protocol. Its proofs are zero-knowledge, and it uses no curve. Only this proof mode meets both aims of the experiment.
- **Public values**: the tag, the consumed flag, the action tree root and the app data hash, as in `token_logic`.
- **Private inputs**: the token, the nullifier key, the signer and the signature.
- **Measurement table**: the values of FR-015 for each proof mode, with the device, the date and the Jolt revision.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The Jolt check passes in CI and on the reference device. The plan reports the time of the CI job with no cache and with the cache of an earlier run.
- **SC-002**: For each fixture and each failure case of the Noir tests of `token_logic`, the code of the guest program accepts or rejects as the circuit does, and it computes the tag and the key hash that a reference of the statement hash of spec 006 computes.
- **SC-003**: In each of the four proof modes, each accepted case gives a proof that verifies, and each changed public value makes the proof fail.
- **SC-004**: In each proof mode, the proofs of all accepted consumed cases show the same trace length and the same memory size.
- **SC-005**: The research of this feature records the measurement table for the four proof modes on the reference device, next to the time of the UltraHonk logic proof of the same token from `just crates-prove-times`, with the device and the date.
- **SC-006**: The lock file of the main workspace is the same before and after the feature, and `just crates-check` builds no crate of `jolt/`.

## Threat Model

Adversaries and what they control:

- A party that sees a proof, such as a solver, a pool, the chain or an indexer. It wants the private inputs: the owner, the quantity, the nullifier key and the signature.
- A prover that wants a proof of a false statement, for example to consume a token that it does not own.
- A program on the device of the prover that measures the time, the memory use or the cache use of the prover.
- An attacker of the supply chain: the code of Jolt, of Akita and of the crates that Jolt patches, the Rust toolchain and the Jolt command-line tool.

Guarantees:

- The tests show that each proof mode accepts each valid case and rejects each invalid case and each changed public value.
- In Akita with Whiteout, a proof shows only the public values, the rounded number of cycles and the rounded memory size (Whiteout paper, §1.1), and the zero-knowledge property is statistical: it needs no hardness assumption. FR-011 makes these values the same for each consumed token.
- In Dory with BlindFold, Pedersen commitments hide the witness, and the Jolt book states that they hide it under the discrete logarithm assumption ([BlindFold](https://jolt.a16zcrypto.com/how/blindfold.html)). The pinned code commits on the BN254 curve.
- No code of the stack uses a Jolt proof, so a flaw in Jolt cannot change a transaction, a resource or the AnomaVerifier (FR-002).

Accepted risks:

- Jolt is alpha software. Its README states that it is "not suitable for production use", and it names no audit ([a16z/jolt](https://github.com/a16z/jolt)).
- Akita with Whiteout is in a draft pull request ([a16z/jolt#2603](https://github.com/a16z/jolt/pull/2603)). The Whiteout paper proves knowledge soundness under the Module-SIS assumption in the classical random oracle model only.
- The two Dory proof modes use pairings over BN254. The Ethereum Foundation tells users to treat BN254 as insecure ([blog post of 2026-12-06](https://blog.ethereum.org/2026/12/06/bn254-security-warning)). The soundness of Dory rests on hardness assumptions in the pairing groups of the curve ([Lee21](https://eprint.iacr.org/2020/1274)), and the hiding of BlindFold rests on the discrete logarithm assumption. So an attacker who breaks BN254 can possibly make false Dory proofs and learn the witness of a Dory with BlindFold proof that it recorded earlier. The feature measures these modes for comparison only.
- The prover does not run in constant time as a whole (Whiteout paper, §6.2). A program on the same device can learn from its time about the witness. Constitution X requires constant time only where an adversary can measure it, and this feature makes no proof for a user.
- The pinned revision of a draft branch can leave GitHub (Edge Cases).

Non-goals:

- A leaf proof that a transaction uses: no step circuit verifies a Jolt proof, no logic ref names a guest program, and no AnomaVerifier changes.
- A verifier of Jolt proofs on the EVM, a wrap of a Jolt proof, and recursion.
- A statement that is secure against a quantum computer: the token logic keeps P-256.
- The compliance circuit and the other logics.
- A measurement on a phone.
- The same bytes of the guest program on different machines. A later spec needs this when a guest program gets a logic ref.

## Assumptions

- The users are the developers of anoma-local, as in spec 001 and spec 002, so the spec uses the terms of `CONTEXT.md`.
- The reference device is the Apple M5 Pro with 64 GB of memory (spec 001, research D13).
- This spec is on `next`, but the code of the feature is not. The code stays on the branch `heueristik/jolt-workspace`, and its pull request into `next` stays open. It merges with the prover switch, step 6 of the [Jolt roadmap](../jolt-roadmap.md). Until then, `next` has no `jolt/`, no Jolt recipe and no Jolt workflow.
- On 2026-12-18, only the branch `whiteout/e2e` of a16z/jolt has Akita with Whiteout. Its draft pull request #2603 is not merged, and on the main branch the features `akita` and `zk` exclude each other (`crates/jolt-prover/src/lib.rs` at main `b272601`). So the workspace pins a revision of `whiteout/e2e` until #2603 merges, and then moves the pin to main. The plan checks that this revision builds the four proof modes.
- The Jolt book states that Dory uses pairings over BN254 or BLS12-381, that Akita uses lattices over a 128-bit prime field, and that BlindFold gives zero knowledge for Dory ([PCS appendix](https://jolt.a16zcrypto.com/how/appendix/pcs.html)).
- Jolt has inlines, instructions that make SHA-256 and P-256 faster in a guest program, and none for Poseidon2 ([Jolt book, inlines](https://jolt.a16zcrypto.com/how/optimizations/inlines.html); the folder `jolt-inlines` of the pinned revision). So the guest program uses the statement hashes of spec 006, which are SHA-256. Spec 006 is parked until the prover switch, so the stack keeps Poseidon2 meanwhile (spec 006, research D13).
- For scale only, not as a claim about this feature: the Whiteout paper proves an mDOC statement with two P-256 signature checks and SHA-256 in 1,018,562 cycles, with a proof of 106.7 KiB in 4.35 s on one thread and 0.74 s on 16 threads of an Apple M4 Max (Whiteout paper, Table 8; [PDF](https://people.cs.georgetown.edu/jthaler/whiteout.pdf), 2026-12-17).
- Out of scope: the compliance circuit, `intent_logic` and `trivial_logic`, a Jolt implementation of `CircuitProver`, and a change to the leaf proofs of the stack.

# Quickstart: Intent Infrastructure

**Feature**: [spec.md](spec.md) | **Plan**: [plan.md](plan.md)

This guide shows how to check that the feature works. The test names are the names that `/speckit-tasks` gives to the tests; the formats and interfaces are in [contracts/](contracts/).

## Prerequisites

- The prerequisites of [001 quickstart.md](../001-identity-and-keys/quickstart.md), and the wallet library of spec 001 for the end-to-end checks (plan, Order of Work).
- A local Nostr relay and a local Blossom server, as `crates/nostr-intent-pool/tests/common` starts them.

## Fast checks

These run in CI at each commit.

```bash
just crates-check
```

Expected:

- The contract tests of `IntentPool` pass for `MemoryIntentPool` and `NostrIntentPool` (contracts/interfaces.md): a blob comes back the same, an expired or withdrawn submission is not listed, two submissions have different withdrawal tokens, and a blob with another version byte is not listed.
- The contract tests of `TransactionSubmitter` pass for `MemorySubmitter`, and for `AlloySubmitter` on anvil.
- The format tests: the intent payload of version 1 round-trips with and without a fee; a payload with a fee quantity of 0 and a nonzero kind is rejected; the announcement rejects an unknown version, an unknown field, another deployment, a signature of another address, a stale key event and payload keys of another identity (contracts/formats.md).
- The solver tests: the solver reads an open payload with no key of the creator; it skips a submission below its minimum fee and fills one with no fee when the minimum is 0; it accepts an intent with an explicit fee only if the delta includes the fee; it skips a submission with a spent or in-flight nullifier.
- The wallet tests: `resend_submission` refuses a settled or void record; the scan sets `settled` and `void` as the data model states; no other operation sends a submission again; the withdrawal token is in no `Debug` output and no error.

## End-to-end checks

These prove transactions and run them on anvil, with a local relay and Blossom server. The first run makes the Groth16 setup, which takes minutes and about 8 GB of memory.

```bash
just crates-test-slow -p anoma-integration-test
```

Each user story has one test file:

| Test file | Scenario | Expected outcome |
| --- | --- | --- |
| `intent_infrastructure_swap.rs` | US1: two wallets with no native asset each put an intent for one solver that they choose by its payload keys in a pool; the solver service runs one round | One transaction settles both intents; each wallet receives what it wants; the solver identity receives the surplus; a party with all submissions and no solver key reads no payload (SC-002) |
| `intent_infrastructure_fee.rs` | US2: 8 intents that balance and 8 transfers that leave a fee, one submission with a changed proof and one whose resource is already spent | The 16 valid submissions settle (SC-003); the solver sends no transaction with a nullifier that was on chain at its second scan (SC-004) |
| `intent_infrastructure_open.rs` | US3: an open intent and an open transfer that leaves a fee; a second solver that the wallet never chose; then two solvers on one open intent | The second solver fills both with no key of the creator (SC-011); of the two solvers, one fill settles, and the creator receives what the terms want one time (SC-012) |
| `intent_infrastructure_announce.rs` | US4: two solvers with different fees announce; a third announcement names the address of the first solver; one solver rotates and announces again | Two wallets swap through the first solver of the list, and the solver identity receives the surplus (SC-001); the wallet lists two solvers with their addresses and leaves out the third announcement; after the rotation it shows the new keys only; `solver records` shows the settled and the open submissions of a chosen solver (SC-013) |
| `intent_infrastructure_operator.rs` | US5: a new pool and a new solver; a pool with a short lifetime drops a submission, and the wallet resends it; a user runs a solver for the user's own submissions with a funded address | The wallet changes to them with options only (SC-005); the resent submission settles (SC-006); the user's own submissions settle (SC-007) |

## Measurements

```bash
NARGO=nargo BB=bb cargo bench -p anoma-integration-test --features slow-tests --bench submission_scan
```

Expected: a Markdown table with the time and the bytes for one solver to read and check 10, 100 and 1,000 submissions on the reference device (SC-008, D12).

```bash
just crates-execution-gas
```

Expected: the gas and the calldata bytes of a transaction with 2 and with 8 submissions, with one chosen solver and with two (SC-009). The plan reports both tables in research.md, and the defaults of `--max-submission-bytes` and `--max-submissions` come from the first one.

```bash
just crates-matcher-times
```

Expected: a Markdown table with the time of the CP-SAT matcher for rounds of 2 to 10,000 submissions of three types, and the submissions that it chooses with each time limit (D15). The default of `--matcher-time-limit` comes from it.

```bash
git diff --exit-code -- contracts/src circuits
```

Expected: no change to the verifier or the circuits (SC-010).

## Manual walk-through on anvil

The commands `anoma-wallet` and `anoma-solver` come from `cargo build -p anoma-wallet-cli -p anoma-solver-service`, with `target/debug` in the `PATH`. Run each of the next two commands in its own terminal, from the root of the repository. Both keep their state in memory only.

```bash
just local-chain deployment.json
```

Expected: the RPC URL `http://localhost:8545` and the directory of the wrap keys, `target/tmp/wrap-keys/0x…`. Anvil runs the deployed contracts and makes a block every 2 seconds, and `deployment.json` names the chain as the home chain and the settlement chain.

```bash
just local-pool
```

Expected: the pool locator `ws://127.0.0.1:7777@http://127.0.0.1:3000` of a relay and a Blossom server.

The other commands read these options from the environment:

```bash
export ETH_RPC_URL=http://127.0.0.1:8545 ANOMA_POOLS=ws://127.0.0.1:7777@http://127.0.0.1:3000 ANOMA_POOL_LIFETIME=86400 ANOMA_CIRCUITS=circuits
```

Make the wallets of the solver, of Alice and of Bob (spec 001), each with a file for its store secret, and an issuer identity in the wallets of Alice and Bob:

```bash
anoma-wallet --store alice-wallet --store-secret-file alice.secret --deployment deployment.json identity new
```

```bash
anoma-wallet --store alice-wallet --store-secret-file alice.secret issuer new
```

Expected: the identifier string `anoma:1:eip155:31337:0x…:…` of identity 0, then of the issuer identity 1.

Run the solver with a funded gas key in `gas.key`, here the second test key of anvil, the directory of the wrap keys that `just local-chain` prints, and a minimum fee for each kind:

```bash
anoma-solver run --store solver --store-secret-file solver.secret --private-key-file gas.key --wrap-keys target/tmp/wrap-keys/0x… --minimum-fee intent:<issuer-a>:0 --minimum-fee intent:<issuer-b>:0 --minimum-fee fee:<issuer-a>:1 --minimum-fee fee:<issuer-b>:1
```

Expected: one line with the identity of the solver, one line for the announcement, then one line for each round.

```bash
anoma-wallet --store alice-wallet --store-secret-file alice.secret solver list
```

Expected: the solver with its identifier, its gas address, its logics and its minimum fees.

Each wallet mints tokens of its issuer for its identity 0 through the solver:

```bash
anoma-wallet --store alice-wallet --store-secret-file alice.secret --solver "anoma:1:eip155:31337:0x…" mint --issuer 1 --to "<identity 0 of alice>" --quantity 10 --fee 1
```

Expected: after the round that fills the mints, `scan` finds 10 tokens and shows the transaction as settled.

```bash
anoma-wallet --store alice-wallet --store-secret-file alice.secret --solver "anoma:1:eip155:31337:0x…" intent new --from 0 --give <issuer-a>:4 --want <issuer-b>:4
```

```bash
anoma-wallet --store alice-wallet --store-secret-file alice.secret submission list
```

Expected: the submission is open, with the time that it leaves the pool. After Bob's matching intent and one round of the solver, `scan` and `submission list` show it as settled, and `solver records` shows the time to settle.

```bash
anoma-wallet --store alice-wallet --store-secret-file alice.secret --open intent new --from 0 --give <issuer-a>:1 --want <issuer-b>:1
```

Expected: the wallet shows what each party reads and asks for a confirmation on the terminal before it sends. With no terminal, it sends only with `--yes`. `submission list` then shows the intent as open to each solver.

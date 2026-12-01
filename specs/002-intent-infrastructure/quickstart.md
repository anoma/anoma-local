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
git diff --exit-code -- contracts/src circuits
```

Expected: no change to the verifier or the circuits (SC-010).

## Manual walk-through on anvil

With anvil, the deployed contracts, a relay and a Blossom server running, and the wallets of spec 001 with tokens. Here the home chain is also the settlement chain.

```bash
anoma-solver run --store solver --store-secret-file solver.secret --rpc-url http://127.0.0.1:8545 --pool ws://127.0.0.1:7777@http://127.0.0.1:3000 --pool-lifetime 86400 --private-key-file gas.key --minimum-fee intent:<issuer>:0 --minimum-fee fee:<issuer>:1
```

Expected: one line for the announcement, then one line for each round.

```bash
anoma-wallet --store alice-wallet --pool ws://127.0.0.1:7777@http://127.0.0.1:3000 solver list
```

Expected: the solver with its identifier, its gas address, its logics and its minimum fees.

```bash
anoma-wallet --store alice-wallet --pool ws://127.0.0.1:7777@http://127.0.0.1:3000 --solver "anoma:1:eip155:31337:0x…" intent new --from 0 --give <issuer-a>:4 --want <issuer-b>:4
```

```bash
anoma-wallet --store alice-wallet submission list
```

Expected: the submission is open, with the time that it leaves the pool. After Bob's matching intent and one round of the solver, `scan` and `submission list` show it as settled, and `solver records` shows the time to settle.

```bash
anoma-wallet --store alice-wallet --pool ws://127.0.0.1:7777@http://127.0.0.1:3000 --open intent new --from 0 --give <issuer-a>:1 --want <issuer-b>:1
```

Expected: the wallet shows what each party reads and asks for a confirmation before it sends.

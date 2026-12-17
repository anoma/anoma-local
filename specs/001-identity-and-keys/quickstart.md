# Quickstart: Identity and Keys

**Feature**: [spec.md](spec.md) | **Plan**: [plan.md](plan.md)

This guide shows how to check that the feature works. The test names are the names that `/speckit-tasks` gives to the tests; the formats and interfaces are in [contracts/](contracts/).

## Prerequisites

- The tools of `README.md`, Requirements: Rust, Go, Foundry, Bun, nargo 1.0.0, bb 6.1.0 and OR-Tools.
- The cargo environment of this machine:

  ```bash
  export ORTOOLS_PREFIX=$HOME/.ortools/v9.15.6755 PROTOC=$HOME/.ortools/v9.15.6755/bin/protoc
  ```

- The new crates of the plan fetched once (Technical Context). After that, `CARGO_NET_OFFLINE=true` works again.

## Fast checks

These run in CI at each commit.

```bash
just contracts-check
```

Expected: the forge tests of the account pass (contracts/account.md, Contract tests), and the gas snapshot has `createAccount` and `rotate`.

```bash
just bindings-check
```

Expected: the bindings match the changed account and factory.

```bash
just crates-check
```

Expected:

- The derivation tests pass the SLIP-0010 NIST P-256 vectors and the known-answer tests of the layout (D5, D11).
- The contract tests of `KeyStateReader`, `KeyEventSubmitter`, `ChainReader` and `WalletStore` pass for each implementation (contracts/interfaces.md).
- The format tests reject an unknown version, a bad checksum and an inception whose CREATE2 address is not the identifier (contracts/formats.md).
- A test reads the raw bytes of a `SqlCipherStore` file and finds no key and no resource in clear.

## End-to-end checks

These prove transactions and run them on anvil. The first run makes the Groth16 setup, which takes minutes and about 8 GB of memory.

```bash
just crates-test-slow -p anoma-integration-test
```

Each user story has one test file:

| Test file | Scenario | Expected outcome |
| --- | --- | --- |
| `wallet_receive.rs` | US1: create an identity in an empty wallet with no funds; a second wallet sends tokens to the identifier string, which carries the inception | The first wallet shows the tokens; no transaction came from the identity; the account has no code (SC-013) |
| `wallet_intents.rs` | US2: eight intents over different tokens and one transfer of one identity; the solver fills them in a random order | Each settles (SC-003); no key in a payload matches a published external identity (SC-012) |
| `wallet_rotation.rs` | US3: copy the store, rotate for a theft with the phrase through a submitter that pays the gas | The copy cannot rotate or set keys (SC-002); the account is created and rotated in that order; the moves settle through the solver; a new transfer binds the new external identity (SC-005) |
| `wallet_planned_rotation.rs` | US3: a planned rotation with open intents | The intents stay open and settle (SC-011); the other resources move |
| `wallet_restore.rs` | US4: rotate three times with tokens under each key, delete the store, restore from the phrase | Each token of the four owner keys is spent (SC-001); a phrase with no use restores nothing |
| `wallet_issuer.rs` | US5: create an issuer, mint at two times, try to rotate | Both mints have one kind (SC-006); the rotation reverts with `NextKeyMismatch` |
| `wallet_home_chain.rs` | FR-028: two anvil chains, a home chain with the factory and a separate settlement chain with the stack; a sender on the settlement chain sends tokens to one identifier before and after a rotation on the home chain | Each resource binds the external identity that is current on the home chain (SC-014); the settlement chain has no account of the identity |

## Measurements

```bash
just crates-rotation-times
```

Expected: a Markdown table with the time from the start of a rotation to the settlement of its moves for 1, 8 and 32 tokens, the scan time against the number of discovery keys, and the restore time, on the reference device (D13). The plan reports the table in research.md.

## Manual walk-through on anvil

The command-line wallet does the same steps as the tests ([contracts/cli.md](contracts/cli.md)). Start the chain, the pool and the solver, and set the options in the environment, as in [the walk-through of spec 002](../002-intent-infrastructure/quickstart.md). Here the home chain is also the settlement chain, so `--home-rpc-url` is the `--rpc-url`. Bob has tokens of an issuer `<issuer>`, for example from a `mint` of his own issuer identity, and each command that sends gives `--solver` with the identifier string of the solver.

```bash
anoma-wallet --store alice-wallet identity new
```

Expected: 24 words, one time, and an identifier string `anoma:1:eip155:31337:0x…:…` with the inception.

```bash
anoma-wallet --store bob-wallet --solver "<solver>" transfer --from 0 --to "anoma:1:eip155:31337:0x…:…" --kind "<issuer>" --quantity 5 --fee 1
```

```bash
anoma-wallet --store alice-wallet scan
```

Expected: a balance of 5 for Alice.

```bash
anoma-wallet --store alice-wallet fee-policy set --kind "<issuer>" --fee 1
```

```bash
anoma-wallet --store alice-wallet --solver "<solver>" rotate 0 --reason theft --out rotation.json
```

```bash
anoma-wallet key-event submit rotation.json --private-key-file relayer.key
```

Expected: the account is created and rotated; `anoma-wallet resolve` of the identifier gives the new external identity; after `scan`, the tokens are under the new keys, less the fee of each move.

# Quickstart: Validate SHA-256 and the Growing-Depth Commitment Tree

Each scenario names the spec item that it checks. The rules are in [data-model.md](data-model.md) and the interfaces in [contracts/](contracts/).

## Prerequisites

- The tools of `just crates-tooling` and `just contracts-tooling`: nargo 1.0.0, bb 6.1.0, Foundry with solc 0.8.38.
- For the measurements: the reference device, the Apple M5 Pro with 64 GB (spec 001, research D13).

## 1. The same values in each part (User Story 2, SC-005)

```bash
cargo test -p anoma-arm --test statement_hash
```

```bash
just circuits-test
```

```bash
just contracts-test
```

Expected: each part checks the fixed values of [statement-hash.md](contracts/statement-hash.md), and the differential test of the tree passes for random lists of leaves.

## 2. Every check of CI (SC-001)

```bash
just all-check
```

Expected: it passes. `circuits-variants-check` finds the 36 compliance circuits current, and `contracts-code-hashes-check` finds the new creation code hashes.

## 3. Each flow end to end (User Story 1, SC-001)

```bash
just crates-test-slow
```

Expected: each slow test passes against the new AnomaVerifier on anvil, also a spend with a path to a historical root that is not the latest one.

## 4. Gas before and after (User Story 3, SC-002, SC-003)

Run each command on `next` at `d779a51` and on this branch:

```bash
just crates-execution-gas
```

```bash
just contracts-gas-snapshot
```

Expected: the append to a tree of 2^20 leaves costs at most 50,000 gas, and no flow costs more than on `next`. Record both tables in research.md (D12).

## 5. Proving time before and after (User Story 3, SC-004)

Run on the reference device, on `next` at `d779a51` and on this branch:

```bash
just crates-prove-times
```

Expected: the table shows the median time and the peak memory of each leaf proof, and the worst case of FR-015. Record both tables in research.md (D12).

## 6. The move from an earlier AnomaVerifier (User Story 4, SC-006)

On anvil, deploy the AnomaVerifier of `next` and of this branch, as the README describes.

1. With the wallet of `next`, wrap a quantity of an ERC-20 token under the earlier AnomaVerifier.
2. With the wallet of this branch, open that store and try a transfer. Expected: the wallet makes no proof and names the move in the README (FR-012).
3. With the wallet of `next`, unwrap the token.
4. With the wallet of this branch, create a wallet for the new AnomaVerifier and wrap the token.

Expected: the holder has the same quantity of the same ERC-20 token under the new AnomaVerifier.

# Contract: The Commitment Tree and the AnomaVerifier

**Decisions**: D4, D5, D8, D9 in [research.md](../research.md)

## `CommitmentTree` (abstract, `contracts/src/CommitmentTree.sol`)

`abstract contract CommitmentTree is GrowingDepthMerkleTree`, from `merkle-accumulators-0.1.0/src/GrowingDepthMerkleTree.sol`. It no longer imports `MerkleMountainBelt` or `Poseidon2T4`.

| Hook | Value |
| --- | --- |
| `_hashNodes(left, right)` | The statement hash of the domain "tree node" (9). |
| `_emptyLeaf()` | The statement hash of the domain "empty leaf" (19), as a constant. |
| `_emptySubtreeRootTable()` | 33 constants of 32 bytes, for the levels 0 to 32. |
| `_checkLeaf(leaf)` | Reverts `LeafNotInField(leaf)` for a leaf at or above the BN254 prime, as today. |

| Error | When |
| --- | --- |
| `LeafNotInField(bytes32 leaf)` | Unchanged. |
| `EmptyLeaf(uint256 leafIndex)` | From the library: an append of the empty leaf. |
| `CommitmentTreeFull(uint256 leafCount)` | New: an append that would make the leaf count 2^32 or more. It gives the leaf count before the append. |

## `AnomaVerifier`

| Member | Change |
| --- | --- |
| `execute` | Appends with `_append(_commitmentTree, commitments)`, then adds `_root(_commitmentTree)` to the historical roots. The growing-depth tree's `_append` returns no root. |
| `constructor` | Adds `_root(_commitmentTree)`, the empty leaf, to the historical roots, as today. |
| `commitmentCount`, `isCommitmentTreeRootHistorical`, `latestCommitmentTreeRoot` | Unchanged signatures and meaning (spec, FR-007). |
| `CommitmentTreeRootAdded(bytes32 root)` | Unchanged. |
| `VERSION() returns (string)` | New, in `IAnomaVerifier`: `"2.0.0"`. |

## Tests

| File | Checks |
| --- | --- |
| `contracts/test/CommitmentTree.unit.t.sol` | The fixed values of [statement-hash.md](statement-hash.md), the table against the node hash, the roots after 1, 2, 3 and 5 appends, `EmptyLeaf`, `LeafNotInField` and `CommitmentTreeFull`. |
| `contracts/test/CommitmentTree.differential.t.sol` | The root after random lists of leaves against `crates/tree-ffi`. |
| `contracts/test/CommitmentTree.gas.t.sol` | One append to a tree of 2^20 leaves that `vm.store` sets up, in the gas snapshot (D8). |
| `contracts/test/AnomaVerifier.unit.t.sol` | `VERSION()`. |

`creation-code-hashes.json` gets the new hashes of `AnomaVerifier` and `Groth16Verifier` (spec, FR-011).

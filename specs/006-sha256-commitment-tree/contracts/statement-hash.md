# Contract: The Statement Hash

**Decisions**: D1, D2, D3, D10 in [research.md](../research.md)

Three parts compute statement hashes: the Rust library (`crates/arm`), the circuits (`circuits/crates/arm`) and the contract (`contracts/src/CommitmentTree.sol`). Each must give the same value for the same domain and inputs. The domains and their inputs are in [data-model.md](../data-model.md).

## The function in each part

| Part | Function | Replaces |
| --- | --- | --- |
| Rust | `hash(domain: Domain, inputs: &[Fr]) -> Fr` in `crates/arm/src/hash.rs` | The Poseidon2 `hash` of today. |
| Rust | `poseidon2::hash(domain: Poseidon2Domain, inputs: &[Fr]) -> Fr` | Nothing: today's Poseidon2 hash for the domains of D3. |
| Noir | `hash<let N: u32>(domain: Field, inputs: [Field; N]) -> Field` in `circuits/crates/arm/src/hash.nr` | The Poseidon2 `hash` of today. |
| Noir | `poseidon2_hash<let N: u32>(domain: Field, inputs: [Field; N]) -> Field` | Nothing: the circuit-key hash only. |
| Solidity | `_hashNodes(bytes32 left, bytes32 right)` in `CommitmentTree` | `Poseidon2T4.hash3(9, left, right)`. |

The Noir function uses `sha256::digest` of `noir-lang/sha256` v0.3.0 and `low_253_bits` of `digest.nr`, which the circuits already use. The Rust function uses the `sha2` crate, which `crates/arm` already depends on. The contract calls the SHA-256 precompile with `sha256(abi.encodePacked(bytes1(0x09), left, right))` and keeps the low 253 bits.

## Fixed values

`crates/arm/tests/statement_hash.rs` checks one value for each domain of the data model, with the inputs 1, 2, 3 and so on in the order of the domain. The empty leaf has no inputs.

The Noir tests in `circuits/crates/arm` and the Solidity tests in `contracts/test/CommitmentTree.unit.t.sol` check the same values as constants. A test name says which part the value comes from, as `node_hash_matches_the_commitment_tree_contract` does today.

## Fails when

- A part gives another value for one domain: the fixed-value test of that part fails.
- A domain gets another number of inputs: its byte length changes, so its fixed value changes.

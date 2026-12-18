# Data Model: SHA-256 and the Growing-Depth Commitment Tree

## Statement hash

A hash that a proof checks or that the AnomaVerifier computes (spec, Key Entities).

| Field | Rule |
|---|---|
| `domain` | One byte from the table below. Each domain has a fixed number of inputs. |
| `inputs` | Field elements of the BN254 scalar field, each as 32 big-endian bytes. |
| message | `domain` followed by the inputs, `1 + 32 × inputs` bytes. |
| value | The low 253 bits of SHA-256 of the message, read big-endian (research D1). Always below 2^253, so always a field element. |

| Value | Domain | Inputs, in order | Computed in |
|---|---|---|---|
| 1 | Commitment | logic ref, label ref, value ref, quantity, nonce, nullifier key commitment, is ephemeral, rcm | Rust, compliance |
| 2 | Nullifier | nullifier key, nonce, psi, commitment | Rust, compliance |
| 3 | Nullifier key | nullifier key | Rust, compliance, token logic, intent logic |
| 4 | Rcm | rand seed, nonce | Rust, compliance |
| 5 | Psi | rand seed, nonce | Rust, compliance |
| 6 | Nonce | index among the created resources, nullifiers digest | Rust, compliance |
| 7 | Kind | logic ref, label ref, counter | Rust, compliance |
| 8 | Action tree | left, right | Rust, step |
| 9 | Tree node | left, right | Rust, compliance, contract |
| 10 | Terms | the six fields of `Terms` in `circuits/crates/intent_logic` | Rust, intent logic |
| 11 | Public key | x high, x low, y high, y low | Rust, token logic |
| 15 | Nullifiers | digest, nullifier | Rust, compliance |
| 19 | Empty leaf | none | Rust, contract (as a constant) |

The inputs and their order do not change, only the hash function. Domain 9 was "belt node" (research D2).

## Poseidon2 hash

Unchanged (research D3). Its own domain type in Rust, `Poseidon2Domain`.

| Value | Domain | Computed in |
|---|---|---|
| 12 | Shared key | Rust (discovery) |
| 13 | Keystream | Rust (discovery) |
| 14 | Ciphertext tag | Rust (discovery) |
| 16 | Circuit keys | Rust (prover), step, root |
| 17 | Fee payload | Rust (intent) |
| 18 | Intent payload | Rust (intent) |

## Commitment tree

The growing-depth tree of `merkle-accumulators` 0.1.0, one for each AnomaVerifier (research D4).

| Field | Rule |
|---|---|
| leaf count | 0 to 2^32 − 1. An append that would reach 2^32 reverts with `CommitmentTreeFull`. |
| depth | The bit length of the leaf count: 0 for no leaves, 1 for 1 leaf, 32 for 2^31 to 2^32 − 1 leaves. |
| leaf | A commitment. Not the empty leaf (`EmptyLeaf`), and below the BN254 prime (`LeafNotInField`). |
| empty leaf | The statement hash of the domain "empty leaf". It fills each position after the last leaf. |
| empty subtree roots | 33 constants for the levels 0 to 32: level 0 is the empty leaf, and each level is the node hash of two copies of the level below. |
| root | The root of the perfect tree of `depth` levels over the leaves and the empty leaves after them. The root of the tree with no leaves is the empty leaf. |
| historical roots | Each root that the tree had, as today. The constructor adds the root of the empty tree. |

**State transitions**: Only `execute` of the AnomaVerifier appends. It appends the commitments of a transaction in their order, and then adds the new root to the historical roots and emits `CommitmentTreeRootAdded`.

## Membership path

| Field | Rule |
|---|---|
| `siblings` | 32 field elements. The first `length` are the siblings from the leaf up. The rest are zero and do not change the root. |
| `sibling_is_left` | 32 flags, one for each sibling. |
| `length` | The depth of the tree at the root: 1 to 32. |

The compliance circuit computes the root from the commitment and the path. The root is a public input. A path of another length does not lead to the root, because a commitment, a node and the empty leaf have different domains (spec, Edge Cases).

## Compliance circuit

`compliance_<c>_<k>` for 1 ≤ c ≤ 8 and 0 ≤ k ≤ 8 − c: 36 circuits (research D6).

| Part | Rule |
|---|---|
| slots | `c + k`. The slots 0 to c − 1 are consumed, and the slots c to c + k − 1 are created. |
| public input | The `ComplianceInstance` of today, unchanged: for each slot its flag `is_consumed`, tag, logic ref, commitment tree root and app data hash, then the delta. |
| pattern check | The flag `is_consumed` of slot i is true if and only if i < c. |
| consumed slot | The checks of a consumed resource of today, with a path of research D5. |
| created slot | The checks of a created resource of today. |

## Action

| Field | Rule |
|---|---|
| resources | The consumed resources first, then the created resources. Each group keeps the order of the caller. At most 8. |
| compliance circuit | `compliance_<consumed>_<created>` of its resources. |

## Circuit keys

The key hashes that the step and root circuits check, hashed with Poseidon2 (domain 16).

| Part | Count |
|---|---|
| compliance keys, by consumed and created count | 36 |
| first step keys, by action size | 8 |
| next step keys, by action size | 8 |

The step circuit of an action of n resources counts the consumed flags of the compliance public input, c, and checks the key hash of `compliance_<c>_<n − c>`.

## AnomaVerifier

| Part | Rule |
|---|---|
| `VERSION()` | `"2.0.0"`. The earlier AnomaVerifier has no `VERSION()`. |
| events and views | Unchanged (spec, FR-007). |

## Wallet store

Unchanged. The settings keep the AnomaVerifier of the wallet's creation. Before it proves, the wallet checks the major version of that AnomaVerifier (research D9).

# Contract: The Compliance Circuits and the Prover

**Decisions**: D5, D6, D9 in [research.md](../research.md)

## Circuits

| Circuit | Change |
| --- | --- |
| `compliance_<c>_<k>` | 36 circuits, for 1 ≤ c ≤ 8 and 0 ≤ k ≤ 8 − c. They replace `compliance_1` to `compliance_8`. The rules are in [data-model.md](../data-model.md). |
| `first_step_<n>`, `next_step_<n>` | Each checks the compliance key hash for the count of consumed flags in the compliance public input. |
| `root` | Its constant `CIRCUIT_KEYS` holds the 52 key hashes. |
| `token_logic`, `intent_logic` | The statement hashes change. The public inputs do not. |

`just circuits-variants` generates the 36 compliance circuits and the step circuits, and `just circuits-variants-check` checks that the generated files are current.

## `crates/prover`

| Item | Change |
| --- | --- |
| `compliance_circuit(resource_count)` | Becomes `compliance_circuit(consumed, created) -> String`, which gives `compliance_<consumed>_<created>`. |
| `Action::new` | Puts the consumed resources first, each group in the order of the caller, before it sets the nonces. |
| `circuit_keys` | Hashes the 36 compliance keys in the order of c, then k, then the step keys by size. |

## `crates/wallet`

The wallet builds `GrowingDepthMerkleTree` with the SHA-256 node hasher from the commitments that it reads, instead of `anoma_arm::belt::Belt` (`state.rs`, `issuer.rs`, `transaction.rs`).

Before it proves a transaction, the wallet reads `VERSION()` of the AnomaVerifier in its settings. If the call fails or the major version is not 2, it returns an error that names the move in the README, and it makes no proof.

# Data Model: Prove the Token Logic With the Jolt zkVM in Its Own Workspace

This feature stores no data. The entities below are the values that pass between the prover crate and the guest program, and the values of the measurement. The terms follow `CONTEXT.md` and the spec.

## Field element

- A value of the scalar field of BN254, as in `circuits/` and `crates/arm`.
- Encoding: 32 big-endian bytes.
- Validation: the guest program rejects an encoding whose value is not below the modulus, so each field element has one encoding (research D7).

## Public values

The `LogicInstance` of `arm_core`: the public inputs of `token_logic`, in this order (`circuits/crates/token_logic/src/main.nr`). The guest program returns it as its output:

| Field | Type | Rule |
|---|---|---|
| `tag` | field element | For a consumed token, the nullifier of the token. |
| `is_consumed` | bool | Whether the action consumes the token. |
| `action_tree_root` | field element | The root that the signer signs. |
| `app_data_hash` | field element | Not checked, as in the circuit. |

The proof binds the public values: the verifier gets the instance from its caller, and a changed value makes the proof fail (FR-012, SC-003).

## Private inputs

The private inputs of `token_logic`. The `TokenLogicWitness` of `token-logic-witness` holds them and the four public values, and the guest program reads it as untrusted advice, so that the proof does not show the private inputs (research D6). `constrain()` runs the checks of Run outcome and returns the four public values as the `LogicInstance`:

| Field | Type | Rule |
|---|---|---|
| `token.logic_ref` | field element | |
| `token.label_ref` | field element | The key hash of the issuer. |
| `token.value_ref` | field element | The key hash of the owner. |
| `token.quantity` | u128 | |
| `token.nonce` | field element | |
| `token.nullifier_key_commitment` | field element | Must equal the hash of the nullifier key under the domain `NullifierKey`. |
| `token.is_ephemeral` | bool | |
| `token.rand_seed` | field element | |
| `nullifier_key` | field element | |
| `signer.x`, `signer.y` | 32 big-endian bytes each | The P-256 public key of the signer. Not read when the quantity is 0. |
| `signature` | 64 bytes: r then s, big-endian | ECDSA on P-256 with s at most half of the group order. Not read when the quantity is 0. |

## Derived values

The guest program computes these values with the statement hash of spec 006 (research D1 and D2): SHA-256 of one domain byte and the inputs as 32 big-endian bytes, cut to the low 253 bits, with the domain numbers of `crates/arm/src/hash.rs`:

| Value | Definition |
|---|---|
| `rcm` | hash(`Rcm`, [rand_seed, nonce]) |
| `psi` | hash(`Psi`, [rand_seed, nonce]) |
| commitment | hash(`Commitment`, [logic_ref, label_ref, value_ref, quantity, nonce, nullifier_key_commitment, is_ephemeral, rcm]) |
| nullifier key commitment | hash(`NullifierKey`, [nullifier_key]) |
| nullifier | hash(`Nullifier`, [nullifier_key, nonce, psi, commitment]) |
| key hash | hash(`PublicKey`, [x_high, x_low, y_high, y_low]), where each half is 16 big-endian bytes as a field element |
| signed digest | SHA-256 of the 32 big-endian bytes of `action_tree_root` |

## Run outcome

- **Accepted**: the run ends without a failed check. The proof verifies with the public values.
- **Rejected**: a check fails, and the run ends in a panic. The Jolt proof of such a run carries the panic flag, and the host rejects it (FR-012). A failed P-256 or field check in a Jolt inline makes the proof invalid instead (research D5).

The checks, in order, for a consumed token:

1. Each field element of the inputs is below the modulus.
2. The nullifier key opens the nullifier key commitment of the token.
3. The tag equals the nullifier of the token.
4. If the quantity is not 0: the key hash of the signer equals the label ref of an ephemeral token or the value ref of a persistent token.
5. If the quantity is not 0: the signature is valid under rule FR-009.

A run for a quantity of 0 skips steps 4 and 5, so it is shorter. The host proves each run with the same padded trace length and the same RAM size, so the proof does not show the shorter run (FR-011, research D8).

## Proof mode

| Proof mode | Jolt features | Commitment scheme | Zero-knowledge | Uses pairings over BN254 |
|---|---|---|---|---|
| Dory | none | Dory | no | yes |
| Dory with BlindFold | `zk` | Dory | yes (BlindFold) | yes |
| Akita | `akita` | Akita | no | no |
| Akita with Whiteout | `akita`, `zk` | Akita | yes (Whiteout) | no |

One build of the host proves in one proof mode, because Jolt selects the protocol at compile time (research D4).

## Measurement row

One row of the table of FR-015:

| Column | Unit | Source |
|---|---|---|
| Proof mode | | |
| Threads | count | All threads of the device, or 1 |
| Cycles | count | The length of the execution trace |
| Rounded trace length | count | The padded trace length of the proof configuration |
| Prove time | ms, median | Wall time of the prove call |
| Peak memory | MiB | Maximum resident set size of the process |
| Proof size | bytes | Length of the serialized proof |
| Verify time | ms, median | Wall time of the verify call |
| Runs | count | Number of runs for each median |

The table also states the device, the date and the Jolt revision.

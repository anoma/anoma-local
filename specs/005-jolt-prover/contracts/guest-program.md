# Contract: The Guest Program and the Prover

**Decisions**: D5, D6, D7, D8, D12, D14 in [research.md](../research.md)

## Guest program `token-logic-guest`

The entry point `token_logic` checks the statement of `circuits/crates/token_logic/src/main.nr`. [data-model.md](../data-model.md) gives the encoding of each value and the order of the checks.

| Value | Visibility | Type |
| --- | --- | --- |
| `witness` | untrusted advice | `TokenLogicWitness` of `token-logic-witness`: the four public values and the private inputs of data-model.md |
| output | public | `LogicInstance` of `arm_core`: `tag`, `is_consumed`, `action_tree_root`, `app_data_hash` |

- The body reads the witness, calls `constrain()` and returns the instance. It has no check of its own.
- A run with no failed check ends at the success address of Jolt, and its panic flag is not set.
- A run with a failed check panics, and its panic flag is set. A failed check inside a Jolt inline can make the prover fail instead.
- The maximum padded trace length and the memory layout are constants of the guest crate. The prover crate reads them from the built program.

`constrain()` of `TokenLogicWitness` runs the same checks as plain code on the host, with the feature `host` (FR-010).

## Prover `anoma-rm-jolt`

The crate has one proof mode for each build (D5). It is generic over the witness and the instance of a guest program. Its library gives:

| Operation | Inputs | Output | Errors |
| --- | --- | --- | --- |
| `build` | the name of the guest program | the guest program and its preprocessing for the proof mode of the build | the `jolt` binary is missing, the guest build fails, the preprocessing fails |
| `prove` | the guest program, the witness | the instance and a proof with the trace length and the RAM size of D8 | the run panics (a failed check), the run is longer than the maximum trace length, the prover fails |
| `verify` | the guest program, the instance, a proof | success | the proof is not valid, the panic flag is set, the output is not the instance, the trace length or the RAM size is not the value of D8 |

Guarantees:

- `prove` gives no proof for a run with a failed check. It traces the run first, and it stops when the panic flag is set.
- `verify` accepts only a proof of a run with no failed check whose output is the given instance (FR-012).
- Each proof of an accepted consumed case has the same trace length and RAM size (FR-011).

## Measurement binary `prove_times` of `token-logic`

- Input: none. The environment variable `RAYON_NUM_THREADS` sets the threads; when it is not set, the prover uses all threads.
- Output: one Markdown row on standard output with the columns of the measurement row of data-model.md.
- Exit code 0 when each of the three proofs verifies; else not 0, with the error on standard error.

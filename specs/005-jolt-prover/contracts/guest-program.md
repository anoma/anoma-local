# Contract: The Guest Program and the Host

**Decisions**: D5, D6, D7, D8, D12 in [research.md](../research.md)

## Guest program `anoma-jolt-token-logic`

The entry point `token_logic` checks the statement of `circuits/crates/token_logic/src/main.nr`. [data-model.md](../data-model.md) gives the encoding of each value and the order of the checks.

| Argument | Visibility | Type |
| --- | --- | --- |
| `tag` | public input | field element |
| `is_consumed` | public input | bool |
| `action_tree_root` | public input | field element |
| `app_data_hash` | public input | field element |
| `private` | untrusted advice | the private inputs of data-model.md |

- Output: none.
- A run with no failed check ends at the success address of Jolt, and its panic flag is not set.
- A run with a failed check panics, and its panic flag is set. A failed check inside a Jolt inline can make the prover fail instead.
- The maximum padded trace length and the memory layout are constants of the guest crate. The host reads them from the built program.

The library of the crate also exports the checks as plain functions, which run on the host with the feature `host` (FR-010).

## Host `anoma-jolt-host`

The host has one proof mode for each build (D5). Its library gives:

| Operation | Inputs | Output | Errors |
| --- | --- | --- | --- |
| `build` | none | the guest program and its preprocessing for the proof mode of the build | the `jolt` binary is missing, the guest build fails, the preprocessing fails |
| `prove` | the guest program, the public values, the private inputs | a proof with the trace length and the RAM size of D8 | the run panics (a failed check), the run is longer than the maximum trace length, the prover fails |
| `verify` | the guest program, the public values, a proof | success | the proof is not valid, the panic flag is set, the public values differ, the trace length or the RAM size is not the value of D8 |

Guarantees:

- `prove` gives no proof for a run with a failed check. It traces the run first, and it stops when the panic flag is set.
- `verify` accepts only a proof of a run with no failed check and with the given public values (FR-012).
- Each proof of an accepted consumed case has the same trace length and RAM size (FR-011).

## Measurement binary `prove_times`

- Input: none. The environment variable `RAYON_NUM_THREADS` sets the threads; when it is not set, the prover uses all threads.
- Output: one Markdown row on standard output with the columns of the measurement row of data-model.md.
- Exit code 0 when each of the three proofs verifies; else not 0, with the error on standard error.

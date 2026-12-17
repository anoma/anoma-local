# Contract: Commands

**Decisions**: D6, D7, D9, D10 in [research.md](../research.md)

## The command-line wallet

The command `anoma-wallet` of [001 contracts/cli.md](../../001-identity-and-keys/contracts/cli.md) changes as below. Each command still calls one operation of the library and nothing else.

### Global options

| Option | Environment variable | Change |
| --- | --- | --- |
| `--pool <RELAYS>@<BLOSSOM>…` | `ANOMA_POOLS` | New, in place of `--pool-relay` and `--pool-blossom`. One pool: its relays, separated by commas, then `@` and its Blossom server. The user gives it once for each pool. |
| `--pool-lifetime <SECONDS>` | `ANOMA_POOL_LIFETIME` | As in spec 001; it applies to each pool. |
| `--solver <SOLVER>…` | `ANOMA_SOLVER` | Takes the identifier string of an announced solver, or its payload keys as before. The user can give it more than once. |
| `--open` | | New. Makes the submission open, after the disclosure of FR-025. |
| `--yes` | | New. Skips the confirmations of `--open` and of a fee below a minimum. |

A command that sends a submission needs at least one `--pool`, and `--solver` or `--open`.

### Commands

| Command | Operation |
| --- | --- |
| `intent new --from <IDENTITY> --give <ISSUER>:<N> --want <ISSUER>:<N> [--fee <ISSUER>:<N>]` | `create_intent`; `--fee` sets the explicit fee. |
| `solver list` | `solvers`: each valid announced solver, with its identifier, gas address, logics and minimum fees. |
| `solver records` | `solver_records`: for each chosen solver, its submissions, settled, void and open, and the time to settle of each settled one. |
| `submission list` | `submissions`: each record, its state, and each pool with the time that it leaves or left. |
| `submission resend <BLOB-HASH> [--pool …]` | `resend_submission`, to the named pools or to all pools of the record. |
| `submission withdraw <BLOB-HASH>` | `withdraw_submission`. It prints that a solver that has the submission can still fill it. |

`<BLOB-HASH>` is the hexadecimal SHA-256 hash of the blob, as `submission list` prints it.

## The solver

**Binary**: `anoma-solver` in the crate `anoma-solver-service`.

```text
anoma-solver run [options]
anoma-solver announce [options]
```

`run` announces the solver, then runs a round every interval until it gets SIGINT or SIGTERM. `announce` announces once and exits.

| Option | Environment variable | Default |
| --- | --- | --- |
| `--store <DIR>` | `ANOMA_SOLVER_STORE` | `~/.anoma-local/solver`; the wallet store of the solver identity |
| `--store-secret-file <FILE>` | `ANOMA_SOLVER_STORE_SECRET_FILE` | none; required, because the service runs with no terminal |
| `--identity <IDENTITY>` | `ANOMA_SOLVER_IDENTITY` | the first identity of the store |
| `--rpc-url`, `--home-rpc-url`, `--deployment` | as in spec 001 | as in spec 001 |
| `--pool <RELAYS>@<BLOSSOM>…` | `ANOMA_POOLS` | none; at least one |
| `--pool-lifetime <SECONDS>` | `ANOMA_POOL_LIFETIME` | none; required |
| `--keystore <FILE>` or `--private-key-file <FILE>` | `ANOMA_SOLVER_GAS_KEY_FILE` | none; one is required: the key of the gas address |
| `--nostr-key-file <FILE>` | `ANOMA_SOLVER_NOSTR_KEY_FILE` | `<store>/nostr.key`, made at the first run: the key that signs the announcement events |
| `--minimum-fee <TYPE>:<ISSUER>:<N>…` | | none; `<TYPE>` is `intent` or `fee`. A kind with no entry is not accepted. |
| `--logic <LOGIC-REF>…` | | the token logic and the intent logic |
| `--no-open` | | reads open submissions; with this option it does not |
| `--poll-interval <MILLISECONDS>` | | the poll interval of the alloy provider; used only when `--rpc-url` is not a WebSocket URL. Rounds follow the blocks of the settlement chain (D6). |
| `--max-submission-bytes <N>`, `--max-submissions <N>` | | from the measurement of SC-008 (D12) |
| `--matcher-time-limit <MILLISECONDS>` | | 10000 (10 s), from the measurement of the matcher (D15); at least 1. At the limit, the round fills the best choice that CP-SAT found, or no submission if it found none. |
| `--json` | | text for people |

Secrets come only from files that an option names, never from an argument or an environment variable value (FR-021 of spec 001). Each round writes one line: the counts of the `RoundReport` and the transaction hash. No line holds a payload, a key or a token.

Exit codes: `0` after SIGINT or SIGTERM, or after `announce`; `1` an error at the start, with one line on standard error that names the item; `2` a usage error from `clap`. An error inside a round does not stop `run`.

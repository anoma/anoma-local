# Contract: Commands

**Decisions**: D6, D7, D9, D10 in [research.md](../research.md)

## The command-line wallet

The command `anoma-wallet` of [001 contracts/cli.md](../../001-identity-and-keys/contracts/cli.md) changes as below. Each command still calls one operation of the library and nothing else.

### Global options

| Option | Environment variable | Change |
| --- | --- | --- |
| `--pool <RELAYS>@<BLOSSOM>…` | `ANOMA_POOLS` | New, in place of `--pool-relay` and `--pool-blossom`. One pool: its relays, separated by commas, then `@` and its Blossom server. The user gives it once for each pool. `ANOMA_POOLS` holds the pools, separated by spaces. |
| `--pool-lifetime <SECONDS>` | `ANOMA_POOL_LIFETIME` | As in spec 001; it applies to each pool. |
| `--solver <SOLVER>…` | `ANOMA_SOLVER` | Takes the identifier string of an announced solver, or its payload keys as before: a value that starts with `anoma:` is an identifier string. The user can give it more than once. `ANOMA_SOLVER` holds the solvers, separated by spaces. |
| `--open` | | New. Makes the submission open, after the disclosure of FR-025. |
| `--yes` | | New. Skips the confirmations of `--open` and of a fee below a minimum. |

A command that sends a submission needs at least one `--pool`, and `--solver` or `--open`; without them it exits with a usage error, code 2. Before it sends, the command writes on standard error a warning for each chosen solver whose announcement does not take the fee and, with `--open`, the disclosure of each submission. If it wrote any, it then asks one question for all of them, unless `--yes` is given. With no terminal, it sends only with `--yes`, and else it exits with code 1. `rotate` asks after it signs the key event: if the user answers no, it prints the signed key event and sends no move.

The moves that `scan` and `identity follow` send for late resources go to the solvers of `--solver`, and they are never open.

### Commands

| Command | Operation |
| --- | --- |
| `intent new --from <IDENTITY> --give <ISSUER>:<N> --want <ISSUER>:<N> [--fee <ISSUER>:<N>]` | `create_intent`; `--fee` sets the explicit fee. |
| `solver list` | `solvers`: each valid announced solver, with its identifier, gas address, logics and minimum fees. |
| `solver records` | `solver_records`: for each chosen solver, its submissions, settled, void and open, and the time to settle of each settled one. |
| `submission list` | `submissions`: each record, its state, and each pool with the time that it leaves or left. |
| `submission resend <BLOB-HASH>` | `resend_submission`, to the pools of `--pool`, or to the pools of the record if `--pool` is not given. It prints each pool that refuses the submission. |
| `submission withdraw <BLOB-HASH>` | `withdraw_submission`, to the pools of `--pool`, or to the pools of the record if `--pool` is not given. It prints each pool that fails, and that a solver that has the submission can still fill it. |

`<BLOB-HASH>` is the hexadecimal SHA-256 hash of the blob, as `submission list` prints it. Both `submission` commands that use the pools need `--pool-lifetime`.

## The solver

**Binary**: `anoma-solver` in the crate `anoma-solver-service`.

```text
anoma-solver run [options]
anoma-solver announce [options]
```

`run` prints the identity of the solver and announces the solver. Then it runs a round at the start and at each new block of the settlement chain, until it gets SIGINT or SIGTERM, and it announces the solver again when the announcement is due ([data-model.md](../data-model.md), State of the solver service). `announce` takes the same options, announces once and exits.

| Option | Environment variable | Default |
| --- | --- | --- |
| `--store <DIR>` | `ANOMA_SOLVER_STORE` | `~/.anoma-local/solver`; the wallet store of the solver identity |
| `--store-secret-file <FILE>` | `ANOMA_SOLVER_STORE_SECRET_FILE` | none; required, because the service runs with no terminal |
| `--identity <IDENTITY>` | `ANOMA_SOLVER_IDENTITY` | the first identity of the store |
| `--rpc-url <URL>` | `ETH_RPC_URL` | none; required: the RPC of the settlement chain |
| `--home-rpc-url <URL>` | `ANOMA_HOME_RPC_URL` | the `--rpc-url`, if the settlement chain is the home chain |
| `--block-range <BLOCKS>` | `ANOMA_BLOCK_RANGE` | 10,000, as in spec 001 |
| `--deployment <FILE>` | `ANOMA_DEPLOYMENT` | the deployments in the wallet store |
| `--pool <RELAYS>@<BLOSSOM>…` | `ANOMA_POOLS`, with the pools separated by spaces | none; at least one |
| `--pool-lifetime <SECONDS>` | `ANOMA_POOL_LIFETIME` | none; required |
| `--keystore <FILE>` and `--keystore-password-file <FILE>` | `ANOMA_SOLVER_KEYSTORE`, `ANOMA_SOLVER_KEYSTORE_PASSWORD_FILE` | none; these two or `--private-key-file` are required: the key of the gas address |
| `--private-key-file <FILE>` | `ANOMA_SOLVER_GAS_KEY_FILE` | none; the private key of the gas address in hexadecimal |
| `--nostr-key-file <FILE>` | `ANOMA_SOLVER_NOSTR_KEY_FILE` | `<store>/nostr.key`, which the first run makes if it does not exist: the key that signs the announcement events |
| `--minimum-fee <TYPE>:<ISSUER>:<N>…` | | none; `<TYPE>` is `intent` or `fee`, and `<ISSUER>` is the identifier string of the issuer. A kind with no entry is not accepted. |
| `--no-open` | | reads open submissions; with this option it does not |
| `--poll-interval <MILLISECONDS>` | | the poll interval of the alloy provider; used only when `--rpc-url` is not a WebSocket URL. Rounds follow the blocks of the settlement chain (D6). |
| `--max-submission-bytes <N>` | | 262,144 (256 KiB, D12). A round downloads each blob, and does not check a blob above this size. |
| `--max-submissions <N>` | | 1,000 (D12) |
| `--matcher-time-limit <MILLISECONDS>` | | 10,000 (10 s), from the measurement of the matcher (D15); at least 1. At the limit, the round fills the best choice that CP-SAT found, or no submission if it found none. |
| `--circuits <DIR>` | `ANOMA_CIRCUITS` | none; required: the compiled circuits |
| `--wrap-keys <DIR>` | `ANOMA_WRAP_KEYS` | none; required: the keys of the Groth16 wrapper of the root circuit of the deployment, for example `target/tmp/wrap-keys/<key hash>`, which `just local-chain` prints |
| `--json` | | text for people |

The solver fills the token logic and the intent logic, and its announcement names both. No option changes them.

Secrets come only from files that an option names, never from an argument or an environment variable value (FR-021 of spec 001). `run` writes one line with the identity, then one line for each announcement with its sequence number and the error of each pool that refuses it, and one line for each round with the counts of the `RoundReport` and the transaction hash. No line holds a payload, a key or a token.

Exit codes: `0` after SIGINT or SIGTERM, or after `announce`; `1` an error at the start, with one line on standard error that names the item, or an `announce` that no pool takes; `2` a usage error from `clap`. An error inside a round, or of a later announcement, does not stop `run`.

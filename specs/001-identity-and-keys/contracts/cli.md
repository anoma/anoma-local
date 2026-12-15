# Contract: The command-line wallet

**Binary**: `anoma-wallet` in the crate `anoma-wallet-cli` | **Library**: [library.md](library.md)

The command works as `cast wallet` does: each run opens the store, does one operation and exits. There is no daemon. Each command calls one operation of the library and nothing else (FR-020).

## Global options

| Option | Environment variable | Default |
| --- | --- | --- |
| `--store <DIR>` | `ANOMA_WALLET_STORE` | `~/.anoma-local/wallet`; the store is `<DIR>/wallet.db`, with its header `<DIR>/wallet.db.header.json` (formats.md) |
| `--store-secret-file <FILE>` | `ANOMA_WALLET_STORE_SECRET_FILE` | a prompt on the terminal, with no echo |
| `--rpc-url <URL>` | `ETH_RPC_URL` | none; required by commands that read the settlement chain |
| `--home-rpc-url <URL>` | `ANOMA_HOME_RPC_URL` | the `--rpc-url`, if the settlement chain is the home chain; required by commands that resolve an identifier or submit a key event (D14) |
| `--block-range <BLOCKS>` | `ANOMA_BLOCK_RANGE` | `10000`; the largest number of blocks in one `eth_getLogs` request |
| `--deployment <FILE>` | `ANOMA_DEPLOYMENT` | the deployments of the home chain and of the settlement chain, by chain ID, in `anoma-bindings` |
| `--pool-relay <URL>…` | `ANOMA_POOL_RELAYS` | none; the Nostr relays of the intent pool; required by commands that send a partial transaction |
| `--pool-blossom <URL>` | `ANOMA_POOL_BLOSSOM` | none; the Blossom server of the intent pool; required with `--pool-relay` |
| `--pool-lifetime <SECONDS>` | `ANOMA_POOL_LIFETIME` | none; how long the pool keeps each submission; required with `--pool-relay`; the wallet keeps the expiry of each transaction (data-model, Transaction) |
| `--solver <KEYS>` | `ANOMA_SOLVER` | none; required by commands that send a partial transaction |
| `--circuits <DIR>` | `ANOMA_CIRCUITS` | none; the compiled circuits; required by commands that prove. The prover works in `<DIR of --store>/prover` |
| `--json` | | text for people |

A command uses a chain only if its operation reads the chain. With no `--rpc-url`, the wallet knows the chain ID of each deployment from the deployment file or from the store, and an operation that reads a chain fails with an error that names the missing option. So `identity new --deployment <FILE>` needs no RPC. On `identity new` with no deployment file, the wallet asks the RPCs for their chain IDs and takes the deployments of those chains from `anoma-bindings`. The other commands take the deployments from the store; with `--deployment`, the deployments of the file must be those of the store.

A command that sends a partial transaction fails before it does anything if `--pool-relay`, `--pool-blossom`, `--pool-lifetime`, `--solver` or `--circuits` is missing. Only such a command connects to the relays.

Secrets come only from a prompt with no echo or from a file that an option names, never from an argument or an environment variable, so that they stay out of the shell history and the process list (FR-021). The recovery phrase follows the same rule, with `--phrase-file <FILE>`.

## Commands

| Command | Operation |
| --- | --- |
| `identity new` | Creates the store, asks two times for its secret, generates a phrase, shows it one time, and creates identity 0. Prints the identifier string. |
| `identity add [--phrase-file <FILE>]` | Asks for the phrase, and creates the next identity of it. |
| `identity list` | The identities, with their identifiers and sequence numbers. |
| `identity show <IDENTITY>` | The identifier string and the key state. |
| `identity follow <IDENTITY>` | Asks for the phrase and takes the key events that another wallet made (`follow_rotation`). |
| `issuer new` | Generates an issuer phrase, shows it one time with the warning of FR-019, and creates the issuer identity. |
| `resolve <IDENTIFIER-STRING>` | The current external identity. |
| `scan` | Reads the chain and prints the report. |
| `balance [<IDENTITY>]` | The quantities of each kind. |
| `transfer --from <IDENTITY> --to <IDENTIFIER-STRING> --kind <ISSUER> --quantity <N> --fee <N>` | A transfer. |
| `intent new --from <IDENTITY> --give <ISSUER>:<N> --want <ISSUER>:<N>` | An intent; the slack of give over want is the solver's surplus. |
| `intent list` / `intent cancel <INTENT> --fee <N>` | The intents; a cancel by a move. |
| `rotate <IDENTITY> --reason <theft\|planned> [--out <FILE>]` | Asks for the phrase, signs the rotation and sends the moves. Writes the signed key event to `<FILE>`, or prints it. |
| `key-event submit <FILE> (--keystore <FILE> \| --private-key-file <FILE>)` | Submits a signed key event to its home chain through `--home-rpc-url`, and pays its gas with any funded account there. Anyone can run it; it needs no wallet store. |
| `move list` / `move send <RESOURCE>… --fee <N>` | The open moves and the exposed resources; a move of chosen resources, for example with the fee in another token. |
| `fee-policy set --kind <ISSUER> --fee <N>` | The fee of a move of one resource of a kind. |
| `restore [--issuer]` | Asks for the phrase and restores into an empty store. |
| `mint --issuer <IDENTITY> --to <IDENTIFIER-STRING> --quantity <N> --fee <N>` | A mint. |

`<ISSUER>` is the identifier string of an issuer identity: the kind is the token logic and the hash of the issuer's owner key. `<KEYS>` are the discovery key and the encryption key of a solver, in the hexadecimal form of `DiscoveryPublicKeys::to_fields`.

## Exit codes

A command with no subcommand prints the help. With `--json`, each command prints one JSON value, and `identity new` puts the phrase in it.

`0` success; `1` an error of the operation, with one line on standard error that names the item that failed; `2` a usage error from `clap`.

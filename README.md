# Anoma local

> [!WARNING]
> Anoma local is experimental. No one has audited it. Do not use it for assets of value.
>
> Its proofs depend on pairings on the elliptic curve BN254: the KZG commitments of the UltraHonk proofs of bb, the Groth16 wrap of gnark, and the pairing check of the EVM (EIP-197) that the `AnomaVerifier` calls. BN254 was made for 128-bit security. An attack on pairings from 2016 lowered its estimated security to about 100 bits ([IETF CFRG draft](https://www.ietf.org/archive/id/draft-irtf-cfrg-pairing-friendly-curves-12.html)). The Ethereum Foundation now says to treat BN254 as insecure, also against attackers without a quantum computer ([blog post of 6 December 2026](https://blog.ethereum.org/2026/12/06/bn254-security-warning)). No one has published a break.
>
> The Groth16 keys come from a setup by one party. That party knows the secret of the setup and can make false proofs, so the keys are for tests only.

The goal of Anoma local is to make general, privacy-preserving, intent-centric applications possible.

Anoma local proves resource machine transactions on the device of each user. Each party proves its own actions with Noir. A relayer, a solver or the party composes the actions into a balanced transaction and wraps its proof into one Groth16 proof. The immutable `AnomaVerifier` contract checks that proof, adds the commitments of the created resources to its commitment tree, records the nullifiers, and makes the forwarder calls that the resources carry.

The terms are in [CONTEXT.md](CONTEXT.md).

## Layout

| Path | Content |
| --- | --- |
| `contracts/` | The `AnomaVerifier` contract, its Poseidon2 commitment tree and the action digest, and the Groth16 verifier of the test keys; the `P256Account`, an ERC-4337 account of one P-256 key that only its committed next key can rotate, and its factory |
| `circuits/` | The Noir circuits: the libraries `arm`, `compliance` and `step`, the logics `trivial_logic`, `intent_logic` and `token_logic`, `root`, and in `variants/` the compliance and step circuits for each size of action |
| `crates/arm` | The resource machine outside the circuits: resources, kinds, deltas, the commitment tree and the action digest |
| `crates/groth16-wrap` | The Groth16 wrap of a bb proof through a Go library on gnark, and the wrapper of the root proof |
| `crates/prover` | Proves actions and transactions through the `CircuitProver`, `RootProofWrapper` and `ResourceLogic` traits, and the circuit prover on nargo and bb |
| `crates/discovery` | The `Discovery` trait, and its scheme with ECIES on Grumpkin and Poseidon2 and trial decryption |
| `crates/intent` | The intent resource, its logic, and the payload for the solver |
| `crates/token` | The token resource and its logic, whose owner or issuer signs with a P-256 key |
| `crates/intent-pool` | The `IntentPool` trait, the submission and the solver announcement, and a pool in memory |
| `crates/nostr-intent-pool` | An `IntentPool` on Nostr relays, with the proved actions of each submission in a Blossom blob |
| `crates/solver` | A solver of intents, the `Matcher` trait, and a matcher with the CP-SAT solver of OR-Tools |
| `crates/solver-service` | The solver service `anoma-solver`: it reads the pools, fills the submissions with the solver, sends the transaction to the AnomaVerifier through a `TransactionSubmitter`, and announces the solver in the pools |
| `crates/bindings` | The Rust bindings of the `AnomaVerifier`, the `P256Account` and its factory |
| `crates/account` | The client of the `P256Account`: key digests, rotation messages and signatures of a P-256 key |
| `crates/wallet` | The wallet library `anoma-wallet`: identities from a recovery phrase, the resolution of an identifier string, the scan of the settlement chain, transfers, intents, key rotations with the moves of the resources, the restore from the phrase, issuers and mints, and the encrypted wallet store |
| `crates/wallet-cli` | The command-line wallet `anoma-wallet` on the library `anoma-wallet` |
| `crates/belt-ffi` | The commitment tree of `crates/arm` as a command, which the differential contract tests run |
| `crates/integration-test` | The fixtures and the anvil chain of the end-to-end tests, and the commands `local_chain` and `local_pool` for a manual walk-through |
| `indexer/` | A Ponder indexer of the events of the `AnomaVerifier`: a public instance on Postgres, or a local instance with no database to install |

## Components

The resource machine in `crates/arm`, the provers of actions and transactions, the intent, the solver, the solver service and the wallet use the components below only through their traits. An implementation can change without a change to the code that uses it.

| Trait | Module | Implementation | Job |
| --- | --- | --- | --- |
| `CircuitProver` | `anoma_prover::circuit_prover` | `CliProver`, which runs nargo and bb | Gives the verification key of a circuit, proves it, and verifies proofs |
| `RootProofWrapper` | `anoma_prover::root_proof_wrapper` | `Groth16Wrapper` in `crates/groth16-wrap` | Turns the root proof into the proof that the AnomaVerifier checks |
| `ResourceLogic` | `anoma_prover::resource_logic` | `TrivialLogic`, `IntentLogic` in `crates/intent`, `TokenLogic` in `crates/token` | Names the circuit of a logic, and makes its private inputs from the action of its resource |
| `Signer` | `anoma_token` | Each P-256 key that signs messages with ECDSA over SHA-256, such as `p256::ecdsa::SigningKey` | Signs the action tree root for the owner or the issuer of a token |
| `Discovery` | `anoma_discovery` | `GrumpkinDiscovery` | Makes a created resource discoverable for its receiver, and finds the resources of a receiver |
| `IntentPool` | `anoma_intent_pool` | `MemoryIntentPool`, `NostrIntentPool` in `crates/nostr-intent-pool` | Holds the submissions and the solver announcements for the pool lifetime, and drops a submission when the holder of its withdrawal token asks |
| `Matcher` | `anoma_solver::matching` | `CpSatMatcher` | Chooses the intents that balance together |
| `TransactionSubmitter` | `anoma_solver_service::submitter` | `AlloySubmitter`, which signs with the key of the gas address | Estimates and sends a proved transaction to the AnomaVerifier, pays its gas, tells whether a block holds it, and signs the announcement for the gas address |
| `KeyStateReader` | `anoma_wallet::resolver` | `RpcKeyStateReader`, `MemoryKeyStateReader` | Reads the key events of an identifier on its home chain |
| `KeyEventSubmitter` | `anoma_wallet::submit` | `EthereumKeyEventSubmitter`, `MemoryKeyEventSubmitter` | Creates the account of an identity with its inception if it has no code, then puts a signed key event on the home chain, and pays the gas |
| `ChainReader` | `anoma_wallet::chain` | `RpcChainReader`, `MemoryChainReader` | Gives the events of the AnomaVerifier on the settlement chain in chain order, the hash of a block and the finalized block, and tells the wallet of a reorg |
| `WalletStore` | `anoma_wallet::store` | `SqlCipherStore`, `MemoryStore` | Keeps the identities, the keys, the resources, the intents and the transactions of the wallet on the device, in atomic transactions |

Each implementation must keep these constraints:

- A circuit prover gives bb 6.1.0 UltraHonk proofs and keys: the step circuits verify the leaf proofs, and the hash of the key of a logic is its logic ref.
- A root proof wrapper needs its own verifier contract, which the AnomaVerifier gets at its deployment.
- A resource logic is a Noir circuit whose public inputs are the tag, `is_consumed`, the action tree root and the app data hash. A new logic is a new circuit with its own logic ref.
- A signer signs with ECDSA over SHA-256, as keriox and the secure element of a device do. The token logic accepts only the low s, so `TokenLogic` normalizes the signature.
- A discovery scheme encrypts BN254 field elements, as the plaintext of a resource and the intent payload are field elements. Its public keys are in the intent payload, so a new scheme also changes the payloads.
- The methods of an intent pool are async, so that a pool on a network can wait for its answers. The pool checks no proof and no announcement; the solver and the wallet do.
- A transaction submitter sends from one gas address, which the solver announcement names and the submitter signs.
- A key state reader returns the key events as the home chain has them, and the wallet checks them. A key event submitter sends the key event as it is, because the next owner key signed it.
- A chain reader gives each event one time, with no gap, and asks the RPC for no single membership path or nullifier, so that the RPC learns no resource of the user.
- A wallet store keeps all or none of the writes of a transaction, never holds the recovery phrase, and with `SqlCipherStore` holds no key and no resource in clear.

The chain is the ABI of the AnomaVerifier. `crates/bindings` and the `Chain` of the end-to-end tests are its client.

## How a transaction is proved

1. For each action, its party proves the compliance circuit for the size of the action and the logic of each of its resources. These leaf proofs are ZK UltraHonk proofs.
2. A partial transaction is a list of proved actions and the sum of their rcv values. Partial transactions compose.
3. `first_step_k` verifies the leaf proofs of the first action, of k resources. Each `next_step_k` verifies the previous step proof and the leaf proofs of one more action of k resources. Each step adds the action to the action digest, with the public logic ref of each resource (CONTEXT.md), and its delta to the sum of the deltas.
4. `root` verifies the last step proof, checks that the transaction is balanced, and binds the action digest to the chain ID and the address of the AnomaVerifier.
5. The gnark circuit wraps the root proof into a Groth16 proof. The contract checks it against the bound action digest of the transaction.

## The command-line wallet

`anoma-wallet` in `crates/wallet-cli` is the command-line wallet. Each run opens the wallet store, does one operation and exits, as `cast wallet` does. `cargo build -p anoma-wallet-cli` builds it in `target/debug`. [contracts/cli.md](specs/001-identity-and-keys/contracts/cli.md) gives each command and option, and [quickstart.md](specs/001-identity-and-keys/quickstart.md) a walk-through on anvil.

| Task | Commands |
| --- | --- |
| Identities | `identity new`, `identity add`, `identity list`, `identity show`, `resolve` |
| Tokens | `scan`, `balance`, `transfer`, `intent new`, `intent list`, `intent cancel` |
| Key rotation | `rotate`, `key-event submit`, `identity follow`, `move list`, `move send`, `fee-policy set` |
| Restore | `restore`, `restore --issuer` |
| Issuer | `issuer new`, `mint` |
| Pools and solvers | `solver list`, `solver records`, `submission list`, `submission resend`, `submission withdraw` |

The store is in `~/.anoma-local/wallet`, or in the directory of `--store`. A command reads a chain only if its operation needs it: then it needs `--rpc-url` for the settlement chain, and `--home-rpc-url` if the home chain of the identities is another chain. A command that sends a partial transaction also needs `--pool` for each pool, `--pool-lifetime`, `--circuits`, and `--solver` for each chosen solver or `--open`. `--deployment` names a deployment file, for a chain whose deployments are not in `anoma-bindings`. `--json` prints one JSON value.

Secrets come only from a prompt with no echo or from a file that an option names: the store secret from `--store-secret-file`, the recovery phrase from `--phrase-file`, and the gas key of `key-event submit` from `--private-key-file` or `--keystore`. The wallet shows the recovery phrase one time, when `identity new` or `issuer new` creates it.

`identity new` creates the store and identity 0, and prints the identifier string with the inception. A sender needs only this string: the account of the identity on the home chain does not need to exist. After a theft of the store, `rotate <IDENTITY> --reason theft --out rotation.json` asks for the recovery phrase, signs the next key event and sends the moves of the resources to the new keys. Any party with a funded account on the home chain then runs `key-event submit rotation.json`, which creates the account if it has no code and rotates it, so no account of the identity sends a transaction. On a new device, `restore` asks for the recovery phrase and restores each identity in use and its resources into a new store; `restore --issuer` restores the identity of an issuer phrase.

## Requirements

- Rust (stable) and Go 1.26.8 or later.
- Foundry 1.9 or later, and Bun for solhint.
- nargo 1.0.0 and bb 6.1.0. Set `NARGO` and `BB` if they are not on the `PATH`.
- Node.js 22.15 or later and pnpm 9.15.9 for the indexer, and Postgres only for a public instance of it. See [indexer/README.md](indexer/README.md).
- OR-Tools 9.15 for the solver. `just crates-tooling` installs it on arm64 or x86_64 macOS, x86_64 Ubuntu 24.04 or aarch64 Linux into `~/.ortools`. On other systems, install it and set `ORTOOLS_PREFIX`.

## Checks

`just all-check` runs the checks of CI.

`just crates-test-slow` also runs the tests that prove transactions and execute them on anvil. The first run makes the Groth16 setup of the root circuit, which takes minutes and about 8 GB of memory. Later runs read the keys from `target/tmp/wrap-keys`. This setup has one party, so that party can make false proofs; a deployment needs a setup with many parties.

`just crates-prove-times` prints the time of each proof of a wrap, a transfer, an unwrap, a transfer with change and a split into three as a Markdown table. `just crates-execution-gas` executes them on anvil with the Osaka hardfork and prints their gas. Both use the same keys. `just crates-matcher-times` prints the time of the CP-SAT matcher of the solver for rounds of 2 to 10,000 submissions, and needs no prover.

`just crates-groth16-verifier` writes the Solidity verifier of these keys to `contracts/src/Groth16Verifier.sol`. Pass another path as an argument to write it elsewhere. The verifier contains the Groth16 verifying key of the root circuit, so each change of the root circuit or of the keys needs a new verifier. A comment below its license identifier names the key hash of the root circuit, and `just groth16-verifier-check` checks that hash against the compiled root circuit. CI runs this check only for `main`, so the root circuit can change on `next` without a new setup. The committed verifier comes from a single-party setup on one machine: only that machine has the proving key, and it can make false proofs. Use it for tests only.

## A solver on a local chain

`anoma-solver` runs a solver. Each round reads the pools, fills the submissions for the payload keys of its identity and the open submissions, proves the transaction, and sends it to the AnomaVerifier from its gas address. The solver also announces its keys, its minimum fees and its gas address in the pools. Its identity is in a wallet store that `anoma-wallet identity new` makes. `cargo build -p anoma-wallet-cli -p anoma-solver-service` builds both commands in `target/debug`.

Run each command in its own terminal, from the root of the repository:

```bash
just local-chain deployment.json
```

```bash
just local-pool
```

The first runs anvil on port 8545 with the contracts, writes their deployment file, and prints the RPC URL and the directory of the wrap keys. Anvil makes a block every 2 seconds, and the solver runs a round at each new block. The second runs a Nostr relay on port 7777 and a Blossom server on port 3000, and prints their pool locator `ws://127.0.0.1:7777@http://127.0.0.1:3000`. Both keep their state in memory only. Then make the identity of the solver, and run the solver with a funded gas key, here the second test key of anvil, and the directory of the wrap keys that the first command prints:

```bash
anoma-wallet --store solver --store-secret-file solver.secret --rpc-url http://127.0.0.1:8545 --deployment deployment.json identity new
```

```bash
anoma-solver run --store solver --store-secret-file solver.secret --rpc-url http://127.0.0.1:8545 --pool ws://127.0.0.1:7777@http://127.0.0.1:3000 --pool-lifetime 86400 --private-key-file gas.key --circuits circuits --wrap-keys target/tmp/wrap-keys/0x… --minimum-fee intent:<issuer>:0 --minimum-fee fee:<issuer>:1
```

CP-SAT searches for the submissions of a round for at most `--matcher-time-limit` milliseconds, 10,000 (10 s) by default. At the limit, the round fills the best choice that CP-SAT found, or no submission if it found none. A pool is open to all, so a limit stops a round that is hard to solve from blocking the solver.

A wallet that gives the same `--pool` and a `--pool-lifetime` lists the solver with `solver list`, and chooses it with `--solver` and the identifier string of the solver. `specs/002-intent-infrastructure/quickstart.md` walks through a swap of two wallets.

## Deployment

`just contracts-deploy <deployer> <rpc-url>` deploys `contracts/src/Groth16Verifier.sol` and the AnomaVerifier that calls it, with the keystore account `<deployer>`. `just contracts-simulate <rpc-url>` runs the same deployment without sending it. Both run `just groth16-verifier-check` first. The script deploys with CREATE2 through the deterministic deployment proxy, so the same verifier gives the same addresses on each chain. The Groth16 verifier stays if it is already deployed, and the script reverts if the AnomaVerifier is. `contracts/creation-code-hashes.json` records the keccak256 hash of the creation code of both contracts, and the script reverts before it sends a transaction if the built code has another hash, for example because the source changed or another compiler built it. After a change to the contracts or to the Groth16 verifier, run `just contracts-gen-code-hashes`. CI checks the file with `just contracts-code-hashes-check`. A new root circuit or new keys give a new Groth16 verifier, and with it a new AnomaVerifier. The committed verifier is for tests only (see above), so a deployment with it is for tests only too.

## License

Apache-2.0, see [LICENSE](LICENSE). The Poseidon2 contract in `contracts/vendor/` comes from the Privacy Boost protocol, under its own Apache-2.0 license.

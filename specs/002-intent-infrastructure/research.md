# Research: Intent Infrastructure

**Feature**: [spec.md](spec.md)

Each decision states its rationale, its costs and the options that were rejected, as the Governance section of the constitution requires. D1 takes over the fee payload of spec 001 (001 research, D8). `/speckit-plan` added D2 to D14.

## D1: The fee payload stays as spec 001 decided it, and this spec owns it

**Decision**: The fee payload, version 1, stays as [001 contracts/formats.md](../001-identity-and-keys/contracts/formats.md) defines it: the tag and the version, the logic ref and the label ref of the kind of the fee, the fee quantity, and the rcv sum as two halves. The wallet puts it in the app data of the first created resource of a partial transaction that leaves a fee. The solver checks that the delta of the actions is the fee quantity times the kind base of the fee, plus the rcv sum times the generator, and takes the fee with its surplus action. Spec 001 keeps the rationale and the rejected options of 001 D8. This spec owns later versions, and [contracts/formats.md](contracts/formats.md) points to the definition.

**Rationale**: The spec moves the decision to this feature (spec, Changes to Existing Behaviour). The format works as it is for transfers, moves and mints. A second definition would give the format two names (constitution VIII).

**Costs**: None beyond those of 001 D8.

**Alternatives considered**: **Move the definition into this spec**: rejected. The tasks of spec 001 cite it, and a move breaks those citations for no gain.

## D2: One pool interface holds submissions and announcements

**Decision**: The trait `IntentPool` of `crates/intent-pool` changes:

- `lifetime()` gives the lifetime of the pool.
- `submit(&Submission)` returns a `Receipt`: the id of the submission in the pool, its expiry, and a withdrawal token.
- `submissions()` lists the live submissions, without the expired and withdrawn ones.
- `withdraw(&Receipt)` asks the pool to drop a submission. Only the holder of the withdrawal token can ask.
- `announce(&SolverAnnouncement)` and `announcements()` put and list the solver announcements.

The method `remove` goes away. A solver keeps no pool state about filled submissions: it drops a submission when its nullifiers are on chain (D6). The interface is in [contracts/interfaces.md](contracts/interfaces.md).

**Rationale**:

- FR-001 to FR-006 and FR-019: the pools carry both the submissions and the announcements, so one interface and one transport serve both (constitution VII).
- The command-line wallet exits after each command, so the pool cannot keep the key of a submission in memory, as `NostrIntentPool::submitted` does today. The receipt gives the wallet the withdrawal token, and the wallet keeps it in its store (D9).
- FR-003: the receipt gives the expiry, so the wallet knows when a submission leaves the pool.
- Today the solver calls `remove` after a fill. Since the nullifiers on chain decide what is filled, that call only hid submissions in one pool instance. The solver now filters by nullifiers (D6), which also works after a reorg.

**Costs**: A change of the trait and of its two implementations, `MemoryIntentPool` and `NostrIntentPool`, and of their tests. The withdrawal token is a secret of the wallet.

**Alternatives considered**:

- **A separate `AnnouncementBoard` trait**: rejected. The same transport carries both, and each implementation would implement both traits.
- **A withdrawal signed by a key of the identity**: rejected. It links two submissions of one creator (FR-004).

## D3: The submission blob has a version

**Decision**: A submission is the proved actions of one intent or of one partial transaction that leaves a fee, with their payloads in the app data of their resources. Its blob, version 1, is the byte `0x01`, then the encoding of `crates/nostr-intent-pool/src/encoding.rs` as it is today. A reader rejects another first byte. The Nostr event of a submission keeps the kind 4211, the `x` tag with the SHA-256 hash of the blob, and the NIP-40 `expiration` tag. It gets a `v` tag with the version of the blob.

**Rationale**: FR-011 and constitution XI. The proofs bind the payloads (FR-010), so the submission holds no data outside the actions, and a pool cannot change what a solver reads.

**Costs**: One byte for each blob. No deployment and no stored blob exists, so no reader needs the blobs without a version.

**Alternatives considered**: **The version only in the event tag**: rejected. A pool on another transport would need its own way to carry it.

## D4: The intent payload gets a tag, a version and an optional fee

**Decision**: The intent payload, version 1, is a list of BN254 field elements:

| Index | Field |
| --- | --- |
| 0 | `Poseidon2(IntentPayload, 1)`: the tag and the version |
| 1 to 3 | the nonce, the rand seed and the nullifier key of the intent |
| 4 to 9 | the terms: the logic ref, the label ref, the value ref and the quantity that the intent wants, the nullifier key commitment of the receiver, and the rand seed of the wanted resource |
| 10 to 12 | the offer: its logic ref, its label ref and its quantity |
| 13 to 15 | the explicit fee: its logic ref, its label ref and its quantity; three zeros if the intent leaves no fee |
| 16, 17 | the low and the high 128 bits of the rcv sum |
| 18 and after | the discovery key and the encryption key of the receiver |

The solver accepts the intent only if the delta of its actions is the offer, plus the fee, minus the intent, opened by the rcv sum. For the matcher, an explicit fee is one more order that gives the fee and wants zero of the same kind, as a fee payload is (001 D8). `IntentPayload` is a new value of the hash domain of `anoma-arm`, which only code outside the circuits uses.

**Rationale**:

- FR-011: the intent payload had no version. The tag also lets a solver tell an intent payload from a fee payload with no trial parse.
- FR-028: an intent can leave an explicit fee. Three zeros say that it leaves none, so one format serves both cases.
- The circuits do not change (FR-023): the intent logic checks only the terms, and the delta check is code of the solver.

**Costs**: Four more field elements in each intent payload. The intent crate, the solver and the fixtures of the tests change.

**Alternatives considered**:

- **A fee payload next to the intent payload**: rejected. The solver must then relate two payloads of one submission, and their two rcv sums do not add up to one check.
- **Read the payloads without a tag as an earlier version**: rejected. No deployment exists, so no such payload exists to read (spec, Changes to Existing Behaviour).

## D5: An open submission uses the key pair whose secret key is 1

**Decision**: `anoma-discovery` gets the open keys: `GrumpkinSecretKeys::open()`, whose discovery key and encryption key both have the secret key 1, so both public keys are the generator of Grumpkin. The wallet encrypts the payload of an open submission to these keys, with the same encryption as for a chosen solver. Each solver tries its own keys and the open keys on each payload. The nullifier key of an open intent is in its payload, as for each intent today.

**Rationale**:

- The user confirmed the secret key 1 on 2026-11-30 (spec, Assumptions).
- FR-024: each party reads the payload with no key from the creator. FR-004: each party sees that a submission is open, because the open keys decrypt it.
- One encryption for chosen and open submissions (constitution VII), and no change to the circuits (FR-023).
- The secret key 0 does not work: `SecretKey` is nonzero, and a public key is never the point at infinity (`crates/discovery/src/encryption.rs`).

**Costs**: Each solver makes one more trial decryption for each payload blob. The encryption to a known key hides nothing, so the wallet must warn the user before it sends (FR-025).

**Alternatives considered**:

- **A payload in clear, in a separate blob format**: rejected. It is a second format, and a solver would need two readers.
- **A new random key pair for each open submission, published in the event**: rejected. The event is outside the proofs, so a pool could change the key, and it is a second mechanism.

## D6: The solver service and its round

**Decision**: A new crate `crates/solver-service`, the package `anoma-solver-service` with the binary `anoma-solver`, runs the solver of `crates/solver` as a service. Each round:

1. It reads the submissions of each of its pools, and keeps one of each blob hash.
2. It scans the wallet of its identity (D7), which reads the new events of the verifier and gives the nullifier set and the latest commitment tree root (001 D9).
3. It finds the payloads for its keys and for the open keys (D5), checks each payload against its actions, and verifies the proofs. It keeps the result of each proof, so it verifies each proof one time, also across rounds.
4. It skips each submission with a nullifier in the nullifier set or in a transaction that it sent and that is not in a block, and each submission whose fee is below its minimum fee for that type of submission and kind (FR-013, FR-028).
5. The matcher chooses the submissions in at most the time limit of D15, and the solver proves the fills, its surplus and its fees, and the step, root and wrap proofs (`anoma_prover::transaction::prove` with the `Groth16Wrapper`).
6. It scans again, and it estimates the gas of the transaction. If a nullifier is now spent or the estimate reverts, it sends nothing in this round (FR-014).
7. It sends the transaction from its gas address, and keeps its nullifiers as in flight until the receipt comes or the transaction leaves the mempool.

A round starts when the previous round has ended and the settlement chain has a new block, because only a new block can spend a nullifier or add a root; `run` also runs a round at the start. The service learns of new blocks with a subscription to new heads when `--rpc-url` is a WebSocket URL, and else with the polling block watcher of alloy, whose poll interval `--poll-interval` can change. The settlement chain can be a chain with shorter blocks and lower fees than Ethereum mainnet, so no block time is fixed in the service. A round that finds no new submission and no new nullifier proves nothing. `--max-submission-bytes` and `--max-submissions` limit what it checks (spec, Edge Cases): the pools download each blob, and the round leaves out each blob above the size and each submission above the number. Their defaults come from the measurement of SC-008 (D12). The solver also announces itself at the start, and again each time half of the shortest pool lifetime has passed, but no sooner than one second after the last announcement (D8).

**Rationale**:

- FR-012, FR-014 and FR-016. The second scan comes after the proofs, which take most of the time of a round, so the time between the check and the block is short.
- The solver keeps no state of filled submissions: the nullifiers on chain decide (D2). After a reorg, the wallet reads the chain again (001 D9), and a submission whose fill left the chain is a candidate again.
- The solver reads the chain with the reader of its wallet (constitution VII), and asks the provider for no single nullifier.
- `crates/solver` stays a library, with no network and no chain. The service links the solver, the wallet, the prover, the wrap and the pools.

**Costs**:

- The solver needs the wrap setup, about 8 GB of memory (`README.md`, Checks).
- A round that proves and then finds a spent nullifier loses its proving time.
- The solver reads and checks each submission of its pools, also those for other solvers (spec, Accepted risks). SC-008 measures this cost.
- The pools download each blob before the round compares its size with `--max-submission-bytes`, so a blob above the limit still takes the time and the memory of its download.

**Alternatives considered**:

- **`isNullifierContained` for each nullifier**: rejected. It is a second way to read the chain, and one request for each nullifier.
- **The service in `crates/solver`**: rejected. It would make the matcher library depend on the network, the chain and the wallet.
- **A fixed interval, for example the 12-second slot of Ethereum**: rejected. The settlement chain can have another block time, and the blocks are what change the state that a round checks.
- **A subscription to the relays instead of rounds**: deferred. Rounds are simpler, and a new submission waits at most for the next block and the end of the current round.

## D7: The identity of the solver

**Decision**: The solver holds an identity of spec 001 in its own wallet store, through the `anoma-wallet` library (FR-027):

- It creates its surplus and its fees for the current external identity of this identity.
- Its payload keys are the discovery key and the encryption key of the current key event of this identity. A rotation gives new payload keys and a new announcement. The wallet keeps the keys of the earlier key events, so the solver still reads the submissions for them.
- Its gas address is a separate secp256k1 key, from a keystore or a private-key file, as `key-event submit` of spec 001 takes it. It is not the account of the identity (001 FR-013).
- The operator moves funds out with a transfer of spec 001.

**Rationale**:

- The user chose this on 2026-12-01 (spec, Clarifications).
- One key management for users and solvers (constitution VII): the phrase, the restore and the rotation of spec 001.
- The payload keys need no new role in the derivation layout of 001 D5.
- A later remote signer fits the existing interfaces: the owner key signs through `anoma_token::Signer`, which already allows a key outside memory, and the gas key signs through the signer trait of alloy.

**Costs**:

- The solver service depends on the library of spec 001, so the service comes after that library (plan, Order of work).
- A party that takes the machine of the solver can spend its balance and its gas (spec, Accepted risks).
- The payload keys are also the keys with which the solver finds and reads the resources that it receives, so a party that learns them reads both.

**Alternatives considered**:

- **Keys in the configuration, as today**: rejected by the user. No rotation and no restore.
- **A separate fee identity**: rejected by the user. The solver could not use its funds.
- **A new derivation role for the payload keys**: rejected. It changes the layout of 001 D5, and a rotation already gives new keys.

## D8: The solver announcement

**Decision**: An announcement, version 1, is a JSON document ([contracts/formats.md](contracts/formats.md)). It names the solver identity by its identifier string of spec 001, with the sequence number of its current key event. It also names the settlement chain and the verifier, the address from which the solver submits, the logic refs that the solver fills, and the minimum fees for each type of submission and kind. It has a sequence number of its own, which grows with each announcement. Two keys sign one EIP-712 digest of it, whose domain has the chain ID of the settlement chain and the address of the verifier:

- the owner key of the current key event of the identity, with ECDSA on P-256 over SHA-256, as `anoma-account` signs;
- the gas address, with ECDSA on secp256k1, as EIP-712 defines.

A wallet keeps an announcement only if:

1. it knows the version, and the settlement chain and the verifier are those of its deployment;
2. the secp256k1 signature recovers the named address;
3. the identifier resolves on the home chain (001 contracts/formats.md, Identifier string), the sequence number is that of the current key event, and the announced payload keys are the discovery key and the encryption key of that key event;
4. the P-256 signature verifies with the owner key of that key event.

For each identifier, it keeps the valid announcement with the highest sequence number.

On Nostr, an announcement is an addressable event of kind 34211 with a `d` tag of the identifier, a `v` tag of the version, the JSON as its content, and an `expiration` tag at the end of the pool lifetime. The solver signs it with a Nostr key that it keeps, so that a relay replaces the earlier event. The wallet does not trust that replacement and orders by the signed sequence number.

**Rationale**:

- FR-019 and FR-020: the keys of the solver and its address sign. The key state of the identity binds the payload keys to the owner key, so the owner key signs for them. No signature with a Grumpkin key is needed.
- The primitives are reviewed: ECDSA on P-256 and on secp256k1, and EIP-712 (constitution X). Remote signers and hardware wallets support EIP-712.
- The domain binds the announcement to one deployment, so it cannot be replayed to another one.
- FR-021: the wallet resolves each announced solver, not only the solver that the user chooses. The provider of the home chain does not learn which solver the user looks at.

**Costs**:

- The wallet resolves each announced identifier on the home chain.
- An announcement links the identity of the solver to its gas address (spec, Accepted risks).
- A rotation of the solver makes its earlier announcement invalid until it announces again.

**Alternatives considered**:

- **A Schnorr signature with the Grumpkin keys**: rejected. It needs a signature scheme on Grumpkin that no reviewed library of the workspace has.
- **Only the gas address signs**: rejected. Any party could then announce the payload keys of another solver (FR-020).
- **A registry contract**: rejected by the user on 2026-11-30 (spec, Clarifications).

## D9: The submission records of the wallet

**Decision**: The wallet store of spec 001 gets a `submissions` table. For each submission it keeps its blob hash, its type (intent or partial transaction that leaves a fee), whether it is open, the chosen solvers by identifier or by public keys, and for each pool the id, the expiry and the withdrawal token. It also keeps its state (open, settled or void), the block and the time of its settlement, and the time of its creation. The scan sets the state, as it does for intents and transactions today (001 library.md, `scan`).

- `resend_submission` puts the same blob again in each pool of the wallet, and adds the receipts to the record. The command gives the wallet the pools that the user names, or the pools of the record. It needs no proof. It refuses a submission that is settled or void.
- `withdraw_submission` asks each pool to drop the submission, with its withdrawal token, keeps the state open (FR-005), and gives each pool that fails.
- `solver_records` gives, for each chosen solver, the submissions for it, with their states and the time from creation to settlement (FR-029).

No other operation puts a submission in a pool again (FR-003).

**Rationale**:

- The user chose a dedicated command on 2026-12-01 (spec, Clarifications).
- FR-029 and the slow game of the spec: the user measures each solver over time from the data of the wallet. The records stay in the encrypted store on the device (constitution III).
- The same blob needs no new proof, and its nullifiers do not change, so it links nothing new.

**Costs**: A new table and a schema migration in spec 001, and three operations of the library and their commands.

**Alternatives considered**:

- **Send again at each scan**: rejected by the user.
- **Records shared with other users**: a non-goal of the spec.

## D10: How the wallet chooses solvers and opens submissions

**Decision**: The option `--solver` of spec 001 takes an identifier string of an announced solver or the public keys in hexadecimal, as today, and the user can give it more than once. The wallet encrypts the payload to each chosen solver: one discovery blob and one resource blob for each. `--open` makes the submission open (D5). It shows what each party then reads, and asks for a confirmation, unless `--yes` is given (FR-025). `--open` and `--solver` can come together. The wallet warns when a fee is below the announced minimum of a chosen solver, and sends the submission if the user confirms.

**Rationale**: FR-007, FR-021, FR-025 and FR-028. One flag for each choice, as `cast` takes its options.

**Costs**: Each more solver adds two blobs to the app data, and so to the calldata of the transaction. On a rollup, the fee for the data that the rollup posts to Ethereum grows with the calldata, so this cost is larger there than its gas shows. SC-009 measures the gas and the calldata bytes.

**Alternatives considered**: **One solver for each submission**: rejected. User Story 4, scenario 4 needs two.

## D11: The payloads for solvers do not go into events

**Decision**: The intent payload and the fee payload use the deletion criterion `Immediately`, as 001 contracts/formats.md already states for the fee payload. The verifier then emits no event for them (`AnomaVerifier._emitAppDataBlobs`). `Discovery::app_data` takes the deletion criterion as an argument.

**Rationale**:

- The scan of each wallet reads every `DiscoveryPayload` event and tries its keys on each one (001 D9). A payload for a solver in an event is work for each wallet and gives it nothing.
- An event costs gas for each byte of data.
- The proofs bind the deletion criterion through the app data hash (`ActionDigest.appDataHash`), so no circuit and no contract changes.

**Costs**:

- The payloads are still in the input data of the transaction on chain, because the verifier hashes the blobs. A party that later learns the keys of a chosen solver reads the payloads of its earlier submissions from the chain, and each party reads the payloads of open submissions. This plan adds this accepted risk to the spec.
- The `Discovery` trait and its callers change.

**Alternatives considered**: **Keep `Never` for the intent payload, as today**: rejected, for the reasons above.

## D12: Measurements

**Decision**: The reference device is the one of 001 D13. A new benchmark `submission_scan` in `crates/integration-test` measures the time and the bytes for one solver to read and check 10, 100 and 1,000 submissions from a local relay and a local Blossom server (SC-008). The existing benchmark `execution_gas` measures the gas and the calldata bytes of a transaction with 2 and with 8 submissions, with one chosen solver and with two (SC-009). The settlement chain can be a rollup, where a transaction also pays for the data that the rollup posts to Ethereum, so a solver needs both numbers to set its minimum fees for that chain. The defaults of `--max-submission-bytes` and `--max-submissions` come from these results.

**Results** on the reference device, 2026-12-16:

`just crates-submission-scan` (SC-008). One intent, an action of 2 resources, is a blob of 53,293 bytes; one action of 8 resources (`MAX_RESOURCES`) is a blob of 168,303 bytes. The pool holds the submissions on a relay and a Blossom server in the process. "For another solver" is a solver that finds no payload for its keys, so it verifies no proof; "for the solver" verifies the three proofs of each submission.

| Submissions | Read | Downloaded bytes | Read time | Check time, for another solver | Check time, for the solver |
| --- | --- | --- | --- | --- | --- |
| 10 | 10 | 532930 | 0.00 s | 0.02 s | 0.27 s |
| 100 | 100 | 5329300 | 0.03 s | 0.01 s | 2.65 s |
| 1000 | 1000 | 53293000 | 0.28 s | 0.10 s | 25.47 s |

A first run gave 2.46 s and 24.51 s for the solver with 100 and 1,000 submissions, and the other numbers within 0.02 s. The check for the solver runs `bb verify` once for each of the three proofs of a submission, so its time grows with the number of submissions and gives about 25 ms for each one.

`just crates-execution-gas` (SC-009), second table: a settlement of 2 and of 8 intents, half of them apples for bananas and half bananas for apples, with the payload of each intent for one chosen solver and for two.

| Gas | 2 intents, one solver | 2 intents, two solvers | 8 intents, one solver | 8 intents, two solvers |
| --- | --- | --- | --- | --- |
| Calldata bytes | 11620 | 13924 | 34660 | 43876 |
| Base cost | 21000 | 21000 | 21000 | 21000 |
| Calldata | 103108 | 133924 | 309892 | 433168 |
| Groth16 verifier call | 309089 | 309089 | 309089 | 309089 |
| Rest of the AnomaVerifier | 693813 | 764621 | 1851913 | 1926893 |
| **Total** | 1127010 | 1228634 | 2491894 | 2690150 |

For each intent, the settlement of 8 intents uses about 311,000 gas and 4,333 calldata bytes, and the settlement of 2 about 564,000 gas and 5,810 bytes, because the transaction pays the base cost and the Groth16 verifier call once. A second chosen solver adds the payload for its keys to each intent: 1,152 calldata bytes and 25,000 to 51,000 gas for each intent.

The defaults of the solver service (`crates/solver-service/src/config.rs`):

- `--max-submissions` is 1,000. The read and the check of 1,000 submissions for the keys of the solver take about 26 s, and 1,000 submissions for other solvers take less than 1 s. The proofs of the fills of the same round take longer than that, so the limit does not decide the length of a round. With its defaults, the relay of `nostr-sdk` gives at most 500 events for a filter with no limit, and many public relays have a limit of the same size, so a pool on such a relay gives a round at most 500 submissions.
- `--max-submission-bytes` is 256 KiB (262,144 bytes), the smallest power of two above the blob of one action of 8 resources. Each submission of the wallet is one action of at most 8 resources. The blob of the benchmark has no payload for a solver, and each chosen solver adds one payload to a submission, about 1,152 bytes as the gas table shows, so the limit leaves room for about 80 chosen solvers. With 1,000 submissions, a round holds at most 1,000 blobs of 256 KiB, about 250 MiB.

**Rationale**: SC-008 and SC-009, and the costs of D5, D6 and D10. The constitution asks that each number cites a measurement or a source.

**Costs**: Both benchmarks prove transactions, so they run behind `slow-tests`, as `prove_times` does. The benchmark `submission_scan` proves 10 intents and checks them again and again, and the copies in the pool differ only in their first compliance proof field, so that each has its own blob. The relay of the benchmark takes events at any rate and gives all submissions for a filter.

**Alternatives considered**: **Estimates from `prove_times`**: rejected. They leave out the download, the trial decryption and the proof verification.

## D13: Names

**Decision**:

- In `CONTEXT.md`, the intent pool holds **submissions**. The glossary gets the submission, the open submission, the open keys, the fee payload, the solver announcement, the pool lifetime, the withdrawal token and the gas address.
- In code, `PooledIntent` becomes `PooledSubmission`, `IntentPool::intents` becomes `submissions`, and `INTENT_KIND` becomes `SUBMISSION_KIND`. The trait and the crates keep their names, because the intent pool is the term of the constitution.
- The type that `KeyEventSubmitter::submit` returns in spec 001 is `KeyEventSubmission`, so `Submission` names only a pool submission.

**Rationale**: Constitution VIII: one thing has one name. A partial transaction that leaves a fee is not an intent.

**Costs**: Renames in `crates/intent-pool`, `crates/nostr-intent-pool`, `crates/solver` and their tests.

**Alternatives considered**: **Rename the trait to `SubmissionPool`**: rejected. The constitution and the spec name it the intent pool.

## D14: Order of work

**Decision**: The work has two parts. The first part needs nothing of spec 001: the pool interface (D2), the submission blob (D3), the intent payload (D4), the open keys (D5), the deletion criterion (D11) and the solver library. The second part needs the wallet library of spec 001: the solver service (D6, D7), the announcements (D8) and the wallet operations (D9, D10). The tasks of spec 001 that change the same crates (`crates/intent`, `crates/solver`, `crates/discovery`) come first, so that the two features do not edit the same code at the same time.

**Rationale**: D7 depends on `anoma-wallet`, which spec 001 adds. The first part can go to `next` before it.

**Costs**: The end-to-end tests of User Stories 1 to 5 wait for the second part.

**Alternatives considered**: **A solver identity without the library of spec 001**: rejected by the user (D7).

## D15: The time limit of the matcher

**Decision**: `CpSatMatcher` gives CP-SAT the parameter `max_time_in_seconds` from its field `time_limit`, and `anoma-solver` sets it with `--matcher-time-limit <MILLISECONDS>`. The default is 10 s (`TIME_LIMIT` in `crates/solver/src/cp_sat.rs`). When the limit stops the search, CP-SAT gives the status FEASIBLE with the best choice that it found, and the round fills that choice. If CP-SAT found no choice, it gives the status UNKNOWN, and the round fills no submission. A time-out is not an error of the round. A round that fills no submission keeps its inputs, so the next round solves again only after a new submission or a new nullifier (D6).

**Measurement** on the reference device of 001 D13 (18 cores, as `sysctl hw.ncpu` gives), 2026-12-17, with OR-Tools 9.15.6755: `just crates-matcher-times` (`crates/solver/benches/matcher_times.rs`). The benchmark needs no prover. It gives the matcher the orders that the solver makes of its submissions: each submission is an intent and its fee. CP-SAT uses all cores, because the matcher keeps the default `num_workers` of 0. The time is that of `CpSatMatcher::choose`, with the build of the model. For each type and number of submissions, the benchmark makes 5 rounds from fixed seeds. The numbers of submissions are those of D12: 2 and 8 of `execution_gas`, and 10, 100 and 1,000 of `submission_scan`, where 1,000 is the default of `--max-submissions`. The benchmark adds 10,000 for a solver that raises `--max-submissions`. Each intent gives a quantity from 1 to 10^9. The three types of round:

- Two kinds: half of the intents give apples for bananas, and half give bananas for apples, as in `execution_gas`. Each intent wants 90 % to 100 % of what it gives, and pays a fee of 1 to 1,000 of the kind that it gives.
- Eight kinds: each intent gives one of eight kinds for another of them, at 90 % to 100 % of the price of the two kinds, with the same fees.
- Exact: as two kinds, but each intent wants exactly what it gives, and pays a fee of 1. The filled apples and bananas must then sum to almost the same quantity, which is a subset-sum problem. A party that holds the tokens can put such submissions in a pool to make the choice hard.

The times are with the limit of 60 s. A time at 60 s shows that CP-SAT did not prove its choice optimal in that round. "Chosen" is the sum of the chosen submissions of the 5 rounds with each limit.

| Round | Submissions | Time, median | Time, largest | Chosen, 0.1 s | Chosen, 1 s | Chosen, 10 s | Chosen, 60 s |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Two kinds | 2 | 0.002 s | 0.002 s | 0 | 0 | 0 | 0 |
| Two kinds | 8 | 0.002 s | 0.002 s | 34 | 34 | 34 | 34 |
| Two kinds | 10 | 0.002 s | 0.002 s | 39 | 39 | 39 | 39 |
| Two kinds | 100 | 0.004 s | 0.004 s | 495 | 495 | 495 | 495 |
| Two kinds | 1000 | 0.149 s | 0.158 s | 0 | 5000 | 5000 | 5000 |
| Two kinds | 10000 | 5.004 s | 5.182 s | 0 | 0 | 50000 | 50000 |
| Eight kinds | 2 | 0.002 s | 0.002 s | 0 | 0 | 0 | 0 |
| Eight kinds | 8 | 0.002 s | 0.002 s | 0 | 0 | 0 | 0 |
| Eight kinds | 10 | 0.002 s | 0.002 s | 3 | 3 | 3 | 3 |
| Eight kinds | 100 | 0.036 s | 0.037 s | 387 | 387 | 387 | 387 |
| Eight kinds | 1000 | 0.045 s | 0.054 s | 4336 | 4336 | 4336 | 4336 |
| Eight kinds | 10000 | 2.075 s | 3.685 s | 0 | 43811 | 43814 | 43814 |
| Exact | 2 | 0.002 s | 0.002 s | 0 | 0 | 0 | 0 |
| Exact | 8 | 0.002 s | 0.002 s | 0 | 0 | 0 | 0 |
| Exact | 10 | 0.002 s | 0.002 s | 0 | 0 | 0 | 0 |
| Exact | 100 | 36.842 s | 60.071 s | 0 | 460 | 468 | 472 |
| Exact | 1000 | 0.516 s | 2.042 s | 0 | 4958 | 4964 | 4964 |
| Exact | 10000 | 0.936 s | 5.065 s | 0 | 49922 | 49930 | 49930 |

A first run with one round for each type and number of submissions gave the same order of times: at most 0.160 s for 1,000 submissions of two or eight kinds, 4.957 s for 10,000 submissions of two kinds, and 15.696 s for an exact round of 100 submissions.

The results:

- A round of two or eight kinds with at most 1,000 submissions takes at most 0.158 s. With 10,000 submissions it takes at most 5.182 s.
- The exact rounds of 100 submissions are the hardest: their median is 36.842 s, and CP-SAT did not prove one of them optimal in 60 s. With a limit of 10 s, the 5 rounds choose 468 submissions, and with 60 s they choose 472. The exact rounds of 1,000 and 10,000 submissions end sooner: at most 5.065 s.
- A limit of 0.1 s chooses no submission in each round of 1,000 or more submissions, and in the exact rounds of 100: CP-SAT stops before it finds a choice.

**Rationale**:

- The pools are open, so a party can put in a round that CP-SAT cannot solve in a useful time. The service runs one round at a time (D6), and CP-SAT blocks its thread. With no limit, such a round stops all rounds, the announcements (D8) and the update of the transactions in flight, until CP-SAT ends.
- 10 s is about 60 times the largest time of a round of two or eight kinds at the default `--max-submissions`, so a normal round on a slower device ends before the limit. It is also about 2 times the largest time of a round of 10,000 submissions.
- 10 s is less than the check of 1,000 submissions for the keys of the solver (about 26 s, D12), so in the worst case the limit adds less time to a round than the check does.
- At the limit, the best choice that CP-SAT found is a valid choice: each kind balances. In the exact rounds of 100 submissions, the limit of 10 s gives 468 of the 472 chosen submissions of the limit of 60 s.

**Costs**:

- A round that stops at the limit can fill fewer submissions than the optimal choice. The submissions that it leaves out stay in the pool, but the next round with the same inputs does not solve again (D6).
- The time of CP-SAT depends on the device and on its number of cores. A limit below the time to the first choice fills no submission, as the column of 0.1 s shows. An operator with a slower device or a larger `--max-submissions` sets a longer limit.
- With a limit in wall time, CP-SAT can choose differently on two runs of the same round.

**Alternatives considered**:

- **No limit**: rejected. A party can block the solver with one hard round, as the exact rounds show.
- **`max_deterministic_time`**: rejected. It gives the same choice on each run, but its unit is only correlated with seconds (the comment of the parameter in `sat_parameters.proto`), so an operator cannot set a bound in wall time with it.
- **A time-out of the round in the service**: rejected. CP-SAT runs in a blocking call that a time-out of tokio does not stop, and the round would lose the best choice that CP-SAT found.
- **An error of the round at the limit**: rejected. The round then fills nothing also when CP-SAT has a valid choice, and the log shows an error for a round that worked as configured.

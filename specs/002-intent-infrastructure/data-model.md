# Data Model: Intent Infrastructure

**Spec**: [spec.md](spec.md) | **Decisions**: [research.md](research.md) | **Formats**: [contracts/formats.md](contracts/formats.md)

The entities of spec 001 stay as [001 data-model.md](../001-identity-and-keys/data-model.md) defines them. This feature adds the entities below.

## Submission

The proved actions of one intent or of one partial transaction that leaves a fee (spec, Key Entities).

| Field | Type | Rule |
| --- | --- | --- |
| `version` | `u8` | 1 (D3) |
| `actions` | `Vec<ProvedAction>` | At least one action. The payloads are in the app data of the created resources, so the proofs bind them (FR-010). |

- The **blob hash** is the SHA-256 hash of the blob ([contracts/formats.md](contracts/formats.md), Submission blob). It identifies a submission across pools.
- A submission is **open** if one of its payloads decrypts with the open keys (D5). Each party can check this (FR-004).
- An intent submission has exactly one intent payload. A partial transaction that leaves a fee has exactly one fee payload. A solver skips a submission with none or with both.

## PooledSubmission

A submission as a pool lists it.

| Field | Type | Rule |
| --- | --- | --- |
| `id` | the id type of the pool | Unique in that pool. |
| `submission` | `Submission` | |
| `expires_at` | Unix time in seconds | The end of its pool lifetime. |

## Receipt

What a pool gives the creator when it takes a submission (D2).

| Field | Type | Rule |
| --- | --- | --- |
| `pool` | the pool locator | For the Nostr pool: the relays and the Blossom server. Two locators name the same pool if they have the same set of relays and the same Blossom server, with the URLs in their normal form. |
| `id` | the id type of the pool | |
| `expires_at` | Unix time in seconds | `submit` time plus the lifetime of the pool. |
| `withdrawal_token` | `WithdrawalToken` | A secret of the creator. For the Nostr pool: the secret key of the event and of the requests for the blob. `Debug` redacts it, and it zeroizes on drop. |

## Intent payload, version 1

What a solver needs to fill an intent (FR-008, D4). The fields and their order are in [contracts/formats.md](contracts/formats.md).

| Field | Rule |
| --- | --- |
| `nonce`, `rand_seed`, `nullifier_key` | The fields of the intent that its terms do not fix. |
| `terms` | As `anoma_intent::Terms`. |
| `offer` | The kind and the quantity that the actions give up. |
| `fee` | `None`, or the kind and a quantity above 0. `None` is three zeros in the fields (FR-028). |
| `rcv_total` | Opens the delta of the actions. |
| `receiver` | The discovery key and the encryption key of the receiver. |

Validation, by the solver: the actions create the intent of the payload, and their delta is the offer plus the fee minus the intent, opened by `rcv_total`. A fee with a quantity of 0 and a nonzero kind is invalid.

## Fee payload, version 1

As spec 001 defines it ([001 contracts/formats.md](../001-identity-and-keys/contracts/formats.md), Fee payload; D1).

## Open keys

The Grumpkin key pair whose discovery secret key and encryption secret key are both 1 (D5). The public keys are the generator of Grumpkin. They are constants of `anoma-discovery`, not keys of a party.

## Solver announcement, version 1

The signed record of a solver in a pool (FR-019, FR-020, D8).

| Field | Type | Rule |
| --- | --- | --- |
| `version` | `u8` | 1 |
| `identifier` | identifier string of spec 001 | The identity of the solver. It resolves on the home chain. |
| `keyEventSequenceNumber` | `u64` | The sequence number of the current key event of the identity. |
| `payloadKeys` | discovery key and encryption key | Equal to those of that key event. |
| `settlementChain` | CAIP-2 ID | The settlement chain of the deployment of the wallet. |
| `verifier` | address | The AnomaVerifier of the deployment of the wallet. |
| `submitter` | address | The gas address of the solver. |
| `logicRefs` | list of field elements | The logics that the solver fills. Not empty. |
| `minimumFees` | list of `MinimumFee` | At most one entry for each pair of submission type and kind. |
| `sequenceNumber` | `u64` | 0 for the first announcement of the identity, then one more for each announcement. The wallet store of the solver keeps the last one before the solver signs, so the number grows also after a restart and after an announcement that no pool took. |
| `createdAt` | Unix time in seconds | For display; the order comes from `sequenceNumber`. |
| `ownerSignature` | 64 bytes | ECDSA on P-256 over SHA-256 of the EIP-712 digest, with low `s`, by the owner key of the key event. |
| `submitterSignature` | 65 bytes | ECDSA on secp256k1 of the EIP-712 digest, by `submitter`. |

`MinimumFee`: the submission type (`intent` or `fee`), the logic ref and the label ref of the kind, and a minimum quantity, which can be 0 (FR-028). The solver does not accept a kind with no entry.

Validation, by the wallet: the four checks of D8. For each identifier, the wallet keeps the valid announcement with the highest `sequenceNumber`. An announcement whose key event is no longer the current one is invalid.

## Submission record

What the wallet keeps of each of its submissions (D9). It is a table of the wallet store of spec 001.

| Field | Type | Rule |
| --- | --- | --- |
| `blob_hash` | 32 bytes | The key of the record. |
| `blob` | bytes | So that the wallet can send the same submission again. |
| `type` | `intent` or `fee` | |
| `is_open` | bool | |
| `solvers` | list of identifier strings or public keys | The chosen solvers. Empty only if `is_open`. |
| `receipts` | list of `Receipt` | One for each pool that took the submission. |
| `state` | `open`, `settled` or `void` | See the state transitions. |
| `created_at` | Unix time in seconds | |
| `settled_block`, `settled_at` | block number and Unix time | Set when the state becomes `settled`. |
| `intent` or `transaction` | reference | The intent or the transaction of spec 001 that the submission carries. |

A submission **left a pool** when the time is after the `expires_at` of its receipt for that pool. A record has no state for this, because the time decides it.

### State transitions

```text
          scan: the commitments of its actions are on chain
  open ───────────────────────────────────────────────▶ settled
   │
   │      scan: a nullifier of its actions is on chain without its commitments
   └────────────────────────────────────────────────────▶ void
```

- `resend_submission` and `withdraw_submission` do not change the state.
- After a reorg, the scan of spec 001 reads the chain again from the last block that it saw as final, and a state that came from a removed block goes back to `open`.
- `resend_submission` refuses a record in the state `settled` or `void`.

## Solver record

What `solver_records` gives for each chosen solver (FR-029): the submission records whose `solvers` name it, with their states and with the time from `created_at` to `settled_at` of each settled one. It is a view of the submission records, not a table.

## State of the solver service

What `anoma-solver` keeps between rounds (D6). It keeps it in memory; after a restart, the chain and the pools give it again.

| Field | Rule |
| --- | --- |
| `checked` | For each proof, whether it verifies, so that the service verifies each proof one time, also across rounds. It keeps no failure of the prover itself, so a later round verifies that proof again. At the start of a round, it drops each result that the last round did not use. |
| `in_flight` | The nullifiers and the hash of each transaction that it sent and that is not in a block yet. It removes them when the receipt comes, or when the RPC no longer knows the transaction (`eth_getTransactionByHash` gives null). |
| `next_announcement` | The time of the next announcement: half of the shortest pool lifetime after the last one, but no sooner than one second after it, also after one that failed. |

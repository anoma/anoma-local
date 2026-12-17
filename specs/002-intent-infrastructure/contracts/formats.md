# Contract: Formats

**Decisions**: D1, D3, D4, D5, D8, D11 in [research.md](../research.md)

Each format that another party or a later version reads has a version (FR-011). A reader rejects a version that it does not know, with an error that names the version. Each field element is a BN254 scalar; in JSON it is 64 hexadecimal digits after `0x`.

## Submission blob, version 1

The bytes that a pool carries for one submission.

```text
0x01 ‖ encoding of the proved actions
```

- The encoding of the proved actions is that of `crates/nostr-intent-pool/src/encoding.rs`: a count or a length is 8 big-endian bytes, a flag or a deletion criterion 1 byte, a field element 32 big-endian bytes, and a point its two coordinates, with the point at infinity as (0, 0).
- A reader rejects a blob whose first byte is not `0x01`, or whose rest is not exactly the encoding of actions.

## Intent payload, version 1

The plaintext that a solver decrypts from the resource payload of the intent resource (D4). It replaces the payload with no tag, which no deployment holds.

| Index | Field |
| --- | --- |
| 0 | `Poseidon2(IntentPayload, 1)` |
| 1 | the nonce of the intent |
| 2 | the rand seed of the intent |
| 3 | the nullifier key of the intent |
| 4 | the logic ref that the terms want |
| 5 | the label ref that the terms want |
| 6 | the value ref that the terms want |
| 7 | the quantity that the terms want |
| 8 | the nullifier key commitment of the receiver |
| 9 | the rand seed of the wanted resource |
| 10 | the logic ref of the offer |
| 11 | the label ref of the offer |
| 12 | the quantity of the offer |
| 13 | the logic ref of the explicit fee, or 0 |
| 14 | the label ref of the explicit fee, or 0 |
| 15 | the quantity of the explicit fee, or 0 |
| 16, 17 | the low and the high 128 bits of the rcv sum |
| 18 to 21 | the x and y coordinates of the discovery key, then of the encryption key, of the receiver |

- Each quantity is below 2^128.
- Fields 13 to 15 are all 0, or field 15 is above 0.
- `IntentPayload` is a new value of `anoma_arm::hash::Domain`.

The solver accepts the intent only if the actions create the intent of the payload, and their delta is:

```text
offer_quantity · B(offer kind) + fee_quantity · B(fee kind) − 1 · B(intent kind) + rcv_total · G
```

where `B` is the kind base and `G` the generator, as `anoma_arm::delta::unit_delta` computes them.

## Fee payload, version 1

As [001 contracts/formats.md](../../001-identity-and-keys/contracts/formats.md#fee-payload-version-1) defines it (D1).

## Payload blobs

The wallet puts each payload in the app data of one created resource of the submission: the intent payload in the intent resource, and the fee payload in the first created resource of the partial transaction.

- For each chosen solver: one discovery blob, an empty message for its discovery key, and one resource blob, the payload encrypted to its encryption key, with `GrumpkinDiscovery`.
- For an open submission: the same two blobs for the open keys (D5): the discovery key and the encryption key whose secret keys are 1.
- Each of these blobs has the deletion criterion `Immediately`, so the verifier emits no event for it (D11).

A solver reads the blobs of each created resource. It tries its payload keys and the open keys. If a discovery blob decrypts with one of them, it decrypts each resource blob with the matching encryption key and parses the plaintexts by their tag.

## Solver announcement, version 1

A JSON document (D8). Each field is required, and a reader rejects an unknown field.

```json
{
  "version": 1,
  "identifier": "anoma:1:eip155:1:0x…",
  "keyEventSequenceNumber": 0,
  "payloadKeys": {
    "discoveryKey": { "x": "0x…", "y": "0x…" },
    "encryptionKey": { "x": "0x…", "y": "0x…" }
  },
  "settlementChain": "eip155:1",
  "verifier": "0x…",
  "submitter": "0x…",
  "logicRefs": ["0x…", "0x…"],
  "minimumFees": [
    { "submissionType": "intent", "logicRef": "0x…", "labelRef": "0x…", "quantity": "0" },
    { "submissionType": "fee", "logicRef": "0x…", "labelRef": "0x…", "quantity": "1000" }
  ],
  "sequenceNumber": 7,
  "createdAt": 1796100000,
  "ownerSignature": "0x…",
  "submitterSignature": "0x…"
}
```

- `identifier` is the identifier string of spec 001, with the inception while the account of the identity has no code.
- `quantity` is a decimal string, because a quantity can be above the largest safe integer of JSON.
- `ownerSignature` is the 64 bytes `r ‖ s`, with low `s`. `submitterSignature` is the 65 bytes `r ‖ s ‖ v`.

The EIP-712 digest that both keys sign:

```solidity
// Domain: name "anoma-local solver announcement", version "1",
// chainId = the settlement chain, verifyingContract = the verifier.
struct MinimumFee {
    uint8 submissionType;   // 0 for an intent, 1 for a partial transaction that leaves a fee
    bytes32 logicRef;
    bytes32 labelRef;
    uint128 quantity;
}

struct SolverAnnouncement {
    string identifier;
    uint64 keyEventSequenceNumber;
    bytes32 discoveryKeyX;
    bytes32 discoveryKeyY;
    bytes32 encryptionKeyX;
    bytes32 encryptionKeyY;
    address submitter;
    bytes32[] logicRefs;
    MinimumFee[] minimumFees;
    uint64 sequenceNumber;
    uint64 createdAt;
}
```

Errors of a reader: the parse gives `UnsupportedVersion`, `UnknownField` and `Malformed` (not a JSON document of version 1), and the Nostr pool leaves out each announcement that does not parse, so these errors do not reach the wallet. The checks of the wallet (D8) give `UnsupportedVersion`, `WrongDeployment` (another settlement chain or verifier), `InvalidSubmitterSignature`, `NotResolvable` (with the reason of the resolver), `StaleKeyEvent` (the key event is not the current one), `PayloadKeysMismatch` and `InvalidOwnerSignature`.

## Nostr events

| Event | Kind | Tags | Content | Signed by |
| --- | --- | --- | --- | --- |
| Submission | 4211, regular | `x`: the SHA-256 hash of the blob; `v`: `1`; `expiration`: the end of the pool lifetime (NIP-40) | empty | a new key for each submission; its secret key is the withdrawal token |
| Withdrawal | 5, NIP-09 deletion request | `e`: the submission event; `k`: `4211` | empty | the key of the submission |
| Solver announcement | 34211, addressable | `d`: the identifier of the solver; `v`: `1`; `expiration`: the end of the pool lifetime | the announcement JSON | a Nostr key that the solver keeps |

Of the announcement events of one key with one `d` tag, a relay keeps only the one with the latest creation time, in whole seconds, and of two with the same time the one with the lower id. So the pool gives a new announcement the time of the call, or one second after the latest announcement of the key and the identifier on the relays if that is later.

The blob of a submission is on the Blossom server of the pool, with the content type `application/octet-stream`. The key of the submission signs the upload and, at a withdrawal, the deletion of the blob. If no relay takes the submission event, the pool tries to delete the blob before it gives the error, because the error drops the key. A withdrawal deletes the blob first and publishes the deletion request after it. A Blossom server can refuse a second deletion of a key, so a blob that the server does not list for the key counts as deleted: a withdrawal after an error at either step does both steps.

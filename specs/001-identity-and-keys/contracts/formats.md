# Contract: Formats

**Decisions**: D3, D8, D9, D10, D11, D14 in [research.md](../research.md)

Each format that another party or a later version reads has a version (FR-022). A reader rejects a version that it does not know, with an error that names the version.

## Identifier string, version 1

The text that a user gives to a sender.

```text
anoma:1:<home-chain>:<identifier>
anoma:1:<home-chain>:<identifier>:<inception>
```

For example, `anoma:1:eip155:1:0x…` on Ethereum mainnet.

- `<home-chain>`: the [CAIP-2](https://chainagnostic.org/CAIPs/caip-2) ID of the home chain that holds the key events (D14): `eip155:` and the decimal chain ID. `<home-chain>:<identifier>` is the [CAIP-10](https://chainagnostic.org/CAIPs/caip-10) ID of the account.
- `<identifier>`: the address of the account on the home chain, as 40 hexadecimal digits after `0x`, with the EIP-55 checksum.
- `<inception>`: present until the inception key event is on chain. The base64url encoding with no padding of `abi.encode(ExternalIdentity externalIdentity, bytes32 nextKeyDigest)` of the inception, the same bytes from which the factory computes the salt.

A reader:

1. parses the version, the home chain and the identifier, and checks the checksum;
2. checks that the home chain is the home chain of its deployment;
3. reads the `KeyStateSet` events of the identifier from the home chain and checks them (data-model, Key state); if there are key events, it uses their key state and ignores `<inception>` (FR-006); if it cannot read the home chain, it stops;
4. if the account has no code, it decodes `<inception>`, checks it as an external identity, and checks that its CREATE2 address is the identifier;
5. if the account has no code and the string has no inception, it reports that the identifier is not resolvable.

The reader does the same on each settlement chain: the string does not name that chain (FR-028).

Errors: `UnsupportedVersion`, `InvalidChecksum`, `WrongHomeChain` (the string names another home chain than the deployment), `InvalidInception`, `InceptionMismatch` (the CREATE2 address is not the identifier), `InvalidKeyEvent` (a key event on the home chain fails the check), `InvalidKeyState`, `NotResolvable`.

## Signed key event, version 1

What the wallet gives to the party that submits a rotation (FR-027). It holds no secret, so the user can give it to any party.

```json
{
  "version": 1,
  "homeChain": "eip155:1",
  "identifier": "0x…",
  "inception": null,
  "rotation": {
    "sequenceNumber": 1,
    "externalIdentity": {
      "ownerKey": { "x": "0x…", "y": "0x…" },
      "nullifierKeyCommitment": "0x…",
      "discoveryKey": { "x": "0x…", "y": "0x…" },
      "encryptionKey": { "x": "0x…", "y": "0x…" }
    },
    "nextKeyDigest": "0x…",
    "signature": "0x…"
  }
}
```

- `homeChain` is the CAIP-2 ID of the home chain. The submitter sends the key event only to that chain.
- `inception` has the same fields as the inception key event (`externalIdentity` and `nextKeyDigest`) if the account has no code yet. The submitter then calls `createAccount` with it before `rotate` (FR-026).
- `signature` is the 64 bytes `r ‖ s`, with low `s`, of the rotation message in [account.md](account.md).
- Each 32-byte value is 64 hexadecimal digits after `0x`.

## Fee payload, version 1

What a solver needs to balance a partial transaction that leaves a fee, and to take the fee (D8). It is a list of BN254 field elements, as the intent payload is.

| Index | Field |
| --- | --- |
| 0 | `Poseidon2(FeePayload, 1)`: the tag and the version |
| 1 | the logic ref of the kind of the fee |
| 2 | the label ref of the kind of the fee |
| 3 | the fee quantity |
| 4, 5 | the low and the high 128 bits of the rcv sum of the partial transaction |

`FeePayload` is a new value of the hash domain of `anoma-arm`, which only code outside the circuits uses.

The wallet puts the fee payload in the app data of the first created resource of the partial transaction: a discovery blob and a resource blob for the Grumpkin keys of the solver that the user chooses, with the deletion criterion `Immediately`, so that the verifier emits no event for them.

The solver accepts the partial transaction only if the delta of its actions is the fee quantity times the kind base of the fee, plus the rcv sum times the generator. The intent payload does not change.

## Deployment file, version 1

A JSON file that `--deployment` names. It gives the contracts of the home chain and of one settlement chain, for a chain that the map in `anoma-bindings` does not know, such as a test chain. It holds no secret.

```json
{
  "version": 1,
  "homeChain": { "chainId": 31337, "factory": "0x…", "implementation": "0x…" },
  "settlementChain": { "chainId": 31337, "verifier": "0x…", "deploymentBlock": 0 }
}
```

- `homeChain`: the `HomeDeployment`: the chain ID of the home chain, and the addresses of the `P256AccountFactory` and of the `P256Account` implementation (D14).
- `settlementChain`: the `Deployment`: the chain ID of the settlement chain, the address of the AnomaVerifier, and the block of its deployment, where the chain reader starts (D9).
- Each address is a hexadecimal string of 20 bytes with the prefix `0x`. The two chain IDs are the same when the home chain is also the settlement chain.
- A reader rejects an unknown version, a missing field and an unknown field, with an error that names the field.

## Wallet store header, version 1

A JSON file next to the SQLite file, with the name of the SQLite file and `.header.json` after it. It holds no secret.

```json
{
  "version": 1,
  "kdf": "argon2id",
  "memoryKib": 65536,
  "iterations": 3,
  "parallelism": 4,
  "salt": "<base64 of 16 random bytes>"
}
```

The SQLCipher key is the 32-byte Argon2id output for the store secret with these parameters. The schema version of the database is `PRAGMA user_version`.

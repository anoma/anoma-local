# Data Model: Identity and Keys

**Feature**: [spec.md](spec.md) | **Plan**: [plan.md](plan.md) | **Decisions**: [research.md](research.md)

The terms follow the Key Entities of the spec. `Fr` is the BN254 scalar field, in which the resources and Poseidon2 work. `Fq` is the BN254 base field, which is the scalar field of Grumpkin.

## Derivation layout (D5, D6)

The recovery phrase is a BIP-39 mnemonic of 24 English words. Its seed is the BIP-39 seed with the empty passphrase. The seed gives the SLIP-0010 master node for the curve NIST P-256. Each step of each path is hardened.

```text
m / PURPOSE' / identity' / role' / index'
```

| Name | Value | Meaning |
| --- | --- | --- |
| `PURPOSE` | `0x616E6F6D` (ASCII `anom`) | The layout version 1. A new layout takes a new purpose, and the wallet keeps the derivation of each earlier one (FR-017). |
| `identity` | 0, 1, 2, … | The number of the identity in the phrase. |
| `role` 0 | owner key | The node key is the P-256 signing key of the owner. `index` is the number of the key event. |
| `role` 1 | nullifier key | The node key reduced into `Fr` (see below). `index` is the number of the key event. |
| `role` 2 | discovery secret key | The node key reduced into `Fq` (see below), never zero. `index` is the number of the key event. |
| `role` 3 | decryption key | As role 2, with its own domain tag. |
| `role` 4 | derivation secret | The node key and the chain code of the node. `index` is the number of the key event. |
| `role` 5 | issuer key | The P-256 signing key of an issuer identity, at `index` 0. Only an issuer phrase uses it. |

The reduction is `HMAC-SHA512(key = domain tag, message = the 32 bytes of the node key)`, read as a big-endian integer of 512 bits and reduced modulo the field order. Each role has its own domain tag: `anoma-local-v1-nullifier-key`, `anoma-local-v1-discovery-key` and `anoma-local-v1-decryption-key`.

An unpublished external identity `j` of key event `n` uses the derivation secret `D` of the key event as its parent node: its keys are at `D / j' / role'` for the roles 0 to 3, with the rules above.

Validation:

- A phrase with a wrong checksum, a word outside the list, or a length other than 24 words is rejected.
- A node key that SLIP-0010 rejects (zero or not below the group order) makes SLIP-0010 derive again, as its spec says. A reduction result of zero for a Grumpkin key is an error. Its probability is negligible, so the error only guards the invariant.

## Internal identity

The secret keys of one key event. Only the device holds them, in the wallet store.

| Field | Type | Source |
| --- | --- | --- |
| `owner_signing_key` | P-256 scalar | role 0 (role 5 for an issuer) |
| `nullifier_key` | `Fr` | role 1 |
| `discovery_secret_key` | Grumpkin scalar, nonzero | role 2 |
| `decryption_key` | Grumpkin scalar, nonzero | role 3 |

Each secret type redacts its `Debug` output and zeroizes its memory on drop (FR-021).

## External identity

The public keys of one key event, which a sender binds.

| Field | Type | Value |
| --- | --- | --- |
| `owner_key` | P-256 point `(x, y)` | `owner_signing_key · G` |
| `nullifier_key_commitment` | `Fr` | `Poseidon2(NullifierKey, nullifier_key)`, as `NullifierKey::commitment` |
| `discovery_key` | Grumpkin point | `discovery_secret_key · G` |
| `encryption_key` | Grumpkin point | `decryption_key · G` |

A resource for the external identity has the value ref `public_key_hash(owner_key)` of `anoma-token`, the nullifier key commitment `nullifier_key_commitment`, and app data that `GrumpkinDiscovery` makes for `discovery_key` and `encryption_key`.

Validation of an external identity that the wallet reads, from the chain or from an identifier string: the owner key is a point of P-256 and not the identity; both Grumpkin keys are points of Grumpkin and not the point at infinity; each coordinate and the nullifier key commitment are below the modulus of `Fr`. The wallet rejects a key state that fails any check, and it sends nothing.

## Key event

| Field | Type | Rule |
| --- | --- | --- |
| `sequence_number` | `u64` | 0 for the inception, then one more for each rotation |
| `external_identity` | External identity | The keys of key event `sequence_number` |
| `next_key_digest` | 32 bytes | `SHA-256(x ‖ y)` of the owner key of key event `sequence_number + 1`; zero for an issuer identity |

The inception needs no signature: the identifier commits to it. The owner key of a rotation signs the rotation message, which covers the account, the sequence number, the whole external identity and the next key digest ([contracts/account.md](contracts/account.md)). The digest of that owner key must be the `next_key_digest` of the key event before.

## Key state

The result of the key events of an identity, as `getKeyState` of the account returns it: the current external identity, the next key digest, and the sequence number of the latest key event.

The wallet does not trust a key state from the provider. It reads the `KeyStateSet` events of the account on the home chain and checks them in order: the first is the inception, and its CREATE2 address is the identifier; each rotation has the next sequence number, the digest of its owner key is the `next_key_digest` of the key event before, and its signature covers its rotation message. The key state is the result of the last key event. A provider can hold back key events, but it cannot fake one (spec, Threat Model).

## Identifier and identifier string

The identifier is the address of the `P256Account` of the identity on the home chain (D14): the CREATE2 address that the factory computes from the inception key event. The salt is `keccak256(abi.encode(externalIdentity, nextKeyDigest))` of the inception. Anyone can compute it from the inception and the factory and implementation addresses on the home chain, with no call to the chain.

The identifier string is the text that a user gives to a sender ([contracts/formats.md](contracts/formats.md)). It has a version, the CAIP-2 ID of the home chain, the identifier and, until the inception is on the home chain, the inception key event. The same identifier string is valid on each settlement chain (FR-028).

Validation: a known version; the home chain of the deployment; a valid address; if it has an inception, the inception passes the checks of an external identity and its CREATE2 address is the identifier. Precedence: if the account has code on the home chain, its key state is the current one, and the inception in the string is not used (FR-006). If the wallet cannot read the home chain, it does not resolve the identifier.

## Derivation secret

The 32-byte node key and the 32-byte chain code of the node `m / PURPOSE' / identity' / 4' / n'`. It gives the unpublished external identities of key event `n` with no recovery phrase.

## Wallet store

The store is one SQLite file in WAL mode, encrypted with SQLCipher. A header file next to it holds the version of the header and the Argon2id parameters and salt that derive the SQLCipher key from the store secret (D10). The schema version is `PRAGMA user_version`, and each later wallet migrates each earlier schema (FR-022).

| Table | Fields | Notes |
| --- | --- | --- |
| `settings` | home chain ID, factory address, implementation address; chain ID, verifier address, deployment block of the settlement chain | Set at creation; a mismatch with the chain ID of either RPC is an error |
| `identities` | identity index, kind (`owner` or `issuer`), identifier, inception key event, current sequence number, whether the account has code | No phrase |
| `key_events` | identity, sequence number, internal identity, derivation secret, external identity, next key digest, state | Current and earlier (FR-002) |
| `unpublished_identities` | identity, sequence number, index `j`, external identity, use (intent ID) | `j` grows by one for each intent |
| `resources` | resource fields, commitment, nullifier, owner (identity, sequence number, published or `j`), state, the block where the wallet found it | |
| `intents` | intent ID, terms, the unpublished external identity of the receiver, offered resources, state | |
| `transactions` | transaction ID, kind (`transfer`, `move`, `mint`), consumed and created resources, fee kind and fee quantity, the block of the settlement chain at which the wallet sent it, the time at which its pool entry expires, state | |
| `fee_policies` | kind, fee quantity for a move of one resource | The user sets them (FR-013) |
| `chain` | cursor (the next block and the hash of the block before it), the commitments in order with their block, the nullifiers that the wallet saw with their block | For the `ChainReader` on an RPC (D9); a reorg removes the events of the blocks that are no longer in the chain |

## State transitions

Identity:

```text
created ── first rotation, or any party creates the account ──▶ account on the home chain ── rotation ──▶ account on the home chain (n + 1)
```

An issuer identity never rotates.

Key event of a rotation:

```text
signed ──▶ submitted ──▶ on the home chain
   │            └── a reorg removes it ──▶ signed (the wallet submits it again)
   └── the home chain has another key event with this sequence number ──▶ superseded (the wallet reports it, and `follow_rotation` with the phrase checks and keeps the key event of the home chain)
```

Resource:

```text
found ──▶ unspent ──▶ reserved (open intent, move or transfer) ──▶ spent
                         └── the transaction fails ──▶ unspent
unspent or reserved ──▶ spent by someone else (its nullifier is on chain from another transaction)
```

Intent:

```text
open ──▶ settled
     ├─▶ void (another transaction consumed an offered resource first)
     └─▶ cancelled (the user cancels it; the wallet sends a move of its offered resources, which voids it when it settles)
```

Transaction (transfer, move or mint):

```text
proved ──▶ in the pool ──▶ settled
                       └─▶ failed (a consumed resource is spent by another transaction, also by a later move of the same resources; the wallet reports it)
```

The scan report shows each transaction in the pool with its age in blocks of the settlement chain and whether its pool entry has expired. The wallet cannot see whether a solver looked at it. The user can send it again with the same proved actions, or replace a move with a new move of the same resources and a higher fee; the first one that settles consumes the resources.

## Rotation

At a rotation of identity `i` from key event `n` to `n + 1`, the user gives the phrase and the reason (`theft` or `planned`). The wallet derives the internal identity, the external identity and the derivation secret of `n + 1`, and the next key digest from the owner key of `n + 2`. It signs the rotation with the owner key of `n + 1` and stores the new key event. It keeps the key events up to `n` (FR-010).

Moves: one for each resource of an earlier key event by default, so that a thief who spends one resource first fails only that move. The user can join resources in one move, for example to leave the fee in another token. For `theft`, the wallet also moves the offered resources of the open intents and lists the intents that it voids. For `planned`, it leaves them until the intent settles or the user cancels it (FR-012).

## Restore

For each identity `i` from 0: derive the inception key event and the identifier; read the key state on the home chain. If the account has code, derive each key event up to its sequence number. Then scan the settlement chain for the resources of each key event and of its unpublished external identities `j` from 0, and stop after 20 indexes with no resource. Stop the identities after 20 that have no account and no resource (D7). An issuer phrase restores with role 5 for the owner key and a zero next key digest.

# Contract: P256Account and P256AccountFactory

**Decisions**: D3, D4 in [research.md](../research.md)

The account stays an ERC-4337 account with no owner, no proxy and no upgrade. Its key state grows from one P-256 key to the whole external identity, and its rotation message covers the whole key event (FR-024, FR-027). The factory salt commits to the whole inception key event, so that a sender can check an inception that is not on chain (FR-026).

## Changes to the interface

```solidity
interface IP256Account {
    struct PublicKey { bytes32 x; bytes32 y; }      // P-256, unchanged

    /// A Grumpkin point; each coordinate is an element of the BN254 scalar field.
    struct GrumpkinPoint { uint256 x; uint256 y; }

    /// The public keys of one key event, which a sender binds.
    struct ExternalIdentity {
        PublicKey ownerKey;
        bytes32 nullifierKeyCommitment;
        GrumpkinPoint discoveryKey;
        GrumpkinPoint encryptionKey;
    }

    struct KeyState {
        ExternalIdentity externalIdentity;
        bytes32 nextKeyDigest;      // SHA-256 of x ‖ y of the next owner key; zero if no key can rotate
        uint256 sequenceNumber;     // the number of rotations
    }

    /// The signature is empty for the inception and the signature of the rotation message for a rotation.
    event KeyStateSet(
        uint256 indexed sequenceNumber, ExternalIdentity externalIdentity, bytes32 nextKeyDigest, bytes signature
    );

    function initialize(ExternalIdentity calldata externalIdentity, bytes32 nextKeyDigest) external;

    function rotate(
        ExternalIdentity calldata newExternalIdentity,
        bytes32 newNextKeyDigest,
        bytes calldata signature
    ) external;

    function getKeyState() external view returns (KeyState memory keyState);

    function VERSION() external view returns (string memory version);   // "2.0.0"
}

interface IP256AccountFactory {
    function createAccount(IP256Account.ExternalIdentity calldata externalIdentity, bytes32 nextKeyDigest)
        external returns (address account);

    function getAddress(IP256Account.ExternalIdentity calldata externalIdentity, bytes32 nextKeyDigest)
        external view returns (address account);

    function IMPLEMENTATION() external view returns (address implementation);
}
```

## Rotation message

The owner key of the new key event signs, with ECDSA over SHA-256, the EIP-712 type hash and encoded data of:

```text
Rotation(address account,uint256 sequenceNumber,ExternalIdentity externalIdentity,bytes32 nextKeyDigest)
ExternalIdentity(PublicKey ownerKey,bytes32 nullifierKeyCommitment,GrumpkinPoint discoveryKey,GrumpkinPoint encryptionKey)
GrumpkinPoint(uint256 x,uint256 y)
PublicKey(bytes32 x,bytes32 y)
```

As today, the message has no EIP-712 domain: it binds the account but not the chain ID, so the same rotation applies on each chain. The factory and the accounts are deployed only on the home chain (D14). A copy of an account on another chain does not change what a reader resolves, because the identifier string names the home chain. `sequenceNumber` counts this rotation.

## Guarantees

- `initialize` runs once, in the same call as the clone (unchanged).
- `rotate` succeeds only if `SHA-256(newExternalIdentity.ownerKey.x ‖ y)` is the stored `nextKeyDigest`, and `newExternalIdentity.ownerKey` signed the rotation message. Anyone can call it and pay its gas (FR-027).
- A zero `nextKeyDigest` makes each rotation fail, as no key has the digest zero (issuer identity, FR-018).
- No function lets the current owner key change the key state (FR-024).
- The account checks that the owner key is a point of P-256. The wallet that reads a key state checks the other fields (data-model, External identity).
- `createAccount` returns the existing account if the address has code, so a second creation of the same inception does nothing.
- Each `KeyStateSet` of a rotation carries the signature of its rotation message, and the inception carries an empty signature. So a reader can check each key event from the inception, with no trust in the provider (data-model, Key state).

## Errors

| Error | When |
| --- | --- |
| `InvalidPublicKey(x, y)` | The owner key of `initialize` or `rotate` is not a point of P-256 |
| `NextKeyMismatch(nextKeyDigest, newKeyDigest)` | The new owner key is not the committed next key |
| `InvalidRotationSignature()` | The new owner key did not sign the rotation message |

## Contract tests

- forge: `initialize` sets and emits the external identity with an empty signature; `rotate` emits its signature; `rotate` with each field of the external identity changed after the signature reverts with `InvalidRotationSignature`; a rotation of an issuer account reverts with `NextKeyMismatch`; the salt changes if any field of the inception changes; `getAddress` equals the address that `createAccount` returns.
- Rust (`slow-tests`): a rotation that `anoma-account` signs succeeds on anvil, and the CREATE2 address that `anoma-account` computes offline equals `getAddress`.
- Gas: a forge gas snapshot of `createAccount` and `rotate` (D4).

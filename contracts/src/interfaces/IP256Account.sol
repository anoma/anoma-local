// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

/// @title IP256Account
/// @author Heueristik, 2026
/// @notice The interface of the key state of the ERC-4337 account of one external identity, which commits to its next
/// owner key, so that only the next owner key can rotate the key state.
/// @custom:security-contact security@anoma.foundation
interface IP256Account {
    /// @notice A P-256 public key: the coordinates of its point.
    /// @param x The x coordinate.
    /// @param y The y coordinate.
    struct PublicKey {
        bytes32 x; // ]  32
        bytes32 y; // ]  32
    }

    /// @notice A Grumpkin point. Each coordinate is an element of the BN254 scalar field.
    /// @param x The x coordinate.
    /// @param y The y coordinate.
    struct GrumpkinPoint {
        uint256 x; // ]  32
        uint256 y; // ]  32
    }

    /// @notice The public keys of one key event, which a sender binds.
    /// @param ownerKey The key that signs the user operations, the ERC-1271 messages and the token actions.
    /// @param nullifierKeyCommitment The commitment to the nullifier key of the resources of the identity.
    /// @param discoveryKey The key that a sender uses to make the discovery payload of a resource.
    /// @param encryptionKey The key that a sender uses to encrypt the resource payload.
    struct ExternalIdentity {
        PublicKey ownerKey; //             ]  64, two slots
        bytes32 nullifierKeyCommitment; // ]  32
        GrumpkinPoint discoveryKey; //     ]  64, two slots
        GrumpkinPoint encryptionKey; //    ]  64, two slots
    }

    /// @notice The key state of the account.
    /// @param externalIdentity The external identity of the current key event.
    /// @param nextKeyDigest The SHA-256 hash of the 64 bytes `x ‖ y` of the next owner key, or zero if no key can
    /// rotate.
    /// @param sequenceNumber The number of rotations since the creation of the account.
    struct KeyState {
        ExternalIdentity externalIdentity; // ] 224, seven slots
        bytes32 nextKeyDigest; //             ]  32
        uint256 sequenceNumber; //            ]  32
    }

    /// @notice Emitted when the account sets its key state, at its creation and at each rotation.
    /// @param sequenceNumber The number of rotations since the creation of the account.
    /// @param externalIdentity The external identity.
    /// @param nextKeyDigest The digest of the next owner key.
    /// @param signature Empty at the creation, and the signature of the rotation message at a rotation, so that a
    /// reader can check each key event from the first one.
    event KeyStateSet(
        uint256 indexed sequenceNumber, ExternalIdentity externalIdentity, bytes32 nextKeyDigest, bytes signature
    );

    /// @notice Sets the first key state of a new account. Can be called only once.
    /// @param externalIdentity The external identity.
    /// @param nextKeyDigest The digest of the next owner key.
    function initialize(ExternalIdentity calldata externalIdentity, bytes32 nextKeyDigest) external;

    /// @notice Makes the external identity of the committed next owner key the key state, and commits to a new next
    /// owner key. Anyone can relay the rotation, and the signature does not bind the chain ID, so the same rotation
    /// applies on each chain.
    /// @param newExternalIdentity The external identity whose owner key has the committed next-key digest.
    /// @param newNextKeyDigest The digest of the new next owner key.
    /// @param signature The 64 bytes `r ‖ s` of the signature of the new owner key, with low `s`, over the SHA-256 hash
    /// of the EIP-712 type hash and encoded data of
    /// `Rotation(address account,uint256 sequenceNumber,ExternalIdentity externalIdentity,bytes32 nextKeyDigest)`, with
    /// no domain, in which `sequenceNumber` is the number of rotations with this rotation.
    function rotate(ExternalIdentity calldata newExternalIdentity, bytes32 newNextKeyDigest, bytes calldata signature)
        external;

    /// @notice Returns the key state.
    /// @return keyState The key state.
    function getKeyState() external view returns (KeyState memory keyState);

    // solhint-disable func-name-mixedcase

    /// @notice The version of the account.
    /// @return version The version.
    function VERSION() external view returns (string memory version);

    // solhint-enable func-name-mixedcase
}

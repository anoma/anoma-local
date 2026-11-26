// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

/// @title IP256Account
/// @author Heueristik, 2026
/// @notice The interface of the key state of the ERC-4337 account of one P-256 key, which commits to its next key, so
/// that only the next key can rotate the key.
/// @custom:security-contact security@anoma.foundation
interface IP256Account {
    /// @notice A P-256 public key: the coordinates of its point.
    /// @param x The x coordinate.
    /// @param y The y coordinate.
    struct PublicKey {
        bytes32 x; // ]  32
        bytes32 y; // ]  32
    }

    /// @notice The key state of the account.
    /// @param key The key that signs the user operations and the ERC-1271 messages of the account.
    /// @param nextKeyDigest The SHA-256 hash of the 64 bytes `x ‖ y` of the next key, or zero if no key can rotate.
    /// @param sequenceNumber The number of rotations since the creation of the account.
    struct KeyState {
        PublicKey key; //          ]  64, two slots
        bytes32 nextKeyDigest; //  ]  32
        uint256 sequenceNumber; // ]  32
    }

    /// @notice Emitted when the account sets its key state, at its creation and at each rotation.
    /// @param sequenceNumber The number of rotations since the creation of the account.
    /// @param key The key.
    /// @param nextKeyDigest The digest of the next key.
    event KeyStateSet(uint256 indexed sequenceNumber, PublicKey key, bytes32 nextKeyDigest);

    /// @notice Sets the first key state of a new account. Can be called only once.
    /// @param key The key.
    /// @param nextKeyDigest The digest of the next key.
    function initialize(PublicKey calldata key, bytes32 nextKeyDigest) external;

    /// @notice Makes the committed next key the key, and commits to a new next key. Anyone can relay the rotation, and
    /// the signature does not bind the chain ID, so the same rotation applies on each chain.
    /// @param newKey The key whose digest is the committed next-key digest.
    /// @param newNextKeyDigest The digest of the new next key.
    /// @param signature The 64 bytes `r ‖ s` of the signature of `newKey`, with low `s`, over the rotation message
    /// `abi.encode(keccak256("Rotation(address account,uint256 sequenceNumber,bytes32 nextKeyDigest)"), account,
    /// sequenceNumber, newNextKeyDigest)`, in which `sequenceNumber` is the number of rotations with this rotation.
    function rotate(PublicKey calldata newKey, bytes32 newNextKeyDigest, bytes calldata signature) external;

    /// @notice Returns the key state.
    /// @return keyState The key state.
    function getKeyState() external view returns (KeyState memory keyState);
}

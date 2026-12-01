// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

import {Account} from "@openzeppelin-contracts-5.7.0/account/Account.sol";
import {ERC7821} from "@openzeppelin-contracts-5.7.0/account/extensions/draft-ERC7821.sol";
import {Initializable} from "@openzeppelin-contracts-5.7.0/proxy/utils/Initializable.sol";
import {ERC1155Holder} from "@openzeppelin-contracts-5.7.0/token/ERC1155/utils/ERC1155Holder.sol";
// The account holds the ERC-721 tokens of other contracts.
// solhint-disable-next-line gas-multitoken1155
import {ERC721Holder} from "@openzeppelin-contracts-5.7.0/token/ERC721/utils/ERC721Holder.sol";
import {EIP712} from "@openzeppelin-contracts-5.7.0/utils/cryptography/EIP712.sol";
import {P256} from "@openzeppelin-contracts-5.7.0/utils/cryptography/P256.sol";
import {ERC7739} from "@openzeppelin-contracts-5.7.0/utils/cryptography/signers/draft-ERC7739.sol";

import {IP256Account} from "./interfaces/IP256Account.sol";

/// @title P256Account
/// @author Heueristik, 2026
/// @notice The ERC-4337 account of one external identity, which commits to the digest of its next owner key, so that
/// only the next owner key can rotate the key state. The owner key signs the 32 bytes of a hash with ECDSA over
/// SHA-256, as the token logic signs. The EntryPoint calls the ERC-7821 `execute`.
/// @dev No function lets the owner key change the key state, the code or the callers of the account, so a thief of the
/// owner key cannot lock out the holder of the next owner key. So the account has no upgrade, no owner and no
/// delegatecall. The account checks only the owner key of an external identity; the wallets that read the key state
/// check the other fields.
/// @custom:security-contact security@anoma.foundation
contract P256Account is IP256Account, Account, ERC7739, ERC7821, ERC721Holder, ERC1155Holder, Initializable {
    // The compiler hashes the string at compile time.
    /* solhint-disable gas-small-strings */
    /// @notice The first word of a rotation message, which separates it from the messages of other protocols. The
    /// message binds the account but not the chain ID.
    bytes32 internal constant _ROTATION_TYPEHASH = keccak256(
        "Rotation(address account,uint256 sequenceNumber,ExternalIdentity externalIdentity,bytes32 nextKeyDigest)"
        "ExternalIdentity(PublicKey ownerKey,bytes32 nullifierKeyCommitment,GrumpkinPoint discoveryKey,"
        "GrumpkinPoint encryptionKey)GrumpkinPoint(uint256 x,uint256 y)PublicKey(bytes32 x,bytes32 y)"
    );

    /// @notice The EIP-712 type hash of an external identity.
    bytes32 internal constant _EXTERNAL_IDENTITY_TYPEHASH = keccak256(
        "ExternalIdentity(PublicKey ownerKey,bytes32 nullifierKeyCommitment,GrumpkinPoint discoveryKey,"
        "GrumpkinPoint encryptionKey)GrumpkinPoint(uint256 x,uint256 y)PublicKey(bytes32 x,bytes32 y)"
    );

    /// @notice The EIP-712 type hash of a Grumpkin point.
    bytes32 internal constant _GRUMPKIN_POINT_TYPEHASH = keccak256("GrumpkinPoint(uint256 x,uint256 y)");

    /// @notice The EIP-712 type hash of a P-256 public key.
    bytes32 internal constant _PUBLIC_KEY_TYPEHASH = keccak256("PublicKey(bytes32 x,bytes32 y)");
    /* solhint-enable gas-small-strings */

    KeyState internal _keyState;

    /// @notice Thrown if an owner key is not a point of the P-256 curve.
    /// @param x The x coordinate.
    /// @param y The y coordinate.
    error InvalidPublicKey(bytes32 x, bytes32 y);

    /// @notice Thrown if the digest of the new owner key of a rotation is not the committed next-key digest.
    /// @param nextKeyDigest The committed next-key digest.
    /// @param newKeyDigest The digest of the new owner key.
    error NextKeyMismatch(bytes32 nextKeyDigest, bytes32 newKeyDigest);

    /// @notice Thrown if the new owner key of a rotation did not sign the rotation message.
    error InvalidRotationSignature();

    /// @notice Disables the initializer of the implementation, which the accounts clone.
    constructor() EIP712("P256Account", "1") {
        _disableInitializers();
    }

    /// @inheritdoc IP256Account
    function initialize(ExternalIdentity calldata externalIdentity, bytes32 nextKeyDigest)
        external
        override
        initializer
    {
        _checkOwnerKey(externalIdentity.ownerKey);
        _setKeyState({
            externalIdentity: externalIdentity, nextKeyDigest: nextKeyDigest, sequenceNumber: 0, signature: ""
        });
    }

    /// @inheritdoc IP256Account
    function rotate(ExternalIdentity calldata newExternalIdentity, bytes32 newNextKeyDigest, bytes calldata signature)
        external
        override
    {
        PublicKey calldata newKey = newExternalIdentity.ownerKey;
        bytes32 nextKeyDigest = _keyState.nextKeyDigest;
        bytes32 newKeyDigest = _keyDigest(newKey);
        if (newKeyDigest != nextKeyDigest) {
            revert NextKeyMismatch({nextKeyDigest: nextKeyDigest, newKeyDigest: newKeyDigest});
        }
        _checkOwnerKey(newKey);

        uint256 sequenceNumber = _keyState.sequenceNumber + 1;
        bytes memory message = abi.encode(
            _ROTATION_TYPEHASH,
            address(this),
            sequenceNumber,
            _hashExternalIdentity(newExternalIdentity),
            newNextKeyDigest
        );
        if (!_isValidSignature({digest: sha256(message), signature: signature, x: newKey.x, y: newKey.y})) {
            revert InvalidRotationSignature();
        }

        _setKeyState({
            externalIdentity: newExternalIdentity,
            nextKeyDigest: newNextKeyDigest,
            sequenceNumber: sequenceNumber,
            signature: signature
        });
    }

    /// @inheritdoc IP256Account
    function getKeyState() external view override returns (KeyState memory keyState) {
        keyState = _keyState;
    }

    // The name of the interface is in capitals, as `IMPLEMENTATION` of the factory.
    // forge-lint: disable-next-item(mixed-case-function)
    /// @inheritdoc IP256Account
    function VERSION() external pure override returns (string memory version) {
        version = "2.0.0";
    }

    /// @notice Sets the key state and emits it.
    /// @param externalIdentity The external identity.
    /// @param nextKeyDigest The digest of the next owner key.
    /// @param sequenceNumber The number of rotations since the creation of the account.
    /// @param signature Empty at the creation, and the signature of the rotation message at a rotation.
    function _setKeyState(
        ExternalIdentity calldata externalIdentity,
        bytes32 nextKeyDigest,
        uint256 sequenceNumber,
        bytes memory signature
    ) internal {
        _keyState = KeyState({
            externalIdentity: externalIdentity, nextKeyDigest: nextKeyDigest, sequenceNumber: sequenceNumber
        });
        // The calls before the event are static calls to the SHA-256 and P-256 precompiles.
        // forge-lint: disable-next-item(reentrancy-events)
        emit KeyStateSet({
            sequenceNumber: sequenceNumber,
            externalIdentity: externalIdentity,
            nextKeyDigest: nextKeyDigest,
            signature: signature
        });
    }

    /// @notice Allows the EntryPoint and the account to call `execute`.
    /// @param caller The caller of `execute`.
    /// @param mode The execution mode.
    /// @param executionData The calls.
    /// @return isAuthorized Whether `caller` can call `execute`.
    // `ERC7821.execute` calls it, but slither cannot parse `execute`.
    // slither-disable-next-line dead-code
    function _erc7821AuthorizedExecutor(address caller, bytes32 mode, bytes calldata executionData)
        internal
        view
        override
        returns (bool isAuthorized)
    {
        isAuthorized =
            caller == address(entryPoint()) || super._erc7821AuthorizedExecutor(caller, mode, executionData);
    }

    /// @notice Returns whether the owner key signed the 32 bytes of a hash: a user operation hash, or an ERC-1271 hash
    /// after the nested EIP-712 steps of ERC-7739.
    /// @param hash The hash.
    /// @param signature The 64 bytes `r ‖ s` of the signature, with low `s`.
    /// @return isValid Whether the owner key signed `hash`.
    function _rawSignatureValidation(bytes32 hash, bytes calldata signature)
        internal
        view
        override
        returns (bool isValid)
    {
        PublicKey storage key = _keyState.externalIdentity.ownerKey;
        isValid = _isValidSignature({digest: sha256(abi.encode(hash)), signature: signature, x: key.x, y: key.y});
    }

    /// @notice Returns whether a P-256 key signed a message with ECDSA over SHA-256.
    /// @param digest The SHA-256 hash of the message.
    /// @param signature The 64 bytes `r ‖ s` of the signature, with low `s`.
    /// @param x The x coordinate of the key.
    /// @param y The y coordinate of the key.
    /// @return isValid Whether the key signed the message.
    function _isValidSignature(bytes32 digest, bytes calldata signature, bytes32 x, bytes32 y)
        internal
        view
        returns (bool isValid)
    {
        if (signature.length != 64) return false;
        isValid = P256.verify({h: digest, r: bytes32(signature[:32]), s: bytes32(signature[32:]), qx: x, qy: y});
    }

    /// @notice Reverts if an owner key is not a point of the P-256 curve.
    /// @param key The owner key.
    function _checkOwnerKey(PublicKey calldata key) internal pure {
        if (!P256.isValidPublicKey(key.x, key.y)) revert InvalidPublicKey({x: key.x, y: key.y});
    }

    /// @notice Returns the digest of a key: the SHA-256 hash of its 64 bytes `x ‖ y`.
    /// @param key The key.
    /// @return digest The digest.
    function _keyDigest(PublicKey calldata key) internal pure returns (bytes32 digest) {
        digest = sha256(abi.encode(key.x, key.y));
    }

    /// @notice Returns the EIP-712 hash of an external identity, which the rotation message holds.
    /// @param externalIdentity The external identity.
    /// @return hash The hash.
    function _hashExternalIdentity(ExternalIdentity calldata externalIdentity) internal pure returns (bytes32 hash) {
        PublicKey calldata ownerKey = externalIdentity.ownerKey;
        GrumpkinPoint calldata discoveryKey = externalIdentity.discoveryKey;
        GrumpkinPoint calldata encryptionKey = externalIdentity.encryptionKey;
        hash = keccak256(
            abi.encode(
                _EXTERNAL_IDENTITY_TYPEHASH,
                keccak256(abi.encode(_PUBLIC_KEY_TYPEHASH, ownerKey.x, ownerKey.y)),
                externalIdentity.nullifierKeyCommitment,
                keccak256(abi.encode(_GRUMPKIN_POINT_TYPEHASH, discoveryKey.x, discoveryKey.y)),
                keccak256(abi.encode(_GRUMPKIN_POINT_TYPEHASH, encryptionKey.x, encryptionKey.y))
            )
        );
    }
}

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
/// @notice The ERC-4337 account of one P-256 key, which commits to the digest of its next key, so that only the next
/// key can rotate the key. The key signs the 32 bytes of a hash with ECDSA over SHA-256, as the token logic and keriox
/// sign. The EntryPoint calls the ERC-7821 `execute`.
/// @dev No function lets the key change the key state, the code or the callers of the account, so a thief of the key
/// cannot lock out the holder of the next key. So the account has no upgrade, no owner and no delegatecall.
/// @custom:security-contact security@anoma.foundation
contract P256Account is IP256Account, Account, ERC7739, ERC7821, ERC721Holder, ERC1155Holder, Initializable {
    // The compiler hashes the string at compile time.
    /* solhint-disable gas-small-strings */
    /// @notice The first word of a rotation message, which separates it from the messages of other protocols. The
    /// message binds the account but not the chain ID.
    bytes32 internal constant _ROTATION_TYPEHASH =
        keccak256("Rotation(address account,uint256 sequenceNumber,bytes32 nextKeyDigest)");
    /* solhint-enable gas-small-strings */

    KeyState internal _keyState;

    /// @notice Thrown if a key is not a point of the P-256 curve.
    /// @param x The x coordinate.
    /// @param y The y coordinate.
    error InvalidPublicKey(bytes32 x, bytes32 y);

    /// @notice Thrown if the digest of the new key of a rotation is not the committed next-key digest.
    /// @param nextKeyDigest The committed next-key digest.
    /// @param newKeyDigest The digest of the new key.
    error NextKeyMismatch(bytes32 nextKeyDigest, bytes32 newKeyDigest);

    /// @notice Thrown if the new key of a rotation did not sign the rotation message.
    error InvalidRotationSignature();

    /// @notice Disables the initializer of the implementation, which the accounts clone.
    constructor() EIP712("P256Account", "1") {
        _disableInitializers();
    }

    /// @inheritdoc IP256Account
    function initialize(PublicKey calldata key, bytes32 nextKeyDigest) external override initializer {
        if (!P256.isValidPublicKey(key.x, key.y)) revert InvalidPublicKey({x: key.x, y: key.y});
        _setKeyState({key: key, nextKeyDigest: nextKeyDigest, sequenceNumber: 0});
    }

    /// @inheritdoc IP256Account
    function rotate(PublicKey calldata newKey, bytes32 newNextKeyDigest, bytes calldata signature) external override {
        bytes32 nextKeyDigest = _keyState.nextKeyDigest;
        bytes32 newKeyDigest = _keyDigest(newKey);
        if (newKeyDigest != nextKeyDigest) {
            revert NextKeyMismatch({nextKeyDigest: nextKeyDigest, newKeyDigest: newKeyDigest});
        }

        uint256 sequenceNumber = _keyState.sequenceNumber + 1;
        bytes memory message = abi.encode(_ROTATION_TYPEHASH, address(this), sequenceNumber, newNextKeyDigest);
        if (!_isValidSignature({digest: sha256(message), signature: signature, x: newKey.x, y: newKey.y})) {
            revert InvalidRotationSignature();
        }

        _setKeyState({key: newKey, nextKeyDigest: newNextKeyDigest, sequenceNumber: sequenceNumber});
    }

    /// @inheritdoc IP256Account
    function getKeyState() external view override returns (KeyState memory keyState) {
        keyState = _keyState;
    }

    /// @notice Sets the key state and emits it.
    /// @param key The key.
    /// @param nextKeyDigest The digest of the next key.
    /// @param sequenceNumber The number of rotations since the creation of the account.
    function _setKeyState(PublicKey calldata key, bytes32 nextKeyDigest, uint256 sequenceNumber) internal {
        _keyState = KeyState({key: key, nextKeyDigest: nextKeyDigest, sequenceNumber: sequenceNumber});
        // The calls before the event are static calls to the SHA-256 and P-256 precompiles.
        // forge-lint: disable-next-item(reentrancy-events)
        emit KeyStateSet({sequenceNumber: sequenceNumber, key: key, nextKeyDigest: nextKeyDigest});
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

    /// @notice Returns whether the key signed the 32 bytes of a hash: a user operation hash, or an ERC-1271 hash after
    /// the nested EIP-712 steps of ERC-7739.
    /// @param hash The hash.
    /// @param signature The 64 bytes `r ‖ s` of the signature, with low `s`.
    /// @return isValid Whether the key signed `hash`.
    function _rawSignatureValidation(bytes32 hash, bytes calldata signature)
        internal
        view
        override
        returns (bool isValid)
    {
        PublicKey storage key = _keyState.key;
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

    /// @notice Returns the digest of a key: the SHA-256 hash of its 64 bytes `x ‖ y`.
    /// @param key The key.
    /// @return digest The digest.
    function _keyDigest(PublicKey calldata key) internal pure returns (bytes32 digest) {
        digest = sha256(abi.encode(key.x, key.y));
    }
}

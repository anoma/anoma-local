// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

import {Account as OzAccount} from "@openzeppelin-contracts-5.7.0/account/Account.sol";
import {
    ERC7579Utils,
    Mode,
    ModePayload,
    ModeSelector
} from "@openzeppelin-contracts-5.7.0/account/utils/draft-ERC7579Utils.sol";
import {ERC4337Utils} from "@openzeppelin-contracts-5.7.0/account/utils/ERC4337Utils.sol";
import {Execution} from "@openzeppelin-contracts-5.7.0/interfaces/draft-IERC7579.sol";
import {IERC1271} from "@openzeppelin-contracts-5.7.0/interfaces/IERC1271.sol";
import {PackedUserOperation} from "@openzeppelin-contracts-5.7.0/interfaces/IERC4337.sol";
import {Initializable} from "@openzeppelin-contracts-5.7.0/proxy/utils/Initializable.sol";
import {P256} from "@openzeppelin-contracts-5.7.0/utils/cryptography/P256.sol";
import {Test} from "forge-std-1.17.0/src/Test.sol";

import {IP256Account} from "../src/interfaces/IP256Account.sol";
import {P256Account} from "../src/P256Account.sol";
import {P256AccountFactory} from "../src/P256AccountFactory.sol";
import {CallTargetMock} from "./mocks/CallTargetMock.m.sol";

contract P256AccountTest is Test {
    bytes32 internal constant _ROTATION_TYPEHASH = keccak256(
        "Rotation(address account,uint256 sequenceNumber,ExternalIdentity externalIdentity,bytes32 nextKeyDigest)"
        "ExternalIdentity(PublicKey ownerKey,bytes32 nullifierKeyCommitment,GrumpkinPoint discoveryKey,"
        "GrumpkinPoint encryptionKey)GrumpkinPoint(uint256 x,uint256 y)PublicKey(bytes32 x,bytes32 y)"
    );
    bytes32 internal constant _EXTERNAL_IDENTITY_TYPEHASH = keccak256(
        "ExternalIdentity(PublicKey ownerKey,bytes32 nullifierKeyCommitment,GrumpkinPoint discoveryKey,"
        "GrumpkinPoint encryptionKey)GrumpkinPoint(uint256 x,uint256 y)PublicKey(bytes32 x,bytes32 y)"
    );
    bytes32 internal constant _GRUMPKIN_POINT_TYPEHASH = keccak256("GrumpkinPoint(uint256 x,uint256 y)");
    bytes32 internal constant _PUBLIC_KEY_TYPEHASH = keccak256("PublicKey(bytes32 x,bytes32 y)");

    /// @notice The modulus of the BN254 scalar field, which holds the nullifier key commitment and the coordinates of a
    /// Grumpkin point.
    uint256 internal constant _FIELD_MODULUS =
        21888242871839275222246405745257275088548364400416034343698204186575808495617;
    /// @notice The y coordinate of the Grumpkin generator `(1, y)`.
    uint256 internal constant _GRUMPKIN_GENERATOR_Y = 0x2cf135e7506a45d632d270d45f1181294833fc48d823f272c;

    uint256 internal _key;
    uint256 internal _nextKey;
    uint256 internal _nextNextKey;

    P256AccountFactory internal _factory;
    P256Account internal _account;
    address internal _entryPoint;
    CallTargetMock internal _target;

    function setUp() public {
        _key = _privateKey("key");
        _nextKey = _privateKey("next key");
        _nextNextKey = _privateKey("next next key");
        _factory = new P256AccountFactory();
        _account = _createAccount({key: _key, nextKey: _nextKey});
        _entryPoint = address(_account.entryPoint());
        _target = new CallTargetMock();
    }

    function test_initialize_emits_the_first_key_state_with_an_empty_signature() public {
        IP256Account.ExternalIdentity memory externalIdentity = _externalIdentity(_nextKey);
        bytes32 nextKeyDigest = _keyDigest(_nextNextKey);
        vm.expectEmit(_factory.getAddress({externalIdentity: externalIdentity, nextKeyDigest: nextKeyDigest}));
        emit IP256Account.KeyStateSet({
            sequenceNumber: 0, externalIdentity: externalIdentity, nextKeyDigest: nextKeyDigest, signature: ""
        });
        _factory.createAccount({externalIdentity: externalIdentity, nextKeyDigest: nextKeyDigest});
    }

    function test_initialize_reverts_on_an_initialized_account() public {
        vm.expectRevert(Initializable.InvalidInitialization.selector);
        _account.initialize({externalIdentity: _externalIdentity(_nextKey), nextKeyDigest: _keyDigest(_nextNextKey)});
    }

    function test_initialize_reverts_on_the_implementation() public {
        P256Account implementation = P256Account(payable(_factory.IMPLEMENTATION()));
        vm.expectRevert(Initializable.InvalidInitialization.selector);
        implementation.initialize({externalIdentity: _externalIdentity(_key), nextKeyDigest: _keyDigest(_nextKey)});
    }

    function test_initialize_reverts_on_an_owner_key_off_the_curve() public {
        IP256Account.ExternalIdentity memory externalIdentity = _externalIdentity(_key);
        externalIdentity.ownerKey = _keyOffTheCurve();
        vm.expectRevert(
            abi.encodeWithSelector(
                P256Account.InvalidPublicKey.selector, externalIdentity.ownerKey.x, externalIdentity.ownerKey.y
            )
        );
        _factory.createAccount({externalIdentity: externalIdentity, nextKeyDigest: _keyDigest(_nextKey)});
    }

    function test_validateUserOp_returns_success_on_a_signature_by_the_key() public {
        bytes32 userOpHash = keccak256("user operation");
        assertEq(_validateUserOp(userOpHash, _signHash(_key, userOpHash)), ERC4337Utils.SIG_VALIDATION_SUCCESS);
    }

    function test_validateUserOp_returns_failure_on_a_signature_by_another_key() public {
        bytes32 userOpHash = keccak256("user operation");
        assertEq(_validateUserOp(userOpHash, _signHash(_nextKey, userOpHash)), ERC4337Utils.SIG_VALIDATION_FAILED);
    }

    function test_validateUserOp_returns_failure_on_a_signature_with_high_s() public {
        bytes32 userOpHash = keccak256("user operation");
        bytes memory signature = _signHash(_key, userOpHash);
        assertEq(_validateUserOp(userOpHash, signature), ERC4337Utils.SIG_VALIDATION_SUCCESS, "the low s is valid");

        (bytes32 r, bytes32 s) = abi.decode(signature, (bytes32, bytes32));
        bytes memory highS = abi.encodePacked(r, bytes32(P256.N - uint256(s)));
        assertEq(_validateUserOp(userOpHash, highS), ERC4337Utils.SIG_VALIDATION_FAILED);
    }

    function test_validateUserOp_returns_failure_on_a_signature_with_an_appended_byte() public {
        bytes32 userOpHash = keccak256("user operation");
        bytes memory signature = abi.encodePacked(_signHash(_key, userOpHash), bytes1(0));
        assertEq(_validateUserOp(userOpHash, signature), ERC4337Utils.SIG_VALIDATION_FAILED);
    }

    function test_validateUserOp_reverts_on_a_caller_other_than_the_entry_point() public {
        bytes32 userOpHash = keccak256("user operation");
        PackedUserOperation memory userOp = _userOp(_signHash(_key, userOpHash));
        vm.expectRevert(abi.encodeWithSelector(OzAccount.AccountUnauthorized.selector, address(this)));
        _account.validateUserOp({userOp: userOp, userOpHash: userOpHash, missingAccountFunds: 0});
    }

    function test_validateUserOp_pays_the_missing_funds_to_the_entry_point() public {
        uint256 missingAccountFunds = 0.1 ether;
        vm.deal(address(_account), 2 * missingAccountFunds);
        uint256 entryPointBalance = _entryPoint.balance;
        bytes32 userOpHash = keccak256("user operation");
        PackedUserOperation memory userOp = _userOp(_signHash(_key, userOpHash));

        vm.prank(_entryPoint);
        _account.validateUserOp({userOp: userOp, userOpHash: userOpHash, missingAccountFunds: missingAccountFunds});

        assertEq(_entryPoint.balance, entryPointBalance + missingAccountFunds);
        assertEq(address(_account).balance, missingAccountFunds);
    }

    function test_execute_makes_the_calls_in_their_order() public {
        vm.deal(address(_account), 3 wei);
        Execution[] memory calls = new Execution[](2);
        calls[0] = _recordCall({index: 0, value: 1 wei});
        calls[1] = _recordCall({index: 1, value: 2 wei});

        vm.prank(_entryPoint);
        _account.execute({mode: _batchMode(), executionData: ERC7579Utils.encodeBatch(calls)});

        (uint256[] memory indices, uint256[] memory values) = _target.getCalls();
        assertEq(indices.length, 2);
        assertEq(indices[0], 0);
        assertEq(indices[1], 1);
        assertEq(values[0], 1 wei);
        assertEq(values[1], 2 wei);
    }

    function test_execute_reverts_with_the_revert_of_a_call() public {
        Execution[] memory calls = new Execution[](2);
        calls[0] = _recordCall({index: 0, value: 0});
        calls[1] =
            Execution({target: address(_target), value: 0, callData: abi.encodeCall(CallTargetMock.revertWith, (1))});

        vm.prank(_entryPoint);
        vm.expectRevert(abi.encodeWithSelector(CallTargetMock.CallReverted.selector, 1));
        _account.execute({mode: _batchMode(), executionData: ERC7579Utils.encodeBatch(calls)});
    }

    function test_execute_reverts_on_a_caller_other_than_the_entry_point() public {
        Execution[] memory calls = new Execution[](1);
        calls[0] = _recordCall({index: 0, value: 0});
        vm.expectRevert(abi.encodeWithSelector(OzAccount.AccountUnauthorized.selector, address(this)));
        _account.execute({mode: _batchMode(), executionData: ERC7579Utils.encodeBatch(calls)});
    }

    function test_execute_reverts_on_a_call_that_initializes_the_account_again() public {
        Execution[] memory calls = new Execution[](1);
        calls[0] = Execution({
            target: address(_account),
            value: 0,
            callData: abi.encodeCall(
                IP256Account.initialize,
                (_externalIdentity(_privateKey("thief key")), _keyDigest(_privateKey("thief key")))
            )
        });

        vm.prank(_entryPoint);
        vm.expectRevert(Initializable.InvalidInitialization.selector);
        _account.execute({mode: _batchMode(), executionData: ERC7579Utils.encodeBatch(calls)});
    }

    function test_rotate_sets_the_next_key_state() public {
        _rotate({nextKey: _nextKey, newNextKey: _nextNextKey, sequenceNumber: 1});
        _assertKeyState({key: _nextKey, nextKey: _nextNextKey, sequenceNumber: 1});
    }

    function test_rotate_emits_the_next_key_state_with_its_signature() public {
        bytes memory signature = _signRotation({
            signingKey: _nextKey, account: address(_account), sequenceNumber: 1, newNextKey: _nextNextKey
        });
        vm.expectEmit(address(_account));
        emit IP256Account.KeyStateSet({
            sequenceNumber: 1,
            externalIdentity: _externalIdentity(_nextKey),
            nextKeyDigest: _keyDigest(_nextNextKey),
            signature: signature
        });
        _account.rotate({
            newExternalIdentity: _externalIdentity(_nextKey),
            newNextKeyDigest: _keyDigest(_nextNextKey),
            signature: signature
        });
    }

    function test_rotate_reverts_on_each_field_changed_after_the_signature() public {
        bytes memory signature = _signRotation({
            signingKey: _nextKey, account: address(_account), sequenceNumber: 1, newNextKey: _nextNextKey
        });
        for (uint256 field = 0; field < 6; ++field) {
            IP256Account.ExternalIdentity memory externalIdentity = _externalIdentity(_nextKey);
            bytes32 nextKeyDigest = _keyDigest(_nextNextKey);
            if (field == 0) externalIdentity.nullifierKeyCommitment = bytes32(uint256(1));
            if (field == 1) externalIdentity.discoveryKey.x = 2;
            if (field == 2) externalIdentity.discoveryKey.y = 3;
            if (field == 3) externalIdentity.encryptionKey.x = 4;
            if (field == 4) externalIdentity.encryptionKey.y = 5;
            if (field == 5) nextKeyDigest = _keyDigest(_privateKey("thief key"));

            vm.expectRevert(P256Account.InvalidRotationSignature.selector);
            _account.rotate({
                newExternalIdentity: externalIdentity, newNextKeyDigest: nextKeyDigest, signature: signature
            });
        }
    }

    function test_rotate_reverts_on_an_owner_key_off_the_curve() public {
        IP256Account.PublicKey memory keyOffTheCurve = _keyOffTheCurve();
        P256Account account = _createAccountWithDigest({
            key: _key, nextKeyDigest: sha256(abi.encode(keyOffTheCurve.x, keyOffTheCurve.y))
        });
        IP256Account.ExternalIdentity memory externalIdentity = _externalIdentity(_nextKey);
        externalIdentity.ownerKey = keyOffTheCurve;
        vm.expectRevert(
            abi.encodeWithSelector(P256Account.InvalidPublicKey.selector, keyOffTheCurve.x, keyOffTheCurve.y)
        );
        account.rotate({
            newExternalIdentity: externalIdentity, newNextKeyDigest: _keyDigest(_nextNextKey), signature: new bytes(64)
        });
    }

    function test_rotate_moves_the_user_operation_signer_to_the_new_key() public {
        _rotate({nextKey: _nextKey, newNextKey: _nextNextKey, sequenceNumber: 1});

        bytes32 userOpHash = keccak256("user operation");
        assertEq(_validateUserOp(userOpHash, _signHash(_key, userOpHash)), ERC4337Utils.SIG_VALIDATION_FAILED);
        assertEq(_validateUserOp(userOpHash, _signHash(_nextKey, userOpHash)), ERC4337Utils.SIG_VALIDATION_SUCCESS);
    }

    function test_rotate_reverts_on_the_current_key() public {
        bytes memory signature = _signRotation({
            signingKey: _key, account: address(_account), sequenceNumber: 1, newNextKey: _privateKey("thief key")
        });
        vm.expectRevert(
            abi.encodeWithSelector(P256Account.NextKeyMismatch.selector, _keyDigest(_nextKey), _keyDigest(_key))
        );
        _account.rotate({
            newExternalIdentity: _externalIdentity(_key),
            newNextKeyDigest: _keyDigest(_privateKey("thief key")),
            signature: signature
        });
    }

    function test_rotate_reverts_on_a_signature_by_the_current_key() public {
        bytes memory signature =
            _signRotation({signingKey: _key, account: address(_account), sequenceNumber: 1, newNextKey: _nextNextKey});
        vm.expectRevert(P256Account.InvalidRotationSignature.selector);
        _account.rotate({
            newExternalIdentity: _externalIdentity(_nextKey),
            newNextKeyDigest: _keyDigest(_nextNextKey),
            signature: signature
        });
    }

    function test_rotate_reverts_on_a_replay() public {
        bytes memory signature = _rotate({nextKey: _nextKey, newNextKey: _nextNextKey, sequenceNumber: 1});
        vm.expectRevert(
            abi.encodeWithSelector(P256Account.NextKeyMismatch.selector, _keyDigest(_nextNextKey), _keyDigest(_nextKey))
        );
        _account.rotate({
            newExternalIdentity: _externalIdentity(_nextKey),
            newNextKeyDigest: _keyDigest(_nextNextKey),
            signature: signature
        });
    }

    function test_rotate_reverts_on_a_skipped_rotation() public {
        uint256 thirdKey = _privateKey("third key");
        bytes memory signature = _signRotation({
            signingKey: _nextNextKey, account: address(_account), sequenceNumber: 2, newNextKey: thirdKey
        });
        vm.expectRevert(
            abi.encodeWithSelector(P256Account.NextKeyMismatch.selector, _keyDigest(_nextKey), _keyDigest(_nextNextKey))
        );
        _account.rotate({
            newExternalIdentity: _externalIdentity(_nextNextKey),
            newNextKeyDigest: _keyDigest(thirdKey),
            signature: signature
        });
    }

    function test_rotate_reverts_on_a_signature_for_another_sequence_number() public {
        bytes memory signature = _signRotation({
            signingKey: _nextKey, account: address(_account), sequenceNumber: 2, newNextKey: _nextNextKey
        });
        vm.expectRevert(P256Account.InvalidRotationSignature.selector);
        _account.rotate({
            newExternalIdentity: _externalIdentity(_nextKey),
            newNextKeyDigest: _keyDigest(_nextNextKey),
            signature: signature
        });
    }

    function test_rotate_reverts_on_a_signature_for_another_account() public {
        P256Account otherAccount = _createAccount({key: _privateKey("other key"), nextKey: _nextKey});
        bytes memory signature = _signRotation({
            signingKey: _nextKey, account: address(otherAccount), sequenceNumber: 1, newNextKey: _nextNextKey
        });
        vm.expectRevert(P256Account.InvalidRotationSignature.selector);
        _account.rotate({
            newExternalIdentity: _externalIdentity(_nextKey),
            newNextKeyDigest: _keyDigest(_nextNextKey),
            signature: signature
        });
    }

    function test_rotate_applies_the_same_rotation_on_another_chain() public {
        bytes memory signature = _signRotation({
            signingKey: _nextKey, account: address(_account), sequenceNumber: 1, newNextKey: _nextNextKey
        });
        uint256 beforeRotation = vm.snapshotState();
        _account.rotate({
            newExternalIdentity: _externalIdentity(_nextKey),
            newNextKeyDigest: _keyDigest(_nextNextKey),
            signature: signature
        });
        _assertKeyState({key: _nextKey, nextKey: _nextNextKey, sequenceNumber: 1});

        assertTrue(vm.revertToState(beforeRotation));
        vm.chainId(block.chainid + 1);
        _account.rotate({
            newExternalIdentity: _externalIdentity(_nextKey),
            newNextKeyDigest: _keyDigest(_nextNextKey),
            signature: signature
        });
        _assertKeyState({key: _nextKey, nextKey: _nextNextKey, sequenceNumber: 1});
    }

    function test_rotate_reverts_on_the_zero_next_key_digest() public {
        P256Account account = _createAccountWithDigest({key: _key, nextKeyDigest: bytes32(0)});
        bytes memory signature = _signRotation({
            signingKey: _nextKey, account: address(account), sequenceNumber: 1, newNextKey: _nextNextKey
        });
        vm.expectRevert(abi.encodeWithSelector(P256Account.NextKeyMismatch.selector, bytes32(0), _keyDigest(_nextKey)));
        account.rotate({
            newExternalIdentity: _externalIdentity(_nextKey),
            newNextKeyDigest: _keyDigest(_nextNextKey),
            signature: signature
        });
    }

    function testFuzz_validateUserOp_returns_success_only_on_the_signed_hash(
        uint256 key,
        bytes32 userOpHash,
        uint8 flippedBit
    ) public {
        key = bound(key, 1, P256.N - 1);
        P256Account account = _createAccount({key: key, nextKey: _nextKey});
        bytes memory signature = _signHash(key, userOpHash);
        bytes32 otherHash = userOpHash ^ bytes32(uint256(1) << flippedBit);

        vm.startPrank(_entryPoint);
        assertEq(
            account.validateUserOp({userOp: _userOp(signature), userOpHash: userOpHash, missingAccountFunds: 0}),
            ERC4337Utils.SIG_VALIDATION_SUCCESS
        );
        assertEq(
            account.validateUserOp({userOp: _userOp(signature), userOpHash: otherHash, missingAccountFunds: 0}),
            ERC4337Utils.SIG_VALIDATION_FAILED
        );
        vm.stopPrank();
    }

    function testFuzz_rotate_sets_the_key_state_of_each_rotation(uint8 rotationCount) public {
        rotationCount = uint8(bound(rotationCount, 1, 8));
        uint256 nextKey = _nextKey;
        for (uint256 sequenceNumber = 1; sequenceNumber <= rotationCount; ++sequenceNumber) {
            uint256 newNextKey = _privateKey(string(abi.encode("key", sequenceNumber)));
            _rotate({nextKey: nextKey, newNextKey: newNextKey, sequenceNumber: sequenceNumber});
            _assertKeyState({key: nextKey, nextKey: newNextKey, sequenceNumber: sequenceNumber});
            nextKey = newNextKey;
        }
    }

    function test_VERSION_is_2_0_0() public view {
        assertEq(_account.VERSION(), "2.0.0");
    }

    function test_initialize_sets_the_first_key_state() public view {
        _assertKeyState({key: _key, nextKey: _nextKey, sequenceNumber: 0});
    }

    function test_isValidSignature_accepts_a_personal_sign_signature_by_the_key() public view {
        bytes32 hash = keccak256("message");
        assertEq(
            _account.isValidSignature({hash: hash, signature: _signHash(_key, _personalSignHash(hash))}),
            IERC1271.isValidSignature.selector
        );
    }

    function test_isValidSignature_rejects_a_personal_sign_signature_by_another_key() public view {
        bytes32 hash = keccak256("message");
        assertEq(
            _account.isValidSignature({hash: hash, signature: _signHash(_nextKey, _personalSignHash(hash))}),
            bytes4(0xffffffff)
        );
    }

    function test_isValidSignature_rejects_a_signature_of_the_bare_hash() public view {
        bytes32 hash = keccak256("message");
        assertEq(_account.isValidSignature({hash: hash, signature: _signHash(_key, hash)}), bytes4(0xffffffff));
    }

    function _createAccount(uint256 key, uint256 nextKey) internal returns (P256Account account) {
        account = _createAccountWithDigest({key: key, nextKeyDigest: _keyDigest(nextKey)});
    }

    function _createAccountWithDigest(uint256 key, bytes32 nextKeyDigest) internal returns (P256Account account) {
        account = P256Account(
            payable(_factory.createAccount({externalIdentity: _externalIdentity(key), nextKeyDigest: nextKeyDigest}))
        );
    }

    /// @notice Rotates `_account` to `nextKey` and returns the signature of the rotation.
    function _rotate(uint256 nextKey, uint256 newNextKey, uint256 sequenceNumber)
        internal
        returns (bytes memory signature)
    {
        signature = _signRotation({
            signingKey: nextKey, account: address(_account), sequenceNumber: sequenceNumber, newNextKey: newNextKey
        });
        _account.rotate({
            newExternalIdentity: _externalIdentity(nextKey),
            newNextKeyDigest: _keyDigest(newNextKey),
            signature: signature
        });
    }

    function _validateUserOp(bytes32 userOpHash, bytes memory signature) internal returns (uint256 validationData) {
        vm.prank(_entryPoint);
        validationData =
            _account.validateUserOp({userOp: _userOp(signature), userOpHash: userOpHash, missingAccountFunds: 0});
    }

    function _assertKeyState(uint256 key, uint256 nextKey, uint256 sequenceNumber) internal view {
        IP256Account.KeyState memory keyState = _account.getKeyState();
        assertEq(abi.encode(keyState.externalIdentity), abi.encode(_externalIdentity(key)));
        assertEq(keyState.nextKeyDigest, _keyDigest(nextKey));
        assertEq(keyState.sequenceNumber, sequenceNumber);
    }

    /// @notice The hash that the key signs for an ERC-1271 `hash` in the ERC-7739 `PersonalSign` workflow.
    function _personalSignHash(bytes32 hash) internal view returns (bytes32 signedHash) {
        bytes32 domainSeparator = keccak256(
            abi.encode(
                keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"),
                keccak256("P256Account"),
                keccak256("1"),
                block.chainid,
                address(_account)
            )
        );
        bytes32 personalSign = keccak256(abi.encode(keccak256("PersonalSign(bytes prefixed)"), hash));
        signedHash = keccak256(abi.encodePacked("\x19\x01", domainSeparator, personalSign));
    }

    function _userOp(bytes memory signature) internal view returns (PackedUserOperation memory userOp) {
        userOp.sender = address(_account);
        userOp.signature = signature;
    }

    function _recordCall(uint256 index, uint256 value) internal view returns (Execution memory call) {
        call = Execution({
            target: address(_target), value: value, callData: abi.encodeCall(CallTargetMock.record, (index))
        });
    }

    /// @notice Signs the rotation of `account` to the external identity of `signingKey`.
    function _signRotation(uint256 signingKey, address account, uint256 sequenceNumber, uint256 newNextKey)
        internal
        pure
        returns (bytes memory signature)
    {
        signature = _sign(
            signingKey,
            abi.encode(
                _ROTATION_TYPEHASH,
                account,
                sequenceNumber,
                _hashExternalIdentity(_externalIdentity(signingKey)),
                _keyDigest(newNextKey)
            )
        );
    }

    /// @notice The EIP-712 hash of an external identity, written apart from the account.
    function _hashExternalIdentity(IP256Account.ExternalIdentity memory externalIdentity)
        internal
        pure
        returns (bytes32 hash)
    {
        hash = keccak256(
            abi.encode(
                _EXTERNAL_IDENTITY_TYPEHASH,
                keccak256(abi.encode(_PUBLIC_KEY_TYPEHASH, externalIdentity.ownerKey)),
                externalIdentity.nullifierKeyCommitment,
                keccak256(abi.encode(_GRUMPKIN_POINT_TYPEHASH, externalIdentity.discoveryKey)),
                keccak256(abi.encode(_GRUMPKIN_POINT_TYPEHASH, externalIdentity.encryptionKey))
            )
        );
    }

    /// @notice An external identity of an owner key: a nullifier key commitment in the field, the Grumpkin generator
    /// as the discovery key and its negation as the encryption key (data-model.md, External identity).
    function _externalIdentity(uint256 ownerKey)
        internal
        pure
        returns (IP256Account.ExternalIdentity memory externalIdentity)
    {
        externalIdentity = IP256Account.ExternalIdentity({
            ownerKey: _publicKey(ownerKey),
            nullifierKeyCommitment: bytes32(uint256(keccak256(abi.encode("nullifier key", ownerKey))) % _FIELD_MODULUS),
            discoveryKey: IP256Account.GrumpkinPoint({x: 1, y: _GRUMPKIN_GENERATOR_Y}),
            encryptionKey: IP256Account.GrumpkinPoint({x: 1, y: _FIELD_MODULUS - _GRUMPKIN_GENERATOR_Y})
        });
    }

    function _keyOffTheCurve() internal pure returns (IP256Account.PublicKey memory key) {
        key = IP256Account.PublicKey({x: bytes32(uint256(1)), y: bytes32(uint256(1))});
    }

    /// @notice Signs the 32 bytes of a hash, as the account checks user operations and ERC-1271 hashes.
    function _signHash(uint256 privateKey, bytes32 hash) internal pure returns (bytes memory signature) {
        signature = _sign(privateKey, abi.encode(hash));
    }

    /// @notice Signs a message with ECDSA over SHA-256, with low s.
    function _sign(uint256 privateKey, bytes memory message) internal pure returns (bytes memory signature) {
        (bytes32 r, bytes32 s) = vm.signP256(privateKey, sha256(message));
        if (uint256(s) > P256.N / 2) s = bytes32(P256.N - uint256(s));
        signature = abi.encodePacked(r, s);
    }

    function _batchMode() internal pure returns (bytes32 mode) {
        mode = Mode.unwrap(
            ERC7579Utils.encodeMode({
                callType: ERC7579Utils.CALLTYPE_BATCH,
                execType: ERC7579Utils.EXECTYPE_DEFAULT,
                selector: ModeSelector.wrap(0x00000000),
                payload: ModePayload.wrap(0x00)
            })
        );
    }

    function _publicKey(uint256 privateKey) internal pure returns (IP256Account.PublicKey memory key) {
        (uint256 x, uint256 y) = vm.publicKeyP256(privateKey);
        key = IP256Account.PublicKey({x: bytes32(x), y: bytes32(y)});
    }

    function _keyDigest(uint256 privateKey) internal pure returns (bytes32 digest) {
        IP256Account.PublicKey memory key = _publicKey(privateKey);
        digest = sha256(abi.encode(key.x, key.y));
    }

    function _privateKey(string memory seed) internal pure returns (uint256 privateKey) {
        privateKey = uint256(keccak256(bytes(seed))) % (P256.N - 1) + 1;
    }
}

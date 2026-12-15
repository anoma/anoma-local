// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

import {Test} from "forge-std-1.17.0/src/Test.sol";

import {IP256Account} from "../src/interfaces/IP256Account.sol";
import {P256AccountFactory} from "../src/P256AccountFactory.sol";

contract P256AccountFactoryTest is Test {
    /// @notice The modulus of the BN254 scalar field.
    uint256 internal constant _FIELD_MODULUS =
        21888242871839275222246405745257275088548364400416034343698204186575808495617;
    /// @notice The y coordinate of the Grumpkin generator `(1, y)`.
    uint256 internal constant _GRUMPKIN_GENERATOR_Y = 0x2cf135e7506a45d632d270d45f1181294833fc48d823f272c;

    P256AccountFactory internal _factory;
    IP256Account.ExternalIdentity internal _externalIdentity;
    bytes32 internal _nextKeyDigest;

    function setUp() public {
        _factory = new P256AccountFactory();
        (uint256 x, uint256 y) = vm.publicKeyP256(1);
        _externalIdentity = IP256Account.ExternalIdentity({
            ownerKey: IP256Account.PublicKey({x: bytes32(x), y: bytes32(y)}),
            nullifierKeyCommitment: bytes32(uint256(keccak256("nullifier key")) % _FIELD_MODULUS),
            discoveryKey: IP256Account.GrumpkinPoint({x: 1, y: _GRUMPKIN_GENERATOR_Y}),
            encryptionKey: IP256Account.GrumpkinPoint({x: 1, y: _FIELD_MODULUS - _GRUMPKIN_GENERATOR_Y})
        });
        (x, y) = vm.publicKeyP256(2);
        _nextKeyDigest = sha256(abi.encode(x, y));
    }

    function test_createAccount_deploys_the_account_at_getAddress() public {
        address expected = _factory.getAddress({externalIdentity: _externalIdentity, nextKeyDigest: _nextKeyDigest});
        assertEq(expected.code.length, 0, "the account does not exist before its creation");

        address account = _factory.createAccount({externalIdentity: _externalIdentity, nextKeyDigest: _nextKeyDigest});

        assertEq(account, expected);
        IP256Account.KeyState memory keyState = IP256Account(account).getKeyState();
        assertEq(abi.encode(keyState.externalIdentity), abi.encode(_externalIdentity));
        assertEq(keyState.nextKeyDigest, _nextKeyDigest);
    }

    function test_createAccount_deploys_an_eip1167_clone_of_the_implementation() public {
        address account = _factory.createAccount({externalIdentity: _externalIdentity, nextKeyDigest: _nextKeyDigest});
        assertEq(
            account.code,
            abi.encodePacked(hex"363d3d373d3d3d363d73", _factory.IMPLEMENTATION(), hex"5af43d82803e903d91602b57fd5bf3")
        );
    }

    function test_createAccount_returns_the_existing_account() public {
        address account = _factory.createAccount({externalIdentity: _externalIdentity, nextKeyDigest: _nextKeyDigest});
        assertEq(_factory.createAccount({externalIdentity: _externalIdentity, nextKeyDigest: _nextKeyDigest}), account);
    }

    function test_getAddress_binds_each_field_of_the_first_key_event() public view {
        address account = _factory.getAddress({externalIdentity: _externalIdentity, nextKeyDigest: _nextKeyDigest});
        for (uint256 field = 0; field < 8; ++field) {
            IP256Account.ExternalIdentity memory externalIdentity = _externalIdentity;
            bytes32 nextKeyDigest = _nextKeyDigest;
            if (field == 0) externalIdentity.ownerKey.x = ~externalIdentity.ownerKey.x;
            if (field == 1) externalIdentity.ownerKey.y = ~externalIdentity.ownerKey.y;
            if (field == 2) externalIdentity.nullifierKeyCommitment = ~externalIdentity.nullifierKeyCommitment;
            if (field == 3) externalIdentity.discoveryKey.x = 2;
            if (field == 4) externalIdentity.discoveryKey.y = 3;
            if (field == 5) externalIdentity.encryptionKey.x = 4;
            if (field == 6) externalIdentity.encryptionKey.y = 5;
            if (field == 7) nextKeyDigest = ~nextKeyDigest;

            assertNotEq(
                _factory.getAddress({externalIdentity: externalIdentity, nextKeyDigest: nextKeyDigest}),
                account,
                vm.toString(field)
            );
        }
    }
}

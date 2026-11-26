// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

import {Test} from "forge-std-1.17.0/src/Test.sol";

import {IP256Account} from "../src/interfaces/IP256Account.sol";
import {P256AccountFactory} from "../src/P256AccountFactory.sol";

contract P256AccountFactoryTest is Test {
    P256AccountFactory internal _factory;
    IP256Account.PublicKey internal _key;
    bytes32 internal _nextKeyDigest;

    function setUp() public {
        _factory = new P256AccountFactory();
        (uint256 x, uint256 y) = vm.publicKeyP256(1);
        _key = IP256Account.PublicKey({x: bytes32(x), y: bytes32(y)});
        (x, y) = vm.publicKeyP256(2);
        _nextKeyDigest = sha256(abi.encode(x, y));
    }

    function test_createAccount_deploys_the_account_at_getAddress() public {
        address expected = _factory.getAddress({key: _key, nextKeyDigest: _nextKeyDigest});
        assertEq(expected.code.length, 0, "the account does not exist before its creation");

        address account = _factory.createAccount({key: _key, nextKeyDigest: _nextKeyDigest});

        assertEq(account, expected);
        assertEq(IP256Account(account).getKeyState().nextKeyDigest, _nextKeyDigest);
    }

    function test_createAccount_deploys_an_eip1167_clone_of_the_implementation() public {
        address account = _factory.createAccount({key: _key, nextKeyDigest: _nextKeyDigest});
        assertEq(
            account.code,
            abi.encodePacked(hex"363d3d373d3d3d363d73", _factory.IMPLEMENTATION(), hex"5af43d82803e903d91602b57fd5bf3")
        );
    }

    function test_createAccount_returns_the_existing_account() public {
        address account = _factory.createAccount({key: _key, nextKeyDigest: _nextKeyDigest});
        assertEq(_factory.createAccount({key: _key, nextKeyDigest: _nextKeyDigest}), account);
    }

    function test_getAddress_binds_the_next_key_digest() public view {
        assertNotEq(
            _factory.getAddress({key: _key, nextKeyDigest: _nextKeyDigest}),
            _factory.getAddress({key: _key, nextKeyDigest: ~_nextKeyDigest})
        );
    }

    function test_getAddress_binds_the_key() public view {
        IP256Account.PublicKey memory otherKey = IP256Account.PublicKey({x: _key.x, y: ~_key.y});
        assertNotEq(
            _factory.getAddress({key: _key, nextKeyDigest: _nextKeyDigest}),
            _factory.getAddress({key: otherKey, nextKeyDigest: _nextKeyDigest})
        );
    }
}

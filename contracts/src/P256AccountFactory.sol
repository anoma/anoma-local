// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

import {Clones} from "@openzeppelin-contracts-5.7.0/proxy/Clones.sol";

import {IP256Account} from "./interfaces/IP256Account.sol";
import {IP256AccountFactory} from "./interfaces/IP256AccountFactory.sol";
import {P256Account} from "./P256Account.sol";

/// @title P256AccountFactory
/// @author Heueristik, 2026
/// @notice The factory of the P-256 accounts: each account is an EIP-1167 clone of one implementation, at the CREATE2
/// address of its first key event.
/// @custom:security-contact security@anoma.foundation
contract P256AccountFactory is IP256AccountFactory {
    /// @inheritdoc IP256AccountFactory
    address public immutable override IMPLEMENTATION;

    /// @notice Deploys the implementation, so that it has the same address on each chain with the factory at the same
    /// address.
    constructor() {
        IMPLEMENTATION = address(new P256Account());
    }

    /// @inheritdoc IP256AccountFactory
    function createAccount(IP256Account.ExternalIdentity calldata externalIdentity, bytes32 nextKeyDigest)
        external
        override
        returns (address account)
    {
        bytes32 salt = _salt({externalIdentity: externalIdentity, nextKeyDigest: nextKeyDigest});
        account =
            Clones.predictDeterministicAddress({implementation: IMPLEMENTATION, salt: salt, deployer: address(this)});
        if (account.code.length != 0) return account;

        // The clone and its initialization are one call, so no one can initialize the clone with another key state.
        account = Clones.cloneDeterministic({implementation: IMPLEMENTATION, salt: salt});
        P256Account(payable(account)).initialize({externalIdentity: externalIdentity, nextKeyDigest: nextKeyDigest});
    }

    /// @inheritdoc IP256AccountFactory
    function getAddress(IP256Account.ExternalIdentity calldata externalIdentity, bytes32 nextKeyDigest)
        external
        view
        override
        returns (address account)
    {
        account = Clones.predictDeterministicAddress({
            implementation: IMPLEMENTATION,
            salt: _salt({externalIdentity: externalIdentity, nextKeyDigest: nextKeyDigest}),
            deployer: address(this)
        });
    }

    /// @notice Returns the CREATE2 salt of the account of a first key event, which commits to each of its fields.
    /// @param externalIdentity The first external identity.
    /// @param nextKeyDigest The first next-key digest.
    /// @return salt The salt.
    function _salt(IP256Account.ExternalIdentity calldata externalIdentity, bytes32 nextKeyDigest)
        internal
        pure
        returns (bytes32 salt)
    {
        salt = keccak256(abi.encode(externalIdentity, nextKeyDigest));
    }
}

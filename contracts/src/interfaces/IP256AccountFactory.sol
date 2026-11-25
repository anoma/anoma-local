// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

import {IP256Account} from "./IP256Account.sol";

/// @title IP256AccountFactory
/// @author Heueristik, 2026
/// @notice The interface of the factory of the P-256 accounts, which derives the address of an account from its first
/// key state, so that the account has the same address on each chain with the factory at the same address.
/// @custom:security-contact security@anoma.foundation
interface IP256AccountFactory {
    /// @notice Creates the account of a first key state, or returns it if it exists. The EntryPoint calls it with the
    /// `initCode` of the first user operation of the account.
    /// @param key The first key.
    /// @param nextKeyDigest The first next-key digest.
    /// @return account The address of the account.
    function createAccount(IP256Account.PublicKey calldata key, bytes32 nextKeyDigest)
        external
        returns (address account);

    /// @notice Returns the address of the account of a first key state, which exists or not.
    /// @param key The first key.
    /// @param nextKeyDigest The first next-key digest.
    /// @return account The address of the account.
    function getAddress(IP256Account.PublicKey calldata key, bytes32 nextKeyDigest)
        external
        view
        returns (address account);

    // solhint-disable func-name-mixedcase

    /// @notice The implementation that each account clones.
    /// @return implementation The address of the implementation.
    function IMPLEMENTATION() external view returns (address implementation);

    // solhint-enable func-name-mixedcase
}

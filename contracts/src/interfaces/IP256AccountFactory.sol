// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

import {IP256Account} from "./IP256Account.sol";

/// @title IP256AccountFactory
/// @author Heueristik, 2026
/// @notice The interface of the factory of the P-256 accounts, which derives the address of an account from its first
/// key event, so that a sender can check a first key event that is not on chain against the address.
/// @custom:security-contact security@anoma.foundation
interface IP256AccountFactory {
    /// @notice Creates the account of a first key event, or returns it if it exists. The EntryPoint calls it with the
    /// `initCode` of the first user operation of the account.
    /// @param externalIdentity The first external identity.
    /// @param nextKeyDigest The first next-key digest.
    /// @return account The address of the account.
    function createAccount(IP256Account.ExternalIdentity calldata externalIdentity, bytes32 nextKeyDigest)
        external
        returns (address account);

    /// @notice Returns the address of the account of a first key event, which exists or not.
    /// @param externalIdentity The first external identity.
    /// @param nextKeyDigest The first next-key digest.
    /// @return account The address of the account.
    function getAddress(IP256Account.ExternalIdentity calldata externalIdentity, bytes32 nextKeyDigest)
        external
        view
        returns (address account);

    // solhint-disable func-name-mixedcase

    /// @notice The implementation that each account clones.
    /// @return implementation The address of the implementation.
    function IMPLEMENTATION() external view returns (address implementation);

    // solhint-enable func-name-mixedcase
}

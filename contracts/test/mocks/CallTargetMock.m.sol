// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

/// @notice Records the index and the value of each call, so a test can check the order of the calls of an account.
contract CallTargetMock {
    uint256[] internal _indices;
    uint256[] internal _values;

    error CallReverted(uint256 index);

    function record(uint256 index) external payable {
        _indices.push(index);
        _values.push(msg.value);
    }

    function getCalls() external view returns (uint256[] memory indices, uint256[] memory values) {
        indices = _indices;
        values = _values;
    }

    function revertWith(uint256 index) external pure {
        revert CallReverted(index);
    }
}

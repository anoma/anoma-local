// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

import {Test} from "forge-std-1.17.0/src/Test.sol";
import {Poseidon2T4} from "privacy-boost-protocol-62a8140/Poseidon2T4.sol";

import {CommitmentTree} from "../src/CommitmentTree.sol";

contract CommitmentTreeTest is Test, CommitmentTree {
    Belt internal _belt;

    function test_append_of_two_leaves_gives_the_node_hash_of_the_circuits() public {
        bytes32[] memory leaves = new bytes32[](2);
        leaves[0] = bytes32(uint256(1));
        leaves[1] = bytes32(uint256(2));

        // The value of `node_hash(1, 2)` in the Noir library of the circuits.
        assertEq(_append(_belt, leaves), 0x2437d9514d36909ae8e6c80bb839bd22a8ad60d9b31d2ce92392151ec5d2aba9);
    }

    function test_append_of_eleven_leaves_gives_the_root_of_the_rust_library() public {
        bytes32[] memory leaves = new bytes32[](11);
        for (uint256 i = 0; i < leaves.length; ++i) {
            leaves[i] = bytes32(i + 1);
        }

        // The root of `Belt` in the Rust crate `anoma-arm` for the leaves 1 to 11.
        assertEq(_append(_belt, leaves), 0x1c7e6bc56e76a52583ecdd2af6e324a07dc0e4e88806498136a5d800ccafd0a7);
    }

    function test_append_reverts_on_a_leaf_that_is_not_in_the_field() public {
        bytes32[] memory leaves = new bytes32[](1);
        leaves[0] = bytes32(Poseidon2T4.PRIME - 1);
        _append(_belt, leaves);

        leaves[0] = bytes32(Poseidon2T4.PRIME);
        vm.expectRevert(abi.encodeWithSelector(LeafNotInField.selector, leaves[0]));
        _append(_belt, leaves);
    }
}

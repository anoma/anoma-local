// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

import {MerkleMountainBelt} from "merkle-accumulators-0.1.0/contracts/src/MerkleMountainBelt.sol";
import {Poseidon2T4} from "privacy-boost-protocol-62a8140/Poseidon2T4.sol";

/// @title CommitmentTree
/// @author Heueristik, 2026
/// @notice A Merkle Mountain Belt of commitments whose nodes are Poseidon2 hashes over the BN254 scalar field, so that
/// a circuit can prove the membership of a commitment with few constraints.
/// @custom:security-contact security@anoma.foundation
abstract contract CommitmentTree is MerkleMountainBelt {
    /// @notice The first input of each node hash, which separates the node hashes from the other Poseidon2 hashes.
    uint256 internal constant _NODE_DOMAIN = 9;

    /// @notice The append size for which the belt stores the range and belt nodes; other sizes give the same root.
    uint256 internal constant _TYPICAL_APPEND_SIZE = 4;

    /// @notice Thrown if a leaf is not smaller than the BN254 scalar field modulus.
    /// @param leaf The leaf.
    error LeafNotInField(bytes32 leaf);

    /// @notice Hashes two nodes into their parent, as the compliance circuit does.
    /// @param left The left node, below the BN254 scalar field modulus.
    /// @param right The right node, below the BN254 scalar field modulus.
    /// @return parent The Poseidon2 hash of the node domain and both nodes.
    function _hashNodes(bytes32 left, bytes32 right) internal pure override returns (bytes32 parent) {
        parent = bytes32(Poseidon2T4.hash3(_NODE_DOMAIN, uint256(left), uint256(right)));
    }

    /// @notice Reverts with `LeafNotInField` if a leaf is not below the BN254 scalar field modulus.
    /// @param leaf The commitment to append.
    /// @dev The node hash reduces its inputs, so a leaf of the modulus or more would stand for another leaf.
    function _checkLeaf(bytes32 leaf) internal pure override {
        if (uint256(leaf) >= Poseidon2T4.PRIME) revert LeafNotInField(leaf);
    }

    /// @notice Returns the append size for which the belt stores the range and belt nodes.
    /// @return size The typical number of commitments of one append.
    function _typicalAppendSize() internal pure override returns (uint256 size) {
        size = _TYPICAL_APPEND_SIZE;
    }
}

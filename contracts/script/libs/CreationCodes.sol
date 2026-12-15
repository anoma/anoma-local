// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

import {Vm} from "forge-std-1.17.0/src/Vm.sol";

/// @title CreationCodes
/// @author Heueristik, 2026
/// @notice Reads the creation code of a contract that the deploy script deploys from the artifact that
/// `just contracts-build-deploy` writes, and checks it against the hash that `creation-code-hashes.json` records.
/// @custom:security-contact security@anoma.foundation
library CreationCodes {
    /// @notice The artifact of the AnomaVerifier.
    string internal constant _ANOMA_VERIFIER_ARTIFACT = "out-deploy/AnomaVerifier.sol/AnomaVerifier.json";

    /// @notice The artifact of the Groth16 verifier, which gnark names `Verifier`.
    string internal constant _GROTH16_VERIFIER_ARTIFACT = "out-deploy/Groth16Verifier.sol/Verifier.json";

    /// @notice The recorded creation code hashes, which `just contracts-gen-code-hashes` writes.
    string internal constant _HASHES_FILE = "creation-code-hashes.json";

    /// @notice The cheatcode contract that reads the artifacts and the hashes.
    Vm private constant _VM = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));

    /// @notice Thrown if the creation code of an artifact does not have the recorded hash.
    /// @param artifact The artifact path.
    /// @param recordedHash The hash that `creation-code-hashes.json` records.
    /// @param artifactHash The hash of the creation code in the artifact.
    error CreationCodeNotRecorded(string artifact, bytes32 recordedHash, bytes32 artifactHash);

    /// @notice Returns the checked creation code of the AnomaVerifier.
    /// @return code The creation code, without constructor arguments.
    function anomaVerifier() internal view returns (bytes memory code) {
        code = read({artifact: _ANOMA_VERIFIER_ARTIFACT, key: ".AnomaVerifier"});
    }

    /// @notice Returns the checked creation code of the Groth16 verifier.
    /// @return code The creation code, which takes no constructor arguments.
    function groth16Verifier() internal view returns (bytes memory code) {
        code = read({artifact: _GROTH16_VERIFIER_ARTIFACT, key: ".Groth16Verifier"});
    }

    /// @notice Returns the creation code of an artifact, and reverts unless it has the hash recorded under a key.
    /// @param artifact The artifact path, relative to the project root.
    /// @param key The JSON key of the recorded hash.
    /// @return code The creation code, without constructor arguments.
    function read(string memory artifact, string memory key) internal view returns (bytes memory code) {
        code = _VM.getCode(artifact);
        bytes32 artifactHash = keccak256(code);
        // forge-lint: disable-next-line(unsafe-cheatcode) `fs_permissions` allows only reads, and only of the artifacts and the records.
        bytes32 recordedHash = _VM.parseJsonBytes32(_VM.readFile(_HASHES_FILE), key);
        if (artifactHash != recordedHash) {
            revert CreationCodeNotRecorded({artifact: artifact, recordedHash: recordedHash, artifactHash: artifactHash});
        }
    }
}

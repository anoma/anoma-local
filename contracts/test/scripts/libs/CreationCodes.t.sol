// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

import {Test} from "forge-std-1.17.0/src/Test.sol";

import {CreationCodes} from "../../../script/libs/CreationCodes.sol";

contract CreationCodesTest is Test {
    function test_anomaVerifier_returns_the_code_of_the_artifact() public view {
        assertEq(
            CreationCodes.anomaVerifier(),
            vm.getCode(CreationCodes._ANOMA_VERIFIER_ARTIFACT),
            "the AnomaVerifier code is not the code of its artifact"
        );
    }

    function test_groth16Verifier_returns_the_code_of_the_artifact() public view {
        assertEq(
            CreationCodes.groth16Verifier(),
            vm.getCode(CreationCodes._GROTH16_VERIFIER_ARTIFACT),
            "the Groth16 verifier code is not the code of its artifact"
        );
    }

    /// @dev The Groth16 verifier artifact, read against the hash of the AnomaVerifier, is an artifact with other code.
    function test_read_reverts_if_the_artifact_code_does_not_have_the_recorded_hash() public {
        bytes32 artifactHash = keccak256(vm.getCode(CreationCodes._GROTH16_VERIFIER_ARTIFACT));
        bytes32 recordedHash = vm.parseJsonBytes32(vm.readFile(CreationCodes._HASHES_FILE), ".AnomaVerifier");
        assertNotEq(artifactHash, recordedHash, "the Groth16 verifier has the recorded AnomaVerifier code");

        vm.expectRevert(
            abi.encodeWithSelector(
                CreationCodes.CreationCodeNotRecorded.selector,
                CreationCodes._GROTH16_VERIFIER_ARTIFACT,
                recordedHash,
                artifactHash
            )
        );
        CreationCodes.read({artifact: CreationCodes._GROTH16_VERIFIER_ARTIFACT, key: ".AnomaVerifier"});
    }
}

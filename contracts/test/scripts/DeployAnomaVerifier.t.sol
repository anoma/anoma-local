// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

import {Test} from "forge-std-1.17.0/src/Test.sol";

import {DeployAnomaVerifier} from "../../script/DeployAnomaVerifier.s.sol";
import {AnomaVerifier} from "../../src/AnomaVerifier.sol";

contract DeployAnomaVerifierTest is Test {
    DeployAnomaVerifier internal _script;

    function setUp() public {
        _script = new DeployAnomaVerifier();
    }

    function test_run_deploys_the_artifacts_at_the_predicted_addresses() public {
        (address predictedAnomaVerifier, address predictedGroth16Verifier) = _script.predict();

        (address anomaVerifier, address groth16Verifier) = _script.run();

        assertEq(anomaVerifier, predictedAnomaVerifier, "the AnomaVerifier is not at its predicted address");
        assertEq(groth16Verifier, predictedGroth16Verifier, "the Groth16 verifier is not at its predicted address");
        assertEq(
            groth16Verifier.code,
            vm.getDeployedCode(_script.GROTH16_VERIFIER_ARTIFACT()),
            "the Groth16 verifier does not have the code of its artifact"
        );
        assertGt(anomaVerifier.code.length, 0, "the AnomaVerifier has no code");
    }

    function test_run_gives_the_anoma_verifier_the_deployed_groth16_verifier() public {
        (address anomaVerifier, address groth16Verifier) = _script.run();

        assertEq(
            AnomaVerifier(anomaVerifier).GROTH16_VERIFIER(),
            groth16Verifier,
            "the AnomaVerifier calls another Groth16 verifier"
        );
    }

    function test_run_keeps_a_deployed_groth16_verifier() public {
        string memory artifact = _script.GROTH16_VERIFIER_ARTIFACT();
        bytes32 salt = _script.GROTH16_VERIFIER_SALT();
        vm.broadcast();
        address deployed = vm.deployCode(artifact, salt);

        (address anomaVerifier, address groth16Verifier) = _script.run();

        assertEq(groth16Verifier, deployed, "the script does not use the deployed Groth16 verifier");
        assertEq(AnomaVerifier(anomaVerifier).GROTH16_VERIFIER(), deployed, "the AnomaVerifier calls another verifier");
    }

    function test_run_reverts_if_the_anoma_verifier_is_already_deployed() public {
        (address anomaVerifier,) = _script.run();

        vm.expectRevert(
            abi.encodeWithSelector(DeployAnomaVerifier.AnomaVerifierAlreadyDeployed.selector, anomaVerifier)
        );
        _script.run();
    }
}

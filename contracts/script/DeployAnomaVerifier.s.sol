// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.30;

import {Script} from "forge-std-1.17.0/src/Script.sol";

import {CreationCodes} from "./libs/CreationCodes.sol";

/// @title DeployAnomaVerifier
/// @author Heueristik, 2026
/// @notice A script to deploy the Groth16 verifier of the final circuit and the AnomaVerifier that calls it with
/// CREATE2, so that the same artifacts deploy to the same addresses on each chain.
/// @dev The artifacts come from `just contracts-build-deploy`, which compiles each contract with its own imports only,
/// as a source verifier compiles it. `predict` reverts unless their creation code has the hash that
/// `creation-code-hashes.json` records.
/// @custom:security-contact security@anoma.foundation
contract DeployAnomaVerifier is Script {
    /// @notice The CREATE2 salt of the Groth16 verifier.
    bytes32 public constant GROTH16_VERIFIER_SALT = "Groth16Verifier";

    /// @notice The CREATE2 salt of the AnomaVerifier.
    bytes32 public constant ANOMA_VERIFIER_SALT = "AnomaVerifier";

    /// @notice The artifact of the Groth16 verifier, which gnark names `Verifier`.
    string public constant GROTH16_VERIFIER_ARTIFACT = CreationCodes._GROTH16_VERIFIER_ARTIFACT;

    /// @notice The artifact of the AnomaVerifier.
    string public constant ANOMA_VERIFIER_ARTIFACT = CreationCodes._ANOMA_VERIFIER_ARTIFACT;

    /// @notice Thrown if the AnomaVerifier of these artifacts is already deployed.
    /// @param anomaVerifier The deployed AnomaVerifier.
    error AnomaVerifierAlreadyDeployed(address anomaVerifier);

    /// @notice Thrown if a contract is not deployed at its predicted address.
    /// @param predicted The predicted address.
    /// @param deployed The address of the deployed contract.
    error NotAtPredictedAddress(address predicted, address deployed);

    /// @notice Deploys the Groth16 verifier, unless it is deployed already, and the AnomaVerifier that calls it.
    /// @return anomaVerifier The AnomaVerifier, which executes the transactions.
    /// @return groth16Verifier The Groth16 verifier that the AnomaVerifier calls.
    function run() public returns (address anomaVerifier, address groth16Verifier) {
        (anomaVerifier, groth16Verifier) = predict();
        if (anomaVerifier.code.length != 0) revert AnomaVerifierAlreadyDeployed({anomaVerifier: anomaVerifier});

        address deployedGroth16Verifier = groth16Verifier;
        vm.startBroadcast();
        if (groth16Verifier.code.length == 0) {
            deployedGroth16Verifier = vm.deployCode(GROTH16_VERIFIER_ARTIFACT, GROTH16_VERIFIER_SALT);
        }
        address deployedAnomaVerifier =
            vm.deployCode(ANOMA_VERIFIER_ARTIFACT, abi.encode(groth16Verifier), ANOMA_VERIFIER_SALT);
        vm.stopBroadcast();

        // Forge deploys from the sender if it cannot load the CREATE2 factory from the RPC; the revert sends nothing.
        if (deployedGroth16Verifier != groth16Verifier) {
            revert NotAtPredictedAddress({predicted: groth16Verifier, deployed: deployedGroth16Verifier});
        }
        if (deployedAnomaVerifier != anomaVerifier) {
            revert NotAtPredictedAddress({predicted: anomaVerifier, deployed: deployedAnomaVerifier});
        }
    }

    /// @notice Predicts the addresses to which `run` deploys the contracts of these artifacts.
    /// @return anomaVerifier The predicted AnomaVerifier.
    /// @return groth16Verifier The predicted Groth16 verifier, to which the AnomaVerifier commits.
    function predict() public view returns (address anomaVerifier, address groth16Verifier) {
        groth16Verifier = vm.computeCreate2Address({
            salt: GROTH16_VERIFIER_SALT, initCodeHash: keccak256(CreationCodes.groth16Verifier())
        });
        bytes memory initCode = abi.encodePacked(CreationCodes.anomaVerifier(), abi.encode(groth16Verifier));
        anomaVerifier = vm.computeCreate2Address({salt: ANOMA_VERIFIER_SALT, initCodeHash: keccak256(initCode)});
    }
}

//! The deployments by chain ID and the deployment file of version 1 (contracts/formats.md, Deployment file).

use alloy::primitives::address;
use anoma_bindings::deployments::{
    Deployment, DeploymentFile, DeploymentFileError, Deployments, HomeDeployment,
};
use anyhow::{Context, Result, ensure};

/// A deployment file with a home chain and another settlement chain.
const FILE: &str = r#"{
  "version": 1,
  "homeChain": {
    "chainId": 31337,
    "factory": "0x5615dEB798BB3E4dFa0139dFa1b3D433Cc23b72f",
    "implementation": "0x104fBc016F4bb334D775a19E8A6510109AC63E00"
  },
  "settlementChain": {
    "chainId": 31338,
    "verifier": "0x00000000000000000000000000000000000000a1",
    "deploymentBlock": 12
  }
}"#;

#[test]
fn a_deployment_file_gives_the_deployments_of_its_chains() -> Result<()> {
    let deployments = Deployments::known().with_file(&DeploymentFile::from_json(FILE)?);
    ensure!(
        deployments.home(31337)
            == Some(HomeDeployment {
                chain_id: 31337,
                factory: address!("5615dEB798BB3E4dFa0139dFa1b3D433Cc23b72f"),
                implementation: address!("104fBc016F4bb334D775a19E8A6510109AC63E00"),
            })
    );
    ensure!(
        deployments.settlement(31338)
            == Some(Deployment {
                verifier: anoma_arm::digest::Deployment {
                    chain_id: 31338,
                    verifier: address!("00000000000000000000000000000000000000a1").into_array(),
                },
                deployment_block: 12,
            })
    );
    Ok(())
}

#[test]
fn an_unknown_chain_id_gives_no_deployment() -> Result<()> {
    let with_file = Deployments::known().with_file(&DeploymentFile::from_json(FILE)?);
    for (name, deployments) in [
        ("known", Deployments::known()),
        ("with the file", with_file),
    ] {
        // No contract is deployed on Ethereum mainnet yet, so the map has no entry for it.
        for chain_id in [1, 11_155_111] {
            ensure!(
                deployments.home(chain_id).is_none(),
                "{name}: {chain_id} has a home deployment"
            );
            ensure!(
                deployments.settlement(chain_id).is_none(),
                "{name}: {chain_id} has a settlement deployment"
            );
        }
        ensure!(
            deployments.home(31338).is_none() && deployments.settlement(31337).is_none(),
            "{name}: a chain has the deployment of the other role"
        );
    }
    Ok(())
}

#[test]
fn a_deployment_file_of_another_version_is_an_error() -> Result<()> {
    // A file of another version can have other fields, so the version is the only error.
    for (version, expected) in [
        ("0", Some(0)),
        ("2", Some(2)),
        ("\"1\"", None),
        ("-1", None),
    ] {
        let json = FILE.replace(
            "\"version\": 1",
            &format!("\"version\": {version}, \"other\": 0"),
        );
        let result = DeploymentFile::from_json(&json);
        let matches = match expected {
            Some(expected) => {
                matches!(result, Err(DeploymentFileError::UnknownVersion(version)) if version == expected)
            }
            None => {
                matches!(&result, Err(DeploymentFileError::InvalidField(field)) if field == "version")
            }
        };
        ensure!(matches, "{version}: {result:?}");
    }
    Ok(())
}

#[test]
fn a_deployment_file_with_a_missing_field_is_an_error_that_names_it() -> Result<()> {
    let fields = [
        ("version", "  \"version\": 1,\n"),
        ("homeChain.chainId", "    \"chainId\": 31337,\n"),
        (
            "homeChain.factory",
            "    \"factory\": \"0x5615dEB798BB3E4dFa0139dFa1b3D433Cc23b72f\",\n",
        ),
        (
            "settlementChain.deploymentBlock",
            ",\n    \"deploymentBlock\": 12",
        ),
    ];
    for (field, text) in fields {
        ensure!(FILE.contains(text), "{field}: the file has no {text:?}");
        let result = DeploymentFile::from_json(&FILE.replace(text, ""));
        ensure!(
            matches!(&result, Err(DeploymentFileError::MissingField(name)) if name == field),
            "{field}: {result:?}"
        );
    }
    let without_home = r#"{ "version": 1, "settlementChain": { "chainId": 1, "verifier": "0x00000000000000000000000000000000000000a1", "deploymentBlock": 0 } }"#;
    let result = DeploymentFile::from_json(without_home);
    ensure!(
        matches!(&result, Err(DeploymentFileError::MissingField(name)) if name == "homeChain"),
        "homeChain: {result:?}"
    );
    Ok(())
}

#[test]
fn a_deployment_file_with_an_unknown_field_is_an_error_that_names_it() -> Result<()> {
    let cases = [
        (
            "other",
            FILE.replace("\"version\": 1,", "\"version\": 1, \"other\": 0,"),
        ),
        (
            "homeChain.other",
            FILE.replace("\"chainId\": 31337,", "\"chainId\": 31337, \"other\": 0,"),
        ),
        (
            "settlementChain.other",
            FILE.replace(
                "\"deploymentBlock\": 12",
                "\"deploymentBlock\": 12, \"other\": 0",
            ),
        ),
    ];
    for (field, json) in cases {
        let result = DeploymentFile::from_json(&json);
        ensure!(
            matches!(&result, Err(DeploymentFileError::UnknownField(name)) if name == field),
            "{field}: {result:?}"
        );
    }
    Ok(())
}

#[test]
fn a_deployment_file_with_an_invalid_field_is_an_error_that_names_it() -> Result<()> {
    let factory = "\"0x5615dEB798BB3E4dFa0139dFa1b3D433Cc23b72f\"";
    let cases = [
        (
            "homeChain.factory",
            factory,
            "\"5615dEB798BB3E4dFa0139dFa1b3D433Cc23b72f\"",
        ),
        (
            "homeChain.factory",
            factory,
            "\"0x0x5615dEB798BB3E4dFa0139dFa1b3D433Cc23\"",
        ),
        (
            "homeChain.factory",
            factory,
            "\"0x5615dEB798BB3E4dFa0139dFa1b3D433Cc23b7\"",
        ),
        (
            "homeChain.factory",
            factory,
            "\"0x5615dEB798BB3E4dFa0139dFa1b3D433Cc23b72g\"",
        ),
        (
            "homeChain.chainId",
            "\"chainId\": 31337",
            "\"chainId\": \"31337\"",
        ),
        (
            "settlementChain.deploymentBlock",
            "\"deploymentBlock\": 12",
            "\"deploymentBlock\": -12",
        ),
    ];
    for (field, valid, invalid) in cases {
        ensure!(FILE.contains(valid), "{field}: the file has no {valid}");
        let result = DeploymentFile::from_json(&FILE.replacen(valid, invalid, 1));
        ensure!(
            matches!(&result, Err(DeploymentFileError::InvalidField(name)) if name == field),
            "{field} {invalid}: {result:?}"
        );
    }
    let home_not_an_object = r#"{ "version": 1, "homeChain": 0, "settlementChain": { "chainId": 1, "verifier": "0x00000000000000000000000000000000000000a1", "deploymentBlock": 0 } }"#;
    let result = DeploymentFile::from_json(home_not_an_object);
    ensure!(
        matches!(&result, Err(DeploymentFileError::InvalidField(name)) if name == "homeChain"),
        "{result:?}"
    );
    Ok(())
}

#[test]
fn a_deployment_file_that_is_not_a_json_object_is_an_error() -> Result<()> {
    for (name, json) in [("not JSON", "version: 1"), ("array", "[1]")] {
        let result = DeploymentFile::from_json(json);
        ensure!(
            matches!(
                result,
                Err(DeploymentFileError::NotJson(_) | DeploymentFileError::NotAnObject)
            ),
            "{name}: {result:?}"
        );
    }
    Ok(())
}

#[test]
fn read_parses_a_file_and_names_a_path_that_it_cannot_read() -> Result<()> {
    let directory = tempfile::tempdir().context("create a directory")?;
    let path = directory.path().join("deployment.json");
    std::fs::write(&path, FILE).context("write the deployment file")?;
    ensure!(DeploymentFile::read(&path)? == DeploymentFile::from_json(FILE)?);

    let missing = directory.path().join("missing.json");
    let error = DeploymentFile::read(&missing)
        .err()
        .context("read a missing file")?;
    ensure!(
        error.to_string().contains(&missing.display().to_string()),
        "{error}"
    );
    Ok(())
}

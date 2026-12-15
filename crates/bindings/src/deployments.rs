//! The deployments of the contracts by chain ID, and the deployment file that names the contracts of a chain that the
//! map does not know, such as a test chain (contracts/formats.md, Deployment file).

use std::path::{Path, PathBuf};

use alloy::primitives::Address;
use serde_json::{Map, Value};

/// The contracts of the home chain, which holds the key events of each identity (D14).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HomeDeployment {
    pub chain_id: u64,
    pub factory: Address,
    pub implementation: Address,
}

/// The AnomaVerifier of a settlement chain, and the block of its deployment, where the chain reader starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deployment {
    pub verifier: anoma_arm::digest::Deployment,
    pub deployment_block: u64,
}

/// The home deployments of the public chains. A chain has no entry until the contracts are deployed on it.
const HOME_DEPLOYMENTS: &[HomeDeployment] = &[];

/// The settlement deployments of the public chains. A chain has no entry until the AnomaVerifier is deployed on it.
const DEPLOYMENTS: &[Deployment] = &[];

/// The deployments by chain ID: the map of the public chains, and the deployments of a deployment file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deployments {
    homes: Vec<HomeDeployment>,
    settlements: Vec<Deployment>,
}

impl Deployments {
    /// The deployments of the public chains.
    pub fn known() -> Self {
        Self {
            homes: HOME_DEPLOYMENTS.to_vec(),
            settlements: DEPLOYMENTS.to_vec(),
        }
    }

    /// Adds the deployments of a deployment file. They take precedence over the map for their chains.
    pub fn with_file(mut self, file: &DeploymentFile) -> Self {
        self.homes.insert(0, file.home);
        self.settlements.insert(0, file.settlement);
        self
    }

    /// The contracts of the home chain with the chain ID, if they are deployed.
    pub fn home(&self, chain_id: u64) -> Option<HomeDeployment> {
        self.homes
            .iter()
            .find(|home| home.chain_id == chain_id)
            .copied()
    }

    /// The AnomaVerifier of the settlement chain with the chain ID, if it is deployed.
    pub fn settlement(&self, chain_id: u64) -> Option<Deployment> {
        self.settlements
            .iter()
            .find(|deployment| deployment.verifier.chain_id == chain_id)
            .copied()
    }
}

/// The errors of a deployment file. Each error of a field names its path, such as `homeChain.factory`.
#[derive(Debug, thiserror::Error)]
pub enum DeploymentFileError {
    /// The file cannot be read.
    #[error("cannot read the deployment file {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// The file is not JSON.
    #[error("the deployment file is not JSON")]
    NotJson(#[source] serde_json::Error),
    /// The JSON of the file is not an object.
    #[error("the deployment file is not a JSON object")]
    NotAnObject,
    /// The file has a version other than 1.
    #[error("the deployment file has the version {0}, and only version 1 is known")]
    UnknownVersion(u64),
    /// A field is missing.
    #[error("the deployment file has no field {0}")]
    MissingField(String),
    /// A field is not a field of version 1.
    #[error("the deployment file has the unknown field {0}")]
    UnknownField(String),
    /// The value of a field does not have the type of the field.
    #[error("the field {0} of the deployment file is not valid")]
    InvalidField(String),
}

/// The contracts of the home chain and of one settlement chain, from a deployment file of version 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeploymentFile {
    pub home: HomeDeployment,
    pub settlement: Deployment,
}

impl DeploymentFile {
    /// Reads a deployment file.
    pub fn read(path: &Path) -> Result<Self, DeploymentFileError> {
        let json = std::fs::read_to_string(path).map_err(|source| DeploymentFileError::Read {
            path: path.to_owned(),
            source,
        })?;
        Self::from_json(&json)
    }

    /// Parses the JSON of a deployment file. The version comes first, so that a file of another version gives
    /// `UnknownVersion` and not an error of its fields.
    pub fn from_json(json: &str) -> Result<Self, DeploymentFileError> {
        let file: Value = serde_json::from_str(json).map_err(DeploymentFileError::NotJson)?;
        let file = file.as_object().ok_or(DeploymentFileError::NotAnObject)?;
        let version = number(file, "", "version")?;
        if version != 1 {
            return Err(DeploymentFileError::UnknownVersion(version));
        }
        let file = object(file, "", &["version", "homeChain", "settlementChain"])?;

        let home = object(
            object_field(file, "", "homeChain")?,
            "homeChain",
            &["chainId", "factory", "implementation"],
        )?;
        let settlement = object(
            object_field(file, "", "settlementChain")?,
            "settlementChain",
            &["chainId", "verifier", "deploymentBlock"],
        )?;
        Ok(Self {
            home: HomeDeployment {
                chain_id: number(home, "homeChain", "chainId")?,
                factory: address(home, "homeChain", "factory")?,
                implementation: address(home, "homeChain", "implementation")?,
            },
            settlement: Deployment {
                verifier: anoma_arm::digest::Deployment {
                    chain_id: number(settlement, "settlementChain", "chainId")?,
                    verifier: address(settlement, "settlementChain", "verifier")?.into_array(),
                },
                deployment_block: number(settlement, "settlementChain", "deploymentBlock")?,
            },
        })
    }
}

/// An object of a deployment file, if it has no field outside `fields`.
fn object<'a>(
    object: &'a Map<String, Value>,
    path: &str,
    fields: &[&str],
) -> Result<&'a Map<String, Value>, DeploymentFileError> {
    match object.keys().find(|key| !fields.contains(&key.as_str())) {
        Some(key) => Err(DeploymentFileError::UnknownField(join(path, key))),
        None => Ok(object),
    }
}

/// A field of an object.
fn field<'a>(
    object: &'a Map<String, Value>,
    path: &str,
    name: &str,
) -> Result<&'a Value, DeploymentFileError> {
    object
        .get(name)
        .ok_or_else(|| DeploymentFileError::MissingField(join(path, name)))
}

/// A field that is an object.
fn object_field<'a>(
    object: &'a Map<String, Value>,
    path: &str,
    name: &str,
) -> Result<&'a Map<String, Value>, DeploymentFileError> {
    field(object, path, name)?
        .as_object()
        .ok_or_else(|| DeploymentFileError::InvalidField(join(path, name)))
}

/// A field that is a number from 0 to `u64::MAX`.
fn number(object: &Map<String, Value>, path: &str, name: &str) -> Result<u64, DeploymentFileError> {
    field(object, path, name)?
        .as_u64()
        .ok_or_else(|| DeploymentFileError::InvalidField(join(path, name)))
}

/// A field that is an address: a hexadecimal string of 20 bytes with the prefix `0x`.
fn address(
    object: &Map<String, Value>,
    path: &str,
    name: &str,
) -> Result<Address, DeploymentFileError> {
    field(object, path, name)?
        .as_str()
        .and_then(|text| text.strip_prefix("0x"))
        .filter(|digits| digits.len() == 40 && digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .and_then(|digits| digits.parse().ok())
        .ok_or_else(|| DeploymentFileError::InvalidField(join(path, name)))
}

/// The path of a field in an object at `path`.
fn join(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_owned()
    } else {
        format!("{path}.{name}")
    }
}

//! Runs anvil with the contracts until SIGINT or SIGTERM, for the manual walk-through on anvil: `local_chain <wrap keys
//! directory> <deployment file> [<port>]`, by default on port 8545. It deploys the AnomaVerifier with the Groth16
//! verifier of the wrap keys, which it makes with the single-party setup if the directory has none, and the
//! P256AccountFactory. Then it writes the deployment file of the chain as the home chain and the settlement chain, and
//! prints the RPC URL and the directory of the keys of the root circuit, which `anoma-solver --wrap-keys` takes. Anvil mines a block every `BLOCK_TIME` seconds, so that a solver service on the chain runs its
//! rounds. The single-party setup can make false proofs, so this chain is for tests only.

use std::path::PathBuf;

use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
use anoma_integration_test::fixtures;
use anyhow::{Context, bail};
use tempfile::TempDir;

/// The port of the walk-through in `specs/002-intent-infrastructure/quickstart.md`.
const PORT: u16 = 8545;

/// The seconds between two blocks, and so the longest wait for the next round of a solver service.
const BLOCK_TIME: u64 = 2;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (keys, deployment_file, port) = match arguments.as_slice() {
        [keys, file] => (keys, file, PORT),
        [keys, file, port] => (
            keys,
            file,
            port.parse().context("the port is a number up to 65535")?,
        ),
        _ => bail!("usage: local_chain <wrap keys directory> <deployment file> [<port>]"),
    };
    let wrapper = fixtures::groth16_wrapper(&PathBuf::from(keys))?;
    let work = TempDir::new()?;
    let chain =
        Chain::deploy_on_port(&wrapper.keys, work.path(), ANVIL_CHAIN_ID, port, BLOCK_TIME).await?;
    let deployment = serde_json::json!({
        "version": 1,
        "homeChain": {
            "chainId": chain.home.chain_id,
            "factory": chain.home.factory.to_string(),
            "implementation": chain.home.implementation.to_string(),
        },
        "settlementChain": {
            "chainId": chain.deployment.chain_id,
            "verifier": chain.verifier.address().to_string(),
            "deploymentBlock": 0,
        },
    });
    std::fs::write(deployment_file, serde_json::to_string_pretty(&deployment)?)
        .with_context(|| format!("write the deployment file {deployment_file}"))?;
    println!("{}", chain.http_url());
    println!("{}", wrapper.keys.directory().display());
    // The chain stops anvil when it drops, so the process waits for a signal and returns.
    stop_signal().await?;
    drop(chain);
    Ok(())
}

/// Waits for SIGINT or SIGTERM.
async fn stop_signal() -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = signal(SignalKind::terminate())?;
        tokio::select! {
            result = tokio::signal::ctrl_c() => result,
            _ = terminate.recv() => Ok(()),
        }
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c().await
    }
}

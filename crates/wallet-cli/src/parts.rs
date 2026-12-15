//! The parts of the wallet that the options give: the readers of the RPCs, the intent pool and the prover. A part that
//! an option does not give fails only when a command uses it, with an error that names the option. So `identity new`
//! works with a deployment file and no RPC.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use alloy::providers::{DynProvider, Provider, ProviderBuilder};
use anoma_arm::Fr;
use anoma_arm::field::from_bytes;
use anoma_bindings::deployments::{Deployment, HomeDeployment};
use anoma_discovery::{DiscoveryPublicKeys, GrumpkinPublicKeys, GrumpkinSecretKeys};
use anoma_intent_pool::{IntentPool, PooledSubmission, Receipt, SolverAnnouncement, Submission};
use anoma_nostr_intent_pool::NostrIntentPool;
use anoma_prover::circuit_prover::{
    CircuitError, CircuitInputs, CircuitProver, Proof, Target, VerificationKey,
};
use anoma_prover::cli_prover::CliProver;
use anoma_wallet::chain::{
    ChainCursor, ChainReader, ChainUpdate, ReadError, RpcChainReader, RpcReadError,
};
use anoma_wallet::identity::{Identifier, SignedKeyEvent};
use anoma_wallet::resolver::{KeyStateReader, RpcKeyStateReader};
use anoma_wallet::store::SqlCipherStore;
use anoma_wallet::{SharedProver, Wallet, WalletParts};

use crate::{CliError, GlobalOptions};

/// The wallet of the command.
pub type CliWallet = Wallet<SqlCipherStore, CliKeyStates, CliChain, CliPool>;

/// The number of hexadecimal digits of `--solver`: four field elements.
const SOLVER_DIGITS: usize = 4 * 64;

/// The error of a part of the wallet.
#[derive(Debug, thiserror::Error)]
pub enum PartError {
    #[error(transparent)]
    Rpc(#[from] RpcReadError),
    #[error(transparent)]
    Pool(#[from] anoma_nostr_intent_pool::Error),
    /// The command uses a part that the options do not give.
    #[error("the command needs {0}")]
    Missing(&'static str),
}

/// The reader of the home chain: the RPC, or none, which knows only the chain ID of the home deployment.
pub enum CliKeyStates {
    Rpc(RpcKeyStateReader),
    Offline { chain_id: u64, option: &'static str },
}

impl KeyStateReader for CliKeyStates {
    type Error = PartError;

    async fn chain_id(&self) -> Result<u64, PartError> {
        match self {
            Self::Rpc(reader) => Ok(reader.chain_id().await?),
            Self::Offline { chain_id, .. } => Ok(*chain_id),
        }
    }

    async fn key_events(&self, identifier: Identifier) -> Result<Vec<SignedKeyEvent>, PartError> {
        match self {
            Self::Rpc(reader) => Ok(reader.key_events(identifier).await?),
            Self::Offline { option, .. } => Err(PartError::Missing(option)),
        }
    }
}

/// The reader of the settlement chain: the RPC, or none, which knows only the chain ID of the deployment.
pub enum CliChain {
    Rpc(RpcChainReader),
    Offline { chain_id: u64 },
}

impl ChainReader for CliChain {
    type Error = PartError;

    async fn chain_id(&self) -> Result<u64, PartError> {
        match self {
            Self::Rpc(reader) => Ok(reader.chain_id().await?),
            Self::Offline { chain_id } => Ok(*chain_id),
        }
    }

    async fn read(&self, cursor: ChainCursor) -> Result<ChainUpdate, ReadError<PartError>> {
        match self {
            Self::Rpc(reader) => reader.read(cursor).await.map_err(|error| match error {
                ReadError::Reorged => ReadError::Reorged,
                ReadError::Reader(error) => ReadError::Reader(error.into()),
            }),
            Self::Offline { .. } => Err(ReadError::Reader(PartError::Missing("--rpc-url"))),
        }
    }
}

/// The intent pool on the Nostr relays, or none.
pub enum CliPool {
    Nostr(Box<NostrIntentPool>),
    None,
}

type PoolId = <NostrIntentPool as IntentPool>::SubmissionId;

impl IntentPool for CliPool {
    type SubmissionId = PoolId;
    type Error = PartError;

    fn lifetime(&self) -> Duration {
        match self {
            Self::Nostr(pool) => pool.lifetime(),
            Self::None => Duration::ZERO,
        }
    }

    fn id_to_bytes(id: &PoolId) -> Vec<u8> {
        NostrIntentPool::id_to_bytes(id)
    }

    fn id_from_bytes(bytes: &[u8]) -> Option<PoolId> {
        NostrIntentPool::id_from_bytes(bytes)
    }

    async fn submit(&mut self, submission: &Submission) -> Result<Receipt<PoolId>, PartError> {
        match self {
            Self::Nostr(pool) => Ok(pool.submit(submission).await?),
            Self::None => Err(PartError::Missing("--pool-relay")),
        }
    }

    async fn submissions(&self) -> Result<Vec<PooledSubmission<PoolId>>, PartError> {
        match self {
            Self::Nostr(pool) => Ok(pool.submissions().await?),
            Self::None => Ok(Vec::new()),
        }
    }

    async fn withdraw(&mut self, receipt: &Receipt<PoolId>) -> Result<(), PartError> {
        match self {
            Self::Nostr(pool) => Ok(pool.withdraw(receipt).await?),
            Self::None => Ok(()),
        }
    }

    async fn announce(&mut self, announcement: &SolverAnnouncement) -> Result<(), PartError> {
        match self {
            Self::Nostr(pool) => Ok(pool.announce(announcement).await?),
            Self::None => Err(PartError::Missing("--pool-relay")),
        }
    }

    async fn announcements(&self) -> Result<Vec<SolverAnnouncement>, PartError> {
        match self {
            Self::Nostr(pool) => Ok(pool.announcements().await?),
            Self::None => Ok(Vec::new()),
        }
    }
}

/// The prover of a command that proves nothing: each proof fails with an error that names the missing option.
struct NoProver {
    option: &'static str,
}

impl NoProver {
    fn error(&self, circuit: &str) -> CircuitError {
        CircuitError::Failed {
            circuit: circuit.to_owned(),
            source: format!("the command needs {}", self.option).into(),
        }
    }
}

impl CircuitProver for NoProver {
    fn verification_key(&self, circuit: &str) -> Result<VerificationKey, CircuitError> {
        Err(self.error(circuit))
    }

    fn prove(&self, circuit: &str, _: &CircuitInputs, _: Target) -> Result<Proof, CircuitError> {
        Err(self.error(circuit))
    }

    fn verify(
        &self,
        circuit: &str,
        _: &VerificationKey,
        _: &[Fr],
        _: &[Fr],
        _: Target,
    ) -> Result<(), CircuitError> {
        Err(self.error(circuit))
    }
}

/// What a command uses of the options.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Use {
    /// The command sends no partial transaction: it connects to no relay.
    Local,
    /// The command sends a partial transaction: it needs the pool and the solver.
    Send,
    /// The command sends the moves that it finds only if each option of a command that sends is given. Else it proves
    /// nothing and connects to no relay.
    SendIfGiven,
}

/// Fails if an option of a command that sends a partial transaction is missing.
pub fn require_sending(global: &GlobalOptions) -> Result<(), PartError> {
    if global.pool_relay.is_empty() {
        return Err(PartError::Missing("--pool-relay"));
    }
    if global.pool_blossom.is_none() {
        return Err(PartError::Missing("--pool-blossom"));
    }
    if global.pool_lifetime.is_none() {
        return Err(PartError::Missing("--pool-lifetime"));
    }
    if global.solver.is_none() {
        return Err(PartError::Missing("--solver"));
    }
    if global.circuits.is_none() {
        return Err(PartError::Missing("--circuits"));
    }
    Ok(())
}

/// The parts of the wallet for the deployments.
pub async fn wallet_parts(
    global: &GlobalOptions,
    home: HomeDeployment,
    deployment: Deployment,
    store_directory: &Path,
    use_: Use,
) -> Result<WalletParts<CliKeyStates, CliChain, CliPool>, CliError> {
    let sending = match use_ {
        Use::Local => Ok(false),
        Use::Send => require_sending(global).map(|()| true),
        Use::SendIfGiven => Ok(require_sending(global).is_ok()),
    }?;
    let settlement_provider = match &global.rpc_url {
        Some(url) => Some(provider(url).await?),
        None => None,
    };
    let chain = match &settlement_provider {
        Some(provider) => CliChain::Rpc(RpcChainReader::new(
            provider.clone(),
            deployment.verifier.verifier.into(),
            global.block_range,
        )),
        None => CliChain::Offline {
            chain_id: deployment.verifier.chain_id,
        },
    };
    let home_provider = match (&global.home_rpc_url, &settlement_provider) {
        (Some(url), _) => Some(provider(url).await?),
        // The settlement chain is the home chain.
        (None, Some(provider)) if home.chain_id == deployment.verifier.chain_id => {
            Some(provider.clone())
        }
        (None, _) => None,
    };
    let key_states = match home_provider {
        // The factory has no deployment block in the deployment file, so the reader starts at block 0.
        Some(provider) => {
            CliKeyStates::Rpc(RpcKeyStateReader::new(provider, 0, global.block_range))
        }
        None => CliKeyStates::Offline {
            chain_id: home.chain_id,
            option: if global.rpc_url.is_some() {
                "--home-rpc-url"
            } else {
                "--rpc-url"
            },
        },
    };
    let pool = match (sending, &global.pool_blossom, global.pool_lifetime) {
        (true, Some(blossom), Some(lifetime)) => {
            let relays = global
                .pool_relay
                .iter()
                .map(|relay| {
                    relay
                        .parse()
                        .map_err(|error| format!("the relay {relay} is not a URL: {error}"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            CliPool::Nostr(Box::new(
                NostrIntentPool::connect(&relays, blossom.clone(), Duration::from_secs(lifetime))
                    .await?,
            ))
        }
        _ => CliPool::None,
    };
    let prover: SharedProver = match (&global.circuits, require_sending(global)) {
        // A command that sends only if each option is given proves nothing without them.
        (_, Err(PartError::Missing(option))) if use_ == Use::SendIfGiven => {
            Arc::new(NoProver { option })
        }
        (Some(circuits), _) => Arc::new(CliProver::from_env(
            circuits.clone(),
            store_directory.join("prover"),
        )),
        (None, _) => Arc::new(NoProver {
            option: "--circuits",
        }),
    };
    let solver = match &global.solver {
        Some(keys) => solver_keys(keys)?,
        // A command that sends nothing writes no fee payload for the solver.
        None => GrumpkinSecretKeys::random().public_keys(),
    };
    Ok(WalletParts {
        key_states,
        chain,
        pool,
        prover,
        home,
        deployment,
        solver,
    })
}

/// A provider of the RPC with no signer.
async fn provider(url: &str) -> Result<DynProvider, CliError> {
    Ok(ProviderBuilder::new()
        .connect(url)
        .await
        .map_err(|error| format!("cannot connect to the RPC {url}: {error}"))?
        .erased())
}

/// The chain ID of the RPC.
pub async fn chain_id(url: &str) -> Result<u64, CliError> {
    provider(url)
        .await?
        .get_chain_id()
        .await
        .map_err(|error| format!("the RPC {url} does not give its chain ID: {error}").into())
}

/// The keys of `--solver`: `0x` and 256 hexadecimal digits, the four field elements of `to_fields`.
fn solver_keys(keys: &str) -> Result<GrumpkinPublicKeys, CliError> {
    let invalid = || {
        format!("--solver is not 0x and {SOLVER_DIGITS} hexadecimal digits of two Grumpkin points")
    };
    let digits = keys.strip_prefix("0x").ok_or_else(invalid)?;
    if digits.len() != SOLVER_DIGITS {
        return Err(invalid().into());
    }
    let bytes = alloy::hex::decode(digits).map_err(|_| invalid())?;
    let fields = bytes
        .as_chunks::<32>()
        .0
        .iter()
        .map(|chunk| from_bytes::<Fr>(*chunk).map_err(|_| invalid()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(GrumpkinPublicKeys::from_fields(&fields).ok_or_else(invalid)?)
}

//! The options of `anoma-solver run` and `anoma-solver announce` (contracts/cli.md, The solver), and the service that
//! they give. Secrets come only from files that an option names (FR-021 of spec 001).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use alloy::providers::{DynProvider, Provider, ProviderBuilder};
use alloy::signers::local::PrivateKeySigner;
use anoma_bindings::deployments::{DeploymentFile, DeploymentFileError};
use anoma_groth16_wrap::{Groth16Wrapper, WrapKeys};
use anoma_intent_pool::{MemoryIntentPool, MinimumFee, SubmissionType};
use anoma_nostr_intent_pool::{NostrIntentPool, PoolLocator};
use anoma_prover::cli_prover::CliProver;
use anoma_wallet::chain::RpcChainReader;
use anoma_wallet::identity::IdentifierString;
use anoma_wallet::resolver::RpcKeyStateReader;
use anoma_wallet::store::{Settings, SqlCipherStore, SqlCipherStoreError, StoreTx, WalletStore};
use anoma_wallet::{SolverChoice, Wallet, WalletParts};
use clap::ArgGroup;
use nostr::key::Keys;
use zeroize::Zeroizing;

use crate::round::{RoundOptions, SolverService};
use crate::submitter::{
    AlloySubmitter, GasKeyError, SubmitterError, read_keystore, read_private_key_file,
};

/// The name of the SQLite file of the wallet store in the store directory, as `anoma-wallet` names it.
const STORE_FILE: &str = "wallet.db";

/// The default `--nostr-key-file` in the store directory.
const NOSTR_KEY_FILE: &str = "nostr.key";

/// The default of `--max-submission-bytes`: the smallest power of two above the blob of one action of 8 resources, with
/// room for the payloads of many chosen solvers (research D12).
pub const MAX_SUBMISSION_BYTES: usize = 1 << 18;

/// The default of `--max-submissions`: the read and the check of this many submissions take less time than the proofs
/// of a round (research D12).
pub const MAX_SUBMISSIONS: usize = 1_000;

/// The default of `--matcher-time-limit` in milliseconds: the time limit of `CpSatMatcher` (research D15).
pub const MATCHER_TIME_LIMIT: u64 = anoma_solver::cp_sat::TIME_LIMIT.as_millis() as u64;

/// The service of `anoma-solver run` and `anoma-solver announce`.
pub type RpcSolverService = SolverService<
    SqlCipherStore,
    RpcKeyStateReader,
    RpcChainReader,
    MemoryIntentPool,
    NostrIntentPool,
    Groth16Wrapper,
    AlloySubmitter,
>;

/// The options of `anoma-solver run` and `anoma-solver announce`.
#[derive(Debug, clap::Args)]
#[command(group(ArgGroup::new("gas_key").required(true).args(["keystore", "private_key_file"])))]
pub struct RunOptions {
    /// The directory of the wallet store of the solver identity, which `anoma-wallet identity new` makes [default:
    /// ~/.anoma-local/solver].
    #[arg(long, env = "ANOMA_SOLVER_STORE", value_name = "DIR")]
    pub store: Option<PathBuf>,

    /// The file that holds the store secret.
    #[arg(long, env = "ANOMA_SOLVER_STORE_SECRET_FILE", value_name = "FILE")]
    pub store_secret_file: PathBuf,

    /// The identity of the solver [default: the first identity of the store].
    #[arg(long, env = "ANOMA_SOLVER_IDENTITY", value_name = "IDENTITY")]
    pub identity: Option<u32>,

    /// The RPC of the settlement chain. A round starts at each new block: by a subscription on a WebSocket URL, else by
    /// polling.
    #[arg(long, env = "ETH_RPC_URL", value_name = "URL")]
    pub rpc_url: String,

    /// The RPC of the home chain [default: the --rpc-url, if the settlement chain is the home chain].
    #[arg(long, env = "ANOMA_HOME_RPC_URL", value_name = "URL")]
    pub home_rpc_url: Option<String>,

    /// The largest number of blocks in one request for events to an RPC.
    #[arg(
        long,
        env = "ANOMA_BLOCK_RANGE",
        value_name = "BLOCKS",
        default_value_t = 10_000
    )]
    pub block_range: u64,

    /// A deployment file [default: the deployments in the wallet store].
    #[arg(long, env = "ANOMA_DEPLOYMENT", value_name = "FILE")]
    pub deployment: Option<PathBuf>,

    /// A pool: its relays, separated by commas, then `@` and its Blossom server. Give it once for each pool.
    #[arg(
        long,
        env = "ANOMA_POOLS",
        value_name = "RELAYS@BLOSSOM",
        value_delimiter = ' ',
        required = true
    )]
    pub pool: Vec<PoolLocator>,

    /// How long the pools keep each submission, in seconds.
    #[arg(long, env = "ANOMA_POOL_LIFETIME", value_name = "SECONDS")]
    pub pool_lifetime: u64,

    /// The keystore of the key of the gas address.
    #[arg(
        long,
        env = "ANOMA_SOLVER_KEYSTORE",
        value_name = "FILE",
        requires = "keystore_password_file"
    )]
    pub keystore: Option<PathBuf>,

    /// The file that holds the password of the keystore.
    #[arg(
        long,
        env = "ANOMA_SOLVER_KEYSTORE_PASSWORD_FILE",
        value_name = "FILE",
        requires = "keystore"
    )]
    pub keystore_password_file: Option<PathBuf>,

    /// The file that holds the private key of the gas address, in hexadecimal.
    #[arg(long, env = "ANOMA_SOLVER_GAS_KEY_FILE", value_name = "FILE")]
    pub private_key_file: Option<PathBuf>,

    /// The file that holds the Nostr key that signs the announcement events. The first run makes it with a new key if it
    /// does not exist [default: nostr.key in the store directory].
    #[arg(long, env = "ANOMA_SOLVER_NOSTR_KEY_FILE", value_name = "FILE")]
    pub nostr_key_file: Option<PathBuf>,

    /// The smallest fee for a type of submission, `intent` or `fee`, and the tokens of an issuer. The solver skips a
    /// kind with no entry.
    #[arg(long, value_name = "TYPE:ISSUER:N")]
    pub minimum_fee: Vec<MinimumFeeOption>,

    /// Reads no open submission.
    #[arg(long)]
    pub no_open: bool,

    /// The poll interval for new blocks when --rpc-url is not a WebSocket URL [default: that of alloy].
    #[arg(long, value_name = "MILLISECONDS")]
    pub poll_interval: Option<u64>,

    /// The largest blob that a round reads, in bytes.
    #[arg(long, value_name = "N", default_value_t = MAX_SUBMISSION_BYTES)]
    pub max_submission_bytes: usize,

    /// The most submissions that a round reads.
    #[arg(long, value_name = "N", default_value_t = MAX_SUBMISSIONS)]
    pub max_submissions: usize,

    /// The longest time that CP-SAT searches for the choice of a round. At the limit, the round fills the best choice
    /// that CP-SAT found, or no submission if it found none.
    #[arg(
        long,
        value_name = "MILLISECONDS",
        default_value_t = MATCHER_TIME_LIMIT,
        value_parser = clap::value_parser!(u64).range(1..)
    )]
    pub matcher_time_limit: u64,

    /// The directory of the compiled circuits.
    #[arg(long, env = "ANOMA_CIRCUITS", value_name = "DIR")]
    pub circuits: PathBuf,

    /// The directory of the keys of the Groth16 wrapper of the verifier of the deployment.
    #[arg(long, env = "ANOMA_WRAP_KEYS", value_name = "DIR")]
    pub wrap_keys: PathBuf,

    /// Prints JSON in place of text for people.
    #[arg(long)]
    pub json: bool,
}

/// A `--minimum-fee`: `<TYPE>:<ISSUER>:<N>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MinimumFeeOption {
    pub submission_type: SubmissionType,
    pub issuer: IdentifierString,
    pub quantity: u128,
}

impl FromStr for MinimumFeeOption {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let usage = "expected <TYPE>:<ISSUER>:<N>";
        let (submission_type, rest) = text.split_once(':').ok_or(usage)?;
        let submission_type = match submission_type {
            "intent" => SubmissionType::Intent,
            "fee" => SubmissionType::Fee,
            other => {
                return Err(format!(
                    "{usage}, but the type {other} is not intent or fee"
                ));
            }
        };
        let (issuer, quantity) = rest.rsplit_once(':').ok_or(usage)?;
        let quantity = quantity.parse().map_err(|error| {
            format!("{usage}, but {quantity} after the last colon is not a quantity: {error}")
        })?;
        let issuer = issuer
            .parse()
            .map_err(|error| format!("the issuer {issuer}: {error}"))?;
        Ok(Self {
            submission_type,
            issuer,
            quantity,
        })
    }
}

/// An error at the start of `anoma-solver run` or `anoma-solver announce`. Its message names the option or the file.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("give --keystore with --keystore-password-file, or --private-key-file")]
    NoGasKey,
    #[error(transparent)]
    GasKey(#[from] GasKeyError),
    #[error("cannot read the {item} file {}: {source}", path.display())]
    SecretFile {
        item: &'static str,
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("the {option} directory {} does not exist", path.display())]
    NoDirectory { option: &'static str, path: PathBuf },
    #[error("no --store, and HOME is not set")]
    NoHome,
    #[error(
        "the solver store {} does not exist: create the solver identity with `anoma-wallet --store {} identity new`",
        path.display(),
        directory.display()
    )]
    NoStore { path: PathBuf, directory: PathBuf },
    #[error("the solver store {}: {source}", path.display())]
    Store {
        path: PathBuf,
        source: SqlCipherStoreError,
    },
    #[error("the solver store has no identity")]
    NoIdentity,
    #[error("the nostr key file {} holds no Nostr secret key", path.display())]
    NoNostrKey { path: PathBuf },
    #[error("cannot make the nostr key file {}: {source}", path.display())]
    NewNostrKey {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error(transparent)]
    Deployment(#[from] DeploymentFileError),
    #[error("cannot connect to the RPC {url}: {reason}")]
    Rpc { url: String, reason: String },
    #[error(transparent)]
    Wallet(Box<anoma_wallet::Error>),
    #[error("the issuer of --minimum-fee {issuer}: {source}")]
    MinimumFee {
        issuer: String,
        source: Box<anoma_wallet::Error>,
    },
    #[error(transparent)]
    Submitter(#[from] SubmitterError),
    #[error("cannot connect to the pool {locator}: {source}")]
    Pool {
        locator: String,
        source: Box<anoma_nostr_intent_pool::Error>,
    },
}

impl From<anoma_wallet::Error> for StartError {
    fn from(error: anoma_wallet::Error) -> Self {
        Self::Wallet(Box::new(error))
    }
}

/// What `anoma-solver run` and `anoma-solver announce` start with.
pub struct Started {
    pub service: RpcSolverService,
    /// The provider of the settlement chain, for its new blocks.
    pub provider: DynProvider,
}

impl RunOptions {
    /// The service of the options. It checks the files and the directories first, then the store, then the RPCs and
    /// the pools.
    pub async fn start(&self) -> Result<Started, StartError> {
        let signer = self.gas_key()?;
        for (option, path) in [
            ("--circuits", &self.circuits),
            ("--wrap-keys", &self.wrap_keys),
        ] {
            if !path.is_dir() {
                return Err(StartError::NoDirectory {
                    option,
                    path: path.clone(),
                });
            }
        }
        let directory = self.store_directory()?;
        let (store, settings) = self.open_store(&directory)?;
        let nostr_keys = nostr_keys(
            &self
                .nostr_key_file
                .clone()
                .unwrap_or_else(|| directory.join(NOSTR_KEY_FILE)),
        )?;
        let (home, deployment) = match &self.deployment {
            Some(path) => {
                let file = DeploymentFile::read(path)?;
                (file.home, file.settlement)
            }
            None => (settings.home, settings.deployment),
        };

        let provider = connect(&self.rpc_url).await?;
        let home_provider = match &self.home_rpc_url {
            Some(url) => connect(url).await?,
            None => provider.clone(),
        };
        let lifetime = Duration::from_secs(self.pool_lifetime);
        let parts = WalletParts {
            key_states: RpcKeyStateReader::new(home_provider, 0, self.block_range),
            chain: RpcChainReader::new(
                provider.clone(),
                deployment.verifier.verifier.into(),
                self.block_range,
            ),
            // The service sends no submission through its wallet.
            pools: Vec::new(),
            prover: Arc::new(CliProver::from_env(
                self.circuits.clone(),
                directory.join("prover"),
            )),
            home,
            deployment,
            move_solvers: SolverChoice::default(),
        };
        let mut wallet = Wallet::open(store, parts).await?;
        let identity = match self.identity {
            Some(identity) => wallet.identity(identity)?.index,
            None => {
                wallet
                    .identities()?
                    .first()
                    .ok_or(StartError::NoIdentity)?
                    .index
            }
        };
        let mut minimum_fees = Vec::with_capacity(self.minimum_fee.len());
        for option in &self.minimum_fee {
            let kind = wallet.token_kind(&option.issuer).await.map_err(|source| {
                StartError::MinimumFee {
                    issuer: option.issuer.to_string(),
                    source: Box::new(source),
                }
            })?;
            minimum_fees.push(MinimumFee {
                submission_type: option.submission_type,
                logic_ref: kind.logic_ref,
                label_ref: kind.label_ref,
                quantity: option.quantity,
            });
        }
        let submitter = AlloySubmitter::new(provider.clone(), signer, deployment.verifier).await?;
        let mut pools = Vec::with_capacity(self.pool.len());
        for locator in &self.pool {
            pools.push(
                NostrIntentPool::connect(&locator.relays, locator.blossom_server.clone(), lifetime)
                    .await
                    .map_err(|source| StartError::Pool {
                        locator: locator.to_string(),
                        source: Box::new(source),
                    })?
                    .with_announcement_keys(nostr_keys.clone()),
            );
        }
        let options = self.round_options(minimum_fees);
        let wrapper = Groth16Wrapper {
            keys: WrapKeys::new(&self.wrap_keys),
        };
        Ok(Started {
            service: SolverService::new(wallet, identity, pools, wrapper, submitter, options),
            provider,
        })
    }

    /// The options of the rounds, with the minimum fees of `--minimum-fee` as kinds.
    pub fn round_options(&self, minimum_fees: Vec<MinimumFee>) -> RoundOptions {
        RoundOptions {
            minimum_fees,
            open: !self.no_open,
            max_submission_bytes: self.max_submission_bytes,
            max_submissions: self.max_submissions,
            matcher_time_limit: Duration::from_millis(self.matcher_time_limit),
        }
    }

    /// The key of the gas address, from the keystore or from the private key file.
    fn gas_key(&self) -> Result<PrivateKeySigner, StartError> {
        match (
            &self.keystore,
            &self.keystore_password_file,
            &self.private_key_file,
        ) {
            (Some(keystore), Some(password_file), _) => {
                let password = read_secret_file(password_file, "keystore password")?;
                Ok(read_keystore(keystore, password.as_bytes())?)
            }
            (_, _, Some(path)) => Ok(read_private_key_file(path)?),
            _ => Err(StartError::NoGasKey),
        }
    }

    fn store_directory(&self) -> Result<PathBuf, StartError> {
        match &self.store {
            Some(directory) => Ok(directory.clone()),
            None => std::env::var_os("HOME")
                .map(|home| Path::new(&home).join(".anoma-local").join("solver"))
                .ok_or(StartError::NoHome),
        }
    }

    /// The wallet store of the directory, with its settings.
    fn open_store(&self, directory: &Path) -> Result<(SqlCipherStore, Settings), StartError> {
        let path = directory.join(STORE_FILE);
        if !path.exists() {
            return Err(StartError::NoStore {
                path,
                directory: directory.to_path_buf(),
            });
        }
        let secret = read_secret_file(&self.store_secret_file, "store secret")?;
        let store_error = |source| StartError::Store {
            path: path.clone(),
            source,
        };
        let mut store = SqlCipherStore::open(&path, secret.as_bytes()).map_err(store_error)?;
        let settings = store
            .transaction(|tx| tx.settings())
            .map_err(store_error)?
            .ok_or(anoma_wallet::Error::NoWallet)?;
        Ok((store, settings))
    }
}

/// The Nostr key of the file. If the file does not exist, it makes the file with a new key.
fn nostr_keys(path: &Path) -> Result<Keys, StartError> {
    match read_secret_file(path, "nostr key") {
        Ok(contents) => Keys::parse(&contents).map_err(|_| StartError::NoNostrKey {
            path: path.to_path_buf(),
        }),
        Err(StartError::SecretFile { source, .. })
            if source.kind() == std::io::ErrorKind::NotFound =>
        {
            new_nostr_key_file(path)
        }
        Err(error) => Err(error),
    }
}

/// A new Nostr key, in a new file that only the owner can read.
fn new_nostr_key_file(path: &Path) -> Result<Keys, StartError> {
    let keys = Keys::generate();
    let contents = Zeroizing::new(format!("{}\n", keys.secret_key().to_secret_hex()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(path)
        .and_then(|mut file| file.write_all(contents.as_bytes()))
        .map_err(|source| StartError::NewNostrKey {
            path: path.to_path_buf(),
            source,
        })?;
    Ok(keys)
}

/// The contents of a secret file, without the line ends at its end.
fn read_secret_file(path: &Path, item: &'static str) -> Result<Zeroizing<String>, StartError> {
    let mut contents =
        Zeroizing::new(
            std::fs::read_to_string(path).map_err(|source| StartError::SecretFile {
                item,
                path: path.to_path_buf(),
                source,
            })?,
        );
    while contents.ends_with(['\n', '\r']) {
        contents.pop();
    }
    Ok(contents)
}

/// A provider of the RPC with no signer, on HTTP or on a WebSocket.
async fn connect(url: &str) -> Result<DynProvider, StartError> {
    Ok(ProviderBuilder::new()
        .connect(url)
        .await
        .map_err(|error| StartError::Rpc {
            url: url.to_owned(),
            reason: error.to_string(),
        })?
        .erased())
}

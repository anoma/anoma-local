//! The command-line wallet of anoma-local: each run opens the store, does one operation of the library and exits.

mod parts;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::str::FromStr;

use anoma_arm::field::to_hex;
use anoma_bindings::deployments::{Deployment, DeploymentFile, Deployments, HomeDeployment};
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::{ExternalIdentity, IdentifierString};
use anoma_wallet::intents::Tokens;
use anoma_wallet::restore::{GAP_LIMIT, RestoreReport};
use anoma_wallet::scan::ScanReport;
use anoma_wallet::store::{
    IdentityKind, IntentState, ResourceState, SqlCipherStore, StoreHeader, StoreTx, WalletStore,
};
use anoma_wallet::transaction::Fee;
use anoma_wallet::{Error, TokenKind, Wallet};
use clap::{CommandFactory, Parser, Subcommand};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::parts::{CliWallet, Use};

/// The name of the SQLite file of the wallet store in the store directory.
const STORE_FILE: &str = "wallet.db";

/// The command-line wallet of anoma-local.
#[derive(Debug, Parser)]
#[command(name = "anoma-wallet", version, about)]
struct Cli {
    #[command(flatten)]
    global: GlobalOptions,

    #[command(subcommand)]
    command: Option<Command>,
}

/// The options of each command. Secrets come only from a prompt or from a file that an option names (FR-021).
#[derive(Debug, clap::Args)]
struct GlobalOptions {
    /// The directory of the wallet store [default: ~/.anoma-local/wallet].
    #[arg(long, env = "ANOMA_WALLET_STORE", value_name = "DIR")]
    store: Option<PathBuf>,

    /// The file that holds the store secret [default: a prompt on the terminal, with no echo].
    #[arg(long, env = "ANOMA_WALLET_STORE_SECRET_FILE", value_name = "FILE")]
    store_secret_file: Option<PathBuf>,

    /// The RPC of the settlement chain.
    #[arg(long, env = "ETH_RPC_URL", value_name = "URL")]
    rpc_url: Option<String>,

    /// The RPC of the home chain [default: the --rpc-url, if the settlement chain is the home chain].
    #[arg(long, env = "ANOMA_HOME_RPC_URL", value_name = "URL")]
    home_rpc_url: Option<String>,

    /// The largest number of blocks in one request for events to an RPC.
    #[arg(
        long,
        env = "ANOMA_BLOCK_RANGE",
        value_name = "BLOCKS",
        default_value_t = 10_000
    )]
    block_range: u64,

    /// A deployment file [default: the deployments in anoma-bindings, by chain ID].
    #[arg(long, env = "ANOMA_DEPLOYMENT", value_name = "FILE")]
    deployment: Option<PathBuf>,

    /// A Nostr relay of the intent pool.
    #[arg(
        long,
        env = "ANOMA_POOL_RELAYS",
        value_name = "URL",
        value_delimiter = ','
    )]
    pool_relay: Vec<String>,

    /// The Blossom server of the intent pool.
    #[arg(
        long,
        env = "ANOMA_POOL_BLOSSOM",
        value_name = "URL",
        requires = "pool_relay"
    )]
    pool_blossom: Option<String>,

    /// How long the pool keeps each submission, in seconds.
    #[arg(
        long,
        env = "ANOMA_POOL_LIFETIME",
        value_name = "SECONDS",
        requires = "pool_relay"
    )]
    pool_lifetime: Option<u64>,

    /// The discovery key and the encryption key of the solver, in the hexadecimal form of `to_fields`.
    #[arg(long, env = "ANOMA_SOLVER", value_name = "KEYS")]
    solver: Option<String>,

    /// The directory of the compiled circuits, for the commands that prove.
    #[arg(long, env = "ANOMA_CIRCUITS", value_name = "DIR")]
    circuits: Option<PathBuf>,

    /// Prints JSON in place of text for people.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// The identities of the wallet.
    #[command(subcommand)]
    Identity(IdentityCommand),
    /// The issuer identities of the wallet.
    #[command(subcommand)]
    Issuer(IssuerCommand),
    /// The current external identity of an identifier string, from the home chain.
    Resolve {
        #[arg(value_name = "IDENTIFIER-STRING")]
        identifier_string: IdentifierString,
    },
    /// Reads the settlement chain and prints what changed.
    Scan,
    /// The quantities of each kind.
    Balance {
        /// Only the resources of this identity.
        identity: Option<u32>,
    },
    /// Sends tokens to an identifier string through the solver.
    Transfer {
        /// The identity that sends.
        #[arg(long, value_name = "IDENTITY")]
        from: u32,
        /// The identifier string of the receiver.
        #[arg(long, value_name = "IDENTIFIER-STRING")]
        to: IdentifierString,
        /// The identifier string of the issuer of the tokens.
        #[arg(long, value_name = "ISSUER")]
        kind: IdentifierString,
        #[arg(long, value_name = "N")]
        quantity: u128,
        /// The tokens of the same kind that the solver keeps.
        #[arg(long, value_name = "N")]
        fee: u128,
    },
    /// Mints tokens of the kind of an issuer identity for an identifier string through the solver.
    Mint {
        /// The issuer identity that mints.
        #[arg(long, value_name = "IDENTITY")]
        issuer: u32,
        /// The identifier string of the receiver.
        #[arg(long, value_name = "IDENTIFIER-STRING")]
        to: IdentifierString,
        #[arg(long, value_name = "N")]
        quantity: u128,
        /// The tokens of the same kind that the solver keeps.
        #[arg(long, value_name = "N")]
        fee: u128,
    },
    /// The intents of the wallet.
    #[command(subcommand)]
    Intent(IntentCommand),
    /// Asks for the recovery phrase and restores each identity of it into a new store.
    Restore {
        /// The file that holds the recovery phrase [default: a prompt on the terminal, with no echo].
        #[arg(long, value_name = "FILE")]
        phrase_file: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
enum IdentityCommand {
    /// Generates a phrase, shows it one time, and creates identity 0 in a new store.
    New,
    /// Asks for the phrase, and creates the next identity of it.
    Add {
        /// The file that holds the recovery phrase [default: a prompt on the terminal, with no echo].
        #[arg(long, value_name = "FILE")]
        phrase_file: Option<PathBuf>,
    },
    /// The identities, with their identifiers and sequence numbers.
    List,
    /// The identifier string and the key state of an identity.
    Show { identity: u32 },
}

#[derive(Debug, Subcommand)]
enum IssuerCommand {
    /// Generates an issuer phrase, shows it one time with a warning, and creates the issuer identity, in a new store if
    /// the store does not exist.
    New,
}

#[derive(Debug, Subcommand)]
#[expect(clippy::large_enum_variant, reason = "each run parses one command")]
enum IntentCommand {
    /// Gives up tokens for other tokens through the solver. The solver keeps what `--give` gives beyond what the
    /// matched intents want.
    New {
        /// The identity that gives.
        #[arg(long, value_name = "IDENTITY")]
        from: u32,
        /// The identifier string of the issuer of the tokens that the intent gives up, and their quantity.
        #[arg(long, value_name = "ISSUER:N")]
        give: IssuerQuantity,
        /// The identifier string of the issuer of the tokens that the intent wants, and their quantity.
        #[arg(long, value_name = "ISSUER:N")]
        want: IssuerQuantity,
    },
    /// The intents, with their states.
    List,
}

/// A quantity of the tokens of an issuer, as `<ISSUER>:<N>`.
#[derive(Clone, Debug)]
struct IssuerQuantity {
    issuer: IdentifierString,
    quantity: u128,
}

impl FromStr for IssuerQuantity {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let (issuer, quantity) = text
            .rsplit_once(':')
            .ok_or("expected <ISSUER>:<N>, with no quantity after the identifier string")?;
        let quantity = quantity.parse().map_err(|error| {
            format!("expected <ISSUER>:<N>, but {quantity} after the last colon is not a quantity: {error}")
        })?;
        let issuer = issuer
            .parse()
            .map_err(|error| format!("the issuer {issuer}: {error}"))?;
        Ok(Self { issuer, quantity })
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let Some(command) = cli.command else {
        return match Cli::command().print_help() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => fail(&error),
        };
    };
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => return fail(&error),
    };
    match runtime.block_on(run(&cli.global, command)) {
        Ok(output) => {
            if cli.global.json {
                println!("{}", output.json);
            } else {
                print!("{}", output.text);
            }
            ExitCode::SUCCESS
        }
        Err(error) => fail(error.as_ref()),
    }
}

/// Prints the error and its sources on one line of standard error, and gives the exit code of an error.
fn fail(error: &(dyn std::error::Error + 'static)) -> ExitCode {
    let mut line = format!("error: {error}");
    let mut source = error.source();
    while let Some(cause) = source {
        line.push_str(&format!(": {cause}"));
        source = cause.source();
    }
    eprintln!("{line}");
    ExitCode::FAILURE
}

type CliError = Box<dyn std::error::Error + Send + Sync>;

/// The output of a command: text for people, and JSON.
struct Output {
    text: String,
    json: Value,
}

async fn run(global: &GlobalOptions, command: Command) -> Result<Output, CliError> {
    match command {
        Command::Identity(IdentityCommand::New) => identity_new(global).await,
        Command::Identity(IdentityCommand::Add { phrase_file }) => {
            let phrase = read_phrase(phrase_file.as_deref())?;
            let mut wallet = open(global, Use::Local).await?;
            let identity = wallet.create_identity(&phrase)?;
            Ok(Output {
                text: format!(
                    "identity {}: {}\n",
                    identity.index, identity.identifier_string
                ),
                json: json!({
                    "identity": identity.index,
                    "identifierString": identity.identifier_string.to_string(),
                }),
            })
        }
        Command::Identity(IdentityCommand::List) => {
            let mut wallet = open(global, Use::Local).await?;
            let identities = wallet.identities()?;
            let mut text = String::new();
            let mut list = Vec::new();
            for identity in identities {
                let kind = match identity.kind {
                    IdentityKind::Owner => "owner",
                    IdentityKind::Issuer => "issuer",
                };
                text.push_str(&format!(
                    "{} {kind} {} sequence {}\n",
                    identity.index, identity.identifier, identity.sequence_number
                ));
                list.push(json!({
                    "identity": identity.index,
                    "kind": kind,
                    "identifier": identity.identifier.to_string(),
                    "sequenceNumber": identity.sequence_number,
                }));
            }
            Ok(Output {
                text,
                json: Value::Array(list),
            })
        }
        Command::Identity(IdentityCommand::Show { identity }) => {
            let mut wallet = open(global, Use::Local).await?;
            let identifier_string = wallet.identifier_string(identity).await?;
            let record = wallet.identity(identity)?;
            Ok(Output {
                text: format!(
                    "{identifier_string}\nsequence {}\naccount on the home chain: {}\n",
                    record.sequence_number,
                    if record.has_code { "yes" } else { "no" }
                ),
                json: json!({
                    "identity": identity,
                    "identifierString": identifier_string.to_string(),
                    "sequenceNumber": record.sequence_number,
                    "hasAccount": record.has_code,
                }),
            })
        }
        Command::Issuer(IssuerCommand::New) => issuer_new(global).await,
        Command::Resolve { identifier_string } => {
            let wallet = open(global, Use::Local).await?;
            let key_state = wallet.resolve(&identifier_string).await?;
            let external = external_identity_json(&key_state.external_identity);
            Ok(Output {
                text: format!(
                    "sequence {}\nowner key {}\nnullifier key commitment {}\ndiscovery key {}\nencryption key {}\nnext key digest {}\n",
                    key_state.sequence_number,
                    external["ownerKey"].as_str().unwrap_or_default(),
                    external["nullifierKeyCommitment"]
                        .as_str()
                        .unwrap_or_default(),
                    external["discoveryKey"].as_str().unwrap_or_default(),
                    external["encryptionKey"].as_str().unwrap_or_default(),
                    key_state.next_key_digest,
                ),
                json: json!({
                    "sequenceNumber": key_state.sequence_number,
                    "externalIdentity": external,
                    "nextKeyDigest": key_state.next_key_digest.to_string(),
                }),
            })
        }
        Command::Scan => {
            let mut wallet = open(global, Use::Local).await?;
            let report = wallet.scan().await?;
            Ok(scan_output(&report))
        }
        Command::Balance { identity } => {
            let mut wallet = open(global, Use::Local).await?;
            let balances = wallet.balances(identity)?;
            let mut text = String::new();
            let mut list = Vec::new();
            for (kind, balance) in balances {
                text.push_str(&format!(
                    "{kind}: unspent {}, reserved {}, spent {}, spent by someone else {}\n",
                    balance.unspent, balance.reserved, balance.spent, balance.spent_by_other
                ));
                list.push(json!({
                    "kind": kind.to_string(),
                    "unspent": balance.unspent.to_string(),
                    "reserved": balance.reserved.to_string(),
                    "spent": balance.spent.to_string(),
                    "spentByOther": balance.spent_by_other.to_string(),
                }));
            }
            Ok(Output {
                text,
                json: Value::Array(list),
            })
        }
        Command::Transfer {
            from,
            to,
            kind,
            quantity,
            fee,
        } => {
            let mut wallet = open(global, Use::Send).await?;
            let kind = wallet.token_kind(&kind).await?;
            let sent = wallet
                .transfer(
                    from,
                    &to,
                    kind,
                    quantity,
                    Fee {
                        kind,
                        quantity: fee,
                    },
                )
                .await?;
            Ok(Output {
                text: format!(
                    "transaction {} in the pool as {}\n",
                    sent.transaction, sent.pool_id
                ),
                json: json!({
                    "transaction": sent.transaction,
                    "poolId": sent.pool_id.to_string(),
                    "created": sent.created.iter().map(|commitment| to_hex(*commitment)).collect::<Vec<_>>(),
                }),
            })
        }
        Command::Mint {
            issuer,
            to,
            quantity,
            fee,
        } => {
            let mut wallet = open(global, Use::Send).await?;
            let sent = wallet.mint(issuer, &to, quantity, fee).await?;
            Ok(Output {
                text: format!(
                    "transaction {} in the pool as {}: {quantity} of {}\n",
                    sent.transaction, sent.pool_id, sent.kind
                ),
                json: json!({
                    "transaction": sent.transaction,
                    "poolId": sent.pool_id.to_string(),
                    "kind": sent.kind.to_string(),
                    "created": to_hex(sent.created),
                }),
            })
        }
        Command::Intent(IntentCommand::New { from, give, want }) => {
            let mut wallet = open(global, Use::Send).await?;
            let offer = Tokens {
                kind: wallet.token_kind(&give.issuer).await?,
                quantity: give.quantity,
            };
            let want = Tokens {
                kind: wallet.token_kind(&want.issuer).await?,
                quantity: want.quantity,
            };
            let created = wallet.create_intent(from, offer, want, None).await?;
            Ok(Output {
                text: format!(
                    "intent {} in the pool as {}\n",
                    created.intent, created.pool_id
                ),
                json: json!({
                    "intent": created.intent,
                    "poolId": created.pool_id.to_string(),
                    "offered": created.offered.iter().map(|commitment| to_hex(*commitment)).collect::<Vec<_>>(),
                }),
            })
        }
        Command::Intent(IntentCommand::List) => {
            let mut wallet = open(global, Use::Local).await?;
            let mut text = String::new();
            let mut list = Vec::new();
            for intent in wallet.intents()? {
                let state = match intent.state {
                    IntentState::Open => "open",
                    IntentState::Settled => "settled",
                    IntentState::Void => "void",
                    IntentState::Cancelled => "cancelled",
                };
                let kind = TokenKind {
                    logic_ref: intent.terms.want_logic_ref,
                    label_ref: intent.terms.want_label_ref,
                };
                text.push_str(&format!(
                    "intent {} {state}: wants {} of {kind} for identity {}, offers {} resources\n",
                    intent.id,
                    intent.terms.want_quantity,
                    intent.receiver.identity,
                    intent.offered.len()
                ));
                list.push(json!({
                    "intent": intent.id,
                    "state": state,
                    "identity": intent.receiver.identity,
                    "sequenceNumber": intent.receiver.sequence_number,
                    "want": {
                        "kind": kind.to_string(),
                        "quantity": intent.terms.want_quantity.to_string(),
                    },
                    "offered": intent.offered.iter().map(|commitment| to_hex(*commitment)).collect::<Vec<_>>(),
                }));
            }
            Ok(Output {
                text,
                json: Value::Array(list),
            })
        }
        Command::Restore { phrase_file } => restore(global, phrase_file.as_deref()).await,
    }
}

/// Creates the store and the wallet, generates a phrase, and creates identity 0. The phrase is in the output one time.
async fn identity_new(global: &GlobalOptions) -> Result<Output, CliError> {
    let mut wallet = create(global).await?;
    let phrase = RecoveryPhrase::generate();
    let identity = wallet.create_identity(&phrase)?;
    let words = Zeroizing::new(phrase.to_string());
    Ok(Output {
        text: format!(
            "Write down the recovery phrase. The wallet shows it only now, and it restores each identity:\n{}\n\nidentity {}: {}\n",
            words.as_str(),
            identity.index,
            identity.identifier_string
        ),
        json: json!({
            "phrase": words.as_str(),
            "identity": identity.index,
            "identifierString": identity.identifier_string.to_string(),
        }),
    })
}

/// Restores each identity of the recovery phrase into a new store, or into a store with no identity and no chain data.
/// If the restore fails or finds no identity in use, the command removes the store that it created.
async fn restore(global: &GlobalOptions, phrase_file: Option<&Path>) -> Result<Output, CliError> {
    let phrase = read_phrase(phrase_file)?;
    let directory = store_directory(global)?;
    let database = directory.join(STORE_FILE);
    if database.exists() {
        let mut wallet = open(global, Use::Local).await?;
        let report = wallet.restore(&phrase, IdentityKind::Owner).await?;
        return restore_output(&report);
    }
    let new_directory = !directory.exists();
    let restored = restore_into_new_store(global, &phrase).await;
    if let Ok(report) = &restored
        && !report.identities.is_empty()
    {
        return restore_output(report);
    }
    remove_store(&directory, &database, new_directory)?;
    restore_output(&restored?)
}

/// Creates the store and the wallet, and restores the phrase into it. The store is closed on return.
async fn restore_into_new_store(
    global: &GlobalOptions,
    phrase: &RecoveryPhrase,
) -> Result<RestoreReport, CliError> {
    let mut wallet = create(global).await?;
    Ok(wallet.restore(phrase, IdentityKind::Owner).await?)
}

/// Removes the store files of `database`, and the store directory if the command created it.
fn remove_store(directory: &Path, database: &Path, new_directory: bool) -> Result<(), CliError> {
    let removed = if new_directory {
        fs::remove_dir_all(directory)
    } else {
        let mut paths = vec![database.to_owned(), StoreHeader::path(database)];
        // The files of the write-ahead log of SQLite.
        for suffix in ["-wal", "-shm"] {
            let mut name = database.as_os_str().to_owned();
            name.push(suffix);
            paths.push(PathBuf::from(name));
        }
        paths
            .iter()
            .filter(|path| path.exists())
            .try_for_each(fs::remove_file)
    };
    removed.map_err(|error| {
        format!(
            "cannot remove the store {} that the restore created: {error}",
            database.display()
        )
        .into()
    })
}

/// The restored identities and the number of their resources, or an error if the restore found no identity in use.
fn restore_output(report: &RestoreReport) -> Result<Output, CliError> {
    if report.identities.is_empty() {
        return Err(format!(
            "the recovery phrase restores no identity: none of its first {GAP_LIMIT} identities has an account on \
             the home chain or a resource on the settlement chain"
        )
        .into());
    }
    let mut text = String::new();
    let mut identities = Vec::new();
    for identity in &report.identities {
        text.push_str(&format!(
            "identity {}: {} sequence {}, account on the home chain: {}\n",
            identity.index,
            identity.identifier,
            identity.sequence_number,
            if identity.has_code { "yes" } else { "no" }
        ));
        identities.push(json!({
            "identity": identity.index,
            "identifier": identity.identifier.to_string(),
            "sequenceNumber": identity.sequence_number,
            "hasAccount": identity.has_code,
        }));
    }
    let unspent = report
        .resources
        .iter()
        .filter(|record| record.state == ResourceState::Unspent)
        .count();
    text.push_str(&format!(
        "resources: {}, of which {unspent} are unspent\n",
        report.resources.len()
    ));
    Ok(Output {
        text,
        json: json!({
            "identities": identities,
            "resources": report.resources.len(),
            "unspent": unspent,
        }),
    })
}

/// Generates an issuer phrase and creates the issuer identity, in a new store and wallet if the store does not exist.
/// The phrase is in the output one time, with the warning of FR-019.
async fn issuer_new(global: &GlobalOptions) -> Result<Output, CliError> {
    let mut wallet = if store_directory(global)?.join(STORE_FILE).exists() {
        open(global, Use::Local).await?
    } else {
        create(global).await?
    };
    let phrase = RecoveryPhrase::generate();
    let issuer = wallet.create_issuer(&phrase)?;
    let words = Zeroizing::new(phrase.to_string());
    Ok(Output {
        text: format!(
            "{}\n\nWrite down the recovery phrase of the issuer identity. The wallet shows it only now, and it restores the issuer identity:\n{}\n\nidentity {}: {}\n",
            issuer.warning,
            words.as_str(),
            issuer.index,
            issuer.identifier_string
        ),
        json: json!({
            "phrase": words.as_str(),
            "warning": issuer.warning,
            "identity": issuer.index,
            "identifierString": issuer.identifier_string.to_string(),
        }),
    })
}

/// Creates the store and the wallet on the deployments of a new wallet.
async fn create(global: &GlobalOptions) -> Result<CliWallet, CliError> {
    let directory = store_directory(global)?;
    let database = directory.join(STORE_FILE);
    let (home, deployment) = deployments_for_new(global).await?;
    let parts = parts::wallet_parts(global, home, deployment, &directory, Use::Local).await?;
    let secret = read_new_secret(global)?;
    fs::create_dir_all(&directory).map_err(|error| {
        format!(
            "cannot create the store directory {}: {error}",
            directory.display()
        )
    })?;
    let store = SqlCipherStore::create(&database, secret.as_bytes())?;
    Ok(Wallet::create(store, parts).await?)
}

/// Opens the store and the wallet on the deployments in the store.
async fn open(global: &GlobalOptions, use_: Use) -> Result<CliWallet, CliError> {
    let directory = store_directory(global)?;
    let database = directory.join(STORE_FILE);
    if !database.exists() {
        return Err(format!(
            "the wallet store {} does not exist: create it with `identity new`",
            database.display()
        )
        .into());
    }
    let secret = read_secret(global, "Store secret: ")?;
    let mut store = SqlCipherStore::open(&database, secret.as_bytes())?;
    let settings = store
        .transaction(|tx| tx.settings())?
        .ok_or(Error::NoWallet)?;
    let (home, deployment) = match &global.deployment {
        // `Wallet::open` checks that the file names the deployments of the store.
        Some(path) => {
            let file = DeploymentFile::read(path)?;
            (file.home, file.settlement)
        }
        None => (settings.home, settings.deployment),
    };
    let parts = parts::wallet_parts(global, home, deployment, &directory, use_).await?;
    Ok(Wallet::open(store, parts).await?)
}

/// The deployments of a new wallet: those of the deployment file, else those of the chains of the RPCs in the map of
/// `anoma-bindings`.
async fn deployments_for_new(
    global: &GlobalOptions,
) -> Result<(HomeDeployment, Deployment), CliError> {
    if let Some(path) = &global.deployment {
        let file = DeploymentFile::read(path)?;
        return Ok((file.home, file.settlement));
    }
    let known = Deployments::known();
    let rpc_url = global
        .rpc_url
        .as_deref()
        .ok_or("a new wallet needs --deployment, or --rpc-url of a chain with known deployments")?;
    let settlement_chain = parts::chain_id(rpc_url).await?;
    let home_chain = match &global.home_rpc_url {
        Some(url) => parts::chain_id(url).await?,
        None => settlement_chain,
    };
    let home = known.home(home_chain).ok_or_else(|| {
        format!("no known deployment of the home chain eip155:{home_chain}: give --deployment")
    })?;
    let deployment = known.settlement(settlement_chain).ok_or_else(|| {
        format!("no known deployment of the settlement chain eip155:{settlement_chain}: give --deployment")
    })?;
    Ok((home, deployment))
}

fn store_directory(global: &GlobalOptions) -> Result<PathBuf, CliError> {
    match &global.store {
        Some(directory) => Ok(directory.clone()),
        None => Ok(std::env::var_os("HOME")
            .map(|home| Path::new(&home).join(".anoma-local").join("wallet"))
            .ok_or("no --store, and HOME is not set")?),
    }
}

/// The store secret from the file of `--store-secret-file`, else from a prompt with no echo.
fn read_secret(global: &GlobalOptions, prompt: &str) -> Result<Zeroizing<String>, CliError> {
    match &global.store_secret_file {
        Some(path) => read_secret_file(path, "store secret"),
        None => Ok(Zeroizing::new(rpassword::prompt_password(prompt).map_err(
            |error| format!("cannot read the store secret: {error}"),
        )?)),
    }
}

/// The secret of a new store. A prompt asks for it two times.
fn read_new_secret(global: &GlobalOptions) -> Result<Zeroizing<String>, CliError> {
    let secret = read_secret(global, "New store secret: ")?;
    if global.store_secret_file.is_none() {
        let again = read_secret(global, "New store secret again: ")?;
        if *again != *secret {
            return Err("the two store secrets are not the same".into());
        }
    }
    if secret.is_empty() {
        return Err("the store secret is empty".into());
    }
    Ok(secret)
}

/// The recovery phrase from a file, else from a prompt with no echo.
fn read_phrase(path: Option<&Path>) -> Result<RecoveryPhrase, CliError> {
    let words = match path {
        Some(path) => read_secret_file(path, "recovery phrase")?,
        None => Zeroizing::new(
            rpassword::prompt_password("Recovery phrase: ")
                .map_err(|error| format!("cannot read the recovery phrase: {error}"))?,
        ),
    };
    Ok(RecoveryPhrase::from_str(&words)?)
}

/// The contents of a secret file, without the line end at the end.
fn read_secret_file(path: &Path, item: &str) -> Result<Zeroizing<String>, CliError> {
    let mut contents = Zeroizing::new(
        fs::read_to_string(path)
            .map_err(|error| format!("cannot read the {item} file {}: {error}", path.display()))?,
    );
    while contents.ends_with(['\n', '\r']) {
        contents.pop();
    }
    Ok(contents)
}

fn external_identity_json(external_identity: &ExternalIdentity) -> Value {
    let point = |coordinates: [anoma_arm::Fr; 2]| {
        format!("{},{}", to_hex(coordinates[0]), to_hex(coordinates[1]))
    };
    json!({
        "ownerKey": format!("0x{}", alloy::hex::encode(external_identity.owner_key.to_sec1_point(true).as_bytes())),
        "nullifierKeyCommitment": to_hex(external_identity.nullifier_key_commitment),
        "discoveryKey": point(external_identity.discovery_key.coordinates()),
        "encryptionKey": point(external_identity.encryption_key.coordinates()),
    })
}

fn scan_output(report: &ScanReport) -> Output {
    let mut text = String::new();
    for record in &report.found {
        text.push_str(&format!(
            "found {} of {} for identity {}\n",
            record.resource.quantity,
            anoma_wallet::TokenKind {
                logic_ref: record.resource.logic_ref,
                label_ref: record.resource.label_ref,
            },
            record.owner.identity
        ));
    }
    for commitment in &report.spent_by_other {
        text.push_str(&format!("spent by someone else: {}\n", to_hex(*commitment)));
    }
    for id in &report.settled {
        text.push_str(&format!("transaction {id} settled\n"));
    }
    for id in &report.failed {
        text.push_str(&format!(
            "transaction {id} failed: another transaction spent a resource first\n"
        ));
    }
    for id in &report.settled_intents {
        text.push_str(&format!("intent {id} settled\n"));
    }
    for id in &report.void_intents {
        text.push_str(&format!(
            "intent {id} void: another transaction spent an offered resource first\n"
        ));
    }
    for pending in &report.pending {
        text.push_str(&format!(
            "transaction {} in the pool for {} blocks{}\n",
            pending.id,
            pending.age,
            if pending.expired {
                ", expired: send it again"
            } else {
                ""
            }
        ));
    }
    if report.reorged {
        text.push_str(
            "the chain had a reorg: the wallet read it again from the deployment block\n",
        );
    }
    let next_block = report.cursor.map(|cursor| cursor.next_block);
    if let Some(next_block) = next_block {
        text.push_str(&format!(
            "read up to block {}\n",
            next_block.saturating_sub(1)
        ));
    }
    Output {
        text,
        json: json!({
            "found": report.found.iter().map(|record| json!({
                "identity": record.owner.identity,
                "sequenceNumber": record.owner.sequence_number,
                "commitment": to_hex(record.commitment),
                "quantity": record.resource.quantity.to_string(),
                "logicRef": to_hex(record.resource.logic_ref),
                "labelRef": to_hex(record.resource.label_ref),
                "block": record.block,
            })).collect::<Vec<_>>(),
            "spentByOther": report.spent_by_other.iter().map(|commitment| to_hex(*commitment)).collect::<Vec<_>>(),
            "settled": report.settled,
            "failed": report.failed,
            "settledIntents": report.settled_intents,
            "voidIntents": report.void_intents,
            "pending": report.pending.iter().map(|pending| json!({
                "transaction": pending.id,
                "age": pending.age,
                "expired": pending.expired,
            })).collect::<Vec<_>>(),
            "reorged": report.reorged,
            "nextBlock": next_block,
        }),
    }
}

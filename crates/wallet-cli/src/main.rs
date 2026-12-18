//! The command-line wallet of anoma-local: each run opens the store, does one operation of the library and exits.

mod parts;

use std::fs;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use alloy::providers::{Provider, ProviderBuilder};
use alloy::signers::local::PrivateKeySigner;
use anoma_arm::Fr;
use anoma_arm::field::{from_bytes, to_hex};
use anoma_arm::resource::Resource;
use anoma_bindings::deployments::{Deployment, DeploymentFile, Deployments, HomeDeployment};
use anoma_intent_pool::SubmissionType;
use anoma_nostr_intent_pool::PoolLocator;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::identity::{ExternalIdentity, IdentifierString, SignedKeyEvent};
use anoma_wallet::intents::Tokens;
use anoma_wallet::restore::{GAP_LIMIT, RestoreReport};
use anoma_wallet::rotation::RotationReason;
use anoma_wallet::scan::{KeyEventId, ScanReport};
use anoma_wallet::solvers::FeeWarning;
use anoma_wallet::store::{
    Carried, IdentityKind, IntentState, ResourceRecord, ResourceState, SqlCipherStore, StoreHeader,
    StoreTx, SubmissionState, TransactionKind, TransactionState, WalletStore,
};
use anoma_wallet::submissions::{Disclosed, open_disclosure};
use anoma_wallet::submit::{EthereumKeyEventSubmitter, KeyEventSubmitter};
use anoma_wallet::transaction::{Fee, Move, SentMove, UnmovedReason, UnmovedResource};
use anoma_wallet::{Error, SolverChoice, TokenKind, Wallet};
use clap::error::ErrorKind;
use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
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
#[derive(Clone, Debug, clap::Args)]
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

    /// A pool: its relays, separated by commas, then `@` and its Blossom server. Give it once for each pool.
    #[arg(
        long,
        env = "ANOMA_POOLS",
        value_name = "RELAYS@BLOSSOM",
        value_delimiter = ' '
    )]
    pool: Vec<PoolLocator>,

    /// How long each pool keeps each submission, in seconds.
    #[arg(long, env = "ANOMA_POOL_LIFETIME", value_name = "SECONDS")]
    pool_lifetime: Option<u64>,

    /// A solver: the identifier string of an announced solver, or its discovery key and encryption key in the
    /// hexadecimal form of `to_fields`. Give it once for each solver.
    #[arg(
        long,
        env = "ANOMA_SOLVER",
        value_name = "SOLVER",
        value_delimiter = ' '
    )]
    solver: Vec<String>,

    /// Makes the submission open: each party that reads the pools reads its payload, and any solver can fill it. The
    /// command shows what the payload discloses and asks for a confirmation. The moves that `scan` and
    /// `identity follow` send are never open.
    #[arg(long)]
    open: bool,

    /// Skips the confirmations of --open and of a fee below the minimum fee of a chosen solver.
    #[arg(long)]
    yes: bool,

    /// The directory of the compiled circuits, for the commands that prove.
    #[arg(long, env = "ANOMA_CIRCUITS", value_name = "DIR")]
    circuits: Option<PathBuf>,

    /// Prints JSON in place of text for people.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Subcommand)]
#[expect(clippy::large_enum_variant, reason = "each run parses one command")]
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
    /// Reads the settlement chain and the key events on the home chain, prints what changed, and sends the moves of the
    /// late resources of earlier keys if each option of a command that sends is given.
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
    /// Asks for the recovery phrase and restores its identities into a new store: each owner identity in use of an
    /// owner phrase, or the issuer identity of an issuer phrase.
    Restore {
        /// The file that holds the recovery phrase [default: a prompt on the terminal, with no echo].
        #[arg(long, value_name = "FILE")]
        phrase_file: Option<PathBuf>,
        /// The phrase is the phrase of an issuer identity, which `issuer new` showed.
        #[arg(long)]
        issuer: bool,
    },
    /// Asks for the phrase, signs the rotation of the keys of an identity, and sends the moves of its resources.
    Rotate {
        identity: u32,
        /// Why the keys rotate: `theft` also moves the resources of the open intents and voids the intents.
        #[arg(long, value_enum)]
        reason: Reason,
        /// The file for the signed key event [default: the output].
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
        /// The file that holds the recovery phrase [default: a prompt on the terminal, with no echo].
        #[arg(long, value_name = "FILE")]
        phrase_file: Option<PathBuf>,
    },
    /// The signed key events of rotations.
    #[command(subcommand)]
    KeyEvent(KeyEventCommand),
    /// The moves of the resources of earlier keys.
    #[command(subcommand)]
    Move(MoveCommand),
    /// The fees of the moves that the rotation and the scan send.
    #[command(subcommand)]
    FeePolicy(FeePolicyCommand),
    /// The submissions of the wallet in the pools.
    #[command(subcommand)]
    Submission(SubmissionCommand),
    /// The solvers that announce themselves in the pools, and the submissions of each chosen solver.
    #[command(subcommand)]
    Solver(SolverCommand),
}

/// Why the keys of an identity rotate.
#[derive(Clone, Copy, Debug, ValueEnum)]
enum Reason {
    /// A key may be in the hands of someone else.
    Theft,
    /// The open intents stay open.
    Planned,
}

#[derive(Debug, Subcommand)]
enum KeyEventCommand {
    /// Submits a signed key event to its home chain through --home-rpc-url, and pays its gas with any funded account
    /// there. It needs no wallet store.
    Submit {
        /// The file of the signed key event.
        file: PathBuf,
        #[command(flatten)]
        signer: SignerOptions,
    },
}

/// The account that pays the gas of a submission.
#[derive(Debug, clap::Args)]
#[group(required = true, multiple = false)]
struct SignerOptions {
    /// An encrypted JSON keystore; a prompt with no echo asks for its password.
    #[arg(long, value_name = "FILE")]
    keystore: Option<PathBuf>,
    /// The file that holds the private key, in hexadecimal.
    #[arg(long, value_name = "FILE")]
    private_key_file: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
enum MoveCommand {
    /// The open moves, the resources that an earlier key can still spend, and those that someone else spent first.
    List,
    /// Moves the resources to the current keys of their identity, in one move. The fee is of the kind of the first
    /// resource.
    Send {
        /// The commitments of the resources, each as 0x and 64 hexadecimal digits.
        #[arg(required = true, value_name = "RESOURCE")]
        resources: Vec<Commitment>,
        /// The tokens of the kind of the first resource that the solver keeps.
        #[arg(long, value_name = "N")]
        fee: u128,
    },
}

#[derive(Debug, Subcommand)]
enum FeePolicyCommand {
    /// Sets the fee of a move of one resource of a kind.
    Set {
        /// The identifier string of the issuer of the tokens.
        #[arg(long, value_name = "ISSUER")]
        kind: IdentifierString,
        /// The tokens of the same kind that the solver keeps.
        #[arg(long, value_name = "N")]
        fee: u128,
    },
}

/// The commitment of a resource, as 0x and 64 hexadecimal digits.
#[derive(Clone, Copy, Debug)]
struct Commitment(Fr);

impl FromStr for Commitment {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let invalid = || {
            format!("the resource {text} is not 0x and 64 hexadecimal digits of a field element")
        };
        let digits = text.strip_prefix("0x").ok_or_else(invalid)?;
        let bytes: [u8; 32] = alloy::hex::decode(digits)
            .ok()
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or_else(invalid)?;
        Ok(Self(from_bytes(bytes).map_err(|_| invalid())?))
    }
}

impl Command {
    /// Whether the command puts a submission in the pools.
    fn sends_a_submission(&self) -> bool {
        matches!(
            self,
            Self::Transfer { .. }
                | Self::Mint { .. }
                | Self::Intent(IntentCommand::New { .. } | IntentCommand::Cancel { .. })
                | Self::Rotate { .. }
                | Self::Move(MoveCommand::Send { .. })
        )
    }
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
    /// Asks for the phrase, keeps the key events that another wallet of the identity made, and sends the moves of the
    /// resources of the earlier keys if each option of a command that sends is given.
    Follow {
        identity: u32,
        /// The file that holds the recovery phrase [default: a prompt on the terminal, with no echo].
        #[arg(long, value_name = "FILE")]
        phrase_file: Option<PathBuf>,
    },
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
    /// Gives up tokens for other tokens through the solver. The solver keeps the fee and what `--give` gives beyond
    /// what the matched intents want.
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
        /// The identifier string of the issuer of the tokens that the intent leaves for the solver, and their quantity
        /// [default: no fee].
        #[arg(long, value_name = "ISSUER:N")]
        fee: Option<IssuerQuantity>,
    },
    /// The intents, with their states.
    List,
    /// Moves the offered resources of an open intent to the current keys. The intent is cancelled when the move
    /// settles.
    Cancel {
        intent: u64,
        /// The tokens of the offered kind that the solver keeps.
        #[arg(long, value_name = "N")]
        fee: u128,
    },
}

#[derive(Debug, Subcommand)]
enum SolverCommand {
    /// Each solver with a valid announcement in the pools of --pool: its identifier string, its gas address, its logics
    /// and its minimum fees.
    List,
    /// For each chosen solver, its submissions with their states, and the time to settle of each settled one.
    Records,
}

#[derive(Debug, Subcommand)]
enum SubmissionCommand {
    /// The submissions, with their states, and each pool with the time at which the submission leaves or left it.
    List,
    /// Puts a submission that is open in the pools of --pool again, or in the pools of its record.
    Resend {
        #[arg(value_name = "BLOB-HASH")]
        blob_hash: BlobHash,
    },
    /// Asks the pools of --pool, or the pools of its record, to drop a submission. A solver that has the submission can
    /// still fill it.
    Withdraw {
        #[arg(value_name = "BLOB-HASH")]
        blob_hash: BlobHash,
    },
}

/// The SHA-256 hash of the blob of a submission, as 64 hexadecimal digits.
#[derive(Clone, Copy, Debug)]
struct BlobHash([u8; 32]);

impl FromStr for BlobHash {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let bytes = alloy::hex::decode(text)
            .map_err(|error| format!("the blob hash {text} is not hexadecimal: {error}"))?;
        Ok(Self(bytes.try_into().map_err(|_| {
            format!("the blob hash {text} is not 64 hexadecimal digits")
        })?))
    }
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
    if command.sends_a_submission() {
        check_sending(&cli.global);
    }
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

/// Exits with a usage error if a command that sends a submission has no pool, or no solver and no `--open`.
fn check_sending(global: &GlobalOptions) {
    let missing = if global.pool.is_empty() {
        "--pool"
    } else if global.solver.is_empty() && !global.open {
        "--solver or --open"
    } else {
        return;
    };
    Cli::command()
        .error(
            ErrorKind::MissingRequiredArgument,
            format!("the command sends a submission: it needs {missing}"),
        )
        .exit()
}

/// A submission that a command is about to send: what its payload discloses, its type and its fee.
struct Sending {
    disclosed: Disclosed,
    submission_type: SubmissionType,
    fee: Tokens,
}

/// Shows on standard error, for each submission, each chosen solver that does not take its fee and, with `--open`,
/// what its payload discloses. Then asks for a confirmation unless `--yes` is given (FR-025, FR-028).
async fn confirm_send(
    global: &GlobalOptions,
    wallet: &CliWallet,
    choice: &SolverChoice,
    sending: &[Sending],
) -> Result<(), CliError> {
    let mut warned = false;
    for submission in sending {
        let warnings = wallet
            .fee_warnings(choice, submission.submission_type, submission.fee)
            .await?;
        for warning in &warnings {
            eprintln!("{}", fee_warning_line(warning, submission.fee));
        }
        warned |= !warnings.is_empty();
        if global.open {
            eprint!("{}", open_disclosure(&submission.disclosed));
        }
    }
    if global.yes || sending.is_empty() || (!warned && !global.open) {
        return Ok(());
    }
    if !io::stdin().is_terminal() {
        return Err("the submission needs a confirmation on a terminal, or --yes".into());
    }
    match sending.len() {
        1 => eprint!("Send the submission? [y/N] "),
        count => eprint!("Send the {count} submissions? [y/N] "),
    }
    let mut answer = String::new();
    io::stdin()
        .read_line(&mut answer)
        .map_err(|error| format!("cannot read the confirmation: {error}"))?;
    match answer.trim().to_lowercase().as_str() {
        "y" | "yes" => Ok(()),
        _ => Err("the submission is not confirmed".into()),
    }
}

/// A move that a command is about to send: its fee payload discloses its fee.
fn move_sending(fee: Fee) -> Sending {
    let fee = Tokens {
        kind: fee.kind,
        quantity: fee.quantity,
    };
    Sending {
        disclosed: Disclosed::Fee(fee),
        submission_type: SubmissionType::Fee,
        fee,
    }
}

/// The token kind of a resource of the wallet.
fn resource_kind(wallet: &mut CliWallet, commitment: Fr) -> Result<TokenKind, CliError> {
    Ok(wallet
        .resources()?
        .iter()
        .find(|record| record.commitment == commitment)
        .map(|record| kind_of(&record.resource))
        .ok_or(Error::UnknownResource { commitment })?)
}

/// The line of a fee warning: the solver does not fill a submission with this fee.
fn fee_warning_line(warning: &FeeWarning, fee: Tokens) -> String {
    match warning.minimum {
        Some(minimum) => format!(
            "warning: the solver {} takes a fee of at least {minimum} of {}, and the fee is {}",
            warning.solver, fee.kind, fee.quantity
        ),
        None => format!(
            "warning: the solver {} takes no fee of {} for this submission",
            warning.solver, fee.kind
        ),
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
    if command.sends_a_submission() && global.open && !global.yes && !io::stdin().is_terminal() {
        return Err("an open submission needs a confirmation on a terminal, or --yes".into());
    }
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
                let kind = kind_name(identity.kind);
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
            let mut wallet = open(global, Use::SendIfGiven).await?;
            let report = wallet.scan().await?;
            Ok(scan_output(&report))
        }
        Command::Identity(IdentityCommand::Follow {
            identity,
            phrase_file,
        }) => identity_follow(global, identity, phrase_file.as_deref()).await,
        Command::Rotate {
            identity,
            reason,
            out,
            phrase_file,
        } => {
            rotate(
                global,
                identity,
                reason,
                out.as_deref(),
                phrase_file.as_deref(),
            )
            .await
        }
        Command::KeyEvent(KeyEventCommand::Submit { file, signer }) => {
            key_event_submit(global, &file, &signer).await
        }
        Command::Move(MoveCommand::List) => move_list(global).await,
        Command::Move(MoveCommand::Send { resources, fee }) => {
            let choice = parts::solver_choice(global)?;
            let mut wallet = open(global, Use::Send).await?;
            let consumed: Vec<Fr> = resources.iter().map(|resource| resource.0).collect();
            let moved = Move {
                fee: Fee {
                    kind: resource_kind(&mut wallet, consumed[0])?,
                    quantity: fee,
                },
                consumed,
            };
            confirm_send(global, &wallet, &choice, &[move_sending(moved.fee)]).await?;
            let sent = wallet.send_moves(&[moved], &choice).await?;
            Ok(sent_moves_output(&sent))
        }
        Command::FeePolicy(FeePolicyCommand::Set { kind, fee }) => {
            let mut wallet = open(global, Use::Local).await?;
            let kind = wallet.token_kind(&kind).await?;
            wallet.set_fee_policy(kind, fee)?;
            Ok(Output {
                text: format!("the fee of a move of one resource of {kind} is {fee}\n"),
                json: json!({ "kind": kind.to_string(), "fee": fee.to_string() }),
            })
        }
        Command::Intent(IntentCommand::Cancel { intent, fee }) => {
            let choice = parts::solver_choice(global)?;
            let mut wallet = open(global, Use::Send).await?;
            let offered = wallet
                .intents()?
                .into_iter()
                .find(|record| record.id == intent && record.state == IntentState::Open)
                .and_then(|record| record.offered.first().copied());
            // For an intent that is not open, `cancel_intent` fails before it sends anything.
            if let Some(first) = offered {
                let fee = Fee {
                    kind: resource_kind(&mut wallet, first)?,
                    quantity: fee,
                };
                confirm_send(global, &wallet, &choice, &[move_sending(fee)]).await?;
            }
            let sent = wallet.cancel_intent(intent, fee, &choice).await?;
            let mut output = sent_moves_output(std::slice::from_ref(&sent));
            output.text.push_str(&format!(
                "intent {intent} is cancelled when move {} settles\n",
                sent.transaction
            ));
            Ok(output)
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
            let choice = parts::solver_choice(global)?;
            let mut wallet = open(global, Use::Send).await?;
            let kind = wallet.token_kind(&kind).await?;
            let fee_tokens = Tokens {
                kind,
                quantity: fee,
            };
            confirm_send(
                global,
                &wallet,
                &choice,
                &[Sending {
                    disclosed: Disclosed::Fee(fee_tokens),
                    submission_type: SubmissionType::Fee,
                    fee: fee_tokens,
                }],
            )
            .await?;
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
                    &choice,
                )
                .await?;
            Ok(Output {
                text: format!(
                    "transaction {} in the pools as {}\n",
                    sent.transaction,
                    alloy::hex::encode(sent.submission.blob_hash)
                ),
                json: json!({
                    "transaction": sent.transaction,
                    "blobHash": alloy::hex::encode(sent.submission.blob_hash),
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
            let choice = parts::solver_choice(global)?;
            let mut wallet = open(global, Use::Send).await?;
            let issuer_string = wallet.identifier_string(issuer).await?;
            let fee_tokens = Tokens {
                kind: wallet.token_kind(&issuer_string).await?,
                quantity: fee,
            };
            confirm_send(
                global,
                &wallet,
                &choice,
                &[Sending {
                    disclosed: Disclosed::Fee(fee_tokens),
                    submission_type: SubmissionType::Fee,
                    fee: fee_tokens,
                }],
            )
            .await?;
            let sent = wallet.mint(issuer, &to, quantity, fee, &choice).await?;
            Ok(Output {
                text: format!(
                    "transaction {} in the pools as {}: {quantity} of {}\n",
                    sent.transaction,
                    alloy::hex::encode(sent.submission.blob_hash),
                    sent.kind
                ),
                json: json!({
                    "transaction": sent.transaction,
                    "blobHash": alloy::hex::encode(sent.submission.blob_hash),
                    "kind": sent.kind.to_string(),
                    "created": to_hex(sent.created),
                }),
            })
        }
        Command::Intent(IntentCommand::New {
            from,
            give,
            want,
            fee,
        }) => {
            let choice = parts::solver_choice(global)?;
            let mut wallet = open(global, Use::Send).await?;
            let offer = Tokens {
                kind: wallet.token_kind(&give.issuer).await?,
                quantity: give.quantity,
            };
            let want = Tokens {
                kind: wallet.token_kind(&want.issuer).await?,
                quantity: want.quantity,
            };
            let fee = match fee {
                Some(fee) => Some(Tokens {
                    kind: wallet.token_kind(&fee.issuer).await?,
                    quantity: fee.quantity,
                }),
                None => None,
            };
            // The solver applies the minimum fee of the offer kind to an intent with no fee.
            let fee_or_none = fee.unwrap_or(Tokens {
                kind: offer.kind,
                quantity: 0,
            });
            confirm_send(
                global,
                &wallet,
                &choice,
                &[Sending {
                    disclosed: Disclosed::Intent { offer, want, fee },
                    submission_type: SubmissionType::Intent,
                    fee: fee_or_none,
                }],
            )
            .await?;
            let created = wallet
                .create_intent(from, offer, want, fee, None, &choice)
                .await?;
            Ok(Output {
                text: format!(
                    "intent {} in the pools as {}\n",
                    created.intent,
                    alloy::hex::encode(created.submission.blob_hash)
                ),
                json: json!({
                    "intent": created.intent,
                    "blobHash": alloy::hex::encode(created.submission.blob_hash),
                    "offered": created.offered.iter().map(|commitment| to_hex(*commitment)).collect::<Vec<_>>(),
                }),
            })
        }
        Command::Submission(SubmissionCommand::List) => submission_list(global).await,
        Command::Solver(SolverCommand::List) => solver_list(global).await,
        Command::Solver(SolverCommand::Records) => solver_records(global).await,
        Command::Submission(SubmissionCommand::Resend { blob_hash }) => {
            submission_resend(global, blob_hash.0).await
        }
        Command::Submission(SubmissionCommand::Withdraw { blob_hash }) => {
            submission_withdraw(global, blob_hash.0).await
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
        Command::Restore {
            phrase_file,
            issuer,
        } => {
            let kind = if issuer {
                IdentityKind::Issuer
            } else {
                IdentityKind::Owner
            };
            restore(global, phrase_file.as_deref(), kind).await
        }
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

/// Restores the identities of the kind of the recovery phrase into a new store, or into a store with no identity and no
/// chain data. If the restore fails or finds no identity in use, the command removes the store that it created.
async fn restore(
    global: &GlobalOptions,
    phrase_file: Option<&Path>,
    kind: IdentityKind,
) -> Result<Output, CliError> {
    let phrase = read_phrase(phrase_file)?;
    let directory = store_directory(global)?;
    let database = directory.join(STORE_FILE);
    if database.exists() {
        let mut wallet = open(global, Use::Local).await?;
        let report = wallet.restore(&phrase, kind).await?;
        return restore_output(&report);
    }
    let new_directory = !directory.exists();
    let restored = restore_into_new_store(global, &phrase, kind).await;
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
    kind: IdentityKind,
) -> Result<RestoreReport, CliError> {
    let mut wallet = create(global).await?;
    Ok(wallet.restore(phrase, kind).await?)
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
            "identity {} ({}): {} sequence {}, account on the home chain: {}\n",
            identity.index,
            kind_name(identity.kind),
            identity.identifier,
            identity.sequence_number,
            if identity.has_code { "yes" } else { "no" }
        ));
        identities.push(json!({
            "identity": identity.index,
            "kind": kind_name(identity.kind),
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

/// The name of the kind of an identity in the output.
fn kind_name(kind: IdentityKind) -> &'static str {
    match kind {
        IdentityKind::Owner => "owner",
        IdentityKind::Issuer => "issuer",
    }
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

/// Signs the rotation, writes its key event, and sends its moves. If the moves fail, the key event is still in the
/// output or in the file, so that the user can submit it.
async fn rotate(
    global: &GlobalOptions,
    identity: u32,
    reason: Reason,
    out: Option<&Path>,
    phrase_file: Option<&Path>,
) -> Result<Output, CliError> {
    let phrase = read_phrase(phrase_file)?;
    let choice = parts::solver_choice(global)?;
    let mut wallet = open(global, Use::Send).await?;
    let reason = match reason {
        Reason::Theft => RotationReason::Theft,
        Reason::Planned => RotationReason::Planned,
    };
    let rotation = wallet.rotate(identity, &phrase, reason)?;
    let sequence_number = rotation.signed.key_event.sequence_number;
    let document = rotation.signed.to_json();
    if let Some(path) = out {
        fs::write(path, &document).map_err(|error| {
            format!(
                "cannot write key event {sequence_number} of identity {identity} to {}: {error}",
                path.display()
            )
        })?;
    }
    let sending: Vec<Sending> = rotation
        .moves
        .iter()
        .map(|planned| move_sending(planned.fee))
        .collect();
    let sent = match confirm_send(global, &wallet, &choice, &sending).await {
        Ok(()) => wallet
            .send_moves(&rotation.moves, &choice)
            .await
            .map_err(CliError::from),
        Err(error) => Err(error),
    };
    let sent = match sent {
        Ok(sent) => sent,
        Err(error) => {
            if out.is_none() {
                println!("{document}");
            }
            return Err(format!(
                "the wallet keeps key event {sequence_number} of identity {identity}, but its moves are not sent: \
                 {error}"
            )
            .into());
        }
    };
    let mut output = sent_moves_output(&sent);
    let mut text = match out {
        Some(path) => format!(
            "key event {sequence_number} of identity {identity} is in {}\n",
            path.display()
        ),
        None => format!("key event {sequence_number} of identity {identity}:\n{document}\n"),
    };
    text.push_str(&output.text);
    for intent in &rotation.voided_intents {
        text.push_str(&format!("intent {intent} void\n"));
    }
    text.push_str(&unmoved_text(&rotation.unmoved));
    text.push_str("Submit the key event with `key-event submit`.\n");
    output.text = text;
    output.json = json!({
        "identity": identity,
        "sequenceNumber": sequence_number,
        "signedKeyEvent": match out {
            Some(_) => Value::Null,
            None => serde_json::from_str(&document)?,
        },
        "out": out.map(|path| path.display().to_string()),
        "moves": output.json,
        "voidedIntents": rotation.voided_intents,
        "unmoved": unmoved_json(&rotation.unmoved),
    });
    Ok(output)
}

/// Keeps the key events of the home chain that another wallet made, and sends the moves if each option of a command
/// that sends is given.
async fn identity_follow(
    global: &GlobalOptions,
    identity: u32,
    phrase_file: Option<&Path>,
) -> Result<Output, CliError> {
    let phrase = read_phrase(phrase_file)?;
    let mut wallet = open(global, Use::SendIfGiven).await?;
    let followed = wallet.follow_rotation(identity, &phrase).await?;
    let mut text = String::new();
    for sequence_number in &followed.sequence_numbers {
        text.push_str(&format!(
            "key event {sequence_number} of identity {identity} kept\n"
        ));
    }
    let (sent, not_sent) = match parts::require_sending(global) {
        Ok(()) if !followed.moves.is_empty() => {
            let choice = wallet.parts().move_solvers.clone();
            let sent = wallet
                .send_moves(&followed.moves, &choice)
                .await
                .map_err(|error| {
                    format!(
                        "the wallet keeps the key events of identity {identity}, but the moves are not sent: {error}"
                    )
                })?;
            (sent, None)
        }
        Ok(()) => (Vec::new(), None),
        Err(error) => (Vec::new(), Some(error.to_string())),
    };
    let moves = sent_moves_output(&sent);
    text.push_str(&moves.text);
    if let Some(error) = &not_sent
        && !followed.moves.is_empty()
    {
        text.push_str(&format!(
            "{} moves not sent, because {error}: send them with `move send`\n",
            followed.moves.len()
        ));
    }
    text.push_str(&unmoved_text(&followed.unmoved));
    Ok(Output {
        text,
        json: json!({
            "identity": identity,
            "sequenceNumbers": followed.sequence_numbers,
            "moves": moves.json,
            "notSent": not_sent.filter(|_| !followed.moves.is_empty()),
            "unmoved": unmoved_json(&followed.unmoved),
        }),
    })
}

/// Submits a signed key event to its home chain. The RPC of the home chain is --home-rpc-url, else --rpc-url.
async fn key_event_submit(
    global: &GlobalOptions,
    file: &Path,
    signer: &SignerOptions,
) -> Result<Output, CliError> {
    let document = fs::read_to_string(file).map_err(|error| {
        format!(
            "cannot read the signed key event file {}: {error}",
            file.display()
        )
    })?;
    let signed = SignedKeyEvent::from_json(&document)
        .map_err(|error| format!("the signed key event file {}: {error}", file.display()))?;
    let url = global
        .home_rpc_url
        .as_deref()
        .or(global.rpc_url.as_deref())
        .ok_or("the command needs --home-rpc-url")?;
    let gas_signer = gas_signer(signer)?;
    let home = match &global.deployment {
        Some(path) => DeploymentFile::read(path)?.home,
        None => Deployments::known()
            .home(signed.home_chain_id)
            .ok_or_else(|| {
                format!(
                    "no known deployment of the home chain eip155:{}: give --deployment",
                    signed.home_chain_id
                )
            })?,
    };
    let provider = ProviderBuilder::new()
        .wallet(gas_signer)
        .connect(url)
        .await
        .map_err(|error| format!("cannot connect to the RPC {url}: {error}"))?
        .erased();
    let submission = EthereumKeyEventSubmitter::new(provider, home)
        .submit(&signed)
        .await?;
    let sequence_number = signed.key_event.sequence_number;
    let mut text = String::new();
    if submission.account_created {
        text.push_str(&format!("account {} created\n", signed.identifier));
    }
    text.push_str(&format!(
        "key event {sequence_number} of the account {} on chain\n",
        signed.identifier
    ));
    Ok(Output {
        text,
        json: json!({
            "identifier": signed.identifier.to_string(),
            "sequenceNumber": sequence_number,
            "accountCreated": submission.account_created,
            "transactions": submission.transactions.iter().map(ToString::to_string).collect::<Vec<_>>(),
        }),
    })
}

/// The signer of the account that pays the gas: from the keystore with the password of a prompt, or from the file of
/// the private key.
fn gas_signer(signer: &SignerOptions) -> Result<PrivateKeySigner, CliError> {
    match (&signer.keystore, &signer.private_key_file) {
        (Some(path), _) => {
            let password = Zeroizing::new(
                rpassword::prompt_password("Keystore password: ")
                    .map_err(|error| format!("cannot read the keystore password: {error}"))?,
            );
            Ok(
                PrivateKeySigner::decrypt_keystore(path, password.as_bytes()).map_err(|error| {
                    format!("cannot decrypt the keystore {}: {error}", path.display())
                })?,
            )
        }
        (None, Some(path)) => {
            let key = read_secret_file(path, "private key")?;
            Ok(PrivateKeySigner::from_str(key.trim()).map_err(|_| {
                format!(
                    "the private key file {} does not hold a private key in hexadecimal",
                    path.display()
                )
            })?)
        }
        (None, None) => Err("the command needs --keystore or --private-key-file".into()),
    }
}

/// The open moves, the exposed resources and the resources that someone else spent first.
async fn move_list(global: &GlobalOptions) -> Result<Output, CliError> {
    let mut wallet = open(global, Use::Local).await?;
    let mut text = String::new();
    let mut moves = Vec::new();
    for record in wallet.transactions()? {
        let state = match (record.kind, record.state) {
            (TransactionKind::Move, TransactionState::Proved) => "proved",
            (TransactionKind::Move, TransactionState::InPool) => "in the pool",
            _ => continue,
        };
        text.push_str(&format!(
            "move {} {state}: {} resources, fee {} of {}, pool entry expires at {}\n",
            record.id,
            record.consumed.len(),
            record.fee_quantity,
            record.fee_kind,
            record.expires_at
        ));
        moves.push(json!({
            "transaction": record.id,
            "state": state,
            "consumed": record.consumed.iter().map(|commitment| to_hex(*commitment)).collect::<Vec<_>>(),
            "feeKind": record.fee_kind.to_string(),
            "fee": record.fee_quantity.to_string(),
            "sentAtBlock": record.sent_at_block,
            "expiresAt": record.expires_at,
        }));
    }
    let exposure = wallet.exposed_resources()?;
    for record in &exposure.exposed {
        text.push_str(&format!(
            "exposed {}: {}\n",
            to_hex(record.commitment),
            resource_text(record)
        ));
    }
    for record in &exposure.spent_by_other {
        text.push_str(&format!(
            "spent by someone else {}: {}\n",
            to_hex(record.commitment),
            resource_text(record)
        ));
    }
    Ok(Output {
        text,
        json: json!({
            "moves": moves,
            "exposed": exposure.exposed.iter().map(resource_json).collect::<Vec<_>>(),
            "spentByOther": exposure.spent_by_other.iter().map(resource_json).collect::<Vec<_>>(),
        }),
    })
}

fn kind_of(resource: &Resource) -> TokenKind {
    TokenKind {
        logic_ref: resource.logic_ref,
        label_ref: resource.label_ref,
    }
}

fn resource_text(record: &ResourceRecord) -> String {
    format!(
        "{} of {} of identity {} key event {}",
        record.resource.quantity,
        kind_of(&record.resource),
        record.owner.identity,
        record.owner.sequence_number
    )
}

fn resource_json(record: &ResourceRecord) -> Value {
    json!({
        "commitment": to_hex(record.commitment),
        "identity": record.owner.identity,
        "sequenceNumber": record.owner.sequence_number,
        "kind": kind_of(&record.resource).to_string(),
        "quantity": record.resource.quantity.to_string(),
    })
}

fn sent_moves_output(sent: &[SentMove]) -> Output {
    let mut text = String::new();
    for sent_move in sent {
        text.push_str(&format!(
            "move {} in the pools as {}: {} resources\n",
            sent_move.transaction,
            alloy::hex::encode(sent_move.submission.blob_hash),
            sent_move.consumed.len()
        ));
    }
    Output {
        text,
        json: Value::Array(
            sent.iter()
                .map(|sent_move| {
                    json!({
                        "transaction": sent_move.transaction,
                        "blobHash": alloy::hex::encode(sent_move.submission.blob_hash),
                        "consumed": sent_move.consumed.iter().map(|commitment| to_hex(*commitment)).collect::<Vec<_>>(),
                        "created": sent_move.created.iter().map(|commitment| to_hex(*commitment)).collect::<Vec<_>>(),
                    })
                })
                .collect(),
        ),
    }
}

fn unmoved_reason(reason: &UnmovedReason) -> String {
    match reason {
        UnmovedReason::NoFeePolicy => {
            "its kind has no fee policy: set one with `fee-policy set`".to_owned()
        }
        UnmovedReason::FeeNotBelowQuantity { fee } => {
            format!("the fee policy {fee} of its kind is not below its quantity")
        }
        UnmovedReason::NotSent { error } => format!("its move is not sent: {error}"),
    }
}

fn unmoved_text(unmoved: &[UnmovedResource]) -> String {
    unmoved
        .iter()
        .map(|resource| {
            format!(
                "not moved {} of {}: {}\n",
                to_hex(resource.commitment),
                resource.kind,
                unmoved_reason(&resource.reason)
            )
        })
        .collect()
}

/// The submission records, with their states, and each pool with the time at which the submission leaves or left it.
async fn submission_list(global: &GlobalOptions) -> Result<Output, CliError> {
    let mut wallet = open(global, Use::Local).await?;
    let now = unix_now();
    let mut text = String::new();
    let mut list = Vec::new();
    for record in wallet.submissions()? {
        let blob_hash = alloy::hex::encode(record.blob_hash);
        let submission_type = submission_type_name(record.submission_type);
        let state = submission_state_name(record.state);
        let left = record.left_pools(now);
        let mut pools: Vec<(&str, u64)> = Vec::new();
        for receipt in &record.receipts {
            match pools.iter_mut().find(|(pool, _)| *pool == receipt.pool) {
                Some((_, expires_at)) => *expires_at = (*expires_at).max(receipt.expires_at),
                None => pools.push((&receipt.pool, receipt.expires_at)),
            }
        }
        text.push_str(&format!(
            "{blob_hash} {submission_type} {state}{}\n",
            if record.is_open {
                ", open to each solver"
            } else {
                ""
            }
        ));
        for (pool, expires_at) in &pools {
            let verb = if left.contains(pool) {
                "left"
            } else {
                "leaves"
            };
            text.push_str(&format!("  {pool}: {verb} at {expires_at}\n"));
        }
        let (carries, id) = match record.carries {
            Carried::Intent(id) => ("intent", id),
            Carried::Transaction(id) => ("transaction", id),
        };
        list.push(json!({
            "blobHash": blob_hash,
            "type": submission_type,
            "state": state,
            "open": record.is_open,
            "solvers": record.solvers.len(),
            "createdAt": record.created_at,
            "settledBlock": record.settlement.map(|settlement| settlement.block),
            (carries): id,
            "pools": pools
                .iter()
                .map(|(pool, expires_at)| json!({
                    "pool": pool,
                    "expiresAt": expires_at,
                    "left": left.contains(pool),
                }))
                .collect::<Vec<_>>(),
        }));
    }
    Ok(Output {
        text,
        json: Value::Array(list),
    })
}

/// Each solver with a valid announcement in the pools.
async fn solver_list(global: &GlobalOptions) -> Result<Output, CliError> {
    let wallet = open(global, Use::Pools).await?;
    let mut text = String::new();
    let mut list = Vec::new();
    for announcement in wallet.solvers().await? {
        text.push_str(&format!(
            "{} gas {}\n",
            announcement.identifier, announcement.submitter
        ));
        for logic_ref in &announcement.logic_refs {
            text.push_str(&format!("  logic {}\n", to_hex(*logic_ref)));
        }
        let mut minimum_fees = Vec::new();
        for minimum in &announcement.minimum_fees {
            let kind = TokenKind {
                logic_ref: minimum.logic_ref,
                label_ref: minimum.label_ref,
            };
            let submission_type = submission_type_name(minimum.submission_type);
            text.push_str(&format!(
                "  minimum fee {} of {kind} for the submission type {submission_type}\n",
                minimum.quantity
            ));
            minimum_fees.push(json!({
                "type": submission_type,
                "kind": kind.to_string(),
                "quantity": minimum.quantity.to_string(),
            }));
        }
        list.push(json!({
            "identifierString": announcement.identifier,
            "gasAddress": announcement.submitter.to_string(),
            "logicRefs": announcement.logic_refs.iter().map(|logic_ref| to_hex(*logic_ref)).collect::<Vec<_>>(),
            "minimumFees": minimum_fees,
            "sequenceNumber": announcement.sequence_number,
            "createdAt": announcement.created_at,
        }));
    }
    Ok(Output {
        text,
        json: Value::Array(list),
    })
}

/// The submissions of each chosen solver, with their states and times to settle.
async fn solver_records(global: &GlobalOptions) -> Result<Output, CliError> {
    let mut wallet = open(global, Use::Local).await?;
    let mut text = String::new();
    let mut list = Vec::new();
    for record in wallet.solver_records()? {
        let solver = parts::solver_text(&record.solver);
        text.push_str(&format!("{solver}\n"));
        let mut submissions = Vec::new();
        for submission in &record.submissions {
            let blob_hash = alloy::hex::encode(submission.blob_hash);
            let state = submission_state_name(submission.state);
            text.push_str(&format!("  {blob_hash} {state}"));
            if let Some(seconds) = submission.time_to_settle {
                text.push_str(&format!(" in {seconds} s"));
            }
            text.push('\n');
            submissions.push(json!({
                "blobHash": blob_hash,
                "state": state,
                "createdAt": submission.created_at,
                "timeToSettle": submission.time_to_settle,
            }));
        }
        list.push(json!({
            "solver": solver,
            "submissions": submissions,
        }));
    }
    Ok(Output {
        text,
        json: Value::Array(list),
    })
}

fn submission_type_name(submission_type: SubmissionType) -> &'static str {
    match submission_type {
        SubmissionType::Intent => "intent",
        SubmissionType::Fee => "fee",
    }
}

fn submission_state_name(state: SubmissionState) -> &'static str {
    match state {
        SubmissionState::Open => "open",
        SubmissionState::Settled => "settled",
        SubmissionState::Void => "void",
    }
}

/// The time in Unix seconds.
fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Puts the submission in the pools again.
async fn submission_resend(
    global: &GlobalOptions,
    blob_hash: [u8; 32],
) -> Result<Output, CliError> {
    let (mut wallet, pools) = open_with_pools(global, blob_hash).await?;
    let resent = wallet.resend_submission(blob_hash).await?;
    let refused = refusals(&pools, &resent.refused);
    let mut text = format!(
        "submission {} in the pools again until {}\n",
        alloy::hex::encode(blob_hash),
        resent.expires_at
    );
    for (pool, error) in &refused {
        text.push_str(&format!("  {pool} refused it: {error}\n"));
    }
    Ok(Output {
        text,
        json: json!({
            "blobHash": alloy::hex::encode(blob_hash),
            "expiresAt": resent.expires_at,
            "refused": refused
                .iter()
                .map(|(pool, error)| json!({ "pool": pool, "error": error }))
                .collect::<Vec<_>>(),
        }),
    })
}

/// Asks the pools to drop the submission.
async fn submission_withdraw(
    global: &GlobalOptions,
    blob_hash: [u8; 32],
) -> Result<Output, CliError> {
    let (mut wallet, pools) = open_with_pools(global, blob_hash).await?;
    let failed = wallet.withdraw_submission(blob_hash).await?;
    let failed = refusals(&pools, &failed);
    let mut text = format!(
        "the pools were asked to drop the submission {}. A solver that has the submission can still fill it.\n",
        alloy::hex::encode(blob_hash)
    );
    for (pool, error) in &failed {
        text.push_str(&format!("  {pool} failed: {error}\n"));
    }
    Ok(Output {
        text,
        json: json!({
            "blobHash": alloy::hex::encode(blob_hash),
            "failed": failed
                .iter()
                .map(|(pool, error)| json!({ "pool": pool, "error": error }))
                .collect::<Vec<_>>(),
        }),
    })
}

/// The locator of each pool of an index that the wallet gives, with the error.
fn refusals<'a>(
    pools: &'a [PoolLocator],
    indices: &'a [(usize, String)],
) -> Vec<(String, &'a str)> {
    indices
        .iter()
        .map(|(index, error)| {
            let pool = pools
                .get(*index)
                .map_or_else(|| format!("pool {index}"), ToString::to_string);
            (pool, error.as_str())
        })
        .collect()
}

fn unmoved_json(unmoved: &[UnmovedResource]) -> Value {
    Value::Array(
        unmoved
            .iter()
            .map(|resource| {
                json!({
                    "commitment": to_hex(resource.commitment),
                    "kind": resource.kind.to_string(),
                    "reason": unmoved_reason(&resource.reason),
                })
            })
            .collect(),
    )
}

fn key_event_ids_json(ids: &[KeyEventId]) -> Value {
    Value::Array(
        ids.iter()
            .map(|id| json!({ "identity": id.identity, "sequenceNumber": id.sequence_number }))
            .collect(),
    )
}

/// Opens the wallet with the pools of `--pool`, else with the pools of the record of the submission `blob_hash`. Gives
/// the locators of the pools in their order.
async fn open_with_pools(
    global: &GlobalOptions,
    blob_hash: [u8; 32],
) -> Result<(CliWallet, Vec<PoolLocator>), CliError> {
    let (mut store, directory, home, deployment) = open_store(global)?;
    let mut global = global.clone();
    if global.pool.is_empty() {
        let record = store
            .transaction(|tx| tx.submissions())?
            .into_iter()
            .find(|record| record.blob_hash == blob_hash)
            .ok_or(Error::UnknownSubmission { blob_hash })?;
        for receipt in &record.receipts {
            let locator: PoolLocator = receipt.pool.parse()?;
            if !global.pool.contains(&locator) {
                global.pool.push(locator);
            }
        }
    }
    let parts = parts::wallet_parts(&global, home, deployment, &directory, Use::Pools).await?;
    Ok((Wallet::open(store, parts).await?, global.pool))
}

/// Opens the store and the wallet on the deployments in the store.
async fn open(global: &GlobalOptions, use_: Use) -> Result<CliWallet, CliError> {
    let (store, directory, home, deployment) = open_store(global)?;
    let parts = parts::wallet_parts(global, home, deployment, &directory, use_).await?;
    Ok(Wallet::open(store, parts).await?)
}

/// Opens the store, and gives its directory and the deployments of the wallet: those of `--deployment`, else those in
/// the store.
fn open_store(
    global: &GlobalOptions,
) -> Result<(SqlCipherStore, PathBuf, HomeDeployment, Deployment), CliError> {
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
    Ok((store, directory, home, deployment))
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
    for id in &report.cancelled_intents {
        text.push_str(&format!("intent {id} cancelled: its move settled\n"));
    }
    for id in &report.superseded {
        text.push_str(&format!(
            "key event {} of identity {} superseded: the home chain has another key event with its sequence number\n",
            id.sequence_number, id.identity
        ));
    }
    for id in &report.reverted_key_events {
        text.push_str(&format!(
            "key event {} of identity {} left the home chain: submit it again\n",
            id.sequence_number, id.identity
        ));
    }
    for id in &report.other_key_events {
        text.push_str(&format!(
            "key event {} of identity {} is on the home chain from another wallet: take it with `identity follow`\n",
            id.sequence_number, id.identity
        ));
    }
    for id in &report.moves {
        text.push_str(&format!(
            "move {id} sent for a late resource of an earlier key\n"
        ));
    }
    text.push_str(&unmoved_text(&report.unmoved));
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
    match report.rewind {
        Some(rewind) if rewind.from_deployment => text.push_str(
            "the chain had a reorg: the wallet read it again from the deployment block\n",
        ),
        Some(rewind) => text.push_str(&format!(
            "the chain had a reorg: the wallet read it again from block {}\n",
            rewind.first_block
        )),
        None => {}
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
            "cancelledIntents": report.cancelled_intents,
            "superseded": key_event_ids_json(&report.superseded),
            "revertedKeyEvents": key_event_ids_json(&report.reverted_key_events),
            "otherKeyEvents": key_event_ids_json(&report.other_key_events),
            "moves": report.moves,
            "unmoved": unmoved_json(&report.unmoved),
            "reorged": report.rewind.is_some(),
            "rewindFrom": report.rewind.map(|rewind| rewind.first_block),
            "rewindFromDeployment": report.rewind.is_some_and(|rewind| rewind.from_deployment),
            "nextBlock": next_block,
        }),
    }
}

#[cfg(test)]
mod tests {
    use anoma_wallet::scan::{Rewind, ScanReport};
    use serde_json::json;

    use super::scan_output;

    #[test]
    fn scan_output_states_the_first_block_that_the_wallet_read_again() {
        let report = |rewind| ScanReport {
            rewind,
            ..ScanReport::default()
        };
        let cases = [
            (None, None, json!(false), json!(null), json!(false)),
            (
                Some(Rewind {
                    first_block: 42,
                    from_deployment: false,
                }),
                Some("the chain had a reorg: the wallet read it again from block 42"),
                json!(true),
                json!(42),
                json!(false),
            ),
            (
                Some(Rewind {
                    first_block: 7,
                    from_deployment: true,
                }),
                Some("the chain had a reorg: the wallet read it again from the deployment block"),
                json!(true),
                json!(7),
                json!(true),
            ),
        ];
        for (rewind, line, reorged, from, from_deployment) in cases {
            let output = scan_output(&report(rewind));
            assert_eq!(
                output.text.lines().find(|text| text.contains("reorg")),
                line,
                "{rewind:?}"
            );
            assert_eq!(output.json["reorged"], reorged, "{rewind:?}");
            assert_eq!(output.json["rewindFrom"], from, "{rewind:?}");
            assert_eq!(
                output.json["rewindFromDeployment"], from_deployment,
                "{rewind:?}"
            );
        }
    }
}

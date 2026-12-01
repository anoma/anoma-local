//! The command-line wallet of anoma-local: each run opens the store, does one operation of the library and exits.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;

/// The command-line wallet of anoma-local.
#[derive(Debug, Parser)]
#[command(name = "anoma-wallet", version, about)]
struct Cli {
    #[command(flatten)]
    global: GlobalOptions,
}

/// The options of each command. Secrets come only from a prompt or from a file that an option names (FR-021).
#[derive(Debug, clap::Args)]
#[expect(
    dead_code,
    reason = "the commands of the user stories read the options"
)]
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

    /// Prints JSON in place of text for people.
    #[arg(long)]
    json: bool,
}

fn main() -> ExitCode {
    let Cli { global: _ } = Cli::parse();
    ExitCode::SUCCESS
}

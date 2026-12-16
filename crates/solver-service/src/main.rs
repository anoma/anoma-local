//! The solver service of anoma-local: `anoma-solver run` announces the solver and runs a round at each new block of the
//! settlement chain, until SIGINT or SIGTERM, and `anoma-solver announce` announces it once (contracts/cli.md, The
//! solver).

use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use alloy::providers::{DynProvider, Provider};
use anoma_arm::field::to_bytes;
use anoma_discovery::DiscoveryPublicKeys;
use anoma_solver_service::announcement::AnnouncementReport;
use anoma_solver_service::config::RunOptions;
use anoma_solver_service::round::{NotSent, RoundReport, SolverIdentity};
use clap::{Parser, Subcommand};
use serde_json::{Value, json};
use tokio::sync::Notify;
use tokio::sync::broadcast::error::RecvError;

/// The solver service of anoma-local.
#[derive(Debug, Parser)]
#[command(name = "anoma-solver", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Announces the solver and runs a round at the start, then runs a round at each new block of the settlement chain
    /// and announces the solver each time half of the pool lifetime passes, until SIGINT or SIGTERM.
    Run(RunOptions),
    /// Announces the solver in each pool once.
    Announce(RunOptions),
}

type RunError = Box<dyn std::error::Error + Send + Sync>;

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Run(options) => run_until_stopped(options),
        Command::Announce(options) => {
            let result = tokio::runtime::Runtime::new()
                .map_err(RunError::from)
                .and_then(|runtime| runtime.block_on(announce(options)));
            match result {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => fail(error.as_ref()),
            }
        }
    }
}

/// Runs the service on a thread of its own, because a round blocks its thread while it verifies and proves, and waits
/// on this thread for SIGINT or SIGTERM.
fn run_until_stopped(options: RunOptions) -> ExitCode {
    let (stopped, service_stop) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let result = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(RunError::from)
            .and_then(|runtime| runtime.block_on(run(options)));
        // The receiver is gone only after a signal, when the process exits.
        let _ = stopped.send(result);
    });
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => return fail(&error),
    };
    let result = runtime.block_on(async {
        tokio::select! {
            result = stop_signal() => result.map_err(RunError::from),
            result = service_stop => result.unwrap_or_else(|_| Err("the service stopped".into())),
        }
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(error.as_ref()),
    }
}

/// Starts the service, prints its identity, announces the solver, then runs a round at the start and at each new
/// block, and announces the solver again when it is due. It returns only on an error at the start or of the block
/// watcher.
async fn run(options: RunOptions) -> Result<(), RunError> {
    let mut started = options.start().await?;
    print(
        &identity_output(&started.service.identity().await?),
        options.json,
    );
    let report = started.service.announce().await?;
    print(&announcement_output(&report), options.json);
    let blocks = NewBlocks {
        provider: started.provider,
        subscribe: options.rpc_url.starts_with("ws://") || options.rpc_url.starts_with("wss://"),
        poll_interval: options.poll_interval.map(Duration::from_millis),
    };
    let new_block = Arc::new(Notify::new());
    let mut watcher = tokio::spawn(blocks.watch(Arc::clone(&new_block)));
    new_block.notify_one();
    loop {
        tokio::select! {
            () = new_block.notified() => {}
            () = until(started.service.next_announcement()) => {
                match started.service.announce().await {
                    Ok(report) => print(&announcement_output(&report), options.json),
                    Err(error) => eprintln!("error: the announcement fails: {error}"),
                }
                continue;
            }
            result = &mut watcher => return result?,
        }
        match started.service.round().await {
            Ok(report) => print(&report_output(&report), options.json),
            Err(error) => eprintln!("error: the round fails: {error}"),
        }
    }
}

/// Starts the service and announces the solver once. It fails if no pool takes the announcement.
async fn announce(options: RunOptions) -> Result<(), RunError> {
    let mut started = options.start().await?;
    let report = started.service.announce().await?;
    print(&announcement_output(&report), options.json);
    if report.pool_errors.len() == options.pool.len() {
        return Err("no pool takes the announcement".into());
    }
    Ok(())
}

/// Waits until the Unix time in seconds, or forever if there is none.
async fn until(time: Option<u64>) {
    let Some(time) = time else {
        return std::future::pending().await;
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    tokio::time::sleep(Duration::from_secs(time.saturating_sub(now))).await;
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

/// Text for people and JSON of one output line.
struct Output {
    text: String,
    json: Value,
}

fn print(output: &Output, json: bool) {
    if json {
        println!("{}", output.json);
    } else {
        println!("{}", output.text);
    }
}

/// The line of the identity of the solver, with its payload keys in the form of `anoma-wallet --solver`.
fn identity_output(identity: &SolverIdentity) -> Output {
    let payload_keys: String = identity
        .payload_keys
        .to_fields()
        .into_iter()
        .map(|field| alloy::hex::encode(to_bytes(field)))
        .collect();
    let payload_keys = format!("0x{payload_keys}");
    Output {
        text: format!(
            "solver identity {} {}, payload keys {payload_keys}, gas address {}",
            identity.index, identity.identifier_string, identity.gas_address
        ),
        json: json!({
            "identity": identity.index,
            "identifierString": identity.identifier_string.to_string(),
            "payloadKeys": payload_keys,
            "gasAddress": identity.gas_address.to_string(),
        }),
    }
}

/// The line of a round.
fn report_output(report: &RoundReport) -> Output {
    let not_sent = match &report.not_sent {
        Some(NotSent::Spent) => json!("spent"),
        Some(NotSent::Reverts(error)) => json!({ "reverts": error.to_string() }),
        None => Value::Null,
    };
    Output {
        text: report.to_string(),
        json: json!({
            "listed": report.listed,
            "copies": report.copies,
            "tooLarge": report.too_large,
            "overLimit": report.over_limit,
            "read": report.read,
            "poolErrors": pool_errors(&report.pool_errors),
            "solved": report.solved,
            "skipped": report.skipped,
            "filled": report.filled,
            "sent": report.sent.map(|hash| hash.to_string()),
            "notSent": not_sent,
        }),
    }
}

/// The line of an announcement.
fn announcement_output(report: &AnnouncementReport) -> Output {
    Output {
        text: report.to_string(),
        json: json!({
            "sequenceNumber": report.sequence_number,
            "poolErrors": pool_errors(&report.pool_errors),
        }),
    }
}

fn pool_errors(errors: &[(usize, String)]) -> Vec<Value> {
    errors
        .iter()
        .map(|(pool, error)| json!({ "pool": pool, "error": error }))
        .collect()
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

/// The new blocks of the settlement chain: by a subscription on a WebSocket URL, else by the polling block watcher.
struct NewBlocks {
    provider: DynProvider,
    subscribe: bool,
    poll_interval: Option<Duration>,
}

impl NewBlocks {
    /// Notifies `new_block` at each new block. A notification waits for the round, so the blocks that come during one
    /// round start one round. It returns only on an error.
    async fn watch(self, new_block: Arc<Notify>) -> Result<(), RunError> {
        if self.subscribe {
            let mut subscription = self.provider.subscribe_blocks().await?;
            loop {
                match subscription.recv().await {
                    Ok(_) | Err(RecvError::Lagged(_)) => new_block.notify_one(),
                    Err(RecvError::Closed) => return Err("the block subscription closed".into()),
                }
            }
        }
        let mut poller = self.provider.watch_blocks().await?;
        if let Some(interval) = self.poll_interval {
            poller = poller.with_poll_interval(interval);
        }
        let mut channel = poller.spawn();
        loop {
            match channel.recv().await {
                Ok(hashes) if hashes.is_empty() => {}
                Ok(_) | Err(RecvError::Lagged(_)) => new_block.notify_one(),
                Err(RecvError::Closed) => return Err("the block watcher stopped".into()),
            }
        }
    }
}

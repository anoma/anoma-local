//! The options of the rounds that the options of `anoma-solver run` give (contracts/cli.md, The solver).

use std::time::Duration;

use anoma_solver::cp_sat::TIME_LIMIT;
use anoma_solver_service::config::RunOptions;
use anoma_solver_service::round::RoundOptions;
use clap::Parser;

#[derive(Parser)]
struct Run {
    #[command(flatten)]
    options: RunOptions,
}

/// Each required option of `run`. No test reads the files or connects to the RPC or the pool.
const REQUIRED: [&str; 15] = [
    "anoma-solver",
    "--store-secret-file",
    "store.secret",
    "--rpc-url",
    "http://127.0.0.1:1",
    "--pool",
    "ws://127.0.0.1:1@http://127.0.0.1:1",
    "--pool-lifetime",
    "60",
    "--private-key-file",
    "gas.key",
    "--circuits",
    "circuits",
    "--wrap-keys",
    "wrap-keys",
];

/// The options of the rounds of the required options and `arguments`, with no minimum fee.
fn round_options(arguments: &[&str]) -> anyhow::Result<RoundOptions> {
    let run = Run::try_parse_from(REQUIRED.iter().chain(arguments))?;
    Ok(run.options.round_options(Vec::new()))
}

#[test]
fn matcher_time_limit_gives_the_time_limit_of_the_matcher_of_each_round() -> anyhow::Result<()> {
    assert_eq!(
        round_options(&["--matcher-time-limit", "2500"])?.matcher_time_limit,
        Duration::from_millis(2500)
    );
    assert_eq!(
        round_options(&[])?.matcher_time_limit,
        TIME_LIMIT,
        "the default is the time limit of the default matcher"
    );
    Ok(())
}

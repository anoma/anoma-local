//! The exit codes and the global options of the `anoma-wallet` command (contracts/cli.md).

use std::process::{Command, Output};

use anyhow::{Context, Result, ensure};

fn wallet(arguments: &[&str], environment: &[(&str, &str)]) -> Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_anoma-wallet"))
        .args(arguments)
        .env_clear()
        .envs(environment.iter().copied())
        .output()
        .context("cannot run anoma-wallet")
}

#[test]
fn exits_with_the_code_of_the_contract() -> Result<()> {
    let cases: [(&str, &[&str], i32); 6] = [
        ("help", &["--help"], 0),
        ("version", &["--version"], 0),
        (
            "global options",
            &[
                "--store",
                "wallet",
                "--rpc-url",
                "http://127.0.0.1:8545",
                "--json",
            ],
            0,
        ),
        ("unknown option", &["--unknown"], 2),
        (
            "blossom without relay",
            &["--pool-blossom", "http://127.0.0.1:3000"],
            2,
        ),
        (
            "lifetime not a number",
            &[
                "--pool-relay",
                "ws://127.0.0.1:7777",
                "--pool-lifetime",
                "day",
            ],
            2,
        ),
    ];
    for (name, arguments, code) in cases {
        let output = wallet(arguments, &[])?;
        ensure!(
            output.status.code() == Some(code),
            "{name}: expected exit code {code}, got {output:?}"
        );
    }
    Ok(())
}

#[test]
fn help_names_each_global_option() -> Result<()> {
    let output = wallet(&["--help"], &[])?;
    let help = String::from_utf8(output.stdout).context("the help is not UTF-8")?;
    for option in [
        "--store",
        "--store-secret-file",
        "--rpc-url",
        "--home-rpc-url",
        "--deployment",
        "--pool-relay",
        "--pool-blossom",
        "--pool-lifetime",
        "--solver",
        "--json",
    ] {
        ensure!(help.contains(option), "the help does not name {option}");
    }
    Ok(())
}

#[test]
fn reads_the_relays_from_the_environment() -> Result<()> {
    let output = wallet(
        &["--pool-blossom", "http://127.0.0.1:3000"],
        &[(
            "ANOMA_POOL_RELAYS",
            "ws://127.0.0.1:7777,ws://127.0.0.1:7778",
        )],
    )?;
    ensure!(output.status.code() == Some(0), "{output:?}");
    Ok(())
}

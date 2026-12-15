//! The options and the exit codes of `anoma-solver run` (contracts/cli.md, The solver). The tests on anvil are behind
//! `slow-tests`: they need forge and anvil.

use std::path::PathBuf;
use std::process::{Command, Output};

use alloy::signers::local::PrivateKeySigner;
use anyhow::Context;
use tempfile::TempDir;

fn solver(arguments: &[&str]) -> anyhow::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_anoma-solver"))
        .args(arguments)
        .env_clear()
        .output()
        .context("cannot run anoma-solver")
}

/// The files and the directories of the options of `run`, with a store directory that holds no store.
struct Files {
    work: TempDir,
}

impl Files {
    fn new() -> anyhow::Result<Self> {
        let work = TempDir::new()?;
        std::fs::create_dir(work.path().join("circuits"))?;
        std::fs::create_dir(work.path().join("wrap-keys"))?;
        std::fs::create_dir(work.path().join("store"))?;
        std::fs::write(work.path().join("store.secret"), "secret\n")?;
        let key = alloy::hex::encode(PrivateKeySigner::random().to_bytes());
        std::fs::write(work.path().join("gas.key"), format!("0x{key}\n"))?;
        Ok(Self { work })
    }

    fn path(&self, name: &str) -> PathBuf {
        self.work.path().join(name)
    }

    /// The options of `run` with each required option, and an RPC and a pool that do not answer.
    fn run_options(&self) -> Vec<String> {
        let path = |name| self.path(name).display().to_string();
        [
            "run",
            "--store",
            &path("store"),
            "--store-secret-file",
            &path("store.secret"),
            "--rpc-url",
            "http://127.0.0.1:1",
            "--pool",
            "ws://127.0.0.1:1@http://127.0.0.1:1",
            "--pool-lifetime",
            "60",
            "--private-key-file",
            &path("gas.key"),
            "--circuits",
            &path("circuits"),
            "--wrap-keys",
            &path("wrap-keys"),
        ]
        .map(str::to_owned)
        .to_vec()
    }

    /// Runs `run` with the options, after it drops each option in `drop` with its value and adds `add`.
    fn run(&self, drop: &[&str], add: &[&str]) -> anyhow::Result<Output> {
        let mut arguments = Vec::new();
        let mut options = self.run_options().into_iter();
        while let Some(option) = options.next() {
            if drop.contains(&option.as_str()) {
                options.next();
            } else {
                arguments.push(option);
            }
        }
        arguments.extend(add.iter().map(|argument| (*argument).to_owned()));
        solver(&arguments.iter().map(String::as_str).collect::<Vec<_>>())
    }
}

#[test]
fn anoma_solver_exits_with_2_on_a_usage_error() -> anyhow::Result<()> {
    let files = Files::new()?;
    let keystore = files.path("gas.json").display().to_string();
    let password = files.path("gas.password").display().to_string();
    let issuer = "anoma:1:eip155:31337:0x0000000000000000000000000000000000000002";
    let cases: [(&str, &[&str], &[&str]); 10] = [
        ("unknown option", &[], &["--unknown"]),
        ("no store secret file", &["--store-secret-file"], &[]),
        ("no pool", &["--pool"], &[]),
        ("no pool lifetime", &["--pool-lifetime"], &[]),
        ("no gas key", &["--private-key-file"], &[]),
        (
            "two gas keys",
            &[],
            &[
                "--keystore",
                &keystore,
                "--keystore-password-file",
                &password,
            ],
        ),
        (
            "keystore without password",
            &["--private-key-file"],
            &["--keystore", &keystore],
        ),
        (
            "pool without Blossom server",
            &[],
            &["--pool", "ws://127.0.0.1:1"],
        ),
        (
            "minimum fee of another type",
            &[],
            &["--minimum-fee", &format!("swap:{issuer}:1")],
        ),
        (
            "minimum fee with no quantity",
            &[],
            &["--minimum-fee", &format!("intent:{issuer}")],
        ),
    ];
    for (name, drop, add) in cases {
        let output = files.run(drop, add)?;
        assert_eq!(output.status.code(), Some(2), "{name}: {output:?}");
    }
    for (name, arguments) in [("no command", &[][..]), ("run alone", &["run"][..])] {
        assert_eq!(solver(arguments)?.status.code(), Some(2), "{name}");
    }
    assert_eq!(solver(&["--help"])?.status.code(), Some(0));
    assert_eq!(solver(&["--version"])?.status.code(), Some(0));
    Ok(())
}

#[test]
fn anoma_solver_exits_with_1_and_one_line_that_names_the_item_on_an_error_at_the_start()
-> anyhow::Result<()> {
    let files = Files::new()?;
    let short_key = "0x1234";
    std::fs::write(files.path("short.key"), short_key)?;
    let missing = files.path("missing").display().to_string();
    let short = files.path("short.key").display().to_string();
    let store = files.path("store").display().to_string();
    let cases: [(&[&str], &[&str], &str); 4] = [
        (
            &["--private-key-file"],
            &["--private-key-file", &missing],
            "missing",
        ),
        (
            &["--private-key-file"],
            &["--private-key-file", &short],
            "short.key",
        ),
        (&["--circuits"], &["--circuits", &missing], "--circuits"),
        (&[], &[], "anoma-wallet --store"),
    ];
    for (drop, add, item) in cases {
        let output = files.run(drop, add)?;
        let error = String::from_utf8(output.stderr)?;
        assert_eq!(output.status.code(), Some(1), "{item}: {error}");
        assert_eq!(error.lines().count(), 1, "{item}: {error}");
        assert!(error.contains(item), "the error names {item}: {error}");
        assert!(
            !error.contains(&short_key[2..]),
            "the error does not show the key: {error}"
        );
    }
    assert!(
        String::from_utf8(files.run(&[], &[])?.stderr)?.contains(&store),
        "the error names the store directory"
    );

    std::fs::write(files.path("store").join("wallet.db"), "")?;
    std::fs::remove_file(files.path("store.secret"))?;
    let output = files.run(&[], &[])?;
    let error = String::from_utf8(output.stderr)?;
    assert_eq!(output.status.code(), Some(1), "{error}");
    assert!(error.contains("store.secret"), "{error}");
    Ok(())
}

#[cfg(feature = "slow-tests")]
mod anvil {
    //! `run` on anvil, with a relay and a Blossom server in this process: it prints the identity of the solver and a
    //! line for each round, runs a round at each new block, and exits with 0 on SIGTERM.

    use std::process::Stdio;
    use std::sync::Arc;
    use std::time::Duration;

    use alloy::providers::ext::AnvilApi;
    use anoma_arm::field::to_bytes;
    use anoma_bindings::deployments::Deployment;
    use anoma_discovery::{DiscoveryPublicKeys, GrumpkinSecretKeys};
    use anoma_integration_test::chain::{ANVIL_CHAIN_ID, Chain};
    use anoma_integration_test::pool::{blossom, relay};
    use anoma_intent_pool::MemoryIntentPool;
    use anoma_prover::cli_prover::CliProver;
    use anoma_wallet::chain::RpcChainReader;
    use anoma_wallet::derivation::RecoveryPhrase;
    use anoma_wallet::resolver::RpcKeyStateReader;
    use anoma_wallet::store::SqlCipherStore;
    use anoma_wallet::{Wallet, WalletParts};
    use tokio::io::{AsyncBufReadExt, BufReader, Lines};
    use tokio::process::{Child, ChildStdout};

    use anyhow::ensure;

    use super::*;

    /// How long the test waits for a line of the solver.
    const LINE_TIMEOUT: Duration = Duration::from_secs(60);

    const BLOCK_RANGE: u64 = 10_000;

    /// The variables that nargo and bb need: the tools, and the home directory, which holds the reference string of bb.
    const PROVER_ENVIRONMENT: [&str; 4] = ["PATH", "HOME", "NARGO", "BB"];

    #[tokio::test(flavor = "multi_thread")]
    async fn run_polls_for_new_blocks_on_an_http_url_and_exits_with_0_on_sigterm()
    -> anyhow::Result<()> {
        run_rounds(|chain| (chain.http_url(), vec!["--poll-interval", "100"])).await
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn run_subscribes_to_new_blocks_on_a_websocket_url_and_exits_with_0_on_sigterm()
    -> anyhow::Result<()> {
        run_rounds(|chain| (chain.ws_url(), Vec::new())).await
    }

    /// Runs the solver on the RPC URL and the options of `rpc`, reads its first lines, mines a block, and stops it.
    async fn run_rounds(rpc: impl Fn(&Chain) -> (String, Vec<&'static str>)) -> anyhow::Result<()> {
        let files = Files::new()?;
        let chain = Chain::deploy_with_mock_verifier(files.work.path(), ANVIL_CHAIN_ID).await?;
        let phrase = RecoveryPhrase::generate();
        create_store(&files, &chain, &phrase).await?;
        let relay = relay().await?;
        let pool = format!("{}@{}", relay.url().await, blossom().await?);
        let (url, extra) = rpc(&chain);

        let circuits = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../circuits");
        let mut arguments = files.run_options();
        for (option, value) in [
            ("--rpc-url", url),
            ("--pool", pool),
            ("--circuits", circuits.display().to_string()),
        ] {
            let index = arguments
                .iter()
                .position(|argument| argument == option)
                .with_context(|| format!("the options of run have no {option}"))?;
            arguments[index + 1] = value;
        }
        let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_anoma-solver"))
            .args(&arguments)
            .args(&extra)
            .env_clear()
            .envs(
                PROVER_ENVIRONMENT
                    .iter()
                    .filter_map(|name| std::env::var_os(name).map(|value| (name, value))),
            )
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let mut lines = BufReader::new(child.stdout.take().context("no stdout")?).lines();

        let checked = check_lines(&mut lines, &chain, &phrase).await;
        if checked.is_ok() {
            stop(&mut child).await?;
        } else {
            child.start_kill()?;
        }
        let status = child.wait().await?;
        let mut stderr = String::new();
        if let Some(mut pipe) = child.stderr.take() {
            tokio::io::AsyncReadExt::read_to_string(&mut pipe, &mut stderr).await?;
        }
        checked.with_context(|| format!("the standard error of the solver: {stderr}"))?;
        assert_eq!(status.code(), Some(0), "{stderr}");
        assert_eq!(stderr, "", "a run with no error writes no error");
        Ok(())
    }

    /// Checks the identity line, the line of the first round, and the line of the round of a new block.
    async fn check_lines(
        lines: &mut Lines<BufReader<ChildStdout>>,
        chain: &Chain,
        phrase: &RecoveryPhrase,
    ) -> anyhow::Result<()> {
        let identity = next_line(lines).await?;
        let keys = phrase
            .internal_identity(0, 0)?
            .grumpkin_secret_keys()
            .public_keys();
        let digits: String = keys
            .to_fields()
            .into_iter()
            .map(|field| alloy::hex::encode(to_bytes(field)))
            .collect();
        assert!(
            identity.starts_with("solver identity 0 anoma:")
                && identity.contains(&format!("payload keys 0x{digits}")),
            "{identity}"
        );
        let first = next_line(lines).await?;
        assert_eq!(
            first,
            "listed 0, copies 0, too large 0, over the limit 0, read 0; filled 0"
        );

        chain.provider().anvil_mine(Some(1), None).await?;
        let second = next_line(lines).await?;
        assert_eq!(
            second,
            "listed 0, copies 0, too large 0, over the limit 0, read 0; no new submission and no new nullifier; \
             filled 0",
            "a new block starts a round"
        );

        Ok(())
    }
    /// The wallet store of the solver in the store directory of `files`, with the identity 0 of `phrase`.
    async fn create_store(
        files: &Files,
        chain: &Chain,
        phrase: &RecoveryPhrase,
    ) -> anyhow::Result<()> {
        let store =
            SqlCipherStore::create(&files.path("store").join("wallet.db"), "secret".as_bytes())?;
        let parts = WalletParts {
            key_states: RpcKeyStateReader::new(chain.provider(), 0, BLOCK_RANGE),
            chain: RpcChainReader::new(chain.provider(), *chain.verifier.address(), BLOCK_RANGE),
            pool: MemoryIntentPool::new(Duration::from_secs(60)),
            prover: Arc::new(CliProver::from_env(
                files.path("circuits"),
                files.path("prover"),
            )),
            home: chain.home,
            deployment: Deployment {
                verifier: chain.deployment,
                deployment_block: 0,
            },
            solver: GrumpkinSecretKeys::random().public_keys(),
        };
        let mut wallet = Wallet::create(store, parts).await?;
        wallet.create_identity(phrase)?;
        Ok(())
    }

    async fn next_line(lines: &mut Lines<BufReader<ChildStdout>>) -> anyhow::Result<String> {
        tokio::time::timeout(LINE_TIMEOUT, lines.next_line())
            .await
            .context("the solver prints no line in time")??
            .context("the solver closed its output")
    }

    async fn stop(child: &mut Child) -> anyhow::Result<()> {
        let pid = child.id().context("the solver has exited")?;
        let status = tokio::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status()
            .await?;
        ensure!(status.success(), "kill -TERM {pid} fails");
        Ok(())
    }
}

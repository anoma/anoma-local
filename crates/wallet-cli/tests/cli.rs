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
    let cases: [(&str, &[&str], i32); 7] = [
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
        (
            "give without quantity",
            &[
                "intent",
                "new",
                "--from",
                "0",
                "--give",
                "anoma:1:eip155:31337:0x0000000000000000000000000000000000000002",
                "--want",
                "anoma:1:eip155:31337:0x0000000000000000000000000000000000000003:1",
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

/// A deployment file of the anvil chain, which is the home chain and the settlement chain.
const DEPLOYMENT: &str = r#"{
  "version": 1,
  "homeChain": {
    "chainId": 31337,
    "factory": "0x5FbDB2315678afecb367f032d93F642f64180aa3",
    "implementation": "0xe7f1725E7734CE288F8367e1Bb143E90bb3F0512"
  },
  "settlementChain": {
    "chainId": 31337,
    "verifier": "0x9fE46736679d2D9a65F0992F2272dE9f3c7fa6e0",
    "deploymentBlock": 0
  }
}"#;

/// The words of a valid phrase that is not the phrase of the store.
const OTHER_PHRASE: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon \
    abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon art";

/// A store directory, its secret file and the deployment file, with no RPC.
struct Store {
    directory: tempfile::TempDir,
}

impl Store {
    fn new() -> Result<Self> {
        let directory = tempfile::TempDir::new()?;
        std::fs::write(
            directory.path().join("secret"),
            "correct horse battery staple\n",
        )?;
        std::fs::write(directory.path().join("deployment.json"), DEPLOYMENT)?;
        Ok(Self { directory })
    }

    fn path(&self, name: &str) -> String {
        self.directory.path().join(name).display().to_string()
    }

    /// Runs a command on the store, offline.
    fn run(&self, command: &[&str]) -> Result<Output> {
        let (store, secret, deployment) = (
            self.path("wallet"),
            self.path("secret"),
            self.path("deployment.json"),
        );
        let mut arguments = vec![
            "--store",
            store.as_str(),
            "--store-secret-file",
            secret.as_str(),
            "--deployment",
            deployment.as_str(),
        ];
        arguments.extend_from_slice(command);
        wallet(&arguments, &[])
    }

    /// Runs a command with `--json` and gives its JSON output; the command must succeed.
    fn json(&self, command: &[&str]) -> Result<serde_json::Value> {
        let mut arguments = vec!["--json"];
        arguments.extend_from_slice(command);
        let output = self.run(&arguments)?;
        ensure!(output.status.success(), "{command:?} failed: {output:?}");
        Ok(serde_json::from_slice(&output.stdout)?)
    }
}

/// The one line of standard error of a command that fails with exit code 1.
fn error_line(output: &Output) -> Result<String> {
    ensure!(
        output.status.code() == Some(1),
        "expected exit code 1, got {output:?}"
    );
    let stderr = String::from_utf8(output.stderr.clone())?;
    ensure!(
        stderr.lines().count() == 1,
        "expected one line on standard error, got {stderr:?}"
    );
    ensure!(stderr.starts_with("error: "), "{stderr:?}");
    Ok(stderr)
}

#[test]
fn identity_new_shows_the_phrase_one_time_and_the_identifier_string_with_the_inception()
-> Result<()> {
    let store = Store::new()?;
    let output = store.run(&["identity", "new"])?;
    ensure!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout)?;
    let phrase = text
        .lines()
        .find(|line| line.split_whitespace().count() == 24)
        .context("the output has no line of 24 words")?;
    ensure!(
        text.matches(phrase).count() == 1,
        "the output shows the phrase more than one time"
    );
    let identifier_string = text
        .lines()
        .find_map(|line| line.strip_prefix("identity 0: "))
        .context("the output has no identifier string of identity 0")?;
    // The version, the home chain, the identifier and the inception.
    ensure!(
        identifier_string.starts_with("anoma:1:eip155:31337:0x"),
        "{identifier_string}"
    );
    ensure!(
        identifier_string.split(':').count() == 6,
        "{identifier_string}"
    );
    ensure!(
        std::fs::exists(store.path("wallet/wallet.db"))?
            && std::fs::exists(store.path("wallet/wallet.db.header.json"))?,
        "identity new writes the store and its header to the store directory"
    );

    // The phrase is not in the store and not in the output of the other commands.
    let list = store.run(&["identity", "list"])?;
    ensure!(list.status.success(), "{list:?}");
    ensure!(!String::from_utf8(list.stdout)?.contains(phrase));
    let show = store.json(&["identity", "show", "0"])?;
    ensure!(show["identifierString"] == identifier_string, "{show}");
    ensure!(show["hasAccount"] == false, "{show}");

    // A second store at the same place is an error, and keeps the first.
    error_line(&store.run(&["identity", "new"])?)?;
    ensure!(store.json(&["identity", "list"])?.as_array().map(Vec::len) == Some(1));
    Ok(())
}

#[test]
fn identity_add_takes_the_phrase_from_a_file() -> Result<()> {
    let store = Store::new()?;
    let new = store.json(&["identity", "new"])?;
    let phrase = new["phrase"].as_str().context("no phrase in the JSON")?;
    std::fs::write(store.path("phrase"), format!("{phrase}\n"))?;
    let phrase_file = store.path("phrase");

    let added = store.json(&["identity", "add", "--phrase-file", &phrase_file])?;
    ensure!(added["identity"] == 1, "{added}");
    ensure!(
        added["identifierString"] != new["identifierString"],
        "{added}"
    );

    std::fs::write(store.path("other"), OTHER_PHRASE)?;
    let other_file = store.path("other");
    let line = error_line(&store.run(&["identity", "add", "--phrase-file", &other_file])?)?;
    ensure!(
        line.contains("identity 0"),
        "the error names the identity of the phrase: {line}"
    );

    let identities = store.json(&["identity", "list"])?;
    ensure!(
        identities.as_array().map(Vec::len) == Some(2),
        "{identities}"
    );
    ensure!(identities[1]["sequenceNumber"] == 0, "{identities}");
    Ok(())
}

#[test]
fn issuer_new_shows_the_phrase_one_time_with_the_warning_and_creates_the_issuer_identity()
-> Result<()> {
    let store = Store::new()?;
    let output = store.run(&["issuer", "new"])?;
    ensure!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout)?;
    let phrase = text
        .lines()
        .find(|line| line.split_whitespace().count() == 24)
        .context("the output has no line of 24 words")?;
    ensure!(
        text.matches(phrase).count() == 1,
        "the output shows the phrase more than one time"
    );
    for words in ["steals the issuer key", "no limit", "no rotation"] {
        ensure!(
            text.contains(words),
            "the warning of FR-019 says {words:?}: {text}"
        );
    }
    let identifier_string = text
        .lines()
        .find_map(|line| line.strip_prefix("identity 0: "))
        .context("the output has no identifier string of identity 0")?;
    ensure!(
        identifier_string.starts_with("anoma:1:eip155:31337:0x")
            && identifier_string.split(':').count() == 6,
        "the identifier string has the inception: {identifier_string}"
    );
    ensure!(
        std::fs::exists(store.path("wallet/wallet.db"))?,
        "issuer new writes a new store"
    );

    // In a store with an owner identity, the issuer identity takes the next index.
    let other = Store::new()?;
    other.json(&["identity", "new"])?;
    let issuer = other.json(&["issuer", "new"])?;
    ensure!(issuer["identity"] == 1, "{issuer}");
    ensure!(
        issuer["phrase"]
            .as_str()
            .is_some_and(|phrase| phrase.split_whitespace().count() == 24),
        "{issuer}"
    );
    ensure!(
        issuer["warning"]
            .as_str()
            .is_some_and(|warning| warning.contains("no rotation")),
        "{issuer}"
    );
    let identities = other.json(&["identity", "list"])?;
    ensure!(
        identities[0]["kind"] == "owner" && identities[1]["kind"] == "issuer",
        "{identities}"
    );
    ensure!(
        !serde_json::to_string(&identities)?
            .contains(issuer["phrase"].as_str().context("no phrase in the JSON")?),
        "the phrase is not in the store"
    );

    // A wrong store secret is an error of the operation, and the store keeps its identities.
    std::fs::write(other.path("secret"), "wrong")?;
    error_line(&other.run(&["issuer", "new"])?)?;
    std::fs::write(other.path("secret"), "correct horse battery staple\n")?;
    ensure!(other.json(&["identity", "list"])?.as_array().map(Vec::len) == Some(2));
    Ok(())
}

#[test]
fn mint_fails_with_one_line_that_names_the_missing_option() -> Result<()> {
    let store = Store::new()?;
    let issuer = store.json(&["issuer", "new"])?;
    let to = issuer["identifierString"]
        .as_str()
        .context("no identifier string in the JSON")?;
    let mint = [
        "mint",
        "--issuer",
        "0",
        "--to",
        to,
        "--quantity",
        "5",
        "--fee",
        "1",
    ];
    let line = error_line(&store.run(&mint)?)?;
    ensure!(
        line.contains("--pool-relay"),
        "the error does not name --pool-relay: {line}"
    );
    for (name, arguments) in [
        ("quantity not a number", ["--quantity", "five"]),
        ("negative fee", ["--fee", "-1"]),
    ] {
        let mut command = mint.to_vec();
        let position = command
            .iter()
            .position(|argument| *argument == arguments[0])
            .context("the option is in the command")?;
        command[position + 1] = arguments[1];
        let output = store.run(&command)?;
        ensure!(
            output.status.code() == Some(2),
            "{name}: expected exit code 2, got {output:?}"
        );
    }
    Ok(())
}

#[test]
fn intent_list_shows_no_intent_in_a_new_store() -> Result<()> {
    let store = Store::new()?;
    store.json(&["identity", "new"])?;
    let intents = store.json(&["intent", "list"])?;
    ensure!(intents.as_array().map(Vec::len) == Some(0), "{intents}");
    let output = store.run(&["intent", "list"])?;
    ensure!(output.status.success(), "{output:?}");
    ensure!(output.stdout.is_empty(), "{output:?}");
    Ok(())
}

#[test]
fn an_error_is_one_line_that_names_the_item() -> Result<()> {
    let store = Store::new()?;
    let line = error_line(&store.run(&["identity", "list"])?)?;
    ensure!(
        line.contains("identity new"),
        "a missing store tells how to create it: {line}"
    );

    store.json(&["identity", "new"])?;
    let cases: [(&[&str], &str); 5] = [
        (&["identity", "show", "5"], "5"),
        (&["scan"], "--rpc-url"),
        (&["balance", "5"], "5"),
        (
            &[
                "transfer",
                "--from",
                "0",
                "--to",
                "anoma:1:eip155:31337:0x0000000000000000000000000000000000000001",
                "--kind",
                "anoma:1:eip155:31337:0x0000000000000000000000000000000000000002",
                "--quantity",
                "1",
                "--fee",
                "1",
            ],
            "--pool-relay",
        ),
        (
            &[
                "intent",
                "new",
                "--from",
                "0",
                "--give",
                "anoma:1:eip155:31337:0x0000000000000000000000000000000000000002:5",
                "--want",
                "anoma:1:eip155:31337:0x0000000000000000000000000000000000000003:3",
            ],
            "--pool-relay",
        ),
    ];
    for (command, item) in cases {
        let line = error_line(&store.run(command)?)?;
        ensure!(
            line.contains(item),
            "{command:?}: the error does not name {item}: {line}"
        );
    }

    // A wrong store secret is an error of the operation.
    std::fs::write(store.path("secret"), "wrong")?;
    error_line(&store.run(&["identity", "list"])?)?;
    Ok(())
}

#[test]
fn no_option_and_no_environment_variable_takes_a_secret() -> Result<()> {
    for command in [
        &["--help"][..],
        &["identity", "add", "--help"],
        &["intent", "new", "--help"],
        &["issuer", "new", "--help"],
        &["mint", "--help"],
        &["restore", "--help"],
    ] {
        let output = wallet(command, &[])?;
        ensure!(output.status.success(), "{output:?}");
        let help = String::from_utf8(output.stdout)?;
        for word in help.split(|c: char| c.is_whitespace() || "[]=,".contains(c)) {
            let lower = word.to_lowercase();
            let names_a_secret = ["secret", "phrase", "password", "private-key", "private_key"]
                .iter()
                .any(|secret| lower.contains(secret));
            let option =
                word.starts_with("--") || word.starts_with("ANOMA_") || word.starts_with("ETH_");
            if option && names_a_secret {
                ensure!(
                    lower.ends_with("-file") || lower.ends_with("_file"),
                    "{word} takes a secret in place of a file that holds it"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn restore_takes_the_phrase_from_a_file_and_creates_nothing_when_it_fails() -> Result<()> {
    let store = Store::new()?;
    let help = String::from_utf8(store.run(&["restore", "--help"])?.stdout)?;
    ensure!(
        help.contains("--phrase-file"),
        "the phrase comes from a file or a prompt: {help}"
    );
    std::fs::write(store.path("phrase"), format!("{OTHER_PHRASE}\n"))?;
    let phrase_file = store.path("phrase");

    let line = error_line(&store.run(&["restore", "--phrase-file", &phrase_file])?)?;
    ensure!(
        line.contains("--rpc-url"),
        "the restore reads the settlement chain: {line}"
    );
    ensure!(
        !line.contains(OTHER_PHRASE.split_whitespace().next().unwrap_or_default()),
        "the error shows no word of the phrase: {line}"
    );
    ensure!(
        !std::fs::exists(store.path("wallet"))?,
        "a failed restore leaves no store"
    );

    std::fs::write(store.path("bad phrase"), "abandon abandon\n")?;
    let bad_file = store.path("bad phrase");
    error_line(&store.run(&["restore", "--phrase-file", &bad_file])?)?;
    let missing_file = store.path("missing");
    let line = error_line(&store.run(&["restore", "--phrase-file", &missing_file])?)?;
    ensure!(line.contains("recovery phrase file"), "{line}");

    // A store with an identity is not empty.
    store.json(&["identity", "new"])?;
    let line = error_line(&store.run(&["restore", "--phrase-file", &phrase_file])?)?;
    ensure!(line.contains("restore"), "{line}");
    ensure!(store.json(&["identity", "list"])?.as_array().map(Vec::len) == Some(1));
    Ok(())
}

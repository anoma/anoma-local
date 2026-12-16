//! The verification keys of the circuit prover, with a stand-in for bb.

use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;

use anoma_arm::Fr;
use anoma_arm::field::from_bytes;
use anoma_prover::circuit_prover::CircuitProver;
use anoma_prover::cli_prover::CliProver;
use tempfile::TempDir;

/// A stand-in for bb. `--version` prints the file `version` next to it. `write_vk -b <circuit> -o <directory>` writes
/// the 32 bytes of the compiled circuit as the key and as its hash, and adds a line to the file `writes` next to it.
const BB: &str = r#"#!/bin/sh
here=$(dirname "$0")
if [ "$1" = --version ]; then
    cat "$here/version"
    exit 0
fi
while [ $# -gt 0 ]; do
    case "$1" in
        -b) circuit=$2 ;;
        -o) directory=$2 ;;
    esac
    shift
done
cat "$circuit" > "$directory/vk"
cat "$circuit" > "$directory/vk_hash"
echo "$circuit" >> "$here/writes"
"#;

#[test]
fn verification_key_writes_a_key_only_for_a_new_circuit_or_bb_version() -> anyhow::Result<()> {
    let folder = TempDir::new()?;
    let bb = folder.path().join("bb");
    fs::write(&bb, BB)?;
    fs::set_permissions(&bb, Permissions::from_mode(0o755))?;
    let circuits = folder.path().join("circuits");
    fs::create_dir_all(circuits.join("target"))?;
    let compiled = circuits.join("target/compliance_1.json");
    let work = folder.path().join("work");
    let prover = || CliProver::new("nargo".into(), bb.clone(), circuits.clone(), work.clone());
    let set_version = |version: &str| fs::write(folder.path().join("version"), version);
    let writes = || {
        fs::read_to_string(folder.path().join("writes")).map_or(0, |writes| writes.lines().count())
    };
    let key_hash = |byte: u8| from_bytes::<Fr>([byte; 32]);

    set_version("1.0.0\n")?;
    fs::write(&compiled, [1_u8; 32])?;
    let first = prover().verification_key("compliance_1")?;
    assert_eq!(
        first.hash,
        key_hash(1)?,
        "the stand-in writes the compiled circuit as the key hash"
    );
    assert_eq!(prover().verification_key("compliance_1")?, first);
    assert_eq!(
        writes(),
        1,
        "a second prover with the same work directory reads the key of the first"
    );

    fs::write(&compiled, [2_u8; 32])?;
    assert_eq!(
        prover().verification_key("compliance_1")?.hash,
        key_hash(2)?
    );
    assert_eq!(writes(), 2, "a changed circuit gets a new key");

    set_version("2.0.0\n")?;
    prover().verification_key("compliance_1")?;
    assert_eq!(writes(), 3, "a new bb version gets a new key");
    Ok(())
}

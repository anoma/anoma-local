//! The contract test suites of `crates/wallet/src/testing.rs` for the memory implementations (D15).

use std::path::Path;

use alloy::primitives::B256;
use alloy::primitives::address;
use anoma_arm::field::{fields_to_bytes, to_bytes};
use anoma_bindings::deployments::{Deployment, HomeDeployment};
use anoma_wallet::chain::{ChainCursor, ChainReader, MemoryChainReader};
use anoma_wallet::resolver::MemoryKeyStateReader;
use anoma_wallet::store::{
    MemoryStore, SCHEMA_VERSION, SqlCipherStore, SqlCipherStoreError, StoreHeader,
    StoreHeaderError, StoreTx, WalletStore,
};
use anoma_wallet::submit::MemoryKeyEventSubmitter;
use anoma_wallet::testing::{self, StoreRecords, SuiteError};
use tempfile::TempDir;

const HOME: HomeDeployment = HomeDeployment {
    chain_id: 31_337,
    factory: address!("0x5615dEB798BB3E4dFa0139dFa1b3D433Cc23b72f"),
    implementation: address!("0x104fBc016F4bb334D775a19E8A6510109AC63E00"),
};

#[tokio::test]
async fn memory_key_state_reader_passes_the_key_state_reader_suite() -> Result<(), SuiteError> {
    let reader = MemoryKeyStateReader::new(HOME.chain_id);
    testing::key_state_reader(&reader, &MemoryKeyEventSubmitter::new(HOME, &reader), &HOME).await
}

#[tokio::test]
async fn memory_key_event_submitter_passes_the_key_event_submitter_suite() -> Result<(), SuiteError>
{
    let reader = MemoryKeyStateReader::new(HOME.chain_id);
    testing::key_event_submitter(&reader, &MemoryKeyEventSubmitter::new(HOME, &reader), &HOME).await
}

#[tokio::test]
async fn memory_chain_reader_passes_the_chain_reader_suite() -> Result<(), SuiteError> {
    let deployment = Deployment {
        verifier: anoma_arm::digest::Deployment {
            chain_id: 10,
            verifier: [1; 20],
        },
        deployment_block: 0,
    };
    testing::chain_reader(&mut (MemoryChainReader::new(10), deployment)).await
}

#[tokio::test]
async fn memory_chain_reader_reports_no_finalized_block_unless_a_test_sets_one()
-> Result<(), SuiteError> {
    let reader = MemoryChainReader::new(10);
    reader.push_block(Vec::new(), Vec::new());
    assert_eq!(reader.finalized_block().await?, None);
    reader.set_finalized(Some(0));
    assert_eq!(
        reader.finalized_block().await?.map(|block| block.block),
        Some(0)
    );
    reader.set_finalized(None);
    assert_eq!(reader.finalized_block().await?, None);
    Ok(())
}

#[test]
fn memory_store_passes_the_wallet_store_suite() -> Result<(), SuiteError> {
    testing::wallet_store(&mut MemoryStore::default())
}

const SECRET: &[u8] = b"correct horse battery staple";

/// A new directory and the path of a store in it, which does not exist yet.
fn store_path() -> Result<(TempDir, std::path::PathBuf), SuiteError> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("wallet.db");
    Ok((directory, path))
}

#[test]
fn sqlcipher_store_passes_the_wallet_store_suite() -> Result<(), SuiteError> {
    let (_directory, path) = store_path()?;
    testing::wallet_store(&mut SqlCipherStore::create(&path, SECRET)?)
}

#[test]
fn sqlcipher_store_gives_the_records_after_it_opens_again() -> Result<(), SuiteError> {
    let (_directory, path) = store_path()?;
    let records = StoreRecords::new()?;
    testing::write_records(&mut SqlCipherStore::create(&path, SECRET)?, &records)?;
    testing::check_records(&mut SqlCipherStore::open(&path, SECRET)?, &records)?;
    Ok(())
}

#[test]
fn sqlcipher_store_with_a_wrong_secret_gives_wrong_secret() -> Result<(), SuiteError> {
    let (_directory, path) = store_path()?;
    drop(SqlCipherStore::create(&path, SECRET)?);
    let opened = SqlCipherStore::open(&path, b"wrong secret");
    assert!(
        matches!(opened, Err(SqlCipherStoreError::WrongSecret)),
        "{opened:?}"
    );
    Ok(())
}

#[test]
fn sqlcipher_store_file_holds_no_key_and_no_resource_in_clear() -> Result<(), SuiteError> {
    let (_directory, path) = store_path()?;
    let records = StoreRecords::new()?;
    let key_event = &records.key_events[1];
    let (derivation_key, derivation_chain_code) = key_event.derivation_secret.to_bytes();
    let secrets: Vec<(&str, Vec<u8>)> = vec![
        (
            "the owner key",
            key_event
                .internal_identity
                .owner_signing_key()
                .to_bytes()
                .to_vec(),
        ),
        (
            "the nullifier key",
            to_bytes(key_event.internal_identity.nullifier_key().0).to_vec(),
        ),
        (
            "the discovery secret key",
            to_bytes(key_event.internal_identity.discovery_secret_key().scalar()).to_vec(),
        ),
        (
            "the decryption key",
            to_bytes(key_event.internal_identity.decryption_key().scalar()).to_vec(),
        ),
        ("the derivation key", derivation_key.to_vec()),
        ("the derivation chain code", derivation_chain_code.to_vec()),
        (
            "the resource",
            fields_to_bytes(&records.resource.resource.to_fields()),
        ),
        (
            "the commitment",
            to_bytes(records.resource.commitment).to_vec(),
        ),
        (
            "the nullifier",
            to_bytes(records.resource.nullifier).to_vec(),
        ),
        ("the SQLite header", b"SQLite format 3".to_vec()),
        ("a table name", b"key_events".to_vec()),
    ];
    let check = |stage: &str| -> Result<(), SuiteError> {
        let wal = path.with_file_name("wallet.db-wal");
        for file in [path.as_path(), wal.as_path()] {
            let Ok(bytes) = std::fs::read(file) else {
                continue;
            };
            for (name, secret) in &secrets {
                let found = bytes
                    .windows(secret.len())
                    .any(|window| window == secret.as_slice());
                assert!(!found, "{} holds {name} in clear {stage}", file.display());
            }
        }
        Ok(())
    };
    let mut store = SqlCipherStore::create(&path, SECRET)?;
    testing::write_records(&mut store, &records)?;
    check("while the store is open")?;
    drop(store);
    check("after the store closes")?;
    Ok(())
}

#[test]
fn sqlcipher_store_header_has_version_1_and_the_parameters_of_argon2id() -> Result<(), SuiteError> {
    let (_directory, path) = store_path()?;
    drop(SqlCipherStore::create(&path, SECRET)?);
    let header_path = StoreHeader::path(&path);
    assert_eq!(header_path, path.with_file_name("wallet.db.header.json"));
    let text = std::fs::read_to_string(&header_path)?;
    let json: serde_json::Value = serde_json::from_str(&text)?;
    let keys: Vec<&str> = json
        .as_object()
        .ok_or("an object")?
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "iterations",
            "kdf",
            "memoryKib",
            "parallelism",
            "salt",
            "version"
        ]
    );
    assert_eq!(json["version"], 1);
    assert_eq!(json["kdf"], "argon2id");
    assert_eq!(json["memoryKib"], 65_536);
    assert_eq!(json["iterations"], 3);
    assert_eq!(json["parallelism"], 4);
    let header = StoreHeader::from_json(&text)?;
    assert_eq!(header.salt.len(), 16);
    assert_eq!(StoreHeader::from_json(&header.to_json())?, header);
    Ok(())
}

#[test]
fn store_header_rejects_another_version_an_unknown_field_and_another_kdf() -> Result<(), SuiteError>
{
    let header = StoreHeader::generate();
    let mut json: serde_json::Value = serde_json::from_str(&header.to_json())?;
    let with = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut changed = json.clone();
        change(&mut changed);
        StoreHeader::from_json(&changed.to_string())
    };
    assert!(
        matches!(with(&|json| json["version"] = 2.into()), Err(StoreHeaderError::UnsupportedVersion(version)) if version == "2")
    );
    assert!(matches!(
        with(&|json| {
            json.as_object_mut().map(|object| object.remove("version"));
        }),
        Err(StoreHeaderError::NoVersion)
    ));
    assert!(matches!(
        with(&|json| json["extra"] = 1.into()),
        Err(StoreHeaderError::Invalid(_))
    ));
    assert!(
        matches!(with(&|json| json["kdf"] = "pbkdf2".into()), Err(StoreHeaderError::UnknownKdf(kdf)) if kdf == "pbkdf2")
    );
    assert!(matches!(
        with(&|json| json["salt"] = "AAAA".into()),
        Err(StoreHeaderError::Salt)
    ));
    json["memoryKib"] = 8.into();
    assert_eq!(
        StoreHeader::from_json(&json.to_string())?.memory_kib,
        8,
        "a later header can change the parameters"
    );
    Ok(())
}

#[test]
fn sqlcipher_store_create_fails_if_the_store_or_its_header_exists() -> Result<(), SuiteError> {
    let (_directory, path) = store_path()?;
    drop(SqlCipherStore::create(&path, SECRET)?);
    let again = SqlCipherStore::create(&path, SECRET);
    assert!(
        matches!(&again, Err(SqlCipherStoreError::Exists { path: existing }) if *existing == path),
        "{again:?}"
    );

    let (_other_directory, other) = store_path()?;
    std::fs::write(StoreHeader::path(&other), "{}")?;
    let with_header = SqlCipherStore::create(&other, SECRET);
    assert!(
        matches!(with_header, Err(SqlCipherStoreError::Exists { .. })),
        "{with_header:?}"
    );
    assert!(!other.exists(), "a failed create makes no database");
    Ok(())
}

/// A connection to the store at `path` with its key, as another version of the wallet would open it.
fn keyed_connection(path: &Path) -> Result<rusqlite::Connection, SuiteError> {
    let key =
        StoreHeader::from_json(&std::fs::read_to_string(StoreHeader::path(path))?)?.key(SECRET)?;
    let connection = rusqlite::Connection::open(path)?;
    connection.execute_batch(&format!("PRAGMA key = \"x'{}'\";", hex::encode(*key)))?;
    Ok(connection)
}

/// Sets `PRAGMA user_version` of the store at `path`, as another version of the wallet would.
fn set_schema_version(path: &Path, version: i64) -> Result<(), SuiteError> {
    keyed_connection(path)?.pragma_update(None, "user_version", version)?;
    Ok(())
}

#[test]
fn sqlcipher_store_refuses_a_newer_schema() -> Result<(), SuiteError> {
    let (_directory, path) = store_path()?;
    drop(SqlCipherStore::create(&path, SECRET)?);
    set_schema_version(&path, SCHEMA_VERSION + 1)?;
    let opened = SqlCipherStore::open(&path, SECRET);
    assert!(
        matches!(opened, Err(SqlCipherStoreError::UnsupportedSchema(version)) if version == SCHEMA_VERSION + 1),
        "{opened:?}"
    );
    Ok(())
}

#[test]
fn sqlcipher_store_migrates_a_store_of_schema_1_and_keeps_its_records() -> Result<(), SuiteError> {
    let (_directory, path) = store_path()?;
    let records = StoreRecords::new()?;
    let mut store = SqlCipherStore::create(&path, SECRET)?;
    testing::write_records(&mut store, &records)?;
    drop(store);
    // Schema 2 adds only the tables of the submission records and of the announcements, and schema 3 only those of
    // the checkpoints.
    keyed_connection(&path)?.execute_batch(
        "DROP TABLE submissions; DROP TABLE submission_solvers; DROP TABLE submission_receipts;
         DROP TABLE announcements; DROP TABLE checkpoints; DROP TABLE final_block;
         PRAGMA user_version = 1;",
    )?;

    let mut store = SqlCipherStore::open(&path, SECRET)?;
    let (identities, submissions) = store.transaction(|tx| -> Result<_, SqlCipherStoreError> {
        Ok((tx.identities()?, tx.submissions()?))
    })?;
    assert_eq!(
        (identities, submissions),
        (vec![records.identity.clone()], Vec::new())
    );
    store.transaction(|tx| -> Result<(), SqlCipherStoreError> {
        tx.put_submission(&records.submission)?;
        tx.set_announcement_sequence_number(0, records.announcement_sequence_number)
    })?;
    testing::check_records(&mut store, &records)?;
    drop(store);
    let version: i64 =
        keyed_connection(&path)?.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, SCHEMA_VERSION);
    Ok(())
}

#[test]
fn sqlcipher_store_migrates_a_store_of_schema_2_with_no_checkpoint_and_no_final_block()
-> Result<(), SuiteError> {
    let (_directory, path) = store_path()?;
    let records = StoreRecords::new()?;
    let cursor = ChainCursor {
        next_block: 12,
        last_block_hash: Some(B256::repeat_byte(6)),
    };
    let mut store = SqlCipherStore::create(&path, SECRET)?;
    testing::write_records(&mut store, &records)?;
    store.transaction(|tx| tx.set_chain_cursor(&cursor))?;
    drop(store);
    // Schema 3 adds only the tables of the checkpoints.
    keyed_connection(&path)?.execute_batch(
        "DROP TABLE checkpoints; DROP TABLE final_block; PRAGMA user_version = 2;",
    )?;

    let mut store = SqlCipherStore::open(&path, SECRET)?;
    let chain = store.transaction(|tx| -> Result<_, SqlCipherStoreError> {
        Ok((tx.chain_cursor()?, tx.checkpoints()?, tx.final_block()?))
    })?;
    assert_eq!(chain, (Some(cursor), Vec::new(), None));
    testing::check_records(&mut store, &records)?;
    Ok(())
}

#[test]
fn sqlcipher_store_migrates_an_empty_database_to_the_schema() -> Result<(), SuiteError> {
    let (_directory, path) = store_path()?;
    let records = StoreRecords::new()?;
    // A database of schema version 0: the header and an encrypted file with no table.
    let header = StoreHeader::generate();
    std::fs::write(StoreHeader::path(&path), header.to_json())?;
    let connection = rusqlite::Connection::open(&path)?;
    connection.execute_batch(&format!(
        "PRAGMA key = \"x'{}'\";",
        hex::encode(*header.key(SECRET)?)
    ))?;
    connection.execute_batch("CREATE TABLE empty (id INTEGER); DROP TABLE empty;")?;
    drop(connection);

    let mut store = SqlCipherStore::open(&path, SECRET)?;
    assert_eq!(store.transaction(|tx| tx.settings())?, None);
    testing::write_records(&mut store, &records)?;
    testing::check_records(&mut store, &records)?;
    Ok(())
}

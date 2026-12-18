//! The wallet store in one SQLite file in WAL mode, encrypted with SQLCipher, and its header file (D10,
//! contracts/formats.md, Wallet store header, version 1).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use alloy::primitives::{Address, B256, Bytes};
use alloy::sol_types::SolValue;
use anoma_arm::field::{fields_to_bytes, from_bytes, to_bytes, to_u128};
use anoma_arm::resource::{NullifierKey, RESOURCE_FIELDS, Resource};
use anoma_arm::{Fr, Scalar};
use anoma_bindings::deployments::{Deployment, HomeDeployment};
use anoma_bindings::generated::p256_account::IP256Account as account;
use anoma_discovery::encryption::SecretKey;
use anoma_discovery::{DiscoveryPublicKeys, GrumpkinPublicKeys};
use anoma_intent::Terms;
use anoma_intent_pool::{Receipt, SubmissionType, WithdrawalToken};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use p256::FieldBytes;
use p256::ecdsa::SigningKey;
use rand_core::{OsRng, RngCore};
use rusqlite::{Connection, ErrorCode, OpenFlags, Row, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::{
    Carried, FeePolicy, IdentityKind, IdentityRecord, IntentRecord, IntentState, KeyEventRecord,
    KeyEventState, ResourceOwner, ResourceRecord, ResourceState, Settings, Settlement, StoreTx,
    SubmissionRecord, SubmissionState, TransactionKind, TransactionRecord, TransactionState,
    UnpublishedIdentityRecord, WalletStore,
};
use crate::chain::{ChainCursor, Checkpoint};
use crate::derivation::DerivationSecret;
use crate::identity::{ExternalIdentity, Identifier, InternalIdentity, KeyEvent};
use crate::{SolverRef, TokenKind};

/// The version of the store header that this wallet writes and reads.
pub const STORE_HEADER_VERSION: u64 = 1;

/// The schema of each version: the migration at index `i` changes schema version `i` to `i + 1`. Version 0 is the
/// empty database.
const MIGRATIONS: &[&str] = &[SCHEMA_1, SCHEMA_2, SCHEMA_3];

/// The schema version of the database that this wallet writes.
pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

/// Each `u64` is 8 big-endian bytes and each `u128` is 16, so that SQLite orders them as numbers and keeps each value.
/// Each field element is 32 big-endian bytes.
const SCHEMA_1: &str = "
CREATE TABLE settings (
    id INTEGER PRIMARY KEY CHECK (id = 0),
    home_chain_id BLOB NOT NULL,
    factory BLOB NOT NULL,
    implementation BLOB NOT NULL,
    chain_id BLOB NOT NULL,
    verifier BLOB NOT NULL,
    deployment_block BLOB NOT NULL
) STRICT;
CREATE TABLE identities (
    identity INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,
    identifier BLOB NOT NULL,
    inception BLOB NOT NULL,
    sequence_number BLOB NOT NULL,
    has_code INTEGER NOT NULL
) STRICT;
CREATE TABLE key_events (
    identity INTEGER NOT NULL,
    sequence_number BLOB NOT NULL,
    key_event BLOB NOT NULL,
    owner_key BLOB NOT NULL,
    nullifier_key BLOB NOT NULL,
    discovery_secret_key BLOB NOT NULL,
    decryption_key BLOB NOT NULL,
    derivation_key BLOB NOT NULL,
    derivation_chain_code BLOB NOT NULL,
    signature BLOB NOT NULL,
    state TEXT NOT NULL,
    PRIMARY KEY (identity, sequence_number)
) STRICT;
CREATE TABLE unpublished_identities (
    identity INTEGER NOT NULL,
    sequence_number BLOB NOT NULL,
    position INTEGER NOT NULL,
    external_identity BLOB NOT NULL,
    intent BLOB,
    PRIMARY KEY (identity, sequence_number, position)
) STRICT;
CREATE TABLE resources (
    commitment BLOB PRIMARY KEY,
    resource BLOB NOT NULL,
    nullifier BLOB NOT NULL,
    owner_identity INTEGER NOT NULL,
    owner_sequence_number BLOB NOT NULL,
    owner_unpublished INTEGER,
    state TEXT NOT NULL,
    block BLOB NOT NULL
) STRICT;
CREATE TABLE intents (
    id BLOB PRIMARY KEY,
    terms BLOB NOT NULL,
    receiver_identity INTEGER NOT NULL,
    receiver_sequence_number BLOB NOT NULL,
    receiver_unpublished INTEGER,
    offered BLOB NOT NULL,
    state TEXT NOT NULL
) STRICT;
CREATE TABLE transactions (
    id BLOB PRIMARY KEY,
    kind TEXT NOT NULL,
    consumed BLOB NOT NULL,
    created BLOB NOT NULL,
    fee_logic_ref BLOB NOT NULL,
    fee_label_ref BLOB NOT NULL,
    fee_quantity BLOB NOT NULL,
    sent_at_block BLOB NOT NULL,
    expires_at BLOB NOT NULL,
    state TEXT NOT NULL
) STRICT;
CREATE TABLE fee_policies (
    logic_ref BLOB NOT NULL,
    label_ref BLOB NOT NULL,
    quantity BLOB NOT NULL,
    PRIMARY KEY (logic_ref, label_ref)
) STRICT;
CREATE TABLE chain_cursor (
    id INTEGER PRIMARY KEY CHECK (id = 0),
    next_block BLOB NOT NULL,
    last_block_hash BLOB
) STRICT;
CREATE TABLE commitments (
    position INTEGER PRIMARY KEY,
    block BLOB NOT NULL,
    commitment BLOB NOT NULL
) STRICT;
CREATE TABLE nullifiers (
    nullifier BLOB PRIMARY KEY,
    block BLOB NOT NULL
) STRICT;
";

/// The submission records of spec 002 (data-model, Submission record). A record carries exactly one intent or one
/// transaction, and each chosen solver has its payload keys: 128 bytes, the four field elements of `to_fields`.
const SCHEMA_2: &str = "
CREATE TABLE submissions (
    blob_hash BLOB PRIMARY KEY,
    blob BLOB NOT NULL,
    type TEXT NOT NULL,
    is_open INTEGER NOT NULL,
    state TEXT NOT NULL,
    created_at BLOB NOT NULL,
    settled_block BLOB,
    settled_at BLOB,
    intent BLOB,
    carried_transaction BLOB,
    CHECK ((intent IS NULL) != (carried_transaction IS NULL)),
    CHECK ((settled_block IS NULL) = (settled_at IS NULL))
) STRICT;
CREATE TABLE submission_solvers (
    blob_hash BLOB NOT NULL,
    position INTEGER NOT NULL,
    payload_keys BLOB,
    identifier TEXT,
    PRIMARY KEY (blob_hash, position),
    CHECK ((payload_keys IS NULL) != (identifier IS NULL))
) STRICT;
CREATE TABLE submission_receipts (
    blob_hash BLOB NOT NULL,
    position INTEGER NOT NULL,
    pool TEXT NOT NULL,
    id BLOB NOT NULL,
    expires_at BLOB NOT NULL,
    withdrawal_token BLOB NOT NULL,
    PRIMARY KEY (blob_hash, position)
) STRICT;
CREATE TABLE announcements (
    identity INTEGER PRIMARY KEY,
    sequence_number BLOB NOT NULL
) STRICT;
";

/// The checkpoints and the final block of spec 004 (data-model). A store of an earlier version has none, and its cursor
/// is its first checkpoint.
const SCHEMA_3: &str = "
CREATE TABLE checkpoints (
    block BLOB PRIMARY KEY,
    hash BLOB NOT NULL
) STRICT;
CREATE TABLE final_block (
    id INTEGER PRIMARY KEY CHECK (id = 0),
    block BLOB NOT NULL,
    hash BLOB NOT NULL
) STRICT;
";

/// A wallet store in an encrypted SQLite file.
#[derive(Debug)]
pub struct SqlCipherStore {
    connection: Connection,
}

/// The parameters of Argon2id that derive the SQLCipher key from the store secret, and their salt. The header file
/// holds them next to the database, so that a later version can raise them. It holds no secret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreHeader {
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
    pub salt: [u8; 16],
}

/// Why a wallet store does not open.
#[derive(Debug, thiserror::Error)]
pub enum SqlCipherStoreError {
    #[error("the store secret does not open the wallet store")]
    WrongSecret,
    #[error("the file {} already exists", path.display())]
    Exists { path: PathBuf },
    #[error("cannot read or write the store header {}: {source}", path.display())]
    HeaderFile {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("the store header {} is not valid: {source}", path.display())]
    Header {
        path: PathBuf,
        source: StoreHeaderError,
    },
    #[error(
        "the wallet store has the schema version {0}, and this wallet reads the versions 0 to {SCHEMA_VERSION}"
    )]
    UnsupportedSchema(i64),
    #[error("a row of the table {table} of the wallet store does not decode")]
    Corrupt { table: &'static str },
    #[error("Argon2id cannot derive the key of the wallet store: {0}")]
    Kdf(String),
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
}

/// Why a JSON text is not a store header of version 1.
#[derive(Debug, thiserror::Error)]
pub enum StoreHeaderError {
    #[error("the store header has no version")]
    NoVersion,
    #[error("the store header has the version {0}, and this wallet reads version 1")]
    UnsupportedVersion(String),
    #[error("the store header of version 1 is not valid: {0}")]
    Invalid(#[from] serde_json::Error),
    #[error(
        "the store header names the key derivation function {0}, and this wallet uses argon2id"
    )]
    UnknownKdf(String),
    #[error("the salt of the store header is not the base64 of 16 bytes")]
    Salt,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StoreHeaderJson {
    version: u64,
    kdf: String,
    memory_kib: u32,
    iterations: u32,
    parallelism: u32,
    salt: String,
}

impl StoreHeader {
    /// 64 MiB, the memory of the second recommended option of RFC 9106.
    pub const MEMORY_KIB: u32 = 65_536;
    pub const ITERATIONS: u32 = 3;
    pub const PARALLELISM: u32 = 4;

    /// A header with the parameters of D10 and a random salt.
    pub fn generate() -> Self {
        let mut salt = [0; 16];
        OsRng.fill_bytes(&mut salt);
        Self {
            memory_kib: Self::MEMORY_KIB,
            iterations: Self::ITERATIONS,
            parallelism: Self::PARALLELISM,
            salt,
        }
    }

    /// The path of the header of the database at `database`: its file name with `.header.json` after it.
    pub fn path(database: &Path) -> PathBuf {
        let mut name = database.file_name().unwrap_or_default().to_owned();
        name.push(".header.json");
        database.with_file_name(name)
    }

    pub fn to_json(&self) -> String {
        let json = StoreHeaderJson {
            version: STORE_HEADER_VERSION,
            kdf: "argon2id".to_owned(),
            memory_kib: self.memory_kib,
            iterations: self.iterations,
            parallelism: self.parallelism,
            salt: STANDARD.encode(self.salt),
        };
        serde_json::to_string_pretty(&json).expect("a header serializes")
    }

    /// The header of a JSON text that `to_json` wrote. It checks the version before the other fields.
    pub fn from_json(text: &str) -> Result<Self, StoreHeaderError> {
        let value: serde_json::Value = serde_json::from_str(text)?;
        match value.get("version") {
            None => return Err(StoreHeaderError::NoVersion),
            Some(version) if *version != STORE_HEADER_VERSION => {
                return Err(StoreHeaderError::UnsupportedVersion(version.to_string()));
            }
            Some(_) => {}
        }
        let json: StoreHeaderJson = serde_json::from_value(value)?;
        if json.kdf != "argon2id" {
            return Err(StoreHeaderError::UnknownKdf(json.kdf));
        }
        let salt = STANDARD
            .decode(&json.salt)
            .ok()
            .and_then(|salt| <[u8; 16]>::try_from(salt).ok())
            .ok_or(StoreHeaderError::Salt)?;
        Ok(Self {
            memory_kib: json.memory_kib,
            iterations: json.iterations,
            parallelism: json.parallelism,
            salt,
        })
    }

    /// The raw SQLCipher key: the 32-byte Argon2id output for the store secret.
    pub fn key(&self, secret: &[u8]) -> Result<Zeroizing<[u8; 32]>, SqlCipherStoreError> {
        let kdf = |error: argon2::Error| SqlCipherStoreError::Kdf(error.to_string());
        let params = Params::new(self.memory_kib, self.iterations, self.parallelism, Some(32))
            .map_err(kdf)?;
        let mut key = Zeroizing::new([0; 32]);
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(secret, &self.salt, key.as_mut())
            .map_err(kdf)?;
        Ok(key)
    }

    fn read(path: &Path) -> Result<Self, SqlCipherStoreError> {
        let text = fs::read_to_string(path).map_err(|source| SqlCipherStoreError::HeaderFile {
            path: path.to_owned(),
            source,
        })?;
        Self::from_json(&text).map_err(|source| SqlCipherStoreError::Header {
            path: path.to_owned(),
            source,
        })
    }

    fn write_new(&self, path: &Path) -> Result<(), SqlCipherStoreError> {
        let file_error = |source| SqlCipherStoreError::HeaderFile {
            path: path.to_owned(),
            source,
        };
        let mut file = fs::File::create_new(path).map_err(file_error)?;
        file.write_all(self.to_json().as_bytes())
            .map_err(file_error)?;
        file.sync_all().map_err(file_error)
    }
}

impl SqlCipherStore {
    /// Creates a new store at `database`, and its header next to it, with a key from `secret`. Fails if either file
    /// exists.
    pub fn create(database: &Path, secret: &[u8]) -> Result<Self, SqlCipherStoreError> {
        let header_path = StoreHeader::path(database);
        for path in [database, &header_path] {
            if path.exists() {
                return Err(SqlCipherStoreError::Exists {
                    path: path.to_owned(),
                });
            }
        }
        let header = StoreHeader::generate();
        let key = header.key(secret)?;
        header.write_new(&header_path)?;
        let store = Self::connect(database, &key, OpenFlags::default());
        if store.is_err() {
            // Leaves no half store, so that the user can create it again.
            let _ = fs::remove_file(database);
            let _ = fs::remove_file(&header_path);
        }
        store
    }

    /// Opens the store at `database` with the key from `secret` and the header next to it, and migrates an earlier
    /// schema. A wrong secret gives `WrongSecret`.
    pub fn open(database: &Path, secret: &[u8]) -> Result<Self, SqlCipherStoreError> {
        let header = StoreHeader::read(&StoreHeader::path(database))?;
        let key = header.key(secret)?;
        let flags = OpenFlags::default() - OpenFlags::SQLITE_OPEN_CREATE;
        Self::connect(database, &key, flags)
    }

    fn connect(
        database: &Path,
        key: &[u8; 32],
        flags: OpenFlags,
    ) -> Result<Self, SqlCipherStoreError> {
        let mut connection = Connection::open_with_flags(database, flags)?;
        // SQLCipher writes its log to standard error on Linux. The store gives each error in its result, so the log
        // only repeats the error and breaks the one-line errors of the command-line wallet.
        connection.query_row("PRAGMA cipher_log_level = NONE", [], |row| {
            row.get::<_, String>(0)
        })?;
        // A raw key in hexadecimal skips the PBKDF2 of SQLCipher.
        let pragma = Zeroizing::new(format!(
            "PRAGMA key = \"x'{}'\";",
            *Zeroizing::new(alloy::hex::encode(key))
        ));
        connection.execute_batch(&pragma)?;
        // The first read decrypts the first page. With a wrong key, SQLCipher reports a file that is not a database.
        connection
            .query_row("SELECT count(*) FROM sqlite_master", [], |row| {
                row.get::<_, i64>(0)
            })
            .map_err(|error| match error.sqlite_error_code() {
                Some(ErrorCode::NotADatabase) => SqlCipherStoreError::WrongSecret,
                _ => error.into(),
            })?;
        connection.query_row("PRAGMA journal_mode = WAL", [], |row| {
            row.get::<_, String>(0)
        })?;
        let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        let earlier = usize::try_from(version)
            .ok()
            .and_then(|version| MIGRATIONS.get(version..))
            .ok_or(SqlCipherStoreError::UnsupportedSchema(version))?;
        if !earlier.is_empty() {
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Exclusive)?;
            for migration in earlier {
                transaction.execute_batch(migration)?;
            }
            transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            transaction.commit()?;
        }
        Ok(Self { connection })
    }
}

impl WalletStore for SqlCipherStore {
    type Error = SqlCipherStoreError;
    type Tx<'a>
        = SqlTx<'a>
    where
        Self: 'a;

    fn transaction<T, E: From<SqlCipherStoreError>>(
        &mut self,
        change: impl FnOnce(&mut SqlTx<'_>) -> Result<T, E>,
    ) -> Result<T, E> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(SqlCipherStoreError::from)?;
        let mut tx = SqlTx { transaction };
        // On an error, the drop of the transaction rolls it back.
        let value = change(&mut tx)?;
        tx.transaction.commit().map_err(SqlCipherStoreError::from)?;
        Ok(value)
    }
}

/// The reads and writes of a transaction of a `SqlCipherStore`.
#[derive(Debug)]
pub struct SqlTx<'a> {
    transaction: Transaction<'a>,
}

/// A row with a value that does not decode.
struct Undecodable;

impl From<rusqlite::Error> for Undecodable {
    fn from(_: rusqlite::Error) -> Self {
        Self
    }
}

impl From<rusqlite::types::FromSqlError> for Undecodable {
    fn from(_: rusqlite::types::FromSqlError) -> Self {
        Self
    }
}

type Decoded<T> = Result<T, Undecodable>;

impl SqlTx<'_> {
    fn rows<T>(
        &self,
        table: &'static str,
        sql: &str,
        params: impl rusqlite::Params,
        decode: impl Fn(&Row<'_>) -> Decoded<T>,
    ) -> Result<Vec<T>, SqlCipherStoreError> {
        let mut statement = self.transaction.prepare_cached(sql)?;
        let mut rows = statement.query(params)?;
        let mut records = Vec::new();
        while let Some(row) = rows.next()? {
            records
                .push(decode(row).map_err(|Undecodable| SqlCipherStoreError::Corrupt { table })?);
        }
        Ok(records)
    }

    fn execute(&self, sql: &str, params: impl rusqlite::Params) -> Result<(), SqlCipherStoreError> {
        self.transaction.prepare_cached(sql)?.execute(params)?;
        Ok(())
    }
}

impl StoreTx for SqlTx<'_> {
    type Error = SqlCipherStoreError;

    fn settings(&self) -> Result<Option<Settings>, SqlCipherStoreError> {
        let mut rows = self.rows(
            "settings",
            "SELECT home_chain_id, factory, implementation, chain_id, verifier, deployment_block FROM settings",
            [],
            |row| {
                Ok(Settings {
                    home: HomeDeployment {
                        chain_id: number(row, 0)?,
                        factory: Address::from(row.get::<_, [u8; 20]>(1)?),
                        implementation: Address::from(row.get::<_, [u8; 20]>(2)?),
                    },
                    deployment: Deployment {
                        verifier: anoma_arm::digest::Deployment {
                            chain_id: number(row, 3)?,
                            verifier: row.get(4)?,
                        },
                        deployment_block: number(row, 5)?,
                    },
                })
            },
        )?;
        Ok(rows.pop())
    }

    fn set_settings(&mut self, settings: &Settings) -> Result<(), SqlCipherStoreError> {
        self.execute(
            "INSERT OR REPLACE INTO settings
             (id, home_chain_id, factory, implementation, chain_id, verifier, deployment_block)
             VALUES (0, ?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                settings.home.chain_id.to_be_bytes(),
                settings.home.factory.0.0,
                settings.home.implementation.0.0,
                settings.deployment.verifier.chain_id.to_be_bytes(),
                settings.deployment.verifier.verifier,
                settings.deployment.deployment_block.to_be_bytes(),
            ],
        )
    }

    fn identities(&self) -> Result<Vec<IdentityRecord>, SqlCipherStoreError> {
        self.rows(
            "identities",
            "SELECT identity, kind, identifier, inception, sequence_number, has_code FROM identities ORDER BY identity",
            [],
            |row| {
                Ok(IdentityRecord {
                    index: row.get(0)?,
                    kind: match row.get_ref(1)?.as_str()? {
                        "owner" => IdentityKind::Owner,
                        "issuer" => IdentityKind::Issuer,
                        _ => return Err(Undecodable),
                    },
                    identifier: Identifier(Address::from(row.get::<_, [u8; 20]>(2)?)),
                    inception: key_event(0, row.get_ref(3)?.as_blob()?)?,
                    sequence_number: number(row, 4)?,
                    has_code: row.get(5)?,
                })
            },
        )
    }

    fn put_identity(&mut self, identity: &IdentityRecord) -> Result<(), SqlCipherStoreError> {
        self.execute(
            "INSERT OR REPLACE INTO identities (identity, kind, identifier, inception, sequence_number, has_code)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                identity.index,
                match identity.kind {
                    IdentityKind::Owner => "owner",
                    IdentityKind::Issuer => "issuer",
                },
                identity.identifier.0.0.0,
                identity.inception.inception_bytes(),
                identity.sequence_number.to_be_bytes(),
                identity.has_code,
            ],
        )
    }

    fn key_events(&self, identity: u32) -> Result<Vec<KeyEventRecord>, SqlCipherStoreError> {
        self.rows(
            "key_events",
            "SELECT sequence_number, key_event, owner_key, nullifier_key, discovery_secret_key, decryption_key,
                    derivation_key, derivation_chain_code, signature, state
             FROM key_events WHERE identity = ?1 ORDER BY sequence_number",
            [identity],
            |row| {
                let secret = |index| row.get::<_, [u8; 32]>(index).map(Zeroizing::new);
                let grumpkin_key = |index| -> Decoded<SecretKey> {
                    SecretKey::from_scalar(from_bytes::<Scalar>(*secret(index)?).map_err(|_| Undecodable)?)
                        .ok_or(Undecodable)
                };
                let sequence_number = number(row, 0)?;
                let internal_identity = InternalIdentity::new(
                    SigningKey::from_bytes(&FieldBytes::from(*secret(2)?)).map_err(|_| Undecodable)?,
                    NullifierKey(from_bytes(*secret(3)?).map_err(|_| Undecodable)?),
                    grumpkin_key(4)?,
                    grumpkin_key(5)?,
                );
                Ok(KeyEventRecord {
                    identity,
                    key_event: key_event(sequence_number, row.get_ref(1)?.as_blob()?)?,
                    internal_identity,
                    derivation_secret: DerivationSecret::from_bytes(*secret(6)?, *secret(7)?)
                        .map_err(|_| Undecodable)?,
                    signature: Bytes::copy_from_slice(row.get_ref(8)?.as_blob()?),
                    state: match row.get_ref(9)?.as_str()? {
                        "signed" => KeyEventState::Signed,
                        "submitted" => KeyEventState::Submitted,
                        "on_chain" => KeyEventState::OnChain,
                        "superseded" => KeyEventState::Superseded,
                        _ => return Err(Undecodable),
                    },
                })
            },
        )
    }

    fn put_key_event(&mut self, record: &KeyEventRecord) -> Result<(), SqlCipherStoreError> {
        let internal = &record.internal_identity;
        let owner_key = Zeroizing::new(<[u8; 32]>::from(internal.owner_signing_key().to_bytes()));
        let nullifier_key = Zeroizing::new(to_bytes(internal.nullifier_key().0));
        let discovery_secret_key =
            Zeroizing::new(to_bytes(internal.discovery_secret_key().scalar()));
        let decryption_key = Zeroizing::new(to_bytes(internal.decryption_key().scalar()));
        let (derivation_key, derivation_chain_code) = record.derivation_secret.to_bytes();
        self.execute(
            "INSERT OR REPLACE INTO key_events
             (identity, sequence_number, key_event, owner_key, nullifier_key, discovery_secret_key, decryption_key,
              derivation_key, derivation_chain_code, signature, state)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                record.identity,
                record.key_event.sequence_number.to_be_bytes(),
                record.key_event.inception_bytes(),
                *owner_key,
                *nullifier_key,
                *discovery_secret_key,
                *decryption_key,
                *derivation_key,
                *derivation_chain_code,
                record.signature.as_ref(),
                match record.state {
                    KeyEventState::Signed => "signed",
                    KeyEventState::Submitted => "submitted",
                    KeyEventState::OnChain => "on_chain",
                    KeyEventState::Superseded => "superseded",
                },
            ],
        )
    }

    fn unpublished_identities(
        &self,
        identity: u32,
        sequence_number: u64,
    ) -> Result<Vec<UnpublishedIdentityRecord>, SqlCipherStoreError> {
        self.rows(
            "unpublished_identities",
            "SELECT position, external_identity, intent FROM unpublished_identities
             WHERE identity = ?1 AND sequence_number = ?2 ORDER BY position",
            params![identity, sequence_number.to_be_bytes()],
            |row| {
                Ok(UnpublishedIdentityRecord {
                    identity,
                    sequence_number,
                    index: row.get(0)?,
                    external_identity: external_identity(row.get_ref(1)?.as_blob()?)?,
                    intent: row.get::<_, Option<[u8; 8]>>(2)?.map(u64::from_be_bytes),
                })
            },
        )
    }

    fn put_unpublished_identity(
        &mut self,
        record: &UnpublishedIdentityRecord,
    ) -> Result<(), SqlCipherStoreError> {
        self.execute(
            "INSERT OR REPLACE INTO unpublished_identities
             (identity, sequence_number, position, external_identity, intent) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                record.identity,
                record.sequence_number.to_be_bytes(),
                record.index,
                record.external_identity.to_contract().abi_encode(),
                record.intent.map(u64::to_be_bytes),
            ],
        )
    }

    fn resources(&self) -> Result<Vec<ResourceRecord>, SqlCipherStoreError> {
        self.rows(
            "resources",
            "SELECT resource, commitment, nullifier, owner_identity, owner_sequence_number, owner_unpublished, state,
                    block
             FROM resources ORDER BY commitment",
            [],
            |row| {
                let fields: [Fr; RESOURCE_FIELDS] = fields(row, 0)?.try_into().map_err(|_| Undecodable)?;
                Ok(ResourceRecord {
                    resource: Resource::from_fields(&fields).map_err(|_| Undecodable)?,
                    commitment: field(row, 1)?,
                    nullifier: field(row, 2)?,
                    owner: owner(row, 3)?,
                    state: match row.get_ref(6)?.as_str()? {
                        "unspent" => ResourceState::Unspent,
                        "reserved" => ResourceState::Reserved,
                        "spent" => ResourceState::Spent,
                        "spent_by_other" => ResourceState::SpentByOther,
                        _ => return Err(Undecodable),
                    },
                    block: number(row, 7)?,
                })
            },
        )
    }

    fn put_resource(&mut self, record: &ResourceRecord) -> Result<(), SqlCipherStoreError> {
        self.execute(
            "INSERT OR REPLACE INTO resources
             (commitment, resource, nullifier, owner_identity, owner_sequence_number, owner_unpublished, state, block)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                to_bytes(record.commitment),
                fields_to_bytes(&record.resource.to_fields()),
                to_bytes(record.nullifier),
                record.owner.identity,
                record.owner.sequence_number.to_be_bytes(),
                record.owner.unpublished,
                match record.state {
                    ResourceState::Unspent => "unspent",
                    ResourceState::Reserved => "reserved",
                    ResourceState::Spent => "spent",
                    ResourceState::SpentByOther => "spent_by_other",
                },
                record.block.to_be_bytes(),
            ],
        )
    }

    fn remove_resource(&mut self, commitment: Fr) -> Result<(), SqlCipherStoreError> {
        self.execute(
            "DELETE FROM resources WHERE commitment = ?1",
            [to_bytes(commitment)],
        )
    }

    fn intents(&self) -> Result<Vec<IntentRecord>, SqlCipherStoreError> {
        self.rows(
            "intents",
            "SELECT id, terms, receiver_identity, receiver_sequence_number, receiver_unpublished, offered, state
             FROM intents ORDER BY id",
            [],
            |row| {
                let [
                    want_logic_ref,
                    want_label_ref,
                    want_value_ref,
                    want_quantity,
                    receiver_nullifier_key_commitment,
                    want_rand_seed,
                ]: [Fr; 6] = fields(row, 1)?.try_into().map_err(|_| Undecodable)?;
                Ok(IntentRecord {
                    id: number(row, 0)?,
                    terms: Terms {
                        want_logic_ref,
                        want_label_ref,
                        want_value_ref,
                        want_quantity: to_u128(want_quantity).ok_or(Undecodable)?,
                        receiver_nullifier_key_commitment,
                        want_rand_seed,
                    },
                    receiver: owner(row, 2)?,
                    offered: fields(row, 5)?,
                    state: match row.get_ref(6)?.as_str()? {
                        "open" => IntentState::Open,
                        "settled" => IntentState::Settled,
                        "void" => IntentState::Void,
                        "cancelled" => IntentState::Cancelled,
                        _ => return Err(Undecodable),
                    },
                })
            },
        )
    }

    fn put_intent(&mut self, record: &IntentRecord) -> Result<(), SqlCipherStoreError> {
        let terms = &record.terms;
        self.execute(
            "INSERT OR REPLACE INTO intents
             (id, terms, receiver_identity, receiver_sequence_number, receiver_unpublished, offered, state)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                record.id.to_be_bytes(),
                fields_to_bytes(&[
                    terms.want_logic_ref,
                    terms.want_label_ref,
                    terms.want_value_ref,
                    Fr::from(terms.want_quantity),
                    terms.receiver_nullifier_key_commitment,
                    terms.want_rand_seed,
                ]),
                record.receiver.identity,
                record.receiver.sequence_number.to_be_bytes(),
                record.receiver.unpublished,
                fields_to_bytes(&record.offered),
                match record.state {
                    IntentState::Open => "open",
                    IntentState::Settled => "settled",
                    IntentState::Void => "void",
                    IntentState::Cancelled => "cancelled",
                },
            ],
        )
    }

    fn transactions(&self) -> Result<Vec<TransactionRecord>, SqlCipherStoreError> {
        self.rows(
            "transactions",
            "SELECT id, kind, consumed, created, fee_logic_ref, fee_label_ref, fee_quantity, sent_at_block, expires_at,
                    state
             FROM transactions ORDER BY id",
            [],
            |row| {
                Ok(TransactionRecord {
                    id: number(row, 0)?,
                    kind: match row.get_ref(1)?.as_str()? {
                        "transfer" => TransactionKind::Transfer,
                        "move" => TransactionKind::Move,
                        "mint" => TransactionKind::Mint,
                        _ => return Err(Undecodable),
                    },
                    consumed: fields(row, 2)?,
                    created: fields(row, 3)?,
                    fee_kind: TokenKind {
                        logic_ref: field(row, 4)?,
                        label_ref: field(row, 5)?,
                    },
                    fee_quantity: u128::from_be_bytes(row.get(6)?),
                    sent_at_block: number(row, 7)?,
                    expires_at: number(row, 8)?,
                    state: match row.get_ref(9)?.as_str()? {
                        "proved" => TransactionState::Proved,
                        "in_pool" => TransactionState::InPool,
                        "settled" => TransactionState::Settled,
                        "failed" => TransactionState::Failed,
                        _ => return Err(Undecodable),
                    },
                })
            },
        )
    }

    fn put_transaction(&mut self, record: &TransactionRecord) -> Result<(), SqlCipherStoreError> {
        self.execute(
            "INSERT OR REPLACE INTO transactions
             (id, kind, consumed, created, fee_logic_ref, fee_label_ref, fee_quantity, sent_at_block, expires_at, state)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                record.id.to_be_bytes(),
                match record.kind {
                    TransactionKind::Transfer => "transfer",
                    TransactionKind::Move => "move",
                    TransactionKind::Mint => "mint",
                },
                fields_to_bytes(&record.consumed),
                fields_to_bytes(&record.created),
                to_bytes(record.fee_kind.logic_ref),
                to_bytes(record.fee_kind.label_ref),
                record.fee_quantity.to_be_bytes(),
                record.sent_at_block.to_be_bytes(),
                record.expires_at.to_be_bytes(),
                match record.state {
                    TransactionState::Proved => "proved",
                    TransactionState::InPool => "in_pool",
                    TransactionState::Settled => "settled",
                    TransactionState::Failed => "failed",
                },
            ],
        )
    }

    fn fee_policies(&self) -> Result<Vec<FeePolicy>, SqlCipherStoreError> {
        self.rows(
            "fee_policies",
            "SELECT logic_ref, label_ref, quantity FROM fee_policies ORDER BY logic_ref, label_ref",
            [],
            |row| {
                Ok(FeePolicy {
                    kind: TokenKind {
                        logic_ref: field(row, 0)?,
                        label_ref: field(row, 1)?,
                    },
                    quantity: u128::from_be_bytes(row.get(2)?),
                })
            },
        )
    }

    fn put_fee_policy(&mut self, policy: &FeePolicy) -> Result<(), SqlCipherStoreError> {
        self.execute(
            "INSERT OR REPLACE INTO fee_policies (logic_ref, label_ref, quantity) VALUES (?1, ?2, ?3)",
            params![
                to_bytes(policy.kind.logic_ref),
                to_bytes(policy.kind.label_ref),
                policy.quantity.to_be_bytes(),
            ],
        )
    }

    fn chain_cursor(&self) -> Result<Option<ChainCursor>, SqlCipherStoreError> {
        let mut rows = self.rows(
            "chain_cursor",
            "SELECT next_block, last_block_hash FROM chain_cursor",
            [],
            |row| {
                Ok(ChainCursor {
                    next_block: number(row, 0)?,
                    last_block_hash: row.get::<_, Option<[u8; 32]>>(1)?.map(B256::from),
                })
            },
        )?;
        Ok(rows.pop())
    }

    fn set_chain_cursor(&mut self, cursor: &ChainCursor) -> Result<(), SqlCipherStoreError> {
        self.execute(
            "INSERT OR REPLACE INTO chain_cursor (id, next_block, last_block_hash) VALUES (0, ?1, ?2)",
            params![cursor.next_block.to_be_bytes(), cursor.last_block_hash.map(|hash| hash.0)],
        )
    }

    fn commitments(&self) -> Result<Vec<Fr>, SqlCipherStoreError> {
        self.rows(
            "commitments",
            "SELECT commitment FROM commitments ORDER BY position",
            [],
            |row| field(row, 0),
        )
    }

    fn nullifiers(&self) -> Result<BTreeSet<Fr>, SqlCipherStoreError> {
        let nullifiers = self.rows(
            "nullifiers",
            "SELECT nullifier FROM nullifiers",
            [],
            |row| field(row, 0),
        )?;
        Ok(nullifiers.into_iter().collect())
    }

    fn add_chain_events(
        &mut self,
        block: u64,
        commitments: &[Fr],
        nullifiers: &[Fr],
    ) -> Result<(), SqlCipherStoreError> {
        for &commitment in commitments {
            self.execute(
                "INSERT INTO commitments (block, commitment) VALUES (?1, ?2)",
                params![block.to_be_bytes(), to_bytes(commitment)],
            )?;
        }
        for &nullifier in nullifiers {
            self.execute(
                "INSERT OR REPLACE INTO nullifiers (nullifier, block) VALUES (?1, ?2)",
                params![to_bytes(nullifier), block.to_be_bytes()],
            )?;
        }
        Ok(())
    }

    fn revert_chain_events(&mut self, block: u64) -> Result<(), SqlCipherStoreError> {
        // SQLite compares two blobs byte by byte, which orders big-endian numbers of the same length.
        self.execute(
            "DELETE FROM commitments WHERE block >= ?1",
            [block.to_be_bytes()],
        )?;
        self.execute(
            "DELETE FROM nullifiers WHERE block >= ?1",
            [block.to_be_bytes()],
        )?;
        self.execute(
            "DELETE FROM checkpoints WHERE block >= ?1",
            [block.to_be_bytes()],
        )?;
        self.execute(
            "DELETE FROM final_block WHERE block >= ?1",
            [block.to_be_bytes()],
        )
    }

    fn checkpoints(&self) -> Result<Vec<Checkpoint>, SqlCipherStoreError> {
        self.rows(
            "checkpoints",
            "SELECT block, hash FROM checkpoints ORDER BY block",
            [],
            checkpoint,
        )
    }

    fn add_checkpoints(&mut self, checkpoints: &[Checkpoint]) -> Result<(), SqlCipherStoreError> {
        for checkpoint in checkpoints {
            self.execute(
                "INSERT OR REPLACE INTO checkpoints (block, hash) VALUES (?1, ?2)",
                params![checkpoint.block.to_be_bytes(), checkpoint.hash.0],
            )?;
        }
        Ok(())
    }

    fn final_block(&self) -> Result<Option<Checkpoint>, SqlCipherStoreError> {
        let mut rows = self.rows(
            "final_block",
            "SELECT block, hash FROM final_block",
            [],
            checkpoint,
        )?;
        Ok(rows.pop())
    }

    fn set_final_block(&mut self, final_block: &Checkpoint) -> Result<(), SqlCipherStoreError> {
        self.execute(
            "INSERT OR REPLACE INTO final_block (id, block, hash) VALUES (0, ?1, ?2)",
            params![final_block.block.to_be_bytes(), final_block.hash.0],
        )?;
        self.execute(
            "DELETE FROM checkpoints WHERE block <= ?1",
            [final_block.block.to_be_bytes()],
        )
    }

    fn submissions(&self) -> Result<Vec<SubmissionRecord>, SqlCipherStoreError> {
        let mut solvers: BTreeMap<[u8; 32], Vec<SolverRef>> = BTreeMap::new();
        for (blob_hash, solver) in self.rows(
            "submission_solvers",
            "SELECT blob_hash, payload_keys, identifier FROM submission_solvers ORDER BY blob_hash, position",
            [],
            |row| {
                if let Some(identifier) = row.get_ref(2)?.as_str_or_null()? {
                    let identifier = identifier.parse().map_err(|_| Undecodable)?;
                    return Ok((row.get(0)?, SolverRef::Identifier(identifier)));
                }
                let (words, rest) = row.get_ref(1)?.as_blob()?.as_chunks::<32>();
                let fields: Vec<Fr> = words
                    .iter()
                    .map(|&word| from_bytes(word).map_err(|_| Undecodable))
                    .collect::<Decoded<_>>()?;
                let keys = rest
                    .is_empty()
                    .then(|| GrumpkinPublicKeys::from_fields(&fields))
                    .flatten()
                    .ok_or(Undecodable)?;
                Ok((row.get(0)?, SolverRef::Keys(keys)))
            },
        )? {
            solvers.entry(blob_hash).or_default().push(solver);
        }
        let mut receipts: BTreeMap<[u8; 32], Vec<Receipt<Vec<u8>>>> = BTreeMap::new();
        for (blob_hash, receipt) in self.rows(
            "submission_receipts",
            "SELECT blob_hash, pool, id, expires_at, withdrawal_token
             FROM submission_receipts ORDER BY blob_hash, position",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    Receipt {
                        pool: row.get(1)?,
                        id: row.get(2)?,
                        expires_at: number(row, 3)?,
                        withdrawal_token: WithdrawalToken::from_bytes(row.get(4)?),
                    },
                ))
            },
        )? {
            receipts.entry(blob_hash).or_default().push(receipt);
        }
        self.rows(
            "submissions",
            "SELECT blob_hash, blob, type, is_open, state, created_at, settled_block, settled_at, intent,
                    carried_transaction
             FROM submissions ORDER BY blob_hash",
            [],
            |row| {
                let blob_hash: [u8; 32] = row.get(0)?;
                let settled_block: Option<[u8; 8]> = row.get(6)?;
                let settled_at: Option<[u8; 8]> = row.get(7)?;
                let intent: Option<[u8; 8]> = row.get(8)?;
                let transaction: Option<[u8; 8]> = row.get(9)?;
                Ok(SubmissionRecord {
                    blob_hash,
                    blob: row.get(1)?,
                    submission_type: match row.get_ref(2)?.as_str()? {
                        "intent" => SubmissionType::Intent,
                        "fee" => SubmissionType::Fee,
                        _ => return Err(Undecodable),
                    },
                    is_open: row.get(3)?,
                    solvers: solvers.get(&blob_hash).cloned().unwrap_or_default(),
                    receipts: receipts.get(&blob_hash).cloned().unwrap_or_default(),
                    state: match row.get_ref(4)?.as_str()? {
                        "open" => SubmissionState::Open,
                        "settled" => SubmissionState::Settled,
                        "void" => SubmissionState::Void,
                        _ => return Err(Undecodable),
                    },
                    created_at: number(row, 5)?,
                    settlement: match (settled_block, settled_at) {
                        (Some(block), Some(seen_at)) => Some(Settlement {
                            block: u64::from_be_bytes(block),
                            seen_at: u64::from_be_bytes(seen_at),
                        }),
                        (None, None) => None,
                        _ => return Err(Undecodable),
                    },
                    carries: match (intent, transaction) {
                        (Some(id), None) => Carried::Intent(u64::from_be_bytes(id)),
                        (None, Some(id)) => Carried::Transaction(u64::from_be_bytes(id)),
                        _ => return Err(Undecodable),
                    },
                })
            },
        )
    }

    fn put_submission(&mut self, record: &SubmissionRecord) -> Result<(), SqlCipherStoreError> {
        let (intent, transaction) = match record.carries {
            Carried::Intent(id) => (Some(id.to_be_bytes()), None),
            Carried::Transaction(id) => (None, Some(id.to_be_bytes())),
        };
        self.execute(
            "INSERT OR REPLACE INTO submissions
             (blob_hash, blob, type, is_open, state, created_at, settled_block, settled_at, intent,
              carried_transaction)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                record.blob_hash,
                record.blob,
                match record.submission_type {
                    SubmissionType::Intent => "intent",
                    SubmissionType::Fee => "fee",
                },
                record.is_open,
                match record.state {
                    SubmissionState::Open => "open",
                    SubmissionState::Settled => "settled",
                    SubmissionState::Void => "void",
                },
                record.created_at.to_be_bytes(),
                record
                    .settlement
                    .map(|settlement| settlement.block.to_be_bytes()),
                record
                    .settlement
                    .map(|settlement| settlement.seen_at.to_be_bytes()),
                intent,
                transaction,
            ],
        )?;
        self.execute(
            "DELETE FROM submission_solvers WHERE blob_hash = ?1",
            [record.blob_hash],
        )?;
        for (position, solver) in (0u32..).zip(&record.solvers) {
            let (keys, identifier) = match solver {
                SolverRef::Keys(keys) => (Some(fields_to_bytes(&keys.to_fields())), None),
                SolverRef::Identifier(identifier) => (None, Some(identifier.to_string())),
            };
            self.execute(
                "INSERT INTO submission_solvers (blob_hash, position, payload_keys, identifier)
                 VALUES (?1, ?2, ?3, ?4)",
                params![record.blob_hash, position, keys, identifier],
            )?;
        }
        self.execute(
            "DELETE FROM submission_receipts WHERE blob_hash = ?1",
            [record.blob_hash],
        )?;
        for (position, receipt) in (0u32..).zip(&record.receipts) {
            self.execute(
                "INSERT INTO submission_receipts (blob_hash, position, pool, id, expires_at, withdrawal_token)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    record.blob_hash,
                    position,
                    receipt.pool,
                    receipt.id,
                    receipt.expires_at.to_be_bytes(),
                    receipt.withdrawal_token.as_bytes(),
                ],
            )?;
        }
        Ok(())
    }

    fn announcement_sequence_number(
        &self,
        identity: u32,
    ) -> Result<Option<u64>, SqlCipherStoreError> {
        let mut rows = self.rows(
            "announcements",
            "SELECT sequence_number FROM announcements WHERE identity = ?1",
            [identity],
            |row| number(row, 0),
        )?;
        Ok(rows.pop())
    }

    fn set_announcement_sequence_number(
        &mut self,
        identity: u32,
        sequence_number: u64,
    ) -> Result<(), SqlCipherStoreError> {
        self.execute(
            "INSERT OR REPLACE INTO announcements (identity, sequence_number) VALUES (?1, ?2)",
            params![identity, sequence_number.to_be_bytes()],
        )
    }
}

/// A checkpoint from the columns `block` and `hash`.
fn checkpoint(row: &Row<'_>) -> Decoded<Checkpoint> {
    Ok(Checkpoint {
        block: number(row, 0)?,
        hash: B256::from(row.get::<_, [u8; 32]>(1)?),
    })
}

fn number(row: &Row<'_>, index: usize) -> Decoded<u64> {
    Ok(u64::from_be_bytes(row.get(index)?))
}

fn field(row: &Row<'_>, index: usize) -> Decoded<Fr> {
    from_bytes(row.get::<_, [u8; 32]>(index)?).map_err(|_| Undecodable)
}

/// The field elements of a blob of 32-byte words.
fn fields(row: &Row<'_>, index: usize) -> Decoded<Vec<Fr>> {
    let (words, rest) = row.get_ref(index)?.as_blob()?.as_chunks::<32>();
    if !rest.is_empty() {
        return Err(Undecodable);
    }
    words
        .iter()
        .map(|&word| from_bytes(word).map_err(|_| Undecodable))
        .collect()
}

/// The owner in the three columns from `index`: the identity, the sequence number and the unpublished index.
fn owner(row: &Row<'_>, index: usize) -> Decoded<ResourceOwner> {
    Ok(ResourceOwner {
        identity: row.get(index)?,
        sequence_number: number(row, index + 1)?,
        unpublished: row.get(index + 2)?,
    })
}

/// The key event of the bytes that `KeyEvent::inception_bytes` wrote.
fn key_event(sequence_number: u64, bytes: &[u8]) -> Decoded<KeyEvent> {
    let (external_identity, next_key_digest) =
        <(account::ExternalIdentity, B256)>::abi_decode_params(bytes).map_err(|_| Undecodable)?;
    Ok(KeyEvent {
        sequence_number,
        external_identity,
        next_key_digest,
    })
}

fn external_identity(bytes: &[u8]) -> Decoded<ExternalIdentity> {
    let identity = account::ExternalIdentity::abi_decode(bytes).map_err(|_| Undecodable)?;
    ExternalIdentity::from_contract(&identity).map_err(|_| Undecodable)
}

//! FR-021: no error and no secret type of the wallet shows a secret. The tests format each `Error` variant with
//! `Display` and `Debug`, and each secret type with `Debug`, and look in the output for each test secret: its bytes as
//! hexadecimal digits and as a list of numbers, a secret field element as a decimal number, two words of a recovery
//! phrase in a row, and the store secret. The secret types have no `Display`, except `RecoveryPhrase`: its words are the
//! one secret that the wallet shows, when it creates the phrase. The Grumpkin secret keys have no `Debug`.

mod common;

use std::sync::Arc;

use anoma_arm::Fr;
use anoma_arm::field::to_bytes;
use anoma_arm::resource::Resource;
use anoma_discovery::GrumpkinSecretKeys;
use anoma_intent_pool::MemoryIntentPool;
use anoma_wallet::chain::MemoryChainReader;
use anoma_wallet::derivation::{
    DerivationError, DerivationSecret, PhraseError, RecoveryPhrase, Role,
};
use anoma_wallet::error::ChainRole;
use anoma_wallet::identity::{
    ExternalIdentityError, IdentifierString, InceptionError, InternalIdentity,
};
use anoma_wallet::resolver::MemoryKeyStateReader;
use anoma_wallet::rotation::RotationReason;
use anoma_wallet::solvers::AnnouncementCheckError;
use anoma_wallet::store::{MemoryStore, SqlCipherStore, StoreTx, SubmissionState, WalletStore};
use anoma_wallet::{Error, SolverChoice, SolverRef, TokenKind, Wallet};
use common::RecordingProver;

type MemoryWallet = Wallet<MemoryStore, MemoryKeyStateReader, MemoryChainReader, MemoryIntentPool>;

/// The secret of the encrypted store of the tests.
const STORE_SECRET: &str = "correct horse battery staple";

/// The number of variants of `Error`, which `variant` numbers from 0.
const ERROR_VARIANTS: usize = 46;

/// The secrets of the tests, and the texts that would show them.
struct Secrets {
    phrase: RecoveryPhrase,
    other_phrase: RecoveryPhrase,
    needles: Vec<String>,
}

impl Secrets {
    fn new() -> anyhow::Result<Self> {
        let phrase = RecoveryPhrase::generate();
        let other_phrase = RecoveryPhrase::generate();
        let mut needles = Vec::new();
        for words in [&phrase, &other_phrase].map(RecoveryPhrase::to_string) {
            let words: Vec<&str> = words.split_whitespace().collect();
            needles.extend(words.windows(2).map(|pair| pair.join(" ")));
        }
        needles.push(STORE_SECRET.to_string());
        let mut secrets = Self {
            phrase,
            other_phrase,
            needles,
        };
        for identity in secrets.internal_identities()? {
            secrets.add_bytes(&identity.owner_signing_key().to_bytes());
            secrets.add_field(identity.nullifier_key().0);
            secrets.add_field(identity.discovery_secret_key().scalar());
            secrets.add_field(identity.decryption_key().scalar());
        }
        for secret in secrets.derivation_secrets()? {
            let (key, chain_code) = secret.to_bytes();
            secrets.add_bytes(key.as_ref());
            secrets.add_bytes(chain_code.as_ref());
        }
        Ok(secrets)
    }

    /// The keys of key events 0 and 1 of owner identity 0 of each phrase, of an unpublished external identity of key
    /// event 0, and of issuer identity 0.
    fn internal_identities(&self) -> anyhow::Result<Vec<InternalIdentity>> {
        let mut identities = Vec::new();
        for phrase in [&self.phrase, &self.other_phrase] {
            identities.extend([
                phrase.internal_identity(0, 0)?,
                phrase.internal_identity(0, 1)?,
                phrase.derivation_secret(0, 0)?.unpublished_identity(0)?,
                phrase.issuer_identity(0)?,
            ]);
        }
        Ok(identities)
    }

    fn derivation_secrets(&self) -> anyhow::Result<Vec<DerivationSecret>> {
        Ok(vec![
            self.phrase.derivation_secret(0, 0)?,
            self.phrase.derivation_secret(0, 1)?,
            self.other_phrase.derivation_secret(0, 0)?,
        ])
    }

    /// Each 8 bytes of the secret in hexadecimal digits, and its first 4 bytes as `Debug` shows a list of bytes.
    fn add_bytes(&mut self, bytes: &[u8]) {
        self.needles.extend(bytes.chunks(8).map(hex::encode));
        self.needles
            .push(format!("{:?}", &bytes[..4]).replace(']', ""));
    }

    /// The bytes of the field element, and the field element in decimal digits.
    fn add_field<F: ark_ff::PrimeField>(&mut self, value: F) {
        self.add_bytes(&to_bytes(value));
        self.needles.push(value.into_bigint().to_string());
    }

    /// Fails if the text shows a secret.
    fn check(&self, name: &str, text: &str) {
        let lower = text.to_lowercase();
        for needle in &self.needles {
            assert!(
                !lower.contains(&needle.to_lowercase()),
                "{name} shows the secret {needle:?}: {text}"
            );
        }
    }

    /// Fails if `Display`, `Debug` or the alternate `Debug` of the error, or of an error in its sources, shows a secret.
    fn check_error(&self, error: &(dyn std::error::Error + 'static)) {
        let name = format!("{error:?}");
        let mut source = Some(error);
        while let Some(error) = source {
            self.check(&name, &error.to_string());
            self.check(&name, &format!("{error:?}"));
            self.check(&name, &format!("{error:#?}"));
            source = error.source();
        }
    }
}

/// A wallet in memory with owner identity 0 of the phrase.
async fn wallet(phrase: &RecoveryPhrase) -> anyhow::Result<MemoryWallet> {
    let parts = common::parts(Arc::new(RecordingProver::default()));
    let mut wallet = Wallet::create(MemoryStore::default(), parts).await?;
    wallet.create_identity(phrase)?;
    Ok(wallet)
}

/// The number of the variant of the error. The match has no wildcard, so a new variant fails to compile here until it
/// has a number and `each_error` makes one.
fn variant(error: &Error) -> usize {
    match error {
        Error::WrongPhrase { .. } => 0,
        Error::Phrase(_) => 1,
        Error::Derivation(_) => 2,
        Error::InvalidIdentifierString(_) => 3,
        Error::WrongHomeChain { .. } => 4,
        Error::InceptionMismatch { .. } => 5,
        Error::NotResolvable { .. } => 6,
        Error::InvalidKeyEvent { .. } => 7,
        Error::InvalidKeyState { .. } => 8,
        Error::InsufficientFunds { .. } => 9,
        Error::Surplus { .. } => 10,
        Error::TooManyResources { .. } => 11,
        Error::NotOnChain { .. } => 12,
        Error::NoCreatedResource => 13,
        Error::UnknownResource { .. } => 14,
        Error::ResourceSpent { .. } => 15,
        Error::EmptyMove => 16,
        Error::MixedIdentities { .. } => 17,
        Error::Sign { .. } => 18,
        Error::NoFeePolicy { .. } => 19,
        Error::ForeignKeyEvent { .. } => 20,
        Error::UnknownIdentity { .. } => 21,
        Error::UnknownIntent { .. } => 22,
        Error::IntentNotOpen { .. } => 23,
        Error::IssuerCannotRotate { .. } => 24,
        Error::NotIssuer { .. } => 25,
        Error::PhraseInUse { .. } => 26,
        Error::MintOverflow { .. } => 27,
        Error::WrongChain { .. } => 28,
        Error::OtherDeployment { .. } => 29,
        Error::NoWallet => 30,
        Error::WalletExists => 31,
        Error::StoreNotEmpty => 32,
        Error::Store(_) => 33,
        Error::Chain(_) => 34,
        Error::KeyStates(_) => 35,
        Error::Pool(_) => 36,
        Error::Prover(_) => 37,
        Error::Submitter(_) => 38,
        Error::Discovery(_) => 39,
        Error::NoSolver => 40,
        Error::NoPool => 41,
        Error::UnknownSolver { .. } => 42,
        Error::InvalidAnnouncement { .. } => 43,
        Error::UnknownSubmission { .. } => 44,
        Error::SubmissionClosed { .. } => 45,
    }
}

/// At least one error of each variant. The errors come from the operations that use the secrets where a test can make
/// them fail, and else hold the public values of the identities of the secrets.
async fn each_error(secrets: &Secrets) -> anyhow::Result<Vec<Error>> {
    let mut errors = Vec::new();

    // A rotation with another phrase, and a second wallet of a phrase that the first one has.
    let mut wallet = wallet(&secrets.phrase).await?;
    errors.extend(
        wallet
            .rotate(0, &secrets.other_phrase, RotationReason::Theft)
            .err(),
    );
    errors.extend(wallet.create_issuer(&secrets.phrase).err());
    let identifier_string = wallet.identifier_string(0).await?;
    let solver = SolverChoice::keys(GrumpkinSecretKeys::random().public_keys());
    errors.extend(
        wallet
            .mint(0, &identifier_string, 1, 0, &solver)
            .await
            .err(),
    );
    // No solver, and a solver whose identifier string no announcement in the pools names.
    let unannounced = SolverChoice {
        solvers: vec![SolverRef::Identifier(identifier_string.clone())],
        open: false,
    };
    for choice in [SolverChoice::default(), unannounced] {
        errors.extend(
            wallet
                .mint(0, &identifier_string, 1, 0, &choice)
                .await
                .err(),
        );
    }
    let identifier = identifier_string.identifier;

    // Phrases with a typo, a wrong checksum, and a word too few.
    let words = secrets.phrase.to_string();
    let words: Vec<&str> = words.split_whitespace().collect();
    let typo = format!("{} {}x", words[..23].join(" "), words[23]);
    let other_last_word = secrets
        .other_phrase
        .to_string()
        .split_whitespace()
        .last()
        .unwrap_or_default()
        .to_string();
    let checksum = format!("{} {other_last_word}", words[..23].join(" "));
    for text in [typo, checksum, words[..23].join(" ")] {
        errors.extend(text.parse::<RecoveryPhrase>().err().map(Error::from));
    }
    errors.extend(
        [
            PhraseError::WordCount(23),
            PhraseError::UnknownWord(24),
            PhraseError::Checksum,
        ]
        .map(Error::Phrase),
    );
    errors.extend(
        secrets
            .phrase
            .internal_identity(0, 1 << 31)
            .err()
            .map(Error::from),
    );
    errors.extend(
        [
            DerivationError::IndexTooLarge(1 << 31),
            DerivationError::ZeroKey(Role::DiscoveryKey),
            DerivationError::InvalidDerivationSecret,
        ]
        .map(Error::Derivation),
    );

    // An identifier string of another home chain, and one that is not valid.
    let mut other_chain = identifier_string.clone();
    other_chain.home_chain_id += 1;
    errors.extend(wallet.resolve(&other_chain).await.err());
    errors.extend(
        format!("{identifier_string}x")
            .parse::<IdentifierString>()
            .err()
            .map(Error::from),
    );

    // A store that the wrong secret opens.
    let directory = tempfile::TempDir::new()?;
    let database = directory.path().join("wallet.db");
    drop(SqlCipherStore::create(&database, STORE_SECRET.as_bytes())?);
    errors.extend(
        SqlCipherStore::open(&database, b"wrong")
            .err()
            .map(|error| Error::Store(Box::new(error))),
    );

    let kind = TokenKind {
        logic_ref: common::token_logic_ref(),
        label_ref: Fr::from(5u64),
    };
    let owner = secrets.phrase.internal_identity(0, 0)?.external_identity();
    let commitment = Resource {
        logic_ref: kind.logic_ref,
        label_ref: kind.label_ref,
        value_ref: owner.owner_key_hash(),
        quantity: 7,
        nonce: Fr::from(1u64),
        nullifier_key_commitment: owner.nullifier_key_commitment,
        is_ephemeral: false,
        rand_seed: Fr::from(2u64),
    }
    .commitment();
    let part = || Box::new(std::io::Error::other("the part fails"));
    let blob_hash = [1; 32];
    errors.extend([
        Error::InceptionMismatch { identifier },
        Error::NotResolvable { identifier },
        Error::InvalidKeyEvent {
            identifier,
            sequence_number: 1,
        },
        Error::InvalidKeyState {
            identifier,
            source: ExternalIdentityError::DiscoveryKey,
        },
        Error::InvalidIdentifierString(
            anoma_wallet::identity::IdentifierStringError::InvalidInception(
                InceptionError::Length(3),
            ),
        ),
        Error::InsufficientFunds {
            kind,
            needed: 8,
            available: 7,
        },
        Error::Surplus { kind, quantity: 1 },
        Error::TooManyResources { needed: 9, max: 8 },
        Error::NotOnChain { commitment },
        Error::NoCreatedResource,
        Error::UnknownResource { commitment },
        Error::ResourceSpent { commitment },
        Error::EmptyMove,
        Error::MixedIdentities { first: 0, other: 1 },
        Error::Sign {
            identity: 0,
            source: anoma_account::Error::NotTheOwnerKey,
        },
        Error::NoFeePolicy { kind },
        Error::ForeignKeyEvent {
            identifier,
            sequence_number: 1,
        },
        Error::UnknownIdentity { identity: 3 },
        Error::UnknownIntent { intent: 3 },
        Error::IntentNotOpen { intent: 3 },
        Error::IssuerCannotRotate { identity: 1 },
        Error::PhraseInUse { identity: 0 },
        Error::MintOverflow {
            quantity: u128::MAX,
            fee: 1,
        },
        Error::WrongChain {
            role: ChainRole::Home,
            expected: 1,
            found: 2,
        },
        Error::OtherDeployment {
            role: ChainRole::Settlement,
        },
        Error::NoWallet,
        Error::WalletExists,
        Error::StoreNotEmpty,
        Error::NoPool,
        Error::InvalidAnnouncement {
            identifier: identifier_string.to_string(),
            reason: AnnouncementCheckError::StaleKeyEvent {
                announced: 0,
                current: 1,
            },
        },
        // Any blob hash: a blob hash is public.
        Error::UnknownSubmission { blob_hash },
        Error::SubmissionClosed {
            blob_hash,
            state: SubmissionState::Settled,
        },
        Error::Chain(part()),
        Error::KeyStates(part()),
        Error::Pool(part()),
        Error::Prover(part()),
        Error::Submitter(part()),
        Error::Discovery(part()),
    ]);
    Ok(errors)
}

#[tokio::test]
async fn no_error_shows_a_secret() -> anyhow::Result<()> {
    let secrets = Secrets::new()?;
    let errors = each_error(&secrets).await?;

    let mut variants: Vec<usize> = errors.iter().map(variant).collect();
    variants.sort();
    variants.dedup();
    assert_eq!(
        variants,
        (0..ERROR_VARIANTS).collect::<Vec<_>>(),
        "the test makes an error of each variant"
    );
    for error in &errors {
        secrets.check_error(error);
    }
    Ok(())
}

#[tokio::test]
async fn debug_of_each_secret_type_and_of_the_records_that_hold_them_shows_no_secret()
-> anyhow::Result<()> {
    let secrets = Secrets::new()?;
    secrets.check("RecoveryPhrase", &format!("{:?}", secrets.phrase));
    secrets.check("RecoveryPhrase", &format!("{:#?}", secrets.phrase));
    for identity in secrets.internal_identities()? {
        secrets.check("InternalIdentity", &format!("{identity:?}"));
        secrets.check("InternalIdentity", &format!("{identity:#?}"));
    }
    for secret in secrets.derivation_secrets()? {
        secrets.check("DerivationSecret", &format!("{secret:?}"));
        secrets.check("DerivationSecret", &format!("{secret:#?}"));
    }

    // The store records that hold the keys, and the wallet.
    let mut wallet = wallet(&secrets.phrase).await?;
    wallet.create_issuer(&secrets.other_phrase)?;
    let mut store = wallet.store().clone();
    let key_events = store.transaction(|tx| {
        Ok::<_, std::convert::Infallible>((tx.key_events(0)?, tx.key_events(1)?))
    })?;
    secrets.check("KeyEventRecord", &format!("{key_events:?}"));
    secrets.check("KeyEventRecord", &format!("{key_events:#?}"));
    secrets.check("MemoryStore", &format!("{store:?}"));
    Ok(())
}

//! The errors of the wallet operations. No variant holds a secret, and each message names the item that failed
//! (FR-021).

use anoma_arm::Fr;

use crate::TokenKind;
use crate::derivation::{DerivationError, PhraseError};
use crate::identity::{ExternalIdentityError, Identifier, IdentifierStringError};
use crate::solvers::AnnouncementCheckError;
use crate::store::{IdentityKind, SubmissionState};

/// The error of a part of the wallet: its store, a chain, the pool, the prover or the submitter.
pub type PartError = Box<dyn std::error::Error + Send + Sync>;

/// The chain of a part of the wallet, which `Wallet::create` and `Wallet::open` compare with the deployments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChainRole {
    /// The chain of the `KeyStateReader`.
    Home,
    /// The chain of the `ChainReader`.
    Settlement,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The phrase does not derive the identity, or the next owner key of a rotation is not the committed one (FR-011).
    #[error("the recovery phrase does not derive the keys of identity {identity}")]
    WrongPhrase { identity: u32 },
    #[error(transparent)]
    Phrase(#[from] PhraseError),
    #[error(transparent)]
    Derivation(#[from] DerivationError),
    #[error(transparent)]
    InvalidIdentifierString(#[from] IdentifierStringError),
    #[error(
        "the identifier string names the home chain eip155:{found}, and the home chain of the deployment is \
         eip155:{expected}"
    )]
    WrongHomeChain { expected: u64, found: u64 },
    #[error(
        "the CREATE2 address of the inception in the identifier string is not the identifier {identifier}"
    )]
    InceptionMismatch { identifier: Identifier },
    #[error(
        "the account {identifier} has no key event on the home chain, and its identifier string has no inception"
    )]
    NotResolvable { identifier: Identifier },
    #[error(
        "key event {sequence_number} of the account {identifier} on the home chain fails its check"
    )]
    InvalidKeyEvent {
        identifier: Identifier,
        sequence_number: u64,
    },
    #[error(
        "the key state of the account {identifier} on the home chain is not a valid external identity: {source}"
    )]
    InvalidKeyState {
        identifier: Identifier,
        source: ExternalIdentityError,
    },
    #[error("{needed} of the kind {kind} are needed, and {available} are available")]
    InsufficientFunds {
        kind: TokenKind,
        needed: u128,
        available: u128,
    },
    #[error(
        "the partial transaction leaves {quantity} of the kind {kind} besides the fee, which the solver would take"
    )]
    Surplus { kind: TokenKind, quantity: u128 },
    #[error(
        "the transfer needs {needed} resources in one action, and an action takes at most {max}"
    )]
    TooManyResources { needed: usize, max: usize },
    #[error(
        "the commitment {} of a resource of the wallet is not in the commitment tree that the wallet keeps",
        crate::to_hex(*commitment)
    )]
    NotOnChain { commitment: Fr },
    #[error("the partial transaction creates no resource, so no resource carries its fee payload")]
    NoCreatedResource,
    #[error("the wallet has no resource with the commitment {}", crate::to_hex(*commitment))]
    UnknownResource { commitment: Fr },
    #[error(
        "the resource with the commitment {} is spent, so no move consumes it",
        crate::to_hex(*commitment)
    )]
    ResourceSpent { commitment: Fr },
    #[error("the move consumes no resource")]
    EmptyMove,
    #[error(
        "the move consumes resources of the identities {first} and {other}, and a move takes the resources of one \
         identity"
    )]
    MixedIdentities { first: u32, other: u32 },
    #[error("the rotation of identity {identity} cannot be signed: {source}")]
    Sign {
        identity: u32,
        source: anoma_account::Error,
    },
    #[error("the kind {kind} has no fee policy, so the wallet does not move its resources")]
    NoFeePolicy { kind: TokenKind },
    /// A key event on the home chain that the phrase does not derive: someone else has the recovery phrase.
    #[error(
        "key event {sequence_number} of the account {identifier} on the home chain is not one that the phrase derives"
    )]
    ForeignKeyEvent {
        identifier: Identifier,
        sequence_number: u64,
    },
    #[error("the wallet has no identity {identity}")]
    UnknownIdentity { identity: u32 },
    #[error("the wallet has no intent {intent}")]
    UnknownIntent { intent: u64 },
    #[error("intent {intent} is not open")]
    IntentNotOpen { intent: u64 },
    #[error("identity {identity} is an issuer identity, which never rotates")]
    IssuerCannotRotate { identity: u32 },
    #[error("identity {identity} is an owner identity, which issues no tokens")]
    NotIssuer { identity: u32 },
    /// An issuer identity needs a phrase that derives no other identity of the wallet (FR-018).
    #[error(
        "the recovery phrase derives identity {identity} of the wallet, and an issuer identity needs a phrase of its own"
    )]
    PhraseInUse { identity: u32 },
    #[error("the mint of {quantity} with the fee {fee} needs more than 128 bits")]
    MintOverflow { quantity: u128, fee: u128 },
    #[error("the submission has no chosen solver and is not open, so no solver reads its payloads")]
    NoSolver,
    #[error("the wallet has no intent pool for the submission")]
    NoPool,
    #[error("no valid announcement in the pools names the solver {identifier}")]
    UnknownSolver { identifier: String },
    #[error("the announcement of the solver {identifier} is not valid: {reason}")]
    InvalidAnnouncement {
        identifier: String,
        reason: AnnouncementCheckError,
    },
    #[error(
        "the wallet has no submission with the blob hash {}",
        alloy::hex::encode(blob_hash)
    )]
    UnknownSubmission { blob_hash: [u8; 32] },
    #[error(
        "the submission with the blob hash {} is {state:?}, so no solver can fill it",
        alloy::hex::encode(blob_hash)
    )]
    SubmissionClosed {
        blob_hash: [u8; 32],
        state: SubmissionState,
    },
    #[error(
        "the {role:?} chain of the wallet has the chain ID {expected}, and its RPC has the chain ID {found}"
    )]
    WrongChain {
        role: ChainRole,
        expected: u64,
        found: u64,
    },
    #[error("the {role:?} deployment of the wallet parts is not the one in the wallet store")]
    OtherDeployment { role: ChainRole },
    #[error("the wallet store has no settings: create the wallet first")]
    NoWallet,
    #[error("the wallet store already has a wallet")]
    WalletExists,
    #[error(
        "the wallet store has an identity or chain data, and a restore needs a store with neither"
    )]
    StoreNotEmpty,
    #[error("the wallet restores only owner phrases, not a phrase of the kind {kind:?}")]
    UnsupportedRestoreKind { kind: IdentityKind },
    #[error("the wallet store fails: {0}")]
    Store(PartError),
    #[error("the settlement chain reader fails: {0}")]
    Chain(PartError),
    #[error("the key state reader of the home chain fails: {0}")]
    KeyStates(PartError),
    #[error("the intent pool fails: {0}")]
    Pool(PartError),
    #[error("the prover fails: {0}")]
    Prover(PartError),
    #[error("the key event submitter fails: {0}")]
    Submitter(PartError),
    #[error("the discovery payload of a created resource fails: {0}")]
    Discovery(PartError),
}

impl Error {
    pub(crate) fn store(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Store(Box::new(error))
    }

    pub(crate) fn chain(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Chain(Box::new(error))
    }

    pub(crate) fn key_states(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::KeyStates(Box::new(error))
    }

    pub(crate) fn pool(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Pool(Box::new(error))
    }

    pub(crate) fn prover(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Prover(Box::new(error))
    }

    pub(crate) fn discovery(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Discovery(Box::new(error))
    }
}

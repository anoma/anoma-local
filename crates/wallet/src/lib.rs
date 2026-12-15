//! The wallet of anoma-local: the identities and keys of a user, their resources, and the transactions that spend them.

pub mod chain;
pub mod derivation;
pub mod error;
pub mod identity;
pub mod intents;
pub mod issuer;
pub mod resolver;
pub mod restore;
pub mod rotation;
pub mod scan;
pub mod solvers;
pub mod state;
pub mod store;
pub mod submissions;
pub mod submit;
#[cfg(feature = "testing")]
pub mod testing;
pub mod transaction;

use std::fmt;
use std::sync::Arc;

use anoma_arm::Fr;
use anoma_arm::field::to_hex;
use anoma_bindings::deployments::{Deployment, HomeDeployment};
use anoma_discovery::GrumpkinPublicKeys;
use anoma_intent_pool::IntentPool;
use anoma_prover::circuit_prover::CircuitProver;

use crate::chain::ChainReader;
use crate::error::ChainRole;
use crate::resolver::KeyStateReader;
use crate::store::{Settings, StoreTx, WalletStore};

pub use error::Error;

/// The prover of the circuits, which the wallet shares between its operations.
pub type SharedProver = Arc<dyn CircuitProver + Send + Sync>;

/// The parts of a wallet besides its store: the readers of the home and the settlement chain, the intent pools, the
/// prover and the deployments.
pub struct WalletParts<K, C, P> {
    pub key_states: K,
    pub chain: C,
    /// The pools that get each submission (FR-002).
    pub pools: Vec<P>,
    pub prover: SharedProver,
    /// The home chain (D14): chain ID, factory and implementation addresses.
    pub home: HomeDeployment,
    /// The settlement chain: chain ID, verifier address, deployment block.
    pub deployment: Deployment,
    /// The solvers of the moves that the scan sends for the late resources of earlier keys (FR-012). With no solver and
    /// not open, the scan reports each late resource as not sent.
    pub move_solvers: SolverChoice,
}

/// The solvers that get the payloads of a submission (contracts/library.md).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SolverChoice {
    pub solvers: Vec<SolverRef>,
    /// Encrypts the payloads also to the open keys (D5), so that each party reads them.
    pub open: bool,
}

impl SolverChoice {
    /// The choice of one solver by its payload keys.
    pub fn keys(keys: GrumpkinPublicKeys) -> Self {
        Self {
            solvers: vec![SolverRef::Keys(keys)],
            open: false,
        }
    }

    /// The payload keys of each chosen solver, then the open keys if the choice is open. A choice with no solver that
    /// is not open gives `NoSolver`.
    pub fn payload_keys(&self) -> Result<Vec<GrumpkinPublicKeys>, Error> {
        if self.solvers.is_empty() && !self.open {
            return Err(Error::NoSolver);
        }
        Ok(self
            .solvers
            .iter()
            .map(|&SolverRef::Keys(keys)| keys)
            .chain(self.open.then(GrumpkinPublicKeys::open))
            .collect())
    }
}

/// A solver that the user chose: it gets the payloads of a submission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolverRef {
    /// The payload keys of the solver.
    Keys(GrumpkinPublicKeys),
}

/// The wallet of a user: its store and its parts (contracts/library.md).
pub struct Wallet<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> {
    pub(crate) store: S,
    pub(crate) parts: WalletParts<K, C, P>,
}

impl<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> Wallet<S, K, C, P> {
    /// A wallet on a store with no wallet. It writes the deployments of `parts` to the store, after it checks that the
    /// RPC of each chain has the chain ID of its deployment.
    pub async fn create(mut store: S, parts: WalletParts<K, C, P>) -> Result<Self, Error> {
        if transact(&mut store, |tx| Ok(tx.settings()?))?.is_some() {
            return Err(Error::WalletExists);
        }
        check_chain_ids(&parts).await?;
        let settings = Settings {
            home: parts.home,
            deployment: parts.deployment,
        };
        transact(&mut store, |tx| {
            if tx.settings()?.is_some() {
                return Err(Stop::Wallet(Error::WalletExists));
            }
            Ok(tx.set_settings(&settings)?)
        })?;
        Ok(Self { store, parts })
    }

    /// The wallet of a store that `create` wrote. The deployments of `parts` must be the ones in the store, and the RPC
    /// of each chain must have the chain ID of its deployment.
    pub async fn open(mut store: S, parts: WalletParts<K, C, P>) -> Result<Self, Error> {
        let settings = transact(&mut store, |tx| Ok(tx.settings()?))?.ok_or(Error::NoWallet)?;
        if settings.home != parts.home {
            return Err(Error::OtherDeployment {
                role: ChainRole::Home,
            });
        }
        if settings.deployment != parts.deployment {
            return Err(Error::OtherDeployment {
                role: ChainRole::Settlement,
            });
        }
        check_chain_ids(&parts).await?;
        Ok(Self { store, parts })
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    pub fn parts(&self) -> &WalletParts<K, C, P> {
        &self.parts
    }

    /// The store and the parts, for example to open the store again.
    pub fn into_parts(self) -> (S, WalletParts<K, C, P>) {
        (self.store, self.parts)
    }
}

/// Checks that the RPC of each chain has the chain ID of its deployment.
async fn check_chain_ids<K: KeyStateReader, C: ChainReader, P>(
    parts: &WalletParts<K, C, P>,
) -> Result<(), Error> {
    let home = parts
        .key_states
        .chain_id()
        .await
        .map_err(Error::key_states)?;
    if home != parts.home.chain_id {
        return Err(Error::WrongChain {
            role: ChainRole::Home,
            expected: parts.home.chain_id,
            found: home,
        });
    }
    let settlement = parts.chain.chain_id().await.map_err(Error::chain)?;
    if settlement != parts.deployment.verifier.chain_id {
        return Err(Error::WrongChain {
            role: ChainRole::Settlement,
            expected: parts.deployment.verifier.chain_id,
            found: settlement,
        });
    }
    Ok(())
}

/// Why a store transaction of the wallet stops: an error of the store, or of the wallet.
pub(crate) enum Stop<E> {
    Store(E),
    Wallet(Error),
}

impl<E> From<E> for Stop<E> {
    fn from(error: E) -> Self {
        Self::Store(error)
    }
}

/// Runs `change` in a transaction of the store.
pub(crate) fn transact<S: WalletStore, T>(
    store: &mut S,
    change: impl FnOnce(&mut S::Tx<'_>) -> Result<T, Stop<S::Error>>,
) -> Result<T, Error> {
    store.transaction(change).map_err(|stop| match stop {
        Stop::Store(error) => Error::store(error),
        Stop::Wallet(error) => error,
    })
}

/// The kind of a token: the logic ref and the label ref of its resources.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenKind {
    pub logic_ref: Fr,
    pub label_ref: Fr,
}

impl fmt::Display for TokenKind {
    /// The logic ref and the label ref, each as 64 hexadecimal digits after `0x`, with a slash between them.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", to_hex(self.logic_ref), to_hex(self.label_ref))
    }
}

//! The key state reader of the home chain and the resolution of an identifier (contracts/interfaces.md,
//! KeyStateReader).

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use crate::identity::{Identifier, SignedKeyEvent};

/// Reads the key events of an identifier on the home chain.
pub trait KeyStateReader {
    type Error: std::error::Error + Send + Sync + 'static;

    /// The chain ID of the chain that the reader reads.
    fn chain_id(&self) -> impl Future<Output = Result<u64, Self::Error>> + Send;

    /// The key events of the account at `identifier` on the home chain, in order; empty if the account has no code.
    /// The reader does not check them; the resolver does (data-model, Key state).
    fn key_events(
        &self,
        identifier: Identifier,
    ) -> impl Future<Output = Result<Vec<SignedKeyEvent>, Self::Error>> + Send;
}

/// A home chain in memory, for unit tests. A `MemoryKeyEventSubmitter` of the same chain changes it.
#[derive(Clone, Debug)]
pub struct MemoryKeyStateReader {
    pub(crate) chain: Arc<Mutex<MemoryHomeChain>>,
}

/// The key events of each account of a home chain in memory.
#[derive(Debug)]
pub(crate) struct MemoryHomeChain {
    pub(crate) chain_id: u64,
    pub(crate) accounts: BTreeMap<Identifier, Vec<SignedKeyEvent>>,
}

impl MemoryKeyStateReader {
    /// An empty home chain with the chain ID.
    pub fn new(chain_id: u64) -> Self {
        Self {
            chain: Arc::new(Mutex::new(MemoryHomeChain {
                chain_id,
                accounts: BTreeMap::new(),
            })),
        }
    }

    /// Appends a key event to the account of its identifier, with no check, as a test needs it.
    pub fn push(&self, key_event: SignedKeyEvent) {
        self.lock()
            .accounts
            .entry(key_event.identifier)
            .or_default()
            .push(key_event);
    }

    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, MemoryHomeChain> {
        self.chain.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl KeyStateReader for MemoryKeyStateReader {
    type Error = Infallible;

    async fn chain_id(&self) -> Result<u64, Infallible> {
        Ok(self.lock().chain_id)
    }

    async fn key_events(&self, identifier: Identifier) -> Result<Vec<SignedKeyEvent>, Infallible> {
        Ok(self
            .lock()
            .accounts
            .get(&identifier)
            .cloned()
            .unwrap_or_default())
    }
}

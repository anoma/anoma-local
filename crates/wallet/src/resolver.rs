//! The key state reader of the home chain and the resolution of an identifier (contracts/interfaces.md,
//! KeyStateReader).

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use alloy::primitives::U256;
use alloy::providers::{DynProvider, Provider};
use alloy::rpc::types::Filter;
use alloy::sol_types::SolEvent;
use anoma_bindings::deployments::HomeDeployment;
use anoma_bindings::generated::p256_account::P256Account::KeyStateSet;
use anoma_intent_pool::IntentPool;

use crate::chain::{ChainReader, RpcReadError, decode};
use crate::identity::{
    ExternalIdentity, Identifier, IdentifierString, KeyEvent, KeyState, SignedKeyEvent,
};
use crate::store::WalletStore;
use crate::{Error, Wallet};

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

    /// Removes the key events of the account from the sequence number on, as a reorg of the home chain does.
    pub fn remove_from(&self, identifier: Identifier, sequence_number: u64) {
        if let Some(events) = self.lock().accounts.get_mut(&identifier) {
            events.retain(|event| event.key_event.sequence_number < sequence_number);
        }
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

/// The key state reader on an Ethereum RPC of the home chain. It reads the `KeyStateSet` events of the account, from
/// the deployment block of the factory, in ranges of at most `block_range` blocks. It reads no event of an address with
/// no code.
#[derive(Clone, Debug)]
pub struct RpcKeyStateReader {
    provider: DynProvider,
    from_block: u64,
    block_range: u64,
}

impl RpcKeyStateReader {
    /// A reader from `from_block`, the deployment block of the factory, which asks for at most `block_range` blocks in
    /// one request. A range of 0 is a range of 1.
    pub fn new(provider: DynProvider, from_block: u64, block_range: u64) -> Self {
        Self {
            provider,
            from_block,
            block_range: block_range.max(1),
        }
    }
}

impl KeyStateReader for RpcKeyStateReader {
    type Error = RpcReadError;

    async fn chain_id(&self) -> Result<u64, RpcReadError> {
        Ok(self.provider.get_chain_id().await?)
    }

    async fn key_events(
        &self,
        identifier: Identifier,
    ) -> Result<Vec<SignedKeyEvent>, RpcReadError> {
        if self.provider.get_code_at(identifier.0).await?.is_empty() {
            return Ok(Vec::new());
        }
        let home_chain_id = self.provider.get_chain_id().await?;
        let latest = self.provider.get_block_number().await?;
        let mut key_events = Vec::new();
        let mut from = self.from_block;
        while from <= latest {
            let to = latest.min(from.saturating_add(self.block_range - 1));
            let filter = Filter::new()
                .address(identifier.0)
                .event_signature(KeyStateSet::SIGNATURE_HASH)
                .from_block(from)
                .to_block(to);
            let mut logs = self.provider.get_logs(&filter).await?;
            logs.sort_by_key(|log| (log.block_number, log.log_index));
            for log in &logs {
                let event = decode::<KeyStateSet>(log)?;
                key_events.push(SignedKeyEvent {
                    home_chain_id,
                    identifier,
                    inception: None,
                    key_event: KeyEvent {
                        sequence_number: u64::try_from(event.sequenceNumber).map_err(|_| {
                            RpcReadError::InvalidValue {
                                event: KeyStateSet::SIGNATURE,
                            }
                        })?,
                        external_identity: event.externalIdentity,
                        next_key_digest: event.nextKeyDigest,
                    },
                    signature: event.signature,
                });
            }
            from = to + 1;
        }
        Ok(key_events)
    }
}

/// The key state of the account at `identifier` from its key events on the home chain, after the checks of
/// data-model.md (Key state); `None` if the account has no key event. The first key event is the inception, whose
/// CREATE2 address is the identifier. Each rotation has the next sequence number, the digest of its owner key is the
/// next key digest of the key event before, and its owner key signed its rotation message.
pub fn check_key_events(
    home: &HomeDeployment,
    identifier: Identifier,
    key_events: &[SignedKeyEvent],
) -> Result<Option<KeyState>, Error> {
    let invalid = |sequence_number| Error::InvalidKeyEvent {
        identifier,
        sequence_number,
    };
    let Some((inception, rotations)) = key_events.split_first() else {
        return Ok(None);
    };
    if inception.identifier != identifier
        || inception.key_event.sequence_number != 0
        || inception.key_event.identifier(home) != identifier
    {
        return Err(invalid(inception.key_event.sequence_number));
    }
    let mut current = &inception.key_event;
    for rotation in rotations {
        let key_event = &rotation.key_event;
        let sequence_number = current.sequence_number + 1;
        let owner_key = anoma_account::verifying_key(&key_event.external_identity.ownerKey)
            .map_err(|_| invalid(key_event.sequence_number))?;
        if rotation.identifier != identifier
            || key_event.sequence_number != sequence_number
            || anoma_account::key_digest(&owner_key) != current.next_key_digest
        {
            return Err(invalid(key_event.sequence_number));
        }
        anoma_account::verify_rotation(
            identifier.0,
            U256::from(sequence_number),
            &key_event.external_identity,
            key_event.next_key_digest,
            &rotation.signature,
        )
        .map_err(|_| invalid(sequence_number))?;
        current = key_event;
    }
    let external_identity = ExternalIdentity::from_contract(&current.external_identity)
        .map_err(|source| Error::InvalidKeyState { identifier, source })?;
    Ok(Some(KeyState {
        sequence_number: current.sequence_number,
        external_identity,
        next_key_digest: current.next_key_digest,
    }))
}

/// The current key state of an identifier string, with the steps of contracts/formats.md (Identifier string): the key
/// events on the home chain if the account has any, else the inception of the string. If `reader` fails, it stops and
/// does not use the inception.
pub async fn resolve<K: KeyStateReader>(
    reader: &K,
    home: &HomeDeployment,
    identifier_string: &IdentifierString,
) -> Result<KeyState, Error> {
    let identifier = identifier_string.identifier;
    if identifier_string.home_chain_id != home.chain_id {
        return Err(Error::WrongHomeChain {
            expected: home.chain_id,
            found: identifier_string.home_chain_id,
        });
    }
    let key_events = reader
        .key_events(identifier)
        .await
        .map_err(Error::key_states)?;
    if let Some(key_state) = check_key_events(home, identifier, &key_events)? {
        return Ok(key_state);
    }
    let inception = identifier_string
        .inception
        .as_ref()
        .ok_or(Error::NotResolvable { identifier })?;
    if inception.identifier(home) != identifier {
        return Err(Error::InceptionMismatch { identifier });
    }
    let external_identity = ExternalIdentity::from_contract(&inception.external_identity)
        .map_err(|source| Error::InvalidKeyState { identifier, source })?;
    Ok(KeyState {
        sequence_number: 0,
        external_identity,
        next_key_digest: inception.next_key_digest,
    })
}

impl<S: WalletStore, K: KeyStateReader, C: ChainReader, P: IntentPool> Wallet<S, K, C, P> {
    /// The current key state of the identifier string on the home chain of the wallet (FR-006, FR-028).
    pub async fn resolve(&self, identifier_string: &IdentifierString) -> Result<KeyState, Error> {
        resolve(&self.parts.key_states, &self.parts.home, identifier_string).await
    }
}

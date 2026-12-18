//! The chain reader of the settlement chain (contracts/interfaces.md, ChainReader). The wallet reads every event and
//! asks no single path or nullifier, so the provider learns no resource of the user (constitution III, D9).

use std::convert::Infallible;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use alloy::primitives::{Address, B256, keccak256};
use alloy::providers::{DynProvider, Provider};
use alloy::rpc::types::{BlockNumberOrTag, Filter, Log};
use alloy::sol_types::SolEvent;
use anoma_arm::Fr;
use anoma_bindings::generated::anoma_verifier::AnomaVerifier::{
    ActionExecuted, DiscoveryPayload, ResourcePayload,
};

/// Gives the events of the AnomaVerifier that the wallet needs to find its resources, to build membership paths and to
/// see spent resources.
pub trait ChainReader {
    type Error: std::error::Error + Send + Sync + 'static;

    /// The chain ID of the chain that the reader reads.
    fn chain_id(&self) -> impl Future<Output = Result<u64, Self::Error>> + Send;

    /// The events after `cursor`, in chain order, and the cursor after them. The events of two reads have no gap and
    /// no repeat. If the block of the cursor is no longer in the chain, it gives `ReadError::Reorged`.
    fn read(
        &self,
        cursor: ChainCursor,
    ) -> impl Future<Output = Result<ChainUpdate, ReadError<Self::Error>>> + Send;

    /// The hash of the block with the number, or `None` if the chain of the reader has no such block.
    fn block_hash(
        &self,
        number: u64,
    ) -> impl Future<Output = Result<Option<B256>, Self::Error>> + Send;

    /// The newest finalized block of the chain, or `None` if the chain reports none.
    fn finalized_block(
        &self,
    ) -> impl Future<Output = Result<Option<Checkpoint>, Self::Error>> + Send;
}

/// Where a reader continues: the next block to read, and the hash of the block before it, which the reader checks to
/// see a reorg.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChainCursor {
    pub next_block: u64,
    /// The hash of block `next_block - 1`; `None` before the first read.
    pub last_block_hash: Option<B256>,
}

/// The events of a read, and the cursor after them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainUpdate {
    /// Each executed action: its nullifiers and its commitments, in their order.
    pub actions: Vec<ExecutedAction>,
    /// Each emitted discovery or resource payload blob, with the tag of its resource.
    pub payloads: Vec<PayloadBlob>,
    pub cursor: ChainCursor,
    /// One for each block with an action or a payload blob of this update, in chain order.
    pub checkpoints: Vec<Checkpoint>,
}

/// A block that the wallet read, and its hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checkpoint {
    pub block: u64,
    pub hash: B256,
}

/// The nullifiers and the commitments of an action that the AnomaVerifier executed, and its block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExecutedAction {
    pub block: u64,
    pub nullifiers: Vec<Fr>,
    pub commitments: Vec<Fr>,
}

/// A payload blob that the AnomaVerifier emitted for a resource.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PayloadBlob {
    pub block: u64,
    pub kind: PayloadKind,
    /// The tag of the resource: its commitment or its nullifier.
    pub tag: Fr,
    /// The index of the blob in the list of its kind in the app data of the resource.
    pub index: u64,
    pub bytes: Vec<u8>,
}

/// The kinds of payload blobs that the wallet reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayloadKind {
    Discovery,
    Resource,
}

/// Why a read gives no events.
#[derive(Debug, thiserror::Error)]
pub enum ReadError<E> {
    /// The block before the cursor is no longer in the chain. The wallet rewinds to the newest checkpoint that the chain
    /// still has.
    #[error("the block before the cursor is no longer in the chain")]
    Reorged,
    #[error(transparent)]
    Reader(E),
}

impl ChainCursor {
    /// The cursor before the first read: at the deployment block of the AnomaVerifier.
    pub fn start(deployment_block: u64) -> Self {
        Self {
            next_block: deployment_block,
            last_block_hash: None,
        }
    }
}

/// A settlement chain in memory, for unit tests. A test adds blocks and replaces the last blocks to make a reorg.
#[derive(Clone, Debug)]
pub struct MemoryChainReader {
    chain: Arc<Mutex<MemoryChain>>,
}

#[derive(Debug)]
struct MemoryChain {
    chain_id: u64,
    blocks: Vec<MemoryBlock>,
    /// The number of the finalized block; the chain reports none if it has no block with this number.
    finalized: Option<u64>,
    /// Makes the hash of a block that replaces another block a new one.
    salt: u64,
}

#[derive(Clone, Debug)]
struct MemoryBlock {
    hash: B256,
    actions: Vec<ExecutedAction>,
    payloads: Vec<PayloadBlob>,
}

impl MemoryChainReader {
    /// A chain with the chain ID and no block.
    pub fn new(chain_id: u64) -> Self {
        Self {
            chain: Arc::new(Mutex::new(MemoryChain {
                chain_id,
                blocks: Vec::new(),
                finalized: None,
                salt: 0,
            })),
        }
    }

    /// Adds a block with the actions and the payloads, and returns its number. The block numbers of the events become
    /// the number of the block.
    pub fn push_block(&self, actions: Vec<ExecutedAction>, payloads: Vec<PayloadBlob>) -> u64 {
        let mut chain = self.lock();
        let number = chain.blocks.len() as u64;
        chain.salt += 1;
        let hash = keccak256([number.to_be_bytes(), chain.salt.to_be_bytes()].concat());
        chain.blocks.push(MemoryBlock {
            hash,
            actions: actions
                .into_iter()
                .map(|action| ExecutedAction {
                    block: number,
                    ..action
                })
                .collect(),
            payloads: payloads
                .into_iter()
                .map(|payload| PayloadBlob {
                    block: number,
                    ..payload
                })
                .collect(),
        });
        number
    }

    /// Removes the blocks from `block`, as a reorg does before the new blocks come.
    pub fn remove_blocks(&self, block: u64) {
        self.lock().blocks.truncate(block as usize);
    }

    /// The number of blocks.
    pub fn height(&self) -> u64 {
        self.lock().blocks.len() as u64
    }

    /// Sets the finalized block to the block with the number, or to none.
    pub fn set_finalized(&self, block: Option<u64>) {
        self.lock().finalized = block;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, MemoryChain> {
        self.chain.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl ChainReader for MemoryChainReader {
    type Error = Infallible;

    async fn chain_id(&self) -> Result<u64, Infallible> {
        Ok(self.lock().chain_id)
    }

    async fn read(&self, cursor: ChainCursor) -> Result<ChainUpdate, ReadError<Infallible>> {
        let chain = self.lock();
        if let Some(hash) = cursor.last_block_hash {
            let last = cursor
                .next_block
                .checked_sub(1)
                .and_then(|number| chain.blocks.get(number as usize));
            if last.map(|block| block.hash) != Some(hash) {
                return Err(ReadError::Reorged);
            }
        }
        let start = (cursor.next_block as usize).min(chain.blocks.len());
        let blocks = &chain.blocks[start..];
        Ok(ChainUpdate {
            actions: blocks
                .iter()
                .flat_map(|block| block.actions.clone())
                .collect(),
            payloads: blocks
                .iter()
                .flat_map(|block| block.payloads.clone())
                .collect(),
            cursor: match blocks.last() {
                Some(last) => ChainCursor {
                    next_block: chain.blocks.len() as u64,
                    last_block_hash: Some(last.hash),
                },
                None => cursor,
            },
            checkpoints: (start..chain.blocks.len())
                .filter(|&number| {
                    let block = &chain.blocks[number];
                    !block.actions.is_empty() || !block.payloads.is_empty()
                })
                .map(|number| Checkpoint {
                    block: number as u64,
                    hash: chain.blocks[number].hash,
                })
                .collect(),
        })
    }

    async fn block_hash(&self, number: u64) -> Result<Option<B256>, Infallible> {
        Ok(self
            .lock()
            .blocks
            .get(number as usize)
            .map(|block| block.hash))
    }

    async fn finalized_block(&self) -> Result<Option<Checkpoint>, Infallible> {
        let chain = self.lock();
        Ok(chain.finalized.and_then(|number| {
            chain.blocks.get(number as usize).map(|block| Checkpoint {
                block: number,
                hash: block.hash,
            })
        }))
    }
}

/// Why a reader on an Ethereum RPC gives no events.
#[derive(Debug, thiserror::Error)]
pub enum RpcReadError {
    #[error(transparent)]
    Transport(#[from] alloy::transports::TransportError),
    #[error("the RPC has no block {0}")]
    NoBlock(u64),
    #[error("the RPC gave a log with no block number or no block hash")]
    PendingLog,
    #[error("the RPC gave a log that is not a {event} event: {source}")]
    Decode {
        event: &'static str,
        #[source]
        source: alloy::sol_types::Error,
    },
    #[error(
        "a {event} event has a value that is not a field element or that needs more than 64 bits"
    )]
    InvalidValue { event: &'static str },
}

/// The chain reader on an Ethereum RPC of the settlement chain (D9). Each read asks for all `ActionExecuted`,
/// `DiscoveryPayload` and `ResourcePayload` events of the AnomaVerifier in one range of at most `block_range` blocks,
/// and never for a single path or nullifier, so that the provider learns no resource of the user.
#[derive(Clone, Debug)]
pub struct RpcChainReader {
    provider: DynProvider,
    verifier: Address,
    block_range: u64,
}

impl RpcChainReader {
    /// A reader of the AnomaVerifier at `verifier`, which asks for at most `block_range` blocks in one request. A range
    /// of 0 is a range of 1.
    pub fn new(provider: DynProvider, verifier: Address, block_range: u64) -> Self {
        Self {
            provider,
            verifier,
            block_range: block_range.max(1),
        }
    }

    /// Gives `Reorged` if the chain no longer has the block before the cursor.
    async fn check_cursor(&self, cursor: ChainCursor) -> Result<(), ReadError<RpcReadError>> {
        let Some(hash) = cursor.last_block_hash else {
            return Ok(());
        };
        let Some(previous) = cursor.next_block.checked_sub(1) else {
            return Err(ReadError::Reorged);
        };
        if self.block_hash(previous).await.map_err(ReadError::Reader)? != Some(hash) {
            return Err(ReadError::Reorged);
        }
        Ok(())
    }
}

impl ChainReader for RpcChainReader {
    type Error = RpcReadError;

    async fn chain_id(&self) -> Result<u64, RpcReadError> {
        Ok(self.provider.get_chain_id().await?)
    }

    async fn read(&self, cursor: ChainCursor) -> Result<ChainUpdate, ReadError<RpcReadError>> {
        let reader = |error: RpcReadError| ReadError::Reader(error);
        let unchanged = ChainUpdate {
            actions: Vec::new(),
            payloads: Vec::new(),
            cursor,
            checkpoints: Vec::new(),
        };
        let latest = self
            .provider
            .get_block_number()
            .await
            .map_err(|error| reader(error.into()))?;
        if cursor.next_block > latest {
            self.check_cursor(cursor).await?;
            return Ok(unchanged);
        }
        let to = latest.min(cursor.next_block.saturating_add(self.block_range - 1));
        let before = self.block_hash(to).await.map_err(reader)?;
        let filter = Filter::new()
            .address(self.verifier)
            .event_signature(vec![
                ActionExecuted::SIGNATURE_HASH,
                DiscoveryPayload::SIGNATURE_HASH,
                ResourcePayload::SIGNATURE_HASH,
            ])
            .from_block(cursor.next_block)
            .to_block(to);
        let mut logs = self
            .provider
            .get_logs(&filter)
            .await
            .map_err(|error| reader(error.into()))?;
        let after = self.block_hash(to).await.map_err(reader)?;
        // The check after the logs makes the events and the cursor of the chain that has the block before the cursor.
        self.check_cursor(cursor).await?;
        let Some(hash) = after else {
            return Err(reader(RpcReadError::NoBlock(to)));
        };
        // A reorg during the read can give logs of another chain. The read then gives no events, and the next read
        // sees the reorg.
        if before != after
            || logs
                .iter()
                .any(|log| log.block_number == Some(to) && log.block_hash != Some(hash))
        {
            return Ok(unchanged);
        }
        logs.sort_by_key(|log| (log.block_number, log.log_index));
        let mut update = ChainUpdate {
            actions: Vec::new(),
            payloads: Vec::new(),
            cursor: ChainCursor {
                next_block: to + 1,
                last_block_hash: Some(hash),
            },
            checkpoints: Vec::new(),
        };
        for log in &logs {
            add_verifier_event(log, &mut update).map_err(reader)?;
        }
        Ok(update)
    }

    async fn block_hash(&self, number: u64) -> Result<Option<B256>, RpcReadError> {
        let block = self.provider.get_block_by_number(number.into()).await?;
        Ok(block.map(|block| block.header.hash))
    }

    async fn finalized_block(&self) -> Result<Option<Checkpoint>, RpcReadError> {
        let block = self
            .provider
            .get_block_by_number(BlockNumberOrTag::Finalized)
            .await?;
        Ok(block.map(|block| Checkpoint {
            block: block.header.number,
            hash: block.header.hash,
        }))
    }
}

/// Adds the action or the payload blob of a log of the AnomaVerifier, and the checkpoint of its block, to `update`, and
/// ignores another log.
fn add_verifier_event(log: &Log, update: &mut ChainUpdate) -> Result<(), RpcReadError> {
    let block = log.block_number.ok_or(RpcReadError::PendingLog)?;
    let hash = log.block_hash.ok_or(RpcReadError::PendingLog)?;
    let Some(&topic) = log.topic0() else {
        return Ok(());
    };
    if update.checkpoints.last().map(|checkpoint| checkpoint.block) != Some(block) {
        update.checkpoints.push(Checkpoint { block, hash });
    }
    if topic == ActionExecuted::SIGNATURE_HASH {
        let event = decode::<ActionExecuted>(log)?;
        let fields = |words: &[B256]| {
            words
                .iter()
                .map(|word| field(*word, ActionExecuted::SIGNATURE))
                .collect::<Result<Vec<_>, _>>()
        };
        update.actions.push(ExecutedAction {
            block,
            nullifiers: fields(&event.nullifiers)?,
            commitments: fields(&event.commitments)?,
        });
    } else if topic == DiscoveryPayload::SIGNATURE_HASH {
        let event = decode::<DiscoveryPayload>(log)?;
        update.payloads.push(payload_blob(
            block,
            PayloadKind::Discovery,
            event.tag,
            event.index,
            event.blob.to_vec(),
            DiscoveryPayload::SIGNATURE,
        )?);
    } else if topic == ResourcePayload::SIGNATURE_HASH {
        let event = decode::<ResourcePayload>(log)?;
        update.payloads.push(payload_blob(
            block,
            PayloadKind::Resource,
            event.tag,
            event.index,
            event.blob.to_vec(),
            ResourcePayload::SIGNATURE,
        )?);
    }
    Ok(())
}

fn payload_blob(
    block: u64,
    kind: PayloadKind,
    tag: B256,
    index: alloy::primitives::U256,
    bytes: Vec<u8>,
    event: &'static str,
) -> Result<PayloadBlob, RpcReadError> {
    Ok(PayloadBlob {
        block,
        kind,
        tag: field(tag, event)?,
        index: u64::try_from(index).map_err(|_| RpcReadError::InvalidValue { event })?,
        bytes,
    })
}

/// The event of a log, with the name of the event in the error.
pub(crate) fn decode<E: SolEvent>(log: &Log) -> Result<E, RpcReadError> {
    Ok(log
        .log_decode::<E>()
        .map_err(|source| RpcReadError::Decode {
            event: E::SIGNATURE,
            source,
        })?
        .inner
        .data)
}

fn field(word: B256, event: &'static str) -> Result<Fr, RpcReadError> {
    anoma_arm::field::from_bytes(word.0).map_err(|_| RpcReadError::InvalidValue { event })
}

#[cfg(test)]
mod tests {
    use alloy::providers::ProviderBuilder;
    use alloy::transports::mock::Asserter;

    use super::*;

    /// A reader whose RPC gives the answers that the test pushes to the asserter.
    fn mocked_reader(asserter: &Asserter) -> RpcChainReader {
        let provider = ProviderBuilder::new()
            .connect_mocked_client(asserter.clone())
            .erased();
        RpcChainReader::new(provider, Address::ZERO, 1)
    }

    #[tokio::test]
    async fn finalized_block_is_none_when_the_rpc_answers_null() {
        let asserter = Asserter::new();
        asserter.push_success(&None::<()>);
        assert!(matches!(
            mocked_reader(&asserter).finalized_block().await,
            Ok(None)
        ));
    }

    #[tokio::test]
    async fn finalized_block_fails_when_the_rpc_fails() {
        let asserter = Asserter::new();
        asserter.push_failure_msg("the finalized tag is not supported");
        assert!(matches!(
            mocked_reader(&asserter).finalized_block().await,
            Err(RpcReadError::Transport(_))
        ));
    }

    #[tokio::test]
    async fn block_hash_is_none_when_the_rpc_has_no_such_block() {
        let asserter = Asserter::new();
        asserter.push_success(&None::<()>);
        assert!(matches!(
            mocked_reader(&asserter).block_hash(7).await,
            Ok(None)
        ));
    }
}

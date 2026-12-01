//! The chain reader of the settlement chain (contracts/interfaces.md, ChainReader). The wallet reads every event and
//! asks no single path or nullifier, so the provider learns no resource of the user (constitution III, D9).

use std::convert::Infallible;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use alloy::primitives::{B256, keccak256};
use anoma_arm::Fr;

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
    /// The block of the cursor is no longer in the chain. The wallet reads again from the last block that it saw as
    /// final.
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
        })
    }
}

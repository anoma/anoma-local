//! The solver service of the end-to-end tests of the intent infrastructure: a pool on a relay and a Blossom server in
//! this process, and the service with a new gas key that anvil funds.

use std::path::PathBuf;
use std::time::Duration;

use alloy::primitives::TxHash;
use alloy::providers::Provider;
use alloy::rpc::types::TransactionReceipt;
use alloy::signers::local::PrivateKeySigner;
use anoma_groth16_wrap::Groth16Wrapper;
use anoma_integration_test::chain::Chain;
use anoma_integration_test::{fixtures, pool};
use anoma_intent_pool::{MemoryIntentPool, MinimumFee};
use anoma_nostr_intent_pool::NostrIntentPool;
use anoma_solver::cp_sat::TIME_LIMIT;
use anoma_solver_service::config::{MAX_SUBMISSION_BYTES, MAX_SUBMISSIONS};
use anoma_solver_service::round::{RoundOptions, RoundReport, SolverService};
use anoma_solver_service::submitter::AlloySubmitter;
use anoma_wallet::chain::RpcChainReader;
use anoma_wallet::derivation::RecoveryPhrase;
use anoma_wallet::resolver::RpcKeyStateReader;
use anoma_wallet::store::MemoryStore;
use anyhow::{Context, ensure};
use nostr_sdk::local_relay::LocalRelay;

use super::RpcWallet;

/// How long each pool keeps each submission, longer than each test.
pub const POOL_LIFETIME: Duration = Duration::from_secs(3600);

/// How long a test waits for the receipt of a sent transaction.
const RECEIPT_TIMEOUT: Duration = Duration::from_secs(60);

pub type TestService = SolverService<
    MemoryStore,
    RpcKeyStateReader,
    RpcChainReader,
    MemoryIntentPool,
    NostrIntentPool,
    Groth16Wrapper,
    AlloySubmitter,
>;

/// The Groth16 wrapper of the tests. The first call makes its keys.
pub fn wrapper() -> anyhow::Result<Groth16Wrapper> {
    fixtures::groth16_wrapper(&PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wrap-keys"))
}

/// A pool on a relay and a Blossom server in this process. They stop when it drops.
pub struct LocalPool {
    relay: LocalRelay,
    blossom: String,
}

impl LocalPool {
    pub async fn new() -> anyhow::Result<Self> {
        Ok(Self {
            relay: pool::relay().await?,
            blossom: pool::blossom().await?,
        })
    }

    /// A new client of the pool, with its own Nostr key.
    pub async fn connect(&self) -> anyhow::Result<NostrIntentPool> {
        self.connect_with_lifetime(POOL_LIFETIME).await
    }

    /// A new client of the pool whose submissions expire `lifetime` after it puts them in the pool.
    pub async fn connect_with_lifetime(
        &self,
        lifetime: Duration,
    ) -> anyhow::Result<NostrIntentPool> {
        Ok(
            NostrIntentPool::connect(&[self.relay.url().await], self.blossom.clone(), lifetime)
                .await?,
        )
    }
}

/// The solver service of identity 0 of `phrase` on the pools, with the minimum fees and a new gas key that anvil funds.
/// It reads the open submissions if `open`.
pub async fn service(
    chain: &Chain,
    phrase: &RecoveryPhrase,
    pools: Vec<NostrIntentPool>,
    minimum_fees: Vec<MinimumFee>,
    open: bool,
) -> anyhow::Result<TestService> {
    let mut wallet = super::wallet_with_pools(chain, Vec::<MemoryIntentPool>::new()).await?;
    wallet.create_identity(phrase)?;
    service_on(chain, wallet, pools, minimum_fees, open).await
}

/// The solver service of identity 0 of `wallet` on the pools, as `service` makes it.
pub async fn service_on(
    chain: &Chain,
    wallet: RpcWallet,
    pools: Vec<NostrIntentPool>,
    minimum_fees: Vec<MinimumFee>,
    open: bool,
) -> anyhow::Result<TestService> {
    let gas_key = PrivateKeySigner::random();
    chain.fund(gas_key.address()).await?;
    let submitter = AlloySubmitter::new(chain.provider(), gas_key, chain.deployment).await?;
    let options = RoundOptions {
        minimum_fees,
        open,
        max_submission_bytes: MAX_SUBMISSION_BYTES,
        max_submissions: MAX_SUBMISSIONS,
        matcher_time_limit: TIME_LIMIT,
    };
    Ok(SolverService::new(
        wallet,
        0,
        pools,
        wrapper()?,
        submitter,
        options,
    ))
}

/// Runs one round. If the round sends a transaction, waits for its receipt, which must show success.
pub async fn round(service: &mut TestService, chain: &Chain) -> anyhow::Result<RoundReport> {
    let report = service.round().await?;
    if let Some(hash) = report.sent {
        ensure!(
            receipt(chain, hash).await?.status(),
            "the transaction {hash} reverts"
        );
    }
    Ok(report)
}

/// The receipt of a sent transaction, when its block comes.
pub async fn receipt(chain: &Chain, hash: TxHash) -> anyhow::Result<TransactionReceipt> {
    tokio::time::timeout(RECEIPT_TIMEOUT, async {
        loop {
            if let Some(receipt) = chain.provider().get_transaction_receipt(hash).await? {
                return anyhow::Ok(receipt);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .with_context(|| format!("no receipt of the transaction {hash} in time"))?
}

//! The parts of the solver service for the tests: the deployment, the pools in memory that the test shares with the
//! service, and a wrapper of the root proof that proves nothing.

#![allow(dead_code, reason = "each test file uses a part of the helpers")]

use std::convert::Infallible;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use alloy::primitives::address;
use anoma_bindings::deployments::{Deployment, HomeDeployment};
use anoma_intent_pool::{
    IntentPool, MemoryIntentPool, MemorySubmissionId, PooledSubmission, Receipt,
    SolverAnnouncement, Submission,
};
use anoma_prover::circuit_prover::Proof;
use anoma_prover::root_proof_wrapper::{RootProofWrapper, TransactionProof};

pub const HOME: HomeDeployment = HomeDeployment {
    chain_id: 31_337,
    factory: address!("0x5615dEB798BB3E4dFa0139dFa1b3D433Cc23b72f"),
    implementation: address!("0x104fBc016F4bb334D775a19E8A6510109AC63E00"),
};

pub const DEPLOYMENT: Deployment = Deployment {
    verifier: anoma_arm::digest::Deployment {
        chain_id: 10,
        verifier: [1; 20],
    },
    deployment_block: 0,
};

/// The lifetime of the pools, longer than each test.
pub const LIFETIME: Duration = Duration::from_secs(3600);

/// Gives the public inputs of the root proof with an empty proof, which the memory submitter does not check.
pub struct MockWrapper;

impl RootProofWrapper for MockWrapper {
    type Error = Infallible;

    fn wrap(&self, root_proof: &Proof) -> Result<TransactionProof, Infallible> {
        Ok(TransactionProof {
            bytes: Vec::new(),
            public_inputs: root_proof.public_inputs.clone(),
        })
    }
}

/// A pool in memory that the test and the service share. It fails while `fails` is set.
#[derive(Clone)]
pub struct TestPool {
    pool: Arc<Mutex<MemoryIntentPool>>,
    pub fails: Arc<AtomicBool>,
}

impl Default for TestPool {
    fn default() -> Self {
        Self {
            pool: Arc::new(Mutex::new(MemoryIntentPool::new(LIFETIME))),
            fails: Arc::default(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("the test pool fails")]
pub struct PoolFails;

impl TestPool {
    /// A copy of the pool, so that no lock is held across an await.
    fn copy(&self) -> Result<MemoryIntentPool, PoolFails> {
        if self.fails.load(Ordering::SeqCst) {
            return Err(PoolFails);
        }
        Ok(self
            .pool
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone())
    }

    fn replace(&self, pool: MemoryIntentPool) {
        *self.pool.lock().unwrap_or_else(PoisonError::into_inner) = pool;
    }
}

impl IntentPool for TestPool {
    type SubmissionId = MemorySubmissionId;
    type Error = PoolFails;

    fn lifetime(&self) -> Duration {
        LIFETIME
    }

    fn id_to_bytes(id: &MemorySubmissionId) -> Vec<u8> {
        MemoryIntentPool::id_to_bytes(id)
    }

    fn id_from_bytes(bytes: &[u8]) -> Option<MemorySubmissionId> {
        MemoryIntentPool::id_from_bytes(bytes)
    }

    async fn submit(
        &mut self,
        submission: &Submission,
    ) -> Result<Receipt<MemorySubmissionId>, PoolFails> {
        let mut pool = self.copy()?;
        let Ok(receipt) = pool.submit(submission).await;
        self.replace(pool);
        Ok(receipt)
    }

    async fn submissions(&self) -> Result<Vec<PooledSubmission<MemorySubmissionId>>, PoolFails> {
        let Ok(submissions) = self.copy()?.submissions().await;
        Ok(submissions)
    }

    async fn withdraw(&mut self, receipt: &Receipt<MemorySubmissionId>) -> Result<(), PoolFails> {
        let mut pool = self.copy()?;
        let Ok(()) = pool.withdraw(receipt).await;
        self.replace(pool);
        Ok(())
    }

    async fn announce(&mut self, announcement: &SolverAnnouncement) -> Result<(), PoolFails> {
        let mut pool = self.copy()?;
        let Ok(()) = pool.announce(announcement).await;
        self.replace(pool);
        Ok(())
    }

    async fn announcements(&self) -> Result<Vec<SolverAnnouncement>, PoolFails> {
        let Ok(announcements) = self.copy()?.announcements().await;
        Ok(announcements)
    }
}

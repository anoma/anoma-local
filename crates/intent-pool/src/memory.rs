//! An intent pool in memory, for tests and for a solver that gets its submissions directly.

use std::collections::BTreeMap;
use std::convert::Infallible;

use anoma_prover::action::ProvedAction;

use crate::{IntentPool, PooledSubmission};

/// The number of a submission in a memory pool, in the order of submission.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemorySubmissionId(u64);

#[derive(Clone, Debug, Default)]
pub struct MemoryIntentPool {
    submissions: BTreeMap<MemorySubmissionId, Vec<ProvedAction>>,
    next_id: u64,
}

impl IntentPool for MemoryIntentPool {
    type SubmissionId = MemorySubmissionId;
    type Error = Infallible;

    async fn submit(
        &mut self,
        actions: Vec<ProvedAction>,
    ) -> Result<MemorySubmissionId, Infallible> {
        let id = MemorySubmissionId(self.next_id);
        self.next_id += 1;
        self.submissions.insert(id, actions);
        Ok(id)
    }

    async fn submissions(&self) -> Result<Vec<PooledSubmission<MemorySubmissionId>>, Infallible> {
        Ok(self
            .submissions
            .iter()
            .map(|(&id, actions)| PooledSubmission {
                id,
                actions: actions.clone(),
            })
            .collect())
    }

    async fn remove(&mut self, id: MemorySubmissionId) -> Result<(), Infallible> {
        self.submissions.remove(&id);
        Ok(())
    }
}

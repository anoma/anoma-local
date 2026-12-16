//! A circuit prover that keeps the result of each verification, so that the service verifies each proof of a
//! submission one time, also across rounds (data-model, State of the solver service.checked).

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use alloy::primitives::{B256, keccak256};
use anoma_arm::Fr;
use anoma_arm::field::to_bytes;
use anoma_prover::circuit_prover::{
    CircuitError, CircuitInputs, CircuitProver, Proof, Target, VerificationKey,
};
use anoma_wallet::SharedProver;

/// Verifies with the shared prover of the wallet, and keeps the result of each proof that verifies or that the prover
/// rejects. It keeps no failure of the prover itself, so that a later round verifies that proof again.
pub struct CheckedProver {
    inner: SharedProver,
    checked: Mutex<Generations>,
}

/// The results of two rounds. A result that no round uses for one round is dropped, so that the results of submissions
/// that left the pools do not stay in memory.
#[derive(Default)]
struct Generations {
    current: HashMap<B256, Checked>,
    previous: HashMap<B256, Checked>,
}

#[derive(Clone)]
enum Checked {
    Verified,
    Rejected { reason: String },
}

impl CheckedProver {
    pub fn new(inner: SharedProver) -> Self {
        Self {
            inner,
            checked: Mutex::default(),
        }
    }

    /// Starts a round: the results that the last round used stay, and the older ones are dropped.
    pub fn next_round(&self) {
        let mut checked = self.lock();
        checked.previous = std::mem::take(&mut checked.current);
    }

    fn lock(&self) -> MutexGuard<'_, Generations> {
        self.checked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lookup(&self, id: B256) -> Option<Checked> {
        let mut checked = self.lock();
        if let Some(result) = checked.current.get(&id) {
            return Some(result.clone());
        }
        let result = checked.previous.remove(&id)?;
        checked.current.insert(id, result.clone());
        Some(result)
    }
}

impl CircuitProver for CheckedProver {
    fn verification_key(&self, circuit: &str) -> Result<VerificationKey, CircuitError> {
        self.inner.verification_key(circuit)
    }

    fn prove(
        &self,
        circuit: &str,
        inputs: &CircuitInputs,
        target: Target,
    ) -> Result<Proof, CircuitError> {
        self.inner.prove(circuit, inputs, target)
    }

    fn verify(
        &self,
        circuit: &str,
        key: &VerificationKey,
        proof: &[Fr],
        public_inputs: &[Fr],
        target: Target,
    ) -> Result<(), CircuitError> {
        let id = check_id(circuit, key, proof, public_inputs, target);
        let checked = match self.lookup(id) {
            Some(checked) => checked,
            None => {
                let checked = match self
                    .inner
                    .verify(circuit, key, proof, public_inputs, target)
                {
                    Ok(()) => Checked::Verified,
                    Err(CircuitError::Rejected { reason, .. }) => Checked::Rejected { reason },
                    Err(error) => return Err(error),
                };
                self.lock().current.insert(id, checked.clone());
                checked
            }
        };
        match checked {
            Checked::Verified => Ok(()),
            Checked::Rejected { reason } => Err(CircuitError::Rejected {
                circuit: circuit.to_owned(),
                reason,
            }),
        }
    }
}

/// The hash of everything that the result of a verification depends on.
fn check_id(
    circuit: &str,
    key: &VerificationKey,
    proof: &[Fr],
    public_inputs: &[Fr],
    target: Target,
) -> B256 {
    let mut bytes = Vec::new();
    for part in [circuit.as_bytes(), &[target as u8]] {
        bytes.extend((part.len() as u64).to_be_bytes());
        bytes.extend(part);
    }
    for fields in [&key.fields[..], &[key.hash], proof, public_inputs] {
        bytes.extend((fields.len() as u64).to_be_bytes());
        bytes.extend(fields.iter().flat_map(|&field| to_bytes(field)));
    }
    keccak256(bytes)
}

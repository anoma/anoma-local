//! The verifications that the service keeps across rounds.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use anoma_arm::Fr;
use anoma_prover::circuit_prover::{
    CircuitError, CircuitInputs, CircuitProver, Proof, Target, VerificationKey,
};
use anoma_solver_service::checked::CheckedProver;

/// Counts the verifications. It rejects a proof whose first field is 0, and fails while `fails` is set.
#[derive(Default)]
struct CountingProver {
    verifications: AtomicUsize,
    fails: AtomicBool,
}

impl CountingProver {
    fn verifications(&self) -> usize {
        self.verifications.load(Ordering::SeqCst)
    }
}

impl CircuitProver for CountingProver {
    fn verification_key(&self, _circuit: &str) -> Result<VerificationKey, CircuitError> {
        Ok(VerificationKey::default())
    }

    fn prove(
        &self,
        _circuit: &str,
        _inputs: &CircuitInputs,
        _target: Target,
    ) -> Result<Proof, CircuitError> {
        Ok(Proof::default())
    }

    fn verify(
        &self,
        circuit: &str,
        _key: &VerificationKey,
        proof: &[Fr],
        _public_inputs: &[Fr],
        _target: Target,
    ) -> Result<(), CircuitError> {
        self.verifications.fetch_add(1, Ordering::SeqCst);
        if self.fails.load(Ordering::SeqCst) {
            return Err(CircuitError::Failed {
                circuit: circuit.to_owned(),
                source: "the prover is not installed".into(),
            });
        }
        if proof.first() == Some(&Fr::from(0u64)) {
            return Err(CircuitError::Rejected {
                circuit: circuit.to_owned(),
                reason: "the first field is 0".to_owned(),
            });
        }
        Ok(())
    }
}

fn provers() -> (Arc<CountingProver>, CheckedProver) {
    let counting = Arc::new(CountingProver::default());
    (counting.clone(), CheckedProver::new(counting))
}

fn verify(checked: &CheckedProver, proof: u64, target: Target) -> Result<(), CircuitError> {
    checked.verify(
        "circuit",
        &VerificationKey::default(),
        &[Fr::from(proof)],
        &[],
        target,
    )
}

#[test]
fn verify_verifies_each_proof_one_time_and_keeps_its_rejection() {
    let (counting, checked) = provers();
    for _ in 0..2 {
        assert!(verify(&checked, 1, Target::Leaf).is_ok());
        assert!(matches!(
            verify(&checked, 0, Target::Leaf),
            Err(CircuitError::Rejected { .. })
        ));
    }
    assert_eq!(counting.verifications(), 2);

    assert!(verify(&checked, 1, Target::Step).is_ok());
    assert_eq!(
        counting.verifications(),
        3,
        "a proof for another target is another proof"
    );
}

#[test]
fn verify_keeps_a_result_until_a_round_does_not_use_it() {
    let (counting, checked) = provers();
    assert!(verify(&checked, 1, Target::Leaf).is_ok());

    checked.next_round();
    assert!(verify(&checked, 1, Target::Leaf).is_ok());
    assert_eq!(
        counting.verifications(),
        1,
        "the last round used the result"
    );

    checked.next_round();
    checked.next_round();
    assert!(verify(&checked, 1, Target::Leaf).is_ok());
    assert_eq!(
        counting.verifications(),
        2,
        "one round did not use the result"
    );
}

#[test]
fn verify_keeps_no_failure_of_the_prover() {
    let (counting, checked) = provers();
    counting.fails.store(true, Ordering::SeqCst);
    assert!(matches!(
        verify(&checked, 1, Target::Leaf),
        Err(CircuitError::Failed { .. })
    ));

    counting.fails.store(false, Ordering::SeqCst);
    assert!(verify(&checked, 1, Target::Leaf).is_ok());
    assert_eq!(counting.verifications(), 2);
}

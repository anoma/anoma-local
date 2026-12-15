//! The parts of a wallet for the tests: the memory chains and pool, and a prover that records each proof and proves
//! nothing.

#![allow(dead_code, reason = "each test file uses a part of the helpers")]

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use alloy::primitives::address;
use anoma_arm::Fr;
use anoma_bindings::deployments::{Deployment, HomeDeployment};
use anoma_discovery::GrumpkinPublicKeys;
use anoma_intent_pool::MemoryIntentPool;
use anoma_prover::circuit_prover::{
    CircuitError, CircuitInputs, CircuitProver, Proof, Target, VerificationKey,
};
use anoma_wallet::WalletParts;
use anoma_wallet::chain::MemoryChainReader;
use anoma_wallet::resolver::MemoryKeyStateReader;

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

/// The lifetime of the pool, longer than each test.
pub const POOL_LIFETIME: Duration = Duration::from_secs(3600);

/// The logic ref of the token logic, as the key hash that `RecordingProver` gives.
pub fn token_logic_ref() -> Fr {
    Fr::from(101u64)
}

/// Records the circuit and the target of each proof, and gives an empty proof.
#[derive(Debug, Default)]
pub struct RecordingProver {
    proofs: Mutex<Vec<(String, Target)>>,
}

impl RecordingProver {
    /// The circuit and the target of each proof, in order.
    pub fn proofs(&self) -> Vec<(String, Target)> {
        self.proofs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl CircuitProver for RecordingProver {
    fn verification_key(&self, circuit: &str) -> Result<VerificationKey, CircuitError> {
        let hash = if circuit == anoma_token::CIRCUIT {
            token_logic_ref()
        } else {
            Fr::from(0u64)
        };
        Ok(VerificationKey {
            fields: Vec::new(),
            hash,
        })
    }

    fn prove(
        &self,
        circuit: &str,
        _inputs: &CircuitInputs,
        target: Target,
    ) -> Result<Proof, CircuitError> {
        self.proofs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((circuit.to_owned(), target));
        Ok(Proof::default())
    }

    fn verify(
        &self,
        circuit: &str,
        _key: &VerificationKey,
        _proof: &[Fr],
        _public_inputs: &[Fr],
        _target: Target,
    ) -> Result<(), CircuitError> {
        Err(CircuitError::Rejected {
            circuit: circuit.to_owned(),
            reason: "the recording prover verifies no proof".to_owned(),
        })
    }
}

pub type Parts = WalletParts<MemoryKeyStateReader, MemoryChainReader, MemoryIntentPool>;

/// The parts of a wallet on the memory chains of `HOME` and `DEPLOYMENT`.
pub fn parts(prover: Arc<RecordingProver>, solver: GrumpkinPublicKeys) -> Parts {
    WalletParts {
        key_states: MemoryKeyStateReader::new(HOME.chain_id),
        chain: MemoryChainReader::new(DEPLOYMENT.verifier.chain_id),
        pool: MemoryIntentPool::new(POOL_LIFETIME),
        prover,
        home: HOME,
        deployment: DEPLOYMENT,
        solver,
    }
}

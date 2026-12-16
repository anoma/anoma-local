//! The parts of a wallet for the tests: the memory chains and pool, a prover that records each proof and proves
//! nothing, and the blocks that the AnomaVerifier would emit.

#![allow(dead_code, reason = "each test file uses a part of the helpers")]

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use alloy::primitives::address;
use anoma_arm::Fr;
use anoma_arm::action::{Action, ResourceInstance};
use anoma_arm::app_data::DeletionCriterion;
use anoma_arm::resource::Resource;
use anoma_bindings::deployments::{Deployment, HomeDeployment};
use anoma_discovery::{Discovery, GrumpkinDiscovery, GrumpkinPublicKeys};
use anoma_intent_pool::MemoryIntentPool;
use anoma_prover::circuit_prover::{
    CircuitError, CircuitInputs, CircuitProver, Proof, Target, VerificationKey,
};
use anoma_wallet::chain::{ExecutedAction, MemoryChainReader, PayloadBlob, PayloadKind};
use anoma_wallet::resolver::MemoryKeyStateReader;
use anoma_wallet::{SolverChoice, WalletParts};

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

/// The logic ref of the intent logic, as the key hash that `RecordingProver` gives.
pub fn intent_logic_ref() -> Fr {
    Fr::from(102u64)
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
        let hash = match circuit {
            anoma_token::CIRCUIT => token_logic_ref(),
            anoma_intent::CIRCUIT => intent_logic_ref(),
            _ => Fr::from(0u64),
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

/// The parts of a wallet on the memory chains of `HOME` and `DEPLOYMENT`, with one memory pool.
pub fn parts(prover: Arc<RecordingProver>) -> Parts {
    parts_with_pools(prover, vec![MemoryIntentPool::new(POOL_LIFETIME)])
}

/// The parts of a wallet on the memory chains of `HOME` and `DEPLOYMENT`, with the pools.
pub fn parts_with_pools<P>(
    prover: Arc<RecordingProver>,
    pools: Vec<P>,
) -> WalletParts<MemoryKeyStateReader, MemoryChainReader, P> {
    WalletParts {
        key_states: MemoryKeyStateReader::new(HOME.chain_id),
        chain: MemoryChainReader::new(DEPLOYMENT.verifier.chain_id),
        pools,
        prover,
        home: HOME,
        deployment: DEPLOYMENT,
        move_solvers: SolverChoice::default(),
    }
}

/// Puts the actions in a new block, as the AnomaVerifier executes them: their nullifiers, their commitments, and the
/// payload blobs that are never deleted.
pub fn execute(chain: &MemoryChainReader, actions: &[Action]) {
    let mut executed = Vec::new();
    let mut payloads = Vec::new();
    for action in actions {
        executed.push(ExecutedAction {
            block: 0,
            nullifiers: action.nullifiers().collect(),
            commitments: action.commitments().collect(),
        });
        for resource in &action.resources {
            for (kind, blobs) in [
                (PayloadKind::Discovery, &resource.app_data.discovery_payload),
                (PayloadKind::Resource, &resource.app_data.resource_payload),
            ] {
                let kept = blobs
                    .iter()
                    .filter(|blob| blob.deletion_criterion == DeletionCriterion::Never);
                payloads.extend(kept.enumerate().map(|(index, blob)| PayloadBlob {
                    block: 0,
                    kind,
                    tag: resource.tag,
                    index: index as u64,
                    bytes: blob.bytes.clone(),
                }));
            }
        }
    }
    chain.push_block(executed, payloads);
}

/// The created resource with the payloads with which `receiver` finds it.
pub fn created(
    resource: &Resource,
    receiver: &GrumpkinPublicKeys,
) -> anyhow::Result<ResourceInstance> {
    Ok(ResourceInstance {
        is_consumed: false,
        tag: resource.commitment(),
        logic_ref: resource.logic_ref,
        commitment_tree_root: Fr::from(0u64),
        app_data: GrumpkinDiscovery.app_data(
            receiver,
            &resource.to_fields(),
            DeletionCriterion::Never,
        )?,
    })
}

/// Puts in a new block an action of another party that creates `resource` for `receiver`.
pub fn receive(
    chain: &MemoryChainReader,
    resource: &Resource,
    receiver: &GrumpkinPublicKeys,
) -> anyhow::Result<()> {
    execute(
        chain,
        &[Action {
            resources: vec![created(resource, receiver)?],
        }],
    );
    Ok(())
}

/// Puts in a new block an action of another party that consumes the resource of the nullifier.
pub fn spend(chain: &MemoryChainReader, nullifier: Fr) {
    chain.push_block(
        vec![ExecutedAction {
            block: 0,
            nullifiers: vec![nullifier],
            commitments: Vec::new(),
        }],
        Vec::new(),
    );
}

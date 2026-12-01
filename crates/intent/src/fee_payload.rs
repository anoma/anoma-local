//! What a solver needs to balance a partial transaction that leaves a fee, and to take the fee: the fee payload of
//! version 1 (contracts/formats.md, Fee payload). The wallet encrypts it to the solver in the app data of the first
//! created resource of the partial transaction.

use anoma_arm::app_data::{AppData, Blob, DeletionCriterion};
use anoma_arm::delta::{ResourceDelta, unit_delta};
use anoma_arm::field::{scalar_from_limbs, scalar_limbs, to_u128};
use anoma_arm::hash::{Domain, hash};
use anoma_arm::kind::Kind;
use anoma_arm::{Fr, Scalar};
use anoma_discovery::Discovery;
use anoma_prover::PartialTransaction;
use anoma_prover::action::ProvedAction;

use crate::Mismatch;

/// The version of the fee payload that this crate writes and reads.
pub const FEE_PAYLOAD_VERSION: u64 = 1;

/// The number of field elements of a fee payload of version 1.
const FIELDS: usize = 6;

/// The kind and the quantity of the fee that a partial transaction leaves, and the rcv sum that opens its delta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeePayload {
    pub logic_ref: Fr,
    pub label_ref: Fr,
    pub quantity: u128,
    pub rcv_total: Scalar,
}

/// Why field elements are not a fee payload of version 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FeePayloadError {
    #[error("the fee payload has {0} fields, and a fee payload of version 1 has 6")]
    Length(usize),
    #[error("the first field is not the tag of a fee payload of version 1")]
    Tag,
    #[error("the fee quantity of the fee payload of version 1 is not a 128-bit number")]
    Quantity,
    #[error("the rcv sum of the fee payload of version 1 is not two 128-bit limbs of a scalar")]
    RcvTotal,
}

impl FeePayload {
    /// The first field of a fee payload: the hash of the version in the domain of the fee payloads.
    pub fn tag() -> Fr {
        hash(Domain::FeePayload, &[Fr::from(FEE_PAYLOAD_VERSION)])
    }

    /// The tag, the logic ref, the label ref, the fee quantity, and the low and the high 128 bits of the rcv sum.
    pub fn to_fields(&self) -> Vec<Fr> {
        let (rcv_low, rcv_high) = scalar_limbs(self.rcv_total);
        vec![
            Self::tag(),
            self.logic_ref,
            self.label_ref,
            Fr::from(self.quantity),
            rcv_low,
            rcv_high,
        ]
    }

    /// The fee payload of the field elements that `to_fields` wrote.
    pub fn from_fields(fields: &[Fr]) -> Result<Self, FeePayloadError> {
        let [tag, logic_ref, label_ref, quantity, rcv_low, rcv_high]: [Fr; FIELDS] = fields
            .try_into()
            .map_err(|_| FeePayloadError::Length(fields.len()))?;
        if tag != Self::tag() {
            return Err(FeePayloadError::Tag);
        }
        Ok(Self {
            logic_ref,
            label_ref,
            quantity: to_u128(quantity).ok_or(FeePayloadError::Quantity)?,
            rcv_total: scalar_from_limbs(rcv_low, rcv_high).ok_or(FeePayloadError::RcvTotal)?,
        })
    }

    /// Checks that the delta of the actions is the fee quantity times the kind base of the fee, plus the rcv sum times
    /// the generator. Returns the actions as the partial transaction that the solver composes.
    pub fn check(&self, actions: &[ProvedAction]) -> Result<PartialTransaction, Mismatch> {
        let partial = PartialTransaction {
            actions: actions.to_vec(),
            rcv_total: self.rcv_total,
        };
        let expected = unit_delta(
            &[ResourceDelta {
                kind_base: Kind::new(self.logic_ref, self.label_ref).base,
                quantity: self.quantity,
                is_consumed: true,
            }],
            self.rcv_total,
        );
        if partial.delta() != expected {
            return Err(Mismatch::FeeDelta);
        }
        Ok(partial)
    }

    /// Adds the fee payload to the app data of the first created resource: a discovery blob and a resource blob for
    /// the public keys of the solver, after the blobs that are there. The blobs have the deletion criterion
    /// `Immediately`, so that the verifier emits no event for them.
    pub fn add_to<D: Discovery>(
        &self,
        app_data: &mut AppData,
        discovery: &D,
        solver: &D::PublicKeys,
    ) -> Result<(), D::Error> {
        let fee = discovery.app_data(solver, &self.to_fields())?;
        let lists = [
            (&mut app_data.resource_payload, fee.resource_payload),
            (&mut app_data.discovery_payload, fee.discovery_payload),
            (&mut app_data.external_payload, fee.external_payload),
            (&mut app_data.application_payload, fee.application_payload),
        ];
        for (list, blobs) in lists {
            list.extend(blobs.into_iter().map(|blob| Blob {
                deletion_criterion: DeletionCriterion::Immediately,
                ..blob
            }));
        }
        Ok(())
    }
}

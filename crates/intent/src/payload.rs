//! What a party gives the solvers with an intent: the intent payload of version 1 (contracts/formats.md, Intent payload),
//! in the resource payload of the intent resource.

use std::num::NonZeroU128;

use anoma_arm::delta::{ResourceDelta, unit_delta};
use anoma_arm::field::{scalar_from_limbs, scalar_limbs, to_u128};
use anoma_arm::hash::{Domain, hash};
use anoma_arm::kind::Kind;
use anoma_arm::resource::{NullifierKey, Resource};
use anoma_arm::{Fr, Scalar};
use anoma_discovery::DiscoveryPublicKeys;
use anoma_prover::PartialTransaction;
use anoma_prover::action::ProvedAction;

use crate::Terms;

/// The version of the intent payload that this crate writes and reads.
pub const INTENT_PAYLOAD_VERSION: u64 = 1;

/// The number of field elements of an intent payload of version 1 before the public keys of the receiver.
const FIXED_FIELDS: usize = 18;

/// The kind and quantity that the actions of an intent give up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer {
    pub logic_ref: Fr,
    pub label_ref: Fr,
    pub quantity: u128,
}

/// The kind and quantity that the actions of an intent leave for the solver besides the offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExplicitFee {
    pub logic_ref: Fr,
    pub label_ref: Fr,
    pub quantity: NonZeroU128,
}

/// The fields of the intent that its terms do not fix, what the actions give up, the rcv sum that opens their delta,
/// and the discovery public keys of the receiver of the resource that fills the terms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntentPayload<A> {
    pub nonce: Fr,
    pub rand_seed: Fr,
    pub nullifier_key: NullifierKey,
    pub terms: Terms,
    pub offer: Offer,
    pub fee: Option<ExplicitFee>,
    pub rcv_total: Scalar,
    pub receiver: A,
}

/// Why field elements are not an intent payload of version 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum IntentPayloadError {
    #[error(
        "the intent payload has {0} fields, and an intent payload of version 1 has 18 before the keys of the receiver"
    )]
    Length(usize),
    #[error("the first field is not the tag of an intent payload of version 1")]
    Tag,
    #[error("a quantity of the intent payload of version 1 is not a 128-bit number")]
    Quantity,
    #[error("the explicit fee of the intent payload of version 1 has a kind and the quantity 0")]
    Fee,
    #[error("the rcv sum of the intent payload of version 1 is not two 128-bit limbs of a scalar")]
    RcvTotal,
    #[error(
        "the fields after the 18th of the intent payload of version 1 are not the keys of a receiver"
    )]
    Receiver,
}

/// Why a payload does not describe the actions of its intent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Mismatch {
    #[error("no action creates the intent")]
    NotCreated,
    #[error("the delta of the actions is not the offer plus the explicit fee minus the intent")]
    Delta,
    #[error("the delta of the actions is not the fee of the fee payload")]
    FeeDelta,
}

impl<A: DiscoveryPublicKeys> IntentPayload<A> {
    /// The first field of an intent payload: the hash of the version in the domain of the intent payloads.
    pub fn tag() -> Fr {
        hash(Domain::IntentPayload, &[Fr::from(INTENT_PAYLOAD_VERSION)])
    }

    /// The tag, then the fields in the order of the struct: an explicit fee of `None` as three zeros, the rcv sum as its
    /// low and high 128 bits, and the public keys of the receiver last.
    pub fn to_fields(&self) -> Vec<Fr> {
        let (rcv_low, rcv_high) = scalar_limbs(self.rcv_total);
        let fee = self.fee.map_or([Fr::from(0u64); 3], |fee| {
            [fee.logic_ref, fee.label_ref, Fr::from(fee.quantity.get())]
        });
        let mut fields = vec![
            Self::tag(),
            self.nonce,
            self.rand_seed,
            self.nullifier_key.0,
            self.terms.want_logic_ref,
            self.terms.want_label_ref,
            self.terms.want_value_ref,
            Fr::from(self.terms.want_quantity),
            self.terms.receiver_nullifier_key_commitment,
            self.terms.want_rand_seed,
            self.offer.logic_ref,
            self.offer.label_ref,
            Fr::from(self.offer.quantity),
        ];
        fields.extend(fee);
        fields.extend([rcv_low, rcv_high]);
        fields.extend(self.receiver.to_fields());
        fields
    }

    /// The intent payload of the field elements that `to_fields` wrote.
    pub fn from_fields(fields: &[Fr]) -> Result<Self, IntentPayloadError> {
        let (fixed, receiver) = fields
            .split_first_chunk::<FIXED_FIELDS>()
            .ok_or(IntentPayloadError::Length(fields.len()))?;
        let [
            tag,
            nonce,
            rand_seed,
            nullifier_key,
            want_logic_ref,
            want_label_ref,
            want_value_ref,
            want_quantity,
            receiver_nullifier_key_commitment,
            want_rand_seed,
            offer_logic_ref,
            offer_label_ref,
            offer_quantity,
            fee_logic_ref,
            fee_label_ref,
            fee_quantity,
            rcv_low,
            rcv_high,
        ] = *fixed;
        if tag != Self::tag() {
            return Err(IntentPayloadError::Tag);
        }
        let quantity = |field| to_u128(field).ok_or(IntentPayloadError::Quantity);
        let fee = match NonZeroU128::new(quantity(fee_quantity)?) {
            Some(quantity) => Some(ExplicitFee {
                logic_ref: fee_logic_ref,
                label_ref: fee_label_ref,
                quantity,
            }),
            None if fee_logic_ref == Fr::from(0u64) && fee_label_ref == Fr::from(0u64) => None,
            None => return Err(IntentPayloadError::Fee),
        };
        Ok(Self {
            nonce,
            rand_seed,
            nullifier_key: NullifierKey(nullifier_key),
            terms: Terms {
                want_logic_ref,
                want_label_ref,
                want_value_ref,
                want_quantity: quantity(want_quantity)?,
                receiver_nullifier_key_commitment,
                want_rand_seed,
            },
            offer: Offer {
                logic_ref: offer_logic_ref,
                label_ref: offer_label_ref,
                quantity: quantity(offer_quantity)?,
            },
            fee,
            rcv_total: scalar_from_limbs(rcv_low, rcv_high).ok_or(IntentPayloadError::RcvTotal)?,
            receiver: A::from_fields(receiver).ok_or(IntentPayloadError::Receiver)?,
        })
    }
}

impl<A> IntentPayload<A> {
    /// The intent of the payload, with `intent_logic_ref` as the key hash of the intent logic.
    pub fn intent(&self, intent_logic_ref: Fr) -> Resource {
        self.terms.intent(
            intent_logic_ref,
            self.nullifier_key,
            self.nonce,
            self.rand_seed,
        )
    }

    /// Checks that the payload describes the actions: they create the intent, and their delta is the offer plus the
    /// explicit fee minus the intent, opened by the rcv sum. Returns the actions as the partial transaction that the
    /// solver composes.
    pub fn check(
        &self,
        actions: &[ProvedAction],
        intent_logic_ref: Fr,
    ) -> Result<PartialTransaction, Mismatch> {
        let intent = self.intent(intent_logic_ref);
        let commitment = intent.commitment();
        if !actions.iter().any(|proved| {
            proved
                .action
                .commitments()
                .any(|created| created == commitment)
        }) {
            return Err(Mismatch::NotCreated);
        }
        let partial = PartialTransaction {
            actions: actions.to_vec(),
            rcv_total: self.rcv_total,
        };
        let mut deltas = vec![
            ResourceDelta {
                kind_base: Kind::new(self.offer.logic_ref, self.offer.label_ref).base,
                quantity: self.offer.quantity,
                is_consumed: true,
            },
            ResourceDelta {
                kind_base: Kind::new(intent.logic_ref, intent.label_ref).base,
                quantity: intent.quantity,
                is_consumed: false,
            },
        ];
        if let Some(fee) = self.fee {
            deltas.push(ResourceDelta {
                kind_base: Kind::new(fee.logic_ref, fee.label_ref).base,
                quantity: fee.quantity.get(),
                is_consumed: true,
            });
        }
        if partial.delta() != unit_delta(&deltas, self.rcv_total) {
            return Err(Mismatch::Delta);
        }
        Ok(partial)
    }
}

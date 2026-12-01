//! The Rust bindings of the AnomaVerifier, P256Account and P256AccountFactory contracts, which
//! `just contracts-gen-bindings` generates, the conversions of the resource machine types to the contract types, and
//! the deployments of the contracts by chain ID.

pub mod conversion;
pub mod deployments;
#[rustfmt::skip]
pub mod generated;

//! The solver service of anoma-local (research D6): each round reads the intent pools, fills the submissions that
//! balance together with the solver of `anoma-solver`, proves the transaction, sends it to the AnomaVerifier and pays
//! its gas. The surplus and the fees go to the identity of the solver in its own wallet store (D7).

pub mod announcement;
pub mod checked;
pub mod config;
pub mod error;
pub mod round;
pub mod submitter;
#[cfg(feature = "testing")]
pub mod testing;

//! The trait of a matcher, which chooses the submissions to fill, and the orders and matchings that it takes and gives.

use std::collections::BTreeMap;

use anoma_arm::Fr;

/// The kind of a resource: its logic ref and its label ref.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KindRef {
    pub logic_ref: Fr,
    pub label_ref: Fr,
}

/// What an intent gives and what it wants. A fee is an order that gives the fee and wants zero of the same kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub give: KindRef,
    pub give_quantity: u128,
    pub want: KindRef,
    pub want_quantity: u128,
}

/// The submissions to fill, by index, and what is left of each kind after each order of them gets the quantity that it
/// wants.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Matching {
    pub chosen: Vec<usize>,
    /// The kinds with a surplus above 0.
    pub surplus: BTreeMap<KindRef, u128>,
}

/// Chooses submissions that balance together: the orders of the filled submissions give at least the quantities of
/// each kind that they want.
pub trait Matcher {
    type Error: std::error::Error + Send + Sync + 'static;

    /// Takes the orders of each submission, which it fills together or not at all.
    fn choose(&self, submissions: &[Vec<Order>]) -> Result<Matching, Self::Error>;
}

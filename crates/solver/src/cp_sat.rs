//! The matcher that chooses with CP-SAT: an integer program with one Boolean for each submission, and for each kind the
//! constraint that the orders of the filled submissions give at least the quantities that they want.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use cp_sat::builder::{CpModelBuilder, LinearExpr};
use cp_sat::proto::{CpSolverStatus, SatParameters};

use crate::matching::{KindRef, Matcher, Matching, Order};

/// Chooses the most submissions that balance together, if each order of a filled submission gets the quantity that it
/// wants and the solver keeps the surplus. It leaves out the submissions that would raise a sum of a kind above
/// `MAX_SUM`. CP-SAT searches for at most `time_limit`. If the limit stops the search, the matcher keeps the best choice
/// that CP-SAT found, and chooses no submission if CP-SAT found no choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpSatMatcher {
    /// The longest time that CP-SAT searches for one choice.
    pub time_limit: Duration,
}

/// The default time limit of the matcher: about 60 times the longest choice of a round of 1,000 submissions of two or
/// eight kinds on the reference device (research D15 of spec 002).
pub const TIME_LIMIT: Duration = Duration::from_secs(10);

impl Default for CpSatMatcher {
    fn default() -> Self {
        Self {
            time_limit: TIME_LIMIT,
        }
    }
}

/// The largest sum of the quantities of one kind that the orders in the model give, or that they want: CP-SAT rejects a
/// constraint whose terms can sum above half of the largest 64-bit integer.
pub const MAX_SUM: i64 = i64::MAX / 2;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("CP-SAT found no solution: {0:?}")]
    Status(CpSolverStatus),
}

impl Matcher for CpSatMatcher {
    type Error = Error;

    fn choose(&self, submissions: &[Vec<Order>]) -> Result<Matching, Error> {
        let modeled = within_max_sum(submissions);

        let mut model = CpModelBuilder::default();
        let is_filled: Vec<_> = modeled.iter().map(|_| model.new_bool_var()).collect();
        let kinds: BTreeSet<KindRef> = modeled
            .iter()
            .flat_map(|modeled| &submissions[modeled.index])
            .flat_map(|order| [order.give, order.want])
            .collect();
        for kind in kinds {
            let mut balance = LinearExpr::default();
            for (modeled, &filled) in modeled.iter().zip(&is_filled) {
                for (order, quantities) in submissions[modeled.index].iter().zip(&modeled.orders) {
                    if order.give == kind {
                        balance += (quantities.give, filled);
                    }
                    if order.want == kind {
                        balance -= (quantities.want, filled);
                    }
                }
            }
            model.add_ge(balance, 0);
        }
        model.maximize(
            is_filled
                .iter()
                .map(|&filled| (1, filled))
                .collect::<LinearExpr>(),
        );

        let parameters = SatParameters {
            max_time_in_seconds: Some(self.time_limit.as_secs_f64()),
            ..SatParameters::default()
        };
        let response = model.solve_with_parameters(&parameters);
        match response.status() {
            CpSolverStatus::Optimal | CpSolverStatus::Feasible => {}
            // A limit, such as the time limit, stopped the search before CP-SAT found a choice.
            CpSolverStatus::Unknown => return Ok(Matching::default()),
            status => return Err(Error::Status(status)),
        }
        let chosen: Vec<usize> = modeled
            .iter()
            .zip(&is_filled)
            .filter(|(_, filled)| filled.solution_value(&response))
            .map(|(modeled, _)| modeled.index)
            .collect();
        let orders = || chosen.iter().flat_map(|&index| &submissions[index]);
        // The constraints keep each balance at 0 or above.
        let mut balances: BTreeMap<KindRef, u128> = BTreeMap::new();
        for order in orders() {
            *balances.entry(order.give).or_default() += order.give_quantity;
        }
        for order in orders() {
            *balances.entry(order.want).or_default() -= order.want_quantity;
        }
        balances.retain(|_, surplus| *surplus > 0);
        Ok(Matching {
            chosen,
            surplus: balances,
        })
    }
}

/// A submission in the model: its index, and the quantities of its orders as integers of CP-SAT, in the order of its
/// orders.
struct ModeledSubmission {
    index: usize,
    orders: Vec<ModeledOrder>,
}

/// The quantities of an order as integers of CP-SAT.
struct ModeledOrder {
    give: i64,
    want: i64,
}

/// The submissions that the model holds, in the order of `submissions`. It takes them smallest first, so that large
/// submissions cannot keep small ones out, and skips each submission whose orders would raise a sum of a kind above
/// `MAX_SUM`.
fn within_max_sum(submissions: &[Vec<Order>]) -> Vec<ModeledSubmission> {
    let mut by_size: Vec<usize> = (0..submissions.len()).collect();
    by_size.sort_by_key(|&index| {
        submissions[index]
            .iter()
            .map(|order| order.give_quantity.max(order.want_quantity))
            .max()
    });
    let mut gives = BTreeMap::new();
    let mut wants = BTreeMap::new();
    let mut modeled = Vec::new();
    for index in by_size {
        let (mut new_gives, mut new_wants) = (gives.clone(), wants.clone());
        let Some(orders) = submissions[index]
            .iter()
            .map(|order| {
                Some(ModeledOrder {
                    give: try_add_to_sum(&mut new_gives, order.give, order.give_quantity)?,
                    want: try_add_to_sum(&mut new_wants, order.want, order.want_quantity)?,
                })
            })
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        (gives, wants) = (new_gives, new_wants);
        modeled.push(ModeledSubmission { index, orders });
    }
    modeled.sort_by_key(|submission| submission.index);
    modeled
}

/// Adds the quantity to the sum of its kind and returns the quantity as an integer of CP-SAT, if the sum stays at most
/// `MAX_SUM`.
fn try_add_to_sum(sums: &mut BTreeMap<KindRef, i64>, kind: KindRef, quantity: u128) -> Option<i64> {
    let quantity = i64::try_from(quantity).ok()?;
    let sum = sums.entry(kind).or_insert(0);
    let new_sum = sum
        .checked_add(quantity)
        .filter(|&new_sum| new_sum <= MAX_SUM)?;
    *sum = new_sum;
    Some(quantity)
}

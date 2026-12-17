use anoma_arm::Fr;
use anoma_solver::cp_sat::{CpSatMatcher, MAX_SUM};
use anoma_solver::matching::{KindRef, Matcher, Order};
use std::collections::BTreeMap;
use std::time::Duration;

fn kind(label: u64) -> KindRef {
    KindRef {
        logic_ref: Fr::from(1u64),
        label_ref: Fr::from(label),
    }
}

const APPLE: u64 = 1;
const BANANA: u64 = 2;
const CHERRY: u64 = 3;

fn order(give: u64, give_quantity: u128, want: u64, want_quantity: u128) -> Order {
    Order {
        give: kind(give),
        give_quantity,
        want: kind(want),
        want_quantity,
    }
}

/// Each order as the only order of a submission.
fn alone(orders: &[Order]) -> Vec<Vec<Order>> {
    orders.iter().map(|&order| vec![order]).collect()
}

#[test]
fn choose_fills_two_orders_that_give_at_least_what_the_other_wants() -> anyhow::Result<()> {
    let orders = [order(APPLE, 4, BANANA, 4), order(BANANA, 7, APPLE, 3)];

    let matching = CpSatMatcher::default().choose(&alone(&orders))?;

    assert_eq!(matching.chosen, [0, 1]);
    assert_eq!(
        matching.surplus,
        BTreeMap::from([(kind(APPLE), 4 - 3), (kind(BANANA), 7 - 4)])
    );
    Ok(())
}

#[test]
fn choose_fills_a_ring_of_three_orders_of_which_no_two_balance() -> anyhow::Result<()> {
    let orders = [
        order(APPLE, 2, BANANA, 2),
        order(BANANA, 2, CHERRY, 2),
        order(CHERRY, 2, APPLE, 2),
    ];

    let matching = CpSatMatcher::default().choose(&alone(&orders))?;

    assert_eq!(matching.chosen, [0, 1, 2]);
    assert_eq!(
        matching.surplus,
        BTreeMap::new(),
        "each order gives what the next wants"
    );
    Ok(())
}

#[test]
fn choose_leaves_an_order_whose_wanted_quantity_no_other_order_gives() -> anyhow::Result<()> {
    let orders = [
        order(APPLE, 4, BANANA, 4),
        order(BANANA, 7, APPLE, 3),
        order(CHERRY, 5, APPLE, 10),
    ];

    assert_eq!(
        CpSatMatcher::default().choose(&alone(&orders))?.chosen,
        [0, 1]
    );
    Ok(())
}

#[test]
fn choose_fills_no_order_of_a_single_party() -> anyhow::Result<()> {
    assert_eq!(
        CpSatMatcher::default().choose(&alone(&[order(APPLE, 4, BANANA, 4)]))?,
        Default::default()
    );
    Ok(())
}

#[test]
fn choose_fills_orders_whose_quantities_of_a_kind_sum_to_the_max_sum() -> anyhow::Result<()> {
    let max = u128::try_from(MAX_SUM)?;
    let orders = [
        order(APPLE, max, BANANA, max),
        order(BANANA, max, APPLE, max),
    ];

    assert_eq!(
        CpSatMatcher::default().choose(&alone(&orders))?.chosen,
        [0, 1]
    );
    Ok(())
}

#[test]
fn choose_leaves_out_the_order_that_raises_a_sum_of_a_kind_above_the_max_sum() -> anyhow::Result<()>
{
    let large = u128::try_from(MAX_SUM)? - 3;
    let orders = [
        order(APPLE, 4, BANANA, 4),
        order(BANANA, 7, APPLE, 3),
        order(CHERRY, large, APPLE, large),
        order(APPLE, large, CHERRY, large),
    ];
    assert!(
        4 + large > u128::try_from(MAX_SUM)?,
        "the premise is that the apples of orders 0 and 3 sum above the max sum, and orders 2 and 3 balance alone"
    );

    assert_eq!(
        CpSatMatcher::default().choose(&alone(&orders))?.chosen,
        [0, 1]
    );
    Ok(())
}

#[test]
fn choose_leaves_out_an_order_with_a_quantity_above_the_largest_integer_of_cp_sat()
-> anyhow::Result<()> {
    let orders = [
        order(APPLE, 4, BANANA, 4),
        order(BANANA, 7, APPLE, 3),
        order(APPLE, u128::MAX, BANANA, 1),
    ];

    assert_eq!(
        CpSatMatcher::default().choose(&alone(&orders))?.chosen,
        [0, 1]
    );
    Ok(())
}

#[test]
fn choose_fills_the_orders_of_a_submission_together_or_not_at_all() -> anyhow::Result<()> {
    let intent = order(APPLE, 4, BANANA, 3);
    let other = order(BANANA, 3, APPLE, 4);
    assert_eq!(
        CpSatMatcher::default()
            .choose(&alone(&[intent, other]))?
            .chosen,
        [0, 1],
        "the premise is that the intent and the other order balance together"
    );
    let submissions = [vec![intent, order(APPLE, 1, CHERRY, 5)], vec![other]];

    assert_eq!(
        CpSatMatcher::default().choose(&submissions)?,
        Default::default(),
        "no order gives the cherries that the second order of the first submission wants"
    );
    Ok(())
}

#[test]
fn choose_counts_each_order_of_a_filled_submission_in_the_surplus() -> anyhow::Result<()> {
    let fee = 1;
    let submissions = [
        vec![order(APPLE, 4, BANANA, 3), order(APPLE, fee, APPLE, 0)],
        vec![order(BANANA, 3, APPLE, 4)],
    ];

    let matching = CpSatMatcher::default().choose(&submissions)?;

    assert_eq!(matching.chosen, [0, 1]);
    assert_eq!(matching.surplus, BTreeMap::from([(kind(APPLE), fee)]));
    Ok(())
}

#[test]
fn choose_leaves_out_a_submission_whose_orders_raise_a_sum_of_a_kind_above_the_max_sum()
-> anyhow::Result<()> {
    let max = u128::try_from(MAX_SUM)?;
    let intent = order(APPLE, max, BANANA, max);
    let other = order(BANANA, max, APPLE, max);
    assert_eq!(
        CpSatMatcher::default()
            .choose(&alone(&[intent, other]))?
            .chosen,
        [0, 1],
        "the premise is that the intent and the other order balance together at the max sum"
    );
    let submissions = [vec![intent, order(APPLE, 1, APPLE, 0)], vec![other]];

    assert_eq!(
        CpSatMatcher::default().choose(&submissions)?,
        Default::default()
    );
    Ok(())
}

#[test]
fn choose_chooses_no_submission_and_gives_no_error_if_the_time_limit_stops_cp_sat_before_a_choice()
-> anyhow::Result<()> {
    let orders = [order(APPLE, 4, BANANA, 4), order(BANANA, 7, APPLE, 3)];
    assert_eq!(
        CpSatMatcher::default().choose(&alone(&orders))?.chosen,
        [0, 1],
        "the premise is that the two orders balance together"
    );
    let matcher = CpSatMatcher {
        time_limit: Duration::ZERO,
    };

    assert_eq!(matcher.choose(&alone(&orders))?, Default::default());
    Ok(())
}

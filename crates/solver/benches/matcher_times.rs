//! Measures the time of the CP-SAT matcher for the choice of one round, and prints it as Markdown tables (research D15
//! of spec 002). It needs no prover: it gives the matcher the orders that the solver makes of its submissions.
//!
//! Each submission is an intent with a fee: one order that gives a quantity of one kind for a quantity of another kind,
//! and one order that gives a fee of the offered kind. The quantities come from fixed seeds, `SEEDS` rounds for each
//! type and number of submissions, so each run gives the same rounds. The rounds are of three types:
//!
//! - Two kinds: half of the intents give apples for bananas, half give bananas for apples, as in the benchmark
//!   `execution_gas`. Each intent wants 90 % to 100 % of what it gives, so most of them balance together.
//! - Eight kinds: each intent gives one of eight kinds for another of them, at 90 % to 100 % of the price of the kinds.
//! - Exact: as two kinds, but each intent wants exactly what it gives and pays a fee of 1, so the filled apples and
//!   bananas must sum to almost the same quantity. This is a subset-sum problem, which an attacker that holds the
//!   tokens can put in a pool to make the choice hard.
//!
//! The table gives, for each type and number of submissions, the median and the largest time of the choice with the
//! longest limit of `LIMITS`, and the chosen submissions of all seeds with each limit. A time at the limit shows that
//! CP-SAT did not prove its choice optimal.

use std::time::{Duration, Instant};

use anoma_arm::Fr;
use anoma_solver::cp_sat::CpSatMatcher;
use anoma_solver::matching::{KindRef, Matcher, Order};

/// The numbers of submissions: those of the benchmarks `execution_gas` and `submission_scan`, whose largest is the
/// default of `--max-submissions`, and ten times that.
const COUNTS: [usize; 6] = [2, 8, 10, 100, 1_000, 10_000];

/// The rounds of each type and number of submissions.
const SEEDS: usize = 5;

/// The time limits, from the shortest to the longest.
const LIMITS: [Duration; 4] = [
    Duration::from_millis(100),
    Duration::from_secs(1),
    Duration::from_secs(10),
    Duration::from_secs(60),
];

/// The largest quantity that an intent gives.
const MAX_QUANTITY: u64 = 1_000_000_000;

/// The kinds of the rounds with eight kinds.
const KINDS: u64 = 8;

#[derive(Clone, Copy)]
enum RoundType {
    TwoKinds,
    EightKinds,
    Exact,
}

impl RoundType {
    fn name(self) -> &'static str {
        match self {
            Self::TwoKinds => "Two kinds",
            Self::EightKinds => "Eight kinds",
            Self::Exact => "Exact",
        }
    }
}

fn main() -> anyhow::Result<()> {
    print!("| Round | Submissions | Time, median | Time, largest |");
    for limit in LIMITS {
        print!(" Chosen, {} s |", limit.as_secs_f64());
    }
    println!();
    println!("| --- | --- | --- | --- |{}", " --- |".repeat(LIMITS.len()));
    for round_type in [RoundType::TwoKinds, RoundType::EightKinds, RoundType::Exact] {
        for count in COUNTS {
            let rounds: Vec<_> = (0..SEEDS)
                .map(|seed| round(round_type, count, seed))
                .collect();
            let mut chosen = Vec::new();
            let mut times = Vec::new();
            for time_limit in LIMITS {
                let mut total = 0;
                times.clear();
                for submissions in &rounds {
                    let (time, round_chosen) = choose(&CpSatMatcher { time_limit }, submissions)?;
                    total += round_chosen;
                    times.push(time);
                }
                chosen.push(total);
            }
            // The times of the longest limit, the last of `LIMITS`.
            times.sort();
            print!(
                "| {} | {count} | {:.3} s | {:.3} s |",
                round_type.name(),
                times[SEEDS / 2].as_secs_f64(),
                times[SEEDS - 1].as_secs_f64()
            );
            for total in chosen {
                print!(" {total} |");
            }
            println!();
        }
    }
    Ok(())
}

/// The time of the choice and the number of chosen submissions.
fn choose(matcher: &CpSatMatcher, submissions: &[Vec<Order>]) -> anyhow::Result<(Duration, usize)> {
    let start = Instant::now();
    let matching = matcher.choose(submissions)?;
    Ok((start.elapsed(), matching.chosen.len()))
}

/// The orders of the submissions of a round, from its number of submissions and its seed.
fn round(round_type: RoundType, count: usize, seed: usize) -> Vec<Vec<Order>> {
    let mut random = SplitMix64((count * SEEDS + seed) as u64);
    (0..count)
        .map(|index| {
            let give_quantity = 1 + random.next() % MAX_QUANTITY;
            let (give, want, want_quantity) = match round_type {
                RoundType::TwoKinds => {
                    let (give, want) = if index % 2 == 0 { (0, 1) } else { (1, 0) };
                    (give, want, percent(give_quantity, 90 + random.next() % 11))
                }
                RoundType::EightKinds => {
                    let give = random.next() % KINDS;
                    let want = (give + 1 + random.next() % (KINDS - 1)) % KINDS;
                    let value = u128::from(give_quantity) * u128::from(price(give));
                    let want_quantity = value / u128::from(price(want));
                    let want_quantity = u64::try_from(want_quantity).unwrap_or(u64::MAX);
                    (give, want, percent(want_quantity, 90 + random.next() % 11))
                }
                RoundType::Exact => {
                    let (give, want) = if index % 2 == 0 { (0, 1) } else { (1, 0) };
                    (give, want, give_quantity)
                }
            };
            let fee = match round_type {
                RoundType::Exact => 1,
                RoundType::TwoKinds | RoundType::EightKinds => 1 + random.next() % 1_000,
            };
            vec![
                Order {
                    give: kind(give),
                    give_quantity: give_quantity.into(),
                    want: kind(want),
                    want_quantity: want_quantity.into(),
                },
                Order {
                    give: kind(give),
                    give_quantity: fee.into(),
                    want: kind(give),
                    want_quantity: 0,
                },
            ]
        })
        .collect()
}

/// The price of a kind of the rounds with eight kinds, in units of the first kind.
fn price(kind: u64) -> u64 {
    kind + 1
}

fn percent(quantity: u64, percent: u64) -> u64 {
    quantity / 100 * percent
}

fn kind(label: u64) -> KindRef {
    KindRef {
        logic_ref: Fr::from(1u64),
        label_ref: Fr::from(label),
    }
}

/// The SplitMix64 generator of pseudo-random numbers, so that the benchmark needs no random crate and each run gives
/// the same rounds.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }
}

//! The properties of 30 §8, over capitals from one cent to the largest that can be written.

use super::*;
use proptest::prelude::*;
use proptest::sample::select;

/// An amount in micro-dollars: a cent, some thousands, or as much as a number can hold.
fn amount() -> impl Strategy<Value = i128> {
    prop_oneof![
        1 => Just(10_000_i128),
        6 => 1..=5_000_000_000_i128,
        6 => 5_000_000_000..=1_000_000_000_000_i128,
        1 => Just(i128::MAX),
        1 => (0..=126_u32).prop_map(|bits| 1_i128 << bits),
    ]
}

/// What an account has, what the settings allow, and what is asked for.
#[derive(Clone, Debug)]
struct Case {
    equity: i128,
    buying_power: i128,
    cap: Option<i128>,
    multiplier: i64,
    price: i64,
    /// In percent.
    risk_pct: i64,
    own_pct: Option<i64>,
    cost_pct: i64,
    full: bool,
    stop: i64,
}

fn case() -> impl Strategy<Value = Case> {
    let money = (amount(), amount(), proptest::option::of(amount()));
    let price = prop_oneof![
        8 => (1..=3_000_i64).prop_map(|cents| cents * 10_000),
        1 => 1..=2_000_000_i64,
        1 => Just(i64::MAX),
    ];
    let option = (select(vec![1_i64, 10, 100, 1_000]), price);
    let percent = || 100_000..=5_000_000_i64;
    let risk = (
        percent(),
        proptest::option::of(percent()),
        1_000_000..=100_000_000_i64,
    );
    let stop = (any::<bool>(), 1..=1_000_000_i64);
    (money, option, risk, stop).prop_map(|(money, option, risk, stop)| Case {
        equity: money.0,
        buying_power: money.1,
        cap: money.2,
        multiplier: option.0,
        price: option.1,
        risk_pct: risk.0,
        own_pct: risk.1,
        cost_pct: risk.2,
        full: stop.0,
        stop: stop.1,
    })
}

fn text(micros: i128) -> String {
    Money::from_micros(micros, CurrencyCode::Usd).amount_text()
}

fn bench_of(case: &Case) -> Bench {
    let mut bench = Bench::new();
    bench.hears(PAPER, &text(case.equity), &text(case.buying_power));
    bench.multiplier = case.multiplier;
    let settings = &mut bench.settings;
    settings.risk_capital_cap = case
        .cap
        .map(|cap| Money::from_micros(cap, CurrencyCode::Usd));
    settings.risk_per_trade_risk_pct = Pct::from_micros(case.risk_pct);
    settings.risk_max_position_cost_pct = Pct::from_micros(case.cost_pct);
    settings.risk_size_on_full_premium = case.full;
    // The rails have properties of their own.
    settings.risk_max_qty_per_contract = u32::MAX;
    bench
}

fn asked_of(case: &Case, plan_step: PlanStep) -> Asked {
    let price = Px::from_micros(case.price).to_string();
    Asked::Strategy(Automated {
        risk_pct: case.own_pct.map(Pct::from_micros),
        hard_stop: Pct::from_micros(case.stop),
        plan_step,
        ..of_a_strategy(SPY, &price)
    })
}

/// The first number is at most so many parts of the second, without a product that is too large.
fn is_part(part: i128, whole: i128, parts: i64, of: i64) -> bool {
    let (parts, of) = (i128::from(parts), i128::from(of));
    part <= whole / of * parts + whole % of * parts / of
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    /// Whatever is approved keeps every bound, worked out here from the numbers of the case.
    #[test]
    fn t_rsk_002_no_automated_entry_can_lose_more_than_the_settings_allow(case in case()) {
        let mut bench = bench_of(&case);
        let judged = bench.judge(asked_of(&case, PlanStep::NotConnected), Book::Paper);
        let capital = case.cap.map_or(case.equity, |cap| cap.min(case.equity));
        if let Some(approval) = &judged.approval {
            let intent = approval.approved().intent();
            let qty = i128::from(intent.entry.qty().get());
            let one = i128::from(case.price) * i128::from(case.multiplier);
            prop_assert_eq!(intent.reservation.micros(), one * qty);
            prop_assert!(one * qty <= case.buying_power);
            prop_assert!(is_part(one * qty, capital, case.cost_pct, 100_000_000));
            let stop = if case.full { 1_000_000 } else { case.stop };
            let percent = case.own_pct.map_or(case.risk_pct, |own| own.min(case.risk_pct));
            // qty × one × stop ≤ capital × percent, both sides whole.
            let loss = (one * qty * i128::from(stop)).div_euclid(1_000_000);
            prop_assert!(is_part(loss, capital, percent, 100_000_000));
        } else {
            let reason = refusal(&judged);
            let is_expected = matches!(
                reason.code,
                ReasonCode::SizeBelowOneContract
                    | ReasonCode::RiskBudgetExceeded
                    | ReasonCode::PositionCostExceeded
                    | ReasonCode::InsufficientBuyingPower
            );
            prop_assert!(is_expected, "{:?}", reason);
        }
        prop_assert_eq!(bench.reserved(0), usd("0"));
    }

    /// The capital that a played session names gives exactly one contract, and one cent less gives
    /// none (30 §3).
    #[test]
    fn t_rsk_003_the_named_capital_is_the_smallest_that_is_enough(case in case()) {
        let mut bench = bench_of(&case);
        let judged = bench.judge(asked_of(&case, PlanStep::NoPlanRead), Book::Paper);
        if judged.approval.is_some() {
            return Ok(());
        }
        let reason = refusal(&judged);
        let Some(EvidenceValue::Money(smallest)) = reason.evidence.get("smallest_capital") else {
            return Ok(());
        };
        for (less, qty) in [(0, Some(1)), (10_000, None)] {
            let equity = text(smallest.micros() - less);
            bench.hears(PAPER, &equity, &text(i128::MAX));
            let judged = bench.judge(asked_of(&case, PlanStep::NoPlanRead), Book::Paper);
            let approved = judged.approval.map(|it| it.approved().intent().entry.qty().get());
            prop_assert_eq!(approved, qty, "{} less {}", equity, less);
        }
    }

    /// A ticket is approved for its own quantity or not at all, and only within the bounds that
    /// hold for it.
    #[test]
    fn t_rsk_007_a_manual_quantity_is_never_resized(
        case in case(),
        qty in 1..=2_000_u32,
        held in 0..=3_000_u32,
    ) {
        let mut bench = bench_of(&case);
        let price = Px::from_micros(case.price).to_string();
        let one = i128::from(case.price) * i128::from(case.multiplier);
        let mut reserved = 0;
        if held > 0 && bench.judge(manual(&price, held), Book::Paper).approval.is_some() {
            bench.enters(manual(&price, held), Book::Paper);
            reserved = one * i128::from(held);
        }
        let capital = case.cap.map_or(case.equity, |cap| cap.min(case.equity));
        let cost = one * i128::from(qty);
        let is_kept = cost + reserved <= case.buying_power.min(capital)
            && is_part(cost, capital, case.cost_pct, 100_000_000);
        let judged = bench.judge(manual(&price, qty), Book::Paper);
        match &judged.approval {
            Some(approval) => {
                let intent = approval.approved().intent();
                prop_assert!(is_kept);
                prop_assert_eq!(intent.entry.qty().get(), qty);
                prop_assert_eq!(intent.reservation.micros(), cost);
            }
            // The product of the largest capital and a percent is a number that nothing holds.
            None => prop_assert!(!is_kept || capital > i128::MAX / 100_000_000),
        }
    }
}

/// The generators reach each end, so none of the properties holds for nothing.
#[test]
fn the_cases_reach_an_approval_and_every_refusal() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;

    let mut runner = TestRunner::deterministic();
    let mut reached = BTreeMap::new();
    for _ in 0..4_000 {
        let case = case().new_tree(&mut runner).unwrap().current();
        let mut bench = bench_of(&case);
        let judged = bench.judge(asked_of(&case, PlanStep::NoPlanRead), Book::Paper);
        let mut end = "approved".to_owned();
        if judged.approval.is_none() {
            let reason = refusal(&judged);
            end = reason.code.to_string();
            if let Some(EvidenceValue::Money(_)) = reason.evidence.get("smallest_capital") {
                end += " with a capital";
            }
        }
        *reached.entry(end).or_insert(0) += 1;
    }
    let ends: Vec<_> = reached.keys().map(String::as_str).collect();
    let expected = [
        "INSUFFICIENT_BUYING_POWER",
        "POSITION_COST_EXCEEDED",
        "RISK_BUDGET_EXCEEDED",
        "SIZE_BELOW_ONE_CONTRACT",
        "SIZE_BELOW_ONE_CONTRACT with a capital",
        "approved",
    ];
    assert_eq!(ends, expected, "{reached:?}");
    assert!(reached.values().all(|times| *times >= 20), "{reached:?}");
}

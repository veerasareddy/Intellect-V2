//! The arithmetic of an entry: what it costs, what it can lose, and how many contracts the risk
//! settings give (30 §3).
//!
//! What an entry may use is rounded down in every step, and what it can lose is rounded up. An
//! amount that no number can hold is no amount, and the entry is refused for it.

use intellect_core::contract::TickGrid;
use intellect_core::num::{CurrencyCode, Money, Multiplier, Pct, Px};

/// One, as a share and as a percent, in the units of `Pct`.
const WHOLE: i128 = 1_000_000;
const HUNDRED_PERCENT: i128 = 100 * WHOLE;
/// In the units of `Money`.
const CENT: i128 = 10_000;

/// The size of an automated entry, with what it was worked out from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Size {
    pub(super) risk_fraction: Pct,
    pub(super) budget: Money,
    pub(super) loss_per_unit: Money,
    /// `qty_risk`. Zero is a correct outcome.
    pub(super) qty: u32,
}

impl Size {
    pub(super) fn of(
        risk_capital: Money,
        risk_fraction: Pct,
        loss_per_unit: Money,
    ) -> Option<Self> {
        let budget = budget(risk_capital, risk_fraction)?;
        let qty = budget.micros().checked_div(loss_per_unit.micros())?;
        Some(Self {
            risk_fraction,
            budget,
            loss_per_unit,
            qty: u32::try_from(qty).unwrap_or(u32::MAX),
        })
    }

    /// How many contracts the budget was enough for, to a millionth and not rounded up. `None` when
    /// that is the size.
    pub(super) fn before_rounding(&self) -> Option<String> {
        let (budget, loss) = (self.budget.micros(), self.loss_per_unit.micros());
        if loss.checked_mul(self.qty.into()) == Some(budget) {
            return None;
        }
        let millionths = budget.checked_mul(WHOLE)?.checked_div(loss)?;
        let (whole, part) = (millionths / WHOLE, millionths % WHOLE);
        Some(format!("{whole}.{part:06}"))
    }
}

/// The part of the risk capital that one trade may lose, as a share of 1. Both settings are in
/// percent, and that of the strategy only lowers the other one.
pub(super) fn risk_fraction(setting: Pct, of_the_strategy: Option<Pct>) -> Pct {
    let percent = of_the_strategy.map_or(setting, |own| own.min(setting));
    Pct::from_micros(percent.micros().max(0) / 100)
}

/// The equity up to `risk.capital_cap`. Without a cap it is the equity. Debts are no capital.
pub(super) fn risk_capital(equity: Money, cap: Option<Money>) -> Money {
    let limit = cap.map_or(i128::MAX, Money::micros);
    let micros = equity.micros().min(limit).max(0);
    Money::from_micros(micros, equity.currency())
}

/// `risk_budget`, in whole cents.
pub(super) fn budget(risk_capital: Money, risk_fraction: Pct) -> Option<Money> {
    let share = part(risk_capital, risk_fraction, WHOLE)?;
    Some(Money::from_micros(
        share / CENT * CENT,
        risk_capital.currency(),
    ))
}

/// What one automated trade may lose by `risk.per_trade_risk_pct`. A ticket shows it and is not
/// checked against it (30 §6).
pub fn budget_of_one_trade(risk_capital: Money, per_trade_risk_pct: Pct) -> Option<Money> {
    budget(risk_capital, risk_fraction(per_trade_risk_pct, None))
}

/// The most that a position may cost: `risk.max_position_cost_pct` of the risk capital.
pub(super) fn cost_bound(risk_capital: Money, percent: Pct) -> Option<Money> {
    let share = part(risk_capital, percent, HUNDRED_PERCENT)?;
    Some(Money::from_micros(share, risk_capital.currency()))
}

fn part(amount: Money, share: Pct, of: i128) -> Option<i128> {
    Some(amount.micros().checked_mul(share.micros().into())? / of)
}

/// What so many contracts cost when each fills at the limit: the whole premium, which is the most
/// that a long option can lose. A limit of zero or less is no limit.
pub fn cost(limit: Px, qty: u32, multiplier: Multiplier) -> Option<Money> {
    if limit.micros() <= 0 || multiplier.get() <= 0 {
        return None;
    }
    let of_one = i128::from(limit.micros()) * i128::from(multiplier.get());
    let micros = of_one.checked_mul(qty.into())?;
    Some(Money::from_micros(micros, CurrencyCode::Usd))
}

/// `loss_per_unit` of a long option that costs this much. A stop that is not between zero and the
/// whole premium limits nothing.
pub(super) fn loss_per_unit(cost_of_one: Money, hard_stop: Pct) -> Option<Money> {
    let stop = i128::from(hard_stop.micros());
    if stop <= 0 || stop >= WHOLE {
        return Some(cost_of_one);
    }
    let micros = up(cost_of_one.micros().checked_mul(stop)?, WHOLE)?;
    Some(Money::from_micros(micros, cost_of_one.currency()))
}

/// The smallest risk capital, to the cent, with which the settings in force would have given one
/// contract that also keeps the cost bound (30 §3). `None` when no capital does that, or none up
/// to the cap.
pub(super) fn smallest_capital(
    (cost_of_one, loss_per_unit): (Money, Money),
    risk_fraction: Pct,
    max_cost_percent: Pct,
    cap: Option<Money>,
) -> Option<Money> {
    let cents = up(loss_per_unit.micros(), CENT)?.checked_mul(CENT)?;
    let by_budget = up(cents.checked_mul(WHOLE)?, risk_fraction.micros().into())?;
    let cost = cost_of_one.micros();
    let by_cost = cost.checked_mul(HUNDRED_PERCENT)?;
    let by_cost = up(by_cost, max_cost_percent.micros().into())?;
    let micros = up(by_budget.max(by_cost), CENT)?.checked_mul(CENT)?;
    let capital = Money::from_micros(micros, cost_of_one.currency());

    // A stop can be so near that this capital already gives more contracts than may be paid for.
    let size = Size::of(capital, risk_fraction, loss_per_unit)?;
    let all = cost.checked_mul(size.qty.into())?;
    let is_enough = all <= cost_bound(capital, max_cost_percent)?.micros();
    let is_within = cap.is_none_or(|cap| micros <= cap.micros());
    (is_enough && is_within).then_some(capital)
}

/// Divides an amount that is not below zero, and takes a part of a unit as a whole one. `None`
/// for a divisor of zero or less.
fn up(amount: i128, divisor: i128) -> Option<i128> {
    if divisor <= 0 {
        return None;
    }
    Some(amount.checked_add(divisor - 1)? / divisor)
}

/// Whether the price of the order is more than one tick away from the one that the size was worked
/// out with, up or down (30 §3).
pub(super) fn has_moved(sized_at: Px, now: Px, ticks: &TickGrid) -> bool {
    let beside = |by: i64| sized_at.micros().checked_add(by).map(Px::from_micros);
    let above = beside(1).and_then(|it| ticks.up(it));
    let below = beside(-1).and_then(|it| ticks.down(it));
    above.is_some_and(|above| now > above) || below.is_some_and(|below| now < below)
}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::contract::TickTier;
    use proptest::prelude::*;
    use proptest::sample::select;

    fn usd(text: &str) -> Money {
        Money::parse(text, "USD").unwrap()
    }

    fn px(text: &str) -> Px {
        text.parse().unwrap()
    }

    fn pct(text: &str) -> Pct {
        text.parse().unwrap()
    }

    /// Of one contract of 100 shares.
    fn loss(limit: &str, hard_stop: &str) -> Money {
        let of_one = cost(px(limit), 1, Multiplier::new(100)).unwrap();
        loss_per_unit(of_one, pct(hard_stop)).unwrap()
    }

    /// The budget, and the quantity.
    fn sized(capital: &str, percent: &str, loss_per_unit: Money) -> (Money, u32) {
        let fraction = risk_fraction(pct(percent), None);
        let size = Size::of(usd(capital), fraction, loss_per_unit).unwrap();
        (size.budget, size.qty)
    }

    /// The worked example of 30 §3, and the first two rows of the second table of §3a.
    #[test]
    fn t_rsk_002_the_worked_examples_of_30() {
        let full = |limit| loss(limit, "1");
        assert_eq!(sized("5000", "1.0", full("4.00")), (usd("50"), 0));
        assert_eq!(sized("5000", "1.0", full("0.45")), (usd("50"), 1));
        assert_eq!(loss("1.20", "0.20"), usd("24"));
        assert_eq!(sized("5000", "1.0", loss("1.20", "0.20")), (usd("50"), 2));
        assert_eq!(sized("5000", "5.0", full("0.45")), (usd("250"), 5));
        assert_eq!(cost(px("1.20"), 2, Multiplier::new(100)), Some(usd("240")));
        assert_eq!(cost_bound(usd("5000"), pct("20")), Some(usd("1000")));
    }

    #[test]
    fn t_rsk_002_a_strategy_lowers_the_fraction_and_never_raises_it() {
        let of = |own: Option<&str>| risk_fraction(pct("1.0"), own.map(pct));
        assert_eq!(of(None), pct("0.01"));
        assert_eq!(of(Some("0.5")), pct("0.005"));
        assert_eq!(of(Some("1.0")), pct("0.01"));
        assert_eq!(of(Some("5.0")), pct("0.01"));
        // Down here too, and below zero nothing may be lost.
        assert_eq!(of(Some("0.000199")), pct("0.000001"));
        assert_eq!(of(Some("-1.0")), pct("0"));
    }

    #[test]
    fn t_rsk_002_the_risk_capital_is_the_equity_up_to_the_cap() {
        for (equity, cap, capital) in [
            ("5000", None, "5000"),
            ("5000", Some("5000.01"), "5000"),
            ("5000", Some("4999.99"), "4999.99"),
            ("-20", None, "0"),
            ("-20", Some("100"), "0"),
        ] {
            let capital = usd(capital);
            assert_eq!(risk_capital(usd(equity), cap.map(usd)), capital, "{equity}");
        }
    }

    #[test]
    fn t_rsk_003_the_budget_is_rounded_down_to_the_cent_and_a_loss_up() {
        assert_eq!(budget(usd("99.99"), pct("0.01")), Some(usd("0.99")));
        assert_eq!(budget(usd("0.01"), pct("0.05")), Some(usd("0")));
        assert_eq!(cost_bound(usd("0.01"), pct("0.5")), Some(usd("0.00005")));
        // A third of a dollar of loss is not a little less than that.
        let third = loss_per_unit(usd("1"), pct("0.333333")).unwrap();
        assert_eq!(third, usd("0.333333"));
        let of_a_cent = loss_per_unit(usd("0.01"), pct("0.333333")).unwrap();
        assert_eq!(of_a_cent, usd("0.003334"));
        // At exactly the budget one more fits, and a millionth above it none.
        assert_eq!(sized("5000", "1.0", usd("25")).1, 2);
        assert_eq!(sized("5000", "1.0", usd("25.000001")).1, 1);
    }

    #[test]
    fn a_stop_that_is_none_leaves_the_whole_premium_at_risk() {
        for stop in ["1", "1.000001", "0", "-0.2"] {
            assert_eq!(loss("1.20", stop), usd("120"), "{stop}");
        }
        assert_eq!(loss("1.20", "0.999999"), usd("119.99988"));
    }

    /// An amount is worked out in full or not at all.
    #[test]
    fn t_rsk_002_what_no_number_can_hold_is_no_amount() {
        let most = Money::from_micros(i128::MAX, CurrencyCode::Usd);
        let many = Multiplier::new(i64::MAX);
        let highest = Px::from_micros(i64::MAX);
        assert_eq!(cost(highest, u32::MAX, many), None);
        assert_eq!(budget(most, pct("0.01")), None);
        assert_eq!(cost_bound(most, pct("20")), None);
        assert_eq!(loss_per_unit(most, pct("0.2")), None);
        assert_eq!(Size::of(most, pct("0.01"), usd("1")), None);
        // More contracts than a number holds are the most that one holds.
        let size = Size::of(usd("90000000000000"), pct("0.01"), usd("0.01"));
        assert_eq!(size.unwrap().qty, u32::MAX);
        // Neither is a price or a multiplier of zero or less.
        let hundred = Multiplier::new(100);
        for (limit, multiplier) in [
            (px("0"), hundred),
            (px("-1"), hundred),
            (px("1"), Multiplier::new(0)),
            (px("1"), Multiplier::new(-100)),
        ] {
            assert_eq!(cost(limit, 1, multiplier), None, "{limit} {multiplier}");
        }
        assert_eq!(Size::of(usd("100"), pct("0.01"), usd("0")), None);
    }

    /// The smallest capital for one contract at this limit and stop.
    fn smallest(limit: &str, stop: &str, percent: &str, max_cost: &str) -> Option<Money> {
        let of_one = cost(px(limit), 1, Multiplier::new(100)).unwrap();
        let fraction = risk_fraction(pct(percent), None);
        let amounts = (of_one, loss(limit, stop));
        smallest_capital(amounts, fraction, pct(max_cost), None)
    }

    #[test]
    fn t_rsk_003_the_smallest_capital_for_one_contract() {
        // By the budget, and by the cost bound.
        assert_eq!(smallest("4.00", "1", "1.0", "20"), Some(usd("40000")));
        assert_eq!(smallest("1.20", "0.20", "5.0", "20"), Some(usd("600")));
        // The budget is in whole cents, so a loss of 24.005 needs one of 24.01.
        let amounts = (usd("120.025"), usd("24.005"));
        let of = |cap| smallest_capital(amounts, pct("0.01"), pct("20"), cap);
        assert_eq!(of(None), Some(usd("2401")));
        // A part of a micro-dollar above a whole cent makes it the next one.
        assert_eq!(smallest("0.09", "1", "2.9999", "100"), Some(usd("300.02")));
        assert_eq!(smallest("0.01", "1", "50", "33.333333"), Some(usd("3.01")));
        // The cap keeps a capital from ever being that large.
        assert_eq!(of(Some(usd("2401"))), Some(usd("2401")));
        assert_eq!(of(Some(usd("2400.99"))), None);
        // With 1200 for the cost of one, two may be lost and only one may be paid for.
        assert_eq!(smallest("1.20", "0.20", "5.0", "10"), None);
        // And without a share of the capital nothing is ever enough.
        assert_eq!(smallest("1.20", "0.20", "0", "20"), None);
        assert_eq!(smallest("1.20", "0.20", "5.0", "0"), None);
    }

    /// 0.05 below 3.00, and 0.10 from there on.
    fn ticks() -> TickGrid {
        let tier = |below: Option<&str>, tick| TickTier {
            below: below.map(px),
            tick: px(tick),
        };
        TickGrid::new(vec![tier(Some("3.00"), "0.05"), tier(None, "0.10")]).unwrap()
    }

    #[test]
    fn t_rsk_003_a_move_of_more_than_one_tick_is_one() {
        for (sized_at, unmoved, moved) in [
            ("1.20", ["1.15", "1.25"], ["1.10", "1.30"]),
            // The tick is the one of the side that the price moves to.
            ("3.00", ["2.95", "3.10"], ["2.90", "3.20"]),
            ("2.95", ["2.90", "3.00"], ["2.85", "3.10"]),
            ("4.00", ["3.90", "4.10"], ["3.80", "4.20"]),
        ] {
            let has_moved = |now: &str| has_moved(px(sized_at), px(now), &ticks());
            assert!(!has_moved(sized_at), "{sized_at}");
            assert_eq!(unmoved.map(has_moved), [false; 2], "{sized_at}");
            assert_eq!(moved.map(has_moved), [true; 2], "{sized_at}");
        }
        // Between two steps, for a price that is on none.
        assert!(has_moved(px("1.20"), px("1.250001"), &ticks()));
        assert!(has_moved(px("1.20"), px("1.149999"), &ticks()));
        // Below the lowest step there is only zero.
        assert!(!has_moved(px("0.05"), px("0"), &ticks()));
        assert!(has_moved(px("0.05"), px("0.15"), &ticks()));
    }

    /// From one cent to more than anybody has.
    fn capitals() -> impl Strategy<Value = Money> {
        let cents = prop_oneof![1..100_i64, 1..10_000_000_i64, 1..i64::MAX / 100];
        cents.prop_map(|cents| Money::from_micros(i128::from(cents) * CENT, CurrencyCode::Usd))
    }

    fn prices() -> impl Strategy<Value = Px> {
        prop_oneof![
            (1..2_000_i64).prop_map(|cents| cents * 10_000),
            1..50_000_000_i64,
            1..i64::MAX,
        ]
        .prop_map(Px::from_micros)
    }

    fn multipliers() -> impl Strategy<Value = Multiplier> {
        prop_oneof![3 => Just(100_i64), 1 => 1..100_000_i64].prop_map(Multiplier::new)
    }

    /// In percent, up to the most that 18 allows for a trade and for its cost, and beyond.
    fn percents() -> impl Strategy<Value = Pct> {
        let some = select(vec![100_000_i64, 1_000_000, 5_000_000, 20_000_000]);
        prop_oneof![some, 0..=100_000_000_i64].prop_map(Pct::from_micros)
    }

    fn stops() -> impl Strategy<Value = Pct> {
        prop_oneof![
            select(vec![200_000_i64, 600_000, 1_000_000]),
            1..=1_000_000_i64
        ]
        .prop_map(Pct::from_micros)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(4_000))]

        /// `qty × loss_per_unit ≤ risk_budget`, against the exact numbers and not against those
        /// that were rounded on the way.
        #[test]
        fn t_rsk_002_no_size_can_lose_more_than_the_budget(
            capital in capitals(),
            percent in percents(),
            own in proptest::option::of(percents()),
            (limit, multiplier) in (prices(), multipliers()),
            stop in stops(),
        ) {
            let of_one = cost(limit, 1, multiplier).unwrap();
            let loss = loss_per_unit(of_one, stop).unwrap();
            let fraction = risk_fraction(percent, own);
            let size = Size::of(capital, fraction, loss).unwrap();

            let most = own.map_or(percent, |own| own.min(percent));
            prop_assert!(i128::from(fraction.micros()) * 100 <= most.micros().into());
            // Loss and budget, both times a million times a hundred.
            let exact = i128::from(limit.micros()) * i128::from(multiplier.get());
            let exact = exact.checked_mul(i128::from(stop.micros()) * 100);
            let allowed = capital.micros().checked_mul(most.micros().into()).unwrap();
            if let Some(lost) = exact.and_then(|it| it.checked_mul(size.qty.into())) {
                prop_assert!(lost <= allowed, "{size:?}");
            } else {
                prop_assert_eq!(size.qty, 0);
            }
            prop_assert_eq!(size.budget.micros() % CENT, 0);
            // One contract more would be too many.
            let more = loss.micros() * (i128::from(size.qty) + 1);
            prop_assert!(size.qty == u32::MAX || more > size.budget.micros());
        }

        /// More capital never gives fewer contracts, and a wider stop never gives more.
        #[test]
        fn t_rsk_002_the_size_follows_the_capital_and_the_stop(
            (some, more) in (capitals(), capitals()),
            (near, far) in (stops(), stops()),
            limit in (1..2_000_i64).prop_map(|cents| Px::from_micros(cents * 10_000)),
        ) {
            let qty = |capital, stop| {
                let of_one = cost(limit, 1, Multiplier::new(100)).unwrap();
                let loss = loss_per_unit(of_one, stop).unwrap();
                Size::of(capital, Pct::from_micros(10_000), loss).unwrap().qty
            };
            let (some, more) = if some.micros() < more.micros() { (some, more) } else { (more, some) };
            prop_assert!(qty(some, near) <= qty(more, near));
            prop_assert!(qty(some, near.max(far)) <= qty(some, near.min(far)));
        }

        /// One cent less gives none, by the sizing itself.
        #[test]
        fn t_rsk_003_a_cent_below_the_smallest_capital_gives_no_contract(
            limit in (1..2_000_i64).prop_map(|cents| Px::from_micros(cents * 10_000)),
            stop in stops(),
            percent in (1..=5_000_000_i64).prop_map(Pct::from_micros),
            max_cost in (1..=100_000_000_i64).prop_map(Pct::from_micros),
        ) {
            let of_one = cost(limit, 1, Multiplier::new(100)).unwrap();
            let loss = loss_per_unit(of_one, stop).unwrap();
            let fraction = risk_fraction(percent, None);
            let gives = |capital: Money| {
                let qty = Size::of(capital, fraction, loss).unwrap().qty;
                let all = of_one.micros() * i128::from(qty);
                qty > 0 && all <= cost_bound(capital, max_cost).unwrap().micros()
            };
            let cent = usd("0.01");
            if let Some(capital) = smallest_capital((of_one, loss), fraction, max_cost, None) {
                prop_assert!(gives(capital));
                prop_assert!(!gives(capital.checked_sub(cent).unwrap()));
            } else if fraction.micros() > 0 {
                // No capital gives one: not the one that the cost needs, nor twice or ten times it.
                let needed = up(of_one.micros() * HUNDRED_PERCENT, max_cost.micros().into());
                for times in [1, 2, 10] {
                    let micros = needed.unwrap() * times;
                    prop_assert!(!gives(Money::from_micros(micros, CurrencyCode::Usd)));
                }
            }
        }
    }
}

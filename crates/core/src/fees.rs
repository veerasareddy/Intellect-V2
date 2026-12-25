//! What a broker takes for an execution (09 §2a): its fee table for one kind of option, and the one
//! calculation on it. The simulated broker charges by it (33 §2), and the ledger estimates a fee by
//! it that no report has named (09 §5). The amounts are in `content/fees/`.

use crate::enums::Side;
use crate::num::{CurrencyCode, Money, Multiplier, NumError, Px, Qty};
use std::error::Error;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rate {
    PerContract(Money),
    /// For each million of the money that the contracts were bought or sold for.
    PerMillion(Money),
}

/// What is taken at the premiums below a bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    /// `None`: at every premium.
    pub below: Option<Px>,
    pub rate: Rate,
}

/// One line of a fee table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Charge {
    side: Option<Side>,
    bands: Vec<Band>,
}

/// The fee table of one broker for one kind of option.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeeSchedule {
    pub commission: Charge,
    /// The least and the most that the commission of an order comes to, for each of its legs.
    pub least_per_order: Option<Money>,
    pub most_per_order: Option<Money>,
    /// An order that closes a position pays no commission.
    pub closing_is_free: bool,
    /// The fees of the exchange, the regulators and the clearing house.
    pub exchange: Vec<Charge>,
    /// For an exercise, an assignment or a settlement in cash, however many contracts it has. An
    /// option that expires without a value costs nothing.
    pub exercise: Money,
}

/// One execution, without the order it belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fill {
    pub qty: Qty,
    pub px: Px,
}

/// The two fees of an execution, as the ledger posts them (09 §2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fees {
    pub commission: Money,
    pub exchange: Money,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeeError {
    /// Some premium would have no amount, or two, or some amount no premium.
    Bands,
}

impl fmt::Display for FeeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "the bounds of the premiums do not rise from above zero to a last amount without a bound",
        )
    }
}

impl Error for FeeError {}

impl Charge {
    /// `side` is `None` for a line that counts for buys and for sells. Of the bands the first one
    /// counts whose bound lies above the premium.
    pub fn new(side: Option<Side>, bands: Vec<Band>) -> Result<Self, FeeError> {
        let rise = |pair: &[Band]| match pair {
            [lower, upper] => match (lower.below, upper.below) {
                (Some(lower), Some(upper)) => lower < upper,
                (lower, _) => lower.is_some(),
            },
            _ => false,
        };
        // A premium is never below zero, so a band up to there would count for none.
        let above_zero = |first: &Band| first.below.is_none_or(|below| below.micros() > 0);
        let starts = bands.first().is_some_and(above_zero);
        let ends = bands.last().is_some_and(|last| last.below.is_none());
        if starts && ends && bands.windows(2).all(rise) {
            Ok(Self { side, bands })
        } else {
            Err(FeeError::Bands)
        }
    }

    fn of(&self, side: Side, multiplier: Multiplier, fill: Fill) -> Result<Money, NumError> {
        let mut bands = self.bands.iter();
        let band = bands.find(|band| band.below.is_none_or(|below| fill.px < below));
        let (Some(band), true) = (band, self.side.is_none_or(|only| only == side)) else {
            return Ok(usd(0));
        };
        let times = |a: i128, b: i64| a.checked_mul(b.into()).ok_or(NumError::OutOfRange);
        match band.rate {
            Rate::PerContract(amount) => times(amount.micros(), fill.qty.get()).map(usd),
            Rate::PerMillion(amount) => {
                let contracts = times(fill.px.micros().into(), fill.qty.get())?;
                let value = times(contracts, multiplier.get())?;
                // A million in millionths. A part of a millionth counts as a whole one, so that no
                // fee is too low.
                let million = 1_000_000_000_000;
                let share = value.checked_mul(amount.micros());
                let share = share.and_then(|share| share.checked_add(million - 1));
                share
                    .map(|share| usd(share / million))
                    .ok_or(NumError::OutOfRange)
            }
        }
    }
}

impl FeeSchedule {
    /// The fees of the newest execution of an order, or of one leg of it, which comes after the
    /// `earlier` ones.
    ///
    /// The least and the most count once for the order. So an execution pays what the commission of
    /// the order grows by, and an order that fills in parts pays no more for it than one that fills
    /// at once.
    pub fn of_execution(
        &self,
        (side, closes): (Side, bool),
        multiplier: Multiplier,
        earlier: &[Fill],
        newest: Fill,
    ) -> Result<Fees, NumError> {
        let not_a_fill = |fill: &Fill| fill.qty.get() <= 0 || fill.px.micros() < 0;
        if earlier.iter().chain([&newest]).any(not_a_fill) {
            return Err(NumError::OutOfRange);
        }
        let mut exchange = usd(0);
        for charge in &self.exchange {
            exchange = exchange.checked_add(charge.of(side, multiplier, newest)?)?;
        }
        let mut commission = usd(0);
        if !(closes && self.closing_is_free) {
            let mut before = usd(0);
            for fill in earlier {
                before = before.checked_add(self.commission.of(side, multiplier, *fill)?)?;
            }
            let after = before.checked_add(self.commission.of(side, multiplier, newest)?)?;
            commission = self.of_order(after);
            if !earlier.is_empty() {
                commission = commission.checked_sub(self.of_order(before))?;
            }
        }
        Ok(Fees {
            commission,
            exchange,
        })
    }

    fn of_order(&self, commission: Money) -> Money {
        let least = self.least_per_order.map_or(0, Money::micros);
        let most = self.most_per_order.map_or(i128::MAX, Money::micros);
        usd(commission.micros().max(least).min(most))
    }
}

fn usd(micros: i128) -> Money {
    Money::from_micros(micros, CurrencyCode::Usd)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::Side::{Buy, Sell};

    fn money(text: &str) -> Money {
        Money::parse(text, "USD").unwrap()
    }

    fn band(below: Option<&str>, amount: &str) -> Band {
        Band {
            below: below.map(|below| below.parse().unwrap()),
            rate: Rate::PerContract(money(amount)),
        }
    }

    fn charge(side: Option<Side>, bands: &[Band]) -> Charge {
        Charge::new(side, bands.to_vec()).unwrap()
    }

    /// The fee fixture of 09 §7.
    fn plain() -> FeeSchedule {
        FeeSchedule {
            commission: charge(None, &[band(None, "0.65")]),
            least_per_order: None,
            most_per_order: None,
            closing_is_free: false,
            exchange: vec![charge(None, &[band(None, "0.30")])],
            exercise: money("0"),
        }
    }

    fn for_sales() -> Charge {
        let rate = Rate::PerMillion(money("20.60"));
        charge(Some(Sell), &[Band { below: None, rate }])
    }

    fn fill(qty: i64, px: &str) -> Fill {
        Fill {
            qty: Qty::new(qty),
            px: px.parse().unwrap(),
        }
    }

    /// The fees of the last of these fills of one order.
    fn last(fees: &FeeSchedule, order: (Side, bool), fills: &[Fill]) -> Result<Fees, NumError> {
        let (newest, earlier) = fills.split_last().unwrap();
        fees.of_execution(order, Multiplier::new(100), earlier, *newest)
    }

    fn both(commission: &str, exchange: &str) -> Result<Fees, NumError> {
        Ok(Fees {
            commission: money(commission),
            exchange: money(exchange),
        })
    }

    #[test]
    fn the_fees_of_the_worked_example_of_09() {
        // E1 and E4 of T-ACC-010.
        let entry = last(&plain(), (Buy, false), &[fill(200, "4.00")]);
        assert_eq!(entry, both("130", "60"));
        let exit = last(&plain(), (Sell, true), &[fill(300, "4.20")]);
        assert_eq!(exit, both("195", "90"));
    }

    #[test]
    fn every_premium_has_one_amount_on_the_side_of_the_line() {
        let bands = [
            band(Some("0.05"), "0.25"),
            band(Some("0.10"), "0.50"),
            band(None, "0.70"),
        ];
        let fees = FeeSchedule {
            commission: charge(None, &bands),
            exchange: vec![
                charge(Some(Sell), &[band(None, "0.00329")]),
                charge(None, &[band(None, "0.025")]),
            ],
            ..plain()
        };
        for (px, commission) in [
            ("0", "0.25"),
            ("0.04", "0.25"),
            ("0.05", "0.50"),
            ("0.09", "0.50"),
            ("0.10", "0.70"),
        ] {
            let of = |side| last(&fees, (side, false), &[fill(1, px)]);
            assert_eq!(of(Buy), both(commission, "0.025"), "{px}");
            assert_eq!(of(Sell), both(commission, "0.02829"), "{px}");
        }
        let [low, middle, end] = bands;
        for wrong in [
            // No premium lies below zero.
            &[band(Some("0"), "0.25"), end][..],
            &[band(Some("-1"), "0.25"), low, end],
            &[],
            &[low],
            &[middle, low, end],
            &[low, low, end],
            &[end, end],
        ] {
            assert_eq!(Charge::new(None, wrong.to_vec()), Err(FeeError::Bands));
        }
    }

    #[test]
    fn a_share_of_the_value_is_rounded_up() {
        let fees = FeeSchedule {
            exchange: vec![for_sales()],
            ..plain()
        };
        // 10,000 contracts at 1.00 are sold for a million. 0.0000206 is no whole millionth.
        for (qty, px, commission, exchange) in [
            (10_000, "1.00", "6500", "20.60"),
            (1, "1.00", "0.65", "0.00206"),
            (1, "0.01", "0.65", "0.000021"),
            (1, "0", "0.65", "0"),
        ] {
            let of = |side| last(&fees, (side, false), &[fill(qty, px)]);
            assert_eq!(of(Sell), both(commission, exchange));
            assert_eq!(of(Buy), both(commission, "0"));
        }
        // The value grows with the multiplier of the contract: here they bring 100,000.
        let sold = fill(10_000, "1.00");
        let small = fees.of_execution((Sell, false), Multiplier::new(10), &[], sold);
        assert_eq!(small, both("6500", "2.06"));
    }

    #[test]
    fn each_execution_counts_at_its_own_premium() {
        let bands = [band(Some("0.05"), "0.25"), band(None, "0.70")];
        let fees = FeeSchedule {
            commission: charge(None, &bands),
            least_per_order: Some(money("1.00")),
            ..plain()
        };
        // 0.50 and 0.70 are 1.20 for the order, and the first of them has paid 1.00 already.
        let (cheap, dear) = (fill(2, "0.04"), fill(1, "0.20"));
        for (order, exchange) in [([cheap, dear], "0.30"), ([dear, cheap], "0.60")] {
            assert_eq!(last(&fees, (Buy, false), &order), both("0.20", exchange));
        }
    }

    #[test]
    fn the_least_and_the_most_count_once_for_an_order() {
        let least = FeeSchedule {
            least_per_order: Some(money("1.00")),
            ..plain()
        };
        let most = FeeSchedule {
            most_per_order: Some(money("10.00")),
            ..plain()
        };
        let (one, many) = (fill(1, "1.00"), fill(15, "1.00"));
        for (fees, fills, commission, exchange) in [
            // 0.65, 1.30 and 1.95 for one, two and three contracts, but never less than 1.00.
            (&least, &[one][..], "1.00", "0.30"),
            (&least, &[one, one], "0.30", "0.30"),
            (&least, &[one, one, one], "0.65", "0.30"),
            // 9.75, then 10.40, which is cut to 10.00, and then nothing more.
            (&most, &[many], "9.75", "4.50"),
            (&most, &[many, one], "0.25", "0.30"),
            (&most, &[many, one, one], "0", "0.30"),
        ] {
            assert_eq!(last(fees, (Buy, false), fills), both(commission, exchange));
        }
    }

    #[test]
    fn a_closing_order_is_free_only_where_the_table_says_so() {
        let free = FeeSchedule {
            least_per_order: Some(money("1.00")),
            closing_is_free: true,
            ..plain()
        };
        let order = [fill(2, "1.00")];
        assert_eq!(last(&free, (Sell, true), &order), both("0", "0.60"));
        // A sell that opens is not a closing one.
        assert_eq!(last(&free, (Sell, false), &order), both("1.30", "0.60"));
        assert_eq!(last(&plain(), (Sell, true), &order), both("1.30", "0.60"));
    }

    #[test]
    fn what_is_no_execution_or_fits_no_number_is_an_error() {
        let fees = FeeSchedule {
            exchange: vec![for_sales()],
            ..plain()
        };
        let good = fill(1, "1.00");
        let all = Fill {
            qty: Qty::new(i64::MAX),
            px: Px::from_micros(i64::MAX),
        };
        for wrong in [fill(0, "1.00"), fill(-1, "1.00"), fill(1, "-0.01"), all] {
            let refused = Err(NumError::OutOfRange);
            assert_eq!(last(&fees, (Sell, false), &[wrong]), refused);
        }
        let refused = Err(NumError::OutOfRange);
        assert_eq!(
            last(&fees, (Sell, false), &[fill(0, "1.00"), good]),
            refused
        );
    }
}

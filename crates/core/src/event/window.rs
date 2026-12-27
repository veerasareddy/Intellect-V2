//! The bars that the study of a trade needs, so that they outlive `market.db` (10 §3c).

use crate::enums::BarOrigin;
use crate::id::TradeId;
use crate::market_types::Bar;
use crate::num::{Px, Qty};
use crate::time::TsNs;
use serde::{Deserialize, Serialize};

/// Journaled once, when the trade is CLOSED_FINAL and the bars after its last fill are there, or the
/// session is over (ADR-0057). The time is that of the record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradeWindowCaptured {
    pub trade_id: TradeId,
    /// Of the instrument, in 15 minutes.
    pub instrument_bars: StudyBars,
    /// Of the option, in 2 minutes.
    pub option_bars: StudyBars,
}

/// Raw bars in little room. Nothing is rounded: they come back exactly as they were.
///
/// All times are whole multiples of one step, and all prices of one unit. Each bar holds what
/// differs from the bar before it, so the journal needs a byte or two for a number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudyBars {
    step_ns: i64,
    unit_micros: i64,
    bars: Vec<StudyBar>,
}

/// The time in steps after the bar before, the open in units above its close, and the other prices
/// above the open. The first bar counts from zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct StudyBar {
    ts: i64,
    open: i64,
    high: i64,
    low: i64,
    close: i64,
    volume: Option<Qty>,
    origin: BarOrigin,
    partial: bool,
}

impl StudyBars {
    // The calculations wrap: what one direction takes over the edge, the other brings back.
    pub fn of(bars: &[Bar]) -> Self {
        let prices = |bar: &Bar| [bar.open, bar.high, bar.low, bar.close].map(Px::micros);
        let step_ns = divisor(bars.iter().map(|bar| bar.ts.0));
        let unit_micros = divisor(bars.iter().flat_map(prices));
        let (mut ts, mut last) = (0_i64, 0_i64);
        let bars = bars.iter().map(|bar| {
            let steps = bar.ts.0.wrapping_div(step_ns);
            let [open, high, low, close] = prices(bar).map(|price| price.wrapping_div(unit_micros));
            let packed = StudyBar {
                ts: steps.wrapping_sub(ts),
                open: open.wrapping_sub(last),
                high: high.wrapping_sub(open),
                low: low.wrapping_sub(open),
                close: close.wrapping_sub(open),
                volume: bar.volume,
                origin: bar.origin,
                partial: bar.partial,
            };
            (ts, last) = (steps, close);
            packed
        });
        Self {
            step_ns,
            unit_micros,
            bars: bars.collect(),
        }
    }

    pub fn bars(&self) -> Vec<Bar> {
        let px = |units: i64| Px::from_micros(units.wrapping_mul(self.unit_micros));
        let (mut ts, mut last) = (0_i64, 0_i64);
        let bars = self.bars.iter().map(|bar| {
            ts = ts.wrapping_add(bar.ts);
            let open = last.wrapping_add(bar.open);
            last = open.wrapping_add(bar.close);
            Bar {
                ts: TsNs(ts.wrapping_mul(self.step_ns)),
                open: px(open),
                high: px(open.wrapping_add(bar.high)),
                low: px(open.wrapping_add(bar.low)),
                close: px(last),
                volume: bar.volume,
                origin: bar.origin,
                partial: bar.partial,
            }
        });
        bars.collect()
    }
}

/// The largest number that divides all of them, and 1 when there is none but zero.
fn divisor(numbers: impl Iterator<Item = i64>) -> i64 {
    let common = numbers.fold(0, |mut a: i64, mut b| {
        while b != 0 {
            (a, b) = (b, a.wrapping_rem(b));
        }
        a
    });
    if common == 0 { 1 } else { common }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::event::Event;
    use crate::event::samples::{px, trade_id};
    use proptest::collection::vec;
    use proptest::prelude::*;

    /// 2026-11-12 09:30 in New York.
    const OPEN: i64 = 1_794_493_800_000_000_000;
    const MINUTE: i64 = 60_000_000_000;

    fn bar(minute: i64, [open, high, low, close]: [i64; 4], volume: Option<i64>) -> Bar {
        Bar {
            ts: TsNs(OPEN + minute * MINUTE),
            open: px(open),
            high: px(high),
            low: px(low),
            close: px(close),
            volume: volume.map(Qty::new),
            origin: BarOrigin::Live,
            partial: false,
        }
    }

    pub fn samples() -> Vec<(Event, &'static str)> {
        let last = Bar {
            origin: BarOrigin::VendorHist,
            partial: true,
            ..bar(4, [410, 430, 405, 420], Some(1_200))
        };
        let captured = TradeWindowCaptured {
            trade_id: trade_id(),
            instrument_bars: StudyBars::of(&[bar(0, [590_000, 590_250, 589_975, 590_125], None)]),
            option_bars: StudyBars::of(&[bar(0, [400, 420, 395, 415], Some(70)), last]),
        };
        vec![(
            Event::TradeWindowCaptured(captured),
            "019b76daa87b7f5a875ca9ea93f1ed0180c0a0cacfa6a9e731a0c21e0102e0f00214010a00000080c0f5\
             88fe06a08d060286baa10ea001080106018c010000040108010401e0120101",
        )]
    }

    #[test]
    fn t_study_001_the_bars_come_back_exactly_as_they_were() {
        let bars = [
            bar(0, [400, 420, 395, 415], Some(70)),
            // Half a step of the option, over a gap, and without a trade.
            Bar {
                close: Px::from_micros(4_125_000),
                origin: BarOrigin::Snapshot,
                partial: true,
                ..bar(38, [410, 430, 405, 420], Some(0))
            },
            bar(40, [1, 1, 0, 0], None),
        ];
        assert_eq!(StudyBars::of(&bars).bars(), bars);
        assert_eq!(StudyBars::of(&[]).bars(), []);
    }

    /// 10 §3c expects 1 to 3 KB for a trade.
    #[test]
    fn a_study_of_a_whole_day_stays_small() {
        let wave = |at: i64| (at * 37 % 61) - 30;
        let option = (0..195).map(|at| {
            let open = 400 + 5 * wave(at);
            let prices = [open, open + 35, open - 40, open + 5 * (wave(at + 1) / 3)];
            bar(2 * at, prices, Some(900 + 20 * wave(at)))
        });
        let instrument = (0..48).map(|at| {
            let open = 590_000 + 40 * wave(at);
            bar(15 * at, [open, open + 900, open - 1_100, open + 333], None)
        });
        let (option, instrument): (Vec<_>, Vec<_>) = (option.collect(), instrument.collect());
        let size = |bars: &[Bar]| {
            let bytes = postcard::to_allocvec(&StudyBars::of(bars)).unwrap();
            bytes.len()
        };
        let sizes = (size(&option), size(&instrument));
        assert!(sizes.0 + sizes.1 < 3_000, "{sizes:?}");
    }

    fn any_bar() -> impl Strategy<Value = Bar> {
        let number = prop_oneof![-3_i64..4, any::<i64>()];
        let origin = prop_oneof![
            Just(BarOrigin::Live),
            Just(BarOrigin::VendorHist),
            Just(BarOrigin::Snapshot)
        ];
        let volume = proptest::option::of(any::<i64>());
        (vec(number, 5), volume, origin, any::<bool>()).prop_map(
            |(numbers, volume, origin, partial)| Bar {
                ts: TsNs(numbers[0]),
                open: Px::from_micros(numbers[1]),
                high: Px::from_micros(numbers[2]),
                low: Px::from_micros(numbers[3]),
                close: Px::from_micros(numbers[4]),
                volume: volume.map(Qty::new),
                origin,
                partial,
            },
        )
    }

    proptest! {
        /// Also at the ends of the numbers, where a difference has no room.
        #[test]
        fn any_bars_survive_the_journal(bars in vec(any_bar(), 0..6)) {
            let bytes = postcard::to_allocvec(&StudyBars::of(&bars)).unwrap();
            let read: StudyBars = postcard::from_bytes(&bytes).unwrap();
            prop_assert_eq!(read.bars(), bars);
        }
    }
}

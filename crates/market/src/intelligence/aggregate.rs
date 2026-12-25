//! Veera Moxy of the summed bars of the calls, and of the puts, between Δ10 and Δ70 (11 §6b).

use super::chain::{Chain, Listed};
use super::{Known, Lean, Unknown, Watched};
use crate::indicators::{Indicators, MoxyState};
use intellect_core::market_types::{Bar, HistoryState, Indicator};
use intellect_core::num::{NumError, Reading};
use intellect_core::rule::TimeFrame;
use intellect_core::time::TsNs;
use std::sync::Arc;

pub(super) const STRIKES_NEEDED: usize = 4;
/// The momentum begins with the 26th bar and its signal with the 34th. ACCEL compares with the bar
/// before.
pub const BARS_NEEDED: usize = 35;
const TWO_MINUTES: i64 = 120_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoxyPoint {
    /// When the bar begins.
    pub start: TsNs,
    pub momentum: Reading,
    pub signal: Reading,
    pub histogram: Reading,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AggregateSide {
    /// Of the bars of today, the oldest first.
    pub points: Vec<MoxyPoint>,
    /// At the bar of the bucket that ended last.
    pub state: MoxyState,
    pub strikes: usize,
    /// Those that are not read: a strike of the band without a complete history, and one without a
    /// delta.
    pub left_out: usize,
}

#[derive(Debug)]
pub struct Aggregate {
    pub calls: Known<AggregateSide>,
    pub puts: Known<AggregateSide>,
    pub lean: Known<Lean>,
}

impl Aggregate {
    pub(super) fn of(watched: &Watched, chain: Known<&Chain>) -> Self {
        let calls = chain.and_then(|chain| side(watched, chain.open, &chain.calls));
        let puts = chain.and_then(|chain| side(watched, chain.open, &chain.puts));
        let bull = |side: &Known<AggregateSide>| match side {
            Ok(side) => Ok(side.state.bull),
            Err(unknown) => Err(*unknown),
        };
        let lean = bull(&calls).and_then(|calls| Ok(lean(calls, bull(&puts)?)));
        Self { calls, puts, lean }
    }
}

/// Both up or both down say that something moves, and not where to.
pub(super) fn lean(calls_up: bool, puts_up: bool) -> Lean {
    match (calls_up, puts_up) {
        (true, false) => Lean::Bull,
        (false, true) => Lean::Bear,
        _ => Lean::Neutral,
    }
}

fn side(watched: &Watched, open: TsNs, options: &[Listed]) -> Known<AggregateSide> {
    // One without a delta may be in the band, so it is left out and counted too (ADR-0052).
    let of = options.iter().filter(|it| it.in_band() != Some(false));
    let of = of.count();
    if of == 0 {
        return Err(Unknown::NoneInTheBand);
    }
    let read = options.iter().filter(|it| it.in_band() == Some(true));
    let read = read.map(|it| it.option);
    let read = read.filter(|it| it.history == HistoryState::Complete);
    let read: Vec<_> = read.map(|it| it.bars).collect();
    let strikes = read.len();
    if strikes < STRIKES_NEEDED {
        return Err(Unknown::Warming { ready: strikes, of });
    }
    let bars = summed(&read, open, watched.now)?;
    if bars.len() < BARS_NEEDED {
        return Err(Unknown::FewBars { have: bars.len() });
    }
    let points = points(watched, &bars)?;
    let [Some(last), Some(before), ..] = points[..] else {
        return Err(Unknown::NothingToCompare);
    };
    let state = MoxyState::of(last.momentum, last.signal, last.histogram, before.histogram);
    Ok(AggregateSide {
        points: points.into_iter().rev().flatten().collect(),
        state,
        strikes,
        left_out: of - strikes,
    })
}

/// The bars of all strikes added up, one for each bucket of today that has ended. They begin where
/// every strike has had one: the sum of some of them would be a jump that no option made.
fn summed(strikes: &[&[Bar]], open: TsNs, now: TsNs) -> Known<Vec<Bar>> {
    let add = |sum: Bar, bar: Bar| {
        Ok::<_, NumError>(Bar {
            open: sum.open.checked_add(bar.open)?,
            high: sum.high.checked_add(bar.high)?,
            low: sum.low.checked_add(bar.low)?,
            close: sum.close.checked_add(bar.close)?,
            volume: None,
            ..sum
        })
    };
    let mut sums = Vec::new();
    for bucket in 0..(now.0 - open.0) / TWO_MINUTES {
        let start = TsNs(open.0 + bucket * TWO_MINUTES);
        let own = strikes.iter().map(|bars| standing(bars, open, start));
        if let Some(own) = own.collect::<Option<Vec<_>>>()
            && let Some((first, others)) = own.split_first()
        {
            sums.push(others.iter().copied().try_fold(*first, add)?);
        }
    }
    Ok(sums)
}

/// The bar of a strike that begins at `start`. Without one its mark did not change, so it goes on
/// with its last close of today (ADR-0052). One of the day before says nothing of today.
fn standing(bars: &[Bar], open: TsNs, start: TsNs) -> Option<Bar> {
    let come = bars.partition_point(|bar| bar.ts.0 <= start.0);
    let last = *bars.get(come.checked_sub(1)?)?;
    if last.ts == start {
        return Some(last);
    }
    let quiet = Bar {
        ts: start,
        open: last.close,
        high: last.close,
        low: last.close,
        ..last
    };
    (open.0 <= last.ts.0).then_some(quiet)
}

/// What the one library says of each bar, the newest first. `None`: nothing moved, so there is no
/// momentum.
fn points(watched: &Watched, bars: &[Bar]) -> Known<Vec<Option<MoxyPoint>>> {
    let wanted = [
        Indicator::MoxyMomentum,
        Indicator::MoxySignal,
        Indicator::MoxyHistogram,
    ];
    let library = Indicators::new(
        Arc::clone(watched.registry),
        watched.instrument(),
        TimeFrame::Min2,
        &wanted,
        bars.len(),
    );
    let mut library = library.map_err(|_| Unknown::OutOfRange)?;
    if !library.follow(bars, bars).is_empty() {
        return Err(Unknown::OutOfRange);
    }
    let lines = library.lines();
    let [momentum, signal, histogram] = &lines[..] else {
        return Err(Unknown::OutOfRange);
    };
    let values = momentum
        .values
        .iter()
        .zip(&signal.values)
        .zip(&histogram.values);
    let points = bars.iter().rev().zip(values);
    let points = points.map(|(bar, ((momentum, signal), histogram))| {
        Some(MoxyPoint {
            start: bar.ts,
            momentum: (*momentum)?,
            signal: (*signal)?,
            histogram: (*histogram)?,
        })
    });
    Ok(points.collect())
}

//! The completed bars of an instrument or a contract with the lines that a chart draws: the answer
//! `market.bars` and the topic `bars` (19 §4, §5).

#[cfg(test)]
pub(super) mod tests;

use super::books::{Books, OF_OPTIONS};
use super::topics::state_words;
use api::envelope::Refusal;
use api::types::market::{ChartBar, ChartBars, HeikinAshi, MoxyPoint};
use api::types::text::{Text, Word};
use intellect_core::calendar::Session;
use intellect_core::market_types::{Bar, Indicator, SeriesKey};
use intellect_core::num::Reading;
use intellect_core::rule::TimeFrame;
use intellect_core::scope::InstrumentId;
use intellect_core::time::TsNs;
use market::indicators::{Indicators, MoxyState, heikin_ashi_range};
use market::registry::Registry;
use std::array;
use std::num::NonZeroU32;
use std::sync::Arc;

/// How many bars the topic begins with: a regular session has 390 on the shortest time frame. A
/// page asks `market.bars` for more.
const NEWEST: usize = 400;

const LINES: [Indicator; 12] = [
    Indicator::Ema { length: 8 },
    Indicator::Ema { length: 21 },
    Indicator::Ema { length: 50 },
    Indicator::Ema { length: 100 },
    Indicator::Sma { length: 18 },
    Indicator::Hma { length: 21 },
    Indicator::Vwap,
    Indicator::HeikinAshiOpen,
    Indicator::HeikinAshiClose,
    Indicator::MoxyMomentum,
    Indicator::MoxySignal,
    Indicator::MoxyHistogram,
];

/// When the hours of the current session begin in which a series has bars. `None`: the calendar
/// does not know it.
pub(super) fn opens(registry: &Registry, key: &SeriesKey, now: TsNs) -> Option<TsNs> {
    let instrument = match key {
        SeriesKey::Instrument(instrument) => *instrument,
        SeriesKey::Contract(contract) => contract.underlying().into(),
    };
    let session = registry.session(instrument, now).ok()?;
    Some(first_bar(session, key))
}

/// An option has no bars of the extended hours.
fn first_bar(session: &Session, key: &SeriesKey) -> TsNs {
    let extended = session.extended;
    let extended = extended.filter(|_| matches!(key, SeriesKey::Instrument(_)));
    extended.unwrap_or(session.regular).open
}

pub(super) struct Chart {
    registry: Arc<Registry>,
    key: SeriesKey,
    time_frame: TimeFrame,
    /// Every bar that is held, the oldest first. The lines need them all, also when fewer are
    /// shown.
    points: Vec<Point>,
}

/// A bar with its value on each of `LINES`.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Point {
    bar: Bar,
    lines: [Option<Reading>; LINES.len()],
}

impl Point {
    fn momentum(&self) -> Option<[Reading; 3]> {
        let [.., momentum, signal, histogram] = self.lines;
        Some([momentum?, signal?, histogram?])
    }
}

impl Chart {
    /// Refuses a time frame on which options have no bars, and a contract that nobody watches
    /// although the list of the provider is there. Where nothing is known there are no bars.
    pub(super) fn of(
        registry: &Arc<Registry>,
        books: Option<&Books>,
        key: SeriesKey,
        time_frame: TimeFrame,
    ) -> Result<Self, Refusal> {
        if let SeriesKey::Contract(contract) = &key {
            if !OF_OPTIONS.contains(&time_frame) {
                let problem = "an option has bars of 2, 5 and 15 minutes";
                return Err(Refusal::invalid_shape("tf", problem));
            }
            let has_list = |books: &&Books| books.has_list(contract.underlying());
            if books
                .filter(has_list)
                .is_some_and(|it| !it.watches(contract))
            {
                return Err(Refusal::unknown_id("contract", contract.to_string()));
            }
        }
        let mut chart = Self {
            registry: Arc::clone(registry),
            key,
            time_frame,
            points: Vec::new(),
        };
        chart.points = chart.drawn(chart.held(books));
        Ok(chart)
    }

    /// The lines over these bars and over nothing before them, so the same bars always give the same
    /// chart (10 §3c).
    pub(super) fn over(
        registry: &Arc<Registry>,
        key: SeriesKey,
        time_frame: TimeFrame,
        bars: &[Bar],
    ) -> ChartBars {
        let mut chart = Self {
            registry: Arc::clone(registry),
            key,
            time_frame,
            points: Vec::new(),
        };
        chart.points = chart.drawn(bars);
        chart.with(chart.points.iter())
    }

    /// The same as the books say it now, or `None` when they say nothing else.
    pub(super) fn again(&self, books: Option<&Books>) -> Option<Self> {
        let held = self.held(books);
        if held.iter().eq(self.points.iter().map(|point| &point.bar)) {
            return None;
        }
        Some(Self {
            registry: Arc::clone(&self.registry),
            key: self.key.clone(),
            time_frame: self.time_frame,
            points: self.drawn(held),
        })
    }

    fn held<'a>(&self, books: Option<&'a Books>) -> &'a [Bar] {
        let Some(books) = books else { return &[] };
        let series = books.series(self.key.clone(), self.time_frame);
        books.bars.bars(&series)
    }

    fn drawn(&self, bars: &[Bar]) -> Vec<Point> {
        let (registry, keep) = (Arc::clone(&self.registry), bars.len());
        let lines = Indicators::new(registry, self.instrument(), self.time_frame, &LINES, keep);
        let mut lines = match lines {
            Ok(lines) => lines,
            Err(error) => {
                tracing::error!("no lines on the chart of {}: {error}", self.key);
                return Vec::new();
            }
        };
        for indicator in lines.follow(bars, &[]) {
            tracing::error!("{indicator:?} of {} does not fit its number", self.key);
        }
        let lines = lines.lines();
        // The newest value of a line comes first.
        let points = bars.iter().rev().enumerate().map(|(back, bar)| Point {
            bar: *bar,
            lines: array::from_fn(|line| *lines.get(line)?.values.get(back)?),
        });
        let mut points: Vec<_> = points.collect();
        points.reverse();
        points
    }

    fn instrument(&self) -> InstrumentId {
        match &self.key {
            SeriesKey::Instrument(instrument) => *instrument,
            SeriesKey::Contract(contract) => contract.underlying().into(),
        }
    }

    fn is_instrument(&self) -> bool {
        matches!(self.key, SeriesKey::Instrument(_))
    }

    /// The bars of so many sessions, the last of them the newest that has begun.
    pub(super) fn sessions(&self, sessions: NonZeroU32, now: TsNs) -> ChartBars {
        let all = self.registry.sessions(self.instrument()).rev();
        let opens = all.map(|session| first_bar(session, &self.key));
        let begun = opens.skip_while(|open| now.0 < open.0);
        let before = usize::try_from(sessions.get() - 1).unwrap_or(usize::MAX);
        let from = begun.skip(before).map(|open| open.0).next();
        let from = from.unwrap_or(i64::MIN);
        self.with(self.points.iter().filter(|point| from <= point.bar.ts.0))
    }

    pub(super) fn newest(&self) -> ChartBars {
        self.with(self.points.iter().rev().take(NEWEST).rev())
    }

    /// Of the newest bars those that `before` showed otherwise or not at all.
    pub(super) fn since(&self, before: &Self) -> ChartBars {
        let is_new = |point: &&Point| {
            let shown = &before.points;
            let at = shown.binary_search_by_key(&point.bar.ts.0, |it| it.bar.ts.0);
            at.ok().and_then(|at| shown.get(at)) != Some(*point)
        };
        let newest = self.points.iter().rev().take(NEWEST).rev();
        self.with(newest.filter(is_new))
    }

    /// Whether bars that `before` had are gone. The oldest ones go first, at a new session (11 §4).
    pub(super) fn has_lost_bars_of(&self, before: &Self) -> bool {
        let oldest = |chart: &Self| chart.points.first().map(|point| point.bar.ts.0);
        let now = oldest(self);
        oldest(before).is_some_and(|before| now.is_none_or(|now| before < now))
    }

    fn with<'a>(&self, points: impl Iterator<Item = &'a Point>) -> ChartBars {
        let points: Vec<_> = points.collect();
        let line = |at: usize| {
            let values = points.iter().map(|point| *point.lines.get(at)?);
            values.map(|value| value.map(Text)).collect::<Vec<_>>()
        };
        let [ema_8, ema_21, ema_50, ema_100, sma_18, hma_21, vwap] = array::from_fn(line);
        let has_volume = self.points.iter().any(|point| point.bar.volume.is_some());
        ChartBars {
            symbol: Text(self.instrument()),
            contract_id: match &self.key {
                SeriesKey::Instrument(_) => None,
                SeriesKey::Contract(contract) => Some(Text(contract.clone())),
            },
            tf: Word(self.time_frame),
            bars: points.iter().map(|point| self.bar(&point.bar)).collect(),
            origins: points.iter().map(|point| Word(point.bar.origin)).collect(),
            heikin_ashi: points.iter().filter_map(|it| candle(it)).collect(),
            ema_8,
            ema_21,
            ema_50,
            ema_100,
            sma_18,
            hma_21,
            vwap: (self.is_instrument() && has_volume).then_some(vwap),
            moxy: points.iter().map(|point| moxy_point(point)).collect(),
            moxy_state: self.state().map(state_words),
        }
    }

    fn bar(&self, bar: &Bar) -> ChartBar {
        ChartBar {
            start: self.registry.local_time(self.instrument(), bar.ts),
            open: Text(bar.open),
            high: Text(bar.high),
            low: Text(bar.low),
            close: Text(bar.close),
        }
    }

    fn state(&self) -> Option<MoxyState> {
        let mut newest = self.points.iter().rev().map(Point::momentum);
        let [momentum, signal, histogram] = newest.next()??;
        let [.., before] = newest.next()??;
        Some(MoxyState::of(momentum, signal, histogram, before))
    }
}

/// A chart has one for each bar: they begin with the first one, and the mean of prices is a price.
fn candle(point: &Point) -> Option<HeikinAshi> {
    let [.., open, close, _, _, _] = point.lines;
    let (open, close) = (open?, close?);
    let (high, low) = heikin_ashi_range(&point.bar, open, close);
    Some(HeikinAshi {
        open: Text(open),
        high: Text(high),
        low: Text(low),
        close: Text(close),
    })
}

fn moxy_point(point: &Point) -> Option<MoxyPoint> {
    let [momentum, signal, histogram] = point.momentum()?;
    Some(MoxyPoint {
        momentum: Text(momentum),
        signal: Text(signal),
        histogram: Text(histogram),
    })
}

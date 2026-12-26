//! The charts that the plan in force reads, each kept ready at its depth (12 §9.5).

#[cfg(test)]
mod tests;

use intellect_core::config::LANE_VOG_MIN_BARS;
use intellect_core::market_types::{Bar, BarSeries, Chart, Indicator, SeriesKey};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::UnderlyingId;
use intellect_core::time::TsNs;
use market::indicators::Indicators;
use market::registry::Registry;
use std::collections::HashMap;
use std::sync::Arc;
use trading::signal::plan::{Plan, Subscription};

/// The lines of a strike on two minutes that a Decision records, whatever the plan reads (10 §2).
const RECORDED: [Indicator; 9] = [
    Indicator::Ema { length: 8 },
    Indicator::Ema { length: 21 },
    Indicator::Ema { length: 50 },
    Indicator::Sma { length: 18 },
    Indicator::HeikinAshiOpen,
    Indicator::HeikinAshiClose,
    Indicator::MoxyMomentum,
    Indicator::MoxySignal,
    Indicator::MoxyHistogram,
];

/// On so many Heikin-Ashi bars at least. 10 §2 gives no number, and the Decision says of how many.
const CANDLES: usize = 6;

/// What the plan needs of the market.
pub(super) struct Needs {
    /// How many of the newest bars of a chart, and which lines on them.
    charts: HashMap<(Subscription, TimeFrame), (usize, Vec<Indicator>)>,
    /// So many bars of two minutes make the history of a strike complete: the smallest
    /// `vog.min_bars` of the strategies whose "Confirm" is on. Where it is off nothing reads the
    /// number, so it cannot lower what the others need. "Confirm" of each counts its own.
    pub(super) min_bars: u32,
}

impl Needs {
    pub(super) fn of(plan: &Plan) -> Self {
        let confirms = plan.strategies().iter().map(|it| &it.confirm);
        // One that is on needs at least the chart of the strike, and one that is off needs nothing.
        let confirms = confirms.filter(|it| !it.needs().is_empty());
        let min_bars = confirms.map(|it| it.min_bars).min();
        let mut charts: HashMap<_, (usize, Vec<_>)> = HashMap::new();
        for underlying in [UnderlyingId::Spx, UnderlyingId::Spy, UnderlyingId::Qqq] {
            let strikes = (Subscription::Chain(underlying), TimeFrame::Min2);
            charts.insert(strikes, (CANDLES, RECORDED.into()));
        }
        // Contracts that are held bring no chart of their own.
        for (chart, depth) in plan.derived([]).history {
            let (bars, lines) = charts.entry(chart).or_default();
            *bars = (*bars).max(usize::try_from(depth.bars).unwrap_or(usize::MAX));
            let others = depth.indicators.into_iter();
            let mut others: Vec<_> = others.filter(|it| !lines.contains(it)).collect();
            // A set has no order, and every run has to give the same lines (REQ-A-012).
            others.sort_by_cached_key(|it| format!("{it:?}"));
            lines.extend(others);
        }
        Self {
            charts,
            min_bars: min_bars.unwrap_or(LANE_VOG_MIN_BARS),
        }
    }

    fn of_chart(&self, series: &BarSeries) -> Option<&(usize, Vec<Indicator>)> {
        let of = match &series.key {
            SeriesKey::Contract(contract) => Subscription::Chain(contract.underlying()),
            of @ SeriesKey::Instrument(_) => Subscription::Series(of.clone()),
        };
        self.charts.get(&(of, series.time_frame))
    }
}

/// A chart that follows the bars of its series.
pub(super) struct Drawn {
    /// How many of the newest bars it shows.
    depth: usize,
    /// `None`: a line of the plan does not fit the time frame. Then no line is there to be read.
    lines: Option<Indicators>,
    pub(super) chart: Arc<Chart>,
}

impl Drawn {
    /// Without a bar yet. `None`: the plan does not read this chart.
    pub(super) fn of(needs: &Needs, registry: &Arc<Registry>, series: BarSeries) -> Option<Self> {
        let (depth, wanted) = needs.of_chart(&series)?;
        let instrument = match &series.key {
            SeriesKey::Contract(contract) => contract.underlying().into(),
            SeriesKey::Instrument(instrument) => *instrument,
        };
        let (registry, time_frame) = (Arc::clone(registry), series.time_frame);
        let lines = Indicators::new(registry, instrument, time_frame, wanted, *depth);
        let lines = lines.inspect_err(|error| {
            tracing::error!("no lines on the chart of {}: {error}", series.key);
        });
        Some(Self {
            depth: *depth,
            lines: lines.ok(),
            chart: Arc::new(Chart {
                series,
                stored_bars: 0,
                session_bars: 0,
                current: false,
                bars: Vec::new(),
                lines: Vec::new(),
            }),
        })
    }

    /// Brings the chart up to `bars`, the completed ones with the oldest first. `changed` are those
    /// that the bar book has just given. `opens`: when the hours of the current session begin.
    pub(super) fn follow(
        &mut self,
        bars: &[Bar],
        changed: &[Bar],
        current: bool,
        opens: Option<TsNs>,
    ) {
        let before = opens.map_or(bars.len(), |opens| {
            bars.partition_point(|bar| bar.ts.0 < opens.0)
        });
        let count = |bars: usize| u32::try_from(bars).unwrap_or(u32::MAX);
        let (stored_bars, session_bars) = (count(bars.len()), count(bars.len() - before));
        let shown = &self.chart;
        let as_shown = (shown.stored_bars, shown.session_bars, shown.current);
        if changed.is_empty() && as_shown == (stored_bars, session_bars, current) {
            return;
        }
        let series = shown.series.clone();
        if let Some(lines) = &mut self.lines {
            for indicator in lines.follow(bars, changed) {
                tracing::error!("{indicator:?} of {} does not fit its number", series.key);
            }
        }
        self.chart = Arc::new(Chart {
            series,
            stored_bars,
            session_bars,
            current,
            bars: bars.iter().rev().take(self.depth).copied().collect(),
            lines: self.lines.as_ref().map_or_else(Vec::new, Indicators::lines),
        });
    }
}

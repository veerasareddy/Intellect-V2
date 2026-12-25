//! When the bars of a series open and when they end (11 §4, Bucketing).

use crate::quotes::instrument;
use crate::registry::{Registry, TradingHours};
use intellect_core::calendar::Span;
use intellect_core::market_types::{BarSeries, SeriesKey};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::InstrumentId;
use intellect_core::time::TsNs;
use std::sync::Arc;

/// Prices without a break: the regular session, or the hours before or after it. Each has a grid
/// from its own open on, so no bar holds prices of two of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Phase {
    pub open: TsNs,
    pub close: TsNs,
    /// When the first phase of the same day opens. From then on the volume of the day is counted.
    pub day: TsNs,
}

/// The time that one bar stands for, from `open` up to but without `end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Bucket {
    pub open: TsNs,
    pub end: TsNs,
    pub phase: Phase,
}

#[derive(Debug)]
pub(super) struct Grid {
    registry: Arc<Registry>,
    instrument: InstrumentId,
    /// Whether the hours before and after the regular session count too.
    around: bool,
    time_frame: TimeFrame,
}

/// An option has bars of the regular session alone, and so has an instrument whose own hours say
/// so, whatever the calendar knows.
pub(super) fn has_hours_around(key: &SeriesKey, hours: TradingHours) -> bool {
    matches!(key, SeriesKey::Instrument(_)) && hours == TradingHours::Eth
}

impl Grid {
    pub fn new(registry: Arc<Registry>, series: &BarSeries) -> Self {
        let instrument = instrument(&series.key);
        let hours = registry.instrument(instrument).hours;
        Self {
            registry,
            instrument,
            around: has_hours_around(&series.key, hours),
            time_frame: series.time_frame,
        }
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    fn phases(&self) -> impl Iterator<Item = Phase> {
        let sessions = self.registry.sessions(self.instrument);
        let phases = sessions.flat_map(|session| {
            let regular = session.regular;
            let extended = session.extended.filter(|_| self.around);
            let extended = extended.unwrap_or(regular);
            let day = extended.open;
            // A day is one bar of the regular session.
            let shown = if self.time_frame == TimeFrame::Day1 {
                regular
            } else {
                extended
            };
            [
                (shown.open, regular.open),
                (regular.open, regular.close),
                (regular.close, shown.close),
            ]
            .map(|(open, close)| Phase { open, close, day })
        });
        phases.filter(|it| it.open.0 < it.close.0)
    }

    fn length(&self) -> i64 {
        self.time_frame.seconds() * 1_000_000_000
    }

    /// The bucket of a phase that holds the moment; its first one when the moment lies before it.
    pub fn bucket(&self, phase: Phase, moment: TsNs) -> Bucket {
        let before = (moment.0 - phase.open.0).max(0) / self.length();
        let open = phase.open.0 + before * self.length();
        Bucket {
            open: TsNs(open),
            end: TsNs((open + self.length()).min(phase.close.0)),
            phase,
        }
    }

    /// The bucket that runs at this moment, or else the next one. `None`: the calendar ends before.
    pub fn next(&self, moment: TsNs) -> Option<Bucket> {
        let phase = self.phases().find(|it| moment.0 < it.close.0)?;
        Some(self.bucket(phase, moment))
    }

    pub fn after(&self, bucket: &Bucket) -> Option<Bucket> {
        if bucket.end.0 < bucket.phase.close.0 {
            Some(self.bucket(bucket.phase, bucket.end))
        } else {
            self.next(bucket.end)
        }
    }

    /// The open of the first bucket that opens at this moment or later.
    pub fn opens(&self, moment: TsNs) -> Option<TsNs> {
        let running = self.next(moment)?;
        if moment.0 <= running.open.0 {
            Some(running.open)
        } else {
            self.after(&running).map(|it| it.open)
        }
    }

    /// The session ends before the bar is full. A day is as long as its session.
    pub fn partial(&self, bucket: &Bucket) -> bool {
        self.time_frame != TimeFrame::Day1 && bucket.end.0 - bucket.open.0 < self.length()
    }
}

/// How many bars of a time frame a session has.
pub(super) fn bars_in(session: Span, time_frame: TimeFrame) -> i64 {
    let length = time_frame.seconds() * 1_000_000_000;
    (session.close.0 - session.open.0 + length - 1) / length
}

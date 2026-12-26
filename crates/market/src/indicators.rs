//! The one indicator library (11 §5, §5a). Nothing else in the engine computes an indicator
//! (06 L14).
//!
//! It gets completed bars alone, those that the bar book holds, and updates with each new one. The
//! work for a bar depends on the lengths of the indicators and never on how many bars there are.

mod average;
mod rules;

#[cfg(test)]
mod tests;

use crate::registry::Registry;
use average::{Missing, Value, read};
use intellect_core::market_types::{Bar, Indicator, Line};
use intellect_core::num::{Px, Reading};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::InstrumentId;
use intellect_core::time::TsNs;
use rules::{Rule, bars_in_range, rule};
use std::collections::VecDeque;
use std::error::Error;
use std::fmt;
use std::mem;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndicatorError {
    /// The bars of the frame do not fill the range, and it is never rounded to them.
    OpeningRange { minutes: u32, time_frame: TimeFrame },
}

impl fmt::Display for IndicatorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self::OpeningRange {
            minutes,
            time_frame,
        } = self;
        let seconds = time_frame.seconds();
        write!(
            f,
            "no whole number of bars of {seconds} seconds fills an opening range of {minutes} \
             minutes"
        )
    }
}

impl Error for IndicatorError {}

/// The three states of Veera Moxy on a bar (11 §5). Equal is the other state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoxyState {
    /// MOM: the momentum is above its signal.
    pub bull: bool,
    /// ACCEL: the histogram is above that of the bar before.
    pub up: bool,
    /// ZERO: the momentum is above zero.
    pub above_zero: bool,
}

impl MoxyState {
    /// From the lines of `Indicators`, as they are read.
    pub fn of(momentum: Reading, signal: Reading, histogram: Reading, before: Reading) -> Self {
        Self {
            bull: momentum > signal,
            up: histogram > before,
            above_zero: momentum.millionths() > 0,
        }
    }
}

/// The high and the low of the Heikin-Ashi candle of a bar with this open and this close (11 §5).
pub fn heikin_ashi_range(bar: &Bar, open: Reading, close: Reading) -> (Reading, Reading) {
    let read = |price: Px| Reading::from_millionths(price.micros());
    let high = read(bar.high).max(open).max(close);
    (high, read(bar.low).min(open).min(close))
}

/// The lines of one series of bars.
pub struct Indicators {
    registry: Arc<Registry>,
    instrument: InstrumentId,
    time_frame: TimeFrame,
    keep: usize,
    lines: Vec<Kept>,
    /// The opens of the oldest and of the newest bar that were taken in.
    taken: Option<(TsNs, TsNs)>,
    day: Option<Day>,
}

struct Kept {
    indicator: Indicator,
    rule: Rule,
    /// The newest first.
    values: VecDeque<Value>,
}

/// From the first hour of a session to that of the next one.
#[derive(Clone, Copy)]
struct Day {
    begins: TsNs,
    ends: TsNs,
    regular_open: TsNs,
}

impl Indicators {
    /// `instrument`: the one whose hours the bars have, for an option its underlying. Of each line
    /// the newest values are kept, `keep` of them. Which indicator may be asked of which series is
    /// for Validate to say (12 §9.2).
    pub fn new(
        registry: Arc<Registry>,
        instrument: InstrumentId,
        time_frame: TimeFrame,
        wanted: &[Indicator],
        keep: usize,
    ) -> Result<Self, IndicatorError> {
        for indicator in wanted {
            if let Indicator::OpeningHigh { minutes } | Indicator::OpeningLow { minutes } =
                *indicator
                && bars_in_range(minutes, time_frame).is_none()
            {
                return Err(IndicatorError::OpeningRange {
                    minutes,
                    time_frame,
                });
            }
        }
        let line = |&indicator: &Indicator| Kept {
            indicator,
            rule: rule(indicator, time_frame),
            values: VecDeque::new(),
        };
        Ok(Self {
            registry,
            instrument,
            time_frame,
            keep,
            lines: wanted.iter().map(line).collect(),
            taken: None,
            day: None,
        })
    }

    /// Brings the lines up to the completed bars of the series, the oldest first. `changed` are
    /// those that the bar book has just given.
    ///
    /// A line begins on the oldest bar that is held. So when that one is another one now, or a bar
    /// was filled in or replaced, all of it is computed again: a value depends on the bars alone
    /// (11 §5a, point 7).
    ///
    /// Gives the indicators of which a step or a value did not fit its number: a defect, for the
    /// log.
    pub fn follow(&mut self, bars: &[Bar], changed: &[Bar]) -> Vec<Indicator> {
        let oldest = bars.first().map(|bar| bar.ts);
        let goes_on = self.taken.is_some_and(|(first, newest)| {
            Some(first) == oldest && changed.iter().all(|bar| newest.0 < bar.ts.0)
        });
        if !goes_on {
            self.begins_again();
        }
        let known = self.taken.map_or(0, |(_, newest)| {
            bars.partition_point(|bar| bar.ts.0 <= newest.0)
        });
        let mut defects = Vec::new();
        for bar in bars.iter().skip(known) {
            let open = self.regular_open(bar.ts);
            for line in &mut self.lines {
                let value = (line.rule)(bar, open);
                if read(value) == Err(Missing::Overflow) && !defects.contains(&line.indicator) {
                    defects.push(line.indicator);
                }
                line.values.push_front(value);
                line.values.truncate(self.keep);
            }
        }
        self.taken = oldest.zip(bars.last().map(|bar| bar.ts));
        defects
    }

    pub fn lines(&self) -> Vec<Line> {
        let lines = self.lines.iter().map(|line| Line {
            indicator: line.indicator,
            values: line.values.iter().map(|value| read(*value).ok()).collect(),
        });
        lines.collect()
    }

    fn begins_again(&mut self) {
        self.taken = None;
        for line in &mut self.lines {
            line.rule = rule(line.indicator, self.time_frame);
            line.values.clear();
        }
    }

    /// The open of the regular session of the day that a bar belongs to.
    fn regular_open(&mut self, at: TsNs) -> Option<TsNs> {
        let holds = |day: &Day| day.begins.0 <= at.0 && at.0 < day.ends.0;
        if !self.day.as_ref().is_some_and(holds) {
            let mut ends = TsNs(i64::MAX);
            let sessions = self.registry.sessions(self.instrument).rev();
            let mut days = sessions.map(|session| {
                let begins = session.extended.unwrap_or(session.regular).open;
                Day {
                    begins,
                    ends: mem::replace(&mut ends, begins),
                    regular_open: session.regular.open,
                }
            });
            self.day = days.find(holds);
        }
        self.day.map(|day| day.regular_open)
    }
}

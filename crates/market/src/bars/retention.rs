//! How far back the bars of a series are kept (11 §4; REQ-MD-007, REQ-MD-025).
//!
//! Whoever deletes stored bars asks here, and so does the book that holds them in memory. What the
//! calendar cannot prove is a refusal: then nothing is deleted, and no history is whole.

use super::grid::bars_in;
use crate::registry::{Refusal, Registry};
use intellect_core::calendar::Session;
use intellect_core::rule::{LookAt, Primitive, TimeFrame};
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::time::TsNs;
use std::collections::HashMap;

/// The completed bars before today's session that the figures of 11 §4 read. A new figure of this
/// kind is written in here.
const fn figures(time_frame: TimeFrame) -> u32 {
    match time_frame {
        // The longest line of the charts, the EMA 100.
        TimeFrame::Min1
        | TimeFrame::Min2
        | TimeFrame::Min5
        | TimeFrame::Min10
        | TimeFrame::Min15 => 100,
        TimeFrame::Min30 | TimeFrame::Hour1 => 0,
        // HV20 reads 20 moves from close to close.
        TimeFrame::Day1 => 21,
    }
}

/// The study of a trade shows so many 15-minute bars before its first fill (REQ-UI-054).
const BEFORE_A_FILL: u32 = 14;

#[derive(Clone, Debug)]
pub struct Retention {
    option_sessions: u32,
    /// The longest warm-up that a condition on an instrument has on each time frame.
    warmup: HashMap<TimeFrame, u32>,
}

impl Retention {
    /// `option_sessions` is `market.option_bar_sessions` (18).
    pub fn new(catalogue: &[Primitive], option_sessions: u32) -> Self {
        let mut warmup = HashMap::new();
        for primitive in catalogue {
            let inputs = primitive.inputs.iter();
            let on_instruments = inputs.filter(|input| input.look_at != LookAt::OptionStrike);
            for time_frame in on_instruments.flat_map(|input| &input.time_frames) {
                let longest = warmup.entry(*time_frame).or_default();
                *longest = primitive.warmup_bars.get().max(*longest);
            }
        }
        Self {
            option_sessions,
            warmup,
        }
    }

    /// The moment from which on the bars of the options of an underlying are kept: the open of the
    /// oldest of so many completed sessions. Today's comes beside them.
    pub fn options(
        &self,
        registry: &Registry,
        underlying: UnderlyingId,
        now: TsNs,
    ) -> Result<TsNs, Refusal> {
        let sessions = self.option_sessions;
        let oldest = back(registry, underlying.into(), now, sessions, |_| 1)?;
        Ok(oldest.regular.open)
    }

    /// The same for the bars of an instrument on one time frame. Only the bars of regular sessions
    /// are counted; those around them are kept with them.
    ///
    /// `first_fill`: the oldest first fill of a trade on the instrument whose bars are not in the
    /// journal yet (`TradeWindowCaptured`).
    pub fn underlying(
        &self,
        registry: &Registry,
        instrument: InstrumentId,
        time_frame: TimeFrame,
        now: TsNs,
        first_fill: Option<TsNs>,
    ) -> Result<TsNs, Refusal> {
        let from = |moment, bars| {
            let bars_of = |session: &Session| bars_in(session.regular, time_frame);
            let oldest = back(registry, instrument, moment, bars, bars_of)?;
            Ok(oldest.extended.unwrap_or(oldest.regular).open)
        };
        let warmup = self.warmup.get(&time_frame).copied().unwrap_or_default();
        let oldest: TsNs = from(now, warmup.max(figures(time_frame)))?;
        match first_fill {
            Some(fill) if time_frame == TimeFrame::Min15 => {
                let studied = from(fill, BEFORE_A_FILL)?;
                Ok(TsNs(oldest.0.min(studied.0)))
            }
            _ => Ok(oldest),
        }
    }
}

/// The session from which on the completed ones before that of a moment hold as much as is needed.
fn back(
    registry: &Registry,
    instrument: InstrumentId,
    moment: TsNs,
    needed: u32,
    holds: impl Fn(&Session) -> i64,
) -> Result<&Session, Refusal> {
    let running = registry.session(instrument, moment)?;
    let mut missing = i64::from(needed);
    let mut first = running;
    let until = registry.sessions(instrument).rev();
    for session in until.skip_while(|session| session.date >= running.date) {
        if missing <= 0 {
            return Ok(first);
        }
        missing -= holds(session);
        first = session;
    }
    if missing <= 0 {
        return Ok(first);
    }
    let last = registry.sessions(instrument).next_back();
    Err(Refusal::CalendarUnknown {
        instrument,
        from: first.date,
        to: last.map_or(running.date, |session| session.date),
    })
}

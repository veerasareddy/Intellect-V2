//! The scanners, the signal tape and the decision log on the thread of the trades (19 §4, §5).

use super::{Topical, Trades, not_shown};
use crate::engine::EngineError;
use api::envelope::Refusal;
use api::ops::transport::Topic;
use api::read::decisions::{Logged, MOST};
use api::read::trades::TradesError;
use api::types::studio::{
    DecisionDetail, DecisionRequest, Decisions, DecisionsRequest, ScannerRow, Scanners,
    ScannersChange, SignalTape, TapeRequest, TapeRow,
};
use api::types::text::NoFields;
use intellect_core::id::{DecisionId, canonical_text};
use intellect_core::scope::InstrumentId;
use intellect_core::time::TsNs;
use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use storage::read::trading::Moment;

/// The two topics, each with what its last message showed.
pub(super) struct Log {
    pub(super) decisions: Topical<DecisionId>,
    pub(super) scanners: Topical<String>,
    /// The Decisions of the last message, whose signals were on the tape.
    heard: BTreeSet<DecisionId>,
    /// The second in which it was last compared: a cooldown ends without a record.
    at_s: i64,
}

/// The state as the messages have it.
pub(super) struct LogMessages {
    decisions: Decisions,
    scanners: Scanners,
    tape: SignalTape,
}

impl LogMessages {
    pub(super) fn of(
        logged: &Logged,
        labels: &BTreeMap<String, String>,
        around: &super::Surroundings<'_>,
    ) -> Result<Self, TradesError> {
        Ok(Self {
            decisions: logged.decisions(around)?,
            scanners: logged.scanners(labels, around),
            tape: logged.tape(around)?,
        })
    }
}

impl Log {
    pub(super) fn new() -> Self {
        Self {
            decisions: Topical::new(&Topic::Decisions),
            scanners: Topical::new(&Topic::Scanners),
            heard: BTreeSet::new(),
            at_s: 0,
        }
    }

    pub(super) fn has_nobody(&self) -> bool {
        self.decisions.publisher.has_nobody() && self.scanners.publisher.has_nobody()
    }

    /// Whether the seconds of the cooldowns are other ones than in the last message.
    pub(super) fn is_due(&mut self, now: TsNs) -> bool {
        let second = now.0 / 1_000_000_000;
        mem::replace(&mut self.at_s, second) != second
    }

    /// Everybody hears what is new, the oldest first.
    pub(super) fn publish(&mut self, messages: LogMessages, now: TsNs) {
        let mut decisions = messages.decisions.decisions;
        decisions.reverse();
        self.decisions
            .each((now, 0), decisions, |it| it.decision_id.0);
        let snapshot = messages.scanners;
        let is_there = |id: &String| snapshot.scanners.iter().any(|it| key(it) == *id);
        // No delta says that a scanner has gone.
        if !self.scanners.said.keys().all(is_there) {
            self.scanners.publisher.snapshot_to_all(now, &snapshot);
            self.scanners.changes(0, snapshot.scanners, key);
        } else {
            for row in self.scanners.changes(0, snapshot.scanners, key).0 {
                let changed = ScannersChange::Scanner(row);
                self.scanners.publisher.delta(now, changed);
            }
        }
        for row in self.unheard(messages.tape).into_iter().rev() {
            self.scanners
                .publisher
                .delta(now, ScannersChange::Signal(row));
        }
    }

    /// From here on a delta says what differs from these.
    pub(super) fn keep(&mut self, messages: LogMessages) {
        self.decisions
            .changes(0, messages.decisions.decisions, |it| it.decision_id.0);
        self.scanners.changes(0, messages.scanners.scanners, key);
        self.unheard(messages.tape);
    }

    pub(super) fn snapshot(&mut self, number: u64, now: TsNs, messages: &LogMessages) -> bool {
        let (decisions, scanners) = (&messages.decisions, &messages.scanners);
        (self.decisions.publisher).snapshot(number, now, decisions)
            || self.scanners.publisher.snapshot(number, now, scanners)
    }

    fn unheard(&mut self, tape: SignalTape) -> Vec<TapeRow> {
        let id = |row: &TapeRow| row.decision.as_ref().map(|it| it.decision_id.0);
        let now = tape.signals.iter().filter_map(id).collect();
        let before = mem::replace(&mut self.heard, now);
        let is_new = |row: &TapeRow| id(row).is_some_and(|id| !before.contains(&id));
        tape.signals.into_iter().filter(is_new).collect()
    }
}

fn key(row: &ScannerRow) -> String {
    row.id.0.to_string()
}

impl Trades {
    /// `scanners.list`.
    pub(crate) fn scanners(&mut self, NoFields {}: NoFields) -> Result<Scanners, EngineError> {
        let now = self.from.clock.ts_ns();
        let [midnight, _] = self.day_at(now).unwrap_or([now, now]);
        let logged = self.logged(|moment| Logged::of_scanners(moment, midnight))?;
        Ok(logged.scanners(&self.from.labels, &self.around(now)))
    }

    /// `signals.tape`.
    pub(crate) fn tape(&mut self, request: TapeRequest) -> Result<SignalTape, EngineError> {
        let limit = at_most(request.limit)?;
        let logged = self.logged(|moment| Logged::of_tape(moment, limit))?;
        let around = self.around(self.from.clock.ts_ns());
        logged.tape(&around).map_err(not_shown)
    }

    /// `decisions.list`.
    pub(crate) fn decisions(
        &mut self,
        request: DecisionsRequest,
    ) -> Result<Decisions, EngineError> {
        at_most(request.limit)?;
        let instrument = request.instrument.as_deref();
        let instrument = instrument.map(|text| {
            let instrument: Result<InstrumentId, _> = text.parse();
            instrument.map_err(|_| Refusal::unknown_id("instrument", text.to_owned()))
        });
        let instrument = instrument.transpose()?;
        let logged = self.logged(|moment| Logged::of_list(moment, &request, instrument))?;
        let around = self.around(self.from.clock.ts_ns());
        logged.decisions(&around).map_err(not_shown)
    }

    /// `decisions.get`.
    pub(crate) fn decision(
        &mut self,
        request: DecisionRequest,
    ) -> Result<DecisionDetail, EngineError> {
        let id = request.decision_id.0;
        let logged = self.logged(|moment| Logged::of_decision(moment, &id))?;
        let around = self.around(self.from.clock.ts_ns());
        let found = logged.decision(&around).map_err(not_shown)?;
        found.ok_or_else(|| Refusal::unknown_id("decision", canonical_text(id.as_bytes())).into())
    }

    /// The one that the topics begin with.
    pub(super) fn read_the_log(&mut self, now: TsNs) -> Result<(), EngineError> {
        let [midnight, _] = self.now.day.unwrap_or([now, now]);
        self.now.log = Some(self.logged(|moment| Logged::newest(moment, midnight))?);
        Ok(())
    }

    fn logged(
        &mut self,
        read: impl FnOnce(&Moment<'_>) -> Result<Logged, TradesError>,
    ) -> Result<Logged, EngineError> {
        let moment = self.from.reader.moment().map_err(TradesError::from);
        moment.and_then(|moment| read(&moment)).map_err(not_shown)
    }
}

fn at_most(limit: u32) -> Result<u32, Refusal> {
    if (1..=MOST).contains(&limit) {
        return Ok(limit);
    }
    Err(Refusal::invalid_shape("limit", "not from 1 to 200"))
}

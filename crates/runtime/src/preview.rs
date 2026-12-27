//! The preview of a scanner or a strategy (12 §9.12): its draft is judged over stored sessions by
//! the same market books and the same evaluator as a played day.
//!
//! There is no core, no account and no broker behind it, so nothing of it can become an order. The
//! folder and the journal that a day needs are temporary, and nobody reads that journal.

mod found;
#[cfg(test)]
mod tests;

use crate::definitions::{ToPreview, hex};
use crate::market_loop::day::{DayError, Scratch, ToPlay};
use crate::market_loop::{self, Reader, RunEnded, Through};
use crate::owner::session::SharedSession;
use crate::player::{SEED, Session};
use adapters::replay::text::{self, TextError};
use api::envelope::Accepted;
use api::types::market::SessionKind;
use api::types::studio::{PreviewEngine, StudioPreviewed};
use found::Found;
use intellect_core::enums::Book;
use intellect_core::id::{CommandId, DecisionId, SeededIds};
use intellect_core::market_types::{FeedMessage, MarketSnapshot, SeriesKey};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::InstrumentId;
use intellect_core::time::{Clock, TsNs};
use market::registry::Registry;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::{fmt, io};
use storage::journal::{CHECKPOINT_THRESHOLD, JournalError, JournalWriter};
use storage::paths::{DataDir, PathsError};
use trading::signal::decision::{Arrival, heard};
use trading::signal::plan::{Plan, Subscription};
use trading::signal::scan::{BarClosed, Memory, Scanned};

/// Replays the draft over each of these sessions that holds all that it reads. `data` is the
/// directory of this install: only the name of the temporary folder comes from it.
pub(crate) fn run(
    draft: &ToPreview,
    sessions: &[Session],
    data: &Path,
    registry: &Arc<Registry>,
    command_id: CommandId,
) -> Result<StudioPreviewed, NoResult> {
    // This build has one session. Once recorded days exist (M2), a preview covers at most
    // `studio.preview_max_sessions` of them (12 §9.12).
    let sessions = that_hold(draft, sessions)?;
    let found = Arc::new(Mutex::new(Found::default()));
    let mut span: Option<(TsNs, TsNs)> = None;
    for session in &sessions {
        let ids = SeededIds::new(SEED);
        let (first, last) = replay(draft, session, data, registry, (ids, &found))?;
        let (from, to) = span.unwrap_or((first, last));
        span = Some((TsNs(from.0.min(first.0)), TsNs(to.0.max(last.0))));
    }
    let (from, to) = span.unwrap_or((TsNs(0), TsNs(0)));
    let made = |session: &&Session| session.kind == SessionKind::Synthetic;
    let synthetic_sessions = count(sessions.iter().filter(made).count());
    let label = match synthetic_sessions {
        0 => "SIMULATED · replayed over recorded sessions",
        made if made == count(sessions.len()) => "SIMULATED · replayed over SYNTHETIC sessions",
        _ => "SIMULATED · replayed over recorded and SYNTHETIC sessions",
    };
    let shown = |moment| registry.local_time(InstrumentId::Spy, moment);
    let found = found.lock().unwrap_or_else(PoisonError::into_inner);
    let told = found.told(&draft.id, &shown);
    Ok(StudioPreviewed {
        accepted: Accepted { command_id },
        engine: PreviewEngine::Replay,
        label: label.to_owned(),
        kind: (&draft.id).into(),
        draft_hash: hex(&draft.hash),
        sessions: count(sessions.len()),
        synthetic_sessions,
        from: shown(from),
        to: shown(to),
        counts: told.counts,
        samples: told.samples,
        samples_total: told.samples_total,
        skipped: told.skipped,
        conditions: told.conditions,
        notes: draft.notes.iter().cloned().chain(told.notes).collect(),
    })
}

fn count(of: usize) -> u32 {
    u32::try_from(of).unwrap_or(u32::MAX)
}

/// Those that hold every instrument of the draft. A replay without one of them would say that the
/// draft finds nothing, and mean that nobody looked (12 §9.5).
fn that_hold(draft: &ToPreview, sessions: &[Session]) -> Result<Vec<Session>, NoResult> {
    let subscriptions = draft.plan.derived([]).subscriptions.into_iter();
    let read = subscriptions.map(|it| match it {
        Subscription::Series(SeriesKey::Instrument(instrument)) => instrument,
        Subscription::Series(SeriesKey::Contract(contract)) => contract.underlying().into(),
        Subscription::Chain(underlying) => underlying.into(),
    });
    // By their names, and whether any session holds them.
    let mut read: BTreeMap<String, (InstrumentId, bool)> =
        read.map(|it| (it.to_string(), (it, false))).collect();
    let mut chosen = Vec::new();
    for session in sessions {
        let held = text::read(session.text).map_err(NoResult::Text)?;
        let held = held.declared.instruments;
        let mut has_all = true;
        for (instrument, is_held) in read.values_mut() {
            let is_here = held.contains(instrument);
            *is_held |= is_here;
            has_all &= is_here;
        }
        if has_all {
            chosen.push(*session);
        }
    }
    if !chosen.is_empty() {
        return Ok(chosen);
    }
    let nowhere = read.iter().filter(|(_, (_, is_held))| !is_held);
    let nowhere: Vec<_> = nowhere.map(|(name, _)| name.clone()).collect();
    let missing = match nowhere.is_empty() {
        true => read.into_keys().collect(),
        false => nowhere,
    };
    let evidence = [("missing", EvidenceValue::Texts(missing))];
    let reason = Reason::new(ReasonCode::NoSessionToReplay, evidence);
    Err(NoResult::Refused(reason))
}

/// The first and the last moment of the session.
fn replay(
    draft: &ToPreview,
    session: &Session,
    data: &Path,
    registry: &Arc<Registry>,
    (ids, found): (SeededIds, &Arc<Mutex<Found>>),
) -> Result<(TsNs, TsNs), NoResult> {
    // It lives longer than all that writes in it.
    let folder = Arc::new(Scratch::new(data).map_err(NoResult::Folder)?);
    let (day, _bars) = ToPlay::open(Arc::clone(&folder), session.text).map_err(NoResult::Day)?;
    let dir = DataDir::open(Some(folder.path())).map_err(NoResult::Place)?;
    let journal = JournalWriter::start(&dir, CHECKPOINT_THRESHOLD);
    let journal = Arc::new(journal.map_err(NoResult::Journal)?);
    let clock = Arc::clone(&day.time) as Arc<dyn Clock>;
    let first = clock.ts_ns();
    let last = day.day.messages.last();
    let last = last.map_or(first, |message: &FeedMessage| message.recv_ts);
    let memory = Memory::since(first, &[]).ok_or(NoResult::EndedEarly)?;
    let reader = Box::new(Judge {
        plan: Arc::clone(&draft.plan),
        memory,
        ids,
        found: Arc::clone(found),
    });
    let in_force = draft.in_force.clone();
    let pages = SharedSession::new(Arc::clone(&clock), in_force.clone());
    let day = (day, Arc::clone(&journal), reader as _);
    let registry = Arc::clone(registry);
    let through = market_loop::play_through(day, registry, clock, in_force, pages, None);
    // It says first why a record is not stored.
    journal.shutdown().map_err(NoResult::Journal)?;
    match through {
        Through::Whole => Ok((first, last)),
        Through::EndedEarly | Through::NotStored => Err(NoResult::EndedEarly),
    }
}

/// Judges the plan at each bar that closes, as the signals of a played day do, and keeps what came
/// of it. An entry ends where the RiskAuthority would be asked.
struct Judge {
    plan: Arc<Plan>,
    memory: Memory,
    ids: SeededIds,
    found: Arc<Mutex<Found>>,
}

impl Reader for Judge {
    fn plan(&self) -> Arc<Plan> {
        Arc::clone(&self.plan)
    }

    fn needs_each_tenth(&self) -> bool {
        false
    }

    fn take(
        &mut self,
        market: Arc<MarketSnapshot>,
        closed: Vec<BarClosed>,
    ) -> Result<(), RunEnded> {
        let mut found = self.found.lock().unwrap_or_else(PoisonError::into_inner);
        for bar in closed {
            for scanner in self.plan.scanners() {
                let scanned = scanner.judge(bar, &market, &mut self.memory);
                found.scanned(&scanned);
                let Scanned::Fired(signal, _) = scanned else {
                    continue;
                };
                for heard in heard(&signal, self.plan.strategies()) {
                    let drawn = DecisionId::draw(&mut self.ids, signal.bar_close);
                    let arrival = Arrival {
                        decision_id: drawn.map_err(|_| RunEnded { is_wanted: false })?,
                        plan_epoch: None,
                        book: Book::Dry,
                        trace: Vec::new(),
                    };
                    let ended = match heard.judge(arrival, &market, &mut self.memory) {
                        Ok(proposed) => {
                            let ended = proposed.approve(&market);
                            self.memory.learn(&ended);
                            ended
                        }
                        Err(ended) => ended,
                    };
                    found.decided(&ended);
                }
            }
        }
        Ok(())
    }
}

/// Why a preview that was not refused has no result.
#[derive(Debug)]
pub struct PreviewError(pub(crate) NoResult);

#[derive(Debug)]
pub(crate) enum NoResult {
    Refused(Reason),
    /// A session of this build cannot be read.
    Text(TextError),
    Day(DayError),
    Folder(io::Error),
    Place(PathsError),
    Journal(JournalError),
    EndedEarly,
}

impl fmt::Display for PreviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the preview has no result: ")?;
        match &self.0 {
            NoResult::Refused(reason) => write!(f, "{}", reason.code),
            NoResult::Text(error) => error.fmt(f),
            NoResult::Day(error) => error.fmt(f),
            NoResult::Folder(error) => write!(f, "its temporary folder cannot be made: {error}"),
            NoResult::Place(error) => error.fmt(f),
            NoResult::Journal(error) => error.fmt(f),
            NoResult::EndedEarly => f.write_str("the replay ended before the session did"),
        }
    }
}

impl std::error::Error for PreviewError {}

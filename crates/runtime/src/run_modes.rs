//! The backtest of M1 and what a run of a session leaves (33 §4). M3 adds the command, the study
//! folder and the registry check on top.
//!
//! A backtest is made of the parts of a played session: the same plan, core, account, simulator and
//! journal. It has no owner, no sign-in and no pages, and the market, the signals and the core work
//! on the thread of the caller, as fast as it goes. Only the journal writes on its own thread, as
//! everywhere, and the core waits for its word before anything leaves.

#[cfg(test)]
pub(crate) mod tests;

use crate::engine::{self, Begun};
use crate::market_loop::day::Bars;
use crate::market_loop::{self, Through};
use crate::notify::ToNotify;
use crate::player::{NotLoaded, Prepared, RunNote, Session};
use crate::watchdog::Watchdog;
use api::envelope::Refusal;
use api::types::market::StartCapital;
use intellect_core::event::Record;
use intellect_core::time::Clock;
use market::registry::{Registry, RegistryError};
use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::sync::Arc;
use std::sync::mpsc::sync_channel;
use storage::journal::JournalError;
use storage::open::OpenError;
use storage::paths::DataDir;
use storage::read::{ReadError, Reader};

/// What a run leaves. It is read before the folder of the run goes, and nothing else outlives it
/// (33 §5, point 2).
#[derive(Clone, Debug, PartialEq)]
pub struct RunResult {
    /// With it the same records come again.
    pub made_from: RunNote,
    /// The whole journal of the run, in its order: the settings, each Decision, each trade with its
    /// receipts.
    pub records: Vec<Record>,
}

/// Runs a session that ships with this build through the shipped strategies, from its first message
/// to its last. What is open then has no receipt.
pub fn backtest(session: &str, start_capital: StartCapital) -> Result<RunResult, BacktestError> {
    let known = Session::named(session);
    let known = known.ok_or_else(|| Refusal::unknown_id("session", session.to_owned()));
    let known = known.map_err(|refusal| Why::NotBegun(NotLoaded::Refused(refusal)))?;
    run(known, start_capital)
}

fn run(session: Session, start_capital: StartCapital) -> Result<RunResult, BacktestError> {
    let made = Prepared::without_an_owner(session, start_capital);
    let (prepared, bars) = made.map_err(Why::NotBegun)?;
    let (begun, registry) = begin(prepared, bars)?;
    finish(begun, registry)
}

/// Nobody signs in, so the clock of the computer is not asked for anything.
fn begin(prepared: Prepared, bars: Bars) -> Result<(Begun, Arc<Registry>), Why> {
    let registry = Arc::new(Registry::shipped().map_err(Why::Registry)?);
    let clock = Arc::clone(&prepared.time) as Arc<dyn Clock>;
    // No page waits for a record, and nobody is there to be alerted.
    let ((jobs, _), (to_notify, _)) = (sync_channel(1), ToNotify::new());
    let begun = engine::begin(prepared, bars, (&jobs, &to_notify), &clock, &registry);
    Ok((begun.map_err(Why::NotBegun)?, registry))
}

fn finish(begun: Begun, registry: Arc<Registry>) -> Result<RunResult, BacktestError> {
    // The bars stay in `begun`, and with them the folder, until all that is made here is gone.
    let (records, parts, prepared, _, trading) = begun;
    let dir = DataDir::open(Some(prepared.dir.path())).map_err(NotLoaded::Place);
    let dir = dir.map_err(Why::NotBegun)?;
    let watchdog = Watchdog::start(trading.watched());
    let _watchdog = watchdog.map_err(|it| Why::NotBegun(NotLoaded::NoTrading(it.to_string())))?;
    let reader = trading.on_this_thread().map_err(Why::NotBegun)?;
    let (journal, in_force) = (Arc::clone(&records.journal), records.authority.in_force());
    let clock = Arc::clone(&prepared.time) as Arc<dyn Clock>;
    let day = (prepared.into_day(), Arc::clone(&journal), reader);
    let (session, modes) = (parts.session, Some(parts.modes));
    let through = market_loop::play_through(day, registry, clock, in_force, session, modes);
    // First, because a run with a failed journal goes on to the end of its day in HALTED.
    journal.shutdown().map_err(Why::Journal)?;
    match through {
        Through::Whole => RunResult::read(&dir),
        Through::EndedEarly => Err(Why::EndedEarly.into()),
        Through::NotStored => Err(Why::NotStored.into()),
    }
}

impl RunResult {
    /// `dir` is the folder of a run, of a backtest or of the player.
    pub(crate) fn read(dir: &DataDir) -> Result<Self, BacktestError> {
        let note = fs::read(dir.path().join(RunNote::FILE)).map_err(Why::NoNote)?;
        let made_from = serde_json::from_slice(&note).map_err(|it| Why::NoNote(it.into()))?;
        let reader = Reader::open(dir).map_err(Why::NotOpened)?;
        let records = reader.records_after(0).map_err(Why::NotRead)?;
        let records = records.into_iter().map(|(_, record)| record).collect();
        Ok(Self { made_from, records })
    }
}

/// Why a run has no result.
#[derive(Debug)]
pub struct BacktestError(Why);

#[derive(Debug)]
enum Why {
    Registry(RegistryError),
    NotBegun(NotLoaded),
    /// The signals or the core have ended. The log says why.
    EndedEarly,
    /// Not everything that was decided is in the records.
    Journal(JournalError),
    /// The day went on while a commit hung, and that commit came too late.
    NotStored,
    NoNote(io::Error),
    NotOpened(OpenError),
    NotRead(ReadError),
}

impl From<Why> for BacktestError {
    fn from(why: Why) -> Self {
        Self(why)
    }
}

impl fmt::Display for BacktestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let begin = "the run cannot begin";
        let records = "the records of the run cannot be read";
        let not_complete = "the records of the run are not complete";
        match &self.0 {
            Why::Registry(error) => write!(f, "{begin}: {error}"),
            Why::NotBegun(error) => write!(f, "{begin}: {error}"),
            Why::EndedEarly => f.write_str("the run ended before its session did"),
            Why::Journal(error) => write!(f, "{not_complete}: {error}"),
            Why::NotStored => write!(f, "{not_complete}: the day did not wait for a commit"),
            Why::NoNote(error) => write!(f, "what the run was made from cannot be read: {error}"),
            Why::NotOpened(error) => write!(f, "{records}: {error}"),
            Why::NotRead(error) => write!(f, "{records}: {error}"),
        }
    }
}

impl Error for BacktestError {}

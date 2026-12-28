//! The session player at a start and at a stop (33 §5): what can be played, when it may be loaded,
//! and what a run is made of before its first record. The market thread plays it.
//!
//! LOAD and LEAVE are a Restart: this process ends, and the next one is told what it plays. So
//! nothing of the owner's engine is alive while a session is played, and nothing of a run after it.

pub(crate) mod desk;
#[cfg(test)]
pub(crate) mod tests;

use crate::boot::Linked;
use crate::definitions::{self, Registry};
use crate::engine::StartError;
use crate::market_loop::day::{Bars, DayError, Scratch, ToPlay};
use crate::mode_controller::halted_by;
use adapters::replay::text::{self, SAMPLE_DAY};
use api::envelope::Refusal;
use api::types::market::{PlayedWith, PlayerSession, PlayerSessions, SessionKind, StartCapital};
use api::types::text::Text;
use intellect_core::event::Record;
use intellect_core::id::{CommandId, IdempotencyKey, InstallId};
use intellect_core::num::CurrencyCode;
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::{AccountRef, VenueId};
use intellect_core::time::VirtualClock;
use intellect_core::trading_types::HaltCause;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;
use storage::copy::copy_files;
use storage::instance::InstanceLock;
use storage::open::OpenError;
use storage::paths::{BUILD, COMMIT, DataDir, PathsError, build_name};
use storage::read::{ReadError, Reader};
use storage::recording::RecordedDay;
use trading::signal::eval::Catalogue;

/// What every id of a run is made from. It is always the same, so the same session gives the same
/// journal byte for byte (33 §3).
pub(crate) const SEED: u64 = 33;

/// What the next process of this app does first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Restart {
    /// It starts normally: the owner has left a session, or nobody asked for anything.
    Normal,
    /// It plays this session.
    Load(Load),
    /// It starts normally and says why the last LOAD did not load its session (19 §4): the refusal
    /// as JSON. An account is masked in it, and nothing in it is a secret.
    NotLoaded(String),
}

/// The same once the engine has judged it.
pub(crate) enum Begin {
    /// With why the last LOAD did not load its session.
    Normal(Option<Refusal>),
    /// A normal start with a venue.
    Linked(Box<Linked>),
    Play(Load, Session),
}

/// The fields of `player.control` with the action LOAD (19 §4), and its command. Any program can
/// start this app with such values, so a session is played only when the process that has just
/// ended has left word of the same ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Load {
    pub session: String,
    pub start_capital: StartCapital,
    pub runs: PlayedWith,
    /// The id of the command as text, so that no word is good for a second LOAD.
    pub command_id: String,
}

/// A session that ships with this build.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Session {
    pub(crate) name: &'static str,
    pub(crate) kind: SessionKind,
    /// Its session file.
    pub(crate) text: &'static str,
}

/// Every one that can be played. The recorder of M2 adds the days that it has recorded.
pub(crate) const SESSIONS: [Session; 1] = [Session {
    name: "sample-day",
    kind: SessionKind::Synthetic,
    text: SAMPLE_DAY,
}];

impl Session {
    pub(crate) fn named(name: &str) -> Option<Self> {
        SESSIONS.into_iter().find(|session| session.name == name)
    }
}

/// `QUERY player.sessions`. One that this build cannot read cannot be played, so it is left out.
pub(crate) fn sessions() -> PlayerSessions {
    let shown = |session: &Session| {
        let read = text::read(session.text);
        let read = read.inspect_err(|error| {
            tracing::error!("the session {} cannot be read: {error}", session.name);
        });
        Some(PlayerSession {
            session: session.name.to_owned(),
            kind: session.kind,
            date: Text(read.ok()?.date),
        })
    };
    PlayerSessions {
        sessions: SESSIONS.iter().filter_map(shown).collect(),
    }
}

/// What a LOAD can be refused for before anybody looks at the platform.
pub(crate) fn check(load: &Load) -> Result<Session, Refusal> {
    let session = Session::named(&load.session);
    session.ok_or_else(|| Refusal::unknown_id("session", load.session.clone()))
}

/// Whether the owner has what the session is to be played with (33 §5, point 3). It is asked as
/// often as `are_flat`, and before it.
pub(crate) fn can_play(runs: PlayedWith, own: &Registry) -> Result<(), Refusal> {
    if runs == PlayedWith::Own && !own.runs_a_strategy() {
        let problem = "no strategy of yours is ACTIVE, so only the shipped ones can play this day";
        return Err(Refusal::invalid_shape("runs", problem));
    }
    Ok(())
}

/// Whether the accounts let a session be loaded (33 §5, point 1). It is asked when the owner loads
/// one, once more when their process is about to end, and by the process that plays it, on the copy
/// of the owner's records. Each of them can say no, and each asks first whether the platform is
/// halted.
///
/// Nobody knows yet what an account holds: that comes with the links to the brokers. Until then an
/// account that the journal knows at all keeps a session out.
pub(crate) fn are_flat(accounts: &[AccountRef]) -> Result<(), Reason> {
    if accounts.is_empty() {
        return Ok(());
    }
    let blocking = accounts.iter();
    let blocking = blocking.map(|account| format!("{account}: what is open there is not known"));
    let evidence = [("blocking", EvidenceValue::Texts(blocking.collect()))];
    Err(Reason::new(ReasonCode::ReplayNotFlat, evidence))
}

/// The session that this engine plays, for as long as it runs.
#[derive(Clone, Debug)]
pub(crate) struct Loaded {
    pub(crate) session: PlayerSession,
    pub(crate) start_capital: StartCapital,
    pub(crate) runs: PlayedWith,
    /// Those of the owner's own journal at a broker. Nobody watches them meanwhile.
    pub(crate) accounts: Vec<AccountRef>,
}

/// What the engine keeps for `player.control`.
#[derive(Default)]
pub(crate) struct Control {
    /// The first answer to every key since the start (REQ-A-017).
    pub(crate) answers: HashMap<IdempotencyKey, Result<CommandId, Refusal>>,
}

/// A session that can be played, before the first record of its run.
pub(crate) struct Prepared {
    pub(crate) loaded: Loaded,
    /// The person who signs in is the owner, whom only their own journal knows. Nobody signs in to
    /// a backtest.
    pub(crate) install_id: Option<InstallId>,
    /// The journal of the run begins with them: the settings of the owner and what they have
    /// ACTIVE. None when the shipped ones play.
    pub(crate) copied: Vec<Record>,
    pub(crate) folder: Arc<Scratch>,
    /// The same folder as the data directory of the run.
    pub(crate) dir: DataDir,
    /// It stands at the first moment of the day.
    pub(crate) time: Arc<VirtualClock>,
    pub(crate) day: RecordedDay,
    /// Its conditions say how many bars are kept.
    pub(crate) catalogue: Catalogue,
}

impl Prepared {
    /// Makes the folder of the run, and opens the day in it with its empty bar store. `data` is the
    /// owner's own directory, whose lock the caller holds. Nothing in it is opened or changed: its
    /// database is copied, and the copy is read and removed.
    pub(crate) fn new(
        load: Load,
        session: Session,
        data: &DataDir,
        lock: &InstanceLock,
    ) -> Result<(Self, Bars), NotLoaded> {
        let folder = Arc::new(Scratch::new(data.path()).map_err(NotLoaded::Folder)?);
        let own = own_records(data, lock, &folder, load.runs)?;
        let may_load = own.halt.map_or(Ok(()), |cause| Err(halted_by(cause)));
        let may_load = may_load.and_then(|()| are_flat(&own.accounts));
        may_load.map_err(|why| NotLoaded::Refused(why.into()))?;
        Self::made(session, folder, (load.start_capital, load.runs), own)
    }

    /// The same for a backtest. It reads nothing of an owner, and the shipped strategies run.
    pub(crate) fn without_an_owner(
        session: Session,
        start_capital: StartCapital,
    ) -> Result<(Self, Bars), NotLoaded> {
        // No data directory has this name, so no start of the app removes the folder meanwhile.
        let folder = Scratch::new(Path::new("backtest")).map_err(NotLoaded::Folder)?;
        let with = (start_capital, PlayedWith::Shipped);
        Self::made(session, Arc::new(folder), with, OwnRecords::default())
    }

    fn made(
        session: Session,
        folder: Arc<Scratch>,
        (start_capital, runs): (StartCapital, PlayedWith),
        own: OwnRecords,
    ) -> Result<(Self, Bars), NotLoaded> {
        let (day, bars) = ToPlay::open(folder, session.text).map_err(NotLoaded::Day)?;
        let ToPlay {
            folder,
            time,
            day,
            catalogue,
        } = day;
        let note = RunNote::of(session, start_capital, runs);
        note.write(&folder).map_err(NotLoaded::Folder)?;
        let prepared = Self {
            loaded: Loaded {
                session: PlayerSession {
                    session: session.name.to_owned(),
                    kind: session.kind,
                    date: Text(day.date),
                },
                start_capital,
                runs,
                accounts: own.accounts,
            },
            install_id: own.install_id,
            copied: own.copied,
            dir: DataDir::open(Some(folder.path())).map_err(NotLoaded::Place)?,
            folder,
            time,
            day,
            catalogue,
        };
        Ok((prepared, bars))
    }

    /// The day alone, for whoever plays it.
    pub(crate) fn into_day(self) -> ToPlay {
        ToPlay {
            folder: self.folder,
            time: self.time,
            day: self.day,
            catalogue: self.catalogue,
        }
    }
}

/// What the owner's records say to a process that plays a session. A backtest has none.
#[derive(Default)]
struct OwnRecords {
    install_id: Option<InstallId>,
    copied: Vec<Record>,
    accounts: Vec<AccountRef>,
    /// The first cause since the last Resume, `None` while the platform is not halted.
    halt: Option<HaltCause>,
}

/// It reads a copy, which is gone when this returns.
fn own_records(
    data: &DataDir,
    lock: &InstanceLock,
    folder: &Scratch,
    runs: PlayedWith,
) -> Result<OwnRecords, NotLoaded> {
    let copy = folder.path().join("copy");
    fs::create_dir(&copy).map_err(NotLoaded::Folder)?;
    let copy = DataDir::open(Some(&copy)).map_err(NotLoaded::Place)?;
    copy_files(data, lock, &copy).map_err(NotLoaded::NotCopied)?;
    let reader = Reader::open(&copy).map_err(NotLoaded::NotOpened)?;
    let install_id = reader.owner().map_err(NotLoaded::NotRead)?;
    let accounts = reader.broker_accounts().map_err(NotLoaded::NotRead)?;
    let halts = reader.modes().map_err(NotLoaded::NotRead)?.halts;
    let copied = match runs {
        PlayedWith::Shipped => Vec::new(),
        PlayedWith::Own => what_runs(reader.config_records().map_err(NotLoaded::NotRead)?)?,
    };
    drop(reader);
    fs::remove_dir_all(copy.path()).map_err(NotLoaded::Folder)?;
    Ok(OwnRecords {
        install_id: Some(install_id.ok_or(NotLoaded::NoOwner)?),
        copied,
        accounts,
        halt: halts.first().map(|(cause, _)| *cause),
    })
}

/// What the run takes over of the settings and the definitions of the owner.
fn what_runs(records: Vec<(u64, Record)>) -> Result<Vec<Record>, NotLoaded> {
    let own = Registry::of(&records).map_err(|error| {
        let error = StartError::Definitions(definitions::StartError::OutOfPlace(error));
        NotLoaded::Records(Box::new(error))
    })?;
    can_play(PlayedWith::Own, &own).map_err(NotLoaded::Refused)?;
    Ok(own.copy_of_what_runs(records))
}

/// What a run is made from, `run.json` beside its records (33 §5, point 2): with it and the settings
/// in them the same journal comes again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunNote {
    pub session: String,
    /// The checksum of the session file.
    pub sha256: String,
    pub start_capital: Text<StartCapital>,
    pub currency: Text<CurrencyCode>,
    pub runs: PlayedWith,
    pub seed: u64,
    /// `None`: this is no build that has a name.
    pub build: Option<String>,
    /// Whose fees and abilities the simulated broker has.
    pub simulates: Text<VenueId>,
    /// Whether these abilities were measured at the broker itself (M1b).
    pub is_measured: bool,
}

impl RunNote {
    pub(crate) const FILE: &str = "run.json";

    fn of(session: Session, start_capital: StartCapital, runs: PlayedWith) -> Self {
        // The last line of a session file is `sha256` and the sum of all before it.
        let sum = session.text.trim_end().rsplit(' ').next();
        Self {
            session: session.name.to_owned(),
            sha256: sum.unwrap_or_default().to_owned(),
            start_capital: Text(start_capital),
            currency: Text(start_capital.money().currency()),
            runs,
            seed: SEED,
            build: build_name(BUILD, COMMIT),
            simulates: Text(desk::STANDS_FOR),
            is_measured: false,
        }
    }

    fn write(&self, folder: &Scratch) -> io::Result<()> {
        let text = serde_json::to_string_pretty(self)?;
        fs::write(folder.path().join(Self::FILE), text + "\n")
    }
}

/// Why an accepted LOAD did not load its session, so that the app starts normally.
#[derive(Debug)]
pub(crate) enum NotLoaded {
    /// The platform does not allow it any more, or this build does not play this session so.
    Refused(Refusal),
    /// The process of the LOAD did not end well.
    NotEnded(String),
    /// A folder or a file of the run could not be made or removed.
    Folder(io::Error),
    Place(PathsError),
    /// The owner's database could not be copied.
    NotCopied(io::Error),
    /// The copy could not be opened or read.
    NotOpened(OpenError),
    NotRead(ReadError),
    /// Nobody could sign in to this run.
    NoOwner,
    Day(DayError),
    /// The records of the run could not be opened or begun.
    Records(Box<StartError>),
    /// The simulated broker or its account could not be made.
    NoTrading(String),
}

impl fmt::Display for NotLoaded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Each stands behind "because" in the sentence that the owner reads.
        let copy = "the copy of your database cannot be read";
        let folder = "the folder of the run cannot be used";
        match self {
            Self::Refused(refusal) => refusal.fmt(f),
            Self::NotEnded(error) => write!(f, "Intellect did not end well: {error}"),
            Self::Folder(error) => write!(f, "{folder}: {error}"),
            Self::Place(error) => write!(f, "{folder}: {error}"),
            Self::NotCopied(error) => write!(f, "your database cannot be copied: {error}"),
            Self::NotOpened(error) => write!(f, "{copy}: {error}"),
            Self::NotRead(error) => write!(f, "{copy}: {error}"),
            Self::NoOwner => f.write_str("there is no owner who could sign in"),
            Self::Day(error) => error.fmt(f),
            Self::Records(error) => write!(f, "the records of the run cannot begin: {error}"),
            Self::NoTrading(why) => write!(f, "the simulated broker cannot begin: {why}"),
        }
    }
}

impl std::error::Error for NotLoaded {}

impl NotLoaded {
    /// What the topic `player` says about the LOAD of this session (19 §4).
    pub(crate) fn shown(&self, session: &str) -> Refusal {
        if let Self::Refused(refusal) = self {
            return refusal.clone();
        }
        let evidence = [
            ("session", EvidenceValue::Text(session.to_owned())),
            ("problem", EvidenceValue::Text(self.to_string())),
        ];
        Reason::new(ReasonCode::SessionNotLoaded, evidence).into()
    }
}

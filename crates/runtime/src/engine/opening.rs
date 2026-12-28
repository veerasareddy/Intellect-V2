//! What a start opens before its first thread: the records of the owner, of a run, or the empty ones
//! of a start that failed, and what stands on them (04 §6, steps 1 to 3).

use super::{
    Begun, Core, Job, Parts, Records, StartError, Starting, begin, not_loaded, record_system,
};
use crate::boot::failed::Failed;
use crate::boot::{Around, Linked};
use crate::log;
use crate::market_loop::day::{self, Scratch};
use crate::notify::ToNotify;
use crate::player::desk::Trading;
use crate::player::{Begin, Load, NotLoaded, Prepared, Session};
use crate::trading_core;
use api::envelope::Refusal;
use intellect_core::event::{Event, ModeChanged};
use intellect_core::id::{CommandId, IdSource, IdempotencyKey, RandomIds};
use intellect_core::time::Clock;
use market::registry::Registry;
use std::sync::Arc;
use std::sync::mpsc::SyncSender;
use storage::instance::InstanceLock;
use storage::journal::JournalError;
use storage::paths::DataDir;

pub(super) fn take(dir: &DataDir) -> Result<InstanceLock, StartError> {
    let lock = InstanceLock::take(dir).map_err(JournalError::Instance);
    lock.map_err(StartError::of)
}

/// The trading core of a venue before its first step.
pub(super) type OwnCore = (trading_core::ToCore, trading_core::Parts);

/// A session before its first moment.
pub(super) type Run = (Prepared, day::Bars, Trading);

/// What a start opens the records with.
pub(super) struct Opening<'a> {
    pub dir: &'a DataDir,
    pub clock: &'a Arc<dyn Clock>,
    pub registry: &'a Arc<Registry>,
    pub starting: &'a Starting,
    pub wakes: (&'a SyncSender<Option<Job<Core>>>, &'a ToNotify),
    /// The owner has ended the halt of the start before this one.
    pub resumed: Option<(CommandId, IdempotencyKey)>,
}

/// The records with what stands on them. At most one of `run`, `core` and `failed` is there.
pub(super) struct Opened {
    pub records: Records,
    pub parts: Parts,
    /// The clock of the records.
    pub time: Arc<dyn Clock>,
    pub run: Option<Run>,
    pub core: Option<OwnCore>,
    pub failed: Option<Failed>,
    /// Why the session that was asked for is not played.
    pub why: Option<Refusal>,
    /// The folder of a run or of a start that failed, and the lock on the owner's data.
    pub held: Option<(Arc<Scratch>, InstanceLock)>,
}

impl Opened {
    fn of(records: Records, parts: Parts, clock: &Arc<dyn Clock>) -> Self {
        Self {
            records,
            parts,
            time: Arc::clone(clock),
            run: None,
            core: None,
            failed: None,
            why: None,
            held: None,
        }
    }
}

impl Opening<'_> {
    pub(super) fn open(
        self,
        lock: InstanceLock,
        begin: Begin,
        ids: Box<dyn IdSource>,
    ) -> Result<Opened, StartError> {
        let (linked, why) = match begin {
            Begin::Normal(why) => (None, why),
            Begin::Linked(venue) => (Some(*venue), None),
            Begin::Play(load, session) => match self.open_run(load, session, &lock) {
                Ok((records, parts, prepared, bars, trading)) => {
                    let time = Arc::clone(&prepared.time) as Arc<dyn Clock>;
                    return Ok(Opened {
                        held: Some((Arc::clone(&prepared.folder), lock)),
                        run: Some((prepared, bars, trading)),
                        ..Opened::of(records, parts, &time)
                    });
                }
                Err(error) => {
                    log::mark(None);
                    not_loaded(session.name, &error);
                    (None, Some(error.shown(session.name)))
                }
            },
        };
        let opened = self.open_own(lock, linked, ids);
        let opened = opened.or_else(|error| self.open_empty(error))?;
        Ok(Opened { why, ..opened })
    }

    /// Everything that can fail for the sake of a session comes here, while the owner's own lock is
    /// still in the hand of the caller. So a normal start can follow. Only the threads come later,
    /// as in a normal start.
    fn open_run(
        &self,
        load: Load,
        session: Session,
        lock: &InstanceLock,
    ) -> Result<Begun, NotLoaded> {
        log::mark(Some(session.name));
        let (prepared, bars) = Prepared::new(load, session, self.dir, lock)?;
        begin(prepared, bars, self.wakes, self.clock, self.registry)
    }

    /// After an error everything is closed again.
    fn open_own(
        &self,
        lock: InstanceLock,
        linked: Option<Linked>,
        ids: Box<dyn IdSource>,
    ) -> Result<Opened, StartError> {
        let (dir, clock, (jobs, to_notify)) = (self.dir, self.clock, self.wakes);
        let to_core = trading_core::ToCore::default();
        let wakes = (jobs, to_notify, to_core.clone());
        let mut records = Records::open(lock, dir, self.starting, clock, ids, wakes, Vec::new())?;
        if let Some((command_id, key)) = self.resumed {
            // The data is sound, and only this releases the latch (08 T-FSM-309).
            let event = Event::ModeChanged(ModeChanged::Resume);
            let (journal, by) = (&records.journal, Some(command_id.into()));
            let recorded = record_system(journal, &**clock, &mut records.ids, by, key, event);
            recorded.map_err(StartError::Build)?;
        }
        let parts = Parts::start(&records, dir, clock, clock, self.registry, false)?;
        let around = Around {
            reader: &records.reader,
            journal: &records.journal,
            clock,
        };
        let core = around.restores(
            linked,
            &parts.definitions,
            &parts.modes,
            records.authority.in_force(),
            Registry::shipped().map_err(StartError::Registry)?,
        );
        let core = core.map_err(StartError::Boot)?;
        Ok(Opened {
            core: core.map(|core| (to_core, core)),
            ..Opened::of(records, parts, clock)
        })
    }

    /// Empty records for a start that failed so. The engine on them is halted before anybody can ask
    /// it. Where nothing can stand in, the first error is what is wrong with the data.
    fn open_empty(&self, error: StartError) -> Result<Opened, StartError> {
        let last_before = self.starting.last_before();
        let failed = Failed::of(&error, self.dir, last_before, &**self.clock);
        let Some((failed, place)) = failed else {
            return Err(error);
        };
        let opened = self.stands_in(&failed, &place.dir);
        let Ok((records, parts)) = opened.inspect_err(|other| {
            tracing::error!("nothing can stand in for the data: {other}");
        }) else {
            return Err(error);
        };
        Ok(Opened {
            failed: Some(failed),
            held: Some((place.folder, place.lock)),
            ..Opened::of(records, parts, self.clock)
        })
    }

    fn stands_in(&self, failed: &Failed, dir: &DataDir) -> Result<(Records, Parts), StartError> {
        let (clock, (jobs, to_notify)) = (self.clock, self.wakes);
        let (none, ids) = (Starting::of(None), Box::new(RandomIds));
        let wakes = (jobs, to_notify, trading_core::ToCore::default());
        let records = Records::open(take(dir)?, dir, &none, clock, ids, wakes, Vec::new())?;
        let mut parts = Parts::start(&records, dir, clock, clock, self.registry, true)?;
        parts.modes.halt(failed.cause);
        parts.notify.has_failed(failed.cause, failed.fault.clone());
        Ok((records, parts))
    }
}

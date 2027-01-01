//! How an engine starts (04 §6): it opens its records (`opening`), makes everything that stands on
//! them, and only then starts its threads. A start that fails gives an engine that is halted and
//! says why (`crate::boot::failed`).

use super::opening::{Opened, Opening, OwnCore, Run, take};
use super::{
    Core, Engine, EngineError, Job, Left, REQUESTS, Records, ShutdownError, StartError, Starting,
    ToCore, ToThread, end, leaves_for, not_loaded, preview, stays, version,
};
use crate::boot::Linked;
use crate::boot::failed::{self, Failed};
use crate::config_authority::InForce;
use crate::health::disk::FreeSpace;
use crate::health::{self, Health, ToHealth};
use crate::integrity::Integrity;
use crate::log;
use crate::market_loop::day::{self, Scratch};
use crate::market_loop::{self, Market, Played, Threads};
use crate::mode_controller::ModeController;
use crate::notify::{Queue, ToNotify};
use crate::owner::Owner;
use crate::owner::session::SharedSession;
use crate::owner::store::SecretStore;
use crate::owner_commands::OwnerCommands;
use crate::player::desk::Running;
use crate::player::{self, Begin, Loaded, Restart};
use crate::publisher::Publisher;
use crate::stop::{self, Around, Ending, PlannedStop};
use crate::studio::Studio;
use crate::trades::{self, Newest, Shown, Sources, Trades};
use crate::trading_core;
use api::envelope::{Accepted, Refusal};
use api::ops::session::Reauth;
use api::ops::system::{OwnerState, OwnerStatus};
use api::ops::transport::Topic;
use intellect_core::id::{CommandId, IdSource, IdempotencyKey};
use intellect_core::market_types::MarketSnapshot;
use intellect_core::reason::Reason;
use intellect_core::time::Clock;
use market::registry::Registry;
use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use storage::disk;
use storage::instance::{InstanceLock, LockLook};
use storage::journal::{JournalError, JournalWriter};
use storage::paths::{BUILD, COMMIT, DataDir, build_name};
use storage::read::{Broken, Fault, Reader};

impl Engine {
    /// Starts the engine on this data directory. After an error everything is closed again and
    /// nothing stored was repaired or replaced.
    pub fn start(
        dir: &DataDir,
        clock: Arc<dyn Clock>,
        ids: Box<dyn IdSource>,
        store: Arc<dyn SecretStore>,
    ) -> Result<Self, StartError> {
        Self::start_as(build_name(BUILD, COMMIT), dir, clock, ids, store)
    }

    /// The same for a host that has the lock already: the shell, whose window opens before the data
    /// is checked (04 §6), and the start behind a Restart, which can be told to play a session. One
    /// that cannot be played gives a normal start, and the topic `player` and the log say why
    /// (33 §5). Until this has ended `starting` answers.
    pub fn start_locked(
        lock: InstanceLock,
        starting: &Starting,
        dir: &DataDir,
        clock: Arc<dyn Clock>,
        ids: Box<dyn IdSource>,
        store: Arc<dyn SecretStore>,
        restart: Restart,
    ) -> Result<Self, StartError> {
        let begin = match restart {
            Restart::Normal => Begin::Normal(None),
            Restart::NotLoaded(why) => {
                let why = Refusal::read(&why).inspect_err(|error| {
                    tracing::warn!("why the session is not loaded cannot be read: {error}");
                });
                Begin::Normal(why.ok())
            }
            // Before all else, so that a second start with the same arguments is a normal one.
            Restart::Load(load) if !day::was_asked(dir.path(), &load, clock.ts_ns()) => {
                // The owner has asked for nothing, so the page has nothing to say.
                let why = "no Intellect that has just ended was asked for it";
                not_loaded(&load.session, &why);
                Begin::Normal(None)
            }
            Restart::Load(load) => match player::check(&load) {
                Ok(session) => Begin::Play(load, session),
                Err(refusal) => {
                    not_loaded(&load.session, &refusal);
                    Begin::Normal(Some(refusal))
                }
            },
        };
        Self::start_with(lock, starting, begin, dir, clock, ids, store)
    }

    /// The same as `start` with a venue. The app has none to link before M2.
    pub fn start_linked(
        linked: Linked,
        dir: &DataDir,
        clock: Arc<dyn Clock>,
        ids: Box<dyn IdSource>,
        store: Arc<dyn SecretStore>,
    ) -> Result<Self, StartError> {
        let begin = Begin::Linked(Box::new(linked));
        Self::start_with(
            take(dir)?,
            &Starting::of(None),
            begin,
            dir,
            clock,
            ids,
            store,
        )
    }

    /// The same as `start` as the build of this name.
    pub(crate) fn start_as(
        build: Option<String>,
        dir: &DataDir,
        clock: Arc<dyn Clock>,
        ids: Box<dyn IdSource>,
        store: Arc<dyn SecretStore>,
    ) -> Result<Self, StartError> {
        let (starting, begin) = (Starting::of(build), Begin::Normal(None));
        Self::start_with(take(dir)?, &starting, begin, dir, clock, ids, store)
    }

    /// The owner's data directory stays locked while a session is played, and nothing in it is
    /// opened then: the run has a directory, a clock and ids of its own. Only the sign-in is that
    /// of the owner, on the clock of the computer.
    ///
    /// The error is only for what leaves no engine at all (25 §7).
    pub(crate) fn start_with(
        lock: InstanceLock,
        starting: &Starting,
        begin: Begin,
        dir: &DataDir,
        clock: Arc<dyn Clock>,
        ids: Box<dyn IdSource>,
        store: Arc<dyn SecretStore>,
    ) -> Result<Self, StartError> {
        log::mark(None);
        // It is good for this start alone, whatever comes of it.
        let resumed = day::was_asked_to_resume(dir.path(), clock.ts_ns());
        day::clear(dir.path());
        let registry = Arc::new(Registry::shipped().map_err(StartError::Registry)?);
        let (jobs, queue) = sync_channel(REQUESTS);
        let (to_notify, to_do) = ToNotify::new();
        let opening = Opening {
            dir,
            clock: &clock,
            registry: &registry,
            starting,
            wakes: (&jobs, &to_notify),
            resumed,
        };
        let opened = opening.open(lock, begin, ids)?;
        let ways = Ways {
            jobs,
            queue,
            to_notify,
            to_do,
        };
        let engine = opened.run(ways, dir, clock, registry, store)?;
        tracing::info!("the engine started: {:?}", version(BUILD, COMMIT));
        Ok(engine)
    }

    /// The owner's Resume of a halt from before the end of the start: this process ends, and the
    /// next one does every step again (08 T-FSM-309).
    pub(super) fn resume_the_start(
        &self,
        (id, key): (CommandId, IdempotencyKey),
        reauth: Option<Reauth>,
        halts: u64,
    ) -> Result<Accepted, EngineError> {
        let restart = |password: Result<(), Reason>| {
            // Only the next start can say whether the fault of one that failed is gone. A stop that
            // runs gives this command its first answer.
            match self.failed.is_some() || self.modes.stopping().is_some() {
                true => password?,
                false => self.modes.may_resume(password, halts)?,
            }
            failed::leaves_word(&self.data, &self.modes, (id, key))?;
            let ending = Ending::Restart;
            // It asks about nothing: nobody knows yet what is open, and the owner has just agreed.
            let request = stop::Request { id, key, ending };
            let command_id = self.stop.request(request, None, || false)?;
            Ok(Accepted { command_id })
        };
        let is_asked = || Ok(true);
        self.owner
            .confirmed("safety.resume", reauth, is_asked, restart)
    }
}

/// The ways to the core and to Notify, whose threads start last.
struct Ways {
    jobs: SyncSender<Option<Job<Core>>>,
    queue: Receiver<Option<Job<Core>>>,
    to_notify: ToNotify,
    to_do: Queue,
}

/// What several parts of one engine share.
struct Shared<'a> {
    dir: &'a DataDir,
    /// Of the computer, and `time` that of the records.
    clock: Arc<dyn Clock>,
    time: Arc<dyn Clock>,
    registry: Arc<Registry>,
    modes: ModeController,
    session: SharedSession,
    journal: Arc<JournalWriter>,
    core: ToCore,
    trading: Option<trading_core::ToCore>,
    notify: ToNotify,
    left: Left,
    is_own: bool,
}

impl Opened {
    /// The contracts whose records do not follow from each other. A start reads them once, so what it
    /// has found stands for its run.
    fn in_doubt(&self) -> Vec<Fault> {
        let accounts = self.core.iter().flat_map(|(_, parts)| &parts.returning);
        let exposures = accounts.flat_map(|it| it.restored.account().in_doubt());
        let faults = exposures.map(|exposure| Fault {
            broken: Broken::AllocationMismatch,
            exposure: exposure.clone(),
            count: 1,
        });
        faults.collect()
    }

    /// Starts the threads. Those before the core end by themselves, and those of a run with its
    /// trading core, so everything is closed when a later one does not start.
    fn run(
        self,
        ways: Ways,
        dir: &DataDir,
        clock: Arc<dyn Clock>,
        registry: Arc<Registry>,
        store: Arc<dyn SecretStore>,
    ) -> Result<Engine, StartError> {
        let of_trading = match (&self.core, &self.run) {
            (Some((to_core, _)), _) => Some(to_core.clone()),
            (None, run) => run.as_ref().map(|(.., trades)| trades.to_core()),
        };
        // With a venue the core says when, and a start that failed never finishes.
        if self.core.is_none() && self.failed.is_none() {
            self.parts.modes.start_has_finished();
        }
        let in_doubt = self.in_doubt();
        let notify = self.parts.notify;
        let notify = notify.begin(of_trading.clone(), &ways.to_notify);
        let of_run = self.run.as_ref().and_then(|(it, ..)| it.install_id);
        let of_failed = self.failed.as_ref().map(|it| it.install_id);
        let install_id = of_run.or(of_failed).or(self.records.install_id);
        let in_force = self.records.authority.in_force();
        let loaded = self.run.as_ref().map(|(it, ..)| it.loaded.clone());
        let shared = Shared {
            dir,
            clock,
            time: self.time,
            registry,
            modes: self.parts.modes,
            session: self.parts.session,
            journal: Arc::clone(&self.records.journal),
            core: ToThread::new(ways.jobs),
            trading: of_trading,
            notify: ways.to_notify,
            left: Left::default(),
            is_own: loaded.is_none() && self.failed.is_none(),
        };
        let seen = Newest::default();
        let labels = self.parts.definitions.labels();
        let of_trades = shared.sources(self.parts.pages, in_force.clone(), seen.clone(), labels);
        let stop = Arc::new(shared.planned_stop());
        let studio = Studio::new(self.parts.definitions, Arc::clone(&shared.registry));
        let core = shared.core(self.records, studio, install_id.is_some());
        let (trading, played) = shared.start_trading(self.core, self.run, &seen)?;
        let (days, now) = (Arc::clone(&shared.registry), Arc::clone(&shared.clock));
        let session = shared.session.clone();
        let market = market_loop::start(played, self.why, days, now, in_force, session);
        let market = market.map_err(StartError::Thread)?;
        let thread = thread::Builder::new()
            .name("engine-core".to_owned())
            .spawn(move || core.work(&ways.queue))
            .map_err(StartError::Thread)?;
        let trades = trades::start(of_trades).map_err(StartError::Thread)?;
        let notify = notify.start(ways.to_do).map_err(StartError::Thread)?;
        let health = shared.start_health(self.parts.tables, market.0.clone(), in_doubt)?;
        let integrity = shared.start_integrity()?;
        let running = AllThreads {
            core: (shared.core.clone(), thread),
            notify: (shared.notify.clone(), notify),
            stop: (Arc::clone(&stop), stop.start().map_err(StartError::Thread)?),
            market,
            trades,
            health,
            integrity,
            trading,
            held: self.held,
        };
        let (core, clock) = (shared.core.clone(), Arc::clone(&shared.clock));
        let (owner, words) = Owner::new(core, clock, store, dir, install_id, shared.is_own);
        let owner = Arc::new(owner);
        let engine = shared.engine(running, Arc::clone(&owner), stop, loaded, self.failed);
        // Nobody waits for this thread: the store can wait for a person.
        thread::Builder::new()
            .name("owner-item".to_owned())
            .spawn(move || {
                owner.read_ahead();
                owner.watch(&words);
            })
            .map_err(StartError::Thread)?;
        Ok(engine)
    }
}

impl Shared<'_> {
    /// What the pages of the trades read.
    fn sources(
        &self,
        reader: Reader,
        in_force: InForce,
        market: Newest<MarketSnapshot>,
        labels: BTreeMap<String, String>,
    ) -> Sources {
        Sources {
            reader,
            journal: Arc::clone(&self.journal),
            registry: Arc::clone(&self.registry),
            clock: Arc::clone(&self.time),
            modes: self.modes.clone(),
            session: self.session.clone(),
            view: self.trading.as_ref().map(trading_core::ToCore::view),
            in_force,
            market,
            core: self.core.clone(),
            labels,
        }
    }

    fn planned_stop(&self) -> PlannedStop {
        let (data, left) = (self.dir.path().to_owned(), Arc::clone(&self.left));
        PlannedStop::new(Around {
            modes: self.modes.clone(),
            registry: Arc::clone(&self.registry),
            time: Arc::clone(&self.time),
            clock: Arc::clone(&self.clock),
            core: self.trading.clone(),
            is_played: !self.is_own,
            leaves_for: leaves_for(self.core.clone(), data.clone(), Arc::clone(&left)),
            stays: stays(data, left),
        })
    }

    fn core(&self, records: Records, studio: Studio, has_owner: bool) -> Core {
        let state = match has_owner {
            true => OwnerState::Present,
            false => OwnerState::None,
        };
        Core {
            modes: self.modes.clone(),
            authority: records.authority,
            studio,
            reader: records.reader,
            journal: records.journal,
            clock: Arc::clone(&self.time),
            ids: records.ids,
            registry: Arc::clone(&self.registry),
            owner: OwnerStatus {
                state,
                earlier_install: false,
                setup_due: true,
            },
            session: self.session.clone(),
            config: Publisher::new(Topic::Config.to_string()),
            studio_topic: Publisher::new(Topic::Studio.to_string()),
            events: Publisher::new(Topic::Events.to_string()),
            said: 0,
            next_subscriber: 0,
            notify: self.notify.clone(),
            trading: self.trading.clone().filter(|_| self.is_own),
        }
    }

    /// The trading core of a venue or of a session, and what the market plays of the latter.
    fn start_trading(
        &self,
        own: Option<OwnCore>,
        run: Option<Run>,
        seen: &Newest<MarketSnapshot>,
    ) -> Result<(Option<Running>, Option<Played>), StartError> {
        if let Some((to_core, parts)) = own {
            let running = Running::start(to_core, parts).map_err(StartError::Thread)?;
            return Ok((Some(running), None));
        }
        let Some((prepared, bars, trades)) = run else {
            return Ok((None, None));
        };
        let (reader, running) = trades.start().map_err(StartError::Thread)?;
        let (journal, modes) = (Arc::clone(&self.journal), Some(self.modes.clone()));
        let shown = Box::new(Shown::to(reader, seen));
        Ok((Some(running), Some((prepared, bars, journal, shown, modes))))
    }

    fn start_health(
        &self,
        reader: Reader,
        market: ToThread<Market>,
        in_doubt: Vec<Fault>,
    ) -> Result<(ToHealth, JoinHandle<()>), StartError> {
        let (to_health, jobs) = health::way();
        let free_space = FreeSpace::start(
            Box::new(disk::free_bytes),
            self.dir.path().to_owned(),
            self.modes.clone(),
        );
        let health = Health::new(health::Parts {
            journal: Arc::clone(&self.journal),
            reader,
            modes: self.modes.clone(),
            core: self.trading.clone(),
            in_doubt,
            market,
            notify: self.notify.clone(),
            session: self.session.clone(),
            clock: Arc::clone(&self.clock),
            time: Arc::clone(&self.time),
            is_played: !self.is_own,
            registry: Arc::clone(&self.registry),
            data: self.dir.path().to_owned(),
            lock: LockLook::of(self.dir),
            free_space: free_space.map_err(StartError::Thread)?,
        });
        let thread = health.start(jobs).map_err(StartError::Thread)?;
        Ok((to_health, thread))
    }
    /// The hourly check of the owner's data alone: a played session has a folder of its own, and a
    /// start that failed has halted already.
    fn start_integrity(&self) -> Result<Option<Integrity>, StartError> {
        let integrity = self
            .is_own
            .then(|| Integrity::start(self.dir.clone(), self.modes.clone()));
        integrity.transpose().map_err(StartError::Thread)
    }

    fn engine(
        self,
        threads: AllThreads,
        owner: Arc<Owner>,
        stop: Arc<PlannedStop>,
        loaded: Option<Loaded>,
        failed: Option<Failed>,
    ) -> Engine {
        let commands = OwnerCommands::new(self.trading, self.modes.clone());
        Engine {
            owner,
            core: self.core,
            market: threads.market.0.clone(),
            trades: threads.trades.0.clone(),
            health: threads.health.0.clone(),
            notify: self.notify,
            modes: self.modes,
            session: self.session,
            registry: self.registry,
            end: Arc::new(LazyLock::new(Box::new(move || threads.end()))),
            ended: OnceLock::new(),
            loaded,
            failed,
            data: self.dir.path().to_owned(),
            control: Mutex::default(),
            commands,
            previews: preview::Previews::of(self.dir.path().to_owned()),
            stop,
            left: self.left,
        }
    }
}

/// Every thread that the end of the engine waits for, each with the way to it.
struct AllThreads {
    core: (ToCore, JoinHandle<Result<(), JournalError>>),
    notify: (ToNotify, JoinHandle<()>),
    stop: (Arc<PlannedStop>, JoinHandle<()>),
    market: (ToThread<Market>, Threads),
    trades: (ToThread<Trades>, JoinHandle<()>),
    health: (ToHealth, JoinHandle<()>),
    integrity: Option<Integrity>,
    trading: Option<Running>,
    held: Option<(Arc<Scratch>, InstanceLock)>,
}

impl AllThreads {
    fn end(self) -> Result<(), ShutdownError> {
        self.market.1.wait_for_no_commit();
        // It reads the journal and asks the core, so it ends before them. A panic of it is in the
        // log, and it has nothing that the others need.
        self.stop.0.end();
        let _ = self.stop.1.join();
        // The same holds for this one. It has nothing in its hands that must be kept.
        self.health.0.end();
        let _ = self.health.1.join();
        // Its check reads the file, so it ends before the journal.
        drop(self.integrity);
        // Its reader closes before the journal, and it waits for neither of the two.
        let _ = self.trades.0.0.send(None);
        let _ = self.trades.1.join();
        let ended = end(self.market, self.trading, self.notify, self.core);
        // The folder of the run, and then the lock on the owner's data.
        drop(self.held);
        ended
    }
}

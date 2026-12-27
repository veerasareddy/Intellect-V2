//! The engine handle: starts and ends the engine, answers the operations of the contract and
//! publishes its topics (19 §1, §5). The headless binary and the shell call it and nothing else.
//!
//! One core thread owns the ConfigAuthority and everything that changes. The requests reach it
//! through a bounded queue and are handled one at a time, in the order of their arrival. The
//! journal writer is the second thread. Two more have the market data (`market_loop`). What the
//! sign-in has to wait for is done by the threads of the callers (`owner`).
//!
//! An engine that plays a session is the same one with other records, another clock and a feed
//! (`player`).

mod preview;
mod settings;
mod starting;

use crate::config_authority::{self, Answer, ConfigAuthority, Fault};
use crate::definitions::{self, Definition, Definitions};
use crate::failure;
use crate::health::{self, Health, ToHealth};
use crate::log;
use crate::market_loop::{self, Drive, Market, Threads, day, shown_time};
use crate::mode_controller::{Action, ModeController, halted_by};
use crate::notify::{self, Inbox, Notify, ToNotify};
use crate::owner::recovery::{self, When};
use crate::owner::session::SharedSession;
use crate::owner::store::{SecretStore, StoreError};
use crate::owner::{Owner, SecretError};
use crate::owner_commands::OwnerCommands;
use crate::player::desk::{OfRun, Running, Trading};
use crate::player::{
    self, Begin, Control, Load, Loaded, NotLoaded, Prepared, Restart, SEED, Session,
};
use crate::preview::PreviewError;
use crate::publisher::Publisher;
use crate::stop::{self, Around, Ending, NO_ANSWER, PlannedStop};
use crate::studio::Studio;
use crate::trades::{self, Newest, Shown, Sources, Trades};
use crate::trading_core;
use crate::trading_core::owner::Word;
use api::contract_version::CONTRACT_VERSION;
use api::envelope::{Accepted, CommandEnvelope, Refusal, canonical_text, read_request};
use api::ops::config::{ConfigOutcome, ConfigSectionRequest};
use api::ops::player::is_served_while_played;
use api::ops::system::{
    DataState, OwnerState, OwnerStatus, PlayedSession, SystemStatus, SystemStatusRequest,
    SystemVersion, SystemVersionRequest,
};
use api::ops::transport::Topic;
use api::ops::{Kind, OPERATIONS, Operation};
use api::read::config::{ConfigReadError, schema, section};
use api::read::events::journal_event;
use api::read::overview::no_venue_linked;
use api::read::trades::TradesError;
use api::types::market::{PlayedWith, PlayerControl, PlayerSession};
use api::types::studio::{
    DefinitionRequest, DefinitionsRequest, StudioCreated, StudioRestore, StudioTemplates,
};
use api::types::system::{AckAlert, AlertsRequest, DashboardSummary, SafetyResume, StopRequest};
use api::types::text::NoFields;
use api::types::trading::{
    AssignExecution, Flatten, JournalEvent, LimitExit, RecentEvents, SetPolicy,
};
use intellect_core::event::{
    Event, LinkedId, OwnerProfileChanged, Record, Stream, UpdateStateChanged,
};
use intellect_core::id::{
    CommandId, EventId, IdError, IdSource, IdempotencyKey, InstallId, SeededIds,
};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use market::registry::{Registry, RegistryError};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt;
use std::io;
use std::mem;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use storage::boot::update::{self, UpdateError};
use storage::boot::{self, IntegrityError};
use storage::journal::{CHECKPOINT_THRESHOLD, JournalError, JournalWriter};
use storage::open::OpenError;
use storage::paths::{BUILD, COMMIT, build_name};
use storage::read::{ReadError, Reader};
use trading::signal::plan::Capacity;
use uuid::Uuid;

// What a caller of `start` needs. The shell depends on no crate that defines them (04 §3).
pub use intellect_core::id::RandomIds;
pub use intellect_core::time::{Clock, MonoNs, SystemClock, TsNs};
pub use starting::Starting;
pub use storage::instance::{InstanceError, InstanceLock, RaiseAnswer, wait_for_answer};
pub use storage::paths::DataDir;

/// How many requests can wait for the core. A caller waits for room when there is none.
const REQUESTS: usize = 64;

/// How many records the snapshot of the topic `events` has (19 §5).
const EVENTS: u32 = 150;

/// Work for the thread that owns `T`. It sends its result to the caller itself.
pub(crate) type Job<T> = Box<dyn FnOnce(&mut T) + Send>;

/// How the engine ended. The first use ends it, and every other one waits for that and gets the
/// same.
type End =
    LazyLock<Result<(), ShutdownError>, Box<dyn FnOnce() -> Result<(), ShutdownError> + Send>>;

/// The running engine. Dropping it is a shutdown.
pub struct Engine {
    core: ToCore,
    market: ToThread<Market>,
    trades: ToThread<Trades>,
    health: ToHealth,
    notify: ToNotify,
    /// It is asked here and never through the core, which can wait for the journal.
    modes: ModeController,
    session: SharedSession,
    /// For the times in the history of the settings.
    registry: Arc<Registry>,
    end: Arc<End>,
    /// How it ended after a planned stop, which waits for that no longer than `NO_ANSWER`.
    ended: OnceLock<Result<(), ShutdownError>>,
    owner: Arc<Owner>,
    /// The session that is played, `None` after a normal start.
    loaded: Option<Loaded>,
    control: Mutex<Control>,
    commands: OwnerCommands,
    previews: preview::Previews,
    stop: Arc<PlannedStop>,
    left: Left,
}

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

    /// The same as `start` as the build of this name.
    pub(crate) fn start_as(
        build: Option<String>,
        dir: &DataDir,
        clock: Arc<dyn Clock>,
        ids: Box<dyn IdSource>,
        store: Arc<dyn SecretStore>,
    ) -> Result<Self, StartError> {
        let lock = InstanceLock::take(dir).map_err(JournalError::Instance);
        let lock = lock.map_err(StartError::of)?;
        let (starting, begin) = (Starting::of(build), Begin::Normal(None));
        Self::start_with(lock, &starting, begin, dir, clock, ids, store)
    }

    /// The owner's data directory stays locked while a session is played, and nothing in it is
    /// opened then: the run has a directory, a clock and ids of its own. Only the sign-in is that
    /// of the owner, on the clock of the computer.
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
        day::clear(dir.path());
        let registry = Arc::new(Registry::shipped().map_err(StartError::Registry)?);
        let (jobs, queue) = sync_channel(REQUESTS);
        let (to_notify, to_do) = ToNotify::new();
        let (run, why) = match begin {
            Begin::Normal(why) => (None, why),
            Begin::Play(load, session) => {
                let wakes = (&jobs, &to_notify);
                match begin_run(load, session, dir, &lock, wakes, &clock, &registry) {
                    Ok(run) => (Some(run), None),
                    Err(error) => {
                        log::mark(None);
                        not_loaded(session.name, &error);
                        (None, Some(error.shown(session.name)))
                    }
                }
            }
        };
        let (records, parts, time, run, held) = match run {
            Some((records, parts, prepared, bars, trading)) => {
                let time = Arc::clone(&prepared.time) as Arc<dyn Clock>;
                let held = (Arc::clone(&prepared.folder), lock);
                (
                    records,
                    parts,
                    time,
                    Some((prepared, bars, trading)),
                    Some(held),
                )
            }
            None => {
                let time = Arc::clone(&clock);
                // No trading core runs yet (M1-50).
                let wake = (&jobs, &to_notify, trading_core::ToCore::default());
                let records = Records::open(lock, dir, starting, &time, ids, wake, Vec::new())?;
                let parts = Parts::start(&records, dir, &time, &clock, &registry, false)?;
                (records, parts, time, None, None)
            }
        };
        let Parts {
            session,
            modes,
            definitions,
            mut notify,
            tables,
        } = parts;
        notify.core = run.as_ref().map(|(.., trades)| trades.to_core());
        let notify = Notify::begin(notify, &to_notify).map_err(StartError::Alerts)?;
        let loaded = run.as_ref().map(|(prepared, ..)| prepared.loaded.clone());
        let of_run = run.as_ref().and_then(|(prepared, ..)| prepared.install_id);
        let install_id = of_run.or(records.install_id);
        let in_force = records.authority.in_force();
        let state = match install_id {
            Some(_) => OwnerState::Present,
            None => OwnerState::None,
        };
        let journal = Arc::clone(&records.journal);
        let to_core = ToThread::new(jobs);
        let (to_health, health_jobs) = health::way();
        let observes = (Arc::clone(&journal), Arc::clone(&time), modes.clone());
        let left = Left::default();
        let of_trading = run.as_ref().map(|(.., trades)| trades.to_core());
        let seen = Newest::default();
        let of_trades = Sources {
            reader: open_reader(run.as_ref().map_or(dir, |(prepared, ..)| &prepared.dir))?,
            journal: Arc::clone(&journal),
            registry: Arc::clone(&registry),
            clock: Arc::clone(&time),
            modes: modes.clone(),
            session: session.clone(),
            view: of_trading.as_ref().map(trading_core::ToCore::view),
            in_force: in_force.clone(),
            market: seen.clone(),
            core: to_core.clone(),
            labels: definitions.labels(),
        };
        let commands = OwnerCommands::new(of_trading.clone(), modes.clone());
        let stop = Arc::new(PlannedStop::new(Around {
            modes: modes.clone(),
            registry: Arc::clone(&registry),
            time: Arc::clone(&time),
            clock: Arc::clone(&clock),
            core: of_trading.clone(),
            is_played: loaded.is_some(),
            leaves_for: leaves_for(to_core.clone(), dir.path().to_owned(), Arc::clone(&left)),
            stays: stays(dir.path().to_owned(), Arc::clone(&left)),
        }));
        let core = Core {
            modes: modes.clone(),
            authority: records.authority,
            studio: Studio::new(definitions, Arc::clone(&registry)),
            reader: records.reader,
            journal: records.journal,
            clock: time,
            ids: records.ids,
            registry: Arc::clone(&registry),
            owner: OwnerStatus {
                state,
                earlier_install: false,
            },
            session: session.clone(),
            config: Publisher::new(Topic::Config.to_string()),
            studio_topic: Publisher::new(Topic::Studio.to_string()),
            events: Publisher::new(Topic::Events.to_string()),
            said: 0,
            next_subscriber: 0,
            notify: to_notify.clone(),
        };
        // Before the core: these threads end by themselves, and those of a run with `trading`, so
        // everything is closed when the core does not start.
        let mut trading = None;
        let run = match run {
            Some((prepared, bars, trades)) => {
                let (reader, running) = trades.start().map_err(StartError::Thread)?;
                trading = Some(running);
                Some((
                    prepared,
                    bars,
                    journal,
                    Box::new(Shown::to(reader, &seen)) as Box<_>,
                    Some(modes.clone()),
                ))
            }
            None => None,
        };
        let (now, of_market) = (Arc::clone(&clock), session.clone());
        let of_days = Arc::clone(&registry);
        let market = market_loop::start(run, why, of_days, now, in_force, of_market);
        let (market, market_threads) = market.map_err(StartError::Thread)?;
        let thread = thread::Builder::new()
            .name("engine-core".to_owned())
            .spawn(move || core.work(&queue))
            .map_err(StartError::Thread)?;
        let core = (to_core.clone(), thread);
        let (trades, trades_thread) = trades::start(of_trades).map_err(StartError::Thread)?;
        let end_trades = trades.clone();
        let notifies = notify.start(to_do).map_err(StartError::Thread)?;
        let alerts = (to_notify.clone(), notifies);
        let (journal, time, of_modes) = observes;
        let health = Health::new(health::Parts {
            journal,
            reader: tables,
            modes: of_modes,
            core: of_trading,
            market: market.clone(),
            notify: to_notify.clone(),
            session: session.clone(),
            clock: Arc::clone(&clock),
            time,
            is_played: loaded.is_some(),
            registry: Arc::clone(&registry),
            data: dir.path().to_owned(),
        });
        let health = health.start(health_jobs).map_err(StartError::Thread)?;
        let ends_health = to_health.clone();
        let ended = (market.clone(), market_threads);
        let stop_ends = Arc::clone(&stop);
        let stop_thread = stop.start().map_err(StartError::Thread)?;
        let offers_codes = loaded.is_none();
        let (owner, words) =
            Owner::new(to_core.clone(), clock, store, dir, install_id, offers_codes);
        let engine = Self {
            owner: Arc::new(owner),
            core: to_core,
            market,
            trades,
            health: to_health,
            notify: to_notify,
            modes,
            session,
            registry,
            end: Arc::new(LazyLock::new(Box::new(move || {
                ended.1.wait_for_no_commit();
                // It reads the journal and asks the core, so it ends before them. A panic of it is
                // in the log, and it has nothing that the others need.
                stop_ends.end();
                let _ = stop_thread.join();
                // The same holds for this one. It has nothing in its hands that must be kept.
                ends_health.end();
                let _ = health.join();
                // Its reader closes before the journal, and it waits for neither of the two.
                let _ = end_trades.0.send(None);
                let _ = trades_thread.join();
                let ended = end(ended, trading, alerts, core);
                // The folder of the run, and then the lock on the owner's data.
                drop(held);
                ended
            }))),
            ended: OnceLock::new(),
            loaded,
            control: Mutex::default(),
            commands,
            previews: preview::Previews::of(dir.path().to_owned()),
            stop,
            left,
        };
        let owner = Arc::clone(&engine.owner);
        // Nobody waits for this thread: the store can wait for a person.
        thread::Builder::new()
            .name("owner-item".to_owned())
            .spawn(move || {
                owner.read_ahead();
                owner.watch(&words);
            })
            .map_err(StartError::Thread)?;
        tracing::info!("the engine started: {:?}", version(BUILD, COMMIT));
        Ok(engine)
    }

    /// Answers one request, `{"op": <name of the operation>, "request": <its body>}`. The body is
    /// the request of a query or the envelope of a command. A refusal is an answer too; an error
    /// says that there is none.
    pub fn dispatch(&self, request: &str) -> Result<String, EngineError> {
        self.dispatch_since(request, self.halts())
    }

    /// How many halts this run has had, for `dispatch_since`.
    pub fn halts(&self) -> u64 {
        self.modes.halts()
    }

    /// The same for a request that has waited. `halts` is the number from when it came, so a Resume
    /// among them ends no halt that is newer than itself.
    pub fn dispatch_since(&self, request: &str, halts: u64) -> Result<String, EngineError> {
        match self.answer(OPERATIONS, request, halts) {
            Err(EngineError::Refused(refusal)) => written(&refusal),
            answer => answer,
        }
    }

    /// Only what `operations` declares is answered. The session comes first, then whether a session
    /// is played, then the shape, so a locked app says nothing about any of them (19 §1).
    fn answer(
        &self,
        operations: &[Operation],
        request: &str,
        halts: u64,
    ) -> Result<String, EngineError> {
        // The journal is closed, so nothing that is asked now could be done.
        if self.stop.is_over() {
            return Err(EngineError::Stopped);
        }
        let request: Value = serde_json::from_str(request)
            .map_err(|error| Refusal::invalid_shape("request", &error.to_string()))?;
        let named = request.get("op").and_then(Value::as_str);
        let operation = operations.iter().find(|one| Some(one.name) == named);
        if let Some(operation) = operation {
            if !self.is_free(operation, &request) {
                let name = operation.name;
                // An open page asks for prices and option figures again and again by itself.
                let is_no_use = operation.kind != Kind::Command && operation.owner == "MarketHub";
                if operation.owner == "ModeController" {
                    self.session.used_for(name)?;
                } else {
                    self.core.ask(move |core| match is_no_use {
                        true => core.check_session(name),
                        false => core.use_session(name),
                    })??;
                }
            }
            self.check_loaded(operation, &request)?;
        }
        let Request { op, request } = read_request(request)?;
        let answer = match operation.map(|one| one.name) {
            Some("system.version") => {
                let SystemVersionRequest {} = read_request(request)?;
                return written(&self.core.ask(|_| version(BUILD, COMMIT))?);
            }
            Some("system.status") => {
                let SystemStatusRequest {} = read_request(request)?;
                let session = self.loaded.as_ref().map(|loaded| PlayedSession {
                    session: loaded.session.session.clone(),
                    kind: loaded.session.kind,
                });
                return written(&self.core.ask(|core| core.status(session))?);
            }
            Some("system.shutdown") => {
                return written(&self.stops(Ending::Quit, CommandEnvelope::read(request)?)?);
            }
            Some("system.restart") => {
                return written(&self.stops(Ending::Restart, CommandEnvelope::read(request)?)?);
            }
            Some("system.answer_stop") => {
                let CommandEnvelope {
                    command_id,
                    idempotency_key: key,
                    body,
                } = CommandEnvelope::read(request)?;
                let command_id = self.stop.answer(command_id, key, &body)?;
                return written(&Accepted { command_id });
            }
            Some("owner.create") => {
                return written(&self.owner.create(CommandEnvelope::read(request)?)?);
            }
            Some("session.login") => {
                return written(&self.owner.login(CommandEnvelope::read(request)?)?);
            }
            Some("session.logout") => {
                return written(&self.owner.logout(CommandEnvelope::read(request)?)?);
            }
            Some("owner.confirm_recovery_code") => {
                let command = CommandEnvelope::read(request)?;
                return written(&self.owner.confirm_recovery_code(command)?);
            }
            Some("owner.set_password") => {
                return written(&self.owner.set_password(CommandEnvelope::read(request)?)?);
            }
            Some("owner.recover") => {
                return written(&self.owner.recover(CommandEnvelope::read(request)?)?);
            }
            Some("owner.new_recovery_code") => {
                let command = CommandEnvelope::read(request)?;
                return written(&self.owner.new_recovery_code(command)?);
            }
            Some("owner.finish_setup") => {
                return written(&self.modes.finish_setup(CommandEnvelope::read(request)?)?);
            }
            Some("config.schema") => {
                let NoFields {} = read_request(request)?;
                return written(&schema());
            }
            Some("config.section") => {
                let ConfigSectionRequest { section: name } = read_request(request)?;
                return match self
                    .core
                    .ask(move |core| section(&mut core.reader, &name))?
                {
                    Ok(section) => written(&section),
                    Err(ConfigReadError::UnknownSection(name)) => {
                        Err(Refusal::unknown_id("section", name).into())
                    }
                    Err(error) => {
                        let error = EngineError::NotRead(error);
                        tracing::error!("{error}");
                        Err(error)
                    }
                };
            }
            Some("config.save_draft") => {
                let command = CommandEnvelope::read(request)?;
                self.of_authority(|authority| authority.save_draft(command))?
            }
            Some("config.validate") => self.validate(CommandEnvelope::read(request)?)?,
            Some("config.import") => {
                let command = CommandEnvelope::read(request)?;
                self.of_authority(|authority| authority.import(command))?
            }
            Some("config.apply") => self.apply(CommandEnvelope::read(request)?)?,
            Some("config.rollback") => self.rollback(CommandEnvelope::read(request)?)?,
            Some("config.versions") => {
                let NoFields {} = read_request(request)?;
                return written(&self.versions()?);
            }
            Some("config.export") => {
                let NoFields {} = read_request(request)?;
                return written(&self.export()?);
            }
            Some("mode.get") => {
                let NoFields {} = read_request(request)?;
                return written(&self.modes.mode());
            }
            Some("mode.set_dry_run") => {
                return written(&self.modes.set_dry_run(CommandEnvelope::read(request)?)?);
            }
            Some("mode.set_kill_switch") => {
                let command = CommandEnvelope::read(request)?;
                return written(&self.modes.set_kill_switch(command)?);
            }
            Some("safety.state") => {
                let NoFields {} = read_request(request)?;
                return written(&self.modes.safety());
            }
            Some("safety.resume") => {
                let command = CommandEnvelope::<SafetyResume>::read(request)?;
                return written(&self.resume(command, halts)?);
            }
            Some("alerts.inbox") => {
                let asked: AlertsRequest = read_request(request)?;
                let page = self.notify.ask(move |notify| notify.page(&asked))?;
                return written(&page.map_err(not_read)?);
            }
            Some("alerts.ack") => {
                let command = CommandEnvelope::<AckAlert>::read(request)?;
                let done = self
                    .notify
                    .ask(move |notify| notify.acknowledges(command))??;
                return written(&done);
            }
            Some("health.summary") => {
                let NoFields {} = read_request(request)?;
                return written(&self.health.ask(|health| health.summary())?);
            }
            Some("health.invariants") => {
                let NoFields {} = read_request(request)?;
                return written(&self.health.ask(|health| health.invariants())?);
            }
            Some("health.latency") => {
                let NoFields {} = read_request(request)?;
                return written(&self.health.ask(|health| health.latency())?);
            }
            Some("doctor.run") => {
                return written(&self.run_doctor(CommandEnvelope::read(request)?)?);
            }
            Some("doctor.report") => {
                let NoFields {} = read_request(request)?;
                return written(&self.health.ask(|health| health.report())?);
            }
            Some("studio.catalogue") => {
                let NoFields {} = read_request(request)?;
                return written(&self.core.ask(|core| core.studio.definitions.catalogue())?);
            }
            Some("studio.templates") => {
                let NoFields {} = read_request(request)?;
                let templates = self.core.ask(|core| core.studio.definitions.templates())?;
                return written(&StudioTemplates { templates });
            }
            Some("studio.definitions") => {
                let asked: DefinitionsRequest = read_request(request)?;
                let list = self
                    .core
                    .ask(move |core| core.studio.list(&core.reader, &asked))?;
                return written(&list.map_err(not_read)?);
            }
            Some("studio.definition") => return self.of_definition(request, Studio::detail),
            Some("studio.archive_impact") => return self.of_definition(request, Studio::impact),
            Some("studio.create") => return self.make(request, Definitions::create),
            Some("studio.duplicate") => return self.make(request, Definitions::duplicate),
            Some("studio.save_draft") => return self.edit(request, Definitions::save_draft),
            Some("studio.rename") => return self.edit(request, Definitions::rename),
            Some("studio.discard_draft") => return self.edit(request, Definitions::discard_draft),
            Some("studio.pause") => return self.edit(request, Definitions::pause),
            Some("studio.archive") => return self.edit(request, Definitions::archive),
            // No provider is linked and no trade is open in this build.
            Some("studio.validate") => {
                return self.edit(request, |own, command| {
                    own.validate(command, Capacity::NoLimit, &[])
                });
            }
            Some("studio.resume") => {
                let command = CommandEnvelope::read(request)?;
                let done = self.core.ask(|core| {
                    let permitted = core.modes.permits(Action::StudioStart);
                    core.studio(|own| own.resume(command, permitted, Capacity::NoLimit, &[]))
                })??;
                return written(&Accepted {
                    command_id: done.command_id,
                });
            }
            Some("studio.preview") => {
                return written(&*self.preview(CommandEnvelope::read(request)?)?);
            }
            Some("studio.apply") => {
                let command = CommandEnvelope::read(request)?;
                let done = self.core.ask(|core| {
                    let permitted = core.modes.permits(Action::StudioStart);
                    core.studio(|own| own.apply(command, permitted, Capacity::NoLimit, &[]))
                })??;
                return written(&Accepted {
                    command_id: done.command_id,
                });
            }
            Some("studio.restore") => return self.restore(CommandEnvelope::read(request)?),
            Some("market.quotes") => return self.of_market(request, Market::quotes),
            Some("market.expiries") => return self.of_market(request, Market::expiries),
            Some("market.chain") => return self.of_market(request, Market::chain),
            Some("market.bars") => return self.of_market(request, Market::bars),
            Some("market.feed_health") => return self.of_market(request, Market::feed_health),
            Some("market.history_readiness") => {
                return self.of_market(request, Market::history_readiness);
            }
            Some("market.intelligence") => return self.of_market(request, Market::intelligence),
            Some("market.strikes") => return self.of_market(request, Market::strikes),
            Some("market.context" | "tracking.market_context") => {
                return self.of_market(request, Market::context);
            }
            Some("positions.list") => {
                let NoFields {} = read_request(request)?;
                return written(&self.trades.ask(Trades::positions)??);
            }
            Some("positions.limit_exit") => return self.owner_orders::<LimitExit>(request),
            Some("positions.flatten") => return self.owner_orders::<Flatten>(request),
            Some("positions.set_policy") => return self.owner_orders::<SetPolicy>(request),
            Some("positions.assign_execution") => {
                return self.owner_orders::<AssignExecution>(request);
            }
            Some("positions.flatten_all") => {
                let command = CommandEnvelope::read(request)?;
                return written(&self.commands.flatten_all(command)?);
            }
            Some("orders.preflight") => {
                let command = CommandEnvelope::read(request)?;
                return written(&*self.commands.preflight(command)?);
            }
            Some("orders.place") => {
                let command = CommandEnvelope::read(request)?;
                return written(&self.commands.place(command)?);
            }
            Some("orders.modify") => {
                let command = CommandEnvelope::read(request)?;
                return written(&self.commands.modify(command)?);
            }
            Some("orders.cancel") => {
                let command = CommandEnvelope::read(request)?;
                return written(&self.commands.cancel(command)?);
            }
            Some("orders.cancel_all") => {
                let command = CommandEnvelope::read(request)?;
                return written(&self.commands.cancel_all(command)?);
            }
            Some("orders.trace") => return self.of_trades(request, Trades::order_trace),
            Some("orders.owner_resolution") => {
                let command = CommandEnvelope::read(request)?;
                return written(&self.commands.resolve(&self.owner, command)?);
            }
            Some("portfolio.summary") => {
                let NoFields {} = read_request(request)?;
                return written(&self.trades.ask(Trades::portfolio)??);
            }
            Some("dashboard.summary") => {
                let NoFields {} = read_request(request)?;
                return written(&self.dashboard()?);
            }
            Some("venues.list") => {
                let NoFields {} = read_request(request)?;
                return written(&no_venue_linked());
            }
            Some("risk.settings") => return self.of_trades(request, Trades::risk_settings),
            Some("stats.single") => return self.of_trades(request, Trades::statistics),
            Some("portfolio.growth") => return self.of_trades(request, Trades::growth),
            Some("trades.list") => return self.of_trades(request, Trades::list),
            Some("trades.get") => return self.of_trades(request, Trades::trade),
            Some("trades.timeline") => return self.of_trades(request, Trades::timeline),
            Some("receipts.get") => return self.of_trades(request, Trades::receipt),
            Some("scanners.list") => return self.of_trades(request, Trades::scanners),
            Some("signals.tape") => return self.of_trades(request, Trades::tape),
            Some("decisions.list") => return self.of_trades(request, Trades::decisions),
            Some("decisions.get") => return self.of_trades(request, Trades::decision),
            Some("trades.study") => {
                let ask = |contract, fills| {
                    self.ask_market(move |market| market.window(&contract, fills))
                };
                return written(&trades::study(&self.trades, read_request(request)?, ask)?);
            }
            Some("player.sessions") => {
                let NoFields {} = read_request(request)?;
                return written(&player::sessions());
            }
            Some("player.control") => {
                return written(&self.control(CommandEnvelope::read(request)?)?);
            }
            _ => {
                let problem = format!("no operation `{op}`");
                return Err(Refusal::invalid_shape("op", &problem).into());
            }
        };
        match &*answer {
            Answer::DraftSaved(saved) => written(saved),
            Answer::Checked(checked) => written(checked),
            Answer::Accepted(accepted) => written(accepted),
            Answer::Refused(refused) => {
                Err(Refusal::new(refused.reason_code, refused.evidence.clone()).into())
            }
        }
    }

    /// `doctor.run`. The secret store can wait for a person, so nobody waits for the checks: the
    /// report comes with the topic `health` and stands in `doctor.report`.
    fn run_doctor(&self, command: CommandEnvelope<NoFields>) -> Result<Accepted, EngineError> {
        let key = command.idempotency_key;
        if self.health.ask(move |health| health.may_run(key))? {
            let (owner, health) = (Arc::clone(&self.owner), self.health.clone());
            let work = move || {
                let store = owner.check_store();
                // The engine can have ended meanwhile, and nobody asks any more.
                let _ = health.ask(move |health| health.doctor_has_found(store));
            };
            let begun = thread::Builder::new().name("doctor".to_owned()).spawn(work);
            if let Err(error) = begun {
                tracing::error!("no thread for Doctor: {error}");
                let refused = Err(StoreError::Refused);
                self.health
                    .ask(move |health| health.doctor_has_found(refused))?;
            }
        }
        Ok(Accepted {
            command_id: command.command_id,
        })
    }

    /// Whether a locked app serves this request. Of `player.control` it serves only the way out of
    /// a session, for an owner who has forgotten the password (33 §5, point 4). As long as there is
    /// no owner nobody can sign in, and Quit stops the app all the same (19 §4).
    fn is_free(&self, operation: &Operation, request: &Value) -> bool {
        match operation.name {
            "player.control" => self.loaded.is_some() && action(request) == Some("LEAVE"),
            "system.shutdown" => !self.has_owner(),
            _ => operation.while_locked,
        }
    }

    /// The journal of a run says nothing about the owner, and without one no session is played.
    fn has_owner(&self) -> bool {
        self.loaded.is_some() || self.modes.has_owner()
    }

    /// `system.shutdown` and `system.restart`.
    fn stops(
        &self,
        ending: Ending,
        command: CommandEnvelope<StopRequest>,
    ) -> Result<Accepted, EngineError> {
        let CommandEnvelope {
            command_id: id,
            idempotency_key: key,
            body: StopRequest { token },
        } = command;
        // The run before this one has ended by it, and this one does not.
        if let Some(command_id) = self.modes.recorded(key, Some(id))? {
            return Ok(Accepted { command_id });
        }
        self.begin_stop((id, key), ending, token.as_deref())
    }

    fn begin_stop(
        &self,
        (id, key): (CommandId, IdempotencyKey),
        ending: Ending,
        token: Option<&str>,
    ) -> Result<Accepted, EngineError> {
        let request = stop::Request { id, key, ending };
        let command_id = self.stop.request(request, token, || self.has_owner())?;
        Ok(Accepted { command_id })
    }

    /// While a session is played, what would change the owner's own data is refused (33 §5), and so
    /// is another LOAD.
    fn check_loaded(&self, operation: &Operation, request: &Value) -> Result<(), Reason> {
        match &self.loaded {
            Some(loaded) if !is_served_while_played(operation, action(request)) => {
                let evidence = [
                    ("operation", operation.name.to_owned()),
                    ("session", loaded.session.session.clone()),
                ];
                let evidence = evidence.map(|(name, value)| (name, EvidenceValue::Text(value)));
                Err(Reason::new(ReasonCode::SessionLoaded, evidence))
            }
            _ => Ok(()),
        }
    }

    /// `player.control`. A key that was answered since the start gets its first answer again.
    fn control(&self, command: CommandEnvelope<PlayerControl>) -> Result<Accepted, EngineError> {
        let (command_id, key) = (command.command_id, command.idempotency_key);
        let mut control = self.controlled();
        if let Some(answer) = control.answers.get(&key) {
            let command_id = answer.clone()?;
            return Ok(Accepted { command_id });
        }
        let answer = match self.act((command_id, key), command.body) {
            Ok(()) => Ok(command_id),
            Err(EngineError::Refused(refusal)) => Err(refusal),
            // That is no answer, so the key can still get one.
            Err(error) => return Err(error),
        };
        control.answers.insert(key, answer.clone());
        let command_id = answer?;
        Ok(Accepted { command_id })
    }

    /// LOAD and LEAVE end this process, so each of them is a planned stop.
    fn act(
        &self,
        command: (CommandId, IdempotencyKey),
        body: PlayerControl,
    ) -> Result<(), EngineError> {
        let (action, drive) = match body {
            PlayerControl::Load(load) => {
                // A LOAD needs no market data, so one that has ended early does not stop it.
                let _ = self.ask_market(Market::forget_not_loaded);
                let token = load.token;
                let load = Load {
                    session: load.session,
                    start_capital: load.start_capital.0,
                    runs: load.runs,
                    command_id: canonical_text(command.0.as_bytes()),
                };
                player::check(&load)?;
                let runs = load.runs;
                self.core.ask(move |core| core.may_load(runs))??;
                let ending = Ending::Load(load);
                return self.begin_stop(command, ending, token.as_deref()).map(drop);
            }
            PlayerControl::Play(NoFields {}) => ("PLAY", Drive::Play),
            PlayerControl::Pause(NoFields {}) => ("PAUSE", Drive::Pause),
            PlayerControl::Step(NoFields {}) => ("STEP", Drive::Step),
            PlayerControl::Leave(leave) if self.loaded.is_some() => {
                self.begin_stop(command, Ending::Leave, leave.token.as_deref())?;
                // The run ends now, so its clock stands still (33 §5, point 4). The way out stays
                // open when the market data has ended early.
                let _ = self.ask_market(|market| market.drive(Drive::Pause));
                return Ok(());
            }
            PlayerControl::Leave(_) => ("LEAVE", Drive::Pause),
        };
        if self.loaded.is_none() {
            let evidence = [("action", EvidenceValue::Text(action.to_owned()))];
            return Err(Reason::new(ReasonCode::NotSimulatorMode, evidence).into());
        }
        self.ask_market(move |market| market.drive(drive))
    }

    fn controlled(&self) -> MutexGuard<'_, Control> {
        locked(&self.control)
    }

    /// Whether a planned stop has finished, so that the host ends this process now: with
    /// `shutdown_for_restart` when another one follows, and with `shutdown` otherwise.
    pub fn stop_is_over(&self) -> bool {
        self.stop.is_over()
    }

    /// The same for a host that has nothing else to do meanwhile. `false`: no stop runs, or it asks
    /// the owner.
    pub fn waits_for_stop(&self) -> bool {
        self.stop.wait();
        self.stop_is_over()
    }

    /// Whether another process follows this one, because the stop that is over was that of a
    /// Restart, a LOAD or a LEAVE.
    pub fn restart_asked(&self) -> bool {
        self.stop_is_over() && self.stop.ending().is_some_and(|it| it != Ending::Quit)
    }

    /// The same as `shutdown`, behind the planned stop if one runs, and what the next start does.
    pub fn shutdown_for_restart(&self) -> Restart {
        let is_planned = self.waits_for_stop();
        let ended = self.shutdown();
        let Some(Ending::Load(load)) = self.stop.ending().filter(|_| is_planned) else {
            // The error is still there for the host, which calls `shutdown` for it.
            return Restart::Normal;
        };
        let ended = ended.map_err(|error| NotLoaded::NotEnded(error.to_string()));
        // Without a word there was no mark either.
        let without = || Err(NotLoaded::NotEnded(ShutdownError::Hangs.to_string()));
        let left = locked(&self.left).take().unwrap_or_else(without);
        match left.and(ended) {
            Ok(()) => Restart::Load(load),
            Err(error) => {
                not_loaded(&load.session, &error);
                Restart::NotLoaded(written(&error.shown(&load.session)).unwrap_or_default())
            }
        }
    }

    fn resume(
        &self,
        command: CommandEnvelope<SafetyResume>,
        halts: u64,
    ) -> Result<Accepted, EngineError> {
        let CommandEnvelope {
            command_id,
            idempotency_key: key,
            body: SafetyResume { reauth },
        } = command;
        let is_asked = || self.modes.asks_password(key);
        let resume = |password| self.modes.resume(command_id, key, password, halts);
        self.owner
            .confirmed("safety.resume", reauth, is_asked, resume)
    }

    /// Answers a query about one definition.
    fn of_definition<A: Serialize + Send + 'static>(
        &self,
        request: Value,
        answer: fn(&Studio, &Reader, &Definition) -> Result<A, ReadError>,
    ) -> Result<String, EngineError> {
        let DefinitionRequest { id } = read_request(request)?;
        let answered = self.core.ask(move |core| {
            let one = core.studio.definitions.find(&id)?;
            answer(&core.studio, &core.reader, &one).map_err(not_read)
        });
        written(&answered??)
    }

    /// Does a command that makes a definition.
    fn make<B: DeserializeOwned + Send + 'static>(
        &self,
        request: Value,
        command: fn(&mut Definitions, CommandEnvelope<B>) -> definitions::Answer,
    ) -> Result<String, EngineError> {
        let request = CommandEnvelope::read(request)?;
        let work = move |own: &mut Definitions| command(own, request);
        let done = self.core.ask(|core| core.studio(work))??;
        written(&StudioCreated {
            accepted: Accepted {
                command_id: done.command_id,
            },
            id: done.id.to_string(),
        })
    }

    /// Does a command on a definition that is there.
    fn edit<B: DeserializeOwned + Send + 'static>(
        &self,
        request: Value,
        command: fn(&mut Definitions, CommandEnvelope<B>) -> definitions::Answer,
    ) -> Result<String, EngineError> {
        let request = CommandEnvelope::read(request)?;
        let work = move |own: &mut Definitions| command(own, request);
        let done = self.core.ask(|core| core.studio(work))??;
        written(&Accepted {
            command_id: done.command_id,
        })
    }

    /// `studio.restore`. The request is judged before the password, so one that is old costs the
    /// owner no try.
    fn restore(&self, command: CommandEnvelope<StudioRestore>) -> Result<String, EngineError> {
        let CommandEnvelope {
            command_id,
            idempotency_key: key,
            mut body,
        } = command;
        let (reauth, id) = (body.reauth.take(), body.id.clone());
        let is_asked = || {
            let id = id.clone();
            let asked = move |core: &mut Core| core.studio.definitions.asks_for_password(&key, &id);
            self.core.ask(asked)
        };
        let done = self
            .owner
            .confirmed("studio.restore", reauth, is_asked, |password| {
                let command = CommandEnvelope {
                    command_id,
                    idempotency_key: key,
                    body,
                };
                let restore = |own: &mut Definitions| own.restore(command, password);
                Ok(self.core.ask(|core| core.studio(restore))??)
            })?;
        written(&Accepted {
            command_id: done.command_id,
        })
    }

    fn of_market<Q, A>(
        &self,
        request: Value,
        answer: fn(&Market, Q) -> Result<A, Refusal>,
    ) -> Result<String, EngineError>
    where
        Q: DeserializeOwned + 'static,
        A: Serialize + Send + 'static,
    {
        let work = move |market: &mut Market| answer(market, read_request(request)?);
        written(&self.ask_market(work)??)
    }

    fn of_trades<Q, A>(
        &self,
        request: Value,
        answer: fn(&mut Trades, Q) -> Result<A, EngineError>,
    ) -> Result<String, EngineError>
    where
        Q: DeserializeOwned + Send + 'static,
        A: Serialize + Send + 'static,
    {
        let request = read_request(request)?;
        written(&self.trades.ask(move |trades| answer(trades, request))??)
    }

    fn owner_orders<B: DeserializeOwned + Into<Word>>(
        &self,
        request: Value,
    ) -> Result<String, EngineError> {
        let command = CommandEnvelope::<B>::read(request)?;
        written(&self.commands.order(command)?)
    }

    fn dashboard(&self) -> Result<DashboardSummary, EngineError> {
        let readiness = self.ask_market(|market| market.readiness())??;
        self.trades.ask(move |trades| trades.dashboard(readiness))?
    }

    /// After a panic the market thread goes on without its data. So the request in which it
    /// panicked is asked once more, and its answer is that everything is down.
    fn ask_market<A: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Market) -> A + Clone + Send + 'static,
    ) -> Result<A, EngineError> {
        match self.market.ask(work.clone()) {
            Err(EngineError::Stopped) => self.market.ask(work),
            answer => answer,
        }
    }

    /// Why a host does not make a call whose shape it found wrong. Here too the session comes
    /// first. Only `unsubscribe` and `heartbeat` need none: they give nothing out.
    pub fn refuse(&self, call: &str, refusal: Refusal) -> EngineError {
        let operation = OPERATIONS.iter().find(|one| one.name == call);
        let is_free = operation.is_some_and(|one| self.is_free(one, &Value::Null));
        if !is_free && !["unsubscribe", "heartbeat"].contains(&call) {
            let call = call.to_owned();
            match self.core.ask(move |core| core.check_session(&call)) {
                Ok(Ok(())) => {}
                Ok(Err(reason)) => return reason.into(),
                Err(error) => return error,
            }
        }
        let loaded = operation.map(|one| self.check_loaded(one, &Value::Null));
        match loaded {
            Some(Err(reason)) => reason.into(),
            _ => refusal.into(),
        }
    }

    /// The messages of the topic from now on, the snapshot first.
    pub fn subscribe(&self, topic: Topic) -> Result<Subscription, EngineError> {
        Ok(match topic {
            Topic::Config | Topic::Studio | Topic::Events => {
                self.core.ask(move |core| core.subscribe(&topic))??
            }
            Topic::System | Topic::Mode | Topic::Safety => self.modes.subscribe(&topic)?,
            Topic::Orders
            | Topic::Positions
            | Topic::Protection
            | Topic::Trades
            | Topic::Receipts
            | Topic::Decisions
            | Topic::Scanners
            | Topic::Risk => self.trades.ask(move |trades| trades.subscribe(&topic))??,
            Topic::Alerts => self.notify.ask(Notify::subscribe)??,
            Topic::Health | Topic::Latency => {
                self.health.ask(move |health| health.subscribe(&topic))??
            }
            topic => self.ask_market(|market| market.subscribe(topic))??,
        })
    }

    /// Ends the subscription. One that has ended already is no error.
    pub fn unsubscribe(&self, id: SubscriberId) -> Result<(), EngineError> {
        let SubscriberId { at, number } = id;
        match at {
            Place::Core => self.core.ask(move |core| core.unsubscribe(number)),
            Place::Market => self.ask_market(move |market| market.unsubscribe(number)),
            Place::Trades => self.trades.ask(move |trades| trades.unsubscribe(number)),
            Place::Notify => self.notify.ask(move |notify| notify.unsubscribe(number)),
            Place::Health => self.health.ask(move |health| health.unsubscribe(number)),
            Place::Modes => {
                self.modes.unsubscribe(number);
                Ok(())
            }
        }
    }

    /// Sends the subscriber a new snapshot, in its place among the deltas. `None` is a caller
    /// without a subscription: whether the app is locked is said first, also to that one.
    pub fn resync(&self, id: Option<SubscriberId>) -> Result<(), EngineError> {
        let sent = match id {
            Some(SubscriberId {
                at: Place::Market,
                number,
            }) => self.ask_market(move |market| market.resync(number))??,
            Some(SubscriberId {
                at: Place::Modes,
                number,
            }) => self.modes.resync(number)?,
            Some(SubscriberId {
                at: Place::Trades,
                number,
            }) => self.trades.ask(move |trades| trades.resync(number))??,
            Some(SubscriberId {
                at: Place::Notify,
                number,
            }) => self.notify.ask(move |notify| notify.resync(number))??,
            Some(SubscriberId {
                at: Place::Health,
                number,
            }) => self.health.ask(move |health| health.resync(number))??,
            other => self.core.ask(move |core| core.resync(other))??,
        };
        if sent {
            Ok(())
        } else {
            Err(EngineError::NotSubscribed)
        }
    }

    /// Finishes the requests that were accepted, ends the threads and frees the data directory.
    /// When it returns, the last commit is done. The error is the one that ended a thread early.
    ///
    /// Behind a planned stop it waits no longer than `NO_ANSWER`. The mark is durable then, or the
    /// owner has quit without it, so a thread that hangs is left to the end of the process.
    pub fn shutdown(&self) -> Result<(), ShutdownError> {
        self.owner.stop();
        if !self.stop.is_over() {
            return LazyLock::force(&self.end).clone();
        }
        let in_time = || {
            let (tell, told) = sync_channel(1);
            let end = Arc::clone(&self.end);
            let ends = thread::Builder::new().name("engine-end".to_owned());
            let started = ends.spawn(move || {
                // Whoever has asked may have stopped waiting.
                let _ = tell.send(LazyLock::force(&end).clone());
            });
            let ended = started.ok().and_then(|_| told.recv_timeout(NO_ANSWER).ok());
            ended.unwrap_or_else(|| {
                tracing::error!("{}. It is left behind", ShutdownError::Hangs);
                Err(ShutdownError::Hangs)
            })
        };
        self.ended.get_or_init(in_time).clone()
    }
}

/// What a planned stop does before its mark when it ends in a LOAD. Whether the session may be
/// loaded is judged here once more (33 §5, point 1), and its record comes before the mark. It waits
/// for the core for a limited time, because the core can wait for the journal.
fn leaves_for(
    core: ToCore,
    data: PathBuf,
    left: Left,
) -> Box<dyn Fn(&stop::Request) + Send + Sync> {
    Box::new(move |request| {
        let stop::Request { id, key, ending } = request;
        let Ending::Load(load) = ending else {
            return;
        };
        let (id, key, runs) = (*id, *key, load.runs);
        let judged = core.ask_for(NO_ANSWER, move |core| core.leave_for(id, key, runs));
        let judged = match judged {
            // While this process has the lock, so that no other start can come between.
            Some(Ok(())) => {
                day::clear(&data);
                day::ask(&data, load).map_err(NotLoaded::Folder)
            }
            Some(Err(refusal)) => Err(NotLoaded::Refused(refusal)),
            None => Err(NotLoaded::NotEnded(ShutdownError::Hangs.to_string())),
        };
        *locked(&left) = Some(judged);
    })
}

/// The owner keeps this process running, so the next start plays nothing.
fn stays(data: PathBuf, left: Left) -> Box<dyn Fn() + Send + Sync> {
    Box::new(move || {
        *locked(&left) = None;
        day::takes_back(&data);
    })
}

/// Whether the LOAD goes on in the next process, as judged when this one was about to end. `None`
/// before that.
type Left = Arc<Mutex<Option<Result<(), NotLoaded>>>>;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Drop for Engine {
    fn drop(&mut self) {
        // Nobody is left to take the error. A caller that wants it calls `shutdown` first.
        let _ = self.shutdown();
    }
}

/// The way to the thread that owns a `T`. `None` ends the thread.
pub(crate) struct ToThread<T>(SyncSender<Option<Job<T>>>);

pub(crate) type ToCore = ToThread<Core>;

// A derived one would ask for a `T` that can be cloned.
impl<T> Clone for ToThread<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

/// What a thread owns and runs its jobs on.
pub(crate) trait Owned {
    /// A job panicked, and its caller does not know it yet.
    fn breaks_off(&mut self) {}
}

/// Around a job. The unwinding drops it before the reply, so no caller knows of the panic first.
struct WhileItWorks<'a, T: Owned>(&'a mut T);

impl<T: Owned> Drop for WhileItWorks<'_, T> {
    fn drop(&mut self) {
        if thread::panicking() {
            self.0.breaks_off();
        }
    }
}

impl<T: Owned> ToThread<T> {
    pub(crate) fn new(jobs: SyncSender<Option<Job<T>>>) -> Self {
        Self(jobs)
    }

    /// Runs `work` on the thread and waits for its result. When the thread ends first, the queue
    /// is dropped with every job in it, so no caller waits for ever.
    pub(crate) fn ask<A: Send + 'static>(
        &self,
        work: impl FnOnce(&mut T) -> A + Send + 'static,
    ) -> Result<A, EngineError> {
        let (job, result) = job(work);
        let sent = self.0.send(Some(job));
        sent.map_err(|_| EngineError::Stopped)?;
        result.recv().map_err(|_| EngineError::Stopped)
    }

    /// Hands work over for which nobody waits. `false`: there is no room for it.
    pub(crate) fn tell(&self, work: impl FnOnce(&mut T) + Send + 'static) -> bool {
        self.0.try_send(Some(Box::new(work))).is_ok()
    }

    /// The same for a caller that waits no longer than this. `None`: there is no answer, and the
    /// work may still be done.
    pub(crate) fn ask_for<A: Send + 'static>(
        &self,
        limit: Duration,
        work: impl FnOnce(&mut T) -> A + Send + 'static,
    ) -> Option<A> {
        let (job, result) = job(work);
        self.0.try_send(Some(job)).ok()?;
        result.recv_timeout(limit).ok()
    }

    /// Wakes the thread. It never waits: without room the thread is at work.
    pub(crate) fn wake(&self) {
        drop(self.0.try_send(Some(Box::new(|_: &mut T| ()))));
    }

    /// Ends the thread behind the jobs that wait.
    pub(crate) fn end(&self) {
        let _ = self.0.send(None);
    }
}

/// The work with the way back for its result. The caller can have gone.
fn job<T: Owned, A: Send + 'static>(
    work: impl FnOnce(&mut T) -> A + Send + 'static,
) -> (Job<T>, Receiver<A>) {
    let (reply, result) = sync_channel(1);
    let job: Job<T> = Box::new(move |owned| {
        let around = WhileItWorks(owned);
        let _ = reply.send(work(&mut *around.0));
    });
    (job, result)
}

/// The one id source of the engine, for the two that make records. Both are on the core thread, so
/// the order of the draws is that of the requests.
#[derive(Clone)]
struct SharedIds(Arc<Mutex<Box<dyn IdSource>>>);

impl IdSource for SharedIds {
    fn draw(&mut self, at: TsNs) -> Result<Uuid, IdError> {
        let mut ids = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        ids.draw(at)
    }

    fn continue_at(&mut self, position: u64) {
        let mut ids = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        ids.continue_at(position);
    }
}

fn end(
    (to_market, market): (ToThread<Market>, Threads),
    trading: Option<Running>,
    (to_notify, notify): (ToNotify, JoinHandle<()>),
    (to_core, core): (ToCore, JoinHandle<Result<(), JournalError>>),
) -> Result<(), ShutdownError> {
    // An error says that the thread has ended already, or that the market thread hangs behind a
    // full queue. The core and the journal never wait for the market.
    let _ = to_market.0.try_send(None);
    // While the journal is still there. The market can be waiting for it.
    let trading = trading.map_or(Ok(()), |mut trading| trading.end());
    // It writes into the journal, which the core closes.
    to_notify.end();
    let notify = notify.join();
    let _ = to_core.0.send(None);
    let core = core.join();
    let ended = match (core, market.wait().and(trading).and(notify)) {
        (Ok(Err(error)), _) => Err(ShutdownError::Journal(Arc::new(error))),
        (Ok(Ok(())), Ok(())) => Ok(()),
        _ => Err(ShutdownError::Panicked),
    };
    match &ended {
        Ok(()) => tracing::info!("the engine ended"),
        Err(error) => tracing::error!("the engine ended early: {error}"),
    }
    ended
}

/// One request as `dispatch` takes it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    op: String,
    request: Value,
}

/// What the build was told about itself. It says so when it was told nothing.
fn version(build: Option<&str>, commit: Option<&str>) -> SystemVersion {
    SystemVersion {
        build_version: build.unwrap_or("unknown").to_owned(),
        build_commit: commit.unwrap_or("unknown").to_owned(),
        contract_version: CONTRACT_VERSION.to_owned(),
    }
}

/// Returns once the record is durable.
fn record_system(
    journal: &JournalWriter,
    clock: &dyn Clock,
    ids: &mut SharedIds,
    causation_id: Option<LinkedId>,
    idempotency_key: IdempotencyKey,
    event: Event,
) -> Result<(), Fault> {
    let ts_ns = clock.ts_ns();
    let record = Record {
        event_id: EventId::draw(ids, ts_ns).map_err(Fault::Id)?,
        stream: Stream::System,
        ts_ns,
        mono_ns: clock.mono_ns(),
        causation_id,
        correlation_id: None,
        idempotency_key,
        event,
    };
    let seq = journal.append(record).map_err(Fault::Journal)?;
    journal.wait_durable(seq).map_err(Fault::Journal)
}

pub(crate) fn written(message: &impl Serialize) -> Result<String, EngineError> {
    serde_json::to_string(message).map_err(EngineError::NotWritten)
}

/// One subscriber among those of the thread that publishes the topic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubscriberId {
    at: Place,
    number: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Core,
    Market,
    Modes,
    Trades,
    Notify,
    Health,
}

impl SubscriberId {
    pub(crate) fn of_market(number: u64) -> Self {
        let at = Place::Market;
        Self { at, number }
    }

    pub(crate) fn of_trades(number: u64) -> Self {
        let at = Place::Trades;
        Self { at, number }
    }

    pub(crate) fn of_modes(number: u64) -> Self {
        let at = Place::Modes;
        Self { at, number }
    }

    pub(crate) fn of_notify(number: u64) -> Self {
        let at = Place::Notify;
        Self { at, number }
    }

    pub(crate) fn of_health(number: u64) -> Self {
        let at = Place::Health;
        Self { at, number }
    }
}

/// One subscriber's messages, each an event envelope as JSON: a snapshot, then every delta with the
/// next `seq`.
///
/// The messages end when the subscription or the engine ends. They also end, after those that wait,
/// when the subscriber is so far behind that a message finds no room. Nothing is left out before
/// the end, and a new subscription starts with a new snapshot.
///
/// `unsubscribe` ends it at once; that `messages` was dropped is noticed only at the next message.
#[derive(Debug)]
pub struct Subscription {
    pub id: SubscriberId,
    pub messages: Receiver<String>,
}

impl Subscription {
    /// Subscribes the topics of one call, each once also when it is named twice. One that is
    /// refused lets none of them begin.
    pub fn to_each(
        topics: Vec<Topic>,
        subscribe: impl Fn(Topic) -> Result<Self, EngineError>,
        unsubscribe: impl Fn(SubscriberId) -> Result<(), EngineError>,
    ) -> Result<Vec<(Topic, Self)>, EngineError> {
        let mut begun = Vec::new();
        for topic in topics.into_iter().collect::<BTreeSet<_>>() {
            match subscribe(topic.clone()) {
                Ok(subscription) => begun.push((topic, subscription)),
                Err(error) => {
                    let mut begun = begun.iter();
                    begun.try_for_each(|(_, Self { id, .. })| unsubscribe(*id))?;
                    return Err(error);
                }
            }
        }
        Ok(begun)
    }

    /// Hands over the messages until `take` refuses one, the caller takes the id out of `current`
    /// and ends it, or the engine stops. After one that fell behind a new one follows: the jump of
    /// its `seq` shows that deltas are missing, and only a stop of the engine hides that.
    ///
    /// `true` says that it has ended by itself: the app is locked or the engine has stopped, and
    /// the reader does not know it.
    pub fn follow(
        mut self,
        current: &Mutex<Option<SubscriberId>>,
        mut take: impl FnMut(String) -> bool,
        subscribe: impl Fn() -> Result<Self, EngineError>,
        unsubscribe: impl Fn(SubscriberId) -> Result<(), EngineError>,
    ) -> bool {
        loop {
            let taken = self.messages.into_iter().all(&mut take);
            // Held until the new id is in place, or the caller would end the old one and wait for
            // this loop for ever.
            let mut current = current.lock().unwrap_or_else(PoisonError::into_inner);
            if !taken {
                let _ = current.take().map(&unsubscribe);
            }
            if current.is_none() {
                return false;
            }
            match subscribe() {
                Ok(next) => {
                    *current = Some(next.id);
                    self = next;
                }
                // The engine has stopped, and it says so to the next question about this one.
                Err(EngineError::Stopped) => return true,
                // A locked app gets no new one. The old one is over then, and a resync has to say so.
                Err(_) => {
                    *current = None;
                    return true;
                }
            }
        }
    }
}

/// The records of one data directory, opened for this engine: those of the owner, or of a run.
pub(crate) struct Records {
    pub(crate) journal: Arc<JournalWriter>,
    /// For the queries.
    reader: Reader,
    ids: SharedIds,
    pub(crate) authority: ConfigAuthority,
    /// Of the owner that the journal knows. That of a run knows none.
    install_id: Option<InstallId>,
    /// The last record of the run before.
    found: u64,
}

/// Those that the writer of the journal wakes after each commit: the core, Notify and the trading
/// core.
type Wakes<'a> = (
    &'a SyncSender<Option<Job<Core>>>,
    &'a ToNotify,
    trading_core::ToCore,
);

impl Records {
    /// A new journal begins with `first`.
    pub(crate) fn open(
        lock: InstanceLock,
        dir: &DataDir,
        starting: &Starting,
        clock: &Arc<dyn Clock>,
        mut ids: Box<dyn IdSource>,
        (jobs, to_notify, trading): Wakes<'_>,
        first: Vec<Record>,
    ) -> Result<Self, StartError> {
        let (build, trial) = (starting.build.clone(), config_authority::try_stored);
        let updates = || starting.updates();
        let is_new = update::open(dir, &lock, build.as_deref(), trial, &updates);
        let is_new = is_new.map_err(StartError::of_update)?;
        for wrong in boot::definitions::check(dir).map_err(StartError::Integrity)? {
            tracing::error!(
                "studio_resurrected_definition: {} was stored as {}, and its last record says {}. \
                 The record is right, and the stored state is corrected",
                wrong.id,
                wrong.stored,
                wrong.journal
            );
        }
        let (core, notify) = (ToThread::new(jobs.clone()), to_notify.clone());
        let (to_core, of_the_file) = (trading.clone(), trading.clone());
        // Both look for new records after each job.
        let wake = move |answer| {
            trading.answered(answer);
            core.wake();
            notify.wake();
        };
        let journal = JournalWriter::start_locked(lock, dir, CHECKPOINT_THRESHOLD, wake);
        let journal = Arc::new(journal.map_err(StartError::of)?);
        let emergency = failure::open(dir, &journal, move |told| of_the_file.told(told))?;
        to_core.writes_to(Arc::new(emergency));
        // Behind what the emergency log had: the mark of the run before can be among that.
        let found = journal.durable_seq();
        let handed = journal.hand_over(first);
        let stored = handed.and_then(|seqs| journal.wait_durable(seqs.end.saturating_sub(1)));
        stored.map_err(StartError::of)?;
        let reader = open_reader(dir)?;
        let install_id = reader.owner().map_err(StartError::Owner)?;
        // Every record has drawn one id, and that of the owner the install id too. An alert has its
        // id from elsewhere, so some places are left out, and no id comes twice.
        ids.continue_at(journal.durable_seq() + u64::from(install_id.is_some()));
        let mut ids = SharedIds(Arc::new(Mutex::new(ids)));
        if let Some(build) = build.filter(|_| is_new) {
            let key = UpdateStateChanged::installed_key(&build);
            let event = Event::UpdateStateChanged(UpdateStateChanged::Installed { build });
            let recorded = record_system(&journal, &**clock, &mut ids, None, key, event);
            recorded.map_err(StartError::Build)?;
        }
        let (writer, time) = (Arc::clone(&journal), Arc::clone(clock));
        let authority = ConfigAuthority::start(dir, writer, time, Box::new(ids.clone()));
        Ok(Self {
            authority: authority.map_err(StartError::Config)?,
            journal,
            reader,
            ids,
            install_id,
            found,
        })
    }
}

fn open_reader(dir: &DataDir) -> Result<Reader, StartError> {
    let reader = Reader::open(dir).map_err(config_authority::StartError::NotOpened);
    reader.map_err(StartError::Config)
}

/// What stands on the records of an engine, before its core does. A normal start and a played
/// session make it here.
pub(crate) struct Parts {
    pub(crate) session: SharedSession,
    pub(crate) modes: ModeController,
    pub(crate) definitions: Definitions,
    notify: notify::Parts,
    /// For the invariants, which read beside everybody else.
    tables: Reader,
}

impl Parts {
    /// `dir` and `time` are those of the records. The sign-in is always that of the owner, on
    /// `clock`, the clock of the computer.
    pub(crate) fn start(
        records: &Records,
        dir: &DataDir,
        time: &Arc<dyn Clock>,
        clock: &Arc<dyn Clock>,
        registry: &Arc<Registry>,
        is_played: bool,
    ) -> Result<Self, StartError> {
        let in_force = records.authority.in_force();
        let session = SharedSession::new(Arc::clone(clock), in_force.clone());
        // The ModeController is asked beside the core, so it has a reader of its own.
        let modes = ModeController::start(
            open_reader(dir)?,
            Arc::clone(&records.journal),
            Arc::clone(time),
            Box::new(records.ids.clone()),
            session.clone(),
            Registry::shipped().map_err(StartError::Registry)?,
            is_played,
        );
        let modes = modes.map_err(StartError::Modes)?;
        // After the settings, so the plan names also a version that the update has just applied.
        let definitions = Definitions::start(
            dir,
            Arc::clone(&records.journal),
            Arc::clone(time),
            Box::new(records.ids.clone()),
            in_force,
            modes.clone(),
            Arc::clone(registry),
        );
        let journal = &records.journal;
        let inbox = match is_played {
            true => Inbox::of_run(dir, journal),
            false => Inbox::of_owner(dir, journal, records.found),
        };
        let notify = notify::Parts {
            inbox: inbox.map_err(StartError::Inbox)?,
            journal: Arc::clone(journal),
            facts: open_reader(dir)?,
            clock: Arc::clone(time),
            // Its own source: when it works is chance, and the ids of the others are not.
            ids: Box::new(RandomIds),
            registry: Arc::clone(registry),
            modes: modes.clone(),
            session: session.clone(),
            core: None,
        };
        Ok(Self {
            session,
            modes,
            definitions: definitions.map_err(StartError::Definitions)?,
            notify,
            tables: open_reader(dir)?,
        })
    }
}

/// Everything that can fail for the sake of a session comes here, while the owner's own lock is
/// still in the hand of the caller. So a normal start can follow. Only the threads come later, as
/// in a normal start.
fn begin_run(
    load: Load,
    session: Session,
    dir: &DataDir,
    lock: &InstanceLock,
    wakes: (&SyncSender<Option<Job<Core>>>, &ToNotify),
    clock: &Arc<dyn Clock>,
    registry: &Arc<Registry>,
) -> Result<Begun, NotLoaded> {
    log::mark(Some(session.name));
    let (prepared, bars) = Prepared::new(load, session, dir, lock)?;
    begin(prepared, bars, wakes, clock, registry)
}

/// A run before its first moment.
pub(crate) type Begun = (Records, Parts, Prepared, day::Bars, Trading);

/// The run itself, of the player or of a backtest (33 §4).
///
/// It has a new database, and in it no mode of the owner: the ModeController begins it with those of
/// 33 §5, point 3. It holds the shipped settings, or a copy of those of the owner and of what is
/// ACTIVE among their definitions.
pub(crate) fn begin(
    mut prepared: Prepared,
    bars: day::Bars,
    (jobs, to_notify): (&SyncSender<Option<Job<Core>>>, &ToNotify),
    clock: &Arc<dyn Clock>,
    registry: &Arc<Registry>,
) -> Result<Begun, NotLoaded> {
    let records = |error| NotLoaded::Records(Box::new(error));
    let own = InstanceLock::take(&prepared.dir).map_err(JournalError::Instance);
    let own = own.map_err(|error| records(StartError::of(error)))?;
    let time = Arc::clone(&prepared.time) as Arc<dyn Clock>;
    // It has no build: the owner's own journal says which one was installed when.
    let (none, ids) = (Starting::of(None), Box::new(SeededIds::new(SEED)));
    let first = mem::take(&mut prepared.copied);
    let to_core = trading_core::ToCore::default();
    let wake = (jobs, to_notify, to_core.clone());
    let opened = Records::open(own, &prepared.dir, &none, &time, ids, wake, first);
    let opened = opened.map_err(records)?;
    let parts = Parts::start(&opened, &prepared.dir, &time, clock, registry, true);
    let mut parts = parts.map_err(records)?;
    let Loaded {
        runs,
        start_capital,
        ..
    } = &prepared.loaded;
    if *runs == PlayedWith::Shipped {
        let shipped = parts.definitions.run_the_shipped();
        shipped.map_err(|why| NotLoaded::Refused(why.into()))?;
    }
    let trading = Trading::new(OfRun {
        time: &prepared.time,
        capital: start_capital.money(),
        journal: &opened.journal,
        modes: &parts.modes,
        in_force: opened.authority.in_force(),
        plan: parts.definitions.plan(),
        to_core,
    })?;
    let PlayerSession {
        session: name,
        kind,
        date,
    } = &prepared.loaded.session;
    let date = date.0;
    tracing::info!("the session {name} of {date} is loaded, and it is {kind:?}");
    Ok((opened, parts, prepared, bars, trading))
}

/// What a `player.control` asks for.
fn action(request: &Value) -> Option<&str> {
    request.pointer("/request/body/action")?.as_str()
}

/// The app starts normally instead, so this is no error, but the owner has to be able to see why.
fn not_loaded(session: &str, why: &impl fmt::Display) {
    tracing::warn!("the session {session} is not loaded, and the app starts normally: {why}");
}

/// What the core thread owns.
pub(crate) struct Core {
    modes: ModeController,
    authority: ConfigAuthority,
    studio: Studio,
    /// For the queries.
    reader: Reader,
    journal: Arc<JournalWriter>,
    /// That of the records: the computer's, or that of the session that is played.
    clock: Arc<dyn Clock>,
    ids: SharedIds,
    registry: Arc<Registry>,
    /// What a locked app may show of the owner.
    pub(crate) owner: OwnerStatus,
    session: SharedSession,
    /// The topic `config`.
    config: Publisher,
    studio_topic: Publisher,
    /// The topic `events`.
    events: Publisher,
    /// The `seq` in the journal of the newest record that `events` has said.
    said: u64,
    next_subscriber: u64,
    notify: ToNotify,
}

impl Core {
    /// The body of the thread.
    fn work(mut self, queue: &Receiver<Option<Job<Self>>>) -> Result<(), JournalError> {
        while let Ok(Some(job)) = queue.recv() {
            job(&mut self);
            self.say_new_records();
        }
        let journal = Arc::clone(&self.journal);
        // The readers close first: the last connection to close moves the log into the file.
        drop(self);
        journal.shutdown()
    }

    /// The engine runs only when the check of the data has ended well, so they are ready.
    fn status(&self, session: Option<PlayedSession>) -> SystemStatus {
        SystemStatus {
            data_state: DataState::Ready,
            owner: Some(self.owner),
            alerts_waiting: self.notify.waiting(),
            session,
            sessions: Some(self.modes.sessions()),
        }
    }

    /// The check in front of every operation that a locked app refuses. It moves the end of the
    /// session.
    fn use_session(&mut self, operation: &str) -> Result<(), Reason> {
        self.check_session(operation)?;
        self.open_session();
        Ok(())
    }

    /// The check in front of a call that is no use of the session: a window where nobody sits
    /// makes such calls too. They are those of the transport and the questions about the market.
    pub(crate) fn check_session(&mut self, call: &str) -> Result<(), Reason> {
        let open = self.session.while_open(call, |_| ());
        open.inspect_err(|_| self.end_session())
    }

    pub(crate) fn open_session(&mut self) {
        self.session.renew();
    }

    /// A locked app gets no more messages either.
    pub(crate) fn end_session(&mut self) {
        self.session.end();
        self.config.remove_all();
        self.events.remove_all();
        self.modes.end_subscriptions();
        self.studio_topic.remove_all();
        // It sees that the session is over.
        self.notify.wake();
    }

    /// Whether a session may be loaded now, and played with these (33 §5, points 1 and 3).
    fn may_load(&self, runs: PlayedWith) -> Result<(), Refusal> {
        player::can_play(runs, self.studio.definitions.registry())?;
        self.modes.permits(Action::LoadSession)?;
        let accounts = self.reader.broker_accounts();
        player::are_flat(&accounts.map_err(|error| self.not_read(error))?)?;
        Ok(())
    }

    /// The refusal of what needs the journal while it cannot be read. That halts.
    fn not_read(&self, error: ReadError) -> Reason {
        tracing::error!("{error}");
        let fault = Fault::NotRead(error);
        self.modes.report(&fault);
        halted_by(fault.invariant())
    }

    /// The last thing before this process ends for a session. The first one that is loaded ends the
    /// first run (25 §2): the records of a played session do not reach the owner's journal, so it
    /// is said here.
    fn leave_for(
        &mut self,
        command_id: CommandId,
        key: IdempotencyKey,
        runs: PlayedWith,
    ) -> Result<(), Refusal> {
        self.may_load(runs)?;
        let has_ended = self.reader.first_run_ended();
        if has_ended.map_err(|error| self.not_read(error))? {
            return Ok(());
        }
        let ended = self.record_owner(command_id, key, OwnerProfileChanged::FirstRunEnded);
        ended.map_err(|fault| halted_by(fault.invariant()).into())
    }

    pub(crate) fn draw_install_id(&mut self) -> Result<InstallId, Fault> {
        let drawn = InstallId::draw(&mut self.ids, self.clock.ts_ns()).map_err(Fault::Id);
        drawn.inspect_err(|fault| self.modes.report(fault))
    }

    /// The command whose record carries this key, or `command_id` when the engine made that record
    /// itself. `None` says that there is no such record.
    pub(crate) fn command_of(
        &self,
        key: &IdempotencyKey,
        command_id: CommandId,
    ) -> Result<Option<CommandId>, Fault> {
        let found = self.reader.record_by_key(key).map_err(Fault::NotRead);
        let found = found.inspect_err(|fault| self.modes.report(fault))?;
        Ok(found.map(|(_, record)| {
            let caused_by = record.causation_id;
            let caused_by = caused_by.and_then(|id| CommandId::from_bytes(*id.as_bytes()).ok());
            caused_by.unwrap_or(command_id)
        }))
    }

    /// The owner is there once their record is durable. Their session is open then.
    pub(crate) fn create_owner(
        &mut self,
        command_id: CommandId,
        key: IdempotencyKey,
        install_id: InstallId,
    ) -> Result<(), Fault> {
        let created = OwnerProfileChanged::Created { install_id };
        self.record_owner(command_id, key, created)?;
        self.owner = OwnerStatus {
            state: OwnerState::Present,
            earlier_install: false,
        };
        self.open_session();
        Ok(())
    }

    /// Returns once the record of the change is durable.
    pub(crate) fn record_owner(
        &mut self,
        command_id: CommandId,
        idempotency_key: IdempotencyKey,
        change: OwnerProfileChanged,
    ) -> Result<(), Fault> {
        let (cause, event) = (command_id.into(), Event::OwnerProfileChanged(change));
        let (journal, clock) = (&self.journal, &*self.clock);
        let ids = &mut self.ids;
        let recorded = record_system(journal, clock, ids, Some(cause), idempotency_key, event);
        recorded.inspect_err(|fault| self.modes.report(fault))?;
        if change == OwnerProfileChanged::FirstRunEnded {
            self.modes.first_run_has_ended();
        }
        Ok(())
    }

    /// The password was set again with the recovery code. Returns once the record and its alert are
    /// durable. The live environment needs no change: in this build nothing leads out of its
    /// start-safe state (16 §4a).
    pub(crate) fn record_recovery(&mut self, when: When, key: IdempotencyKey) -> Result<(), Fault> {
        let local = |moment| self.studio.local_time(moment);
        let made = recovery::records(&mut self.ids, &*self.clock, when, key, local);
        let recorded = made.map_err(Fault::Id).and_then(|records| {
            let handed = self.journal.hand_over(records);
            let last = handed.map(|seqs| seqs.end.saturating_sub(1));
            let durable = last.and_then(|last| self.journal.wait_durable(last));
            durable.map_err(Fault::Journal)
        });
        recorded.inspect_err(|fault| self.modes.report(fault))
    }

    /// Makes up for the record of a recovery that a stop has lost: the owner's item has no code,
    /// and the journal still names one. An item gets its code before the record of it, so nothing
    /// else leaves the two like this.
    pub(crate) fn find_recovery(&mut self) -> Result<(), Fault> {
        let since = self.reader.recovery_code_since().map_err(Fault::NotRead);
        let since = since.inspect_err(|fault| self.modes.report(fault))?;
        match since {
            Some(since) => {
                let key = When::key_of_what_was_found(since);
                self.record_recovery(When::Earlier(since), key)
            }
            None => Ok(()),
        }
    }

    /// Runs `work` and halts when the authority stopped in it.
    fn of_authority<A>(&mut self, work: impl FnOnce(&mut ConfigAuthority) -> A) -> A {
        let had_stopped = self.authority.halt().is_some();
        let done = work(&mut self.authority);
        if let Some(fault) = self.authority.halt().filter(|_| !had_stopped) {
            self.modes.report(fault);
        }
        done
    }

    /// Never waits: a subscriber without room for the message is ended.
    fn publish(&mut self, outcome: ConfigOutcome) {
        self.end_over_session();
        self.config.delta(self.clock.ts_ns(), outcome);
    }

    /// Does this work on the definitions, and publishes what became of them once it has returned,
    /// so everything that it changed is durable.
    fn studio<A>(&mut self, work: impl FnOnce(&mut Definitions) -> A) -> A {
        let (answer, changes) = self.studio.watch(&self.reader, work);
        self.end_over_session();
        for change in changes {
            self.studio_topic.delta(self.clock.ts_ns(), change);
        }
        answer
    }

    /// A trade of this strategy has begun or ended.
    pub(crate) fn say_open_trades(&mut self, strategy: &str) {
        self.end_over_session();
        if self.studio_topic.has_nobody() {
            return;
        }
        if let Some(change) = self.studio.counted(&self.reader, strategy) {
            self.studio_topic.delta(self.clock.ts_ns(), change);
        }
    }

    /// Nobody listens any longer when the session has ended by itself.
    fn end_over_session(&mut self) {
        if self.session.with(|open| open.is_none()) {
            self.end_session();
        }
    }

    /// Says each record that has become durable since the last one was said (19 §5).
    fn say_new_records(&mut self) {
        if self.events.has_nobody() || self.journal.durable_seq() <= self.said {
            return;
        }
        if self.session.with(|open| open.is_none()) {
            return self.end_session();
        }
        match self.reader.records_after(self.said) {
            Ok(records) => {
                for (seq, record) in records {
                    self.said = seq;
                    let event = shown(&self.registry, &record);
                    self.events.delta(self.clock.ts_ns(), event);
                }
            }
            Err(error) => {
                tracing::error!("the new records cannot be shown: {error}");
                // Nobody could see that some are missing.
                self.events.remove_all();
            }
        }
    }

    /// The market thread has every topic but these three.
    fn subscribe(&mut self, topic: &Topic) -> Result<Subscription, EngineError> {
        self.check_session("subscribe")?;
        let number = self.next_subscriber;
        self.next_subscriber += 1;
        if *topic == Topic::Events && self.events.has_nobody() {
            self.said = self.journal.durable_seq();
        }
        let publisher = match topic {
            Topic::Events => &mut self.events,
            Topic::Studio => &mut self.studio_topic,
            _ => &mut self.config,
        };
        let messages = publisher.add(number);
        // After an error nobody receives, and the next message ends the subscriber.
        self.send_snapshot(number)?;
        let at = Place::Core;
        let id = SubscriberId { at, number };
        Ok(Subscription { id, messages })
    }

    fn unsubscribe(&mut self, number: u64) {
        self.config.remove(number);
        self.studio_topic.remove(number);
        self.events.remove(number);
    }

    fn resync(&mut self, id: Option<SubscriberId>) -> Result<bool, EngineError> {
        self.check_session("resync")?;
        id.map_or(Ok(false), |id| self.send_snapshot(id.number))
    }

    /// `false` says that there is no such subscriber, or none any more.
    fn send_snapshot(&mut self, number: u64) -> Result<bool, EngineError> {
        let now = self.clock.ts_ns();
        if !self.events.has(number) {
            let state = self.authority.snapshot();
            if self.config.snapshot(number, now, state) {
                return Ok(true);
            }
            let all = DefinitionsRequest {
                kind: None,
                state: None,
            };
            let state = self.studio.list(&self.reader, &all).map_err(not_read)?;
            return Ok(self.studio_topic.snapshot(number, now, state));
        }
        let newest = self.reader.newest_records(self.said, EVENTS);
        let newest = newest.map_err(|error| {
            self.events.remove(number);
            self.not_read(error)
        })?;
        let events = newest.iter().map(|record| shown(&self.registry, record));
        let events = events.collect();
        Ok(self.events.snapshot(number, now, RecentEvents { events }))
    }
}

impl Owned for Core {
    fn breaks_off(&mut self) {
        self.modes.ends();
    }
}

impl Drop for Core {
    /// Also after a panic the ModeController lets go of the data directory. The engine handle holds
    /// it longer than this.
    fn drop(&mut self) {
        self.modes.close();
    }
}

fn shown(registry: &Registry, record: &Record) -> JournalEvent {
    journal_event(record, shown_time(registry, record.ts_ns))
}

fn not_read(error: ReadError) -> EngineError {
    let error = EngineError::DataNotRead(error);
    tracing::error!("{error}");
    error
}

/// Why a call was not done. Only `Refused` has a registered reason code.
#[derive(Debug)]
pub enum EngineError {
    /// It was refused. This is an answer, and `dispatch` gives it as one.
    Refused(Refusal),
    /// The core has ended. Whether a change of this request is stored is not known; the next start
    /// shows it.
    Stopped,
    /// The subscription has ended.
    NotSubscribed,
    /// The stored configuration cannot be read, or it does not fit this build.
    NotRead(ConfigReadError),
    /// What is stored about the scanners and the strategies cannot be read.
    DataNotRead(ReadError),
    /// What is stored about the trades cannot be read or shown.
    TradesNotRead(TradesError),
    /// The answer could not be written as JSON.
    NotWritten(serde_json::Error),
    /// The system did not give what a hash or a recovery code needs.
    Secret(SecretError),
    /// A stored session could not be replayed for a preview.
    NotReplayed(PreviewError),
}

impl From<Refusal> for EngineError {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<Reason> for EngineError {
    fn from(reason: Reason) -> Self {
        Self::Refused(reason.into())
    }
}

impl From<SecretError> for EngineError {
    fn from(error: SecretError) -> Self {
        Self::Secret(error)
    }
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(refusal) => refusal.fmt(f),
            Self::Stopped => {
                f.write_str("the engine has stopped, and the request is not confirmed")
            }
            Self::NotSubscribed => f.write_str("the subscription has ended"),
            Self::NotRead(error) => write!(f, "the configuration cannot be read: {error}"),
            Self::DataNotRead(error) => error.fmt(f),
            Self::TradesNotRead(error) => error.fmt(f),
            Self::NotWritten(error) => write!(f, "the answer cannot be written: {error}"),
            Self::Secret(error) => error.fmt(f),
            Self::NotReplayed(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for EngineError {}

/// Why a thread of the engine ended before the shutdown.
#[derive(Clone, Debug)]
pub enum ShutdownError {
    /// The journal writer had failed. What it did not confirm may be stored all the same; the next
    /// start shows it.
    Journal(Arc<JournalError>),
    /// The core or the market thread panicked.
    Panicked,
    /// A thread did not end in time after a planned stop.
    Hangs,
}

impl fmt::Display for ShutdownError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Journal(error) => error.fmt(f),
            Self::Panicked => f.write_str("a thread of the engine panicked"),
            Self::Hangs => f.write_str("a thread of the engine did not answer in time"),
        }
    }
}

impl std::error::Error for ShutdownError {}

/// Why the engine did not start.
#[derive(Debug)]
pub enum StartError {
    /// Another engine runs on this data directory, and it was asked to show its window.
    AlreadyRunning,
    /// A fault of `database_integrity` (20): the database cannot be opened, or it is damaged.
    Integrity(IntegrityError),
    /// The data is that of another build, and this one cannot use it (08 §Update by hand).
    Update(UpdateError),
    /// The records cannot be read, or they are missing beside a copy of them (25 §7). No update
    /// has failed.
    Records(UpdateError),
    /// The version of this build was not journaled, so the next start checks the data again.
    Build(Fault),
    /// The journal writer did not start for another reason.
    Journal(JournalError),
    /// The journal does not say whether there is an owner, so it is never taken for a first run.
    Owner(ReadError),
    /// `NotThatOfTheJournal` is one of these; only a rebuild of the projections mends the tables.
    Config(config_authority::StartError),
    /// Which modes were in force cannot be read, so nothing starts with freer ones.
    Modes(ReadError),
    /// The scanners and the strategies, or the plan that follows from them.
    Definitions(definitions::StartError),
    /// Nobody would hear of anything, so nothing starts.
    Alerts(ReadError),
    /// The inbox of the alerts, or that of a run, cannot be opened.
    Inbox(String),
    /// A file of `content/` that ships inside the app cannot be read.
    Registry(RegistryError),
    /// The system did not start a thread of the engine.
    Thread(io::Error),
}

impl StartError {
    pub(crate) fn of(error: JournalError) -> Self {
        match error {
            JournalError::Instance(InstanceError::AlreadyRunning) => Self::AlreadyRunning,
            JournalError::Open(error @ OpenError::Sqlite(_)) => {
                Self::Integrity(IntegrityError::Open(error))
            }
            other => Self::Journal(other),
        }
    }

    fn of_update(error: UpdateError) -> Self {
        match error {
            UpdateError::NotOpened { .. } | UpdateError::Missing { .. } => Self::Records(error),
            UpdateError::Integrity(error) => Self::Integrity(error),
            other => Self::Update(other),
        }
    }
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyRunning => InstanceError::AlreadyRunning.fmt(f),
            Self::Integrity(error) => error.fmt(f),
            Self::Update(error) | Self::Records(error) => error.fmt(f),
            Self::Build(error) => write!(f, "cannot record that this build is installed: {error}"),
            Self::Journal(error) => error.fmt(f),
            Self::Owner(error) => write!(f, "the owner cannot be read: {error}"),
            Self::Config(error) => match error.reason() {
                Some(reason) => write!(f, "{}: {error}", reason.code),
                None => error.fmt(f),
            },
            Self::Modes(error) => write!(f, "the modes cannot be read: {error}"),
            Self::Definitions(error) => {
                write!(f, "the scanners and strategies cannot be read: {error}")
            }
            Self::Alerts(error) => write!(f, "the alerts cannot be read: {error}"),
            Self::Inbox(error) => write!(f, "the inbox of the alerts cannot be opened: {error}"),
            Self::Registry(error) => write!(f, "the registry cannot be read: {error}"),
            Self::Thread(error) => write!(f, "cannot start a thread of the engine: {error}"),
        }
    }
}

impl std::error::Error for StartError {}

/// The tests of the owner use the public parts too.
#[cfg(test)]
pub(crate) mod tests {
    mod modes;
    mod planned_stop;
    pub(crate) mod publish;
    mod settings;
    mod studio;

    use super::*;
    use crate::config_authority::InForce;
    use crate::config_authority::tests::{body_with, remove_newest};
    use crate::memory_store::MemoryStore;
    use crate::publisher::MESSAGES;
    use api::types::market::PlayedWith;
    use intellect_core::event::{ConfigCause, ConfigVersionApplied, VenueStateChanged};
    use intellect_core::reason::Kind;
    use intellect_core::scope::VenueId;
    use intellect_core::time::VirtualClock;
    use intellect_core::trading_types::{HaltCause, VenueState};
    use serde_json::json;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::fs;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{TryRecvError, channel};
    use std::time::Duration;

    /// It only turns a test that waits for ever into one that fails.
    pub const LIMIT: Duration = Duration::from_secs(60);
    const KEEP: &str = "backups.keep";
    const BACKUPS: &str = "Updates & Backups";
    const THIS_BUILD: &str = "2.1.0 0123abc";
    const NEXT_BUILD: &str = "2.2.0 4567cba";
    /// 2026-01-01.
    pub const NOW: i64 = 1_767_225_600_000_000_000;
    /// How long a session stays open after its last use (21 §5).
    const HOURS_12: i64 = 12 * 3_600 * 1_000_000_000;

    /// A fresh data directory under the system's temporary folder, removed at the end of the test.
    pub struct Temp(pub DataDir);

    impl Temp {
        pub fn new(test: &str) -> Self {
            let name = format!("intellect-engine-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(DataDir::open(Some(&dir)).unwrap())
        }

        fn try_start(&self) -> Result<Engine, StartError> {
            start(self, 7, clock())
        }

        fn start(&self) -> Engine {
            self.try_start().unwrap()
        }

        /// The latest committed version and its body, read beside the engine.
        fn stored(&self) -> (u64, String) {
            let stored = Reader::open(&self.0).unwrap().configuration();
            let stored = stored.unwrap().unwrap();
            (stored.version, stored.body)
        }

        /// The records of the journal without the alerts, which `alerts` has. Those come from a
        /// thread of their own, whenever it gets the time, and their ids are random.
        fn journal(&self) -> Vec<Record> {
            let records = Reader::open(&self.0).unwrap().records_after(0).unwrap();
            let records = records.into_iter().map(|(_, record)| record);
            let is_alert = |record: &Record| matches!(record.event, Event::AlertIntentCreated(_));
            records.filter(|record| !is_alert(record)).collect()
        }

        /// The alerts that the journal says were created, closed and acknowledged: three sets,
        /// without what the thread that wrote them has added, their ids and its times. The record
        /// that an alert stands for is named by its key, because its id has another place in the
        /// source after a restart.
        fn alerts(&self) -> [BTreeSet<String>; 3] {
            let records = Reader::open(&self.0).unwrap().records_after(0).unwrap();
            let named = |id| {
                let mut records = records.iter();
                let of_it = records.find(|(_, record)| record.event_id == id);
                of_it.map(|(_, record)| record.idempotency_key)
            };
            let mut alerts = HashMap::new();
            let mut sets = [const { BTreeSet::new() }; 3];
            for (_, record) in &records {
                let (id, set) = match &record.event {
                    Event::AlertIntentCreated(it) => {
                        let stands_for = named(it.last_event_id);
                        let says = (&it.key, &it.scope, it.severity, &it.text, it.times);
                        alerts.insert(it.alert_id, format!("{says:?} {stands_for:?}"));
                        (it.alert_id, 0)
                    }
                    Event::AlertClosed(it) => (it.alert_id, 1),
                    Event::AlertAcknowledged(it) => (it.alert_id, 2),
                    _ => continue,
                };
                sets[set].insert(alerts[&id].clone());
            }
            sets
        }

        /// Changes the content of the database while no engine runs.
        fn edit(&self, change: impl FnOnce(&mut Vec<u8>)) {
            let mut content = fs::read(self.0.intellect_db()).unwrap();
            change(&mut content);
            fs::write(self.0.intellect_db(), content).unwrap();
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            // The word of a LOAD waits for a start that may not come in a test.
            day::clear(self.0.path());
            let _ = fs::remove_dir_all(self.0.path());
        }
    }

    /// An engine with an open session and no owner, so the journal holds only the settings.
    pub fn start(temp: &Temp, seed: u64, clock: Arc<VirtualClock>) -> Result<Engine, StartError> {
        start_as(None, temp, seed, clock)
    }

    /// Only a build with a name journals it, as the first record of its first start.
    fn start_as(
        build: Option<&str>,
        temp: &Temp,
        seed: u64,
        clock: Arc<dyn Clock>,
    ) -> Result<Engine, StartError> {
        let (build, ids) = (build.map(str::to_owned), Box::new(SeededIds::new(seed)));
        let store = Arc::new(MemoryStore::default());
        let engine = Engine::start_as(build, &temp.0, clock, ids, store)?;
        open_session(&engine);
        Ok(engine)
    }

    /// The next record of a data directory on which no engine runs: its owner is there now, without
    /// a password. Nobody can sign in, and no test that calls this has to wait for a hash.
    pub fn record_an_owner(dir: &DataDir) {
        let mut ids = SeededIds::new(9);
        let install_id = InstallId::draw(&mut ids, TsNs(NOW)).unwrap();
        let writer = JournalWriter::start(dir, CHECKPOINT_THRESHOLD).unwrap();
        let created = OwnerProfileChanged::Created { install_id };
        let seq = writer.append(Record {
            event_id: EventId::draw(&mut ids, TsNs(NOW)).unwrap(),
            stream: Stream::System,
            idempotency_key: IdempotencyKey::from_bytes([249; 32]),
            event: Event::OwnerProfileChanged(created),
            ..foreign()
        });
        writer.wait_durable(seq.unwrap()).unwrap();
        writer.shutdown().unwrap();
    }

    /// From now on the journal knows this account at a broker.
    pub fn record_an_account(engine: &Engine, account: &str) {
        let build = NEXT_BUILD.to_owned();
        let record = Record {
            stream: Stream::Account(account.parse().unwrap()),
            event: Event::UpdateStateChanged(UpdateStateChanged::Installed { build }),
            ..foreign()
        };
        commit(engine, record);
    }

    /// A record that nobody waits for, which holds up a planned stop until it is durable.
    pub fn hand_a_record_over(engine: &Engine) {
        let handed = engine
            .core
            .ask(|core| core.journal.append(foreign_build(200)));
        handed.unwrap().unwrap();
    }

    /// What a LOAD of the sample day carries.
    pub fn load() -> Load {
        Load {
            session: "sample-day".to_owned(),
            start_capital: "25000".parse().unwrap(),
            runs: PlayedWith::Shipped,
            command_id: id(1),
        }
    }

    /// The same as the start behind a LOAD, on the text of any session file, with an open session.
    /// The day stands still.
    pub fn loaded(day: &'static str, temp: &Temp, clock: Arc<dyn Clock>) -> Engine {
        loaded_as(load(), day, temp, clock)
    }

    pub fn loaded_as(load: Load, day: &'static str, temp: &Temp, clock: Arc<dyn Clock>) -> Engine {
        if !temp.0.intellect_db().exists() {
            record_an_owner(&temp.0);
        }
        let session = Session {
            text: day,
            ..Session::named("sample-day").unwrap()
        };
        let lock = InstanceLock::take(&temp.0).unwrap();
        let (begin, ids) = (Begin::Play(load, session), Box::new(SeededIds::new(7)));
        let (starting, store) = (Starting::of(None), Arc::new(MemoryStore::default()));
        let engine = Engine::start_with(lock, &starting, begin, &temp.0, clock, ids, store);
        let engine = engine.unwrap();
        engine.core.ask(Core::open_session).unwrap();
        engine
    }

    /// Without a password.
    pub fn open_session(engine: &Engine) {
        engine.core.ask(Core::open_session).unwrap();
    }

    pub fn modes_of(engine: &Engine) -> &ModeController {
        &engine.modes
    }

    pub fn end_session(engine: &Engine) {
        engine.core.ask(Core::end_session).unwrap();
    }

    /// The settings of this engine, which follow each change of them.
    pub fn in_force_of(engine: &Engine) -> InForce {
        engine.core.ask(|core| core.authority.in_force()).unwrap()
    }

    pub fn clock() -> Arc<VirtualClock> {
        Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)))
    }

    pub fn id(n: u32) -> String {
        format!("019b76da-a87b-7f5a-875c-{n:012x}")
    }

    pub fn call(op: &str, request: Value) -> String {
        json!({"op": op, "request": request}).to_string()
    }

    /// Command `n` has an id and a key of its own.
    pub fn command(n: u32, op: &str, body: Value) -> String {
        let key = format!("{n:064x}");
        let envelope = json!({"command_id": id(n), "idempotency_key": key, "body": body});
        call(op, envelope)
    }

    pub fn send(engine: &Engine, request: &str) -> Value {
        serde_json::from_str(&engine.dispatch(request).unwrap()).unwrap()
    }

    /// Does this work on the market thread.
    pub fn in_the_market<A: Send + 'static>(
        engine: &Engine,
        work: impl FnOnce(&mut Market) -> A + Send + 'static,
    ) -> A {
        engine.market.ask(work).unwrap()
    }

    /// Does this work on the thread of the trades.
    pub fn in_the_trades<A: Send + 'static>(
        engine: &Engine,
        work: impl FnOnce(&mut Trades) -> A + Send + 'static,
    ) -> A {
        engine.trades.ask(work).unwrap()
    }

    /// Does this work on the definitions, as the core does a command.
    pub fn on_the_definitions<A: Send + 'static>(
        engine: &Engine,
        work: impl FnOnce(&mut Definitions) -> A + Send + 'static,
    ) -> A {
        engine.core.ask(|core| core.studio(work)).unwrap()
    }

    /// The market thread panics in a request, and the caller gets an answer all the same.
    pub fn panic_in_the_market(engine: &Engine) {
        let is_first = Arc::new(AtomicBool::new(true));
        let work = move |_: &mut Market| assert!(!is_first.swap(false, Ordering::SeqCst), "why");
        engine.ask_market(work).unwrap();
    }

    /// From now on no record can be made durable.
    pub fn stop_journal(engine: &Engine) {
        let stopped = engine.core.ask(|core| core.journal.shutdown());
        stopped.unwrap().unwrap();
    }

    /// From now on no query finds its table. Gives the folder that the reader has open.
    pub fn break_reader(engine: &Engine, test: &str) -> Temp {
        let other = Temp::new(test);
        drop(JournalWriter::start(&other.0, CHECKPOINT_THRESHOLD).unwrap());
        let reader = Reader::open(&other.0).unwrap();
        fs::write(other.0.intellect_db(), "").unwrap();
        engine.core.ask(|core| core.reader = reader).unwrap();
        other
    }

    /// A record of somebody else has the id that the record of a new owner draws, after the one of
    /// version 1 and that of the install. So its commit fails.
    pub fn take_the_id_of_the_owner(engine: &Engine) {
        let mut ids = SeededIds::new(7);
        ids.continue_at(2);
        take_the_next_id(engine, &mut ids, TsNs(NOW));
    }

    /// The same for the next record of an engine that has an owner.
    pub fn fail_the_next_commit(engine: &Engine, now: TsNs) {
        let mut ids = SeededIds::new(7);
        // One for each record, and the one of the install.
        ids.continue_at(journaled(engine) + 1);
        take_the_next_id(engine, &mut ids, now);
    }

    /// One id comes twice, so the journal fails (10 §2).
    pub fn fail_the_journal(engine: &Engine) {
        let twice = vec![foreign(), foreign()];
        let handed = engine.core.ask(|core| core.journal.hand_over(twice));
        handed.unwrap().unwrap();
    }

    fn take_the_next_id(engine: &Engine, ids: &mut SeededIds, at: TsNs) {
        let event_id = EventId::draw(ids, at).unwrap();
        commit(
            engine,
            Record {
                event_id,
                ..foreign()
            },
        );
    }

    /// How many records the journal has, with the alerts of all of them.
    pub fn journaled(engine: &Engine) -> u64 {
        alerts_are_written(engine);
        engine.core.ask(|core| core.journal.durable_seq()).unwrap()
    }

    /// Returns when every record that is durable now has its alerts, and these are durable too.
    pub fn alerts_are_written(engine: &Engine) {
        // The thread looks after each job, so the second one comes after a look.
        engine.notify.ask(|_| ()).unwrap();
        engine.notify.ask(|_| ()).unwrap();
        let waited = engine.core.ask(|core| {
            let seqs = core.journal.hand_over(Vec::new())?;
            core.journal.wait_durable(seqs.end - 1)
        });
        // A journal that has failed writes none.
        let _ = waited.unwrap();
    }

    /// The thread of the alerts sleeps until the value is dropped.
    pub fn hold_the_alerts(engine: &Engine) -> impl Sized + use<> {
        let (wakes, sleeps) = channel::<()>();
        let (says, begins) = channel();
        let notify = engine.notify.clone();
        thread::spawn(move || {
            notify.ask(move |_| {
                says.send(()).unwrap();
                let _ = sleeps.recv();
            })
        });
        begins.recv().unwrap();
        wakes
    }

    /// The platform halts, and what was wrong is over at once.
    pub fn halt_for_a_moment(engine: &Engine) {
        let cause = HaltCause::LedgerUnbalancedEntries;
        engine.modes.halt(cause);
        engine.modes.healthy(cause);
    }

    /// Durable first: in one transaction with a record that fails it would be rolled back too.
    fn commit(engine: &Engine, record: Record) {
        let committed = engine.core.ask(|core| {
            let seq = core.journal.append(record)?;
            core.journal.wait_durable(seq)
        });
        committed.unwrap().unwrap();
    }

    fn save(engine: &Engine, n: u32, keep: i64) -> Value {
        let body = json!({"values": {KEEP: keep}});
        send(engine, &command(n, "config.save_draft", body))
    }

    fn apply(engine: &Engine, n: u32, hash: &Value) -> Value {
        let body = json!({"draft_hash": hash});
        send(engine, &command(n, "config.apply", body))
    }

    /// Saves the value with command `n` and applies it with command `n + 1`.
    fn change(engine: &Engine, n: u32, keep: i64) {
        let hash = &save(engine, n, keep)["draft_hash"];
        assert_eq!(apply(engine, n + 1, hash), json!({"command_id": id(n + 1)}));
    }

    /// Gives the recovery code.
    fn create_owner(engine: &Engine, n: u32) -> Value {
        let password = "correct horse battery";
        let new = json!({"password": password, "password_again": password});
        let mut created = send(engine, &command(n, "owner.create", new));
        assert_eq!(created["command_id"], id(n));
        created["recovery_code"].take()
    }

    fn section(engine: &Engine) -> Value {
        send(engine, &call("config.section", json!({"section": BACKUPS})))
    }

    fn section_with(version: u64, keep: i64) -> Value {
        json!({"version": version, "values": {KEEP: keep}, "waiting": []})
    }

    fn subscribe(engine: &Engine) -> Subscription {
        engine.subscribe(Topic::Config).unwrap()
    }

    /// The next message, which is there already.
    fn next(subscription: &Subscription) -> Value {
        serde_json::from_str(&subscription.messages.try_recv().unwrap()).unwrap()
    }

    fn nothing_more(subscription: &Subscription) -> TryRecvError {
        subscription.messages.try_recv().unwrap_err()
    }

    fn has_no_subscriber(engine: &Engine) -> bool {
        let is_empty = engine.core.ask(|core| core.config.has_nobody());
        is_empty.unwrap()
    }

    fn message(kind: &str, seq: u64, ts_ns: i64, data: Value) -> Value {
        json!({"v": 1, "topic": "config", "kind": kind, "seq": seq, "ts_ns": ts_ns, "data": data})
    }

    fn snapshot(seq: u64, version: u64) -> Value {
        let data = json!({"version": version, "waiting": []});
        message("snapshot", seq, NOW, data)
    }

    /// The outcome of command `n`.
    fn applied(seq: u64, n: u32, version: u64) -> Value {
        let data = json!({
            "state": "APPLIED", "command_id": id(n), "version": version, "applied_ts_ns": NOW,
            "waiting": [],
        });
        message("delta", seq, NOW, data)
    }

    fn assert_stopped<T: fmt::Debug>(result: Result<T, EngineError>) {
        assert!(matches!(result, Err(EngineError::Stopped)), "{result:?}");
    }

    /// The record of version 2 that somebody else hands over.
    fn foreign() -> Record {
        Record {
            event_id: EventId::draw(&mut SeededIds::new(8), TsNs(NOW)).unwrap(),
            stream: Stream::Config,
            ts_ns: TsNs(NOW),
            mono_ns: MonoNs(5),
            causation_id: None,
            correlation_id: None,
            idempotency_key: IdempotencyKey::from_bytes([250; 32]),
            event: Event::ConfigVersionApplied(ConfigVersionApplied {
                number: 2,
                body: body_with(20),
                cause: ConfigCause::OwnerEdit,
                changes: Vec::new(),
            }),
        }
    }

    #[test]
    fn an_applied_value_is_there_after_a_shutdown_and_a_new_start() {
        let temp = Temp::new("again");
        let engine = temp.start();
        assert_eq!(section(&engine), section_with(1, 14));
        change(&engine, 1, 15);
        assert_eq!(section(&engine), section_with(2, 15));
        engine.shutdown().unwrap();
        // Everything is closed although the handle still exists: the writer closed last, so its
        // log is in the file.
        assert!(!temp.0.path().join("intellect.db-wal").exists());
        let again = temp.start();
        assert_eq!(section(&again), section_with(2, 15));
        // A dropped handle ends in the same way.
        change(&again, 3, 16);
        drop(again);
        assert_eq!(section(&temp.start()), section_with(3, 16));
    }

    /// Here its thread hangs, and as many requests wait for it as there is room for.
    #[test]
    fn the_end_of_the_core_and_of_the_journal_never_waits_for_the_market() {
        let temp = Temp::new("market-hangs");
        let engine = temp.start();
        let (open, gate) = channel::<()>();
        let (hangs, begun) = channel();
        let wait: Job<Market> = Box::new(move |_| {
            hangs.send(()).unwrap();
            let _ = gate.recv_timeout(LIMIT);
        });
        engine.market.0.send(Some(wait)).unwrap();
        begun.recv_timeout(LIMIT).unwrap();
        while engine.market.0.try_send(Some(Box::new(|_| ()))).is_ok() {}
        thread::scope(|scope| {
            let ended = scope.spawn(|| engine.shutdown());
            while JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).is_err() {
                thread::sleep(Duration::from_millis(5));
            }
            // The data directory is free, and whoever ends the engine still waits.
            assert!(!ended.is_finished());
            ended.join().unwrap().unwrap();
        });
        // The thread hangs all the same.
        open.send(()).unwrap();
        temp.start();
    }

    #[test]
    fn a_panic_of_the_market_thread_ends_the_market_data_and_nothing_else() {
        let temp = Temp::new("market-panics");
        let engine = temp.start();
        panic_in_the_market(&engine);
        change(&engine, 1, 15);
        assert_eq!(section(&engine), section_with(2, 15));
        let quotes = json!({"symbols": ["SPX"]});
        let found = send(&engine, &call("market.quotes", quotes));
        assert_eq!(found["quotes"][0]["quality"], "DOWN");
        let error = engine.shutdown().unwrap_err();
        assert!(matches!(error, ShutdownError::Panicked), "{error:?}");
        assert_eq!(temp.stored(), (2, body_with(15)));
    }

    #[test]
    fn a_shutdown_finishes_what_was_accepted_and_returns_after_the_last_commit() {
        let temp = Temp::new("shutdown");
        let engine = temp.start();
        let subscription = subscribe(&engine);
        let (open, gate) = channel::<()>();
        let (answer, answers) = channel();
        let wait: Job<Core> = Box::new(move |_| gate.recv().unwrap());
        engine.core.0.send(Some(wait)).unwrap();
        // Accepted while the core is busy, and nobody waits for them yet.
        for n in 1..=20 {
            let answer = answer.clone();
            let work: Job<Core> = Box::new(move |core| {
                let hash = |saved: &Answer| match saved {
                    Answer::DraftSaved(saved) => saved.draft_hash.clone(),
                    other => panic!("{other:?}"),
                };
                let envelope = |n: u32, body: Value| {
                    let key = format!("{n:064x}");
                    json!({"command_id": id(n), "idempotency_key": key, "body": body})
                };
                let values = json!({"values": {KEEP: 20 + n}});
                let draft = CommandEnvelope::read(envelope(n, values)).unwrap();
                let hash = hash(&core.authority.save_draft(draft));
                let body = json!({"draft_hash": hash});
                let command = CommandEnvelope::read(envelope(100 + n, body)).unwrap();
                core.apply(command, Ok(()));
                answer.send(n).unwrap();
            });
            engine.core.0.send(Some(work)).unwrap();
        }
        open.send(()).unwrap();
        thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| {
                    engine.shutdown().unwrap();
                    assert_eq!(temp.stored(), (21, body_with(40)));
                });
            }
        });
        assert_eq!(answers.try_iter().count(), 20);
        // The subscription has every message and then its end.
        assert_eq!(next(&subscription), snapshot(0, 1));
        for (seq, n) in (1..=20).zip(101..) {
            assert_eq!(next(&subscription), applied(seq, n, seq + 1));
        }
        assert_eq!(nothing_more(&subscription), TryRecvError::Disconnected);
    }

    #[test]
    fn after_a_shutdown_every_call_is_an_error_and_a_second_shutdown_does_nothing() {
        let temp = Temp::new("stopped");
        let engine = temp.start();
        let id = subscribe(&engine).id;
        engine.shutdown().unwrap();
        engine.shutdown().unwrap();
        let section = json!({"section": BACKUPS});
        for request in [
            call("system.version", json!({})),
            call("config.section", section),
            command(1, "config.save_draft", json!({"values": {}})),
            command(2, "config.apply", json!({"draft_hash": ""})),
        ] {
            assert_stopped(engine.dispatch(&request));
        }
        assert_stopped(engine.subscribe(Topic::Config));
        assert_stopped(engine.resync(Some(id)));
        assert_stopped(engine.unsubscribe(id));
    }

    #[test]
    fn an_error_says_no_more_than_is_known() {
        let text = "the engine has stopped, and the request is not confirmed";
        assert_eq!(EngineError::Stopped.to_string(), text);
        let text = "the subscription has ended";
        assert_eq!(EngineError::NotSubscribed.to_string(), text);
        let error = serde_json::from_str::<Value>("x").unwrap_err();
        let text = format!("the answer cannot be written: {error}");
        assert_eq!(EngineError::NotWritten(error).to_string(), text);
        let error = EngineError::Secret(SecretError::Random(getrandom::Error::UNEXPECTED));
        let text = "the system gave no random bytes: ";
        assert!(error.to_string().starts_with(text), "{error}");
        let refusal = Refusal::invalid_shape("body", "why");
        let text = "Intellect could not read a part of this request, so the request changed nothing. If \
                    you typed a value, correct it; if not, open the page again";
        assert_eq!(EngineError::Refused(refusal).to_string(), text);
        let error = StartError::of(JournalError::Panicked);
        assert_eq!(error.to_string(), "the journal writer panicked");
        let error = StartError::Thread(io::Error::other("why"));
        assert_eq!(
            error.to_string(),
            "cannot start a thread of the engine: why"
        );
    }

    #[test]
    fn a_second_start_on_the_same_directory_is_already_running() {
        let temp = Temp::new("second");
        let engine = temp.start();
        let error = temp.try_start().err().unwrap();
        assert!(matches!(error, StartError::AlreadyRunning), "{error:?}");
        assert_eq!(error.to_string(), "already running");
        change(&engine, 1, 15);
    }

    /// Two settings, between them a refused draft and the owner, and queries, one request at a
    /// time. The clock moves before each setting. If `restart` says so, the engine starts again
    /// once without an owner and once with one. It gives the records and the alerts.
    fn run(name: &str, seed: u64, restart: bool) -> (Vec<Record>, [BTreeSet<String>; 3]) {
        let temp = Temp::new(name);
        let clock = clock();
        let start = || start(&temp, seed, Arc::clone(&clock)).unwrap();
        let mut engine = start();
        for (n, keep) in [(1, 15), (3, 91), (5, 16)] {
            clock.set(TsNs(NOW + i64::from(n)), MonoNs(i64::from(n)));
            change(&engine, n, keep);
            section(&engine);
            if n == 3 {
                create_owner(&engine, 7);
            }
            if restart && n != 5 {
                engine.shutdown().unwrap();
                engine = start();
            }
        }
        engine.shutdown().unwrap();
        assert_eq!(temp.stored(), (3, body_with(16)));
        let journal = temp.journal();
        let [.., last] = &journal[..] else {
            panic!("{journal:?}");
        };
        assert_eq!(journal.len(), 4);
        assert_eq!(last.idempotency_key, format!("{:064x}", 6).parse().unwrap());
        // The fourth record has the fifth id of the source: the install has one too. A start goes on
        // behind the alerts that stand in the journal by then: one after the first version, and
        // for the second start the same one.
        let mut ids = SeededIds::new(seed);
        ids.continue_at(if restart { 5 } else { 4 });
        let expected = EventId::draw(&mut ids, TsNs(NOW + 5)).unwrap();
        assert_eq!(last.event_id, expected);
        (journal, temp.alerts())
    }

    /// A lost broker is told and acknowledged, and the next start does not find it again.
    #[test]
    fn t_a_012_the_same_facts_create_close_and_acknowledge_the_same_alerts() {
        let run = |name: &str| {
            let temp = Temp::new(name);
            let clock = clock();
            let engine = start(&temp, 7, Arc::clone(&clock)).unwrap();
            change(&engine, 1, 15);
            let event_id = EventId::draw(&mut SeededIds::new(70), TsNs(NOW)).unwrap();
            let lost = VenueStateChanged {
                venue: VenueId::Ibkr,
                state: VenueState::Down,
            };
            let lost = Record {
                event_id,
                stream: Stream::System,
                idempotency_key: IdempotencyKey::of(event_id.as_bytes()),
                event: Event::VenueStateChanged(lost),
                ..foreign()
            };
            let handed = engine.core.ask(|core| core.journal.append(lost)).unwrap();
            handed.unwrap();
            alerts_are_written(&engine);
            alerts_are_written(&engine);
            let page = serde_json::from_value(json!({"before": null})).unwrap();
            let page = engine.notify.ask(move |notify| notify.page(&page));
            let page = serde_json::to_value(page.unwrap().unwrap()).unwrap();
            let alert = &page["alerts"][0];
            assert_eq!(alert["waits_for_owner"], true, "{page:#}");
            let body = json!({"alert_id": alert["alert_id"]});
            let key = format!("{:064x}", 9);
            let seen = json!({"command_id": id(9), "idempotency_key": key, "body": body});
            let seen = CommandEnvelope::read(seen).unwrap();
            let seen = engine.notify.ask(move |notify| notify.acknowledges(seen));
            seen.unwrap().unwrap();
            engine.shutdown().unwrap();
            start(&temp, 7, clock).unwrap().shutdown().unwrap();
            temp.alerts()
        };
        let sets = run("alerts-1");
        assert_eq!(sets.each_ref().map(BTreeSet::len), [2, 1, 1], "{sets:#?}");
        for (n, other) in (2..5).map(|n| (n, run(&format!("alerts-{n}")))) {
            assert_eq!(other, sets, "run {n}");
        }
    }

    #[test]
    fn t_a_012_the_same_requests_clock_and_seed_give_the_same_journal_rows() {
        let (journal, alerts) = run("run-1", 7, true);
        assert_eq!(run("run-2", 7, true), (journal.clone(), alerts.clone()));
        assert_ne!(run("run-4", 8, true).0, journal);
        // One for each version that a change has made.
        assert_eq!(alerts.each_ref().map(BTreeSet::len), [2, 0, 0]);
        // Without a restart the ids have other places in the source, and nothing else differs.
        let without_ids = |journal: Vec<Record>| {
            let records = journal.into_iter().map(|record| {
                let is_the_owner = matches!(record.event, Event::OwnerProfileChanged(_));
                let event = (!is_the_owner).then_some(record.event);
                (record.ts_ns, record.idempotency_key, event)
            });
            records.collect::<Vec<_>>()
        };
        let (other, of_other) = run("run-3", 7, false);
        assert_eq!(without_ids(other), without_ids(journal));
        assert_eq!(of_other, alerts);
    }

    /// Nobody makes alerts any more. The status leaves the number out, because it is no zero.
    #[test]
    fn a_dead_alert_thread_has_no_number_in_the_status() {
        let temp = Temp::new("alerts-dead");
        let engine = temp.start();
        let status = || send(&engine, &call("system.status", json!({})));
        assert_eq!(status()["alerts_waiting"], 0);
        let dies = engine
            .notify
            .ask(|_| -> () { panic!("a test ends the thread") });
        assert!(dies.is_err());
        // The panic drops the answer first and Notify itself after that, which leaves the mark.
        crate::market_loop::tests::until(|| engine.notify.waiting().is_none());
        let status = status();
        assert!(status.get("alerts_waiting").is_none(), "{status}");
        assert_eq!(status["data_state"], "READY");
        // What is asked of it is refused and never answered with an empty list.
        assert!(engine.notify.ask(|_| ()).is_err());
        let ended = engine.shutdown();
        assert!(matches!(ended, Err(ShutdownError::Panicked)), "{ended:?}");
    }

    #[test]
    fn the_four_operations_are_answered_in_the_shapes_of_the_contract() {
        let temp = Temp::new("operations");
        let engine = temp.start();
        let versions = |build: &str, commit: &str| {
            json!({
                "build_version": build,
                "build_commit": commit,
                "contract_version": CONTRACT_VERSION,
            })
        };
        let known = |told: Option<&'static str>| told.unwrap_or("unknown");
        let served = versions(known(BUILD), known(COMMIT));
        assert_eq!(send(&engine, &call("system.version", json!({}))), served);
        let told = version(Some("2.0.0"), Some("15767d9"));
        assert_eq!(json!(told), versions("2.0.0", "15767d9"));
        assert_eq!(json!(version(None, None)), versions("unknown", "unknown"));
        assert_eq!(section(&engine), section_with(1, 14));
        // SHA-256 of `1 {"backups.keep":15}`, computed outside this program.
        let hash = "b6bc3bfc36ef8eccf95294926e77af8e8c7215be84ddc8b7da83964b0fd0a635";
        let saved = json!({"command_id": id(1), "draft_hash": hash});
        assert_eq!(save(&engine, 1, 15), saved);
        let accepted = json!({"command_id": id(2)});
        assert_eq!(apply(&engine, 2, &saved["draft_hash"]), accepted);
        assert_eq!(section(&engine), section_with(2, 15));
    }

    #[test]
    fn t_a_018_every_refusal_has_a_registered_code_and_the_evidence_of_its_schema() {
        let temp = Temp::new("refusals");
        let engine = temp.start();
        let shape = |field: &str| ("INVALID_SHAPE", "field", field.to_owned());
        let unknown = |kind: &str| ("UNKNOWN_ID", "kind", kind.to_owned());
        let deep = "[".repeat(100_000);
        let draft = json!({"draft_hash": "none"});
        for (request, (code, name, value)) in [
            (String::new(), shape("request")),
            ("\0{".to_owned(), shape("request")),
            (deep, shape("request")),
            ("[\"system.version\", {}]".to_owned(), shape("request")),
            (
                json!({"op": "system.version"}).to_string(),
                shape("request"),
            ),
            (
                json!({"op": 7, "request": {}}).to_string(),
                shape("request"),
            ),
            (
                json!({"op": "system.version", "request": {}, "more": 1}).to_string(),
                shape("request"),
            ),
            (call("topic.config", json!({})), shape("op")),
            (
                call("subscribe", json!({"topics": ["config"]})),
                shape("op"),
            ),
            (call("", json!({})), shape("op")),
            (call("system.version", json!({"more": 1})), shape("request")),
            (call("config.section", json!({})), shape("request")),
            (call("config.save_draft", json!({})), shape("command_id")),
            (
                command(1, "config.save_draft", draft.clone()),
                shape("body"),
            ),
            (
                command(1, "config.apply", json!({"values": {}})),
                shape("body"),
            ),
            (
                call("config.section", json!({"section": "None"})),
                unknown("section"),
            ),
            (command(1, "config.apply", draft), unknown("draft")),
        ] {
            let refusal = send(&engine, &request);
            let shown = request.get(..80).unwrap_or(&request);
            assert_eq!(refusal["reason_code"], code, "{shown}");
            assert_eq!(refusal["evidence"][name], value, "{shown}");
            let registered: ReasonCode = code.parse().unwrap();
            let schema = registered.entry().evidence_schema;
            assert_eq!(refusal["evidence"].as_object().unwrap().len(), schema.len());
            for field in schema {
                assert!(matches!(field.kind, Kind::Text(_)));
                assert!(refusal["evidence"][field.name].is_string(), "{shown}");
            }
        }
        let refusal = send(&engine, &call("config.section", json!({"section": "None"})));
        let text = ReasonCode::UnknownId.entry().text;
        assert_eq!(refusal["message"], text.replace("{kind}", "section"));
        let refusal = send(&engine, &call("orders.unknown", json!({})));
        assert_eq!(
            refusal["evidence"]["problem"],
            "no operation `orders.unknown`"
        );
    }

    pub fn refused(error: EngineError) -> Value {
        match error {
            EngineError::Refused(refusal) => json!(refusal),
            other => panic!("no refusal: {other}"),
        }
    }

    fn not_logged_in(operation: &str) -> Value {
        let operation = EvidenceValue::Text(operation.to_owned());
        json!(Refusal::from(Reason::new(
            ReasonCode::NotLoggedIn,
            [("operation", operation)]
        )))
    }

    /// An arm of `answer` alone serves nothing.
    #[test]
    fn an_operation_that_is_not_declared_is_refused_although_the_engine_could_answer_it() {
        let temp = Temp::new("declared");
        let engine = temp.start();
        for (at, operation) in OPERATIONS.iter().enumerate() {
            let request = call(operation.name, json!({}));
            // The list as it was before this operation came.
            let error = engine.answer(&OPERATIONS[..at], &request, 0).unwrap_err();
            let problem = format!("no operation `{}`", operation.name);
            let refusal = json!(Refusal::invalid_shape("op", &problem));
            assert_eq!(refused(error), refusal);
        }
    }

    #[test]
    fn a_locked_app_answers_only_what_is_free_and_says_nothing_about_the_shape() {
        let temp = Temp::new("locked");
        let engine = temp.start();
        let wrong = || Refusal::invalid_shape("request", "why");
        let refuse = |call: &str| refused(engine.refuse(call, wrong()));
        engine.core.ask(Core::end_session).unwrap();
        for operation in OPERATIONS {
            let name = operation.name;
            let is_free = match name {
                // It leads out of a session, and none is loaded.
                "player.control" => false,
                // There is no owner yet.
                "system.shutdown" => true,
                _ => operation.while_locked,
            };
            // The body does not fit, or there is none.
            for request in [call(name, json!([])), json!({"op": name}).to_string()] {
                let malformed = send(&engine, &request);
                if is_free {
                    assert_eq!(malformed["reason_code"], "INVALID_SHAPE");
                } else {
                    assert_eq!(malformed, not_logged_in(name));
                }
            }
            let expected = if is_free {
                json!(wrong())
            } else {
                not_logged_in(name)
            };
            assert_eq!(refuse(name), expected);
        }
        // The calls of the transport. A name that nobody knows is no way around the check.
        let error = engine.subscribe(Topic::Config).unwrap_err();
        assert_eq!(refused(error), not_logged_in("subscribe"));
        let quotes = Topic::Quotes("SPX".to_owned());
        // That there is no such topic is not said either.
        for topic in [quotes, Topic::Quotes("ES".to_owned())] {
            let error = engine.subscribe(topic).unwrap_err();
            assert_eq!(refused(error), not_logged_in("subscribe"));
        }
        let of = |at| SubscriberId { at, number: 0 };
        for id in [None, Some(of(Place::Core)), Some(of(Place::Market))] {
            let error = engine.resync(id).unwrap_err();
            assert_eq!(refused(error), not_logged_in("resync"));
        }
        engine.unsubscribe(of(Place::Core)).unwrap();
        engine.unsubscribe(of(Place::Market)).unwrap();
        for call in ["subscribe", "resync", "orders.unknown"] {
            assert_eq!(refuse(call), not_logged_in(call));
        }
        for call in ["unsubscribe", "heartbeat"] {
            assert_eq!(refuse(call), json!(wrong()));
        }

        // An open one names what is wrong. Without an engine there is no refusal to give.
        engine.core.ask(Core::open_session).unwrap();
        for call in ["subscribe", "resync", "config.apply"] {
            assert_eq!(refuse(call), json!(wrong()));
        }
        engine.shutdown().unwrap();
        let error = engine.refuse("subscribe", wrong());
        assert!(matches!(error, EngineError::Stopped), "{error:?}");
    }

    /// The other half, that an operation moves the end, is with the tests of the owner.
    #[test]
    fn the_calls_of_the_transport_do_not_move_the_end_of_a_session() {
        let temp = Temp::new("no-use");
        let clock = clock();
        let engine = start(&temp, 7, Arc::clone(&clock)).unwrap();
        clock.set(TsNs(NOW + HOURS_12 - 1), MonoNs(5 + HOURS_12 - 1));
        let subscription = subscribe(&engine);
        engine.resync(Some(subscription.id)).unwrap();
        engine.unsubscribe(subscription.id).unwrap();
        engine.refuse("config.apply", Refusal::invalid_shape("request", "why"));
        clock.set(TsNs(NOW + HOURS_12), MonoNs(5 + HOURS_12));
        assert_eq!(section(&engine), not_logged_in("config.section"));
    }

    #[test]
    fn a_session_that_ends_takes_the_subscriptions_with_it() {
        let temp = Temp::new("session-end");
        let clock = clock();
        let engine = start(&temp, 7, Arc::clone(&clock)).unwrap();
        let signed_out = subscribe(&engine);
        next(&signed_out);
        engine.core.ask(Core::end_session).unwrap();
        assert_eq!(nothing_more(&signed_out), TryRecvError::Disconnected);

        // One that runs out is noticed at the next message, which nobody gets.
        engine.core.ask(Core::open_session).unwrap();
        let ran_out = subscribe(&engine);
        next(&ran_out);
        for (after, is_sent) in [(HOURS_12 - 1, true), (HOURS_12, false)] {
            clock.set(TsNs(NOW + after), MonoNs(5 + after));
            let publish = |core: &mut Core| {
                core.publish(ConfigOutcome::Applied {
                    command_id: None,
                    version: 2,
                    applied_ts_ns: TsNs(NOW),
                    waiting: Vec::new(),
                });
            };
            engine.core.ask(publish).unwrap();
            let expected = if is_sent {
                Ok(1)
            } else {
                Err(TryRecvError::Disconnected)
            };
            let sent = ran_out.messages.try_recv();
            assert_eq!(
                sent.map(|message| message.matches("delta").count()),
                expected
            );
        }
        assert!(has_no_subscriber(&engine));
    }

    #[test]
    fn a_subscriber_gets_the_snapshot_and_then_every_outcome_once() {
        let temp = Temp::new("topic");
        let clock = clock();
        let engine = start(&temp, 7, Arc::clone(&clock)).unwrap();
        let first = subscribe(&engine);
        assert_eq!(next(&first), snapshot(0, 1));
        // A draft that is saved is no outcome.
        change(&engine, 1, 15);
        assert_eq!(next(&first), applied(1, 2, 2));
        // The key comes again, and an apply is refused.
        apply(&engine, 2, &json!("any"));
        apply(&engine, 3, &json!("any"));
        assert_eq!(nothing_more(&first), TryRecvError::Empty);

        let second = subscribe(&engine);
        assert_eq!(next(&second), snapshot(1, 2));
        clock.set(TsNs(NOW + 1), MonoNs(6));
        change(&engine, 5, 2);
        let problem = json!({"field": KEEP, "problem": "2 is outside the bounds 3 to 90"});
        let rejected = json!({
            "state": "REJECTED",
            "command_id": id(6),
            "reason_code": "CONFIG_VALIDATION_FAILED",
            "evidence": {"target": "config", "problems": [problem]},
        });
        let rejected = message("delta", 2, NOW + 1, rejected);
        assert_eq!([next(&first), next(&second)], [rejected.clone(), rejected]);

        clock.set(TsNs(NOW), MonoNs(7));
        engine.resync(Some(first.id)).unwrap();
        assert_eq!(next(&first), snapshot(2, 2));
        assert_eq!(nothing_more(&second), TryRecvError::Empty);

        engine.unsubscribe(first.id).unwrap();
        assert_eq!(nothing_more(&first), TryRecvError::Disconnected);
        let error = engine.resync(Some(first.id)).unwrap_err();
        assert!(matches!(error, EngineError::NotSubscribed), "{error:?}");
        engine.unsubscribe(first.id).unwrap();
        change(&engine, 7, 16);
        assert_eq!(next(&second), applied(3, 8, 3));
    }

    /// Of topics that two threads own.
    #[test]
    fn the_topics_of_one_call_all_begin_or_none_does() {
        let temp = Temp::new("topics-of-a-call");
        let engine = temp.start();
        let (begun, ended) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
        let quotes = |symbol: &str| Topic::Quotes(symbol.to_owned());
        let to_each = |topics| {
            let subscribe = |topic| {
                let new = engine.subscribe(topic)?;
                begun.borrow_mut().push(new.id);
                Ok(new)
            };
            let unsubscribe = |id| {
                ended.borrow_mut().push(id);
                engine.unsubscribe(id)
            };
            Subscription::to_each(topics, subscribe, unsubscribe)
        };
        let error = to_each(vec![quotes("XSP"), quotes("SPX"), Topic::Config]).unwrap_err();
        assert!(matches!(error, EngineError::Refused(_)), "{error:?}");
        assert_eq!(begun.borrow().len(), 2);
        assert_eq!(*ended.borrow(), *begun.borrow());
        // One that is named twice is one.
        let all = to_each(vec![quotes("SPX"), Topic::Config, quotes("SPX")]).unwrap();
        assert_eq!(ended.borrow().len(), 2);
        let topics: Vec<_> = all.iter().map(|(topic, _)| topic.to_string()).collect();
        assert_eq!(topics, ["config", "quotes:SPX"]);
        for (topic, subscription) in &all {
            assert_eq!(next(subscription)["topic"], topic.to_string());
            assert_eq!(nothing_more(subscription), TryRecvError::Empty);
        }
        engine.shutdown().unwrap();
    }

    /// The name of the record in each message of the topic `events`, with its first fact.
    fn event(data: &Value) -> (String, Value) {
        let name = data["event"].as_str().unwrap().to_owned();
        (name, data["facts"][0]["value"]["value"].clone())
    }

    #[test]
    fn t_api_157_the_newest_150_records_come_first_and_then_each_new_one() {
        let temp = Temp::new("events");
        let engine = temp.start();
        // Of installed builds, because they change nothing else. The first record is version 1.
        let records: Vec<_> = (0..=150).map(foreign_build).collect();
        let committed = engine.core.ask(|core| {
            let last = core.journal.hand_over(records)?.end - 1;
            core.journal.wait_durable(last)
        });
        committed.unwrap().unwrap();

        let subscribe = || engine.subscribe(Topic::Events).unwrap();
        let wait = |of: &Subscription| -> Value {
            let message = of.messages.recv_timeout(LIMIT).unwrap();
            serde_json::from_str(&message).unwrap()
        };
        let first = subscribe();
        let snapshot = wait(&first);
        assert_eq!(
            (&snapshot["topic"], &snapshot["kind"]),
            (&json!("events"), &json!("snapshot"))
        );
        let shown = snapshot["data"]["events"].as_array().unwrap();
        let numbers: Vec<_> = shown.iter().map(|data| event(data).1).collect();
        let expected: Vec<_> = (1..=150)
            .rev()
            .map(|number| json!(number.to_string()))
            .collect();
        assert_eq!(numbers, expected);
        // On the clocks of New York, as every page shows a time.
        assert_eq!(shown[0]["at"], "2025-12-31T19:00:00.000-05:00");

        // Each record once, whoever made it, and in the order of the journal.
        change(&engine, 1, 15);
        alerts_are_written(&engine);
        commit(&engine, foreign_build(200));
        change(&engine, 3, 16);
        alerts_are_written(&engine);
        let version = |number: u64| ("ConfigVersionApplied".to_owned(), json!(number));
        let build = |number: &str| ("UpdateStateChanged".to_owned(), json!(number));
        // Each change of the settings has its alert.
        let alert = || ("AlertIntentCreated".to_owned(), Value::Null);
        let expected = [version(2), alert(), build("200"), version(3), alert()];
        for (seq, expected) in (1..).zip(expected) {
            let delta = wait(&first);
            assert_eq!(
                (&delta["kind"], &delta["seq"]),
                (&json!("delta"), &json!(seq))
            );
            assert_eq!(event(&delta["data"]), expected);
        }
        // Another reader begins where the first one is, and a new snapshot repeats nothing.
        let second = subscribe();
        engine.resync(Some(first.id)).unwrap();
        for of in [&first, &second] {
            let snapshot = wait(of);
            assert_eq!(
                (&snapshot["kind"], &snapshot["seq"]),
                (&json!("snapshot"), &json!(5))
            );
            assert_eq!(event(&snapshot["data"]["events"][0]), alert());
            assert_eq!(event(&snapshot["data"]["events"][1]), version(3));
            assert_eq!(snapshot["data"]["events"].as_array().unwrap().len(), 150);
        }
        // What comes while nobody listens is in the next snapshot and is no delta.
        engine.unsubscribe(first.id).unwrap();
        engine.unsubscribe(second.id).unwrap();
        change(&engine, 5, 17);
        alerts_are_written(&engine);
        let third = subscribe();
        assert_eq!(event(&wait(&third)["data"]["events"][1]), version(4));
        // A locked app hears nothing of the record that comes then.
        engine.core.ask(|core| core.session.end()).unwrap();
        commit(&engine, foreign_build(201));
        engine.core.ask(|_| ()).unwrap();
        assert_eq!(nothing_more(&third), TryRecvError::Disconnected);
        engine.shutdown().unwrap();
    }

    fn foreign_build(number: u8) -> Record {
        let build = number.to_string();
        let mut ids = SeededIds::new(1_000 + u64::from(number));
        Record {
            event_id: EventId::draw(&mut ids, TsNs(NOW)).unwrap(),
            stream: Stream::System,
            idempotency_key: IdempotencyKey::from_bytes([number; 32]),
            event: Event::UpdateStateChanged(UpdateStateChanged::Installed { build }),
            ..foreign()
        }
    }

    /// Nobody could see that some of them are missing.
    #[test]
    fn records_that_cannot_be_read_end_the_topic_events_and_refuse_a_new_one() {
        let temp = Temp::new("events-unread");
        let engine = temp.start();
        let events = engine.subscribe(Topic::Events).unwrap();
        next(&events);
        let _other = break_reader(&engine, "events-broken");
        commit(&engine, foreign_build(200));
        engine.core.ask(|_| ()).unwrap();
        assert_eq!(nothing_more(&events), TryRecvError::Disconnected);
        let refusal = refused(engine.subscribe(Topic::Events).unwrap_err());
        assert_eq!(refusal["reason_code"], "HALTED_RESUME_REQUIRED");
        assert_eq!(
            refusal["evidence"],
            json!({"halt_reason": "database_integrity"})
        );
        // The subscriber that began in vain is gone too.
        assert!(engine.core.ask(|core| core.events.has_nobody()).unwrap());
    }

    #[test]
    fn a_subscriber_that_does_not_read_is_ended_and_holds_nobody_up() {
        let temp = Temp::new("slow");
        let engine = temp.start();
        let slow = subscribe(&engine);
        let resynced = subscribe(&engine);
        let gone = subscribe(&engine);
        drop(gone);
        // Rejected, so there is no commit to wait for.
        let deltas = u32::try_from(MESSAGES).unwrap();
        for n in 0..deltas - 1 {
            change(&engine, 2 * n, 2);
        }
        // Both are full now. One more delta ends the one, one more snapshot the other.
        let error = engine.resync(Some(resynced.id)).unwrap_err();
        assert!(matches!(error, EngineError::NotSubscribed), "{error:?}");
        // The room that comes back is not used any more: that would leave a gap.
        assert_eq!(next(&resynced)["seq"], 0);
        change(&engine, 2 * deltas, 2);
        assert!(has_no_subscriber(&engine));
        for (first, full) in [(0, slow), (1, resynced)] {
            for seq in first..u64::from(deltas) {
                assert_eq!(next(&full)["seq"], seq);
            }
            assert_eq!(nothing_more(&full), TryRecvError::Disconnected);
        }
        assert_eq!(next(&subscribe(&engine)), snapshot(u64::from(deltas), 1));
    }

    #[test]
    fn a_followed_subscription_is_renewed_under_its_lock_and_ended_when_a_message_is_refused() {
        let temp = Temp::new("follow");
        let engine = temp.start();
        let first = subscribe(&engine);
        let current = Mutex::new(Some(first.id));
        // As the engine itself ends one that has fallen behind.
        engine.unsubscribe(first.id).unwrap();
        let mut snapshots = 0;
        let take = |_| {
            snapshots += 1;
            snapshots < 2
        };
        let renew = || {
            assert!(
                current.try_lock().is_err(),
                "the caller could end the old one now"
            );
            engine.subscribe(Topic::Config)
        };
        let ends_itself = first.follow(&current, take, renew, |id| engine.unsubscribe(id));
        assert!(!ends_itself);
        assert_eq!(snapshots, 2);
        assert_eq!(*current.lock().unwrap(), None);
        assert!(has_no_subscriber(&engine));

        // After the end by the caller, who has taken the id, it asks the engine for nothing.
        let ended = subscribe(&engine);
        engine.unsubscribe(ended.id).unwrap();
        let ends_itself = ended.follow(
            &current,
            |_| true,
            || panic!("renewed"),
            |_| panic!("ended"),
        );
        assert!(!ends_itself);
    }

    #[test]
    fn a_followed_subscription_says_that_it_has_ended_by_itself() {
        let temp = Temp::new("follow-ended");
        let engine = temp.start();
        for is_locked in [true, false] {
            let one = subscribe(&engine);
            let id = one.id;
            let current = Mutex::new(Some(id));
            if is_locked {
                engine.core.ask(Core::end_session).unwrap();
            } else {
                engine.shutdown().unwrap();
            }
            let again = || engine.subscribe(Topic::Config);
            assert!(one.follow(&current, |_| true, again, |_| panic!("ended")));
            // The engine that has stopped says so itself to a question about this one.
            let expected = (!is_locked).then_some(id);
            assert_eq!(*current.lock().unwrap(), expected);
            if is_locked {
                engine.core.ask(Core::open_session).unwrap();
            }
        }
    }

    #[test]
    fn a_subscription_has_no_gap_while_two_threads_change_the_settings() {
        let temp = Temp::new("threads");
        let engine = &temp.start();
        let subscriptions = thread::scope(|scope| {
            let changes = [1_000, 2_000].map(|first| {
                scope.spawn(move || {
                    for n in 0..10 {
                        let n = first + 2 * n;
                        let saved = save(engine, n, i64::from(3 + n % 80));
                        // The other thread can have replaced the draft: that apply is refused.
                        apply(engine, n + 1, &saved["draft_hash"]);
                    }
                })
            });
            let reader = scope.spawn(|| (0..20).map(|_| subscribe(engine)).collect::<Vec<_>>());
            for change in changes {
                change.join().unwrap();
            }
            reader.join().unwrap()
        });
        let last = next(&subscribe(engine));
        assert!(last["data"]["version"].as_u64().unwrap() > 1);
        for subscription in subscriptions {
            let mut state = next(&subscription);
            assert_eq!(state["kind"], "snapshot");
            while let Ok(message) = subscription.messages.try_recv() {
                let message: Value = serde_json::from_str(&message).unwrap();
                assert_eq!(message["kind"], "delta");
                let seq = state["seq"].as_u64().unwrap();
                assert_eq!(message["seq"], seq + 1);
                if message["data"]["state"] == "APPLIED" {
                    let version = state["data"]["version"].as_u64().unwrap();
                    assert_eq!(message["data"]["version"], version + 1);
                    state["data"] = message["data"].clone();
                }
                state["seq"] = message["seq"].clone();
            }
            assert_eq!(state["seq"], last["seq"]);
            assert_eq!(state["data"]["version"], last["data"]["version"]);
        }
    }

    #[test]
    fn a_start_that_fails_says_why_changes_nothing_and_frees_the_lock() {
        let temp = Temp::new("failed");
        let start = || start_as(Some(THIS_BUILD), &temp, 7, clock());
        let engine = start().unwrap();
        change(&engine, 1, 15);
        engine.shutdown().unwrap();
        let good = fs::read(temp.0.intellect_db()).unwrap();
        // The lock is free after each failure: the next start gets as far.
        let error = |damage: &dyn Fn(&mut Vec<u8>)| {
            temp.edit(damage);
            let errors = [(); 2].map(|()| start().err().unwrap());
            temp.edit(|content| content.clone_from(&good));
            let [first, second] = errors;
            assert_eq!(first.to_string(), second.to_string());
            second
        };
        let find = |content: &[u8], bytes: &[u8]| {
            let mut windows = content.windows(bytes.len());
            windows.position(|at| at == bytes).unwrap()
        };

        let damaged = error(&|content| content[..16].fill(b'x'));
        assert!(matches!(damaged, StartError::Records(_)), "{damaged:?}");
        let text = "your records cannot be read: cannot open the database: ";
        assert!(damaged.to_string().starts_with(text), "{damaged}");
        // Another schema version is no damage.
        let newer = error(&|content| content[63] = 9);
        let refused = matches!(newer, StartError::Update(UpdateError::Refused { .. }));
        assert!(refused, "{newer:?}");
        let text = "a newer build has changed this data, and this build cannot use it. ";
        assert!(newer.to_string().starts_with(text), "{newer}");
        // The id of the command is only in the journal row.
        let row = error(&|content| {
            let command_id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0002_u128.to_be_bytes();
            let at = find(content, &command_id);
            content[at + 15] ^= 0x10;
        });
        let checksum = StartError::Integrity(IntegrityError::Checksum { seq: 3 });
        assert_eq!(format!("{row:?}"), format!("{checksum:?}"));
        assert_eq!(row.to_string(), "the checksum of journal row 3 is wrong");
        // `config_versions`, found by a hash that only this table holds, loses its two rows.
        let emptied = error(&|content| {
            // SHA-256 of the body with the defaults, computed outside this program.
            let hash = b"4f69d704294148c3eed04955c46eeb906035b350b307bcc803e25115db12958f";
            let root = find(content, hash) / 4096 + 1;
            for _ in 0..2 {
                remove_newest(content, root);
            }
        });
        let config = config_authority::StartError::NotThatOfTheJournal {
            tables: None,
            journal: Some(2),
        };
        let expected = StartError::Config(config);
        assert_eq!(format!("{emptied:?}"), format!("{expected:?}"));
        let text = "CONFIG_NOT_READABLE: the newest configuration version of the tables, none, is \
                    not that of the journal, 2, by its number or its body";
        assert_eq!(emptied.to_string(), text);

        assert_eq!(section(&start().unwrap()), section_with(2, 15));
    }

    /// Each page of the file is sound, so the check of the data finds nothing wrong. Without the
    /// owner it would be a first run, and with another id the item of the sign-in would seem gone.
    #[test]
    fn a_table_without_the_owner_of_the_journal_or_with_another_id_stops_the_start() {
        const PAGE: usize = 4096;
        for (name, damage) in [
            // The leaf of `owner_profile` gets no cell.
            (
                "owner-lost",
                (|content, at| {
                    let page = at / PAGE * PAGE;
                    assert_eq!(content[page], 0x0d);
                    content[page + 1..page + 8].copy_from_slice(&[0, 0, 0, 0, 16, 0, 0]);
                }) as fn(&mut [u8], usize),
            ),
            // One bit of the first digit of the id.
            ("owner-other-id", |content, at| content[at] ^= 1),
        ] {
            let temp = Temp::new(name);
            let start = |build| start_as(Some(build), &temp, 7, clock());
            let engine = start(THIS_BUILD).unwrap();
            create_owner(&engine, 1);
            engine.shutdown().unwrap();
            let reader = Reader::open(&temp.0).unwrap();
            let install_id = canonical_text(reader.owner().unwrap().unwrap().as_bytes());
            drop(reader);
            temp.edit(|content| {
                // The table is the one place that has the id as a text.
                let mut windows = content.windows(install_id.len());
                let at = windows.position(|bytes| bytes == install_id.as_bytes());
                damage(content, at.unwrap());
            });
            storage::boot::check(&temp.0).unwrap();
            for _ in 0..2 {
                let error = start(THIS_BUILD).err().unwrap();
                assert!(matches!(error, StartError::Owner(_)), "{error:?}");
                let text = "the owner cannot be read: the table of the owner does not name the \
                            owner of the journal";
                assert_eq!(error.to_string(), text);
            }
            // A build that is new here compares every table with the journal first.
            assert_not_updated(&start(NEXT_BUILD).err().unwrap(), "owner_profile");
        }
    }

    #[test]
    fn a_damaged_file_without_a_record_is_refused_before_version_1_is_written() {
        let temp = Temp::new("check-first");
        drop(JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap());
        // The count of the free pages names one too many.
        temp.edit(|content| content[39] += 1);
        let error = temp.try_start().err().unwrap();
        assert_not_updated(&error, "the integrity check of the database failed. ");
        assert!(format!("{error:?}").contains("Freelist: size is "));
        let stored = Reader::open(&temp.0).unwrap().configuration();
        assert_eq!(stored.unwrap(), None);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_refused_with_the_name_of_the_newest_copy() {
        let temp = Temp::new("names-copy");
        run_build(&temp, Some(THIS_BUILD));
        fs::create_dir(temp.0.backups()).unwrap();
        let copy = temp
            .0
            .backups()
            .join("before-update_schema-1_seq-2_by-x.db");
        fs::write(&copy, "").unwrap();
        temp.edit(|content| content[..16].fill(b'x'));
        let start = start_as(Some(THIS_BUILD), &temp, 7, clock());
        let error = start.err().unwrap().to_string();
        let named = format!(" is \"{}\". ", copy.display());
        assert!(error.contains(&named), "{error}");
    }

    fn assert_not_updated(error: &StartError, cause: &str) {
        let is_so = matches!(error, StartError::Update(UpdateError::NotUpdated { .. }));
        assert!(is_so, "{error:?}");
        assert!(error.to_string().contains(cause), "{error}");
    }

    /// Starts this build and ends it again.
    fn run_build(temp: &Temp, build: Option<&str>) {
        let engine = start_as(build, temp, 7, clock()).unwrap();
        assert_eq!(section(&engine), section_with(1, 14));
        engine.shutdown().unwrap();
    }

    fn records(temp: &Temp) -> u64 {
        let journal = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD);
        journal.unwrap().durable_seq()
    }

    /// The record that this build is installed: its `seq` and its id.
    fn installed(temp: &Temp, build: &str) -> Option<(u64, EventId)> {
        let key = UpdateStateChanged::installed_key(build);
        let found = Reader::open(&temp.0).unwrap().record_by_key(&key);
        let (seq, record) = found.unwrap()?;
        let build = build.to_owned();
        let event = Event::UpdateStateChanged(UpdateStateChanged::Installed { build });
        assert_eq!((record.stream, record.event), (Stream::System, event));
        Some((seq, record.event_id))
    }

    #[test]
    fn t_fsm_336_a_new_build_is_journaled_once_and_before_the_settings() {
        let temp = Temp::new("builds");
        for build in [THIS_BUILD, NEXT_BUILD, THIS_BUILD, NEXT_BUILD] {
            run_build(&temp, Some(build));
        }
        // The one between them is version 1 of the settings.
        assert_eq!(records(&temp), 3);
        let mut ids = SeededIds::new(7);
        let ids = [(); 3].map(|()| EventId::draw(&mut ids, TsNs(NOW)).unwrap());
        assert_eq!(installed(&temp, THIS_BUILD), Some((1, ids[0])));
        assert_eq!(installed(&temp, NEXT_BUILD), Some((3, ids[2])));
        // A build that does not know its name journals nothing, however often it starts.
        for _ in 0..2 {
            run_build(&temp, None);
        }
        assert_eq!(records(&temp), 3);
    }

    #[test]
    fn t_rel_012_the_data_of_m0_opens_with_this_build_and_keeps_its_setting() {
        let temp = Temp::new("m0");
        let m0 = include_str!("../../../testdata/databases/m0.sql");
        storage::sql_for_tests::build(&temp.0, m0).unwrap();
        let start = || {
            start_as(Some(THIS_BUILD), &temp, 7, clock()).unwrap_or_else(|error| {
                panic!(
                    "This build does not start on the data that the app of M0 leaves, and the \
                     owner's data is of that kind: {error}\nA build that renames a setting says so \
                     in `BUILD` of xtask/src/settings.rs, and one that narrows the bounds of one \
                     names the new value in `THIS_BUILD` of config_authority/stored.rs (18, A new \
                     build and the stored values)."
                )
            })
        };
        let engine = start();
        // M0 had this setting only. The others came later, so one version adds them.
        assert_eq!(section(&engine), section_with(5, 30));
        assert_eq!(temp.stored(), (5, body_with(30)));
        assert_eq!(installed(&temp, THIS_BUILD).unwrap().0, 5);
        // SHA-256 of `UPDATE 5 ` and the 32 bytes of SHA-256(body), computed outside this program.
        let key = "a8a35a8e82c64ddcc32eeda669a3067cbb912f41db139eba6e207f25a727f50d";
        let found = Reader::open(&temp.0).unwrap();
        let found = found.record_by_key(&key.parse().unwrap()).unwrap().unwrap();
        assert_eq!(found.0, 6);
        // The commands 1 to 6 are in that journal.
        change(&engine, 7, 45);
        engine.shutdown().unwrap();
        // The second start is one of a build that is known, and its settings fit.
        assert_eq!(section(&start()), section_with(6, 45));
        // One alert for each version but the first.
        assert_eq!(records(&temp), 7 + 5);
    }

    /// That build had no table of the owner, and only one of the settings.
    #[test]
    fn t_rel_012_the_data_of_schema_2_opens_and_still_has_its_owner_and_its_settings() {
        let temp = Temp::new("schema-2");
        let sql = include_str!("../../../testdata/databases/m1-schema-2.sql");
        storage::sql_for_tests::build(&temp.0, sql).unwrap();
        // The commands 1 to 6 are in that journal.
        for number in [7, 8] {
            let engine = start_as(Some(THIS_BUILD), &temp, 7, clock()).unwrap();
            let twice = json!({"password": "a new password", "password_again": "a new password"});
            let refused = send(&engine, &command(number, "owner.create", twice));
            assert_eq!(refused["reason_code"], "OWNER_EXISTS");
            // The first start adds the settings that came later, and the second one nothing.
            assert_eq!(temp.stored(), (4, body_with(30)));
        }
        // One alert for each version but the first.
        assert_eq!(records(&temp), 8 + 3);
    }

    #[test]
    fn t_fsm_237_a_value_that_waits_for_a_start_is_in_force_after_it() {
        const SESSIONS: &str = "market.option_bar_sessions";
        let temp = Temp::new("next-start");
        let start = || start_as(Some(THIS_BUILD), &temp, 7, clock()).unwrap();
        let of_the_engine = |engine: &Engine| {
            let in_force = engine.core.ask(|core| core.authority.in_force().now());
            in_force.unwrap().settings().market_option_bar_sessions
        };
        let engine = start();
        let body = json!({"values": {SESSIONS: 5}});
        let saved = send(&engine, &command(1, "config.save_draft", body));
        apply(&engine, 2, &saved["draft_hash"]);
        assert_eq!(of_the_engine(&engine), 10);
        let section = json!({"section": "Instruments"});
        let read = |engine: &Engine| send(engine, &call("config.section", section.clone()));
        let waits = &read(&engine)["waiting"][0];
        let values = json!([waits["in_force"], waits["value"]]);
        assert_eq!(values, json!([10, 5]));
        engine.shutdown().unwrap();

        for _ in 0..2 {
            let engine = start();
            assert_eq!(of_the_engine(&engine), 5);
            let read = read(&engine);
            let found = json!([read["version"], read["values"][SESSIONS], read["waiting"]]);
            assert_eq!(found, json!([2, 5, []]));
            assert_eq!(next(&subscribe(&engine)), snapshot(0, 2));
            engine.shutdown().unwrap();
        }
        // The build, two versions, the alert of the second one and what the second start put in
        // force.
        assert_eq!(records(&temp), 5);
    }

    #[test]
    fn a_start_journals_the_version_and_the_commit_that_the_app_shows() {
        let temp = Temp::new("own-name");
        let store = Arc::new(MemoryStore::default());
        let engine = Engine::start(&temp.0, clock(), Box::new(SeededIds::new(7)), store).unwrap();
        engine.shutdown().unwrap();
        // Beside it only version 1 of the settings. The tests of the gate have no name; a run with
        // the two variables of a release has one.
        if let (Some(build), Some(commit)) = (BUILD, COMMIT) {
            let journaled = installed(&temp, &format!("{build} {commit}"));
            assert_eq!(journaled.unwrap().0, 1);
            assert_eq!(records(&temp), 2);
        } else {
            assert_eq!(records(&temp), 1);
        }

        let name = build_name(Some("2.0.0"), Some("15767d9"));
        assert_eq!(name.unwrap(), "2.0.0 15767d9");
        assert_eq!(build_name(None, Some("15767d9")), None);
        assert_eq!(build_name(Some("2.0.0"), None), None);
    }

    #[test]
    fn a_build_that_cannot_be_journaled_does_not_start() {
        let temp = Temp::new("build-not-journaled");
        run_build(&temp, Some(THIS_BUILD));
        // Another record took the id that the next one draws.
        let mut ids = SeededIds::new(7);
        ids.continue_at(3);
        let event_id = EventId::draw(&mut ids, TsNs(NOW)).unwrap();
        let journal = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
        let other = Record {
            event_id,
            ..foreign()
        };
        journal.append(other).unwrap();
        journal.shutdown().unwrap();
        drop(journal);

        let error = start_as(Some(NEXT_BUILD), &temp, 7, clock()).err().unwrap();
        assert!(matches!(error, StartError::Build(_)), "{error:?}");
        let text = "cannot record that this build is installed: the journal commit failed: ";
        assert!(error.to_string().starts_with(text), "{error}");
        assert_eq!(installed(&temp, NEXT_BUILD), None);
    }

    #[test]
    fn t_fsm_337_settings_that_do_not_fit_a_new_build_stop_its_start() {
        let temp = Temp::new("settings-do-not-fit");
        let engine = start_as(Some(THIS_BUILD), &temp, 7, clock()).unwrap();
        // A version of a build with wider bounds, and no record names a value for it.
        let body = body_with(91);
        let applied = ConfigVersionApplied {
            number: 2,
            body: body.clone(),
            cause: ConfigCause::OwnerEdit,
            changes: vec![],
        };
        let version = Record {
            stream: Stream::Config,
            event: Event::ConfigVersionApplied(applied),
            ..foreign()
        };
        commit(&engine, version);
        engine.shutdown().unwrap();

        let error = start_as(Some(NEXT_BUILD), &temp, 7, clock()).err().unwrap();
        assert_not_updated(&error, "your settings do not fit this build: ");
        let end = " or install the earlier build again: 2.1.0 0123abc.";
        assert!(error.to_string().ends_with(end), "{error}");
        assert_eq!(temp.stored(), (2, body.clone()));
        assert_eq!(installed(&temp, NEXT_BUILD), None);

        // A start without an update meets it too, and it changes nothing either.
        let error = start_as(Some(THIS_BUILD), &temp, 7, clock()).err().unwrap();
        let text = "CONFIG_NOT_READABLE: the stored value of `backups.keep`: 91 is outside the \
                    bounds 3 to 90";
        assert_eq!(error.to_string(), text);
        // The fourth record is the alert of version 2.
        assert_eq!((temp.stored(), records(&temp)), ((2, body), 4));
    }

    #[test]
    fn after_a_commit_error_commands_are_refused_and_the_shutdown_reports_it() {
        let temp = Temp::new("commit-error");
        let engine = temp.start();
        let subscription = subscribe(&engine);
        next(&subscription);
        // Somebody else takes the number 2, so the commit of the authority's own fails.
        commit(&engine, foreign());
        change(&engine, 1, 15);
        let halted = json!({"halt_reason": "journal_append_failures"});
        let delta = next(&subscription);
        assert_eq!(delta["data"]["reason_code"], "HALTED_RESUME_REQUIRED");
        assert_eq!(delta["data"]["evidence"], halted);
        let refused = json!({
            "reason_code": "HALTED_RESUME_REQUIRED",
            "message": ReasonCode::HaltedResumeRequired.entry().text,
            "evidence": halted,
        });
        assert_eq!(save(&engine, 3, 15), refused);
        assert_eq!(section(&engine)["version"], 2);
        let cause = "the journal commit failed: configuration version 2 does not follow 2";
        for _ in 0..2 {
            assert_eq!(engine.shutdown().unwrap_err().to_string(), cause);
        }
        change(&temp.start(), 1, 15);
        assert_eq!(temp.stored().0, 3);
    }

    #[test]
    fn a_section_that_cannot_be_read_is_an_error_without_a_value_or_a_code() {
        let temp = Temp::new("not-read");
        let empty = Temp::new("not-read-empty");
        JournalWriter::start(&empty.0, CHECKPOINT_THRESHOLD).unwrap();
        let engine = temp.start();
        let other = Reader::open(&empty.0).unwrap();
        engine.core.ask(|core| core.reader = other).unwrap();
        let request = call("config.section", json!({"section": BACKUPS}));
        let error = engine.dispatch(&request).unwrap_err();
        assert!(matches!(error, EngineError::NotRead(_)), "{error:?}");
        let text = "the configuration cannot be read: no configuration version is stored";
        assert_eq!(error.to_string(), text);
        change(&engine, 1, 15);
    }

    #[test]
    fn a_core_that_panicked_leaves_no_caller_waiting_and_no_lock() {
        let temp = Temp::new("panicked");
        let engine = temp.start();
        change(&engine, 1, 15);
        assert_stopped(engine.core.ask(|_| panic!("on purpose")));
        assert_stopped(engine.dispatch(&call("system.version", json!({}))));
        for _ in 0..2 {
            let error = engine.shutdown().unwrap_err();
            assert_eq!(error.to_string(), "a thread of the engine panicked");
        }
        assert_eq!(section(&temp.start()), section_with(2, 15));
    }
}

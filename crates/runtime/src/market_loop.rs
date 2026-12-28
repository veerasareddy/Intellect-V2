//! The market thread (04 §4): it owns the feed, the books and the topics of the market, and answers
//! what is asked of them.
//!
//! A normal start plays nothing: the brokers give the market data from M2 on, and until then every
//! feed is down. A session that was loaded stands still until the owner plays it, and then goes at
//! the speed at which it was recorded. The time of the run is that of the recording: ages, sessions
//! and bars never see the clock of the computer. Only the driver knows how much time has gone by.

mod books;
mod capture;
mod chart;
pub(crate) mod day;
mod needed;
mod options;
mod snapshot;
mod store;
mod topics;
mod window;

#[cfg(test)]
pub(crate) mod tests;

use crate::config_authority::InForce;
use crate::engine::{Job, Owned, Subscription, ToThread};
use crate::health::FeedNow;
use crate::mode_controller::ModeController;
use crate::owner::session::SharedSession;
use crate::player::{Loaded, Prepared, SEED};
use adapters::feed::Next;
use adapters::replay::Replay;
use api::envelope::Refusal;
use api::ops::market::{contract, instrument, underlying};
use api::ops::transport::Topic;
use api::read::overview;
use api::types::market::{
    BarsRequest, ChainRequest, ChartBars, Expiries, FeedHealth, HistoryReadiness, InstrumentFeed,
    InstrumentRequest, Intelligence, LoadedSession, MarketContext, OptionChain, PlayerState,
    Quotes, QuotesRequest, Strikes,
};
use api::types::system::ReadinessItem;
use api::types::text::{NoFields, Text, Word};
use books::Books;
use capture::Captures;
use chart::Chart;
use day::{Bars, Scratch, ToPlay};
use intellect_core::config::LANE_VOG_MIN_BARS;
use intellect_core::event::{Event, Record, Stream};
use intellect_core::id::{EventId, IdempotencyKey, SeededIds, TradeId, canonical_text};
use intellect_core::market_types::{FeedEvent, FeedMessage, SeriesKey};
use intellect_core::num::Pct;
use intellect_core::reason::Reason;
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::time::{Clock, MonoNs, TsNs, VirtualClock};
use intellect_core::trading_types::HaltCause;
use market::bars::BarLimits;
use market::quotes::FeedLimits;
use market::registry::Registry;
use options::Options;
use snapshot::Snapshots;
pub(crate) use snapshot::{Reader, RunEnded};
use std::any::Any;
use std::convert::Infallible;
use std::io;
use std::mem;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use storage::journal::{JournalError, JournalWriter};
use store::Store;
use topics::{ChainShown, QuoteShown, Topics};
pub(crate) use window::Window;

/// The settings that this thread reads, as they are in force.
#[derive(Clone, Copy)]
struct Limits {
    bars: BarLimits,
    /// The share of the contracts that must have their whole history: 1 is all of them.
    entry_gate: Pct,
    option_bar_sessions: u32,
}

impl Limits {
    fn now(in_force: &InForce) -> Self {
        let config = in_force.now();
        let settings = config.settings();
        // The setting is in percent. A share that has no six decimals is rounded up: the gate never
        // asks for less than the owner did.
        let percent = settings.md_history_entry_gate_coverage_pct.micros();
        let share = percent / 100 + i64::from(percent % 100 > 0);
        Self {
            bars: BarLimits {
                feed: FeedLimits {
                    stale_after: settings.market_feed_stale_s,
                    down_after: settings.market_feed_down_s,
                },
                quote_max_age: settings.md_exec_quote_max_age_ms,
            },
            entry_gate: Pct::from_micros(share),
            option_bar_sessions: settings.market_option_bar_sessions,
        }
    }
}

/// How many requests can wait for the thread. A caller waits for room when there is none.
const REQUESTS: usize = 64;

/// How long the thread sleeps when nobody asks for anything. So a message of the feed is shown that
/// much later at most. A request shows what has changed at once.
const TICK: Duration = Duration::from_millis(100);

/// How long the end of the engine waits for the market data. Nothing of a run is worth more.
const STOP: Duration = Duration::from_secs(2);

/// In nanoseconds.
const SECOND: i64 = 1_000_000_000;

/// What the market thread owns.
pub(crate) struct Market {
    registry: Arc<Registry>,
    clock: Arc<dyn Clock>,
    in_force: InForce,
    session: SharedSession,
    topics: Topics,
    snapshots: Snapshots,
    /// The session that is loaded, `None` after a normal start.
    player: Option<Player>,
    /// Why the last LOAD did not load its session.
    not_loaded: Option<Refusal>,
    /// `None` without a loaded session, and after a fault. Then nothing is known and every feed is
    /// down.
    run: Option<Run>,
    gives_up: GivesUp,
}

/// When nobody waits any more for a commit of the run. A preview has nobody who says it.
#[derive(Default)]
struct GivesUp {
    modes: Option<ModeController>,
    is_ending: Arc<AtomicBool>,
}

impl GivesUp {
    /// The engine ends, or the journal is known to hang or to have failed.
    fn is_so(&self) -> bool {
        let of_the_journal = |(cause, _)| cause == HaltCause::JournalAppendFailures;
        let mut latched = self.modes.iter().flat_map(ModeController::latched);
        self.is_ending.load(Ordering::SeqCst) || latched.any(of_the_journal)
    }
}

/// How far the day of a backtest or of a preview came.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Through {
    Whole,
    /// The reader has ended before the day did.
    EndedEarly,
    /// It went on without the commit of something that was decided. Also when that came later, the
    /// records are not those of another run of this day.
    NotStored,
}

/// The session that is loaded, and how it goes on. A fault of the run does not end it: only a
/// Restart leads out.
struct Player {
    loaded: Loaded,
    time: Arc<VirtualClock>,
    /// While it plays: at which of its moments that began, and when that was.
    playing: Option<(TsNs, MonoNs)>,
}

/// What `player.control` asks of the session that is loaded. It moves the clock of the session and
/// nothing else.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Drive {
    Play,
    Pause,
    Step,
}

/// The day that is played.
struct Run {
    books: Books,
    /// The time of the run. The replay sets it.
    time: Arc<VirtualClock>,
    /// The last message of the day has been taken in.
    is_over: bool,
    /// Every wait for the commits of the run has ended well. After one that did not nobody waits.
    is_stored: bool,
    store: Store,
    records: Records,
    captures: Captures,
    /// Behind all that writes in it.
    _folder: Arc<Scratch>,
}

/// The journal of the run, for what this thread records.
struct Records {
    journal: Arc<JournalWriter>,
    /// Not the source of the core, or the ids would depend on which thread comes first.
    ids: SeededIds,
}

/// What the replay gave when it was asked for the next of the day.
#[derive(Debug)]
enum Taken {
    Message(FeedMessage),
    /// A whole second went by without one.
    Second,
    /// The same after the last message of the day.
    AfterTheEnd,
}

/// The two threads of the market data, for whoever ends the engine.
pub(crate) struct Threads {
    market: JoinHandle<()>,
    /// Only a run has bars to write.
    store: Option<JoinHandle<()>>,
    /// Nothing comes. It is disconnected as soon as both threads have ended.
    ended: Receiver<Infallible>,
    /// The first panic after which the market thread went on.
    panics: Receiver<Panic>,
    is_ending: Arc<AtomicBool>,
}

type Panic = Box<dyn Any + Send>;
pub(crate) type Played = (
    Prepared,
    Bars,
    Arc<JournalWriter>,
    Box<dyn Reader>,
    Option<ModeController>,
);

/// Starts the market thread, and for a session that was loaded the writer of its bars. The first
/// job is the first moment of the day, so every answer has it. `Reader` judges what the day shows.
pub(crate) fn start(
    session_to_play: Option<Played>,
    not_loaded: Option<Refusal>,
    registry: Arc<Registry>,
    clock: Arc<dyn Clock>,
    in_force: InForce,
    session: SharedSession,
) -> io::Result<(ToThread<Market>, Threads)> {
    let (jobs, queue) = sync_channel(REQUESTS);
    let (alive, ended) = sync_channel(0);
    let (told, panics) = sync_channel(1);
    let mut store = None;
    let mut reader = None;
    let mut gives_up = GivesUp::default();
    let is_ending = Arc::clone(&gives_up.is_ending);
    if let Some((prepared, bars, journal, signals, modes)) = session_to_play {
        reader = Some(signals);
        gives_up.modes = modes;
        let (to_store, writes) = Store::new();
        let alive = alive.clone();
        let load: Job<Market> = Box::new(|market| market.load(prepared, to_store, journal));
        // Nobody else has the queue yet, so there is room.
        let _ = jobs.try_send(Some(load));
        let thread = thread::Builder::new().name("market-store".to_owned());
        store = Some(thread.spawn(move || {
            let _alive = alive;
            let Bars { db, folder } = bars;
            store::work(db, &writes);
            drop(folder);
        })?);
    } else {
        tracing::info!("every feed is down, because no broker is connected");
    }
    let mut market = Market::new(reader, registry, clock, in_force, session);
    market.not_loaded = not_loaded;
    market.gives_up = gives_up;
    let threads = Threads {
        market: thread::Builder::new()
            .name("market".to_owned())
            .spawn(move || {
                let _alive = alive;
                market.work(&queue, &told);
            })?,
        store,
        ended,
        panics,
        is_ending,
    };
    Ok((ToThread::new(jobs), threads))
}

/// Plays the whole day of a backtest or of a preview on the thread of the caller, as fast as it goes
/// (33 §4), and ends all that read it. `modes` are those of the run, if it has any.
///
/// Nobody reads the bars of a run later, and no page shows them here, so they are not written.
pub(crate) fn play_through(
    (day, journal, reader): (ToPlay, Arc<JournalWriter>, Box<dyn Reader>),
    registry: Arc<Registry>,
    clock: Arc<dyn Clock>,
    in_force: InForce,
    session: SharedSession,
    modes: Option<ModeController>,
) -> Through {
    let mut market = Market::new(Some(reader), registry, clock, in_force, session);
    market.gives_up.modes = modes;
    let (nowhere, _) = Store::new();
    market.begin(day, nowhere, journal);
    while market.run.as_ref().is_some_and(|run| !run.is_over) {
        market.go_on(TsNs(i64::MAX));
    }
    match market.run {
        None => Through::EndedEarly,
        Some(run) if !run.is_stored => Through::NotStored,
        Some(_) => Through::Whole,
    }
}

impl Threads {
    /// The engine begins to end. The market waits for no commit any more, so it can still answer
    /// those that end before it.
    pub(crate) fn wait_for_no_commit(&self) {
        self.is_ending.store(true, Ordering::SeqCst);
    }

    /// Waits for both of them after the market thread was told to end, but not for ever: what is
    /// left behind then harms nobody. The error is a panic, also when something hangs after it.
    pub(crate) fn wait(self) -> thread::Result<()> {
        let is_late = self.ended.recv_timeout(STOP) == Err(RecvTimeoutError::Timeout);
        if is_late {
            // The next start removes the folder of the run.
            tracing::warn!("the market data did not end in time and is left behind");
        }
        if let Ok(panic) = self.panics.try_recv() {
            return Err(panic);
        }
        let threads = [Some(self.market), self.store].into_iter().flatten();
        let mut ended = threads.filter(|thread| !is_late || thread.is_finished());
        ended.try_for_each(JoinHandle::join)
    }
}

impl Run {
    /// Plays the first moment, with the bars of the days before.
    fn new(
        day: ToPlay,
        store: Store,
        journal: Arc<JournalWriter>,
        registry: Arc<Registry>,
        limits: Limits,
    ) -> Self {
        let ToPlay {
            folder,
            time,
            day,
            catalogue,
        } = day;
        // The recording says what a provider gave, so its gaps do not follow a later change.
        let stale_after = limits.bars.feed.stale_after;
        // It sets the time to the first moment of the day.
        let feed = Replay::new(day.declared, day.messages, Arc::clone(&time), stale_after);
        let began = time.ts_ns();
        let mut run = Self {
            books: Books::new(Box::new(feed), registry, &catalogue, limits, began),
            time,
            is_over: false,
            is_stored: true,
            store,
            records: Records {
                journal,
                ids: SeededIds::new(SEED + 1),
            },
            captures: Captures::of(folder.path()),
            _folder: folder,
        };
        run.record();
        while run.take(began).is_some() {}
        run
    }

    /// Takes in what the day has next, if it is due at `until`. `None`: nothing more is due, and
    /// the clock of the run stands there.
    ///
    /// Only a message and each whole second are taken in, and in between nothing but the clock
    /// moves. So a day that is stepped through, or stopped and played on, gives the same records
    /// as one that is played in one go.
    fn take(&mut self, until: TsNs) -> Option<Taken> {
        let now = self.time.ts_ns();
        let second = TsNs((now.0.div_euclid(SECOND) + 1) * SECOND);
        let next = TsNs(until.0.min(second.0));
        let left = u64::try_from(next.0.saturating_sub(now.0)).unwrap_or_default();
        let taken = match self.books.feed.next(Duration::from_nanos(left)) {
            Next::Message(message) => Taken::Message(message),
            Next::Nothing => Taken::Second,
            // The day is over, and its time goes on: so its feeds fall silent.
            Next::Ended => {
                self.is_over = true;
                let mono = self.time.mono_ns().0.saturating_add_unsigned(left);
                self.time.set(TsNs(now.0.max(next.0)), MonoNs(mono));
                Taken::AfterTheEnd
            }
        };
        let message = match &taken {
            Taken::Message(message) => Some(message),
            Taken::Second | Taken::AfterTheEnd if next.0 < second.0 => return None,
            Taken::Second | Taken::AfterTheEnd => None,
        };
        let writes = self.books.take(message, self.time.ts_ns());
        self.store.hand_over(writes);
        self.record();
        Some(taken)
    }

    /// The changes of the feeds go into the journal of the run.
    fn record(&mut self) {
        for change in mem::take(&mut self.books.changes) {
            let (instrument, to) = (change.instrument, change.to);
            let key = format!("FEED {instrument} {to} {}", self.time.ts_ns().0);
            let event = Event::FeedQualityChanged(change);
            let replayed = self.records.journal.replayed();
            let records = &mut self.records;
            match records.append(replayed, event, &key, None, &*self.time) {
                // The engine is ending, and the run with it.
                Ok(()) | Err(JournalError::Stopped) => {}
                Err(error) => tracing::error!("a change of a feed has no record: {error}"),
            }
        }
    }

    /// The bars around each final trade go into the journal, once.
    fn capture(&mut self) {
        // First, so that the other number is not from before a replay that nobody has seen.
        let replayed = self.records.journal.replayed();
        let durable_seq = self.records.journal.durable_seq();
        let now = self.time.ts_ns();
        let known = (durable_seq, replayed);
        for captured in self.captures.due(known, &self.books, now) {
            let trade_id = captured.trade_id;
            let id = canonical_text(trade_id.as_bytes());
            let event = Event::TradeWindowCaptured(captured);
            let key = format!("WINDOW {id}");
            match self
                .records
                .append(replayed, event, &key, Some(trade_id), &*self.time)
            {
                Ok(()) | Err(JournalError::Stopped) => self.captures.is_done(trade_id),
                // It goes again at the next second. A journal that has failed can come back with the
                // owner's Resume, and until then its halt says what is wrong.
                Err(_) => {}
            }
        }
    }
}

impl Records {
    /// Waits for the commit of all that was decided up to here. The core waits only for what an
    /// order needs, so the last state of a trade can still be on its way, and [`Run::capture`] would
    /// find the trade at another moment of the day each time.
    ///
    /// Only for a run, a live feed never waits. `false`: not all of it is stored, and there is no
    /// use in waiting. Whoever handed a record over hears of its failure.
    fn are_stored(&self, gives_up: &GivesUp) -> bool {
        // An item without a record needs no room, and its number is that of the next record.
        let Ok(next) = self.journal.hand_over(Vec::new()) else {
            return false;
        };
        let last = next.start.saturating_sub(1);
        loop {
            if let Some(stored) = self.journal.wait_durable_for(last, TICK) {
                return stored.is_ok();
            }
            if gives_up.is_so() {
                return false;
            }
        }
    }

    /// Never waits. `replayed`: the replays of the journal after which this was decided. After one
    /// more it is refused, because the tables can have it by now.
    fn append(
        &mut self,
        replayed: u64,
        event: Event,
        key: &str,
        trade: Option<TradeId>,
        time: &dyn Clock,
    ) -> Result<(), JournalError> {
        let ts_ns = time.ts_ns();
        let Ok(event_id) = EventId::draw(&mut self.ids, ts_ns) else {
            // A seeded source has an id for each moment that a time stamp can name.
            tracing::error!("{key} has no record, because it got no id");
            return Ok(());
        };
        let record = Record {
            event_id,
            stream: Stream::Market,
            ts_ns,
            mono_ns: time.mono_ns(),
            causation_id: None,
            correlation_id: trade.map(Into::into),
            idempotency_key: IdempotencyKey::of(key.as_bytes()),
            event,
        };
        let taken = self.journal.hand_over_since(replayed, vec![record]);
        taken.map(drop)
    }
}

impl Player {
    /// The topic `player`. While the day is played it says each second that begins, and not each
    /// tick of the thread.
    fn state(&self, registry: &Registry, is_over: bool) -> PlayerState {
        let now = self.time.ts_ns();
        let begun = if self.playing.is_some() {
            now.0.rem_euclid(SECOND)
        } else {
            0
        };
        let loaded = &self.loaded;
        PlayerState {
            loaded: Some(LoadedSession {
                session: loaded.session.clone(),
                start_capital: Text(loaded.start_capital),
                runs: loaded.runs,
                position: shown_time(registry, TsNs(now.0 - begun)),
                playing: self.playing.is_some(),
                over: is_over,
                broker_unwatched: !loaded.accounts.is_empty(),
            }),
            not_loaded: None,
        }
    }
}

/// A moment as every page shows it: on the clocks of New York (REQ-UI-047), with milliseconds.
pub(crate) fn shown_time(registry: &Registry, moment: TsNs) -> String {
    let seconds = registry.local_time(InstrumentId::Spy, moment);
    let ms = moment.0.rem_euclid(SECOND) / 1_000_000;
    // The offset has a sign and stands behind the only `T`.
    let offset = seconds.rfind(['+', '-']).unwrap_or(seconds.len());
    let (time, offset) = seconds.split_at(offset);
    format!("{time}.{ms:03}{offset}")
}

/// The thread goes on after a panic, and `work` says what holds then.
impl Owned for Market {}

impl Market {
    /// Before a session is loaded.
    fn new(
        reader: Option<Box<dyn Reader>>,
        registry: Arc<Registry>,
        clock: Arc<dyn Clock>,
        in_force: InForce,
        session: SharedSession,
    ) -> Self {
        Self {
            registry,
            clock,
            in_force,
            session,
            topics: Topics::default(),
            snapshots: Snapshots::new(reader),
            player: None,
            not_loaded: None,
            run: None,
            gives_up: GivesUp::default(),
        }
    }

    /// The body of the thread `market`. A panic in it ends the run and not the answers: nothing is
    /// known then, and every topic and every query says so. Whoever ends the engine hears of the
    /// first panic too, through `told`.
    fn work(mut self, queue: &Receiver<Option<Job<Self>>>, told: &SyncSender<Panic>) {
        while let Err(panic) = catch_unwind(AssertUnwindSafe(|| self.serve(queue))) {
            tracing::error!("the market data ended early, and every feed is down: a panic");
            // There is room for one, and one is enough.
            let _ = told.try_send(panic);
            self.run = None;
            if let Some(player) = &mut self.player {
                player.playing = None;
            }
            // Everybody hears it now, the trading core too. A thread that cannot even do this ends
            // here.
            self.play();
        }
    }

    /// The session stands still at its first moment.
    fn load(&mut self, prepared: Prepared, store: Store, journal: Arc<JournalWriter>) {
        self.player = Some(Player {
            loaded: prepared.loaded.clone(),
            time: Arc::clone(&prepared.time),
            playing: None,
        });
        self.begin(prepared.into_day(), store, journal);
    }

    /// Gives the first moment of the day.
    fn begin(&mut self, day: ToPlay, store: Store, journal: Arc<JournalWriter>) {
        let (registry, limits) = (Arc::clone(&self.registry), Limits::now(&self.in_force));
        let mut run = Run::new(day, store, journal, registry, limits);
        self.snapshots.guide(&mut run.books);
        let began = run.time.ts_ns();
        self.run = Some(run);
        self.hand_over();
        self.snapshots.has_come(began);
    }

    /// Each job comes behind `play`, so the clock of the run has reached this moment. After a fault
    /// nothing is left to drive.
    pub(crate) fn drive(&mut self, drive: Drive) {
        let now = self.clock.mono_ns();
        let (Some(player), Some(run)) = (&mut self.player, &self.run) else {
            return;
        };
        let began = player.playing.unwrap_or((run.time.ts_ns(), now));
        player.playing = matches!(drive, Drive::Play).then_some(began);
        if matches!(drive, Drive::Step) {
            self.step();
        }
        self.publish();
    }

    /// Plays all messages of the next moment that has one, or one second behind the last one.
    fn step(&mut self) {
        while let Some(Taken::Second) = self.go_on(TsNs(i64::MAX)) {}
        let now = self.now();
        while self.go_on(now).is_some() {}
    }

    /// The same as [`Self::take`], and on the way each snapshot that is due: at every tenth of a
    /// second of the day, behind all that has come up to then. They hang on the time of the day and
    /// on nothing else, so a day that is stepped through gives the same ones as one that is played.
    fn go_on(&mut self, until: TsNs) -> Option<Taken> {
        loop {
            let Some(due) = self.snapshots.due(self.now()) else {
                return self.take(until);
            };
            if let Some(taken) = self.take(TsNs(until.0.min(due.0))) {
                return Some(taken);
            }
            if self.run.is_none() || until.0 < due.0 {
                return None;
            }
            self.hand_over();
            self.snapshots.has_come(due);
        }
    }

    fn serve(&mut self, queue: &Receiver<Option<Job<Self>>>) {
        loop {
            match queue.recv_timeout(TICK) {
                Ok(Some(job)) => {
                    self.play();
                    job(self);
                }
                Err(RecvTimeoutError::Timeout) => self.play(),
                Ok(None) | Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Plays the day up to this moment, unless it is stopped, and publishes what has changed. For
    /// a subscriber it never waits, and for the disk only when a trade of the day does.
    ///
    /// A day that stands still has no snapshot: its clock does not go on, so nothing in it gets old.
    fn play(&mut self) {
        if let Some(run) = &mut self.run {
            self.snapshots.guide(&mut run.books);
        }
        if let Some((day, mono)) = self.player.as_ref().and_then(|player| player.playing) {
            let gone = self.clock.mono_ns().0.saturating_sub(mono.0);
            let until = TsNs(day.0.saturating_add(gone));
            while self.go_on(until).is_some() {}
        }
        if self.snapshots.is_wanted(self.run.is_some()) {
            self.hand_over();
        }
        self.publish();
    }

    /// The market of this moment, for whoever judges it. The clock of the day does not go on before
    /// that is done. A long wait moves the pace of the day by as much, so the day does not hurry
    /// afterwards.
    fn hand_over(&mut self) {
        let (now, before) = (self.now(), self.clock.mono_ns());
        let is_over = self.run.as_ref().is_some_and(|run| run.is_over);
        let books = self.run.as_mut().map(|run| &mut run.books);
        let taken = self.snapshots.publish(books, now, is_over);
        if let Some(run) = &mut self.run
            && run.is_stored
            && !run.records.are_stored(&self.gives_up)
        {
            tracing::warn!("the played day goes on, and not all of its records are stored");
            run.is_stored = false;
        }
        let waited = self.clock.mono_ns().0.saturating_sub(before.0);
        if let Some(player) = &mut self.player
            && let Some((_, mono)) = &mut player.playing
            && TICK < Duration::from_nanos(waited.unsigned_abs())
        {
            mono.0 = mono.0.saturating_add(waited);
        }
        if let Err(ended) = taken {
            self.end_run(ended);
        }
    }

    /// Nobody trades on this day any more, so it does not go on: nothing is known, every feed is
    /// down, and only a Restart leads out.
    fn end_run(&mut self, ended: RunEnded) {
        if !ended.is_wanted {
            tracing::error!("the played day ends, because its signals or its trading core ended");
        }
        self.snapshots = Snapshots::default();
        self.run = None;
        if let Some(player) = &mut self.player {
            player.playing = None;
        }
    }

    /// The same as `Run::take`, with the settings as they are in force. Each quote is said, and of
    /// a chain the state at the end.
    fn take(&mut self, until: TsNs) -> Option<Taken> {
        let run = self.run.as_mut()?;
        run.books.limits = Limits::now(&self.in_force);
        let taken = run.take(until)?;
        let has_closed = !run.books.closed.is_empty();
        if let Taken::Message(message) = &taken
            && let FeedEvent::Last { key, .. } = &message.event
            && let SeriesKey::Instrument(instrument) = key
        {
            self.session.with(|open| {
                self.topics.belong_to(open);
                let now = run.time.ts_ns();
                self.topics.publish_quote(*instrument, &run.books, now);
            });
        }
        // What closed is judged on the market of its moment, before another message comes.
        if has_closed {
            self.hand_over();
        }
        // Behind it, so that all trades of the moment before are stored: a day gives this record at
        // the same moment however fast it is played.
        if let Some(run) = &mut self.run
            && (has_closed || !matches!(taken, Taken::Message(_)))
        {
            run.capture();
        }
        Some(taken)
    }

    fn publish(&mut self) {
        let (now, player) = (self.now(), self.player_state());
        let books = self.run.as_ref().map(|run| &run.books);
        self.session.with(|open| {
            self.topics.belong_to(open);
            self.topics.publish(books, &player, now);
        });
    }

    fn player_state(&self) -> PlayerState {
        let player = self.player.as_ref();
        // After a fault nobody knows it.
        let is_over = self.run.as_ref().is_some_and(|run| run.is_over);
        let state = player.map(|player| player.state(&self.registry, is_over));
        state.unwrap_or_else(|| PlayerState {
            loaded: None,
            not_loaded: self.not_loaded.clone(),
        })
    }

    /// The owner has made another LOAD.
    pub(crate) fn forget_not_loaded(&mut self) {
        self.not_loaded = None;
        self.publish();
    }

    fn books(&self) -> Option<&Books> {
        self.run.as_ref().map(|run| &run.books)
    }

    /// The time of the run. Without one nothing is shown that has an age.
    fn now(&self) -> TsNs {
        let run = self.run.as_ref();
        run.map_or_else(|| self.clock.ts_ns(), |run| run.time.ts_ns())
    }

    /// The messages of the topic from now on, the snapshot first.
    pub(crate) fn subscribe(&mut self, topic: Topic) -> Result<Subscription, Refusal> {
        let (now, player) = (self.now(), self.player_state());
        let (books, topics) = (self.run.as_ref().map(|run| &run.books), &mut self.topics);
        let registry = &self.registry;
        self.session.while_open("subscribe", |session| {
            topics.belong_to(Some(session));
            topics.subscribe(topic, registry, books, &player, now)
        })?
    }

    pub(crate) fn unsubscribe(&mut self, number: u64) {
        self.topics.unsubscribe(number);
    }

    /// `false` says that there is no such subscriber, or none any more.
    pub(crate) fn resync(&mut self, number: u64) -> Result<bool, Reason> {
        let (now, topics) = (self.now(), &mut self.topics);
        self.session.while_open("resync", |session| {
            topics.belong_to(Some(session));
            topics.resync(number, now)
        })
    }

    pub(crate) fn quotes(&self, request: QuotesRequest) -> Result<Quotes, Refusal> {
        let quote = |symbol: &String| {
            let quote = QuoteShown::of(self.books(), instrument(symbol)?);
            Ok(quote.message(self.now()))
        };
        let quotes: Result<_, Refusal> = request.symbols.iter().map(quote).collect();
        Ok(Quotes { quotes: quotes? })
    }

    pub(crate) fn expiries(&self, request: InstrumentRequest) -> Result<Expiries, Refusal> {
        let underlying = underlying(&request.symbol)?;
        let expiries = topics::expiries(self.books(), underlying);
        Ok(Expiries {
            symbol: Text(underlying.into()),
            expiries: expiries.into_iter().map(Text).collect(),
        })
    }

    pub(crate) fn chain(&self, request: ChainRequest) -> Result<OptionChain, Refusal> {
        let Text(expiry) = request.expiry;
        let underlying = underlying(&request.symbol)?;
        let chain = ChainShown::asked(self.books(), underlying, expiry)?;
        Ok(chain.message(self.now()))
    }

    pub(crate) fn bars(&self, request: BarsRequest) -> Result<ChartBars, Refusal> {
        let (key, Word(time_frame), sessions) = match request {
            BarsRequest::Instrument(of) => {
                let key = SeriesKey::Instrument(instrument(&of.symbol)?);
                (key, of.tf, of.sessions)
            }
            BarsRequest::Contract(of) => {
                let key = SeriesKey::Contract(contract(&of.contract_id)?);
                (key, of.tf, of.sessions)
            }
        };
        let chart = Chart::of(&self.registry, self.books(), key, time_frame)?;
        Ok(chart.sessions(sessions, self.now()))
    }

    fn options(&self, underlying: UnderlyingId) -> Options<'_> {
        let limits = Limits::now(&self.in_force);
        let (registry, now) = (&self.registry, self.now());
        // The pages judge by the shipped value, and they name it.
        let min_bars = LANE_VOG_MIN_BARS;
        Options::of(registry, self.books(), limits, underlying, now, min_bars)
    }

    pub(crate) fn strikes(&self, request: InstrumentRequest) -> Result<Strikes, Refusal> {
        Ok(self.options(underlying(&request.symbol)?).strikes())
    }

    pub(crate) fn context(&self, request: InstrumentRequest) -> Result<MarketContext, Refusal> {
        Ok(self.options(underlying(&request.symbol)?).context())
    }

    pub(crate) fn intelligence(&self, request: InstrumentRequest) -> Result<Intelligence, Refusal> {
        Ok(self.options(underlying(&request.symbol)?).intelligence())
    }

    pub(crate) fn history_readiness(
        &self,
        NoFields {}: NoFields,
    ) -> Result<HistoryReadiness, Refusal> {
        use UnderlyingId::{Qqq, Spx, Spy};
        let readiness = |underlying| self.options(underlying).readiness();
        Ok(HistoryReadiness {
            instruments: [Spx, Spy, Qqq].map(readiness).into(),
        })
    }

    /// Of the Dashboard.
    pub(crate) fn readiness(&self) -> Result<Vec<ReadinessItem>, Refusal> {
        let (feeds, history) = (
            self.feed_health(NoFields {})?,
            self.history_readiness(NoFields {})?,
        );
        Ok(overview::readiness(&feeds, &history))
    }

    /// For the invariants and the ages of Diagnostics.
    pub(crate) fn feeds(&self) -> Vec<FeedNow> {
        use InstrumentId::{Qqq, Spx, Spy, Vix};
        let feed = |instrument| FeedNow {
            instrument,
            quality: topics::quality(self.books(), instrument),
            age_ms: topics::age_of_last(self.books(), instrument, self.now()),
        };
        [Spx, Spy, Qqq, Vix].map(feed).into()
    }

    pub(crate) fn feed_health(&self, NoFields {}: NoFields) -> Result<FeedHealth, Refusal> {
        use InstrumentId::{Qqq, Spx, Spy, Vix};
        let feed = |instrument| InstrumentFeed {
            symbol: Text(instrument),
            quality: Word(topics::quality(self.books(), instrument)),
        };
        Ok(FeedHealth {
            instruments: [Spx, Spy, Qqq, Vix].map(feed).into(),
        })
    }
}

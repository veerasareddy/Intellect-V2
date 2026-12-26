//! The market thread (04 §4): it owns the feed, the books and the topics of the market, and answers
//! what is asked of them.
//!
//! Until the session player exists (M1-72) every start plays the sample day by itself, at the speed
//! at which it was recorded. The time of the run is that of the recording: ages, sessions and bars
//! never see the clock of the computer. Only the driver knows how much time has gone by.

mod books;
mod chart;
mod day;
mod needed;
mod options;
mod snapshot;
mod store;
mod topics;

#[cfg(test)]
mod tests;

use crate::config_authority::InForce;
use crate::engine::{Job, Owned, Subscription, ToThread};
use crate::owner::session::SharedSession;
use adapters::feed::Next;
use adapters::replay::Replay;
use api::envelope::Refusal;
use api::ops::market::{contract, instrument, underlying};
use api::ops::transport::Topic;
use api::types::market::{
    BarsRequest, ChainRequest, ChartBars, Expiries, FeedHealth, HistoryReadiness, InstrumentFeed,
    InstrumentRequest, Intelligence, MarketContext, OptionChain, Quotes, QuotesRequest, Strikes,
};
use api::types::text::{NoFields, Text, Word};
use books::Books;
use chart::Chart;
use day::{DayError, Scratch};
use intellect_core::config::LANE_VOG_MIN_BARS;
use intellect_core::market_types::{FeedEvent, FeedMessage, SeriesKey};
use intellect_core::num::Pct;
use intellect_core::reason::Reason;
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::time::{Clock, MonoNs, TsNs, VirtualClock};
use market::bars::BarLimits;
use market::quotes::FeedLimits;
use market::registry::Registry;
use options::Options;
use snapshot::{NobodyReads, Snapshots};
use std::any::Any;
use std::convert::Infallible;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use storage::recording::RecordedDay;
use store::Store;
use topics::{ChainShown, QuoteShown, Topics};
use trading::signal::eval::Catalogue;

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

/// What the market thread owns.
pub(crate) struct Market {
    registry: Arc<Registry>,
    clock: Arc<dyn Clock>,
    in_force: InForce,
    session: SharedSession,
    topics: Topics,
    snapshots: Snapshots,
    /// `None` while the day is opened, when it cannot be, and after a fault. Then nothing is known
    /// and every feed is down.
    run: Option<Run>,
}

/// A day that is played.
struct Run {
    books: Books,
    /// The time of the run. The replay sets it.
    time: Arc<VirtualClock>,
    /// The first moment of the day, and when it was played.
    began: (TsNs, MonoNs),
    store: Store,
}

/// The two threads of the market data, for whoever ends the engine.
pub(crate) struct Threads {
    market: JoinHandle<()>,
    store: JoinHandle<()>,
    /// Nothing comes. It is disconnected as soon as both threads have ended.
    ended: Receiver<Infallible>,
    /// The first panic after which the market thread went on.
    panics: Receiver<Panic>,
    folder: PathBuf,
}

type Panic = Box<dyn Any + Send>;

/// Starts both threads on a session file. The market thread answers at once, and the other one
/// hands the day over when it is open. `data` is the data directory, which stays as it is.
pub(crate) fn start(
    data: PathBuf,
    day: &'static str,
    registry: Registry,
    clock: Arc<dyn Clock>,
    in_force: InForce,
    session: SharedSession,
) -> io::Result<(ToThread<Market>, Threads)> {
    let (jobs, queue) = sync_channel(REQUESTS);
    let (alive, ended) = sync_channel(0);
    let (told, panics) = sync_channel(1);
    let (alive_too, folder) = (alive.clone(), day::place(&data));
    let registry = Arc::new(registry);
    let market = Market {
        registry: Arc::clone(&registry),
        clock: Arc::clone(&clock),
        in_force: in_force.clone(),
        session,
        topics: Topics::default(),
        snapshots: Snapshots::new(Box::new(NobodyReads::default())),
        run: None,
    };
    let (to_market, of_run) = (jobs.clone(), folder.clone());
    let threads = Threads {
        market: thread::Builder::new()
            .name("market".to_owned())
            .spawn(move || {
                let _alive = alive;
                market.work(&queue, &told);
            })?,
        store: thread::Builder::new()
            .name("market-store".to_owned())
            .spawn(move || {
                let _alive = alive_too;
                let limits = Limits::now(&in_force);
                let kept = keep(&data, of_run, day, registry, limits, &*clock, to_market);
                if let Err(error) = kept {
                    tracing::error!("there is no market data: {error}");
                }
            })?,
        ended,
        panics,
        folder,
    };
    Ok((ToThread::new(jobs), threads))
}

impl Threads {
    /// Waits for both of them after the market thread was told to end, but not for ever: what is
    /// left behind then harms nobody. The error is a panic, also when something hangs after it.
    pub(crate) fn wait(self) -> thread::Result<()> {
        let is_late = self.ended.recv_timeout(STOP) == Err(RecvTimeoutError::Timeout);
        if is_late {
            let folder = self.folder.display();
            tracing::warn!("the market data did not end in time and is left behind, with {folder}");
        }
        if let Ok(panic) = self.panics.try_recv() {
            return Err(panic);
        }
        let threads = [self.market, self.store].into_iter();
        let mut ended = threads.filter(|thread| !is_late || thread.is_finished());
        ended.try_for_each(JoinHandle::join)
    }
}

/// The body of the thread `market-store`: it opens the day, hands it to the market thread and then
/// writes the bars of the run.
fn keep(
    data: &Path,
    folder: PathBuf,
    day: &str,
    registry: Arc<Registry>,
    limits: Limits,
    clock: &dyn Clock,
    to_market: SyncSender<Option<Job<Market>>>,
) -> Result<(), DayError> {
    let folder = Scratch::new(data, folder).map_err(DayError::Folder)?;
    // A job that does nothing asks whether the market thread is still there. So a stop right after
    // the start does not wait for the whole day.
    let is_over = || {
        let asked = to_market.try_send(Some(Box::new(|_| ())));
        matches!(asked, Err(TrySendError::Disconnected(_)))
    };
    let Some((day, db)) = day::open(&folder, day, is_over)? else {
        return Ok(());
    };
    let catalogue = Catalogue::shipped().map_err(DayError::Catalogue)?;
    let (store, writes) = Store::new();
    let run = Run::new(day, store, registry, &catalogue, limits, clock);
    // It fails when the engine has ended already. The run is over then too.
    let _ = to_market.send(Some(Box::new(|market| market.run = Some(run))));
    // The market thread also ends when nobody is left who can ask it for anything.
    drop(to_market);
    store::work(db, &writes);
    Ok(())
}

impl Run {
    /// Plays the first moment, with the bars of the days before.
    fn new(
        day: RecordedDay,
        store: Store,
        registry: Arc<Registry>,
        catalogue: &Catalogue,
        limits: Limits,
        clock: &dyn Clock,
    ) -> Self {
        // The replay sets it to the first moment of the day.
        let time = Arc::new(VirtualClock::new(TsNs(0), MonoNs(0)));
        // The recording says what a provider gave, so its gaps do not follow a later change.
        let stale_after = limits.bars.feed.stale_after;
        let feed = Replay::new(day.declared, day.messages, Arc::clone(&time), stale_after);
        let began = time.ts_ns();
        tracing::info!("the sample day of {} is played; it is invented", day.date);
        let mut run = Self {
            books: Books::new(Box::new(feed), registry, catalogue, limits, began),
            time,
            began: (began, MonoNs(0)),
            store,
        };
        while run.step(began).is_some() {}
        run.began.1 = clock.mono_ns();
        run
    }

    /// Takes the next message in that is due at `until`, or the time up to there. `None`: there is
    /// no more to come until then.
    fn step(&mut self, until: TsNs) -> Option<FeedMessage> {
        let now = self.time.ts_ns();
        let left = u64::try_from(until.0.saturating_sub(now.0)).unwrap_or_default();
        let message = match self.books.feed.next(Duration::from_nanos(left)) {
            Next::Message(message) => Some(message),
            Next::Nothing => None,
            // The day is over, and its time goes on: so its feeds fall silent.
            Next::Ended => {
                let mono = self.time.mono_ns().0.saturating_add_unsigned(left);
                self.time.set(TsNs(now.0.max(until.0)), MonoNs(mono));
                None
            }
        };
        let writes = self.books.take(message.as_ref(), self.time.ts_ns());
        self.store.hand_over(writes);
        message
    }
}

/// The thread goes on after a panic, and `work` says what holds then.
impl Owned for Market {}

impl Market {
    /// The body of the thread `market`. A panic in it ends the run and not the answers: nothing is
    /// known then, and every topic and every query says so. Whoever ends the engine hears of the
    /// first panic too, through `told`.
    fn work(mut self, queue: &Receiver<Option<Job<Self>>>, told: &SyncSender<Panic>) {
        while let Err(panic) = catch_unwind(AssertUnwindSafe(|| self.serve(queue))) {
            tracing::error!("the market data ended early, and every feed is down: a panic");
            // There is room for one, and one is enough.
            let _ = told.try_send(panic);
            self.run = None;
            // Everybody hears it now. A thread that cannot even do this ends here.
            self.play();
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

    /// Plays the day up to this moment and publishes what has changed. It never waits: neither for
    /// the disk nor for a subscriber.
    fn play(&mut self) {
        if let Some(run) = &mut self.run {
            let (day, mono) = run.began;
            let gone = self.clock.mono_ns().0.saturating_sub(mono.0);
            let until = TsNs(day.0.saturating_add(gone));
            run.books.go_by(&self.snapshots.reader.plan());
            loop {
                run.books.limits = Limits::now(&self.in_force);
                let message = run.step(until);
                // What closed is judged on the market of its moment, before another message comes.
                if !run.books.closed.is_empty() {
                    let (now, mono) = (run.time.ts_ns(), self.clock.mono_ns());
                    self.snapshots.publish(Some(&mut run.books), now, mono);
                }
                let Some(message) = message else {
                    break;
                };
                // Each quote is said, and of a chain the state at the end.
                if let FeedEvent::Last { key, .. } = message.event
                    && let SeriesKey::Instrument(instrument) = key
                {
                    self.session.with(|open| {
                        self.topics.belong_to(open);
                        let now = run.time.ts_ns();
                        self.topics.publish_quote(instrument, &run.books, now);
                    });
                }
            }
        }
        let (now, mono) = (self.now(), self.clock.mono_ns());
        if self.snapshots.are_due(self.run.is_some(), mono) {
            let books = self.run.as_mut().map(|run| &mut run.books);
            self.snapshots.publish(books, now, mono);
        }
        let books = self.run.as_ref().map(|run| &run.books);
        self.session.with(|open| {
            self.topics.belong_to(open);
            self.topics.publish(books, now);
        });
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
        let now = self.now();
        let (books, topics) = (self.run.as_ref().map(|run| &run.books), &mut self.topics);
        let registry = &self.registry;
        self.session.while_open("subscribe", |session| {
            topics.belong_to(Some(session));
            topics.subscribe(topic, registry, books, now)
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

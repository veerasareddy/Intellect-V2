//! The signal thread (04 §4): at each bar that closes it judges the plan on the snapshot of that
//! moment, and hands what comes of it to the trading core. It reads no file and no clock. What it
//! remembers are the seven things of [`Memory`].
//!
//! [`Signals`] decides, and [`start_played`] is the thread of a day that is played: there the market
//! waits until the signals and the core have done all that a moment gives (33 §5).

#[cfg(test)]
mod tests;

use crate::config_authority::InForce;
use crate::market_loop::{Reader, RunEnded};
use crate::mode_controller::ModeController;
use crate::trading_core::{self, NotRecorded, NotTaken, Offer, Pace, Stopped, ToCore, stamp};
use intellect_core::enums::{Book, FeedQuality};
use intellect_core::id::{DecisionId, IdSource};
use intellect_core::market_types::{InstrumentState, MarketSnapshot};
use intellect_core::scope::{AccountRef, InstrumentId, VenueId};
use intellect_core::signal_types::{Decision, Signal, Stage};
use intellect_core::time::{Clock, MonoNs, TsNs, VirtualClock};
use std::io;
use std::mem;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use trading::risk::Now;
use trading::risk::intent::PlanStep;
use trading::signal::decision::{Arrival, heard};
use trading::signal::plan::Plan;
use trading::signal::scan::{BarClosed, Memory, Scanned};

/// In nanoseconds.
const SECOND: i64 = 1_000_000_000;

/// How old the price of an underlying may be when the boot gate passes (REQ-MD-011).
const FRESH: i64 = 5 * SECOND;

/// How long the plan may name another configuration than the one in force before the log says so.
const NOT_IN_STEP: i64 = 5 * SECOND;

/// How long the market waits for one moment of a day before the log says so.
const LATE: Duration = Duration::from_secs(1);

/// The evaluation of the plan, with all that it remembers.
pub(crate) struct Signals {
    pub(crate) plan: Arc<Plan>,
    pub(crate) in_force: InForce,
    pub(crate) memory: Memory,
    pub(crate) ids: Box<dyn IdSource>,
    /// The account whose capital judges the entries, and what is known of its wealth plan.
    pub(crate) account: (AccountRef, PlanStep),
    pub(crate) waits: Waits,
}

/// The bars that closed while the plan and the configuration in force did not name each other.
#[derive(Default)]
pub(crate) struct Waits {
    bars: Vec<BarClosed>,
    since: Option<MonoNs>,
    is_said: bool,
}

/// What came of one signal for one strategy.
#[derive(Debug)]
enum Judged {
    /// The trading core decides it.
    Proposed(Box<Offer>),
    Ended(Box<Decision>),
}

impl Signals {
    /// Each signal goes to every strategy that hears it, once. `None`: no id could be drawn.
    fn judge(
        &mut self,
        market: &MarketSnapshot,
        closed: Vec<BarClosed>,
        book: Book,
        now: MonoNs,
    ) -> Option<Vec<Judged>> {
        self.waits.bars.extend(closed);
        let mut judged = Vec::new();
        // Once, for the proposals and for what the core gets with them.
        let config = self.in_force.now();
        let mut names = self.plan.strategies().iter().map(|own| &own.receipt.config);
        if !names.all(|name| *name == config.version()) {
            self.waits.go_on(now);
            return Some(judged);
        }
        let plan = Arc::clone(&self.plan);
        let plan_epoch = plan.activated().map(|plan| plan.plan_epoch);
        let bars = mem::take(&mut self.waits).bars;
        for bar in bars {
            for scanner in plan.scanners() {
                let scanned = scanner.judge(bar, market, &mut self.memory);
                let Scanned::Fired(signal, _) = scanned else {
                    continue;
                };
                for strategy in plan.strategies() {
                    for heard in heard(&signal, [strategy]) {
                        let arrival = Arrival {
                            decision_id: self.id_of(&signal)?,
                            plan_epoch,
                            book,
                            trace: vec![stamp(Stage::Rules, now), stamp(Stage::Proposed, now)],
                        };
                        judged.push(match heard.judge(arrival, market, &mut self.memory) {
                            Ok(proposed) => {
                                let (config, account) = (Arc::clone(&config), self.account.clone());
                                let offer = Offer::new(proposed, strategy, config, account, now);
                                Judged::Proposed(Box::new(offer))
                            }
                            Err(ended) => Judged::Ended(ended),
                        });
                    }
                }
            }
        }
        Some(judged)
    }

    fn id_of(&mut self, signal: &Signal) -> Option<DecisionId> {
        DecisionId::draw(&mut *self.ids, signal.bar_close).ok()
    }

    /// Whether an entry could be made at all: the price of an underlying of the plan is live and
    /// fresh, and its chain is there (REQ-MD-011). The contract itself is asked at each entry.
    fn has_a_market(&self, market: &MarketSnapshot) -> bool {
        let is_fresh = |at: TsNs| market.at.0 - at.0 <= FRESH;
        let is_ready = |state: &InstrumentState| {
            let chain = state.chain.as_ref();
            state.feed == FeedQuality::Live
                && state.last.is_some_and(|last| is_fresh(last.recv_ts))
                && chain.is_ok_and(|chain| !chain.contracts.is_empty())
        };
        self.plan.strategies().iter().any(|strategy| {
            let instrument = InstrumentId::from(strategy.instrument);
            let mut states = market.instruments.iter();
            states.any(|state| state.instrument == instrument && is_ready(state))
        })
    }
}

impl Waits {
    /// A platform that judges nothing has to say so.
    fn go_on(&mut self, now: MonoNs) {
        let since = *self.since.get_or_insert(now);
        if !self.is_said && NOT_IN_STEP < now.0 - since.0 {
            tracing::warn!(
                "no bar is judged: the plan does not name the configuration that is in force"
            );
            self.is_said = true;
        }
    }
}

/// The signals of a day that is played, and the core that goes on with them.
struct Played<P> {
    signals: Signals,
    core: ToCore,
    turns: P,
    modes: ModeController,
    is_ready: bool,
    /// How many orders have been traced.
    traced: u64,
}

struct Moment {
    at: Now,
    market: Arc<MarketSnapshot>,
    closed: Vec<BarClosed>,
}

impl Moment {
    fn new(time: &VirtualClock, market: Arc<MarketSnapshot>, closed: Vec<BarClosed>) -> Self {
        let at = Now {
            ts_ns: time.ts_ns(),
            mono_ns: time.mono_ns(),
        };
        Self { at, market, closed }
    }
}

impl<P: Pace> Played<P> {
    fn new(signals: Signals, (core, turns): (ToCore, P), modes: ModeController) -> Self {
        Self {
            signals,
            core,
            turns,
            modes,
            is_ready: false,
            traced: 0,
        }
    }

    fn work(mut self, moments: &Receiver<Moment>, done: &SyncSender<Result<(), RunEnded>>) {
        while let Ok(moment) = moments.recv() {
            if done.send(self.take(moment)).is_err() {
                break;
            }
        }
        let (orders, (_, lost)) = (self.traced, self.core.traces());
        tracing::info!(
            "the signals of the day have ended. The traces of {orders} orders were dropped, and \
             {lost} more had no room"
        );
    }

    fn take(&mut self, moment: Moment) -> Result<(), RunEnded> {
        let ended = self.play(moment).map_err(|Stopped| RunEnded {
            is_wanted: self.turns.is_wanted_to_end(),
        });
        // Nobody keeps the traces of a run before M1-63, so they are dropped here on purpose.
        let (traces, _) = self.core.traces();
        let taken = u64::try_from(traces.len()).unwrap_or(u64::MAX);
        self.traced = self.traced.saturating_add(taken);
        ended
    }

    /// All that this moment gives: first what the market does to what is there, then the signals of
    /// the bars that closed, and what the core decides about them.
    fn play(&mut self, Moment { at, market, closed }: Moment) -> Result<(), Stopped> {
        self.turns.turn(at, Some(Arc::clone(&market)))?;
        if !self.is_ready && self.signals.has_a_market(&market) && self.has_a_broker() {
            self.modes.ready();
            self.is_ready = true;
        }
        let book = self.modes.automated_book();
        let judged = self.signals.judge(&market, closed, book, at.mono_ns);
        let judged = judged.ok_or_else(|| {
            tracing::error!("a signal got no id");
            Stopped
        })?;
        if judged.is_empty() {
            return Ok(());
        }
        let mut decided = Vec::new();
        for one in judged {
            decided.extend(self.hand_over(one, at)?);
        }
        self.turns.turn(at, None)?;
        for decision in decided {
            // Without one the journal has failed, and the platform is halted.
            if let Ok(decision) = decision.recv() {
                self.signals.memory.learn(&decision);
            }
        }
        Ok(())
    }

    /// When the queue of the core is full it gets a turn, and what found no room goes again as it
    /// was. It does not get younger by that.
    fn hand_over(
        &mut self,
        mut one: Judged,
        at: Now,
    ) -> Result<Option<Receiver<Box<Decision>>>, Stopped> {
        loop {
            one = match one {
                Judged::Proposed(offer) => match self.core.propose(offer) {
                    Ok(decided) => return Ok(Some(decided)),
                    Err(NotTaken::Full(offer)) => Judged::Proposed(offer),
                    Err(NotTaken::Stopped(_)) => return Err(Stopped),
                    Err(NotTaken::OtherConfig(_)) => {
                        tracing::error!("a proposal names another configuration than its offer");
                        return Err(Stopped);
                    }
                },
                Judged::Ended(decision) => match self.core.record(decision) {
                    Ok(()) => return Ok(None),
                    Err(NotRecorded::Full(decision)) => Judged::Ended(decision),
                    Err(NotRecorded::Stopped) => return Err(Stopped),
                },
            };
            self.turns.turn(at, None)?;
        }
    }

    /// The simulator is connected, and its account agrees with it.
    fn has_a_broker(&self) -> bool {
        let venues = self.turns.open();
        let mut used = venues.iter().filter(|it| it.is_used);
        used.any(|it| it.venue == VenueId::Sim && it.agrees)
    }
}

/// What the market thread of a played day has of the signals. The thread of them ends with it.
pub(crate) struct ToSignals {
    plan: Arc<Plan>,
    /// The clock of the day, which the market sets.
    time: Arc<VirtualClock>,
    /// `None` at the end alone.
    moments: Option<SyncSender<Moment>>,
    done: Receiver<Result<(), RunEnded>>,
    thread: Option<JoinHandle<()>>,
    is_late: bool,
}

/// Starts the thread of the signals of a day that is played.
pub(crate) fn start_played(
    signals: Signals,
    core: (ToCore, impl Pace + 'static),
    modes: ModeController,
    time: Arc<VirtualClock>,
) -> io::Result<ToSignals> {
    let (moments, taken) = sync_channel(1);
    let (tell, done) = sync_channel(1);
    let plan = Arc::clone(&signals.plan);
    let played = Played::new(signals, core, modes);
    let thread = thread::Builder::new().name("signals".to_owned());
    let thread = thread.spawn(move || played.work(&taken, &tell))?;
    Ok(ToSignals {
        plan,
        time,
        moments: Some(moments),
        done,
        thread: Some(thread),
        is_late: false,
    })
}

impl Reader for ToSignals {
    fn plan(&self) -> Arc<Plan> {
        Arc::clone(&self.plan)
    }

    /// Returns when everything has been done that this moment gives.
    fn take(
        &mut self,
        market: Arc<MarketSnapshot>,
        closed: Vec<BarClosed>,
    ) -> Result<(), RunEnded> {
        // It panicked, and nobody wanted that.
        let gone = RunEnded { is_wanted: false };
        let moment = Moment::new(&self.time, market, closed);
        let sent = self.moments.as_ref().map(|to| to.send(moment));
        if !matches!(sent, Some(Ok(()))) {
            return Err(gone);
        }
        match self.done.recv_timeout(LATE) {
            Ok(done) => return done,
            Err(RecvTimeoutError::Disconnected) => return Err(gone),
            Err(RecvTimeoutError::Timeout) => {}
        }
        if !self.is_late {
            tracing::warn!("the day stands still, because its trades are not stored yet");
            self.is_late = true;
        }
        self.done.recv().unwrap_or(Err(gone))
    }
}

/// The same signals without a thread, for a backtest (33 §4).
pub(crate) struct OnThisThread {
    played: Played<trading_core::OnThisThread>,
    time: Arc<VirtualClock>,
}

impl OnThisThread {
    pub(crate) fn new(
        signals: Signals,
        core: (ToCore, trading_core::OnThisThread),
        modes: ModeController,
        time: Arc<VirtualClock>,
    ) -> Self {
        let played = Played::new(signals, core, modes);
        Self { played, time }
    }
}

impl Reader for OnThisThread {
    fn plan(&self) -> Arc<Plan> {
        Arc::clone(&self.played.signals.plan)
    }

    fn take(
        &mut self,
        market: Arc<MarketSnapshot>,
        closed: Vec<BarClosed>,
    ) -> Result<(), RunEnded> {
        self.played.take(Moment::new(&self.time, market, closed))
    }
}

impl Drop for ToSignals {
    fn drop(&mut self) {
        self.moments = None;
        if self.thread.take().is_some_and(|it| it.join().is_err()) {
            tracing::error!("the signals ended by a panic");
        }
    }
}

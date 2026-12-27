//! The trades as the pages see them (19 §4, §5): the queries and the five topics that are read from
//! the projections, on a thread of its own. Nobody whose work moves an order waits for it.
//!
//! What it says comes from one state: the rows of one moment of the tables, the newest market and the
//! newest view of the trading core. A snapshot shows that state, and a delta what has changed since
//! the last one, so between them nothing is missing and nothing comes twice.

#[cfg(test)]
pub(crate) mod tests;

mod log;
mod summary;

use crate::config_authority::InForce;
use crate::engine::{
    EngineError, Job, Owned, Starting, SubscriberId, Subscription, ToCore, ToThread,
};
use crate::market_loop::{Reader as MarketReader, RunEnded, Window, shown_time};
use crate::mode_controller::ModeController;
use crate::owner::session::SharedSession;
use crate::publisher::Publisher;
use api::envelope::Refusal;
use api::ops::transport::Topic;
use api::read::decisions::{Logged, trigger_of};
use api::read::overview::{self, LossLimits};
use api::read::trades::{
    AccountView, Around, Rows, Seen, TradesError, order_trace, receipt_history, studied, timeline,
};
use api::types::identity::Id;
use api::types::system::{BookLoss, PerBook};
use api::types::text::Text;
use api::types::trading::{
    ContractQuote, HeldProtection, Order, OrderRequest, OrderTrace, Orders, Portfolio, Position,
    Positions, PositionsChanged, Protections, Receipt, ReceiptHistory, ReceiptRequest, Receipts,
    Trade, TradeRequest, TradeStudy, TradeTimeline, Trades as TradeList, TradesRequest,
};
use intellect_core::calendar::{ClockTime, ZoneName};
use intellect_core::contract::ContractId;
use intellect_core::enums::Environment;
use intellect_core::id::{OrderId, TradeId, canonical_text};
use intellect_core::market_types::{MarketSnapshot, Quote, Timed};
use intellect_core::num::{Multiplier, Px};
use intellect_core::scope::InstrumentId;
use intellect_core::time::{Clock, TsNs};
use log::{Log, LogMessages};
use market::quotes::age;
use market::registry::{self, Registry};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::mem;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use storage::journal::JournalWriter;
use storage::read::Reader;
use storage::read::trading::WindowRow;
use trading::signal::plan::Plan;
use trading::signal::scan::BarClosed;

/// How many requests can wait for the thread. A caller waits for room when there is none.
const REQUESTS: usize = 64;

/// How often it looks for something new. So a price gives ten messages in a second at most.
const TICK: Duration = Duration::from_millis(100);

/// How often, and how long each time, it waits for the tables to reach the view of the core. A commit
/// takes less. When none comes, the last view that the tables had reached stays.
const COMMIT: (u32, Duration) = (5, Duration::from_millis(10));

/// How often, and how long each time, an answer waits for the core to say what it knows. A lap takes
/// less.
const LAP: (u32, Duration) = (50, Duration::from_millis(10));

/// The newest value of another thread. Both hold its lock for the time of one assignment only.
#[derive(Debug)]
pub(crate) struct Newest<T>(Arc<Mutex<Option<Arc<T>>>>);

impl<T> Default for Newest<T> {
    fn default() -> Self {
        Self(Arc::default())
    }
}

impl<T> Clone for Newest<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> Newest<T> {
    pub(crate) fn put(&self, value: Option<Arc<T>>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = value;
    }

    pub(crate) fn get(&self) -> Option<Arc<T>> {
        let newest = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        newest.clone()
    }
}

/// Keeps each market that goes to whoever trades on it for the pages too.
pub(crate) struct Shown {
    reader: Box<dyn MarketReader>,
    market: Newest<MarketSnapshot>,
}

impl Shown {
    pub(crate) fn to(reader: Box<dyn MarketReader>, market: &Newest<MarketSnapshot>) -> Self {
        let market = market.clone();
        Self { reader, market }
    }
}

impl MarketReader for Shown {
    fn plan(&self) -> Arc<Plan> {
        self.reader.plan()
    }

    fn take(
        &mut self,
        market: Arc<MarketSnapshot>,
        closed: Vec<BarClosed>,
    ) -> Result<(), RunEnded> {
        self.market.put(Some(Arc::clone(&market)));
        self.reader.take(market, closed)
    }
}

impl Drop for Shown {
    /// Nobody knows the market any more.
    fn drop(&mut self) {
        self.market.put(None);
    }
}

/// Where the thread gets what it shows.
pub(crate) struct Sources {
    /// Its own.
    pub(crate) reader: Reader,
    pub(crate) journal: Arc<JournalWriter>,
    pub(crate) registry: Arc<Registry>,
    /// That of the records.
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) modes: ModeController,
    pub(crate) session: SharedSession,
    /// That of the trading core. `None` in a normal start before the brokers.
    pub(crate) view: Option<Newest<AccountView>>,
    pub(crate) in_force: InForce,
    pub(crate) market: Newest<MarketSnapshot>,
    pub(crate) core: ToCore,
    /// The names of the conditions in the catalogue, by their types.
    pub(crate) labels: BTreeMap<String, String>,
}

/// What the thread owns.
pub(crate) struct Trades {
    from: Sources,
    now: Now,
    /// The rows could not be read, or not be shown, up to this `seq`.
    failed: Option<u64>,
    /// The open trades of each strategy as the topic `studio` was told. `None` before the first look.
    open: Option<BTreeMap<String, u32>>,
    topics: Topics,
}

/// The state that is shown.
#[derive(Default)]
struct Now {
    rows: Rows,
    /// From the first moment of the day in New York to that of the next one.
    day: Option<[TsNs; 2]>,
    market: Option<Arc<MarketSnapshot>>,
    /// The newest one that is not newer than the rows.
    view: Option<Arc<AccountView>>,
    /// The contracts whose quote is too old.
    too_old: Vec<ContractId>,
    limits: Option<LossLimits>,
    /// `None` while nobody listens to the scanners and the decisions.
    log: Option<Logged>,
}

/// What the tables do not hold, at one moment.
struct Surroundings<'a> {
    registry: &'a Registry,
    market: Option<&'a MarketSnapshot>,
    now: TsNs,
    environment: Environment,
}

impl Around for Surroundings<'_> {
    fn now(&self) -> TsNs {
        self.now
    }

    fn environment(&self) -> Environment {
        self.environment
    }

    fn quote(&self, contract: &ContractId) -> ContractQuote {
        let instrument = InstrumentId::from(contract.underlying());
        let states = self.market.map_or(&[][..], |market| &market.instruments);
        let state = states.iter().find(|it| it.instrument == instrument);
        let chain = state.and_then(|it| it.chain.as_ref().ok());
        let options = chain.map_or(&[][..], |chain| &chain.contracts);
        let option = options.iter().find(|it| it.contract == *contract);
        shown_quote(option.map(|it| it.quote).unwrap_or_default(), self.now)
    }

    fn multiplier(&self, contract: &ContractId) -> Option<Multiplier> {
        let (of, class) = (contract.underlying(), contract.class());
        let series = self.registry.series(of, class, contract.expiry());
        series.ok().map(|series| series.multiplier)
    }

    fn time(&self, at: TsNs) -> String {
        self.registry.local_time(InstrumentId::Spy, at)
    }

    fn time_with_ms(&self, at: TsNs) -> String {
        shown_time(self.registry, at)
    }

    fn zone(&self) -> ZoneName {
        self.registry.zone(InstrumentId::Spy).clone()
    }

    fn clock(&self, zone: &ZoneName, at: TsNs) -> Option<ClockTime> {
        registry::clock_time(zone, at)
    }

    fn tick(&self, contract: &ContractId, at: Px) -> Option<Px> {
        let (of, class) = (contract.underlying(), contract.class());
        let series = self.registry.series(of, class, contract.expiry()).ok()?;
        series.tick_grid.tick(at)
    }
}

/// A quote as a page shows it, with its age at this moment.
pub(crate) fn shown_quote(quote: Quote, now: TsNs) -> ContractQuote {
    let ms = |side: Timed<_>| u64::try_from(age(&side, now).as_millis()).ok();
    ContractQuote {
        bid: quote.bid.map(|side| Text(side.value.price)),
        ask: quote.ask.map(|side| Text(side.value.price)),
        age_ms: [quote.bid, quote.ask]
            .into_iter()
            .flatten()
            .filter_map(ms)
            .max(),
    }
}

/// The topics, each with what its last message showed.
struct Topics {
    orders: Topical<OrderId>,
    positions: Topical<TradeId>,
    /// The totals and the executions without a trade of the last message.
    sums: Value,
    /// The positions were not known when somebody needed all of them, so everybody gets them then.
    owes_positions: bool,
    protection: Topical<TradeId>,
    trades: Topical<TradeId>,
    receipts: Topical<TradeId>,
    log: Log,
    risk: Topical<()>,
    /// As for the positions.
    owes_risk: bool,
    /// The session that the subscribers belong to.
    session: Option<u64>,
    next_subscriber: u64,
}

struct Topical<K> {
    publisher: Publisher,
    said: BTreeMap<K, Value>,
}

/// The state as the messages have it.
struct Messages {
    orders: Orders,
    /// `None` until the core has said what it knows of each.
    positions: Option<Positions>,
    protection: Protections,
    trades: TradeList,
    receipts: Receipts,
    /// As for the positions.
    risk: Option<PerBook<BookLoss>>,
    /// From which age a quote counts as old, in milliseconds.
    max_age_ms: u64,
}

impl<K: Ord + Clone> Topical<K> {
    fn new(topic: &Topic) -> Self {
        Self {
            publisher: Publisher::new(topic.to_string()),
            said: BTreeMap::new(),
        }
    }

    /// Those that are new or other than in the last message, and the keys of those that are gone.
    fn changes<T: Serialize>(
        &mut self,
        max_age_ms: u64,
        items: Vec<T>,
        key: impl Fn(&T) -> K,
    ) -> (Vec<T>, Vec<K>) {
        let mut before = mem::take(&mut self.said);
        let mut changed = Vec::new();
        for item in items {
            let (key, now) = (key(&item), compared(&item, max_age_ms));
            if before.remove(&key).as_ref() != Some(&now) {
                changed.push(item);
            }
            self.said.insert(key, now);
        }
        (changed, before.into_keys().collect())
    }

    fn each<T: Serialize>(
        &mut self,
        (now, max_age_ms): (TsNs, u64),
        items: Vec<T>,
        key: impl Fn(&T) -> K,
    ) {
        for item in self.changes(max_age_ms, items, key).0 {
            self.publisher.delta(now, item);
        }
    }
}

/// A message with one word for the age of its quote, which is another one each time: a page that has
/// an age counts on from it, and learns by a message that the quote has become too old.
fn compared(message: &impl Serialize, max_age_ms: u64) -> Value {
    // What cannot be written is found when it is sent.
    let mut value = serde_json::to_value(message).unwrap_or_default();
    if let Some(quote) = value.get_mut("quote").and_then(Value::as_object_mut) {
        let age_ms = quote.get("age_ms").and_then(Value::as_u64);
        let is_old = age_ms.map(|age_ms| age_ms > max_age_ms);
        quote.insert("age_ms".to_owned(), is_old.into());
    }
    value
}

impl Topics {
    fn new() -> Self {
        Self {
            orders: Topical::new(&Topic::Orders),
            positions: Topical::new(&Topic::Positions),
            sums: Value::Null,
            owes_positions: false,
            protection: Topical::new(&Topic::Protection),
            trades: Topical::new(&Topic::Trades),
            receipts: Topical::new(&Topic::Receipts),
            log: Log::new(),
            risk: Topical::new(&Topic::Risk),
            owes_risk: false,
            session: None,
            next_subscriber: 0,
        }
    }

    fn all(&mut self) -> [&mut Publisher; 8] {
        [
            &mut self.orders.publisher,
            &mut self.positions.publisher,
            &mut self.protection.publisher,
            &mut self.trades.publisher,
            &mut self.receipts.publisher,
            &mut self.log.decisions.publisher,
            &mut self.log.scanners.publisher,
            &mut self.risk.publisher,
        ]
    }

    fn has_nobody(&mut self) -> bool {
        self.all().iter().all(|topic| topic.has_nobody())
    }

    /// Ends the subscribers of another session than this one.
    fn belong_to(&mut self, session: Option<u64>) {
        if self.session != session {
            self.session = session;
            self.end();
        }
    }

    fn end(&mut self) {
        for topic in self.all() {
            topic.remove_all();
        }
    }

    /// Everybody hears what has changed. On a new day everybody begins anew, because what belongs to
    /// the day before has gone and no delta says so.
    fn publish(&mut self, messages: Messages, now: TsNs, is_new_day: bool) {
        let max_age_ms = messages.max_age_ms;
        if is_new_day {
            self.orders.publisher.snapshot_to_all(now, &messages.orders);
            if let Some(positions) = &messages.positions {
                self.positions.publisher.snapshot_to_all(now, positions);
            }
            let protection = &messages.protection;
            self.protection.publisher.snapshot_to_all(now, protection);
            self.trades.publisher.snapshot_to_all(now, &messages.trades);
            let receipts = &messages.receipts;
            self.receipts.publisher.snapshot_to_all(now, receipts);
            if let Some(risk) = &messages.risk {
                self.risk.publisher.snapshot_to_all(now, risk);
            }
            self.keep(messages);
            return;
        }
        let how = (now, max_age_ms);
        let of_order = |it: &Order| it.order_id.0;
        self.orders.each(how, messages.orders.orders, of_order);
        if let Some(positions) = messages.positions {
            self.publish_positions(positions, how);
        }
        let of_protection = |it: &HeldProtection| it.trade_id.0;
        let protections = messages.protection.protections;
        self.protection.each(how, protections, of_protection);
        let of_trade = |it: &Trade| it.trade_id.0;
        self.trades.each(how, messages.trades.trades, of_trade);
        let of_receipt = |it: &Receipt| it.trade_id.0;
        self.receipts
            .each(how, messages.receipts.receipts, of_receipt);
        if let Some(risk) = messages.risk {
            if self.owes_risk {
                self.risk.publisher.snapshot_to_all(now, &risk);
                self.keep_risk(Some(risk));
            } else {
                self.risk.each(how, vec![risk], |_| ());
            }
        }
    }

    fn publish_positions(&mut self, positions: Positions, (now, max_age_ms): (TsNs, u64)) {
        if self.owes_positions {
            self.positions.publisher.snapshot_to_all(now, &positions);
            self.keep_positions(Some(positions), max_age_ms);
            return;
        }
        let of_position = |it: &Position| it.trade_id.0;
        let (upsert, gone) = (self.positions).changes(max_age_ms, positions.positions, of_position);
        let sums = compared(&(&positions.totals, &positions.unassigned), max_age_ms);
        if !upsert.is_empty() || !gone.is_empty() || self.sums != sums {
            self.sums = sums;
            let changed = PositionsChanged {
                upsert,
                remove: gone.into_iter().map(Id).collect(),
                totals: positions.totals,
                unassigned: positions.unassigned,
            };
            self.positions.publisher.delta(now, changed);
        }
    }

    /// From here on a delta says what differs from these.
    fn keep(&mut self, messages: Messages) {
        let max_age_ms = messages.max_age_ms;
        let of_order = |it: &Order| it.order_id.0;
        self.orders
            .changes(max_age_ms, messages.orders.orders, of_order);
        self.keep_positions(messages.positions, max_age_ms);
        let of_protection = |it: &HeldProtection| it.trade_id.0;
        let protections = messages.protection.protections;
        self.protection
            .changes(max_age_ms, protections, of_protection);
        let of_trade = |it: &Trade| it.trade_id.0;
        self.trades
            .changes(max_age_ms, messages.trades.trades, of_trade);
        let of_receipt = |it: &Receipt| it.trade_id.0;
        self.receipts
            .changes(max_age_ms, messages.receipts.receipts, of_receipt);
        self.keep_risk(messages.risk);
    }

    fn keep_risk(&mut self, risk: Option<PerBook<BookLoss>>) {
        self.owes_risk = risk.is_none();
        if let Some(risk) = risk {
            self.risk.changes(0, vec![risk], |_| ());
        }
    }

    fn keep_positions(&mut self, positions: Option<Positions>, max_age_ms: u64) {
        self.owes_positions = positions.is_none();
        if let Some(positions) = positions {
            self.sums = compared(&(&positions.totals, &positions.unassigned), max_age_ms);
            let of_position = |it: &Position| it.trade_id.0;
            self.positions
                .changes(max_age_ms, positions.positions, of_position);
        }
    }

    /// `false` says that there is no such subscriber, or none any more.
    fn snapshot(&mut self, number: u64, now: TsNs, messages: &Messages) -> bool {
        let Messages {
            orders,
            positions,
            protection,
            trades,
            receipts,
            risk,
            ..
        } = messages;
        let is_of_positions = match positions {
            Some(positions) => (self.positions.publisher).snapshot(number, now, positions),
            // Its page is loading.
            None if self.positions.publisher.has(number) => {
                self.owes_positions = true;
                true
            }
            None => false,
        };
        let is_of_risk = match risk {
            Some(risk) => self.risk.publisher.snapshot(number, now, risk),
            None if self.risk.publisher.has(number) => {
                self.owes_risk = true;
                true
            }
            None => false,
        };
        is_of_positions
            || is_of_risk
            || self.orders.publisher.snapshot(number, now, orders)
            || (self.protection.publisher).snapshot(number, now, protection)
            || self.trades.publisher.snapshot(number, now, trades)
            || self.receipts.publisher.snapshot(number, now, receipts)
    }
}

/// Starts the thread. It has looked once before anybody can ask it, so no trade begins between a
/// list of the Studio and its first look.
pub(crate) fn start(from: Sources) -> io::Result<(ToThread<Trades>, JoinHandle<()>)> {
    let (jobs, queue) = sync_channel(REQUESTS);
    let mut trades = Trades {
        from,
        now: Now::default(),
        failed: None,
        open: None,
        topics: Topics::new(),
    };
    // An error is in the log.
    let _ = trades.look();
    let thread = thread::Builder::new().name("trades".to_owned());
    let thread = thread.spawn(move || trades.work(&queue))?;
    Ok((ToThread::new(jobs), thread))
}

/// A panic of a job ends the topics, and the thread goes on.
impl Owned for Trades {}

/// Where the bars of a study come from.
enum Bars {
    Kept(WindowRow),
    /// The market store has them, if they are still there: those around these fills.
    InTheStore(ContractId, [TsNs; 2]),
    None,
}

/// The answer to `trades.study`. The market is asked by the thread of the caller, so the one of the
/// trades never waits for it.
pub(crate) fn study(
    trades: &ToThread<Trades>,
    TradeRequest { trade_id }: TradeRequest,
    ask_market: impl FnOnce(ContractId, [TsNs; 2]) -> Result<Option<Window>, EngineError>,
) -> Result<TradeStudy, EngineError> {
    let window = match trades.ask(move |trades| trades.bars_of(trade_id.0))?? {
        Bars::Kept(kept) => Some(Window {
            instrument: kept.instrument.bars(),
            option: kept.option.bars(),
        }),
        Bars::InTheStore(contract, fills) => ask_market(contract, fills)?,
        Bars::None => None,
    };
    trades.ask(move |trades| trades.study(trade_id.0, window))?
}

impl Trades {
    fn work(mut self, queue: &Receiver<Option<Job<Self>>>) {
        while catch_unwind(AssertUnwindSafe(|| self.serve(queue))).is_err() {
            tracing::error!("the topics of the trades end, and they can begin anew: a panic");
            self.topics.end();
        }
    }

    fn serve(&mut self, queue: &Receiver<Option<Job<Self>>>) {
        loop {
            match queue.recv_timeout(TICK) {
                Ok(Some(job)) => job(self),
                // After an error, which is in the log, nobody listens. It would come again until there
                // is a new record.
                Err(RecvTimeoutError::Timeout) => {
                    if self.failed != Some(self.from.journal.durable_seq()) {
                        let _ = self.look();
                    }
                }
                Ok(None) | Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Takes the newest state and says what is new in it. Nothing is read again while no record has
    /// come and the day is the same.
    fn look(&mut self) -> Result<(), EngineError> {
        let now = self.from.clock.ts_ns();
        let view = self.from.view.as_ref().and_then(Newest::get);
        self.waits_for(view.as_deref());
        let durable = self.from.journal.durable_seq();
        let is_today = |day: &[TsNs; 2]| day[0].0 <= now.0 && now.0 < day[1].0;
        let day = self.now.day.filter(is_today);
        let is_new_day = day.is_none();
        let is_read = !is_new_day && durable <= self.now.rows.seq;
        let is_followed = !self.topics.log.has_nobody();
        // A trade of an earlier day that was corrected is in no snapshot, so it is told here alone.
        let mut earlier = Rows::default();
        if !is_read {
            let day = day.or_else(|| self.day_at(now));
            let (seen, is_heard) = (self.now.rows.seq, !self.topics.has_nobody());
            let mut read = || {
                let [midnight, _] = day.unwrap_or([now, now]);
                let moment = self.from.reader.moment()?;
                let log = is_followed.then(|| Logged::newest(&moment, midnight));
                let rows = Rows::of_today(&moment, midnight)?;
                let earlier = is_heard.then(|| Rows::of_earlier(&moment, seen, &rows));
                let earlier = earlier.transpose()?.unwrap_or_default();
                Ok((rows, log.transpose()?, earlier))
            };
            match read() {
                Ok((rows, log, corrected)) => {
                    earlier = corrected;
                    (self.now.rows, self.now.day, self.now.log) = (rows, day, log);
                }
                Err(error) => return Err(self.fails(durable, error)),
            }
        }
        let market = self.from.market.get();
        let seq = self.now.rows.seq;
        // One that is ahead says nothing yet. Without any, a page would read that no exit is decided.
        let view = view.filter(|view| view.seq <= seq);
        let view = view.or_else(|| self.now.view.clone());
        let is_same =
            is_read && same(self.now.market.as_ref(), market.as_ref()) && self.now.view == view;
        (self.now.market, self.now.view) = (market, view);
        let around = self.around(now);
        let too_old = self.seen(&around).too_old(self.max_age_ms());
        let limits = Some(self.limits());
        let is_same = is_same && self.now.too_old == too_old && self.now.limits == limits;
        (self.now.too_old, self.now.limits) = (too_old, limits);
        if !is_read {
            self.tell_the_studio();
        }
        if !self.topics.has_nobody() {
            let messages = (!is_same).then(|| self.messages(now)).transpose();
            let messages = messages.map_err(|error| self.fails(durable, error))?;
            let around = self.around(now);
            let earlier = Seen {
                rows: &earlier,
                ..self.seen(&around)
            };
            let earlier = earlier
                .trades()
                .map_err(|error| self.fails(durable, error))?;
            let is_due = is_followed && (self.topics.log.is_due(now) || !is_read);
            let log = is_due.then(|| self.log_messages(now)).transpose();
            let log = log.map_err(|error| self.fails(durable, error))?;
            let (session, topics) = (&self.from.session, &mut self.topics);
            session.with(|open| {
                topics.belong_to(open);
                if let Some(messages) = messages {
                    topics.publish(messages, now, is_new_day);
                }
                for trade in earlier.trades {
                    topics.trades.publisher.delta(now, trade);
                }
                if let Some(log) = log.flatten() {
                    topics.log.publish(log, now);
                }
            });
        }
        self.failed = None;
        Ok(())
    }

    /// Nobody could see that something is missing, so every topic ends.
    fn fails(&mut self, seq: u64, error: TradesError) -> EngineError {
        if self.failed != Some(seq) {
            tracing::error!("the trades cannot be shown: {error}");
        }
        self.failed = Some(seq);
        self.topics.end();
        EngineError::TradesNotRead(error)
    }

    /// The values of the core belong to rows that a commit is just bringing.
    fn waits_for(&self, view: Option<&AccountView>) {
        let (times, pause) = COMMIT;
        let is_there = || view.is_none_or(|view| view.seq <= self.from.journal.durable_seq());
        for _ in 0..times {
            if is_there() {
                return;
            }
            thread::sleep(pause);
        }
    }

    /// `None` when the clock shows no date of the calendar.
    fn day_at(&self, now: TsNs) -> Option<[TsNs; 2]> {
        let zone = self.from.registry.zone(InstrumentId::Spy);
        registry::day_of(zone, registry::date(zone, now)?)
    }

    /// The topic `studio` says how many trades of a strategy are open. The core is never waited for:
    /// what finds no room there is told at the next record.
    fn tell_the_studio(&mut self) {
        let now = self.now.rows.open_by_strategy();
        let Some(told) = &mut self.open else {
            self.open = Some(now);
            return;
        };
        let ids: BTreeSet<_> = told.keys().chain(now.keys()).cloned().collect();
        for id in ids {
            let count = now.get(&id).copied();
            if told.get(&id).copied() == count {
                continue;
            }
            let named = id.clone();
            if self
                .from
                .core
                .tell(move |core| core.say_open_trades(&named))
            {
                match count {
                    Some(count) => told.insert(id, count),
                    None => told.remove(&id),
                };
            }
        }
    }

    fn around(&self, now: TsNs) -> Surroundings<'_> {
        Surroundings {
            registry: &self.from.registry,
            market: self.now.market.as_deref(),
            now,
            environment: self.from.modes.environment(),
        }
    }

    fn seen<'a>(&'a self, around: &'a Surroundings<'a>) -> Seen<'a> {
        Seen {
            rows: &self.now.rows,
            around,
            view: self.now.view.as_deref(),
        }
    }

    /// Whether the core has said of each position which exit is decided. Without a core nobody
    /// decides one.
    fn knows_the_positions(&self) -> bool {
        let view = self.now.view.as_ref();
        self.from.view.is_none() || view.is_some_and(|view| self.now.rows.are_known_to(view))
    }

    fn max_age_ms(&self) -> u64 {
        let config = self.from.in_force.now();
        let max_age = config.settings().md_exec_quote_max_age_ms;
        u64::try_from(max_age.as_millis()).unwrap_or(u64::MAX)
    }

    fn limits(&self) -> LossLimits {
        let config = self.from.in_force.now();
        LossLimits {
            owner: config.settings().risk_max_daily_loss_owner,
            account: config.settings().risk_max_daily_loss_account,
        }
    }

    /// `None` until the core has said it. Without a core there is no account.
    fn risk(&self) -> Option<PerBook<BookLoss>> {
        let losses = match (&self.now.view, &self.from.view) {
            (Some(view), _) => &view.losses[..],
            (None, None) => &[],
            (None, Some(_)) => return None,
        };
        let environment = self.from.modes.environment();
        Some(overview::risk(losses, environment, self.limits()))
    }

    fn messages(&self, now: TsNs) -> Result<Messages, TradesError> {
        let around = self.around(now);
        let seen = self.seen(&around);
        let is_known = self.knows_the_positions();
        Ok(Messages {
            orders: seen.orders()?,
            positions: is_known.then(|| seen.positions()).transpose()?,
            protection: seen.protections()?,
            trades: seen.trades()?,
            receipts: seen.receipts()?,
            risk: self.risk(),
            max_age_ms: self.max_age_ms(),
        })
    }

    /// `None` while nobody listens to them.
    fn log_messages(&self, now: TsNs) -> Result<Option<LogMessages>, TradesError> {
        let around = self.around(now);
        let log = self.now.log.as_ref();
        let labels = &self.from.labels;
        log.map(|log| LogMessages::of(log, labels, &around))
            .transpose()
    }

    pub(crate) fn subscribe(&mut self, topic: &Topic) -> Result<Subscription, EngineError> {
        self.from.session.while_open("subscribe", |_| ())?;
        // First everybody else hears what is new.
        self.look()?;
        let now = self.from.clock.ts_ns();
        let is_of_log = matches!(topic, Topic::Decisions | Topic::Scanners);
        let begins_log = is_of_log && self.topics.log.has_nobody();
        if begins_log {
            self.read_the_log(now)?;
        }
        let messages = self.messages(now).map_err(not_shown)?;
        let log = self.log_messages(now).map_err(not_shown)?;
        let (session, topics) = (&self.from.session, &mut self.topics);
        Ok(session.while_open("subscribe", |session| {
            topics.belong_to(Some(session));
            let number = topics.next_subscriber;
            topics.next_subscriber += 1;
            let is_first = topics.has_nobody();
            let publisher = match topic {
                Topic::Orders => &mut topics.orders.publisher,
                Topic::Positions => &mut topics.positions.publisher,
                Topic::Protection => &mut topics.protection.publisher,
                Topic::Trades => &mut topics.trades.publisher,
                Topic::Decisions => &mut topics.log.decisions.publisher,
                Topic::Scanners => &mut topics.log.scanners.publisher,
                Topic::Risk => &mut topics.risk.publisher,
                _ => &mut topics.receipts.publisher,
            };
            let received = publisher.add(number);
            topics.snapshot(number, now, &messages);
            if let Some(log) = log {
                topics.log.snapshot(number, now, &log);
                if begins_log {
                    topics.log.keep(log);
                }
            }
            if is_first {
                topics.keep(messages);
            }
            Subscription {
                id: SubscriberId::of_trades(number),
                messages: received,
            }
        })?)
    }

    pub(crate) fn unsubscribe(&mut self, number: u64) {
        for topic in self.topics.all() {
            topic.remove(number);
        }
    }

    pub(crate) fn resync(&mut self, number: u64) -> Result<bool, EngineError> {
        self.from.session.while_open("resync", |_| ())?;
        self.look()?;
        let now = self.from.clock.ts_ns();
        let messages = self.messages(now).map_err(not_shown)?;
        let log = self.log_messages(now).map_err(not_shown)?;
        let (session, topics) = (&self.from.session, &mut self.topics);
        Ok(session.while_open("resync", |session| {
            topics.belong_to(Some(session));
            topics.snapshot(number, now, &messages)
                || log.is_some_and(|log| topics.log.snapshot(number, now, &log))
        })?)
    }

    /// `positions.list`: the same as the topic.
    pub(crate) fn positions(&mut self) -> Result<Positions, EngineError> {
        self.waits_until(Self::knows_the_positions)?;
        self.of_now(|seen| seen.positions())
    }

    /// Looks until the core has said this.
    fn waits_until(&mut self, is_said: impl Fn(&Self) -> bool) -> Result<(), EngineError> {
        let (times, pause) = LAP;
        for _ in 0..times {
            self.look()?;
            if is_said(self) {
                return Ok(());
            }
            thread::sleep(pause);
        }
        Err(Starting::not_ready())
    }

    /// `portfolio.summary`.
    pub(crate) fn portfolio(&mut self) -> Result<Portfolio, EngineError> {
        self.look()?;
        self.of_now(|seen| Ok(seen.portfolio()))
    }

    fn of_now<A>(
        &self,
        answer: impl FnOnce(&Seen<'_>) -> Result<A, TradesError>,
    ) -> Result<A, EngineError> {
        let around = self.around(self.from.clock.ts_ns());
        answer(&self.seen(&around)).map_err(not_shown)
    }

    /// `trades.list`.
    pub(crate) fn list(&mut self, request: TradesRequest) -> Result<TradeList, EngineError> {
        let zone = self.from.registry.zone(InstrumentId::Spy);
        let day = request.day.as_ref();
        let day = day.map(|day| {
            let of_day = registry::day_of(zone, day.0);
            of_day.ok_or_else(|| Refusal::invalid_shape("day", "no such day"))
        });
        let day = day.transpose()?;
        self.stored(
            |moment| Rows::of_list(moment, request, day),
            |seen| seen.trades(),
        )
    }

    /// `trades.get`.
    pub(crate) fn trade(&mut self, request: TradeRequest) -> Result<Trade, EngineError> {
        let TradeRequest { trade_id } = request;
        let trade = self.stored(
            |moment| Ok(Rows::of_trade(moment, &trade_id.0)?.unwrap_or_default()),
            |seen| seen.first_trade(),
        )?;
        trade.ok_or_else(|| no_trade(trade_id.0))
    }

    /// An answer from what the tables hold at this moment, whatever the topics show.
    fn stored<A>(
        &mut self,
        rows: impl FnOnce(&Stored<'_>) -> Result<Rows, TradesError>,
        answer: impl FnOnce(&Seen<'_>) -> Result<A, TradesError>,
    ) -> Result<A, EngineError> {
        let moment = self.from.reader.moment().map_err(TradesError::from);
        let rows = moment.and_then(|moment| rows(&moment)).map_err(not_shown)?;
        let around = self.around(self.from.clock.ts_ns());
        let seen = Seen {
            rows: &rows,
            around: &around,
            view: None,
        };
        answer(&seen).map_err(not_shown)
    }

    /// `trades.timeline`.
    pub(crate) fn timeline(
        &mut self,
        TradeRequest { trade_id }: TradeRequest,
    ) -> Result<TradeTimeline, EngineError> {
        let now = self.from.clock.ts_ns();
        let around = Surroundings {
            registry: &self.from.registry,
            market: None,
            now,
            environment: self.from.modes.environment(),
        };
        let moment = self.from.reader.moment().map_err(TradesError::from);
        let found = moment.and_then(|moment| timeline(&moment, &trade_id.0, &around));
        found
            .map_err(not_shown)?
            .ok_or_else(|| no_trade(trade_id.0))
    }

    /// `orders.trace`.
    pub(crate) fn order_trace(
        &mut self,
        OrderRequest { order_id }: OrderRequest,
    ) -> Result<OrderTrace, EngineError> {
        let around = Surroundings {
            registry: &self.from.registry,
            market: self.now.market.as_deref(),
            now: self.from.clock.ts_ns(),
            environment: self.from.modes.environment(),
        };
        let moment = self.from.reader.moment().map_err(TradesError::from);
        let found =
            moment.and_then(|moment| order_trace(&moment, &order_id.0, &around, &shown_quote));
        found.map_err(not_shown)?.ok_or_else(|| {
            let id = canonical_text(order_id.0.as_bytes());
            Refusal::unknown_id("order", id).into()
        })
    }

    /// `receipts.get`.
    pub(crate) fn receipt(
        &mut self,
        ReceiptRequest { receipt_id }: ReceiptRequest,
    ) -> Result<ReceiptHistory, EngineError> {
        let now = self.from.clock.ts_ns();
        let around = Surroundings {
            registry: &self.from.registry,
            market: None,
            now,
            environment: self.from.modes.environment(),
        };
        let moment = self.from.reader.moment().map_err(TradesError::from);
        let found = moment.and_then(|moment| receipt_history(&moment, &receipt_id.0, &around));
        let id = canonical_text(receipt_id.0.as_bytes());
        let found = found.map_err(not_shown)?;
        found.ok_or_else(|| Refusal::unknown_id("receipt", id).into())
    }

    fn bars_of(&mut self, trade_id: TradeId) -> Result<Bars, EngineError> {
        let find = |moment: &Stored<'_>| {
            let Some(rows) = Rows::of_trade(moment, &trade_id)? else {
                return Ok(None);
            };
            Ok(Some(match moment.window(&trade_id)? {
                Some(kept) => Bars::Kept(kept),
                None => studied(&rows).map_or(Bars::None, |(contract, fills)| {
                    Bars::InTheStore(contract, fills)
                }),
            }))
        };
        let moment = self.from.reader.moment().map_err(TradesError::from);
        let found = moment.and_then(|moment| find(&moment)).map_err(not_shown)?;
        found.ok_or_else(|| no_trade(trade_id))
    }

    fn study(
        &mut self,
        trade_id: TradeId,
        window: Option<Window>,
    ) -> Result<TradeStudy, EngineError> {
        let (mut vog, mut trigger, mut charts) = (None, None, None);
        let labels = &self.from.labels;
        let registry = Arc::clone(&self.from.registry);
        let rows = |moment: &Stored<'_>| {
            let rows = Rows::of_trade(moment, &trade_id)?.unwrap_or_default();
            if let Some(decision_id) = rows.decision_id() {
                vog = moment.vog(&decision_id)?;
            }
            if let Some(scanner) = rows.scanner() {
                trigger = trigger_of(moment, scanner, labels)?;
            }
            let of = studied(&rows).zip(window);
            charts = of.map(|((contract, _), window)| window.charts(&registry, contract));
            Ok(rows)
        };
        let rows = {
            let moment = self.from.reader.moment().map_err(TradesError::from);
            moment.and_then(|moment| rows(&moment)).map_err(not_shown)?
        };
        let around = self.around(self.from.clock.ts_ns());
        let seen = Seen {
            rows: &rows,
            around: &around,
            view: None,
        };
        let study = seen.study(vog, trigger, charts).map_err(not_shown)?;
        study.ok_or_else(|| no_trade(trade_id))
    }
}

type Stored<'a> = storage::read::trading::Moment<'a>;

fn same<T>(before: Option<&Arc<T>>, now: Option<&Arc<T>>) -> bool {
    match (before, now) {
        (Some(before), Some(now)) => Arc::ptr_eq(before, now),
        (before, now) => before.is_none() && now.is_none(),
    }
}

fn no_trade(trade_id: TradeId) -> EngineError {
    let id = canonical_text(trade_id.as_bytes());
    Refusal::unknown_id("trade", id).into()
}

fn not_shown(error: TradesError) -> EngineError {
    let error = EngineError::TradesNotRead(error);
    tracing::error!("{error}");
    error
}

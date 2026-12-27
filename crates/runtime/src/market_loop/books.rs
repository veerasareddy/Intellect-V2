//! What the market thread does with a message, and with time that goes by without one (04 §4).
//!
//! The books of `market` give only records. What they ask for is done here: a feed that has fallen
//! silent is subscribed anew, and each change of its state is said and kept for the journal
//! (T-FSM-085 to T-FSM-090). Its alert comes with M1-55.

#[cfg(test)]
pub(super) mod tests;

use super::Limits;
use super::chart::{self, opens};
use super::needed::{Drawn, Needs};
use super::store::Write;
use adapters::feed::{FeedError, MarketFeed};
use intellect_core::contract::ContractId;
use intellect_core::enums::FeedQuality;
use intellect_core::market_types::{
    Bar, BarSeries, Chart, FeedEvent, FeedMessage, FeedQualityChanged, Indicator, PriceBasis,
    SeriesKey,
};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::time::TsNs;
use market::bars::{BarBook, Retention};
use market::indicators::MoxyState;
use market::quotes::QuoteBook;
use market::registry::{Refusal, Registry};
use std::collections::HashMap;
use std::sync::Arc;
use storage::market_db::Kept;
use trading::signal::eval::Catalogue;
use trading::signal::plan::Plan;
use trading::signal::scan::{BarClosed, BarOf};

/// Every one that a chart can show.
const TIME_FRAMES: [TimeFrame; 8] = [
    TimeFrame::Min1,
    TimeFrame::Min2,
    TimeFrame::Min5,
    TimeFrame::Min10,
    TimeFrame::Min15,
    TimeFrame::Min30,
    TimeFrame::Hour1,
    TimeFrame::Day1,
];
/// Those of the bars of an option (11 §4).
pub(super) const OF_OPTIONS: [TimeFrame; 3] = [TimeFrame::Min2, TimeFrame::Min5, TimeFrame::Min15];

pub(super) struct Books {
    pub(super) registry: Arc<Registry>,
    pub(super) quotes: QuoteBook,
    pub(super) bars: BarBook,
    pub(super) feed: Box<dyn MarketFeed>,
    /// It holds from the start on: its setting changes at a start only.
    pub(super) retention: Retention,
    /// The market thread sets it before each step.
    pub(super) limits: Limits,
    /// What the charts below are drawn for.
    plan: Arc<Plan>,
    needs: Needs,
    /// The instruments and the contracts that are subscribed, each with its charts from the
    /// shortest time frame on. A contract always has that of two minutes.
    drawn: HashMap<SeriesKey, Vec<Drawn>>,
    /// The bars that closed since the market thread asked last.
    pub(super) closed: Vec<BarClosed>,
    /// The time up to which it has taken everything in.
    pub(super) now: TsNs,
    /// The changes of the feeds that have no record yet, the oldest first.
    pub(super) changes: Vec<FeedQualityChanged>,
    /// When the session ends for which the old bars of an instrument are deleted already.
    session_ends: HashMap<InstrumentId, TsNs>,
}

impl Books {
    /// Subscribes what the feed declares.
    pub(super) fn new(
        feed: Box<dyn MarketFeed>,
        registry: Arc<Registry>,
        catalogue: &Catalogue,
        limits: Limits,
        now: TsNs,
    ) -> Self {
        let provider = feed.capabilities().provider;
        let retention = Retention::new(catalogue.rules(), limits.option_bar_sessions);
        let plan = Arc::default();
        let mut books = Self {
            quotes: QuoteBook::new(provider),
            bars: BarBook::new(provider, Arc::clone(&registry), retention.clone()),
            registry,
            feed,
            retention,
            limits,
            needs: Needs::of(&plan),
            plan,
            drawn: HashMap::new(),
            closed: Vec::new(),
            now,
            changes: Vec::new(),
            session_ends: HashMap::new(),
        };
        for instrument in books.feed.capabilities().instruments.clone() {
            let change = books.quotes.subscribe(instrument, now);
            change.into_iter().for_each(|change| books.say(change));
            let key = SeriesKey::Instrument(instrument);
            for time_frame in TIME_FRAMES {
                let series = books.series(key.clone(), time_frame);
                books.bars.follow(series, &[], now);
            }
            let charts = books.charts_of(&key);
            books.drawn.insert(key.clone(), charts);
            refused(books.feed.subscribe(&[key]));
            if let Ok(underlying) = UnderlyingId::try_from(instrument) {
                refused(books.feed.request_chain(underlying));
            }
        }
        books
    }

    /// Takes a message in, or the time that went by without one. Gives what is to be stored.
    ///
    /// The order is that of [`market::bars`], so a replay gives the bars of the live session.
    pub(super) fn take(&mut self, message: Option<&FeedMessage>, now: TsNs) -> Vec<Write> {
        let was_set_back = now.0 < self.now.0;
        // The values of a whole state came before it, and time does not go back for them.
        let received = message.map_or(now, |message| message.recv_ts);
        let at = TsNs(received.0.max(self.now.0).min(now.0));
        self.now = at;
        let mut writes = self.tidy(at);
        let limits = self.limits.bars;
        let mut closed = self.bars.advance(at, &self.quotes, &limits);
        self.say_closed(&closed);
        let changes = match message {
            Some(message) => {
                let changes = self.quotes.apply(message, at, &limits.feed);
                closed.extend(self.bars.apply(message, at, &self.quotes, &limits));
                changes
            }
            None => self.quotes.advance(at, &limits.feed),
        };
        for (series, bars) in &closed {
            self.draw(series, bars);
        }
        if !closed.is_empty() {
            writes.push(Write::Bars(closed));
        }
        for change in changes {
            if change.to == FeedQuality::Stale {
                self.subscribe_again(change.instrument);
            }
            self.say(change);
        }
        if was_set_back {
            // A contract that is quiet says nothing by itself, and its age is not known any more.
            for instrument in self.feed.capabilities().instruments.clone() {
                self.subscribe_again(instrument);
            }
        }
        if let Some(FeedEvent::Chain { underlying, .. }) = message.map(|message| &message.event) {
            self.watch(*underlying, at);
        }
        writes
    }

    /// What the provider lists of the one class that is traded on an underlying (REQ-G-004).
    pub(super) fn listed(&self, underlying: UnderlyingId) -> impl Iterator<Item = &ContractId> {
        let class = &self.registry.instrument(underlying.into()).trading_class;
        let listed = self.quotes.listed(underlying).unwrap_or_default().iter();
        listed.filter(move |contract| class.as_ref() == Some(contract.class()))
    }

    /// Whether the provider has said what it lists of an underlying. After a gap nobody knows it
    /// until it has said so again.
    pub(super) fn has_list(&self, underlying: UnderlyingId) -> bool {
        self.quotes.listed(underlying).is_some()
    }

    pub(super) fn watches(&self, contract: &ContractId) -> bool {
        self.drawn
            .contains_key(&SeriesKey::Contract(contract.clone()))
    }

    /// The series of the provider in use: trades of an instrument, and the mid of an option.
    pub(super) fn series(&self, key: SeriesKey, time_frame: TimeFrame) -> BarSeries {
        BarSeries {
            basis: match key {
                SeriesKey::Instrument(_) => PriceBasis::Trade,
                SeriesKey::Contract(_) => PriceBasis::Mid,
            },
            key,
            time_frame,
            provider: self.feed.capabilities().provider,
        }
    }

    /// The Moxy of a contract at its newest bar of two minutes. `None` while there are too few of
    /// them, or when the newest one is not that of the bucket that ended last.
    pub(super) fn newest_moxy(&self, contract: &ContractId) -> Option<MoxyState> {
        let series = self.series(SeriesKey::Contract(contract.clone()), TimeFrame::Min2);
        if !self.bars.current(&series) {
            return None;
        }
        let mut charts = self.charts(&series.key);
        let chart = charts.find(|chart| chart.series.time_frame == TimeFrame::Min2)?;
        let value = |indicator, back: usize| {
            let line = chart.lines.iter().find(|it| it.indicator == indicator)?;
            *line.values.get(back)?
        };
        Some(MoxyState::of(
            value(Indicator::MoxyMomentum, 0)?,
            value(Indicator::MoxySignal, 0)?,
            value(Indicator::MoxyHistogram, 0)?,
            value(Indicator::MoxyHistogram, 1)?,
        ))
    }

    /// The charts of an instrument or a contract that the plan reads, as they were followed last.
    pub(super) fn charts(&self, key: &SeriesKey) -> impl Iterator<Item = &Arc<Chart>> {
        self.drawn
            .get(key)
            .into_iter()
            .flatten()
            .map(|it| &it.chart)
    }

    pub(super) fn min_bars(&self) -> u32 {
        self.needs.min_bars
    }

    /// From here on the charts are those that this plan reads.
    pub(super) fn go_by(&mut self, plan: &Arc<Plan>) {
        if Arc::ptr_eq(plan, &self.plan) {
            return;
        }
        (self.plan, self.needs) = (Arc::clone(plan), Needs::of(plan));
        for key in self.drawn.keys().cloned().collect::<Vec<_>>() {
            let charts = self.charts_of(&key);
            self.drawn.insert(key, charts);
        }
        self.follow_all();
    }

    /// No bar is in them yet.
    fn charts_of(&self, key: &SeriesKey) -> Vec<Drawn> {
        let series = TIME_FRAMES.map(|time_frame| self.series(key.clone(), time_frame));
        let charts = series.into_iter();
        charts
            .filter_map(|series| Drawn::of(&self.needs, &self.registry, series))
            .collect()
    }

    /// Brings every chart up to this moment. One also changes without a new bar: when its time
    /// frame goes on without one, and when a session begins.
    pub(super) fn follow_all(&mut self) {
        // All contracts of an instrument have the same one, and the calendar is long.
        let mut known = HashMap::new();
        for (key, charts) in &mut self.drawn {
            let of: (InstrumentId, _) = match key {
                SeriesKey::Instrument(own) => (*own, false),
                SeriesKey::Contract(contract) => (contract.underlying().into(), true),
            };
            let opens = known.entry(of);
            let opens = *opens.or_insert_with(|| chart::opens(&self.registry, key, self.now));
            for drawn in charts {
                let series = &drawn.chart.series;
                let (bars, current) = (self.bars.bars(series), self.bars.current(series));
                drawn.follow(bars, &[], current, opens);
            }
        }
    }

    /// Notes each bar that has just closed, those of all strikes as one. When a later bucket has
    /// ended without a bar, the older one is no longer the bar to judge (11 §4).
    fn say_closed(&mut self, closed: &[(BarSeries, Vec<Bar>)]) {
        let before = self.closed.len();
        for (series, bars) in closed {
            let Some(bar) = bars.last().filter(|_| self.bars.current(series)) else {
                continue;
            };
            let of = match &series.key {
                SeriesKey::Instrument(instrument) => BarOf::Instrument(*instrument),
                SeriesKey::Contract(contract) => BarOf::StrikesOf(contract.underlying()),
            };
            let (time_frame, ts) = (series.time_frame, bar.ts);
            let is_it = |it: &BarClosed| (it.of, it.time_frame, it.ts) == (of, time_frame, ts);
            if self.closed.iter().any(is_it) {
                continue;
            }
            // A bar that has closed is one of a series that is followed.
            if let Some(close) = self.bars.ends(series, ts) {
                self.closed.push(BarClosed {
                    of,
                    time_frame,
                    ts,
                    close,
                });
            }
        }
        // The bar book gives them in no order, and every run has to say the same (REQ-A-012).
        let place = |it: &BarClosed| (format!("{:?}", it.of), it.time_frame);
        if let Some(new) = self.closed.get_mut(before..) {
            new.sort_by_cached_key(place);
        }
    }

    /// At each new session the bars that are older than their retention go (11 §4), and the chain
    /// of its date is watched (11 §3). While the calendar does not know the session, nothing is
    /// deleted.
    ///
    /// The contracts of the session before stay subscribed. One with exposure or a working order
    /// has to (11 §3), and this thread does not know which those are.
    fn tidy(&mut self, now: TsNs) -> Vec<Write> {
        let mut writes = Vec::new();
        let mut begun = Vec::new();
        for &instrument in &self.feed.capabilities().instruments {
            let runs = |ends: &TsNs| now.0 < ends.0;
            if self.session_ends.get(&instrument).is_some_and(runs) {
                continue;
            }
            let Ok(session) = self.registry.session(instrument, now) else {
                continue;
            };
            let ends = session.regular.close;
            let mut unsaid = self.session_ends.insert(instrument, ends).is_none();
            begun.extend(UnderlyingId::try_from(instrument));
            let options = UnderlyingId::try_from(instrument).ok().map(|underlying| {
                let oldest = self.retention.options(&self.registry, underlying, now);
                (Kept::OptionsOf(underlying), oldest)
            });
            let own = TIME_FRAMES.map(|time_frame| {
                let retention = &self.retention;
                let oldest =
                    retention.underlying(&self.registry, instrument, time_frame, now, None);
                (Kept::BarsOf(instrument, time_frame), oldest)
            });
            for (kept, oldest) in options.into_iter().chain(own) {
                match oldest {
                    Ok(oldest) => writes.push(Write::Forget(kept, oldest)),
                    // The calendar knows the session, so it only begins too late for the retention.
                    Err(refusal @ Refusal::CalendarUnknown { .. }) => {
                        if std::mem::take(&mut unsaid) {
                            tracing::info!("not all old bars of {instrument} go: {refusal}");
                        }
                    }
                    Err(refusal) => tracing::warn!("no old bars of {instrument} go: {refusal}"),
                }
            }
        }
        for underlying in begun {
            self.watch(underlying, now);
        }
        writes
    }

    /// Subscribes the contracts of the session date that the newest list names and that are not
    /// there yet.
    fn watch(&mut self, underlying: UnderlyingId, now: TsNs) {
        let Ok(session) = self.registry.session(underlying.into(), now) else {
            return;
        };
        let is_new =
            |contract: &&ContractId| contract.expiry() == session.date && !self.watches(contract);
        let new = self.listed(underlying).filter(is_new).cloned();
        for contract in new.collect::<Vec<_>>() {
            let key = SeriesKey::Contract(contract);
            for time_frame in OF_OPTIONS {
                let series = self.series(key.clone(), time_frame);
                self.bars.follow(series, &[], now);
            }
            let charts = self.charts_of(&key);
            self.drawn.insert(key.clone(), charts);
            refused(self.feed.subscribe(&[key]));
        }
    }

    fn draw(&mut self, series: &BarSeries, changed: &[Bar]) {
        let mut charts = self.drawn.get_mut(&series.key).into_iter().flatten();
        if let Some(drawn) = charts.find(|it| it.chart.series == *series) {
            let opens = opens(&self.registry, &series.key, self.now);
            let (bars, current) = (self.bars.bars(series), self.bars.current(series));
            drawn.follow(bars, changed, current, opens);
        }
    }

    /// The instrument and its contracts.
    fn subscribe_again(&mut self, instrument: InstrumentId) {
        let of_it = |key: &&SeriesKey| match key {
            SeriesKey::Instrument(own) => *own == instrument,
            SeriesKey::Contract(contract) => instrument == contract.underlying().into(),
        };
        let keys: Vec<_> = self.drawn.keys().filter(of_it).cloned().collect();
        self.feed.unsubscribe(&keys);
        refused(self.feed.subscribe(&keys));
    }

    fn say(&mut self, change: FeedQualityChanged) {
        let (instrument, provider, to) = (change.instrument, change.provider, change.to);
        let from = change.from;
        let from = from.map_or_else(String::new, |from| format!(" from {from:?}"));
        let text = format!("the feed {provider} of {instrument} went{from} to {to:?}");
        match to {
            FeedQuality::Down => tracing::error!("{text}"),
            FeedQuality::Stale => tracing::warn!("{text}"),
            FeedQuality::Warming | FeedQuality::Live | FeedQuality::Recovering => {
                tracing::info!("{text}");
            }
        }
        self.changes.push(change);
    }
}

/// The feed goes on without it, and the state of the instrument shows what is missing.
fn refused(asked: Result<(), FeedError>) {
    if let Err(error) = asked {
        tracing::warn!("the market feed refused a request: {error}");
    }
}

//! What the market thread does with a message, and with time that goes by without one (04 §4).
//!
//! The books of `market` give only records. What they ask for is done here: a feed that has fallen
//! silent is subscribed anew, and each change of its state is said (T-FSM-085 to T-FSM-090). The
//! record of such a change comes with M1-42, its alert with M1-55.

#[cfg(test)]
pub(super) mod tests;

use super::Limits;
use super::store::Write;
use adapters::feed::{FeedError, MarketFeed};
use intellect_core::contract::ContractId;
use intellect_core::enums::FeedQuality;
use intellect_core::market_types::{
    Bar, BarSeries, FeedEvent, FeedMessage, FeedQualityChanged, Indicator, PriceBasis, SeriesKey,
};
use intellect_core::num::Reading;
use intellect_core::rule::TimeFrame;
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::time::TsNs;
use market::bars::{BarBook, Retention};
use market::indicators::{Indicators, MoxyState};
use market::quotes::QuoteBook;
use market::registry::Registry;
use std::collections::HashMap;
use std::sync::Arc;
use storage::market_db::Kept;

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
    /// The contracts that are subscribed, each with its lines of two minutes.
    contracts: HashMap<ContractId, Indicators>,
    /// The time up to which it has taken everything in.
    pub(super) now: TsNs,
    /// When the session ends for which the old bars of an instrument are deleted already.
    session_ends: HashMap<InstrumentId, TsNs>,
}

impl Books {
    /// Subscribes what the feed declares.
    pub(super) fn new(
        feed: Box<dyn MarketFeed>,
        registry: Arc<Registry>,
        limits: Limits,
        now: TsNs,
    ) -> Self {
        let provider = feed.capabilities().provider;
        // The catalogue of the conditions ships with M1-21, and with it the bars that they need.
        let retention = Retention::new(&[], limits.option_bar_sessions);
        let mut books = Self {
            quotes: QuoteBook::new(provider),
            bars: BarBook::new(provider, Arc::clone(&registry), retention.clone()),
            registry,
            feed,
            retention,
            limits,
            contracts: HashMap::new(),
            now,
            session_ends: HashMap::new(),
        };
        for instrument in books.feed.capabilities().instruments.clone() {
            say(books.quotes.subscribe(instrument, now));
            let key = SeriesKey::Instrument(instrument);
            for time_frame in TIME_FRAMES {
                let series = books.series(key.clone(), time_frame);
                books.bars.follow(series, &[], now);
            }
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
            say(Some(change));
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
        self.contracts.contains_key(contract)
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
        let lines = self.contracts.get(contract)?.lines();
        let mut lines = lines.iter().map(|line| line.values.as_slice());
        let newest = |line: Option<&[Option<Reading>]>| line?.first().copied().flatten();
        let (momentum, signal) = (newest(lines.next())?, newest(lines.next())?);
        let [Some(histogram), Some(before), ..] = lines.next()? else {
            return None;
        };
        Some(MoxyState::of(momentum, signal, *histogram, *before))
    }

    /// At each new session the bars that are older than their retention go (11 §4). While the
    /// calendar does not know the session, nothing is deleted.
    fn tidy(&mut self, now: TsNs) -> Vec<Write> {
        let mut writes = Vec::new();
        for &instrument in &self.feed.capabilities().instruments {
            let runs = |ends: &TsNs| now.0 < ends.0;
            if self.session_ends.get(&instrument).is_some_and(runs) {
                continue;
            }
            let Ok(session) = self.registry.session(instrument, now) else {
                continue;
            };
            self.session_ends.insert(instrument, session.regular.close);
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
                    Err(refusal) => tracing::warn!("no old bars of {instrument} go: {refusal}"),
                }
            }
        }
        writes
    }

    /// Subscribes the contracts of today that the newest list names and that are not there yet.
    fn watch(&mut self, underlying: UnderlyingId, now: TsNs) {
        let Ok(session) = self.registry.session(underlying.into(), now) else {
            return;
        };
        let is_new = |contract: &&ContractId| {
            contract.expiry() == session.date && !self.contracts.contains_key(contract)
        };
        let new = self.listed(underlying).filter(is_new).cloned();
        for contract in new.collect::<Vec<_>>() {
            let moxy = [
                Indicator::MoxyMomentum,
                Indicator::MoxySignal,
                Indicator::MoxyHistogram,
            ];
            let (registry, instrument) = (Arc::clone(&self.registry), underlying.into());
            // The state compares the newest value with the one before.
            match Indicators::new(registry, instrument, TimeFrame::Min2, &moxy, 2) {
                Ok(lines) => self.contracts.insert(contract.clone(), lines),
                Err(error) => {
                    tracing::error!("no Moxy of {contract}: {error}");
                    continue;
                }
            };
            let key = SeriesKey::Contract(contract);
            for time_frame in OF_OPTIONS {
                let series = self.series(key.clone(), time_frame);
                self.bars.follow(series, &[], now);
            }
            refused(self.feed.subscribe(&[key]));
        }
    }

    fn draw(&mut self, series: &BarSeries, changed: &[Bar]) {
        if let SeriesKey::Contract(contract) = &series.key
            && series.time_frame == TimeFrame::Min2
            && let Some(lines) = self.contracts.get_mut(contract)
        {
            for indicator in lines.follow(self.bars.bars(series), changed) {
                tracing::error!("{indicator:?} of {contract} does not fit its number");
            }
        }
    }

    /// The instrument and its contracts.
    fn subscribe_again(&mut self, instrument: InstrumentId) {
        let contracts = self.contracts.keys();
        let of_it = contracts.filter(|contract| instrument == contract.underlying().into());
        let mut keys = vec![SeriesKey::Instrument(instrument)];
        keys.extend(of_it.cloned().map(SeriesKey::Contract));
        self.feed.unsubscribe(&keys);
        refused(self.feed.subscribe(&keys));
    }
}

/// The feed goes on without it, and the state of the instrument shows what is missing.
fn refused(asked: Result<(), FeedError>) {
    if let Err(error) = asked {
        tracing::warn!("the market feed refused a request: {error}");
    }
}

fn say(change: Option<FeedQualityChanged>) {
    let Some(FeedQualityChanged {
        instrument,
        provider,
        from,
        to,
    }) = change
    else {
        return;
    };
    let from = from.map_or_else(String::new, |from| format!(" from {from:?}"));
    let text = format!("the feed {provider} of {instrument} went{from} to {to:?}");
    match to {
        FeedQuality::Down => tracing::error!("{text}"),
        FeedQuality::Stale => tracing::warn!("{text}"),
        FeedQuality::Warming | FeedQuality::Live | FeedQuality::Recovering => {
            tracing::info!("{text}");
        }
    }
}

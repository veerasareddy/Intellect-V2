//! The newest value of each series, the state of each feed, and the one test whether a quote is
//! good enough to act on (08, Feed quality and Quote qualification; 11 §3, §3a).
//!
//! Nothing here reads a clock: `now` is the time of the caller, and all else comes with a message.
//! A time that lies after `now` counts by its distance too. A value whose receipt lies after `now`
//! was received before the clock was set back, and is forgotten.

#[cfg(test)]
mod tests;

use FeedQuality::{Down, Live, Recovering, Stale, Warming};
use intellect_core::contract::ContractId;
use intellect_core::enums::FeedQuality;
use intellect_core::market_types::{
    FeedEpoch, FeedEvent, FeedMessage, FeedQualityChanged, Greeks, LastPrice, Provider, Quote,
    QuoteSide, SeriesKey, SideChange, Timed, Unqualified,
};
use intellect_core::num::{Carried, Px, Qty, fraction};
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::time::TsNs;
use std::collections::HashMap;
use std::time::Duration;

/// How long a feed may be silent: `market.feed_stale_s` and `market.feed_down_s` (18).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeedLimits {
    pub stale_after: Duration,
    pub down_after: Duration,
}

/// What the messages have shown of the connection. Whoever judges a quote later than the market
/// thread did gets a copy of it beside the quote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Connection {
    /// The newest one that a message has named.
    epoch: Option<FeedEpoch>,
    /// `Some(false)`: it was lost in this epoch, and only a later one connects again. `None`:
    /// nobody has said yet that it was made.
    stands: Option<bool>,
    /// The latest moment of this epoch up to which the feed has shown what there is. A feed that
    /// lags has not reached the present, though its messages come now.
    confirmed: Option<TsNs>,
}

/// The newest values of one series, each with its own times (REQ-MD-014).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Values {
    /// `None` until a quote has come.
    pub quote: Option<Quote>,
    pub last: Option<Timed<LastPrice>>,
    pub greeks: Option<Timed<Greeks>>,
    pub open_interest: Option<Timed<Qty>>,
    /// Bid and ask: the provider gave the side that is held a time after its receipt, and then came
    /// another price or size with an earlier time. Nobody can tell which of the two is newer, so
    /// silence confirms neither.
    contradicted: [bool; 2],
}

/// Whether a quote is good enough to act on (08, Quote qualification). There is no other test: an
/// entry, a bar and a simulated fill all ask this one.
///
/// Each side needs evidence of its own. Its age counts from the time of the provider, or from the
/// receipt when that was earlier or there is no other. A side that is fresh never makes up for one
/// that is not. Only when neither has come for longer than `max_age` is the quote quiet, and then
/// it stays as good as it was when it came, as long as the feed shows that it lives and nothing has
/// contradicted it.
pub fn qualified(
    values: &Values,
    connection: &Connection,
    now: TsNs,
    max_age: Duration,
) -> Result<(), Unqualified> {
    let quote = values.quote.as_ref().ok_or(Unqualified::Warming)?;
    let sides = both_sides(quote, connection.epoch)?;
    let sized = |side: &Timed<QuoteSide>| side.value.size.is_some_and(|size| size.get() > 0);
    if !sides.iter().all(sized) {
        return Err(Unqualified::ZeroSize);
    }
    if connection.stands != Some(true) {
        return Err(Unqualified::Unconfirmed);
    }
    let recent = |time: TsNs| distance(time, now) <= max_age;
    let [bid, ask] = &sides;
    let quiet = !recent(bid.recv_ts) && !recent(ask.recv_ts);
    let [bid_contradicted, ask_contradicted] = values.contradicted;
    for (side, contradicted, stale) in [
        (bid, bid_contradicted, Unqualified::BidStale),
        (ask, ask_contradicted, Unqualified::AskStale),
    ] {
        let old = if quiet {
            // As it was at its receipt. A time of the provider long before that shows a feed that
            // lags, and one long after it a clock that is wrong.
            let source = side.source_ts.unwrap_or(side.recv_ts);
            distance(source, side.recv_ts)
        } else {
            age(side, now)
        };
        if old > max_age || quiet && contradicted {
            return Err(stale);
        }
    }
    if quiet && !connection.confirmed.is_some_and(recent) {
        return Err(Unqualified::Unconfirmed);
    }
    Ok(())
}

/// Bid and ask, when both stand in this epoch and do not cross. A price that is not above zero is
/// an offer of nobody.
fn both_sides(
    quote: &Quote,
    epoch: Option<FeedEpoch>,
) -> Result<[Timed<QuoteSide>; 2], Unqualified> {
    let offered = |side: Option<Timed<QuoteSide>>| {
        side.filter(|side| above_zero(side.value.price))
            .ok_or(Unqualified::SideMissing)
    };
    let sides @ [bid, ask] = [offered(quote.bid)?, offered(quote.ask)?];
    if sides.iter().any(|side| Some(side.epoch) != epoch) {
        return Err(Unqualified::EpochChanged);
    }
    if bid.value.price > ask.value.price {
        return Err(Unqualified::Crossed);
    }
    Ok(sides)
}

fn above_zero(price: Px) -> bool {
    price.micros() > 0
}

/// Half of bid plus ask, whatever their age. `None`: one of the two is not offered, or they cross.
/// Whether it is good enough to act on is for [`qualified`] to say.
pub fn mid(quote: &Quote) -> Option<Px> {
    let [bid, ask] = [quote.bid?, quote.ask?].map(|side| side.value.price);
    if !above_zero(bid) || bid > ask {
        return None;
    }
    let [bid, ask] = [bid, ask].map(|price| Carried::from(price).trillionths());
    let mid = fraction(bid + ask, 2).ok()?.read().ok()?;
    Some(Px::from_micros(mid.millionths()))
}

/// The mid, when the quote is good enough to act on at this moment.
pub(crate) fn good_mid(
    values: &Values,
    connection: &Connection,
    now: TsNs,
    max_age: Duration,
) -> Option<Px> {
    qualified(values, connection, now, max_age).ok()?;
    mid(&values.quote?)
}

/// How old a value is at this moment, by the time of the provider or by its receipt when that was
/// earlier or there is no other.
pub fn age<T>(value: &Timed<T>, now: TsNs) -> Duration {
    distance(reached(value.source_ts, value.recv_ts), now)
}

/// The moment that a value stands for. A provider's time after the receipt makes nothing younger.
pub(crate) fn reached(source_ts: Option<TsNs>, recv_ts: TsNs) -> TsNs {
    source_ts.map_or(recv_ts, |source| TsNs(source.0.min(recv_ts.0)))
}

fn distance(a: TsNs, b: TsNs) -> Duration {
    Duration::from_nanos(a.0.abs_diff(b.0))
}

/// The one of two times that lies nearer to the present.
fn nearer(a: TsNs, b: TsNs, now: TsNs) -> TsNs {
    if distance(a, now) <= distance(b, now) {
        a
    } else {
        b
    }
}

fn drop_later<T>(held: &mut Option<Timed<T>>, now: TsNs) {
    held.take_if(|it| it.recv_ts.0 > now.0);
}

/// A time in which the feed of an instrument was LIVE without a break. No two are equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stretch {
    pub epoch: FeedEpoch,
    number: u64,
}

/// The feed of one instrument: of its own value, of its contracts, and of the signs of life of the
/// connection (REQ-MD-002).
#[derive(Debug)]
struct Feed {
    instrument: InstrumentId,
    quality: FeedQuality,
    /// When its data came for the last time, and at first when it was subscribed.
    heard: TsNs,
    /// The valid updates in a row since its state changed or something broke it.
    valid: u32,
    /// The one that runs. `None` while it is not LIVE, and after a break until the price of the
    /// instrument has come once more and the chain is there.
    stretch: Option<Stretch>,
}

impl Feed {
    /// What came until now says nothing about what follows.
    fn breaks(&mut self) {
        (self.valid, self.stretch) = (0, None);
    }

    fn turns(&mut self, to: FeedQuality, provider: Provider) -> FeedQualityChanged {
        self.breaks();
        let from = Some(self.quality);
        self.quality = to;
        FeedQualityChanged {
            instrument: self.instrument,
            provider,
            from,
            to,
        }
    }
}

/// All that one feed has sent of its series. The market thread owns it, and nobody else changes it
/// (06 L3):
///
/// ```compile_fail
/// use intellect_core::market_types::SeriesKey;
/// use market::quotes::QuoteBook;
///
/// fn write(book: &QuoteBook, key: &SeriesKey) {
///     book.values(key).quote = None;
/// }
/// ```
#[derive(Debug)]
pub struct QuoteBook {
    provider: Provider,
    connection: Connection,
    /// The time of the caller when it called last.
    clock: Option<TsNs>,
    values: HashMap<SeriesKey, Values>,
    listed: HashMap<UnderlyingId, (FeedEpoch, Vec<ContractId>)>,
    feeds: Vec<Feed>,
    /// How many stretches there have been.
    stretches: u64,
}

impl QuoteBook {
    pub fn new(provider: Provider) -> Self {
        Self {
            provider,
            connection: Connection::default(),
            clock: None,
            values: HashMap::new(),
            listed: HashMap::new(),
            feeds: Vec::new(),
            stretches: 0,
        }
    }

    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    /// Without a value when the feed has sent none of this series.
    pub fn values(&self, key: &SeriesKey) -> &Values {
        const NOTHING: &Values = &Values {
            quote: None,
            last: None,
            greeks: None,
            open_interest: None,
            contradicted: [false; 2],
        };
        self.values.get(key).unwrap_or(NOTHING)
    }

    /// What the provider lists of an underlying, in no order. `None` until it has said so.
    pub fn listed(&self, underlying: UnderlyingId) -> Option<&[ContractId]> {
        let (_, contracts) = self.listed.get(&underlying)?;
        Some(contracts)
    }

    fn feed(&self, instrument: InstrumentId) -> Option<&Feed> {
        self.feeds.iter().find(|feed| feed.instrument == instrument)
    }

    /// `None` when nobody has subscribed the instrument.
    pub fn quality(&self, instrument: InstrumentId) -> Option<FeedQuality> {
        self.feed(instrument).map(|feed| feed.quality)
    }

    /// The stretch in which the feed of an instrument is LIVE at this moment, as far as the
    /// messages until now show it. As long as it stays the same, no message is missing.
    pub fn live(
        &self,
        instrument: InstrumentId,
        now: TsNs,
        limits: &FeedLimits,
    ) -> Option<Stretch> {
        let feed = self.feed(instrument)?;
        let silent = distance(feed.heard, now) > limits.stale_after;
        feed.stretch.filter(|_| !silent)
    }

    /// The feed of an instrument begins. `None`: it has begun already and goes on as it is.
    pub fn subscribe(&mut self, instrument: InstrumentId, now: TsNs) -> Option<FeedQualityChanged> {
        if self.quality(instrument).is_some() {
            return None;
        }
        self.feeds.push(Feed {
            instrument,
            quality: Warming,
            heard: now,
            valid: 0,
            stretch: None,
        });
        Some(FeedQualityChanged {
            instrument,
            provider: self.provider,
            from: None,
            to: Warming,
        })
    }

    /// Time goes on without a message: a feed that is silent for too long is STALE, then DOWN.
    /// REQ-MD-002 names no state, so this holds for a feed that never sent anything too.
    pub fn advance(&mut self, now: TsNs, limits: &FeedLimits) -> Vec<FeedQualityChanged> {
        // A clock that was set back comes to the old times once more, and what came then would look
        // new. Nobody can tell its age any more.
        if self.clock.is_some_and(|before| now.0 < before.0) {
            self.connection.confirmed = None;
            self.forget_after(now);
        }
        self.clock = Some(now);
        let mut changes = Vec::new();
        for feed in &mut self.feeds {
            let silence = distance(feed.heard, now);
            if silence > limits.stale_after && !matches!(feed.quality, Stale | Down) {
                changes.push(feed.turns(Stale, self.provider));
            }
            if silence > limits.down_after && feed.quality == Stale {
                changes.push(feed.turns(Down, self.provider));
            }
        }
        changes
    }

    /// What was received after `now`. From here on something is missing.
    fn forget_after(&mut self, now: TsNs) {
        self.feeds.iter_mut().for_each(Feed::breaks);
        for values in self.values.values_mut() {
            if let Some(Quote { bid, ask }) = &mut values.quote {
                drop_later(bid, now);
                drop_later(ask, now);
            }
            drop_later(&mut values.last, now);
            drop_later(&mut values.greeks, now);
            drop_later(&mut values.open_interest, now);
        }
    }

    /// Takes a message in, after the silence before it is judged.
    pub fn apply(
        &mut self,
        message: &FeedMessage,
        now: TsNs,
        limits: &FeedLimits,
    ) -> Vec<FeedQualityChanged> {
        let mut changes = self.advance(now, limits);
        self.connect(message);
        let mut shown = self.store(message);
        // It was on its way while the clock was set back. What it replaced is outdated even so.
        if message.recv_ts.0 > now.0 {
            self.forget_after(now);
            shown = None;
        }
        // The whole state that follows a gap brings values that came long ago. They are no news.
        let news = distance(message.recv_ts, now) <= limits.stale_after;
        let connection = &mut self.connection;
        let lives = connection.stands == Some(true) && connection.epoch == Some(message.epoch);
        let shown = shown.filter(|_| lives && news);
        if let Some(shown) = shown {
            let held = connection.confirmed.unwrap_or(shown);
            connection.confirmed = Some(nearer(shown, held, now));
        }
        for feed in &mut self.feeds {
            let own = of(&message.event).is_none_or(|it| it == feed.instrument);
            let data = shown.is_some() && own;
            if data {
                feed.heard = nearer(message.recv_ts, feed.heard, now);
            }
            let valid = gives_price(message, feed.instrument, &self.values).filter(|_| data);
            match (feed.quality, valid) {
                (Stale | Down, _) if data => {
                    changes.push(feed.turns(Recovering, self.provider));
                }
                (_, Some(true)) => feed.valid = feed.valid.saturating_add(1),
                (_, Some(false)) => feed.valid = 0,
                (_, None) => {}
            }
            let needed = match feed.quality {
                Warming => 1,
                Recovering => 3,
                // After a break it stays LIVE, and a new stretch needs what a first one needs.
                Live if feed.stretch.is_none() => 1,
                Live | Stale | Down => continue,
            };
            // The VIX has no chain.
            let chain = UnderlyingId::try_from(feed.instrument);
            let chain = chain.is_ok_and(|it| self.listed.contains_key(&it))
                || feed.instrument == InstrumentId::Vix;
            if let Some(epoch) = self.connection.epoch
                && feed.valid >= needed
                && chain
            {
                if feed.quality != Live {
                    changes.push(feed.turns(Live, self.provider));
                }
                self.stretches = self.stretches.saturating_add(1);
                let number = self.stretches;
                feed.stretch = Some(Stretch { epoch, number });
            }
        }
        changes
    }

    /// What a message says of the connection and of the listed contracts.
    fn connect(&mut self, message: &FeedMessage) {
        let newest = self.connection.epoch.max(Some(message.epoch));
        // Nothing that was shown before a new epoch or a gap speaks for what follows it.
        if self.connection.epoch != newest || message.event == FeedEvent::Gap {
            self.connection = Connection {
                epoch: newest,
                ..Connection::default()
            };
            self.feeds.iter_mut().for_each(Feed::breaks);
        }
        let current = newest == Some(message.epoch);
        match &message.event {
            FeedEvent::Connected if current => {
                self.connection.stands.get_or_insert(true);
            }
            FeedEvent::Disconnected if current => {
                self.connection.stands = Some(false);
                self.feeds.iter_mut().for_each(Feed::breaks);
            }
            FeedEvent::Gap => {
                self.values.clear();
                self.listed.clear();
            }
            FeedEvent::Chain {
                underlying,
                contracts,
            } => {
                let held = self.listed.get(underlying);
                if held.is_none_or(|(epoch, _)| *epoch <= message.epoch) {
                    let list = (message.epoch, contracts.clone());
                    self.listed.insert(*underlying, list);
                }
            }
            _ => {}
        }
    }

    /// Keeps the values of a message. Gives the moment up to which it shows the market, and `None`
    /// when it brings neither a value nor a sign of life.
    fn store(&mut self, message: &FeedMessage) -> Option<TsNs> {
        let source_ts = match &message.event {
            FeedEvent::Alive => None,
            FeedEvent::Quote { key, bid, ask } => {
                self.change(key, |values| {
                    let quote = values.quote.get_or_insert_default();
                    let [bid_contradicted, ask_contradicted] = &mut values.contradicted;
                    keep_side(&mut quote.bid, bid_contradicted, bid, message);
                    keep_side(&mut quote.ask, ask_contradicted, ask, message);
                });
                let times = [bid, ask].map(|side| match side {
                    SideChange::Now { source_ts, .. } => *source_ts,
                    SideChange::Unchanged | SideChange::Gone => None,
                });
                times.into_iter().flatten().max_by_key(|time| time.0)
            }
            FeedEvent::Last {
                key,
                last,
                source_ts,
            } => {
                self.change(key, |it| {
                    keep(&mut it.last, *last, *source_ts, message);
                });
                *source_ts
            }
            FeedEvent::Greeks {
                contract,
                greeks,
                source_ts,
            } => {
                let key = SeriesKey::Contract(contract.clone());
                self.change(&key, |it| {
                    keep(&mut it.greeks, *greeks, *source_ts, message);
                });
                *source_ts
            }
            FeedEvent::OpenInterest {
                contract,
                open_interest: count,
                source_ts,
            } => {
                let key = SeriesKey::Contract(contract.clone());
                self.change(&key, |it| {
                    keep(&mut it.open_interest, *count, *source_ts, message);
                });
                *source_ts
            }
            FeedEvent::Connected
            | FeedEvent::Disconnected
            | FeedEvent::Gap
            | FeedEvent::Chain { .. }
            | FeedEvent::Bars { .. }
            | FeedEvent::HistoryFailed { .. } => return None,
        };
        Some(reached(source_ts, message.recv_ts))
    }

    /// The key is copied only for the first value of a series.
    fn change(&mut self, key: &SeriesKey, change: impl FnOnce(&mut Values)) {
        if let Some(values) = self.values.get_mut(key) {
            return change(values);
        }
        change(self.values.entry(key.clone()).or_default());
    }
}

/// The instrument that a value belongs to: its own, or that of one of its contracts. `None`: the
/// message is of no single one.
fn of(event: &FeedEvent) -> Option<InstrumentId> {
    match event {
        FeedEvent::Quote { key, .. } | FeedEvent::Last { key, .. } => Some(instrument(key)),
        FeedEvent::Greeks { contract, .. } | FeedEvent::OpenInterest { contract, .. } => {
            Some(contract.underlying().into())
        }
        _ => None,
    }
}

/// The instrument whose feed brings a series.
pub(crate) fn instrument(key: &SeriesKey) -> InstrumentId {
    match key {
        SeriesKey::Contract(contract) => contract.underlying().into(),
        SeriesKey::Instrument(instrument) => *instrument,
    }
}

/// Whether a message gives an instrument a valid price. `None`: it does not change its price.
fn gives_price(
    message: &FeedMessage,
    instrument: InstrumentId,
    values: &HashMap<SeriesKey, Values>,
) -> Option<bool> {
    let own = |key: &SeriesKey| *key == SeriesKey::Instrument(instrument);
    match &message.event {
        FeedEvent::Last { key, last, .. } if own(key) => Some(above_zero(last.price)),
        FeedEvent::Quote {
            bid: SideChange::Unchanged,
            ask: SideChange::Unchanged,
            ..
        } => None,
        FeedEvent::Quote { key, .. } if own(key) => {
            let quote = values.get(key)?.quote.as_ref()?;
            Some(both_sides(quote, Some(message.epoch)).is_ok())
        }
        _ => None,
    }
}

fn keep_side(
    held: &mut Option<Timed<QuoteSide>>,
    contradicted: &mut bool,
    change: &SideChange,
    message: &FeedMessage,
) {
    match change {
        SideChange::Unchanged => {}
        SideChange::Gone if held.is_some_and(|held| held.epoch > message.epoch) => {}
        SideChange::Gone => *held = None,
        SideChange::Now { side, source_ts } => {
            let kept = keep(held, *side, *source_ts, message);
            let contradicts = held.is_some_and(|held| {
                let ahead = held.source_ts.is_some_and(|it| it.0 > held.recv_ts.0);
                ahead && held.epoch == message.epoch && held.value != *side
            });
            *contradicted = !kept && (*contradicted || contradicts);
        }
    }
}

/// Keeps a value, unless the one that is held is newer: of a later epoch, or of a later time of the
/// provider in the same one. A time that lies ahead of its receipt would shut out all that follows,
/// so the receipt counts then. Says whether it was kept.
fn keep<T>(
    held: &mut Option<Timed<T>>,
    value: T,
    source_ts: Option<TsNs>,
    message: &FeedMessage,
) -> bool {
    let newer = held.as_ref().is_some_and(|held| {
        let times = source_ts.zip(held.source_ts);
        let reached = reached(held.source_ts, held.recv_ts);
        let before = times.is_some_and(|(time, _)| time.0 < reached.0);
        held.epoch > message.epoch || held.epoch == message.epoch && before
    });
    if !newer {
        *held = Some(Timed {
            value,
            source_ts,
            recv_ts: message.recv_ts,
            epoch: message.epoch,
            seq: message.seq,
        });
    }
    !newer
}

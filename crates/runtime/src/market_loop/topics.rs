//! What the market thread shows of its books: the quotes, the chain and the topics (19 §2, §5).
//!
//! A topic holds what its last message showed. So a delta has what changed since then and nothing
//! else, and a subscriber that fell behind gets a new snapshot while the books go on.

#[cfg(test)]
mod tests;

use super::books::Books;
use super::chart::Chart;
use crate::engine::{SubscriberId, Subscription};
use crate::publisher::Publisher;
use api::envelope::Refusal;
use api::ops::market::{contract, instrument, underlying};
use api::ops::transport::Topic;
use api::types::market as page;
use api::types::market::{
    ChainOption, ChainStrike, ChartBars, InstrumentQuote, Momentum, OptionChain, PlayerState,
};
use api::types::text::{Text, Word};
use intellect_core::contract::{ContractId, ExpiryDate, Right};
use intellect_core::enums::FeedQuality;
use intellect_core::market_types::{Greeks, LastPrice, Quote, SeriesKey, Timed};
use intellect_core::num::{Pct, Px, Reading};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::time::TsNs;
use market::indicators::MoxyState;
use market::intelligence::{at_the_money, change, implied};
use market::quotes::{age, mid};
use market::registry::Registry;
use serde::Serialize;
use std::collections::BTreeSet;
use std::collections::btree_map::{BTreeMap, Entry};
use std::sync::Arc;

/// An instrument without a feed is down.
pub(super) fn quality(books: Option<&Books>, instrument: InstrumentId) -> FeedQuality {
    let quality = books.and_then(|books| books.quotes.quality(instrument));
    quality.unwrap_or(FeedQuality::Down)
}

pub(super) fn expiries(books: Option<&Books>, underlying: UnderlyingId) -> BTreeSet<ExpiryDate> {
    let contracts = books.into_iter().flat_map(|books| books.listed(underlying));
    contracts.map(ContractId::expiry).collect()
}

/// How old a value is, in whole milliseconds, only to be shown.
fn age_ms<T>(value: &Timed<T>, now: TsNs) -> u64 {
    u64::try_from(age(value, now).as_millis()).unwrap_or(u64::MAX)
}

/// Of the last price of an instrument. An index has no other.
pub(super) fn age_of_last(books: Option<&Books>, of: InstrumentId, now: TsNs) -> Option<u64> {
    let last = books?.quotes.values(&SeriesKey::Instrument(of)).last;
    last.map(|last| age_ms(&last, now))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct QuoteShown {
    instrument: InstrumentId,
    quality: FeedQuality,
    last: Option<Timed<LastPrice>>,
    change: Option<(Px, Pct)>,
    implied: Option<Px>,
}

impl QuoteShown {
    pub(super) fn of(books: Option<&Books>, instrument: InstrumentId) -> Self {
        let key = SeriesKey::Instrument(instrument);
        let last = books.and_then(|books| Some((books, books.quotes.values(&key).last?)));
        let change = last.and_then(|(books, last)| {
            let days = books.series(key, TimeFrame::Day1);
            change(&books.registry, instrument, &last, books.bars.bars(&days))
        });
        Self {
            instrument,
            quality: quality(books, instrument),
            last: last.map(|(_, last)| last),
            change,
            implied: last.and_then(|(books, last)| by_options(books, instrument, &last)),
        }
    }

    pub(super) fn message(&self, now: TsNs) -> InstrumentQuote {
        InstrumentQuote {
            symbol: Text(self.instrument),
            last: self.last.map(|last| Text(last.value.price)),
            change: self.change.map(|(change, _)| Text(change)),
            change_pct: self.change.map(|(_, share)| Text(share)),
            quality: Word(self.quality),
            age_ms: self.last.map(|last| age_ms(&last, now)),
            implied: self.implied.map(Text),
        }
    }
}

/// What the pair at the money of the nearest expiry gives for the instrument (11 §3).
fn by_options(books: &Books, instrument: InstrumentId, last: &Timed<LastPrice>) -> Option<Px> {
    let underlying = UnderlyingId::try_from(instrument).ok()?;
    let expiry = *expiries(Some(books), underlying).first()?;
    let nearest: Vec<_> = books
        .listed(underlying)
        .filter(|it| it.expiry() == expiry)
        .collect();
    let strikes = nearest.iter().map(|it| it.strike());
    let strike = at_the_money(strikes, last.value.price)?;
    let values = |right| {
        let mut nearest = nearest.iter();
        let contract = nearest.find(|it| (it.strike(), it.right()) == (strike, right))?;
        let key = SeriesKey::Contract(ContractId::clone(contract));
        Some(books.quotes.values(&key))
    };
    let pair = [values(Right::Call)?, values(Right::Put)?];
    let (connection, max_age) = (books.quotes.connection(), books.limits.bars.quote_max_age);
    implied(strike, pair, connection, last, books.now, max_age)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ChainShown {
    underlying: UnderlyingId,
    expiry: ExpiryDate,
    quality: FeedQuality,
    spot: Option<Px>,
    at_the_money: Option<Px>,
    /// The call and the put of each strike.
    strikes: BTreeMap<Px, [Option<OptionShown>; 2]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct OptionShown {
    contract: ContractId,
    quote: Option<Quote>,
    greeks: Option<Timed<Greeks>>,
    /// Whether the momentum of its Moxy is above the signal.
    bull: Option<bool>,
}

impl ChainShown {
    /// Refuses an expiry that the list of the provider does not have. While nobody knows that list,
    /// nothing is refused.
    pub(super) fn asked(
        books: Option<&Books>,
        underlying: UnderlyingId,
        expiry: ExpiryDate,
    ) -> Result<Self, Refusal> {
        let has_list = books.is_some_and(|books| books.has_list(underlying));
        if has_list && !expiries(books, underlying).contains(&expiry) {
            return Err(Refusal::unknown_id("expiry", expiry.to_string()));
        }
        Ok(Self::of(books, underlying, expiry))
    }

    /// A chain without a listed option is down and has no values, whatever its underlying does.
    fn of(books: Option<&Books>, underlying: UnderlyingId, expiry: ExpiryDate) -> Self {
        let is_listed = expiries(books, underlying).contains(&expiry);
        let Some(books) = books.filter(|_| is_listed) else {
            return Self {
                underlying,
                expiry,
                quality: FeedQuality::Down,
                spot: None,
                at_the_money: None,
                strikes: BTreeMap::new(),
            };
        };
        let mut strikes = BTreeMap::<_, [Option<OptionShown>; 2]>::new();
        for contract in books.listed(underlying).filter(|it| it.expiry() == expiry) {
            let key = SeriesKey::Contract(contract.clone());
            let values = books.quotes.values(&key);
            let [call, put] = strikes.entry(contract.strike()).or_default();
            let side = match contract.right() {
                Right::Call => call,
                Right::Put => put,
            };
            *side = Some(OptionShown {
                contract: contract.clone(),
                quote: values.quote,
                greeks: values.greeks,
                bull: books.newest_moxy(contract).map(|state| state.bull),
            });
        }
        let instrument = InstrumentId::from(underlying);
        let last = books.quotes.values(&SeriesKey::Instrument(instrument)).last;
        let spot = last.map(|last| last.value.price);
        Self {
            underlying,
            expiry,
            quality: quality(Some(books), instrument),
            spot,
            at_the_money: spot.and_then(|spot| at_the_money(strikes.keys().copied(), spot)),
            strikes,
        }
    }

    pub(super) fn message(&self, now: TsNs) -> OptionChain {
        self.with(self.strikes.iter(), now)
    }

    /// The strikes that `before` showed otherwise. One that has left has neither side.
    fn message_since(&self, before: &Self, now: TsNs) -> OptionChain {
        const LEFT: &[Option<OptionShown>; 2] = &[None, None];
        let new = self.strikes.iter();
        let new = new.filter(|(strike, sides)| before.strikes.get(strike) != Some(sides));
        let left = before.strikes.keys();
        let left = left.filter(|strike| !self.strikes.contains_key(strike));
        let changed: BTreeMap<_, _> = new.chain(left.map(|strike| (strike, LEFT))).collect();
        self.with(changed, now)
    }

    fn with<'a>(
        &self,
        strikes: impl IntoIterator<Item = (&'a Px, &'a [Option<OptionShown>; 2])>,
        now: TsNs,
    ) -> OptionChain {
        let greeks = self.strikes.values().flatten().flatten();
        let greeks = greeks.filter_map(|option| option.greeks);
        let strikes = strikes
            .into_iter()
            .map(|(strike, [call, put])| ChainStrike {
                strike: Text(*strike),
                call: call.as_ref().map(|option| option.message(now)),
                put: put.as_ref().map(|option| option.message(now)),
            });
        OptionChain {
            symbol: Text(self.underlying.into()),
            expiry: Text(self.expiry),
            spot: self.spot.map(Text),
            atm_strike: self.at_the_money.map(Text),
            quality: Word(self.quality),
            greeks_age_ms: greeks.map(|greeks| age_ms(&greeks, now)).max(),
            strikes: strikes.collect(),
        }
    }
}

impl OptionShown {
    fn message(&self, now: TsNs) -> ChainOption {
        let (bid, ask) = self.quote.map_or((None, None), |it| (it.bid, it.ask));
        let greek = |of: fn(Greeks) -> Option<Reading>| of(self.greeks?.value).map(Text);
        ChainOption {
            contract_id: Text(self.contract.clone()),
            bid: bid.map(|side| Text(side.value.price)),
            ask: ask.map(|side| Text(side.value.price)),
            mid: self.quote.as_ref().and_then(mid).map(Text),
            delta: greek(|it| it.delta),
            gamma: greek(|it| it.gamma),
            theta: greek(|it| it.theta),
            vega: greek(|it| it.vega),
            iv: greek(|it| it.iv),
            // A quote is as old as its older side.
            age_ms: [bid, ask].iter().flatten().map(|it| age_ms(it, now)).max(),
            moxy: self.bull.map(momentum),
        }
    }
}

fn momentum(bull: bool) -> Momentum {
    if bull { Momentum::Bull } else { Momentum::Bear }
}

pub(super) fn state_words(state: MoxyState) -> page::MoxyState {
    use page::{Acceleration, ZeroLine};
    page::MoxyState {
        momentum: momentum(state.bull),
        acceleration: if state.up {
            Acceleration::Up
        } else {
            Acceleration::Down
        },
        zero_line: if state.above_zero {
            ZeroLine::Above
        } else {
            ZeroLine::Below
        },
    }
}

/// What the last message of a topic showed.
enum Shown {
    Quote(QuoteShown),
    Chain(ChainShown),
    Chart(Chart),
    Player(PlayerState),
}

#[derive(Serialize)]
#[serde(untagged)]
enum Message {
    Quote(InstrumentQuote),
    Chain(OptionChain),
    Chart(Box<ChartBars>),
    Player(PlayerState),
}

impl Shown {
    /// Refuses what the query of the same thing refuses.
    fn of(
        topic: &Topic,
        registry: &Arc<Registry>,
        books: Option<&Books>,
        player: &PlayerState,
    ) -> Result<Self, Refusal> {
        match topic {
            // The engine asks others for these.
            Topic::System
            | Topic::Config
            | Topic::Mode
            | Topic::Safety
            | Topic::Alerts
            | Topic::Health
            | Topic::Latency
            | Topic::Studio
            | Topic::Events
            | Topic::Orders
            | Topic::Positions
            | Topic::Protection
            | Topic::Trades
            | Topic::Receipts
            | Topic::Decisions
            | Topic::Scanners
            | Topic::Risk => Err(Refusal::unknown_id("topic", topic.to_string())),
            Topic::Player => Ok(Self::Player(player.clone())),
            Topic::Quotes(symbol) => Ok(Self::Quote(QuoteShown::of(books, instrument(symbol)?))),
            Topic::Chain(symbol, expiry) => {
                ChainShown::asked(books, underlying(symbol)?, *expiry).map(Self::Chain)
            }
            Topic::Bars(of, time_frame) => {
                // The name of an instrument has no colon.
                let key = if of.contains(':') {
                    SeriesKey::Contract(contract(of)?)
                } else {
                    SeriesKey::Instrument(instrument(of)?)
                };
                Chart::of(registry, books, key, *time_frame).map(Self::Chart)
            }
        }
    }

    /// The same as the books and the player say it now, or `None` when they say nothing else.
    fn again(&self, books: Option<&Books>, player: &PlayerState) -> Option<Self> {
        match self {
            Self::Player(state) => (state != player).then(|| Self::Player(player.clone())),
            Self::Quote(quote) => {
                let new = QuoteShown::of(books, quote.instrument);
                (new != *quote).then_some(Self::Quote(new))
            }
            Self::Chain(chain) => {
                let new = ChainShown::of(books, chain.underlying, chain.expiry);
                (new != *chain).then_some(Self::Chain(new))
            }
            Self::Chart(chart) => chart.again(books).map(Self::Chart),
        }
    }

    fn message(&self, now: TsNs) -> Message {
        match self {
            Self::Quote(quote) => Message::Quote(quote.message(now)),
            Self::Chain(chain) => Message::Chain(chain.message(now)),
            Self::Chart(chart) => Message::Chart(Box::new(chart.newest())),
            Self::Player(state) => Message::Player(state.clone()),
        }
    }

    fn message_since(&self, before: &Self, now: TsNs) -> Message {
        match (self, before) {
            (Self::Chain(chain), Self::Chain(before)) => {
                Message::Chain(chain.message_since(before, now))
            }
            (Self::Chart(chart), Self::Chart(before)) => {
                Message::Chart(Box::new(chart.since(before)))
            }
            _ => self.message(now),
        }
    }

    fn has_lost_bars_of(&self, before: &Self) -> bool {
        let (Self::Chart(chart), Self::Chart(before)) = (self, before) else {
            return false;
        };
        chart.has_lost_bars_of(before)
    }
}

/// The topics that somebody has subscribed since the start, each with its own count and what it
/// showed last. While nobody listens to one, it stands still.
#[derive(Default)]
pub(super) struct Topics {
    published: BTreeMap<Topic, (Publisher, Shown)>,
    /// How many subscribers there have been.
    subscribers: u64,
    /// The session of those that are there.
    session: Option<u64>,
}

impl Topics {
    /// Those of a session that is over get nothing more (19 §1).
    pub(super) fn belong_to(&mut self, session: Option<u64>) {
        if self.session != session {
            self.session = session;
            for (publisher, _) in self.published.values_mut() {
                publisher.remove_all();
            }
        }
    }

    /// Only a topic that nobody has subscribed before can be refused. So a subscriber that fell
    /// behind comes back to its topic, whatever became of the list of the provider meanwhile.
    pub(super) fn subscribe(
        &mut self,
        topic: Topic,
        registry: &Arc<Registry>,
        books: Option<&Books>,
        player: &PlayerState,
        now: TsNs,
    ) -> Result<Subscription, Refusal> {
        let (publisher, shown) = match self.published.entry(topic) {
            Entry::Occupied(topic) => topic.into_mut(),
            Entry::Vacant(place) => {
                let shown = Shown::of(place.key(), registry, books, player)?;
                let publisher = Publisher::new(place.key().to_string());
                place.insert((publisher, shown))
            }
        };
        // Nobody looked at the books for this topic while it had no subscriber.
        if publisher.has_nobody()
            && let Some(new) = shown.again(books, player)
        {
            *shown = new;
        }
        let number = self.subscribers;
        self.subscribers += 1;
        let messages = publisher.add(number);
        publisher.snapshot(number, now, shown.message(now));
        Ok(Subscription {
            id: SubscriberId::of_market(number),
            messages,
        })
    }

    pub(super) fn unsubscribe(&mut self, number: u64) {
        for (publisher, _) in self.published.values_mut() {
            publisher.remove(number);
        }
    }

    /// `false` says that there is no such subscriber, or none any more.
    pub(super) fn resync(&mut self, number: u64, now: TsNs) -> bool {
        let mut topics = self.published.values_mut();
        topics.any(|(publisher, shown)| publisher.snapshot(number, now, shown.message(now)))
    }

    /// Says what has changed. Without books nothing is known any more.
    pub(super) fn publish(&mut self, books: Option<&Books>, player: &PlayerState, now: TsNs) {
        for topic in self.published.values_mut() {
            publish(topic, books, player, now);
        }
    }

    /// The same for the quote of one instrument.
    pub(super) fn publish_quote(&mut self, of: InstrumentId, books: &Books, now: TsNs) {
        let topic = self.published.get_mut(&Topic::Quotes(of.to_string()));
        if let Some(topic) = topic {
            // No quote says anything of the player.
            publish(topic, Some(books), &PlayerState::default(), now);
        }
    }
}

fn publish(
    (publisher, shown): &mut (Publisher, Shown),
    books: Option<&Books>,
    player: &PlayerState,
    now: TsNs,
) {
    if publisher.has_nobody() {
        return;
    }
    if let Some(new) = shown.again(books, player) {
        // A delta of a chart cannot say that bars are gone.
        if books.is_none() || new.has_lost_bars_of(shown) {
            publisher.snapshot_to_all(now, new.message(now));
        } else {
            publisher.delta(now, new.message_since(shown, now));
        }
        *shown = new;
    }
}

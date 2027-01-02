use super::*;
use intellect_core::market_types::{BarSeries, PriceBasis, QuoteSide, Unqualified};
use intellect_core::num::Reading;
use intellect_core::rule::TimeFrame;

const LIMITS: FeedLimits = FeedLimits {
    stale_after: Duration::from_secs(15),
    down_after: Duration::from_secs(60),
};
const MAX_AGE: Duration = Duration::from_secs(2);

/// A moment of the test day, in milliseconds.
fn at(ms: i64) -> TsNs {
    TsNs(1_798_000_000_000_000_000 + ms * 1_000_000)
}

fn px(text: &str) -> Px {
    text.parse().unwrap()
}

fn call() -> ContractId {
    "SPXW:SPX:20261224:6000:C".parse().unwrap()
}

fn put() -> ContractId {
    "SPXW:SPX:20261224:6000:P".parse().unwrap()
}

fn spx() -> SeriesKey {
    SeriesKey::Instrument(InstrumentId::Spx)
}

fn side(price: &str, size: Option<i64>, source_ts: Option<TsNs>) -> SideChange {
    let side = QuoteSide {
        price: px(price),
        size: size.map(Qty::new),
    };
    SideChange::Now { side, source_ts }
}

/// Ten of it, at this price, without a time of the provider.
fn now(price: &str) -> SideChange {
    side(price, Some(10), None)
}

fn quote(key: SeriesKey, bid: SideChange, ask: SideChange) -> FeedEvent {
    FeedEvent::Quote { key, bid, ask }
}

fn of_call(bid: SideChange, ask: SideChange) -> FeedEvent {
    quote(SeriesKey::Contract(call()), bid, ask)
}

fn last(instrument: InstrumentId, price: &str) -> FeedEvent {
    last_of(SeriesKey::Instrument(instrument), price)
}

fn last_of(key: SeriesKey, price: &str) -> FeedEvent {
    let last = LastPrice {
        price: px(price),
        size: None,
        day_volume: None,
    };
    let source_ts = None;
    FeedEvent::Last {
        key,
        last,
        source_ts,
    }
}

fn chain() -> FeedEvent {
    FeedEvent::Chain {
        underlying: UnderlyingId::Spx,
        contracts: vec![call(), put()],
    }
}

/// The market thread with its clock: a message is handled at the moment at which it came.
struct Hub {
    book: QuoteBook,
    epoch: u32,
}

impl Hub {
    /// Nothing has come yet.
    fn new() -> Self {
        Self {
            book: QuoteBook::new(Provider::Synthetic),
            epoch: 1,
        }
    }

    /// The connection stands since the moment 0.
    fn connected() -> Self {
        let mut hub = Self::new();
        assert!(hub.gets(0, FeedEvent::Connected).is_empty());
        hub
    }

    fn message(&self, recv: i64, event: FeedEvent) -> FeedMessage {
        FeedMessage {
            recv_ts: at(recv),
            epoch: FeedEpoch(self.epoch),
            seq: None,
            event,
        }
    }

    /// The states it goes through because of this message.
    fn gets(&mut self, ms: i64, event: FeedEvent) -> Vec<FeedQuality> {
        self.gets_late(ms, ms, event)
    }

    /// The message came at `recv` and is handled at `ms`.
    fn gets_late(&mut self, recv: i64, ms: i64, event: FeedEvent) -> Vec<FeedQuality> {
        let message = self.message(recv, event);
        states(&self.book.apply(&message, at(ms), &LIMITS))
    }

    fn waits(&mut self, ms: i64) -> Vec<FeedQuality> {
        states(&self.book.advance(at(ms), &LIMITS))
    }

    fn subscribes(&mut self, instrument: InstrumentId, ms: i64) {
        let change = self.book.subscribe(instrument, at(ms)).unwrap();
        assert_eq!((change.from, change.to), (None, Warming));
    }

    fn judged(&self, contract: ContractId, ms: i64) -> Result<(), Unqualified> {
        let values = self.book.values(&SeriesKey::Contract(contract));
        let connection = self.book.connection();
        qualified(values, connection, at(ms), MAX_AGE)
    }

    /// The quote of the call that the book holds.
    fn held(&self) -> Quote {
        self.book
            .values(&SeriesKey::Contract(call()))
            .quote
            .unwrap()
    }

    fn call_at(&self, ms: i64) -> Result<(), Unqualified> {
        self.judged(call(), ms)
    }
    /// Whether the bid of the call alone may price a rung (REQ-MD-015).
    fn bid_at(&self, ms: i64) -> Result<(), Unqualified> {
        let values = self.book.values(&SeriesKey::Contract(call()));
        qualified_bid(values, self.book.connection(), at(ms), MAX_AGE)
    }
}

fn states(changes: &[FeedQualityChanged]) -> Vec<FeedQuality> {
    // Each change starts where the one before it ended.
    for pair in changes.windows(2) {
        assert_eq!(pair[1].from, Some(pair[0].to));
    }
    changes.iter().map(|change| change.to).collect()
}

/// SPX is LIVE since the moment 0.
fn live() -> Hub {
    let mut hub = Hub::connected();
    hub.subscribes(InstrumentId::Spx, 0);
    assert!(hub.gets(0, chain()).is_empty());
    assert_eq!(hub.gets(0, last(InstrumentId::Spx, "6000")), [Live]);
    hub
}

#[test]
fn t_fsm_085_a_subscription_begins_warming() {
    let mut hub = Hub::connected();
    assert_eq!(hub.book.quality(InstrumentId::Vix), None);
    let change = hub.book.subscribe(InstrumentId::Vix, at(0));
    let expected = FeedQualityChanged {
        instrument: InstrumentId::Vix,
        provider: Provider::Synthetic,
        from: None,
        to: Warming,
    };
    assert_eq!(change, Some(expected));
    assert_eq!(hub.book.quality(InstrumentId::Vix), Some(Warming));
    // Asked for once more, it goes on as it is.
    assert_eq!(hub.gets(1, last(InstrumentId::Vix, "15")), [Live]);
    assert_eq!(hub.book.subscribe(InstrumentId::Vix, at(2)), None);
    assert_eq!(hub.book.quality(InstrumentId::Vix), Some(Live));
}

#[test]
fn t_fsm_086_the_first_valid_quote_and_the_chain_make_it_live() {
    // In either order, and not one without the other.
    let price = || last(InstrumentId::Spx, "6000");
    for (first, second) in [(price(), chain()), (chain(), price())] {
        let mut hub = Hub::connected();
        hub.subscribes(InstrumentId::Spx, 0);
        assert!(hub.gets(1, first).is_empty());
        assert_eq!(hub.gets(2, second), [Live]);
        assert_eq!(hub.book.quality(InstrumentId::Spx), Some(Live));
    }
    // The chain and the price of another instrument are none of its own.
    let mut hub = Hub::connected();
    hub.subscribes(InstrumentId::Spy, 0);
    for other in [
        chain(),
        price(),
        FeedEvent::Alive,
        of_call(now("4"), now("5")),
    ] {
        assert!(hub.gets(1, other).is_empty());
    }
    assert!(hub.gets(2, last(InstrumentId::Spy, "600")).is_empty());
    // An index has no price of zero, and a price that comes without a connection or that came long
    // ago shows nothing of the feed.
    let vix = |price| last(InstrumentId::Vix, price);
    let mut hub = Hub::new();
    hub.subscribes(InstrumentId::Vix, 0);
    assert!(hub.gets(1, vix("15")).is_empty());
    assert!(hub.gets(2, FeedEvent::Connected).is_empty());
    assert!(hub.gets_late(-20_000, 3, vix("15")).is_empty());
    assert!(hub.gets(4, vix("0")).is_empty());
    assert_eq!(hub.gets(5, vix("15")), [Live]);
}

/// SPY and QQQ have a bid and an ask of their own.
#[test]
fn t_fsm_086_a_quote_is_valid_with_both_sides_that_do_not_cross() {
    let spy = || SeriesKey::Instrument(InstrumentId::Spy);
    let mut hub = Hub::connected();
    hub.subscribes(InstrumentId::Spy, 0);
    let contracts = vec!["SPY:SPY:20261224:600:C".parse().unwrap()];
    let underlying = UnderlyingId::Spy;
    let chain = FeedEvent::Chain {
        underlying,
        contracts,
    };
    assert!(hub.gets(1, chain).is_empty());
    for (bid, ask) in [
        (SideChange::Unchanged, now("600.02")),
        (now("600.03"), SideChange::Unchanged),
        (SideChange::Gone, SideChange::Unchanged),
        (SideChange::Unchanged, SideChange::Unchanged),
    ] {
        assert!(hub.gets(2, quote(spy(), bid, ask)).is_empty());
    }
    let whole = || quote(spy(), now("600.01"), SideChange::Unchanged);
    assert_eq!(hub.gets(3, whole()), [Live]);
    // A message that names no side is a sign of life, and no update.
    let empty = || quote(spy(), SideChange::Unchanged, SideChange::Unchanged);
    assert_eq!(hub.waits(20_000), [Stale]);
    assert_eq!(hub.gets(20_001, empty()), [Recovering]);
    for event in [whole(), empty(), whole(), empty(), empty()] {
        assert!(hub.gets(20_002, event).is_empty());
    }
    assert_eq!(hub.gets(20_003, whole()), [Live]);
}

#[test]
fn t_fsm_087_fifteen_seconds_without_data_make_it_stale() {
    let mut hub = live();
    assert!(hub.waits(15_000).is_empty());
    assert_eq!(hub.waits(15_001), [Stale]);
    assert_eq!(hub.book.quality(InstrumentId::Spx), Some(Stale));
    assert!(hub.waits(15_002).is_empty());

    // A sign of life counts as data, though no price changed (REQ-MD-003), and so does every value
    // of the instrument and of its contracts.
    for alive in [
        FeedEvent::Alive,
        quote(spx(), SideChange::Unchanged, SideChange::Unchanged),
        // Data that lags is data: what it is worth is for the test of the quote to say.
        with_source(last(InstrumentId::Spx, "6000"), 1),
        of_call(now("4.00"), now("4.10")),
        last_of(SeriesKey::Contract(call()), "4.05"),
        greeks_of(call(), None),
        open_interest_of(call(), None),
    ] {
        let mut hub = live();
        assert!(hub.gets(14_000, alive).is_empty());
        assert!(hub.waits(29_000).is_empty());
        assert_eq!(hub.waits(29_001), [Stale]);
    }
    // An answer of the provider shows nothing of the quotes, and another instrument shows nothing
    // of this one.
    let spy: ContractId = "SPY:SPY:20261224:600:C".parse().unwrap();
    for other in [
        chain(),
        last(InstrumentId::Vix, "15"),
        greeks_of(spy.clone(), None),
        open_interest_of(spy.clone(), None),
        last_of(SeriesKey::Contract(spy.clone()), "4.05"),
        quote(SeriesKey::Contract(spy), now("4.00"), now("4.10")),
    ] {
        let mut hub = live();
        assert!(hub.gets(14_000, other).is_empty());
        assert_eq!(hub.waits(15_001), [Stale]);
    }
    // A message counts from its receipt, and one that waited for a while is still data.
    let mut hub = live();
    assert!(hub.gets_late(10_000, 14_000, FeedEvent::Alive).is_empty());
    assert!(hub.waits(25_000).is_empty());
    assert_eq!(hub.waits(25_001), [Stale]);
    // The newest receipt counts, and not the one that was handled last.
    let mut hub = live();
    hub.gets(14_000, FeedEvent::Alive);
    hub.gets_late(10_000, 14_001, FeedEvent::Alive);
    assert!(hub.waits(29_000).is_empty());
    assert_eq!(hub.waits(29_001), [Stale]);
    // The limit is the setting.
    let mut hub = live();
    let limits = FeedLimits {
        stale_after: Duration::from_secs(5),
        ..LIMITS
    };
    assert_eq!(states(&hub.book.advance(at(5_001), &limits)), [Stale]);
}

/// Scenario 17 blocks the entries "on that instrument": each has a feed of its own, though all of
/// them share one connection.
#[test]
fn the_feed_of_each_instrument_is_judged_by_its_own_data() {
    let two = || {
        let mut hub = live();
        hub.subscribes(InstrumentId::Vix, 0);
        assert_eq!(hub.gets(0, last(InstrumentId::Vix, "15")), [Live]);
        hub
    };
    let changed = |instrument, from, to| FeedQualityChanged {
        instrument,
        provider: Provider::Synthetic,
        from: Some(from),
        to,
    };
    let (spx, vix) = (InstrumentId::Spx, InstrumentId::Vix);
    for (silent, ticking) in [(spx, vix), (vix, spx)] {
        let mut hub = two();
        hub.gets(14_000, last(ticking, "15"));
        let changes = hub.book.advance(at(15_001), &LIMITS);
        assert_eq!(changes, [changed(silent, Live, Stale)]);
        assert_eq!(hub.book.quality(silent), Some(Stale));
        assert_eq!(hub.book.quality(ticking), Some(Live));
        // The other one's data does not make it recover, and its own does.
        assert!(hub.gets(15_002, last(ticking, "15")).is_empty());
        let message = hub.message(15_003, last(silent, "15"));
        let changes = hub.book.apply(&message, at(15_003), &LIMITS);
        assert_eq!(changes, [changed(silent, Stale, Recovering)]);
    }
    // A sign of life is one for all of them, and so is the silence of the connection.
    let mut hub = two();
    hub.gets(14_000, FeedEvent::Alive);
    assert!(hub.waits(29_000).is_empty());
    let changes = hub.book.advance(at(29_001), &LIMITS);
    assert_eq!(
        changes,
        [changed(spx, Live, Stale), changed(vix, Live, Stale)]
    );
}

/// The stretch in which the feed of SPX is LIVE at this moment.
fn stretch(hub: &Hub, ms: i64) -> Option<Stretch> {
    hub.book.live(InstrumentId::Spx, at(ms), &LIMITS)
}

/// 11 §4a: as long as the stretch stays the same, nothing is missing.
#[test]
fn a_live_feed_has_one_stretch_until_something_breaks_it() {
    let mut hub = live();
    let first = stretch(&hub, 0);
    assert_eq!(first.unwrap().epoch, FeedEpoch(1));
    // Neither a further value nor one of an older epoch breaks it.
    hub.gets(14_000, last(InstrumentId::Spx, "0"));
    hub.gets(14_001, last(InstrumentId::Spx, "6000"));
    hub.gets(14_002, chain());
    hub.epoch = 0;
    for event in [FeedEvent::Connected, FeedEvent::Disconnected] {
        hub.gets(14_003, event);
    }
    assert_eq!(stretch(&hub, 14_003), first);
    // Silence ends it at its own moment, also when nobody has looked since.
    assert_eq!(stretch(&hub, 29_001), first);
    assert_eq!(stretch(&hub, 29_002), None);
    // Neither a feed that warms up nor one that nobody has subscribed has any. The VIX needs no
    // chain.
    let of_vix = |hub: &Hub| hub.book.live(InstrumentId::Vix, at(0), &LIMITS);
    let mut hub = live();
    assert_eq!(of_vix(&hub), None);
    hub.subscribes(InstrumentId::Vix, 0);
    hub.gets(0, FeedEvent::Alive);
    assert_eq!(of_vix(&hub), None);
    hub.gets(0, last(InstrumentId::Vix, "15"));
    assert!(of_vix(&hub).is_some());
    assert_ne!(of_vix(&hub), stretch(&hub, 0));
}

/// Each break gives a new stretch, and only when the price of the instrument and the chain are
/// there.
#[test]
fn a_new_stretch_begins_with_the_whole_state() {
    let price = || last(InstrumentId::Spx, "6000");
    let (gap, connected) = (FeedEvent::Gap, FeedEvent::Connected);
    let nothing = || [FeedEvent::Alive, last(InstrumentId::Spx, "0")];
    let [alive, zero] = nothing();
    let of_call = of_call(now("4.00"), now("4.10"));
    // The epoch that follows, what comes without giving a stretch, and what completes the state.
    for (epoch, before, completes) in [
        // A gap may keep the epoch. It takes the chain away.
        (1, vec![gap.clone(), connected.clone(), price()], chain()),
        (
            1,
            vec![gap, connected.clone(), chain(), of_call.clone()],
            price(),
        ),
        // A new epoch is seen with its first message, before the connection stands.
        (
            2,
            vec![price(), connected.clone(), alive, zero, of_call],
            price(),
        ),
    ] {
        let mut hub = live();
        let first = stretch(&hub, 0);
        hub.epoch = epoch;
        for event in before {
            hub.gets(1, event);
            assert_eq!(stretch(&hub, 1), None);
            // The state of the feed has no row for this in 08, and stays as it is.
            assert_eq!(hub.book.quality(InstrumentId::Spx), Some(Live));
        }
        hub.gets(2, completes);
        let second = stretch(&hub, 2);
        assert_eq!(second.unwrap().epoch, FeedEpoch(epoch));
        assert_ne!(second, first);
    }
    // An invalid price takes back the valid one before it.
    let mut hub = live();
    for event in [FeedEvent::Gap, FeedEvent::Connected, price()] {
        hub.gets(1, event);
    }
    hub.gets(1, last(InstrumentId::Spx, "0"));
    hub.gets(1, chain());
    assert_eq!(stretch(&hub, 1), None);
    hub.gets(2, price());
    assert!(stretch(&hub, 2).is_some());
    // A list may come late from an older epoch. The stretch is of the one that runs.
    let mut hub = Hub::connected();
    hub.subscribes(InstrumentId::Spx, 0);
    hub.epoch = 2;
    hub.gets(1, FeedEvent::Connected);
    hub.gets(2, price());
    hub.epoch = 1;
    assert_eq!(hub.gets(3, chain()), [Live]);
    assert_eq!(stretch(&hub, 3).unwrap().epoch, FeedEpoch(2));
    // A lost connection, and no feed becomes LIVE with a chain that comes after it.
    let mut hub = live();
    hub.gets(1, FeedEvent::Disconnected);
    hub.gets(2, price());
    assert_eq!(stretch(&hub, 2), None);
    let mut hub = Hub::connected();
    hub.subscribes(InstrumentId::Spx, 0);
    hub.gets(1, price());
    hub.gets(2, FeedEvent::Disconnected);
    assert!(hub.gets(3, chain()).is_empty());
    // Silence, whether somebody looked in it or not: then the three updates have to come.
    for looks in [true, false] {
        let mut hub = live();
        let first = stretch(&hub, 0);
        if looks {
            assert_eq!(hub.waits(15_001), [Stale]);
        }
        for ms in 15_002..15_005 {
            hub.gets(ms, price());
            assert_eq!(hub.book.quality(InstrumentId::Spx), Some(Recovering));
            assert_eq!(stretch(&hub, ms), None);
        }
        assert_eq!(hub.gets(15_005, price()), [Live]);
        let second = stretch(&hub, 15_005);
        assert!(second.is_some() && second != first);
    }
}

#[test]
fn t_fsm_088_sixty_seconds_without_data_make_it_down() {
    let mut hub = live();
    assert_eq!(hub.waits(15_001), [Stale]);
    assert!(hub.waits(60_000).is_empty());
    assert_eq!(hub.waits(60_001), [Down]);
    assert!(hub.waits(99_000).is_empty());
    // A step in between is not left out when nobody looked for so long.
    let mut hub = live();
    assert_eq!(hub.waits(60_001), [Stale, Down]);
}

#[test]
fn t_fsm_089_data_that_comes_again_makes_it_recover() {
    for (silent, state) in [(20_000, Stale), (70_000, Down)] {
        let mut hub = live();
        assert_eq!(hub.waits(silent).last(), Some(&state));
        // Neither the connection nor a listed contract is data.
        assert!(hub.gets(silent + 1, FeedEvent::Connected).is_empty());
        assert!(hub.gets(silent + 2, chain()).is_empty());
        assert_eq!(hub.gets(silent + 3, FeedEvent::Alive), [Recovering]);
    }
    // The silence before a message is judged before the message.
    let mut hub = live();
    let price = last(InstrumentId::Spx, "6000");
    assert_eq!(hub.gets(61_000, price), [Stale, Down, Recovering]);
}

#[test]
fn t_fsm_090_three_valid_updates_in_a_row_make_it_live_again() {
    let spx = || last(InstrumentId::Spx, "6000");
    let mut hub = live();
    assert_eq!(hub.waits(20_000), [Stale]);
    // The message that ends the silence is not yet one of the three.
    assert_eq!(hub.gets(20_001, spx()), [Recovering]);
    assert!(hub.gets(20_002, spx()).is_empty());
    assert!(hub.gets(20_003, spx()).is_empty());
    // Others are not counted, and an invalid one begins the count again.
    assert!(hub.gets(20_004, last(InstrumentId::Vix, "15")).is_empty());
    assert!(hub.gets(20_005, last(InstrumentId::Spx, "0")).is_empty());
    assert!(hub.gets(20_006, spx()).is_empty());
    assert!(hub.gets(20_007, spx()).is_empty());
    assert_eq!(hub.gets(20_008, spx()), [Live]);
}

/// REQ-MD-002 names no state, so a feed that never said a word is told too. 08 has no row for it.
#[test]
fn silence_counts_in_every_state() {
    let spx = || last(InstrumentId::Spx, "6000");
    let mut hub = Hub::new();
    hub.subscribes(InstrumentId::Spx, 5_000);
    assert!(hub.waits(20_000).is_empty());
    assert_eq!(hub.waits(20_001), [Stale]);
    assert_eq!(hub.waits(65_001), [Down]);

    let mut hub = Hub::connected();
    hub.subscribes(InstrumentId::Spx, 30_000);
    assert!(hub.waits(45_000).is_empty());
    assert_eq!(hub.waits(45_001), [Stale]);

    let mut hub = live();
    assert_eq!(hub.waits(20_000), [Stale]);
    assert_eq!(hub.gets(20_001, spx()), [Recovering]);
    assert!(hub.gets(20_002, spx()).is_empty());
    assert_eq!(hub.waits(35_003), [Stale]);
    // The updates before the silence are not in a row with those after it.
    assert_eq!(hub.gets(35_004, spx()), [Recovering]);
    assert!(hub.gets(35_005, spx()).is_empty());
    assert!(hub.gets(35_006, spx()).is_empty());
    assert_eq!(hub.gets(35_007, spx()), [Live]);
}

/// The way through STALE does not get round the first row: a feed that was never LIVE needs the
/// chain too.
#[test]
fn a_feed_that_was_stale_before_it_was_live_needs_the_updates_and_the_chain() {
    let spx = || last(InstrumentId::Spx, "6000");
    let silent = || {
        let mut hub = Hub::connected();
        hub.subscribes(InstrumentId::Spx, 0);
        assert_eq!(hub.waits(16_000), [Stale]);
        assert_eq!(hub.gets(16_001, spx()), [Recovering]);
        hub
    };
    let mut hub = silent();
    for ms in 16_002..16_010 {
        assert!(hub.gets(ms, spx()).is_empty());
    }
    assert_eq!(hub.gets(16_010, chain()), [Live]);

    let mut hub = silent();
    assert!(hub.gets(16_002, chain()).is_empty());
    assert!(hub.gets(16_003, spx()).is_empty());
    assert!(hub.gets(16_004, spx()).is_empty());
    assert_eq!(hub.gets(16_005, spx()), [Live]);
}

/// A price of before does not make a feed LIVE whose chain comes after a new epoch or a gap.
#[test]
fn what_came_before_a_new_epoch_or_a_gap_does_not_make_a_feed_live() {
    let spx = || last(InstrumentId::Spx, "6000");
    for (epoch, event) in [(2, FeedEvent::Connected), (1, FeedEvent::Gap)] {
        let mut hub = Hub::connected();
        hub.subscribes(InstrumentId::Spx, 0);
        assert!(hub.gets(1, spx()).is_empty());
        hub.epoch = epoch;
        assert!(hub.gets(2, event).is_empty());
        assert!(hub.gets(3, FeedEvent::Connected).is_empty());
        assert!(hub.gets(4, chain()).is_empty());
        assert_eq!(hub.gets(5, spx()), [Live]);
    }
    // A gap takes the chain away as well.
    let mut hub = Hub::connected();
    hub.subscribes(InstrumentId::Spx, 0);
    hub.gets(1, chain());
    hub.gets(2, FeedEvent::Gap);
    hub.gets(3, FeedEvent::Connected);
    assert!(hub.gets(4, spx()).is_empty());
    assert_eq!(hub.gets(5, chain()), [Live]);
}

#[test]
fn t_fsm_155_a_contract_without_a_quote_is_warming() {
    let mut hub = Hub::connected();
    assert_eq!(hub.call_at(0), Err(Unqualified::Warming));
    // Its other values are no quote.
    let open_interest = FeedEvent::OpenInterest {
        contract: call(),
        open_interest: Qty::new(5),
        source_ts: None,
    };
    hub.gets(1, open_interest);
    assert_eq!(hub.call_at(1), Err(Unqualified::Warming));
}

#[test]
fn t_fsm_156_two_fresh_sides_of_the_current_epoch_qualify() {
    let mut hub = Hub::connected();
    hub.gets(1_000, of_call(now("4.00"), now("4.10")));
    assert_eq!(hub.call_at(1_000), Ok(()));
    // An age as great as the limit is still good.
    assert_eq!(hub.call_at(3_000), Ok(()));
    // Bid and ask may be equal, and one contract is a size.
    let (bid, ask) = (side("4.05", Some(1), None), side("4.05", Some(1), None));
    hub.gets(4_000, of_call(bid, ask));
    assert_eq!(hub.call_at(4_000), Ok(()));
}

/// What a page shows of a quote. It says nothing of whether the quote is good.
#[test]
fn the_mid_needs_both_sides_and_the_age_is_that_of_the_provider() {
    let shown = |bid, ask| {
        let mut hub = Hub::connected();
        hub.gets(1_000, of_call(bid, ask));
        mid(&hub.held())
    };
    assert_eq!(shown(now("4.00"), now("4.05")), Some(px("4.025")));
    assert_eq!(shown(now("4.05"), now("4.05")), Some(px("4.05")));
    for (bid, ask) in [
        (now("4.00"), SideChange::Gone),
        (SideChange::Gone, now("4.05")),
        (now("4.06"), now("4.05")),
        (now("0"), now("0.05")),
    ] {
        assert_eq!(shown(bid, ask), None);
    }

    let mut hub = Hub::connected();
    let (bid, ask) = (side("4.00", None, Some(at(700))), now("4.10"));
    hub.gets(1_000, of_call(bid, ask));
    let Quote { bid, ask } = hub.held();
    let ages = [bid, ask].map(|side| age(&side.unwrap(), at(3_000)).as_millis());
    assert_eq!(ages, [2_300, 2_000]);
    // A provider whose clock is ahead makes nothing younger than its receipt.
    hub.gets(
        2_000,
        of_call(side("4.00", None, Some(at(9_000))), now("4.10")),
    );
    let bid = hub.held().bid.unwrap();
    assert_eq!(age(&bid, at(3_000)).as_millis(), 1_000);
}

#[test]
fn t_fsm_157_each_condition_that_fails_has_its_reason() {
    let (bid, ask) = (|| now("4.00"), || now("4.10"));
    for (bid, ask, reason) in [
        (SideChange::Unchanged, ask(), Unqualified::SideMissing),
        (bid(), SideChange::Unchanged, Unqualified::SideMissing),
        (now("4.11"), ask(), Unqualified::Crossed),
        (side("4.00", Some(0), None), ask(), Unqualified::ZeroSize),
        (bid(), side("4.10", Some(0), None), Unqualified::ZeroSize),
        // A size that nobody gave is not known to be above zero.
        (side("4.00", None, None), ask(), Unqualified::ZeroSize),
        // A price of zero or less is an offer of nobody.
        (now("0"), ask(), Unqualified::SideMissing),
        (now("-1"), now("-1"), Unqualified::SideMissing),
    ] {
        let mut hub = Hub::connected();
        hub.gets(0, of_call(bid, ask));
        assert_eq!(hub.call_at(0), Err(reason));
        // It qualifies as soon as nothing fails any more.
        hub.gets(1, of_call(now("4.00"), now("4.10")));
        assert_eq!(hub.call_at(1), Ok(()));
    }
    let mut hub = Hub::connected();
    hub.gets(0, of_call(bid(), ask()));
    hub.gets(1, of_call(SideChange::Gone, SideChange::Unchanged));
    assert_eq!(hub.call_at(1), Err(Unqualified::SideMissing));
}

/// REQ-MD-015, 13 §5 (ADR-0060): a rung asks of the bid side alone what an entry asks of each side.
/// The ask is not needed, and a bid above it is still a bid.
#[test]
fn a_rung_needs_a_bid_that_qualifies_by_itself() {
    let mut hub = Hub::connected();
    hub.gets(0, of_call(now("4.00"), SideChange::Unchanged));
    assert_eq!(hub.call_at(0), Err(Unqualified::SideMissing));
    assert_eq!(hub.bid_at(0), Ok(()));
    assert_eq!(hub.bid_at(2_000), Ok(()));
    // An ask that comes shows that the feed lives and that the bid has not changed.
    hub.gets(2_000, of_call(SideChange::Unchanged, now("3.90")));
    assert_eq!(hub.bid_at(4_000), Ok(()));
    assert_eq!(hub.bid_at(4_001), Err(Unqualified::Unconfirmed));
    // The age of the provider counts: as great as the limit is still good, one more is not.
    for (source, verdict) in [(2_000, Ok(())), (1_999, Err(Unqualified::BidStale))] {
        let mut hub = Hub::connected();
        let bid = side("4.00", Some(10), Some(at(source)));
        hub.gets(4_000, of_call(bid, SideChange::Unchanged));
        assert_eq!(hub.bid_at(4_000), verdict);
    }
    // Quiet, it stays good while the feed says that it lives.
    let mut hub = Hub::connected();
    hub.gets(0, of_call(now("4.00"), SideChange::Unchanged));
    assert_eq!(hub.bid_at(2_001), Err(Unqualified::Unconfirmed));
    hub.gets(9_000, FeedEvent::Alive);
    assert_eq!(hub.bid_at(9_000), Ok(()));
    assert_eq!(hub.bid_at(11_001), Err(Unqualified::Unconfirmed));
    for (bid, reason) in [
        (side("4.00", Some(0), None), Unqualified::ZeroSize),
        (side("4.00", None, None), Unqualified::ZeroSize),
        (now("0"), Unqualified::SideMissing),
        (SideChange::Unchanged, Unqualified::SideMissing),
    ] {
        let mut hub = Hub::connected();
        hub.gets(0, of_call(bid, now("4.10")));
        assert_eq!(hub.bid_at(0), Err(reason));
    }
    // A bid of the epoch before does not price a rung.
    let mut hub = Hub::connected();
    hub.gets(0, of_call(now("4.00"), now("4.10")));
    hub.epoch = 2;
    hub.gets(100, FeedEvent::Connected);
    assert_eq!(hub.bid_at(100), Err(Unqualified::EpochChanged));
    hub.gets(101, of_call(now("4.00"), SideChange::Unchanged));
    assert_eq!(hub.bid_at(101), Ok(()));
}
/// Scenario 33: the age of a side is its own.
#[test]
fn quote_side_stale_a_fresh_side_beside_an_old_one_does_not_qualify() {
    for (old, fresh, reason) in [
        (
            of_call(now("4.00"), SideChange::Unchanged),
            of_call(SideChange::Unchanged, now("4.10")),
            Unqualified::BidStale,
        ),
        (
            of_call(SideChange::Unchanged, now("4.10")),
            of_call(now("4.00"), SideChange::Unchanged),
            Unqualified::AskStale,
        ),
    ] {
        let mut hub = Hub::connected();
        hub.gets(0, old);
        hub.gets(2_000, fresh.clone());
        assert_eq!(hub.call_at(2_000), Ok(()));
        assert_eq!(hub.call_at(2_001), Err(reason));
        // The other side comes again and again: that does not make this one younger, and neither
        // does a sign of life.
        for ms in [4_000, 6_000] {
            hub.gets(ms, fresh.clone());
            hub.gets(ms, FeedEvent::Alive);
            assert_eq!(hub.call_at(ms), Err(reason));
        }
    }
}

/// Scenario 33: a quiet quote is good while the feed says that it lives.
#[test]
fn quote_side_stale_a_quiet_quote_qualifies_only_while_the_feed_lives() {
    let quiet = || {
        let mut hub = Hub::connected();
        hub.gets(0, of_call(now("4.00"), now("4.10")));
        assert_eq!(hub.call_at(2_001), Err(Unqualified::Unconfirmed));
        hub
    };
    let of_put = quote(SeriesKey::Contract(put()), now("3.00"), now("3.10"));
    for alive in [
        FeedEvent::Alive,
        of_call(SideChange::Unchanged, SideChange::Unchanged),
        of_put,
        last(InstrumentId::Spx, "6000"),
        greeks_of(put(), None),
        open_interest_of(put(), None),
    ] {
        let mut hub = quiet();
        hub.gets(9_000, alive);
        assert_eq!(hub.call_at(9_000), Ok(()));
        assert_eq!(hub.call_at(11_000), Ok(()));
        assert_eq!(hub.call_at(11_001), Err(Unqualified::Unconfirmed));
    }
    // Neither the connection nor a listed contract nor an answer to a request shows that quotes
    // still come.
    let series = BarSeries {
        key: spx(),
        time_frame: TimeFrame::Min2,
        basis: PriceBasis::Trade,
        provider: Provider::Synthetic,
    };
    let (from, to) = (at(0), at(1));
    let bars = FeedEvent::Bars {
        series: series.clone(),
        from,
        to,
        bars: Vec::new(),
        complete: true,
    };
    let failed = FeedEvent::HistoryFailed {
        series,
        from,
        to,
        problem: "no permission".to_owned(),
    };
    for answer in [FeedEvent::Connected, chain(), bars, failed] {
        let mut hub = quiet();
        hub.gets(9_000, answer);
        assert_eq!(hub.call_at(9_000), Err(Unqualified::Unconfirmed));
    }
}

/// Scenario 33, and "a new epoch does not until it is confirmed".
#[test]
fn quote_side_stale_after_a_new_epoch_each_side_has_to_come_again() {
    let mut hub = Hub::connected();
    hub.gets(0, of_call(now("4.00"), now("4.10")));
    hub.epoch = 2;
    hub.gets(100, FeedEvent::Connected);
    assert_eq!(hub.call_at(100), Err(Unqualified::EpochChanged));
    hub.gets(101, FeedEvent::Alive);
    hub.gets(102, of_call(SideChange::Unchanged, SideChange::Unchanged));
    assert_eq!(hub.call_at(102), Err(Unqualified::EpochChanged));
    // One side has come with the price that it had.
    hub.gets(103, of_call(now("4.00"), SideChange::Unchanged));
    assert_eq!(hub.call_at(103), Err(Unqualified::EpochChanged));
    hub.gets(104, of_call(SideChange::Unchanged, now("4.10")));
    assert_eq!(hub.call_at(104), Ok(()));
}

#[test]
fn a_sign_of_life_belongs_to_the_epoch_in_which_it_came() {
    let mut hub = Hub::connected();
    hub.gets(0, FeedEvent::Alive);
    hub.epoch = 2;
    // Its first message shows that there is a new epoch, and not that the connection stands.
    hub.gets(1, of_call(now("4.00"), now("4.10")));
    assert_eq!(hub.call_at(1), Err(Unqualified::Unconfirmed));
    hub.epoch = 1;
    hub.gets(1, FeedEvent::Connected);
    assert_eq!(hub.call_at(1), Err(Unqualified::Unconfirmed));
    hub.epoch = 2;
    hub.gets(2, FeedEvent::Connected);
    assert_eq!(hub.call_at(2), Ok(()));
    // Quiet: the sign of life of the first epoch does not count, and one that comes late from it
    // does not either.
    hub.epoch = 1;
    hub.gets(3_000, FeedEvent::Alive);
    hub.gets(3_000, of_call(now("4.01"), SideChange::Gone));
    assert_eq!(hub.call_at(3_000), Err(Unqualified::Unconfirmed));
    assert_eq!(hub.held().bid.unwrap().value.price, px("4.00"));
    // The end of the old connection is not that of the new one.
    hub.gets(3_001, FeedEvent::Disconnected);
    hub.epoch = 2;
    hub.gets(3_002, FeedEvent::Alive);
    assert_eq!(hub.call_at(3_002), Ok(()));
}

#[test]
fn a_lost_connection_confirms_nothing() {
    let mut hub = live();
    hub.gets(0, of_call(now("4.00"), now("4.10")));
    hub.gets(1, FeedEvent::Disconnected);
    assert_eq!(hub.call_at(1), Err(Unqualified::Unconfirmed));
    // What was still on its way is kept, and is no sign of life.
    hub.gets(14_000, FeedEvent::Alive);
    hub.gets(14_000, of_call(now("4.01"), now("4.11")));
    assert_eq!(hub.call_at(14_000), Err(Unqualified::Unconfirmed));
    assert_eq!(hub.waits(15_001), [Stale]);
    // It does not come back: the next one has an epoch of its own.
    hub.gets(15_002, FeedEvent::Connected);
    hub.gets(15_002, of_call(now("4.02"), now("4.12")));
    assert_eq!(hub.call_at(15_002), Err(Unqualified::Unconfirmed));
    hub.epoch = 2;
    hub.gets(15_003, FeedEvent::Connected);
    hub.gets(15_003, of_call(now("4.02"), now("4.12")));
    assert_eq!(hub.call_at(15_003), Ok(()));
}

/// 11 §3a: an unchanged quote stays qualified, so it has to have been good when it came.
#[test]
fn a_quote_that_was_too_old_when_it_came_does_not_become_good_by_waiting() {
    let lagging = |price, by: i64| side(price, Some(10), Some(at(10_000 - by)));
    for (bid, ask, quiet) in [
        (2_000, 2_000, Ok(())),
        (2_001, 2_000, Err(Unqualified::BidStale)),
        (2_000, 2_001, Err(Unqualified::AskStale)),
        (900_000, 900_000, Err(Unqualified::BidStale)),
    ] {
        let mut hub = Hub::connected();
        hub.gets(10_000, of_call(lagging("4.00", bid), lagging("4.10", ask)));
        assert_eq!(hub.call_at(10_000), quiet);
        hub.gets(12_001, FeedEvent::Alive);
        assert_eq!(hub.call_at(12_001), quiet);
    }
}

/// One of the two clocks is wrong. The receipt speaks for the quote for as long as it is fresh, and
/// silence does not lengthen that.
#[test]
fn a_quote_whose_time_lies_far_ahead_is_not_confirmed_by_silence() {
    let ahead = |price, by: i64| side(price, Some(10), Some(at(10_000 + by)));
    for (bid, ask, quiet) in [
        (2_000, 2_000, Ok(())),
        (2_001, 2_000, Err(Unqualified::BidStale)),
        (2_000, 2_001, Err(Unqualified::AskStale)),
    ] {
        let mut hub = Hub::connected();
        hub.gets(10_000, of_call(ahead("4.00", bid), ahead("4.10", ask)));
        assert_eq!(hub.call_at(12_000), Ok(()));
        // Also when the clock comes to the time that the provider gave.
        for ms in [12_001, 60_000] {
            hub.gets(ms, FeedEvent::Alive);
            assert_eq!(hub.call_at(ms), quiet);
        }
    }
}

/// Each side is judged at its own receipt, and not at the one of the other side.
#[test]
fn the_sides_of_a_quiet_quote_may_have_come_at_different_times() {
    for bid_first in [true, false] {
        let mut hub = Hub::connected();
        let lagging = |price, ms| side(price, Some(10), Some(at(ms)));
        let (bid, ask) = (SideChange::Unchanged, SideChange::Unchanged);
        let events = if bid_first {
            [
                of_call(lagging("4.00", 9_000), ask),
                of_call(bid, lagging("4.10", 19_000)),
            ]
        } else {
            [
                of_call(bid, lagging("4.10", 9_000)),
                of_call(lagging("4.00", 19_000), ask),
            ]
        };
        for (ms, event) in [10_000, 20_000].into_iter().zip(events) {
            hub.gets(ms, event);
        }
        hub.gets(30_000, FeedEvent::Alive);
        assert_eq!(hub.call_at(30_000), Ok(()));
    }
}

/// A wrong price must not stay good. The provider gave 4.00 a time after its receipt, so the true
/// 3.00 that follows looks older than that receipt and loses its place. Nobody can tell the two
/// apart, so silence says nothing for the side that is held.
#[test]
fn a_side_that_was_contradicted_is_not_confirmed_by_silence() {
    let bid = |price, ms| side(price, Some(10), Some(at(ms)));
    let of_bid = |bid| of_call(bid, SideChange::Unchanged);
    let of_ask = |ask| of_call(SideChange::Unchanged, ask);
    let contradicted = |events: &[FeedEvent]| {
        let mut hub = Hub::connected();
        hub.gets(0, of_call(bid("4.00", 1_500), bid("4.10", 1_500)));
        for event in events {
            hub.gets(10, event.clone());
        }
        // It keeps the age of its receipt, and no longer.
        hub.gets(1_999, FeedEvent::Alive);
        assert_eq!(hub.call_at(2_000), Ok(()));
        assert_eq!(hub.held().bid.unwrap().value.price, px("4.00"));
        hub.gets(590_000, FeedEvent::Alive);
        hub
    };
    let lower = || of_bid(bid("3.00", -1));
    let same = || of_bid(bid("4.00", -1));
    let other_size = of_bid(side("4.00", Some(9), Some(at(-1))));
    for (events, state) in [
        (vec![], Ok(())),
        (vec![lower()], Err(Unqualified::BidStale)),
        (vec![of_ask(bid("4.05", -1))], Err(Unqualified::AskStale)),
        // The same price and size contradict nothing, and take nothing back.
        (vec![same()], Ok(())),
        (vec![lower(), same()], Err(Unqualified::BidStale)),
        (vec![other_size], Err(Unqualified::BidStale)),
    ] {
        assert_eq!(contradicted(&events).call_at(590_000), state);
    }
    // The next value that takes the place of the held one can be confirmed again, whatever it says.
    for price in ["3.50", "4.00"] {
        let mut hub = contradicted(&[lower()]);
        hub.gets(590_001, of_bid(bid(price, 590_001)));
        hub.gets(600_000, FeedEvent::Alive);
        assert_eq!(hub.call_at(600_000), Ok(()));
    }
    // A value of an older epoch says nothing about this one: it neither contradicts nor clears.
    for (events, state) in [
        (vec![], Ok(())),
        (vec![lower()], Err(Unqualified::BidStale)),
    ] {
        let mut hub = Hub::connected();
        hub.epoch = 2;
        hub.gets(0, FeedEvent::Connected);
        hub.gets(0, of_call(bid("4.00", 1_500), now("4.10")));
        for event in events {
            hub.gets(10, event);
        }
        hub.epoch = 1;
        hub.gets(11, lower());
        hub.epoch = 2;
        hub.gets(9_000, FeedEvent::Alive);
        assert_eq!(hub.call_at(9_000), state);
    }
}

/// A value that comes late is no contradiction when the times of the held one make sense: it is
/// simply older.
#[test]
fn an_older_value_that_comes_late_leaves_a_plausible_quote_good() {
    let bid = |price, ms| side(price, Some(10), ms);
    for source in [None, Some(at(990)), Some(at(1_000))] {
        let mut hub = Hub::connected();
        hub.gets(1_000, of_call(bid("4.00", source), bid("4.10", source)));
        for late in [
            of_call(bid("3.00", Some(at(980))), SideChange::Unchanged),
            of_call(SideChange::Unchanged, bid("3.10", Some(at(980)))),
        ] {
            hub.gets(1_001, late);
        }
        // Without a time of the held value there is no order, and what comes later counts.
        let expected = if source.is_some() { "4.00" } else { "3.00" };
        assert_eq!(hub.held().bid.unwrap().value.price, px(expected));
        hub.gets(9_000, FeedEvent::Alive);
        assert_eq!(hub.call_at(9_000), Ok(()));
    }
}

/// The values of a quote are the newest that the provider has, and still too old: the feed lags.
#[test]
fn a_feed_that_lags_confirms_nothing() {
    let old = |price| side(price, Some(10), Some(at(5_000)));
    let mut hub = Hub::connected();
    hub.gets(10_000, of_call(old("4.00"), old("4.10")));
    assert_eq!(hub.call_at(10_000), Err(Unqualified::BidStale));
    let half = of_call(now("4.00"), old("4.10"));
    hub.gets(10_001, half);
    assert_eq!(hub.call_at(10_001), Err(Unqualified::AskStale));

    // Quiet, while the others come five seconds late.
    let mut hub = Hub::connected();
    hub.gets(0, of_call(now("4.00"), now("4.10")));
    let key = SeriesKey::Contract(put());
    hub.gets(10_000, quote(key.clone(), old("3.00"), old("3.10")));
    assert_eq!(hub.call_at(10_000), Err(Unqualified::Unconfirmed));
    // One side of a message without a time of its own does not hide the lag of the other.
    hub.gets(10_001, quote(key.clone(), SideChange::Gone, old("3.10")));
    assert_eq!(hub.call_at(10_001), Err(Unqualified::Unconfirmed));
    let newest = side("3.10", Some(10), Some(at(9_000)));
    hub.gets(10_002, quote(key, old("3.00"), newest));
    assert_eq!(hub.call_at(10_002), Ok(()));
    // What confirmed it last counts, and not what came last.
    hub.gets(
        10_003,
        of_call(SideChange::Unchanged, SideChange::Unchanged),
    );
    let price = last(InstrumentId::Spx, "6000");
    let late = with_source(price, 5_000);
    hub.gets(10_004, late);
    assert_eq!(hub.call_at(12_003), Ok(()));
    assert_eq!(hub.call_at(12_004), Err(Unqualified::Unconfirmed));

    // The other values lag alike, and so does one that waited to be handled.
    let quiet = || {
        let mut hub = Hub::connected();
        hub.gets(0, of_call(now("4.00"), now("4.10")));
        hub
    };
    for late in [
        greeks_of(put(), Some(7_999)),
        open_interest_of(put(), Some(7_999)),
    ] {
        let mut hub = quiet();
        hub.gets(10_000, late);
        assert_eq!(hub.call_at(10_000), Err(Unqualified::Unconfirmed));
    }
    for in_time in [
        greeks_of(put(), Some(8_000)),
        open_interest_of(put(), Some(8_000)),
    ] {
        let mut hub = quiet();
        hub.gets(10_000, in_time);
        assert_eq!(hub.call_at(10_000), Ok(()));
    }
    let mut hub = quiet();
    hub.gets_late(7_999, 10_000, FeedEvent::Alive);
    assert_eq!(hub.call_at(10_000), Err(Unqualified::Unconfirmed));
}

fn greeks_of(contract: ContractId, source: Option<i64>) -> FeedEvent {
    FeedEvent::Greeks {
        contract,
        greeks: greeks("0.5"),
        source_ts: source.map(at),
    }
}

fn open_interest_of(contract: ContractId, source: Option<i64>) -> FeedEvent {
    FeedEvent::OpenInterest {
        contract,
        open_interest: Qty::new(900),
        source_ts: source.map(at),
    }
}

fn with_source(event: FeedEvent, ms: i64) -> FeedEvent {
    let FeedEvent::Last { key, last, .. } = event else {
        panic!("not a last price");
    };
    let source_ts = Some(at(ms));
    FeedEvent::Last {
        key,
        last,
        source_ts,
    }
}

#[test]
fn a_time_of_the_provider_makes_nothing_younger() {
    let ahead = |price| side(price, Some(10), Some(at(1_500)));
    let mut hub = Hub::connected();
    hub.gets(0, of_call(ahead("4.00"), now("4.10")));
    hub.gets(1_000, of_call(SideChange::Unchanged, now("4.10")));
    assert_eq!(hub.call_at(2_000), Ok(()));
    assert_eq!(hub.call_at(2_001), Err(Unqualified::BidStale));
    // The same for a sign of life.
    let price = last(InstrumentId::Spx, "6000");
    hub.gets(4_000, with_source(price, 9_000));
    assert_eq!(hub.call_at(6_000), Ok(()));
    assert_eq!(hub.call_at(6_001), Err(Unqualified::Unconfirmed));
}

#[test]
fn a_value_that_comes_out_of_order_changes_nothing() {
    let mut hub = Hub::connected();
    let bid = |price, ms| side(price, Some(10), Some(at(ms)));
    hub.gets(100, of_call(bid("4.00", 90), now("4.10")));
    hub.gets(101, of_call(bid("3.00", 89), SideChange::Unchanged));
    let held = |hub: &Hub| hub.held().bid;
    let first = held(&hub).unwrap();
    assert_eq!((first.value.price, first.recv_ts), (px("4.00"), at(100)));
    // At the same moment, or without a moment, the one that comes later is newer.
    hub.gets(102, of_call(bid("4.01", 90), SideChange::Unchanged));
    assert_eq!(held(&hub).unwrap().value.price, px("4.01"));
    hub.gets(103, of_call(now("4.02"), SideChange::Unchanged));
    assert_eq!(held(&hub).unwrap().value.price, px("4.02"));
    // A new epoch counts from its first value on, whatever time the provider gives it.
    hub.gets(104, of_call(bid("4.03", 95), SideChange::Unchanged));
    hub.epoch = 2;
    hub.gets(105, FeedEvent::Connected);
    hub.gets(106, of_call(bid("4.00", 80), SideChange::Unchanged));
    assert_eq!(held(&hub).unwrap().value.price, px("4.00"));

    // A time that lies ahead of the receipt does not shut out the true values that follow it.
    let mut hub = Hub::connected();
    let ahead = 3_600_000;
    hub.gets(
        0,
        of_call(bid("4.00", ahead), side("4.10", Some(10), Some(at(ahead)))),
    );
    for ms in [1_000, 2_000, 3_000] {
        hub.gets(
            ms,
            of_call(bid("3.00", ms), side("3.10", Some(10), Some(at(ms)))),
        );
    }
    assert_eq!(hub.call_at(3_000), Ok(()));
    let quote = hub.held();
    assert_eq!(quote.bid.unwrap().value.price, px("3.00"));
    assert_eq!(quote.ask.unwrap().value.price, px("3.10"));

    // The same for the other values.
    let mut hub = Hub::connected();
    for (ms, price, source) in [(51, "6000", 50), (52, "5000", 49)] {
        hub.gets(ms, with_source(last(InstrumentId::Spx, price), source));
    }
    let held = hub.book.values(&spx()).last.unwrap();
    assert_eq!((held.value.price, held.recv_ts), (px("6000"), at(51)));
}

/// The sign of life that came before the clock was set back does not speak for a quiet quote when
/// the clock comes to the old time once more.
#[test]
fn a_clock_that_is_set_back_forgets_what_was_confirmed() {
    let mut hub = live();
    hub.gets(30_000, of_call(now("4.00"), now("4.10")));
    hub.gets(100_000, FeedEvent::Alive);
    assert_eq!(hub.call_at(100_000), Ok(()));
    hub.waits(100_000);
    assert_eq!(hub.call_at(100_000), Ok(()));
    hub.waits(40_000);
    hub.waits(99_000);
    assert_eq!(hub.call_at(99_000), Err(Unqualified::Unconfirmed));
    hub.gets(99_001, FeedEvent::Alive);
    assert_eq!(hub.call_at(99_001), Ok(()));
}

/// When the clock comes to 99 s for the second time, a quote of 100 s is a minute old.
#[test]
fn a_big_step_back_of_the_clock_forgets_the_quote_that_came_after_the_new_time() {
    let mut hub = live();
    hub.gets(100_000, of_call(now("4.00"), now("4.10")));
    assert_eq!(hub.call_at(100_000), Ok(()));
    hub.waits(40_000);
    hub.waits(99_000);
    assert_eq!(hub.call_at(99_000), Err(Unqualified::SideMissing));
    hub.gets(99_001, of_call(now("4.00"), now("4.10")));
    assert_eq!(hub.call_at(99_001), Ok(()));
}

#[test]
fn a_small_step_back_of_the_clock_forgets_only_what_came_in_it() {
    let mut hub = live();
    let of_put = |bid, ask| quote(SeriesKey::Contract(put()), bid, ask);
    let all_of = |contract: ContractId| {
        let greeks = FeedEvent::Greeks {
            contract: contract.clone(),
            greeks: greeks("0.5"),
            source_ts: None,
        };
        [greeks, open_interest_of(contract, None)]
    };
    // The step goes from 100.000 s back to 99.995 s. What came at that moment itself stays.
    hub.gets(99_995, of_call(now("4.00"), now("4.10")));
    hub.gets(99_995, last(InstrumentId::Spx, "6000"));
    hub.gets(99_995, of_put(SideChange::Unchanged, now("3.10")));
    for event in all_of(call()) {
        hub.gets(99_995, event);
    }
    hub.gets(99_996, of_put(now("3.00"), SideChange::Unchanged));
    hub.gets(99_996, last(InstrumentId::Vix, "15"));
    for event in all_of(put()) {
        hub.gets(99_996, event);
    }
    hub.waits(100_000);
    hub.waits(99_995);

    let values = |key| *hub.book.values(&key);
    let kept = values(SeriesKey::Contract(call()));
    assert_eq!(hub.call_at(99_995), Ok(()));
    assert!(kept.greeks.is_some() && kept.open_interest.is_some());
    assert!(values(spx()).last.is_some());
    let gone = values(SeriesKey::Contract(put()));
    let sides = gone.quote.unwrap();
    assert!(sides.bid.is_none() && sides.ask.is_some());
    assert!(gone.greeks.is_none() && gone.open_interest.is_none());
    assert!(
        values(SeriesKey::Instrument(InstrumentId::Vix))
            .last
            .is_none()
    );
    // The other side, for once.
    hub.gets(99_996, of_put(SideChange::Unchanged, now("3.10")));
    hub.waits(99_995);
    let sides = hub.book.values(&SeriesKey::Contract(put())).quote.unwrap();
    assert!(sides.bid.is_none() && sides.ask.is_none());
}

/// A message that was received before the step and is handled after it has a receipt in the future.
#[test]
fn a_message_on_its_way_during_a_step_back_leaves_nothing_behind() {
    let mut hub = live();
    hub.gets(30_000, of_call(now("4.00"), now("4.10")));
    hub.waits(100_000);
    hub.gets_late(100_050, 40_000, of_call(now("3.00"), now("3.10")));
    // The older price does not come back either: it is known to be wrong.
    let quote = hub.held();
    assert!(quote.bid.is_none() && quote.ask.is_none());
    for ms in [40_000, 98_100, 100_050, 102_050] {
        hub.waits(ms);
        assert_eq!(hub.call_at(ms), Err(Unqualified::SideMissing));
    }
    // It is no sign of life: a quiet quote is not confirmed by it, and no feed recovers.
    let mut hub = live();
    hub.gets(80_000, of_call(now("4.00"), now("4.10")));
    hub.waits(100_000);
    assert_eq!(hub.book.quality(InstrumentId::Spx), Some(Stale));
    hub.gets_late(100_050, 90_000, FeedEvent::Alive);
    assert_eq!(hub.book.quality(InstrumentId::Spx), Some(Stale));
    for ms in [98_100, 100_050, 102_000] {
        assert_eq!(hub.call_at(ms), Err(Unqualified::Unconfirmed));
    }
    // One that came at this very moment is no such message.
    hub.gets(102_000, FeedEvent::Alive);
    assert_eq!(hub.call_at(102_000), Ok(()));
    // The other values go as the quotes do.
    let mut hub = live();
    for late in [
        last_of(SeriesKey::Contract(call()), "4.05"),
        greeks_of(call(), None),
        open_interest_of(call(), None),
    ] {
        hub.gets_late(5_010, 4_000, late);
    }
    let values = *hub.book.values(&SeriesKey::Contract(call()));
    assert_eq!(values, Values::default());
}

/// Where the book drops values, nobody can say that nothing is missing.
#[test]
fn a_step_back_of_the_clock_ends_every_stretch() {
    let vix = |hub: &Hub, ms| hub.book.live(InstrumentId::Vix, at(ms), &LIMITS);
    let price = || last(InstrumentId::Vix, "15");
    let begun = || {
        let mut hub = live();
        hub.subscribes(InstrumentId::Vix, 0);
        hub.gets(3_000, price());
        hub.gets(3_500, price());
        hub.gets(4_000, FeedEvent::Alive);
        assert!(vix(&hub, 4_000).is_some() && stretch(&hub, 4_000).is_some());
        hub
    };
    // A message on its way during the step.
    let mut hub = begun();
    let first = vix(&hub, 4_000);
    hub.gets_late(5_010, 4_000, price());
    assert_eq!(
        hub.book
            .values(&SeriesKey::Instrument(InstrumentId::Vix))
            .last,
        None
    );
    assert_eq!((vix(&hub, 4_000), stretch(&hub, 4_000)), (None, None));
    hub.gets(4_001, price());
    assert!(vix(&hub, 4_001).is_some() && vix(&hub, 4_001) != first);
    // The step itself.
    let mut hub = begun();
    hub.waits(3_999);
    assert_eq!((vix(&hub, 3_999), stretch(&hub, 3_999)), (None, None));
}

/// After the step the new time counts, and not the highest that there ever was.
#[test]
fn a_step_back_of_the_clock_is_over_when_time_goes_on() {
    let mut hub = live();
    hub.gets(30_000, of_call(now("4.00"), now("4.10")));
    hub.waits(100_000);
    hub.waits(40_000);
    hub.gets(41_000, FeedEvent::Alive);
    hub.waits(41_500);
    assert_eq!(hub.call_at(41_500), Ok(()));
}

/// A clock that jumps looks like silence, whichever way it jumps.
#[test]
fn a_clock_that_is_set_back_makes_nothing_fresh() {
    let mut hub = live();
    hub.gets(100_000, of_call(now("4.00"), now("4.10")));
    assert_eq!(hub.call_at(99_999), Ok(()));
    assert_eq!(hub.call_at(40_000), Err(Unqualified::Unconfirmed));
    assert_eq!(hub.waits(84_999), [Stale]);
    // The first messages after it carry the new time, and one side alone is not enough.
    hub.gets(40_000, of_call(now("4.00"), SideChange::Unchanged));
    assert_eq!(hub.call_at(40_000), Err(Unqualified::SideMissing));
    hub.gets(40_000, of_call(SideChange::Unchanged, now("4.10")));
    assert_eq!(hub.call_at(40_000), Ok(()));
    // The sign of life of the later time is not held against the new one.
    hub.gets(42_001, FeedEvent::Alive);
    assert_eq!(hub.call_at(42_001), Ok(()));
    assert_eq!(hub.call_at(44_002), Err(Unqualified::Unconfirmed));
}

fn greeks(delta: &str) -> Greeks {
    let reading = |text: &str| text.parse::<Reading>().ok();
    Greeks {
        delta: reading(delta),
        gamma: None,
        theta: None,
        vega: None,
        iv: None,
    }
}

/// REQ-MD-014: no message renews the age of a value that it does not carry.
#[test]
fn every_value_keeps_its_own_times() {
    let mut hub = Hub::connected();
    let source_ts = Some(at(1));
    let all = [
        of_call(side("4.00", Some(7), source_ts), SideChange::Unchanged),
        of_call(SideChange::Unchanged, now("4.10")),
        FeedEvent::Greeks {
            contract: call(),
            greeks: greeks("0.5"),
            source_ts,
        },
        open_interest_of(call(), Some(2)),
    ];
    for (ms, event) in (10..).zip(all) {
        let mut message = hub.message(ms, event);
        message.seq = u64::try_from(ms).ok();
        hub.book.apply(&message, at(ms), &LIMITS);
    }
    let values = *hub.book.values(&SeriesKey::Contract(call()));
    let bid = Timed {
        value: QuoteSide {
            price: px("4.00"),
            size: Some(Qty::new(7)),
        },
        source_ts,
        recv_ts: at(10),
        epoch: FeedEpoch(1),
        seq: Some(10),
    };
    assert_eq!(hub.held().bid, Some(bid));
    let ask = hub.held().ask.unwrap();
    assert_eq!((ask.recv_ts, ask.source_ts), (at(11), None));
    let delta = values.greeks.unwrap();
    assert_eq!((delta.value, delta.recv_ts), (greeks("0.5"), at(12)));
    assert_eq!(delta.source_ts, source_ts);
    let open_interest = values.open_interest.unwrap();
    assert_eq!(open_interest.value, Qty::new(900));
    assert_eq!(
        (open_interest.source_ts, open_interest.recv_ts),
        (Some(at(2)), at(13))
    );
    assert_eq!(values.last, None);
}

/// What the provider lists now is all that there is.
#[test]
fn a_new_list_of_contracts_takes_the_place_of_the_old_one() {
    let underlying = UnderlyingId::Spx;
    let listed = |contracts| FeedEvent::Chain {
        underlying,
        contracts,
    };
    let mut hub = live();
    hub.gets(1, listed(vec![put()]));
    assert_eq!(hub.book.listed(underlying), Some(&[put()][..]));
    // Also the one of a new epoch. An answer that was asked for before it comes too late.
    hub.epoch = 2;
    hub.gets(2, listed(vec![call()]));
    hub.epoch = 1;
    hub.gets(3, listed(vec![put()]));
    assert_eq!(hub.book.listed(underlying), Some(&[call()][..]));
}

/// At a gap the engine forgets everything but the finished bars, and until the whole state is there
/// the feed counts as not connected (10 §9, 33 §3).
#[test]
fn a_gap_forgets_every_value_until_the_whole_state_comes() {
    let mut hub = live();
    hub.gets(0, of_call(now("4.00"), now("4.10")));
    assert_eq!(hub.book.listed(UnderlyingId::Spx).unwrap().len(), 2);
    assert!(hub.gets(1, FeedEvent::Gap).is_empty());
    assert_eq!(hub.book.values(&spx()), &Values::default());
    assert_eq!(hub.book.listed(UnderlyingId::Spx), None);
    assert_eq!(hub.call_at(1), Err(Unqualified::Warming));
    hub.gets(2, of_call(now("4.00"), now("4.10")));
    assert_eq!(hub.call_at(2), Err(Unqualified::Unconfirmed));
    hub.gets(3, FeedEvent::Connected);
    assert_eq!(hub.call_at(3), Ok(()));

    // A sign of life of before says nothing about what the whole state brings.
    let mut hub = live();
    hub.gets(99_999, FeedEvent::Alive);
    hub.gets(100_000, FeedEvent::Gap);
    hub.gets(100_000, FeedEvent::Connected);
    hub.gets_late(50_000, 100_000, of_call(now("4.00"), now("4.10")));
    assert_eq!(hub.call_at(100_000), Err(Unqualified::Unconfirmed));

    // The whole state brings each value with the times that it had, also from an earlier epoch.
    let mut hub = live();
    hub.epoch = 5;
    hub.gets(100_000, FeedEvent::Gap);
    assert!(hub.gets(100_000, FeedEvent::Connected).is_empty());
    assert_eq!(hub.book.quality(InstrumentId::Spx), Some(Down));
    hub.epoch = 4;
    let ask = of_call(SideChange::Unchanged, now("4.10"));
    assert!(hub.gets_late(50_000, 100_000, ask).is_empty());
    hub.epoch = 5;
    let bid = of_call(now("4.00"), SideChange::Unchanged);
    assert!(hub.gets_late(60_000, 100_000, bid).is_empty());
    // They are no data that comes now, so the feed is not recovering. The limit is that of silence.
    let old = || last(InstrumentId::Spx, "6000");
    assert!(hub.gets_late(84_999, 100_000, old()).is_empty());
    assert_eq!(hub.call_at(100_000), Err(Unqualified::EpochChanged));
    let quote = hub.held();
    assert_eq!(quote.ask.unwrap().recv_ts, at(50_000));
    assert_eq!(quote.bid.unwrap().recv_ts, at(60_000));
    assert_eq!(hub.gets_late(85_000, 100_000, old()), [Recovering]);
}

/// 06 L3: whoever holds what was read before keeps what it was.
#[test]
fn t_a_003_what_a_reader_holds_does_not_change_with_the_book() {
    let mut hub = Hub::connected();
    let key = SeriesKey::Contract(call());
    hub.gets(0, of_call(now("4.00"), now("4.10")));
    let (values, connection) = (*hub.book.values(&key), *hub.book.connection());
    let judged = |ms| qualified(&values, &connection, at(ms), MAX_AGE);
    hub.gets(1, of_call(now("3.00"), now("3.10")));
    hub.gets(2, FeedEvent::Disconnected);
    let bid = values.quote.unwrap().bid.unwrap();
    assert_eq!(bid.value.price, px("4.00"));
    // It can be judged at any later moment, and grows old by itself.
    assert_eq!(judged(2_000), Ok(()));
    assert_eq!(judged(2_001), Err(Unqualified::Unconfirmed));
    assert_ne!(hub.book.values(&key), &values);
}

use super::grid::{Grid, has_hours_around};
use super::*;
use crate::registry::{Refusal, TradingHours};
use intellect_core::market_types::{LastPrice, QuoteSide};
use intellect_core::rule::{Input, LookAt, Primitive};
use intellect_core::scope::UnderlyingId;
use std::num::NonZeroU32;

const LIMITS: BarLimits = BarLimits {
    feed: FeedLimits {
        stale_after: Duration::from_secs(15),
        down_after: Duration::from_secs(60),
    },
    quote_max_age: Duration::from_secs(2),
};
const SECOND: i64 = 1_000_000_000;
/// Few, so that a test can write them down.
const MIN_BARS: u32 = 3;

fn utc(text: &str) -> TsNs {
    let moment: jiff::Timestamp = text.parse().unwrap();
    TsNs(moment.as_nanosecond().try_into().unwrap())
}

/// Minutes and seconds after the open of Wednesday, 2027-03-10: 09:30 in New York.
fn at(minutes: i64, seconds: i64) -> TsNs {
    let open = utc("2027-03-10T14:30:00Z");
    TsNs(open.0 + (minutes * 60 + seconds) * SECOND)
}

/// The oldest of the ten sessions before it: February 24.
fn window() -> TsNs {
    utc("2027-02-24T14:30:00Z")
}

fn px(text: &str) -> Px {
    text.parse().unwrap()
}

fn contract() -> ContractId {
    "SPXW:SPX:20270310:6000:C".parse().unwrap()
}

fn call() -> SeriesKey {
    SeriesKey::Contract(contract())
}

const SPX: SeriesKey = SeriesKey::Instrument(InstrumentId::Spx);
const SPY: SeriesKey = SeriesKey::Instrument(InstrumentId::Spy);

fn series(key: SeriesKey, time_frame: TimeFrame, basis: PriceBasis) -> BarSeries {
    BarSeries {
        key,
        time_frame,
        basis,
        provider: Provider::Tastytrade,
    }
}

fn mid_of_call(time_frame: TimeFrame) -> BarSeries {
    series(call(), time_frame, PriceBasis::Mid)
}

fn trades(key: SeriesKey, time_frame: TimeFrame) -> BarSeries {
    series(key, time_frame, PriceBasis::Trade)
}

fn two_minutes() -> BarSeries {
    mid_of_call(TimeFrame::Min2)
}

/// Open, high, low and close in one text.
fn bar(ts: TsNs, prices: &str, volume: Option<i64>, origin: BarOrigin) -> Bar {
    let prices: Vec<_> = prices.split(' ').map(px).collect();
    let [open, high, low, close] = prices[..] else {
        panic!("four prices");
    };
    Bar {
        ts,
        open,
        high,
        low,
        close,
        volume: volume.map(Qty::new),
        origin,
        partial: false,
    }
}

fn live_bar(ts: TsNs, prices: &str) -> Bar {
    bar(ts, prices, None, BarOrigin::Live)
}

fn vendor_bar(ts: TsNs, price: &str) -> Bar {
    let prices = [price; 4].join(" ");
    bar(ts, &prices, Some(5), BarOrigin::VendorHist)
}

fn side(price: &str) -> SideChange {
    let side = QuoteSide {
        price: px(price),
        size: Some(Qty::new(10)),
    };
    SideChange::Now {
        side,
        source_ts: None,
    }
}

fn sides(bid: SideChange, ask: SideChange) -> FeedEvent {
    let key = call();
    FeedEvent::Quote { key, bid, ask }
}

fn quote(bid: &str, ask: &str) -> FeedEvent {
    sides(side(bid), side(ask))
}

/// The other side keeps the time at which it came.
fn bid(price: &str) -> FeedEvent {
    sides(side(price), SideChange::Unchanged)
}

fn last(key: SeriesKey, price: &str, day_volume: Option<i64>) -> FeedEvent {
    last_of(key, price, day_volume, None)
}

/// A last price with the time that the provider gives it.
fn last_of(
    key: SeriesKey,
    price: &str,
    day_volume: Option<i64>,
    source_ts: Option<TsNs>,
) -> FeedEvent {
    let last = LastPrice {
        price: px(price),
        size: None,
        day_volume: day_volume.map(Qty::new),
    };
    FeedEvent::Last {
        key,
        last,
        source_ts,
    }
}

fn answer(series: &BarSeries, from: TsNs, to: TsNs, bars: &[Bar], complete: bool) -> FeedEvent {
    FeedEvent::Bars {
        series: series.clone(),
        from,
        to,
        bars: bars.to_vec(),
        complete,
    }
}

fn registry() -> Arc<Registry> {
    Arc::new(Registry::shipped().unwrap())
}

/// A condition reads seven bars of an hour, so one session of them is kept.
fn book() -> BarBook {
    let on_spx = LookAt::Instrument(InstrumentId::Spx);
    let catalogue = [condition(7, on_spx, &[TimeFrame::Hour1])];
    let retention = Retention::new(&catalogue, 10);
    BarBook::new(Provider::Tastytrade, registry(), retention)
}

/// The market thread with its clock.
struct Hub {
    quotes: QuoteBook,
    bars: BarBook,
    epoch: u32,
    clock: TsNs,
    /// Whether a timer calls between the messages too, once in a second.
    timer: bool,
    saved: Vec<(BarSeries, Vec<Bar>)>,
}

impl Hub {
    /// SPX and SPY are subscribed, and nothing has come.
    fn new(now: TsNs) -> Self {
        let mut hub = Self {
            quotes: QuoteBook::new(Provider::Tastytrade),
            bars: book(),
            epoch: 1,
            clock: now,
            timer: false,
            saved: Vec::new(),
        };
        for id in [InstrumentId::Spx, InstrumentId::Spy] {
            hub.quotes.subscribe(id, now).unwrap();
        }
        hub
    }

    /// The feeds of SPX and SPY are LIVE from this moment on.
    fn live_from(now: TsNs) -> Self {
        let mut hub = Self::new(now);
        hub.connects(now);
        hub
    }

    /// The connection is made in the epoch, and the feed sends what it holds of the instruments.
    fn connects(&mut self, now: TsNs) {
        self.gets_alone(now, FeedEvent::Connected);
        for underlying in [UnderlyingId::Spx, UnderlyingId::Spy] {
            let contracts = vec![contract()];
            let chain = FeedEvent::Chain {
                underlying,
                contracts,
            };
            self.gets_alone(now, chain);
            // After a silence the first price ends it, and three more make the feed LIVE.
            for _ in 0..4 {
                let key = SeriesKey::Instrument(underlying.into());
                self.gets_alone(now, last(key, "6000", None));
            }
        }
        for id in [InstrumentId::Spx, InstrumentId::Spy] {
            assert!(self.quotes.live(id, now, &LIMITS.feed).is_some());
        }
    }

    /// Live since five minutes before the open. Then the contract had a quote, and these series
    /// were followed.
    fn before_the_open(all: &[BarSeries]) -> Self {
        let mut hub = Self::live_from(at(-5, 0));
        hub.gets_alone(at(-5, 0), quote("9.00", "9.10"));
        for series in all {
            hub.bars.follow(series.clone(), &[], at(-5, 0));
        }
        hub
    }

    /// The message comes and nothing between the last one and it.
    fn gets_alone(&mut self, now: TsNs, event: FeedEvent) {
        self.gets_late(now, now, event);
    }

    /// The message came at `recv` and is handled at `now`.
    fn gets_late(&mut self, recv_ts: TsNs, now: TsNs, event: FeedEvent) {
        while self.timer && self.clock.0 + SECOND < now.0 {
            self.waits(TsNs(self.clock.0 + SECOND));
        }
        let message = FeedMessage {
            recv_ts,
            epoch: FeedEpoch(self.epoch),
            seq: None,
            event,
        };
        let closed = self.bars.advance(now, &self.quotes, &LIMITS);
        self.saved.extend(closed);
        self.quotes.apply(&message, now, &LIMITS.feed);
        let changed = self.bars.apply(&message, now, &self.quotes, &LIMITS);
        self.saved.extend(changed);
        self.clock = now;
    }

    /// The message comes, and until then the feed showed every two seconds that it lives.
    fn gets(&mut self, now: TsNs, event: FeedEvent) {
        while self.clock.0 + 2 * SECOND < now.0 {
            self.gets_alone(TsNs(self.clock.0 + 2 * SECOND), FeedEvent::Alive);
        }
        self.gets_alone(now, event);
    }

    /// The feed lives until this moment, and nothing else comes.
    fn lives_to(&mut self, now: TsNs) {
        self.gets(now, FeedEvent::Alive);
    }

    /// Only the clock goes on.
    fn waits(&mut self, now: TsNs) {
        let closed = self.bars.advance(now, &self.quotes, &LIMITS);
        self.saved.extend(closed);
        self.quotes.advance(now, &LIMITS.feed);
        self.clock = now;
    }

    fn state(&self) -> HistoryState {
        self.state_for(MIN_BARS)
    }

    fn state_for(&self, min_bars: u32) -> HistoryState {
        let (bars, quotes) = (&self.bars, &self.quotes);
        bars.history(&contract(), self.clock, min_bars, quotes, &LIMITS)
    }

    /// Whether the book knows of no missing bar from one moment to the other.
    fn has_all(&self, series: &BarSeries, from: TsNs, to: TsNs) -> bool {
        let mut spans = self.bars.series(series).unwrap().whole.iter();
        spans.any(|it| it.open.0 <= from.0 && to.0 <= it.close.0)
    }
}

/// The open, the length and the mark `partial` of so many buckets, in minutes after the open of
/// 2027-03-10.
fn buckets(series: &BarSeries, from: TsNs, count: usize) -> Vec<(i64, i64, bool)> {
    let grid = Grid::new(registry(), series);
    let minutes = |from: TsNs, to: TsNs| (to.0 - from.0) / (60 * SECOND);
    let all = std::iter::successors(grid.next(from), |it| grid.after(it));
    let shown = all.map(|it| {
        let length = minutes(it.open, it.end);
        (minutes(at(0, 0), it.open), length, grid.partial(&it))
    });
    shown.take(count).collect()
}

const DAY: i64 = 24 * 60;

#[test]
fn each_phase_of_a_day_has_a_grid_of_its_own() {
    // The shares from 04:00 to 20:00. No bar spans the open or the close of the regular session.
    let hours = buckets(&trades(SPY, TimeFrame::Hour1), at(-330, 0), 18);
    let mut expected: Vec<_> = (0..5).map(|hour| (hour * 60 - 330, 60, false)).collect();
    expected.push((-30, 30, true));
    expected.extend((0..6).map(|hour| (hour * 60, 60, false)));
    expected.push((360, 30, true));
    expected.extend((0..4).map(|hour| (390 + hour * 60, 60, false)));
    expected.push((DAY - 330, 60, false));
    assert_eq!(hours, expected);
    // The index has its regular session alone.
    let hours = buckets(&trades(SPX, TimeFrame::Hour1), at(-330, 0), 8);
    assert_eq!(hours[0], (0, 60, false));
    assert_eq!(
        hours[5..],
        [(300, 60, false), (360, 30, true), (DAY, 60, false)]
    );
    // A bucket holds its open and not its end.
    let of_index = trades(SPX, TimeFrame::Hour1);
    assert_eq!(buckets(&of_index, at(59, 59), 1), [(0, 60, false)]);
    assert_eq!(buckets(&of_index, at(60, 0), 1), [(60, 60, false)]);
}

/// No shipped calendar of an index has extended hours. One that had them would change nothing.
#[test]
fn the_hours_of_the_instrument_count_and_not_those_of_the_calendar() {
    use TradingHours::{Eth, Rth};
    let all = [(&SPY, Eth), (&SPY, Rth), (&call(), Eth)];
    let around = all.map(|(key, hours)| has_hours_around(key, hours));
    assert_eq!(around, [true, false, false]);
}

#[test]
fn an_option_has_bars_of_the_regular_session_alone() {
    let contract = "SPY:SPY:20270310:600:C".parse().unwrap();
    for (time_frame, length) in [
        (TimeFrame::Min2, 2),
        (TimeFrame::Min5, 5),
        (TimeFrame::Min15, 15),
    ] {
        let series = series(
            SeriesKey::Contract(ContractId::clone(&contract)),
            time_frame,
            PriceBasis::Mid,
        );
        let count = usize::try_from(390 / length).unwrap();
        let all = buckets(&series, at(-330, 0), count + 1);
        assert_eq!(all[0], (0, length, false));
        assert_eq!(all[count - 1], (390 - length, length, false));
        assert_eq!(all[count], (DAY, length, false));
    }
}

#[test]
fn a_day_is_one_bar_of_the_regular_session() {
    let day = trades(SPY, TimeFrame::Day1);
    let days = buckets(&day, at(-330, 0), 4);
    // Monday, March 15, opens an hour earlier: the clocks changed on the Sunday.
    let monday = 5 * DAY - 60;
    let expected = [0, DAY, 2 * DAY, monday].map(|open| (open, 390, false));
    assert_eq!(days, expected);
    // A day that closes early is a whole day too, and its hours are cut.
    let friday = utc("2027-11-26T14:30:00Z");
    assert_eq!(buckets(&day, friday, 1)[0].1, 210);
    assert!(!buckets(&day, friday, 1)[0].2);
    let hours = buckets(&trades(SPX, TimeFrame::Hour1), friday, 4);
    let lengths: Vec<_> = hours.iter().map(|it| (it.1, it.2)).collect();
    let full = (60, false);
    assert_eq!(lengths, [full, full, full, (30, true)]);
}

#[test]
fn a_mid_bar_is_built_from_the_quotes_that_qualify() {
    let mut hub = Hub::before_the_open(&[two_minutes()]);
    // What came before the open is in no bar.
    hub.gets(at(-1, 0), quote("9.00", "9.10"));
    hub.gets(at(0, 0), quote("1.00", "1.05"));
    hub.gets(at(0, 30), quote("1.10", "1.20"));
    hub.gets(at(1, 0), quote("0.90", "0.95"));
    hub.gets(at(1, 59), quote("1.00", "1.01"));
    assert!(hub.saved.is_empty());
    // The message at the end itself belongs to the next bar.
    hub.gets(at(2, 0), quote("1.00", "1.000001"));
    let first = live_bar(at(0, 0), "1.025 1.15 0.925 1.005");
    assert_eq!(hub.saved, [(two_minutes(), vec![first])]);
    hub.lives_to(at(4, 0));
    // Exactly half of a millionth is rounded away from zero.
    let second = live_bar(at(2, 0), &["1.000001"; 4].join(" "));
    assert_eq!(hub.bars.bars(&two_minutes()), [first, second]);
}

/// Scenario 33 for bars: a fresh side beside an old one is no price.
#[test]
fn a_quote_that_does_not_qualify_gives_no_price() {
    let mut hub = Hub::before_the_open(&[two_minutes()]);
    hub.gets(at(0, 1), quote("1.00", "1.10"));
    // The ask is old. These two never stood beside a fresh one.
    hub.gets(at(0, 30), bid("0.50"));
    hub.gets(at(0, 31), bid("1.06"));
    // When the bucket ends both are quiet, and the feed lives.
    hub.lives_to(at(2, 0));
    let first = live_bar(at(0, 0), "1.05 1.08 1.05 1.08");
    assert_eq!(hub.bars.bars(&two_minutes()), [first]);
    // Messages came and none was good: no bar is made up, and the bucket is a hole.
    hub.gets(at(2, 30), quote("1.20", "1.10"));
    hub.lives_to(at(4, 0));
    assert_eq!(hub.bars.bars(&two_minutes()), [first]);
    assert!(hub.has_all(&two_minutes(), at(0, 0), at(2, 0)));
    assert!(!hub.has_all(&two_minutes(), at(2, 0), at(4, 0)));
}

/// The ask is a minute old when the bid comes. Two seconds later the quote is quiet, and good. If
/// that is after the end of the bucket, it is too late for it, whenever somebody looks.
#[test]
fn a_quote_that_becomes_good_by_waiting_counts_at_the_end() {
    for (second, look, good) in [
        (57, at(2, 0), true),
        (58, at(2, 0), false),
        (58, at(2, 1), false),
    ] {
        let mut hub = Hub::before_the_open(&[two_minutes()]);
        hub.gets(at(-1, 0), quote("1.00", "1.10"));
        hub.gets(at(1, second), bid("1.02"));
        hub.gets_alone(at(1, 59), FeedEvent::Alive);
        hub.waits(look);
        let bar = live_bar(at(0, 0), "1.06 1.06 1.06 1.06");
        let expected = if good { vec![bar] } else { Vec::new() };
        assert_eq!(hub.bars.bars(&two_minutes()), expected);
        assert_eq!(hub.has_all(&two_minutes(), at(0, 0), at(2, 0)), good);
    }
}

/// The same between two quotes: the one that stood is judged once more just before the next one.
#[test]
fn a_quote_that_becomes_good_before_the_next_one_counts() {
    // The bid comes at ten seconds beside an old ask, and so does the next one.
    let prices = |alive: Option<i64>, next: i64, event| {
        let mut hub = Hub::before_the_open(&[two_minutes()]);
        hub.gets(at(-1, 0), quote("1.00", "1.10"));
        hub.gets(at(0, 10), bid("1.02"));
        if let Some(second) = alive {
            hub.gets_alone(at(0, second), FeedEvent::Alive);
        }
        hub.gets_alone(at(0, next), event);
        hub.lives_to(at(2, 0));
        hub.bars.bars(&two_minutes()).to_vec()
    };
    let both = live_bar(at(0, 0), "1.06 1.06 0.8 0.8");
    let second_alone = live_bar(at(0, 0), "0.8 0.8 0.8 0.8");
    assert_eq!(prices(Some(12), 13, bid("0.50")), [both]);
    // It comes before the next one, also when that one is good at once.
    assert_eq!(prices(Some(12), 13, quote("0.75", "0.85")), [both]);
    // Two seconds are not more than the limit, so the bid is still fresh beside the old ask.
    assert_eq!(prices(Some(12), 12, bid("0.50")), [second_alone]);
    // The next quote shows that the feed lives now, and not that it lived until now.
    assert_eq!(prices(None, 13, bid("0.50")), [second_alone]);

    // It became good in one bucket, and the next one comes in a later bucket: it counts at the end
    // of its own, and not in the other.
    let mut hub = Hub::before_the_open(&[two_minutes()]);
    hub.gets(at(-1, 0), quote("1.00", "1.10"));
    hub.gets(at(1, 50), bid("1.02"));
    hub.gets(at(2, 30), bid("0.50"));
    hub.lives_to(at(4, 0));
    let first = live_bar(at(0, 0), "1.06 1.06 1.06 1.06");
    let second = live_bar(at(2, 0), "0.8 0.8 0.8 0.8");
    assert_eq!(hub.bars.bars(&two_minutes()), [first, second]);

    // The next one closes the bucket of two minutes, and that of five minutes needs both.
    let five_minutes = mid_of_call(TimeFrame::Min5);
    let mut hub = Hub::before_the_open(&[two_minutes(), five_minutes.clone()]);
    hub.gets(at(-1, 0), quote("1.00", "1.10"));
    hub.gets(at(1, 56), bid("1.02"));
    hub.gets_alone(at(1, 59), FeedEvent::Alive);
    hub.gets_alone(at(2, 1), bid("0.50"));
    hub.lives_to(at(5, 0));
    let both = live_bar(at(0, 0), "1.06 1.06 0.8 0.8");
    assert_eq!(hub.bars.bars(&two_minutes()), [first, second]);
    assert_eq!(hub.bars.bars(&five_minutes), [both]);
}

#[test]
fn a_bucket_without_a_message_has_no_bar_and_is_no_hole() {
    let mut hub = Hub::before_the_open(&[two_minutes()]);
    hub.gets(at(-1, 0), quote("1.00", "1.10"));
    // A message that changes no side is none.
    let nothing = FeedEvent::Quote {
        key: call(),
        bid: SideChange::Unchanged,
        ask: SideChange::Unchanged,
    };
    hub.gets(at(1, 0), nothing);
    // Nor is one of an older connection.
    hub.epoch = 0;
    hub.gets_alone(at(1, 1), quote("2.00", "2.10"));
    hub.epoch = 1;
    hub.lives_to(at(2, 0));
    assert!(hub.bars.bars(&two_minutes()).is_empty() && hub.saved.is_empty());
    assert!(hub.has_all(&two_minutes(), at(0, 0), at(2, 0)));
}

/// The bar of the first two minutes, when this happens in them.
fn bar_after(happens: impl Fn(&mut Hub)) -> Option<Bar> {
    let mut hub = Hub::before_the_open(&[two_minutes()]);
    hub.gets(at(0, 5), quote("1.00", "1.10"));
    happens(&mut hub);
    hub.gets(at(1, 50), quote("1.00", "1.10"));
    hub.lives_to(at(2, 0));
    let bar = hub.bars.bars(&two_minutes()).first().copied();
    // A bucket that was not seen whole is a hole.
    let whole = hub.has_all(&two_minutes(), at(0, 0), at(2, 0));
    assert_eq!(whole, bar.is_some());
    // The next one is seen whole again.
    hub.gets(at(2, 5), quote("1.00", "1.10"));
    hub.lives_to(at(4, 0));
    let bars = hub.bars.bars(&two_minutes());
    assert_eq!(bars.last().map(|bar| bar.ts), Some(at(2, 0)));
    bar
}

#[test]
fn a_bucket_that_was_not_seen_whole_has_no_bar() {
    assert!(bar_after(|_| {}).is_some());
    // Fifteen seconds of silence are the limit, and one more is too long.
    assert!(bar_after(|hub| hub.gets_alone(at(0, 20), FeedEvent::Alive)).is_some());
    let silence = |hub: &mut Hub| {
        hub.gets_alone(at(0, 21), FeedEvent::Alive);
        for second in 22..25 {
            hub.gets_alone(at(0, second), last(SPX, "6000", None));
        }
    };
    assert_eq!(bar_after(silence), None);
    // A new connection, though the feed is LIVE at once.
    let new_epoch = |hub: &mut Hub| {
        hub.epoch = 2;
        hub.connects(at(0, 6));
    };
    assert_eq!(bar_after(new_epoch), None);
    let lost = |hub: &mut Hub| {
        hub.gets_alone(at(0, 6), FeedEvent::Disconnected);
        hub.epoch = 2;
        hub.connects(at(0, 7));
    };
    assert_eq!(bar_after(lost), None);
    let gap = |hub: &mut Hub| {
        hub.gets_alone(at(0, 6), FeedEvent::Gap);
        hub.connects(at(0, 7));
    };
    assert_eq!(bar_after(gap), None);
    // A step back of the clock. The price that shows it makes the feed LIVE again at once.
    let step_back = |hub: &mut Hub| {
        hub.gets_alone(at(0, 6), FeedEvent::Alive);
        hub.gets_alone(at(0, 5), last(SPX, "6000", None));
        assert!(hub.bars.live(InstrumentId::Spx).is_some());
    };
    assert_eq!(bar_after(step_back), None);
}

/// A clock that is set back comes to a bucket once more, and its prices of before are of another
/// time. The bars that have closed stay.
#[test]
fn a_bucket_that_runs_twice_has_the_prices_of_its_last_run_alone() {
    for second_run in [Some(quote("1.00", "1.10")), None] {
        let mut hub = Hub::before_the_open(&[two_minutes()]);
        hub.gets(at(20, 5), quote("2.00", "2.10"));
        hub.gets(at(60, 5), quote("5.00", "5.10"));
        hub.gets_alone(at(50, 0), FeedEvent::Connected);
        hub.connects(at(50, 0));
        hub.gets_alone(at(50, 0), quote("3.00", "3.10"));
        let mut bars = vec![live_bar(at(20, 0), "2.05 2.05 2.05 2.05")];
        if let Some(quote) = second_run {
            hub.gets(at(60, 30), quote);
            bars.push(live_bar(at(60, 0), "1.05 1.05 1.05 1.05"));
        }
        hub.lives_to(at(62, 0));
        assert_eq!(hub.bars.bars(&two_minutes()), bars);
        assert!(hub.has_all(&two_minutes(), at(60, 0), at(62, 0)));
    }
}

/// The end of a bucket decides, and not the moment at which somebody looks.
#[test]
fn a_feed_that_fell_silent_before_the_end_gives_no_bar() {
    for (last_sign, seen) in [(44, false), (45, true)] {
        let mut hub = Hub::before_the_open(&[two_minutes()]);
        hub.gets(at(0, 5), quote("1.00", "1.10"));
        hub.lives_to(at(1, last_sign));
        hub.waits(at(2, 14));
        assert_eq!(hub.bars.bars(&two_minutes()).len(), usize::from(seen));
        assert_eq!(hub.has_all(&two_minutes(), at(0, 0), at(2, 0)), seen);
        // Two buckets end in one call, and the second one was silent.
        hub.waits(at(4, 30));
        assert!(!hub.has_all(&two_minutes(), at(2, 0), at(4, 0)));
    }
}

#[test]
fn a_series_is_seen_from_the_moment_it_is_followed() {
    // The quote book holds a quote of the contract already.
    for (from, seen) in [(at(0, 0), true), (at(0, 1), false)] {
        let mut hub = Hub::before_the_open(&[]);
        hub.lives_to(from);
        hub.bars.follow(two_minutes(), &[], from);
        hub.gets(at(1, 0), quote("1.00", "1.10"));
        hub.lives_to(at(2, 0));
        assert_eq!(hub.bars.bars(&two_minutes()).len(), usize::from(seen));
    }
    // The same for the feed.
    for (from, seen) in [(at(0, 0), true), (at(0, 1), false)] {
        let mut hub = Hub::new(at(-1, 0));
        hub.bars.follow(two_minutes(), &[], at(-1, 0));
        hub.connects(from);
        hub.gets_alone(from, quote("1.00", "1.10"));
        hub.lives_to(at(2, 0));
        assert_eq!(hub.bars.bars(&two_minutes()).len(), usize::from(seen));
    }
    // The price that makes the feed LIVE is the first one that is seen.
    let index = trades(SPX, TimeFrame::Min1);
    let mut hub = Hub::new(at(0, 0));
    hub.bars.follow(index.clone(), &[], at(0, 0));
    let chain = FeedEvent::Chain {
        underlying: UnderlyingId::Spx,
        contracts: Vec::new(),
    };
    for event in [FeedEvent::Connected, chain, last(SPX, "6000", None)] {
        hub.gets_alone(at(0, 0), event);
    }
    hub.gets(at(0, 30), last(SPX, "6001", None));
    hub.lives_to(at(1, 0));
    let first = live_bar(at(0, 0), "6000 6001 6000 6001");
    assert_eq!(hub.bars.bars(&index), [first]);
    // A stored bar of the bucket that runs is of another run of the engine.
    let mut hub = Hub::before_the_open(&[]);
    let stored = [live_bar(at(0, 0), "1.05 1.05 1.05 1.05")];
    hub.lives_to(at(0, 0));
    hub.bars.follow(two_minutes(), &stored, at(0, 0));
    hub.lives_to(at(2, 0));
    assert!(hub.bars.bars(&two_minutes()).is_empty());
    // A second call changes nothing.
    let mut hub = Hub::before_the_open(&[two_minutes()]);
    hub.gets(at(1, 0), quote("1.00", "1.10"));
    hub.bars.follow(two_minutes(), &[], at(1, 0));
    hub.lives_to(at(2, 0));
    assert_eq!(hub.bars.bars(&two_minutes()).len(), 1);
    // Nothing is left of what nobody follows any more.
    hub.bars.unfollow(&call());
    assert!(hub.bars.bars(&two_minutes()).is_empty());
}

/// Until its first quote nobody knows whether the subscription of a contract works. Neither a bar
/// of that time nor its silence is taken for what the market did.
#[test]
fn a_contract_is_seen_from_its_first_quote_on() {
    let two = two_minutes();
    // The number of live bars after four minutes, and whether nothing is missing in the first two
    // and in the second two.
    let seen = |hub: &mut Hub| {
        hub.lives_to(at(4, 0));
        let whole = [(0, 2), (2, 4)].map(|(from, to)| hub.has_all(&two, at(from, 0), at(to, 0)));
        (hub.bars.bars(&two).len(), whole)
    };
    let not_quoted = |followed| {
        let mut hub = Hub::live_from(at(-5, 0));
        hub.lives_to(followed);
        hub.bars.follow(two.clone(), &[], followed);
        hub
    };
    // Followed at the open, and the first quote comes nearly two minutes later.
    let mut hub = not_quoted(at(0, 0));
    hub.gets(at(1, 50), quote("1.00", "1.10"));
    assert_eq!(seen(&mut hub), (0, [false, true]));
    // The bar of the provider stands there.
    let of_vendor = [vendor_bar(at(0, 0), "1")];
    hub.gets(at(4, 0), answer(&two, at(0, 0), at(2, 0), &of_vendor, true));
    assert_eq!(hub.bars.bars(&two), of_vendor);
    assert!(hub.has_all(&two, at(0, 0), at(4, 0)));
    // It comes at the open itself, or a second later. A last price is none.
    for (second, whole) in [(0, true), (1, false)] {
        let mut hub = not_quoted(at(-1, 0));
        hub.gets(at(-1, 5), last(call(), "1", Some(5)));
        hub.gets(at(0, second), quote("1.00", "1.10"));
        assert_eq!(seen(&mut hub), (usize::from(whole), [whole, true]));
    }
    // One side is enough. A message that takes both away shows none.
    for (bid, whole) in [(side("1.00"), true), (SideChange::Gone, false)] {
        let mut hub = not_quoted(at(-1, 0));
        hub.gets(at(-1, 5), sides(bid, SideChange::Gone));
        assert_eq!(seen(&mut hub), (0, [whole, whole]));
    }
    // The first message after it was followed is its own quote. One that stood before decides.
    for quoted in [true, false] {
        let mut hub = if quoted {
            Hub::before_the_open(&[])
        } else {
            Hub::live_from(at(-5, 0))
        };
        hub.lives_to(at(0, 0));
        hub.bars.follow(two.clone(), &[], at(0, 0));
        hub.gets_alone(at(0, 14), quote("1.00", "1.10"));
        assert_eq!(seen(&mut hub), (usize::from(quoted), [quoted, true]));
    }

    // A new connection has shown nothing of the contract, and its old quote proves nothing.
    let mut hub = Hub::before_the_open(std::slice::from_ref(&two));
    hub.lives_to(at(0, 0));
    hub.epoch = 2;
    hub.connects(at(0, 0));
    hub.gets(at(2, 0), quote("1.00", "1.10"));
    assert_eq!(seen(&mut hub), (1, [false, true]));
    // After a gap of a recording the quote has the time at which it once came.
    let mut hub = Hub::before_the_open(std::slice::from_ref(&two));
    hub.gets_alone(at(-4, 0), FeedEvent::Gap);
    hub.connects(at(2, 1));
    hub.gets_late(at(-1, 0), at(2, 1), quote("1.00", "1.10"));
    assert_eq!(seen(&mut hub), (0, [false, false]));
    // After a silence in the same connection it stands.
    let mut hub = Hub::before_the_open(std::slice::from_ref(&two));
    hub.gets_alone(at(-4, 0), FeedEvent::Alive);
    hub.connects(at(0, 0));
    assert_eq!(seen(&mut hub), (0, [true, true]));
}

#[test]
fn a_trade_bar_is_built_from_the_last_prices() {
    let (shares, index) = (trades(SPY, TimeFrame::Min1), trades(SPX, TimeFrame::Min1));
    let mut hub = Hub::before_the_open(&[shares.clone(), index.clone()]);
    hub.gets(at(-1, 5), last(SPY, "570", Some(1_000)));
    hub.gets(at(0, 10), last(SPY, "570.5", Some(1_200)));
    hub.gets(at(0, 20), last(SPX, "6001", None));
    hub.gets(at(0, 40), last(SPY, "569", Some(1_500)));
    // A quote is no trade.
    let of_shares = FeedEvent::Quote {
        key: SPY,
        bid: side("1"),
        ask: side("2"),
    };
    hub.gets(at(0, 41), of_shares);
    // Neither is a price of zero, and a bucket with nothing better is a hole.
    hub.gets(at(1, 5), last(SPY, "0", Some(1_500)));
    hub.gets(at(2, 5), last(SPY, "569.5", Some(1_500)));
    hub.lives_to(at(3, 0));
    let volume = |ts, prices, volume| bar(ts, prices, Some(volume), BarOrigin::Live);
    let expected = [
        volume(at(-2, 0), "570 570 570 570", 0),
        volume(at(0, 0), "570.5 570.5 569 569", 500),
        volume(at(2, 0), "569.5 569.5 569.5 569.5", 0),
    ];
    let bars = hub.bars.bars(&shares);
    // The volume of the first one is not known: the count before it never came.
    assert_eq!(bars[0].volume, None);
    assert_eq!(bars[0].close, expected[0].close);
    assert_eq!(bars[1..], expected[1..]);
    assert!(!hub.has_all(&shares, at(1, 0), at(2, 0)));
    // An index has no volume.
    let of_index = live_bar(at(0, 0), "6001 6001 6001 6001");
    assert_eq!(hub.bars.bars(&index), [of_index]);
}

fn volumes(hub: &Hub, series: &BarSeries) -> Vec<Option<i64>> {
    let bars = hub.bars.bars(series).iter();
    bars.map(|bar| bar.volume.map(Qty::get)).collect()
}

#[test]
fn a_volume_that_is_not_known_is_not_zero() {
    let series = trades(call(), TimeFrame::Min2);
    let mut hub = Hub::before_the_open(std::slice::from_ref(&series));
    // Before the open the count may be that of yesterday.
    hub.gets(at(-1, 0), last(call(), "1", Some(500)));
    hub.gets(at(0, 10), last(call(), "1", Some(510)));
    hub.gets(at(2, 10), last(call(), "1", Some(530)));
    // The count went down, so it is not the count of the same things.
    hub.gets(at(4, 10), last(call(), "1", Some(20)));
    hub.gets(at(6, 10), last(call(), "1", Some(27)));
    // It says nothing.
    hub.gets(at(8, 10), last(call(), "1", None));
    hub.gets(at(10, 10), last(call(), "1", Some(40)));
    hub.gets(at(12, 10), last(call(), "1", Some(41)));
    // A new connection may have missed some.
    hub.epoch = 2;
    hub.connects(at(13, 0));
    hub.gets_alone(at(13, 0), quote("1.00", "1.10"));
    hub.gets(at(14, 10), last(call(), "1", Some(60)));
    hub.gets(at(16, 10), last(call(), "1", Some(61)));
    hub.lives_to(at(18, 0));
    // The bar of the new connection's bucket is missing.
    let expected = [None, Some(20), None, Some(7), None, None, None, Some(1)];
    assert_eq!(volumes(&hub, &series), expected);

    // The only count of a bucket is older than its open: nothing was traded since, and that is
    // known.
    let mut hub = Hub::before_the_open(&[two_minutes()]);
    let count = last_of(call(), "1", Some(500), Some(at(1, 50)));
    hub.gets(at(2, 10), count);
    hub.gets(at(2, 20), quote("1.00", "1.10"));
    hub.lives_to(at(4, 0));
    assert_eq!(volumes(&hub, &two_minutes()), [Some(0)]);
}

#[test]
fn a_mid_bar_has_the_volume_of_its_contract() {
    let mut hub = Hub::before_the_open(&[two_minutes()]);
    hub.gets(at(0, 10), last(call(), "1", Some(500)));
    hub.gets(at(2, 10), quote("1.00", "1.10"));
    hub.gets(at(3, 0), last(call(), "3", Some(507)));
    hub.gets(at(4, 10), quote("1.00", "1.10"));
    hub.lives_to(at(6, 0));
    assert_eq!(volumes(&hub, &two_minutes()), [Some(7), Some(0)]);
    // A trade is no quote: it gives no mid, and no bar.
    assert_eq!(hub.bars.bars(&two_minutes())[0].high, px("1.05"));
    assert!(hub.has_all(&two_minutes(), at(0, 0), at(6, 0)));
}

#[test]
fn the_volume_of_a_day_begins_with_its_first_hour() {
    let (day, minute) = (trades(SPY, TimeFrame::Day1), trades(SPY, TimeFrame::Min1));
    let mut hub = Hub::live_from(at(-331, 0));
    for series in [&day, &minute] {
        hub.bars.follow(series.clone(), &[], at(-331, 0));
    }
    hub.gets(at(-330, 0), last(SPY, "570", Some(100)));
    hub.gets(at(-1, 0), last(SPY, "571", Some(1_000)));
    hub.gets(at(0, 0), last(SPY, "572", Some(1_300)));
    hub.gets(at(389, 59), last(SPY, "573", Some(9_000)));
    // After the regular close, and after the day.
    hub.gets(at(390, 0), last(SPY, "580", Some(9_500)));
    hub.gets(at(620, 0), last(SPY, "581", Some(9_600)));
    // More than on the whole day before, so that nothing but the day tells the two counts apart.
    hub.gets(at(DAY - 330, 5), last(SPY, "570", Some(10_000)));
    hub.gets(at(DAY - 329, 5), last(SPY, "570", Some(10_005)));
    hub.lives_to(at(DAY - 328, 0));
    let whole_day = bar(at(0, 0), "572 573 572 573", Some(8_000), BarOrigin::Live);
    assert_eq!(hub.bars.bars(&day), [whole_day]);
    // The first minute of a day has no count before it, and yesterday's is not taken for it.
    let first_day = [
        None,
        Some(900),
        Some(300),
        Some(7_700),
        Some(500),
        Some(100),
    ];
    let expected = [&first_day[..], &[None, Some(5)]].concat();
    assert_eq!(volumes(&hub, &minute), expected);

    // After a break the count of before is forgotten, also when it ends just as a bucket opens.
    for lost in [Some(at(1, 58)), None] {
        let mut hub = Hub::before_the_open(std::slice::from_ref(&minute));
        hub.gets(at(0, 10), last(SPY, "570", Some(1_000)));
        if let Some(lost) = lost {
            hub.gets(lost, FeedEvent::Disconnected);
        }
        hub.lives_to(at(1, 59));
        hub.epoch = 2;
        hub.connects(at(2, 0));
        hub.gets(at(2, 10), last(SPY, "570", Some(5_000)));
        hub.lives_to(at(3, 0));
        assert_eq!(volumes(&hub, &minute), [None, None]);
    }
}

#[test]
fn the_last_bar_of_a_session_is_cut_and_says_so() {
    let hours = trades(SPX, TimeFrame::Hour1);
    let mut hub = Hub::live_from(at(299, 0));
    hub.bars.follow(hours.clone(), &[], at(299, 0));
    hub.gets(at(300, 0), last(SPX, "6000", None));
    hub.gets(at(360, 0), last(SPX, "6010", None));
    // What comes after the close is in no bar of the index.
    hub.gets(at(390, 0), last(SPX, "7000", None));
    hub.lives_to(at(391, 0));
    let whole = live_bar(at(300, 0), "6000 6000 6000 6000");
    let cut = Bar {
        partial: true,
        ..live_bar(at(360, 0), "6010 6010 6010 6010")
    };
    assert_eq!(hub.bars.bars(&hours), [whole, cut]);
    // The next bucket is that of the next day, and nothing is missing up to it.
    assert!(hub.has_all(&hours, at(300, 0), at(DAY, 0)));
}

/// The same messages with a timer between them and without one.
#[test]
fn the_bars_are_the_same_however_often_time_is_told() {
    let all = [
        two_minutes(),
        mid_of_call(TimeFrame::Min5),
        trades(SPY, TimeFrame::Min1),
    ];
    let run = |timer| {
        let mut hub = Hub::before_the_open(&all);
        hub.timer = timer;
        hub.gets(at(0, 1), quote("1.00", "1.10"));
        // Each bid comes beside an old ask, and becomes good between two calls of the timer.
        hub.gets(at(1, 0), bid("0.80"));
        hub.gets(at(1, 30), bid("1.04"));
        hub.gets(at(1, 40), last(SPY, "570", Some(100)));
        hub.gets(at(4, 59), quote("1.20", "1.30"));
        hub.gets(at(5, 1), last(SPY, "571", Some(130)));
        // Silent from here on: the bucket of six minutes ends before anybody notices.
        hub.gets_alone(at(6, 14), quote("1.40", "1.50"));
        for second in 15..20 {
            hub.gets_alone(at(6, second), last(SPX, "6000", None));
            hub.gets_alone(at(6, second), last(SPY, "572", Some(140)));
        }
        hub.gets(at(9, 0), quote("1.30", "1.40"));
        hub.gets_alone(at(9, 40), FeedEvent::Alive);
        hub.gets(at(12, 0), quote("1.30", "1.40"));
        let bars = all.iter().map(|series| hub.bars.bars(series).to_vec());
        (bars.collect::<Vec<_>>(), hub)
    };
    let ((without, one), (with, other)) = (run(false), run(true));
    assert_eq!(without, with);
    assert!(without.iter().all(|bars| !bars.is_empty()));
    let first = live_bar(at(0, 0), "1.05 1.07 0.95 1.07");
    assert_eq!(without[0][0], first);
    for series in &all {
        let spans = |hub: &Hub| hub.bars.series(series).unwrap().whole.clone();
        assert_eq!(spans(&one), spans(&other));
    }
}

/// The whole state after a gap carries the times at which its values came.
#[test]
fn a_price_counts_only_in_the_bucket_in_which_it_came() {
    let shares = trades(SPY, TimeFrame::Min1);
    let mut hub = Hub::before_the_open(std::slice::from_ref(&shares));
    hub.lives_to(at(1, 1));
    hub.gets_late(at(0, 59), at(1, 1), last(SPY, "570", None));
    hub.lives_to(at(2, 0));
    assert!(hub.bars.bars(&shares).is_empty());
    assert!(hub.has_all(&shares, at(1, 0), at(2, 0)));
    // One of an older connection moves no bar.
    hub.gets(at(2, 5), last(SPY, "571", None));
    hub.epoch = 0;
    hub.gets(at(2, 7), last(SPY, "601", None));
    hub.epoch = 1;
    hub.lives_to(at(3, 0));
    let only = live_bar(at(2, 0), "571 571 571 571");
    assert_eq!(hub.bars.bars(&shares), [only]);
}

/// The quote book does not keep a price that is older than the one that it holds, and no bar takes
/// it, whatever the two have alike.
#[test]
fn a_price_that_came_out_of_order_is_in_no_bar() {
    let shares = trades(SPY, TimeFrame::Min1);
    let of = |price, count, source| last_of(SPY, price, Some(count), Some(source));
    let mut hub = Hub::before_the_open(std::slice::from_ref(&shares));
    hub.gets(at(0, 50), of("570", 1_000, at(0, 49)));
    hub.gets(at(1, 5), of("571", 1_200, at(1, 4)));
    // Another price later, and another one at the same moment.
    hub.gets(at(1, 6), of("600", 1_100, at(1, 3)));
    hub.gets_alone(at(1, 6), of("572", 1_300, at(1, 5)));
    hub.gets_alone(at(1, 6), of("601", 1_250, at(1, 4)));
    // The same one, as if it had come before the bucket.
    hub.gets_alone(at(1, 6), of("572", 1_300, at(0, 59)));
    hub.lives_to(at(2, 0));
    let first = bar(at(1, 0), "571 572 571 572", Some(300), BarOrigin::Live);
    assert_eq!(hub.bars.bars(&shares)[1..], [first]);
    // In the next bucket the one that is held comes again with an older time: it is no news.
    hub.gets(at(2, 5), of("572", 1_300, at(1, 3)));
    hub.lives_to(at(3, 0));
    assert_eq!(hub.bars.bars(&shares)[1..], [first]);
    assert!(hub.has_all(&shares, at(2, 0), at(3, 0)));
}

/// A feed that runs behind the market sends its old prices now. They are the prices of another
/// time, and delayed data never pass as live.
#[test]
fn a_price_older_than_the_bar_is_no_price_of_the_bar() {
    let (minute, day) = (trades(SPY, TimeFrame::Min1), trades(SPY, TimeFrame::Day1));
    let of = |price, count, source| last_of(SPY, price, Some(count), Some(source));
    // Four minutes behind.
    let mut hub = Hub::before_the_open(&[minute.clone(), day.clone()]);
    for second in (0..300).step_by(5) {
        let source = TsNs(at(0, second).0 - 240 * SECOND);
        hub.gets(at(0, second), of("570", 1_000 + second, source));
    }
    hub.lives_to(at(5, 0));
    assert!(hub.bars.bars(&minute).is_empty() && hub.saved.is_empty());
    assert!(!hub.bars.current(&minute));
    for from in 0..5 {
        assert!(!hub.has_all(&minute, at(from, 0), at(from + 1, 0)));
    }

    // One nanosecond before the open, and the open itself. A time after the receipt is no reason.
    let before = TsNs(at(1, 0).0 - 1);
    let mut hub = Hub::before_the_open(&[minute.clone(), day.clone()]);
    hub.gets(at(0, 5), of("569", 1_000, at(0, 4)));
    hub.gets(at(1, 1), of("600", 1_200, before));
    hub.gets(at(1, 2), of("571", 1_300, at(1, 0)));
    hub.gets(at(1, 3), of("572", 1_350, at(1, 9)));
    // Received before the bucket, and the provider names a time in it.
    hub.lives_to(at(2, 1));
    hub.gets_late(at(1, 59), at(2, 1), of("601", 1_400, at(2, 0)));
    hub.gets(at(2, 30), of("573", 1_450, at(2, 29)));
    hub.lives_to(at(3, 0));
    // What was traded until the open is in no bar, as the price is not.
    let second = bar(at(1, 0), "571 572 571 572", Some(150), BarOrigin::Live);
    let third = bar(at(2, 0), "573 573 573 573", Some(50), BarOrigin::Live);
    assert_eq!(hub.bars.bars(&minute)[1..], [second, third]);

    // The first price of a day may be the last one of the day before, with its count.
    let mut hub = Hub::before_the_open(&[minute.clone(), day.clone()]);
    hub.gets(at(0, 1), of("560", 9_000_000, at(-DAY + 389, 0)));
    hub.gets(at(0, 2), of("570", 9_500_000, at(0, 1)));
    hub.lives_to(at(1, 0));
    hub.gets(at(389, 0), of("571", 9_600_000, at(389, 0)));
    hub.lives_to(at(390, 0));
    let whole = bar(at(0, 0), "570 571 570 571", None, BarOrigin::Live);
    assert_eq!(hub.bars.bars(&day), [whole]);
    assert_eq!(volumes(&hub, &minute)[0], None);
}

/// The market thread may be behind. That changes no bar.
#[test]
fn a_quote_is_judged_at_its_receipt() {
    let mut hub = Hub::before_the_open(&[two_minutes()]);
    hub.gets(at(0, 1), quote("1.00", "1.10"));
    hub.gets_late(at(0, 10), at(0, 13), quote("2.00", "2.10"));
    hub.gets(at(0, 14), quote("1.00", "1.10"));
    hub.lives_to(at(2, 0));
    let only = live_bar(at(0, 0), "1.05 2.05 1.05 1.05");
    assert_eq!(hub.bars.bars(&two_minutes()), [only]);
}

/// The feed of the book is that of one provider, and it sends no mark.
#[test]
fn only_the_series_of_the_provider_in_use_are_built() {
    let other = BarSeries {
        provider: Provider::Ibkr,
        ..two_minutes()
    };
    let mark = series(call(), TimeFrame::Min2, PriceBasis::Mark);
    let mut hub = Hub::before_the_open(&[other.clone(), mark.clone(), two_minutes()]);
    hub.gets(at(1, 0), quote("1.00", "1.10"));
    hub.gets(at(1, 1), last(call(), "1.02", None));
    hub.lives_to(at(4, 0));
    for series in [other, mark] {
        assert!(hub.bars.bars(&series).is_empty());
        // Nobody has seen that it was quiet.
        assert!(!hub.has_all(&series, at(2, 0), at(4, 0)));
    }
    assert_eq!(hub.bars.bars(&two_minutes()).len(), 1);
}

const FRAMES: [TimeFrame; 3] = [TimeFrame::Min2, TimeFrame::Min5, TimeFrame::Min15];

/// One minute before the open, live, with a quote of the contract. Its three series are followed
/// and nothing is known of them.
fn followed() -> Hub {
    let mut hub = Hub::before_the_open(&FRAMES.map(mid_of_call));
    hub.gets(at(-1, 0), quote("1.00", "1.10"));
    hub
}

/// So many bars of the day before, from its open on.
fn yesterdays(time_frame: TimeFrame, count: i64) -> Vec<Bar> {
    let open = |bar| at(-DAY, bar * time_frame.seconds());
    (0..count).map(|bar| vendor_bar(open(bar), "1")).collect()
}

/// The provider answers for the whole window on every frame, with so many bars of two minutes.
fn filled(count: i64) -> Hub {
    let mut hub = followed();
    for time_frame in FRAMES {
        let series = mid_of_call(time_frame);
        let bars = yesterdays(time_frame, count);
        hub.gets(hub.clock, answer(&series, window(), at(0, 0), &bars, true));
    }
    hub
}

#[test]
fn t_fsm_181_a_contract_begins_without_a_history() {
    assert_eq!(followed().state(), HistoryState::Unfilled);
    // Nor does one that nobody follows have any.
    let hub = Hub::live_from(at(-5, 0));
    assert_eq!(hub.state(), HistoryState::Unfilled);
}

#[test]
fn t_fsm_183_a_whole_history_with_a_live_feed_is_complete() {
    let hub = filled(3);
    assert_eq!(hub.state(), HistoryState::Complete);
    // The number of bars is the caller's, and it counts on two minutes.
    assert_eq!(hub.state_for(4), HistoryState::ListedLate);
}

#[test]
fn t_fsm_183_every_one_of_the_conditions_is_needed() {
    // Each frame, and each end of the window, to one bucket.
    for missing in FRAMES {
        let length = missing.seconds();
        let second = TsNs(window().0 + length * SECOND);
        let last_open = at(-DAY, 390 * 60 - length);
        for (from, to, complete, state) in [
            (window(), at(0, 0), true, HistoryState::Complete),
            (second, at(0, 0), true, HistoryState::Gapped),
            (window(), last_open, true, HistoryState::Gapped),
            // Only a part of the answer.
            (window(), at(0, 0), false, HistoryState::Gapped),
        ] {
            let mut hub = followed();
            for time_frame in FRAMES {
                let series = mid_of_call(time_frame);
                let bars = yesterdays(time_frame, 3);
                let event = if time_frame == missing {
                    answer(&series, from, to, &bars, complete)
                } else {
                    answer(&series, window(), at(0, 0), &bars, true)
                };
                hub.gets(hub.clock, event);
            }
            assert_eq!(hub.state(), state, "{missing:?} from {from:?} to {to:?}");
        }
    }
    // A request that failed explains nothing.
    let mut hub = followed();
    let failed = FeedEvent::HistoryFailed {
        series: two_minutes(),
        from: window(),
        to: at(0, 0),
        problem: "no data".to_owned(),
    };
    hub.gets(hub.clock, failed);
    assert_eq!(hub.state(), HistoryState::Unfilled);
    // The feed lives, and has not shown this contract.
    let mut hub = Hub::live_from(at(-5, 0));
    for time_frame in FRAMES {
        let series = mid_of_call(time_frame);
        hub.bars.follow(series.clone(), &[], at(-5, 0));
        let bars = yesterdays(time_frame, 3);
        hub.gets(hub.clock, answer(&series, window(), at(0, 0), &bars, true));
    }
    assert_eq!(hub.state(), HistoryState::Gapped);
    hub.gets(hub.clock, quote("1.00", "1.10"));
    assert_eq!(hub.state(), HistoryState::Complete);
}

#[test]
fn t_fsm_184_a_contract_without_enough_bars_was_listed_late() {
    assert_eq!(filled(2).state(), HistoryState::ListedLate);
    assert_eq!(filled(0).state(), HistoryState::ListedLate);
}

#[test]
fn t_fsm_188_live_bars_make_up_for_a_late_listing() {
    let mut hub = filled(2);
    hub.gets(at(1, 0), quote("1.00", "1.10"));
    hub.lives_to(at(1, 59));
    assert_eq!(hub.state(), HistoryState::ListedLate);
    hub.lives_to(at(2, 0));
    assert_eq!(hub.state(), HistoryState::Complete);
}

#[test]
fn t_fsm_187_a_hole_or_a_feed_that_stops_makes_a_gap() {
    // Quotes came, and none was good.
    let mut hub = filled(3);
    hub.gets(at(0, 10), quote("1.20", "1.10"));
    hub.lives_to(at(1, 59));
    assert_eq!(hub.state(), HistoryState::Complete);
    hub.lives_to(at(2, 0));
    assert_eq!(hub.state(), HistoryState::Gapped);
    // The provider has no bar there either, and that is an answer, if it was asked for this one.
    for (from, to, state) in [
        (at(0, 1), at(2, 0), HistoryState::Gapped),
        (at(-2, 0), at(0, 0), HistoryState::Gapped),
        (at(0, 0), at(2, 0), HistoryState::Complete),
    ] {
        hub.gets(at(2, 1), answer(&two_minutes(), from, to, &[], true));
        assert_eq!(hub.state(), state);
    }

    // Silence. When data comes again the running bars have a hole, and it shows at their end.
    let mut hub = filled(3);
    hub.gets(at(0, 0), quote("1.00", "1.10"));
    hub.waits(at(0, 15));
    assert_eq!(hub.state(), HistoryState::Complete);
    hub.waits(at(0, 16));
    assert_eq!(hub.state(), HistoryState::Gapped);
    for second in 17..21 {
        hub.gets(at(0, second), last(SPX, "6000", None));
    }
    assert_eq!(hub.state(), HistoryState::Complete);
    hub.lives_to(at(2, 0));
    assert_eq!(hub.state(), HistoryState::Gapped);

    // A new connection: the contract has to be shown in it.
    let mut hub = filled(3);
    hub.epoch = 2;
    hub.connects(hub.clock);
    assert_eq!(hub.state(), HistoryState::Gapped);
    // One side is enough: at the end of the day nobody bids for many contracts.
    let ask = FeedEvent::Quote {
        key: call(),
        bid: SideChange::Gone,
        ask: side("0.05"),
    };
    hub.gets(hub.clock, ask);
    assert_eq!(hub.state(), HistoryState::Complete);
}

/// When a subscription ends, both sides are written as taken away (10 §9). From then on nobody
/// knows anything of the contract, until its next quote.
#[test]
fn t_fsm_187_a_contract_that_lost_both_sides_is_seen_from_its_next_quote_on() {
    let last_quote = |hub: &mut Hub| {
        hub.gets(at(9, 10), quote("9.00", "9.10"));
        hub.lives_to(at(12, 0));
    };
    let live = |ask| {
        let mut hub = filled(3);
        hub.gets(at(1, 0), quote("3.00", "3.10"));
        hub.gets(at(2, 10), sides(SideChange::Gone, ask));
        last_quote(&mut hub);
        // The provider answers for the buckets in which they were taken away.
        for (time_frame, from, to) in [(TimeFrame::Min2, 2, 4), (TimeFrame::Min5, 0, 5)] {
            let series = mid_of_call(time_frame);
            let nothing = answer(&series, at(from, 0), at(to, 0), &[], true);
            hub.gets_alone(at(12, 0), nothing);
        }
        hub
    };
    let one_side = live(SideChange::Unchanged);
    assert_eq!(one_side.state(), HistoryState::Complete);
    let hub = live(SideChange::Gone);
    // A replay that begins in between has the same bars.
    let mut replay = Hub::live_from(at(5, 0));
    for series in FRAMES.map(mid_of_call) {
        replay.bars.follow(series, &[], at(5, 0));
    }
    last_quote(&mut replay);
    for series in FRAMES.map(mid_of_call) {
        let mut held = hub.bars.bars(&series).to_vec();
        held.retain(|bar| at(5, 0).0 <= bar.ts.0);
        assert_eq!(replay.bars.bars(&series), held);
    }
    assert_eq!(hub.state(), HistoryState::Gapped);
}

/// A bar for every bucket of the series from one moment to another.
fn every_bar(series: &BarSeries, from: TsNs, to: TsNs) -> Vec<Bar> {
    let grid = Grid::new(registry(), series);
    let all = std::iter::successors(grid.next(from), |it| grid.after(it));
    let bars = all.take_while(|it| it.open.0 < to.0);
    bars.map(|it| vendor_bar(it.open, "1")).collect()
}

/// A new engine that finds these bars in its store.
fn restarted(stored: impl Fn(&BarSeries) -> Vec<Bar>) -> Hub {
    let mut hub = Hub::live_from(at(-5, 0));
    for series in FRAMES.map(mid_of_call) {
        hub.bars.follow(series.clone(), &stored(&series), at(-5, 0));
    }
    hub.gets(at(-1, 0), quote("1.00", "1.10"));
    hub
}

#[test]
fn t_fsm_190_after_a_restart_the_state_comes_from_the_bars_alone() {
    let every = |series: &BarSeries| every_bar(series, window(), at(0, 0));
    let hub = restarted(every);
    assert_eq!(hub.state(), HistoryState::Complete);
    // About 1,950 bars of two minutes, the figure of 11 §4.
    assert_eq!(hub.bars.bars(&two_minutes()).len(), 1_950);
    // One missing bar on one frame, wherever it is.
    for time_frame in FRAMES {
        for bar in [0, 7, usize::MAX] {
            let hub = restarted(|series| {
                let mut bars = every(series);
                if series.time_frame == time_frame {
                    bars.remove(bar.min(bars.len() - 1));
                }
                bars
            });
            assert_eq!(hub.state(), HistoryState::Gapped);
        }
    }
    assert_eq!(restarted(|_| Vec::new()).state(), HistoryState::Unfilled);

    // What the engine knew beyond the bars is gone with it: this history had an answer without
    // bars.
    let hub = filled(3);
    assert_eq!(hub.state(), HistoryState::Complete);
    let hub = restarted(|series| hub.bars.bars(series).to_vec());
    assert_eq!(hub.state(), HistoryState::Gapped);
}

/// L-08: the older product looked for bars by the number of a broker, and found none.
#[test]
fn t_l_008_the_bars_of_a_contract_are_found_by_its_identity_alone() {
    let from_text: SeriesKey = contract().to_string().parse().unwrap();
    let mut hub = Hub::live_from(at(-5, 0));
    let stored = |series: &BarSeries| every_bar(series, window(), at(0, 0));
    for series in FRAMES.map(|it| series(from_text.clone(), it, PriceBasis::Mid)) {
        hub.bars.follow(series.clone(), &stored(&series), at(-5, 0));
    }
    hub.gets(at(-1, 0), quote("1.00", "1.10"));
    assert_eq!(hub.state_for(200), HistoryState::Complete);
}

#[test]
fn r2_mid_vs_trade_bars_are_two_series() {
    // The other series come first, with a whole history. The mid of the provider in use has none.
    let beside = |others: &[BarSeries; 3]| {
        let mut hub = Hub::before_the_open(others);
        for series in FRAMES.map(mid_of_call) {
            hub.bars.follow(series, &[], hub.clock);
        }
        hub.gets(at(-1, 0), quote("1.00", "1.10"));
        for series in others {
            let bars = every_bar(series, window(), at(0, 0));
            let event = answer(series, window(), at(0, 0), &bars, true);
            hub.gets(hub.clock, event);
            assert_eq!(hub.bars.bars(series), bars);
        }
        assert_eq!(hub.state(), HistoryState::Unfilled);
        hub
    };
    let trade = FRAMES.map(|time_frame| trades(call(), time_frame));
    let mut hub = beside(&trade);
    hub.gets(at(1, 0), quote("1.00", "1.10"));
    hub.lives_to(at(5, 0));
    let five = mid_of_call(TimeFrame::Min5);
    let only = live_bar(at(0, 0), "1.05 1.05 1.05 1.05");
    assert_eq!(hub.bars.bars(&five), [only]);
    // The bars of trades have none of the mid.
    let bars = hub.bars.bars(&trade[1]);
    assert_eq!((bars.len(), bars.last().unwrap().close), (780, px("1")));
    assert_eq!(hub.state_for(1), HistoryState::Gapped);

    // Another provider is another series too.
    let other = FRAMES.map(|time_frame| BarSeries {
        provider: Provider::Ibkr,
        ..mid_of_call(time_frame)
    });
    let mut hub = beside(&other);
    let own = [vendor_bar(at(-DAY, 0), "2")];
    let event = answer(&two_minutes(), window(), at(0, 0), &own, true);
    hub.gets(hub.clock, event);
    assert_eq!(hub.bars.bars(&two_minutes()), own);
    assert!(
        hub.bars
            .bars(&other[0])
            .iter()
            .all(|bar| bar.close == px("1"))
    );
}

#[test]
fn a_bar_gives_way_only_to_an_equal_or_a_higher_origin() {
    let mut hub = Hub::before_the_open(&[two_minutes()]);
    let open = at(-DAY, 0);
    let mut comes = |origin, price: &str| {
        let bar = Bar {
            origin,
            ..vendor_bar(open, price)
        };
        hub.saved.clear();
        hub.gets(hub.clock, answer(&two_minutes(), open, open, &[bar], false));
        let changed = !hub.saved.is_empty();
        (changed, hub.bars.bars(&two_minutes())[0].close)
    };
    assert_eq!(comes(BarOrigin::Snapshot, "1"), (true, px("1")));
    assert_eq!(comes(BarOrigin::VendorHist, "2"), (true, px("2")));
    assert_eq!(comes(BarOrigin::Snapshot, "3"), (false, px("2")));
    assert_eq!(comes(BarOrigin::VendorHist, "4"), (true, px("4")));
    // The same bar once more is nothing to store.
    assert_eq!(comes(BarOrigin::VendorHist, "4"), (false, px("4")));
    assert_eq!(comes(BarOrigin::Live, "5"), (true, px("5")));
    assert_eq!(comes(BarOrigin::VendorHist, "6"), (false, px("5")));
}

#[test]
fn only_bars_of_the_hours_and_the_window_are_taken() {
    let mut hub = followed();
    let before = TsNs(window().0 - 120 * SECOND);
    let the_day_before = utc("2027-02-23T14:30:00Z");
    let bars = [
        the_day_before,
        before,
        window(),
        at(-DAY, -120),
        at(-DAY, 0),
        at(-DAY, 390 * 60 - 120),
        at(-DAY, 390 * 60),
        // It has not begun.
        at(0, 0),
    ];
    let bars = bars.map(|ts| vendor_bar(ts, "1"));
    let event = answer(&two_minutes(), the_day_before, at(2, 0), &bars, true);
    hub.gets(hub.clock, event);
    let kept = [bars[2], bars[4], bars[5]];
    assert_eq!(hub.saved, [(two_minutes(), kept.to_vec())]);
    assert_eq!(hub.bars.bars(&two_minutes()), kept);
    // The rest is no fault of the answer, and it reaches up to the running bucket at most.
    assert!(hub.has_all(&two_minutes(), window(), at(0, 0)));
    assert!(!hub.has_all(&two_minutes(), at(0, 0), at(2, 0)));
    // The order of the bars does not matter.
    let mut hub = followed();
    let backwards = [bars[5], bars[2], bars[4]];
    let event = answer(&two_minutes(), window(), at(0, 0), &backwards, true);
    hub.gets(hub.clock, event);
    assert_eq!(hub.bars.bars(&two_minutes()), kept);
}

#[test]
fn a_bar_that_runs_is_not_taken_from_the_provider() {
    let mut hub = followed();
    hub.lives_to(at(1, 59));
    let of_first = [vendor_bar(at(0, 0), "1")];
    let event = || answer(&two_minutes(), at(0, 0), at(2, 0), &of_first, true);
    hub.gets(at(1, 59), event());
    assert!(hub.bars.bars(&two_minutes()).is_empty());
    hub.gets(at(2, 0), event());
    assert_eq!(hub.bars.bars(&two_minutes()), of_first);
}

/// The mark `partial` follows from the grid, whatever the provider says.
#[test]
fn a_cut_bar_of_the_provider_is_marked() {
    let hours = trades(SPX, TimeFrame::Hour1);
    let mut hub = Hub::before_the_open(std::slice::from_ref(&hours));
    let wrong = Bar {
        partial: true,
        ..vendor_bar(at(-DAY + 300, 0), "1")
    };
    let bars = [wrong, vendor_bar(at(-DAY + 360, 0), "1")];
    let event = answer(&hours, at(-DAY, 0), at(0, 0), &bars, true);
    hub.gets(hub.clock, event);
    let marks: Vec<_> = hub.bars.bars(&hours).iter().map(|it| it.partial).collect();
    assert_eq!(marks, [false, true]);
}

/// The answer may come in parts, and one bar beside the grid spoils all of it.
#[test]
fn an_answer_on_another_grid_explains_nothing() {
    let mut hub = followed();
    let good = vendor_bar(at(-DAY, 0), "1");
    let beside = vendor_bar(at(-DAY, 180), "1");
    let part = |bars: &[Bar], complete| {
        let (from, to) = (at(-DAY, 0), at(0, 0));
        answer(&two_minutes(), from, to, bars, complete)
    };
    hub.gets(hub.clock, part(&[good, beside], false));
    hub.gets(hub.clock, part(&[], true));
    assert_eq!(hub.bars.bars(&two_minutes()), [good]);
    assert!(hub.has_all(&two_minutes(), at(-DAY, 0), at(-DAY, 120)));
    assert!(!hub.has_all(&two_minutes(), at(-DAY, 0), at(0, 0)));
    // The next answer is judged by itself.
    hub.gets(hub.clock, part(&[], true));
    assert!(hub.has_all(&two_minutes(), at(-DAY, 0), at(0, 0)));
    // The same when all of it comes in one message.
    let mut hub = followed();
    for time_frame in FRAMES {
        let series = mid_of_call(time_frame);
        let mut bars = yesterdays(time_frame, 3);
        bars.push(vendor_bar(at(-DAY, 3 * time_frame.seconds() + 1), "1"));
        hub.gets(hub.clock, answer(&series, window(), at(0, 0), &bars, true));
        assert!(!hub.has_all(&series, window(), at(0, 0)));
    }
    assert_eq!(hub.state(), HistoryState::Gapped);
    // What was stored on another grid does not speak against the provider.
    let mut hub = Hub::live_from(at(-5, 0));
    hub.bars.follow(two_minutes(), &[beside], at(-5, 0));
    assert!(hub.bars.bars(&two_minutes()).is_empty());
    hub.gets(hub.clock, part(&[good], true));
    assert!(hub.has_all(&two_minutes(), at(-DAY, 0), at(0, 0)));
}

/// The answers come as the provider sends them, in any order, and each one of them counts.
#[test]
fn the_order_of_the_answers_does_not_matter() {
    let two = two_minutes();
    let minute = |minutes: i64| at(-DAY, minutes * 60);
    let after = |answers: &[(i64, i64)]| {
        let mut hub = followed();
        for &(from, to) in answers {
            let event = answer(&two, minute(from), minute(to), &[], true);
            hub.gets(hub.clock, event);
        }
        let series = hub.bars.series(&two).unwrap();
        let shown = |it: &Span| [it.open, it.close].map(|it| (it.0 - minute(0).0) / (60 * SECOND));
        series.whole.iter().map(shown).collect::<Vec<_>>()
    };
    let early_and_late = [[0, 10], [20, 30]];
    assert_eq!(after(&[(20, 30), (0, 10)]), early_and_late);
    // The missing part joins both, and so does one that reaches into both.
    assert_eq!(after(&[(20, 30), (0, 10), (10, 20)]), [[0, 30]]);
    assert_eq!(after(&[(20, 30), (0, 10), (4, 26)]), [[0, 30]]);
    // One that touches only the later one.
    assert_eq!(after(&[(20, 30), (0, 10), (16, 20)]), [[0, 10], [16, 30]]);
    // One inside of what is known takes nothing away.
    assert_eq!(after(&[(0, 30), (4, 6)]), [[0, 30]]);
    // One that ends before it begins, or at once, says nothing.
    assert_eq!(after(&[(0, 10), (20, 30), (40, 4)]), early_and_late);
    assert_eq!(after(&[(0, 10), (20, 30), (14, 14)]), early_and_late);
}

/// 10 §9: after a gap a recording holds the running bar too, with all that was seen of it.
#[test]
fn a_replay_goes_on_with_the_running_bar_of_the_recording() {
    let after_a_gap = |origin, complete| {
        let mut hub = Hub::before_the_open(&[two_minutes()]);
        hub.gets(at(0, 5), quote("5.00", "5.10"));
        hub.gets_alone(at(0, 6), FeedEvent::Gap);
        hub.connects(at(1, 0));
        let running = Bar {
            origin,
            ..live_bar(at(0, 0), "1.05 1.35 1.05 1.25")
        };
        let event = answer(&two_minutes(), at(0, 0), at(2, 0), &[running], complete);
        hub.gets(at(1, 0), event);
        hub.gets(at(1, 30), quote("0.90", "1.00"));
        hub.lives_to(at(2, 0));
        hub.bars.bars(&two_minutes()).to_vec()
    };
    let joined = live_bar(at(0, 0), "1.05 1.35 0.95 0.95");
    assert_eq!(after_a_gap(BarOrigin::Live, true), [joined]);
    // A provider's own is not of the engine, and a live one by itself says nothing of the whole.
    assert!(after_a_gap(BarOrigin::VendorHist, true).is_empty());
    assert!(after_a_gap(BarOrigin::Live, false).is_empty());

    // The quote that stands counts at the end, though it came before the bucket.
    let mut hub = Hub::before_the_open(&[two_minutes()]);
    hub.gets_alone(at(0, 6), FeedEvent::Gap);
    hub.connects(at(1, 0));
    hub.gets_late(at(-1, 0), at(1, 0), quote("1.00", "1.10"));
    let running = [live_bar(at(0, 0), "1.05 1.35 1.05 1.25")];
    let event = answer(&two_minutes(), at(0, 0), at(2, 0), &running, true);
    hub.gets(at(1, 0), event);
    // A bar of a later bucket changes nothing.
    let later = [live_bar(at(4, 0), "9.00 9.00 9.00 9.00")];
    let event = answer(&two_minutes(), at(4, 0), at(6, 0), &later, true);
    hub.gets(at(1, 1), event);
    hub.lives_to(at(2, 0));
    let whole = live_bar(at(0, 0), "1.05 1.35 1.05 1.05");
    assert_eq!(hub.bars.bars(&two_minutes()), [whole]);

    // At the gap nobody bids or offers, so the whole state has no quote. What stood before the gap
    // is not the quote that stands.
    let mut hub = Hub::before_the_open(&[two_minutes()]);
    hub.gets(at(0, 5), quote("5.00", "5.10"));
    hub.gets_alone(at(0, 6), FeedEvent::Gap);
    hub.connects(at(1, 0));
    let event = answer(&two_minutes(), at(0, 0), at(2, 0), &running, true);
    hub.gets_alone(at(1, 0), event);
    hub.gets(at(1, 30), quote("0.90", "1.00"));
    hub.lives_to(at(2, 0));
    let joined = live_bar(at(0, 0), "1.05 1.35 0.95 0.95");
    assert_eq!(hub.bars.bars(&two_minutes()), [joined]);
}

/// The recorded bar says how much of it was traded before the gap. A part never stands for the
/// whole.
#[test]
fn a_replay_keeps_the_volume_of_the_running_bar() {
    let shares = trades(SPY, TimeFrame::Min1);
    let volume = |of_bar: Option<i64>, count: Option<i64>, counted: TsNs| {
        let mut hub = Hub::before_the_open(std::slice::from_ref(&shares));
        hub.gets(at(0, 10), last(SPY, "570", Some(1_000)));
        hub.gets(at(1, 10), last(SPY, "571", Some(1_200)));
        hub.gets_alone(at(1, 11), FeedEvent::Gap);
        hub.connects(at(1, 30));
        // The state has the count of the moment at which the recording goes on, and then the bar.
        hub.gets_late(counted, at(1, 30), last(SPY, "572", count));
        let running = bar(at(1, 0), "571 572 571 572", of_bar, BarOrigin::Live);
        let event = answer(&shares, at(1, 0), at(2, 0), &[running], true);
        hub.gets_alone(at(1, 30), event);
        hub.gets(at(1, 50), last(SPY, "571", Some(1_500)));
        hub.gets(at(2, 10), last(SPY, "570", Some(1_600)));
        hub.lives_to(at(3, 0));
        let bars = hub.bars.bars(&shares);
        assert_eq!(bars[1].high, px("572"));
        volumes(&hub, &shares)[1..].to_vec()
    };
    let inside = at(1, 30);
    let known = volume(Some(300), Some(1_300), inside);
    assert_eq!(known, [Some(500), Some(100)]);
    // Either of the two is not known.
    assert_eq!(volume(None, Some(1_300), inside), [None, Some(100)]);
    assert_eq!(volume(Some(300), None, inside), [None, Some(100)]);
    // A count from before the open does not make up for the volume that the bar does not know.
    assert_eq!(volume(None, Some(1_000), at(0, 50)), [None, Some(100)]);
}

/// The state may bring the quotes before the price that makes the feed LIVE. The quote that stands
/// is the same then: it becomes good by waiting, and the next one comes.
#[test]
fn a_replay_keeps_the_quote_that_stands_in_either_order_of_the_state() {
    let before = || {
        let mut hub = Hub::before_the_open(&[two_minutes()]);
        hub.gets(at(0, 5), quote("1.00", "1.10"));
        hub
    };
    let goes_on = |mut hub: Hub| {
        hub.gets(at(0, 44), bid("0.90"));
        hub.lives_to(at(2, 0));
        hub.bars.bars(&two_minutes()).to_vec()
    };
    let mut live = before();
    live.gets(at(0, 40), bid("1.02"));
    let whole = [live_bar(at(0, 0), "1.05 1.06 1 1")];
    assert_eq!(goes_on(live), whole);
    for quotes_first in [true, false] {
        let mut hub = before();
        hub.gets(at(0, 30), FeedEvent::Gap);
        let chain = FeedEvent::Chain {
            underlying: UnderlyingId::Spx,
            contracts: vec![contract()],
        };
        let price = last(SPX, "6000", None);
        let ask = sides(SideChange::Unchanged, side("1.10"));
        let mut state = [
            (at(0, 5), ask),
            (at(0, 40), bid("1.02")),
            (at(0, 40), price),
        ];
        if !quotes_first {
            state.rotate_right(1);
        }
        hub.gets_alone(at(0, 40), FeedEvent::Connected);
        hub.gets_alone(at(0, 40), chain);
        for (recv_ts, event) in state {
            hub.gets_late(recv_ts, at(0, 40), event);
        }
        let running = [live_bar(at(0, 0), "1.05 1.05 1.05 1.05")];
        let event = answer(&two_minutes(), at(0, 0), at(2, 0), &running, true);
        hub.gets_alone(at(0, 40), event);
        assert_eq!(goes_on(hub), whole, "quotes first: {quotes_first}");
    }
}

#[test]
fn a_running_bar_of_a_feed_that_is_not_live_is_not_taken_over() {
    let mut hub = Hub::before_the_open(&[two_minutes()]);
    hub.gets_alone(at(-4, 0), FeedEvent::Disconnected);
    let running = live_bar(at(0, 0), "1.05 1.35 1.05 1.25");
    let event = answer(&two_minutes(), at(0, 0), at(2, 0), &[running], true);
    hub.gets_alone(at(1, 0), event);
    hub.epoch = 2;
    hub.connects(at(1, 1));
    hub.lives_to(at(2, 0));
    assert!(hub.bars.bars(&two_minutes()).is_empty());
    // Nor is one of another provider: nobody sees how it goes on.
    let other = BarSeries {
        provider: Provider::Ibkr,
        ..two_minutes()
    };
    let mut hub = Hub::before_the_open(std::slice::from_ref(&other));
    hub.gets(
        at(1, 0),
        answer(&other, at(0, 0), at(2, 0), &[running], true),
    );
    hub.lives_to(at(2, 0));
    assert!(hub.bars.bars(&other).is_empty());
}

#[test]
fn a_series_is_current_with_the_bar_of_the_latest_bucket_alone() {
    let mut hub = followed();
    let two = two_minutes();
    assert!(!hub.bars.current(&two));
    let last_bar = vendor_bar(at(-DAY, 390 * 60 - 120), "1");
    let one_before = vendor_bar(at(-DAY, 390 * 60 - 240), "1");
    let of = |bar| answer(&two_minutes(), at(-DAY, 0), at(0, 0), &[bar], false);
    hub.gets(hub.clock, of(one_before));
    assert!(!hub.bars.current(&two));
    hub.gets(hub.clock, of(last_bar));
    assert!(hub.bars.current(&two));
    // A bucket without a bar, though nothing is missing in it.
    hub.lives_to(at(1, 59));
    assert!(hub.bars.current(&two));
    hub.lives_to(at(2, 0));
    assert!(!hub.bars.current(&two));
    hub.gets(at(3, 0), quote("1.00", "1.10"));
    hub.lives_to(at(4, 0));
    assert!(hub.bars.current(&two));
    // After a restart too.
    let stored = hub.bars.bars(&two).to_vec();
    let mut again = book();
    again.follow(two.clone(), &stored, at(5, 59));
    assert!(again.current(&two));
    let mut again = book();
    again.follow(two.clone(), &stored, at(6, 0));
    assert!(!again.current(&two));
    assert!(!again.current(&mid_of_call(TimeFrame::Min5)));
}

/// The window moves when the regular session has ended, and drops the oldest day.
#[test]
fn the_window_moves_between_two_sessions_alone() {
    let two = two_minutes();
    let mut hub = Hub::live_from(at(380, 0));
    let stored = every_bar(&two, window(), at(380, 0));
    hub.bars.follow(two.clone(), &stored, at(380, 0));
    let oldest = |hub: &Hub| hub.bars.bars(&two)[0].ts;
    hub.gets(at(388, 0), quote("1.00", "1.10"));
    hub.lives_to(at(389, 59));
    assert_eq!(oldest(&hub), window());
    hub.lives_to(at(390, 0));
    assert_eq!(oldest(&hub), utc("2027-02-25T14:30:00Z"));
    // The store is asked to delete just as much, and a restart begins with the same bars.
    let retention = Retention::new(&[], 10);
    let limit = retention.options(&registry(), UnderlyingId::Spx, at(390, 0));
    assert_eq!(limit, Ok(oldest(&hub)));
    let mut again = book();
    again.follow(two.clone(), hub.bars.bars(&two), at(390, 0));
    assert_eq!(again.bars(&two), hub.bars.bars(&two));

    // The shares go on after it, and their window moves then too. One session holds the hundred
    // bars of the longest line, and from the close on it is that of today.
    let minute = trades(SPY, TimeFrame::Min1);
    let mut hub = Hub::live_from(at(389, 0));
    let stored = every_bar(&minute, at(-2 * DAY, 0), at(389, 0));
    hub.bars.follow(minute.clone(), &stored, at(389, 0));
    for (moment, first) in [(at(389, 59), -DAY - 330), (at(390, 0), -330)] {
        hub.lives_to(moment);
        assert_eq!(hub.bars.bars(&minute)[0].ts, at(first, 0));
        let (id, frame) = (InstrumentId::Spy, TimeFrame::Min1);
        let limit = retention.underlying(&registry(), id, frame, moment, None);
        assert_eq!(limit, Ok(at(first, 0)));
    }
}

/// No figure and no condition reads the hours of the shares here. After the close the session of
/// today is over, so the store deletes its bars, and the late ones are not kept either.
#[test]
fn a_frame_that_nobody_needs_keeps_no_late_bar() {
    let hour = trades(SPY, TimeFrame::Hour1);
    let late = |retention: Retention| {
        let mut hub = Hub::live_from(at(329, 0));
        hub.bars = BarBook::new(Provider::Tastytrade, registry(), retention);
        hub.bars.follow(hour.clone(), &[], at(329, 0));
        for minutes in [335, 370, 395] {
            hub.gets(at(minutes, 0), last(SPY, "570", None));
        }
        hub.lives_to(at(450, 0));
        let ts = |bars: &[Bar]| bars.iter().map(|bar| bar.ts).collect::<Vec<_>>();
        let saved: Vec<_> = hub.saved.iter().flat_map(|(_, bars)| ts(bars)).collect();
        (ts(hub.bars.bars(&hour)), saved, hub.bars.current(&hour))
    };
    let (last_of_day, after) = (at(360, 0), at(390, 0));
    let nobody = Retention::new(&[], 10);
    let limit = nobody.underlying(
        &registry(),
        InstrumentId::Spy,
        TimeFrame::Hour1,
        at(450, 0),
        None,
    );
    assert!(after.0 < limit.unwrap().0);
    assert_eq!(late(nobody), (Vec::new(), vec![last_of_day], false));
    let on_spy = LookAt::Instrument(InstrumentId::Spy);
    let one = Retention::new(&[condition(1, on_spy, &[TimeFrame::Hour1])], 10);
    let both = vec![last_of_day, after];
    assert_eq!(late(one), (both.clone(), both, true));
}

/// An answer explains the buckets that had ended at that moment. The book may have gone further
/// before the clock was set back.
#[test]
fn an_answer_explains_nothing_beyond_the_present() {
    let two = two_minutes();
    let mut hub = Hub::before_the_open(std::slice::from_ref(&two));
    hub.gets_alone(at(-4, 0), FeedEvent::Disconnected);
    hub.waits(at(10, 0));
    hub.gets_alone(at(5, 0), FeedEvent::Disconnected);
    hub.gets_alone(at(5, 0), answer(&two, at(0, 0), at(10, 0), &[], true));
    assert!(hub.has_all(&two, at(0, 0), at(4, 0)));
    for from in [4, 6, 8] {
        assert!(!hub.has_all(&two, at(from, 0), at(from + 2, 0)));
    }
}

/// The first day of a calendar is not the first day of the market.
#[test]
fn a_calendar_that_begins_inside_the_window_proves_nothing() {
    let registry = registry();
    let first = registry.sessions(InstrumentId::Spx).next().unwrap().regular;
    let third = registry.sessions(InstrumentId::Spx).nth(2).unwrap().regular;
    let now = third.open;
    let mut hub = Hub::live_from(now);
    hub.gets(now, quote("1.00", "1.10"));
    for series in FRAMES.map(mid_of_call) {
        let bars = every_bar(&series, first.open, now);
        hub.bars.follow(series.clone(), &bars, now);
        hub.gets(now, answer(&series, first.open, now, &bars, true));
        assert_eq!(hub.bars.bars(&series).len(), bars.len());
    }
    assert_eq!(hub.state(), HistoryState::Gapped);
    let retention = Retention::new(&[], 10);
    let limit = retention.options(&registry, UnderlyingId::Spx, now);
    assert!(matches!(limit, Err(Refusal::CalendarUnknown { .. })));
    // A window that fits is no refusal. Two sessions lie before the third.
    for (sessions, fits) in [(2, true), (3, false)] {
        let retention = Retention::new(&[], sessions);
        let limit = retention.options(&registry, UnderlyingId::Spx, now);
        assert_eq!(limit.is_ok(), fits, "{sessions}");
    }
}

fn condition(warmup_bars: u32, look_at: LookAt, time_frames: &[TimeFrame]) -> Primitive {
    Primitive {
        rule_type: "ema_position".to_owned(),
        label: String::new(),
        family: String::new(),
        sentence: String::new(),
        params: Vec::new(),
        inputs: vec![Input {
            look_at,
            time_frames: time_frames.to_vec(),
        }],
        relations: Vec::new(),
        warmup_bars: NonZeroU32::new(warmup_bars).unwrap(),
        semantics: String::new(),
        since: NonZeroU32::MIN,
    }
}

const ALL_FRAMES: [TimeFrame; 8] = [
    TimeFrame::Min1,
    TimeFrame::Min2,
    TimeFrame::Min5,
    TimeFrame::Min10,
    TimeFrame::Min15,
    TimeFrame::Min30,
    TimeFrame::Hour1,
    TimeFrame::Day1,
];

/// From when on the bars of an instrument are kept at the open of 2027-03-10.
fn kept_from(catalogue: &[Primitive], id: InstrumentId, time_frame: TimeFrame) -> TsNs {
    let retention = Retention::new(catalogue, 10);
    let kept = retention.underlying(&registry(), id, time_frame, at(0, 0), None);
    kept.unwrap()
}

/// How many completed bars of regular sessions a time frame has from a moment to 2027-03-10.
fn bars_since(from: TsNs, time_frame: TimeFrame) -> usize {
    every_bar(&trades(SPX, time_frame), from, at(0, 0)).len()
}

#[test]
fn t_md_025_every_frame_keeps_what_the_longest_figure_or_condition_needs() {
    let on_vix = LookAt::Instrument(InstrumentId::Vix);
    // Four sessions have 104 bars of 15 minutes.
    let catalogue = [
        condition(105, on_vix, &[TimeFrame::Min15]),
        condition(30, on_vix, &ALL_FRAMES),
        condition(40, on_vix, &[TimeFrame::Hour1]),
    ];
    for time_frame in ALL_FRAMES {
        let figure = match time_frame {
            TimeFrame::Day1 => 21,
            TimeFrame::Min30 | TimeFrame::Hour1 => 0,
            _ => 100,
        };
        let warmup = match time_frame {
            TimeFrame::Min15 => 105,
            TimeFrame::Hour1 => 40,
            _ => 30,
        };
        for (catalogue, needed) in [(&catalogue[..], warmup.max(figure)), (&[], figure)] {
            for id in [InstrumentId::Spx, InstrumentId::Vix] {
                let from = kept_from(catalogue, id, time_frame);
                let held = bars_since(from, time_frame);
                assert!(held >= needed, "{time_frame:?}: {held} of {needed}");
                // And no session more than that.
                let next = every_bar(&trades(SPX, TimeFrame::Day1), from, at(0, 0));
                if let Some(next) = next.get(1) {
                    assert!(bars_since(next.ts, time_frame) < needed, "{time_frame:?}");
                }
            }
        }
    }
    // HV20 reads 21 closes, also when no condition needs so many.
    let days = kept_from(
        &[condition(5, on_vix, &[TimeFrame::Day1])],
        InstrumentId::Spx,
        TimeFrame::Day1,
    );
    assert_eq!(bars_since(days, TimeFrame::Day1), 21);
}

#[test]
fn t_md_025_a_longer_warm_up_lengthens_the_retention_with_no_other_change() {
    let on_spx = LookAt::Instrument(InstrumentId::Spx);
    let days = |warmup| {
        let catalogue = [condition(warmup, on_spx, &[TimeFrame::Day1])];
        bars_since(
            kept_from(&catalogue, InstrumentId::Spx, TimeFrame::Day1),
            TimeFrame::Day1,
        )
    };
    assert_eq!([days(21), days(22), days(40)], [21, 22, 40]);
    // The other frames stay as they were, and so do the options.
    let long = [condition(40, on_spx, &[TimeFrame::Day1])];
    let minute = |catalogue: &[_]| kept_from(catalogue, InstrumentId::Spx, TimeFrame::Min1);
    assert_eq!(minute(&long), minute(&[]));
    let options = |retention: Retention, id| retention.options(&registry(), id, at(0, 0));
    for id in [UnderlyingId::Spx, UnderlyingId::Spy] {
        assert_eq!(options(Retention::new(&long, 10), id), Ok(window()));
    }
    // A condition on the bars of the strike does not lengthen those of an instrument.
    let on_strike = [condition(5_000, LookAt::OptionStrike, &ALL_FRAMES)];
    assert_eq!(minute(&on_strike), minute(&[]));
    // The setting of the options counts sessions beside today's.
    let yesterday = Ok(at(-DAY, 0));
    assert_eq!(
        options(Retention::new(&[], 1), UnderlyingId::Spx),
        yesterday
    );
}

#[test]
fn t_md_025_a_condition_on_days_warms_up_from_stored_bars() {
    let on_spx = LookAt::Instrument(InstrumentId::Spx);
    let day = trades(SPX, TimeFrame::Day1);
    let retention = Retention::new(&[condition(40, on_spx, &[TimeFrame::Day1])], 10);
    let mut bars = BarBook::new(Provider::Tastytrade, registry(), retention);
    let stored = every_bar(&day, utc("2027-01-04T14:30:00Z"), at(0, 0));
    assert!(stored.len() > 40);
    bars.follow(day.clone(), &stored, at(0, 0));
    assert_eq!(bars.bars(&day), &stored[stored.len() - 40..]);
}

#[test]
fn t_md_025_the_bars_before_the_first_fill_of_a_trade_are_kept() {
    let retention = Retention::new(&[], 10);
    let registry = registry();
    let kept = |time_frame, fill| {
        let (id, now) = (InstrumentId::Spy, at(0, 0));
        let kept = retention.underlying(&registry, id, time_frame, now, fill);
        kept.unwrap()
    };
    // A fill of February 10 at 10:00. A session has 26 bars of 15 minutes, so the one before it is
    // enough. The hours of the shares before that session are kept with it.
    let fill = Some(utc("2027-02-10T15:00:00Z"));
    let from = utc("2027-02-09T09:00:00Z");
    assert_eq!(kept(TimeFrame::Min15, fill), from);
    for time_frame in ALL_FRAMES {
        let others = kept(time_frame, None);
        assert!(from.0 < others.0 || time_frame == TimeFrame::Day1);
        if time_frame != TimeFrame::Min15 {
            assert_eq!(kept(time_frame, fill), others);
        }
    }
    // A fill of today shortens nothing.
    let today = Some(at(0, 0));
    assert_eq!(kept(TimeFrame::Min15, today), kept(TimeFrame::Min15, None));
}

#[test]
fn t_md_025_a_need_that_the_calendar_cannot_prove_is_refused() {
    let on_spx = LookAt::Instrument(InstrumentId::Spx);
    let registry = registry();
    let known = registry.sessions(InstrumentId::Spx);
    let known = known.filter(|session| session.regular.open.0 < at(0, 0).0);
    let known = u32::try_from(known.count()).unwrap();
    let kept = |warmup| {
        let catalogue = [condition(warmup, on_spx, &[TimeFrame::Day1])];
        let retention = Retention::new(&catalogue, 10);
        let (id, day) = (InstrumentId::Spx, TimeFrame::Day1);
        retention.underlying(&registry, id, day, at(0, 0), None)
    };
    let first = registry.sessions(InstrumentId::Spx).next().unwrap();
    let last = registry.sessions(InstrumentId::Spx).next_back().unwrap();
    assert_eq!(kept(known), Ok(first.regular.open));
    let refusal = Refusal::CalendarUnknown {
        instrument: InstrumentId::Spx,
        from: first.date,
        to: last.date,
    };
    assert_eq!(kept(known + 1), Err(refusal));
}

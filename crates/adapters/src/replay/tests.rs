//! T-RSH-002, the reading. Times are whole seconds, so that a case can be read at one look.

use super::*;
use intellect_core::contract::ContractId;
use intellect_core::enums::BarOrigin;
use intellect_core::market_types::SideChange::{Gone, Unchanged};
use intellect_core::market_types::{
    Bar, BarSeries, FeedEpoch, FeedEvent, Greeks, LastPrice, PriceBasis, Provider, QuoteSide,
    SideChange,
};
use intellect_core::num::{Px, Qty};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::InstrumentId;
use intellect_core::time::{Clock, MonoNs, TsNs};

const SECOND: i64 = 1_000_000_000;
const CALL: &str = "SPXW:SPX:20270310:5990:C";
const PUT: &str = "SPXW:SPX:20270310:5990:P";
/// A strike that is listed during the day.
const LATER: &str = "SPXW:SPX:20270310:6010:C";

fn ts(second: i64) -> TsNs {
    TsNs(second * SECOND)
}

fn key(text: &str) -> SeriesKey {
    text.parse().unwrap()
}

fn declared() -> FeedCapabilities {
    FeedCapabilities {
        provider: Provider::Synthetic,
        option_quotes: true,
        side_times: true,
        greeks: true,
        max_series: None,
        instruments: vec![InstrumentId::Spx, InstrumentId::Vix],
        sequence: false,
        history: vec![PriceBasis::Mid],
        expired_history: false,
    }
}

fn message(second: i64, event: FeedEvent) -> FeedMessage {
    FeedMessage {
        recv_ts: ts(second),
        epoch: FeedEpoch(1),
        seq: None,
        event,
    }
}

fn connected(second: i64) -> FeedMessage {
    message(second, FeedEvent::Connected)
}

fn disconnected(second: i64) -> FeedMessage {
    message(second, FeedEvent::Disconnected)
}

fn alive(second: i64) -> FeedMessage {
    message(second, FeedEvent::Alive)
}

fn gap(second: i64) -> FeedMessage {
    message(second, FeedEvent::Gap)
}

fn last(second: i64, of: &str) -> FeedMessage {
    let event = FeedEvent::Last {
        key: key(of),
        last: LastPrice {
            price: Px::from_micros(5_990_000_000),
            size: None,
            day_volume: None,
        },
        source_ts: None,
    };
    message(second, event)
}

fn now(cents: i64) -> SideChange {
    SideChange::Now {
        side: QuoteSide {
            price: Px::from_micros(cents * 10_000),
            size: Some(Qty::new(5)),
        },
        source_ts: None,
    }
}

fn quote(second: i64, of: &str, bid: SideChange, ask: SideChange) -> FeedMessage {
    let key = key(of);
    message(second, FeedEvent::Quote { key, bid, ask })
}

fn both(second: i64, of: &str) -> FeedMessage {
    quote(second, of, now(400), now(410))
}

/// Of the call. Which values the provider sent does not matter here.
fn greeks(second: i64) -> FeedMessage {
    let greeks = Greeks {
        delta: None,
        gamma: None,
        theta: None,
        vega: None,
        iv: None,
    };
    let event = FeedEvent::Greeks {
        contract: CALL.parse().unwrap(),
        greeks,
        source_ts: None,
    };
    message(second, event)
}

/// Of the call.
fn open_interest(second: i64) -> FeedMessage {
    let event = FeedEvent::OpenInterest {
        contract: CALL.parse().unwrap(),
        open_interest: Qty::new(7),
        source_ts: None,
    };
    message(second, event)
}

fn chain(second: i64, contracts: &[&str]) -> FeedMessage {
    let contract = |text: &&str| text.parse::<ContractId>().unwrap();
    let event = FeedEvent::Chain {
        underlying: UnderlyingId::Spx,
        contracts: contracts.iter().map(contract).collect(),
    };
    message(second, event)
}

fn mids(of: &str) -> BarSeries {
    BarSeries {
        key: key(of),
        time_frame: TimeFrame::Min2,
        basis: PriceBasis::Mid,
        provider: Provider::Synthetic,
    }
}

fn request(series: BarSeries, from: i64, to: i64) -> HistoryRequest {
    HistoryRequest {
        series,
        from: ts(from),
        to: ts(to),
    }
}

fn answer(of: &str, from: i64, to: i64) -> FeedEvent {
    FeedEvent::Bars {
        series: mids(of),
        from: ts(from),
        to: ts(to),
        bars: vec![],
        complete: true,
    }
}

/// Bars of the call, as the recorder writes them.
fn set(second: i64, from: i64, to: i64) -> FeedMessage {
    let price = Px::from_micros(4_000_000);
    let bar = Bar {
        ts: ts(from),
        open: price,
        high: price,
        low: price,
        close: price,
        volume: None,
        origin: BarOrigin::VendorHist,
        partial: false,
    };
    let event = FeedEvent::Bars {
        series: mids(CALL),
        from: ts(from),
        to: ts(to),
        bars: vec![bar],
        complete: true,
    };
    message(second, event)
}

fn failed(from: i64, to: i64, problem: &str) -> FeedEvent {
    FeedEvent::HistoryFailed {
        series: mids(CALL),
        from: ts(from),
        to: ts(to),
        problem: problem.to_owned(),
    }
}

fn not_there(from: i64, to: i64) -> FeedEvent {
    failed(from, to, "the recording has no bars for all of this time")
}

struct Bench {
    file: Vec<FeedMessage>,
    /// How many messages of the file have come.
    given: usize,
    replay: Replay,
    clock: Arc<VirtualClock>,
}

impl Bench {
    /// The feed is stale after 15 seconds, as shipped.
    fn new(file: &[FeedMessage]) -> Self {
        let clock = Arc::new(VirtualClock::new(TsNs(77), MonoNs(0)));
        let stale_after = Duration::from_secs(15);
        let replay = Replay::new(declared(), file.to_vec(), Arc::clone(&clock), stale_after);
        Self {
            file: file.to_vec(),
            given: 0,
            replay,
            clock,
        }
    }

    fn next(&mut self) -> Option<FeedMessage> {
        match self.replay.next(Duration::MAX) {
            Next::Message(message) => {
                self.given += usize::from(self.file.get(self.given) == Some(&message));
                Some(message)
            }
            Next::Ended => None,
            Next::Nothing => panic!("a step always finds the next message"),
        }
    }

    /// Plays on until the last message of this second has come.
    fn play_to(&mut self, second: i64) -> &mut Self {
        let last = self.file.iter().rposition(|it| it.recv_ts == ts(second));
        while self.given <= last.unwrap() {
            self.next().unwrap();
        }
        self
    }

    fn ask(&mut self, from: i64, to: i64) -> &mut Self {
        self.ask_of(CALL, from, to)
    }

    fn ask_of(&mut self, of: &str, from: i64, to: i64) -> &mut Self {
        let request = request(mids(of), from, to);
        self.replay.request_history(request).unwrap();
        self
    }

    /// The second and the event of all that comes from here on and does not stand in the file.
    fn answers(&mut self) -> Vec<(i64, FeedEvent)> {
        let mut answers = Vec::new();
        loop {
            let given = self.given;
            match self.next() {
                Some(message) if self.given == given => {
                    assert_eq!(message.recv_ts, self.clock.ts_ns());
                    answers.push((message.recv_ts.0 / SECOND, message.event));
                }
                Some(_) => {}
                None => return answers,
            }
        }
    }
}

/// A sign of life in every second from one to the other, without the last.
fn lives(from: i64, to: i64) -> impl Iterator<Item = FeedMessage> {
    (from..to).map(alive)
}

/// A day that begins at 100 with the call and the put, and with the bars of the call since 0.
fn day(rest: impl IntoIterator<Item = FeedMessage>) -> Vec<FeedMessage> {
    let begin = [
        connected(100),
        chain(100, &[CALL, PUT]),
        last(100, "SPX"),
        both(100, CALL),
        both(100, PUT),
        set(100, 0, 100),
    ];
    begin.into_iter().chain(rest).collect()
}

/// A side that vanishes, two changes with one time of receipt, a clock that was set back, a
/// reconnect, a strike that is listed during the day, an answer that failed, and a pause of the
/// recorder.
fn eventful() -> Vec<FeedMessage> {
    let mut file = day([
        alive(101),
        quote(102, CALL, now(405), Unchanged),
        quote(102, CALL, now(400), Unchanged),
        quote(103, CALL, Unchanged, Gone),
        last(110, "SPX"),
        last(107, "SPX"),
        disconnected(108),
    ]);
    let second_epoch = [
        connected(111),
        chain(112, &[CALL, PUT, LATER]),
        both(113, LATER),
        message(114, failed(105, 110, "pacing")),
        gap(120),
        connected(111),
        both(139, CALL),
        last(138, "SPX"),
        set(140, 100, 140),
        alive(141),
    ];
    file.extend(second_epoch.map(|message| FeedMessage {
        epoch: FeedEpoch(2),
        ..message
    }));
    file
}

#[test]
fn t_rsh_002_every_message_comes_in_its_order_whatever_the_pace() {
    let file = eventful();
    for pace_ms in [1, 700, 1_000, 60_000] {
        let mut bench = Bench::new(&file);
        let mut told = Vec::new();
        loop {
            let before = (bench.clock.ts_ns().0, bench.clock.mono_ns().0);
            match bench.replay.next(Duration::from_millis(pace_ms)) {
                Next::Message(message) => told.push(message),
                Next::Nothing => {
                    let step = i64::try_from(pace_ms).unwrap() * 1_000_000;
                    let after = (bench.clock.ts_ns().0, bench.clock.mono_ns().0);
                    assert_eq!(after, (before.0 + step, before.1 + step));
                }
                Next::Ended => break,
            }
        }
        assert_eq!(told, file, "{pace_ms}");
        assert_eq!(bench.replay.next(Duration::MAX), Next::Ended);
    }
}

#[test]
fn t_rsh_002_the_clock_stands_where_the_message_came() {
    let mut bench = Bench::new(&eventful());
    let mut times = Vec::new();
    while bench.next().is_some() {
        let (ts, mono) = (bench.clock.ts_ns(), bench.clock.mono_ns());
        times.push((ts.0 / SECOND, mono.0 / SECOND));
    }
    let begin = [(100, 0); 6];
    let rest = [
        (101, 1),
        (102, 2),
        (102, 2),
        (103, 3),
        (110, 10),
        // The wall clock was set back. The other one never goes back.
        (107, 10),
        (108, 11),
        (111, 14),
        (112, 15),
        (113, 16),
        (114, 17),
        (120, 23),
        // The whole state was written at 140, with the bars that follow it.
        (140, 43),
        (140, 43),
        (140, 43),
        (140, 43),
        (141, 44),
    ];
    assert_eq!(times, [&begin[..], &rest].concat());
}

#[test]
fn the_clock_begins_with_the_day() {
    let bench = Bench::new(&day([alive(101)]));
    assert_eq!(bench.clock.ts_ns(), ts(100));
    assert_eq!(Bench::new(&[]).clock.ts_ns(), TsNs(77));
    // A sign of life is no part of a state, so it does not wait for what follows.
    let bench = Bench::new(&[alive(90), connected(100)]);
    assert_eq!(bench.clock.ts_ns(), ts(90));
}

/// What the engine held when the recording began had come long before. The replay has it all at once,
/// and its clock does not run through the hours before.
#[test]
fn t_rsh_002_a_whole_state_is_there_at_once_and_keeps_its_times() {
    let state = [
        connected(10),
        both(98, PUT),
        chain(20, &[CALL, PUT]),
        quote(95, CALL, now(400), Unchanged),
        quote(60, CALL, Unchanged, now(410)),
        // Nobody asks a price for it.
        quote(97, LATER, now(5), Unchanged),
        greeks(96),
        open_interest(30),
        last(99, "SPX"),
    ];
    for end in [
        // Bars, a sign of life, the loss of the connection, a newer value of what was told.
        set(100, 0, 100),
        alive(100),
        disconnected(100),
        chain(100, &[CALL]),
        last(100, "SPX"),
        quote(100, CALL, now(400), Unchanged),
        quote(100, CALL, Unchanged, now(400)),
        both(100, LATER),
        greeks(100),
        open_interest(100),
    ] {
        let rest = [end.clone(), alive(103), last(102, "SPX")];
        let mut bench = Bench::new(&[&state[..], &rest].concat());
        for place in 0..=state.len() {
            assert_eq!(bench.next().as_ref(), bench.file.get(place));
            assert_eq!(bench.clock.ts_ns(), ts(100), "{end:?}");
        }
        // From here on an earlier time is a clock that was set back.
        for second in [103, 102] {
            bench.next();
            assert_eq!(bench.clock.ts_ns(), ts(second), "{end:?}");
        }
    }
}

/// Also when the clock was set back right after the state was written, or nothing comes after it.
#[test]
fn t_rsh_002_no_value_of_a_state_is_given_before_its_time() {
    let state = [connected(10), both(98, PUT), last(99, "SPX")];
    for rest in [&[alive(97)][..], &[]] {
        let mut bench = Bench::new(&[&state[..], rest].concat());
        for _ in &state {
            bench.next();
            assert_eq!(bench.clock.ts_ns(), ts(99));
        }
        assert_eq!(bench.next().as_ref(), rest.first());
        let now = rest.first().map_or(ts(99), |it| it.recv_ts);
        assert_eq!(bench.clock.ts_ns(), now);
    }
}

#[test]
fn it_declares_what_the_recorded_feed_declared() {
    assert_eq!(Bench::new(&[]).replay.capabilities(), &declared());
}

#[test]
fn t_rsh_002_a_series_comes_from_its_place_on_whether_it_is_subscribed_or_not() {
    let mut bench = Bench::new(&eventful());
    // It takes a strike that is listed later, and gives nothing of it before its time.
    let subscribed = bench.replay.subscribe(&[key(CALL), key("SPX"), key(LATER)]);
    assert_eq!(subscribed, Ok(()));
    bench.replay.unsubscribe(&[key(CALL), key(PUT)]);
    let told: Vec<_> = std::iter::from_fn(|| bench.next()).collect();
    assert_eq!(told, bench.file);
}

#[test]
fn a_series_that_the_day_does_not_have_is_refused() {
    // It is listed, and nothing of it was recorded.
    let mut bench = Bench::new(&day([chain(101, &[CALL, PUT, LATER])]));
    for unknown in [LATER, "VIX", "SPY"] {
        let refused = Err(FeedError::UnknownSeries(key(unknown)));
        let keys = [key(CALL), key(unknown)];
        assert_eq!(bench.replay.subscribe(&keys), refused);
        let request = request(mids(unknown), 0, 1);
        assert_eq!(bench.replay.request_history(request), refused);
    }
    let refused = Err(FeedError::UnknownSeries(key("SPY")));
    assert_eq!(bench.replay.request_chain(UnderlyingId::Spy), refused);

    // Bars alone make a series known.
    let mut bench = Bench::new(&[connected(100), set(100, 0, 100)]);
    assert_eq!(bench.replay.subscribe(&[key(CALL)]), Ok(()));
}

#[test]
fn bars_that_the_feed_never_had_are_refused() {
    let mut bench = Bench::new(&day([]));
    let mut other_provider = mids(CALL);
    other_provider.provider = Provider::Ibkr;
    let mut other_basis = mids(CALL);
    other_basis.basis = PriceBasis::Trade;
    for series in [other_provider, other_basis] {
        let refused = bench.replay.request_history(request(series, 0, 1));
        assert_eq!(refused, Err(FeedError::Unsupported));
    }
    // The declaration names the bases of a contract. Of an instrument the day has what it has.
    let mut trades = mids("SPX");
    trades.basis = PriceBasis::Trade;
    let asked = bench.replay.request_history(request(trades, 0, 1));
    assert_eq!(asked, Ok(()));
}

#[test]
fn t_rsh_002_a_request_for_the_chain_gets_the_last_one_before() {
    let mut bench = Bench::new(&[
        connected(99),
        last(100, "SPX"),
        alive(101),
        chain(102, &[CALL]),
        chain(104, &[CALL, PUT]),
        gap(106),
        connected(110),
        alive(110),
        chain(112, &[PUT]),
        alive(113),
    ]);
    let mut asked = |second| {
        bench.play_to(second);
        bench.replay.request_chain(UnderlyingId::Spx).unwrap();
        let next = bench.next().unwrap();
        (next.recv_ts.0 / SECOND, next.event)
    };
    // None has come yet, so the first one of the day answers.
    assert_eq!(asked(101), (102, chain(0, &[CALL]).event));
    assert_eq!(asked(102), (102, chain(0, &[CALL]).event));
    assert_eq!(asked(104), (104, chain(0, &[CALL, PUT]).event));
    // At a gap it is forgotten.
    assert_eq!(asked(106), (110, FeedEvent::Connected));
    assert_eq!(asked(112), (112, chain(0, &[PUT]).event));
}

#[test]
fn an_answer_comes_in_the_epoch_and_at_the_time_of_its_place() {
    let mut bench = Bench::new(&eventful());
    bench.play_to(113);
    bench.replay.request_chain(UnderlyingId::Spx).unwrap();
    bench.ask(0, 100);
    for _ in 0..2 {
        let answer = bench.next().unwrap();
        let place = (answer.recv_ts, answer.epoch, answer.seq);
        assert_eq!(place, (ts(113), FeedEpoch(2), None));
    }
    // The state after a gap has values of an earlier epoch, and the connection stays in its own.
    let mut file = day([gap(101), both(100, CALL), alive(103)]);
    file[6].epoch = FeedEpoch(4);
    let mut bench = Bench::new(&file);
    bench.play_to(103).ask(0, 100);
    assert_eq!(bench.next().unwrap().epoch, FeedEpoch(4));
}

#[test]
fn t_rsh_002_sets_and_connected_time_together_answer_a_request() {
    let mut bench = Bench::new(&day(lives(101, 131)));
    bench.play_to(130);
    for (from, to) in [(0, 100), (20, 50), (0, 120), (50, 130), (130, 130)] {
        bench.ask(from, to);
        assert_eq!(bench.answers(), [(130, answer(CALL, from, to))]);
    }
    // Of the time before the bars that the engine held the day knows nothing.
    for (from, to) in [(-1, 100), (-1, 130), (-5, -4)] {
        bench.ask(from, to);
        assert_eq!(bench.answers(), [(130, not_there(from, to))]);
    }
}

#[test]
fn t_rsh_002_a_request_waits_until_the_bars_stand_before_its_place() {
    // The bars of the put come late and in two sets.
    let mut bench = Bench::new(&day([
        alive(101),
        message(102, answer(PUT, 0, 50)),
        alive(103),
        message(104, answer(PUT, 40, 100)),
        alive(105),
    ]));
    bench.play_to(101).ask_of(PUT, 10, 100);
    bench.ask_of(PUT, 10, 50).ask_of(PUT, 60, 101);
    let expected = [
        (102, answer(PUT, 10, 50)),
        (104, answer(PUT, 10, 100)),
        (104, answer(PUT, 60, 101)),
    ];
    assert_eq!(bench.answers(), expected);
}

/// When the recorded engine asked for the same span, the file has the answer already. A second one
/// would count a failure twice.
#[test]
fn a_set_with_the_span_of_the_request_is_its_answer() {
    for end in [answer(CALL, -50, 0), failed(-50, 0, "pacing")] {
        let mut bench = Bench::new(&day([alive(101), message(102, end), alive(103)]));
        bench.play_to(101).ask(-50, 0);
        assert_eq!(bench.answers(), []);
    }
}

#[test]
fn t_rsh_002_a_failure_of_the_series_fails_what_waits() {
    let failure = failed(-9, -8, "pacing");
    let mut bench = Bench::new(&day([
        alive(101),
        message(102, failure.clone()),
        alive(103),
        message(104, answer(CALL, -90, 0)),
    ]));
    bench.play_to(101).ask(-50, 0).ask(-20, 100);
    let told: Vec<_> = (0..3).map(|_| bench.next().unwrap()).collect();
    let events: Vec<_> = told.iter().map(|it| it.event.clone()).collect();
    let expected = [
        failure,
        failed(-50, 0, "pacing"),
        failed(-20, 100, "pacing"),
    ];
    assert_eq!(events, expected);
    assert!(told.iter().all(|it| it.recv_ts == ts(102)));
    // What is asked after the failure waits for the set, and other series do not fail with it.
    bench.ask(-50, 0);
    assert_eq!(bench.answers(), [(104, answer(CALL, -50, 0))]);
}

#[test]
fn a_failure_of_one_series_is_none_of_another() {
    let failure = message(102, failed(-9, -8, "pacing"));
    let bars = message(103, answer(PUT, -90, 0));
    let mut bench = Bench::new(&day([alive(101), failure, bars]));
    bench.play_to(101).ask_of(PUT, -50, 0);
    assert_eq!(bench.answers(), [(103, answer(PUT, -50, 0))]);
}

#[test]
fn t_rsh_002_a_request_fails_at_once_when_no_later_set_stands_in_the_day() {
    let mut part = set(104, -50, -30);
    if let FeedEvent::Bars { complete, .. } = &mut part.event {
        *complete = false;
    }
    let mut bench = Bench::new(&day([
        alive(101),
        set(102, -50, -40),
        message(103, answer(PUT, -50, 0)),
        part,
    ]));
    bench.play_to(101).ask(-50, -30).play_to(102);
    // The last set of the series leaves a hole. Bars of another series do not fill it, and neither
    // does a part of an answer whose end never came.
    let next = bench.next().unwrap();
    assert_eq!((next.recv_ts, next.event), (ts(102), not_there(-50, -30)));
    bench.play_to(104).ask(-45, -40).ask(-45, -39);
    let expected = [(104, answer(CALL, -45, -40)), (104, not_there(-45, -39))];
    assert_eq!(bench.answers(), expected);
    // It answers after the end of the day too.
    bench.ask(-45, -39);
    assert_eq!(bench.answers(), [(104, not_there(-45, -39))]);
}

/// The seconds from 100 on that count as covered, in a day that ends at 200 with a sign of life.
fn covered(rest: impl IntoIterator<Item = FeedMessage>) -> Vec<(i64, i64)> {
    let mut bench = Bench::new(&day(rest.into_iter().chain([alive(200)])));
    bench.play_to(200);
    let mut spans: Vec<(i64, i64)> = Vec::new();
    for second in 100..200 {
        bench.ask(second, second + 1);
        if bench.answers() == [(200, not_there(second, second + 1))] {
            continue;
        }
        match spans.last_mut() {
            Some((_, to)) if *to == second => *to += 1,
            _ => spans.push((second, second + 1)),
        }
    }
    spans
}

#[test]
fn t_rsh_002_time_without_a_connection_covers_nothing() {
    let lost = |from, to| [disconnected(from), connected(to)];
    let rest = lives(101, 120).chain(lost(120, 130));
    let rest = rest.chain(lives(131, 200));
    assert_eq!(covered(rest), [(100, 120), (130, 200)]);
    // When it stood again nothing had come for 15 seconds, so the feed was stale until something did.
    let rest = lives(101, 120).chain(lost(120, 150));
    let rest = rest.chain(lives(152, 200));
    assert_eq!(covered(rest), [(100, 120), (152, 200)]);
    // These seconds count from the last value and not from the loss.
    let rest = lives(101, 110).chain(lost(120, 122));
    let rest = rest.chain(lives(130, 200));
    assert_eq!(covered(rest), [(100, 120), (122, 124), (130, 200)]);
}

#[test]
fn t_rsh_002_time_in_which_the_feed_was_stale_covers_nothing() {
    assert_eq!(covered(lives(101, 186)), [(100, 200)]);
    assert_eq!(covered(lives(101, 185)), [(100, 199)]);
    // The feed of an instrument lives by its own value, by one of its contracts and by a sign of
    // life of the connection. A value of another instrument says nothing of it.
    let every_ten = |of: &'static str| (11..20).map(move |ten| last(ten * 10, of));
    assert_eq!(covered(every_ten("SPX")), [(100, 200)]);
    assert_eq!(covered(every_ten(PUT)), [(100, 200)]);
    assert_eq!(covered(every_ten("VIX")), [(100, 115)]);
}

#[test]
fn t_rsh_002_a_gap_covers_nothing_until_the_state_is_written_again() {
    let after = |state: &[FeedMessage]| {
        let rest = lives(101, 120).chain([gap(120)]);
        let rest = rest.chain(state.iter().cloned());
        covered(rest.chain(lives(150, 200)))
    };
    let state = |of| [connected(80), both(149, of), last(148, "SPX")];
    assert_eq!(after(&state(CALL)), [(100, 120), (150, 200)]);
    // A contract that is not in it is not recorded any more.
    assert_eq!(after(&state(PUT)), [(100, 120)]);
    // Of the two sides before the gap only the bid is in the state, so with it nothing is left.
    let bid = quote(149, CALL, now(400), Unchanged);
    let mut rest = vec![gap(120), connected(80), bid, last(148, "SPX")];
    rest.extend(lives(150, 160));
    rest.push(quote(160, CALL, Gone, Unchanged));
    let rest = lives(101, 120).chain(rest).chain(lives(161, 200));
    assert_eq!(covered(rest), [(100, 120), (150, 160)]);
    // The state can also say that the connection is lost, or say nothing of it.
    let lost = [disconnected(140), both(149, CALL), last(148, "SPX")];
    assert_eq!(after(&lost), [(100, 120)]);
    assert_eq!(after(&lost[1..]), [(100, 120)]);
}

/// When the recorded engine ends its subscription, both sides are written as taken away. What came of
/// the contract from there on nobody has recorded.
#[test]
fn t_rsh_002_the_time_after_a_contract_was_given_up_covers_nothing() {
    let among_signs_of_life = |quotes: &[FeedMessage]| {
        let mut rest: Vec<_> = lives(101, 200).chain(quotes.iter().cloned()).collect();
        rest.sort_by_key(|message| message.recv_ts.0);
        covered(rest)
    };
    let gone = quote(120, CALL, Gone, Gone);
    let taken_again = [gone.clone(), both(160, CALL)];
    assert_eq!(among_signs_of_life(&[gone]), [(100, 120)]);
    assert_eq!(among_signs_of_life(&taken_again), [(100, 120), (160, 200)]);
    let one_by_one = [
        quote(120, CALL, Gone, Unchanged),
        quote(130, CALL, Unchanged, Gone),
        quote(140, CALL, now(5), Unchanged),
    ];
    assert_eq!(among_signs_of_life(&one_by_one), [(100, 130), (140, 200)]);
}

#[test]
fn t_rsh_002_a_series_covers_nothing_before_its_first_value() {
    for first in [both(140, LATER), last(140, LATER)] {
        let rest = lives(101, 141).chain([first]).chain(lives(141, 150));
        let mut bench = Bench::new(&day(rest));
        bench.play_to(149);
        bench.ask_of(LATER, 140, 149);
        assert_eq!(bench.answers(), [(149, answer(LATER, 140, 149))]);
        bench.ask_of(LATER, 139, 149);
        let told = bench.answers();
        assert!(matches!(told[0].1, FeedEvent::HistoryFailed { .. }));
    }
}

#[test]
fn t_rsh_002_a_clock_that_was_set_back_makes_no_time_live_that_was_not() {
    // The time from 104 to 110 is there twice, and once without a connection.
    let rest = lives(101, 111).chain([disconnected(104), connected(108)]);
    assert_eq!(covered(rest.chain(lives(109, 200))), [(100, 200)]);
    // Nobody can tell any more how old the last value is, so the feed lives again with the next one.
    let rest = lives(101, 150).chain([disconnected(120), connected(121)]);
    assert_eq!(covered(rest.chain([alive(155)])), [(100, 149), (155, 170)]);
}

/// Between two messages the time goes on too, and the feed lives until it is stale.
#[test]
fn a_request_between_two_messages_counts_up_to_its_moment() {
    let mut bench = Bench::new(&day([alive(101), alive(140)]));
    bench.play_to(101);
    for (second, now, lives) in [(5, 106, true), (10, 116, true), (4, 120, false)] {
        let waited = bench.replay.next(Duration::from_secs(second));
        assert_eq!(waited, Next::Nothing);
        bench.ask(0, now);
        let next = bench.next().unwrap();
        let expected = if lives {
            answer(CALL, 0, now)
        } else {
            not_there(0, now)
        };
        assert_eq!((next.recv_ts, next.event), (ts(now), expected));
    }
}

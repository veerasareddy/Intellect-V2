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
        instruments: vec![InstrumentId::Spx, InstrumentId::Spy, InstrumentId::Vix],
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

/// The same message in the epoch after the first one.
fn later(message: FeedMessage) -> FeedMessage {
    let epoch = FeedEpoch(2);
    FeedMessage { epoch, ..message }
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
    last_at(second, of, 5_990_000_000)
}

fn last_at(second: i64, of: &str, micros: i64) -> FeedMessage {
    let event = FeedEvent::Last {
        key: key(of),
        last: LastPrice {
            price: Px::from_micros(micros),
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

/// Which values the provider sent does not matter here.
fn greeks(second: i64, of: &str) -> FeedMessage {
    let greeks = Greeks {
        delta: None,
        gamma: None,
        theta: None,
        vega: None,
        iv: None,
    };
    let event = FeedEvent::Greeks {
        contract: of.parse().unwrap(),
        greeks,
        source_ts: None,
    };
    message(second, event)
}

fn open_interest(second: i64, of: &str) -> FeedMessage {
    let event = FeedEvent::OpenInterest {
        contract: of.parse().unwrap(),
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

fn spy_chain() -> FeedEvent {
    FeedEvent::Chain {
        underlying: UnderlyingId::Spy,
        contracts: vec!["SPY:SPY:20270310:599:C".parse().unwrap()],
    }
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
    answer_of(&mids(of), from, to)
}

fn answer_of(series: &BarSeries, from: i64, to: i64) -> FeedEvent {
    FeedEvent::Bars {
        series: series.clone(),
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
    failed_of(&mids(CALL), from, to, problem)
}

fn failed_of(series: &BarSeries, from: i64, to: i64, problem: &str) -> FeedEvent {
    FeedEvent::HistoryFailed {
        series: series.clone(),
        from: ts(from),
        to: ts(to),
        problem: problem.to_owned(),
    }
}

const NOT_THERE: &str = "the recording has no bars for all of this time";

fn not_there(from: i64, to: i64) -> FeedEvent {
    failed(from, to, NOT_THERE)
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
        self.ask_for(&mids(of), from, to)
    }

    fn ask_for(&mut self, series: &BarSeries, from: i64, to: i64) -> &mut Self {
        let request = request(series.clone(), from, to);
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
fn t_rsh_002_the_state_after_every_gap_is_there_at_once() {
    let state = |second| [connected(90), both(second, CALL)];
    let mut rest = vec![gap(110)];
    rest.extend(state(95));
    rest.extend([alive(120), gap(130)]);
    rest.extend(state(99));
    rest.push(alive(140));
    let mut bench = Bench::new(&day(rest));
    let times = std::iter::from_fn(|| bench.next().map(|_| bench.clock.ts_ns().0 / SECOND));
    let after_the_first_state: Vec<_> = times.skip(6).collect();
    let expected = [110, 120, 120, 120, 130, 140, 140, 140];
    assert_eq!(after_the_first_state, expected);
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
        // Nobody asks a price for it any more.
        quote(97, LATER, now(5), Unchanged),
        quote(94, LATER, Unchanged, Gone),
        // Each of these for more than one.
        message(21, spy_chain()),
        greeks(96, CALL),
        greeks(93, PUT),
        open_interest(30, CALL),
        open_interest(31, PUT),
        last(50, "VIX"),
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
        greeks(100, CALL),
        open_interest(100, CALL),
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
        disconnected(105),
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
    // The provider still lists what it listed when the connection was lost. At a gap it is forgotten.
    assert_eq!(asked(105), (105, chain(0, &[CALL, PUT]).event));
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
fn a_request_for_the_chain_gets_that_of_its_underlying() {
    let mut bench = Bench::new(&day([message(101, spy_chain()), alive(102)]));
    bench.play_to(102);
    for (underlying, listed) in [
        (UnderlyingId::Spx, chain(0, &[CALL, PUT]).event),
        (UnderlyingId::Spy, spy_chain()),
    ] {
        bench.replay.request_chain(underlying).unwrap();
        assert_eq!(bench.answers(), [(102, listed)]);
    }
    let refused = bench.replay.request_chain(UnderlyingId::Qqq);
    assert_eq!(refused, Err(FeedError::UnknownSeries(key("QQQ"))));
}

/// The bars of one frame, one price or one provider say nothing about those of another, and neither
/// does a failure.
#[test]
fn t_rsh_002_bars_and_failures_are_of_their_own_series_only() {
    let mut asked = mids("SPX");
    asked.basis = PriceBasis::Trade;
    let [mut frame, mut basis, mut provider, mut key_of] = [(); 4].map(|()| asked.clone());
    frame.time_frame = TimeFrame::Min5;
    basis.basis = PriceBasis::Mark;
    provider.provider = Provider::Ibkr;
    key_of.key = key("VIX");
    for other in [frame, basis, provider, key_of] {
        let bars = message(102, answer_of(&other, -90, 0));
        let mut bench = Bench::new(&day([alive(101), bars, alive(103)]));
        // It does not wait for the bars of the other series, and does not take them afterwards.
        for second in [101, 103] {
            bench.play_to(second).ask_for(&asked, -50, 0);
            let next = bench.next().unwrap();
            let expected = failed_of(&asked, -50, 0, NOT_THERE);
            assert_eq!((next.recv_ts, next.event), (ts(second), expected));
        }

        // Even with the span of the request they do not end it.
        for of_other in [
            answer_of(&other, -50, 0),
            failed_of(&other, -50, 0, "pacing"),
        ] {
            let bars = message(103, answer_of(&asked, -90, 0));
            let mut bench = Bench::new(&day([alive(101), message(102, of_other), bars]));
            bench.play_to(101).ask_for(&asked, -50, 0);
            assert_eq!(bench.answers(), [(103, answer_of(&asked, -50, 0))]);
        }
    }
}

/// The finished bars outlast a gap, and so does what an engine waits for.
#[test]
fn t_rsh_002_a_gap_takes_neither_bars_nor_requests_away() {
    let bars = set(104, -90, 0);
    let rest = [alive(101), gap(102), connected(102), alive(103), bars];
    let mut bench = Bench::new(&day(rest));
    bench.play_to(101).ask(-50, 0).play_to(103).ask(0, 100);
    let expected = [(103, answer(CALL, 0, 100)), (104, answer(CALL, -50, 0))];
    assert_eq!(bench.answers(), expected);
}

/// Nobody has bars of a time that has not come. What a set names beyond its receipt it does not have.
#[test]
fn t_rsh_002_a_set_covers_no_time_after_its_receipt() {
    let bars = message(105, answer(LATER, -50, 120));
    let mut bench = Bench::new(&day(lives(101, 105).chain([bars]).chain(lives(106, 130))));
    bench
        .play_to(129)
        .ask_of(LATER, -50, 105)
        .ask_of(LATER, -50, 106);
    let too_far = failed_of(&mids(LATER), -50, 106, NOT_THERE);
    let expected = [(129, answer(LATER, -50, 105)), (129, too_far)];
    assert_eq!(bench.answers(), expected);

    // The feed is lost in the time that the set names.
    let rest = lives(102, 110).chain([disconnected(110), later(connected(210))]);
    let rest = [alive(101), set(101, 100, 220)].into_iter().chain(rest);
    let rest: Vec<_> = rest.chain(lives(211, 230).map(later)).collect();
    let mut bench = Bench::new(&day(rest.clone()));
    bench.play_to(229).ask(100, 220);
    assert_eq!(bench.answers(), [(229, not_there(100, 220))]);
    let file = day(rest.into_iter().chain([later(set(231, 90, 230))]));
    let mut bench = Bench::new(&file);
    bench.play_to(229).ask(100, 220);
    assert_eq!(bench.answers(), [(231, answer(CALL, 100, 220))]);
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
    let lost = |to, price| {
        let before = lives(101, 120).chain([disconnected(120), later(connected(to))]);
        let after = lives(to, price).chain([last(price, "SPX")]);
        covered(before.chain(after.chain(lives(price, 200)).map(later)))
    };
    assert_eq!(lost(130, 130), [(100, 120), (130, 200)]);
    // What came before the loss says nothing any more, and a sign of life is no price.
    assert_eq!(lost(122, 126), [(100, 120), (126, 200)]);
}

/// The engine builds its bars from there on, as the quote book says (08). So a time before it is not
/// covered, although something came.
#[test]
fn t_rsh_002_connected_time_begins_with_a_price_of_the_instrument() {
    let anew = |sign: FeedMessage| {
        let before = lives(101, 120).chain([disconnected(120), later(connected(120))]);
        covered(before.chain([sign].into_iter().chain(lives(131, 200)).map(later)))
    };
    for price in [last(125, "SPX"), quote(125, "SPX", now(400), now(400))] {
        assert_eq!(anew(price), [(100, 120), (125, 200)]);
    }
    for none in [
        alive(125),
        both(125, CALL),
        last(125, CALL),
        greeks(125, CALL),
        last(125, "VIX"),
        // Not valid, or not whole.
        last_at(125, "SPX", 0),
        quote(125, "SPX", now(401), now(400)),
        quote(125, "SPX", now(0), now(400)),
        quote(125, "SPX", now(400), Unchanged),
        quote(125, "SPX", Unchanged, now(400)),
        quote(125, "SPX", Gone, now(400)),
    ] {
        assert_eq!(anew(none.clone()), [(100, 120)], "{:?}", none.event);
    }

    // A value of a state that is older than the limit shows nothing of the present.
    let state_of = |price| {
        let state = [gap(120), connected(120), chain(120, &[CALL])];
        let state = state.into_iter().chain([both(119, CALL), price]);
        covered(lives(101, 120).chain(state).chain(lives(131, 200)))
    };
    assert_eq!(state_of(last(116, "SPX")), [(100, 120), (131, 200)]);
    assert_eq!(state_of(last(115, "SPX")), [(100, 120)]);
}

#[test]
fn t_rsh_002_connected_time_begins_when_the_contracts_are_listed() {
    let after_a_gap = |rest: &[FeedMessage]| {
        let state = [gap(120), connected(120), both(125, CALL), last(125, "SPX")];
        let rest = state.into_iter().chain(rest.iter().cloned());
        covered(lives(101, 120).chain(rest).chain(lives(131, 200)))
    };
    let listed = chain(127, &[CALL]);
    assert_eq!(after_a_gap(&[alive(126), listed]), [(100, 120), (127, 200)]);
    assert_eq!(after_a_gap(&[]), [(100, 120)]);
    assert_eq!(after_a_gap(&[message(126, spy_chain())]), [(100, 120)]);
    // Those of another underlying take nothing away, and neither does the loss of the connection.
    let anew = [connected(121), last(121, "SPX"), alive(131)].map(later);
    let rest = lives(101, 120).chain([message(119, spy_chain()), disconnected(120)]);
    assert_eq!(covered(rest.chain(anew)), [(100, 120), (121, 146)]);
    // The day begins without them.
    let begin = [connected(100), last(100, "SPX"), both(100, CALL)];
    let rest = [alive(100), chain(105, &[CALL]), alive(110)];
    let mut bench = Bench::new(&[&begin[..], &rest].concat());
    bench.play_to(110).ask(105, 110).ask(104, 110);
    let expected = [answer(CALL, 105, 110), not_there(104, 110)];
    assert_eq!(bench.answers(), expected.map(|event| (110, event)));

    // The VIX has none.
    let vix = BarSeries {
        basis: PriceBasis::Trade,
        ..mids("VIX")
    };
    let state = [gap(110), connected(110), last(110, "VIX")];
    let begin = [connected(100), last(100, "VIX")].into_iter();
    let file: Vec<_> = begin.chain(lives(100, 110)).chain(state).collect();
    let mut bench = Bench::new(&[&file[..], &[alive(110), alive(120)]].concat());
    bench.play_to(120);
    bench.ask_for(&vix, 100, 110).ask_for(&vix, 110, 120);
    let expected = [(100, 110), (110, 120)].map(|(from, to)| (120, answer_of(&vix, from, to)));
    assert_eq!(bench.answers(), expected);
}

/// The feed recovers then, and that takes three valid prices in a row. The one that ends the silence
/// is not counted.
#[test]
fn t_rsh_002_connected_time_begins_with_the_third_price_after_a_silence() {
    // The last sign of life before it came at 109, so the feed is stale after 124.
    let silence = |rest: &[FeedMessage]| {
        let epoch = rest.last().unwrap().epoch;
        let lives_on = lives(151, 200).map(|message| FeedMessage { epoch, ..message });
        let rest = rest.iter().cloned().chain(lives_on);
        covered(lives(101, 110).chain(rest))
    };
    let [first, second, third, fourth, fifth, sixth] =
        [140, 141, 142, 143, 144, 145].map(|at| last(at, "SPX"));
    let three = [first, second, third, fourth.clone()];
    assert_eq!(silence(&three[..3]), [(100, 124)]);
    assert_eq!(silence(&three), [(100, 124), (143, 200)]);
    let by_a_sign = [&[alive(140)], &three[1..]].concat();
    assert_eq!(silence(&by_a_sign), [(100, 124), (143, 200)]);
    // One that is not valid, or a break, and the three begin anew.
    let next = [fourth, fifth, sixth];
    let one_side = quote(142, "SPX", now(400), Unchanged);
    for between in [last_at(142, "SPX", 0), one_side, gap(142)] {
        let state = [connected(142), chain(142, &[CALL]), both(142, CALL)];
        let rest = [&three[..3], &[between], &state, &[alive(142)], &next].concat();
        assert_eq!(silence(&rest[..rest.len() - 1]), [(100, 124)]);
        assert_eq!(silence(&rest), [(100, 124), (145, 200)]);
    }
    // A quote that changes neither side says nothing of the price.
    let nothing = quote(142, "SPX", Unchanged, Unchanged);
    let rest = [&three[..3], &[nothing, three[3].clone()]].concat();
    assert_eq!(silence(&rest), [(100, 124), (143, 200)]);
    // Once it lives again, one is enough after a break.
    let breaks = [connected(148), last(149, "SPX")].map(later);
    let rest = [&three[..], &breaks].concat();
    assert_eq!(silence(&rest), [(100, 124), (143, 148), (149, 200)]);

    // It is one second longer than allowed, or it is not. The day itself begins with one too.
    let begin = [connected(100), chain(100, &[CALL]), both(100, CALL)];
    let begin = [&begin[..], &[set(100, 0, 100)]].concat();
    for (first, begins) in [(115, 115), (116, 119)] {
        let prices = (first..120).map(|second| last(second, "SPX"));
        let file: Vec<_> = begin.iter().cloned().chain(prices).collect();
        let mut bench = Bench::new(&[&file[..], &[alive(125)]].concat());
        bench.play_to(125).ask(begins, 125).ask(begins - 1, 125);
        let expected = [answer(CALL, begins, 125), not_there(begins - 1, 125)];
        assert_eq!(bench.answers(), expected.map(|event| (125, event)));
    }
}

/// The provider sends a side when it changes, and the quote book completes it with the other one
/// that it holds.
#[test]
fn t_rsh_002_a_silence_ends_with_quotes_of_one_side_too() {
    // A last price every two seconds, a side every quarter of one, and nothing from 120 to 140.
    let mut file = vec![
        connected(100),
        message(100, spy_chain()),
        quote(100, "SPY", now(59_900), now(59_910)),
    ];
    for quarter in (400..480).chain(560..2_000) {
        let recv_ts = TsNs(quarter * SECOND / 4);
        let (bid, ask) = if quarter % 2 == 0 {
            (now(59_900), Unchanged)
        } else {
            (Unchanged, now(59_910))
        };
        let last = (quarter % 8 == 0).then(|| last(0, "SPY"));
        let both = last.into_iter().chain([quote(0, "SPY", bid, ask)]);
        file.extend(both.map(|message| FeedMessage { recv_ts, ..message }));
    }
    let mut bench = Bench::new(&file);
    bench.play_to(499);
    let spy = mids("SPY");
    let [there, not_there] = [
        [(100, 134), (141, 261), (261, 381), (379, 499)],
        [(100, 135), (134, 141), (140, 260), (100, 499)],
    ];
    for (from, to) in there {
        bench.ask_for(&spy, from, to);
        assert_eq!(bench.answers(), [(499, answer_of(&spy, from, to))]);
    }
    for (from, to) in not_there {
        bench.ask_for(&spy, from, to);
        let failed = failed_of(&spy, from, to, NOT_THERE);
        assert_eq!(bench.answers(), [(499, failed)]);
    }
}

/// It holds and drops the sides as the quote book does (08).
#[test]
fn t_rsh_002_a_quote_of_one_side_is_completed_as_in_the_quote_book() {
    let bid = |second, cents| later(quote(second, "SPX", now(cents), Unchanged));
    let ask = |second, cents| later(quote(second, "SPX", Unchanged, now(cents)));
    let bid_of = |second, cents, source| {
        let SideChange::Now { side, .. } = now(cents) else {
            unreachable!();
        };
        let source_ts = Some(ts(source));
        let bid = SideChange::Now { side, source_ts };
        later(quote(second, "SPX", bid, Unchanged))
    };
    let old = |second, bid, ask| quote(second, "SPX", bid, ask);
    let gone = |second| later(quote(second, "SPX", Gone, Unchanged));

    // When the time counts again after a new epoch at 120.
    let begins = |rest: &[FeedMessage]| {
        let before = lives(101, 119).chain([old(119, now(390), now(410))]);
        let before = before.chain([disconnected(120)]);
        let after = lives(131, 200).map(later);
        let spans = covered(before.chain(rest.iter().cloned()).chain(after));
        assert_eq!(spans[0], (100, 120));
        spans.get(1).map(|(from, _)| *from)
    };
    let connects = || later(connected(120));
    for (rest, expected) in [
        // The other side is of the epoch before.
        (vec![bid(125, 400)], None),
        (vec![bid(125, 400), ask(126, 400)], Some(126)),
        (vec![ask(125, 400), bid(126, 400)], Some(126)),
        // The two do not fit, or one is no price.
        (vec![bid(125, 401), ask(126, 400), ask(127, 401)], Some(127)),
        (vec![bid(125, 0), ask(126, 400), bid(127, 400)], Some(127)),
        // One vanishes.
        (
            vec![bid(125, 401), ask(126, 400), gone(127), ask(128, 410)],
            None,
        ),
        // What comes late of the epoch before changes nothing.
        (
            vec![bid(125, 400), old(126, Gone, Gone), ask(127, 400)],
            Some(127),
        ),
        (
            vec![bid(125, 400), old(126, now(390), Unchanged), ask(127, 400)],
            Some(127),
        ),
        // Neither does an earlier time of the provider. The same time does, and so does none.
        (
            vec![bid_of(125, 401, 124), bid_of(126, 390, 123), ask(127, 400)],
            None,
        ),
        (
            vec![bid_of(125, 401, 124), bid_of(126, 390, 124), ask(127, 400)],
            Some(127),
        ),
        (
            vec![bid_of(125, 401, 124), bid(126, 390), ask(127, 400)],
            Some(127),
        ),
        // A side without a time of the provider is not measured against its receipt.
        (
            vec![bid(125, 390), bid_of(126, 401, 124), ask(127, 400)],
            None,
        ),
        // One that lies ahead of its receipt counts as the receipt.
        (
            vec![bid_of(125, 401, 199), bid_of(126, 390, 125), ask(127, 400)],
            Some(127),
        ),
        (
            vec![bid_of(125, 401, 199), bid_of(126, 390, 124), ask(127, 400)],
            None,
        ),
        // The clock is set back, and what came after the new time is forgotten.
        (
            vec![
                ask(123, 400),
                later(alive(125)),
                later(alive(123)),
                bid(124, 400),
            ],
            Some(124),
        ),
        (
            vec![
                ask(123, 400),
                later(alive(125)),
                later(alive(122)),
                bid(124, 400),
            ],
            None,
        ),
        (
            vec![
                bid(123, 400),
                later(alive(125)),
                later(alive(122)),
                ask(124, 400),
            ],
            None,
        ),
        // For that the receipt counts, and not the time of the provider.
        (
            vec![
                bid_of(123, 400, 121),
                later(alive(125)),
                later(alive(122)),
                ask(124, 400),
            ],
            None,
        ),
        (
            vec![
                bid_of(122, 400, 199),
                later(alive(125)),
                later(alive(123)),
                ask(124, 400),
            ],
            Some(124),
        ),
    ] {
        let rest = [&[connects()], &rest[..]].concat();
        assert_eq!(begins(&rest), expected, "{rest:?}");
    }
    // A side counts from its receipt on, also when it came before the connection.
    let before = [ask(120, 400), later(connected(121)), bid(125, 400)];
    assert_eq!(begins(&before), Some(125));
    // An earlier time of the provider is news when it comes in a later epoch.
    let first = FeedMessage {
        epoch: FeedEpoch(1),
        ..bid_of(120, 401, 119)
    };
    let anew = [first, connects(), bid_of(125, 390, 110), ask(126, 400)];
    assert_eq!(begins(&anew), Some(126));

    // After a gap only what the state brings is held, however old it is.
    let after_a_gap = |state: &[FeedMessage]| {
        let before = lives(101, 119).chain([old(119, now(390), now(410)), gap(120)]);
        let whole = [connected(120), chain(120, &[CALL]), both(120, CALL)];
        let after = [alive(121), old(125, now(400), Unchanged)];
        let rest = whole.iter().chain(state).chain(&after).cloned();
        covered(before.chain(rest).chain(lives(131, 200)))
    };
    let held = old(104, Unchanged, now(410));
    assert_eq!(after_a_gap(&[held]), [(100, 120), (125, 200)]);
    assert_eq!(after_a_gap(&[]), [(100, 120)]);
}

/// The quote book counts the connection in the same way (08). Where it sees none, the bars of the
/// engine have a hole.
#[test]
fn t_rsh_002_the_connection_stands_in_the_newest_epoch_only() {
    // A price comes at 131, in the epoch of the file or in the later one.
    let then = |rest: &[FeedMessage], after: fn(FeedMessage) -> FeedMessage| {
        let lives_on = [last(131, "SPX")].into_iter().chain(lives(132, 200));
        let rest = rest.iter().cloned().chain(lives_on.map(after));
        covered(lives(101, 120).chain(rest))
    };
    let same = |message| message;
    // A new epoch has no connection until it says so. It begins with any message.
    let new_epoch = [later(alive(120)), later(alive(129)), later(connected(130))];
    assert_eq!(then(&new_epoch[..2], later), [(100, 120)]);
    assert_eq!(then(&new_epoch, later), [(100, 120), (131, 200)]);
    // One that was lost comes back in a later epoch only.
    let lost = [disconnected(120), connected(130)];
    assert_eq!(then(&lost, same), [(100, 120)]);
    // What a message of the epoch before says of the connection is over.
    for unknown in [later(disconnected(120)), later(alive(120))] {
        assert_eq!(then(&[unknown, connected(130)], later), [(100, 120)]);
    }
    let stands = [connected(120), last(120, "SPX"), alive(130)].map(later);
    let [connects, lives, lives_on] = stands.clone();
    let lost_before = [connects, lives, disconnected(125), lives_on];
    assert_eq!(then(&lost_before, later), [(100, 200)]);
    // Not even a gap leads back to the epoch before.
    let state = [connected(130), chain(130, &[CALL]), both(130, CALL)];
    let back = [&stands[..2], &[gap(130)], &state].concat();
    assert_eq!(then(&back, same), [(100, 130)]);
    // What comes of the epoch before is no sign of life and no price.
    assert_eq!(then(&stands, same), [(100, 145)]);
    let old = [later(connected(120)), alive(130)];
    assert_eq!(then(&old, same), [(100, 120)]);
}

/// Where one stretch touches the next, something may be missing between them, and the bar that the
/// engine builds over it has a hole. Only a set closes it.
#[test]
fn t_rsh_002_connected_time_answers_nothing_across_a_break() {
    for broken in [
        // A new epoch without a loss, a loss that ends at its own moment, a gap, and a contract that
        // is given up and taken again.
        vec![later(connected(120)), later(last(120, "SPX"))],
        [disconnected(120)]
            .into_iter()
            .chain([connected(120), last(120, "SPX")].map(later))
            .collect(),
        vec![
            gap(120),
            connected(120),
            chain(120, &[CALL]),
            both(120, CALL),
            last(120, "SPX"),
        ],
        vec![quote(120, CALL, Gone, Gone), both(120, CALL)],
    ] {
        let epoch = broken.last().unwrap().epoch;
        let in_epoch = |message| FeedMessage { epoch, ..message };
        let rest = lives(101, 120).chain(broken);
        let rest: Vec<_> = rest.chain(lives(120, 150).map(in_epoch)).collect();
        let mut bench = Bench::new(&day(rest.clone()));
        bench.play_to(149).ask(100, 120).ask(120, 149);
        bench.ask(119, 121).ask(0, 149);
        let expected = [
            answer(CALL, 100, 120),
            answer(CALL, 120, 149),
            not_there(119, 121),
            not_there(0, 149),
        ];
        assert_eq!(bench.answers(), expected.map(|event| (149, event)));

        // It may reach over the break, up to it, or go on from it. One on either side does not help.
        for (from, to, closes) in [
            (110, 125, true),
            (110, 120, true),
            (120, 125, true),
            (110, 119, false),
            (121, 125, false),
        ] {
            let bars = in_epoch(set(149, from, to));
            let mut bench = Bench::new(&day(rest.iter().cloned().chain([bars])));
            bench.play_to(149).ask(0, 149);
            let expected = if closes {
                answer(CALL, 0, 149)
            } else {
                not_there(0, 149)
            };
            assert_eq!(bench.answers(), [(149, expected)], "{from} to {to}");
        }
    }

    // Bars from the break on belong to what follows it, also when their span ends later than now.
    let state = [gap(120), connected(120), chain(120, &[CALL])].into_iter();
    let state = state.chain([both(120, CALL), last(120, "SPX"), set(120, 120, 220)]);
    let rest = lives(101, 120).chain(state).chain(lives(121, 150));
    let mut bench = Bench::new(&day(rest));
    bench.play_to(149).ask(100, 149).ask(120, 149);
    let expected = [not_there(100, 149), answer(CALL, 120, 149)];
    assert_eq!(bench.answers(), expected.map(|event| (149, event)));
}

/// A message brings a bid, an ask or a last price, and never a mark.
#[test]
fn t_rsh_002_only_sets_answer_a_request_for_marks() {
    let mut marks = mids("SPX");
    marks.basis = PriceBasis::Mark;
    let bars = message(120, answer_of(&marks, 0, 110));
    let mut bench = Bench::new(&day(lives(101, 120).chain([bars, alive(121)])));
    bench.play_to(121);
    bench.ask_for(&marks, 0, 110).ask_for(&marks, 0, 111);
    let not_there = failed_of(&marks, 0, 111, NOT_THERE);
    let expected = [(121, answer_of(&marks, 0, 110)), (121, not_there)];
    assert_eq!(bench.answers(), expected);
    for basis in [PriceBasis::Mid, PriceBasis::Trade] {
        let series = BarSeries {
            basis,
            ..mids("SPX")
        };
        bench.ask_for(&series, 100, 121);
        assert_eq!(bench.answers(), [(121, answer_of(&series, 100, 121))]);
    }
}

#[test]
fn t_rsh_002_time_in_which_the_feed_was_stale_covers_nothing() {
    assert_eq!(covered(lives(101, 186)), [(100, 200)]);
    assert_eq!(covered(lives(101, 185)), [(100, 199)]);
    // The feed of an instrument lives by its own value, by one of its contracts and by a sign of
    // life of the connection. A value of another instrument says nothing of it.
    type Sign = fn(i64) -> FeedMessage;
    let every_ten = |sign: Sign| covered((11..20).map(|ten| sign(ten * 10)));
    let own: [Sign; 6] = [
        |second| last(second, "SPX"),
        |second| last(second, PUT),
        |second| both(second, PUT),
        |second| greeks(second, PUT),
        |second| open_interest(second, PUT),
        |second| quote(second, PUT, Unchanged, Unchanged),
    ];
    for sign in own {
        assert_eq!(every_ten(sign), [(100, 200)], "{:?}", sign(0).event);
    }
    let of_another: [Sign; 2] = [
        |second| last(second, "VIX"),
        |second| quote(second, "VIX", Unchanged, Unchanged),
    ];
    for sign in of_another {
        assert_eq!(every_ten(sign), [(100, 115)], "{:?}", sign(0).event);
    }
    // The list of the contracts, bars and a failure are answers. They show nothing of the values.
    let answers: [Sign; 3] = [
        |second| chain(second, &[CALL, PUT]),
        |second| set(second, -20, -10),
        |second| message(second, failed(-20, -10, "pacing")),
    ];
    for sign in answers {
        assert_eq!(every_ten(sign), [(100, 115)], "{:?}", sign(0).event);
    }
}

#[test]
fn t_rsh_002_a_gap_covers_nothing_until_the_state_is_written_again() {
    let after = |state: &[FeedMessage], rest: &[FeedMessage]| {
        let state = [gap(120), chain(80, &[CALL, PUT])]
            .into_iter()
            .chain(state.iter().cloned());
        covered(lives(101, 120).chain(state).chain(rest.iter().cloned()))
    };
    let lives_on: Vec<_> = lives(130, 200).collect();
    let state = |of| [connected(80), both(129, of), last(128, "SPX")];
    assert_eq!(after(&state(CALL), &lives_on), [(100, 120), (130, 200)]);
    // A contract that is not in it is not recorded any more.
    assert_eq!(after(&state(PUT), &lives_on), [(100, 120)]);
    // Of the two sides before the gap only the bid is in the state, so with it nothing is left.
    let bid = quote(129, CALL, now(400), Unchanged);
    let state = [connected(80), bid, last(128, "SPX")];
    let mut rest = lives_on.clone();
    rest.insert(30, quote(160, CALL, Gone, Unchanged));
    assert_eq!(after(&state, &rest), [(100, 120), (130, 160)]);
    // The feed lives by the youngest value of the state, wherever that stands in it.
    let state = [connected(80), both(124, CALL), last(122, "SPX")];
    let rest = [set(125, -20, -10)];
    assert_eq!(after(&state, &rest), [(100, 120), (125, 139)]);
    // The state can also say that the connection is lost, or say nothing of it.
    let lost = [disconnected(125), both(129, CALL), last(128, "SPX")];
    assert_eq!(after(&lost, &lives_on), [(100, 120)]);
    assert_eq!(after(&lost[1..], &lives_on), [(100, 120)]);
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
    // A gap that comes later does not give the time back.
    let state = [gap(150), connected(150), both(150, PUT), last(150, "SPX")];
    let given_up = [&[quote(120, CALL, Gone, Gone)][..], &state].concat();
    assert_eq!(among_signs_of_life(&given_up), [(100, 120)]);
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
        let not_there = failed_of(&mids(LATER), 139, 149, NOT_THERE);
        assert_eq!(bench.answers(), [(149, not_there)]);
    }
    // They bring no price, so they do not say that somebody records the prices.
    for other in [greeks(140, LATER), open_interest(140, LATER)] {
        let rest = lives(101, 141).chain([other]).chain(lives(141, 150));
        let mut bench = Bench::new(&day(rest));
        bench.play_to(149).ask_of(LATER, 141, 149);
        let not_there = failed_of(&mids(LATER), 141, 149, NOT_THERE);
        assert_eq!(bench.answers(), [(149, not_there)]);
    }
}

#[test]
fn t_rsh_002_a_clock_that_was_set_back_makes_no_time_live_that_was_not() {
    // The time from 104 to 110 is there twice, and once without a connection.
    let rest = lives(101, 111).chain([disconnected(104), later(connected(108))]);
    let rest = rest.chain(
        [last(109, "SPX")]
            .into_iter()
            .chain(lives(110, 200))
            .map(later),
    );
    assert_eq!(covered(rest), [(100, 104), (109, 200)]);

    // The quote book forgets what came after the new time, so a stretch ends here too, and the next
    // one begins with a price.
    let rest = [alive(110), last(112, "SPX")].into_iter();
    let rest = lives(101, 121).chain(rest).chain(lives(113, 150));
    let mut bench = Bench::new(&day(rest));
    bench.play_to(149).ask(100, 110).ask(112, 149);
    bench.ask(100, 111).ask(111, 149);
    let expected = [
        answer(CALL, 100, 110),
        answer(CALL, 112, 149),
        not_there(100, 111),
        not_there(111, 149),
    ];
    assert_eq!(bench.answers(), expected.map(|event| (149, event)));

    // It lives from the new times on. The last sign of life was at 125, and then at 120.
    let rest = lives(101, 126).chain([last(120, "SPX")]);
    assert_eq!(covered(rest), [(100, 135)]);
    // When it goes back by more than the limit that is a silence as well.
    let prices = |from, count| (from..from + count).map(|second| last(second, "SPX"));
    let back_to = |from, count| covered(lives(101, 141).chain(prices(from, count)));
    assert_eq!(back_to(125, 3), [(100, 142)]);
    assert_eq!(back_to(124, 3), [(100, 124)]);
    assert_eq!(back_to(124, 4), [(100, 124), (127, 142)]);
}

/// What was passed after the new time counts no more, so no stretch of the first time goes with a
/// recording of the second one, and none of the second with a recording of the first.
#[test]
fn t_rsh_002_a_time_that_is_passed_twice_counts_as_it_was_the_second_time() {
    let given_up = |rest: &[FeedMessage], lives_on| {
        let first = lives(101, 110).chain([quote(110, CALL, Gone, Gone)]);
        let first = first.chain(lives(110, 120));
        covered(
            first
                .chain(rest.iter().cloned())
                .chain(lives(lives_on, 200)),
        )
    };
    // The call is there again from 105 on, and the price of SPX only at 118.
    let quoted: Vec<_> = [both(105, CALL)]
        .into_iter()
        .chain(lives(106, 118))
        .collect();
    let rest = [&quoted[..], &[last(118, "SPX")]].concat();
    assert_eq!(given_up(&rest, 119), [(100, 105), (118, 200)]);
    // The price is there from 105 on, and the call again at 112, or never.
    let price = [last(105, "SPX"), alive(106)];
    let rest = [&price[..], &[both(112, CALL)]].concat();
    assert_eq!(given_up(&rest, 113), [(100, 105), (112, 200)]);
    assert_eq!(given_up(&price, 107), [(100, 105)]);
    // The two sides of the call are still there, so without its bid it goes on.
    let rest = [last(105, "SPX"), quote(106, CALL, Gone, Unchanged)];
    let rest = lives(101, 110).chain(rest).chain(lives(106, 200));
    assert_eq!(covered(rest), [(100, 200)]);
    // The bars of a complete set stay.
    let set_came = [set(119, 100, 117), alive(105)];
    assert_eq!(given_up(&set_came, 106), [(100, 117)]);

    // Every stretch and every recording ends at the new time, not only the last one.
    let set_back_twice = |to_103| {
        let twice = lives(101, 120).chain([last(110, "SPX")]);
        let twice = twice.chain(lives(111, 115)).chain([to_103]);
        covered(twice.chain(lives(104, 200)))
    };
    assert_eq!(set_back_twice(alive(103)), [(100, 103)]);
    // The recording of the call still runs, so with a price the time counts again.
    assert_eq!(set_back_twice(last(103, "SPX")), [(100, 200)]);
    let quotes = [
        quote(106, CALL, Gone, Gone),
        both(108, CALL),
        quote(110, CALL, Gone, Gone),
        last(103, "SPX"),
    ];
    let rest = lives(101, 106).chain(quotes).chain(lives(104, 200));
    assert_eq!(covered(rest), [(100, 103)]);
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

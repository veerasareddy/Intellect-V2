//! The rule that makes the session files, and what holds for each of them (33 §3).
//!
//! The rule is a test, because the app reads the files and never makes one. After a change of it the
//! files are written again by hand, from the root of the repository:
//!
//! ```text
//! cargo test -p adapters --lib write_the_sessions -- --ignored
//! ```
//!
//! It computes in whole numbers, so every machine makes the same bytes.

use super::text::{SAMPLE_DAY, TextSession, read};
use super::*;
use intellect_core::contract::Right;
use intellect_core::market_types::{Bar, PriceBasis, Provider};
use intellect_core::num::{Px, Reading};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::InstrumentId;
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::fs;

const STOPPED_TRADE: &str = include_str!("../../../../testdata/sessions/stopped_trade.txt");

const SEED: u64 = 20_270_310;

/// Where the SPX stands, in points, at a minute of the day. In between it goes straight, and chance
/// moves it a little around that.
///
/// Until 11:48 the two days are one. The shipped rules find a first call at 10:22, which the Confirm
/// gate refuses because the long averages of its price still fall. They buy the one of 11:44, after a
/// rest in a rise, and its limit fills in the small fall that follows.
const MORNING: [(i64, i64); 7] = [
    (OPEN - 1, 5990),
    (9 * 60 + 50, 5978),
    (11 * 60 + 6, 6006),
    (11 * 60 + 26, 6001),
    (11 * 60 + 36, 6002),
    (11 * 60 + 44, 6006),
    (11 * 60 + 48, 6003),
];

struct Rule {
    file: &'static str,
    /// For people: what the day is for.
    about: &'static str,
    /// The first and the last strike, five points from one to the next.
    strikes: (i64, i64),
    /// How the day goes on, up to the minute at which the file ends.
    after: &'static [(i64, i64)],
}

const RULES: [Rule; 2] = [
    Rule {
        file: "content/sessions/sample_day.txt",
        about: "The sample day of the app: its trade reaches the target.",
        strikes: (5970, 6020),
        after: &[
            (12 * 60, 6014),
            (13 * 60 + 20, 6004),
            (14 * 60 + 40, 5996),
            (CLOSE + 1, 6000),
        ],
    },
    Rule {
        file: "testdata/sessions/stopped_trade.txt",
        about: "A day for tests: its trade ends by the stop.",
        strikes: (6000, 6020),
        after: &[(11 * 60 + 58, 5975), (12 * 60 + 10, 5975)],
    },
];

/// The regular session in minutes of the day in New York.
const OPEN: i64 = 9 * 60 + 30;
const CLOSE: i64 = 16 * 60;
/// Its length in seconds.
const SESSION: i64 = (CLOSE - OPEN) * 60;
/// The seconds of a year, as the expected move counts them (11 §5a).
const YEAR: i128 = 365 * 24 * 60 * 60;

/// The 25 sessions before the day, in calendar days before it and from the newest on. Between them
/// lie weekends and 2027-02-15, a holiday.
const BEFORE: [i64; 25] = [
    1, 2, 5, 6, 7, 8, 9, 12, 13, 14, 15, 16, 19, 20, 21, 22, 26, 27, 28, 29, 30, 33, 34, 35, 36,
];
/// How many seconds lie between two points of an earlier session, and of the day itself.
const EARLIER_STEP: i64 = 15;
const STEP: i64 = 5;

/// The bars of an instrument: the frame, its minutes, and the sessions that hold a hundred of them.
/// Of daily ones the realised volatility needs 21 (11 §4).
const INSTRUMENT_BARS: [(&str, i64, usize); 8] = [
    ("1m", 1, 1),
    ("2m", 2, 1),
    ("5m", 5, 2),
    ("10m", 10, 3),
    ("15m", 15, 4),
    ("30m", 30, 8),
    ("1h", 60, 15),
    ("1d", 390, 25),
];
/// Those of a contract: all of the session before, and so many of the first bars of each of the nine
/// before it. A provider sends a bar only when a price changed, so the others are no holes.
const CONTRACT_BARS: [(&str, i64, i64); 3] = [("2m", 2, 13), ("5m", 5, 3), ("15m", 15, 1)];
const CONTRACT_SESSIONS: usize = 10;

/// SplitMix64. It chooses the sizes and the small moves.
struct Chance(u64);

impl Chance {
    /// A whole number from `least` to `most`.
    fn between(&mut self, least: i64, most: i64) -> i64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        let range = u64::try_from(most - least + 1).unwrap();
        least + i64::try_from((mixed ^ (mixed >> 31)) % range).unwrap()
    }
}

/// The two instruments at one moment, in cents.
#[derive(Clone, Copy)]
struct Point {
    spx: i64,
    vix: i64,
}

struct Market {
    /// From 09:29 to the end of the file.
    today: Vec<Point>,
    /// The sessions of [`BEFORE`].
    earlier: Vec<Vec<Point>>,
}

impl Market {
    fn new(rule: &Rule, chance: &mut Chance) -> Self {
        let way = [&MORNING, rule.after].concat();
        let first = way[0].1 * 100;
        // The VIX falls when the SPX rises.
        let point = |spx: i64, chance: &mut Chance| Point {
            spx,
            vix: 1_600 - (spx - first) * 3 / 100 + chance.between(-2, 2),
        };
        // It goes back from the first value of the day, so the night before it has no jump.
        let mut spx = first;
        let steps = SESSION / EARLIER_STEP;
        let earlier = BEFORE.map(|_| {
            let session = (0..steps).map(|_| {
                spx += chance.between(-150, 150);
                point(spx, chance)
            });
            let mut session: Vec<_> = session.collect();
            session.reverse();
            session
        });
        let mut off = 0;
        let steps = (way[way.len() - 1].0 - OPEN + 1) * 60 / STEP;
        let today = (0..steps).map(|step| {
            off += chance.between(-25, 25) - off / 20;
            point(on_the_way(&way, step * STEP) + off, chance)
        });
        Self {
            today: today.collect(),
            earlier: earlier.into(),
        }
    }

    /// The points of one bar of an earlier session. `None`: the session has no such bar.
    fn points(&self, session: usize, minutes: i64, bar: i64) -> Option<&[Point]> {
        let length = minutes * 60 / EARLIER_STEP;
        let points = &self.earlier[session];
        let bar = points.get(index(bar * length)..)?;
        (!bar.is_empty()).then(|| &bar[..bar.len().min(index(length))])
    }

    /// Writes the line with the first bars of an earlier session, at most so many. `price` gives the
    /// price at a point in micros, with the seconds that are left of the session.
    fn write_bars(
        &self,
        out: &mut String,
        session: usize,
        minutes: i64,
        most: i64,
        price: impl Fn(Point, i64) -> i64,
    ) {
        write!(out, "- -{}/09:30", BEFORE[session]).unwrap();
        for bar in 0..most {
            let Some(points) = self.points(session, minutes, bar) else {
                break;
            };
            let first = SESSION - bar * minutes * 60;
            let left = |nth| first - i64::try_from(nth).unwrap() * EARLIER_STEP;
            let prices = points.iter().enumerate();
            let prices: Vec<_> = prices.map(|(nth, at)| price(*at, left(nth))).collect();
            let [high, low] = [prices.iter().max(), prices.iter().min()].map(|it| *it.unwrap());
            let prices = [prices[0], high, low, prices[prices.len() - 1]];
            let [open, high, low, close] = prices.map(Px::from_micros);
            let short = if first < minutes * 60 { "*" } else { "" };
            write!(out, " {open}/{high}/{low}/{close}{short}").unwrap();
        }
        out.push('\n');
    }
}

/// In cents, so many seconds after 09:29.
fn on_the_way(way: &[(i64, i64)], second: i64) -> i64 {
    let second = (OPEN - 1) * 60 + second;
    let after = way.partition_point(|(minute, _)| minute * 60 <= second);
    let ((from, start), (to, end)) = (way[after - 1], way[after]);
    start * 100 + (end - start) * 100 * (second - from * 60) / ((to - from) * 60)
}

fn index(number: i64) -> usize {
    usize::try_from(number).unwrap()
}

/// What a contract is worth, and its Greeks. This is no model of a market: it is a curve that needs a
/// root and nothing else, is about right at the money, and goes to what the contract is worth at its
/// expiry.
struct Worth {
    /// In ten-thousandths, like every length of the curve.
    price: i64,
    delta: Reading,
    gamma: Reading,
    theta: Reading,
    vega: Reading,
}

#[derive(Clone, Copy)]
struct Contract {
    strike: i64,
    right: Right,
}

impl Contract {
    fn name(self) -> String {
        format!("{}{}", self.strike, self.right)
    }

    /// `left`: the seconds of sessions to the expiry. The market stands still at night. The VIX is
    /// taken for the implied volatility.
    fn worth(self, at: Point, left: i64) -> Worth {
        let [spx, iv, left] = [at.spx * 100, at.vix, left.max(30)].map(i128::from);
        let strike = i128::from(self.strike) * 10_000;
        let (inside, sign) = match self.right {
            Right::Call => (spx - strike, 1),
            Right::Put => (strike - spx, -1),
        };
        // Four fifths of what the SPX moves until the expiry, as a square.
        let width = spx * spx * iv * iv * left * 64 / (100 * 100_000_000 * YEAR);
        let root = (inside * inside + width).isqrt();
        let millionths = |value| Reading::from_millionths(i64::try_from(value).unwrap());
        Worth {
            price: i64::try_from((inside + root) / 2).unwrap(),
            delta: millionths(sign * (5_000 + 5_000 * inside / root) * 100),
            gamma: millionths(width * 100_000 / (2 * root * root * root / 10_000) * 10),
            theta: millionths(-width * i128::from(SESSION) / (400 * root * left) * 10_000),
            vega: millionths(width * 50 / (iv * root) * 100),
        }
    }

    /// The bid and the ask in cents. `None`: nobody bids.
    fn quote(self, at: Point, left: i64) -> (Option<i64>, i64) {
        let price = self.worth(at, left).price;
        let half = 300 + price / 100;
        let step = |price: i64| if price < 30_000 { 500 } else { 1_000 };
        let (bid, ask) = (price - half, price + half);
        let bid = bid.div_euclid(step(bid)) * step(bid) / 100;
        let ask = (ask + step(ask) - 1).div_euclid(step(ask)) * step(ask) / 100;
        ((bid > 0).then_some(bid), ask)
    }
}

fn px(cents: i64) -> Px {
    Px::from_micros(cents * 10_000)
}

/// The span that every answer covers. A year is more than anybody asks for, and there are no older
/// bars than those that are given.
const ANSWERED: &str = "-365/09:30 0/09:29";

fn write_earlier_bars(out: &mut String, market: &Market, contracts: &[Contract]) {
    for (frame, minutes, sessions) in INSTRUMENT_BARS {
        for (name, price) in [
            ("SPX", (|at: Point| at.spx) as fn(Point) -> i64),
            ("VIX", |at| at.vix),
        ] {
            writeln!(out, "00 bars {name} {frame} TRADE {ANSWERED}").unwrap();
            for session in (0..sessions).rev() {
                market.write_bars(out, session, minutes, i64::MAX, |at, _| price(at) * 10_000);
            }
        }
    }
    for contract in contracts {
        for (frame, minutes, firsts) in CONTRACT_BARS {
            let name = contract.name();
            writeln!(out, "00 bars {name} {frame} MID {ANSWERED}").unwrap();
            for session in (0..CONTRACT_SESSIONS).rev() {
                let most = if session == 0 { i64::MAX } else { firsts };
                let sessions = i64::try_from(session).unwrap() + 1;
                market.write_bars(out, session, minutes, most, |at, left| {
                    let (bid, ask) = contract.quote(at, left + sessions * SESSION);
                    (bid.unwrap() + ask) * 5_000
                });
            }
        }
    }
}

fn made(rule: &Rule) -> String {
    let mut chance = Chance(SEED);
    let market = Market::new(rule, &mut chance);
    let strikes = (rule.strikes.0..=rule.strikes.1).step_by(5);
    let contracts: Vec<_> = strikes
        .flat_map(|strike| [Right::Call, Right::Put].map(|right| Contract { strike, right }))
        .collect();
    let about = rule.about;
    let mut text = format!(
        "intellect-session 1
date 20270310
midnight 1804654800 America/New_York
provider synthetic
contracts SPXW:SPX
# {about}
# It is invented. It shows how the app works, and nothing of a market or of a strategy. A rule with
# the seed {SEED} made it, and it holds no value of any provider. The rule stands in
# crates/adapters/src/replay/invented.rs, and the meaning of each line in text.rs beside it. Nobody
# changes this file by hand. This writes it again:
#   cargo test -p adapters --lib write_the_sessions -- --ignored
"
    );
    let out = &mut text;
    for (second, at) in (0..).zip(&market.today).flat_map(|(step, at)| {
        let first = step * STEP;
        (first..first + STEP).map(|second| (second, *at))
    }) {
        let (minute, in_minute) = (OPEN - 1 + second / 60, second % 60);
        if in_minute == 0 {
            writeln!(out, "@{:02}:{:02}", minute / 60, minute % 60).unwrap();
        }
        let left = (CLOSE - minute) * 60 - in_minute;
        let before = out.len();
        if second == 0 {
            let names: Vec<_> = contracts.iter().map(|it| it.name()).collect();
            writeln!(out, "00 connected\n00 chain {}", names.join(" ")).unwrap();
        }
        if in_minute % STEP == 0 {
            writeln!(out, "{in_minute:02} SPX {}", px(at.spx)).unwrap();
        }
        if in_minute % 10 == 0 {
            writeln!(out, "{in_minute:02} VIX {}", px(at.vix)).unwrap();
        }
        // The quotes of the contracts are spread over 15 seconds.
        for (nth, contract) in (0..).zip(&contracts).filter(|_| left > 0) {
            let own = nth * 15 / i64::try_from(contracts.len()).unwrap();
            if second == 0 || second % 15 == own {
                let mut side = |cents| format!("{}x{}", px(cents), chance.between(5, 60));
                let (bid, ask) = contract.quote(at, left);
                let bid = bid.map_or("-".to_owned(), &mut side);
                let name = contract.name();
                writeln!(out, "{in_minute:02} {name} {bid} {}", side(ask)).unwrap();
            }
        }
        // A strike is chosen when a bar ends, and by a delta that is not old.
        for contract in contracts.iter().filter(|_| left > 0) {
            if second == 0 || in_minute == 58 {
                let Worth {
                    delta,
                    gamma,
                    theta,
                    vega,
                    ..
                } = contract.worth(at, left);
                let (name, iv) = (contract.name(), px(at.vix).micros() / 100);
                let iv = Reading::from_millionths(iv);
                writeln!(
                    out,
                    "{in_minute:02} {name} greeks {delta} {gamma} {theta} {vega} {iv}"
                )
                .unwrap();
            }
        }
        if second == 0 {
            for contract in &contracts {
                let count = chance.between(5, 60) * 100;
                writeln!(out, "00 {} interest {count}", contract.name()).unwrap();
            }
            write_earlier_bars(out, &market, &contracts);
        }
        if out.len() == before {
            writeln!(out, "{in_minute:02} alive").unwrap();
        }
    }
    let sum = Sha256::digest(&*out);
    let hex: String = sum.iter().map(|byte| format!("{byte:02x}")).collect();
    writeln!(out, "sha256 {hex}").unwrap();
    text
}

fn sessions() -> [TextSession; 2] {
    [SAMPLE_DAY, STOPPED_TRADE].map(|text| read(text).unwrap())
}

#[test]
#[ignore = "it writes the session files; it is started by hand after a change of the rule"]
fn write_the_sessions() {
    for rule in RULES {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
        fs::write(format!("{root}{}", rule.file), made(&rule)).unwrap();
    }
}

/// M1-09: a rule with a written seed made the files.
#[test]
fn the_files_are_what_the_rule_makes() {
    for (rule, text) in RULES.iter().zip([SAMPLE_DAY, STOPPED_TRADE]) {
        // The whole text is too long for a message.
        assert!(
            made(rule) == text,
            "{} is not what the rule makes",
            rule.file
        );
    }
}

const MINUTE: i64 = 60 * 1_000_000_000;

/// The nanoseconds since the midnight in New York with which the day began.
fn of_day(ts: TsNs) -> i64 {
    ts.0 - 1_804_654_800 * 1_000_000_000
}

fn contracts(session: &TextSession) -> &[ContractId] {
    let chain = session.messages.iter().find_map(|it| match &it.event {
        FeedEvent::Chain { contracts, .. } => Some(contracts),
        _ => None,
    });
    chain.unwrap()
}

/// A quote is good enough to act on only while the feed shows a sign of life every two seconds, and
/// an instrument is stale after 15 s without a value of its own (11 §3, §3a). Here something comes
/// every second.
#[test]
fn the_feed_is_never_silent_and_never_goes_back() {
    for session in sessions() {
        let times = session.messages.iter().map(|it| of_day(it.recv_ts));
        let times: Vec<_> = times.collect();
        assert_eq!(times[0], (OPEN - 1) * MINUTE);
        for pair in times.windows(2) {
            assert!((0..=MINUTE / 60).contains(&(pair[1] - pair[0])), "{pair:?}");
        }
        for instrument in [InstrumentId::Spx, InstrumentId::Vix] {
            let own = session.messages.iter().filter(|it| match &it.event {
                FeedEvent::Last { key, .. } => *key == SeriesKey::Instrument(instrument),
                _ => false,
            });
            let own: Vec<_> = own.map(|it| of_day(it.recv_ts)).collect();
            assert_eq!(own[0], (OPEN - 1) * MINUTE);
            assert!(own.windows(2).all(|it| it[1] - it[0] <= MINUTE / 6));
            assert!(times[times.len() - 1] - own[own.len() - 1] <= MINUTE / 6);
        }
    }
}

/// The part of "every contract has a good quote at every minute" that needs no quote book.
#[test]
fn at_every_minute_each_contract_has_a_whole_quote_and_a_new_delta() {
    for session in sessions() {
        let mut quotes = HashMap::new();
        let mut greeks = HashMap::new();
        let (mut minute, mut without_bid) = (OPEN, 0);
        for FeedMessage { recv_ts, event, .. } in &session.messages {
            let now = of_day(*recv_ts);
            while minute * MINUTE <= now && minute < CLOSE {
                for contract in contracts(&session) {
                    let (bid, ask) = quotes[&SeriesKey::Contract(contract.clone())];
                    let SideChange::Now { side: ask, .. } = ask else {
                        panic!("{contract} has no ask at minute {minute}");
                    };
                    match bid {
                        SideChange::Now { side: bid, .. } => assert!(bid.price < ask.price),
                        SideChange::Gone => without_bid += 1,
                        SideChange::Unchanged => panic!("a quote is always whole"),
                    }
                    let age = minute * MINUTE - greeks[contract];
                    assert!(age <= MINUTE / 30 || minute == OPEN, "{contract}: {age}");
                }
                // What is worth nothing any more has no bid, and that is only late in the day.
                assert!(minute > 15 * 60 || without_bid == 0);
                minute += 1;
            }
            match event {
                FeedEvent::Quote { key, bid, ask } => {
                    for side in [bid, ask] {
                        if let SideChange::Now { side, source_ts } = side {
                            assert_eq!(*source_ts, Some(*recv_ts));
                            assert!(side.price.micros() > 0);
                            assert!(side.size.unwrap().get() > 0);
                        }
                    }
                    quotes.insert(key.clone(), (*bid, *ask));
                }
                FeedEvent::Greeks { contract, .. } => {
                    greeks.insert(contract.clone(), now);
                }
                _ => {}
            }
        }
        assert!(minute > 12 * 60);
    }
}

/// M1-09: the earlier bars that the templates and the figures of 11 §4 need, and none that had not
/// closed when it came.
#[test]
fn the_earlier_bars_are_there_before_the_day_begins() {
    for session in sessions() {
        let mut held: HashMap<BarSeries, Vec<Bar>> = HashMap::new();
        for message in &session.messages {
            let FeedEvent::Bars {
                series, bars, to, ..
            } = &message.event
            else {
                continue;
            };
            assert_eq!(of_day(message.recv_ts), (OPEN - 1) * MINUTE);
            assert_eq!(*to, message.recv_ts);
            assert!(
                bars.iter()
                    .all(|bar| bar.ts.0 < -MINUTE + message.recv_ts.0)
            );
            assert!(bars.windows(2).all(|two| two[0].ts.0 < two[1].ts.0));
            for bar in bars {
                assert!(bar.low <= bar.open.min(bar.close));
                assert!(bar.open.max(bar.close) <= bar.high);
                assert_eq!(
                    bar.partial,
                    series.time_frame == TimeFrame::Hour1 && is_last(bar)
                );
            }
            assert!(held.insert(series.clone(), bars.clone()).is_none());
        }
        let bars = |key: &SeriesKey, time_frame, basis| {
            let key = key.clone();
            let provider = Provider::Synthetic;
            &held[&BarSeries {
                key,
                time_frame,
                basis,
                provider,
            }]
        };
        let ten_sessions_before = -14 * 24 * 60 * MINUTE + OPEN * MINUTE;
        for contract in contracts(&session) {
            let key = SeriesKey::Contract(contract.clone());
            for (time_frame, least) in [
                // The Confirm gate wants 200 bars of two minutes (12 §6).
                (TimeFrame::Min2, 200),
                (TimeFrame::Min5, 100),
                (TimeFrame::Min15, 35),
            ] {
                let bars = bars(&key, time_frame, PriceBasis::Mid);
                assert!(bars.len() >= least, "{contract}: {}", bars.len());
                assert_eq!(of_day(bars[0].ts), ten_sessions_before);
            }
        }
        for instrument in [InstrumentId::Spx, InstrumentId::Vix] {
            let key = SeriesKey::Instrument(instrument);
            for (time_frame, least) in [
                // The longest line of the charts is the EMA 100, and the realised volatility needs
                // 21 days.
                (TimeFrame::Min1, 100),
                (TimeFrame::Min2, 100),
                (TimeFrame::Min5, 100),
                (TimeFrame::Min10, 100),
                (TimeFrame::Min15, 100),
                (TimeFrame::Min30, 100),
                (TimeFrame::Hour1, 100),
                (TimeFrame::Day1, 21),
            ] {
                let bars = bars(&key, time_frame, PriceBasis::Trade);
                assert!(bars.len() >= least, "{instrument}: {}", bars.len());
            }
        }
        let series = 8 * 2 + 3 * contracts(&session).len();
        assert_eq!(held.len(), series);
    }
}

/// Whether a bar of an hour opens half an hour before the close.
fn is_last(bar: &Bar) -> bool {
    of_day(bar.ts).rem_euclid(24 * 60 * MINUTE) == (CLOSE - 30) * MINUTE
}

/// M1-09: playing a day twice gives the same quotes in the same order, at any pace. And whoever asks
/// for the bars of a contract gets the answer at once, because the file has them.
#[test]
fn t_rsh_002_a_session_file_plays_twice_the_same() {
    for session in sessions() {
        let play = |longest| {
            let clock = Arc::new(VirtualClock::new(TsNs(0), MonoNs(0)));
            let (declared, messages) = (session.declared.clone(), session.messages.clone());
            let stale_after = Duration::from_secs(15);
            let mut replay = Replay::new(declared, messages, Arc::clone(&clock), stale_after);
            let mut given = Vec::new();
            loop {
                match replay.next(longest) {
                    Next::Message(message) => {
                        assert_eq!(clock.ts_ns(), message.recv_ts);
                        given.push(message);
                    }
                    Next::Nothing => {}
                    Next::Ended => return (given, replay),
                }
            }
        };
        let (given, mut replay) = play(Duration::MAX);
        assert!(given == session.messages);
        assert!(play(Duration::from_millis(700)).0 == given);

        let end = replay.clock.ts_ns();
        for contract in contracts(&session) {
            let request = HistoryRequest {
                series: BarSeries {
                    key: SeriesKey::Contract(contract.clone()),
                    time_frame: TimeFrame::Min2,
                    basis: PriceBasis::Mid,
                    provider: Provider::Synthetic,
                },
                from: TsNs(end.0 - 15 * 24 * 60 * MINUTE),
                to: end,
            };
            replay.request_history(request.clone()).unwrap();
            let Next::Message(answer) = replay.next(Duration::ZERO) else {
                panic!("{contract}: no answer");
            };
            assert_eq!(end_of_request(&answer.event), Some((request, None)));
        }
    }
}

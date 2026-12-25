use super::*;
use crate::market_loop::books::tests::{Held, contract, history};
use crate::market_loop::tests::at;
use intellect_core::contract::ContractId;
use intellect_core::enums::BarOrigin;
use intellect_core::market_types::FeedEvent;
use intellect_core::num::{Px, Qty};
use intellect_core::scope::UnderlyingId;
use serde_json::{Value, json};

const DAY: i64 = 86_400_000_000_000;
const MINUTE: i64 = 60_000_000_000;

/// So many days before 10 March 2027, at this time in New York. All of them are weekdays.
pub(in crate::market_loop) fn before(days: i64, hour: i64, minute: i64) -> TsNs {
    TsNs(at(hour, minute, 0).0 - days * DAY)
}

/// Bars that follow each other, with prices that wander around `price` dollars.
pub(in crate::market_loop) fn bars(
    from: TsNs,
    minutes: i64,
    count: i64,
    price: i64,
    volume: Option<i64>,
) -> Vec<Bar> {
    let cents = |step: i64| price * 100 + (step * 37) % 101 - step % 7;
    let px = |cents: i64| Px::from_micros(cents * 10_000);
    let bar = |step: i64| {
        let (open, close) = (cents(step), cents(step + 1));
        Bar {
            ts: TsNs(from.0 + step * minutes * MINUTE),
            open: px(open),
            high: px(open.max(close) + 3),
            low: px(open.min(close) - 2),
            close: px(close),
            volume: volume.map(|volume| Qty::new(volume + step)),
            origin: BarOrigin::VendorHist,
            partial: false,
        }
    };
    (0..count).map(bar).collect()
}

fn spx() -> SeriesKey {
    SeriesKey::Instrument(InstrumentId::Spx)
}

fn call() -> SeriesKey {
    SeriesKey::Contract(contract("5990:C"))
}

fn chart(held: &Held, key: SeriesKey, time_frame: TimeFrame) -> Chart {
    let books = &held.books;
    Chart::of(&books.registry, Some(books), key, time_frame).unwrap()
}

fn starts(chart: &ChartBars) -> Vec<&str> {
    chart.bars.iter().map(|bar| bar.start.as_str()).collect()
}

/// The hours of SPX are said in the zone of its exchange. A session that has not begun is none.
#[test]
fn t_api_023_a_chart_has_the_sessions_that_were_asked_for() {
    let mut held = Held::new();
    for days in [2, 1] {
        let bars = bars(before(days, 9, 30), 5, 78, 5_900, None);
        held.answers(spx(), TimeFrame::Min5, before(days, 9, 30), bars);
    }
    let chart = chart(&held, spx(), TimeFrame::Min5);
    let shown = |sessions, now| {
        let sessions = NonZeroU32::new(sessions).unwrap();
        let shown = chart.sessions(sessions, now);
        let starts = starts(&shown);
        let ends = starts.first().zip(starts.last());
        let ends = ends.map(|(first, last)| [first, last].map(|it| it.to_string()));
        (starts.len(), ends)
    };
    let ends = |first: &str, last: &str| Some([first, last].map(str::to_owned));
    let newest = "2027-03-09T14:55:00-06:00";
    let yesterday = (78, ends("2027-03-09T08:30:00-06:00", newest));
    let both = (156, ends("2027-03-08T08:30:00-06:00", newest));
    let (early, open) = (TsNs(at(9, 30, 0).0 - 1), at(9, 30, 0));
    assert_eq!(shown(1, early), yesterday);
    assert_eq!(shown(2, early), both);
    assert_eq!(shown(1, open), (0, None));
    assert_eq!(shown(2, open), yesterday);
    assert_eq!(shown(3, open), both);
    // There are no more than are held.
    assert_eq!(shown(u32::MAX, open), both);
}

/// Those of SPY begin with the extended hours, and those of its options with the regular ones.
#[test]
fn t_api_023_the_session_of_an_etf_begins_with_its_extended_hours() {
    let mut held = Held::of(vec![InstrumentId::Spy], at(9, 0, 0), false);
    let spy = SeriesKey::Instrument(InstrumentId::Spy);
    for from in [before(1, 19, 0), before(0, 4, 0)] {
        let bars = bars(from, 15, 1, 590, None);
        held.answers(spy.clone(), TimeFrame::Min15, from, bars);
    }
    let one = NonZeroU32::MIN;
    let chart_of_spy = chart(&held, spy, TimeFrame::Min15);
    let shown = chart_of_spy.sessions(one, at(9, 0, 0));
    assert_eq!(starts(&shown), ["2027-03-10T04:00:00-05:00"]);
    let shown = chart_of_spy.newest();
    assert_eq!(starts(&shown)[0], "2027-03-09T19:00:00-05:00");
    let call: ContractId = "SPY:SPY:20270310:590:C".parse().unwrap();
    let listed = FeedEvent::Chain {
        underlying: UnderlyingId::Spy,
        contracts: vec![call.clone()],
    };
    held.takes_event(listed, at(9, 0, 0));
    let call = SeriesKey::Contract(call);
    let from = before(1, 9, 30);
    held.answers(
        call.clone(),
        TimeFrame::Min2,
        from,
        bars(from, 2, 1, 5, None),
    );
    let chart = chart(&held, call, TimeFrame::Min2);
    assert_eq!(chart.sessions(one, at(9, 0, 0)).bars.len(), 1);
    assert_eq!(chart.sessions(one, at(9, 30, 0)).bars.len(), 0);
}

/// Each line by its name in the contract.
const NAMED: [(&str, Indicator); 7] = [
    ("ema_8", Indicator::Ema { length: 8 }),
    ("ema_21", Indicator::Ema { length: 21 }),
    ("ema_50", Indicator::Ema { length: 50 }),
    ("ema_100", Indicator::Ema { length: 100 }),
    ("sma_18", Indicator::Sma { length: 18 }),
    ("hma_21", Indicator::Hma { length: 21 }),
    ("vwap", Indicator::Vwap),
];

/// What the library says of the bars, the oldest first, as the contract writes it.
pub(in crate::market_loop) fn line(
    of: InstrumentId,
    tf: TimeFrame,
    bars: &[Bar],
    indicator: Indicator,
) -> Vec<Value> {
    let registry = Arc::new(Registry::shipped().unwrap());
    let library = Indicators::new(registry, of, tf, &[indicator], bars.len());
    let mut library = library.unwrap();
    library.follow(bars, bars);
    let lines = library.lines();
    let values = lines[0].values.iter().rev();
    values.map(|value| json!(value.map(Text))).collect()
}

/// Every value stands beside its bar under the name of its line, also when only the last bars are
/// shown: a line needs all the others before them.
#[test]
fn t_api_023_every_line_has_a_value_for_each_bar() {
    let mut held = Held::of(vec![InstrumentId::Spy], at(16, 0, 0), false);
    let spy = SeriesKey::Instrument(InstrumentId::Spy);
    let mut all = Vec::new();
    for days in [1, 0] {
        let from = before(days, 9, 30);
        let of_day = bars(from, 5, 78, 590 + days, Some(100));
        held.answers(spy.clone(), TimeFrame::Min5, from, of_day.clone());
        all.extend(of_day);
    }
    let chart = chart(&held, spy, TimeFrame::Min5);
    let shown = json!(chart.sessions(NonZeroU32::MIN, at(16, 0, 0)));
    assert_eq!(shown["symbol"], "SPY");
    assert_eq!(
        (&shown["contract_id"], &shown["tf"]),
        (&Value::Null, &json!("5m"))
    );
    let of_today = &all[78..];
    let written: Vec<_> = of_today
        .iter()
        .map(|bar| {
            json!({
                "start": held.books.registry.local_time(InstrumentId::Spy, bar.ts),
                "open": Text(bar.open), "high": Text(bar.high),
                "low": Text(bar.low), "close": Text(bar.close),
            })
        })
        .collect();
    assert_eq!(shown["bars"], json!(written));
    assert_eq!(shown["bars"][0]["start"], "2027-03-10T09:30:00-05:00");
    assert_eq!(shown["origins"], json!(vec!["vendor_hist"; 78]));
    let of = |indicator| line(InstrumentId::Spy, TimeFrame::Min5, &all, indicator);
    for (name, indicator) in NAMED {
        assert_eq!(shown[name], json!(of(indicator)[78..]), "{name}");
        assert!(shown[name][77].is_string(), "{name}");
    }
    let moxy = [
        ("momentum", Indicator::MoxyMomentum),
        ("signal", Indicator::MoxySignal),
        ("histogram", Indicator::MoxyHistogram),
    ];
    for (name, indicator) in moxy {
        let values = shown["moxy"].as_array().unwrap();
        let values: Vec<_> = values.iter().map(|point| point[name].clone()).collect();
        assert_eq!(values, of(indicator)[78..], "{name}");
    }
    let candles = shown["heikin_ashi"].as_array().unwrap();
    assert_eq!(candles.len(), 78);
    let (opens, closes) = (
        of(Indicator::HeikinAshiOpen),
        of(Indicator::HeikinAshiClose),
    );
    for (at, candle) in candles.iter().enumerate() {
        assert_eq!(
            (&candle["open"], &candle["close"]),
            (&opens[78 + at], &closes[78 + at])
        );
        let number = |name: &str| candle[name].as_str().unwrap().parse::<Reading>().unwrap();
        let ends = (number("high"), number("low"));
        assert_eq!(
            ends,
            heikin_ashi_range(&of_today[at], number("open"), number("close"))
        );
    }
}

/// An index has no volume, and that of an option gives no VWAP that a rule or a page knows.
#[test]
fn t_api_023_only_an_underlying_with_a_volume_has_a_vwap() {
    let mut held = Held::new();
    let from = before(1, 9, 30);
    held.answers(spx(), TimeFrame::Min5, from, bars(from, 5, 78, 5_900, None));
    held.answers(call(), TimeFrame::Min5, from, bars(from, 5, 78, 5, Some(1)));
    for key in [spx(), call()] {
        let chart = chart(&held, key, TimeFrame::Min5).newest();
        assert_eq!((chart.bars.len(), chart.vwap.is_none()), (78, true));
    }
}

/// Forty bars, whose price falls and then rises.
#[test]
fn t_api_023_the_state_of_moxy_is_that_of_the_last_bar() {
    let mut held = Held::new();
    held.takes(&history());
    let shown = json!(chart(&held, call(), TimeFrame::Min2).newest());
    assert_eq!(shown["contract_id"], "SPXW:SPX:20270310:5990:C");
    let rises = json!({"momentum": "BULL", "acceleration": "UP", "zero_line": "BELOW"});
    assert_eq!(shown["moxy_state"], rises);
    let moxy = shown["moxy"].as_array().unwrap();
    let known = |at: usize| moxy[at].is_object();
    assert_eq!([known(32), known(33), known(39)], [false, true, true]);
    // The acceleration needs the bar before too.
    for (count, has_state) in [(33, false), (34, false), (35, true)] {
        let mut held = Held::new();
        let from = before(1, 9, 30);
        held.answers(call(), TimeFrame::Min2, from, bars(from, 2, count, 5, None));
        let shown = chart(&held, call(), TimeFrame::Min2).newest();
        assert_eq!(shown.moxy_state.is_some(), has_state, "{count}");
    }
    // It compares the last two histograms and nothing else.
    for count in 35..60 {
        let mut held = Held::new();
        let from = before(1, 9, 30);
        held.answers(call(), TimeFrame::Min2, from, bars(from, 2, count, 5, None));
        let shown = json!(chart(&held, call(), TimeFrame::Min2).newest());
        let points = shown["moxy"].as_array().unwrap().iter().rev();
        let histograms = points.map(|point| point["histogram"].as_str().unwrap());
        let mut newest = histograms.map(|value| value.parse::<Reading>().unwrap());
        let is_up = newest.next() > newest.next();
        let word = if is_up { "UP" } else { "DOWN" };
        assert_eq!(shown["moxy_state"]["acceleration"], word, "{count}");
    }
}

/// `topic.bars` begins with the newest bars. Then come those that are new or have another value: a
/// bar that is filled in moves every line behind it.
#[test]
fn t_api_149_a_delta_has_the_bars_that_are_new_or_replaced() {
    let mut held = Held::of(vec![InstrumentId::Spx], at(9, 41, 0), false);
    let (from, all) = (before(1, 9, 30), 390 + 11);
    let mut of_two_days = bars(from, 1, 390, 5_900, None);
    of_two_days.extend(bars(at(9, 30, 0), 1, 11, 5_900, None));
    let late = of_two_days.remove(396);
    held.answers(spx(), TimeFrame::Min1, from, of_two_days.clone());
    let first = chart(&held, spx(), TimeFrame::Min1);
    assert_eq!(first.newest().bars.len(), 400);
    assert!(first.again(Some(&held.books)).is_none());
    // A bar on another time frame is none of its business.
    held.answers(spx(), TimeFrame::Min2, from, bars(from, 2, 5, 5_900, None));
    assert!(first.again(Some(&held.books)).is_none());
    held.answers(spx(), TimeFrame::Min1, from, vec![late]);
    let second = first.again(Some(&held.books)).unwrap();
    assert_eq!(second.points.len(), all);
    let delta = second.since(&first);
    // The one that came late, and the four behind it.
    let minute = |minute| format!("2027-03-10T08:{minute}:00-06:00");
    assert_eq!(starts(&delta), [36, 37, 38, 39, 40].map(minute));
    assert_eq!(delta.ema_8.len(), 5);
    // Of 401 bars the oldest is not shown, so its change is no news.
    let older = Bar {
        origin: BarOrigin::Live,
        ..of_two_days[0]
    };
    held.answers(spx(), TimeFrame::Min1, from, vec![older]);
    let third = second.again(Some(&held.books)).unwrap();
    assert!(third.since(&second).bars.is_empty());
    let newest = third.newest();
    assert_eq!((newest.bars.len(), newest.origins.len()), (400, 400));
    assert_eq!(starts(&newest)[0], "2027-03-09T08:31:00-06:00");
}

/// A VWAP belongs to the whole chart: a page would take its absence for an index.
#[test]
fn t_api_149_a_delta_keeps_the_vwap_when_its_own_bars_have_no_volume() {
    let mut held = Held::of(vec![InstrumentId::Spy], at(9, 45, 0), false);
    let (spy, from) = (SeriesKey::Instrument(InstrumentId::Spy), at(9, 30, 0));
    let with_volume = bars(from, 5, 2, 590, Some(100));
    held.answers(spy.clone(), TimeFrame::Min5, from, with_volume);
    let first = chart(&held, spy.clone(), TimeFrame::Min5);
    let from = at(9, 40, 0);
    held.answers(spy, TimeFrame::Min5, from, bars(from, 5, 1, 590, None));
    let delta = first.again(Some(&held.books)).unwrap().since(&first);
    assert_eq!(starts(&delta), ["2027-03-10T09:40:00-05:00"]);
    assert_eq!(delta.vwap.map(|values| values.len()), Some(1));
}

#[test]
fn t_api_023_what_has_no_chart_is_refused() {
    let held = Held::new();
    let books = Some(&held.books);
    let refused = |books, key: SeriesKey, time_frame| {
        let refusal = Chart::of(&held.books.registry, books, key, time_frame);
        json!(refusal.err().unwrap())
    };
    for time_frame in [TimeFrame::Min1, TimeFrame::Min10, TimeFrame::Day1] {
        let refusal = refused(books, call(), time_frame);
        assert_eq!(refusal["reason_code"], "INVALID_SHAPE");
        assert_eq!(refusal["evidence"]["field"], "tf");
    }
    // Another strike.
    let id = "SPXW:SPX:20270310:5995:C";
    let other = SeriesKey::Contract(id.parse().unwrap());
    let refusal = refused(books, other.clone(), TimeFrame::Min2);
    assert_eq!(refusal["reason_code"], "UNKNOWN_ID");
    assert_eq!(refusal["evidence"], json!({"kind": "contract", "id": id}));
    // Where nothing is known there are no bars, and that is no mistake of the page: an instrument
    // without a feed, and an option while nobody knows what the provider lists.
    let mut after_a_gap = Held::new();
    after_a_gap.takes_event(FeedEvent::Gap, at(9, 29, 0));
    let instrument = SeriesKey::Instrument;
    for (books, key) in [
        (None, instrument(InstrumentId::Spx)),
        (books, instrument(InstrumentId::Spy)),
        (None, call()),
        (Some(&after_a_gap.books), other),
    ] {
        let chart = Chart::of(&held.books.registry, books, key, TimeFrame::Min2).unwrap();
        let shown = chart.newest();
        assert!(shown.bars.is_empty() && shown.moxy_state.is_none() && shown.vwap.is_none());
    }
}

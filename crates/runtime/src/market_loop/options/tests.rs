use super::*;
use crate::market_loop::books::tests::{Held, contract};
use crate::market_loop::chart::tests::{bars, before, line};
use crate::market_loop::tests::{at, logged};
use intellect_core::market_types::{Bar, FeedEvent, Indicator};
use intellect_core::num::Qty;
use serde_json::{Value, json};

const SPX: SeriesKey = SeriesKey::Instrument(InstrumentId::Spx);

fn of(held: &Held, underlying: UnderlyingId) -> Options<'_> {
    let books = &held.books;
    let (registry, limits) = (&books.registry, books.limits);
    let min_bars = LANE_VOG_MIN_BARS;
    Options::of(
        registry,
        Some(books),
        limits,
        underlying,
        books.now,
        min_bars,
    )
}

fn known(value: impl Into<Value>) -> Value {
    json!({"value": value.into()})
}

/// Each option with its quote, Greeks (delta, gamma, theta, vega, IV) and open interest.
const QUOTED: &str = "\
    00 connected
    00 chain 6000P 5985C 5990C 5995C 6000C 5985P 5990P 5995P
    00 SPX 5991
    00 VIX 16.02
    01 5985C 9.00x1 9.40x1
    01 5985C greeks 0.66 0.011 -5.1 0.61 0.14
    01 5985C interest 100
    01 5990C 5.90x1 6.10x1
    01 5990C greeks 0.54 0.012 -5.2 0.62 0.15
    01 5990C interest 200
    01 5995C 3.80x1 4.20x1
    01 5995C greeks 0.45 0.013 -5.3 0.63 0.16
    01 5995C interest 300
    01 6000C 1.90x1 2.10x1
    01 6000C greeks 0.33 0.01 -5.4 0.64 0.17
    01 6000C interest 400
    01 5985P 2.90x1 3.10x1
    01 5985P greeks -0.34 0.014 -5.5 0.65 0.18
    01 5985P interest 500
    01 5990P 4.90x1 5.10x1
    01 5990P greeks -0.46 0.015 -5.6 0.66 0.19
    01 5990P interest 600
    01 5995P 7.90x1 8.10x1
    01 5995P greeks -0.55 0.016 -5.7 0.67 0.2
    01 5995P interest 700
    01 6000P 9.90x1 10.10x1
    01 6000P greeks -0.67 0.017 -5.8 0.68 0.21
    01 6000P interest 800";

fn at_minute(minute: &str, lines: &str) -> String {
    let lines: Vec<_> = lines.lines().map(str::trim).collect();
    format!("@{minute}\n{}", lines.join("\n"))
}

/// Each option as it stands above, and one trade of it with the volume of the day.
pub(in crate::market_loop) fn quoted_and_traded() -> Held {
    let mut held = Held::of(
        vec![InstrumentId::Spx, InstrumentId::Vix],
        at(9, 31, 0),
        false,
    );
    held.takes(&at_minute("09:31", QUOTED));
    for (option, price, volume) in [
        ("5985:C", "9.00", 10),
        ("5990:C", "6.00", 20),
        ("5995:C", "4.00", 30),
        ("6000:C", "2.00", 40),
        ("5985:P", "3.00", 10),
        ("5990:P", "5.00", 12),
        ("5995:P", "8.00", 14),
        ("6000:P", "10.00", 20),
    ] {
        let last = LastPrice {
            price: price.parse().unwrap(),
            size: None,
            day_volume: Some(Qty::new(volume)),
        };
        let trade = FeedEvent::Last {
            key: SeriesKey::Contract(contract(option)),
            last,
            source_ts: None,
        };
        held.takes_event(trade, at(9, 31, 1));
    }
    held
}

/// Every number is worked out from the lines above and 11 §6 outside of this program.
#[test]
fn t_api_116_each_figure_stands_at_its_place() {
    let mut held = quoted_and_traded();
    // One per cent up, and one per cent down.
    let closes = [(5, "5900.00"), (2, "5959.00"), (1, "5899.41")];
    let days = closes.map(|(days, close)| {
        let mut bar = bars(before(days, 9, 30), 390, 1, 5_900, None).remove(0);
        bar.close = close.parse().unwrap();
        (bar.low, bar.high) = (bar.low.min(bar.close), bar.high.max(bar.close));
        bar
    });
    held.answers(SPX, TimeFrame::Day1, before(5, 9, 30), days.into());
    let warming = json!({"unknown":
        "not enough data yet: 0 of 4 strikes have a delta and a complete history, and at least 4 are needed"});
    let no_history =
        "this needs the implied volatility of 252 earlier sessions, and none is stored yet";
    let exposure = |strike: &str, gex: &str| json!({"strike": strike, "gex": gex});
    let gamma = |strike: &str, gamma: &str| json!({"strike": strike, "gamma": gamma});
    let expected = json!({
        "symbol": "SPX",
        "instruments": ["SPX"],
        "now": "2027-03-10T08:31:01-06:00",
        "expiry": "20270310",
        "spot": "5991.00",
        "currency": "USD",
        "signal": {"lean": "BULL", "enough": true, "voted": 3, "up": 2, "neither": 1, "down": 0},
        "iv": {
            "call_iv": known("0.15"),
            "put_iv": known("0.19"),
            "atm_iv": known("0.17"),
            "realised": known(json!({"value": "0.224499", "sessions": 2})),
            "iv_to_realised": known("0.75724"),
            "favours": known("BUYERS"),
            "iv_rank": {"unknown": no_history},
            "spread": known("0.20"),
            "gamma": known("0.012"),
            "theta": known("-5.20"),
            "vega": known("0.62"),
        },
        // 389 minutes are left.
        "expected_move": known(json!({
            "amount": "27.707374",
            "low": "5963.292626",
            "high": "6018.707374",
            "pct": "0.004625",
            "prior_close": known("5899.41"),
            "lean": known("BULL"),
        })),
        "put_call": known(json!({
            "ratio": "0.980488",
            "call_premium": "41000.00",
            "put_premium": "40200.00",
            "call_share": "0.504926",
            "lean": "NEUTRAL",
        })),
        "gamma": known(json!({
            "currency": "USD",
            "net_gex": "-1055227181.40",
            "regime": known("SHORT"),
            "call_wall": "6000.00",
            "put_wall": "5990.00",
            "top_calls": [
                exposure("6000.00", "143568324.00"),
                exposure("5995.00", "139979115.90"),
                exposure("5990.00", "86140994.40"),
                exposure("5985.00", "39481289.10"),
            ],
        })),
        "zones": {
            "max_pain": known("6000.00"),
            "atm_gamma": known("0.012"),
            "resistance": known(json!([gamma("5995.00", "0.013"), gamma("6000.00", "0.01")])),
            "support": known(json!([gamma("5990.00", "0.015"), gamma("5985.00", "0.014")])),
            "lean": known("BULL"),
        },
        "moxy": {"calls": &warming, "puts": &warming, "lean": &warming},
    });
    let found = json!(of(&held, UnderlyingId::Spx).intelligence());
    for (field, expected) in expected.as_object().unwrap() {
        assert_eq!(&found[field], expected, "{field}");
    }
    assert_eq!(found, expected);
    held.takes(&at_minute("09:31", "02 6000C interest 100000"));
    let found = json!(of(&held, UnderlyingId::Spx).intelligence());
    assert_eq!(found["gamma"]["value"]["regime"], known("LONG"));
}

/// The price of a mirror image falls where the other one rises.
fn mirrored(bars: &[Bar]) -> Vec<Bar> {
    let ten: Px = "10".parse().unwrap();
    let other = |price: Px| ten.checked_sub(price).unwrap();
    let mirrored = bars.iter().map(|bar| Bar {
        open: other(bar.open),
        high: other(bar.low),
        low: other(bar.high),
        close: other(bar.close),
        ..*bar
    });
    mirrored.collect()
}

fn times(bars: &[Bar], count: i64) -> Vec<Bar> {
    let times = |price: Px| Px::from_micros(price.micros() * count);
    let summed = bars.iter().map(|bar| Bar {
        open: times(bar.open),
        high: times(bar.high),
        low: times(bar.low),
        close: times(bar.close),
        ..*bar
    });
    summed.collect()
}

/// The points of Moxy of these bars, and whether the last momentum is above its signal.
fn moxy(bars: &[Bar]) -> (Vec<Value>, bool) {
    use Indicator::{MoxyHistogram, MoxyMomentum, MoxySignal};
    let registry = Registry::shipped().unwrap();
    let lines = [MoxyMomentum, MoxySignal, MoxyHistogram]
        .map(|indicator| line(InstrumentId::Spx, TimeFrame::Min2, bars, indicator));
    let [momentum, signal, histogram] = lines;
    let is_bull = !histogram.last().unwrap().as_str().unwrap().starts_with('-');
    let points = bars.iter().zip(momentum).zip(signal).zip(histogram);
    let points = points.filter(|(_, histogram)| histogram.is_string());
    let points = points.map(|(((bar, momentum), signal), histogram)| {
        let start = registry.local_time(InstrumentId::Spx, bar.ts);
        json!({"start": start, "momentum": momentum, "signal": signal, "histogram": histogram})
    });
    (points.collect(), is_bull)
}

/// Where the history of an option of SPX begins.
fn window(held: &Held) -> TsNs {
    let (books, retention) = (&held.books, &held.books.retention);
    let window = retention.options(&books.registry, UnderlyingId::Spx, books.now);
    window.unwrap()
}

/// At 10:50, with the histories of fourteen contracts in every state that a feed alone can give.
/// 5975C has the same price from 09:40 to 09:56 and from 10:10 to 10:22, and 6000C from 09:30 to
/// 09:50. One of tomorrow is listed too.
fn filled() -> Held {
    let instruments = vec![InstrumentId::Spx, InstrumentId::Vix];
    let mut held = Held::of(instruments, at(10, 50, 0), false);
    let mut lines = "00 connected\n00 SPX 5991\n00 VIX 16.02".to_owned();
    let mut contracts = vec!["SPXW:SPX:20270311:5990:C".parse().unwrap()];
    for (strike, call, put) in [
        (6005, "0.05", "-0.8"),
        (5975, "0.8", "-0.05"),
        (5980, "0.65", "-0.2"),
        (5985, "0.6", "-0.34"),
        (5990, "0.54", "-0.46"),
        (5995, "0.45", "-0.55"),
        (6000, "0.33", "-0.66"),
    ] {
        for (right, delta, iv) in [("P", put, "0.19"), ("C", call, "0.15")] {
            contracts.push(contract(&format!("{strike}:{right}")));
            let option = format!("{strike}{right}");
            lines += &format!("\n01 {option} 4.90x1 5.10x1");
            lines += &format!("\n01 {option} greeks {delta} 0.01 -5 0.6 {iv}");
        }
    }
    let listed = FeedEvent::Chain {
        underlying: UnderlyingId::Spx,
        contracts,
    };
    held.takes_event(listed, at(10, 50, 0));
    held.takes(&at_minute("10:50", &lines));
    let window = window(&held);
    let yesterday = bars(before(1, 9, 30), 2, 195, 5, None);
    let calls = bars(at(9, 30, 0), 2, 40, 5, None);
    let puts = mirrored(&calls);
    let first = bars(window, 2, 1, 5, None);
    let mut quiet = calls.clone();
    quiet.drain(20..26);
    quiet.drain(5..13);
    let mut fill = |option: &str, from: TsNs, two_minutes: &[&[Bar]]| {
        let key = SeriesKey::Contract(contract(option));
        for time_frame in [TimeFrame::Min5, TimeFrame::Min15] {
            held.answers(key.clone(), time_frame, from, Vec::new());
        }
        held.answers(key, TimeFrame::Min2, from, two_minutes.concat());
    };
    fill("5975:C", window, &[&yesterday, &quiet]);
    for strike in [5980, 5985, 5990, 5995] {
        fill(&format!("{strike}:C"), window, &[&yesterday, &calls]);
    }
    for strike in [5980, 5985] {
        fill(&format!("{strike}:P"), window, &[&yesterday, &puts]);
    }
    for strike in [5990, 5995, 6000] {
        fill(&format!("{strike}:P"), window, &[&first, &yesterday, &puts]);
    }
    fill("6000:C", window, &[&yesterday[175..], &calls[10..38]]);
    fill("6005:C", at(9, 30, 0), &[&calls]);
    held
}

/// Of the call and the put of a strike: its state and how many bars are held.
const STATES: [(&str, [(&str, u32); 2]); 7] = [
    ("5975", [("COMPLETE", 221), ("UNFILLED", 0)]),
    ("5980", [("COMPLETE", 235), ("COMPLETE", 235)]),
    ("5985", [("COMPLETE", 235), ("COMPLETE", 235)]),
    ("5990", [("COMPLETE", 235), ("COMPLETE", 236)]),
    ("5995", [("COMPLETE", 235), ("COMPLETE", 236)]),
    ("6000", [("LISTED_LATE", 48), ("COMPLETE", 236)]),
    ("6005", [("GAPPED", 40), ("UNFILLED", 0)]),
];

#[test]
fn t_api_117_every_strike_of_today_has_the_state_of_its_history() {
    let held = filled();
    let strikes = STATES.iter().flat_map(|(strike, sides)| {
        let sides = sides.iter().zip([("CALL", "C"), ("PUT", "P")]);
        sides.map(move |((state, bars), (side, right))| {
            json!({
                "contract_id": format!("SPXW:SPX:20270310:{strike}:{right}"),
                "side": side,
                "strike": format!("{strike}.00"),
                "state": state,
                "bars": bars,
            })
        })
    });
    let expected = json!({
        "symbol": "SPX",
        "currency": "USD",
        "zone": "America/Chicago",
        "atm_strike": "5990.00",
        "min_bars": 200,
        "instruments": ["SPX"],
        "strikes": strikes.collect::<Vec<_>>(),
    });
    assert_eq!(json!(of(&held, UnderlyingId::Spx).strikes()), expected);
}

#[test]
fn t_api_118_the_context_has_vix_the_move_and_both_momenta() {
    let held = filled();
    let calls = bars(at(9, 30, 0), 2, 40, 5, None);
    let state = |is_up: bool| {
        let [momentum, acceleration, zero_line] = match is_up {
            true => ["BULL", "UP", "ABOVE"],
            false => ["BEAR", "DOWN", "BELOW"],
        };
        json!({"momentum": momentum, "acceleration": acceleration, "zero_line": zero_line})
    };
    let (_, is_bull) = moxy(&times(&calls, 4));
    let expected = json!({
        "symbol": "SPX",
        "vix": {"value": "16.02", "regime": "15_to_20"},
        // 310 minutes are left, and the ATM IV is 0.17.
        "expected_move": {"amount": "24.734402", "low": "5966.265598", "high": "6015.734402"},
        "moxy_calls": state(is_bull),
        "moxy_puts": state(!is_bull),
        "strikes_ready": 10,
        "strikes_total": 13,
    });
    assert_eq!(json!(of(&held, UnderlyingId::Spx).context()), expected);
}

/// The calls have one strike that is listed late, and none of the puts of the band is left out.
#[test]
fn t_api_116_the_aggregate_says_its_points_its_strikes_and_those_left_out() {
    let held = filled();
    let calls = bars(at(9, 30, 0), 2, 40, 5, None);
    let found = json!(of(&held, UnderlyingId::Spx).intelligence())["moxy"].take();
    for (side, bars, strikes, left_out) in [
        ("calls", times(&calls, 4), 4, 1),
        ("puts", times(&mirrored(&calls), 5), 5, 0),
    ] {
        let found = &found[side]["value"];
        let (points, is_bull) = moxy(&bars);
        assert_eq!(points.len(), 7);
        assert_eq!(found["points"], json!(points), "{side}");
        let momentum = if is_bull { "BULL" } else { "BEAR" };
        assert_eq!(found["state"]["momentum"], momentum);
        assert_eq!(
            (&found["strikes"], &found["left_out"]),
            (&json!(strikes), &json!(left_out))
        );
    }
    assert_eq!(
        found["puts"]["value"]["points"][0]["start"],
        "2027-03-10T09:36:00-06:00"
    );
}

#[test]
fn t_api_123_the_readiness_names_every_contract_that_is_not_complete() {
    let held = filled();
    let named = |options: &[&str]| {
        let options = options.iter().map(|it| contract(it).to_string());
        options.collect::<Vec<_>>()
    };
    let quiet = |option: &str, from: &str, to: &str| {
        let [from, to] = [from, to].map(|it| format!("2027-03-10T{it}:00-06:00"));
        json!({"contract_id": named(&[option])[0], "from": from, "to": to})
    };
    let expected = json!({
        "symbol": "SPX",
        "ready_pct": "0.769231",
        "gate_pct": "1.00",
        "entries_open": false,
        "complete": 10,
        "fillable": 13,
        "filling": [],
        "gapped": named(&["6005:C"]),
        "listed_late": named(&["6000:C"]),
        "vendor_unavailable": [],
        "unfilled": named(&["5975:P", "6005:P"]),
        "quiet": [
            quiet("5975:C", "08:40", "08:56"),
            quiet("5975:C", "09:10", "09:22"),
            quiet("6000:C", "08:30", "08:50"),
        ],
        "oldest_incomplete": named(&["5975:P"])[0],
        "source": "synthetic",
        "last_topup": null,
        "next_topup": null,
        "vog_ready": 10,
        "vog_min_bars": 200,
        "moxy_ready": 11,
        "moxy_min_bars": 35,
        "full_history": 3,
        "window_sessions": 10,
    });
    assert_eq!(json!(of(&held, UnderlyingId::Spx).readiness()), expected);
}

/// 200 bars for VOG and 35 for Moxy, and one fewer is not enough.
#[test]
fn t_api_123_a_history_is_long_enough_from_the_least_number_of_bars_on() {
    for (count, ready) in [(34, (0, 0)), (35, (0, 1)), (199, (0, 1)), (200, (1, 1))] {
        let mut held = Held::new();
        let key = SeriesKey::Contract(contract("5990:C"));
        // A session has 195 of them.
        let of_one = count.min(195);
        for (days, count) in [(2, of_one), (1, count - of_one)] {
            let from = before(days, 9, 30);
            let bars = bars(from, 2, count, 5, None);
            held.answers(key.clone(), TimeFrame::Min2, from, bars);
        }
        let shown = of(&held, UnderlyingId::Spx).readiness();
        assert_eq!((shown.vog_ready, shown.moxy_ready), ready, "{count}");
    }
}

/// One with a hole is not a full one, however far back it goes.
#[test]
fn t_api_123_only_a_complete_history_is_a_full_one() {
    let mut held = filled();
    let (key, from) = (SeriesKey::Contract(contract("6005:P")), window(&held));
    held.answers(key, TimeFrame::Min2, from, bars(from, 2, 1, 5, None));
    let shown = of(&held, UnderlyingId::Spx).readiness();
    let gapped = ["6005:C", "6005:P"].map(|it| Text(contract(it)));
    assert_eq!((shown.gapped, shown.full_history), (gapped.into(), 3));
}

/// One that has bars is older than none, and of two with bars the one whose last bar is older.
#[test]
fn t_api_123_the_oldest_incomplete_history_is_the_one_that_ends_first() {
    let mut held = Held::new();
    let oldest =
        |held: &Held| json!(of(held, UnderlyingId::Spx).readiness())["oldest_incomplete"].take();
    let id = |option| json!(contract(option).to_string());
    assert_eq!(oldest(&held), id("5990:C"));
    let fill = |held: &mut Held, option, days| {
        let (key, from) = (SeriesKey::Contract(contract(option)), before(days, 9, 30));
        held.answers(key, TimeFrame::Min2, from, bars(from, 2, 3, 5, None));
    };
    fill(&mut held, "5990:C", 1);
    assert_eq!(oldest(&held), id("5990:P"));
    fill(&mut held, "5990:P", 2);
    assert_eq!(oldest(&held), id("5990:P"));
    fill(&mut held, "5990:P", 1);
    assert_eq!(oldest(&held), id("5990:C"));
    // 5975C is complete and ends at the same time, and 6000C ends earlier and cannot be filled.
    let mut held = filled();
    for option in ["5975:P", "6005:P"] {
        let (key, from) = (SeriesKey::Contract(contract(option)), at(9, 30, 0));
        held.answers(key, TimeFrame::Min2, from, bars(from, 2, 40, 5, None));
    }
    assert_eq!(oldest(&held), id("5975:P"));
}

/// Nothing is made up for an instrument that this run does not serve, and none of its answers
/// fails.
#[test]
fn t_api_123_an_instrument_without_a_feed_has_nothing_and_no_source() {
    let held = filled();
    let spy = of(&held, UnderlyingId::Spy);
    let readiness = json!(spy.readiness());
    assert_eq!(
        (&readiness["ready_pct"], &readiness["source"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(
        (&readiness["fillable"], &readiness["entries_open"]),
        (&json!(0), &json!(false))
    );
    assert_eq!(readiness["oldest_incomplete"], Value::Null);
    let strikes = json!(spy.strikes());
    assert_eq!(
        (&strikes["strikes"], &strikes["atm_strike"]),
        (&json!([]), &Value::Null)
    );
    assert_eq!(
        (&strikes["zone"], &strikes["instruments"]),
        (&json!("America/New_York"), &json!(["SPX"]))
    );
    // VIX is there, whatever is asked for.
    let context = json!(spy.context());
    assert_eq!(context["vix"]["value"], "16.02");
    assert_eq!(
        (&context["expected_move"], &context["strikes_total"]),
        (&Value::Null, &json!(0))
    );
    let intelligence = json!(spy.intelligence());
    assert_eq!(
        (&intelligence["spot"], &intelligence["expiry"]),
        (&Value::Null, &Value::Null)
    );
    let signal = json!({
        "lean": "NEUTRAL", "enough": false, "voted": 0, "up": 0, "neither": 0, "down": 0,
    });
    assert_eq!(intelligence["signal"], signal);
}

/// Of all the reasons it is the only one that is a defect, so it is the only one in the log.
#[test]
fn a_figure_that_does_not_fit_its_number_is_logged() {
    let shown = |unknown: Unknown| logged(|| drop(super::known(Err::<(), _>(unknown), |()| ())));
    let line = "ERROR a figure of the options is missing: \
                this figure could not be worked out, which should never happen";
    assert_eq!(shown(Unknown::OutOfRange), [line]);
    let nothing: [&str; 0] = [];
    assert_eq!(shown(Unknown::NoneInTheBand), nothing);
}

/// The options of today are over, and those of tomorrow are not listed.
#[test]
fn after_the_close_the_next_session_counts() {
    let mut held = Held::of(vec![InstrumentId::Spx], at(15, 59, 59), false);
    held.takes("@15:59\n59 connected\n59 chain 5990C 5990P");
    let strikes = |held: &Held| of(held, UnderlyingId::Spx).strikes().strikes.len();
    assert_eq!(strikes(&held), 2);
    held.waits(at(16, 0, 0));
    assert_eq!(strikes(&held), 0);
}

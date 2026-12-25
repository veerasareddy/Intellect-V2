use super::average::{Average, Missing, Value, Window, difference, quotient, read};
use super::rules::momentum;
use super::*;
use crate::bars::{BarBook, BarLimits, Retention};
use crate::quotes::{FeedLimits, QuoteBook};
use intellect_core::enums::BarOrigin;
use intellect_core::market_types::{
    BarSeries, FeedEpoch, FeedEvent, FeedMessage, LastPrice, PriceBasis, Provider, SeriesKey,
};
use intellect_core::num::{Carried, Px, Qty, Reading, fraction};
use intellect_core::scope::UnderlyingId;
use proptest::prelude::*;
use serde_json::Value as Json;
use std::sync::LazyLock;
use std::time::Duration;

const VECTORS: &str = include_str!("../../../../testdata/golden/indicators.json");
const MINUTE: i64 = 60_000_000_000;

/// Read once: the calendars take longer than all the rest.
fn registry() -> Arc<Registry> {
    static SHIPPED: LazyLock<Arc<Registry>> =
        LazyLock::new(|| Arc::new(Registry::shipped().unwrap()));
    Arc::clone(&SHIPPED)
}

/// Minutes after the open of Wednesday, 2027-03-10: 09:30 in New York.
fn at(minutes: i64) -> TsNs {
    let open: jiff::Timestamp = "2027-03-10T14:30:00Z".parse().unwrap();
    let open = i64::try_from(open.as_nanosecond()).unwrap();
    TsNs(open + minutes * MINUTE)
}

/// A decimal with up to twelve places, as it is carried.
fn carried(text: &str) -> Carried {
    let (sign, digits) = text.strip_prefix('-').map_or((1, text), |rest| (-1, rest));
    let (whole, places) = digits.split_once('.').unwrap_or((digits, ""));
    let digits: i128 = format!("{whole}{places:0<12}").parse().unwrap();
    Carried::from_trillionths(sign * digits)
}

fn reading(text: &str) -> Option<Reading> {
    Some(text.parse().unwrap())
}

fn px(text: &str) -> Px {
    text.parse().unwrap()
}

fn bar(ts: TsNs, prices: [&str; 4], volume: Option<i64>) -> Bar {
    let [open, high, low, close] = prices.map(px);
    Bar {
        ts,
        open,
        high,
        low,
        close,
        volume: volume.map(Qty::new),
        origin: BarOrigin::Live,
        partial: false,
    }
}

/// Bars of two minutes, one after the other from the open on, each with one price.
fn flat(prices: &[&str]) -> Vec<Bar> {
    let of = |(index, price): (i64, &&str)| bar(at(index * 2), [*price; 4], None);
    (0..).zip(prices).map(of).collect()
}

/// On SPY, whose hours reach around the regular session.
fn on_spy(time_frame: TimeFrame, wanted: &[Indicator], keep: usize) -> Indicators {
    Indicators::new(registry(), InstrumentId::Spy, time_frame, wanted, keep).unwrap()
}

/// The bars come one at a time.
fn one_by_one(lines: &mut Indicators, bars: &[Bar]) {
    for newest in 1..=bars.len() {
        let defects = lines.follow(&bars[..newest], &bars[newest - 1..newest]);
        assert_eq!(defects, []);
    }
}

/// The values of the first line as they are carried, the oldest first.
fn values(lines: &Indicators) -> Vec<Option<Carried>> {
    let newest_first = lines.lines[0].values.iter();
    newest_first.rev().map(|value| value.ok()).collect()
}

/// `ema 21`, `macd_signal 12 26 9`.
fn indicator(name: &str) -> Indicator {
    let mut words = name.split(' ');
    let kind = words.next().unwrap();
    let numbers: Vec<u32> = words.map(|it| it.parse().unwrap()).collect();
    match (kind, &numbers[..]) {
        ("ema", &[length]) => Indicator::Ema { length },
        ("sma", &[length]) => Indicator::Sma { length },
        ("hma", &[length]) => Indicator::Hma { length },
        ("vwap", []) => Indicator::Vwap,
        ("heikin_ashi_open", []) => Indicator::HeikinAshiOpen,
        ("heikin_ashi_close", []) => Indicator::HeikinAshiClose,
        ("moxy_momentum", []) => Indicator::MoxyMomentum,
        ("moxy_signal", []) => Indicator::MoxySignal,
        ("moxy_histogram", []) => Indicator::MoxyHistogram,
        ("macd", &[fast, slow]) => Indicator::Macd { fast, slow },
        ("macd_signal", &[fast, slow, signal]) => Indicator::MacdSignal { fast, slow, signal },
        ("macd_histogram", &[fast, slow, signal]) => {
            Indicator::MacdHistogram { fast, slow, signal }
        }
        ("rsi", &[length]) => Indicator::Rsi { length },
        ("stochastic_k", &[k]) => Indicator::StochasticK { k },
        ("stochastic_d", &[k, d]) => Indicator::StochasticD { k, d },
        ("adx", &[length]) => Indicator::Adx { length },
        ("plus_di", &[length]) => Indicator::PlusDi { length },
        ("minus_di", &[length]) => Indicator::MinusDi { length },
        ("ema_distance", &[length]) => Indicator::EmaDistance { length },
        ("atr_expansion", &[length]) => Indicator::AtrExpansion { length },
        ("relative_volume", &[length]) => Indicator::RelativeVolume { length },
        ("opening_high", &[minutes]) => Indicator::OpeningHigh { minutes },
        ("opening_low", &[minutes]) => Indicator::OpeningLow { minutes },
        ("roc", &[bars]) => Indicator::Roc { bars },
        _ => panic!("no indicator is called {name}"),
    }
}

/// Every one of them, with short lengths, so that few bars show all of it.
const ALL: [&str; 24] = [
    "ema 3",
    "sma 3",
    "hma 5",
    "vwap",
    "heikin_ashi_open",
    "heikin_ashi_close",
    "moxy_momentum",
    "moxy_signal",
    "moxy_histogram",
    "macd 2 4",
    "macd_signal 2 4 3",
    "macd_histogram 2 4 3",
    "rsi 3",
    "stochastic_k 3",
    "stochastic_d 3 2",
    "adx 3",
    "plus_di 3",
    "minus_di 3",
    "ema_distance 3",
    "atr_expansion 3",
    "relative_volume 3",
    "opening_high 6",
    "opening_low 6",
    "roc 3",
];

/// Whether the value is there or not, up to the last digit that is carried.
#[test]
fn every_golden_vector_is_met_to_the_last_digit() {
    let file: Json = serde_json::from_str(VECTORS).unwrap();
    let (mut seen, mut wrong) = (Vec::new(), Vec::new());
    for vector in file["vectors"].as_array().unwrap() {
        let minutes = vector["time_frame_minutes"].as_i64().unwrap_or(2);
        let time_frame = match minutes {
            2 => TimeFrame::Min2,
            5 => TimeFrame::Min5,
            60 => TimeFrame::Hour1,
            other => panic!("no vector has bars of {other} minutes"),
        };
        let of = |(index, it): (usize, &Json)| {
            let opens = vector["minutes"].get(index).and_then(Json::as_i64);
            let opens = opens.unwrap_or(i64::try_from(index).unwrap() * minutes);
            let price = |place: usize| it.as_str().or_else(|| it[place].as_str()).unwrap();
            bar(at(opens), [0, 1, 2, 3].map(price), it[4].as_i64())
        };
        let bars = vector["bars"].as_array().unwrap().iter();
        let bars: Vec<Bar> = bars.enumerate().map(of).collect();
        for (name, expected) in vector["lines"].as_object().unwrap() {
            let expected = expected.as_array().unwrap().iter();
            let expected: Vec<_> = expected.map(|it| it.as_str().map(carried)).collect();
            let mut lines = on_spy(time_frame, &[indicator(name)], bars.len());
            one_by_one(&mut lines, &bars);
            let got = values(&lines);
            if got != expected {
                let vector = &vector["name"];
                wrong.push(format!("{name} of {vector}: {got:?}, not {expected:?}"));
            }
            seen.push(name.split(' ').next().unwrap().to_owned());
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    for name in ALL {
        let kind = name.split(' ').next().unwrap();
        assert!(seen.iter().any(|it| it == kind), "{kind} has no vector");
    }
}

#[test]
fn the_single_steps_of_the_specification_are_met() {
    let file: Json = serde_json::from_str(VECTORS).unwrap();
    let steps = file["single_steps"].as_array().unwrap();
    assert_eq!(steps.len(), 3);
    for step in steps {
        let [difference, atr] = ["difference", "atr"].map(|it| carried(step[it].as_str().unwrap()));
        let value = momentum(Ok(difference), Ok(atr));
        assert_eq!(
            value.ok(),
            step["carried"].as_str().map(carried),
            "{}",
            step["name"]
        );
        let expected = step["read"].as_str().map(|it| it.parse().unwrap());
        assert_eq!(read(value).ok(), expected, "{}", step["name"]);
    }
}

/// A line holds the newest values, the newest first, and each one is rounded when it is read.
#[test]
fn a_line_is_read_in_millionths_with_the_newest_value_first() {
    let bars = flat(&["4.00", "4.05", "4.15", "4.10", "4.00"]);
    let wanted = [Indicator::Ema { length: 3 }, Indicator::Sma { length: 1 }];
    let mut lines = on_spy(TimeFrame::Min2, &wanted, 4);
    one_by_one(&mut lines, &bars);
    let ema = [
        reading("4.041667"),
        reading("4.083333"),
        reading("4.066667"),
        None,
    ];
    let closes = ["4.00", "4.10", "4.15", "4.05"].map(reading);
    let expected = [(wanted[0], ema), (wanted[1], closes)].map(|(indicator, values)| Line {
        indicator,
        values: values.to_vec(),
    });
    assert_eq!(lines.lines(), expected);
}

/// 11 §5a, point 5: an average needs all of its inputs in a row.
#[test]
fn an_average_begins_again_after_an_input_without_a_value() {
    let input = |number: i128| Ok(Carried::from_trillionths(number * Carried::SCALE));
    let inputs = [
        input(1),
        Err(Missing::Unknown),
        input(2),
        input(4),
        input(6),
    ];
    let none = Err(Missing::Unknown);
    for (mut average, last) in [
        // The seed is 3; then 2 × 6 + 3 over 3, and 6 + 3 over 2.
        (Average::exponential(2), carried("5")),
        (Average::wilder(2), carried("4.5")),
    ] {
        let values = inputs.map(|input| average.push(input));
        assert_eq!(values, [none, none, none, input(3), Ok(last)]);
        // It ran already and begins again all the same.
        let values = [none, input(8), input(10)].map(|input| average.push(input));
        assert_eq!(values, [none, none, input(9)]);
    }
    let mut mean = Window::new(2);
    let values = inputs.map(|input| mean.mean(input));
    assert_eq!(values, [none, none, none, input(3), input(5)]);
}

/// The same for a line on a line: the signal of Moxy after the ATR has read as zero.
#[test]
fn the_signal_of_moxy_begins_again_after_a_bar_without_a_momentum() {
    let mut bars: Vec<Bar> = (0..60)
        .map(|index| bar(at(index * 2), ["10"; 4], None))
        .collect();
    for moving in &mut bars[40..] {
        (moving.high, moving.low) = (px("11"), px("9"));
    }
    let shown = |indicator| {
        let mut lines = on_spy(TimeFrame::Min2, &[indicator], bars.len());
        one_by_one(&mut lines, &bars);
        values(&lines).iter().position(Option::is_some)
    };
    assert_eq!(shown(Indicator::MoxyMomentum), Some(40));
    assert_eq!(shown(Indicator::MoxySignal), Some(48));
}

#[test]
fn a_length_of_zero_gives_no_value() {
    let bars = flat(&["1", "2", "3", "4"]);
    for name in [
        "ema 0",
        "sma 0",
        "hma 0",
        // Half of it is no bar at all.
        "hma 1",
        "macd 0 0",
        "rsi 0",
        "stochastic_k 0",
        "stochastic_d 2 0",
        "adx 0",
        "plus_di 0",
        "ema_distance 0",
        "atr_expansion 0",
        "relative_volume 0",
    ] {
        let mut lines = on_spy(TimeFrame::Min2, &[indicator(name)], 4);
        one_by_one(&mut lines, &bars);
        assert_eq!(values(&lines), [None; 4], "{name}");
    }
}

#[test]
fn an_opening_range_that_no_whole_number_of_bars_fills_is_refused() {
    let new = |minutes, time_frame| {
        let made = |wanted| {
            let lines = Indicators::new(registry(), InstrumentId::Spy, time_frame, &[wanted], 1);
            lines.map(|_| ())
        };
        let high = made(Indicator::OpeningHigh { minutes });
        assert_eq!(made(Indicator::OpeningLow { minutes }), high);
        high
    };
    assert_eq!(new(30, TimeFrame::Min10), Ok(()));
    assert_eq!(new(10, TimeFrame::Min10), Ok(()));
    for (minutes, time_frame) in [
        (15, TimeFrame::Min10),
        (5, TimeFrame::Min10),
        (0, TimeFrame::Min1),
    ] {
        let refused = IndicatorError::OpeningRange {
            minutes,
            time_frame,
        };
        assert_eq!(new(minutes, time_frame), Err(refused));
    }
    let message = new(15, TimeFrame::Min10).unwrap_err().to_string();
    assert_eq!(
        message,
        "no whole number of bars of 600 seconds fills an opening range of 15 minutes"
    );
}

/// An index has no extended hours, so its day begins with the bar of the regular open.
#[test]
fn the_first_bar_of_an_index_belongs_to_its_opening_range() {
    let bars = [
        bar(at(0), ["10", "12", "9", "11"], None),
        bar(at(5), ["11", "13", "8", "11"], None),
    ];
    let wanted = [Indicator::OpeningHigh { minutes: 5 }];
    let lines = Indicators::new(registry(), InstrumentId::Spx, TimeFrame::Min5, &wanted, 2);
    let mut lines = lines.unwrap();
    assert_eq!(lines.follow(&bars, &[]), []);
    assert_eq!(values(&lines), [None, Some(carried("12"))]);
}

/// The VWAP on bars of one hour that open at these minutes, each with its own price and volume.
fn hourly_vwap(minutes: &[i64]) -> Vec<Option<Carried>> {
    let of = |&open: &i64| {
        let price = (open / 10 + 200).to_string();
        bar(at(open), [&price; 4], Some(open.rem_euclid(7) + 1))
    };
    let bars: Vec<Bar> = minutes.iter().map(of).collect();
    let mut lines = on_spy(TimeFrame::Hour1, &[Indicator::Vwap], bars.len());
    one_by_one(&mut lines, &bars);
    values(&lines)
}

/// 11 §5a, row VWAP and point 5: the sum of a part of the day never passes as that of the day.
#[test]
fn a_vwap_needs_every_bar_since_the_regular_open() {
    // From 09:30 on; the bar of 15:30 is cut at 16:00, and three hours follow it.
    let day = [0, 60, 120, 180, 240, 300, 360, 390, 450, 510];
    let whole = hourly_vwap(&day);
    assert!(whole.iter().all(Option::is_some));
    for missing in 0..day.len() {
        let mut holed = day.to_vec();
        holed.remove(missing);
        // Up to the hole the values are those of the whole day, and after it there are none.
        let mut expected = whole[..missing].to_vec();
        expected.resize(holed.len(), None);
        assert_eq!(hourly_vwap(&holed), expected, "without {}", day[missing]);
    }
    // A bar that opens a minute after the open is not the first one of the day, and one that opens
    // a minute after the end of the last one does not follow it.
    assert_eq!(hourly_vwap(&[1, 61]), [None; 2]);
    assert_eq!(hourly_vwap(&[0, 61])[1], None);
    // The bars of 09:00 and of 15:30 are cut short. The hour that they lack together does not hide
    // that the bar of 17:00 is lost.
    let cut_twice = hourly_vwap(&[-30, 0, 60, 120, 180, 240, 300, 360, 390, 510]);
    assert_eq!(cut_twice[1..9], whole[..8]);
    assert_eq!((cut_twice[0], cut_twice[9]), (None, None));
    // A bar of a day opens at the regular open, so each one begins again.
    let days = [(0, "200"), (1440, "300")].map(|(open, it)| bar(at(open), [it; 4], Some(10)));
    let mut lines = on_spy(TimeFrame::Day1, &[Indicator::Vwap], 2);
    one_by_one(&mut lines, &days);
    assert_eq!(values(&lines), ["200", "300"].map(|it| Some(carried(it))));
}

/// Bars that come late give the values back, those of an older day too.
#[test]
fn a_bar_that_is_filled_in_gives_the_vwap_back() {
    let opens = [0, 2, 4, 1440, 1442];
    let bars = opens.map(|open| {
        let price = (200 + open % 100).to_string();
        bar(at(open), [&price; 4], Some(open % 7 + 1))
    });
    let wanted = [Indicator::Vwap];
    let mut whole = on_spy(TimeFrame::Min2, &wanted, bars.len());
    one_by_one(&mut whole, &bars);
    assert!(values(&whole).iter().all(Option::is_some));
    for late in 0..bars.len() {
        let without = [&bars[..late], &bars[late + 1..]].concat();
        let mut lines = on_spy(TimeFrame::Min2, &wanted, bars.len());
        one_by_one(&mut lines, &without);
        lines.follow(&bars, &bars[late..=late]);
        assert_eq!(values(&lines), values(&whole), "{late}");
    }
}

/// Zero is a volume that is known, and still nothing can be divided by it (11 §5a, point 5).
#[test]
fn a_zero_is_a_known_input_and_no_divisor() {
    let shown = |name: &str, bars: &[(&str, i64)]| {
        let of = |(index, (price, volume)): (i64, &(&str, i64))| {
            bar(at(index * 2), [*price; 4], Some(*volume))
        };
        let bars: Vec<Bar> = (0..).zip(bars).map(of).collect();
        let mut lines = on_spy(TimeFrame::Min2, &[indicator(name)], bars.len());
        one_by_one(&mut lines, &bars);
        values(&lines)
    };
    let is = |text: &str| Some(carried(text));
    // The first bar has no volume to divide by. It is known, so the next one has a value.
    let expected = [None, is("6"), is("6"), is("7")];
    let bars = [("5", 0), ("6", 10), ("9", 0), ("8", 10)];
    assert_eq!(shown("vwap", &bars), expected);
    let bars = [("1", 0), ("1", 0), ("1", 30), ("1", 0), ("1", 45)];
    let expected = [None, None, None, is("0"), is("3")];
    assert_eq!(shown("relative_volume 2", &bars), expected);
    let bars = [("0", 1), ("5", 1), ("0", 1), ("0", 1)];
    assert_eq!(shown("roc 1", &bars), [None, None, is("-100"), None]);
}

/// 11 §5a, point 6. Nothing wraps round, and the log hears of it.
#[test]
fn what_does_not_fit_is_no_value_and_a_defect() {
    let highest = Bar {
        close: Px::from_micros(i64::MAX),
        ..flat(&["1"])[0]
    };
    let lowest = Bar {
        close: Px::from_micros(1),
        ts: at(2),
        ..highest
    };
    let wanted = [Indicator::Roc { bars: 1 }, Indicator::Sma { length: 1 }];
    let mut lines = on_spy(TimeFrame::Min2, &wanted, 2);
    assert_eq!(lines.follow(&[lowest], &[]), []);
    let risen = Bar {
        ts: at(4),
        ..highest
    };
    assert_eq!(lines.follow(&[lowest, risen], &[risen]), [wanted[0]]);
    assert_eq!(lines.lines()[0].values, [None, None]);
    // It is named once, however many bars have it.
    let again = [
        lowest,
        risen,
        Bar {
            ts: at(6),
            ..lowest
        },
        Bar {
            ts: at(8),
            ..highest
        },
    ];
    let mut lines = on_spy(TimeFrame::Min2, &wanted, 2);
    assert_eq!(lines.follow(&again, &[]), [wanted[0]]);
    // The largest step of all: a price times a volume.
    let traded = Bar {
        volume: Some(Qty::new(i64::MAX)),
        ..highest
    };
    let mut lines = on_spy(TimeFrame::Min2, &[Indicator::Vwap], 1);
    assert_eq!(lines.follow(&[traded], &[]), [Indicator::Vwap]);
    assert_eq!(values(&lines), [None]);
    // One such bar fits, and the sum of two does not.
    let large = [0, 2].map(|minutes| bar(at(minutes), ["3600000"; 4], Some(i64::MAX)));
    let mut lines = on_spy(TimeFrame::Min2, &[Indicator::Vwap], 2);
    assert_eq!(lines.follow(&large, &[]), [Indicator::Vwap]);
    assert_eq!(values(&lines), [Some(carried("3600000")), None]);
}

/// The same for the steps that no price can bring to their limit.
#[test]
fn no_step_of_an_average_wraps_round() {
    let of = Carried::from_trillionths;
    let (most, half) = (i128::MAX, i128::MAX / 2);
    let too_much = Err(Missing::Overflow);
    let last = |inputs: &[i128], step: &mut dyn FnMut(Value) -> Value| {
        inputs.iter().map(|input| step(Ok(of(*input)))).last()
    };
    let mut window = Window::new(2);
    let mean = &mut |input| window.mean(input);
    // The sum with the new input, and the sum without the one that leaves.
    assert_eq!(last(&[most, 1], mean), Some(too_much));
    assert_eq!(last(&[-most, most, 1], mean), Some(too_much));
    let mut window = Window::new(2);
    let mean = &mut |input| window.weighted_mean(input);
    // Twice the newest, and the sum of the two parts.
    assert_eq!(last(&[0, most], mean), Some(too_much));
    window = Window::new(2);
    let mean = &mut |input| window.weighted_mean(input);
    assert_eq!(last(&[half, half], mean), Some(too_much));
    // Twice the input, and its sum with the last value.
    let mut average = Average::exponential(1);
    let next = &mut |input| average.push(input);
    assert_eq!(last(&[1, most], next), Some(too_much));
    let mut average = Average::wilder(2);
    let next = &mut |input| average.push(input);
    assert_eq!(last(&[half, half, most], next), Some(too_much));
    assert_eq!(difference(Ok(of(-most)), Ok(of(2))), too_much);
    assert_eq!(quotient(2, most, of(Carried::SCALE)), too_much);
}

/// A carried value may fit while the value that is read does not.
#[test]
fn a_value_that_cannot_be_read_is_a_defect_too() {
    let too_large = Carried::from_trillionths(i128::from(i64::MAX) * 1_000_000 + 500_000);
    assert_eq!(read(Ok(too_large)), Err(Missing::Overflow));
    let bars = [
        bar(at(0), ["0.000001"; 4], None),
        bar(at(2), ["100000"; 4], None),
    ];
    // Ten billion percent a thousand times over: no i64 of millionths holds it.
    let wanted = [Indicator::Roc { bars: 1 }];
    let mut lines = on_spy(TimeFrame::Min2, &wanted, 2);
    assert_eq!(lines.follow(&bars, &[]), wanted);
}

/// 11 §5a, point 7: the values depend on the bars alone, and not on how they came.
#[test]
fn an_older_bar_that_changes_or_a_window_that_moves_begins_again() {
    let bars = flat(&["1", "2", "4", "8", "16", "32"]);
    let wanted = [Indicator::Ema { length: 2 }];
    let fresh = |bars: &[Bar]| {
        let mut lines = on_spy(TimeFrame::Min2, &wanted, 9);
        lines.follow(bars, &[]);
        values(&lines)
    };
    let mut lines = on_spy(TimeFrame::Min2, &wanted, 9);
    one_by_one(&mut lines, &bars);
    assert_eq!(values(&lines), fresh(&bars));

    // One behind the newest is replaced, and so is the newest itself.
    for changed in [2, 5] {
        let mut replaced = bars.clone();
        replaced[changed] = bar(bars[changed].ts, ["5"; 4], None);
        let mut lines = on_spy(TimeFrame::Min2, &wanted, 9);
        one_by_one(&mut lines, &bars);
        lines.follow(&replaced, &replaced[changed..=changed]);
        assert_eq!(values(&lines), fresh(&replaced));
        assert_ne!(values(&lines), fresh(&bars));
    }

    // One is filled in, alone and together with a new one.
    for known in [6, 5] {
        let mut lines = on_spy(TimeFrame::Min2, &wanted, 9);
        let holed = [&bars[..2], &bars[3..known]].concat();
        one_by_one(&mut lines, &holed);
        lines.follow(&bars, &[&bars[2..3], &bars[known..]].concat());
        assert_eq!(values(&lines), fresh(&bars));
    }

    // The oldest one goes while a new one comes.
    let mut lines = on_spy(TimeFrame::Min2, &wanted, 9);
    one_by_one(&mut lines, &bars[..5]);
    lines.follow(&bars[1..], &bars[5..]);
    assert_eq!(values(&lines), fresh(&bars[1..]));
    // All of them go.
    lines.follow(&[], &[]);
    assert_eq!(values(&lines), []);
    lines.follow(&bars, &bars);
    assert_eq!(values(&lines), fresh(&bars));
}

/// 11 §4, no look-ahead: the book gives completed bars alone, so nothing of the running one
/// reaches a line.
#[test]
fn a_running_bar_never_reaches_a_line() {
    let limits = BarLimits {
        feed: FeedLimits {
            stale_after: Duration::from_secs(100_000),
            down_after: Duration::from_secs(200_000),
        },
        quote_max_age: Duration::from_secs(2),
    };
    let series = BarSeries {
        key: SeriesKey::Instrument(InstrumentId::Spy),
        time_frame: TimeFrame::Min2,
        basis: PriceBasis::Trade,
        provider: Provider::Tastytrade,
    };
    let mut quotes = QuoteBook::new(Provider::Tastytrade);
    quotes.subscribe(InstrumentId::Spy, at(-1)).unwrap();
    let retention = Retention::new(&[], 10);
    let mut book = BarBook::new(Provider::Tastytrade, registry(), retention);
    book.follow(series.clone(), &[], at(-1));
    let wanted = [Indicator::Sma { length: 1 }, Indicator::HeikinAshiClose];
    let mut lines = on_spy(TimeFrame::Min2, &wanted, 5);

    // Gives the newest close and the newest close of a Heikin-Ashi candle.
    let mut newest = |now: TsNs, event: FeedEvent| {
        let message = FeedMessage {
            recv_ts: now,
            epoch: FeedEpoch(1),
            seq: None,
            event,
        };
        let mut changed = book.advance(now, &quotes, &limits);
        quotes.apply(&message, now, &limits.feed);
        changed.extend(book.apply(&message, now, &quotes, &limits));
        let changed: Vec<Bar> = changed.into_iter().flat_map(|(_, bars)| bars).collect();
        assert_eq!(lines.follow(book.bars(&series), &changed), []);
        let shown = lines.lines().into_iter();
        let shown = shown.map(|line| line.values.first().copied().flatten());
        shown.collect::<Vec<_>>()
    };
    let last = |price: &str| FeedEvent::Last {
        key: SeriesKey::Instrument(InstrumentId::Spy),
        last: LastPrice {
            price: px(price),
            size: None,
            day_volume: None,
        },
        source_ts: None,
    };
    newest(at(-1), FeedEvent::Connected);
    let chain = FeedEvent::Chain {
        underlying: UnderlyingId::Spy,
        contracts: vec!["SPY:SPY:20270310:570:C".parse().unwrap()],
    };
    newest(at(-1), chain);
    for _ in 0..4 {
        newest(at(-1), last("570"));
    }
    assert_eq!(newest(at(0), last("571")), [None, None]);
    assert_eq!(newest(at(1), last("599")), [None, None]);
    // The first bar has closed: from 571 to 599, and nothing outside of them.
    let first = [reading("599"), reading("585")];
    assert_eq!(newest(at(2), last("600")), first);
    // The next one runs, whoever speaks of it.
    assert_eq!(newest(at(3), last("610")), first);
    let of_provider = Bar {
        origin: BarOrigin::VendorHist,
        ..bar(at(2), ["700"; 4], None)
    };
    let running = FeedEvent::Bars {
        series: series.clone(),
        from: at(2),
        to: at(4),
        bars: vec![of_provider],
        complete: true,
    };
    assert_eq!(newest(at(3), running), first);
    // Now it has closed too, from 600 to 610.
    let second = [reading("610"), reading("605")];
    assert_eq!(newest(at(4), last("620")), second);
}

/// Prices of a few dollars in cents, with or without a volume.
fn any_bars() -> impl Strategy<Value = Vec<Bar>> {
    let price = || 100..=900_i64;
    let volume = prop_oneof![4 => (0..=50_i64).prop_map(Some), 1 => Just(None)];
    let one = (price(), price(), 0..=30_i64, 0..=30_i64, volume);
    prop::collection::vec(one, 0..70).prop_map(|bars| {
        let of = |(index, (open, close, above, below, volume)): (i64, (i64, i64, i64, i64, _))| {
            let cents = |cents: i64| Px::from_micros(cents * 10_000);
            Bar {
                ts: at(index * 2 - 20),
                open: cents(open),
                high: cents(open.max(close) + above),
                low: cents(open.min(close) - below),
                close: cents(close),
                volume: Option::map(volume, Qty::new),
                origin: BarOrigin::Live,
                partial: false,
            }
        };
        (0..).zip(bars).map(of).collect()
    })
}

/// The newest value straight from the row of 11 §5a, with nothing kept from the bars before.
fn by_its_row(indicator: Indicator, bars: &[Bar]) -> Value {
    let size = |length: u32| usize::try_from(length).unwrap();
    let exact = |price: Px| Carried::from(price).trillionths();
    let newest = |length: usize, bars: &[Bar]| -> Result<Vec<Bar>, Missing> {
        let first = bars.len().checked_sub(length).ok_or(Missing::Unknown)?;
        Ok(bars[first..].to_vec())
    };
    let Some((judged, before)) = bars.split_last() else {
        return Err(Missing::Unknown);
    };
    let percent = 100 * Carried::SCALE;
    match indicator {
        Indicator::Sma { length } => {
            let sum = newest(size(length), bars)?
                .iter()
                .map(|it| exact(it.close))
                .sum();
            Ok(fraction(sum, length.into())?)
        }
        Indicator::RelativeVolume { length } => {
            let volume = |bar: &Bar| bar.volume.map(|it| i128::from(it.get()));
            let sum: Option<i128> = newest(size(length), before)?.iter().map(volume).sum();
            let own = volume(judged).ok_or(Missing::Unknown)?;
            let whole = sum.ok_or(Missing::Unknown)?;
            Ok(fraction(i128::from(length) * own * Carried::SCALE, whole)?)
        }
        Indicator::Roc { bars: back } => {
            let first = exact(newest(size(back) + 1, bars)?[0].close);
            Ok(fraction(percent * (exact(judged.close) - first), first)?)
        }
        Indicator::StochasticK { k } => {
            let mut raw = 0;
            // The mean of three: each of them over a window that ends one bar later.
            for end in 0..3 {
                let until = bars.len().checked_sub(end).ok_or(Missing::Unknown)?;
                let window = newest(size(k), &bars[..until])?;
                let high = window.iter().map(|it| exact(it.high)).max().unwrap();
                let low = window.iter().map(|it| exact(it.low)).min().unwrap();
                let close = exact(window[window.len() - 1].close);
                raw += fraction(percent * (close - low), high - low)?.trillionths();
            }
            Ok(fraction(raw, 3)?)
        }
        other => panic!("{other:?} has no row here"),
    }
}

/// Open, high, low and close of a bar, then the open and the close of its candle.
#[test]
fn a_heikin_ashi_candle_reaches_from_the_lowest_to_the_highest_of_its_four() {
    let range = |prices: [&str; 4], [open, close]: [&str; 2]| {
        let of = [open, close].map(|text| text.parse().unwrap());
        let (high, low) = heikin_ashi_range(&bar(at(0), prices, None), of[0], of[1]);
        [high, low].map(|value| value.to_string())
    };
    let prices = ["5", "6", "4", "5"];
    assert_eq!(range(prices, ["5.1", "4.9"]), ["6.00", "4.00"]);
    // After a jump the open lies outside the bar.
    assert_eq!(range(prices, ["6.000001", "5"]), ["6.000001", "4.00"]);
    assert_eq!(range(prices, ["3.999999", "5"]), ["6.00", "3.999999"]);
    assert_eq!(range(prices, ["5", "6.000001"]), ["6.000001", "4.00"]);
    assert_eq!(range(prices, ["5", "3.999999"]), ["6.00", "3.999999"]);
}

#[test]
fn each_state_of_moxy_is_strictly_above_its_border() {
    let state = |[momentum, signal, histogram, before]: [&str; 4]| {
        let [momentum, signal, histogram, before] =
            [momentum, signal, histogram, before].map(|text| text.parse().unwrap());
        let state = MoxyState::of(momentum, signal, histogram, before);
        (state.bull, state.up, state.above_zero)
    };
    assert_eq!(state(["0", "0", "0", "0"]), (false, false, false));
    assert_eq!(state(["0", "-0.000001", "0", "0"]), (true, false, false));
    assert_eq!(
        state(["0", "0.000001", "0.000001", "0"]),
        (false, true, false)
    );
    assert_eq!(
        state(["0.000001", "0.000001", "-2", "-2"]),
        (false, false, true)
    );
    assert_eq!(state(["-1", "-2", "-2", "-1"]), (true, false, false));
}

proptest! {
    /// Bar by bar, all at once, and in two parts with a bar that is filled in later.
    #[test]
    fn bar_by_bar_equals_computing_from_the_start(bars in any_bars(), late in 0..70_usize) {
        let wanted = ALL.map(indicator);
        let mut slowly = on_spy(TimeFrame::Min2, &wanted, bars.len());
        one_by_one(&mut slowly, &bars);
        let mut at_once = on_spy(TimeFrame::Min2, &wanted, bars.len());
        at_once.follow(&bars, &bars);
        prop_assert_eq!(slowly.lines(), at_once.lines());
        if let Some(missing) = bars.get(late) {
            let without = [&bars[..late], &bars[late + 1..]].concat();
            let mut filled = on_spy(TimeFrame::Min2, &wanted, bars.len());
            one_by_one(&mut filled, &without);
            filled.follow(&bars, &[*missing]);
            prop_assert_eq!(filled.lines(), at_once.lines());
        }
    }

    /// The sums that go on from bar to bar equal those that are added up anew.
    #[test]
    fn a_window_that_slides_equals_its_row(bars in any_bars()) {
        for name in ["sma 4", "relative_volume 3", "roc 2", "stochastic_k 4"] {
            let wanted = indicator(name);
            let mut lines = on_spy(TimeFrame::Min2, &[wanted], bars.len());
            one_by_one(&mut lines, &bars);
            let rows = (1..=bars.len()).map(|newest| by_its_row(wanted, &bars[..newest]).ok());
            prop_assert_eq!(values(&lines), rows.collect::<Vec<_>>(), "{}", name);
        }
    }
}

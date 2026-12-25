use super::*;
use intellect_core::enums::BarOrigin;
use intellect_core::market_types::{
    Bar, BarSeries, FeedEpoch, FeedEvent, Greeks, LastPrice, PriceBasis, Provider, QuoteSide,
    SeriesKey, SideChange,
};
use intellect_core::num::{Px, Qty, Reading};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::time::TsNs;
use sha2::{Digest, Sha256};

const HEAD: &str = "\
intellect-session 1
date 20270310
midnight 1804654800 America/New_York
provider synthetic
contracts SPXW:SPX
";
/// The last line of [`HEAD`], counted from 1.
const HEAD_LINES: usize = 5;

/// The lines with the checksum that belongs to them.
fn signed(content: &str) -> String {
    let sum = Sha256::digest(content);
    let hex: String = sum.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{content}sha256 {hex}\n")
}

fn read_after_head(lines: &str) -> Result<TextSession, TextError> {
    read(&signed(&format!("{HEAD}{lines}")))
}

/// So many seconds after the midnight in New York with which 2027-03-10 begins.
fn at(day: i64, hour: i64, minute: i64, second: i64) -> TsNs {
    let seconds = 1_804_654_800 + day * 86_400 + hour * 3_600 + minute * 60 + second;
    TsNs(seconds * 1_000_000_000)
}

fn message(recv_ts: TsNs, event: FeedEvent) -> FeedMessage {
    FeedMessage {
        recv_ts,
        epoch: FeedEpoch(1),
        seq: None,
        event,
    }
}

fn px(text: &str) -> Px {
    text.parse().unwrap()
}

fn key(text: &str) -> SeriesKey {
    text.parse().unwrap()
}

fn side(price: &str, size: i64, ts: TsNs) -> SideChange {
    SideChange::Now {
        side: QuoteSide {
            price: px(price),
            size: Some(Qty::new(size)),
        },
        source_ts: Some(ts),
    }
}

#[test]
fn every_message_is_read_with_its_time() {
    let read = read_after_head(
        "# An invented day.
@09:29
00 connected
00 chain 5990C 5992.5P
00 SPX 5987.42
01 5990C 4.10x12 4.30x9
01 5992.5P - 0.05x40
01 5990C 0.05x7 -
@09:31
59 5990C greeks 0.5012 0.0101 -4.20 0.91 0.1520
59 5990C interest 1250
59 alive
",
    )
    .unwrap();
    let call = "SPXW:SPX:20270310:5990:C";
    let put = "SPXW:SPX:20270310:5992.5:P";
    let (first, second, last) = (at(0, 9, 29, 0), at(0, 9, 29, 1), at(0, 9, 31, 59));
    let reading = |text: &str| text.parse::<Reading>().ok();
    let quote = |of, bid, ask| FeedEvent::Quote {
        key: key(of),
        bid,
        ask,
    };
    let messages = [
        message(first, FeedEvent::Connected),
        message(
            first,
            FeedEvent::Chain {
                underlying: UnderlyingId::Spx,
                contracts: vec![call.parse().unwrap(), put.parse().unwrap()],
            },
        ),
        message(
            first,
            FeedEvent::Last {
                key: key("SPX"),
                last: LastPrice {
                    price: px("5987.42"),
                    size: None,
                    day_volume: None,
                },
                source_ts: Some(first),
            },
        ),
        message(
            second,
            quote(call, side("4.10", 12, second), side("4.30", 9, second)),
        ),
        message(
            second,
            quote(put, SideChange::Gone, side("0.05", 40, second)),
        ),
        message(
            second,
            quote(call, side("0.05", 7, second), SideChange::Gone),
        ),
        message(
            last,
            FeedEvent::Greeks {
                contract: call.parse().unwrap(),
                greeks: Greeks {
                    delta: reading("0.5012"),
                    gamma: reading("0.0101"),
                    theta: reading("-4.20"),
                    vega: reading("0.91"),
                    iv: reading("0.1520"),
                },
                source_ts: Some(last),
            },
        ),
        message(
            last,
            FeedEvent::OpenInterest {
                contract: call.parse().unwrap(),
                open_interest: Qty::new(1250),
                source_ts: Some(last),
            },
        ),
        message(last, FeedEvent::Alive),
    ];
    assert_eq!(read.messages, messages);
    assert_eq!(read.date, "20270310".parse().unwrap());
}

/// Whatever the day holds, it is made up, and its prices are those of a chain that has expired.
#[test]
fn it_declares_an_invented_feed() {
    let declared = FeedCapabilities {
        provider: Provider::Synthetic,
        option_quotes: true,
        side_times: true,
        greeks: true,
        max_series: None,
        instruments: vec![InstrumentId::Spx, InstrumentId::Vix],
        sequence: false,
        history: vec![PriceBasis::Mid],
        expired_history: false,
    };
    assert_eq!(read_after_head("").unwrap().declared, declared);
}

#[test]
fn bars_are_read_with_the_span_that_they_answer() {
    let read = read_after_head(
        "@09:29
00 bars 5990C 2m MID -14/09:30 0/09:29
- -14/09:30 4.10/4.30/4.00/4.20 4.20/4.20/4.15/4.15
- -1/15:58 5.00/5.00/5.00/5.00
00 bars VIX 1h TRADE -1/09:30 0/09:29
- -1/14:30 15.10/15.30/15.00/15.20 15.20/15.40/15.20/15.30*
01 bars SPX 1d TRADE -400/09:30 0/09:30
",
    )
    .unwrap();
    let bar = |ts, prices: [&str; 4], partial| {
        let [open, high, low, close] = prices.map(px);
        Bar {
            ts,
            open,
            high,
            low,
            close,
            volume: None,
            origin: BarOrigin::VendorHist,
            partial,
        }
    };
    let set = |of, time_frame, basis, from, to, bars| FeedEvent::Bars {
        series: BarSeries {
            key: key(of),
            time_frame,
            basis,
            provider: Provider::Synthetic,
        },
        from,
        to,
        bars,
        complete: true,
    };
    let now = at(0, 9, 29, 0);
    let option = set(
        "SPXW:SPX:20270310:5990:C",
        TimeFrame::Min2,
        PriceBasis::Mid,
        at(-14, 9, 30, 0),
        now,
        vec![
            bar(at(-14, 9, 30, 0), ["4.10", "4.30", "4.00", "4.20"], false),
            bar(at(-14, 9, 32, 0), ["4.20", "4.20", "4.15", "4.15"], false),
            bar(at(-1, 15, 58, 0), ["5.00"; 4], false),
        ],
    );
    let vix = set(
        "VIX",
        TimeFrame::Hour1,
        PriceBasis::Trade,
        at(-1, 9, 30, 0),
        now,
        vec![
            bar(
                at(-1, 14, 30, 0),
                ["15.10", "15.30", "15.00", "15.20"],
                false,
            ),
            bar(
                at(-1, 15, 30, 0),
                ["15.20", "15.40", "15.20", "15.30"],
                true,
            ),
        ],
    );
    let days = set(
        "SPX",
        TimeFrame::Day1,
        PriceBasis::Trade,
        at(-400, 9, 30, 0),
        at(0, 9, 30, 0),
        vec![],
    );
    let messages = [
        message(now, option),
        message(now, vix),
        message(at(0, 9, 29, 1), days),
    ];
    assert_eq!(read.messages, messages);
}

#[test]
fn every_time_frame_has_its_word() {
    for (word, time_frame) in [
        ("1m", TimeFrame::Min1),
        ("2m", TimeFrame::Min2),
        ("5m", TimeFrame::Min5),
        ("10m", TimeFrame::Min10),
        ("15m", TimeFrame::Min15),
        ("30m", TimeFrame::Min30),
        ("1h", TimeFrame::Hour1),
        ("1d", TimeFrame::Day1),
    ] {
        let line = format!("@09:29\n00 bars SPX {word} TRADE -1/09:30 0/09:29\n");
        let read = read_after_head(&line).unwrap();
        let [FeedMessage { event, .. }] = read.messages.as_slice() else {
            panic!("one message");
        };
        assert!(matches!(event, FeedEvent::Bars { series, .. } if series.time_frame == time_frame));
    }
}

/// M1-09: a file with a wrong checksum is refused.
#[test]
fn a_file_with_a_wrong_checksum_is_refused() {
    let good = signed(&format!("{HEAD}@09:29\n00 SPX 5987.42\n"));
    assert!(read(&good).is_ok());
    let sum = good.trim_end().rsplit(' ').next().unwrap();
    let wrong = [
        // A price, the checksum itself, and the case of its letters.
        good.replace("5987.42", "5987.43"),
        good.replace(sum, &sum.chars().rev().collect::<String>()),
        good.replace(sum, &sum.to_uppercase()),
        // The file ends too early, or goes on.
        good.trim_end().to_owned(),
        good.replace("sha256 ", ""),
        format!("{good}\n"),
        format!("{good}# more\n"),
        good.replace(sum, ""),
        good.lines().take(HEAD_LINES).collect::<Vec<_>>().join("\n"),
        good.replace('\n', "\r\n").replacen("\r\n", "\n", 1),
    ];
    for text in wrong {
        assert_eq!(read(&text), Err(TextError::WrongChecksum), "{text}");
    }
}

/// A later version is named as such, whatever else stands in it.
#[test]
fn a_file_of_another_version_is_refused() {
    let later = signed(&HEAD.replacen("session 1", "session 2", 1));
    for text in [
        later.as_str(),
        "",
        "\n",
        "intellect-session 1",
        "intellect-session 10\n",
    ] {
        assert_eq!(read(text), Err(TextError::UnknownVersion), "{text}");
    }
}

#[test]
fn a_header_that_is_not_complete_is_refused_with_its_line() {
    for (line, wrong) in [
        (2, HEAD.replace("20270310", "20270230")),
        (2, HEAD.replace("date 20270310\n", "")),
        (3, HEAD.replace("1804654800", "18046x4800")),
        (3, HEAD.replace("America/New_York", "America/Chicago")),
        // Only an invented day is a text file. What a provider sent stands in a recording.
        (4, HEAD.replace("synthetic", "tastytrade")),
        (4, HEAD.replace("synthetic", "ibkr")),
        (5, HEAD.replace("contracts SPXW:SPX\n", "")),
        (5, HEAD.replace("contracts SPXW:SPX", "contracts")),
    ] {
        assert_eq!(read(&signed(&wrong)), Err(TextError::Line(line)), "{wrong}");
    }
}

#[test]
fn a_line_that_cannot_be_read_is_refused_with_its_number() {
    for line in [
        "",
        "@9:30",
        "@24:00",
        "connected",
        "0 connected",
        "60 connected",
        "+1 connected",
        "00  connected",
        "00 Connected",
        "00 connected now",
        "00 chain",
        "00 chain 5990",
        "00 chain 5990C SPX",
        "00 chain 05990C",
        "00 NDX 1.00",
        "00 SPX 5987,42",
        "00 5990C 4.10x12",
        "00 5990C 4.10x12 4.30",
        "00 5990C 4.10x12 4.30x9x1",
        "00 5990C 4.10x12 x9",
        "00 SPX greeks 0.50 0.01 -4.20 0.91 0.15",
        "00 5990C greeks 0.50 0.01 -4.20 0.91",
        "00 5990C greeks 0.50 0.01 -4.20 0.91 -",
        "00 SPX interest 5",
        "00 5990C interest many",
        "00 bars 5990C 3m MID -14/09:30 0/09:29",
        "00 bars 5990C 2m MIDDLE -14/09:30 0/09:29",
        "00 bars 5990C 2m MID -14/09:30",
        "00 bars 5990C 2m MID 09:30 0/09:29",
        "00 bars 5990C 2m MID -14/9:30 0/09:29",
        // Bars that belong to nothing.
        "- -1/09:30 4.10/4.30/4.00/4.20",
    ] {
        let read = read_after_head(&format!("@09:29\n00 alive\n{line}\n00 alive\n"));
        assert_eq!(read, Err(TextError::Line(HEAD_LINES + 3)), "{line}");
    }
    let bars = "@09:29\n00 bars 5990C 2m MID -14/09:30 0/09:29\n";
    for line in [
        "- -1/09:30 4.10/4.30/4.00",
        "- -1/09:30 4.10/4.30/4.00/4.20/4.20",
        "- -1/09:30 4.10/4.30/4.00/4.20 ",
        "- -1/09:30 4.10/4.30/4.00/4.20**",
        "- 09:30 4.10/4.30/4.00/4.20",
        "- -1/09:30",
        "-1/09:30 4.10/4.30/4.00/4.20",
        // The second of these bars opens after the moment at which they come.
        "- 0/09:28 4.10/4.30/4.00/4.20 4.20/4.20/4.15/4.15",
        "- 1/09:28 4.10/4.30/4.00/4.20",
    ] {
        let read = read_after_head(&format!("{bars}{line}\n"));
        assert_eq!(read, Err(TextError::Line(HEAD_LINES + 3)), "{line}");
    }
    // A bar may open at that very moment.
    let opens_now = format!("{bars}- 0/09:27 4.10/4.30/4.00/4.20 4.20/4.20/4.15/4.15\n");
    assert!(read_after_head(&opens_now).is_ok());
    let before_any_minute = read_after_head("00 alive\n");
    assert_eq!(before_any_minute, Err(TextError::Line(HEAD_LINES + 1)));
}

/// A number that does not fit is refused like any other, and nothing wraps round.
#[test]
fn a_time_beyond_every_clock_is_refused() {
    let far = HEAD.replace("1804654800", "9223372036854775807");
    let read = read(&signed(&format!("{far}@09:29\n00 alive\n")));
    assert_eq!(read, Err(TextError::Line(HEAD_LINES + 1)));
    let days = "@09:29\n00 bars SPX 1d TRADE -9223372036854775807/09:30 0/09:29\n";
    assert_eq!(read_after_head(days), Err(TextError::Line(HEAD_LINES + 2)));
}

#[test]
fn a_refusal_says_what_is_wrong() {
    for (error, text) in [
        (
            TextError::UnknownVersion,
            "the file is no session file of version 1",
        ),
        (
            TextError::WrongChecksum,
            "the checksum of the session file is wrong",
        ),
        (
            TextError::Line(17),
            "line 17 of the session file cannot be read",
        ),
    ] {
        assert_eq!(error.to_string(), text);
    }
}

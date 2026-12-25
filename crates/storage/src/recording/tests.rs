use super::*;
use intellect_core::enums::BarOrigin;
use intellect_core::market_types::SideChange::{Gone, Now, Unchanged};
use intellect_core::market_types::{
    Bar, BarSeries, FeedEpoch, FeedEvent, Greeks, LastPrice, PriceBasis, QuoteSide, SeriesKey,
    SideChange,
};
use intellect_core::num::{Px, Qty, Reading};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::UnderlyingId;
use intellect_core::time::TsNs;
use rusqlite::Connection;
use rusqlite::types::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

const SPEC: &str = include_str!("../../../../docs/spec/data/10-storage.md");
const CALL: &str = "SPXW:SPX:20270310:5990:C";
const PUT: &str = "SPXW:SPX:20270310:5990:P";
/// Listed at noon.
const LATE: &str = "SPXW:SPX:20270310:6020:C";

/// A fresh folder under the system's temporary folder, removed at the end of the test.
struct Temp(PathBuf);

impl Temp {
    fn new(test: &str) -> Self {
        let name = format!("intellect-recording-{}-{test}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    /// One that is not there yet: the first recording creates it.
    fn recordings(&self) -> PathBuf {
        self.0.join("recordings")
    }

    fn file(&self, instrument: &str) -> PathBuf {
        let folder = self.recordings().join("20270310");
        folder.join(format!("{instrument}.db"))
    }

    fn open(&self, instrument: &str) -> Connection {
        Connection::open(self.file(instrument)).unwrap()
    }

    fn write(&self, messages: Vec<FeedMessage>) -> RecordedDay {
        let day = day(messages);
        write_day(&self.recordings(), &day).unwrap();
        day
    }

    fn read(&self) -> Result<RecordedDay, RecordingError> {
        read_day(&self.recordings(), date())
    }

    /// What reading says after this change of the file of SPX.
    fn read_after(&self, sql: &str) -> String {
        self.open("SPX").execute_batch(sql).unwrap();
        self.read().unwrap_err().to_string()
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn date() -> SessionDate {
    "20270310".parse().unwrap()
}

fn day(messages: Vec<FeedMessage>) -> RecordedDay {
    RecordedDay {
        date: date(),
        declared: FeedCapabilities {
            provider: Provider::Synthetic,
            option_quotes: true,
            side_times: true,
            greeks: true,
            max_series: None,
            instruments: vec![InstrumentId::Spx, InstrumentId::Vix],
            sequence: false,
            history: vec![PriceBasis::Mid, PriceBasis::Trade],
            expired_history: false,
        },
        app_version: "0.1.0".to_owned(),
        messages,
    }
}

fn message(recv: i64, epoch: u32, seq: Option<u64>, event: FeedEvent) -> FeedMessage {
    FeedMessage {
        recv_ts: TsNs(recv),
        epoch: FeedEpoch(epoch),
        seq,
        event,
    }
}

fn key(text: &str) -> SeriesKey {
    text.parse().unwrap()
}

fn side(price: &str, size: Option<i64>, source: Option<i64>) -> SideChange {
    Now {
        side: QuoteSide {
            price: price.parse().unwrap(),
            size: size.map(Qty::new),
        },
        source_ts: source.map(TsNs),
    }
}

fn quote(of: &str, bid: SideChange, ask: SideChange) -> FeedEvent {
    let key = key(of);
    FeedEvent::Quote { key, bid, ask }
}

fn chain(contracts: &[&str]) -> FeedEvent {
    FeedEvent::Chain {
        underlying: UnderlyingId::Spx,
        contracts: contracts.iter().map(|text| text.parse().unwrap()).collect(),
    }
}

fn last(of: &str, price: &str) -> FeedEvent {
    let last = LastPrice {
        price: price.parse().unwrap(),
        size: None,
        day_volume: None,
    };
    FeedEvent::Last {
        key: key(of),
        last,
        source_ts: None,
    }
}

fn series(of: &str, time_frame: TimeFrame, basis: PriceBasis) -> BarSeries {
    BarSeries {
        key: key(of),
        time_frame,
        basis,
        provider: Provider::Synthetic,
    }
}

fn bar(ts: i64, volume: Option<i64>, origin: BarOrigin, partial: bool) -> Bar {
    let px = |micros| Px::from_micros(4_000_000 + micros);
    Bar {
        ts: TsNs(ts),
        open: px(ts),
        high: px(ts + 3),
        low: px(ts - 3),
        close: px(ts + 1),
        volume: volume.map(Qty::new),
        origin,
        partial,
    }
}

fn bars(series: BarSeries, (from, to): (i64, i64), bars: Vec<Bar>, complete: bool) -> FeedEvent {
    let (from, to) = (TsNs(from), TsNs(to));
    FeedEvent::Bars {
        series,
        from,
        to,
        bars,
        complete,
    }
}

/// Every kind of message, and every case that T-RSH-002 names of what a feed can send.
fn hard_day() -> Vec<FeedMessage> {
    let contract = |text: &str| text.parse().unwrap();
    let mid = |of| series(of, TimeFrame::Min2, PriceBasis::Mid);
    let greeks = Greeks {
        delta: Some(Reading::from_millionths(-312_000)),
        gamma: Some(Reading::from_millionths(18_100)),
        theta: None,
        vega: Some(Reading::from_millionths(0)),
        iv: Some(Reading::from_millionths(142_000)),
    };
    let greeks = |source: Option<i64>| FeedEvent::Greeks {
        contract: contract(PUT),
        greeks,
        source_ts: source.map(TsNs),
    };
    let interest = |source: Option<i64>| FeedEvent::OpenInterest {
        contract: contract(PUT),
        open_interest: Qty::new(0),
        source_ts: source.map(TsNs),
    };
    let failed = FeedEvent::HistoryFailed {
        series: mid(LATE),
        from: TsNs(50),
        to: TsNs(400),
        problem: "no permission; ask 'later'".to_owned(),
    };
    let traded = LastPrice {
        price: "4.20".parse().unwrap(),
        size: Some(Qty::new(3)),
        day_volume: Some(Qty::new(1200)),
    };
    let traded = FeedEvent::Last {
        key: key(CALL),
        last: traded,
        source_ts: Some(TsNs(204)),
    };
    let earlier = vec![
        bar(100, None, BarOrigin::VendorHist, false),
        bar(130, Some(0), BarOrigin::Snapshot, true),
    ];
    let own = vec![bar(100, None, BarOrigin::Live, false)];
    vec![
        // The whole state: the values keep the times of before, also of an earlier epoch.
        message(200, 2, None, FeedEvent::Connected),
        message(200, 2, Some(7), chain(&[CALL, PUT])),
        message(
            150,
            1,
            None,
            quote(CALL, side("4.1", Some(12), Some(149)), Unchanged),
        ),
        message(
            190,
            2,
            Some(8),
            quote(CALL, Unchanged, side("4.3", None, None)),
        ),
        message(200, 2, None, last("SPX", "5987.12")),
        message(200, 2, None, last("VIX", "14.31")),
        message(200, 2, None, bars(mid(CALL), (90, 200), earlier, true)),
        message(
            200,
            2,
            None,
            bars(
                series("VIX", TimeFrame::Day1, PriceBasis::Trade),
                (0, 200),
                own,
                true,
            ),
        ),
        // Two changes with one receive time, and a message of both sides.
        message(
            205,
            2,
            Some(9),
            quote(PUT, side("2.05", Some(1), Some(205)), Unchanged),
        ),
        message(
            205,
            2,
            Some(9),
            quote(PUT, side("2.10", Some(2), Some(205)), Unchanged),
        ),
        message(
            205,
            2,
            Some(10),
            quote(
                PUT,
                side("2.10", Some(4), None),
                side("2.2", Some(5), Some(203)),
            ),
        ),
        message(206, 2, Some(11), traded),
        message(206, 2, Some(u64::from(u32::MAX) * 9), greeks(Some(201))),
        message(207, 2, None, greeks(None)),
        message(207, 2, None, interest(Some(10))),
        message(208, 2, None, interest(None)),
        message(209, 2, None, FeedEvent::Alive),
        // A side vanishes, then the other one with it.
        message(210, 2, None, quote(CALL, Gone, Unchanged)),
        message(210, 2, None, quote(CALL, side("4.0", Some(1), None), Gone)),
        // The clock is set back.
        message(120, 2, None, last("SPX", "5988.00")),
        message(
            121,
            2,
            None,
            quote(CALL, Unchanged, side("4.2", Some(6), None)),
        ),
        // A reconnect.
        message(300, 2, None, FeedEvent::Disconnected),
        message(320, 3, None, FeedEvent::Connected),
        // The recorder pauses, and the whole state follows.
        message(330, 3, None, FeedEvent::Gap),
        message(390, 3, None, FeedEvent::Connected),
        message(390, 3, None, chain(&[CALL, PUT])),
        message(
            121,
            2,
            None,
            quote(CALL, side("4.0", Some(1), None), side("4.2", Some(6), None)),
        ),
        // A strike is listed during the day, its history fails, and comes late in two parts.
        message(400, 3, None, chain(&[CALL, PUT, LATE])),
        message(410, 3, None, failed),
        message(
            420,
            3,
            None,
            bars(
                mid(LATE),
                (50, 400),
                vec![bar(60, None, BarOrigin::VendorHist, false)],
                false,
            ),
        ),
        message(421, 3, None, bars(mid(LATE), (50, 400), vec![], true)),
        // A contract is given up, and the provider lists nothing any more.
        message(430, 3, None, quote(PUT, Gone, Gone)),
        message(440, 3, None, chain(&[])),
    ]
}

/// The rows of a query, for tests that look past the reader.
fn rows(db: &Connection, sql: &str) -> Vec<Vec<Value>> {
    let mut query = db.prepare(sql).unwrap();
    let columns = query.column_count();
    let rows = query.query_map([], |row| (0..columns).map(|i| row.get(i)).collect());
    rows.unwrap().map(Result::unwrap).collect()
}

#[test]
fn the_schema_holds_the_statements_of_10_word_for_word_and_nothing_unnamed() {
    let start = "CREATE TABLE meta (";
    let (_, statements) = SPEC.split_once(start).unwrap();
    let (statements, _) = statements.split_once("```").unwrap();
    let (head, own) = SCHEMA.split_once(start).unwrap();
    assert_eq!(own, statements);
    let is_comment = |line: &str| line.is_empty() || line.starts_with("--");
    assert!(head.lines().all(is_comment), "{head}");
}

#[test]
fn t_rsh_002_a_day_gives_the_same_messages_in_the_same_order() {
    let temp = Temp::new("same");
    let day = temp.write(hard_day());
    let read = temp.read().unwrap();
    for (at, (read, sent)) in read.messages.iter().zip(&day.messages).enumerate() {
        assert_eq!(read, sent, "message {at}");
    }
    assert_eq!(read, day);
}

#[test]
fn t_rsh_002_every_place_is_counted_over_all_files() {
    let temp = Temp::new("places");
    let sent = temp.write(hard_day()).messages;
    let tables = [
        "feed_events",
        "chains",
        "quotes",
        "last_prices",
        "greeks",
        "open_interest",
        "bar_sets",
    ];
    let of_file = |instrument| {
        let db = temp.open(instrument);
        let mut places = BTreeMap::new();
        for table in tables {
            for row in rows(&db, &format!("SELECT DISTINCT msg_no FROM {table}")) {
                let [Value::Integer(place)] = row.as_slice() else {
                    panic!("{table}: {row:?}")
                };
                assert_eq!(places.insert(*place, table), None, "{table} {place}");
            }
        }
        places
    };
    let (spx, vix) = (of_file("SPX"), of_file("VIX"));
    for (place, message) in (1..).zip(&sent) {
        let everywhere = matches!(
            message.event,
            FeedEvent::Connected | FeedEvent::Disconnected | FeedEvent::Alive | FeedEvent::Gap
        );
        let files = [spx.contains_key(&place), vix.contains_key(&place)];
        let of_vix = matches!(place, 6 | 8);
        let expected = if everywhere {
            [true, true]
        } else {
            [!of_vix, of_vix]
        };
        assert_eq!(files, expected, "{place} {message:?}");
    }
}

#[test]
fn t_rsh_002_only_the_side_that_changed_has_a_row_with_its_own_time() {
    let temp = Temp::new("sides");
    temp.write(hard_day());
    let sql = "SELECT msg_no, side, price, size, source_ts_ns, recv_ts_ns, feed_epoch \
               FROM quotes WHERE msg_no IN (3, 4, 18) ORDER BY msg_no";
    let int = Value::Integer;
    let text = |text: &str| Value::Text(text.to_owned());
    let expected = [
        [
            int(3),
            text("BID"),
            int(4_100_000),
            int(12),
            int(149),
            int(150),
            int(1),
        ],
        [
            int(4),
            text("ASK"),
            int(4_300_000),
            Value::Null,
            Value::Null,
            int(190),
            int(2),
        ],
        [
            int(18),
            text("BID"),
            Value::Null,
            Value::Null,
            Value::Null,
            int(210),
            int(2),
        ],
    ];
    assert_eq!(rows(&temp.open("SPX"), sql), expected);
}

/// As a sign of life of the connection it would say that the other instruments live too.
#[test]
fn a_quote_that_changes_nothing_is_refused() {
    let told = refused(
        "nothing",
        day(vec![
            message(4, 1, None, FeedEvent::Connected),
            message(5, 1, None, quote("VIX", Unchanged, Unchanged)),
        ]),
    );
    let expected = "message 2 is a quote that changes neither side, and no row can say that";
    assert_eq!(told, expected);
}

/// What fails while it is written leaves its folder behind, and then nothing records the date any more.
#[test]
fn a_day_that_the_tables_cannot_hold_leaves_its_date_free() {
    let temp = Temp::new("no-row");
    let two = [100, 100].map(|ts| bar(ts, None, BarOrigin::VendorHist, false));
    let two = bars(
        series(CALL, TimeFrame::Min2, PriceBasis::Mid),
        (90, 200),
        two.to_vec(),
        true,
    );
    let largest = u64::try_from(i64::MAX).unwrap();
    let price = last("SPX", "5987.12");
    for (seq, event, what) in [
        (None, chain(&[CALL, PUT, CALL]), "names a contract twice"),
        (None, two, "has two bars of one time"),
        (Some(largest + 1), price.clone(), "has too large a count"),
    ] {
        let connected = message(4, 1, None, FeedEvent::Connected);
        let unfit = day(vec![connected, message(5, 1, seq, event)]);
        let error = write_day(&temp.recordings(), &unfit).unwrap_err();
        let expected = format!("message 2 {what}, and no row can say that");
        assert_eq!(error.to_string(), expected);
    }
    let mut unfit = day(hard_day());
    unfit.declared.instruments.push(InstrumentId::Spx);
    let error = write_day(&temp.recordings(), &unfit).unwrap_err();
    assert_eq!(error.to_string(), "the feed declares an instrument twice");

    assert!(!temp.recordings().exists());
    // Two messages may name the same contract, and the count of the connection is not kept.
    let connected = message(4, 1, Some(largest + 1), FeedEvent::Connected);
    let rest = [(5, chain(&[CALL])), (6, chain(&[CALL])), (7, price)];
    let rest = rest.map(|(recv, event)| message(recv, 1, Some(largest), event));
    temp.write([connected].into_iter().chain(rest.clone()).collect());
    assert_eq!(temp.read().unwrap().messages[1..], rest);
}

#[test]
fn a_file_says_what_it_is() {
    let temp = Temp::new("meta");
    temp.write(hard_day());
    for instrument in ["SPX", "VIX"] {
        let expected = [
            ("app_version", "0.1.0"),
            ("declared_expired_history", "false"),
            ("declared_greeks", "true"),
            ("declared_history", "MID TRADE"),
            ("declared_instruments", "SPX VIX"),
            ("declared_max_series", "none"),
            ("declared_option_quotes", "true"),
            ("declared_sequence", "false"),
            ("declared_side_times", "true"),
            ("instrument", instrument),
            ("provider", "synthetic"),
            ("samples_lost", "0"),
            ("sampling_rule", "every message"),
            ("schema_version", "1"),
            ("session_date", "20270310"),
        ];
        let text = |text: &str| Value::Text(text.to_owned());
        let expected = expected.map(|(key, value)| [text(key), text(value)]);
        let meta = rows(&temp.open(instrument), "SELECT * FROM meta ORDER BY key");
        assert_eq!(meta, expected);
    }
}

#[test]
fn every_part_of_the_declaration_comes_back() {
    let plain = day(vec![]).declared;
    for (place, declared) in [
        FeedCapabilities {
            option_quotes: false,
            ..plain.clone()
        },
        FeedCapabilities {
            side_times: false,
            ..plain.clone()
        },
        FeedCapabilities {
            greeks: false,
            ..plain.clone()
        },
        FeedCapabilities {
            max_series: Some(100),
            ..plain.clone()
        },
        FeedCapabilities {
            instruments: vec![InstrumentId::Qqq],
            ..plain.clone()
        },
        FeedCapabilities {
            sequence: true,
            ..plain.clone()
        },
        FeedCapabilities {
            history: vec![],
            ..plain.clone()
        },
        FeedCapabilities {
            expired_history: true,
            ..plain
        },
    ]
    .into_iter()
    .enumerate()
    {
        let temp = Temp::new(&format!("declared-{place}"));
        let day = RecordedDay {
            declared,
            ..day(vec![])
        };
        write_day(&temp.recordings(), &day).unwrap();
        assert_eq!(temp.read().unwrap(), day);
    }
}

#[test]
fn every_kind_of_series_comes_back() {
    use TimeFrame::*;
    let mut messages = Vec::new();
    for instrument in INSTRUMENTS {
        for time_frame in [Min1, Min2, Min5, Min10, Min15, Min30, Hour1, Day1] {
            for basis in [PriceBasis::Mid, PriceBasis::Trade, PriceBasis::Mark] {
                let series = series(&instrument.to_string(), time_frame, basis);
                let event = bars(series, (0, 5), vec![], true);
                messages.push(message(5, 1, None, event));
            }
        }
    }
    let temp = Temp::new("series");
    let mut day = day(messages);
    day.declared.instruments = INSTRUMENTS.to_vec();
    write_day(&temp.recordings(), &day).unwrap();
    assert_eq!(temp.read().unwrap(), day);
}

/// What `write_day` says of a day that it refuses. Nothing of it may be on the disk.
fn refused(test: &str, day: RecordedDay) -> String {
    let temp = Temp::new(test);
    let error = write_day(&temp.recordings(), &day).unwrap_err();
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0, "{test}");
    error.to_string()
}

/// No provider's terms are recorded yet, so none of its values may reach the disk (REQ-MD-024). The
/// history of a feed can come from another provider than its values.
#[test]
fn nothing_of_a_real_provider_is_written() {
    for provider in [Provider::Tastytrade, Provider::Ibkr] {
        let mut declared = day(hard_day());
        declared.declared.provider = provider;
        let mut asked = series("SPX", TimeFrame::Min2, PriceBasis::Trade);
        asked.provider = provider;
        let failed = FeedEvent::HistoryFailed {
            series: asked.clone(),
            from: TsNs(0),
            to: TsNs(200),
            problem: "no permission".to_owned(),
        };
        let among_invented = |event| {
            let mut messages = hard_day();
            messages.push(message(450, 3, None, event));
            day(messages)
        };
        let expected =
            format!("nothing is recorded of {provider}: its terms are not recorded as verified");
        for (what, day) in [
            ("declared", declared),
            ("set", among_invented(bars(asked, (0, 200), vec![], true))),
            ("failure", among_invented(failed)),
        ] {
            assert_eq!(refused(&format!("terms-{provider}-{what}"), day), expected);
        }
    }
}

#[test]
fn a_day_that_is_there_is_never_written_again() {
    let temp = Temp::new("again");
    let first = temp.write(hard_day());
    let error = write_day(&temp.recordings(), &day(vec![])).unwrap_err();
    assert!(matches!(error, RecordingError::Io(_)), "{error}");
    assert_eq!(temp.read().unwrap(), first);
}

#[test]
fn a_closed_file_is_whole_by_itself_and_reading_leaves_every_byte() {
    let temp = Temp::new("closed");
    temp.write(hard_day());
    let files = || {
        let folder = temp.recordings().join("20270310");
        let entries = fs::read_dir(folder).unwrap().map(|entry| {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_owned();
            (name, fs::read(path).unwrap())
        });
        entries.collect::<BTreeMap<_, _>>()
    };
    let before = files();
    assert_eq!(Vec::from_iter(before.keys()), ["SPX.db", "VIX.db"]);
    let mode = "SELECT journal_mode FROM pragma_journal_mode";
    let wal = Value::Text("wal".to_owned());
    assert_eq!(rows(&temp.open("SPX"), mode), [[wal]]);
    temp.read().unwrap();
    assert_eq!(files(), before);
}

#[test]
fn an_instrument_that_is_not_declared_has_no_file() {
    let mut messages = hard_day();
    messages.push(message(450, 3, None, last("QQQ", "500.00")));
    let expected = "the feed sent QQQ, which it does not declare";
    assert_eq!(refused("undeclared", day(messages)), expected);
}

#[test]
fn a_date_without_a_file_has_no_day() {
    let temp = Temp::new("none");
    let expected = "there is no recording of 20270310";
    assert_eq!(temp.read().unwrap_err().to_string(), expected);
    fs::create_dir_all(temp.recordings().join("20270310")).unwrap();
    assert_eq!(temp.read().unwrap_err().to_string(), expected);
}

/// A replay would play the day as if nothing had come of the instrument.
#[test]
fn t_rsh_002_a_day_without_the_file_of_a_declared_instrument_is_refused() {
    for instrument in ["SPX", "VIX"] {
        // Also when no message has gone with it.
        for messages in [hard_day(), vec![message(4, 1, None, FeedEvent::Connected)]] {
            let temp = Temp::new(&format!("no-file-{instrument}-{}", messages.len()));
            temp.write(messages);
            fs::remove_file(temp.file(instrument)).unwrap();
            let expected = format!("the recording has no file of {instrument}, which it declares");
            assert_eq!(temp.read().unwrap_err().to_string(), expected);
        }
    }
}

/// `msg_no` counts the messages over all files (10 §9), so a number that is not there is a message
/// that is lost. After the last one nothing tells how many there were.
#[test]
fn t_rsh_002_a_place_without_a_message_is_refused() {
    let write = |test: &str| {
        let temp = Temp::new(test);
        let day = temp.write(hard_day());
        // Neither file has message 9 any more.
        let sql = "DELETE FROM quotes WHERE msg_no = 9";
        temp.open("SPX").execute_batch(sql).unwrap();
        (temp, day)
    };
    let (temp, day) = write("hole");
    let expected = "message 9 is missing in the recording";
    assert_eq!(temp.read().unwrap_err().to_string(), expected);

    let first = Temp::new("hole-first");
    first.write(hard_day());
    for instrument in ["SPX", "VIX"] {
        let sql = "DELETE FROM feed_events WHERE msg_no = 1";
        first.open(instrument).execute_batch(sql).unwrap();
    }
    let expected = "message 1 is missing in the recording";
    assert_eq!(first.read().unwrap_err().to_string(), expected);

    // Another rule may leave values out. All files of a day have the same one.
    let sampled = |instrument| {
        let sql = "UPDATE meta SET value = 'one a second' WHERE key = 'sampling_rule'";
        temp.open(instrument).execute_batch(sql).unwrap();
    };
    sampled("SPX");
    let expected = "the recording of VIX is damaged: it is another day than the file of SPX";
    assert_eq!(temp.read().unwrap_err().to_string(), expected);
    sampled("VIX");
    let mut left = day.messages;
    left.remove(8);
    assert_eq!(temp.read().unwrap().messages, left);
}

#[test]
fn a_file_of_a_newer_build_is_not_read() {
    let temp = Temp::new("newer");
    temp.write(hard_day());
    let sql = "UPDATE meta SET value = '2' WHERE key = 'schema_version'";
    let expected = "this build does not know version 2 of the recording of SPX";
    assert_eq!(temp.read_after(sql), expected);
}

#[test]
fn a_file_that_holds_what_no_writer_stores_is_refused() {
    let cases = [
        (
            "DELETE FROM meta WHERE key = 'declared_greeks'",
            "it does not say its declared_greeks",
        ),
        (
            "UPDATE meta SET value = 'yes' WHERE key = 'declared_greeks'",
            "`yes` is not its declared_greeks",
        ),
        (
            "UPDATE meta SET value = '-1' WHERE key = 'declared_max_series'",
            "`-1` is not its declared_max_series",
        ),
        (
            "UPDATE meta SET value = 'SPX ES' WHERE key = 'declared_instruments'",
            "`SPX ES` is not its declared_instruments",
        ),
        (
            "UPDATE meta SET value = '20270230' WHERE key = 'session_date'",
            "`20270230` is not its session_date",
        ),
        (
            "UPDATE meta SET value = '20270311' WHERE key = 'session_date'",
            "it is another day than its place says",
        ),
        (
            "UPDATE meta SET value = 'VIX' WHERE key = 'instrument'",
            "it is of VIX",
        ),
        (
            "UPDATE meta SET value = '0.2.0' WHERE key = 'app_version'",
            "",
        ),
        (
            "UPDATE series SET series_key = 'SPXW:SPX:20270310:C' WHERE series_id = 1",
            "`SPXW:SPX:20270310:C` is not a series",
        ),
        (
            "UPDATE bar_sets SET timeframe_s = 121 WHERE msg_no = 7",
            "`121` is not a time frame",
        ),
        (
            "INSERT INTO feed_events VALUES (12, 206, 2, 'ALIVE')",
            "two messages have the place 12",
        ),
        (
            "INSERT INTO quotes VALUES (12, 'BID', 1, 206, NULL, NULL, NULL, 2, NULL)",
            "two messages have the place 12",
        ),
        (
            "UPDATE feed_events SET event = 'ALIVE' WHERE msg_no = 1",
            "two messages have the place 1",
        ),
        (
            "PRAGMA foreign_keys = 0; DELETE FROM series WHERE series_id = 1",
            "it does not name the series 1",
        ),
        (
            "INSERT INTO series VALUES (99, 'SPX:SPX:20270310:5990:C'); \
             INSERT INTO greeks VALUES (98, 3, 5, 0, 0, 0, 0, 0, NULL, 2, NULL)",
            "Greeks of SPX, which is no contract",
        ),
        (
            "INSERT INTO open_interest VALUES (98, 3, 5, 0, NULL, 2, NULL)",
            "open interest of SPX, which is no contract",
        ),
        (
            "INSERT INTO chain_contracts VALUES (2, 3)",
            "a chain of SPX, which is no contract",
        ),
    ];
    for (number, (sql, what)) in cases.into_iter().enumerate() {
        let temp = Temp::new(&format!("damaged-{number}"));
        temp.write(hard_day());
        let told = temp.read_after(sql);
        // The files of one day are of one day: the second one says that they differ.
        let expected = if what.is_empty() {
            "the recording of VIX is damaged: it is another day than the file of SPX".to_owned()
        } else if sql.contains("'ALIVE' WHERE") {
            format!("the recording of VIX is damaged: {what}")
        } else {
            format!("the recording of SPX is damaged: {what}")
        };
        assert_eq!(told, expected, "{sql}");
    }

    let temp = Temp::new("damaged-chain");
    temp.write(hard_day());
    let sql = "INSERT INTO chains VALUES (98, 5, 2, NULL)";
    temp.open("VIX").execute_batch(sql).unwrap();
    let told = temp.read().unwrap_err().to_string();
    assert_eq!(told, "the recording of VIX is damaged: a chain of the VIX");
}

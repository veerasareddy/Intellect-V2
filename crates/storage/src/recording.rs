//! Recorded days (10 §9): one SQLite file for each session date and instrument, which holds what the
//! feed sent, message by message.
//!
//! A day is written once and only read from then on. Until a provider's terms are recorded as verified
//! (REQ-MD-024) only an invented day is written.

use intellect_core::calendar::SessionDate;
use intellect_core::enums::BarOrigin;
use intellect_core::market_types::{
    Bar, BarSeries, FeedCapabilities, FeedEpoch, FeedEvent, FeedMessage, Greeks, LastPrice,
    Provider, QuoteSide, SeriesKey, SideChange,
};
use intellect_core::num::{Px, Qty, Reading};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::time::TsNs;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Params, Row, params};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::fs;
use std::hash::Hash;
use std::io;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const SCHEMA: &str = include_str!("../migrations/recording/0001_recorded_day.sql");
const SCHEMA_VERSION: &str = "1";
/// How `meta` says that the feed can send any number of series.
const NO_LIMIT: &str = "none";
/// The sampling rule that leaves nothing out. M2 sets another one by a measurement (10 §9).
const EVERY_MESSAGE: &str = "every message";

/// Every instrument that a day can have a file of.
const INSTRUMENTS: [InstrumentId; 4] = [
    InstrumentId::Spx,
    InstrumentId::Spy,
    InstrumentId::Qqq,
    InstrumentId::Vix,
];

/// One session date of one feed, over all its files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedDay {
    pub date: SessionDate,
    pub declared: FeedCapabilities,
    /// The version of the build that wrote it.
    pub app_version: String,
    /// In the order in which they came. Their place is `msg_no`, counted from 1.
    pub messages: Vec<FeedMessage>,
}

/// Writes a whole day into a new folder of `recordings`, with one file for each instrument that the
/// feed declares. A day that is there already stays as it is, and the call fails.
///
/// An event of the connection has no count of the provider in the file. The contracts of a chain are
/// read back in the order in which the day first names them; a chain has no order.
pub fn write_day(recordings: &Path, day: &RecordedDay) -> Result<(), RecordingError> {
    check(day)?;
    let folder = folder(recordings, day.date);
    fs::create_dir_all(recordings)?;
    fs::create_dir(&folder)?;
    let mut files = Vec::new();
    for &instrument in &day.declared.instruments {
        files.push(NewFile::create(&folder, instrument)?);
    }
    for (place, message) in (1..).zip(&day.messages) {
        let of = instrument_of(&message.event);
        for file in &mut files {
            if of.is_none_or(|of| of == file.instrument) {
                file.add(place, message)?;
            }
        }
    }
    files.into_iter().try_for_each(|file| file.finish(day))
}

/// Refuses a day that no file can hold or may hold, before anything of it is written.
fn check(day: &RecordedDay) -> Result<(), RecordingError> {
    let allowed = |provider| match provider {
        Provider::Synthetic => Ok(()),
        other => Err(RecordingError::TermsNotRecorded(other)),
    };
    allowed(day.declared.provider)?;
    if twice(&day.declared.instruments) {
        return Err(RecordingError::DeclaredTwice);
    }
    for (place, message) in (1..).zip(&day.messages) {
        let of = instrument_of(&message.event);
        let too_large = |seq| i64::try_from(seq).is_err();
        let unfit = match &message.event {
            FeedEvent::Quote {
                bid: SideChange::Unchanged,
                ask: SideChange::Unchanged,
                ..
            } => Some("is a quote that changes neither side"),
            FeedEvent::Chain { contracts, .. } if twice(contracts) => {
                Some("names a contract twice")
            }
            FeedEvent::Bars { bars, .. } if twice(bars.iter().map(|bar| bar.ts.0)) => {
                Some("has two bars of one time")
            }
            _ if of.is_some() && message.seq.is_some_and(too_large) => {
                Some("has too large a count")
            }
            _ => None,
        };
        if let Some(what) = unfit {
            return Err(RecordingError::NoRow { place, what });
        }
        if let FeedEvent::Bars { series, .. } | FeedEvent::HistoryFailed { series, .. } =
            &message.event
        {
            allowed(series.provider)?;
        }
        if let Some(of) = of.filter(|of| !day.declared.instruments.contains(of)) {
            return Err(RecordingError::NotDeclared(of));
        }
    }
    Ok(())
}

fn twice<T: Eq + Hash>(items: impl IntoIterator<Item = T>) -> bool {
    let mut seen = HashSet::new();
    !items.into_iter().all(|item| seen.insert(item))
}

fn folder(recordings: &Path, date: SessionDate) -> PathBuf {
    recordings.join(date.to_string())
}

fn file_in(folder: &Path, instrument: InstrumentId) -> PathBuf {
    folder.join(format!("{instrument}.db"))
}

/// `None`: an event of the connection, which stands in every file with the same number.
fn instrument_of(event: &FeedEvent) -> Option<InstrumentId> {
    let of_key = |key: &SeriesKey| match key {
        SeriesKey::Contract(contract) => contract.underlying().into(),
        SeriesKey::Instrument(instrument) => *instrument,
    };
    match event {
        FeedEvent::Connected | FeedEvent::Disconnected | FeedEvent::Alive | FeedEvent::Gap => None,
        FeedEvent::Chain { underlying, .. } => Some((*underlying).into()),
        FeedEvent::Quote { key, .. } | FeedEvent::Last { key, .. } => Some(of_key(key)),
        FeedEvent::Greeks { contract, .. } | FeedEvent::OpenInterest { contract, .. } => {
            Some(contract.underlying().into())
        }
        FeedEvent::Bars { series, .. } | FeedEvent::HistoryFailed { series, .. } => {
            Some(of_key(&series.key))
        }
    }
}

/// A file that is being written, in one transaction.
struct NewFile {
    instrument: InstrumentId,
    db: Connection,
    series: HashMap<SeriesKey, i64>,
}

impl NewFile {
    fn create(folder: &Path, instrument: InstrumentId) -> Result<Self, RecordingError> {
        let db = Connection::open(file_in(folder, instrument))?;
        db.pragma_update(None, "journal_mode", "wal")?;
        db.pragma_update(None, "synchronous", "normal")?;
        db.execute_batch("BEGIN")?;
        db.execute_batch(SCHEMA)?;
        Ok(Self {
            instrument,
            db,
            series: HashMap::new(),
        })
    }

    fn row(&self, sql: &str, values: impl Params) -> rusqlite::Result<()> {
        self.db.execute(sql, values).map(drop)
    }

    /// The number of a series in this file. The first message that names it gives it one.
    fn series(&mut self, key: &SeriesKey) -> rusqlite::Result<i64> {
        if let Some(&id) = self.series.get(key) {
            return Ok(id);
        }
        let sql = "INSERT INTO series (series_key) VALUES (?1)";
        self.row(sql, [key.to_string()])?;
        let id = self.db.last_insert_rowid();
        self.series.insert(key.clone(), id);
        Ok(id)
    }

    fn add(&mut self, place: i64, message: &FeedMessage) -> rusqlite::Result<()> {
        let recv = message.recv_ts.0;
        let (epoch, seq) = (message.epoch.0, message.seq);
        match &message.event {
            FeedEvent::Connected => self.connection(place, message, "CONNECTED"),
            FeedEvent::Disconnected => self.connection(place, message, "DISCONNECTED"),
            FeedEvent::Alive => self.connection(place, message, "ALIVE"),
            FeedEvent::Gap => self.connection(place, message, "GAP"),
            FeedEvent::Chain { contracts, .. } => {
                let sql = "INSERT INTO chains VALUES (?1, ?2, ?3, ?4)";
                self.row(sql, params![place, recv, epoch, seq])?;
                contracts.iter().try_for_each(|contract| {
                    let series = self.series(&SeriesKey::Contract(contract.clone()))?;
                    self.row(
                        "INSERT INTO chain_contracts VALUES (?1, ?2)",
                        [place, series],
                    )
                })
            }
            FeedEvent::Quote { key, bid, ask } => {
                let series = self.series(key)?;
                for (side, change) in [("BID", bid), ("ASK", ask)] {
                    let (price, size, source) = match change {
                        SideChange::Unchanged => continue,
                        SideChange::Gone => (None, None, None),
                        SideChange::Now { side, source_ts } => {
                            (Some(side.price.micros()), side.size, *source_ts)
                        }
                    };
                    let (size, source) = (size.map(Qty::get), source.map(|ts| ts.0));
                    self.row(
                        "INSERT INTO quotes VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                        params![place, side, series, recv, price, size, source, epoch, seq],
                    )?;
                }
                Ok(())
            }
            FeedEvent::Last {
                key,
                last,
                source_ts,
            } => {
                let series = self.series(key)?;
                let (price, source) = (last.price.micros(), source_ts.map(|ts| ts.0));
                let (size, volume) = (last.size.map(Qty::get), last.day_volume.map(Qty::get));
                self.row(
                    "INSERT INTO last_prices VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![place, series, recv, price, size, volume, source, epoch, seq],
                )
            }
            FeedEvent::Greeks {
                contract,
                greeks,
                source_ts,
            } => {
                let series = self.series(&SeriesKey::Contract(contract.clone()))?;
                let source = source_ts.map(|ts| ts.0);
                let Greeks {
                    delta,
                    gamma,
                    theta,
                    vega,
                    iv,
                } = *greeks;
                let [delta, gamma, theta, vega, iv] =
                    [delta, gamma, theta, vega, iv].map(|value| value.map(Reading::millionths));
                self.row(
                    "INSERT INTO greeks VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        place, series, recv, delta, gamma, theta, vega, iv, source, epoch, seq
                    ],
                )
            }
            FeedEvent::OpenInterest {
                contract,
                open_interest,
                source_ts,
            } => {
                let series = self.series(&SeriesKey::Contract(contract.clone()))?;
                let (interest, source) = (open_interest.get(), source_ts.map(|ts| ts.0));
                self.row(
                    "INSERT INTO open_interest VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![place, series, recv, interest, source, epoch, seq],
                )
            }
            FeedEvent::Bars {
                series,
                from,
                to,
                bars,
                complete,
            } => {
                self.bar_set(place, message, series, (*from, *to), (*complete, None))?;
                bars.iter().try_for_each(|bar| self.bar(place, bar))
            }
            FeedEvent::HistoryFailed {
                series,
                from,
                to,
                problem,
            } => self.bar_set(place, message, series, (*from, *to), (false, Some(problem))),
        }
    }

    fn connection(&self, place: i64, message: &FeedMessage, event: &str) -> rusqlite::Result<()> {
        self.row(
            "INSERT INTO feed_events VALUES (?1, ?2, ?3, ?4)",
            params![place, message.recv_ts.0, message.epoch.0, event],
        )
    }

    fn bar_set(
        &mut self,
        place: i64,
        message: &FeedMessage,
        series: &BarSeries,
        (from, to): (TsNs, TsNs),
        (complete, problem): (bool, Option<&String>),
    ) -> rusqlite::Result<()> {
        let id = self.series(&series.key)?;
        self.row(
            "INSERT INTO bar_sets VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                place,
                id,
                message.recv_ts.0,
                series.time_frame.seconds(),
                series.basis.to_string(),
                series.provider.to_string(),
                from.0,
                to.0,
                complete,
                problem,
                message.epoch.0,
                message.seq
            ],
        )
    }

    fn bar(&self, place: i64, bar: &Bar) -> rusqlite::Result<()> {
        let [open, high, low, close] = [bar.open, bar.high, bar.low, bar.close].map(Px::micros);
        let (volume, origin) = (bar.volume.map(Qty::get), bar.origin.rank());
        self.row(
            "INSERT INTO bars VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                place,
                bar.ts.0,
                open,
                high,
                low,
                close,
                volume,
                origin,
                bar.partial
            ],
        )
    }

    /// Without its `meta` a file is no recording, so that is written last.
    fn finish(self, day: &RecordedDay) -> Result<(), RecordingError> {
        let FeedCapabilities {
            provider,
            option_quotes,
            side_times,
            greeks,
            max_series,
            instruments,
            sequence,
            history,
            expired_history,
        } = &day.declared;
        let max_series = max_series.map_or_else(|| NO_LIMIT.to_owned(), |max| max.to_string());
        let meta = [
            ("schema_version", SCHEMA_VERSION.to_owned()),
            ("session_date", day.date.to_string()),
            ("instrument", self.instrument.to_string()),
            ("provider", provider.to_string()),
            ("declared_option_quotes", option_quotes.to_string()),
            ("declared_side_times", side_times.to_string()),
            ("declared_greeks", greeks.to_string()),
            ("declared_max_series", max_series),
            ("declared_instruments", words(instruments)),
            ("declared_sequence", sequence.to_string()),
            ("declared_history", words(history)),
            ("declared_expired_history", expired_history.to_string()),
            ("sampling_rule", EVERY_MESSAGE.to_owned()),
            ("app_version", day.app_version.clone()),
            ("samples_lost", "0".to_owned()),
        ];
        for (key, value) in &meta {
            self.row("INSERT INTO meta VALUES (?1, ?2)", params![key, value])?;
        }
        self.db.execute_batch("COMMIT")?;
        // The last connection moves the write-ahead log into the file and removes it.
        self.db.close().map_err(|(_, error)| error.into())
    }
}

fn words(all: &[impl fmt::Display]) -> String {
    let words: Vec<_> = all.iter().map(ToString::to_string).collect();
    words.join(" ")
}

/// Reads a day back. When its sampling rule leaves nothing out, a declared instrument without a file
/// and a place without a message are refused: a replay would play the day as if nothing had come.
/// What is missing after the last message it cannot see, since no file says how many there were.
pub fn read_day(recordings: &Path, date: SessionDate) -> Result<RecordedDay, RecordingError> {
    let folder = folder(recordings, date);
    let mut messages = BTreeMap::new();
    let mut day: Option<(InstrumentId, (RecordedDay, String))> = None;
    for instrument in INSTRUMENTS {
        let path = file_in(&folder, instrument);
        if !path.try_exists()? {
            continue;
        }
        // A connection that may only read leaves the empty files of the write-ahead log behind.
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        db.pragma_update(None, "query_only", true)?;
        let file = OldFile { instrument, db };
        let about = (file.about()?, file.meta("sampling_rule")?);
        if about.0.date != date {
            return Err(file.damaged("it is another day than its place says".to_owned()));
        }
        match &day {
            Some((first, day)) if *day != about => {
                let what = format!("it is another day than the file of {first}");
                return Err(file.damaged(what));
            }
            Some(_) => {}
            None => day = Some((instrument, about)),
        }
        file.messages(&mut messages)?;
    }
    let (_, (mut day, sampling_rule)) = day.ok_or(RecordingError::NoDay(date))?;
    if sampling_rule == EVERY_MESSAGE {
        for &instrument in &day.declared.instruments {
            if !file_in(&folder, instrument).try_exists()? {
                return Err(RecordingError::NoFile(instrument));
            }
        }
        let mut places = (1..).zip(messages.keys());
        if let Some((missing, _)) = places.find(|(place, there)| place != *there) {
            return Err(RecordingError::NoMessage(missing));
        }
    }
    day.messages = messages.into_values().collect();
    Ok(day)
}

struct OldFile {
    instrument: InstrumentId,
    db: Connection,
}

/// The messages by their place.
type Places = BTreeMap<i64, FeedMessage>;

impl OldFile {
    fn damaged(&self, what: String) -> RecordingError {
        let instrument = self.instrument;
        RecordingError::Damaged { instrument, what }
    }

    /// The day that the file says it is of, without its messages.
    fn about(&self) -> Result<RecordedDay, RecordingError> {
        let version = self.meta("schema_version")?;
        if version != SCHEMA_VERSION {
            let instrument = self.instrument;
            return Err(RecordingError::UnknownVersion {
                instrument,
                version,
            });
        }
        let of = self.meta("instrument")?;
        if of != self.instrument.to_string() {
            return Err(self.damaged(format!("it is of {of}")));
        }
        let flag = |key| self.meta_as(key, |text| text.parse::<bool>().ok());
        let no_limit = |text: &str| (text == NO_LIMIT).then_some(None);
        Ok(RecordedDay {
            date: self.meta_as("session_date", |text| text.parse().ok())?,
            declared: FeedCapabilities {
                provider: self.meta_as("provider", |text| text.parse().ok())?,
                option_quotes: flag("declared_option_quotes")?,
                side_times: flag("declared_side_times")?,
                greeks: flag("declared_greeks")?,
                max_series: self.meta_as("declared_max_series", |text| {
                    no_limit(text).or_else(|| text.parse().ok().map(Some))
                })?,
                instruments: self.meta_as("declared_instruments", parsed_words)?,
                sequence: flag("declared_sequence")?,
                history: self.meta_as("declared_history", parsed_words)?,
                expired_history: flag("declared_expired_history")?,
            },
            app_version: self.meta("app_version")?,
            messages: vec![],
        })
    }

    fn meta_as<T>(&self, key: &str, read: impl Fn(&str) -> Option<T>) -> Result<T, RecordingError> {
        let text = self.meta(key)?;
        read(&text).ok_or_else(|| self.damaged(format!("`{text}` is not its {key}")))
    }

    fn meta(&self, key: &str) -> Result<String, RecordingError> {
        let sql = "SELECT value FROM meta WHERE key = ?1";
        let value = self.db.query_row(sql, [key], |row| row.get(0));
        let value = value.optional()?;
        value.ok_or_else(|| self.damaged(format!("it does not say its {key}")))
    }

    /// Adds every message of the file at its place.
    fn messages(&self, places: &mut Places) -> Result<(), RecordingError> {
        let series = self.all_series()?;
        let key = |row: &Row| {
            let id: i64 = row.get("series_id")?;
            let key = series.get(&id).cloned();
            key.ok_or_else(|| self.damaged(format!("it does not name the series {id}")))
        };
        let contract = |row: &Row, what| match key(row)? {
            SeriesKey::Contract(contract) => Ok(contract),
            other => Err(self.damaged(format!("{what} of {other}, which is no contract"))),
        };

        let sql = "SELECT *, NULL AS feed_seq FROM feed_events";
        self.each(sql, places, |row, _| {
            Ok(match row.get::<_, String>("event")?.as_str() {
                "CONNECTED" => FeedEvent::Connected,
                "DISCONNECTED" => FeedEvent::Disconnected,
                "ALIVE" => FeedEvent::Alive,
                // The table takes no fifth word.
                _ => FeedEvent::Gap,
            })
        })?;
        self.each("SELECT * FROM chains", places, |_, place| {
            let sql = "SELECT series_id FROM chain_contracts WHERE msg_no = ?1 ORDER BY series_id";
            let mut query = self.db.prepare(sql)?;
            let contracts = query.query_and_then([place], |row| contract(row, "a chain"))?;
            Ok(FeedEvent::Chain {
                underlying: UnderlyingId::try_from(self.instrument)
                    .map_err(|_| self.damaged("a chain of the VIX".to_owned()))?,
                contracts: contracts.collect::<Result<_, RecordingError>>()?,
            })
        })?;
        let quotes = "SELECT msg_no, series_id, recv_ts_ns, feed_epoch, feed_seq, \
                      max(side = 'BID') AS bid, max(side = 'ASK') AS ask, \
                      max(price) FILTER (WHERE side = 'BID') AS bid_price, \
                      max(size) FILTER (WHERE side = 'BID') AS bid_size, \
                      max(source_ts_ns) FILTER (WHERE side = 'BID') AS bid_ts, \
                      max(price) FILTER (WHERE side = 'ASK') AS ask_price, \
                      max(size) FILTER (WHERE side = 'ASK') AS ask_size, \
                      max(source_ts_ns) FILTER (WHERE side = 'ASK') AS ask_ts \
                      FROM quotes GROUP BY msg_no";
        self.each(quotes, places, |row, _| {
            Ok(FeedEvent::Quote {
                key: key(row)?,
                bid: side(row, ["bid", "bid_price", "bid_size", "bid_ts"])?,
                ask: side(row, ["ask", "ask_price", "ask_size", "ask_ts"])?,
            })
        })?;
        self.each("SELECT * FROM last_prices", places, |row, _| {
            let last = LastPrice {
                price: Px::from_micros(row.get("price")?),
                size: quantity(row, "size")?,
                day_volume: quantity(row, "day_volume")?,
            };
            let (key, source_ts) = (key(row)?, time(row, "source_ts_ns")?);
            Ok(FeedEvent::Last {
                key,
                last,
                source_ts,
            })
        })?;
        self.each("SELECT * FROM greeks", places, |row, _| {
            Ok(FeedEvent::Greeks {
                contract: contract(row, "Greeks")?,
                greeks: Greeks {
                    delta: reading(row, "delta")?,
                    gamma: reading(row, "gamma")?,
                    theta: reading(row, "theta")?,
                    vega: reading(row, "vega")?,
                    iv: reading(row, "iv")?,
                },
                source_ts: time(row, "source_ts_ns")?,
            })
        })?;
        self.each("SELECT * FROM open_interest", places, |row, _| {
            Ok(FeedEvent::OpenInterest {
                contract: contract(row, "open interest")?,
                open_interest: Qty::new(row.get("open_interest")?),
                source_ts: time(row, "source_ts_ns")?,
            })
        })?;
        self.each("SELECT * FROM bar_sets", places, |row, place| {
            let series = BarSeries {
                key: key(row)?,
                time_frame: self.time_frame(row.get("timeframe_s")?)?,
                basis: self.parsed(row, "price_basis")?,
                provider: self.parsed(row, "provider")?,
            };
            let (from, to) = (TsNs(row.get("from_ts_ns")?), TsNs(row.get("to_ts_ns")?));
            Ok(match row.get("problem")? {
                Some(problem) => FeedEvent::HistoryFailed {
                    series,
                    from,
                    to,
                    problem,
                },
                None => FeedEvent::Bars {
                    series,
                    from,
                    to,
                    bars: self.bars(place)?,
                    complete: row.get("complete")?,
                },
            })
        })
    }

    fn all_series(&self) -> Result<HashMap<i64, SeriesKey>, RecordingError> {
        let mut query = self
            .db
            .prepare("SELECT series_id, series_key FROM series")?;
        let all = query.query_and_then([], |row| {
            let text: String = row.get(1)?;
            let key = text.parse();
            let key = key.map_err(|_| self.damaged(format!("`{text}` is not a series")))?;
            Ok((row.get(0)?, key))
        })?;
        all.collect()
    }

    /// Makes a message of each row. An event of the connection stands in every file of the day; two
    /// different messages at one place are none.
    fn each(
        &self,
        sql: &str,
        places: &mut Places,
        event: impl Fn(&Row, i64) -> Result<FeedEvent, RecordingError>,
    ) -> Result<(), RecordingError> {
        let mut query = self.db.prepare(sql)?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let place = row.get("msg_no")?;
            let message = FeedMessage {
                recv_ts: TsNs(row.get("recv_ts_ns")?),
                epoch: FeedEpoch(row.get("feed_epoch")?),
                seq: row.get("feed_seq")?,
                event: event(row, place)?,
            };
            if places.get(&place).is_some_and(|other| *other != message) {
                return Err(self.damaged(format!("two messages have the place {place}")));
            }
            places.insert(place, message);
        }
        Ok(())
    }

    fn time_frame(&self, seconds: i64) -> Result<TimeFrame, RecordingError> {
        const ALL: [TimeFrame; 8] = [
            TimeFrame::Min1,
            TimeFrame::Min2,
            TimeFrame::Min5,
            TimeFrame::Min10,
            TimeFrame::Min15,
            TimeFrame::Min30,
            TimeFrame::Hour1,
            TimeFrame::Day1,
        ];
        let found = ALL.into_iter().find(|frame| frame.seconds() == seconds);
        found.ok_or_else(|| self.damaged(format!("`{seconds}` is not a time frame")))
    }

    fn parsed<T: FromStr>(&self, row: &Row, column: &str) -> Result<T, RecordingError> {
        let text: String = row.get(column)?;
        let value = text.parse();
        value.map_err(|_| self.damaged(format!("`{text}` is not a {column}")))
    }

    fn bars(&self, place: i64) -> Result<Vec<Bar>, RecordingError> {
        let sql = "SELECT * FROM bars WHERE msg_no = ?1 ORDER BY bar_ts_ns";
        let mut query = self.db.prepare(sql)?;
        let price = |row: &Row, name| row.get(name).map(Px::from_micros);
        let bars = query.query_map([place], |row| {
            Ok(Bar {
                ts: TsNs(row.get("bar_ts_ns")?),
                open: price(row, "open")?,
                high: price(row, "high")?,
                low: price(row, "low")?,
                close: price(row, "close")?,
                volume: quantity(row, "volume")?,
                origin: match row.get("origin")? {
                    3 => BarOrigin::Live,
                    2 => BarOrigin::VendorHist,
                    // The table takes no fourth rank.
                    _ => BarOrigin::Snapshot,
                },
                partial: row.get("partial")?,
            })
        })?;
        Ok(bars.collect::<rusqlite::Result<_>>()?)
    }
}

fn parsed_words<T: FromStr>(text: &str) -> Option<Vec<T>> {
    let words = text.split_whitespace().map(|word| word.parse().ok());
    words.collect()
}

/// What a message changed of one side: whether it has a row, and the price, the size and the time in
/// it.
fn side(row: &Row, [has_row, price, size, ts]: [&str; 4]) -> rusqlite::Result<SideChange> {
    if !row.get::<_, bool>(has_row)? {
        return Ok(SideChange::Unchanged);
    }
    let Some(price) = row.get(price)? else {
        return Ok(SideChange::Gone);
    };
    let price = Px::from_micros(price);
    let size = quantity(row, size)?;
    Ok(SideChange::Now {
        side: QuoteSide { price, size },
        source_ts: time(row, ts)?,
    })
}

fn quantity(row: &Row, column: &str) -> rusqlite::Result<Option<Qty>> {
    Ok(row.get::<_, Option<i64>>(column)?.map(Qty::new))
}

fn reading(row: &Row, column: &str) -> rusqlite::Result<Option<Reading>> {
    let value: Option<i64> = row.get(column)?;
    Ok(value.map(Reading::from_millionths))
}

fn time(row: &Row, column: &str) -> rusqlite::Result<Option<TsNs>> {
    Ok(row.get::<_, Option<i64>>(column)?.map(TsNs))
}

#[derive(Debug)]
pub enum RecordingError {
    Io(io::Error),
    Sqlite(rusqlite::Error),
    /// Nothing says that the terms of this provider allow a recording. Nothing was written.
    TermsNotRecorded(Provider),
    /// A message is about an instrument that the feed does not declare, so it has no file. Nothing was
    /// written.
    NotDeclared(InstrumentId),
    /// The feed declares an instrument twice, and a day has one file of it. Nothing was written.
    DeclaredTwice,
    /// The tables of 10 §9 have no row for what the message at this place holds. Nothing was written.
    NoRow {
        place: i64,
        what: &'static str,
    },
    /// There is no file of this date.
    NoDay(SessionDate),
    /// The feed declares the instrument, and the day has no file of it.
    NoFile(InstrumentId),
    /// No file has a message at this place.
    NoMessage(i64),
    /// A newer build wrote the file. This one does not read it.
    UnknownVersion {
        instrument: InstrumentId,
        version: String,
    },
    /// The file holds what no writer stores.
    Damaged {
        instrument: InstrumentId,
        what: String,
    },
}

impl From<io::Error> for RecordingError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<rusqlite::Error> for RecordingError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

impl fmt::Display for RecordingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "cannot use the folder of the recordings: {error}"),
            Self::Sqlite(error) => write!(f, "cannot use the recording: {error}"),
            Self::TermsNotRecorded(provider) => write!(
                f,
                "nothing is recorded of {provider}: its terms are not recorded as verified"
            ),
            Self::NotDeclared(instrument) => {
                write!(f, "the feed sent {instrument}, which it does not declare")
            }
            Self::DeclaredTwice => write!(f, "the feed declares an instrument twice"),
            Self::NoRow { place, what } => {
                write!(f, "message {place} {what}, and no row can say that")
            }
            Self::NoDay(date) => write!(f, "there is no recording of {date}"),
            Self::NoFile(instrument) => write!(
                f,
                "the recording has no file of {instrument}, which it declares"
            ),
            Self::NoMessage(place) => write!(f, "message {place} is missing in the recording"),
            Self::UnknownVersion {
                instrument,
                version,
            } => write!(
                f,
                "this build does not know version {version} of the recording of {instrument}"
            ),
            Self::Damaged { instrument, what } => {
                write!(f, "the recording of {instrument} is damaged: {what}")
            }
        }
    }
}

impl std::error::Error for RecordingError {}

#[cfg(test)]
mod tests;

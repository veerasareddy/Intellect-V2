use super::*;
use intellect_core::market_types::PriceBasis;
use std::fs;

const SPEC: &str = include_str!("../../../../docs/spec/data/10-storage.md");

/// A fresh folder under the system's temporary folder, removed at the end of the test.
struct Temp(PathBuf);

impl Temp {
    fn new(test: &str) -> Self {
        let name = format!("intellect-market-db-{}-{test}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn file(&self) -> PathBuf {
        self.0.join("market.db")
    }

    /// The names of the files in the folder.
    fn files(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.0).unwrap();
        let name = |entry: std::io::Result<fs::DirEntry>| entry.unwrap().file_name();
        let mut names: Vec<_> = entries.map(|it| name(it).into_string().unwrap()).collect();
        names.sort();
        names
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The owner's file, which has to be in order.
fn open(temp: &Temp) -> MarketDb {
    let (db, set_aside) = MarketDb::open(&temp.file()).unwrap();
    assert!(set_aside.is_none());
    db
}

fn series(key: &str, time_frame: TimeFrame, basis: PriceBasis, provider: Provider) -> BarSeries {
    let key = key.parse().unwrap();
    BarSeries {
        key,
        time_frame,
        basis,
        provider,
    }
}

fn mid(contract: &str) -> BarSeries {
    let (basis, provider) = (PriceBasis::Mid, Provider::Tastytrade);
    series(contract, TimeFrame::Min2, basis, provider)
}

const CALL: &str = "SPXW:SPX:20261224:6000:C";

/// A bar whose four prices differ and tell which bar it is.
fn bar(ts: i64, close: i64, origin: BarOrigin) -> Bar {
    let price = |more| Px::from_micros(close + more);
    Bar {
        ts: TsNs(ts),
        open: price(1),
        high: price(3),
        low: price(-2),
        close: price(0),
        volume: Some(Qty::new(close + 7)),
        origin,
        partial: false,
    }
}

fn closes(db: &MarketDb, series: &BarSeries) -> Vec<(i64, i64)> {
    let bars = db.load(series).unwrap();
    bars.iter()
        .map(|bar| (bar.ts.0, bar.close.micros()))
        .collect()
}

#[test]
fn the_schema_holds_the_statements_of_10_word_for_word_and_nothing_unnamed() {
    for start in [
        "CREATE TABLE bars (\n  series_key",
        "CREATE TABLE history_runs (",
        "CREATE TABLE contract_refs (",
    ] {
        let (_, statement) = SPEC.split_once(start).unwrap();
        let (statement, _) = statement.split_once(";\n").unwrap();
        assert!(MARKET_0001.contains(&format!("\n{start}{statement};\n")));
    }
    let temp = Temp::new("schema");
    let db = open(&temp).db;
    let sql = "SELECT type || ' ' || name FROM sqlite_schema WHERE sql NOT NULL ORDER BY 1";
    let mut query = db.prepare(sql).unwrap();
    let names = query.query_map([], |row| row.get(0)).unwrap();
    let names: Vec<String> = names.map(Result::unwrap).collect();
    let expected = ["table bars", "table contract_refs", "table history_runs"];
    assert_eq!(names, expected);
}

/// 10 §1: a lost tail is refilled, so this file does not wait for the disk as the journal does.
#[test]
fn the_file_has_a_write_ahead_log_and_synchronous_normal() {
    let temp = Temp::new("settings");
    let db = open(&temp).db;
    let mode: String = db
        .pragma_query_value(None, "journal_mode", |row| row.get(0))
        .unwrap();
    let synchronous: i64 = db
        .pragma_query_value(None, "synchronous", |row| row.get(0))
        .unwrap();
    assert_eq!((mode.as_str(), synchronous), ("wal", 1));
}

#[test]
fn bars_come_back_as_they_were_from_the_oldest_on() {
    let temp = Temp::new("round-trip");
    let spy = series("SPY", TimeFrame::Day1, PriceBasis::Trade, Provider::Ibkr);
    let vix = series(
        "VIX",
        TimeFrame::Hour1,
        PriceBasis::Mark,
        Provider::Tastytrade,
    );
    let index = Bar {
        volume: None,
        partial: true,
        ..bar(5, 15_000_000, BarOrigin::Snapshot)
    };
    let newer = bar(2_000, 601_000_000, BarOrigin::Live);
    let older = bar(-1_000, 600_000_000, BarOrigin::VendorHist);
    let mut db = open(&temp);
    db.save(&[
        (spy.clone(), vec![newer, older]),
        (vix.clone(), vec![index]),
    ])
    .unwrap();
    drop(db);
    let db = open(&temp);
    assert_eq!(db.load(&spy).unwrap(), [older, newer]);
    assert_eq!(db.load(&vix).unwrap(), [index]);
    assert_eq!(db.load(&mid(CALL)).unwrap(), []);
}

/// `R2-MID-VS-TRADE-BARS` and L-08: each part of the key alone makes another series, and the
/// identity of a contract is its ContractId.
#[test]
fn r2_mid_vs_trade_bars_each_series_has_bars_of_its_own() {
    use {PriceBasis::*, Provider::*, TimeFrame::*};
    let temp = Temp::new("series");
    let mut db = open(&temp);
    let all = [
        series(CALL, Min5, Mid, Tastytrade),
        series(CALL, Min5, Trade, Tastytrade),
        series(CALL, Min5, Mark, Tastytrade),
        series(CALL, Min5, Mid, Ibkr),
        series(CALL, Min15, Mid, Tastytrade),
        series("SPXW:SPX:20261224:6000:P", Min5, Mid, Tastytrade),
        series("SPXW:SPX:20261224:6005:C", Min5, Mid, Tastytrade),
        series("SPXW:SPX:20261228:6000:C", Min5, Mid, Tastytrade),
        series("SPX", Min5, Mid, Tastytrade),
    ];
    let sets = (1..).zip(&all);
    let sets: Vec<_> = sets
        .map(|(close, series)| (series.clone(), vec![bar(0, close, BarOrigin::Live)]))
        .collect();
    db.save(&sets).unwrap();
    for (close, series) in (1..).zip(&all) {
        assert_eq!(closes(&db, series), [(0, close)], "{series:?}");
    }
}

/// REQ-MD-006: live before the provider's history before a snapshot, and of two alike the newer.
#[test]
fn a_stored_bar_gives_way_only_to_an_equal_or_a_higher_origin() {
    use BarOrigin::{Live, Snapshot, VendorHist};
    let temp = Temp::new("origin");
    let mut db = open(&temp);
    let order = [Snapshot, VendorHist, Live];
    for (held_rank, held) in order.into_iter().enumerate() {
        for (rank, incoming) in order.into_iter().enumerate() {
            let ts = i64::try_from(10 * held_rank + rank).unwrap();
            let bars = |close, origin| [(mid(CALL), vec![bar(ts, close, origin)])];
            db.save(&bars(100, held)).unwrap();
            let next = Bar {
                volume: None,
                partial: true,
                ..bar(ts, 200, incoming)
            };
            db.save(&[(mid(CALL), vec![next])]).unwrap();
            let stored = db.load(&mid(CALL)).unwrap();
            let stored = stored.iter().find(|bar| bar.ts == TsNs(ts)).unwrap();
            let expected = if rank >= held_rank {
                next
            } else {
                bar(ts, 100, held)
            };
            assert_eq!(*stored, expected, "{held:?} then {incoming:?}");
        }
    }
}

#[test]
fn old_bars_are_deleted_of_one_underlyings_options_or_of_one_frame() {
    use TimeFrame::{Min2, Min5};
    let temp = Temp::new("retention");
    let mut db = open(&temp);
    let trade = |key, frame| series(key, frame, PriceBasis::Trade, Provider::Tastytrade);
    let all = [
        mid(CALL),
        BarSeries {
            time_frame: Min5,
            basis: PriceBasis::Trade,
            provider: Provider::Ibkr,
            ..mid("SPXW:SPX:20261228:5900:P")
        },
        mid("SPY:SPY:20261224:600:C"),
        trade("SPX", Min2),
        trade("SPX", Min5),
        trade("SPY", Min2),
    ];
    let three = || [10, 20, 30].map(|ts| bar(ts, ts, BarOrigin::Live)).to_vec();
    let sets = all.each_ref().map(|series| (series.clone(), three()));
    db.save(&sets).unwrap();
    let left = |db: &MarketDb| all.each_ref().map(|series| closes(db, series).len());

    // The bar of the moment itself is kept.
    let options = Kept::OptionsOf(UnderlyingId::Spx);
    db.delete_before(options, TsNs(20)).unwrap();
    assert_eq!(left(&db), [2, 2, 3, 3, 3, 3]);
    assert_eq!(closes(&db, &mid(CALL)), [(20, 20), (30, 30)]);
    let index = Kept::BarsOf(InstrumentId::Spx, Min2);
    db.delete_before(index, TsNs(30)).unwrap();
    assert_eq!(left(&db), [2, 2, 3, 1, 3, 3]);
}

/// ADR-0049: an invented day never feeds the owner's own bars.
#[test]
fn synthetic_bars_are_only_in_the_scratch_file_of_a_run() {
    let temp = Temp::new("synthetic");
    let synthetic = BarSeries {
        provider: Provider::Synthetic,
        ..mid(CALL)
    };
    let one = || vec![bar(1, 1, BarOrigin::Live)];
    let sets = [(mid(CALL), one()), (synthetic.clone(), one())];
    let mut db = open(&temp);
    let refused = db.save(&sets).unwrap_err();
    assert!(matches!(refused, MarketDbError::SyntheticBars));
    assert_eq!(
        refused.to_string(),
        "invented bars belong only into the scratch file of a run"
    );
    // Nothing of the call is written.
    assert_eq!(closes(&db, &mid(CALL)), []);

    // A replay of a recording has bars of a real provider.
    let scratch = temp.0.join("scratch.db");
    let mut db = MarketDb::open_scratch(&scratch).unwrap();
    db.save(&sets).unwrap();
    assert_eq!(closes(&db, &synthetic), [(1, 1)]);
    assert_eq!(closes(&db, &mid(CALL)), [(1, 1)]);
}

/// A failure in the middle, here of the second series, leaves nothing of the call in the file.
#[test]
fn bars_are_saved_together_or_not_at_all() {
    let temp = Temp::new("together");
    let mut db = open(&temp);
    let refuses = "CREATE TRIGGER full BEFORE INSERT ON bars WHEN NEW.bar_ts_ns = 3 \
        BEGIN SELECT RAISE(FAIL, 'the disk is full'); END";
    db.db.execute(refuses, []).unwrap();
    let bars = |all: &[i64]| all.iter().map(|ts| bar(*ts, 1, BarOrigin::Live)).collect();
    let five = BarSeries {
        time_frame: TimeFrame::Min5,
        ..mid(CALL)
    };
    let sets = [(mid(CALL), bars(&[1])), (five, bars(&[2, 3]))];
    assert!(matches!(db.save(&sets), Err(MarketDbError::Sqlite(_))));
    for (series, _) in &sets {
        assert_eq!(closes(&db, series), []);
    }
    // The next call works.
    db.save(&[(mid(CALL), bars(&[1]))]).unwrap();
    assert_eq!(closes(&db, &mid(CALL)), [(1, 1)]);
}

/// The bars that the file had are gone, a new file works, and the old one lies beside it, to the
/// byte as it was.
fn is_set_aside(temp: &Temp) -> MarketDbError {
    let before = fs::read(temp.file()).unwrap();
    let (mut db, set_aside) = MarketDb::open(&temp.file()).unwrap();
    let SetAside { to, why } = set_aside.unwrap();
    assert_eq!(to, temp.0.join("market.db.aside1"));
    assert!(fs::read(to).unwrap() == before, "the file has changed");
    assert_eq!(closes(&db, &mid(CALL)), []);
    db.save(&[(mid(CALL), vec![bar(1, 1, BarOrigin::Live)])])
        .unwrap();
    drop(db);
    assert_eq!(closes(&open(temp), &mid(CALL)), [(1, 1)]);
    why
}

/// T-REL-012, the part of `market.db`: the engine starts all the same.
#[test]
fn t_rel_012_a_file_of_a_newer_build_is_set_aside() {
    // The newer build may have another kind of log, and the file says which.
    for log in ["wal", "delete"] {
        let temp = Temp::new(&format!("newer-{log}"));
        let mut db = open(&temp);
        db.save(&[(mid(CALL), vec![bar(9, 9, BarOrigin::Live)])])
            .unwrap();
        db.db.pragma_update(None, "user_version", 99).unwrap();
        db.db.pragma_update(None, "journal_mode", log).unwrap();
        drop(db);
        assert!(matches!(is_set_aside(&temp), MarketDbError::Schema(_)));
    }
}

#[test]
fn a_file_that_is_no_bar_cache_is_set_aside() {
    let temp = Temp::new("text");
    fs::write(
        temp.file(),
        "This is a text and no database at all.".repeat(200),
    )
    .unwrap();
    assert!(matches!(is_set_aside(&temp), MarketDbError::Sqlite(_)));

    let temp = Temp::new("other-schema");
    let db = Connection::open(temp.file()).unwrap();
    db.execute("CREATE TABLE bars (a)", []).unwrap();
    drop(db);
    assert!(matches!(is_set_aside(&temp), MarketDbError::Sqlite(_)));
}

/// 10 §4: the check of the file finds what no query of the start would meet. Without the tables on
/// the first page even the check fails.
#[test]
fn a_file_with_a_damaged_page_is_set_aside() {
    let opened_with = |test: &str, page_from_the_end: Option<usize>| {
        let temp = Temp::new(test);
        let mut db = open(&temp);
        let many = (0..2_000).map(|ts| bar(ts, ts, BarOrigin::Live)).collect();
        db.save(&[(mid(CALL), many)]).unwrap();
        drop(db);
        let mut bytes = fs::read(temp.file()).unwrap();
        // The first page begins with the 100 bytes that make the file a database.
        let start = page_from_the_end.map_or(100, |pages| bytes.len() - 4_096 * pages);
        bytes[start..start + 200].fill(0xFF);
        fs::write(temp.file(), &bytes).unwrap();
        is_set_aside(&temp)
    };
    let why = opened_with("last-page", Some(1));
    assert!(matches!(why, MarketDbError::Damaged(_)), "{why:?}");
    assert!(why.to_string().starts_with("the bar cache is damaged: "));
    let why = opened_with("first-page", None);
    assert!(matches!(why, MarketDbError::Sqlite(_)), "{why:?}");

    // One without a schema version, where the migrations would begin. A damaged file gets none.
    let temp = Temp::new("no-version");
    let mut db = Connection::open(temp.file()).unwrap();
    db.execute("CREATE TABLE other (a TEXT)", []).unwrap();
    let write = db.transaction().unwrap();
    for _ in 0..2_000 {
        write
            .execute("INSERT INTO other VALUES ('a row of some length')", [])
            .unwrap();
    }
    write.commit().unwrap();
    drop(db);
    let mut bytes = fs::read(temp.file()).unwrap();
    let last_page = bytes.len() - 4_096;
    bytes[last_page..last_page + 200].fill(0xFF);
    fs::write(temp.file(), &bytes).unwrap();
    let why = is_set_aside(&temp);
    assert!(matches!(why, MarketDbError::Damaged(_)), "{why:?}");
}

/// The newest bars are still in the log when SQLite could not write them into the file. Here
/// another connection keeps it from that. Windows renames no file that is held: there the open is
/// an error, and nothing has moved.
#[test]
fn the_log_of_a_file_is_set_aside_with_it() {
    let temp = Temp::new("log");
    let mut held = open(&temp);
    held.save(&[(mid(CALL), vec![bar(9, 9, BarOrigin::Live)])])
        .unwrap();
    held.db.pragma_update(None, "user_version", 99).unwrap();
    let opened = MarketDb::open(&temp.file());
    let (old, files) = if cfg!(windows) {
        let error = opened.unwrap_err();
        assert!(matches!(error, MarketDbError::NotSetAside(_)), "{error:?}");
        let files = vec!["market.db", "market.db-shm", "market.db-wal"];
        (temp.file(), files)
    } else {
        let (db, set_aside) = opened.unwrap();
        assert_eq!(closes(&db, &mid(CALL)), []);
        let files = vec![
            "market.db",
            "market.db.aside1",
            "market.db.aside1-shm",
            "market.db.aside1-wal",
        ];
        (set_aside.unwrap().to, files)
    };
    assert_eq!(temp.files(), files);
    let old = Connection::open(old).unwrap();
    let rows: i64 = old
        .query_row("SELECT count(*) FROM bars", [], |row| row.get(0))
        .unwrap();
    assert_eq!(rows, 1);
}

#[test]
fn a_second_file_that_is_set_aside_replaces_none() {
    let temp = Temp::new("twice");
    let texts = ["the first", "the second", "the third"].map(|text| text.repeat(500));
    for text in &texts {
        fs::write(temp.file(), text).unwrap();
        MarketDb::open(&temp.file()).unwrap().1.unwrap();
    }
    for (number, text) in (1..).zip(&texts) {
        let aside = temp.0.join(format!("market.db.aside{number}"));
        assert_eq!(fs::read_to_string(aside).unwrap(), *text);
    }
    assert_eq!(temp.files().len(), 4);
    open(&temp);
}

/// What lies beside the content of the file does not cost the bars.
#[test]
fn a_file_that_cannot_be_opened_is_an_error_and_stays() {
    let temp = Temp::new("folder");
    fs::create_dir(temp.file()).unwrap();
    let error = MarketDb::open(&temp.file()).unwrap_err();
    assert!(matches!(error, MarketDbError::Sqlite(_)), "{error:?}");
    assert_eq!(temp.files(), ["market.db"]);
}

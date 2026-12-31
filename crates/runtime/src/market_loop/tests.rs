//! The market thread as a whole: the day that it plays, the time of the run, and what the owner's
//! data directory holds of it.

mod settings;

use super::*;
use crate::engine::Engine;
use crate::engine::tests::{
    LIMIT, NOW, Temp, call, clock, in_the_market, load, loaded, panic_in_the_market, send,
    start as normal,
};
use crate::player::Session;
use crate::publisher::MESSAGES;
use adapters::replay::text::{SAMPLE_DAY, read};
use api::types::market::PlayerSession;
use intellect_core::config::SettingValue;
use intellect_core::contract::ContractId;
use intellect_core::enums::FeedQuality;
use intellect_core::id::{InstallId, PayloadHash};
use intellect_core::market_types::{HistoryState, MarketSnapshot, Unqualified};
use intellect_core::rule::TimeFrame;
use market::quotes::qualified;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{TryRecvError, channel};
use std::sync::{LazyLock, Mutex};
use storage::journal::CHECKPOINT_THRESHOLD;
use storage::market_db::MarketDb;
use storage::paths::DataDir;
use storage::read::Reader;
use tracing::Dispatch;
use tracing::subscriber::NoSubscriber;
use tracing_subscriber::util::SubscriberInitExt;
use trading::signal::eval::Catalogue;
use trading::signal::plan::Plan;
use trading::signal::scan::BarClosed;

const STOPPED_TRADE: &str = include_str!("../../../../testdata/sessions/stopped_trade.txt");

/// 10 March 2027, 00:00 in New York, in seconds. It is the date of every session file here.
const MIDNIGHT: i64 = 1_804_654_800;

/// This time of the day in New York.
pub(super) fn at(hour: i64, minute: i64, second: i64) -> TsNs {
    TsNs((MIDNIGHT + (hour * 60 + minute) * 60 + second) * SECOND)
}

/// The first second of a day. The replay gives a whole state with the first message after it.
pub(crate) const FIRST: &str = "@09:29\n00 connected\n00 chain 5990C 5990P\n00 SPX 5990\n\
                                00 VIX 16\n00 5990C 4.00x1 4.20x1\n00 alive";

/// A session file with these lines.
pub(crate) fn day(lines: &str) -> &'static str {
    let text = format!(
        "intellect-session 1\ndate 20270310\nmidnight {MIDNIGHT} America/New_York\n\
         provider synthetic\ncontracts SPXW:SPX\n{lines}\n"
    );
    let hash = PayloadHash::of(text.as_bytes());
    let sum = hash.as_bytes().iter().map(|byte| format!("{byte:02x}"));
    let sum = sum.collect::<String>();
    Box::leak(format!("{text}sha256 {sum}\n").into_boxed_str())
}

/// The messages of such a file.
pub(super) fn messages(lines: &str) -> Vec<FeedMessage> {
    read(day(lines)).unwrap().messages
}

pub(super) fn shipped() -> Limits {
    Limits::now(&InForce::shipped())
}

/// What `start` gets for a session file, on a data directory without an owner.
fn prepared(test: &str, text: &str) -> (Prepared, Bars, Arc<JournalWriter>) {
    let folder = Arc::new(Scratch::new(&data(test)).unwrap());
    let (day, bars) = day::open(&folder, text).unwrap();
    let dir = DataDir::open(Some(folder.path())).unwrap();
    let journal = JournalWriter::start(&dir, CHECKPOINT_THRESHOLD).unwrap();
    let sample_day = Session::named("sample-day").unwrap();
    let load = load();
    let prepared = Prepared {
        loaded: Loaded {
            session: PlayerSession {
                session: load.session,
                kind: sample_day.kind,
                date: Text(day.date),
            },
            start_capital: load.start_capital,
            runs: load.runs,
            accounts: Vec::new(),
        },
        install_id: InstallId::draw(&mut SeededIds::new(9), TsNs(NOW)).ok(),
        copied: Vec::new(),
        folder,
        dir,
        time: Arc::new(VirtualClock::new(day.messages[0].recv_ts, MonoNs(0))),
        day,
        catalogue: Catalogue::shipped().unwrap(),
    };
    (prepared, bars, Arc::new(journal))
}

/// What the market thread owns before a session is loaded, with an open session of the owner.
fn market(clock: &Arc<VirtualClock>) -> Market {
    let in_force = InForce::shipped();
    let session = SharedSession::new(clock.clone(), in_force.clone());
    session.renew();
    Market {
        registry: Arc::new(Registry::shipped().unwrap()),
        clock: clock.clone(),
        in_force,
        session,
        topics: Topics::default(),
        snapshots: Snapshots::default(),
        player: None,
        not_loaded: None,
        run: None,
        gives_up: GivesUp::default(),
    }
}

/// The same with a day that plays, driven by the test and not by a thread.
pub(super) struct Driven {
    pub market: Market,
    pub clock: Arc<VirtualClock>,
    /// What the computer says when the day begins.
    begin: i64,
    /// Writes the bars of the run, and removes its folder at the end.
    writer: Option<JoinHandle<()>>,
}

impl Driven {
    pub fn new(test: &str, day: &str, begin: i64) -> Self {
        let mut driven = Self::standing(test, day, begin);
        driven.market.drive(Drive::Play);
        driven
    }

    /// Nobody has played the day yet.
    pub fn standing(test: &str, day: &str, begin: i64) -> Self {
        let clock = Arc::new(VirtualClock::new(TsNs(begin), MonoNs(5)));
        let mut market = market(&clock);
        let (prepared, bars, journal) = prepared(test, day);
        let (store, writes) = Store::new();
        let writer = thread::spawn(move || {
            let Bars { db, folder } = bars;
            store::work(db, &writes);
            drop(folder);
        });
        market.load(prepared, store, journal);
        Self {
            market,
            clock,
            begin,
            writer: Some(writer),
        }
    }

    /// The day is played up to so many seconds after its first moment.
    pub fn play_to(&mut self, second: i64) {
        self.play_to_ms(second * 1_000);
    }

    pub fn play_to_ms(&mut self, ms: i64) {
        let gone = ms * 1_000_000;
        self.clock.set(TsNs(self.begin + gone), MonoNs(5 + gone));
        self.market.play();
    }

    /// So much time goes by on the computer, and then the thread looks.
    pub fn goes_on(&mut self, ns: i64) {
        let (now, mono) = (self.clock.ts_ns().0, self.clock.mono_ns().0);
        self.clock.set(TsNs(now + ns), MonoNs(mono + ns));
        self.market.play();
    }

    pub fn run(&self) -> &Run {
        self.market.run.as_ref().unwrap()
    }

    /// Every answer of the thread.
    fn answers(&self) -> Value {
        let market = &self.market;
        let symbols = ["SPX", "VIX"].map(str::to_owned).to_vec();
        let of_spx = || InstrumentRequest {
            symbol: "SPX".to_owned(),
        };
        let chain = ChainRequest {
            symbol: "SPX".to_owned(),
            expiry: Text("20270310".parse().unwrap()),
        };
        let bars = ["SPX", "SPXW:SPX:20270310:5990:C"].map(|of| {
            let kind = if of == "SPX" { "symbol" } else { "contract_id" };
            let request = serde_json::from_value(json!({kind: of, "tf": "5m", "sessions": 2}));
            market.bars(request.unwrap()).unwrap()
        });
        json!([
            market.quotes(QuotesRequest { symbols }).unwrap(),
            market.expiries(of_spx()).unwrap(),
            market.chain(chain).unwrap(),
            market.feed_health(NoFields {}).unwrap(),
            bars,
            market.strikes(of_spx()).unwrap(),
            market.context(of_spx()).unwrap(),
            market.intelligence(of_spx()).unwrap(),
            market.history_readiness(NoFields {}).unwrap(),
        ])
    }
}

impl Drop for Driven {
    fn drop(&mut self) {
        // Ends the writer, so that the folder goes with it.
        self.market.run = None;
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

/// A data directory that nobody made, so a run that needs one fails.
fn data(test: &str) -> PathBuf {
    std::env::temp_dir().join(format!("intellect-market-{}-{test}", std::process::id()))
}

/// The folders of the runs on this data directory that are there now.
pub(crate) fn folders(data: &Path) -> Vec<PathBuf> {
    let name = day::name(data);
    let entries = fs::read_dir(std::env::temp_dir()).unwrap();
    let paths = entries.map(|entry| entry.unwrap().path());
    let is_one = |path: &PathBuf| {
        path.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with(&name)
    };
    paths.filter(is_one).collect()
}

/// The time of the day that is played.
pub(crate) fn time_of(market: &Market) -> TsNs {
    market.now()
}

pub(crate) fn until(is_so: impl Fn() -> bool) {
    // The limit only turns a test that waits for ever into one that fails.
    for _ in 0..12_000 {
        if is_so() {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("it never was so");
}

/// An engine whose day plays.
fn opened(day: &'static str, temp: &Temp, clock: Arc<dyn Clock>) -> Engine {
    let engine = loaded(day, temp, clock);
    in_the_market(&engine, |market| market.drive(Drive::Play));
    engine
}

/// What `work` logs on this thread, each line with its level.
pub(crate) fn logged(work: impl FnOnce()) -> Vec<String> {
    #[derive(Clone, Default)]
    struct Lines(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Lines {
        fn write(&mut self, line: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().write(line)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    // While a process has one log only, the library asks the thread that comes first to a line
    // whether anybody wants it, and the threads of the other tests have none.
    static ANOTHER: LazyLock<Dispatch> = LazyLock::new(|| Dispatch::new(NoSubscriber::new()));
    LazyLock::force(&ANOTHER);
    let lines = Lines::default();
    let to_test = lines.clone();
    let log = tracing_subscriber::fmt()
        .without_time()
        .with_target(false)
        .with_ansi(false)
        .with_writer(move || to_test.clone())
        .set_default();
    work();
    drop(log);
    let lines = String::from_utf8(lines.0.lock().unwrap().clone()).unwrap();
    lines.lines().map(|line| line.trim().to_owned()).collect()
}

fn parsed(message: &str) -> Value {
    serde_json::from_str(message).unwrap()
}

fn next(subscription: &Subscription) -> Value {
    parsed(&subscription.messages.recv_timeout(LIMIT).unwrap())
}

fn quotes_of(symbol: &str) -> Topic {
    Topic::Quotes(symbol.to_owned())
}

fn chain() -> Topic {
    Topic::Chain("SPX".to_owned(), "20270310".parse().unwrap())
}

/// A quote, a chain and a chart: every kind of topic.
fn one_of_each() -> [Topic; 3] {
    let chart = Topic::Bars("SPX".to_owned(), TimeFrame::Day1);
    [quotes_of("SPX"), chain(), chart]
}

/// The first second of a day, with the bar of the day before.
fn with_the_day_before() -> &'static str {
    let bars = "00 bars SPX 1d TRADE -1/09:30 0/09:29\n- -1/09:30 5900/5950/5890/5940";
    day(&format!("{FIRST}\n{bars}"))
}

/// What the three topics of `one_of_each` say when nothing is known.
fn nothing_is_known([quote, chain, chart]: &[Value; 3]) {
    assert_eq!(quote["quality"], "DOWN", "{quote}");
    assert_eq!([&quote["last"], &quote["change"]], [&Value::Null; 2]);
    assert_eq!(chain["quality"], "DOWN", "{chain}");
    assert_eq!([&chain["spot"], &chain["atm_strike"]], [&Value::Null; 2]);
    assert_eq!(chain["strikes"], json!([]));
    assert_eq!(chart["bars"], json!([]), "{chart}");
}

/// How many messages wait for a subscriber that gets no more.
fn left(ended: &Subscription) -> usize {
    let count = ended.messages.try_iter().count();
    let next = ended.messages.try_recv();
    assert_eq!(next, Err(TryRecvError::Disconnected));
    count
}

/// Every file below the folder with its content. The two of an engine that runs hold no data, and on
/// Windows nobody else can read what is locked in them.
pub(crate) fn content(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if !path.ends_with("instance.lock") && !path.ends_with("intellect.db-shm") {
                files.insert(path.clone(), fs::read(path).unwrap());
            }
        }
    }
    files
}

#[test]
fn each_limit_is_its_setting_in_the_unit_of_the_place_that_uses_it() {
    let in_force = InForce::shipped();
    let limits = || {
        let Limits {
            bars,
            entry_gate,
            option_bar_sessions,
        } = Limits::now(&in_force);
        let seconds = [bars.feed.stale_after, bars.feed.down_after].map(|it| it.as_secs());
        let age = bars.quote_max_age.as_millis();
        (seconds, age, entry_gate.micros(), option_bar_sessions)
    };
    assert_eq!(limits(), ([15, 60], 2_000, 1_000_000, 10));
    for (id, value, expected) in [
        ("market.feed_stale_s", 20, ([20, 60], 2_000, 1_000_000, 10)),
        ("market.feed_down_s", 70, ([15, 70], 2_000, 1_000_000, 10)),
        (
            "md.exec_quote_max_age_ms",
            250,
            ([15, 60], 250, 1_000_000, 10),
        ),
        (
            "market.option_bar_sessions",
            3,
            ([15, 60], 2_000, 1_000_000, 3),
        ),
    ] {
        in_force.set(id, SettingValue::Int(value));
        assert_eq!(limits(), expected, "{id}");
    }
    // In percent, with six decimals. What a share cannot hold is rounded up.
    for (percent, share) in [
        (90_000_000, 900_000),
        (99_990_000, 999_900),
        (90_000_001, 900_001),
        (90_000_100, 900_001),
    ] {
        let percent = SettingValue::Pct(Pct::from_micros(percent));
        in_force.set("md.history.entry_gate_coverage_pct", percent);
        assert_eq!(limits(), ([15, 60], 2_000, share, 10));
    }
}

/// A change of the owner needs no restart (18, HOT).
#[test]
fn a_changed_limit_counts_for_the_day_that_is_played() {
    let mut driven = Driven::new("changed", day(FIRST), NOW);
    let seen = |driven: &Driven| {
        let answers = driven.answers();
        let gate = answers[8]["instruments"][0]["gate_pct"].clone();
        (answers[3]["instruments"][0]["quality"].clone(), gate)
    };
    driven.play_to(10);
    assert_eq!(seen(&driven), (json!("LIVE"), json!("1.00")));
    let in_force = driven.market.in_force.clone();
    in_force.set("market.feed_stale_s", SettingValue::Int(5));
    driven.play_to(11);
    assert_eq!(seen(&driven), (json!("STALE"), json!("1.00")));
    let percent = SettingValue::Pct(Pct::from_micros(95_000_000));
    in_force.set("md.history.entry_gate_coverage_pct", percent);
    assert_eq!(seen(&driven).1, "0.95");
}

/// What `market.history_readiness` calls invented is what the sample day has.
#[test]
fn the_sample_day_has_the_instruments_that_this_run_serves() {
    let day = read(SAMPLE_DAY).unwrap();
    assert_eq!(day.declared.instruments, options::SERVED);
}

/// The day goes through the recorder's format, and so do its bars into the store of the run.
#[test]
fn both_session_files_give_every_value_that_a_page_shows() {
    // The first one goes on to 16:00, and the second one ends at 12:10.
    for (name, text, listed, minutes) in [
        ("sample", SAMPLE_DAY, 22, 389),
        ("stopped", STOPPED_TRADE, 10, 159),
    ] {
        let mut driven = Driven::new(name, text, NOW);
        let spx = SeriesKey::Instrument(InstrumentId::Spx);
        for minute in 1..=minutes + 1 {
            driven.play_to(minute * 60);
            let now = at(9, 29 + minute, 0);
            let run = driven.run();
            assert_eq!(run.time.ts_ns(), now);
            for id in options::SERVED {
                let quality = run.books.quotes.quality(id);
                assert_eq!(quality, Some(FeedQuality::Live), "{name}: {id} at {minute}");
            }
            let contracts: Vec<_> = run.books.listed("SPX".parse().unwrap()).collect();
            assert_eq!(contracts.len(), listed, "{name}");
            for contract in contracts {
                let case = format!("{name}: {contract} at {minute}");
                is_good(&run.books, contract, now, &case);
            }
        }
        let books = &driven.run().books;
        let folder = folders(&data(name)).remove(0);
        let stored = MarketDb::open_scratch(&folder.join("market.db")).unwrap();
        for time_frame in [
            TimeFrame::Min1,
            TimeFrame::Min2,
            TimeFrame::Min5,
            TimeFrame::Min10,
            TimeFrame::Min15,
            TimeFrame::Min30,
            TimeFrame::Hour1,
        ] {
            let series = books.series(spx.clone(), time_frame);
            let bars = books.bars.bars(&series);
            let today = bars.iter().filter(|bar| bar.ts.0 >= at(9, 30, 0).0);
            let length = time_frame.seconds() / 60;
            assert_eq!(today.count() as i64, minutes / length, "{name}");
            // The writer comes after the market thread, as fast as the disk lets it.
            until(|| stored.load(&series).unwrap() == bars);
        }
    }
}

/// `now` is the end of a minute.
fn is_good(books: &Books, contract: &ContractId, now: TsNs, case: &str) {
    let key = SeriesKey::Contract(contract.clone());
    let values = books.quotes.values(&key);
    let limits = &books.limits.bars;
    let verdict = qualified(values, books.quotes.connection(), now, limits.quote_max_age);
    let has_bid = values.quote.unwrap().bid.is_some();
    let expected = has_bid.then_some(()).ok_or(Unqualified::SideMissing);
    assert_eq!(verdict, expected, "{case}");
    let history = books
        .bars
        .history(contract, now, 200, &books.quotes, limits);
    // A contract whose last buyer has left has no mid any more, and so no bar.
    let is_late = now.0 > at(15, 50, 0).0;
    assert!(history == HistoryState::Complete || is_late, "{case}");
    let ends_a_bar = (now.0 / SECOND - MIDNIGHT) % 120 == 0 && now.0 > at(9, 30, 0).0;
    if ends_a_bar && has_bid {
        assert!(books.newest_moxy(contract).is_some(), "{case}");
    }
}

/// The time of the run is that of the day (33 §3). A clock of the computer that says another date
/// changes nothing.
#[test]
fn what_is_shown_does_not_depend_on_the_date_of_the_computer() {
    let shown = [("1970", 0), ("2050", 2_524_608_000 * SECOND)].map(|(name, begin)| {
        let mut driven = Driven::new(name, SAMPLE_DAY, begin);
        let quotes = driven.market.subscribe(quotes_of("SPX")).unwrap();
        let mut shown = Vec::new();
        for second in [0, 7, 95, 1_930] {
            driven.play_to(second);
            let messages = quotes.messages.try_iter().map(|message| parsed(&message));
            shown.push((driven.answers(), messages.collect::<Vec<_>>()));
        }
        shown
    });
    assert_eq!(shown[0], shown[1]);
    let [_, (answers, messages), ..] = &shown[0][..] else {
        panic!("fewer steps than were played");
    };
    // At 09:29:07. The last price came at 09:29:05.
    assert_eq!(answers[0]["quotes"][0]["age_ms"], 2_000);
    assert_eq!(answers[0]["quotes"][0]["quality"], "LIVE");
    // Each message has the time of the run at which it was made.
    let times: Vec<_> = messages.iter().map(|message| &message["ts_ns"]).collect();
    assert_eq!(times, [at(9, 29, 5).0]);
}

/// Nobody reads for an hour, and the thread goes on. The reader then gets what fitted, and a new
/// snapshot whose number shows that something is missing.
#[test]
fn a_slow_reader_gets_a_gap_and_a_new_snapshot_and_slows_nobody() {
    let temp = Temp::new("market-slow");
    let clock = Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)));
    let engine = Arc::new(opened(SAMPLE_DAY, &temp, clock.clone()));
    let slow = engine.subscribe(quotes_of("SPX")).unwrap();
    let slow_too = engine.subscribe(chain()).unwrap();
    let (asked, (stepped, steps)) = (Arc::clone(&engine), channel());
    let hour = thread::spawn(move || {
        for second in (36..=3_600).step_by(36) {
            clock.set(TsNs(NOW), MonoNs(5 + second * SECOND));
            let symbols = json!({"symbols": ["SPX"]});
            let found = send(&asked, &call("market.quotes", symbols));
            // A new price comes every five seconds, and the answer has the newest.
            let age = second % 5 * 1_000;
            assert_eq!(found["quotes"][0]["age_ms"], age, "{second}: {found}");
            stepped.send(()).unwrap();
        }
    });
    // The hour is work for the computer, as long as its load makes it. Only a step that never ends
    // fails.
    while steps.recv_timeout(LIMIT).is_ok() {}
    assert_eq!(
        steps.try_recv(),
        Err(TryRecvError::Disconnected),
        "a step never ended"
    );
    hour.join().unwrap();
    let current = Mutex::new(Some(slow.id));
    let mut taken = Vec::new();
    let take = |message: String| {
        taken.push(parsed(&message));
        taken.len() <= MESSAGES
    };
    let subscribe = || engine.subscribe(quotes_of("SPX"));
    slow.follow(&current, take, subscribe, |id| engine.unsubscribe(id));
    let step = |message: &Value| (message["kind"].clone(), message["seq"].as_u64().unwrap());
    assert_eq!(step(&taken[0]), (json!("snapshot"), 0));
    for (seq, message) in taken.iter().enumerate().take(MESSAGES).skip(1) {
        assert_eq!(step(message), (json!("delta"), seq as u64));
    }
    // The delta with this number found no room. Nobody was left to count the later ones for.
    let again = (json!("snapshot"), MESSAGES as u64);
    assert_eq!(step(&taken[MESSAGES]), again);
    assert_eq!(taken[MESSAGES]["ts_ns"], at(10, 29, 0).0);
    // A topic that is published less often fell behind too, each by itself.
    assert_eq!(left(&slow_too), MESSAGES);
    engine.shutdown().unwrap();
}

#[test]
fn the_folders_that_earlier_runs_left_behind_are_removed() {
    let (data, other) = (data("left"), data("left-other"));
    let beside = Scratch::new(&other).unwrap();
    let place = |name: &str| std::env::temp_dir().join(format!("{}-{name}", day::name(&data)));
    // Their processes were killed.
    for name in ["1", "2"] {
        fs::create_dir(place(name)).unwrap();
        fs::write(place(name).join("market.db"), "old").unwrap();
    }
    // Another program made this one. It stays, and no start speaks of it.
    let file = place("file");
    fs::write(&file, "").unwrap();
    assert!(logged(|| day::clear(&data)).is_empty());
    assert_eq!(folders(&data), [file.as_path()]);
    fs::remove_file(file).unwrap();
    assert!(beside.path().is_dir());
}

/// They lie in any order, and one that can be removed comes after one that cannot.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_removed_keeps_none_of_the_others() {
    use std::os::unix::fs::PermissionsExt;
    let data = data("stuck");
    let place = |number| std::env::temp_dir().join(format!("{}-{number}", day::name(&data)));
    let may = |folder: &PathBuf, mode| {
        fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
    };
    let mut stuck = Vec::new();
    for number in 0..16 {
        let folder = place(number);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("market.db"), "old").unwrap();
        if number % 2 == 1 {
            // Nothing in it can be removed.
            may(&folder, 0o500);
            stuck.push(folder);
        }
    }
    let lines = logged(|| day::clear(&data));
    let mut there = folders(&data);
    stuck.iter().for_each(|folder| may(folder, 0o700));
    let [line] = &lines[..] else {
        panic!("not one line: {lines:?}");
    };
    let stays = "WARN the folder of an earlier run stays: ";
    assert!(line.starts_with(stays), "{line}");
    there.sort();
    stuck.sort();
    assert_eq!(there, stuck);
    assert!(logged(|| day::clear(&data)).is_empty());
    assert!(folders(&data).is_empty());
}

/// 33 §5, point 1: "Your broker is not watched." No LOAD gets here with one. Only a broker that is
/// flat will, from M2 on.
#[test]
fn t_api_167_a_session_beside_a_linked_broker_says_that_nobody_watches_it() {
    let temp = Temp::new("market-unwatched");
    let engine = loaded(day(FIRST), &temp, clock());
    let says = in_the_market(&engine, |market| {
        let account = "ibkr:paper:DU1234567".parse().unwrap();
        market
            .player
            .as_mut()
            .unwrap()
            .loaded
            .accounts
            .push(account);
        market.player_state().loaded.unwrap().broker_unwatched
    });
    assert!(says);
}

/// The owner's database is copied into it.
#[cfg(unix)]
#[test]
fn nobody_else_on_this_computer_can_look_into_the_folder_of_a_run() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Scratch::new(&data("mode")).unwrap();
    let mode = fs::metadata(folder.path()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

/// No broker is connected, and nothing invented takes its place (33 §5). The engine answers, every
/// feed is down, and the folder that a killed run left is gone.
#[test]
fn a_normal_start_plays_nothing() {
    let temp = Temp::new("market-normal");
    let left = std::env::temp_dir().join(format!("{}-0-0", day::name(temp.0.path())));
    fs::create_dir(&left).unwrap();
    let clock = Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)));
    let mut engine = None;
    let lines = logged(|| engine = Some(normal(&temp, 7, clock.clone()).unwrap()));
    let engine = engine.unwrap();
    let why = "INFO every feed is down, because no broker is connected";
    assert!(lines.contains(&why.to_owned()), "{lines:?}");
    answers_without_a_feed(&engine);
    clock.set(TsNs(NOW), MonoNs(5 + 3_600 * SECOND));
    answers_without_a_feed(&engine);
    let player = engine.subscribe(Topic::Player).unwrap();
    assert_eq!(next(&player)["data"], json!({"loaded": null}));
    assert!(folders(temp.0.path()).is_empty());
    engine.shutdown().unwrap();
}

/// A run that did not end in time still has its files open while the next engine is there.
#[test]
fn what_is_left_behind_at_the_stop_harms_no_later_engine() {
    let temp = Temp::new("market-left");
    let clock = || Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)));
    let first = opened(day(FIRST), &temp, clock());
    let old = folders(temp.0.path());
    assert_eq!(old.len(), 1);
    // The market thread hangs until the test lets it go on.
    let (go_on, gate) = channel::<()>();
    let (hangs, has_begun) = channel();
    let is_over = Arc::new(AtomicBool::new(false));
    thread::scope(|scope| {
        let told = Arc::clone(&is_over);
        let first = &first;
        scope.spawn(move || {
            in_the_market(first, move |_| {
                hangs.send(()).unwrap();
                let _ = gate.recv_timeout(LIMIT);
                told.store(true, Ordering::SeqCst);
            });
        });
        has_begun.recv_timeout(LIMIT).unwrap();
        first.shutdown().unwrap();
        assert!(!is_over.load(Ordering::SeqCst));
        let second = opened(day(FIRST), &temp, clock());
        let (left, new): (Vec<_>, Vec<_>) = folders(temp.0.path())
            .into_iter()
            .partition(|folder| old.contains(folder));
        assert_eq!(new.len(), 1);
        // Windows removes no file that is open, so there the old folder stays for now.
        assert_eq!(left.len(), usize::from(cfg!(windows)), "{left:?}");
        go_on.send(()).unwrap();
        until(|| is_over.load(Ordering::SeqCst));
        // It goes with the last thread of the old run at the latest, and not that of the new one.
        until(|| folders(temp.0.path()) == new);
        assert!(new[0].join("market.db").is_file());
        second.shutdown().unwrap();
        until(|| folders(temp.0.path()).is_empty());
    });
}

/// What one of the two threads does in the test of their end.
type Work = fn(&SyncSender<Panic>);

const ENDS: Work = |_| ();
const PANICS: Work = |_| panic!("why");
/// The panic comes only when somebody waits for it all the same.
const HANGS: Work = |_| {
    thread::sleep(Duration::from_secs(10));
    panic!("somebody waited");
};
/// The two of a market thread that goes on after a panic.
const ENDS_AFTER_A_PANIC: Work = |told| told.try_send(Box::new("why")).unwrap();
const HANGS_AFTER_A_PANIC: Work = |told| {
    ENDS_AFTER_A_PANIC(told);
    HANGS(told);
};

/// The two threads as `start` makes them.
fn threads(market: Work, store: Work) -> Threads {
    let (alive, ended) = sync_channel(0);
    let (told, panics) = sync_channel(1);
    let spawn = |work: Work| {
        let (alive, told) = (alive.clone(), told.clone());
        thread::spawn(move || {
            let _alive = alive;
            work(&told);
        })
    };
    Threads {
        market: spawn(market),
        store: Some(spawn(store)),
        ended,
        panics,
        is_ending: Arc::default(),
    }
}

#[test]
fn the_end_waits_for_both_threads_but_not_for_ever() {
    let nothing: &[&str] = &[];
    let late: &[&str] = &["WARN the market data did not end in time and is left behind"];
    let cases = [
        (ENDS, ENDS, true, nothing),
        // One that panicked is told, whichever it is.
        (ENDS, PANICS, false, nothing),
        (PANICS, ENDS, false, nothing),
        (ENDS_AFTER_A_PANIC, ENDS, false, nothing),
        (ENDS, HANGS, true, late),
        (HANGS, ENDS, true, late),
        // So is one that hangs afterwards, or that panicked beside another one that hangs.
        (HANGS_AFTER_A_PANIC, ENDS, false, late),
        (ENDS_AFTER_A_PANIC, HANGS, false, late),
        (PANICS, HANGS, false, late),
        (HANGS, PANICS, false, late),
    ];
    // All at once, because a thread that hangs takes the whole time.
    let waiting = cases.map(|(market, store, ..)| {
        thread::spawn(move || {
            let mut ended = Ok(());
            let lines = logged(|| ended = threads(market, store).wait());
            (ended.is_ok(), lines)
        })
    });
    for (at, (waiting, case)) in waiting.into_iter().zip(cases).enumerate() {
        let (is_good, lines) = waiting.join().unwrap();
        assert_eq!(is_good, case.2, "case {at}");
        assert_eq!(lines, case.3, "case {at}");
    }
}

/// The core did not start, so nobody is there who could end the two threads.
#[test]
fn both_threads_end_when_nobody_can_ask_them_any_more() {
    let clock = Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)));
    let in_force = InForce::shipped();
    let session = SharedSession::new(clock.clone(), in_force.clone());
    let registry = Arc::new(Registry::shipped().unwrap());
    let (prepared, bars, journal) = prepared("nobody", day(FIRST));
    let reader = snapshot::tests::Keeps::default();
    let run = Some((prepared, bars, journal, Box::new(reader) as _, None));
    let started = start(run, None, registry, clock, in_force, session);
    let (to_market, threads) = started.unwrap();
    // It was the first job.
    assert!(to_market.ask(|market| market.run.is_some()).unwrap());
    let data = data("nobody");
    assert_eq!(folders(&data).len(), 1);
    drop(to_market);
    let store = threads.store.as_ref().unwrap();
    until(|| threads.market.is_finished() && store.is_finished());
    let lines = logged(|| threads.wait().unwrap());
    assert!(lines.is_empty() && folders(&data).is_empty(), "{lines:?}");
}

/// The last word of a topic is never a price that nobody follows any more.
#[test]
fn a_panic_is_told_to_every_topic_at_once() {
    let temp = Temp::new("market-panic");
    let clock = Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)));
    let engine = opened(with_the_day_before(), &temp, clock);
    let topics = one_of_each().map(|topic| engine.subscribe(topic).unwrap());
    let [quote, chain, chart] = topics.each_ref().map(next);
    assert_eq!(quote["data"]["quality"], "LIVE");
    assert_eq!(chain["data"]["strikes"].as_array().unwrap().len(), 1);
    assert_eq!(chart["data"]["bars"].as_array().unwrap().len(), 1);
    panic_in_the_market(&engine);
    nothing_is_known(&topics.each_ref().map(|topic| {
        let mut message = parsed(&topic.messages.try_recv().unwrap());
        assert_eq!(message["kind"], "snapshot", "{message}");
        // It is no change, so it does not count.
        assert_eq!(message["seq"], 0);
        message["data"].take()
    }));
    answers_without_a_feed(&engine);
    // The journal of the run stands in its folder until the engine ends.
    assert_eq!(folders(temp.0.path()).len(), 1);
    assert!(engine.shutdown().is_err());
    until(|| folders(temp.0.path()).is_empty());
}

#[test]
fn a_panic_is_logged_when_it_happens_and_ends_no_other_request() {
    let market = market(&Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5))));
    let (jobs, queue) = sync_channel::<Option<Job<Market>>>(3);
    let (answer, answers) = channel();
    jobs.send(Some(Box::new(|_| panic!("why")))).unwrap();
    let work = move |_: &mut Market| answer.send(()).unwrap();
    jobs.send(Some(Box::new(work))).unwrap();
    jobs.send(None).unwrap();
    let (told, panics) = sync_channel(1);
    let lines = logged(|| market.work(&queue, &told));
    let line = "ERROR the market data ended early, and every feed is down: a panic";
    assert_eq!(lines, [line]);
    assert_eq!(answers.try_iter().count(), 1);
    let first = panics.try_recv().unwrap();
    assert_eq!(first.downcast_ref(), Some(&"why"));
}

/// It never tells the same fault for ever.
#[test]
fn a_thread_that_cannot_go_on_after_a_panic_ends() {
    struct Broken;

    impl Clock for Broken {
        fn ts_ns(&self) -> TsNs {
            panic!("no time")
        }

        fn mono_ns(&self) -> MonoNs {
            panic!("no time")
        }
    }

    let mut market = market(&Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5))));
    market.clock = Arc::new(Broken);
    let (jobs, queue) = sync_channel::<Option<Job<Market>>>(3);
    for _ in 0..2 {
        jobs.send(Some(Box::new(|_| ()))).unwrap();
    }
    jobs.send(None).unwrap();
    let (told, panics) = sync_channel(1);
    let lines = logged(|| {
        let ended = catch_unwind(AssertUnwindSafe(|| market.work(&queue, &told)));
        assert!(ended.is_err());
    });
    assert_eq!(lines.len(), 1, "{lines:?}");
    // The first one was told before anything else could go wrong.
    assert!(panics.try_recv().is_ok());
}

/// The market thread panics once when it asks for the time after `is_armed`. It does that before it
/// answers a request, so that request is lost.
struct Faulty {
    clock: VirtualClock,
    is_armed: AtomicBool,
}

impl Clock for Faulty {
    fn ts_ns(&self) -> TsNs {
        self.clock.ts_ns()
    }

    fn mono_ns(&self) -> MonoNs {
        if thread::current().name() == Some("market") {
            assert!(!self.is_armed.swap(false, Ordering::SeqCst), "why");
        }
        self.clock.mono_ns()
    }
}

/// The caller whose request was lost in a panic hears that everything is down, and not that the
/// engine has stopped.
#[test]
fn what_a_panic_took_is_asked_once_more() {
    let temp = Temp::new("market-again");
    let lost_in_a_panic = |ask: fn(&Engine, &Subscription) -> Value| {
        let (clock, is_armed) = (
            VirtualClock::new(TsNs(NOW), MonoNs(5)),
            AtomicBool::new(false),
        );
        let clock = Arc::new(Faulty { clock, is_armed });
        let engine = opened(day(FIRST), &temp, clock.clone());
        let before = engine.subscribe(quotes_of("SPX")).unwrap();
        assert_eq!(next(&before)["data"]["quality"], "LIVE");
        // Right after a request, so that the thread does not look for itself before the next one.
        let faulty = clock.clone();
        in_the_market(&engine, move |_| {
            faulty.is_armed.store(true, Ordering::SeqCst)
        });
        assert_eq!(ask(&engine, &before)["quality"], "DOWN");
        assert!(!clock.is_armed.load(Ordering::SeqCst));
        assert!(engine.shutdown().is_err());
    };
    lost_in_a_panic(|engine, _| {
        let found = send(engine, &call("market.quotes", json!({"symbols": ["SPX"]})));
        found["quotes"][0].clone()
    });
    lost_in_a_panic(|engine, _| {
        let new = engine.subscribe(quotes_of("SPX")).unwrap();
        next(&new)["data"].take()
    });
    lost_in_a_panic(|engine, before| {
        engine.resync(Some(before.id)).unwrap();
        // The panic itself was told first.
        next(before);
        next(before)["data"].take()
    });
}

/// The reader fell behind while the options were listed, and asks again after a gap, when nobody
/// knows what the provider lists. It hears that, and goes on when the list is back.
#[test]
fn a_slow_reader_of_a_chain_stays_subscribed_over_a_gap() {
    let bid = |second: usize| format!("{:02} 5990C 4.{second:02}x1 5.20x1\n", second % 60);
    let bids = |seconds: std::ops::Range<usize>| seconds.map(bid).collect::<String>();
    let seconds = MESSAGES + 5;
    let lines = format!("{FIRST}\n{}@09:30\n{}", bids(1..60), bids(60..seconds));
    let temp = Temp::new("market-gap");
    let clock = Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)));
    let engine = opened(day(lines.trim_end()), &temp, clock.clone());
    let slow = engine.subscribe(chain()).unwrap();
    for second in 1..seconds {
        let gone = i64::try_from(second).unwrap() * SECOND;
        clock.set(TsNs(NOW), MonoNs(5 + gone));
        in_the_market(&engine, |_| ());
    }
    let take = |event: FeedEvent| {
        in_the_market(&engine, move |market| {
            let run = market.run.as_mut().unwrap();
            let (mut message, now) = (messages("@09:29\n00 alive").remove(0), run.time.ts_ns());
            (message.recv_ts, message.event) = (now, event);
            run.books.take(Some(&message), now);
        });
    };
    let listed = in_the_market(&engine, |market| {
        let books = market.books().unwrap();
        books.listed(UnderlyingId::Spx).cloned().collect::<Vec<_>>()
    });
    take(FeedEvent::Gap);
    let current = Mutex::new(Some(slow.id));
    let mut taken: Vec<Value> = Vec::new();
    let hear = |message: String| {
        taken.push(parsed(&message));
        if taken.len() == MESSAGES + 1 {
            take(FeedEvent::Chain {
                underlying: UnderlyingId::Spx,
                contracts: listed.clone(),
            });
        }
        taken.len() < MESSAGES + 2
    };
    let subscribe = || engine.subscribe(chain());
    slow.follow(&current, hear, subscribe, |id| engine.unsubscribe(id));
    let [.., down, back] = &taken[..] else {
        panic!("too few messages: {taken:?}");
    };
    assert_eq!(taken.len(), MESSAGES + 2);
    assert_eq!(
        (&down["kind"], &back["kind"]),
        (&json!("snapshot"), &json!("delta"))
    );
    assert_eq!(down["data"]["quality"], "DOWN");
    assert_eq!(down["data"]["strikes"], json!([]));
    assert_eq!(back["data"]["quality"], "LIVE");
    assert_eq!(back["data"]["strikes"][0]["strike"], "5990.00");
    engine.shutdown().unwrap();
}

/// SPX, SPY and QQQ, each with where its history comes from.
fn sources_are(engine: &Engine, expected: [Value; 3]) {
    let found = send(engine, &call("market.history_readiness", json!({})));
    for (at, (symbol, source)) in ["SPX", "SPY", "QQQ"].iter().zip(expected).enumerate() {
        let one = &found["instruments"][at];
        assert_eq!(
            (&one["symbol"], &one["source"]),
            (&json!(symbol), &source),
            "{found}"
        );
    }
}

/// Also in the first answer of all, before a page has asked for anything else.
#[test]
fn t_api_123_the_day_is_said_to_be_invented_from_the_first_answer_on() {
    let temp = Temp::new("market-invented");
    let clock = Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)));
    for day in [SAMPLE_DAY, day("@09:29\n00 connected")] {
        let engine = loaded(day, &temp, clock.clone());
        sources_are(&engine, [json!("synthetic"), Value::Null, Value::Null]);
        engine.shutdown().unwrap();
    }
}

fn answers_without_a_feed(engine: &Engine) {
    let ask = |op: &str, request: Value| send(engine, &call(op, request));
    let quote = |symbol: &str| {
        json!({
            "symbol": symbol, "last": null, "change": null, "change_pct": null,
            "quality": "DOWN", "age_ms": null, "implied": null,
        })
    };
    let all = ["SPX", "SPY", "QQQ", "VIX"];
    let found = ask("market.quotes", json!({"symbols": all}));
    assert_eq!(found, json!({"quotes": all.map(quote)}));
    let found = ask("market.expiries", json!({"symbol": "SPX"}));
    assert_eq!(found, json!({"symbol": "SPX", "expiries": []}));
    let found = ask("market.feed_health", json!({}));
    let down = all.map(|symbol| json!({"symbol": symbol, "quality": "DOWN"}));
    assert_eq!(found, json!({"instruments": down}));
    let request = json!({"symbol": "SPX", "expiry": "20270310"});
    let found = ask("market.chain", request);
    let no_chain = json!({
        "symbol": "SPX", "expiry": "20270310", "spot": null, "atm_strike": null,
        "quality": "DOWN", "greeks_age_ms": null, "strikes": [],
    });
    assert_eq!(found, no_chain);
    let topic = engine.subscribe(chain()).unwrap();
    assert_eq!(next(&topic)["data"], no_chain);
    engine.unsubscribe(topic.id).unwrap();
    sources_are(engine, [Value::Null, Value::Null, Value::Null]);
    let found = ask("market.intelligence", json!({"symbol": "SPX"}));
    // Without a run it is the time of the computer that counts, and these tests lie before the
    // first session of the calendar.
    assert_eq!(found["now"], "2025-12-31T18:00:00-06:00");
    let no_session = json!({"unknown": "the calendar knows no session for this moment"});
    assert_eq!(found["expected_move"], no_session);
    assert_eq!(
        (&found["spot"], &found["expiry"]),
        (&Value::Null, &Value::Null)
    );
    let call = "SPXW:SPX:20270310:5990:C";
    for (kind, of) in [("symbol", "SPX"), ("contract_id", call)] {
        let found = ask("market.bars", json!({kind: of, "tf": "2m", "sessions": 1}));
        assert_eq!(found["bars"], json!([]), "{of}");
    }
    let spx = engine.subscribe(quotes_of("SPX")).unwrap();
    let first = parsed(&spx.messages.try_recv().unwrap());
    assert_eq!(
        (&first["kind"], &first["data"]),
        (&json!("snapshot"), &quote("SPX"))
    );
    engine.resync(Some(spx.id)).unwrap();
    assert_eq!(
        parsed(&spx.messages.try_recv().unwrap())["data"],
        quote("SPX")
    );
    engine.unsubscribe(spx.id).unwrap();
    assert!(engine.resync(Some(spx.id)).is_err());
}

/// The day is over and its time goes on, so its feeds fall silent like any other.
#[test]
fn after_the_last_message_the_feeds_fall_silent() {
    let mut driven = Driven::new("over", day(FIRST), NOW);
    let health = |driven: &Driven| driven.answers()[3]["instruments"][0]["quality"].clone();
    for (second, quality) in [(1, "LIVE"), (15, "LIVE"), (16, "STALE"), (61, "DOWN")] {
        driven.play_to(second);
        assert_eq!(driven.run().time.ts_ns(), at(9, 29, second));
        assert_eq!(health(&driven), quality, "{second}");
        // Diagnostics shows how old the last price is by the clock of the day.
        let shown = driven.answers()[0]["quotes"][0]["age_ms"].clone();
        let feeds = driven.market.feeds();
        assert_eq!(feeds[0].instrument, InstrumentId::Spx);
        assert_eq!(feeds[0].age_ms, u64::try_from(second * 1_000).ok());
        assert_eq!(json!(feeds[0].age_ms), shown);
    }
}

/// Who reads such a day would find less in it and hear no error.
#[test]
fn a_day_that_is_played_through_is_played_to_its_last_message() {
    struct Last(Arc<Mutex<TsNs>>);

    impl super::Reader for Last {
        fn plan(&self) -> Arc<Plan> {
            Arc::default()
        }

        fn take(&mut self, market: Arc<MarketSnapshot>, _: Vec<BarClosed>) -> Result<(), RunEnded> {
            *self.0.lock().unwrap() = market.at;
            Ok(())
        }
    }

    let text = format!("{FIRST}\n@15:59\n59 SPX 5991");
    let (prepared, _bars, journal) = prepared("through", day(&text));
    let clock = Arc::clone(&prepared.time) as Arc<dyn Clock>;
    let last = Arc::new(Mutex::new(TsNs(0)));
    let in_force = InForce::shipped();
    let through = play_through(
        (prepared.into_day(), journal, Box::new(Last(last.clone()))),
        Arc::new(Registry::shipped().unwrap()),
        Arc::clone(&clock),
        in_force.clone(),
        SharedSession::new(clock, in_force),
        None,
    );
    assert_eq!(through, Through::Whole);
    let last = *last.lock().unwrap();
    assert!(last.0 >= at(15, 59, 59).0, "{last:?}");
}

/// A day in which the feed falls silent for longer than a minute, comes back and is lost again.
fn with_a_silence() -> &'static str {
    let back = "03 SPX 5991\n03 5990C 4.10x1 4.30x1\n04 SPX 5992\n05 SPX 5993\n06 SPX 5994";
    let again = "00 SPX 5995\n01 SPX 5996\n02 SPX 5997\n03 SPX 5998";
    day(&format!("{FIRST}\n@09:31\n{back}\n@09:33\n{again}"))
}

/// The journal of the run as it is stored: each record, and the hash over every column of it. The
/// run records nothing more.
fn journal(driven: &Driven) -> (Vec<Record>, PayloadHash) {
    let run = driven.run();
    run.records.journal.shutdown().unwrap();
    let dir = DataDir::open(Some(run._folder.path())).unwrap();
    let records = Reader::open(&dir).unwrap().records_after(0).unwrap();
    let rebuilt = dir.path().join("rebuilt");
    fs::create_dir(&rebuilt).unwrap();
    let rebuilt = storage::rebuild::rebuild(&dir, &rebuilt).unwrap();
    let hash = rebuilt.tables.iter().find(|table| table.table == "journal");
    let records = records.into_iter().map(|(_, record)| record).collect();
    (records, hash.unwrap().live.unwrap())
}

/// REQ-UI-046, 33 §1 and §5: play, pause and step move the clock of the run and nothing else. So
/// the same day gives the same journal, byte for byte, and the same answers at its end.
#[test]
fn a_day_that_is_stepped_or_stopped_gives_the_records_of_one_that_is_played_through() {
    const END: i64 = 300;
    type Way = fn(&mut Driven);
    let text = with_a_silence();
    let played = |name: &str, begin: i64, play: Way| {
        let mut driven = Driven::standing(name, text, begin);
        play(&mut driven);
        assert_eq!(driven.run().time.ts_ns(), at(9, 29, END), "{name}");
        (driven.answers(), journal(&driven))
    };
    let expected = played("through", NOW, |driven| {
        driven.market.drive(Drive::Play);
        driven.play_to(END);
    });
    let ways: [(&str, i64, Way); 4] = [
        // Another day on the computer, and the ticks of the thread fall between the seconds.
        ("ticks", 2_524_608_000 * SECOND, |driven| {
            driven.market.drive(Drive::Play);
            for tick in 1..=END * 10 / 7 {
                driven.goes_on(700_000_000 * i64::from(tick * 7 <= END * 10));
            }
            driven.play_to(END);
        }),
        // The moments at which it is stopped have a message, none, or a feed that is about to
        // fall silent.
        ("pauses", NOW, |driven| {
            let mut last = 0;
            for ms in [
                500, 14_999, 15_000, 60_001, 93_000, 94_200, 180_000, 300_000,
            ] {
                driven.market.drive(Drive::Play);
                driven.goes_on((ms - last) * 1_000_000);
                driven.market.drive(Drive::Pause);
                driven.goes_on(77 * SECOND);
                last = ms;
            }
        }),
        ("steps", NOW, |driven| {
            while driven.run().time.ts_ns().0 < at(9, 29, END).0 {
                driven.market.drive(Drive::Step);
                driven.goes_on(5 * SECOND);
            }
        }),
        ("both", NOW, |driven| {
            driven.market.drive(Drive::Play);
            driven.goes_on(200 * 1_000_000);
            driven.market.drive(Drive::Step);
            driven.market.drive(Drive::Step);
            let left = at(9, 29, END).0 - driven.run().time.ts_ns().0;
            driven.market.drive(Drive::Play);
            driven.goes_on(left);
        }),
    ];
    let (answers, (records, hash)) = &expected;
    for (name, begin, play) in ways {
        let (again, (records_again, hash_again)) = played(name, begin, play);
        assert_eq!(again, *answers, "{name}");
        assert_eq!(records_again, *records, "{name}");
        assert_eq!(hash_again, *hash, "{name}");
    }
    // Each has its own moment, on the clock of the day.
    let of_spx = records.iter().filter_map(|record| match &record.event {
        Event::FeedQualityChanged(change) if change.instrument == InstrumentId::Spx => {
            assert_eq!(record.stream, Stream::Market);
            assert_eq!(record.mono_ns.0, record.ts_ns.0 - at(9, 29, 0).0);
            Some((record.ts_ns.0 - at(9, 29, 0).0, change.to))
        }
        _ => None,
    });
    use FeedQuality::{Down, Live, Recovering, Stale, Warming};
    let ms = |ms: i64, to| (ms * 1_000_000, to);
    let expected = [
        ms(0, Warming),
        ms(0, Live),
        ms(16_000, Stale),
        ms(61_000, Down),
        ms(123_000, Recovering),
        ms(126_000, Live),
        ms(142_000, Stale),
        ms(187_000, Down),
        ms(240_000, Recovering),
        ms(243_000, Live),
        ms(259_000, Stale),
    ];
    assert_eq!(of_spx.collect::<Vec<_>>(), expected);
}

/// A step is one moment of the recorded time with all that came in it, over a silence too.
#[test]
fn a_step_goes_to_the_next_moment_that_has_a_message() {
    let mut driven = Driven::standing("step", with_a_silence(), NOW);
    let spx = driven.market.subscribe(quotes_of("SPX")).unwrap();
    assert_eq!(next(&spx)["data"]["last"], "5990.00");
    let mut stands = Vec::new();
    for _ in 0..5 {
        driven.market.drive(Drive::Step);
        let since = driven.run().time.ts_ns().0 - at(9, 31, 0).0;
        stands.push(since / 1_000_000);
    }
    assert_eq!(stands, [3_000, 4_000, 5_000, 6_000, 120_000]);
    let messages = spx.messages.try_iter().map(|message| parsed(&message));
    let shown = messages.map(|message| {
        let data = &message["data"];
        format!("{} {}", data["quality"], data["last"]).replace('"', "")
    });
    // Each price is said, and each state in which a step ends.
    let expected = [
        "RECOVERING 5991.00",
        "RECOVERING 5992.00",
        "RECOVERING 5993.00",
        "LIVE 5994.00",
        "RECOVERING 5995.00",
    ];
    assert_eq!(shown.collect::<Vec<_>>(), expected);
}

/// `topic.quotes` publishes each quote, also when two of them came since the thread looked last.
/// Of a chain it publishes the state in which it is then.
#[test]
fn each_quote_is_published_and_of_a_chain_what_it_has_become() {
    let more = "01 SPX 5991\n01 5990C 4.10x1 4.20x1\n02 VIX 17\n02 5990C 4.20x1 4.40x1\n\
                03 SPX 5992";
    let mut driven = Driven::new("each", day(&format!("{FIRST}\n{more}")), NOW);
    driven.play_to(0);
    let topics = [
        quotes_of("SPX"),
        quotes_of("VIX"),
        Topic::Chain("SPX".to_owned(), "20270310".parse().unwrap()),
    ];
    let open = topics.map(|topic| driven.market.subscribe(topic).unwrap());
    driven.play_to(3);
    let shown = open.map(|it| {
        let messages = it.messages.try_iter().map(|message| parsed(&message));
        messages.collect::<Vec<_>>()
    });
    let values = |messages: &[Value], of: &str| {
        let values = messages.iter().map(|it| it.pointer(of).unwrap().clone());
        values.collect::<Vec<_>>()
    };
    let [spx, vix, chain] = &shown;
    let prices = ["5990.00", "5991.00", "5992.00"];
    assert_eq!(values(spx, "/data/last"), prices);
    assert_eq!(values(spx, "/seq"), [0, 1, 2]);
    let times = [0, 1, 3].map(|second| at(9, 29, second).0);
    assert_eq!(values(spx, "/ts_ns"), times);
    assert_eq!(values(vix, "/data/last"), ["16.00", "17.00"]);
    assert_eq!(values(chain, "/data/strikes/0/call/mid"), ["4.10", "4.30"]);
}

/// `topic.quotes` publishes each quote (19 §5), also one with the price of the one before. For both
/// topics the state of the feed is news by itself, and for a chain the price of its underlying too.
#[test]
fn what_makes_a_delta() {
    let text = format!("{FIRST}\n01 SPX 5990\n02 SPX 5991");
    let mut driven = Driven::new("delta", day(&text), NOW);
    let quotes = driven.market.subscribe(quotes_of("SPX")).unwrap();
    let chain = driven.market.subscribe(chain()).unwrap();
    let mut shown = |second: i64| {
        driven.play_to(second);
        let quotes = quotes.messages.try_iter().map(|message| {
            let quote = parsed(&message)["data"].take();
            assert_eq!(
                quote["age_ms"],
                if second < 15 { 0 } else { (second - 2) * 1_000 }
            );
            format!("{} {}", quote["quality"], quote["last"]).replace('"', "")
        });
        let chains = chain.messages.try_iter().map(|message| {
            let chain = parsed(&message)["data"].take();
            let strikes = chain["strikes"].as_array().unwrap().len();
            format!("{} {} {strikes}", chain["quality"], chain["spot"]).replace('"', "")
        });
        [quotes.collect::<Vec<_>>(), chains.collect::<Vec<_>>()]
    };
    let nothing = || Vec::<String>::new();
    let one = |line: &str| vec![line.to_owned()];
    assert_eq!(shown(0), [one("LIVE 5990.00"), one("LIVE 5990.00 1")]);
    assert_eq!(shown(1), [one("LIVE 5990.00"), nothing()]);
    assert_eq!(shown(2), [one("LIVE 5991.00"), one("LIVE 5991.00 0")]);
    assert_eq!(shown(17), [nothing(), nothing()]);
    assert_eq!(shown(18), [one("STALE 5991.00"), one("STALE 5991.00 0")]);
    assert_eq!(shown(62), [nothing(), nothing()]);
    assert_eq!(shown(63), [one("DOWN 5991.00"), one("DOWN 5991.00 0")]);
}

/// What a page knows of a chart: a snapshot takes the place of everything, and a delta is put over
/// what is there.
#[derive(Debug, Default, PartialEq)]
struct Page {
    /// Each bar with its value on every line, by the moment at which it begins.
    bars: BTreeMap<String, Vec<Value>>,
    rest: BTreeMap<String, Value>,
}

impl Page {
    fn takes(&mut self, message: &Value) {
        let data = message["data"].as_object().unwrap();
        let (lines, rest): (Vec<_>, Vec<_>) = data.iter().partition(|(_, it)| it.is_array());
        if message["kind"] == "snapshot" {
            self.bars.clear();
        }
        for (at, bar) in data["bars"].as_array().unwrap().iter().enumerate() {
            let values = lines.iter().map(|(_, values)| values[at].clone());
            self.bars.insert(bar["start"].to_string(), values.collect());
        }
        self.rest = rest
            .into_iter()
            .map(|(name, it)| (name.clone(), it.clone()))
            .collect();
        // A topic begins with so many.
        while 400 < self.bars.len() {
            self.bars.pop_first();
        }
    }
}

/// `topic.bars` (19 §5). At 16:00 the next session begins, and the bars of the oldest one go. Every
/// line then begins later, so nothing is left of what a page had.
#[test]
fn t_api_149_a_page_that_followed_a_chart_has_what_a_new_page_gets() {
    let mut driven = Driven::new("pages", SAMPLE_DAY, NOW);
    driven.play_to(1);
    let of_instruments = ["SPX", "VIX"].into_iter().flat_map(|of| {
        let frames = ["1m", "2m", "5m", "10m", "15m", "30m", "1h", "1d"];
        frames.map(|time_frame| format!("bars:{of}:{time_frame}"))
    });
    let of_option = ["2m", "5m", "15m"].map(|it| format!("bars:SPXW:SPX:20270310:5990:C:{it}"));
    let topics = of_instruments.chain(of_option);
    let mut pages: Vec<_> = topics
        .map(|topic| {
            let topic: Topic = serde_json::from_value(json!(topic)).unwrap();
            let subscription = driven.market.subscribe(topic.clone()).unwrap();
            let mut page = Page::default();
            page.takes(&next(&subscription));
            (topic, subscription, page)
        })
        .collect();
    let close = 391 * 60;
    let of_the_day = (1_800..close).step_by(1_800);
    let mut snapshots = 0;
    for second in of_the_day.chain((close - 10..=close + 60).step_by(5)) {
        driven.play_to(second);
        for (topic, subscription, page) in &mut pages {
            for message in subscription.messages.try_iter() {
                let message = parsed(&message);
                page.takes(&message);
                // Everything is sent again only when bars are gone.
                let is_whole = message["kind"] == "snapshot";
                assert!(!is_whole || second == close, "{topic} at second {second}");
                snapshots += usize::from(is_whole);
            }
            let new = driven.market.subscribe(topic.clone()).unwrap();
            let mut expected = Page::default();
            expected.takes(&next(&new));
            // The whole difference would be megabytes.
            let is_equal = *page == expected;
            let count = (page.bars.len(), expected.bars.len());
            assert!(is_equal, "{topic} at second {second}: {count:?}");
        }
    }
    assert!(0 < snapshots);
}

/// Nobody has to ask. The thread looks for itself, and so often that nobody sees a price late.
#[test]
fn a_change_is_published_without_a_request() {
    assert_eq!(TICK, Duration::from_millis(100));
    let temp = Temp::new("market-tick");
    let clock = Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)));
    let engine = opened(day(&format!("{FIRST}\n01 SPX 5991")), &temp, clock.clone());
    let spx = engine.subscribe(quotes_of("SPX")).unwrap();
    assert_eq!(next(&spx)["data"]["last"], "5990.00");
    clock.set(TsNs(NOW), MonoNs(5 + SECOND));
    let message = spx.messages.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(parsed(&message)["data"]["last"], "5991.00");
    engine.shutdown().unwrap();
}

/// The bars are in memory too, so the run goes on when nobody writes them any more.
#[test]
fn a_run_without_its_bar_store_shows_the_same() {
    let shown = [false, true].map(|is_lost| {
        let name = if is_lost { "lost" } else { "kept" };
        let mut driven = Driven::new(name, SAMPLE_DAY, NOW);
        if is_lost {
            // The other end is gone at once.
            driven.market.run.as_mut().unwrap().store = Store::new().0;
        }
        driven.play_to(1_930);
        driven.answers()
    });
    assert_eq!(shown[0], shown[1]);
}

/// Nothing comes after the end of the session, whoever asks first (19 §1).
#[test]
fn the_end_of_the_session_ends_the_topics_of_the_market() {
    let text = format!("{FIRST}\n01 SPX 5991");
    let mut driven = Driven::new("session", day(&text), NOW);
    driven.play_to(0);
    let spx = driven.market.subscribe(quotes_of("SPX")).unwrap();
    spx.messages.try_recv().unwrap();
    driven.market.session.end();
    driven.play_to(1);
    assert_eq!(left(&spx), 0);
    let locked = driven.market.subscribe(quotes_of("SPX")).unwrap_err();
    assert_eq!(json!(locked)["reason_code"], "NOT_LOGGED_IN");
    // The next session does not wake the topics of the one before.
    driven.market.session.renew();
    let again = driven.market.subscribe(quotes_of("SPX")).unwrap();
    driven.market.session.end();
    driven.market.session.renew();
    driven.play_to(2);
    assert_eq!(left(&again), 1);
    // Also when there is no day to play.
    driven.market.run = None;
    let without = driven.market.subscribe(quotes_of("SPX")).unwrap();
    driven.market.session.end();
    driven.play_to(3);
    assert_eq!(left(&without), 1);
}

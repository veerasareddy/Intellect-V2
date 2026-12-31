//! The invariants on a real journal, each broken once at its source, without the rest of the
//! engine. No test here starts the thread: it calls each look itself.

mod disk;
use super::disk::{FreeSpace, Measure};
use super::latency::tests::trace;
use super::*;
use crate::config_authority::InForce;
use crate::market_loop;
use crate::notify::Queue as Told;
use crate::trading_core::Observed;
use intellect_core::contract::Holding;
use intellect_core::event::{ProtectionChanged, Stream};
use intellect_core::id::{EventId, SeededIds, TradeId};
use intellect_core::num::{CurrencyCode, Money};
use intellect_core::scope::VenueId;
use intellect_core::signal_types::Stage;
use intellect_core::time::VirtualClock;
use intellect_core::trading_types::{OrderPurpose, StandingExits};
use serde_json::{Value, json, to_value};
use std::fs;
use std::path::Path;
use storage::journal::CHECKPOINT_THRESHOLD;
use storage::paths::DataDir;
use storage::sql_for_tests;

/// 2027-03-10, 10:30 in New York.
const NOW: i64 = 1_804_692_600_000_000_000;

struct Bench {
    dir: DataDir,
    clock: Arc<VirtualClock>,
    session: SharedSession,
    modes: ModeController,
    journal: Arc<JournalWriter>,
    core: ToCore,
    threads: Option<market_loop::Threads>,
    /// Nobody works here, so nothing takes the place of what the checks say.
    _told: Told,
    health: Health,
}

impl Bench {
    /// A disk with room.
    fn new(test: &str) -> Self {
        Self::with(test, Box::new(|_: &Path| Ok(10 << 30)))
    }
    fn with(test: &str, disk: Measure) -> Self {
        let name = format!("intellect-health-{}-{test}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        let dir = DataDir::open(Some(&folder)).unwrap();
        let journal = Arc::new(JournalWriter::start(&dir, CHECKPOINT_THRESHOLD).unwrap());
        let clock = Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)));
        let session = SharedSession::new(clock.clone(), InForce::shipped());
        session.renew();
        let modes = ModeController::start(
            Reader::open(&dir).unwrap(),
            Arc::clone(&journal),
            clock.clone(),
            Box::new(SeededIds::new(1)),
            session.clone(),
            Registry::shipped().unwrap(),
            false,
        );
        let modes = modes.unwrap();
        let registry = Arc::new(Registry::shipped().unwrap());
        let of_market = (Arc::clone(&registry), clock.clone());
        let (market, threads) = market_loop::start(
            None,
            None,
            of_market.0,
            of_market.1,
            InForce::shipped(),
            session.clone(),
        )
        .unwrap();
        let (notify, told) = ToNotify::new();
        let core = ToCore::default();
        let free_space = FreeSpace::start(disk, folder.clone(), modes.clone()).unwrap();
        let health = Health::new(Parts {
            journal: Arc::clone(&journal),
            reader: Reader::open(&dir).unwrap(),
            modes: modes.clone(),
            core: Some(core.clone()),
            in_doubt: Vec::new(),
            market,
            notify,
            session: session.clone(),
            clock: clock.clone(),
            time: clock.clone(),
            is_played: false,
            registry,
            data: folder,
            lock: LockLook::of(&dir),
            free_space,
        });
        Self {
            dir,
            clock,
            session,
            modes,
            journal,
            core,
            threads: Some(threads),
            _told: told,
            health,
        }
    }

    fn pass(&self, time: i64) {
        let (ts, mono) = (self.clock.ts_ns(), self.clock.mono_ns());
        self.clock.set(TsNs(ts.0 + time), MonoNs(mono.0 + time));
    }

    fn looks(&mut self) -> Vec<Value> {
        self.health.look();
        let found = to_value(self.health.invariants()).unwrap();
        found["invariants"].as_array().unwrap().clone()
    }

    /// The level of this one after a new look.
    fn level(&mut self, of: &Invariant) -> Value {
        let found = self.looks();
        let mut own = found.iter().filter(|it| it["invariant"] == of.name);
        let level = own.next().unwrap()["reading"]["level"].clone();
        assert_eq!(own.next(), None, "{}", of.name);
        level
    }

    /// The states that the inbox was told of last.
    fn told(&self) -> Vec<String> {
        let told = self.health.parts.notify.last_checked();
        let told = told.into_iter().flatten();
        told.map(|raise| raise.state.unwrap()).collect()
    }

    /// Whether the only cause of the halt is gone, as the top bar shows it.
    fn halt_is_healthy(&self) -> Value {
        let halt = to_value(self.modes.safety()).unwrap()["halt"].clone();
        let conditions = halt["conditions"].as_array().unwrap();
        assert_eq!(conditions.len(), 1, "{halt}");
        conditions[0]["healthy"].clone()
    }

    fn plants(&self, sql: &str) {
        sql_for_tests::hold(&self.dir).unwrap().write(sql).unwrap();
    }

    fn says(&self, late_fills: u64, over: Option<i128>) {
        self.says_all(late_fills, over, Duration::ZERO);
    }

    fn says_all(&self, late_fills: u64, over: Option<i128>, without_cover: Duration) {
        self.core.says(Observed {
            at: self.clock.mono_ns(),
            late_fills,
            over_capital: over.map(|micros| Money::from_micros(micros, CurrencyCode::Usd)),
            without_cover,
        });
    }

    fn commits(&self, n: u64, event: Event) {
        let event_id = EventId::draw(&mut SeededIds::new(100 + n), self.clock.ts_ns()).unwrap();
        let record = Record {
            event_id,
            stream: Stream::System,
            ts_ns: self.clock.ts_ns(),
            mono_ns: self.clock.mono_ns(),
            causation_id: None,
            correlation_id: None,
            idempotency_key: IdempotencyKey::of(event_id.as_bytes()),
            event,
        };
        let seqs = self.journal.hand_over(vec![record]).unwrap();
        self.journal.wait_durable(seqs.end - 1).unwrap();
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        self.health.parts.market.end();
        if let Some(threads) = self.threads.take() {
            let _ = threads.wait();
        }
        self.modes.close();
        let _ = self.journal.shutdown();
        let _ = fs::remove_dir_all(self.dir.path());
    }
}

const UNBALANCED: &str = "INSERT INTO ledger_entries \
    (entry_id, event_id, book, venue, environment, account, ts_ns, kind) \
    VALUES ('e', 'e', 'b', 'sim', 'paper', 'a', 0, 'DEPOSIT'); \
    INSERT INTO ledger_lines VALUES ('e', 1, 'CASH', 5, 0)";

const BOOKED_TWICE: &str = "INSERT INTO ledger_entries \
    (entry_id, event_id, book, venue, environment, account, ts_ns, kind, trade_id, exec_key) \
    VALUES ('e', 'e', 'b', 'sim', 'paper', 'a', 0, 'FILL', 't', 'x'), \
           ('f', 'f', 'b', 'sim', 'paper', 'a', 0, 'FILL', 't', 'x')";

#[test]
fn an_engine_with_nothing_wrong_breaks_nothing_and_calls_nothing_healthy_that_it_cannot_measure() {
    let mut bench = Bench::new("healthy");
    bench.says(0, Some(0));
    let found = bench.looks();
    assert_eq!(found.len(), 21);
    let not_on_target = found
        .iter()
        .filter(|it| it["reading"]["level"] != "ON_TARGET");
    let not_on_target = not_on_target.map(|it| {
        let level = it["reading"]["level"].as_str().unwrap();
        (it["invariant"].as_str().unwrap(), level)
    });
    assert_eq!(
        not_on_target.collect::<Vec<_>>(),
        [
            // No feed is linked, so nothing has a fresh price.
            ("feed_stale_instruments", "CRITICAL"),
            ("fill_to_protection_p999", "NOT_MEASURED"),
            ("signal_to_handoff_p999", "NOT_MEASURED"),
            ("journal_commit_p999_ms", "NOT_MEASURED"),
            ("clock_drift_ms", "NOT_MEASURED"),
        ]
    );
    assert_eq!(bench.told(), [""; 0]);
    assert_eq!(bench.modes.halt_causes(), []);
}

#[test]
fn req_a_022_books_that_do_not_balance_halt_the_platform() {
    let mut bench = Bench::new("unbalanced");
    bench.plants(UNBALANCED);
    assert_eq!(bench.level(&invariants::UNBALANCED), "CRITICAL");
    let halted = [HaltCause::LedgerUnbalancedEntries];
    assert_eq!(bench.modes.halt_causes(), halted);
    // The halt tells it, and no second alert.
    assert!(!bench.told().iter().any(|it| it.contains("ledger")));
}

#[test]
fn req_a_022_each_halt_of_somebody_else_is_shown() {
    let mut bench = Bench::new("halted");
    for (of, cause) in [
        (&JOURNAL, HaltCause::JournalAppendFailures),
        (&DATABASE, HaltCause::DatabaseIntegrity),
    ] {
        assert_eq!(bench.level(of), "ON_TARGET");
        bench.modes.halt(cause);
        assert_eq!(bench.level(of), "CRITICAL");
    }
}

/// 20: the collector of a halt that fails is a halt itself.
#[test]
fn req_a_022_books_that_cannot_be_read_halt_and_are_never_called_healthy() {
    let mut bench = Bench::new("not-read");
    bench.says(0, Some(0));
    bench.plants("ALTER TABLE ledger_lines RENAME TO gone");
    let found = bench.looks();
    let failed = found
        .iter()
        .filter(|it| it["reading"]["level"] == "NOT_MEASURED");
    let failed: Vec<_> = failed.map(|it| it["invariant"].clone()).collect();
    assert!(failed.contains(&json!("ledger_unbalanced_entries")));
    assert!(failed.contains(&json!("fill_booked_twice")));
    let halted = [HaltCause::LedgerUnbalancedEntries];
    assert_eq!(bench.modes.halt_causes(), halted);
    assert!(bench.told().contains(&"fill_booked_twice".to_owned()));
    // It is read again although no record has come since that of the halt.
    let seqs = bench.journal.hand_over(Vec::new()).unwrap();
    bench.journal.wait_durable(seqs.end - 1).unwrap();
    bench.looks();
    assert_eq!(bench.halt_is_healthy(), json!(false));
    bench.plants("ALTER TABLE gone RENAME TO ledger_lines");
    assert_eq!(bench.level(&invariants::UNBALANCED), "ON_TARGET");
    // The owner can resume now. Nothing else ends the halt.
    assert_eq!(bench.halt_is_healthy(), json!(true));
    assert_eq!(bench.modes.halt_causes(), halted);
}

/// A check that passes takes back only that it could not be done.
#[test]
fn req_a_022_books_that_somebody_has_found_wrong_stay_so_after_a_read_that_passes() {
    let cause = HaltCause::LedgerUnbalancedEntries;
    for is_before in [true, false] {
        let mut bench = Bench::new(&format!("found-{is_before}"));
        // The trading core has refused an entry that does not balance, so no table has it.
        if is_before {
            bench.modes.halt(cause);
        }
        bench.plants("ALTER TABLE ledger_lines RENAME TO gone");
        bench.looks();
        if !is_before {
            bench.modes.halt(cause);
        }
        bench.plants("ALTER TABLE gone RENAME TO ledger_lines");
        assert_eq!(bench.level(&invariants::UNBALANCED), "ON_TARGET");
        assert_eq!(bench.halt_is_healthy(), json!(false), "{is_before}");
    }
    // And so does what the tables themselves say after a read that failed.
    let mut bench = Bench::new("found-by-itself");
    bench.plants("ALTER TABLE ledger_lines RENAME TO gone");
    bench.looks();
    bench.plants("ALTER TABLE gone RENAME TO ledger_lines");
    bench.plants(UNBALANCED);
    assert_eq!(bench.level(&invariants::UNBALANCED), "CRITICAL");
    assert_eq!(bench.halt_is_healthy(), json!(false));
}

#[test]
fn req_a_022_a_fill_that_is_booked_twice_is_told_and_halts_nothing() {
    let mut bench = Bench::new("booked-twice");
    bench.plants(BOOKED_TWICE);
    bench.says(0, Some(0));
    assert_eq!(bench.level(&invariants::BOOKED_TWICE), "CRITICAL");
    assert_eq!(bench.told(), ["fill_booked_twice"]);
    assert_eq!(bench.modes.halt_causes(), []);
}

#[test]
fn req_a_022_what_the_core_observes_is_shown_and_a_core_that_has_ended_is_a_fault() {
    let mut bench = Bench::new("core");
    // Before its first word nobody knows anything, and nothing is wrong.
    assert_eq!(bench.level(&OVER_CAPITAL), "NOT_MEASURED");
    assert_eq!(bench.told(), [""; 0]);
    bench.says(1, Some(0));
    assert_eq!(bench.level(&LATE_FILLS), "WARNING");
    assert_eq!(bench.level(&OVER_CAPITAL), "ON_TARGET");
    bench.says(3, Some(1));
    assert_eq!(bench.level(&LATE_FILLS), "CRITICAL");
    assert_eq!(bench.level(&OVER_CAPITAL), "CRITICAL");
    assert_eq!(bench.told(), ["risk_committed_over_capital"]);
    // Nobody can say how much is at risk.
    bench.says(0, None);
    assert_eq!(bench.level(&OVER_CAPITAL), "NOT_MEASURED");
    bench.pass(CALM);
    bench.says(0, Some(0));
    bench.looks();
    assert_eq!(bench.told(), [""; 0]);
    bench.core.is_gone();
    assert_eq!(bench.level(&OVER_CAPITAL), "NOT_MEASURED");
    assert_eq!(bench.told(), ["risk_committed_over_capital"]);
}

/// 20: a core that hangs has not ended, and its last word may not go on as if it were of now.
#[test]
fn req_a_022_a_core_that_is_silent_is_a_fault_and_never_healthy() {
    let mut bench = Bench::new("silent");
    let of_the_core = [&LATE_FILLS, &OVER_CAPITAL];
    bench.says(0, Some(0));
    bench.looks();
    bench.pass(SILENCE - 1);
    assert!(of_the_core.iter().all(|of| bench.level(of) == "ON_TARGET"));
    bench.pass(1);
    assert!(
        of_the_core
            .iter()
            .all(|of| bench.level(of) == "NOT_MEASURED")
    );
    assert_eq!(bench.told(), ["risk_committed_over_capital"]);
    // The time has jumped, and the core has not had its turn yet.
    bench.says(0, Some(0));
    bench.pass(3_600 * SECOND);
    assert_eq!(bench.level(&LATE_FILLS), "ON_TARGET");
    assert_eq!(bench.level(&LATE_FILLS), "NOT_MEASURED");
    bench.says(0, Some(0));
    assert_eq!(bench.level(&LATE_FILLS), "ON_TARGET");
}

#[test]
fn req_a_022_without_a_core_its_rows_have_no_value_and_are_no_fault() {
    let mut bench = Bench::new("no-core");
    bench.health.parts.core = None;
    assert_eq!(bench.looks().len(), 21);
    for of in [&LATE_FILLS, &OVER_CAPITAL, &WITHOUT_COVER] {
        assert_eq!(bench.level(of), "NOT_MEASURED");
    }
    assert_eq!(bench.told(), [""; 0]);
}

/// The limit is passed and not only reached. The owner hears of it from the net itself (13 §6).
#[test]
fn req_a_022_a_position_without_cover_is_a_warning_at_once_and_critical_above_two_seconds() {
    let mut bench = Bench::new("without-cover");
    let limit = Duration::from_secs(2);
    let nanosecond = Duration::from_nanos(1);
    for (time, level) in [
        (Duration::ZERO, "ON_TARGET"),
        (nanosecond, "WARNING"),
        (limit, "WARNING"),
        (limit + nanosecond, "CRITICAL"),
    ] {
        bench.says_all(0, Some(0), time);
        assert_eq!(bench.level(&WITHOUT_COVER), level, "{time:?}");
    }
    assert_eq!(bench.told(), [""; 0]);
}

/// Of two breaches that are as bad the newer one is told, and a milder one never takes its place.
#[test]
fn the_owner_reads_what_is_wrong_now_and_the_worst_of_it() {
    let mut bench = Bench::new("newest");
    let text = |bench: &Bench| {
        let told = bench.health.parts.notify.last_checked().unwrap();
        let [raise] = &told[..] else {
            panic!("{told:?}");
        };
        (raise.weight, raise.text.clone())
    };
    bench.says(0, None);
    bench.looks();
    assert!(text(&bench).1.contains("could not be done"));
    bench.says(0, Some(5));
    bench.looks();
    assert!(!text(&bench).1.contains("could not be done"));

    let mut bench = Bench::new("worst");
    for (value, weight) in [(12_000, 1), (30_000, 2), (12_000, 2)] {
        bench.health.found = vec![COMMIT.found(value)];
        bench.health.hold();
        bench.health.tell();
        assert_eq!(text(&bench).0, weight, "{value}");
    }
}

/// On the clock of a played session nothing takes any time, so its orders say nothing.
#[test]
fn a_played_session_measures_no_latency() {
    let mut bench = Bench::new("played");
    bench.health.parts.is_played = true;
    let way = [
        (Stage::JournalCommitted, 27_000_000),
        (Stage::SocketWritten, 36_000_000),
    ];
    bench.core.leaves(trace(OrderPurpose::Entry, &way));
    assert_eq!(bench.level(&COMMIT), "NOT_MEASURED");
    let shown = to_value(bench.health.latency()).unwrap();
    assert_eq!(shown, json!({"stages": []}));
}

#[test]
fn req_a_022_a_feed_without_fresh_prices_counts_whether_it_is_stale_or_down() {
    let mut bench = Bench::new("feeds");
    for (quality, level, is_ready) in [
        (FeedQuality::Live, Level::OnTarget, true),
        (FeedQuality::Warming, Level::OnTarget, false),
        (FeedQuality::Recovering, Level::OnTarget, false),
        (FeedQuality::Stale, Level::Warning, false),
        (FeedQuality::Down, Level::Warning, false),
    ] {
        bench.health.feeds = Some(vec![FeedNow {
            instrument: InstrumentId::Spy,
            quality,
            age_ms: Some(1_250),
        }]);
        let found = bench.health.measure();
        let stale = found.iter().find(|it| it.of.name == STALE_FEEDS.name);
        assert_eq!(stale.unwrap().level, level, "{quality}");
        let shown = to_value(bench.health.summary()).unwrap();
        let spy = &shown["readiness"][2];
        assert_eq!(spy["missing"].is_null(), is_ready, "{spy}");
        let age = json!([{"instrument": "SPY", "age_ms": 1_250}]);
        assert_eq!(shown["feeds"], age);
    }
}

#[test]
fn req_a_022_market_data_that_does_not_answer_is_a_fault() {
    let mut bench = Bench::new("market");
    assert_eq!(bench.level(&STALE_FEEDS), "CRITICAL");
    bench.health.parts.market.end();
    bench.threads.take().unwrap().wait().unwrap();
    assert_eq!(bench.level(&STALE_FEEDS), "NOT_MEASURED");
    let readiness = to_value(bench.health.summary()).unwrap()["readiness"].clone();
    for feed in &readiness.as_array().unwrap()[1..] {
        assert_eq!(feed["missing"]["reason_code"], "FEED_STALE", "{feed}");
    }
}

#[test]
fn req_a_022_critical_alerts_that_are_not_stored_are_counted() {
    let mut bench = Bench::new("backlog");
    for (backlog, level) in [(9, "ON_TARGET"), (10, "WARNING"), (50, "CRITICAL")] {
        bench.health.parts.notify.has_backlog(backlog);
        assert_eq!(bench.level(&BACKLOG), level);
    }
    // Nobody makes them any more, so the last count says nothing.
    bench.health.parts.notify.has_backlog(0);
    bench.health.parts.notify.has_died();
    assert_eq!(bench.level(&BACKLOG), "NOT_MEASURED");
}

fn allocation() -> AllocationId {
    let trade_id = TradeId::draw(&mut SeededIds::new(9), TsNs(NOW)).unwrap();
    AllocationId {
        exposure: ExposureKey {
            account: "sim:paper:SIM1".parse().unwrap(),
            holding: Holding::Contract("SPY:SPY:20270310:590:C".parse().unwrap()),
        },
        trade_id,
    }
}

fn protection(state: ProtectionState) -> Event {
    Event::ProtectionChanged(ProtectionChanged {
        allocation: allocation(),
        state,
        required_qty: 0,
        working_qty: 0,
        executable_sell_qty: 0,
        desired: None,
        exits: StandingExits::default(),
        adjustments: Vec::new(),
        overlap: None,
    })
}

#[test]
fn req_a_022_a_long_pause_in_the_protection_counts_while_it_lasts_and_an_hour_after() {
    let mut pauses = Pauses::default();
    let bench = Bench::new("pause");
    let mut at = |seconds: i64, state| {
        let record = Record {
            event_id: EventId::draw(&mut SeededIds::new(3), TsNs(NOW)).unwrap(),
            stream: Stream::System,
            ts_ns: TsNs(NOW + seconds * SECOND),
            mono_ns: MonoNs(0),
            causation_id: None,
            correlation_id: None,
            idempotency_key: IdempotencyKey::of(b"a"),
            event: protection(state),
        };
        pauses.follow(1, &record);
        [0, 3, 3_602, 3_603].map(|after| {
            let mut then = Pauses {
                read: 0,
                open: pauses.open.clone(),
                over: pauses.over.clone(),
            };
            then.longest(TsNs(NOW + (seconds + after) * SECOND)) / SECOND
        })
    };
    assert_eq!(at(0, ProtectionState::Covered), [0; 4]);
    assert_eq!(at(1, ProtectionState::Replacing), [0, 3, 3_602, 3_603]);
    // A second record of the same state does not begin it again.
    assert_eq!(at(2, ProtectionState::Replacing), [1, 4, 3_603, 3_604]);
    assert_eq!(at(3, ProtectionState::Placing), [2, 2, 0, 0]);
    drop(bench);
}

#[test]
fn req_a_022_a_pause_is_read_from_the_records() {
    let mut bench = Bench::new("replacing");
    assert_eq!(bench.level(&REPLACE_GAP), "ON_TARGET");
    // The table of the allocations has no such trade, so the record itself is planted.
    let record = Record {
        event_id: EventId::draw(&mut SeededIds::new(3), TsNs(NOW)).unwrap(),
        stream: Stream::System,
        ts_ns: TsNs(NOW),
        mono_ns: MonoNs(0),
        causation_id: None,
        correlation_id: None,
        idempotency_key: IdempotencyKey::of(b"a"),
        event: protection(ProtectionState::Replacing),
    };
    bench.health.pauses.follow(0, &record);
    bench.pass(SECOND);
    assert_eq!(bench.level(&REPLACE_GAP), "WARNING");
    bench.pass(SECOND);
    assert_eq!(bench.level(&REPLACE_GAP), "CRITICAL");
}

#[test]
fn req_a_022_slow_orders_and_slow_commits_are_told() {
    let mut bench = Bench::new("slow");
    bench.says(0, Some(0));
    let milli = |millis: i64| millis * 1_000_000;
    let entry = [
        (Stage::OrderBuilt, milli(1)),
        (Stage::JournalCommitted, milli(27)),
        (Stage::SocketWritten, milli(36)),
    ];
    let protects = [
        (Stage::FirstFill, milli(1)),
        (Stage::ProtectWritten, milli(22)),
    ];
    for way in [&entry[..], &protects] {
        bench.core.leaves(trace(OrderPurpose::Entry, way));
    }
    assert_eq!(bench.level(&SIGNAL_TO_HANDOFF), "CRITICAL");
    assert_eq!(bench.level(&COMMIT), "CRITICAL");
    assert_eq!(bench.level(&FILL_TO_PROTECTION), "WARNING");
    let mut told = bench.told();
    told.sort_unstable();
    let expected = [
        "fill_to_protection_p999",
        "journal_commit_p999_ms",
        "signal_to_handoff_p999",
    ];
    assert_eq!(told, expected);
    let shown = to_value(bench.health.latency()).unwrap();
    assert_eq!(shown["stages"].as_array().unwrap().len(), 5);
    assert_eq!(shown["stages"][2]["venue"], json!(VenueId::Sim.to_string()));
}

/// The exit criterion of M1-56: a value that flickers does not flood the inbox.
#[test]
fn a_value_that_flickers_is_one_state_until_it_has_been_calm_for_a_minute() {
    let mut bench = Bench::new("flickers");
    let one = ["risk_committed_over_capital"];
    for n in 0..200 {
        bench.says(0, Some(n % 2));
        bench.looks();
        let level = bench.level(&OVER_CAPITAL);
        assert_eq!(level, if n % 2 == 0 { "ON_TARGET" } else { "CRITICAL" });
        assert_eq!(bench.told().len(), usize::from(n > 0), "{n}");
        bench.pass(SECOND);
    }
    // The last breach was seen a second ago.
    bench.pass(CALM - 2 * SECOND);
    bench.says(0, Some(0));
    bench.looks();
    assert_eq!(bench.told(), one);
    bench.pass(SECOND);
    bench.says(0, Some(0));
    bench.looks();
    assert_eq!(bench.told(), [""; 0]);
}

#[test]
fn doctor_runs_once_for_a_key_and_its_alerts_end_with_the_next_run_that_passes() {
    let mut bench = Bench::new("doctor");
    let key = |n: u8| IdempotencyKey::of(&[n]);
    assert!(bench.health.report().is_none());
    assert!(bench.health.may_run(key(1)));
    // One is at work.
    assert!(!bench.health.may_run(key(2)));
    bench.health.doctor_has_found(Err(StoreError::Locked));
    bench.looks();
    let states = ["clock_drift", "secret_store", "power", "engine"];
    assert_eq!(bench.told(), states);
    assert!(!bench.health.may_run(key(1)), "it was answered");
    assert!(bench.health.may_run(key(3)));
    bench.health.doctor_has_found(Ok(()));
    bench.looks();
    assert!(!bench.told().contains(&"secret_store".to_owned()));
    let report = to_value(bench.health.report()).unwrap();
    assert_eq!(report["checks"][2]["result"], "PASS");
}

/// The messages that wait, each its kind and its data.
fn messages(of: &Subscription) -> Vec<(String, Value)> {
    let waiting = of.messages.try_iter();
    let read = waiting.map(|text| {
        let message: Value = serde_json::from_str(&text).unwrap();
        let kind = message["kind"].as_str().unwrap().to_owned();
        (kind, message["data"].clone())
    });
    read.collect()
}

#[test]
fn the_topics_say_what_has_changed_and_end_with_the_session() {
    let mut bench = Bench::new("topics");
    bench.says(0, Some(0));
    bench.looks();
    let summary = bench.health.subscribe(&Topic::Health).unwrap();
    let latency = bench.health.subscribe(&Topic::Latency).unwrap();
    let [(kind, first)] = &messages(&summary)[..] else {
        panic!("no snapshot")
    };
    assert_eq!(kind, "snapshot");
    assert_eq!(first["readiness"][0]["item"], "ENGINE");
    assert_eq!(first["doctor"], Value::Null);
    let nothing = json!({"stages": []});
    assert_eq!(
        messages(&latency),
        [("snapshot".to_owned(), nothing.clone())]
    );
    bench.looks();
    messages(&summary);
    // Nothing has changed since, so nothing is said.
    bench.looks();
    assert_eq!(messages(&summary), []);
    bench.says(1, Some(0));
    bench.looks();
    assert_eq!(messages(&summary).len(), 1);
    assert_eq!(messages(&latency), []);
    bench.pass(TELLS_LATENCY);
    bench.says(1, Some(0));
    bench.looks();
    assert_eq!(messages(&latency), [("delta".to_owned(), nothing)]);
    bench.session.end();
    bench.says(2, Some(0));
    bench.looks();
    assert_eq!(messages(&summary), []);
    assert!(summary.messages.try_recv().is_err());
    bench.health.subscribe(&Topic::Health).unwrap_err();
}

#[test]
fn a_record_of_something_else_changes_no_pause() {
    let mut bench = Bench::new("records");
    let event = Event::FeedQualityChanged(intellect_core::market_types::FeedQualityChanged {
        instrument: InstrumentId::Spy,
        provider: intellect_core::market_types::Provider::Synthetic,
        from: None,
        to: FeedQuality::Live,
    });
    bench.commits(1, event);
    assert_eq!(bench.level(&REPLACE_GAP), "ON_TARGET");
    assert_eq!(bench.health.pauses.read, bench.journal.durable_seq());
}
/// 21 §3 (ADR-0056): the look finds the lock file gone. From then on no entry is taken until the next
/// start, also when a file is put back, and CRITICAL `engine.instance_lock_lost` says so.
#[test]
fn t_rel_016_a_lock_file_that_is_taken_away_blocks_entries_and_is_told() {
    let mut bench = Bench::new("lock-lost");
    bench.modes.ready();
    bench.looks();
    assert!(!bench.told().contains(&"instance_lock_lost".to_owned()));
    assert_eq!(bench.modes.permits(Action::ManualEntry), Ok(()));
    fs::remove_file(bench.dir.instance_lock()).unwrap();
    for _ in 0..2 {
        bench.looks();
        let refused = bench.modes.permits(Action::ManualEntry).unwrap_err();
        assert_eq!(refused.code, ReasonCode::InstanceLockLost);
        assert_eq!(bench.modes.permits(Action::RiskReducingExit), Ok(()));
        let told = bench.health.parts.notify.last_checked().unwrap();
        let lost = told
            .iter()
            .find(|it| it.state.as_deref() == Some("instance_lock_lost"));
        assert_eq!(lost.unwrap().key.name, "engine.instance_lock.lost.v1");
        fs::write(bench.dir.instance_lock(), "").unwrap();
    }
}
/// 17 §3: a quote that blocks a contract at stake has no alert of its own, so `safety.degraded`
/// names it, with the contract as its scope. It ends with the block.
#[test]
fn a_quote_that_blocks_a_contract_at_stake_is_told_as_degraded() {
    let mut bench = Bench::new("quote-told");
    let exposure = ExposureKey {
        account: "sim:paper:SIM1".parse().unwrap(),
        holding: Holding::Contract("SPXW:SPX:20270310:5900:C".parse().unwrap()),
    };
    let evidence = [
        (
            "contract",
            EvidenceValue::Text("SPXW:SPX:20270310:5900:C".to_owned()),
        ),
        ("state", EvidenceValue::Text("STALE_QUOTE".to_owned())),
        (
            "cause",
            EvidenceValue::Text("its bid is too old".to_owned()),
        ),
    ];
    let reason = Reason::new(ReasonCode::QuoteNotQualified, evidence);
    bench.modes.unqualified(vec![(exposure.clone(), reason)]);
    bench.looks();
    let told = bench.health.parts.notify.last_checked().unwrap();
    let quote = told
        .iter()
        .find(|it| it.state.as_deref() == Some("quote_not_qualified"));
    let quote = quote.unwrap();
    assert_eq!(quote.key.name, "safety.degraded.v1");
    assert_eq!(
        quote.scope,
        intellect_core::trading_types::AlertScope::Exposure(exposure)
    );
    assert!(quote.text.contains("its bid is too old"), "{}", quote.text);
    bench.modes.unqualified(Vec::new());
    bench.pass(CALM);
    bench.looks();
    assert!(!bench.told().contains(&"quote_not_qualified".to_owned()));
}

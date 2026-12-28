//! The inbox on a real journal, without the rest of the engine. No test here starts the thread: it
//! calls each look itself.

mod losses;

use super::*;
use crate::config_authority::InForce;
use intellect_core::contract::{AllocationId, ExposureKey};
use intellect_core::enums::{Environment, FeedQuality};
use intellect_core::event::{Stream, VenueStateChanged};
use intellect_core::id::{CommandId, IdempotencyKey, SeededIds, TradeId};
use intellect_core::market_types::{FeedQualityChanged, Provider};
use intellect_core::num::Qty;
use intellect_core::scope::VenueId;
use intellect_core::time::{MonoNs, VirtualClock};
use intellect_core::trading_types::{HaltCause, PositionAtStop, StopProtection, VenueState};
use serde_json::{Value, from_value, json, to_value};
use std::fs;
use storage::journal::CHECKPOINT_THRESHOLD;
use storage::paths::DataDir;
use storage::sql_for_tests;
use trading::account::{NotClosed, OpenExit};
use trading::alert_policy::{Checked, of_a_check};

/// 2027-03-10, 10:30 in New York.
const NOW: i64 = 1_804_692_600_000_000_000;
const MINUTE: i64 = 60 * SECOND;
const DAY: i64 = 24 * 60 * MINUTE;

/// A fresh folder, removed at the end of the test.
struct Temp(DataDir);

impl Temp {
    fn new(test: &str) -> Self {
        let name = format!("intellect-notify-{}-{test}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        Self(DataDir::open(Some(&dir)).unwrap())
    }

    /// The files as they are now: what a computer has that loses its power at this moment.
    fn killed(&self, test: &str) -> Self {
        let copy = Self::new(test);
        for name in ["intellect.db", "intellect.db-wal"] {
            fs::copy(self.0.path().join(name), copy.0.path().join(name)).unwrap();
        }
        copy
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.path());
    }
}

/// One run. What the others write goes through `ids`, and Notify has its own.
struct Run {
    journal: Arc<JournalWriter>,
    clock: Arc<VirtualClock>,
    session: SharedSession,
    modes: ModeController,
    ids: SeededIds,
    to_notify: ToNotify,
    notify: Notify,
}

impl Run {
    fn start(temp: &Temp, now: i64) -> Self {
        let journal = Arc::new(JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap());
        let found = journal.durable_seq();
        let clock = Arc::new(VirtualClock::new(TsNs(now), MonoNs(5)));
        let session = SharedSession::new(clock.clone(), InForce::shipped());
        session.renew();
        let registry = Arc::new(Registry::shipped().unwrap());
        let modes = ModeController::start(
            Reader::open(&temp.0).unwrap(),
            Arc::clone(&journal),
            clock.clone(),
            Box::new(SeededIds::new(10_000 + found)),
            session.clone(),
            Registry::shipped().unwrap(),
            false,
        );
        let modes = modes.unwrap();
        let parts = Parts {
            inbox: Inbox::of_owner(&temp.0, &journal, found).unwrap(),
            journal: Arc::clone(&journal),
            facts: Reader::open(&temp.0).unwrap(),
            clock: clock.clone(),
            ids: Box::new(SeededIds::new(20_000 + found)),
            registry,
            modes: modes.clone(),
            session: session.clone(),
        };
        modes.start_has_finished();
        let (to_notify, _) = ToNotify::new();
        let notify = Notify::new(parts).unwrap().begin(None, &to_notify);
        let ids = SeededIds::new(30_000 + found);
        Self {
            journal,
            clock,
            session,
            modes,
            ids,
            to_notify,
            notify,
        }
    }

    fn stop(self) {
        self.modes.close();
        self.journal.shutdown().unwrap();
    }

    fn made(&mut self, event: Event) -> Record {
        let (ts_ns, mono_ns) = (self.clock.ts_ns(), MonoNs(5));
        let event_id = EventId::draw(&mut self.ids, ts_ns).unwrap();
        Record {
            event_id,
            stream: Stream::System,
            ts_ns,
            mono_ns,
            causation_id: None,
            correlation_id: None,
            idempotency_key: IdempotencyKey::of(event_id.as_bytes()),
            event,
        }
    }

    /// The record is durable when this returns.
    fn commits(&mut self, event: Event) -> Record {
        let record = self.made(event);
        let seqs = self.journal.hand_over(vec![record.clone()]).unwrap();
        self.journal.wait_durable(seqs.end - 1).unwrap();
        record
    }

    /// The same, and Notify sees it. What it writes is durable too.
    fn says(&mut self, event: Event) {
        self.commits(event);
        self.looks();
    }

    fn looks(&mut self) {
        self.notify.look();
        self.is_durable();
    }

    fn is_durable(&self) {
        let seqs = self.journal.hand_over(Vec::new()).unwrap();
        self.journal.wait_durable(seqs.end - 1).unwrap();
    }

    fn pass(&self, time: i64) {
        self.clock.set(TsNs(self.clock.ts_ns().0 + time), MonoNs(5));
    }

    /// The first page, as the contract writes it.
    fn page(&self) -> Vec<Value> {
        self.page_before(Value::Null)
    }

    fn page_before(&self, before: Value) -> Vec<Value> {
        let asked = from_value(json!({ "before": before })).unwrap();
        let page = to_value(self.notify.page(&asked).unwrap()).unwrap();
        page["alerts"].as_array().unwrap().clone()
    }

    /// Those of this key, the newest first.
    fn of(&self, key: &str) -> Vec<Value> {
        let page = self.page().into_iter();
        page.filter(|alert| alert["key"] == key).collect()
    }

    /// As the core does.
    fn names(&mut self, states: Vec<Raise>) {
        self.notify.named(states, is_named);
    }

    fn waiting(&self) -> u32 {
        self.to_notify.waiting().unwrap()
    }

    fn acknowledges(&mut self, n: u8, alert: &Value) -> Result<Accepted, EngineError> {
        let mut id = *TradeId::draw(&mut SeededIds::new(77), TsNs(NOW))
            .unwrap()
            .as_bytes();
        id[15] = n;
        self.notify.acknowledges(CommandEnvelope {
            command_id: CommandId::from_bytes(id).unwrap(),
            idempotency_key: IdempotencyKey::of(&[n]),
            body: from_value(json!({ "alert_id": alert["alert_id"] })).unwrap(),
        })
    }

    fn records(&self) -> Vec<Event> {
        let records = self.notify.facts.records_after(0).unwrap();
        records
            .into_iter()
            .map(|(_, record)| record.event)
            .collect()
    }
}

const LOST: &str = "broker.disconnected.v1";
const EXIT: &str = "position.exit_not_closed.v1";

const fn venue(state: VenueState) -> Event {
    Event::VenueStateChanged(VenueStateChanged {
        venue: VenueId::Ibkr,
        state,
    })
}

const fn lost() -> Event {
    venue(VenueState::Disconnected {
        sign_in_refused: false,
    })
}

const fn prices(to: FeedQuality) -> Event {
    Event::FeedQualityChanged(FeedQualityChanged {
        instrument: InstrumentId::Spy,
        provider: Provider::Ibkr,
        from: None,
        to,
    })
}

const fn dry_run(on: bool) -> Event {
    Event::ModeChanged(ModeChanged::DryRun {
        environment: Environment::Paper,
        on,
    })
}

fn exposure() -> ExposureKey {
    let contract = "SPY:SPY:20270310:590:C".parse().unwrap();
    ExposureKey {
        account: "ibkr:paper:DU1234567".parse().unwrap(),
        holding: intellect_core::contract::Holding::Contract(contract),
    }
}

/// What the trading core names of a held exit.
fn open_exit(held: u64, why: NotClosed) -> Vec<trading::alert_policy::Raise> {
    let exit = OpenExit {
        allocation: AllocationId {
            exposure: exposure(),
            trade_id: TradeId::draw(&mut SeededIds::new(3), TsNs(NOW)).unwrap(),
        },
        held,
        why: Some(why),
        is_left_to_the_owner: false,
    };
    let known = Known {
        order: &|_| None,
        say: &say,
        at: &|_| String::new(),
    };
    of_exits(&[exit], &known)
}

fn field(alert: &Value, name: &str) -> Value {
    alert[name].clone()
}

/// T-FSM-110, and the rules of 17 §1a on the count, the end and the return.
#[test]
fn t_fsm_110_a_state_has_one_alert_with_its_count_and_its_end() {
    let temp = Temp::new("t-fsm-110");
    let mut run = Run::start(&temp, NOW);
    assert_eq!((run.page().len(), run.waiting()), (0, 0));
    run.says(lost());
    run.pass(10 * SECOND);
    run.says(venue(VenueState::Connecting));
    run.says(lost());

    let [alert] = &run.of(LOST)[..] else {
        panic!("{:?}", run.page());
    };
    assert_eq!(field(alert, "times"), 2);
    assert_eq!(field(alert, "first"), "2027-03-10T10:30:00-05:00");
    assert_eq!(field(alert, "last"), "2027-03-10T10:30:10-05:00");
    assert_eq!(field(alert, "waits_for_owner"), true);
    assert!(alert.get("closed").is_none() || alert["closed"].is_null());
    assert_eq!(run.waiting(), 1);

    // Its cause is gone, and it waits all the same.
    run.says(venue(VenueState::Ready));
    let alert = run.of(LOST).remove(0);
    assert!(alert["closed"].is_string(), "{alert}");
    assert_eq!(field(&alert, "waits_for_owner"), true);
    assert_eq!(run.of("broker.recovered.v1").len(), 1);
    assert_eq!(run.waiting(), 1);
    // To be ready again is no news.
    run.says(venue(VenueState::Ready));
    assert_eq!(run.of("broker.recovered.v1").len(), 1);

    // Nothing is deleted: each change is a record, and the first one stands.
    let events = run.records();
    let is_alert = |event: &&Event| matches!(event, Event::AlertIntentCreated(_));
    assert_eq!(events.iter().filter(is_alert).count(), 3);
    run.stop();
}

#[test]
fn an_alert_that_comes_back_soon_goes_on_and_a_late_one_is_new() {
    let temp = Temp::new("comes-back");
    let mut run = Run::start(&temp, NOW);
    run.says(lost());
    run.says(venue(VenueState::Ready));
    let first = run.of(LOST).remove(0);
    run.acknowledges(1, &first).unwrap();
    run.looks();
    assert_eq!(run.waiting(), 0);
    // It came back, which is worse: the owner is asked again.
    run.pass(4 * MINUTE);
    run.says(lost());
    let again = run.of(LOST);
    assert_eq!(again.len(), 1);
    assert_eq!(field(&again[0], "alert_id"), field(&first, "alert_id"));
    assert_eq!(field(&again[0], "times"), 2);
    assert_eq!(field(&again[0], "waits_for_owner"), true);

    // One that waits goes on however late it is.
    run.says(venue(VenueState::Ready));
    run.pass(20 * MINUTE);
    run.says(lost());
    assert_eq!(run.of(LOST).len(), 1);
    assert_eq!(field(&run.of(LOST)[0], "times"), 3);

    run.says(venue(VenueState::Ready));
    run.acknowledges(2, &first).unwrap();
    run.says(lost());
    let both = run.of(LOST);
    assert_eq!(both.len(), 2, "{both:?}");
    assert_eq!(field(&both[0], "times"), 1);
    assert_ne!(field(&both[0], "alert_id"), field(&first, "alert_id"));
    run.stop();
}

/// AT-29: the record is stored and nobody has read it.
#[test]
fn at_29_a_crash_after_the_commit_loses_no_alert_and_makes_no_second_one() {
    let temp = Temp::new("at-29");
    let mut run = Run::start(&temp, NOW);
    run.commits(dry_run(true));
    let before = temp.killed("at-29-before");
    run.looks();
    let shown = run.page();
    assert_eq!(shown.len(), 1);
    let after = temp.killed("at-29-after");
    run.stop();

    let next = Run::start(&before, NOW + MINUTE);
    let made = next.page();
    assert_eq!(made.len(), 1);
    // It has the time of what happened, and not that of the start.
    for name in ["first", "last", "times", "text", "key"] {
        assert_eq!(field(&made[0], name), field(&shown[0], name), "{name}");
    }
    next.stop();
    let next = Run::start(&after, NOW + MINUTE);
    assert_eq!(next.page(), shown);
    next.stop();
}

/// Only what this start has found again still stands.
#[test]
fn a_state_that_the_start_does_not_find_is_over_and_still_waits() {
    let temp = Temp::new("not-found");
    let mut run = Run::start(&temp, NOW);
    run.says(lost());
    run.says(prices(FeedQuality::Stale));
    run.stop();
    let next = Run::start(&temp, NOW + MINUTE);
    let alert = next.of(LOST).remove(0);
    assert!(alert["closed"].is_string(), "{alert}");
    assert_eq!(field(&alert, "waits_for_owner"), true);
    assert_eq!(next.waiting(), 1);
    // A warning asks nobody, so it is finished.
    let stale = next.of("marketdata.stale.v1").remove(0);
    assert!(stale["closed"].is_string() && stale["waits_for_owner"] == false);
    next.stop();
}

/// The halt stands over the end of a run, and no new record says so.
#[test]
fn a_halt_of_an_earlier_run_is_found_again() {
    let temp = Temp::new("halt");
    let mut run = Run::start(&temp, NOW);
    run.modes.halt(HaltCause::DatabaseIntegrity);
    run.is_durable();
    run.looks();
    let halted = run.of("safety.halted.v1");
    assert_eq!(halted.len(), 1);
    run.acknowledges(1, &halted[0]).unwrap();
    run.looks();
    run.stop();
    let next = Run::start(&temp, NOW + 10 * MINUTE);
    let found = next.of("safety.halted.v1");
    assert_eq!(found.len(), 1);
    assert_eq!(field(&found[0], "times"), 1);
    // The owner has seen it, and it is as it was.
    assert_eq!(field(&found[0], "waits_for_owner"), false);
    assert!(found[0]["closed"].is_null() || found[0].get("closed").is_none());
    next.stop();
}

#[test]
fn t_api_074_a_second_acknowledgement_changes_nothing() {
    let temp = Temp::new("t-api-074");
    let mut run = Run::start(&temp, NOW);
    run.says(lost());
    let alert = run.of(LOST).remove(0);
    run.acknowledges(1, &alert).unwrap();
    run.looks();
    let once = run.of(LOST);
    assert_eq!(field(&once[0], "acknowledged"), "2027-03-10T10:30:00-05:00");
    assert_eq!(run.waiting(), 0);
    // It is no end of its cause.
    assert!(once[0]["closed"].is_null() || once[0].get("closed").is_none());

    run.pass(MINUTE);
    run.acknowledges(2, &alert).unwrap();
    run.looks();
    assert_eq!(run.of(LOST), once);
    let events = run.records();
    let is_it = |event: &&Event| matches!(event, Event::AlertAcknowledged(_));
    assert_eq!(events.iter().filter(is_it).count(), 1);

    let unknown = json!({"alert_id": to_value(api::types::identity::Id(
        EventId::draw(&mut SeededIds::new(1), TsNs(NOW)).unwrap(),
    )).unwrap()});
    let refused = run.acknowledges(3, &unknown);
    let Err(EngineError::Refused(refusal)) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(to_value(refusal).unwrap()["reason_code"], "UNKNOWN_ID");
    run.stop();
}

/// What no record holds: the core names it again and again, and it is one alert until it is gone.
#[test]
fn a_named_state_is_repeated_each_minute_until_the_owner_has_seen_it() {
    let temp = Temp::new("named");
    let mut run = Run::start(&temp, NOW);
    let names = |run: &mut Run, states| {
        run.names(states);
        run.looks();
        run.of(EXIT)
    };
    let refused = || open_exit(5, NotClosed::Rejected);
    names(&mut run, refused());
    run.pass(59 * SECOND);
    let shown = names(&mut run, refused());
    assert_eq!((shown.len(), field(&shown[0], "times")), (1, json!(1)));
    run.pass(SECOND);
    assert_eq!(field(&names(&mut run, refused())[0], "times"), 2);

    // A larger quantity is worse at once, and a smaller one is no news.
    let id = field(&shown[0], "alert_id");
    run.acknowledges(1, &shown[0]).unwrap();
    let less = names(&mut run, open_exit(3, NotClosed::Rejected));
    assert_eq!(field(&less[0], "waits_for_owner"), false);
    let more = names(&mut run, open_exit(9, NotClosed::Rejected));
    assert_eq!(field(&more[0], "waits_for_owner"), true);
    assert_eq!(field(&more[0], "times"), 3);
    assert!(more[0]["text"].as_str().unwrap().starts_with("9 SPY"));

    run.acknowledges(2, &shown[0]).unwrap();
    run.pass(5 * MINUTE);
    let seen = names(&mut run, open_exit(9, NotClosed::Rejected));
    assert_eq!(field(&seen[0], "times"), 3);

    // Another cause is another alert, and the first one is over.
    let other = names(&mut run, open_exit(9, NotClosed::RoundEnded));
    assert_eq!(other.len(), 2);
    assert_ne!(field(&other[0], "alert_id"), id);
    assert!(other[1]["closed"].is_string());
    let gone = names(&mut run, Vec::new());
    assert!(gone.iter().all(|alert| alert["closed"].is_string()));
    run.stop();
}

/// The end of an exit is said once.
#[test]
fn an_end_is_not_repeated() {
    let temp = Temp::new("said-once");
    let mut run = Run::start(&temp, NOW);
    run.names(open_exit(5, NotClosed::FlattenDropped));
    run.pass(10 * MINUTE);
    run.looks();
    assert_eq!(field(&run.of(EXIT)[0], "times"), 1);
    run.stop();
}

/// The owner can keep Intellect running, and nothing may stand behind the mark.
#[test]
fn a_planned_stop_with_something_open_is_told_by_the_next_start() {
    let temp = Temp::new("planned-stop");
    let mut run = Run::start(&temp, NOW);
    let position = |protection| PositionAtStop {
        position: exposure(),
        qty: Qty::new(5),
        simulated: false,
        protection,
    };
    let stop = |protection| {
        Event::ModeChanged(ModeChanged::PlannedStop {
            positions: vec![position(protection)],
            orders: Vec::new(),
        })
    };
    let marked = run.commits(stop(StopProtection::ExitRuns));
    run.looks();
    assert_eq!(run.page().len(), 0);
    let last = run.notify.facts.records_after(0).unwrap().pop().unwrap();
    assert_eq!(last.1.event_id, marked.event_id);
    run.stop();

    let mut next = Run::start(&temp, NOW + MINUTE);
    let open = next.of("engine.stop.exposure_open.v1");
    assert_eq!(open.len(), 1);
    let text = open[0]["text"].as_str().unwrap();
    assert!(
        text.contains("5 SPY 590 C of 2027-03-10 (unprotected)"),
        "{text}"
    );
    assert_eq!(next.waiting(), 1);
    // A lot that only waits for its settlement is not called open.
    next.commits(stop(StopProtection::AwaitsSettlement));
    next.stop();
    let last = Run::start(&temp, NOW + 2 * MINUTE);
    assert_eq!(last.of("engine.stop.exposure_open.v1").len(), 1);
    last.stop();
}

/// What the checks name and what the core names do not end each other.
#[test]
fn a_state_of_a_check_stands_until_no_check_names_it() {
    let temp = Temp::new("checked");
    let mut run = Run::start(&temp, NOW);
    let slow = |weight| {
        let found = "Storing takes too long";
        of_a_check(Checked::Journal, "a_check", None, found, weight)
    };
    let of_slow = |run: &mut Run| {
        run.looks();
        run.of("engine.journal.flush_lag.v1")
    };
    run.to_notify.checked(vec![slow(1)]);
    run.names(open_exit(5, NotClosed::FlattenDropped));
    assert_eq!(of_slow(&mut run)[0]["closed"], Value::Null);
    // Said again it is no news, and the core still names its exit.
    run.to_notify.checked(vec![slow(1)]);
    let again = of_slow(&mut run);
    assert_eq!(again.len(), 1);
    assert_eq!(field(&again[0], "times"), 1);
    assert_eq!(run.of(EXIT)[0]["closed"], Value::Null);
    run.names(Vec::new());
    assert_ne!(run.of(EXIT)[0]["closed"], Value::Null);
    assert_eq!(of_slow(&mut run)[0]["closed"], Value::Null);
    run.to_notify.checked(Vec::new());
    assert_ne!(of_slow(&mut run)[0]["closed"], Value::Null);
    // It is critical, so it waits for the owner all the same.
    assert_eq!(of_slow(&mut run)[0]["waits_for_owner"], json!(true));
    run.stop();
}

/// The one exception of 06 L13. Nothing can be written, and the owner is told all the same.
#[test]
fn a_critical_alert_is_shown_while_the_journal_cannot_commit() {
    let temp = Temp::new("no-commit");
    let mut run = Run::start(&temp, NOW);
    let held = sql_for_tests::hold(&temp.0).unwrap();
    let event_id = EventId::draw(&mut run.ids, TsNs(NOW)).unwrap();
    let record = Record {
        event_id,
        stream: Stream::System,
        ts_ns: TsNs(NOW),
        mono_ns: MonoNs(5),
        causation_id: None,
        correlation_id: None,
        idempotency_key: IdempotencyKey::of(event_id.as_bytes()),
        event: lost(),
    };
    let seqs = run.journal.hand_over(vec![record]).unwrap();
    assert!(run.journal.wait_durable(seqs.end - 1).is_err());
    run.modes.halt(HaltCause::JournalAppendFailures);
    run.notify.look();
    assert_eq!(run.of("safety.halted.v1").len(), 1);
    assert_eq!(run.waiting(), 1);
    // The invariant of 20 counts it.
    assert_eq!(run.to_notify.backlog(), 1);
    // It is one alert, however often it is looked at, and the owner can acknowledge it.
    run.notify.look();
    let halted = run.of("safety.halted.v1");
    assert_eq!(field(&halted[0], "times"), 1);
    run.acknowledges(1, &halted[0]).unwrap();
    run.notify.look();
    assert_eq!(run.waiting(), 0);
    drop(held);
    run.modes.close();
    let _ = run.journal.shutdown();
}

#[test]
fn t_api_073_the_inbox_shows_what_is_open_first_and_then_page_by_page() {
    let temp = Temp::new("t-api-073");
    let mut run = Run::start(&temp, NOW);
    run.says(lost());
    for n in 0..60 {
        run.pass(SECOND);
        run.commits(dry_run(n % 2 == 0));
    }
    run.looks();
    let first = run.page();
    assert_eq!(first.len(), 51);
    // The one that waits is the oldest, and stands at the top.
    assert_eq!(field(&first[0], "key"), LOST);
    let second = run.page_before(field(&first[50], "alert_id"));
    assert_eq!(second.len(), 10);
    assert_eq!(run.page_before(field(&second[9], "alert_id")).len(), 0);
    let mut all: Vec<_> = first.iter().chain(&second).skip(1).collect();
    let times = |all: &[&Value]| -> Vec<String> {
        let first = all
            .iter()
            .map(|alert| alert["first"].as_str().unwrap().to_owned());
        first.collect()
    };
    let shown = times(&all);
    all.sort_by_key(|alert| std::cmp::Reverse(alert["first"].as_str().unwrap().to_owned()));
    assert_eq!(times(&all), shown);
    all.dedup_by_key(|alert| alert["alert_id"].as_str().unwrap().to_owned());
    assert_eq!(all.len(), 60);
    // Behind one that waits the finished ones begin.
    assert_eq!(run.page_before(field(&first[0], "alert_id")).len(), 50);

    // The window is over for the finished ones alone, and their records stay.
    let count = run.records().len();
    run.pass(91 * DAY);
    run.looks();
    let left = run.page();
    assert_eq!(left.len(), 1);
    assert_eq!(field(&left[0], "key"), LOST);
    assert_eq!(run.records().len(), count);
    run.stop();
}

/// AT-14: the same event told twice is one alert.
#[test]
fn at_14_a_record_that_is_read_twice_has_one_alert() {
    let temp = Temp::new("at-14");
    let mut run = Run::start(&temp, NOW);
    let record = run.commits(dry_run(true));
    run.looks();
    run.notify.judge(&record);
    run.looks();
    assert_eq!(run.page().len(), 1);
    assert_eq!(field(&run.page()[0], "times"), 1);
    run.stop();
}

/// AT-06: whoever comes back gets all that wait.
#[test]
fn t_api_162_the_topic_has_what_waits_and_each_change_of_it() {
    let temp = Temp::new("t-api-162");
    let mut run = Run::start(&temp, NOW);
    run.says(lost());
    let read = |text: String| serde_json::from_str::<Value>(&text).unwrap();
    let listener = run.notify.subscribe().unwrap();
    let first = read(listener.messages.try_recv().unwrap());
    assert_eq!(
        (&first["topic"], &first["kind"]),
        (&json!("alerts"), &json!("snapshot"))
    );
    assert_eq!(first["data"]["alerts"], json!(run.page()));

    run.says(venue(VenueState::Ready));
    let told = read(listener.messages.try_recv().unwrap());
    assert_eq!(told["kind"], "delta");
    assert_eq!(told["data"], run.of(LOST)[0]);
    // What asks nobody is not said there.
    assert!(listener.messages.try_recv().is_err());
    let alert = run.of(LOST).remove(0);
    run.acknowledges(1, &alert).unwrap();
    run.looks();
    let told = read(listener.messages.try_recv().unwrap());
    assert_eq!(told["data"]["waits_for_owner"], false);
    let next = run.notify.subscribe().unwrap();
    let snapshot = read(next.messages.try_recv().unwrap());
    assert_eq!(snapshot["data"]["alerts"], json!([]));

    // Nobody hears anything after the end of the session.
    run.session.end();
    run.says(lost());
    assert!(listener.messages.try_recv().is_err());
    assert!(run.notify.subscribe().is_err());
    assert_eq!(run.waiting(), 1);
    run.stop();
}

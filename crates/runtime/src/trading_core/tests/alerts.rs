//! What the core and Notify do together: from the facts of an account to the inbox of the owner.

use super::*;
use crate::notify::{Inbox, Notify, Parts as NotifyParts, ToNotify};
use crate::owner::session::SharedSession;
use intellect_core::event::{OrderNotAccepted, VenueStateChanged};
use intellect_core::trading_types::VenueState;
use serde_json::{Value, from_value, json, to_value};
use std::thread::JoinHandle;
use trading::account::Policy;

const EXIT: &str = "position.exit_not_closed.v1";
pub(super) const GAP: &str = "risk.protection.coverage_gap.v1";

/// Notify on the journal and the inbox of this core, on its own thread as in the engine.
pub(super) struct Told {
    pub(super) to_notify: ToNotify,
    thread: JoinHandle<()>,
}

impl Told {
    pub(super) fn start(bench: &Bench) -> Self {
        let dir = &bench.temp.0;
        let journal = Arc::clone(&bench.journal);
        let session = SharedSession::new(bench.clock.clone(), InForce::shipped());
        let parts = NotifyParts {
            inbox: Inbox::of_owner(dir, &journal, 0).unwrap(),
            journal,
            facts: Reader::open(dir).unwrap(),
            clock: bench.clock.clone(),
            ids: Box::new(SeededIds::new(50 + bench.journal.durable_seq())),
            registry: Arc::new(Registry::shipped().unwrap()),
            modes: bench.modes.clone(),
            session,
        };
        let (to_notify, queue) = ToNotify::new();
        let notify = Notify::new(parts).unwrap();
        let notify = notify.begin(Some(bench.to_core.clone()), &to_notify);
        let thread = notify.start(queue).unwrap();
        Self { to_notify, thread }
    }

    /// The alerts of this key, the newest first, once Notify has seen all that there is.
    pub(super) fn of(&self, key: &str) -> Vec<Value> {
        self.to_notify.ask(|_| ()).unwrap();
        let asked = from_value(json!({"before": null})).unwrap();
        let page = self.to_notify.ask(move |notify| notify.page(&asked));
        let page = to_value(page.unwrap().unwrap()).unwrap();
        let alerts = page["alerts"].as_array().unwrap().iter();
        alerts.filter(|it| it["key"] == key).cloned().collect()
    }

    pub(super) fn end(self) {
        self.to_notify.end();
        self.thread.join().unwrap();
    }
}

fn does(bench: &mut Bench, what: What) {
    let step = bench.core.step(&simulated("RUN1"), what, None).unwrap();
    assert_eq!(step.refused, None);
    bench.core.keep(step, None);
    bench.goes_on(5);
}

fn text(alert: &Value) -> &str {
    alert["text"].as_str().unwrap()
}

/// The planted fault: the command of the sell that protects a fill is lost, and every row goes on
/// to say that it is on its way. 20 reads the time, the owner is told once, and nothing is sent.
#[test]
fn scenario_92_the_net_speaks_in_the_running_core_and_sends_no_order() {
    let mut bench = Bench::new();
    bench.is_modest();
    let sell = bench.filled(CALL);
    let record = bench.core.waiting.pop_back().unwrap().record;
    bench.core.waiting.clear();
    let told = Told::start(&bench);
    let sent = bench.sent();
    // The sell in CREATED is believed for `journal.hang_limit_ms`, 1 s, and then the critical limit
    // of 2 s goes by.
    bench.goes_on(30);
    assert_eq!(told.of(GAP), [] as [Value; 0]);

    // Within a second of the limit.
    bench.goes_on(10);
    let open = told.of(GAP);
    assert_eq!(open.len(), 1, "{open:?}");
    assert!(text(&open[0]).contains("SPXW 5900 C"), "{open:?}");
    assert!(text(&open[0]).contains("no alert has said why"), "{open:?}");
    assert_eq!(open[0]["severity"], "CRITICAL");
    let observed = bench.to_core.observed().unwrap().unwrap();
    assert!(observed.without_cover > Duration::from_secs(2));
    assert_eq!(bench.state(sell), Some(OrderState::Created));

    // Nothing new is bought in this contract.
    bench.quote((CALL, "3.60", "3.70"));
    let decision = bench.propose(CALL);
    let (Outcome::NoTrade(reason) | Outcome::Suppressed(reason)) = &decision.outcome else {
        panic!("{:?}", decision.outcome);
    };
    assert_eq!(reason.code, ReasonCode::ProtectionStateUnknown);
    bench.goes_on(620);
    assert_eq!(told.of(GAP)[0]["times"], 2, "it is told again each minute");
    assert_eq!(bench.sent(), sent);

    does(&mut bench, What::Release(record));
    let over = told.of(GAP);
    assert!(over.iter().all(|it| it["closed"].is_string()), "{over:?}");
    told.end();
}

/// 17 §3: a flatten that cannot leave is told, again each minute, and it is over with the position.
#[test]
fn an_exit_that_waits_is_told_until_the_position_is_closed() {
    let mut bench = Bench::new();
    bench.filled(CALL);
    let trade_id = bench.last_created().trade_id;
    bench.goes_on(5);
    let told = Told::start(&bench);
    assert_eq!(told.of(EXIT), [] as [Value; 0]);

    bench.loses_the_venue();
    let is_confirmed = false;
    does(
        &mut bench,
        What::Flatten {
            trade_id,
            is_confirmed,
        },
    );
    let open = told.of(EXIT);
    assert_eq!(open.len(), 1, "{open:?}");
    assert!(text(&open[0]).contains("SPXW 5900 C"), "{open:?}");
    assert!(text(&open[0]).contains("are still open"), "{open:?}");
    assert_eq!(open[0]["waits_for_owner"], true);
    assert_eq!(open[0]["times"], 1);
    bench.goes_on(650);
    bench.written();
    assert_eq!(told.of(EXIT)[0]["times"], 2);

    bench.finds_the_venue();
    for _ in 0..40 {
        bench.quote((CALL, "3.60", "3.70"));
        bench.goes_on(5);
    }
    assert!(bench.core.at_stop().open.positions.is_empty());
    let over = told.of(EXIT);
    let closed = |it: &Value| it["closed"].is_string();
    assert!(over.iter().all(closed), "{over:?}");
    assert_eq!(told.of("broker.recovered.v1").len(), 1);
    told.end();
}

/// T-FSM-270: an exit runs when the owner takes the position over. Its own alert says that nothing
/// protects the position, the gap does not say it too, and it is said once.
#[test]
fn a_take_over_of_a_running_exit_is_told_once_and_by_the_exit() {
    let mut bench = Bench::new();
    bench.filled(CALL);
    let trade_id = bench.last_created().trade_id;
    bench.goes_on(5);
    let told = Told::start(&bench);
    bench.loses_the_venue();
    let is_confirmed = false;
    let flatten = What::Flatten {
        trade_id,
        is_confirmed,
    };
    does(&mut bench, flatten);
    let with_target = false;
    let policy = Policy::UserManaged { with_target };
    does(&mut bench, What::Policy { trade_id, policy });
    bench.goes_on(650);
    bench.written();
    let open = |key| {
        let alerts = told.of(key).into_iter();
        alerts
            .filter(|it| it["closed"].is_null())
            .collect::<Vec<_>>()
    };
    let taken = open(EXIT);
    assert_eq!(taken.len(), 1, "{taken:?}");
    assert!(text(&taken[0]).contains("You took the position over"));
    assert_eq!(taken[0]["times"], 1, "{taken:?}");
    assert_eq!(open(GAP), [] as [Value; 0]);
    told.end();
}

/// 17 §3: the owner takes over while nothing is open and the entry works. There is no order of the
/// engine's to cancel, and then the entry fills.
#[test]
fn a_take_over_before_the_fill_is_told_and_asks_again_at_the_fill() {
    let mut bench = Bench::new();
    bench.approved(CALL);
    let trade_id = bench.last_created().trade_id;
    bench.durable();
    let told = Told::start(&bench);
    let with_target = false;
    let policy = Policy::UserManaged { with_target };
    does(&mut bench, What::Policy { trade_id, policy });
    let gap = told.of(GAP);
    assert_eq!(gap.len(), 1, "{gap:?}");
    assert!(text(&gap[0]).contains("Nothing of it is open"), "{gap:?}");

    bench.quote((CALL, "3.60", "3.70"));
    bench.goes_on(5);
    let gap = told.of(GAP);
    assert_eq!(gap.len(), 1, "{gap:?}");
    assert!(text(&gap[0]).contains("that are open"), "{gap:?}");
    assert!(gap[0]["closed"].is_null(), "{gap:?}");
    let policy = Policy::SystemManaged;
    does(&mut bench, What::Policy { trade_id, policy });
    assert!(told.of(GAP)[0]["closed"].is_string());
    told.end();
}

/// 17 §1: what the journal does not take any more reaches the owner from memory, with the item that
/// had waited for room.
#[test]
fn what_has_no_record_any_more_is_left_for_the_alerts() {
    let mut bench = Bench::new();
    let working = bench.working(CALL);
    let last = bench.written();
    bench.journal.shutdown().unwrap();
    bench.cancel(2, working).unwrap();
    assert!(!bench.core.unwritten.is_empty());
    bench.to_core.left_for_notify();
    bench.to_core.answered(Answer::Failed {
        durable_seq: last,
        error: JournalError::Stopped,
    });
    bench.lap();
    let left = |bench: &Bench| {
        let (_, records) = bench.to_core.left_for_notify();
        records
            .into_iter()
            .map(|record| record.event)
            .collect::<Vec<_>>()
    };
    let is_cancel = |event: &Event| matches!(event, Event::OrderCancelRequested(_));
    assert!(left(&bench).iter().any(is_cancel));
    bench.quote((CALL, "3.60", "3.70"));
    bench.lap();
    let is_fill = |event: &Event| matches!(event, Event::ExecutionConfirmed(_));
    assert!(left(&bench).iter().any(is_fill));
}

/// The alert of a fact that had no record is not made again when the journal has it (17 §1).
#[test]
fn a_fact_that_was_told_from_memory_is_not_told_again_by_its_record() {
    let bench = Bench::new();
    let told = Told::start(&bench);
    let at = bench.clock.ts_ns();
    let event_id = EventId::draw(&mut SeededIds::new(60), at).unwrap();
    let state = VenueState::Down;
    let venue = VenueId::Ibkr;
    let record = Record {
        event_id,
        stream: Stream::System,
        ts_ns: at,
        mono_ns: MonoNs(5),
        causation_id: None,
        correlation_id: None,
        idempotency_key: IdempotencyKey::of(event_id.as_bytes()),
        event: Event::VenueStateChanged(VenueStateChanged { venue, state }),
    };
    bench.to_core.0.not_recorded(vec![record.clone()]);
    let lost = "broker.disconnected.v1";
    assert_eq!(told.of(lost)[0]["times"], 1);
    bench.journal.hand_over(vec![record]).unwrap();
    bench.written();
    let alerts = told.of(lost);
    assert_eq!((alerts.len(), &alerts[0]["times"]), (1, &json!(1)));
    told.end();
}

/// Of too many the oldest go that ask nothing of the owner, and never the newest.
#[test]
fn a_critical_record_is_never_dropped_for_want_of_room() {
    let bench = Bench::new();
    let at = bench.clock.ts_ns();
    let mut ids = SeededIds::new(61);
    let mut made = |event| {
        let event_id = EventId::draw(&mut ids, at).unwrap();
        Record {
            event_id,
            stream: Stream::System,
            ts_ns: at,
            mono_ns: MonoNs(5),
            causation_id: None,
            correlation_id: None,
            idempotency_key: IdempotencyKey::of(event_id.as_bytes()),
            event,
        }
    };
    let (state, venue) = (VenueState::Down, VenueId::Ibkr);
    let critical = made(Event::VenueStateChanged(VenueStateChanged { venue, state }));
    let order_id = OrderId::draw(&mut SeededIds::new(62), at).unwrap();
    let mild = (0..1_100).map(|_| made(Event::OrderNotAccepted(OrderNotAccepted { order_id })));
    let mild: Vec<_> = mild.collect();
    let newest = mild.last().unwrap().event_id;
    let oldest = mild[0].event_id;
    bench.to_core.0.not_recorded(vec![critical.clone()]);
    bench.to_core.0.not_recorded(mild);
    let (_, left) = bench.to_core.left_for_notify();
    assert_eq!(left.len(), 1_024);
    assert_eq!(left[0].event_id, critical.event_id);
    assert_eq!(left.last().unwrap().event_id, newest);
    assert!(left.iter().all(|record| record.event_id != oldest));

    // Critical ones alone are all kept.
    let more = vec![critical; 1_030];
    bench.to_core.0.not_recorded(more);
    assert_eq!(bench.to_core.left_for_notify().1.len(), 1_030);
}

/// A report on an account that the core does not have counts nowhere, and it is named once.
#[test]
fn a_strange_account_is_told_and_stays_told() {
    let mut bench = Bench::new();
    let told = Told::start(&bench);
    let positions = |bench: &Bench, number: &str| {
        bench.event(VenueReport::Positions {
            answer_to: None,
            account: simulated(number),
            positions: Vec::new(),
        })
    };
    let own = positions(&bench, "RUN1");
    bench.core.heard(own).unwrap();
    let key = "engine.reconciliation.incomplete.v1";
    assert_eq!(told.of(key).len(), 0);
    for _ in 0..2 {
        let strange = positions(&bench, "DU7654321");
        bench.core.heard(strange).unwrap();
        bench.goes_on(2);
        let alerts = told.of(key);
        assert_eq!((alerts.len(), &alerts[0]["times"]), (1, &json!(1)));
        assert!(text(&alerts[0]).contains("does not trade"));
    }
    told.end();
}

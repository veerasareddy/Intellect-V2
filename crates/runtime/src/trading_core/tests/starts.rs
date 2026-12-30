//! The start of the whole engine on what a killed run has left at the venue and in the journal (04
//! §6, 10 §2). Here the core has its thread, so each test waits for what it has to become.

use super::*;
use crate::boot::Linked;
use crate::config_authority::InForce;
use crate::config_authority::tests::{body_with, foreign};
use crate::engine::tests::boot::{PASSWORD, resume};
use crate::engine::tests::{
    create_owner, gives_it_the_core, in_force_of, modes_of, on_the_definitions, open_session,
    plan_of, record_an_owner, trading_core_of,
};
use crate::engine::{Engine, StartError};
use crate::market_loop::tests::until;
use crate::memory_store::MemoryStore;
use bench::{Probe, Temp, owner_command, venue_of};
use intellect_core::event::{OrderCreated, OrderNotSent, ShieldStateChanged};
use intellect_core::market_types::OptionState;
use intellect_core::time::{SystemClock, VirtualClock};
use intellect_core::trading_types::HaltCause;
use serde_json::Value;
use std::num::NonZeroU32;
use storage::journal::CHECKPOINT_THRESHOLD;
use storage::paths::DataDir;
use trading::alert_policy::UNPLANNED_STOP;

/// What outlives the process: the data, the time and the venue.
struct Left {
    temp: Temp,
    clock: Arc<VirtualClock>,
    venue: Probe,
    store: Arc<MemoryStore>,
}

impl Left {
    /// The time and the venue of this core, and no data yet.
    fn nothing(bench: &Bench) -> Self {
        Self {
            temp: Temp::new(),
            clock: Arc::clone(&bench.clock),
            venue: bench.venue.clone(),
            store: Arc::default(),
        }
    }

    /// The same place with these records.
    fn with(self, records: Vec<Record>) -> Self {
        let left = Self {
            temp: Temp::new(),
            ..self
        };
        left.appends(records);
        left
    }

    /// The process of this core is killed. Its data has an owner.
    fn by(bench: Bench) -> Self {
        let Bench {
            core,
            to_core,
            venue,
            clock,
            modes,
            journal,
            temp,
            ..
        } = bench;
        drop((core, to_core, modes, journal));
        record_an_owner(&temp.0);
        let store = Arc::default();
        Self {
            temp,
            clock,
            venue,
            store,
        }
    }

    fn try_start(&self) -> Result<Engine, StartError> {
        let linked = Linked {
            venue: Box::new(self.venue.clone()),
            venue_id: VenueId::Sim,
            stands_for: VenueId::Ibkr,
            account: simulated("RUN1"),
            capital: None,
        };
        let (ids, store) = (Box::new(SeededIds::new(70)), Arc::clone(&self.store));
        Engine::start_linked(linked, &self.temp.0, self.clock.clone(), ids, store)
    }

    /// Returns when the start has finished.
    fn starts(&self) -> Engine {
        let engine = self.try_start().unwrap();
        self.waits(|| modes_of(&engine).has_finished_its_start());
        engine
    }

    /// The time goes on until this is so.
    fn waits(&self, is_so: impl Fn() -> bool) {
        until(|| {
            let (ts, mono) = (self.clock.ts_ns().0, self.clock.mono_ns().0);
            let by = 10_000_000;
            self.clock.set(TsNs(ts + by), MonoNs(mono + by));
            is_so()
        });
    }

    fn records(&self) -> Vec<Record> {
        let records = Reader::open(&self.temp.0).unwrap().records_after(0);
        records.unwrap().into_iter().map(|(_, it)| it).collect()
    }

    fn appends(&self, records: Vec<Record>) {
        let journal = JournalWriter::start(&self.temp.0, CHECKPOINT_THRESHOLD).unwrap();
        for record in records {
            let seq = journal.append(record).unwrap();
            journal.wait_durable(seq).unwrap();
        }
    }

    /// The text of the alerts with this key.
    fn told(&self, key: &str) -> Vec<String> {
        let records = self.records().into_iter();
        let told = records.filter_map(|it| match it.event {
            Event::AlertIntentCreated(alert) if alert.key == key => Some(alert.text),
            _ => None,
        });
        told.collect()
    }
}

fn shields(records: &[Record]) -> Vec<&ShieldStateChanged> {
    let shields = records.iter().filter_map(|it| match &it.event {
        Event::ShieldStateChanged(it) => Some(it),
        _ => None,
    });
    shields.collect()
}

fn created(records: &[Record]) -> Vec<(&Record, &OrderCreated)> {
    let created = records.iter().filter_map(|it| match &it.event {
        Event::OrderCreated(created) => Some((it, created)),
        _ => None,
    });
    created.collect()
}

fn open_of(engine: &Engine) -> OpenAtStop {
    trading_core_of(engine).at_stop().recv().unwrap()
}

/// The trade goes on with its shields as they were, no order is sent again, and the owner hears how
/// long nothing had watched it. A second restart finds the same.
#[test]
fn t_fsm_094_a_restart_in_a_trade_goes_on_with_the_same_shields() {
    let mut bench = Bench::new();
    let entry = bench.filled(CALL);
    bench.durable();
    bench.goes_on(3);
    let open = bench.core.at_stop().open;
    let [position] = &open.positions[..] else {
        panic!("{open:?}");
    };
    let left = Left::by(bench);
    let before = left.records();
    assert!(!shields(&before).is_empty());
    let sent = left.venue.lock().sent.len();
    for _ in 0..2 {
        // The venue goes on behind the number of the last order, so that none comes twice.
        let number = created(&left.records()).last().unwrap().1.clone();
        let engine = left.starts();
        let last = left.venue.lock().last_recorded.clone();
        assert_eq!(last, number.identity.native_order_id);
        let found = open_of(&engine).open;
        assert_eq!(found.positions[0].shown.position, position.shown.position);
        assert_eq!(found.positions[0].shown.qty, position.shown.qty);
        let records = left.records();
        assert_eq!(shields(&records), shields(&before));
        left.waits(|| !left.told(UNPLANNED_STOP).is_empty());
        let told = left.told(UNPLANNED_STOP);
        assert!(
            told[0].contains("no stop of Intellect ran for: 27 SPXW"),
            "{told:?}"
        );
        // No market has come, so nothing opens (step 7).
        let entry = modes_of(&engine).permits(Action::AutomatedEntry);
        assert!(entry.is_err());
        drop(engine);
    }
    let placed = left.venue.lock();
    let again = placed.sent[sent..].iter().filter(|it| it.kind == "place");
    let again: Vec<_> = again.map(|it| (&it.order, it.qty)).collect();
    assert!(
        !again.iter().any(|(order, _)| **order == entry),
        "{again:?}"
    );
}

/// Its start has finished all the same (04 §6), and it says that it does not know the position.
#[test]
fn t_fsm_095_a_venue_that_cannot_be_reached_ends_the_start_and_opens_nothing() {
    let mut bench = Bench::new();
    bench.filled(CALL);
    bench.durable();
    let left = Left::by(bench);
    left.venue.lock().broker.act(Act::SignInRefused).unwrap();
    let engine = left.starts();
    assert!(!open_of(&engine).venues_not_ready.is_empty());
    assert_eq!(modes_of(&engine).platform_mode(), PlatformMode::Reconciling);
}

/// The emergency log had the refusal and not the release. Until that is there the risk stays taken.
#[test]
fn what_an_order_that_was_never_sent_still_holds_is_released_once() {
    let mut bench = Bench::new();
    let order_id = bench.approved(CALL);
    bench.written();
    let created = created(&bench.records())[0].0.clone();
    let left = Left::by(bench);
    let reason = crate::mode_controller::halted_by(HaltCause::JournalAppendFailures);
    let event_id = EventId::draw(&mut SeededIds::new(90), left.clock.ts_ns()).unwrap();
    left.appends(vec![Record {
        event_id,
        idempotency_key: IdempotencyKey::of(event_id.as_bytes()),
        event: Event::OrderNotSent(OrderNotSent { order_id, reason }),
        ..created.clone()
    }]);
    for _ in 0..2 {
        let engine = left.starts();
        let records = left.records();
        let released = records.iter().filter(
            |it| matches!(&it.event, Event::RiskReservationReleased(it) if it.order_id == order_id),
        );
        let released: Vec<_> = released.collect();
        let [released] = released[..] else {
            panic!("{released:?}");
        };
        assert_eq!(released.correlation_id, created.correlation_id);
        assert_eq!(released.stream, created.stream);
        drop(engine);
    }
    assert!(left.venue.lock().sent.is_empty());
}

/// The records say another thing than what follows from them. That is a check on a fact, so the
/// owner is told and the contract waits (10 §4). A halt would come again at every start, and no
/// Resume could end it.
#[test]
fn a_record_that_does_not_follow_from_the_others_is_told_and_is_no_halt() {
    let mut bench = Bench::new();
    bench.filled(CALL);
    bench.durable();
    bench.goes_on(3);
    let left = Left::by(bench);
    let is_lost = |it: &Record| matches!(it.event, Event::AllocationChanged(_));
    let mut records = left.records();
    let lost = records.iter().position(is_lost).unwrap();
    records.remove(lost);
    let forged = left.with(records);
    for n in 1..=2 {
        let engine = forged.starts();
        let modes = modes_of(&engine);
        assert_eq!(modes.halt_causes(), []);
        let key = "safety.degraded.v1";
        forged.waits(|| !forged.told(key).is_empty());
        let told = forged.told(key);
        let of_the_contract = "SPXW 5900 C of 2027-03-10: The books of Intellect do not agree";
        assert!(told[0].starts_with(of_the_contract), "{told:?}");
        // Another halt ends as always.
        modes.halt(HaltCause::DatabaseIntegrity);
        modes.healthy(HaltCause::DatabaseIntegrity);
        let command = owner_command(n);
        let resumed = modes.resume(command.id, command.key, Ok(()), modes.halts());
        assert!(resumed.is_ok(), "{resumed:?}");
        assert_eq!(modes.halt_causes(), []);
        drop(engine);
    }
}

/// The step of the accounts fails like every other one (04 §6): this build does not know the version
/// of a contract.
#[test]
fn t_fsm_093_an_account_that_cannot_be_read_back_halts() {
    let mut bench = Bench::new();
    bench.filled(CALL);
    bench.durable();
    let left = Left::by(bench);
    let mut records = left.records();
    for record in &mut records {
        if let Event::OrderCreated(created) = &mut record.event {
            created.contract.series_version = NonZeroU32::new(99).unwrap();
        }
    }
    let engine = left.with(records).try_start().unwrap();
    let causes = modes_of(&engine).halt_causes();
    assert_eq!(causes, [HaltCause::DatabaseIntegrity]);
}

/// The venue has not answered yet when the platform halts. The owner's Resume then begins with the
/// first step again, also when the start has finished meanwhile (04 §6).
#[test]
fn t_fsm_309_the_resume_of_a_halt_within_the_start_begins_from_the_first_step() {
    let left = Left::nothing(&Bench::new());
    for (n, has_finished) in [(10, false), (20, true)] {
        left.venue.lock().names_no_position = true;
        let engine = left.try_start().unwrap();
        match has_finished {
            true => open_session(&engine),
            false => drop(create_owner(&engine, 1)),
        }
        let modes = modes_of(&engine);
        assert!(!modes.has_finished_its_start());
        modes.halt(HaltCause::DatabaseIntegrity);
        left.venue.lock().names_no_position = !has_finished;
        if has_finished {
            left.waits(|| modes.has_finished_its_start());
        }
        let resume = |n| resume(&engine, n, PASSWORD);
        let refused = resume(n);
        assert_eq!(refused["reason_code"], "HALT_CONDITION_UNHEALTHY");
        modes.healthy(HaltCause::DatabaseIntegrity);
        let accepted = resume(n + 1);
        assert_eq!(accepted.get("reason_code"), None, "{accepted}");
        // The next start ends it, and not this run.
        assert_eq!(modes.halt_causes(), [HaltCause::DatabaseIntegrity]);
        left.waits(|| engine.restart_asked());
        engine.shutdown_for_restart();
        left.venue.lock().names_no_position = false;
        // The word for the next start has the time of this computer, and it is soon too old.
        let now = SystemClock::start().ts_ns();
        left.clock.set(now, left.clock.mono_ns());
        let engine = left.starts();
        assert_eq!(modes_of(&engine).halt_causes(), []);
        engine.shutdown().unwrap();
    }
}

/// What the owner has changed among the strategies is in force in the core before the command has
/// its answer, and the core of the next start begins with it (T-STU-034, T-STU-043).
#[test]
fn t_stu_043_the_core_has_the_plan_before_the_command_is_answered() {
    let mut bench = Bench::new();
    let left = Left::nothing(&bench);
    let engine = left.starts();
    let old = plan_of(&engine);
    gives_it_the_core(&engine, bench.to_core.clone());
    thread::scope(|scope| {
        let answered = scope.spawn(|| {
            on_the_definitions(&engine, |own| own.run_the_shipped().unwrap());
        });
        thread::sleep(QUIET);
        assert!(!answered.is_finished());
        while !answered.is_finished() {
            bench.lap();
        }
    });
    let plan = plan_of(&engine);
    assert!(!Arc::ptr_eq(&old, &plan));
    assert!(Arc::ptr_eq(&bench.core.world.plan, &plan));
    let activated = plan.activated().cloned();
    drop(engine);
    for _ in 0..2 {
        let engine = left.starts();
        assert_eq!(plan_of(&engine).activated().cloned(), activated);
    }
}

/// The three settings of the stop ladder: price steps below the bid, the milliseconds of a rung, and
/// how many times it goes lower before the market order.
fn ladder([ticks, interval, reprices]: [i64; 3]) -> BTreeMap<String, SettingValue> {
    let ids = [
        "ladder.ticks_below_bid",
        "ladder.rung_interval_ms",
        "ladder.reprices",
    ];
    let values = ids.into_iter().zip([ticks, interval, reprices]);
    values
        .map(|(id, value)| (id.to_owned(), SettingValue::Int(value)))
        .collect()
}

/// The record of a version that the owner has applied, with the shipped values and these.
fn applied(number: u64, values: &BTreeMap<String, SettingValue>) -> Record {
    let mut body: Value = serde_json::from_str(&body_with(14)).unwrap();
    for (id, value) in values {
        let SettingValue::Int(value) = value else {
            panic!("{id} is no number");
        };
        body[id] = (*value).into();
    }
    let mut record = foreign(number, &body.to_string(), Vec::new());
    record.idempotency_key = IdempotencyKey::from_bytes([u8::try_from(number).unwrap(); 32]);
    record
}

/// The call at this bid, which comes in now and shows no size.
fn bid_now(clock: &dyn Clock, bid: &str) -> Arc<OptionState> {
    let ask = Px::from_micros(px(bid).micros() + 100_000).to_string();
    let mut state = option((CALL, bid, &ask));
    for side in [&mut state.quote.bid, &mut state.quote.ask] {
        side.as_mut().unwrap().recv_ts = clock.ts_ns();
    }
    // Without a size the simulated broker fills no sell at it.
    if let Some(bid) = &mut state.quote.bid {
        bid.value.size = None;
    }
    Arc::new(state)
}

/// The price of each order that was placed after the first ones, the oldest first.
fn placed(venue: &Probe, after: usize) -> Vec<OrderPrice> {
    let inner = venue.lock();
    let placed = inner
        .sent
        .iter()
        .skip(after)
        .filter(|it| it.kind == "place");
    placed.filter_map(|it| it.price).collect()
}

/// Scenario 108, `EXIT_BY_ITS_RECEIPT`: a stop ladder runs by version 1 of the settings when the
/// owner applies version 2 with other values of all three ladder fields, and the engine ends in the
/// middle of the ladder. The next start brings version 1 for the trade, so every rung after it goes
/// by its values, neither by those in force nor by those that ship: 4 price steps below a bid that
/// falls by 2 steps at each rung, a rung of 2 seconds, and 5 rungs after the first before the market
/// order. Version 2 would sell at the market after 2 rungs, and the shipped values after 4.
#[test]
fn scenario_108_a_ladder_goes_on_by_the_values_of_its_receipt_after_a_restart() {
    let own = ladder([4, 2_000, 5]);
    let shipped = InForce::shipped().now().settings().clone();
    assert_ne!(
        (shipped.ladder_ticks_below_bid, shipped.ladder_reprices),
        (4, 5)
    );
    let clock = Setup::clock();
    let at_the_start = (Temp::new(), Arc::clone(&clock), venue_of(&clock));
    let journaled = |_: &DataDir, journal: &JournalWriter, _: &ToCore| {
        let seq = journal.append(applied(1, &own)).unwrap();
        journal.wait_durable(seq).unwrap();
    };
    let tell = (|_: Answer| (), journaled);
    let mut setup = Setup::on(at_the_start, 7, ToCore::default(), tell);
    setup.parts.in_force = InForce::shipped_but(own.clone()).unwrap();
    setup.parts.modes.ready();
    let mut bench = setup.begin();
    let config = bench.core.world.in_force.now();
    assert_eq!(config.version().number, 1);
    let offer = bench.offer_under(config);
    let decided = bench.hands_over(offer).unwrap();
    bench.lap();
    assert_eq!(decided.try_recv().unwrap().outcome, Outcome::Approved);
    let entry = bench.last_order();
    bench.durable();
    bench.lap();
    let qty = bench.order(entry).unwrap().open_qty();
    bench.at_the_venue(Act::OrderFilled {
        order: entry,
        fill: Fill {
            qty: Qty::new(qty.into()),
            px: px("3.70"),
        },
    });
    bench.goes_on(3);
    let before = bench.venue.lock().sent.len();
    // The hard stop is 20 % below 3.70. Each rung comes after its 2 seconds.
    for bid in ["2.50", "2.40"] {
        bench.to_core.quote(bid_now(&*bench.clock, bid));
        bench.goes_on(21);
    }
    let rungs = ["2.30", "2.20"].map(|limit| OrderPrice::Limit(px(limit)));
    assert_eq!(placed(&bench.venue, before), rungs);
    let seq = bench
        .journal
        .append(applied(2, &ladder([1, 500, 1])))
        .unwrap();
    bench.journal.wait_durable(seq).unwrap();
    let left = Left::by(bench);
    let engine = left.starts();
    assert_eq!(in_force_of(&engine).now().version().number, 2);
    let to_core = trading_core_of(&engine);
    let mut at = Vec::new();
    let bids = ["2.30", "2.20", "2.10", "2.00", "1.90", "1.80", "1.70"];
    for (n, bid) in (3..).zip(bids) {
        left.waits(|| {
            to_core.quote(bid_now(&*left.clock, bid));
            placed(&left.venue, before).len() >= n
        });
        at.push(left.clock.mono_ns().0);
    }
    // The start decides the stop again, and its round has the six rungs of version 1.
    let limits = [
        "2.30", "2.20", "2.10", "2.00", "1.90", "1.80", "1.70", "1.60",
    ];
    let mut ladder: Vec<_> = limits.map(|it| OrderPrice::Limit(px(it))).into();
    ladder.push(OrderPrice::Market);
    assert_eq!(placed(&left.venue, before), ladder);
    for rung in at.windows(2) {
        assert!(rung[1] - rung[0] >= 1_500_000_000, "{at:?}");
    }
    engine.shutdown().unwrap();
}

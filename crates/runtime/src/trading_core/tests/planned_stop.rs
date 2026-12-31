//! The planned stop (08 §Platform mode) with a trading core, in the orders in which it can meet what
//! is open there. The test makes every lap and every round itself.

use super::*;
use crate::engine::EngineError;
use crate::stop::{Around, Ending, PlannedStop, Request};
use api::ops::transport::Topic;
use api::types::system::AnswerStop;
use bench::owner_command;
use intellect_core::event::{ModeChanged, OrderCreated};
use intellect_core::trading_types::PlatformMode::ShuttingDown;
use serde_json::{Value, from_value, json};
use std::cell::Cell;
use storage::sql_for_tests::hold;

/// Longer than anything here takes, in tenths of a second.
const LONG: u32 = 50;

pub(super) struct Planned {
    stop: PlannedStop,
    asked: Cell<u32>,
}

impl Planned {
    pub(super) fn of(bench: &Bench) -> Self {
        Self::with(Self::around(bench))
    }

    fn around(bench: &Bench) -> Around {
        Around {
            modes: bench.modes.clone(),
            registry: Arc::new(Registry::shipped().unwrap()),
            time: bench.clock.clone(),
            clock: bench.clock.clone(),
            core: Some(bench.to_core.clone()),
            is_played: false,
            leaves_for: Box::new(|_| {}),
            stays: Box::new(|| {}),
        }
    }

    fn with(around: Around) -> Self {
        Self {
            stop: PlannedStop::new(around),
            asked: Cell::new(100),
        }
    }

    fn next(&self) -> OwnerCommand {
        self.asked.set(self.asked.get() + 1);
        owner_command(self.asked.get())
    }

    /// `Err` is the refusal as the page gets it.
    fn ends_in(&self, bench: &mut Bench, ending: Ending, token: Option<&str>) -> Result<(), Value> {
        let OwnerCommand { id, key } = self.next();
        let request = Request { id, key, ending };
        let stop = &self.stop;
        refused(bench.answer(|_| stop.request(request, token, || true).map(|_| ())))
    }

    /// The first call, which shows the list.
    fn list(&self, bench: &mut Bench) -> Value {
        let refusal = self.ends_in(bench, Ending::Quit, None).unwrap_err();
        assert_eq!(refusal["reason_code"], "STOP_NEEDS_CONFIRMATION");
        refusal["evidence"].clone()
    }

    /// The owner sees the list and confirms it.
    pub(super) fn begins(&self, bench: &mut Bench) -> Value {
        let list = self.list(bench);
        let begun = self.ends_in(bench, Ending::Quit, list["token"].as_str());
        assert_eq!(begun, Ok(()), "{list}");
        assert_eq!(bench.modes.platform_mode(), ShuttingDown);
        list
    }

    fn answers(&self, bench: &mut Bench, answer: Value) -> Result<(), Value> {
        let OwnerCommand { id, key } = self.next();
        let answer: AnswerStop = from_value(answer).unwrap();
        let stop = &self.stop;
        refused(bench.answer(|_| stop.answer(id, key, &answer).map(|_| ())))
    }

    fn quits_anyway(&self, bench: &mut Bench, asked: &Value) -> Result<(), Value> {
        let answer = json!({"answer": "QUIT_ANYWAY", "token": asked["token"]});
        self.answers(bench, answer)
    }

    fn keeps_running(&self, bench: &mut Bench) {
        let kept = self.answers(bench, json!({"answer": "KEEP_RUNNING"}));
        assert_eq!(kept, Ok(()));
    }

    /// One round of the stop.
    pub(super) fn is_over(&self) -> bool {
        self.stop.round();
        self.stop.is_over()
    }

    /// The core and the stop go on, and everything becomes durable as it comes.
    fn goes_on(&self, bench: &mut Bench, tenths: u32) {
        for _ in 0..tenths {
            self.stop.round();
            if self.stop.is_over() {
                return;
            }
            bench.goes_on(1);
        }
    }

    fn is_over_soon(&self, bench: &mut Bench) {
        self.goes_on(bench, LONG);
        assert!(self.stop.is_over(), "{:?}", asked(bench));
    }

    /// 30 s go by, and the stop looks once more.
    fn limit_passes(&self, bench: &mut Bench) {
        bench.advance(30 * SECOND);
        self.goes_on(bench, 10);
    }
}

fn refused(answer: Result<(), EngineError>) -> Result<(), Value> {
    answer.map_err(|error| match error {
        EngineError::Refused(refusal) => json!(refusal),
        other => panic!("{other}"),
    })
}

/// What the topic `system` asks the owner about. `Null` while a stop goes on by itself.
fn asked(bench: &Bench) -> Value {
    let system = bench.modes.subscribe(&Topic::System).unwrap();
    let message = system.messages.recv_timeout(LIMIT).unwrap();
    let message: Value = serde_json::from_str(&message).unwrap();
    message["data"]["stop"]["asked"].clone()
}

/// The last record of the journal. `None`: it is no mark.
fn mark(bench: &Bench) -> Option<(usize, usize)> {
    let reader = Reader::open(&bench.temp.0).unwrap();
    let records = reader.records_after(0).unwrap();
    match &records.last()?.1.event {
        Event::ModeChanged(ModeChanged::PlannedStop { positions, orders }) => {
            Some((positions.len(), orders.len()))
        }
        _ => None,
    }
}

fn len(list: &Value, of: &str) -> usize {
    list[of].as_array().unwrap().len()
}

/// A position, by the sell that rests for it.
pub(super) fn position(bench: &mut Bench) -> OrderCreated {
    bench.filled(CALL);
    let sell = bench.last_created();
    bench.durable();
    bench.lap();
    sell
}

/// A stop exit of that position. Until something is called durable, none of its orders leaves.
fn exit_runs(bench: &mut Bench, sell: &OrderCreated) {
    let trade_id = sell.trade_id;
    let account = simulated("RUN1");
    let exit = What::StopExit {
        trade_id,
        stop: StopExit::HardStop,
        record: None,
    };
    let step = bench.core.step(&account, exit, None).unwrap();
    bench.core.keep(step, None);
}

fn no_entry(bench: &mut Bench) {
    let reason = bench.may_enter().unwrap_err();
    assert_eq!(reason.code, ReasonCode::PlatformStopping);
    assert!(reason.fits_schema());
}

/// Nothing is open, and the market is.
#[test]
fn t_fsm_100_a_confirmed_stop_ends_with_its_mark_and_takes_no_entry_meanwhile() {
    let mut bench = Bench::new();
    let planned = Planned::of(&bench);
    let list = planned.begins(&mut bench);
    assert_eq!(list["in_session_window"], true);
    assert_eq!(list["state_known"], true);
    assert_eq!((len(&list, "positions"), len(&list, "orders")), (0, 0));

    no_entry(&mut bench);
    let decision = bench.propose(CALL);
    assert_eq!(code(&decision), ReasonCode::PlatformStopping);
    planned.is_over_soon(&mut bench);
    assert_eq!(mark(&bench), Some((0, 0)));
    // Nobody has been asked for a second time, and behind the mark nothing gets a record.
    assert_eq!(asked(&bench), Value::Null);
    assert!(bench.journal.hand_over(Vec::new()).is_err());
    assert_eq!(planned.stop.ending(), Some(Ending::Quit));
}

#[test]
fn t_fsm_318_an_entry_that_works_is_cancelled_and_one_that_has_not_left_is_withdrawn() {
    let mut bench = Bench::new();
    bench.is_modest();
    let works = bench.working(CALL);
    let waits = bench.approved(OTHER);
    let planned = Planned::of(&bench);
    let list = planned.begins(&mut bench);
    assert_eq!(len(&list, "orders"), 2);

    planned.is_over_soon(&mut bench);
    assert_eq!(bench.sent(), ["place", "cancel"]);
    let end = |order| bench.state(order);
    assert_eq!(end(works), Some(OrderState::Cancelled));
    assert_eq!(end(waits), Some(OrderState::NotSent));
    let records = Reader::open(&bench.temp.0).unwrap();
    let records = records.records_after(0).unwrap();
    let cancels = records
        .iter()
        .filter_map(|(_, record)| match &record.event {
            Event::OrderCancelRequested(cancel) => Some(cancel.cause),
            _ => None,
        });
    let cancels: Vec<_> = cancels.collect();
    assert!(cancels.contains(&CancelCause::PlatformStopping));
    assert_eq!(mark(&bench), Some((0, 0)));
}

/// The target of a position rests at the venue. It is no entry, so the stop does not touch it.
#[test]
fn t_fsm_318_no_sell_is_cancelled_by_a_stop() {
    let mut bench = Bench::new();
    let sell = position(&mut bench);
    assert_eq!(bench.state(sell.order_id), Some(OrderState::Acked));
    let planned = Planned::of(&bench);
    let list = planned.begins(&mut bench);
    // The recording that shows the page an open position has this list too (`recordings.rs`).
    let open = include_str!("../../../tests/open_at_stop.json");
    let open: Value = serde_json::from_str(open).unwrap();
    let found = json!({"positions": list["positions"], "orders": list["orders"]});
    assert_eq!(found, open, "{found}");

    planned.is_over_soon(&mut bench);
    assert_eq!(bench.sent(), ["place", "place"]);
    assert_eq!(bench.state(sell.order_id), Some(OrderState::Acked));
    assert_eq!(mark(&bench), Some((1, 1)));
}

/// It fills before its cancel arrives, so there is a position of which the owner has not heard.
#[test]
fn t_fsm_319_a_fill_after_the_acceptance_is_asked_about_at_once() {
    let mut bench = Bench::new();
    let order_id = bench.working(CALL);
    let planned = Planned::of(&bench);
    planned.begins(&mut bench);
    bench.quote((CALL, "3.60", "3.70"));
    assert_eq!(bench.state(order_id), Some(OrderState::Filled));

    // Far less than 30 s.
    planned.goes_on(&mut bench, 10);
    let list = asked(&bench);
    assert_eq!(len(&list, "positions"), 1, "{list}");
    assert!(!planned.stop.is_over());
    assert_eq!(planned.quits_anyway(&mut bench, &list), Ok(()));
    planned.stop.round();
    bench
        .journal
        .wait_durable(bench.journal.durable_seq())
        .unwrap();
    while !planned.stop.is_over() {
        planned.stop.round();
    }
    assert_eq!(mark(&bench).unwrap().0, 1);
}

#[test]
fn t_fsm_319_an_exit_that_runs_is_waited_for_and_never_given_up() {
    for finishes in [true, false] {
        let mut bench = Bench::new();
        let sell = position(&mut bench);
        exit_runs(&mut bench, &sell);
        let planned = Planned::of(&bench);
        let list = planned.begins(&mut bench);
        assert_eq!(list["positions"][0]["protection"], "EXIT_RUNS");

        // None of its orders leaves: the core does not hear that its records are durable.
        for _ in 0..10 {
            bench.advance(2 * SECOND);
            planned.stop.round();
            bench.lap();
        }
        assert!(!planned.stop.is_over());
        assert_eq!(asked(&bench), Value::Null);
        if finishes {
            planned.is_over_soon(&mut bench);
            assert_eq!(mark(&bench), Some((0, 0)));
            continue;
        }
        bench.advance(10 * SECOND);
        for _ in 0..3 {
            planned.stop.round();
            bench.lap();
        }
        let list = asked(&bench);
        assert_eq!(list["positions"][0]["protection"], "EXIT_RUNS", "{list}");
        // Only the answer ends it from here on.
        bench.advance(600 * SECOND);
        planned.stop.round();
        assert!(!planned.stop.is_over());
    }
}

/// The list is empty then, and still only the owner's answer ends the stop.
#[test]
fn t_fsm_319_what_finishes_while_the_owner_is_asked_leaves_the_list_and_ends_nothing() {
    let mut bench = Bench::new();
    let sell = position(&mut bench);
    exit_runs(&mut bench, &sell);
    let planned = Planned::of(&bench);
    planned.begins(&mut bench);
    bench.advance(30 * SECOND);
    for _ in 0..3 {
        planned.stop.round();
        bench.lap();
    }
    let before = asked(&bench);
    assert_eq!(len(&before, "positions"), 1);

    planned.goes_on(&mut bench, LONG);
    let after = asked(&bench);
    assert_eq!(len(&after, "positions"), 0);
    assert_eq!(after["state_known"], true);
    // A shorter list keeps its token.
    assert_eq!(after["token"], before["token"]);
    assert!(!planned.stop.is_over());
    assert_eq!(planned.quits_anyway(&mut bench, &before), Ok(()));
    while !planned.stop.is_over() {
        planned.stop.round();
    }
    assert_eq!(mark(&bench), Some((0, 0)));
}

/// The core was silent, and its answer to that question came later.
#[test]
fn a_list_shows_what_is_open_now_and_not_an_answer_from_before() {
    let mut bench = Bench::new();
    let planned = Planned::of(&bench);
    let OwnerCommand { id, key } = planned.next();
    let ending = Ending::Quit;
    let asks = planned
        .stop
        .request(Request { id, key, ending }, None, || true);
    let refusal = refused(asks.map(|_| ())).unwrap_err();
    assert_eq!(refusal["evidence"]["state_known"], false);
    bench.lap();
    position(&mut bench);
    let list = planned.list(&mut bench);
    assert_eq!(list["state_known"], true);
    assert_eq!((len(&list, "positions"), len(&list, "orders")), (1, 1));
}

#[test]
fn t_api_008_a_token_holds_once_and_for_its_own_list() {
    let mut bench = Bench::new();
    let planned = Planned::of(&bench);
    let again = |bench: &mut Bench, token: &Value| {
        let refusal = planned.ends_in(bench, Ending::Quit, token.as_str());
        refusal.unwrap_err()["evidence"].clone()
    };
    let first = planned.list(&mut bench);
    // A wrong one uses the right one up.
    let second = again(&mut bench, &json!("st_another"));
    assert_ne!(second["token"], first["token"]);
    let third = again(&mut bench, &first["token"]);

    // Something has come to the list since.
    bench.working(CALL);
    let fourth = again(&mut bench, &third["token"]);
    assert_eq!(len(&fourth, "orders"), 1);
    // Something has gone from it, which needs no new answer.
    bench.quote((CALL, "", ""));
    let order_id = bench.core.seats[0].account().at_stop(TsNs(0)).orders[0]
        .shown
        .order_id;
    bench.cancel(1, order_id).unwrap();
    bench.goes_on(3);
    let begun = planned.ends_in(&mut bench, Ending::Quit, fourth["token"].as_str());
    assert_eq!(begun, Ok(()));
}

#[test]
fn t_fsm_320_quit_anyway_needs_the_token_of_the_list_that_is_shown() {
    let mut bench = Bench::new();
    bench.is_modest();
    let planned = Planned::of(&bench);
    planned.begins(&mut bench);
    // Nothing is asked yet, so there is nothing to answer.
    let early = planned.quits_anyway(&mut bench, &json!({"token": "st_1"}));
    assert_eq!(early.unwrap_err()["reason_code"], "PLATFORM_STOPPING");
    bench.loses_the_venue();
    planned.limit_passes(&mut bench);
    let list = asked(&bench);
    assert_eq!(list["venues_not_ready"], json!(["sim"]));
    assert_eq!(list["state_known"], false);

    let wrong = planned.quits_anyway(&mut bench, &json!({"token": "st_1"}));
    let wrong = wrong.unwrap_err();
    assert_eq!(wrong["reason_code"], "STOP_NEEDS_CONFIRMATION");
    assert_eq!(wrong["evidence"]["token"], list["token"]);
    assert_eq!(planned.quits_anyway(&mut bench, &list), Ok(()));
    while !planned.stop.is_over() {
        planned.stop.round();
    }
    assert!(mark(&bench).is_some());
}

/// The owner had been told of the halt before the stop. Nothing of the stop ends it.
#[test]
fn t_fsm_321_keep_running_with_a_latch_is_halted() {
    let mut bench = Bench::new();
    bench.modes.halt(HaltCause::LedgerUnbalancedEntries);
    bench.modes.healthy(HaltCause::LedgerUnbalancedEntries);
    bench.durable();
    let before = bench.modes.latched();
    let planned = Planned::of(&bench);
    planned.begins(&mut bench);
    bench.loses_the_venue();
    planned.limit_passes(&mut bench);
    assert_eq!(asked(&bench)["halt"], Value::Null);
    planned.keeps_running(&mut bench);
    assert_eq!(bench.modes.platform_mode(), PlatformMode::Halted);
    assert_eq!((bench.modes.latched(), before.len()), (before, 1));
    // It is no way to a start that has finished either.
    bench.modes.ready();
    assert_eq!(bench.modes.platform_mode(), PlatformMode::Halted);
}

#[test]
fn t_fsm_322_keep_running_begins_no_entry_and_leaves_what_the_owner_has_set() {
    let mut bench = Bench::new();
    bench.press(true);
    let planned = Planned::of(&bench);
    planned.begins(&mut bench);
    bench.loses_the_venue();
    planned.limit_passes(&mut bench);
    planned.keeps_running(&mut bench);
    assert_eq!(bench.modes.platform_mode(), PlatformMode::Reconciling);
    assert!(bench.may_enter().is_err());
    assert_eq!(asked(&bench), Value::Null);
    // The stop is no more, and the next one begins from its first question.
    planned.goes_on(&mut bench, 3);
    assert!(!planned.stop.is_over());
    let late = planned.answers(&mut bench, json!({"answer": "KEEP_RUNNING"}));
    assert_eq!(late.unwrap_err()["reason_code"], "UNKNOWN_ID");
    bench.modes.ready();
    let still = bench.may_enter().unwrap_err();
    assert_eq!(still.code, ReasonCode::KillSwitch);
    planned.list(&mut bench);
}

/// It is latched as at any other time, and "Keep running" does not take it away.
#[test]
fn t_fsm_324_a_halt_during_the_stop_is_asked_about_and_stays() {
    for is_first in [true, false] {
        let mut bench = Bench::new();
        let halts = |bench: &Bench| bench.modes.halt(HaltCause::LedgerUnbalancedEntries);
        if is_first {
            halts(&bench);
            bench.durable();
        }
        let planned = Planned::of(&bench);
        let list = planned.begins(&mut bench);
        assert_eq!(list["halt"].is_null(), !is_first);
        if is_first {
            // The owner has seen it, so it holds nothing up. It stays in the journal.
            planned.is_over_soon(&mut bench);
            assert_eq!(bench.modes.latched().len(), 1);
            continue;
        }
        halts(&bench);
        planned.limit_passes(&mut bench);
        let list = asked(&bench);
        assert_eq!(list["halt"]["cause"], "ledger_unbalanced_entries", "{list}");
        planned.keeps_running(&mut bench);
        assert_eq!(bench.modes.platform_mode(), PlatformMode::Halted);
    }
}

#[test]
fn a_second_command_ends_nothing_twice_and_changes_no_ending() {
    let mut bench = Bench::new();
    let planned = Planned::of(&bench);
    planned.begins(&mut bench);
    // It needs no token, because the owner has confirmed the list already.
    assert_eq!(planned.ends_in(&mut bench, Ending::Restart, None), Ok(()));
    assert_eq!(planned.ends_in(&mut bench, Ending::Leave, None), Ok(()));
    // One that is sent again has its first answer.
    let OwnerCommand { id: first, key } = planned.next();
    for id in [first, planned.next().id] {
        let ending = Ending::Quit;
        let request = Request { id, key, ending };
        let answer = planned.stop.request(request, None, || true);
        assert_eq!(answer.unwrap(), first);
    }
    planned.is_over_soon(&mut bench);
    assert_eq!(planned.stop.ending(), Some(Ending::Quit));
    let mut records = Reader::open(&bench.temp.0)
        .unwrap()
        .records_after(0)
        .unwrap();
    records.retain(|(_, record)| {
        matches!(
            record.event,
            Event::ModeChanged(ModeChanged::PlannedStop { .. })
        )
    });
    assert_eq!(records.len(), 1);
}

#[test]
fn the_kill_switch_works_until_the_mark_and_is_in_the_journal_before_it() {
    let mut bench = Bench::new();
    let planned = Planned::of(&bench);
    planned.begins(&mut bench);
    planned.stop.round();
    bench.press(true);
    planned.is_over_soon(&mut bench);
    assert_eq!(mark(&bench), Some((0, 0)));
    let stored = Reader::open(&bench.temp.0).unwrap().modes().unwrap();
    assert_eq!(stored.kill_switch, Some(true));
}

/// The commit waits for a lock on the file that somebody else holds.
#[test]
fn quit_anyway_ends_a_stop_whose_journal_hangs() {
    let mut bench = Bench::new();
    let planned = Planned::of(&bench);
    planned.begins(&mut bench);
    let held = hold(&bench.temp.0).unwrap();
    planned.stop.round();
    bench.lap();
    planned.stop.round();
    assert!(!planned.stop.is_over());
    // The computer waits no second for it.
    bench.advance(5 * SECOND);
    planned.stop.round();
    bench.advance(30 * SECOND);
    for _ in 0..3 {
        planned.stop.round();
        bench.lap();
    }
    let list = asked(&bench);
    assert_eq!(list["halt"]["cause"], "journal_append_failures", "{list}");
    assert!(bench.modes.latched().is_empty());
    assert_eq!(planned.quits_anyway(&mut bench, &list), Ok(()));
    planned.stop.round();
    assert!(!planned.stop.is_over());
    bench.advance(5 * SECOND);
    planned.stop.round();
    assert!(planned.stop.is_over());
    // Whoever starts next finds a stop that nobody planned.
    assert_eq!(mark(&bench), None);
    drop(held);
}

/// No lap is made any more.
#[test]
fn quit_anyway_ends_a_stop_whose_core_hangs() {
    let mut bench = Bench::new();
    let planned = Planned::of(&bench);
    planned.begins(&mut bench);
    for _ in 0..4 {
        planned.stop.round();
        // The journal does its work, and only the core hangs.
        bench.written();
        bench.advance(10 * SECOND);
    }
    planned.stop.round();
    let list = asked(&bench);
    assert_eq!(list["state_known"], false);
    assert_eq!(list["halt"]["cause"], "engine_heartbeat_age", "{list}");
    let answer = json!({"answer": "QUIT_ANYWAY", "token": list["token"]});
    let answer: AnswerStop = from_value(answer).unwrap();
    let OwnerCommand { id, key } = planned.next();
    planned.stop.answer(id, key, &answer).unwrap();
    while !planned.stop.is_over() {
        planned.stop.round();
    }
    assert!(mark(&bench).is_some());
}

/// A venue that is not ready is waited for, and it is named once the owner is asked.
#[test]
fn t_fsm_319_a_link_that_is_lost_during_the_stop_is_waited_for() {
    for comes_back in [true, false] {
        let mut bench = Bench::new();
        let planned = Planned::of(&bench);
        planned.begins(&mut bench);
        bench.loses_the_venue();
        planned.goes_on(&mut bench, 20);
        assert!(!planned.stop.is_over());
        assert_eq!(asked(&bench), Value::Null);
        if comes_back {
            // Signed in, and the venue answers no question yet.
            let (venue, change) = (VenueId::Sim, ConnectionChange::SignedIn);
            let event = bench.event(VenueReport::Connection { venue, change });
            bench.core.heard(event).unwrap();
            planned.goes_on(&mut bench, 20);
            assert!(!planned.stop.is_over(), "nobody has compared it");
            assert_eq!(asked(&bench), Value::Null);
            bench.finds_the_venue();
        } else {
            planned.limit_passes(&mut bench);
            let list = asked(&bench);
            assert_eq!(list["venues_not_ready"], json!(["sim"]), "{list}");
            assert_eq!(planned.quits_anyway(&mut bench, &list), Ok(()));
        }
        planned.is_over_soon(&mut bench);
        assert_eq!(mark(&bench), Some((0, 0)));
    }
}

/// Nothing in it belongs to the owner, so the way out waits for no journal.
#[test]
fn a_played_day_ends_also_when_its_mark_does_not_become_durable() {
    let mut bench = Bench::new();
    let mut around = Planned::around(&bench);
    around.is_played = true;
    let planned = Planned::with(around);
    let list = planned.list(&mut bench);
    let left = planned.ends_in(&mut bench, Ending::Leave, list["token"].as_str());
    assert_eq!(left, Ok(()));
    let held = hold(&bench.temp.0).unwrap();
    planned.stop.round();
    bench.lap();
    planned.stop.round();
    assert!(!planned.stop.is_over());
    bench.advance(5 * SECOND);
    planned.stop.round();
    assert!(planned.stop.is_over());
    assert_eq!(asked(&bench), Value::Null);
    drop(held);
}

/// The stop waits for it, or the mark would come before it.
#[test]
fn the_core_says_that_something_waits_to_be_written() {
    let mut bench = Bench::new();
    bench.approved(CALL);
    assert!(bench.core.at_stop().has_unwritten);
    bench.goes_on(5);
    assert!(!bench.core.at_stop().has_unwritten);
}

/// The core says nothing in time, so nobody knows what is open.
#[test]
fn a_core_that_does_not_answer_is_no_core_with_nothing_open() {
    let bench = Bench::new();
    let planned = Planned::of(&bench);
    let OwnerCommand { id, key } = planned.next();
    let request = Request {
        id,
        key,
        ending: Ending::Quit,
    };
    let answer = planned.stop.request(request, None, || true).map(|_| ());
    let list = refused(answer).unwrap_err()["evidence"].clone();
    assert_eq!(list["state_known"], false);
}

/// A decision that is made between the look and the mark is in the next mark.
#[test]
fn the_last_mark_names_what_is_open_when_the_journal_closes() {
    let mut bench = Bench::new();
    let sell = position(&mut bench);
    let planned = Planned::of(&bench);
    planned.begins(&mut bench);
    // The first mark is on its way, and it names the position and its sell.
    for _ in 0..2 {
        planned.stop.round();
        bench.lap();
    }
    bench.at_the_venue(Act::OrderFilled {
        order: sell.order_id,
        fill: Fill {
            qty: Qty::new(sell.terms.qty.get().into()),
            px: px("4.60"),
        },
    });
    bench.durable();
    planned.is_over_soon(&mut bench);
    assert_eq!(mark(&bench), Some((0, 0)));
}

/// What the owner had not placed is an exit, whatever it is for.
#[test]
fn an_exit_that_begins_after_the_acceptance_is_waited_for() {
    let mut bench = Bench::new();
    let sell = position(&mut bench);
    let planned = Planned::of(&bench);
    planned.begins(&mut bench);
    exit_runs(&mut bench, &sell);
    for _ in 0..5 {
        planned.stop.round();
        bench.lap();
    }
    assert!(!planned.stop.is_over());
    planned.is_over_soon(&mut bench);
    assert_eq!(mark(&bench), Some((0, 0)));
}
/// Scenario 99 (26 §2), Quit and Restart, each with a covered position and a working entry: the list
/// is shown first, and a confirmed stop cancels the entry, leaves the target and refuses new exposure.
/// The shell's three ways to Quit lead to this same call (`desktop/src/lifecycle/quit.rs`).
#[test]
fn scenario_99_quit_and_restart_with_a_covered_position_and_a_working_entry_ask_first() {
    for ending in [Ending::Quit, Ending::Restart] {
        let mut bench = Bench::new();
        bench.is_modest();
        let sell = position(&mut bench);
        let entry = bench.working(OTHER);
        let planned = Planned::of(&bench);
        let refusal = planned.ends_in(&mut bench, ending.clone(), None);
        let list = refusal.unwrap_err()["evidence"].clone();
        // A simulated account: what stands with the engine ends with it, and the stop cancels the entry all the same.
        assert_eq!(list["positions"][0]["protection"], "WITH_ENGINE", "{list}");
        let at_stop = |side: &str| {
            let orders = list["orders"].as_array().unwrap();
            let order = orders.iter().find(|order| order["side"] == side);
            order.map(|order| order["at_stop"].clone())
        };
        assert_eq!(at_stop("SELL"), Some(json!("ENDS")), "{list}");
        assert_eq!(at_stop("BUY"), Some(json!("ENDS")), "{list}");
        assert_eq!(bench.state(entry), Some(OrderState::Acked));
        let token = list["token"].as_str();
        assert_eq!(planned.ends_in(&mut bench, ending.clone(), token), Ok(()));
        no_entry(&mut bench);
        planned.is_over_soon(&mut bench);
        assert_eq!(bench.state(entry), Some(OrderState::Cancelled));
        assert_eq!(bench.state(sell.order_id), Some(OrderState::Acked));
        assert_eq!(mark(&bench), Some((1, 1)));
        assert_eq!(planned.stop.ending(), Some(ending));
    }
}
/// Scenario 99: a price that moves is no change of the list, and a quantity that grows is one.
#[test]
fn scenario_99_a_price_keeps_the_token_and_a_larger_quantity_asks_again() {
    let mut bench = Bench::new();
    bench.working(CALL);
    let planned = Planned::of(&bench);
    let list = planned.list(&mut bench);
    bench.quote((CALL, "9.00", "9.10"));
    bench.goes_on(3);
    let begun = planned.ends_in(&mut bench, Ending::Quit, list["token"].as_str());
    assert_eq!(begun, Ok(()), "a price is no part of the list");
    let mut bench = Bench::new();
    let entry = bench.approved(CALL);
    let entered = bench.last_created();
    assert!(entered.terms.qty.get() >= 3);
    bench.durable();
    bench.lap();
    let fills = |bench: &mut Bench| {
        let fill = Fill {
            qty: Qty::new(1),
            px: px("3.60"),
        };
        bench.at_the_venue(Act::OrderFilled { order: entry, fill });
        bench.durable();
        bench.lap();
    };
    fills(&mut bench);
    let planned = Planned::of(&bench);
    let shown = planned.list(&mut bench);
    fills(&mut bench);
    let again = planned.ends_in(&mut bench, Ending::Quit, shown["token"].as_str());
    let evidence = again.unwrap_err()["evidence"].clone();
    assert_eq!(evidence["positions"][0]["qty"], "2", "{evidence}");
    assert_ne!(evidence["token"], shown["token"]);
    let next = planned.ends_in(&mut bench, Ending::Quit, evidence["token"].as_str());
    assert_eq!(next, Ok(()));
}

//! The window before the last close of a contract (13 §5d), through the one entry of the account.
//!
//! Every trade here buys at 1.20 and wants 1.50 for it. Its window opens 15 minutes before the
//! close of its contract, and no rule of its shield has fired by then.

use super::create::of_a_strategy;
use super::ladder::{Leaving, MINUTE};
use super::ledger::{SECOND, heard_of};
use super::others::{owners_end, owners_sell};
use super::owner_exit::{ends_under_a_watch, flattens, limits, sets, with_the_owners};
use super::shield::{day, guarded};
use super::trade::{NOTHING, fill, in_contract};
use super::*;
use intellect_core::enums::Shield as Kind;
use intellect_core::trading_types::{StandingExits, TradeState};

const DAY_S: u32 = 24 * 3_600;
const OPENS: i64 = CLOSE - 15 * MINUTE;
const SPX_CALL: &str = "SPXW:SPX:20261112:5900:C";
const USER_MANAGED: Policy = Policy::UserManaged { with_target: false };

/// The Day Shield whose times are longer than the day.
pub(super) fn patient(version: u64, kind: Kind) -> ShieldSettings {
    let never = Duration::from_secs(24 * 3_600);
    ShieldSettings {
        time_stop: never,
        max_hold: never,
        ..day(version, kind)
    }
}

/// Holds 10, and their target works. It is order number 2.
fn holding() -> Leaving {
    with_a_window(guarded(patient))
}

fn with_a_window(mut trade: Leaving) -> Leaving {
    trade.desk.window = |_| 15 * MINUTE;
    trade.desk.timeouts = vec![(1, DAY_S)];
    trade
}

/// An entry of the engine whose strategy lets it wait for longer than the day.
fn of_a_patient_strategy() -> Entry {
    let mut patient = of_a_strategy();
    if let Entry::Strategy { proposal, .. } = &mut patient {
        proposal.entry.timeout_s = DAY_S;
    }
    patient
}

fn at(trade: &mut Leaving, time: i64) -> Vec<String> {
    trade.desk.now = time;
    trade.waits(0)
}

/// An entry of the engine for 10 that works, in this contract.
fn buying(contract: &'static str) -> Leaving {
    let mut trade = with_a_window(Leaving::new());
    trade.desk.shield = patient;
    trade.desk.contract = contract;
    let mut entry_of_the_engine = of_a_patient_strategy();
    let Entry::Strategy { proposal, .. } = &mut entry_of_the_engine else {
        panic!("a strategy has it");
    };
    proposal.contract = contract.parse().unwrap();
    trade.does(entry(Intent {
        entry: entry_of_the_engine,
        ..intent(10)
    }));
    trade.arrives(1);
    trade
}

fn buys(trade: &mut Leaving, id: &str, qty: i64) -> Vec<String> {
    trade.does(heard_of(ExecutionReport {
        contract: in_contract(trade.desk.contract),
        ..fill(1, id, qty, 120, 1)
    }))
}

/// Why another entry of the engine is refused, when it is.
fn refusal(trade: &Leaving, entry_of: Entry) -> Option<Reason> {
    let mut trade = trade.copy();
    let intent = Intent {
        entry: entry_of,
        expires_at: TsNs(START + trade.desk.now + SECOND),
        ..intent(10)
    };
    let step = trade.desk.step(entry(intent));
    match step.refused {
        None => None,
        Some(Refusal::Because(reason)) => {
            assert!(reason.fits_schema(), "{reason:?}");
            Some(reason)
        }
        other => panic!("{other:?}"),
    }
}

fn is_refused(trade: &Leaving) -> bool {
    let reason = refusal(trade, of_a_strategy());
    let window = |reason: Reason| reason.code == ReasonCode::TradeWindowClosed;
    reason.is_some_and(window)
}

fn left_to_the_owner(trade: &Leaving) -> bool {
    trade.desk.account.is_left_to_the_owner(trade.trade())
}

const CLEARS: [&str; 2] = ["cancel 2 STOP_LADDER", "CLEARING RUNG0"];

#[test]
fn the_window_sells_what_the_engine_manages_from_its_first_moment_on() {
    let mut trade = holding();
    assert_eq!(at(&mut trade, OPENS - 1), NOTHING);
    assert_eq!(at(&mut trade, OPENS), CLEARS);
    let stands = StandingExits {
        stop: Some(StopExit::LiquidationWindow),
        ..StandingExits::default()
    };
    assert_eq!(trade.protection().exits, stands);
    assert_eq!(trade.trade_state(), TradeState::Exiting);
    trade.bids(100);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 0.98", "RUNG0"]);
    let purpose = trade.order(3).created().purpose;
    let mark = OrderMark::LiquidationWindow;
    assert_eq!(purpose, OrderPurpose::Exit(mark));
    assert!(!left_to_the_owner(&trade));

    // PROTECTION_ONLY is closed too.
    let mut trade = holding();
    sets(&mut trade, Policy::ProtectionOnly);
    assert_eq!(at(&mut trade, OPENS), CLEARS);

    // A rule of the shield that is breached at the same moment names the exit.
    let mut trade = holding();
    trade.desk.now = OPENS;
    assert_eq!(trade.bids(48), CLEARS);
    assert_eq!(trade.exit().stop(), Some(StopExit::HardStop));
}

/// REQ-CFG-005: the version that the trade was made under, whatever holds now.
#[test]
fn the_window_goes_by_the_version_of_the_trade() {
    let mut trade = holding();
    trade.desk.window = |version| if version == 43 { MINUTE } else { 60 * MINUTE };
    assert_eq!(at(&mut trade, CLOSE - MINUTE - 1), NOTHING);
    assert_eq!(at(&mut trade, CLOSE - MINUTE), CLEARS);

    // Two trades in one contract, each under a version of its own.
    let mut trade = holding();
    trade.desk.window = |version| if version == 43 { MINUTE } else { 60 * MINUTE };
    let mut of_another = of_a_patient_strategy();
    let Entry::Strategy { proposal, .. } = &mut of_another else {
        panic!("a strategy has it");
    };
    proposal.config = ConfigVersion::of(44, b"{}");
    trade.does(entry(Intent {
        entry: of_another,
        ..intent(10)
    }));
    trade.arrives(3);
    let cancel = ["cancel 3 TRADE_WINDOW_CLOSED"];
    assert_eq!(at(&mut trade, CLOSE - 60 * MINUTE), cancel);
    assert_eq!(trade.waits(SECOND), NOTHING);
    assert!(trade.desk.account.exit(trade.trade()).is_none());
}

/// 13 §5d: the owner alone can close it, so the owner has to know.
#[test]
fn the_window_leaves_to_the_owner_what_the_owner_manages() {
    let mut trade = with_a_window(Leaving::covered(10, 10));
    at(&mut trade, OPENS - 1);
    assert!(!left_to_the_owner(&trade));
    assert_eq!(at(&mut trade, OPENS), NOTHING);
    assert!(left_to_the_owner(&trade));
    // One that is handed back inside the window is sold at once, which is said before it.
    let foreseen = trade.desk.account.hand_back(trade.trade());
    let mut handed_back = trade.copy();
    assert_eq!(sets(&mut handed_back, Policy::SystemManaged), CLEARS);
    let mark = handed_back.exit().mark();
    assert_eq!(foreseen, Some(HandBack { due: Some(mark) }));
    assert!(!left_to_the_owner(&handed_back));
    // One that holds nothing any more is nobody's.
    trade.fills(2, "S", 10);
    assert!(!left_to_the_owner(&trade));

    // And one that is taken over inside it is sold no further.
    let mut trade = holding();
    at(&mut trade, OPENS);
    trade.leaves();
    trade.is_cancelled(2, 0);
    let ends = ["cancel 3 OWNER_TAKES_OVER", "DONE"];
    trade.arrives(3);
    assert_eq!(sets(&mut trade, USER_MANAGED), ends);
    assert!(left_to_the_owner(&trade));
    // No rule of its shield is due, so it is the window alone that would sell it.
    let due = Some(OrderMark::LiquidationWindow);
    let foreseen = trade.desk.account.hand_back(trade.trade());
    assert_eq!(foreseen, Some(HandBack { due }));
    // After the close nothing is sold any more.
    let mut late = trade.copy();
    at(&mut late, CLOSE);
    assert_eq!(late.desk.account.hand_back(late.trade()), None);
    let before = trade.desk.now;
    at(&mut trade, before + SECOND);
    sets(&mut trade, Policy::SystemManaged);
    assert_eq!(trade.exit().mark(), OrderMark::LiquidationWindow);
}

/// The window only sells, so nothing is said about a short.
#[test]
fn a_short_is_not_sold_by_a_hand_back() {
    let mut trade = with_a_window(Leaving::short());
    trade.is_cancelled(3, 2);
    sets(&mut trade, USER_MANAGED);
    at(&mut trade, OPENS);
    assert_eq!(trade.desk.account.hand_back(trade.trade()), None);
}

/// Only a class that ends in cash can be held for that, and only when the version of its strategy
/// says so.
#[test]
fn the_window_leaves_what_is_held_until_the_settlement() {
    let with_the_target_of = |contract, holds| {
        let mut trade = buying(contract);
        trade.desk.holds = holds;
        assert_eq!(buys(&mut trade, "A", 4), ["sell 4 at 1.50"]);
        trade.arrives(2);
        trade
    };
    let version = Some(DefinitionVersion::FIRST);
    let mut held = with_the_target_of(SPX_CALL, version);
    assert_eq!(at(&mut held, OPENS), NOTHING);
    // Its entry works on, and its rules and its target too.
    assert_eq!(held.order(1).wanted_dead_by(), None);
    assert_eq!(buys(&mut held, "B", 2), ["lower 2 to 6 at 1.50"]);
    assert!(!left_to_the_owner(&held));
    // Nor would the window sell it after a hand-back.
    let mut taken = held.copy();
    sets(&mut taken, USER_MANAGED);
    let foreseen = taken.desk.account.hand_back(taken.trade());
    assert!(foreseen.is_none_or(|it| it.due.is_none()), "{foreseen:?}");
    let contract = SPX_CALL.parse().unwrap();
    let now = TsNs(START + held.desk.now);
    let quote = ladder::bid_of(48, Some(now), now);
    held.does(What::Quote { contract, quote });
    assert_eq!(held.exit().stop(), Some(StopExit::HardStop));

    let sold = ["cancel 2 STOP_LADDER", "cancel 1 TRADE_WINDOW_CLOSED"];
    for (contract, holds) in [(SPX_CALL, None), (CONTRACT, version)] {
        let mut trade = with_the_target_of(contract, holds);
        let mut said = at(&mut trade, OPENS);
        assert_eq!(said.pop().unwrap(), "CLEARING RUNG0", "{contract}");
        said.sort_by_key(|it| it.contains("TRADE_WINDOW"));
        assert_eq!(said, sold, "{contract}");
    }

    // One that the owner has opened is of no strategy, so nothing says that it is held.
    let mut trade = with_a_window(Leaving::new());
    trade.desk.shield = patient;
    trade.desk.contract = SPX_CALL;
    trade.desk.holds = version;
    let mut of_the_owner = intent(10);
    let Entry::Manual { ticket, .. } = &mut of_the_owner.entry else {
        panic!("the owner opens it");
    };
    ticket.contract = SPX_CALL.parse().unwrap();
    trade.does(entry(of_the_owner));
    trade.arrives(1);
    buys(&mut trade, "A", 4);
    sets(&mut trade, Policy::SystemManaged);
    at(&mut trade, OPENS);
    let window = Some(StopExit::LiquidationWindow);
    assert_eq!(trade.exit().stop(), window);
}

/// T-FSM-341: every entry of what the window sells is cancelled until it is dead, and what it buys
/// before that is sold too.
#[test]
fn t_fsm_341_an_entry_that_rests_is_cancelled_until_it_is_dead() {
    let mut trade = buying(CONTRACT);
    assert_eq!(at(&mut trade, OPENS - 1), NOTHING);
    let cancel = ["cancel 1 TRADE_WINDOW_CLOSED"];
    assert_eq!(at(&mut trade, OPENS), cancel);
    trade.leaves();
    trade.is_said(1, ReportedStatus::CancelRefused, 0);
    trade.is_there(1, 0);
    assert_eq!(trade.waits(RUNG_INTERVAL - 1), NOTHING);
    assert_eq!(trade.waits(1), cancel);
    trade.leaves();
    trade.bids(100);
    // No target comes first.
    assert_eq!(buys(&mut trade, "A", 4), ["sell 4 at 0.98", "RUNG0"]);
    assert_eq!(trade.is_cancelled(1, 4), NOTHING);
    trade.arrives(2);
    assert_eq!(trade.fills(2, "S", 4), ["DONE"]);

    // One that has ended is asked for nothing, also while it is watched. `waits` sees that nothing
    // is refused.
    let mut trade = buying(CONTRACT);
    ends_under_a_watch(&mut trade, 1);
    assert_eq!(at(&mut trade, OPENS), NOTHING);

    // That of another trade in the same contract stays.
    let mut trade = holding();
    trade.does(entry(intent(10)));
    trade.arrives(3);
    assert_eq!(at(&mut trade, OPENS), CLEARS);
    assert_eq!(trade.order(3).wanted_dead_by(), None);
}

/// One that nobody knows about is cancelled as soon as it is found.
#[test]
fn t_fsm_341_an_entry_that_is_lost_is_cancelled_when_it_is_found() {
    let mut trade = with_a_window(Leaving::new());
    trade.does(entry(Intent {
        entry: of_a_patient_strategy(),
        ..intent(10)
    }));
    trade.leaves();
    trade.waits(ACK_TIMEOUT);
    assert_eq!(at(&mut trade, OPENS), NOTHING);
    let cancel = ["cancel 1 TRADE_WINDOW_CLOSED"];
    assert_eq!(trade.is_there(1, 0), cancel);
    // After a restart it is wanted dead again.
    trade.restarts();
    assert_eq!(trade.is_there(1, 0), cancel);
}

/// The entry of the owner's own trade works on: the window would not sell what it buys.
#[test]
fn t_fsm_341_an_entry_whose_position_stays_is_left_to_work() {
    let mut trade = with_a_window(Leaving::new());
    trade.enters(10, None);
    assert_eq!(at(&mut trade, OPENS), NOTHING);
    // The owner gives the trade to the engine, and takes it back before the cancel has left.
    let cancel = ["cancel 1 TRADE_WINDOW_CLOSED"];
    assert_eq!(sets(&mut trade, Policy::SystemManaged), cancel);
    let mut sent = trade.copy();
    let late = trade.held.remove(0);
    assert_eq!(sets(&mut trade, USER_MANAGED), NOTHING);
    assert_eq!(trade.desk.step(What::Release(late)).commands, []);
    assert_eq!(trade.order(1).wanted_dead_by(), None);

    // One that has left is not taken back, and does not come again after a refusal.
    sent.leaves();
    sets(&mut sent, USER_MANAGED);
    sent.is_said(1, ReportedStatus::CancelRefused, 0);
    sent.is_there(1, 0);
    assert_eq!(sent.waits(MINUTE), NOTHING);
}

/// 13 §5d, "No entry that the window would sell at once".
#[test]
fn no_entry_is_made_for_what_the_window_would_sell_at_once() {
    let mut trade = holding();
    at(&mut trade, OPENS - 1);
    assert!(!is_refused(&trade));
    at(&mut trade, OPENS);
    assert!(is_refused(&trade));
    assert_eq!(refusal(&trade, intent(10).entry), None);

    // The re-check before dispatch asks once more: here the window has opened in between.
    let mut trade = with_a_window(Leaving::new());
    trade.desk.now = OPENS - 1;
    trade.does(entry(Intent {
        entry: of_a_patient_strategy(),
        expires_at: TsNs(START + CLOSE),
        ..intent(10)
    }));
    let mut in_time = trade.copy();
    assert_eq!(in_time.leaves(), NOTHING);
    assert_eq!(in_time.order(1).state(), OrderState::Submitting);
    trade.desk.now = OPENS;
    let not_sent = ["not sent 1 TRADE_WINDOW_CLOSED"];
    assert_eq!(trade.leaves(), not_sent);
}

/// 13 §5c, points 3 and 4.
#[test]
fn t_fsm_294_the_opening_of_the_window_replaces_the_owners_order() {
    let mut trade = with_a_window(with_the_owners(guarded(patient)));
    assert_eq!(at(&mut trade, OPENS - 1), NOTHING);
    let clears = ["cancel 3 STOP_LADDER", "CLEARING RUNG0"];
    assert_eq!(at(&mut trade, OPENS), clears);
    let by_the_window = NotClosed::ReplacedTheOwners(StopExit::LiquidationWindow);
    assert_eq!(trade.exit().not_closed(), Some(by_the_window));

    // One that is ordered inside the window rests, and the ladder runs when it ends.
    trade.leaves();
    trade.bids(100);
    trade.is_cancelled(3, 0);
    trade.arrives(4);
    let clears = ["cancel 4 STOP_LADDER", "CLEARING OWNER_ORDER"];
    assert_eq!(limits(&mut trade, 130), clears);
    trade.leaves();
    trade.is_cancelled(4, 0);
    trade.arrives(5);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    trade.bids(100);
    let goes_on = ["sell 10 at 0.98", "RUNG0"];
    assert_eq!(trade.is_cancelled(5, 0), goes_on);
}

/// Once more, and only once.
#[test]
fn t_fsm_288_the_window_starts_an_exit_that_was_rejected_for_good_once_more() {
    let mut trade = holding();
    trade.bids(48);
    trade.leaves();
    trade.is_cancelled(2, 0);
    trade.leaves();
    // Rejected for good: the market order comes, and then the exit ends.
    let for_good = RejectClass::Permanent;
    assert_eq!(
        trade.is_rejected(3, for_good),
        ["sell 10 at the market", "MKT"]
    );
    trade.leaves();
    assert_eq!(trade.is_rejected(4, for_good), ["ENDED"]);
    assert_eq!(at(&mut trade, OPENS - 1), NOTHING);
    let again = ["sell 10 at the market", "MKT"];
    assert_eq!(at(&mut trade, OPENS), again);
    let mark = OrderMark::LiquidationWindow;
    assert_eq!(trade.order(5).created().purpose, OrderPurpose::Exit(mark));
    trade.leaves();
    assert_eq!(trade.is_rejected(5, for_good), ["ENDED"]);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    assert_eq!(trade.stood(), "ENDED");

    // Two stops have stood since the last record of the shield, and the later one is what a restart
    // finds. So the hard stop is decided anew when it replaces the owner's order, with a record of
    // its own.
    let said = |trade: &Leaving| {
        let all = trade.desk.journal.iter();
        let is_its = |it: &&Record| matches!(it.event, Event::ShieldStateChanged(_));
        all.filter(is_its).count()
    };
    let before = said(&trade);
    trade.restarts();
    limits(&mut trade, 130);
    assert_eq!(said(&trade), before);
    trade.bids(48);
    assert_eq!(said(&trade), before + 1);
    assert_eq!(trade.exit().stop(), Some(StopExit::HardStop));
}

/// An exit that ended inside the window is not started again by it (08 T-FSM-288), so a hand-back
/// there is not said to sell at once (19 §4).
#[test]
fn t_fsm_288_a_hand_back_is_not_said_to_sell_what_ended_inside_the_window() {
    let mut trade = holding();
    assert_eq!(at(&mut trade, OPENS), CLEARS);
    trade.leaves();
    trade.is_cancelled(2, 0);
    trade.arrives(3);
    let ends = ["cancel 3 OWNER_TAKES_OVER", "DONE"];
    assert_eq!(sets(&mut trade, USER_MANAGED), ends);
    trade.leaves();
    trade.is_cancelled(3, 0);
    assert_eq!(flattens(&mut trade), ["sell 10 at the market", "MKT"]);
    trade.leaves();
    assert_eq!(trade.is_rejected(4, RejectClass::Permanent), ["ENDED"]);
    trade.waits(SECOND);
    assert_eq!(trade.desk.account.hand_back(trade.trade()), None);
    assert_eq!(sets(&mut trade, Policy::SystemManaged), NOTHING);
    assert_eq!(trade.stood(), "ENDED");
}
/// The first rung of the hard stop waits for its record, and the owner has a sell for all of it at
/// the broker. So the rung is withdrawn, and its one try waits for room.
fn is_withdrawn(trade: &mut Leaving, number: &str) {
    trade.does(owners_sell(number, 10));
    trade.waits(100 * MS);
    assert!(trade.stood().starts_with("HELD "), "{}", trade.stood());
}

/// The window opens between the refusal and the one try of a running exit. It gives no second one.
#[test]
fn t_fsm_370_the_window_that_opens_before_the_one_try_leaves_it_as_it_is() {
    let mut trade = holding();
    trade.desk.now = OPENS - SECOND;
    trade.bids(48);
    trade.leaves();
    trade.is_cancelled(2, 0);
    is_withdrawn(&mut trade, "501");
    let held = trade.stood().to_owned();
    assert_eq!(at(&mut trade, OPENS), NOTHING);
    assert_eq!(trade.stood(), held);
    let ends = owners_end("501", ReportedStatus::Cancelled, 0);
    assert_eq!(trade.does(ends), ["sell 10 at 0.46", "RUNG0"]);
    is_withdrawn(&mut trade, "502");
    trade.does(owners_end("502", ReportedStatus::Cancelled, 0));
    assert_eq!(trade.waits(MINUTE), NOTHING);
    assert!(trade.stood().starts_with("HELD RUNG0"));
}

/// The window starts a rejected exit once more, and then its order is refused. The try is there,
/// because the orders before it had left, and it is no second start.
#[test]
fn t_fsm_288_and_370_the_order_that_the_window_starts_has_its_one_try() {
    let mut trade = holding();
    trade.bids(48);
    trade.leaves();
    trade.is_cancelled(2, 0);
    trade.leaves();
    trade.is_rejected(3, RejectClass::Permanent);
    trade.leaves();
    assert_eq!(trade.is_rejected(4, RejectClass::Permanent), ["ENDED"]);
    let started = ["sell 10 at the market", "MKT"];
    assert_eq!(at(&mut trade, OPENS), started);
    is_withdrawn(&mut trade, "501");
    let ends = owners_end("501", ReportedStatus::Cancelled, 0);
    assert_eq!(trade.does(ends), started);
    trade.last_leaves();
    assert_eq!(trade.is_rejected(6, RejectClass::Permanent), ["ENDED"]);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    assert_eq!(trade.stood(), "ENDED");
}

/// A stop that runs goes on as it is, and the window stands beside it.
#[test]
fn the_window_does_not_begin_an_exit_anew_that_runs() {
    let mut trade = holding();
    trade.desk.now = OPENS - 1;
    trade.bids(48);
    trade.leaves();
    trade.is_cancelled(2, 0);
    trade.arrives(3);
    assert_eq!(at(&mut trade, OPENS), NOTHING);
    assert_eq!(trade.stood(), "RUNG0");
    assert_eq!(trade.exit().stop(), Some(StopExit::HardStop));
    let mut trade = holding();
    trade.bids(100);
    flattens(&mut trade);
    assert_eq!(at(&mut trade, OPENS), NOTHING);
    assert!(trade.protection().exits.flatten);
}

/// The clock of the wall can be set back. What has begun to be sold is not given a target again.
#[test]
fn the_window_stays_open_when_the_clock_is_set_back() {
    let mut trade = holding();
    trade.desk.now = OPENS;
    trade.waits(0);
    trade.bids(100);
    trade.leaves();
    trade.is_cancelled(2, 0);
    trade.arrives(3);
    // A limit exit of the owner's inside the window, and the clock before it.
    trade.desk.now = OPENS - MINUTE;
    assert!(is_refused(&trade));
    limits(&mut trade, 130);
    trade.leaves();
    trade.is_cancelled(3, 0);
    trade.arrives(4);
    trade.bids(100);
    let goes_on = ["sell 10 at 0.98", "RUNG0"];
    assert_eq!(trade.is_cancelled(4, 0), goes_on);
    // Nor is the contract bought again when all of it is sold.
    trade.arrives(5);
    trade.fills(5, "S", 10);
    assert!(is_refused(&trade));

    // What an entry buys then is sold, and gets no target first.
    let mut trade = buying(CONTRACT);
    at(&mut trade, OPENS);
    trade.leaves();
    trade.desk.now = OPENS - MINUTE;
    trade.bids(100);
    let sells = ["sell 4 at 0.98", "RUNG0"];
    assert_eq!(buys(&mut trade, "A", 4), sells);
}

/// Inside the window the position goes to the ladder and never to a target first.
#[test]
fn t_fsm_298_an_engine_that_starts_inside_the_window_sells() {
    let mut trade = holding();
    trade.desk.now = OPENS;
    assert_eq!(
        trade.restarts(),
        ["HELD RUNG0 MARKET_SELL_REFUSED_LIVE_SELL"]
    );
    assert_eq!(trade.is_there(2, 0), CLEARS);

    // One that has a rung there already: the exit is decided anew, and the rung is dead first.
    let mut trade = holding();
    at(&mut trade, OPENS);
    trade.bids(100);
    trade.leaves();
    trade.is_cancelled(2, 0);
    trade.arrives(3);
    trade.restarts();
    trade.bids(100);
    let clears = ["cancel 3 STOP_LADDER", "CLEARING RUNG0"];
    assert_eq!(trade.is_there(3, 0), clears);
    trade.leaves();
    assert_eq!(trade.is_cancelled(3, 0), ["sell 10 at 0.98", "RUNG0"]);
}

/// What ended inside the window is not started again by it (13 §5d), but a restart forgets the
/// permanent rejection and the one start of the window (ADR-0041 P21): the window, judged again
/// (08 T-FSM-298), starts the exit once more, and once.
#[test]
fn t_fsm_298_a_restart_inside_the_window_starts_once_more_what_ended_there() {
    let mut trade = holding();
    assert_eq!(at(&mut trade, OPENS), CLEARS);
    trade.leaves();
    let at_the_market = ["sell 10 at the market", "MKT"];
    assert_eq!(trade.is_cancelled(2, 0), at_the_market);
    trade.leaves();
    let for_good = RejectClass::Permanent;
    assert_eq!(trade.is_rejected(3, for_good), ["ENDED"]);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    assert_eq!(trade.restarts(), at_the_market);
    let mark = OrderMark::LiquidationWindow;
    assert_eq!(trade.order(4).created().purpose, OrderPurpose::Exit(mark));
    trade.leaves();
    assert_eq!(trade.is_rejected(4, for_good), ["ENDED"]);
    assert_eq!(trade.waits(MINUTE), NOTHING);
}
/// The owner's order came after the window had opened, so the same window does not cancel it when
/// the engine starts again.
#[test]
fn t_fsm_298_the_window_that_stood_before_the_owners_order_does_not_cancel_it() {
    let mut trade = holding();
    at(&mut trade, OPENS);
    limits(&mut trade, 130);
    trade.leaves();
    trade.is_cancelled(2, 0);
    trade.arrives(3);
    trade.restarts();
    assert_eq!(trade.is_there(3, 0), NOTHING);
    assert_eq!(trade.stood(), "OWNER_ORDER");
    let over = NotClosed::OverAStop(StopExit::LiquidationWindow);
    assert_eq!(trade.exit().not_closed(), Some(over));

    // With a clock that is set back the window looks closed, and the target comes when it ends.
    let mut set_back = trade.copy();
    set_back.desk.now = OPENS - MINUTE;
    set_back.restarts();
    set_back.is_there(3, 0);
    assert_eq!(set_back.exit().stop(), None);
    set_back.bids(100);
    let target = ["sell 10 at 1.50", "DONE"];
    assert_eq!(set_back.is_cancelled(3, 0), target);
}

/// 11 §1: a contract without a calendar is not tradeable, so nothing is sold. As soon as the
/// calendar is there again the window sells.
#[test]
fn the_window_waits_while_the_calendar_is_lost() {
    let mut trade = holding();
    trade.desk.closed = Some(Closed {
        ended: None,
        next_open: None,
    });
    assert_eq!(at(&mut trade, OPENS), NOTHING);
    assert!(trade.desk.account.exit(trade.trade()).is_none());
    trade.desk.closed = None;
    assert_eq!(trade.waits(SECOND), CLEARS);
}

/// 13 §5d, "Not closed at the calendar close".
#[test]
fn the_window_is_over_at_the_last_close() {
    let mut trade = holding();
    at(&mut trade, OPENS);
    trade.leaves();
    trade.is_cancelled(2, 0);
    trade.arrives(3);
    assert_eq!(at(&mut trade, CLOSE), ["DONE"]);
    let closed = Some(NotClosed::SessionClosed);
    assert_eq!(trade.exit().not_closed(), closed);
    assert_eq!(trade.waits(MINUTE), NOTHING);

    // An engine that did not run in the window sells nothing after it.
    let mut trade = holding();
    trade.desk.now = CLOSE;
    trade.restarts();
    assert_eq!(trade.waits(MINUTE), NOTHING);
    assert_eq!(trade.orders.len(), 2);
}

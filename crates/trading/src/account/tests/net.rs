//! The net under the rows (13 §6): what covers a position by the facts, when the owner has been
//! told, and that the net sends nothing.
//!
//! The planted fault is a command that nobody releases. Every row still says that a sell is on its
//! way, and no state can find out that it is not.

use super::ladder::Leaving;
use super::ledger::SECOND;
use super::owner_exit::{flattening, flattens, limits, sets, stopping, with_the_owners};
use super::protection::{Guarded, manual_of, rejection_of};
use super::shield::{day, guarded, night_begins, over_night};
use super::*;
use intellect_core::trading_types::ProtectionState;

/// The critical limit of 20.
const LIMIT: i64 = 2 * SECOND;
const TICK: i64 = 100 * MS;
const NOT_PROTECTED: Policy = Policy::UserManaged { with_target: false };
const WITH_A_TARGET: Policy = Policy::UserManaged { with_target: true };
const MINUTE: i64 = 60 * SECOND;
const HOUR: i64 = 60 * MINUTE;

impl Desk {
    /// What the net says: of how many held contracts how many are not covered.
    fn unexplained(&self) -> Vec<(u32, u32)> {
        let all = self.account.open_gaps();
        let all = all.filter(|it| it.waits_for.is_none());
        all.map(|it| (it.held, it.uncovered)).collect()
    }

    /// What is missing for the sells that wait for longer than the limit.
    fn waiting(&self) -> Vec<Reason> {
        let all = self.account.open_gaps();
        all.filter_map(|it| it.waits_for.clone()).collect()
    }

    fn without_cover(&self) -> i64 {
        let time = self.account.longest_without_cover();
        i64::try_from(time.as_nanos()).unwrap()
    }

    /// Time passes as in the running core, and nothing comes in. Gives what was made of it.
    fn goes_by(&mut self, time: i64) -> Vec<Step> {
        let end = self.now + time;
        let mut steps = Vec::new();
        while self.now < end {
            let step = self.wait(TICK.min(end - self.now));
            if !step.records.is_empty() || !step.commands.is_empty() {
                steps.push(step);
            }
        }
        steps
    }
}

fn blocked() -> Reason {
    let text = |text: &str| EvidenceValue::Text(text.to_owned());
    let evidence = [
        ("contract", text(CONTRACT)),
        ("missing", text("order_unknown")),
    ];
    Reason::new(ReasonCode::ProtectionStateUnknown, evidence)
}

/// A buy of the owner that is approved now.
fn approved(desk: &Desk) -> Intent {
    Intent {
        expires_at: TsNs(START + desk.now + APPROVED_FOR),
        ..manual_of(1, None)
    }
}

fn refusal(reason: Reason) -> Option<Refusal> {
    Some(Refusal::Because(reason))
}

#[test]
fn scenario_92_a_position_that_no_row_sees_uncovered_is_told_and_nothing_is_sent() {
    let mut trade = Guarded::obligated();
    assert_eq!(trade.desk.goes_by(LIMIT), []);
    assert_eq!(trade.desk.unexplained(), []);
    assert_eq!(trade.desk.without_cover(), LIMIT);
    // One tick over the limit, and not later.
    assert_eq!(trade.desk.goes_by(TICK), []);
    assert_eq!(trade.desk.unexplained(), [(4, 4)]);
    assert_eq!(trade.desk.goes_by(60 * SECOND), []);
    assert_eq!(trade.desk.without_cover(), LIMIT + TICK + 60 * SECOND);

    // It is over by its own facts, at once.
    trade.leaves();
    assert_eq!(trade.desk.unexplained(), []);
    assert_eq!(trade.desk.without_cover(), 0);
}

/// 16 §7: nothing new is bought in the contract, by a new order, by one that waits to leave and by
/// a larger one. Another contract is free.
#[test]
fn scenario_92_the_contract_is_blocked_until_the_position_is_covered() {
    let mut trade = Guarded::obligated();
    let entry_id = trade.orders[0];
    trade.desk.goes_by(LIMIT);
    let buys = entry(approved(&trade.desk));
    let step = trade.desk.step(buys);
    assert_eq!(step.refused, None);
    let waits = record_of(&step);

    trade.desk.goes_by(TICK);
    let mut other = trade.copy();
    let buys = entry(approved(&trade.desk));
    let refused = trade.desk.step(buys);
    assert_eq!(refused.refused, refusal(blocked()));
    assert_eq!(refused.records, []);
    let raised = trade.desk.wants_raised(entry_id, 11, 120);
    assert_eq!(raised.refused, refusal(blocked()));
    let released = trade.desk.step(What::Release(waits));
    assert_eq!(released.refused, refusal(blocked()));
    assert_eq!(released.commands, []);

    let mut elsewhere = approved(&other.desk);
    let Entry::Manual { ticket, .. } = &mut elsewhere.entry else {
        panic!("{elsewhere:?}");
    };
    ticket.contract = super::hold::OTHER_CONTRACT.parse().unwrap();
    assert_eq!(other.desk.step(entry(elsewhere)).refused, None);
    // The sell itself may leave, and with it the block ends.
    other.leaves();
    let buys = entry(approved(&other.desk));
    assert_eq!(other.desk.step(buys).refused, None);
}

/// The table of 13 §6 for a protective sell, each with what is not covered of 4.
#[test]
fn req_prt_013_a_protective_sell_covers_what_is_left_of_it() {
    let bare = |trade: &Guarded| {
        let uncovered = trade.desk.account.net.uncovered();
        uncovered.first().copied().unwrap_or(0)
    };
    let mut trade = Guarded::obligated();
    assert_eq!(bare(&trade), 4);
    trade.leaves();
    assert_eq!(bare(&trade), 0);
    let mut lost = trade.copy();
    trade.works(2, 0);
    assert_eq!(bare(&trade), 0);
    // The entry fills again: 4 of 8 are covered, and none from the release of the cancel on.
    trade.fills(1, "B", 4);
    assert_eq!(bare(&trade), 4);
    trade.leaves();
    assert_eq!(bare(&trade), 8);
    // The venue refuses the cancel, and the sell is found working.
    let mut refused = trade.copy();
    refused.stands(2, ReportedStatus::CancelRefused, 0);
    assert_eq!(bare(&refused), 8);
    let found = answered(refused.orders[1], ReportedStatus::Working, 0);
    refused.does(found);
    assert_eq!(bare(&refused), 4);
    // It ends, and the next one covers all when it has left.
    trade.is_cancelled(2, 0);
    assert_eq!(bare(&trade), 8);
    trade.leaves();
    assert_eq!(bare(&trade), 0);
    // What it has sold is not held any more.
    trade.works(3, 0);
    trade.fills(3, "S", 3);
    assert_eq!(bare(&trade), 0);
    // Nobody knows what became of it.
    lost.waits(ACK_TIMEOUT);
    assert_eq!(bare(&lost), 4);
    lost.works(2, 0);
    assert_eq!(bare(&lost), 0);
}

/// A sell in CREATED covers what it covers after its release, for at most `journal.hang_limit_ms`
/// from its record on. A clock of the wall that was set back since then gives it nothing.
#[test]
fn req_prt_013_a_sell_in_created_covers_for_at_most_the_limit_of_a_hung_write() {
    let mut trade = Guarded::obligated();
    assert_eq!(trade.desk.account.net.uncovered(), [4]);
    trade.desk.hang_limit = SECOND;
    let mut set_back = trade.copy();
    trade.desk.goes_by(SECOND - TICK);
    assert_eq!(trade.order(2).state(), OrderState::Created);
    assert!(trade.desk.account.net.uncovered().is_empty());
    trade.desk.goes_by(TICK);
    assert_eq!(trade.desk.account.net.uncovered(), [4]);
    set_back.desk.set_by = -SECOND;
    set_back.desk.goes_by(TICK);
    assert_eq!(set_back.desk.account.net.uncovered(), [4]);
}
/// One that works after its end is on its way out, and one that the engine only found at the broker
/// is for no trade of it.
#[test]
fn req_prt_013_a_sell_that_the_engine_does_not_count_on_covers_nothing() {
    let mut trade = Guarded::covered();
    trade.is_cancelled(2, 0);
    assert_eq!(trade.desk.account.net.uncovered(), [4]);
    trade.works(2, 0);
    assert!(trade.order(2).came_back());
    assert_eq!(trade.desk.account.net.uncovered(), [4]);

    let mut trade = Guarded::obligated();
    let found = super::imported::lost(77, Side::Sell, 4);
    trade.does(super::ledger::told_of(found));
    assert_eq!(trade.desk.account.orders.sells().count(), 2);
    assert_eq!(trade.desk.account.net.uncovered(), [4]);
}

/// An order of the ladder covers all of the position, whatever is left of it and also while its
/// cancel is on its way.
#[test]
fn req_prt_013_an_order_of_the_ladder_covers_the_whole_position() {
    let mut trade = Leaving::covered(10, 10);
    trade.bids(50);
    trade.stops();
    assert_eq!(trade.desk.account.net.uncovered(), [0; 0]);
    trade.leaves();
    assert_eq!(trade.desk.account.net.uncovered(), [10]);
    trade.is_cancelled(2, 0);
    assert_eq!(trade.desk.account.net.uncovered(), [10]);
    trade.arrives(3);
    assert_eq!(trade.desk.account.net.uncovered(), [0; 0]);
    trade.fills(3, "S", 4);
    // One contract more than the order has is bought.
    trade.fills(1, "B", 2);
    assert_eq!(trade.desk.account.net.uncovered(), [0; 0]);
    let (order_id, cause) = (trade.orders[2], CancelCause::StopLadder);
    trade.does(What::Cancel { order_id, cause });
    trade.last_leaves();
    assert_eq!(trade.order(3).state(), OrderState::CancelPending);
    assert_eq!(trade.desk.account.net.uncovered(), [0; 0]);
}

/// The owner's own limit exit covers all while the policy keeps the stops. Under any other policy it
/// covers what is left of it.
#[test]
fn req_prt_013_the_owners_limit_exit_covers_all_only_beside_the_stops() {
    for (with_stops, bare) in [(true, vec![]), (false, vec![2])] {
        let mut trade = guarded(day);
        if !with_stops {
            sets(&mut trade, Policy::UserManaged { with_target: true });
        }
        limits(&mut trade, 140);
        trade.leaves();
        trade.is_cancelled(2, 0);
        trade.arrives(3);
        assert_eq!(trade.desk.account.net.uncovered(), [0; 0]);
        // A correction of the purchase says that 2 more were bought than the order knows.
        let more = ExecutionReport {
            qty: Qty::new(12),
            ..super::trade::fill(1, "A", 10, 120, 1)
        };
        let more = super::ledger::is_correction(2, more);
        trade.desk.step(super::ledger::heard_of(more));
        assert_eq!(trade.desk.account.net.uncovered(), bare, "{with_stops}");
    }
}

/// Outside its session, and after its last trade, a contract cannot be sold.
#[test]
fn req_prt_013_the_time_counts_only_while_the_contract_can_be_sold() {
    let mut trade = Guarded::obligated();
    trade.desk.goes_by(LIMIT + TICK);
    let mut last = trade.copy();
    trade.desk.closed = Some(Closed {
        ended: None,
        next_open: None,
    });
    trade.desk.goes_by(TICK);
    assert_eq!(trade.desk.unexplained(), []);
    assert_eq!(trade.desk.without_cover(), 0);
    trade.desk.closed = None;
    // It begins anew when the next session opens.
    trade.desk.next_session = Some(TsNs(START + trade.desk.now));
    trade.desk.wait(0);
    trade.desk.wait(TICK);
    assert_eq!(trade.desk.without_cover(), TICK);

    last.desk.wait(CLOSE - last.desk.now - 1);
    assert_eq!(last.desk.unexplained(), [(4, 4)]);
    last.desk.wait(1);
    assert_eq!(last.desk.unexplained(), []);
}

/// After a Resume no command may leave until the journal has what was missing, and that is no fault
/// of a row.
#[test]
fn req_prt_013_the_time_stands_still_while_the_journal_catches_up() {
    let mut trade = Guarded::obligated();
    trade.desk.goes_by(SECOND);
    trade.desk.is_replaying = true;
    trade.desk.goes_by(10 * SECOND);
    assert_eq!(trade.desk.without_cover(), SECOND);
    trade.desk.is_replaying = false;
    trade.desk.goes_by(SECOND);
    assert_eq!(trade.desk.without_cover(), LIMIT);
    assert_eq!(trade.desk.unexplained(), []);
    trade.desk.goes_by(TICK);
    assert_eq!(trade.desk.unexplained(), [(4, 4)]);
}

/// Each of the three alerts says it, so the net keeps silent. The contract is blocked all the same.
#[test]
fn req_prt_013_the_net_keeps_silent_when_an_alert_has_said_it() {
    // `protection.gap`: the venue takes no such order.
    let mut gap = Guarded::covered();
    gap.stands(2, rejection_of(RejectClass::Permanent), 0);
    gap.desk.goes_by(LIMIT + TICK);
    assert_eq!(gap.desk.unexplained(), []);
    assert_eq!(gap.desk.without_cover(), LIMIT + TICK);
    let buys = entry(approved(&gap.desk));
    let refused = gap.desk.step(buys).refused;
    assert_eq!(refused, refusal(blocked()));

    // `protection.replace_stuck`: nobody answers the cancel of the old sell.
    let mut stuck = Guarded::replacing();
    stuck.waits(ACK_TIMEOUT + TICK);
    assert!(stuck.desk.without_cover() > LIMIT);
    stuck.desk.account.net.closes_the_gaps();
    stuck.desk.goes_by(LIMIT + TICK);
    assert_eq!(stuck.desk.account.open_gaps().count(), 0);

    // `position.exit_not_closed`: no record can be written, so the exit is held.
    let mut held = guarded(day);
    held.stops();
    held.desk.can_record = false;
    held.is_cancelled(2, 0);
    held.desk.goes_by(LIMIT + TICK);
    assert!(held.desk.without_cover() > LIMIT);
    held.desk.account.net.closes_the_gaps();
    held.desk.goes_by(LIMIT + TICK);
    assert_eq!(held.desk.account.open_gaps().count(), 0);
}

/// What an alert has said counts as long as that alert is open.
#[test]
fn req_prt_013_the_net_speaks_when_the_alert_is_over() {
    // Everything was covered and sold in between, and a late purchase finds no sell.
    let mut gap = Guarded::with_a_gap();
    gap.leaves();
    gap.is_cancelled(2, 0);
    gap.leaves();
    gap.works(3, 0);
    gap.fills(3, "S", 8);
    gap.fills(1, "C", 2);
    gap.desk.goes_by(LIMIT + TICK);
    assert_eq!(gap.desk.unexplained(), [(2, 2)]);

    // The old sell is cancelled at last, and the new one never leaves.
    let mut stuck = Guarded::replacing();
    stuck.waits(ACK_TIMEOUT + TICK);
    stuck.is_cancelled(2, 0);
    stuck.desk.account.net.closes_the_gaps();
    // The new one gets the time to leave.
    stuck.desk.goes_by(LIMIT - TICK);
    assert_eq!(stuck.desk.unexplained(), []);
    stuck.desk.goes_by(2 * TICK);
    assert_eq!(stuck.desk.unexplained(), [(8, 8)]);

    // Another policy ends what was said of a policy, and not what was said of the missing sell.
    let mut managed = guarded(day);
    managed.is_rejected(2, RejectClass::Permanent);
    sets(&mut managed, Policy::UserManaged { with_target: true });
    managed.desk.goes_by(LIMIT + TICK);
    assert!(managed.desk.without_cover() > LIMIT);
    assert_eq!(managed.desk.unexplained(), []);
}

/// 17 §3: an obligation that waits past the limit is told with what it waits for. When that is over
/// its sell gets the time to leave, and a lost one is told as a fault.
#[test]
fn req_prt_013_an_obligation_that_waits_past_the_limit_is_told_with_its_reason() {
    let missing = |what| super::super::protection::unknown(CONTRACT.to_owned(), what);
    let mut trade = Guarded::buying();
    trade.connection(ConnectionChange::Lost);
    trade.fills(1, "A", 4);
    trade.desk.goes_by(LIMIT);
    assert_eq!(trade.desk.waiting(), []);
    trade.desk.goes_by(TICK);
    assert_eq!(trade.desk.waiting(), [missing("venue_not_syncing")]);
    trade.desk.goes_by(MINUTE);
    assert_eq!(trade.desk.unexplained(), []);
    assert_eq!(trade.desk.account.open_gaps().count(), 1);

    trade.connection(ConnectionChange::SignedIn);
    assert_eq!(trade.order(2).state(), OrderState::Created);
    trade.desk.goes_by(LIMIT);
    assert_eq!(trade.desk.account.open_gaps().count(), 0);
    trade.desk.goes_by(TICK);
    assert_eq!(trade.desk.unexplained(), [(4, 4)]);

    // Nobody knows what became of the sell.
    let mut lost = Guarded::placing();
    lost.desk.goes_by(ACK_TIMEOUT + LIMIT);
    assert_eq!(lost.desk.waiting(), []);
    lost.desk.goes_by(TICK);
    assert_eq!(lost.desk.waiting(), [missing("order_unknown")]);

    // An alert that has said it is enough.
    let mut gap = Guarded::covered();
    gap.connection(ConnectionChange::Lost);
    gap.is_cancelled(2, 0);
    gap.desk.goes_by(LIMIT + TICK);
    assert!(gap.desk.without_cover() > LIMIT);
    assert_eq!(gap.desk.account.open_gaps().count(), 0);
}

/// Scenario 92: the owner hears of it within a second of the limit. A reason that was gone before
/// the limit was never told, so it gives no time.
#[test]
fn scenario_92_a_reason_that_nobody_was_told_does_not_delay_the_net() {
    let mut trade = Guarded::buying();
    trade.connection(ConnectionChange::Lost);
    trade.fills(1, "A", 4);
    trade.desk.goes_by(LIMIT - TICK);
    trade.connection(ConnectionChange::SignedIn);
    assert_eq!(trade.order(2).state(), OrderState::Created);
    trade.desk.goes_by(TICK);
    assert_eq!(trade.desk.account.open_gaps().count(), 0);
    trade.desk.goes_by(TICK);
    assert_eq!(trade.desk.unexplained(), [(4, 4)]);
}

/// No row tells that what is held has no cover while the sells are above it, so the net does.
#[test]
fn req_prt_013_the_net_speaks_for_what_is_held_under_an_overlap() {
    // Nobody knows what became of the sell of 4, and the venue says that only 2 were bought.
    let mut trade = Guarded::placing();
    trade.waits(ACK_TIMEOUT);
    let less = ExecutionReport {
        qty: Qty::new(2),
        ..super::trade::fill(1, "A", 4, 120, 1)
    };
    let less = super::ledger::is_correction(2, less);
    trade.does(super::ledger::heard_of(less));
    assert_eq!(trade.last().state, ProtectionState::OverlapDetected);
    trade.desk.goes_by(LIMIT);
    assert_eq!(trade.desk.account.open_gaps().count(), 0);
    trade.desk.goes_by(TICK);
    assert_eq!(trade.last().state, ProtectionState::OverlapDetected);
    assert_eq!(trade.desk.unexplained(), [(2, 2)]);
}

/// `position.exit_not_closed` stays open for what the end of an exit says. That is no word about the
/// target that comes after it, and here the command of that target is lost.
#[test]
fn req_prt_013_how_an_exit_ended_says_nothing_about_the_target_after_it() {
    let taken = |policies: &[Policy]| {
        let mut trade = stopping();
        for policy in policies {
            sets(&mut trade, *policy);
            // The price that had stopped it is gone.
            trade.bids(120);
        }
        trade.is_cancelled(3, 0);
        trade
    };
    let mut closed = flattening();
    night_begins(&mut closed);
    closed.is_said(3, ReportedStatus::Expired, 0);
    over_night(&mut closed, |_| {}, 5 * MINUTE);
    closed.bids(100);
    let mut flatten = flattening();
    over_night(&mut flatten, |_| {}, 5 * MINUTE);
    flatten.bids(100);
    flatten.does(answered(flatten.orders[2], ReportedStatus::Expired, 0));
    let mut limit = guarded(day);
    limits(&mut limit, 130);
    limit.leaves();
    limit.restarts();
    limit.bids(100);
    limit.does(answered(limit.orders[1], ReportedStatus::Cancelled, 0));

    let taken_over = NotClosed::TakenOver { can_end: false };
    for (mut trade, told) in [
        (taken(&[WITH_A_TARGET]), taken_over.clone()),
        (taken(&[NOT_PROTECTED, Policy::SystemManaged]), taken_over),
        (closed, NotClosed::SessionClosed),
        (flatten, NotClosed::FlattenDropped),
        (limit, NotClosed::LimitExitDropped),
    ] {
        let last = trade.order(trade.orders.len());
        assert_eq!(last.created().purpose, super::hold::PROTECTION, "{told:?}");
        assert_eq!(last.state(), OrderState::Created);
        trade.desk.goes_by(LIMIT + TICK);
        assert_eq!(trade.exit().not_closed(), Some(told.clone()));
        assert_eq!(trade.desk.unexplained(), [(10, 10)], "{told:?}");
    }
}

/// Under a policy that protects nothing the end of an exit says so, once. After a restart no alert
/// is raised for it again, and the owner knows it all the same.
#[test]
fn req_prt_013_what_the_end_of_an_exit_has_said_stands_after_a_restart() {
    let mut taken = stopping();
    sets(&mut taken, NOT_PROTECTED);
    let mut beside = with_the_owners(guarded(day));
    sets(&mut beside, NOT_PROTECTED);
    beside.is_cancelled(3, 0);
    let mut ended = Leaving::holding(10, 10);
    limits(&mut ended, 130);
    ended.arrives(2);
    ended.is_cancelled(2, 0);
    let mut closed = Leaving::holding(10, 10);
    closed.bids(100);
    flattens(&mut closed);
    closed.arrives(2);
    night_begins(&mut closed);
    closed.is_said(2, ReportedStatus::Expired, 0);
    over_night(&mut closed, |_| {}, 5 * MINUTE);
    for (number, trade) in [taken, beside, ended, closed].into_iter().enumerate() {
        for restarts in [false, true] {
            let mut trade = trade.copy();
            if restarts {
                trade.desk.restart();
            }
            trade.desk.goes_by(LIMIT + TICK);
            assert_eq!(trade.desk.unexplained(), [], "{number} {restarts}");
            assert_eq!(trade.desk.without_cover(), 0, "{number} {restarts}");
        }
    }
}

/// Somebody sets the clock of the wall back between the word and the next decision.
#[test]
fn req_prt_013_the_clock_of_the_wall_does_not_say_what_was_told() {
    for set_by in [0, -HOUR, HOUR] {
        let mut trade = guarded(day);
        sets(&mut trade, NOT_PROTECTED);
        trade.leaves();
        trade.is_cancelled(2, 0);
        trade.desk.goes_by(LIMIT + TICK);
        assert_eq!(trade.desk.without_cover(), 0);
        trade.desk.set_by = set_by;
        flattens(&mut trade);
        trade.desk.wait(SECOND);
        assert_eq!(trade.exit().not_closed(), None);
        trade.desk.goes_by(LIMIT + TICK);
        assert_eq!(trade.desk.unexplained(), [(10, 10)], "{set_by}");
    }
}

/// Under a policy without protection the owner is told once. What makes a new word necessary is a
/// flat position, another exit and another policy.
#[test]
fn req_prt_013_without_a_policy_that_protects_the_last_change_has_to_be_told() {
    let silent = |desk: &mut Desk| {
        desk.goes_by(10 * SECOND);
        (desk.unexplained(), desk.without_cover()) == (vec![], 0)
    };
    // The ticket has said it.
    let mut manual = Guarded::entering(manual_of(10, None));
    manual.fills(1, "A", 4);
    assert!(silent(&mut manual.desk));

    // The take-over says it, and ends what the net has said.
    let mut taken = Leaving::new();
    taken.desk.shield = day;
    taken.does(entry(Intent {
        entry: super::create::of_a_strategy(),
        ..intent(10)
    }));
    taken.arrives(1);
    taken.fills(1, "A", 10);
    taken.desk.goes_by(LIMIT + TICK);
    assert_eq!(taken.desk.unexplained(), [(10, 10)]);
    sets(&mut taken, NOT_PROTECTED);
    assert_eq!(taken.desk.unexplained(), []);
    assert!(silent(&mut taken.desk));

    // What was said with the change stands, also when its alert is closed. Without it the net speaks.
    let trade_id = taken.trade();
    let desk = &mut taken.desk;
    desk.account.net.closes_the_gaps();
    assert!(silent(desk));
    desk.account.net.was_never_told(trade_id);
    desk.goes_by(LIMIT + 2 * TICK);
    assert_eq!(desk.unexplained(), [(10, 10)]);
}

#[test]
fn req_prt_013_each_exit_that_is_decided_makes_a_new_word_necessary() {
    let exits: [fn(&mut Leaving); 2] = [|trade| _ = trade.stops(), |trade| _ = limits(trade, 140)];
    for decides in exits {
        let mut trade = guarded(day);
        assert!(!trade.desk.account.net.needs_a_word(trade.trade()));
        decides(&mut trade);
        assert!(trade.desk.account.net.needs_a_word(trade.trade()));
    }
}

/// What makes a new word necessary comes from the records, and a restart reads them again.
#[test]
fn req_prt_013_a_restart_knows_what_the_owner_was_told() {
    // The same by the records alone, before the first step after them.
    let needs = |trade: &Leaving| {
        let trade_id = trade.trade();
        let live = trade.desk.account.net.needs_a_word(trade_id);
        let read = trade.desk.read_back_alike().account;
        assert_eq!(read.net.needs_a_word(trade_id), live);
        live
    };
    let mut trade = guarded(day);
    sets(&mut trade, NOT_PROTECTED);
    assert!(!needs(&trade));
    trade.bids(100);
    flattens(&mut trade);
    assert!(needs(&trade));
    // Its exit sells all of it.
    trade.leaves();
    trade.is_cancelled(2, 0);
    trade.arrives(3);
    trade.fills(3, "S", 10);
    assert!(needs(&trade));

    // The owner takes it over while their own order works. That goes on, and its alert has said it.
    let mut beside = with_the_owners(guarded(day));
    assert!(needs(&beside));
    sets(&mut beside, NOT_PROTECTED);
    assert!(!needs(&beside));
}

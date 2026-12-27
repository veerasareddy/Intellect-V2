//! What the account does while only `emergency.log` takes records, and what a restart reads out of
//! records that come from it (10 §2, ADR-0057).

use super::create::of_a_strategy;
use super::ladder::{Leaving, MINUTE, no_record};
use super::others::owners_sell;
use super::owner_exit::{flattens, sets, stopping};
use super::protection::Guarded;
use super::sell_bound::{pays_the_last_fee, sold_out};
use super::shield::{
    bids_at, day, guarded, is_at, target_moves, with_breakeven, with_extension_loss,
};
use super::trade::NOTHING;
use super::*;
use intellect_core::enums::Shield as Kind;
use intellect_core::num::Pct;
use intellect_core::trading_types::ProtectionState;

/// The time stop puts the target 40 % above the bid.
fn far(_: u64, kind: Kind) -> ShieldSettings {
    ShieldSettings {
        time_stop_trail: Pct::from_micros(400_000),
        ..day(0, kind)
    }
}

/// 10 §2: "A higher price, and every other new target price, waits for the journal".
#[test]
fn t_fsm_258_a_higher_target_waits_for_the_journal_and_the_sell_works_on() {
    for mode in [ReplaceMode::CancelThenPlace, ReplaceMode::AtomicAmend] {
        let mut trade = guarded(far);
        trade.desk.capabilities.replace_mode = mode;
        trade.desk.only_less_risk = true;
        assert_eq!(bids_at(&mut trade, 15 * MINUTE, 120), NOTHING);
        assert_eq!(trade.waits(MINUTE), NOTHING);
        assert_eq!(trade.protection().state, ProtectionState::Covered);
        let target = trade.orders[1];
        assert_eq!(trade.desk.account.why_replaced(target), None);
        trade.desk.only_less_risk = false;
        assert_eq!(trade.waits(0).len(), 1);
    }
}

#[test]
fn t_fsm_258_a_lower_target_and_a_quantity_that_no_longer_fits_do_not_wait() {
    let mut trade = guarded(day);
    trade.desk.only_less_risk = true;
    let moves = bids_at(&mut trade, 15 * MINUTE - 1, 84);
    assert_eq!(moves, NOTHING);
    assert_eq!(trade.waits(1), ["cancel 2 REPLACEMENT"]);
    let why = trade.desk.account.why_replaced(trade.orders[1]);
    assert_eq!(why, Some(LessRisk::Lowers));

    let mut trade = Guarded::covered();
    trade.desk.only_less_risk = true;
    let grows = ["GAP 8 4 4", "cancel 2 REPLACEMENT"];
    assert_eq!(trade.fills(1, "B", 4), grows);
    let why = trade.desk.account.why_replaced(trade.orders[1]);
    assert_eq!(why, Some(LessRisk::Fits));
    // An entry is no protective sell.
    assert_eq!(trade.desk.account.why_replaced(trade.orders[0]), None);
}

/// 10 §2 names four rules, and the soft stop is in the test above. The time stop at a loss lowers the
/// target too, and it is none of them.
#[test]
fn t_fsm_258_a_lower_target_leaves_only_by_one_of_the_four_rules() {
    let lowers = |trade: &Leaving, number: usize| {
        let target = trade.orders[number - 1];
        trade.desk.account.why_replaced(target) == Some(LessRisk::Lowers)
    };
    let without_a_journal = |settings| {
        let mut trade = guarded(settings);
        trade.desk.only_less_risk = true;
        trade
    };
    let mut trade = without_a_journal(with_extension_loss);
    let moves = bids_at(&mut trade, 15 * MINUTE, 120);
    assert_eq!(moves, ["cancel 2 REPLACEMENT"]);
    assert!(lowers(&trade, 2));
    assert_eq!(target_moves(&mut trade, 2), ["sell 10 at 1.26"]);
    // It rests where the rule wants it.
    assert_eq!(trade.desk.account.why_replaced(trade.orders[2]), None);
    assert_eq!(trade.bids(119), ["cancel 3 REPLACEMENT"]);
    assert!(lowers(&trade, 3));
    assert_eq!(target_moves(&mut trade, 3), ["sell 10 at 1.11"]);

    let mut trade = without_a_journal(with_breakeven);
    is_at(&mut trade, 60 * MINUTE);
    assert_eq!(trade.waits(0), ["cancel 2 REPLACEMENT"]);
    assert!(lowers(&trade, 2));

    let mut trade = without_a_journal(day);
    assert_eq!(bids_at(&mut trade, 15 * MINUTE, 119), NOTHING);
    assert!(!lowers(&trade, 2));
    trade.desk.only_less_risk = false;
    assert_eq!(trade.waits(0), ["cancel 2 REPLACEMENT"]);
}

/// 10 §2: another quantity is less risk only when the sell gets it.
#[test]
fn t_fsm_258_a_sell_that_cannot_get_another_quantity_keeps_its_price() {
    let mut trade = Leaving::new();
    trade.desk.shield = far;
    trade.desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
    trade.does(entry(Intent {
        entry: of_a_strategy(),
        ..intent(10)
    }));
    trade.arrives(1);
    // The owner sells two of them at the broker, so there is room for eight.
    trade.does(owners_sell("77", 2));
    trade.fills(1, "A", 10);
    trade.arrives(2);
    let target = trade.orders[1];
    assert_eq!(trade.desk.account.order(target).unwrap().working_qty(), 8);
    trade.desk.only_less_risk = true;
    assert_eq!(bids_at(&mut trade, 15 * MINUTE, 120), NOTHING);
    let why = trade.desk.account.why_replaced(target);
    assert_eq!(why, Some(LessRisk::Fits));
    trade.desk.only_less_risk = false;
    assert_eq!(trade.waits(0), ["cancel 2 REPLACEMENT"]);
}

/// Under "You manage" without a target nothing is to be sold, so every sell is too much.
#[test]
fn t_fsm_270_a_sell_that_the_owner_has_taken_over_is_less_risk_when_it_ends() {
    let mut trade = guarded(day);
    trade.desk.only_less_risk = true;
    let policy = Policy::UserManaged { with_target: false };
    sets(&mut trade, policy);
    let why = trade.desk.account.why_replaced(trade.orders[1]);
    assert_eq!(why, Some(LessRisk::Fits));
}

/// 08 §Order, "A wanted cancel": the record of the cancel is dropped, so the wish gets its own. It
/// is what a restart finds.
#[test]
fn the_wish_of_a_cancel_without_a_record_is_recorded_at_once() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    let cause = CancelCause::EntryTimeout;
    let step = desk.wants_dead(order_id, cause);
    let record = record_of(&step);
    let step = desk.step(What::Withdraw {
        record,
        reason: no_record(),
    });
    assert_eq!(events(&step), [wanted(order_id, cause, true)]);
    // It is there from then on, however often the cancel is withdrawn again.
    let record = record_of(&desk.wait(RUNG_INTERVAL));
    let step = desk.step(What::Withdraw {
        record,
        reason: no_record(),
    });
    assert_eq!(events(&step), []);

    // One that the owner has withdrawn for another reason keeps the record that it has.
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    let record = record_of(&desk.wants_dead(order_id, cause));
    let step = desk.step(What::Withdraw {
        record,
        reason: reason(),
    });
    assert_eq!(events(&step), []);
}

/// 10 §2: "The record of a withdrawn command is dropped". What followed from the create is there.
#[test]
fn a_restart_reads_a_refusal_and_a_trade_whose_order_has_no_record() {
    let mut desk = Desk::new();
    let (first, of_the_first) = desk.enter(intent(10));
    let (_, of_the_second) = desk.enter(intent(10));
    for record in [of_the_first, of_the_second] {
        let reason = no_record();
        desk.step(What::Withdraw { record, reason });
    }
    let is_a_create = |record: &Record| matches!(record.event, Event::OrderCreated(_));
    desk.reads_back = false;
    desk.journal.retain(|record| !is_a_create(record));
    let restored = desk.read_back().unwrap();
    assert_eq!(restored.differences(), []);
    assert!(restored.account.order(first).is_none());
    assert_eq!(restored.account.not_flat(), []);
}

/// The fills that only memory knew are lost, and the word of the owner is not.
#[test]
fn a_takeover_out_of_the_emergency_log_brings_the_word_and_no_quantity() {
    let mut trade = guarded(day);
    trade.desk.reads_back = false;
    let trade_id = trade.trade();
    let policy = Policy::UserManaged { with_target: false };
    trade.does(What::Policy { trade_id, policy });
    let share = |account: &Account| {
        let share = account.trades.ledger.get(trade_id).unwrap();
        (share.management, share.held())
    };
    let taken_over = Management::UserManaged { target_pct: None };
    assert_eq!(share(&trade.desk.account), (taken_over, 10));
    let is_kept = |record: &Record| match &record.event {
        Event::AllocationChanged(changed) => changed.execution.is_none(),
        Event::TradePlanned(_) | Event::OrderCreated(_) => true,
        _ => false,
    };
    trade.desk.journal.retain(is_kept);
    let restored = trade.desk.read_back().unwrap();
    assert_eq!(restored.differences(), []);
    assert_eq!(share(&restored.account), (taken_over, 0));
}

/// 10 §2, "The later word wins", also when a crash has cut the record of the flatten's end off.
#[test]
fn t_fsm_298_a_takeover_ends_the_flatten_before_it_and_not_the_one_after_it() {
    // The owner's cancel of the sell says it too, when the policy has no record.
    for has_policy in [true, false] {
        let mut trade = guarded(day);
        trade.bids(100);
        flattens(&mut trade);
        trade.desk.reads_back = false;
        assert_eq!(trade.desk.account.flattening().count(), 1);
        let (before, order_id) = (trade.desk.journal.len(), trade.orders[1]);
        let cause = CancelCause::Owner;
        trade.does(What::Cancel { order_id, cause });
        assert_eq!(trade.desk.account.flattening().count(), 0);
        let mut taken_over = trade.desk.journal.split_off(before);
        let is_policy = |it: &Record| matches!(it.event, Event::AllocationChanged(_));
        taken_over.retain(|it| !is_the_end_of_a_flatten(it) && (has_policy || !is_policy(it)));
        assert_eq!(
            taken_over.len(),
            1 + usize::from(has_policy),
            "{taken_over:?}"
        );
        trade.desk.journal.extend(taken_over);
        let restored = trade.desk.read_back().unwrap();
        trade.desk.resume(restored);
        let exit = trade.desk.account.exit(trade.trade());
        let orders = trade.desk.journal.iter().rev();
        let exits = orders.filter_map(|record| match &record.event {
            Event::ProtectionChanged(said) => Some(said.exits.flatten),
            _ => None,
        });
        assert_eq!(exits.take(1).next(), Some(false), "{exit:?}");
    }

    let mut trade = guarded(day);
    trade.bids(100);
    let trade_id = trade.trade();
    let policy = Policy::UserManaged { with_target: false };
    trade.does(What::Policy { trade_id, policy });
    flattens(&mut trade);
    trade.restarts();
    assert_eq!(trade.desk.account.flattening().count(), 1);
}

fn is_the_end_of_a_flatten(record: &Record) -> bool {
    matches!(&record.event, Event::ProtectionChanged(said) if !said.exits.flatten)
}

/// No sell is left for the owner to cancel, so only the record of the policy says it.
#[test]
fn t_fsm_298_a_takeover_without_a_cancel_ends_the_flatten_before_it() {
    let mut trade = guarded(day);
    trade.bids(100);
    flattens(&mut trade);
    trade.leaves();
    trade.is_cancelled(2, 0);
    trade.desk.reads_back = false;
    let before = trade.desk.journal.len();
    sets(&mut trade, Policy::UserManaged { with_target: false });
    let mut said = trade.desk.journal.split_off(before);
    said.retain(|it| !is_the_end_of_a_flatten(it));
    let count = |is_it: fn(&Event) -> bool| said.iter().filter(|it| is_it(&it.event)).count();
    assert_eq!(count(|it| matches!(it, Event::AllocationChanged(_))), 1);
    assert_eq!(count(|it| matches!(it, Event::OrderCancelRequested(_))), 0);
    trade.desk.journal.extend(said);
    let restored = trade.desk.read_back().unwrap();
    trade.desk.resume(restored);
    assert_eq!(trade.desk.account.flattening().count(), 0);
    assert!(trade.desk.account.exit(trade.trade()).is_none());
}

/// A fill under "You manage" says that policy too, and it is no word of the owner. The crash comes
/// before anything else is said of the flatten.
#[test]
fn t_fsm_298_a_fill_ends_no_flatten_after_a_takeover() {
    let mut trade = guarded(day);
    trade.bids(100);
    sets(&mut trade, Policy::UserManaged { with_target: false });
    trade.leaves();
    trade.is_cancelled(2, 0);
    flattens(&mut trade);
    trade.arrives(3);
    trade.desk.reads_back = false;
    let before = trade.desk.journal.len();
    trade.fills(3, "S", 4);
    let mut said = trade.desk.journal.split_off(before);
    said.retain(|it| !matches!(it.event, Event::ProtectionChanged(_)));
    let is_a_fill = |it: &Record| match &it.event {
        Event::AllocationChanged(changed) => changed.execution.is_some(),
        _ => false,
    };
    assert!(said.iter().any(is_a_fill), "{said:?}");
    trade.desk.journal.extend(said);
    let restored = trade.desk.read_back().unwrap();
    trade.desk.resume(restored);
    assert_eq!(trade.desk.account.flattening().count(), 1);
    assert!(trade.desk.account.exit(trade.trade()).is_some());
}

/// A late fill goes on with the trade as a new one (T-FSM-139). What its sell has to fit and what
/// the owner has said of it are those of the new one.
#[test]
fn a_sell_of_a_trade_that_goes_on_is_judged_by_the_newest_part() {
    let mut trade = sold_out();
    pays_the_last_fee(&mut trade);
    trade.fills(1, "B", 2);
    trade.leaves();
    trade.works(3, 0);
    let sell = trade.orders[2];
    let trade_id = trade.order(3).created().trade_id;
    assert_ne!(trade_id, trade.order(1).created().trade_id);
    assert_eq!(trade.desk.account.why_replaced(sell), None);

    trade.desk.reads_back = false;
    let policy = Policy::UserManaged { with_target: false };
    let step = trade.desk.step(What::Policy { trade_id, policy });
    let took_over = CancelCause::OwnerTakesOver { target_pct: None };
    let cancel = wanted(sell, took_over, false);
    let record = step.records.iter().find(|it| it.event == cancel);
    let record = record.unwrap().event_id;
    let reason = no_record();
    trade.desk.step(What::Withdraw { record, reason });
    let step = trade.desk.wait(RUNG_INTERVAL);
    assert!(events(&step).contains(&cancel), "{step:?}");
}

/// Only a takeover brings its word alone. Every other word is worked out and compared.
#[test]
fn a_hand_back_with_a_wrong_quantity_is_a_difference() {
    let mut trade = guarded(day);
    trade.bids(100);
    sets(&mut trade, Policy::UserManaged { with_target: true });
    sets(&mut trade, Policy::SystemManaged);
    assert_eq!(trade.desk.read_back().unwrap().differences(), []);
    let mut newest = trade.desk.journal.iter_mut().rev();
    let handed_back = newest.find_map(|it| match &mut it.event {
        Event::AllocationChanged(changed) => Some(changed),
        _ => None,
    });
    let handed_back = handed_back.unwrap();
    assert_eq!(handed_back.execution, None);
    handed_back.open_qty = Qty::new(3);
    assert_eq!(trade.desk.read_back().unwrap().differences().len(), 1);
}

/// 08 §Order, "When a second cause comes, the one that stands longer is kept and recorded". The first
/// cancel had no record, so the next one is recorded with the cause that counts by then.
#[test]
fn t_fsm_278_a_withdrawn_cancel_comes_again_with_the_cause_that_counts_for_every_pair() {
    let took_over = CancelCause::OwnerTakesOver { target_pct: None };
    // The weakest first. Those of one line are equal, and then the first one stays.
    let causes: [&[CancelCause]; 5] = [
        &[CancelCause::TradeWindowClosed],
        &[
            CancelCause::EntryTimeout,
            CancelCause::StrategyNotActive,
            CancelCause::EntryRemainder,
            CancelCause::Replacement,
            CancelCause::StopLadder,
        ],
        &[CancelCause::PlatformStopping],
        &[CancelCause::KillSwitch],
        &[
            CancelCause::Owner,
            took_over,
            CancelCause::ExcessRule,
            CancelCause::CameBack,
        ],
    ];
    let all = || {
        (0..)
            .zip(causes)
            .flat_map(|(rank, of)| of.iter().map(move |it| (rank, *it)))
    };
    assert_eq!(all().count(), 12);
    let pairs = || all().flat_map(|first| all().map(move |second| (first, second)));
    for ((first, second), is_sell) in pairs().flat_map(|pair| [(pair, true), (pair, false)]) {
        let (mut desk, order_id) = if is_sell {
            let mut desk = Desk::new();
            let (order_id, record) = desk.protect(BOUGHT);
            desk.step(What::Release(record));
            desk.step(said(order_id, ReportedStatus::Working, 0));
            (desk, order_id)
        } else {
            Desk::with_order(OrderState::Acked)
        };
        let record = record_of(&desk.wants_dead(order_id, first.1));
        desk.step(What::Withdraw {
            record,
            reason: no_record(),
        });
        desk.wants_dead(order_id, second.1);
        // `emergency.log` takes the cancel for an exit, and the one for another target it does not.
        // That of an entry it always takes.
        let is_of_an_exit =
            is_sell && (first.1, second.1) == (CancelCause::Replacement, CancelCause::StopLadder);
        let counts = if second.0 > first.0 || is_of_an_exit {
            second.1
        } else {
            first.1
        };
        // The owner's cancel of a sell takes the position over (13 §5c).
        let counts = match counts {
            CancelCause::Owner if is_sell => took_over,
            other => other,
        };
        let step = desk.wait(RUNG_INTERVAL);
        assert_eq!(
            events(&step),
            [wanted(order_id, counts, false)],
            "{first:?} {second:?} {is_sell}"
        );
    }
}

/// What the owner says about a position.
#[derive(Clone, Copy, Debug)]
enum Word {
    TakesOver,
    TakesOverWithATarget,
    HandsBack,
    OnlyProtects,
    Flattens,
    /// Which takes it over too.
    CancelsTheSell,
}

const WORDS: [Word; 6] = [
    Word::TakesOver,
    Word::TakesOverWithATarget,
    Word::HandsBack,
    Word::OnlyProtects,
    Word::Flattens,
    Word::CancelsTheSell,
];

/// What a restart must find as it was.
fn of_the_owner_now(
    account: &Account,
    trade_id: TradeId,
    sell: OrderId,
) -> (Management, bool, bool) {
    let share = account.trades.ledger.get(trade_id).unwrap();
    let exit = account.trades.exits.get(&trade_id);
    let order = account.orders.get(sell).unwrap();
    let is_ended = order
        .wanted_dead_by()
        .is_some_and(|cause| !matches!(cause, CancelCause::Replacement | CancelCause::StopLadder));
    (
        share.management,
        exit.is_some_and(|exit| exit.exits.flatten),
        is_ended,
    )
}

/// 10 §2, "The later word wins": in every order of the owner's words, and wherever the failed commit
/// takes the commands back, a restart reads what the running account knows.
#[test]
fn t_fsm_270_the_newest_word_of_the_owner_counts_wherever_the_commit_fails() {
    let is_command = |it: &Record| match &it.event {
        Event::OrderCreated(_) => true,
        Event::OrderCancelRequested(asked) => !asked.is_wish,
        _ => false,
    };
    let ways = WORDS.iter().flat_map(|one| {
        WORDS
            .iter()
            .flat_map(move |two| WORDS.iter().map(move |three| [*one, *two, *three]))
    });
    let ways = ways.flat_map(|words| (0..3).map(move |at| (words, at)));
    let ways = ways.flat_map(|(words, at)| [(words, at, false), (words, at, true)]);
    for (words, fails_after, is_stopping) in ways {
        // The sell is the target, or that of a stop.
        let mut trade = if is_stopping {
            stopping()
        } else {
            guarded(day)
        };
        if !is_stopping {
            trade.bids(100);
        }
        let (trade_id, order_id) = (trade.trade(), *trade.orders.last().unwrap());
        let desk = &mut trade.desk;
        desk.reads_back = false;
        let policy = |policy| What::Policy { trade_id, policy };
        let mut held = Vec::new();
        for (at, word) in (0..).zip(words) {
            let step = desk.step(match word {
                Word::TakesOver => policy(Policy::UserManaged { with_target: false }),
                Word::TakesOverWithATarget => policy(Policy::UserManaged { with_target: true }),
                Word::HandsBack => policy(Policy::SystemManaged),
                Word::OnlyProtects => policy(Policy::ProtectionOnly),
                Word::Flattens => What::Flatten {
                    trade_id,
                    is_confirmed: false,
                },
                Word::CancelsTheSell => What::Cancel {
                    order_id,
                    cause: CancelCause::Owner,
                },
            });
            if at <= fails_after {
                held.extend(step.records.into_iter().filter(is_command));
            }
            if at == fails_after {
                for record in held.drain(..).map(|it| it.event_id) {
                    desk.journal.retain(|it| it.event_id != record);
                    let reason = no_record();
                    desk.step(What::Withdraw { record, reason });
                }
            }
        }
        for _ in 0..3 {
            let mut again = desk.copy();
            let restored = again.read_back().unwrap();
            assert_eq!(restored.differences(), []);
            again.resume(restored);
            let read = of_the_owner_now(&again.account, trade_id, order_id);
            let runs = of_the_owner_now(&desk.account, trade_id, order_id);
            assert!(
                read == runs,
                "{words:?} {fails_after} {is_stopping}: {read:?} for {runs:?}"
            );
            // What the policy ends is wanted dead until it is, whatever the owner said before.
            let (management, flattens, is_ended) = runs;
            let is_to_end = match management {
                Management::UserManaged { target_pct } => target_pct.is_none() || is_stopping,
                _ => false,
            };
            assert!(
                !is_to_end || flattens || is_ended,
                "{words:?} {fails_after} {is_stopping}"
            );
            desk.wait(RUNG_INTERVAL);
        }
    }
}

/// 08 §Order, "A wanted cancel": the cancel that waits for its record, or that has left, says the
/// takeover. A newer word of the owner makes no second record of it.
#[test]
fn t_fsm_270_a_newer_word_records_no_cancel_that_waits_or_has_left_a_second_time() {
    let is_a_cancel = |event: &Event| matches!(event, Event::OrderCancelRequested(_));
    for has_left in [false, true] {
        let mut trade = guarded(day);
        trade.bids(100);
        let taken = sets(&mut trade, Policy::UserManaged { with_target: false });
        assert_eq!(taken, ["cancel 2 OWNER_TAKES_OVER"]);
        if has_left {
            trade.leaves();
        }
        let (trade_id, policy) = (trade.trade(), Policy::SystemManaged);
        let said = events(&trade.desk.step(What::Policy { trade_id, policy }));
        assert!(!said.iter().any(is_a_cancel), "{has_left}: {said:?}");
    }
}

/// 10 §2, "The later word wins": the commit fails behind both words, so the cancel of the first one
/// has no record when the second one counts. The target that the owner wants to keep works on, and
/// the sell of a stop ends for good, whatever the protection wants of it.
#[test]
fn t_fsm_270_a_cancel_without_a_record_goes_on_only_when_the_newer_word_ends_the_sell_too() {
    for is_stopping in [false, true] {
        let mut trade = if is_stopping {
            stopping()
        } else {
            guarded(day)
        };
        trade.desk.reads_back = false;
        let sell = *trade.orders.last().unwrap();
        sets(&mut trade, Policy::UserManaged { with_target: false });
        sets(&mut trade, Policy::UserManaged { with_target: true });
        let record = trade.held.remove(0);
        trade.desk.journal.retain(|it| it.event_id != record);
        let reason = no_record();
        let step = trade.desk.step(What::Withdraw { record, reason });
        let goes_on = is_stopping.then_some(CancelCause::Owner);
        let wish = goes_on.map(|cause| wanted(sell, cause, true));
        assert_eq!(events(&step), Vec::from_iter(wish), "{is_stopping}");
        let wanted_by = trade.desk.account.orders.get(sell).unwrap();
        assert_eq!(wanted_by.wanted_dead_by(), goes_on, "{is_stopping}");
    }
}

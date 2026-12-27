//! What the broker says is held against what the executions make, contract by contract (09 §6).

use super::ledger::heard_of;
use super::protection::Guarded;
use super::sync::{asks, connection};
use super::trade::{
    Cycle, NOTHING, exposure, fill, history, holds, leaves_out, positions, unknown_contract,
};
use super::*;
use intellect_core::trading_types::PositionReport;

const OTHER: &str = "SPY:SPY:20261112:595:C";
const DAY: i64 = 86_400_000 * MS;

/// Holds 10 contracts, everything is compared, and the next question has just left.
fn compared() -> Cycle {
    let mut cycle = Cycle::holding(10);
    cycle.desk.syncs = true;
    for change in [ConnectionChange::Lost, ConnectionChange::SignedIn] {
        cycle.does(connection(change));
    }
    cycle.does(listed(vec![]));
    cycle.does(history(vec![]));
    cycle.does(holds(10));
    assert!(cycle.desk.account.is_synced());
    assert_eq!(asks(&cycle.desk.wait(RECONCILE)), ["positions"]);
    cycle
}

/// The next comparison, and what the broker says in it.
fn says(cycle: &mut Cycle, what: What) -> Vec<String> {
    let asked = cycle.desk.wait(RECONCILE);
    assert!(asks(&asked).contains(&"positions"), "{asked:?}");
    let mut said = cycle.does(what);
    said.retain(|it| it != "asks");
    said
}

fn both(qty: i64, other: i64) -> What {
    positions(ReportSource::Query, &[(CONTRACT, qty), (OTHER, other)])
}

/// Why an entry in this contract is refused.
fn refuses(cycle: &mut Cycle, contract: &str) -> Option<Reason> {
    let mut approved = Intent {
        expires_at: TsNs(START + cycle.desk.now + 1_000 * MS),
        ..intent(1)
    };
    if let Entry::Manual { ticket, .. } = &mut approved.entry {
        ticket.contract = contract.parse().unwrap();
    }
    match cycle.desk.step(entry(approved)).refused {
        None => None,
        Some(Refusal::Because(reason)) => Some(reason),
        other => panic!("{other:?}"),
    }
}

fn cause(reason: &Reason) -> String {
    assert_eq!(reason.code, ReasonCode::ExposureReconciling);
    match reason.evidence.get("cause") {
        Some(EvidenceValue::Text(cause)) => cause.clone(),
        other => panic!("{other:?}"),
    }
}

/// L-04, REQ-PRT-014: an order that nobody knows about keeps no other contract without its sell.
#[test]
fn t_l_004_an_unknown_order_leaves_every_other_contract_protected() {
    let mut trade = Guarded::buying();
    let mut lost = intent(3);
    if let Entry::Manual { ticket, .. } = &mut lost.entry {
        ticket.contract = OTHER.parse().unwrap();
    }
    trade.desk.contract = OTHER;
    let created = trade.desk.step(entry(lost));
    let [.., record] = created.records.as_slice() else {
        panic!("{created:?}");
    };
    trade.desk.step(What::Release(record.event_id));
    trade.desk.wait(ACK_TIMEOUT);
    let orders = trade.desk.account.orders.all();
    let unknown = orders.filter(|it| matches!(it.state(), OrderState::Unknown(_)));
    assert_eq!(unknown.count(), 1);
    trade.desk.contract = CONTRACT;
    assert_eq!(
        trade.fills(1, "A", 4),
        ["sell 4 at 1.50", "OBLIGATED 4 0 4"]
    );
}

/// T-FSM-019, T-FSM-020, T-FSM-016, REQ-ACC-007: the contract that differs is blocked until both
/// agree again, and no other one.
#[test]
fn t_fsm_019_and_020_one_contract_that_differs_blocks_only_itself() {
    let mut cycle = compared();
    assert_eq!(cycle.does(holds(7))[0], "broker says 7, ledger 10");
    let reason = refuses(&mut cycle, CONTRACT).unwrap();
    let numbers = "the broker names 7 contracts, and the executions make 10";
    assert_eq!(cause(&reason), numbers);
    assert_eq!(refuses(&mut cycle, OTHER), None);
    // The rest of the account is as ready as before.
    assert!(cycle.desk.account.is_synced());
    assert!(cycle.desk.account.has_differences());
    // A planned stop cannot name all that is open there.
    let is_all_named = |cycle: &Cycle| cycle.desk.account.at_stop(TsNs(START)).is_all_named;
    assert!(!is_all_named(&cycle));

    assert_eq!(says(&mut cycle, holds(10)), ["broker agrees"]);
    assert_eq!(refuses(&mut cycle, CONTRACT), None);
    assert!(!cycle.desk.account.has_differences());
    assert!(is_all_named(&cycle));
}

/// A number that the broker has not given is never shown as zero.
#[test]
fn a_contract_that_is_left_out_is_named_without_a_number() {
    let mut cycle = compared();
    cycle.does(leaves_out());
    let named = says(&mut cycle, leaves_out());
    assert_eq!(named, ["broker says nothing, ledger 10"]);
    let reason = refuses(&mut cycle, CONTRACT).unwrap();
    let numbers = "the broker names — contracts, and the executions make 10";
    assert_eq!(cause(&reason), numbers);
}

/// L-05, 09 §6, REQ-A-023: no trade is made of it, and no entry of the ledger. It is named.
#[test]
fn t_l_005_a_position_that_nothing_explains_is_named_and_never_imported() {
    let mut cycle = compared();
    let trades = cycle.trades.len();
    let named = cycle.does(both(10, 3));
    assert_eq!(named, ["broker says 3, ledger 0", "asks"]);
    cycle.does(history(vec![]));
    assert_eq!(says(&mut cycle, both(10, 3)), NOTHING);
    assert_eq!(cycle.trades.len(), trades);
    assert_eq!(cycle.posts(), [""; 0]);
    let reason = refuses(&mut cycle, OTHER).unwrap();
    let numbers = "the broker names 3 contracts, and the executions make 0";
    assert_eq!(cause(&reason), numbers);
    assert_eq!(refuses(&mut cycle, CONTRACT), None);

    // A start knows it from the record.
    cycle.desk.restart();
    cycle.desk.step(connection(ConnectionChange::SignedIn));
    assert!(refuses(&mut cycle, OTHER).is_some());
    // It is over when the broker names none, and not before.
    assert_eq!(cycle.does(both(10, 0)), ["broker agrees"]);
    assert_eq!(refuses(&mut cycle, OTHER), None);
}

/// A position of zero contracts in a contract of nobody is nothing at all.
#[test]
fn a_position_of_zero_is_no_difference() {
    let mut cycle = compared();
    assert_eq!(cycle.does(both(10, 0)), NOTHING);
    let short = says(&mut cycle, both(10, -2));
    assert_eq!(short, ["broker says -2, ledger 0"]);
}

/// T-ACC-008: the missing execution is booked from the history, and never made up from the change
/// of a position.
#[test]
fn t_acc_008_a_difference_is_repaired_from_the_history_and_never_inferred() {
    let mut cycle = compared();
    let step = cycle.desk.step(holds(12));
    assert_eq!(asks(&step), ["positions", "executions"]);
    let Some(VenueQuery::Executions { since, .. }) = step.queries.last() else {
        panic!("{step:?}");
    };
    // It can be older than the last one that is booked.
    assert_eq!(since.0, START + cycle.desk.now - DAY);
    assert_eq!(cycle.reads(&step)[0], "broker says 12, ledger 10");
    assert_eq!(cycle.posts(), [""; 0]);

    let missing = fill(1, "B0", 2, 400, 0);
    let booked = cycle.does(history(vec![missing.clone()]));
    assert_eq!(booked, ["B0.1 T1", "asks"]);
    // Only an answer from after the execution shows that the two agree.
    assert!(refuses(&mut cycle, CONTRACT).is_some());
    // The first question left before it.
    assert_eq!(cycle.does(holds(12)), NOTHING);
    assert_eq!(cycle.does(holds(12)), ["broker agrees"]);
    assert_eq!(cycle.does(history(vec![missing])), NOTHING);
}

/// A lost answer about the executions is asked for again. Once it has come and explains nothing,
/// only the positions are asked for.
#[test]
fn t_acc_008_the_history_is_asked_for_until_it_is_here() {
    let mut cycle = compared();
    cycle.desk.step(holds(12));
    let again = cycle.desk.wait(ACK_TIMEOUT);
    assert_eq!(asks(&again), ["positions", "executions"]);
    cycle.does(history(vec![]));
    for _ in 0..3 {
        assert_eq!(asks(&cycle.desk.wait(RECONCILE)), ["positions"]);
        // The same difference is no news.
        assert_eq!(asks(&cycle.desk.step(holds(12))), [""; 0]);
    }
    let more = cycle.desk.step(holds(13));
    assert_eq!(asks(&more), ["positions", "executions"]);
    // Executions that were asked for before the newest difference do not explain it.
    cycle.desk.step(holds(14));
    cycle.does(history(vec![]));
    let again = cycle.desk.wait(ACK_TIMEOUT);
    assert_eq!(asks(&again), ["positions", "executions"]);
}

/// 09 §3, 0052 point 14: the quantity counts, and no more is bought until its money can be booked.
#[test]
fn an_execution_without_a_price_blocks_its_contract() {
    let mut cycle = compared();
    let bad = ExecutionReport {
        px: Px::from_micros(-1),
        ..fill(1, "B2", 1, 0, 3)
    };
    cycle.does(heard_of(bad.clone()));
    assert!(!cycle.desk.account.has_differences());
    let reason = refuses(&mut cycle, CONTRACT).unwrap();
    assert_eq!(
        cause(&reason),
        "an execution there has a price that cannot be booked"
    );
    assert_eq!(refuses(&mut cycle, OTHER), None);
    // One that the venue takes back needs no price.
    let mut mistake = Cycle::holding(10);
    mistake.does(heard_of(bad.clone()));
    let nothing = ExecutionReport {
        qty: Qty::new(0),
        ..bad.clone()
    };
    mistake.corrects(2, nothing);
    let ledger = &mistake.desk.account.trades.ledger;
    assert!(!ledger.lacks_money(&exposure()));
    let good = ExecutionReport { px: px(400), ..bad };
    cycle.corrects(2, good);
    assert_eq!(refuses(&mut cycle, CONTRACT), None);
}

/// The broker names another position after the approval and before the entry leaves.
#[test]
fn an_entry_that_has_not_left_is_withdrawn_when_its_contract_differs() {
    for (qty, leaves) in [(10, true), (12, false)] {
        let mut cycle = compared();
        let expires_at = TsNs(START + cycle.desk.now + 1_000 * MS);
        let approved = Intent {
            expires_at,
            ..intent(2)
        };
        let (order_id, record) = created(&cycle.desk.step(entry(approved)));
        cycle.does(holds(qty));
        cycle.does(What::Release(record));
        let left = cycle.desk.state(order_id) == OrderState::Submitting;
        assert_eq!(left, leaves, "{qty}");
    }
}

/// A raise adds exposure as an entry does. A change that adds none goes on.
#[test]
fn a_raise_is_refused_where_the_two_differ() {
    let (mut desk, order_id) = super::raise::an_entry();
    desk.step(filled("a", 1));
    let step = desk.wants_raised(order_id, 5, 130);
    desk.account.trades.ask_positions(&trade::exposure());
    desk.step(What::Tick);
    desk.step(holds(3));
    // No record says that a change was withdrawn.
    desk.reads_back = false;
    desk.step(What::Release(record_of(&step)));
    assert_eq!(desk.state(order_id), OrderState::Partial);
    let refused = desk.wants_raised(order_id, 5, 130).refused;
    let Some(Refusal::Because(reason)) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(reason.code, ReasonCode::ExposureReconciling);
}

#[test]
fn a_contract_of_the_broker_that_nobody_can_name_is_left_alone() {
    let mut cycle = compared();
    let mut answer = holds(10);
    if let What::Report(report) = &mut answer
        && let VenueReport::Positions { positions, .. } = &mut **report
    {
        positions.push(PositionReport {
            contract: unknown_contract(),
            qty: Qty::new(5),
            avg_cost: None,
        });
    }
    assert_eq!(cycle.does(answer), NOTHING);
}

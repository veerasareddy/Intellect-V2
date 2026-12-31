//! The crash matrix of 04 §5 in the running core (M1-61): the power is cut at each record of a
//! trade, in each way that the table names, and the engine is started twice after it. The row of a
//! command that the core withdraws while its commit hangs stands in
//! `src/trading_core/tests/failing/matrix.rs`, where a commit can hang.
use crate::harness::{Buy, CALL, Crash, End, Harness, SECOND};
use intellect_core::enums::Side;
use intellect_core::event::{Event, Record};
use intellect_core::id::OrderId;
use intellect_core::trading_types::{OrderState, UnknownCause};
use std::collections::BTreeSet;
use std::thread;
/// Ten contracts at 4.00. Their target is 25 % above that, at 5.00.
const ENTRY: Buy = Buy {
    of: CALL,
    qty: 10,
    limit: "4.00",
    target: Some(25),
};
type Begins = fn(u64, Option<Crash>) -> Harness;
/// The entry fills in two pieces, its sell follows each, and the target fills.
fn trade(run: &mut Harness) {
    let entry = run.buy(&ENTRY);
    run.fill(entry, 4, "4.00");
    run.settle();
    run.fill(entry, 6, "4.00");
    run.settle();
    assert_eq!(run.resting(Side::Sell), [(10, "5.00".to_owned())]);
    run.fill(run.newest(Side::Sell), 10, "5.00");
    run.settle();
}
/// The number of the first record that says this of the order.
fn first(run: &Harness, of: impl Fn(&Event) -> Option<OrderId>, order: OrderId) -> u64 {
    let at = run
        .records
        .iter()
        .position(|it| of(&it.event) == Some(order));
    at.unwrap() as u64 + 1
}
fn created(event: &Event) -> Option<OrderId> {
    match event {
        Event::OrderCreated(it) => Some(it.order_id),
        _ => None,
    }
}
fn acked(event: &Event) -> Option<OrderId> {
    match event {
        Event::OrderAcked(it) => Some(it.order_id),
        _ => None,
    }
}
fn unknown(record: &Record, order: OrderId) -> Option<UnknownCause> {
    match &record.event {
        Event::OrderUnknown(it) if it.order_id == order => Some(it.cause),
        _ => None,
    }
}
/// Whether the record is one that a command of this kind for this order needs.
fn is_the_record_of(record: &Record, (kind, order): (&str, OrderId)) -> bool {
    match &record.event {
        Event::OrderCreated(it) => (kind, it.order_id) == ("place", order),
        Event::OrderCancelRequested(it) => !it.is_wish && (kind, it.order_id) == ("cancel", order),
        Event::OrderReplaceRequested(it) => (kind, it.order_id) == ("replace", order),
        _ => false,
    }
}
/// No byte reached the broker before its record was durable, and no order was placed twice: each
/// command had its own record in the journal that the last start read.
#[track_caller]
fn nothing_without_its_record_and_nothing_twice(run: &Harness) {
    let got = run.got();
    let mut placed = BTreeSet::new();
    for (at, command) in got.iter().enumerate() {
        let times = got[..=at].iter().filter(|it| *it == command).count();
        let records = run.records.iter();
        let records = records.filter(|it| is_the_record_of(it, *command)).count();
        assert!(
            records >= times,
            "{command:?} reached the broker without its record"
        );
        let (kind, order) = command;
        assert!(
            *kind != "place" || placed.insert(*order),
            "{order:?} was placed twice"
        );
    }
}
/// Every order that the journal has is settled by what the broker has said.
#[track_caller]
fn every_order_is_settled(run: &Harness) {
    for order in run.records.iter().filter_map(|it| created(&it.event)) {
        let state = run.state(order).unwrap();
        let is_open = matches!(
            state,
            OrderState::Created | OrderState::Submitting | OrderState::Unknown(_)
        );
        assert!(!is_open, "{order:?} is {state:?}");
    }
}
/// After the trade two more starts find everything as it was, and nothing more leaves.
fn after_two_more_starts(run: &mut Harness) {
    nothing_without_its_record_and_nothing_twice(run);
    every_order_is_settled(run);
    let got = run.got().len();
    run.restart();
    run.restart();
    run.settle();
    assert_eq!(run.got().len(), got, "a start sent something");
    assert_eq!(run.resting(Side::Sell), []);
    assert_eq!(run.resting(Side::Buy), []);
    every_order_is_settled(run);
}
/// Each way of 04 §5 at each record, and two starts after it.
fn at_every_record(begins: Begins, scenario: fn(&mut Harness)) {
    let mut run = begins(1, None);
    scenario(&mut run);
    let last = run.records.len() as u64;
    let ends_at_any = |how| {
        for at in 1..=last {
            // Only a failed test shows it.
            println!("{how:?} {at}");
            let mut run = begins(1, Some(Crash { at, how }));
            run.twice = true;
            scenario(&mut run);
            after_two_more_starts(&mut run);
        }
    };
    thread::scope(|all| {
        for how in [End::Before, End::Sent, End::After] {
            all.spawn(move || ends_at_any(how));
        }
    });
}
/// The entry of a run without a crash, and the number of its record.
fn plain_entry() -> (OrderId, u64) {
    let mut run = Harness::new(1);
    let entry = run.buy(&ENTRY);
    (entry, first(&run, created, entry))
}
/// The same run, which ends there in that way and starts twice.
fn ends(at: u64, how: End) -> Harness {
    let mut run = Harness::with_crash(1, Some(Crash { at, how }));
    run.twice = true;
    run
}
/// Scenario 25, `CRASH_MATRIX`.
#[test]
fn scenario_25_no_byte_before_its_record_nothing_twice_and_every_order_settled() {
    at_every_record(Harness::with_crash, trade);
}
/// T-A-030: before the commit. No record and nothing at the broker; the owner's buy is ordered
/// again, and only that one leaves.
#[test]
fn t_a_030_a_power_cut_before_the_commit_leaves_no_record_and_sends_nothing() {
    let (lost, at) = plain_entry();
    let mut run = ends(at, End::Before);
    let entry = run.buy(&ENTRY);
    assert_ne!(entry, lost);
    assert!(
        run.records
            .iter()
            .all(|it| created(&it.event) != Some(lost))
    );
    assert_eq!(run.got(), [("place", entry)]);
    trade_goes_on(&mut run, entry);
}
/// T-A-031: committed, and no byte written. The order is POSSIBLY_SENT, never sent again, and the
/// broker's answers settle it.
#[test]
fn t_a_031_a_committed_order_whose_bytes_never_left_is_settled_and_never_sent() {
    let (lost, at) = plain_entry();
    let mut run = ends(at, End::After);
    let entry = run.buy(&ENTRY);
    assert_ne!(entry, lost);
    let causes: Vec<_> = run
        .records
        .iter()
        .filter_map(|it| unknown(it, lost))
        .collect();
    assert_eq!(causes.first(), Some(&UnknownCause::PossiblySent));
    assert!(!matches!(
        run.state(lost),
        Some(OrderState::Acked | OrderState::Unknown(_))
    ));
    assert_eq!(run.got(), [("place", entry)]);
    trade_goes_on(&mut run, entry);
}
/// T-A-033: the bytes were written, and no answer was committed. The broker's lookup finds the
/// order, which is adopted as it works there, and nothing leaves twice.
#[test]
fn t_a_033_an_order_that_left_without_a_committed_answer_is_found_and_adopted() {
    let mut plain = Harness::new(1);
    let entry = plain.buy(&ENTRY);
    let at = first(&plain, acked, entry);
    let mut run = ends(at, End::Sent);
    assert_eq!(run.buy(&ENTRY), entry);
    assert!(run.records.iter().any(|it| unknown(it, entry).is_some()));
    assert_eq!(run.got(), [("place", entry)]);
    trade_goes_on(&mut run, entry);
}
/// T-A-034: acknowledged. The start finds the order by its native identity and takes its state.
#[test]
fn t_a_034_an_acknowledged_order_is_found_by_its_identity_after_the_start() {
    let mut plain = Harness::new(1);
    let entry = plain.buy(&ENTRY);
    let at = first(&plain, acked, entry);
    let mut run = ends(at, End::After);
    assert_eq!(run.buy(&ENTRY), entry);
    assert_eq!(run.state(entry), Some(OrderState::Acked));
    assert_eq!(run.got(), [("place", entry)]);
    trade_goes_on(&mut run, entry);
}
/// The entry fills after the starts, and its target follows it.
fn trade_goes_on(run: &mut Harness, entry: OrderId) {
    run.fill(entry, 10, "4.00");
    run.settle();
    assert_eq!(run.resting(Side::Sell), [(10, "5.00".to_owned())]);
    run.fill(run.newest(Side::Sell), 10, "5.00");
    run.settle();
    after_two_more_starts(run);
}
/// T-A-035: the second start comes while the first one still asks the broker. Each way of the table
/// at the record of the entry and at its answer ends as after one start: the same commands, of
/// which the starts draw other ids, and the entry in the same state.
#[test]
fn t_a_035_a_second_start_in_the_middle_of_the_first_changes_nothing() {
    let mut plain = Harness::new(1);
    let entry = plain.buy(&ENTRY);
    let points = [first(&plain, created, entry), first(&plain, acked, entry)];
    let kinds = |run: &Harness| {
        run.got()
            .into_iter()
            .map(|(kind, _)| kind)
            .collect::<Vec<_>>()
    };
    for at in points {
        for how in [End::Before, End::Sent, End::After] {
            let mut once = Harness::with_crash(1, Some(Crash { at, how }));
            let mut twice = ends(at, how);
            let (one, two) = (once.buy(&ENTRY), twice.buy(&ENTRY));
            assert_eq!(kinds(&once), kinds(&twice), "{how:?} {at}");
            assert_eq!(once.state(one), twice.state(two), "{how:?} {at}");
            trade_goes_on(&mut twice, two);
        }
    }
}
/// T-A-036: a broker that finds no order by what the engine gives it (05 §1a, rules 2 and 3). The
/// reply to the submit is lost: the comparison of the broker's orders with the journal finds the
/// one order that the journal does not name, and the trade goes on with it.
#[test]
fn t_a_036_without_a_lookup_by_id_the_comparison_finds_the_order_whose_reply_was_lost() {
    let mut plain = Harness::by_history_with_crash(1, None);
    let entry = plain.buy(&ENTRY);
    let at = first(&plain, acked, entry);
    let mut run = Harness::by_history_with_crash(1, Some(Crash { at, how: End::Sent }));
    run.twice = true;
    assert_eq!(run.buy(&ENTRY), entry);
    assert_eq!(run.got(), [("place", entry)]);
    trade_goes_on(&mut run, entry);
}
/// T-A-036, a restart at the same broker: the order sync shows the entry working, so it is ACKED again
/// (08 T-FSM-251, T-FSM-039), and only a sync or a reconciliation that does not find it makes it
/// NOT_FOUND (T-FSM-250). How such a broker is asked about one order is open for the owner
/// (run-m1/owner-points.md, "Found by M1-61"); until then this test fails.
#[test]
fn t_a_036_after_a_restart_an_order_that_the_list_shows_working_stays_acked() {
    let mut run = Harness::by_history_with_crash(1, None);
    let entry = run.buy(&ENTRY);
    run.restart();
    run.wait(20 * SECOND);
    assert_eq!(run.state(entry), Some(OrderState::Acked));
    assert_eq!(run.got(), [("place", entry)]);
    trade_goes_on(&mut run, entry);
}
/// T-A-037: the connection is lost after the broker has taken the entry, and two pieces fill while
/// nobody hears of it. The way back brings both, once each, and the target covers them.
#[test]
fn t_a_037_pieces_that_filled_while_the_connection_was_away_are_found_once_each() {
    let mut run = Harness::new(1);
    let entry = run.buy(&ENTRY);
    run.is_cut_off_for(5 * SECOND, |run| {
        run.fill(entry, 4, "4.00");
        run.fill(entry, 6, "4.00");
    });
    run.settle();
    let fills = run
        .records
        .iter()
        .filter(|it| matches!(it.event, Event::ExecutionConfirmed(_)));
    assert_eq!(fills.count(), 2);
    assert_eq!(run.resting(Side::Sell), [(10, "5.00".to_owned())]);
    run.restart();
    run.settle();
    assert_eq!(run.resting(Side::Sell), [(10, "5.00".to_owned())]);
    nothing_without_its_record_and_nothing_twice(&run);
}
/// 50 contracts in pieces of 7, 13 and 30. The second piece comes before the broker has answered
/// the sell of the first.
fn in_pieces(run: &mut Harness) {
    let entry = run.buy(&Buy { qty: 50, ..ENTRY });
    run.fill(entry, 7, "4.00");
    run.fill(entry, 13, "4.00");
    run.settle();
    assert_eq!(run.resting(Side::Sell), [(20, "5.00".to_owned())]);
    run.fill(entry, 30, "4.00");
    run.settle();
    assert_eq!(run.resting(Side::Sell), [(50, "5.00".to_owned())]);
}
/// The records that protect a piece, or that say why nothing is sent for it: an order, or a state
/// of the protection (08 §Protection).
const PROTECTS: [&str; 12] = [
    "OrderCreated",
    "OrderReplaceRequested",
    "OrderCancelRequested",
    "OBLIGATED",
    "PLACING",
    "COVERED",
    "GAP",
    "REPLACING",
    "OVERLAP_DETECTED",
    "SLOW_RETRY",
    "CANNOT_PLACE",
    "EXIT_MODE",
];
/// Each piece and what protects it, or the change of the protection that says why nothing is sent,
/// are in one step: both in the journal or both absent.
#[track_caller]
fn each_piece_with_its_protection(run: &Harness) {
    for item in run.items_with("ExecutionConfirmed") {
        let protects = item.iter().any(|it| PROTECTS.contains(&it.as_str()));
        assert!(protects, "{item:?}");
    }
}
/// Scenario 110, `ONE_FILL_IN_PIECES`.
#[test]
fn scenario_110_each_piece_and_its_protection_are_both_in_the_journal_or_both_absent() {
    let scenario = |run: &mut Harness| {
        in_pieces(run);
        each_piece_with_its_protection(run);
        nothing_without_its_record_and_nothing_twice(run);
    };
    let mut run = Harness::new(1);
    scenario(&mut run);
    let last = run.records.len() as u64;
    thread::scope(|all| {
        for how in [End::Before, End::After] {
            all.spawn(move || {
                for at in 1..=last {
                    println!("{how:?} {at}");
                    scenario(&mut Harness::with_crash(1, Some(Crash { at, how })));
                }
            });
        }
    });
}

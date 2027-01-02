//! What waits for the venue after a start and after each return (08 §Venue connection, "The first
//! list after a start or a reconnect"). The broker answers late here, or not at all.

use super::ladder::Leaving;
use super::ledger::heard_of;
use super::owner_exit::flatten_of;
use super::protection::Guarded;
use super::trade::{Cycle, NOTHING, fill, history, holds, leaves_out};
use super::*;

const SECOND: i64 = 1_000 * MS;
const WAITS: &str = "HELD RUNG0 VENUE_NOT_READY";

pub(super) fn connection(change: ConnectionChange) -> What {
    let venue = VenueId::Ibkr;
    heard(VenueReport::Connection { venue, change })
}

/// What the account asks for, in this order.
pub(super) fn asks(step: &Step) -> Vec<&'static str> {
    let name = |query: &VenueQuery| match query {
        VenueQuery::Order { .. } => "order",
        VenueQuery::Orders { .. } => "list",
        VenueQuery::Positions { .. } => "positions",
        VenueQuery::Executions { .. } => "executions",
        VenueQuery::AccountSummary(_) => "money",
    };
    step.queries.iter().map(name).collect()
}

/// Holds 10 contracts that nothing protects, a bid is there, and the venue has just come back.
fn back() -> Leaving {
    let mut trade = Leaving::holding(10, 10);
    trade.desk.syncs = true;
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    trade.bids(50);
    trade
}

/// The same with a stop, which waits.
fn stopped() -> Leaving {
    let mut trade = back();
    assert_eq!(trade.stops(), [WAITS]);
    trade
}

fn sells() -> [String; 2] {
    ["sell 10 at 0.48".to_owned(), "RUNG0".to_owned()]
}

#[test]
fn t_fsm_079_the_first_questions_are_for_the_list_and_the_positions() {
    let mut trade = Leaving::holding(10, 10);
    trade.desk.syncs = true;
    let lost = trade.desk.step(connection(ConnectionChange::Lost));
    assert_eq!(asks(&lost), [""; 0]);
    // Nothing is asked for while the venue is away.
    assert_eq!(asks(&trade.desk.wait(10 * SECOND)), [""; 0]);
    let back = trade.desk.step(connection(ConnectionChange::SignedIn));
    assert_eq!(asks(&back), ["list", "positions", "executions"]);
}

#[test]
fn t_fsm_079_after_a_start_too_and_only_once_the_venue_is_there() {
    let mut trade = Leaving::holding(10, 10);
    trade.desk.syncs = true;
    let start = trade.desk.restart();
    assert_eq!(asks(&start), [""; 0]);
    let there = trade.desk.step(connection(ConnectionChange::SignedIn));
    assert_eq!(asks(&there), ["list", "positions", "executions"]);
}

#[test]
fn what_is_missing_is_asked_for_again_after_the_time_of_an_answer() {
    let mut trade = back();
    assert_eq!(asks(&trade.desk.wait(ACK_TIMEOUT - 1)), [""; 0]);
    let all = ["list", "positions", "executions"];
    assert_eq!(asks(&trade.desk.wait(1)), all);
    trade.desk.step(listed(vec![]));
    let two = ["positions", "executions"];
    assert_eq!(asks(&trade.desk.wait(ACK_TIMEOUT)), two);
    trade.desk.step(holds(10));
    assert_eq!(asks(&trade.desk.wait(ACK_TIMEOUT)), ["executions"]);
    trade.desk.step(history(vec![]));
    // From now on only the positions are compared.
    assert_eq!(asks(&trade.desk.wait(ACK_TIMEOUT)), ["positions"]);
    assert_eq!(asks(&trade.desk.wait(RECONCILE - 1)), [""; 0]);
    assert_eq!(asks(&trade.desk.wait(1)), ["positions"]);
}

/// The broker can hold what no trade here knows of.
#[test]
fn an_account_that_holds_nothing_waits_for_the_positions_too() {
    let mut desk = Desk::new();
    desk.syncs = true;
    desk.step(connection(ConnectionChange::SignedIn));
    desk.step(listed(vec![]));
    desk.step(history(vec![]));
    assert!(!desk.account.is_synced());
    desk.step(leaves_out());
    assert!(desk.account.is_synced());
}

/// T-FSM-368: the list, a position of every contract that a trade holds, and the executions.
#[test]
fn t_fsm_368_every_answer_is_waited_for_and_every_position_that_is_held() {
    let mut trade = back();
    trade.desk.step(holds(10));
    trade.desk.step(history(vec![]));
    assert!(!trade.desk.account.is_synced());
    trade.desk.step(listed(vec![]));
    assert!(trade.desk.account.is_synced());
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    trade.desk.step(listed(vec![]));
    trade.desk.step(leaves_out());
    trade.desk.step(history(vec![]));
    assert!(!trade.desk.account.is_synced());
    // The answer to the next question gets lost.
    assert_eq!(asks(&trade.desk.wait(ACK_TIMEOUT)), ["positions"]);
    trade.desk.step(holds(10));
    assert!(trade.desk.account.is_synced());
}

/// The list has the newest order of the engine, a sell of so many that works.
fn is_listed(trade: &mut Leaving, qty: u32) {
    let order_id = *trade.orders.last().unwrap();
    let terms = terms(Side::Sell, qty, 48);
    trade.does(listed(vec![shown(order_id, ReportSource::Query, terms, 0)]));
}

/// What a sell had left that has ended counts until the next return, and no longer.
#[test]
fn what_a_sell_had_left_before_the_last_return_lets_nothing_go() {
    let mut trade = Leaving::at_the_first_rung();
    trade.desk.syncs = true;
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    is_listed(&mut trade, 10);
    trade.does(holds(6));
    assert_eq!(trade.is_cancelled(2, 0), ["sell 6 at the market", "MKT"]);
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    trade.fills(3, "S", 6);
    let mut said = Vec::new();
    while trade.desk.is_asking_for_positions() {
        said.extend(trade.does(holds(4)));
    }
    assert_eq!(said, ["HELD MKT VENUE_NOT_READY"]);
    let goes = trade.does(listed(vec![]));
    assert_eq!(goes, ["sell 4 at the market", "MKT"]);
}

/// The link swallowed one, and a later one came by itself before the question had its answer.
#[test]
fn the_executions_are_asked_for_from_the_last_one_before_the_loss() {
    let since = |step: &Step| {
        let mut all = step.queries.iter();
        all.find_map(|query| match query {
            VenueQuery::Executions { since, .. } => Some(since.0 - START),
            _ => None,
        })
    };
    let bought = |id: &str, second| heard_of(fill(1, id, 1, 120, second));
    let mut trade = Leaving::holding(20, 1);
    trade.desk.syncs = true;
    trade.desk.now = 5 * SECOND;
    trade.connection(ConnectionChange::SignedIn);
    trade.does(history(vec![]));
    trade.does(bought("X", 5));
    trade.connection(ConnectionChange::Lost);
    let back = trade.desk.step(connection(ConnectionChange::SignedIn));
    assert_eq!(since(&back), Some(5 * SECOND));
    trade.does(bought("Y", 9));
    trade.connection(ConnectionChange::Lost);
    let back = trade.desk.step(connection(ConnectionChange::SignedIn));
    assert_eq!(since(&back), Some(5 * SECOND));
    assert_eq!(since(&trade.desk.wait(ACK_TIMEOUT)), Some(5 * SECOND));
    // Everything up to the next loss is here now.
    trade.desk.wait(9 * SECOND);
    // An answer to an older question covers no more than that one did.
    for _ in 0..4 {
        trade.does(history(vec![]));
    }
    trade.connection(ConnectionChange::Lost);
    let back = trade.desk.step(connection(ConnectionChange::SignedIn));
    assert_eq!(since(&back), Some(9 * SECOND));
    // Nobody knows after a start whether the last one came ahead of others. Run 6027 of the deep
    // search came here: as many were bought as sold in them, so the position agreed.
    trade.desk.restart();
    let there = trade.desk.step(connection(ConnectionChange::SignedIn));
    assert_eq!(since(&there), Some(9 * SECOND - 24 * 3_600 * SECOND));
}

#[test]
fn an_exit_goes_as_soon_as_the_list_and_the_position_are_here() {
    let mut trade = stopped();
    assert_eq!(trade.does(listed(vec![])), NOTHING);
    assert_eq!(trade.does(holds(10)), sells());
    assert_eq!(without_list(&trade), Some(false));
    let mut other_way = stopped();
    assert_eq!(other_way.does(holds(10)), NOTHING);
    assert_eq!(other_way.does(listed(vec![])), sells());
    assert_eq!(without_list(&other_way), Some(false));
}

/// What the record of the newest order says about the list (ADR-0057).
fn without_list(trade: &Leaving) -> Option<bool> {
    let order = trade.desk.account.orders.all().last();
    order.unwrap().created().without_list
}

/// The time of the list runs from the first question, and no later return starts it anew.
#[test]
fn an_exit_waits_for_the_list_only_for_the_time_of_an_answer() {
    let mut trade = stopped();
    trade.does(holds(10));
    assert_eq!(trade.waits(ACK_TIMEOUT - 1), NOTHING);
    assert_eq!(trade.bids(50), NOTHING);
    assert_eq!(trade.waits(1), sells());
    assert_eq!(without_list(&trade), Some(true));

    let mut trade = stopped();
    trade.waits(2 * SECOND);
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    trade.waits(SECOND);
    // The position has to be named since the last return.
    assert_eq!(trade.stood(), WAITS);
    assert_eq!(trade.bids(50), NOTHING);
    assert_eq!(trade.does(holds(10)), sells());
}

#[test]
fn an_exit_waits_for_the_position_without_an_end() {
    let mut trade = stopped();
    trade.does(listed(vec![]));
    for _ in 0..100 {
        assert_eq!(trade.waits(ACK_TIMEOUT), NOTHING);
    }
    // One answer that leaves the contract out does not name it.
    assert_eq!(trade.does(leaves_out()), NOTHING);
    assert_eq!(trade.stood(), WAITS);
}

fn confirmed(trade: &Leaving) -> What {
    What::Flatten {
        trade_id: trade.trade(),
        is_confirmed: true,
    }
}

/// 13 §5c, point 9: the owner knows that nobody has said what is held.
#[test]
fn a_flatten_that_the_owner_has_confirmed_waits_for_neither() {
    let mut trade = back();
    assert_eq!(trade.does(flatten_of(trade.trade())), [WAITS]);
    let why = |trade: &Leaving| {
        let exit = trade.desk.account.exit(trade.trade()).unwrap();
        match exit.not_closed() {
            Some(NotClosed::Held(cause)) => cause.evidence["state"].clone(),
            other => panic!("{other:?}"),
        }
    };
    let says = |text: &str| EvidenceValue::Text(text.to_owned());
    assert_eq!(why(&trade), says("it has not said yet what you hold"));
    let mut named = trade.copy();
    named.does(holds(10));
    assert_eq!(why(&named), says("it has not listed your open orders yet"));
    // The page asks by itself, and the owner confirms then.
    assert_eq!(trade.does(confirmed(&trade)), sells());

    let mut trade = back();
    assert_eq!(trade.does(confirmed(&trade)), sells());
    // It holds over a further return, and also when the owner orders it once more without it.
    trade.leaves();
    trade.does(flatten_of(trade.trade()));
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    assert_ne!(trade.stood(), WAITS);
}

/// It is the word of the owner about this flatten, and only until the engine stops.
#[test]
fn the_confirmation_ends_with_its_flatten_and_with_the_engine() {
    // It is ordered while the venue is away, so no order of it can have left.
    let mut trade = back();
    trade.connection(ConnectionChange::Lost);
    assert_eq!(trade.does(confirmed(&trade)), [WAITS]);
    let mut goes_on = trade.copy();
    goes_on.connection(ConnectionChange::SignedIn);
    assert_eq!(goes_on.stood(), "RUNG0");
    // Ordered once more without it, the flatten is still the confirmed one.
    let mut again = trade.copy();
    again.does(flatten_of(again.trade()));
    again.connection(ConnectionChange::SignedIn);
    assert_eq!(again.stood(), "RUNG0");
    trade.restarts();
    trade.connection(ConnectionChange::SignedIn);
    trade.bids(50);
    assert_eq!(trade.stood(), WAITS);

    let mut trade = back();
    trade.does(confirmed(&trade));
    super::owner_exit::sets(&mut trade, Policy::UserManaged { with_target: false });
    trade.does(flatten_of(trade.trade()));
    trade.leaves();
    assert_eq!(trade.stood(), WAITS);
}

/// 19 §4: the broker had named the position, so nothing asked for the word. Over a link that is lost
/// after it the owner can have sold there, and nobody has confirmed anything about that.
#[test]
fn a_confirmation_that_nothing_asked_for_counts_for_nothing() {
    for (is_confirmed, restarts) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut trade = Leaving::covered(10, 10);
        trade.bids(50);
        trade.desk.syncs = true;
        let trade_id = trade.trade();
        assert!(!trade.desk.account.waits_for_its_position(trade_id));
        trade.does(What::Flatten {
            trade_id,
            is_confirmed,
        });
        trade.leaves();
        trade.connection(ConnectionChange::Lost);
        if restarts {
            trade.restarts();
        }
        trade.desk.now += 60 * SECOND;
        trade.connection(ConnectionChange::SignedIn);
        trade.bids(50);
        trade.is_cancelled(2, 0);
        assert_eq!(trade.orders.len(), 2, "{is_confirmed} {restarts}");
        assert_eq!(trade.stood(), WAITS);
        // Now it is asked for, and it counts.
        assert!(trade.desk.account.waits_for_its_position(trade_id));
        assert_eq!(trade.does(confirmed(&trade)), sells());
    }
}

/// Nobody has asked for it, so it does not say what is held since the return.
#[test]
fn a_position_that_comes_unasked_names_nothing() {
    let mut trade = stopped();
    trade.does(listed(vec![]));
    let unasked = trade::positions(ReportSource::Stream, &[(CONTRACT, 10)]);
    assert_eq!(trade.does(unasked), NOTHING);
    assert_eq!(trade.stood(), WAITS);
}

/// An answer to a question from before the return says nothing about now.
#[test]
fn an_answer_from_before_the_return_does_not_count() {
    let mut trade = back();
    let questions = trade.desk.open.clone();
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    trade.stops();
    let new = std::mem::replace(&mut trade.desk.open, questions);
    trade.does(listed(vec![]));
    trade.does(holds(10));
    assert_eq!(trade.stood(), WAITS);
    trade.desk.open = new;
    trade.does(listed(vec![]));
    assert_eq!(trade.does(holds(10)), sells());
}

/// The wait is judged before the clearing, so the target keeps its place.
#[test]
fn an_exit_that_waits_cancels_nothing() {
    let mut trade = Leaving::covered(10, 10);
    trade.desk.syncs = true;
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    trade.bids(50);
    assert_eq!(trade.stops(), [WAITS]);
    trade.does(holds(10));
    let list = shown(
        trade.orders[1],
        ReportSource::Query,
        terms(Side::Sell, 10, 150),
        0,
    );
    let cancels = trade.does(listed(vec![list]));
    assert_eq!(cancels, ["cancel 2 STOP_LADDER", "CLEARING RUNG0"]);
}

/// The market order of an exit has ended for 6 of its 10 contracts since the return. What takes its
/// place goes for no more than these, before the position is here.
#[test]
fn what_takes_the_place_of_a_sell_that_has_ended_does_not_wait() {
    let mut trade = Leaving::at_the_first_rung();
    trade.desk.syncs = true;
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    is_listed(&mut trade, 10);
    trade.fills(2, "S", 4);
    trade.desk.wait(SECOND);
    let next = trade.is_cancelled(2, 4);
    assert_eq!(next, ["sell 6 at the market", "MKT"]);
    // It was decided after the return, so it leaves. The questions that are due then come in the next
    // step.
    trade.desk.now += ACK_TIMEOUT;
    let asked = trade.desk.open.len();
    trade.leaves();
    assert_eq!(trade.order(3).state(), OrderState::Submitting);
    assert_eq!(trade.desk.open.len(), asked);
    let next = trade.desk.wait(1);
    assert_eq!(asks(&next), ["positions", "executions"]);
}

/// The trade was over at the return, so nobody has asked for its contract. A late fill opens one
/// that continues it.
#[test]
fn a_trade_that_begins_after_the_return_waits_for_the_positions_too() {
    let mut cycle = Cycle::closed(10);
    cycle.desk.syncs = true;
    cycle.desk.step(connection(ConnectionChange::Lost));
    cycle.desk.step(connection(ConnectionChange::SignedIn));
    cycle.desk.step(listed(vec![]));
    cycle.fills(1, "B2", 2, 400, 3);
    let trades = &cycle.desk.account.trades;
    let open = trades.ledger.all().find(|share| !share.is_over()).unwrap();
    assert_eq!(open.held(), 2);
    assert!(trades.protection_waits(&open.id.exposure).is_some());
}

/// An entry that works can have filled in between, which only the executions say.
#[test]
fn a_contract_with_an_entry_that_works_has_to_be_named_until_the_executions_are_here() {
    let mut trade = Guarded::buying();
    trade.desk.syncs = true;
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    trade.does(listed(vec![]));
    trade.does(leaves_out());
    let mut filled = trade.copy();
    let waits = "OBLIGATED 4 0 0: PROTECTION_STATE_UNKNOWN:venue_not_syncing";
    assert_eq!(filled.fills(1, "A", 4), [waits]);
    assert!(!trade.desk.account.is_synced());
    trade.does(history(vec![]));
    assert!(trade.desk.account.is_synced());
}

/// More than that one had left is new, and waits.
#[test]
fn what_takes_the_place_of_a_sell_is_no_more_than_that_had_left() {
    let mut trade = Leaving::holding(6, 10);
    trade.bids(50);
    trade.stops();
    trade.arrives(2);
    trade.desk.syncs = true;
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    is_listed(&mut trade, 6);
    trade.fills(1, "B", 4);
    let mut some_sold = trade.copy();
    some_sold.fills(2, "S", 2);
    let next = some_sold.is_cancelled(2, 2);
    assert_eq!(next, ["sell 4 at the market", "MKT"]);
    trade.desk.wait(SECOND);
    let next = trade.is_cancelled(2, 0);
    assert_eq!(next, ["sell 6 at the market", "MKT"]);
    trade.arrives(3);
    // The place is taken now, so what is left waits.
    assert_eq!(trade.fills(3, "S", 6), ["HELD MKT VENUE_NOT_READY"]);
}

#[test]
fn protection_waits_for_both_without_an_end() {
    let mut trade = Guarded::buying();
    trade.desk.syncs = true;
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    let waits = "OBLIGATED 4 0 0: PROTECTION_STATE_UNKNOWN:venue_not_syncing";
    assert_eq!(trade.fills(1, "A", 4), [waits]);
    // The first answer is from before the fill.
    trade.does(holds(0));
    assert_eq!(trade.does(holds(4)), NOTHING);
    for _ in 0..100 {
        assert_eq!(trade.waits(ACK_TIMEOUT), NOTHING);
    }
    let sells = trade.does(listed(vec![]));
    assert_eq!(sells, ["sell 4 at 1.50", "OBLIGATED 4 0 4"]);
}

/// The engine's own working sell stays while more is wanted.
#[test]
fn protection_asks_for_no_more_while_it_waits() {
    let mut trade = Guarded::covered();
    trade.desk.syncs = true;
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    let gap = "GAP 8 4 4: PROTECTION_STATE_UNKNOWN:venue_not_syncing";
    assert_eq!(trade.fills(1, "B", 4), [gap]);
    trade.does(holds(4));
    trade.does(holds(8));
    let list = shown(
        trade.orders[1],
        ReportSource::Query,
        terms(Side::Sell, 4, 150),
        0,
    );
    let goes_on = trade.does(listed(vec![list]));
    assert_eq!(goes_on, ["GAP 8 4 4", "cancel 2 REPLACEMENT"]);
}

/// What was left over by one sell is no measure for another that works.
#[test]
fn a_sell_that_works_is_not_replaced_while_the_position_is_missing() {
    let mut trade = Guarded::covered();
    trade.desk.syncs = true;
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    let word = shown(
        trade.orders[1],
        ReportSource::Query,
        terms(Side::Sell, 4, 150),
        0,
    );
    trade.does(listed(vec![word]));
    trade.desk.wait(SECOND);
    // The owner has sold 3 of the 4 that this one had left.
    trade.does(heard_of(fill(77, "O", -3, 150, 1)));
    trade.leaves();
    let sells = trade.is_cancelled(2, 0);
    assert_eq!(sells[0], "sell 1 at 1.50");
    trade.leaves();
    trade.works(3, 0);
    trade.fills(1, "B", 1);
    assert!(!trade.order(3).is_being_ended());
    assert_eq!(trade.orders.len(), 3);
    while trade.desk.is_asking_for_positions() {
        trade.does(holds(2));
    }
    assert!(trade.order(3).is_being_ended());
}

/// It was decided before the venue went away, and is decided anew when the venue has said what is
/// held.
#[test]
fn a_sell_from_before_the_return_does_not_leave() {
    let mut trade = Guarded::obligated();
    trade.desk.syncs = true;
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    trade.leaves();
    assert_eq!(trade.order(2).state(), OrderState::NotSent);
    assert_eq!(trade.orders.len(), 2);
    trade.does(holds(4));
    let sells = trade.does(listed(vec![]));
    assert_eq!(sells[0], "sell 4 at 1.50");
}

//! What the broker says against what the engine has written (M1-35): lost connections, fills that
//! come late, and what the owner does at the broker.

use crate::harness::{Buy, CALL, Harness, SECOND, px};
use crate::line::Answers;
use adapters::sim::{Act, Call, Fault};
use intellect_core::enums::Side;
use intellect_core::id::OrderId;
use intellect_core::trading_types::{OrderEnd, OrderState, VenueState};
use std::time::Duration;
use trading::account::{LimitAt, What};

const TICK: Duration = Duration::from_millis(100);
/// `venue.sim.ack_timeout_ms`.
const ANSWER: Duration = Duration::from_secs(3);

const fn buy(qty: u32) -> Buy {
    Buy {
        of: CALL,
        qty,
        limit: "4.00",
        target: Some(25),
    }
}

fn one(qty: i64, limit: &str) -> Vec<(i64, String)> {
    vec![(qty, limit.to_owned())]
}

/// Holds so many, and a target at 5.00 works for them.
fn covered(qty: u32) -> (Harness, OrderId) {
    let mut run = Harness::new(1);
    let entry = run.buy(&buy(qty));
    run.fill(entry, qty.into(), "4.00");
    run.settle();
    assert_eq!(run.resting(Side::Sell), one(qty.into(), "5.00"));
    run.bids("2.50");
    (run, entry)
}

/// How many the broker holds, by an answer of after everything that has happened.
fn holds(run: &mut Harness) -> i64 {
    run.settle();
    // The positions are compared every 5 seconds.
    run.wait(6 * SECOND);
    run.held_at_broker().unwrap()
}

fn flatten(is_confirmed: bool) -> impl FnOnce(intellect_core::id::TradeId) -> What {
    move |trade_id| What::Flatten {
        trade_id,
        is_confirmed,
    }
}

/// The owner sells so many at the broker, at once.
fn sold_at_the_broker(run: &mut Harness, qty: u32) {
    let order = run.owner_sells(qty, "4.50");
    run.fill(order, qty.into(), "4.50");
}

/// Scenario 18, `BROKER_DISCONNECT_WITH_OPEN_ORDER`.
#[test]
fn scenario_18_broker_disconnect_with_open_order() {
    let (mut run, _) = covered(10);
    let known = run.records.len();
    run.is_cut_off_for(5 * SECOND, |_| {});
    run.settle();
    let states = [
        VenueState::Down,
        VenueState::Authenticated,
        VenueState::Syncing,
        VenueState::ProtectionSweep,
        VenueState::Ready,
    ];
    assert_eq!(run.venue_states(known), states);
    assert_eq!(run.resting(Side::Sell), one(10, "5.00"));
    assert_eq!(run.purposes(Side::Sell).len(), 1);
}

/// Scenario 28 again, with a late sell: the account is short, and only the owner buys it back.
#[test]
fn scenario_28_a_sell_after_everything_was_sold() {
    let (mut run, entry) = covered(10);
    let target = run.newest(Side::Sell);
    run.stops(entry);
    while run.newest(Side::Sell) == target || run.resting(Side::Sell).is_empty() {
        run.wait(TICK);
    }
    run.fill(run.newest(Side::Sell), 10, "2.40");
    run.settle();
    run.fill(target, 4, "5.00");
    assert_eq!(holds(&mut run), -4);
    run.wait(60 * SECOND);
    assert_eq!(run.purposes(Side::Buy).len(), 1);
    assert_eq!(run.resting(Side::Sell), []);

    let refused = run.orders(entry, flatten(false)).unwrap();
    assert!(refused.contains("SellWouldExceedLong"), "{refused}");
    let buys = |trade_id| What::LimitExit {
        trade_id,
        at: LimitAt::Price(px("2.00")),
    };
    assert_eq!(run.orders(entry, buys), None);
    run.settle();
    assert_eq!(run.resting(Side::Buy), one(4, "2.00"));
    let refused = run.orders(entry, buys).unwrap();
    assert!(refused.contains("BuybackCompetingOrder"), "{refused}");
    run.fill(run.newest(Side::Buy), 4, "2.00");
    assert_eq!(holds(&mut run), 0);
    assert_eq!(run.resting(Side::Buy), []);
    assert_eq!(run.purposes(Side::Buy).len(), 2);
}

/// The entry works at the broker, who does not find it for 90 seconds. Gives it.
fn absent() -> (Harness, OrderId) {
    let mut run = Harness::new(1);
    let entry = run.buy(&buy(10));
    run.is_cut_off_for(SECOND, |run| run.answers(Answers::Nothing));
    run.wait(90 * SECOND);
    let state = run.state(entry);
    assert!(matches!(state, Some(OrderState::Unknown(_))), "{state:?}");
    (run, entry)
}

/// It fills after all, once, and what it bought is protected. It is never sent again.
fn fills_late(mut run: Harness, entry: OrderId) {
    run.answers(Answers::All);
    run.fill(entry, 10, "4.00");
    assert_eq!(holds(&mut run), 10);
    assert_eq!(run.resting(Side::Sell), one(10, "5.00"));
    assert_eq!(run.purposes(Side::Buy).len(), 1);
    run.restart();
    run.settle();
    assert_eq!(run.resting(Side::Sell), one(10, "5.00"));
    assert_eq!(run.purposes(Side::Sell).len(), 1);
}

/// Scenario 29, `UNKNOWN_NOT_FOUND_THEN_FILLS`.
#[test]
fn scenario_29_unknown_not_found_then_fills() {
    let (run, entry) = absent();
    fills_late(run, entry);
}

/// `R2-DECLARE-DEAD-LATEFILL` and `R3-WATCH-HISTORY-ONLY`: the owner has settled it with the broker
/// first, and nothing that the broker leaves out ends the watch.
#[test]
fn r2_declare_dead_latefill_and_r3_watch_history_only() {
    let (mut run, entry) = absent();
    run.resolves(entry);
    run.wait(90 * SECOND);
    assert_eq!(run.state(entry), Some(OrderState::OffPlatformResolved));
    fills_late(run, entry);
}

/// Scenario 93, `OWNER_SELLS_AT_THE_BROKER`: a part, and then all.
#[test]
fn scenario_93_the_owner_sells_while_a_target_rests() {
    let (mut run, _) = covered(10);
    run.forgives = SECOND;
    sold_at_the_broker(&mut run, 4);
    assert_eq!(holds(&mut run), 6);
    assert_eq!(run.resting(Side::Sell), one(6, "5.00"));
    sold_at_the_broker(&mut run, 6);
    assert_eq!(holds(&mut run), 0);
    assert_eq!(run.resting(Side::Sell), []);
    assert_eq!(run.statuses(), ["PROVISIONAL", "FINAL"]);
}

#[test]
fn scenario_93_the_owner_sells_while_an_exit_runs() {
    let (mut run, entry) = covered(10);
    run.forgives = SECOND;
    run.stops(entry);
    while run.resting(Side::Sell) != one(10, "2.40") {
        run.wait(TICK);
    }
    sold_at_the_broker(&mut run, 4);
    // The exit goes on with what is left.
    while run.resting(Side::Sell) != one(6, "MKT") {
        run.wait(TICK);
    }
    run.fill(run.newest(Side::Sell), 6, "2.00");
    assert_eq!(holds(&mut run), 0);
}

/// The sell of the owner rests for everything: the exit waits for its room and never cancels it.
#[test]
fn scenario_93_a_resting_sell_of_the_owner_for_all_holds_the_exit() {
    let (mut run, entry) = covered(10);
    run.forgives = SECOND;
    let order = run.owner_sells(10, "9.00");
    run.stops(entry);
    run.wait(20 * SECOND);
    assert_eq!(run.exit(entry), "HELD RUNG0 SELL_WOULD_EXCEED_LONG");
    assert_eq!(run.resting(Side::Sell), one(10, "9.00"));
    let end = OrderEnd::Cancelled;
    run.happens(Act::OrderEnded { order, end });
    while run.resting(Side::Sell) != one(10, "MKT") {
        run.wait(TICK);
    }
}

/// Two trades hold the contract. No trade is made smaller before the owner says whose it was.
#[test]
fn scenario_93_the_owner_says_of_which_trade_it_was() {
    let (mut run, first) = covered(10);
    run.forgives = SECOND;
    let second = run.buy(&Buy {
        target: Some(50),
        ..buy(5)
    });
    run.fill(second, 5, "4.00");
    run.settle();
    sold_at_the_broker(&mut run, 3);
    run.settle();
    let sum = |run: &Harness| run.resting(Side::Sell).iter().map(|it| it.0).sum::<i64>();
    assert!(sum(&run) <= 12);
    let exec_key = run.newest_of_nobody();
    let is_of = |trade_id| What::AssignSale { exec_key, trade_id };
    assert_eq!(run.orders(first, is_of), None);
    run.settle();
    let both = [(5, "6.00".to_owned()), (7, "5.00".to_owned())];
    assert_eq!(run.resting(Side::Sell), both);
}

/// Scenario 115, the first list: 4 are held with their target, the connection is lost, and a stop is
/// hit while it is away.
fn stopped_while_away(answers: Answers, meanwhile: impl FnOnce(&mut Harness)) -> Harness {
    let (mut run, entry) = covered(4);
    run.answers(answers);
    run.is_cut_off_for(SECOND, |run| {
        meanwhile(run);
        run.stops(entry);
    });
    run
}

#[test]
fn scenario_115_without_the_list_an_exit_goes_after_the_time_of_an_answer() {
    let mut run = stopped_while_away(Answers::NoOrders, |_| {});
    run.wait(ANSWER - TICK);
    // Its own target is not cancelled before the wait is over.
    assert_eq!(run.resting(Side::Sell), one(4, "5.00"));
    // The feed shows the bid again: a rung is priced only from one of now (REQ-MD-015).
    run.bids("2.50");
    while run.resting(Side::Sell) != one(4, "2.40") {
        run.wait(TICK);
    }
    assert_eq!(run.without_list(), [Some(false), Some(true)]);
    let venue = run.venue_states(0);
    assert_eq!(venue.last(), Some(&VenueState::Syncing));

    // It fills 2 and still no list comes: the next one goes for 2.
    run.fill(run.newest(Side::Sell), 2, "2.40");
    while run.resting(Side::Sell) != one(2, "MKT") {
        run.wait(TICK);
    }
}

#[test]
fn scenario_115_with_the_list_an_exit_goes_at_once() {
    let mut run = stopped_while_away(Answers::All, |run| {
        run.forgives = 5 * SECOND;
        run.owner_sells(1, "9.00");
    });
    // The one of the owner is told to nobody but in the list. It keeps its contract.
    let both = [one(1, "9.00"), one(3, "2.40")].concat();
    for _ in 0..20 {
        run.wait(TICK);
        if run.resting(Side::Sell) == both {
            assert_eq!(run.without_list().last(), Some(&Some(false)));
            return;
        }
    }
    panic!("{:?}", run.resting(Side::Sell));
}

/// The owner has sold them while the engine was away. The list comes at once, the position late.
#[test]
fn scenario_115_nothing_is_sold_before_the_position_is_here() {
    for answers in [Answers::All, Answers::NoOrders] {
        let mut run = stopped_while_away(answers, |run| {
            run.forgives = 10 * SECOND;
            sold_at_the_broker(run, 4);
            // The first question is the one for the list.
            if answers == Answers::All {
                run.fault(Call::Question, Fault::Delayed(Duration::ZERO));
            }
            run.fault(Call::Question, Fault::Delayed(2 * SECOND));
        });
        run.wait(20 * SECOND);
        assert_eq!(run.purposes(Side::Sell).len(), 1, "{answers:?}");
        assert_eq!(run.held_at_broker(), Some(0));
    }
}

/// Without a position nothing goes. A flatten that the owner has confirmed does.
#[test]
fn scenario_115_only_a_confirmed_flatten_goes_without_the_position() {
    let mut run = stopped_while_away(Answers::NoPositions, |_| {});
    run.wait(60 * SECOND);
    let entry = run.newest(Side::Buy);
    assert_eq!(run.exit(entry), "HELD RUNG0 VENUE_NOT_READY");
    assert_eq!(run.orders(entry, flatten(false)), None);
    run.wait(20 * SECOND);
    assert_eq!(run.exit(entry), "HELD RUNG0 VENUE_NOT_READY");
    assert_eq!(run.resting(Side::Sell), one(4, "5.00"));
    assert_eq!(run.orders(entry, flatten(true)), None);
    while run.resting(Side::Sell) != one(4, "MKT") {
        run.wait(TICK);
    }
}

/// The same at a start: the engine ends, and the next one hears no list.
#[test]
fn scenario_115_after_a_start_without_a_list() {
    let (mut run, entry) = covered(4);
    run.answers(Answers::NoOrders);
    run.restart();
    run.stops(entry);
    run.wait(ANSWER - 5 * TICK);
    assert_eq!(run.resting(Side::Sell), one(4, "5.00"));
    while run.resting(Side::Sell) == one(4, "5.00") {
        run.wait(TICK);
    }
    run.wait(10 * SECOND);
    assert_eq!(run.without_list().last(), Some(&Some(true)));
}

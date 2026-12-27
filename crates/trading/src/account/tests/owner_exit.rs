//! What the owner orders about a position (13 §5c, §6), through the one entry of the account: a test
//! for each row of 08 that M1-33 builds.
//!
//! Every trade here buys at 1.20. Those with a shield want 1.50 for it, and their hard stop is at
//! 0.48.

use super::create::of_a_strategy;
use super::ladder::{Leaving, MINUTE};
use super::ledger::{SECOND, charged, fees};
use super::shield::{Settings, bids_at, day, guarded, is_at, night_begins, over_night, shipped};
use super::trade::NOTHING;
use super::unknown::settled_with_the_broker;
use super::*;
use intellect_core::enums::Shield as Kind;
use intellect_core::num::Pct;
use intellect_core::trading_types::{ProtectionState, ShieldState, StandingExits, TradeState};

const SYSTEM: Policy = Policy::SystemManaged;
const WITHOUT_A_TARGET: Policy = Policy::UserManaged { with_target: false };
const WITH_A_TARGET: Policy = Policy::UserManaged { with_target: true };
const OWN: OrderPurpose = OrderPurpose::Exit(OrderMark::OwnerLimitExit);
const CLEARS_FOR_THE_OWNER: &str = "CLEARING OWNER_ORDER";

pub(super) fn limits_at(trade: &mut Leaving, at: LimitAt) -> Vec<String> {
    let trade_id = trade.trade();
    trade.does(What::LimitExit { trade_id, at })
}

pub(super) fn limits(trade: &mut Leaving, cents: i64) -> Vec<String> {
    limits_at(trade, LimitAt::Price(px(cents)))
}

pub(super) fn flattens(trade: &mut Leaving) -> Vec<String> {
    trade.does(flatten_of(trade.trade()))
}

/// Without the word that it may go before the broker has said what is held.
pub(super) const fn flatten_of(trade_id: TradeId) -> What {
    What::Flatten {
        trade_id,
        is_confirmed: false,
    }
}

pub(super) fn sets(trade: &mut Leaving, policy: Policy) -> Vec<String> {
    let trade_id = trade.trade();
    trade.does(What::Policy { trade_id, policy })
}

/// The owner cancels an order.
fn cancels(trade: &mut Leaving, number: usize) -> Vec<String> {
    let (order_id, cause) = (trade.orders[number - 1], CancelCause::Owner);
    trade.does(What::Cancel { order_id, cause })
}

/// The owner changes the price of an order.
fn changes(trade: &mut Leaving, number: usize, price: OrderPrice) -> Step {
    let order_id = trade.orders[number - 1];
    let qty = NonZeroU32::new(10).unwrap();
    trade.desk.step(What::Change {
        order_id,
        qty,
        price,
    })
}

pub(super) fn refused(trade: &mut Leaving, what: What) -> Reason {
    let step = trade.desk.step(what);
    let Some(Refusal::Because(reason)) = &step.refused else {
        panic!("{step:?}");
    };
    assert!(reason.fits_schema(), "{reason:?}");
    assert_eq!(step.records, []);
    reason.clone()
}

fn told(trade: &Leaving) -> Option<NotClosed> {
    trade.exit().not_closed()
}

fn exits(trade: &Leaving) -> StandingExits {
    trade.protection().exits
}

fn management(trade: &Leaving) -> Management {
    let share = trade.desk.account.trades.ledger.get(trade.trade());
    share.unwrap().management
}

/// What every sell of the account can still sell.
fn on_sale(trade: &Leaving) -> u32 {
    let sells = trade.desk.account.orders.sells();
    sells.map(Order::open_qty).sum()
}

/// Its target is dead, and the owner's own order works at 1.30. It is order number 3.
pub(super) fn with_the_owners(mut trade: Leaving) -> Leaving {
    let clears = ["cancel 2 STOP_LADDER", CLEARS_FOR_THE_OWNER];
    assert_eq!(limits(&mut trade, 130), clears);
    trade.leaves();
    let created = ["sell 10 at 1.30", "OWNER_ORDER"];
    assert_eq!(trade.is_cancelled(2, 0), created);
    trade.arrives(3);
    trade
}

/// The first rung of a flatten works at 0.98. It is order number 3.
pub(super) fn flattening() -> Leaving {
    let mut trade = guarded(day);
    trade.bids(100);
    let clears = ["cancel 2 STOP_LADDER", "CLEARING RUNG0"];
    assert_eq!(flattens(&mut trade), clears);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 0.98", "RUNG0"]);
    trade.arrives(3);
    trade
}

/// The hard stop has fired, and its first rung works at 0.46. It is order number 3.
pub(super) fn stopping() -> Leaving {
    let mut trade = guarded(day);
    let clears = ["cancel 2 STOP_LADDER", "CLEARING RUNG0"];
    assert_eq!(trade.bids(48), clears);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 0.46", "RUNG0"]);
    trade.arrives(3);
    trade
}

/// The owner's own order has taken the place of that rung. It works at 0.60 and is order number 4.
pub(super) fn over_a_stop() -> Leaving {
    let mut trade = stopping();
    let clears = ["cancel 3 STOP_LADDER", CLEARS_FOR_THE_OWNER];
    assert_eq!(limits(&mut trade, 60), clears);
    trade.leaves();
    let created = ["sell 10 at 0.60", "OWNER_ORDER"];
    assert_eq!(trade.is_cancelled(3, 0), created);
    // The rounds are over when the venue has it, and not before.
    assert_eq!(told(&trade), None);
    trade.arrives(4);
    trade
}

#[test]
fn t_fsm_289_and_276_the_target_is_dead_before_the_owners_order_is_created() {
    let mut trade = guarded(day);
    let clears = ["cancel 2 STOP_LADDER", CLEARS_FOR_THE_OWNER];
    assert_eq!(limits(&mut trade, 130), clears);
    assert_eq!(exits(&trade).limit_exit, Some(px(130)));
    assert_eq!(trade.trade_state(), TradeState::Exiting);
    // The bid is above its price already, and still nothing new is there while the target can fill.
    trade.leaves();
    assert_eq!(trade.bids(140), NOTHING);
    assert_eq!(trade.waits(2 * SECOND), NOTHING);
    assert_eq!(trade.fills(2, "S", 3), NOTHING);
    // For what is left, once the venue has said that the target is over.
    let created = ["sell 7 at 1.30", "OWNER_ORDER"];
    assert_eq!(trade.is_cancelled(2, 3), created);
    let own = trade.order(3).created();
    assert_eq!((own.purpose, own.trade_id), (OWN, trade.trade()));
    assert_eq!(trade.protection().state, ProtectionState::ExitMode);
    trade.arrives(3);
    assert_eq!(told(&trade), None);
    // No time ends it.
    assert_eq!(trade.waits(MINUTE), NOTHING);
    assert_eq!(trade.fills(3, "O", 7), ["DONE"]);
}

/// From every step of the ladder: what it has at the venue is dead first.
#[test]
fn t_fsm_289_the_owners_order_takes_the_place_of_every_step() {
    let clears = ["cancel 2 STOP_LADDER", CLEARS_FOR_THE_OWNER];
    let created = ["sell 10 at 0.60", "OWNER_ORDER"];
    let steps = [
        Leaving::at_the_first_rung(),
        Leaving::at_rung(1),
        Leaving::at_rung(3),
        Leaving::at_the_market(),
    ];
    for mut trade in steps {
        let step = trade.stood().to_owned();
        assert_eq!(limits(&mut trade, 60), clears, "{step}");
        assert_eq!(trade.leaves(), NOTHING, "{step}");
        assert_eq!(trade.waits(2 * SECOND), NOTHING, "{step}");
        assert_eq!(trade.is_cancelled(2, 0), created, "{step}");
        assert_eq!(trade.exit().stop(), Some(StopExit::HardStop), "{step}");
    }

    // Between two rounds, and after the venue has rejected the exit for good: nothing works.
    for class in [RejectClass::Temporary, RejectClass::Permanent] {
        let mut trade = Leaving::holding(10, 10);
        trade.stops();
        trade.leaves();
        trade.is_rejected(2, class);
        assert_eq!(limits(&mut trade, 60), created, "{class:?}");
    }
    // And after an exit that has sold everything, when the entry fills further.
    let mut trade = Leaving::holding(4, 10);
    trade.bids(50);
    trade.stops();
    trade.arrives(2);
    assert_eq!(trade.fills(2, "S", 4), ["DONE"]);
    trade.fills(1, "B", 6);
    let created = ["sell 6 at 0.60", "OWNER_ORDER"];
    assert_eq!(limits(&mut trade, 60), created);
}

/// It stays held, with the owner's order as its next step.
#[test]
fn t_fsm_289_a_ladder_that_is_held_stays_held() {
    let mut trade = Leaving::unsure_of_the_market_order();
    let held = ["HELD OWNER_ORDER MARKET_SELL_REFUSED_LIVE_SELL"];
    assert_eq!(limits(&mut trade, 60), held);
    let created = ["sell 10 at 0.60", "OWNER_ORDER"];
    assert_eq!(
        trade.does(answered(trade.orders[1], ReportedStatus::Cancelled, 0)),
        created
    );
}

/// 13 §5c, "A limit exit covers only its own quantity": the price is on a step, and never below
/// what the owner asks for.
#[test]
fn t_fsm_276_the_price_is_the_owners_or_a_part_of_the_mean_cost() {
    let price_of = |bought: &[(i64, i64)], at: LimitAt| {
        let mut trade = Leaving::new();
        trade.enters(10, None);
        for (number, (qty, cents)) in bought.iter().enumerate() {
            let id = format!("A{number}");
            let report = trade::fill(1, &id, *qty, *cents, 1);
            trade.does(ledger::heard_of(report));
        }
        limits_at(&mut trade, at);
        trade.order(2).created().terms.price
    };
    let percent = |percent: i64| LimitAt::Percent(Pct::from_micros(percent * 10_000));
    let exact = |micros| LimitAt::Price(Px::from_micros(micros));
    let limit = |cents| OrderPrice::Limit(px(cents));
    assert_eq!(price_of(&[(10, 120)], percent(10)), limit(132));
    assert_eq!(price_of(&[(10, 120)], percent(-10)), limit(108));
    // 1.23 is the mean of both, and 5 % above it is 1.2915.
    assert_eq!(price_of(&[(7, 120), (3, 130)], percent(5)), limit(130));
    assert_eq!(price_of(&[(10, 120)], exact(1_300_000)), limit(130));
    assert_eq!(price_of(&[(10, 120)], exact(1_300_001)), limit(131));

    let mut trade = Leaving::holding(10, 10);
    for at in [exact(0), exact(-10_000), percent(-100), percent(-101)] {
        let trade_id = trade.trade();
        let reason = refused(&mut trade, What::LimitExit { trade_id, at });
        assert_eq!(reason.code, ReasonCode::ProtectionStateUnknown, "{at:?}");
    }
}

#[test]
fn what_nobody_can_order_an_exit_for_is_refused() {
    let mut trade = Leaving::holding(10, 10);
    let of_none = TradeId::draw(&mut SeededIds::new(99), TsNs(START)).unwrap();
    let at = LimitAt::Price(px(60));
    let policy = SYSTEM;
    for what in [
        flatten_of(of_none),
        What::LimitExit {
            trade_id: of_none,
            at,
        },
        What::Policy {
            trade_id: of_none,
            policy,
        },
    ] {
        let refusal = trade.desk.step(what).refused;
        assert_eq!(refusal, Some(Refusal::NoTrade(of_none)));
    }

    // Outside its session.
    let trade_id = trade.trade();
    let exits = || [flatten_of(trade_id), What::LimitExit { trade_id, at }];
    let mut closed = trade.copy();
    night_begins(&mut closed);
    for what in exits() {
        assert_eq!(refused(&mut closed, what).code, ReasonCode::SessionClosed);
    }
    // After the last close, when the calendar says that the session is still open.
    let mut over = trade.copy();
    over.desk.now = CLOSE;
    for what in exits() {
        let refusal = over.desk.step(what).refused;
        assert_eq!(refusal, Some(Refusal::NoTrade(trade_id)));
    }

    // A second limit exit is a change of the first one.
    limits(&mut trade, 60);
    let too_much = ReasonCode::SellWouldExceedLong;
    let reason = refused(&mut trade, What::LimitExit { trade_id, at });
    assert_eq!(reason.code, too_much);

    // Before the first fill there is nothing that a limit could be for.
    let mut early = Leaving::new();
    early.enters(10, None);
    let of_nothing = What::LimitExit {
        trade_id: early.trade(),
        at,
    };
    assert_eq!(refused(&mut early, of_nothing).code, too_much);

    // One that has sold everything and buys no more.
    trade.arrives(2);
    trade.fills(2, "S", 10);
    for what in exits() {
        let refusal = trade.desk.step(what).refused;
        assert_eq!(refusal, Some(Refusal::NoTrade(trade_id)));
    }
}

#[test]
fn t_fsm_290_a_flatten_ends_the_target_and_runs_the_ladder() {
    let mut trade = flattening();
    trade.desk.capabilities.replace_mode = ReplaceMode::AtomicAmend;
    let rung = trade.order(3).created();
    assert_eq!(rung.purpose, OrderPurpose::Exit(OrderMark::OwnerFlatten));
    assert_eq!((trade.exit().stop(), told(&trade)), (None, None));
    let stands = StandingExits {
        flatten: true,
        ..StandingExits::default()
    };
    assert_eq!(exits(&trade), stands);
    trade.bids(97);
    let lowered = ["lower 3 to 10 at 0.95", "RUNG1"];
    assert_eq!(trade.waits(RUNG_INTERVAL), lowered);
    assert_eq!(trade.lowered[0].mark, Some(OrderMark::OwnerFlatten));
    trade.leaves();
    assert_eq!(trade.fills(3, "S", 10), ["DONE"]);
}

/// M1-33, "A flatten sent twice never sells more than is held".
#[test]
fn t_fsm_290_a_flatten_that_is_sent_again_changes_nothing() {
    let mut trade = guarded(day);
    trade.desk.capabilities.replace_mode = ReplaceMode::AtomicAmend;
    trade.bids(100);
    flattens(&mut trade);
    let mut steps = 0;
    loop {
        assert_eq!(flattens(&mut trade), NOTHING, "{}", trade.stood());
        assert!(on_sale(&trade) <= 10, "{}", trade.stood());
        steps += 1;
        match steps {
            1 => trade.leaves(),
            2 => trade.is_cancelled(2, 0),
            3 => trade.leaves(),
            4 => trade.works(3, 0),
            5 => trade.fills(3, "S", 4),
            6 => trade.bids(97),
            7 => trade.waits(RUNG_INTERVAL),
            8 => trade.leaves(),
            _ => break,
        };
    }
    assert_eq!(trade.stood(), "RUNG1");
    assert_eq!(trade.fills(3, "R", 6), ["DONE"]);
    let refusal = trade.desk.step(flatten_of(trade.trade())).refused;
    assert_eq!(refusal, Some(Refusal::NoTrade(trade.trade())));
}

/// Beside a stop it stands, and the rounds go on. In a pause and after the end it begins anew.
#[test]
fn t_fsm_290_a_flatten_stands_beside_the_stop_that_runs() {
    let mut trade = Leaving::at_rung(1);
    assert_eq!(flattens(&mut trade), NOTHING);
    assert!(exits(&trade).flatten);
    assert_eq!(trade.stood(), "RUNG1");

    for class in [RejectClass::Temporary, RejectClass::Permanent] {
        let mut trade = Leaving::holding(10, 10);
        trade.stops();
        trade.leaves();
        trade.is_rejected(2, class);
        trade.bids(50);
        let begins = ["sell 10 at 0.48", "RUNG0"];
        assert_eq!(flattens(&mut trade), begins, "{class:?}");
        let purpose = trade.order(3).created().purpose;
        assert_eq!(purpose, OrderPurpose::Exit(OrderMark::OwnerFlatten));
        assert_eq!(trade.exit().stop(), Some(StopExit::HardStop));
    }
}

/// 13 §5c, point 5: over an order of the owner's own, one that works and one that waits.
#[test]
fn t_fsm_290_a_flatten_cancels_the_owners_own_order() {
    let mut trade = with_the_owners(guarded(day));
    trade.bids(100);
    let clears = ["cancel 3 STOP_LADDER", "CLEARING RUNG0"];
    assert_eq!(flattens(&mut trade), clears);
    assert_eq!(exits(&trade).limit_exit, None);
    trade.leaves();
    assert_eq!(trade.is_cancelled(3, 0), ["sell 10 at 0.98", "RUNG0"]);
    let purpose = trade.order(4).created().purpose;
    assert_eq!(purpose, OrderPurpose::Exit(OrderMark::OwnerFlatten));

    let mut trade = guarded(day);
    trade.bids(100);
    limits(&mut trade, 130);
    assert_eq!(flattens(&mut trade), ["CLEARING RUNG0"]);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 0.98", "RUNG0"]);
}

/// 13 §5c, point 9: "While nothing is open the flatten waits".
#[test]
fn t_fsm_290_a_flatten_waits_for_the_first_fill() {
    let mut trade = Leaving::new();
    trade.desk.shield = day;
    trade.does(entry(Intent {
        entry: of_a_strategy(),
        ..intent(10)
    }));
    trade.arrives(1);
    trade.bids(100);
    assert_eq!(flattens(&mut trade), ["CLEARING RUNG0"]);
    assert_eq!(trade.waits(SECOND), NOTHING);
    // The fill goes to it, and to no target.
    assert_eq!(trade.fills(1, "A", 4), ["sell 4 at 0.98", "RUNG0"]);
    trade.arrives(2);
    // Once it has sold what there was it is over (T-FSM-075).
    assert_eq!(trade.fills(2, "S", 4), ["DONE"]);
    assert_eq!(trade.fills(1, "B", 6), ["sell 6 at 1.50"]);
}

/// Another trade that still buys the same contract brings this one nothing to sell.
#[test]
fn t_fsm_290_a_flatten_does_not_wait_for_the_entry_of_another_trade() {
    let mut trade = Leaving::new();
    trade.enters(10, None);
    assert_eq!(flattens(&mut trade), ["CLEARING RUNG0"]);
    trade.does(entry(intent(5)));
    trade.arrives(2);
    cancels(&mut trade, 1);
    trade.leaves();
    assert_eq!(trade.is_cancelled(1, 0), ["DONE"]);
}

/// The owner's order had asked for the end of the target, and the venue ended it before the cancel
/// could be decided. That is no refusal of a target, so a new one comes after the owner's order.
#[test]
fn t_fsm_293_a_target_that_was_to_end_anyway_is_placed_again() {
    let mut trade = Leaving::new();
    trade.desk.shield = day;
    trade.does(entry(Intent {
        entry: of_a_strategy(),
        ..intent(10)
    }));
    trade.arrives(1);
    trade.bids(100);
    assert_eq!(trade.fills(1, "A", 10), ["sell 10 at 1.50"]);
    trade.leaves();
    // The venue has not answered yet, so no cancel can leave.
    assert_eq!(limits(&mut trade, 130), [CLEARS_FOR_THE_OWNER]);
    let created = ["sell 10 at 1.30", "OWNER_ORDER"];
    assert_eq!(trade.is_cancelled(2, 0), created);
    trade.arrives(3);
    assert_eq!(trade.is_cancelled(3, 0), ["sell 10 at 1.50", "DONE"]);
}

/// When the entry ends without a fill there is nothing left to wait for.
#[test]
fn t_fsm_290_a_flatten_without_a_fill_ends_with_the_entry() {
    let mut trade = Leaving::new();
    trade.enters(10, None);
    assert_eq!(flattens(&mut trade), ["CLEARING RUNG0"]);
    cancels(&mut trade, 1);
    trade.leaves();
    assert_eq!(trade.is_cancelled(1, 0), ["DONE"]);
}

#[test]
fn t_fsm_291_a_flatten_stands_until_the_venue_has_the_owners_order() {
    let mut trade = flattening();
    limits(&mut trade, 130);
    trade.leaves();
    trade.is_cancelled(3, 0);
    trade.leaves();
    let both = StandingExits {
        stop: None,
        flatten: true,
        limit_exit: Some(px(130)),
    };
    assert_eq!(exits(&trade), both);
    let mut is_rejected = trade.copy();
    trade.works(4, 0);
    let one = StandingExits {
        flatten: false,
        ..both
    };
    assert_eq!(exits(&trade), one);
    // Its end leads to the target then, and no longer to the ladder (T-FSM-293).
    assert_eq!(cancels(&mut trade, 4), ["cancel 4 OWNER"]);
    trade.leaves();
    assert_eq!(trade.is_cancelled(4, 0), ["sell 10 at 1.50", "DONE"]);

    // T-FSM-292: one that the venue does not take has replaced nothing.
    let next = ["sell 10 at 0.98", "RUNG0"];
    let class = RejectClass::Permanent;
    assert_eq!(is_rejected.is_rejected(4, class), next);
    let purpose = is_rejected.order(5).created().purpose;
    assert_eq!(purpose, OrderPurpose::Exit(OrderMark::OwnerFlatten));
}

/// An order without an answer has not been accepted, and one that is found working has.
#[test]
fn t_fsm_291_and_295_an_order_that_nobody_knows_about_ends_no_flatten() {
    let mut trade = flattening();
    limits(&mut trade, 130);
    trade.leaves();
    trade.is_cancelled(3, 0);
    trade.leaves();
    assert_eq!(trade.waits(ACK_TIMEOUT), NOTHING);
    assert_eq!(
        told(&trade),
        Some(NotClosed::OwnersUnknown(trade.orders[3]))
    );
    assert!(exits(&trade).flatten);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    trade.is_there(4, 0);
    assert!(!exits(&trade).flatten);
    assert_eq!(told(&trade), None);
}

#[test]
fn t_fsm_295_an_order_that_the_owner_settled_with_the_broker_is_unknown_too() {
    let mut trade = guarded(day);
    limits(&mut trade, 130);
    trade.leaves();
    trade.is_cancelled(2, 0);
    trade.leaves();
    trade.waits(ACK_TIMEOUT);
    let unknown = Some(NotClosed::OwnersUnknown(trade.orders[2]));
    assert_eq!(told(&trade), unknown);
    let resolved = settled_with_the_broker(trade.orders[2], "T-1");
    assert_eq!(trade.does(What::ResolvedOffPlatform(resolved)), NOTHING);
    assert_eq!(told(&trade), unknown);
}

#[test]
fn t_fsm_291_the_stop_that_stood_already_does_not_cancel_the_owners_order_again() {
    let mut trade = over_a_stop();
    let over = NotClosed::OverAStop(StopExit::HardStop);
    assert_eq!(told(&trade), Some(over.clone()));
    // The price stays under the level, and falls further.
    for cents in [48, 40, 47] {
        assert_eq!(trade.bids(cents), NOTHING);
        assert_eq!(trade.waits(SECOND), NOTHING);
    }
    assert_eq!(told(&trade), Some(over));
    assert_eq!(exits(&trade).stop, Some(StopExit::HardStop));

    // T-FSM-292: when it ends with quantity left, the stop goes on.
    cancels(&mut trade, 4);
    trade.leaves();
    assert_eq!(trade.is_cancelled(4, 0), ["sell 10 at 0.45", "RUNG0"]);
    let purpose = trade.order(5).created().purpose;
    assert_eq!(purpose, OrderPurpose::Exit(OrderMark::HardStop));
}

/// 13 §5c, point 4, "A new breach": the rule was seen not breached under the owner's order.
#[test]
fn t_fsm_294_a_new_breach_of_the_same_rule_replaces_the_owners_order() {
    let mut trade = over_a_stop();
    let first = trade.exit().decided_by();
    // A price above the level is no breach, and the stop stands on.
    assert_eq!(trade.bids(49), NOTHING);
    assert_eq!(exits(&trade).stop, Some(StopExit::HardStop));
    let clears = ["cancel 4 STOP_LADDER", "CLEARING RUNG0"];
    assert_eq!(trade.bids(48), clears);
    let replaced = NotClosed::ReplacedTheOwners(StopExit::HardStop);
    assert_eq!(told(&trade), Some(replaced.clone()));
    assert_ne!(trade.exit().decided_by(), first);
    trade.leaves();
    assert_eq!(trade.is_cancelled(4, 0), ["sell 10 at 0.46", "RUNG0"]);
    // Said for as long as the exit runs.
    assert_eq!(told(&trade), Some(replaced));
}

/// The first stop after the owner's order: the hard stop, and the longest hold beside a stop that
/// stood already.
#[test]
fn t_fsm_294_a_stop_that_comes_later_replaces_the_owners_order() {
    let mut trade = with_the_owners(guarded(day));
    let clears = ["cancel 3 STOP_LADDER", "CLEARING RUNG0"];
    assert_eq!(trade.bids(48), clears);
    let by = |stop| Some(NotClosed::ReplacedTheOwners(stop));
    assert_eq!(told(&trade), by(StopExit::HardStop));

    let mut trade = over_a_stop();
    let clears = ["cancel 4 STOP_LADDER", "CLEARING RUNG0"];
    assert_eq!(bids_at(&mut trade, 60 * MINUTE, 48), clears);
    assert_eq!(told(&trade), by(StopExit::MaxHold));
    assert_eq!(trade.exit().stop(), Some(StopExit::MaxHold));
    trade.leaves();
    assert_eq!(trade.is_cancelled(4, 0), ["sell 10 at 0.46", "RUNG0"]);
    let purpose = trade.order(5).created().purpose;
    assert_eq!(purpose, OrderPurpose::Exit(OrderMark::MaxHold));
}

/// One that still waits is never created, and a ladder that is held stays held.
#[test]
fn t_fsm_294_an_order_that_waits_is_not_created() {
    let mut trade = guarded(day);
    limits(&mut trade, 130);
    trade.leaves();
    assert_eq!(trade.bids(48), ["CLEARING RUNG0"]);
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 0.46", "RUNG0"]);
    let sells = trade.desk.account.orders.sells();
    assert_eq!(sells.filter(|it| it.created().purpose == OWN).count(), 0);

    let mut trade = guarded(day);
    trade.desk.can_record = false;
    assert_eq!(
        limits(&mut trade, 130),
        ["HELD OWNER_ORDER NO_DURABLE_RECORD"]
    );
    assert_eq!(trade.bids(48), ["HELD RUNG0 NO_DURABLE_RECORD"]);
}

#[test]
fn t_fsm_314_a_new_price_is_a_cancel_and_a_new_order() {
    let mut trade = with_the_owners(guarded(day));
    let to = |cents| OrderPrice::Limit(px(cents));
    let step = changes(&mut trade, 3, to(125));
    let clears = ["cancel 3 STOP_LADDER", CLEARS_FOR_THE_OWNER];
    assert_eq!(trade.reads(&step), clears);
    assert_eq!(exits(&trade).limit_exit, Some(px(125)));
    trade.leaves();
    trade.fills(3, "O", 2);
    let created = ["sell 8 at 1.25", "OWNER_ORDER"];
    assert_eq!(trade.is_cancelled(3, 2), created);

    // The price that it has.
    let step = changes(&mut trade, 4, to(125));
    let nothing = Refusal::NothingToChange(trade.orders[3]);
    assert_eq!(step.refused, Some(nothing));
}

/// 08, "Events that change no step": the order is dead and the next one waits. The newest price is
/// the one that is sent. Once the next one exists, only that one has a price.
#[test]
fn t_fsm_314_the_newest_price_is_sent_when_the_order_before_it_has_ended() {
    let mut trade = with_the_owners(guarded(day));
    let to = |cents| OrderPrice::Limit(px(cents));
    let step = changes(&mut trade, 3, to(120));
    trade.reads(&step);
    trade.leaves();
    trade.desk.can_record = false;
    let waits = "HELD OWNER_ORDER NO_DURABLE_RECORD";
    assert_eq!(trade.is_cancelled(3, 0), [waits]);
    let step = changes(&mut trade, 3, to(110));
    assert_eq!(step.refused, None);
    trade.reads(&step);
    assert_eq!(trade.stood(), waits);
    assert_eq!(exits(&trade).limit_exit, Some(px(110)));
    // No order of the engine that has ended has a price for it.
    let step = changes(&mut trade, 2, to(100));
    assert_eq!(step.refused, Some(Refusal::NoOpenOrder(trade.orders[1])));
    trade.desk.can_record = true;
    assert_eq!(trade.waits(0), ["sell 10 at 1.10", "OWNER_ORDER"]);
    let step = changes(&mut trade, 3, to(100));
    assert!(step.refused.is_some());
    assert_eq!(exits(&trade).limit_exit, Some(px(110)));
}

/// It counts as ordered at that moment, so a stop that stood before is older again.
#[test]
fn t_fsm_314_a_changed_order_is_newer_than_the_stop_before_it() {
    let mut trade = over_a_stop();
    trade.bids(49);
    let step = changes(&mut trade, 4, OrderPrice::Limit(px(55)));
    trade.reads(&step);
    trade.leaves();
    let created = ["sell 10 at 0.55", "OWNER_ORDER"];
    assert_eq!(trade.is_cancelled(4, 0), created);
    trade.arrives(5);
    let over = NotClosed::OverAStop(StopExit::HardStop);
    assert_eq!(told(&trade), Some(over));
}

/// 13 §5c, point 8: the owner has the flatten, the limit exit and the cancel.
#[test]
fn an_order_of_the_ladder_has_no_other_price_by_the_owner() {
    for mut trade in [stopping(), flattening()] {
        let step = changes(&mut trade, 3, OrderPrice::Limit(px(60)));
        let Some(Refusal::Because(reason)) = &step.refused else {
            panic!("{step:?}");
        };
        assert_eq!(reason.code, ReasonCode::OrderOfRunningExit);
        assert!(reason.fits_schema(), "{reason:?}");
        assert_eq!(step.records, []);
    }
    // Nor is the owner's own order one without a limit: that is the flatten.
    let mut trade = with_the_owners(guarded(day));
    let step = changes(&mut trade, 3, OrderPrice::Market);
    let Some(Refusal::Because(reason)) = &step.refused else {
        panic!("{step:?}");
    };
    assert_eq!(reason.code, ReasonCode::OrderOfRunningExit);
}

#[test]
fn t_fsm_293_protection_takes_the_position_back_when_nothing_else_stands() {
    // Cancelled by the owner, by the venue, rejected, and expired in the session.
    let ends: [fn(&mut Leaving) -> Vec<String>; 4] = [
        |trade| {
            assert_eq!(cancels(trade, 3), ["cancel 3 OWNER"]);
            trade.leaves();
            trade.is_cancelled(3, 0)
        },
        |trade| trade.is_cancelled(3, 0),
        |trade| trade.is_rejected(3, RejectClass::Permanent),
        |trade| trade.is_said(3, ReportedStatus::Expired, 0),
    ];
    for (number, end) in ends.into_iter().enumerate() {
        let mut trade = with_the_owners(guarded(day));
        assert_eq!(end(&mut trade), ["sell 10 at 1.50", "DONE"], "{number}");
        assert_eq!(told(&trade), None, "{number}");
        assert_eq!(management(&trade), kept_by(Kind::Rapid), "{number}");
    }
}

fn kept_by(shield: Kind) -> Management {
    Management::SystemManaged {
        shield,
        target_pct: Some(Pct::from_micros(250_000)),
    }
}

/// The policy asks for no protection, so the owner has to know that nothing is there any more.
#[test]
fn t_fsm_293_the_owner_is_told_when_nothing_protects_the_position() {
    let mut trade = Leaving::holding(10, 10);
    assert_eq!(limits(&mut trade, 130), ["sell 10 at 1.30", "OWNER_ORDER"]);
    trade.arrives(2);
    assert_eq!(trade.is_cancelled(2, 0), ["DONE"]);
    assert_eq!(told(&trade), Some(NotClosed::OwnersEnded));

    // The alert ends when the owner gives the position back, although the exit still says it.
    let named = |trade: &Leaving| {
        let open = trade.desk.account.open_exits().into_iter();
        open.map(|exit| exit.why).collect::<Vec<_>>()
    };
    assert_eq!(named(&trade), [Some(NotClosed::OwnersEnded)]);
    sets(&mut trade, SYSTEM);
    assert_eq!(told(&trade), Some(NotClosed::OwnersEnded));
    assert_eq!(named(&trade), []);
}

/// The entry has bought 4 of 10, and their target works.
fn partly() -> Leaving {
    let mut trade = Leaving::new();
    trade.desk.shield = day;
    trade.does(entry(Intent {
        entry: of_a_strategy(),
        ..intent(10)
    }));
    trade.arrives(1);
    trade.fills(1, "A", 4);
    trade.arrives(2);
    trade
}

/// The owner's own order for these 4 works at 1.30, and the target before it has come back. Then
/// the order fills whole.
fn sold_beside_an_older_sell(mut trade: Leaving) -> Leaving {
    limits(&mut trade, 130);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 4 at 1.30", "OWNER_ORDER"]);
    trade.arrives(3);
    trade.works(2, 0);
    trade.fills(3, "O", 4);
    trade
}

/// 13 §5c, point 3: the owner has ordered one sell. When it has filled, no second one comes at that
/// price, also when an older sell of the trade can still fill and the entry buys more.
#[test]
fn t_fsm_292_and_293_the_owners_order_that_has_filled_is_not_made_again() {
    let mut stopped = partly();
    stopped.bids(48);
    let mut trade = sold_beside_an_older_sell(stopped);
    assert_eq!(trade.stood(), "CLEARING RUNG0");
    trade.fills(1, "B", 6);
    trade.bids(40);
    assert_eq!(trade.is_cancelled(2, 0), ["sell 6 at 0.38", "RUNG0"]);
    let last = trade.order(trade.orders.len()).created().purpose;
    assert_eq!(last, OrderPurpose::Exit(OrderMark::HardStop));

    let mut trade = sold_beside_an_older_sell(partly());
    assert_eq!(trade.stood(), "DONE");
    trade.fills(1, "B", 6);
    assert_eq!(trade.is_cancelled(2, 0), ["sell 6 at 1.50"]);

    // The policy asks for no protection, so the owner has to know as soon as something is held.
    let mut left = partly();
    sets(&mut left, WITHOUT_A_TARGET);
    let mut trade = sold_beside_an_older_sell(left);
    assert_eq!(told(&trade), None);
    let sent = trade.orders.len();
    trade.fills(1, "B", 6);
    assert_eq!(told(&trade), Some(NotClosed::OwnersEnded));
    assert_eq!(trade.orders.len(), sent);
}

/// The policy asks for no protection, and the order has sold everything. That is no news, until the
/// entry buys more.
#[test]
fn t_fsm_293_the_owner_is_told_when_the_entry_buys_more_after_the_end() {
    let mut trade = Leaving::holding(4, 4);
    limits(&mut trade, 130);
    trade.arrives(2);
    assert_eq!(trade.fills(2, "O", 4), ["DONE"]);
    assert_eq!(told(&trade), None);
    // Nothing is kept of it when the trade has ended.
    trade.desk.broker_holds_nothing();
    for id in ["A", "O"] {
        trade.does(charged(fees(id, 1, 100, None)));
    }
    trade.waits(SECOND);
    let share = trade.desk.account.trades.ledger.get(trade.trade());
    assert!(share.unwrap().is_over());
    assert!(trade.desk.account.exit(trade.trade()).is_none());

    let mut trade = Leaving::holding(4, 10);
    limits(&mut trade, 130);
    trade.arrives(2);
    trade.fills(2, "O", 4);
    assert_eq!(told(&trade), None);
    // No order of the owner's stands any more.
    assert_eq!(exits(&trade), StandingExits::default());
    let mut ended = trade.copy();
    trade.fills(1, "B", 6);
    assert_eq!(told(&trade), Some(NotClosed::OwnersEnded));

    // With a policy that protects it is no news.
    sets(&mut ended, SYSTEM);
    ended.fills(1, "B", 6);
    assert_eq!(told(&ended), None);
}

/// The engine has ended between the two, or after both.
#[test]
fn t_fsm_293_and_298_the_owner_is_told_also_after_a_restart() {
    let sold_out = || {
        let mut trade = Leaving::holding(4, 10);
        limits(&mut trade, 130);
        trade.arrives(2);
        trade.fills(2, "O", 4);
        trade
    };
    let ended = Some(NotClosed::OwnersEnded);
    let mut trade = sold_out();
    trade.restarts();
    assert_eq!(told(&trade), None);
    assert_eq!(exits(&trade), StandingExits::default());
    trade.is_there(1, 4);
    trade.fills(1, "B", 6);
    assert_eq!(told(&trade), ended);
    // Again, because nobody knows whether the owner has heard it.
    trade.restarts();
    assert_eq!(told(&trade), ended);

    // Not when the owner has given another order since, or has the engine protect it.
    let mut another = sold_out();
    another.fills(1, "B", 6);
    limits(&mut another, 140);
    another.arrives(3);
    another.restarts();
    assert_eq!(another.stood(), "OWNER_ORDER");
    another.is_there(3, 0);
    assert_eq!(told(&another), None);
    let mut protected = sold_out();
    sets(&mut protected, SYSTEM);
    protected.restarts();
    protected.is_there(1, 4);
    protected.fills(1, "B", 6);
    assert_eq!(told(&protected), None);
}

/// The order has sold everything, and then the entry fills further.
#[test]
fn t_fsm_293_and_292_what_is_bought_after_the_owners_order_has_filled_is_not_left_alone() {
    let mut trade = partly();
    limits(&mut trade, 130);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 4 at 1.30", "OWNER_ORDER"]);
    trade.arrives(3);
    assert_eq!(trade.fills(3, "O", 4), ["DONE"]);
    assert_eq!(trade.fills(1, "B", 6), ["sell 6 at 1.50"]);
}

/// While the policy keeps the stops, a stop covers what is above the owner's order.
#[test]
fn t_fsm_317_what_the_owners_order_does_not_cover_is_named() {
    let mut trade = Leaving::holding(4, 10);
    assert_eq!(limits(&mut trade, 130), ["sell 4 at 1.30", "OWNER_ORDER"]);
    trade.arrives(2);
    assert_eq!(told(&trade), None);
    assert_eq!(trade.fills(1, "B", 3), NOTHING);
    assert_eq!(told(&trade), Some(NotClosed::Uncovered(3)));
    trade.fills(1, "C", 3);
    assert_eq!(told(&trade), Some(NotClosed::Uncovered(6)));
    // A policy with stops covers it.
    let mut handed_back = trade.copy();
    sets(&mut handed_back, SYSTEM);
    assert_eq!(told(&handed_back), None);
    // So does the end of what is above it.
    trade.takes_back("C", 3);
    trade.takes_back("B", 3);
    assert_eq!(told(&trade), None);

    let mut stopped = guarded(day);
    stopped = with_the_owners(stopped);
    stopped.fills(3, "O", 4);
    assert_eq!(told(&stopped), None);
}

#[test]
fn t_fsm_296_and_270_user_managed_ends_the_rounds_and_every_sell_of_the_engine() {
    let of_the_owner = Management::UserManaged { target_pct: None };
    for mut trade in [stopping(), flattening()] {
        let ends = ["cancel 3 OWNER_TAKES_OVER", "DONE"];
        assert_eq!(sets(&mut trade, WITHOUT_A_TARGET), ends);
        assert_eq!(management(&trade), of_the_owner);
        let taken = Some(NotClosed::TakenOver { can_end: false });
        assert_eq!(told(&trade), taken);
        assert_eq!(exits(&trade), StandingExits::default());
        // A refused cancel is decided again, until the order is dead.
        trade.leaves();
        assert_eq!(trade.is_said(3, ReportedStatus::CancelRefused, 0), NOTHING);
        assert_eq!(trade.is_there(3, 0), NOTHING);
        assert_eq!(trade.waits(RUNG_INTERVAL - 1), NOTHING);
        let again = ["cancel 3 OWNER_TAKES_OVER"];
        assert_eq!(trade.waits(1), again);
        trade.leaves();
        assert_eq!(trade.is_cancelled(3, 0), NOTHING);
        // No stop is judged any more.
        assert_eq!(bids_at(&mut trade, 70 * MINUTE, 10), NOTHING);
        assert_eq!(trade.protection().state, ProtectionState::None);
        assert_eq!(told(&trade), Some(NotClosed::TakenOver { can_end: false }));
    }
}

/// Every step of the ladder ends by it: with an order at the venue, and without one.
#[test]
fn t_fsm_296_every_step_of_the_rounds_ends() {
    let mut in_pause = Leaving::holding(10, 10);
    in_pause.stops();
    in_pause.leaves();
    in_pause.is_rejected(2, RejectClass::Temporary);
    let mut ended = Leaving::holding(10, 10);
    ended.stops();
    ended.leaves();
    ended.is_rejected(2, RejectClass::Permanent);
    for mut trade in [in_pause, ended] {
        assert_eq!(sets(&mut trade, WITHOUT_A_TARGET), ["DONE"]);
        assert_eq!(trade.waits(MINUTE), NOTHING);
    }

    let ends = ["cancel 2 OWNER_TAKES_OVER", "DONE"];
    for mut trade in [Leaving::at_rung(2), Leaving::at_the_market()] {
        assert_eq!(sets(&mut trade, WITHOUT_A_TARGET), ends);
    }
    // One whose order nobody knows about: it is cancelled as soon as it is found.
    let mut trade = Leaving::unsure_of_the_market_order();
    assert_eq!(sets(&mut trade, WITHOUT_A_TARGET), ["DONE"]);
    assert_eq!(trade.is_there(2, 0), ["cancel 2 OWNER_TAKES_OVER"]);
    // One that clears, for the owner's order that waits: it is withdrawn.
    let mut trade = guarded(day);
    limits(&mut trade, 130);
    assert_eq!(
        sets(&mut trade, WITHOUT_A_TARGET),
        ["cancel 2 OWNER_TAKES_OVER", "DONE"]
    );
    trade.is_cancelled(2, 0);
    assert_eq!(on_sale(&trade), 0);
    assert_eq!(told(&trade), Some(NotClosed::TakenOver { can_end: false }));
}

/// 13 §5c, point 7: the cancel of a sell that the engine placed is the same command.
#[test]
fn t_fsm_270_the_cancel_of_a_target_takes_the_position_over() {
    let of_the_owner = Management::UserManaged { target_pct: None };
    let mut trade = guarded(day);
    assert_eq!(cancels(&mut trade, 2), ["cancel 2 OWNER_TAKES_OVER"]);
    assert_eq!(management(&trade), of_the_owner);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), NOTHING);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    assert_eq!(trade.bids(10), NOTHING);
    assert_eq!(trade.protection().state, ProtectionState::None);
    // What the entry still buys gets no target either.
    let mut trade = stopping();
    let ends = ["cancel 3 OWNER_TAKES_OVER", "DONE"];
    assert_eq!(cancels(&mut trade, 3), ends);
    assert_eq!(management(&trade), of_the_owner);
    // The cancel of an entry is one, and the policy stays.
    let mut trade = Leaving::covered(4, 10);
    let before = management(&trade);
    assert_eq!(cancels(&mut trade, 1), ["cancel 1 OWNER"]);
    assert_eq!(management(&trade), before);
}

/// T-FSM-269: with TRG on the target stays, where a rule has moved it too.
#[test]
fn t_fsm_269_with_a_target_only_the_ladder_ends() {
    let quarter = Management::UserManaged {
        target_pct: Some(Pct::from_micros(250_000)),
    };
    let mut trade = guarded(day);
    assert_eq!(sets(&mut trade, WITH_A_TARGET), NOTHING);
    assert_eq!(management(&trade), quarter);
    assert_eq!(trade.bids(10), NOTHING);

    let mut trade = stopping();
    let ends = ["cancel 3 OWNER_TAKES_OVER", "DONE"];
    assert_eq!(sets(&mut trade, WITH_A_TARGET), ends);
    trade.leaves();
    // The ladder's order is dead first.
    assert_eq!(trade.waits(SECOND), NOTHING);
    assert_eq!(trade.is_cancelled(3, 0), ["sell 10 at 1.50"]);

    // At the time stop with a gain the target went to 5 % above the cost.
    let mut trade = guarded(day);
    assert_eq!(
        bids_at(&mut trade, 15 * MINUTE, 125),
        ["cancel 2 REPLACEMENT"]
    );
    sets(&mut trade, WITH_A_TARGET);
    let moved = Management::UserManaged {
        target_pct: Some(Pct::from_micros(50_000)),
    };
    assert_eq!(management(&trade), moved);

    // Nobody has ever named one.
    let mut trade = Leaving::holding(10, 10);
    let trade_id = trade.trade();
    let policy = WITH_A_TARGET;
    let reason = refused(&mut trade, What::Policy { trade_id, policy });
    assert_eq!(reason.code, ReasonCode::TargetProvenanceBroken);
}

/// T-FSM-257, 13 §4: the shield and the target are those that the trade was made with.
#[test]
fn t_fsm_257_a_position_that_is_handed_back_is_protected_again() {
    let mut trade = guarded(day);
    cancels(&mut trade, 2);
    let mut early = trade.copy();
    trade.leaves();
    trade.is_cancelled(2, 0);
    assert_eq!(sets(&mut trade, SYSTEM), ["sell 10 at 1.50"]);
    assert_eq!(management(&trade), kept_by(Kind::Rapid));
    trade.arrives(3);
    let clears = ["cancel 3 STOP_LADDER", "CLEARING RUNG0"];
    assert_eq!(trade.bids(48), clears);

    // The old target counts until it is dead.
    early.leaves();
    assert_eq!(sets(&mut early, Policy::ProtectionOnly), NOTHING);
    assert_eq!(on_sale(&early), 10);
    assert_eq!(early.is_cancelled(2, 0), ["sell 10 at 1.50"]);

    // One that the owner has opened gets the Day Shield, and its target when the ticket named one.
    let mut manual = Leaving::covered(10, 10);
    sets(&mut manual, SYSTEM);
    assert_eq!(management(&manual), kept_by(Kind::Day));
    let mut bare = Leaving::holding(10, 10);
    sets(&mut bare, Policy::ProtectionOnly);
    let without_a_target = Management::ProtectionOnly {
        shield: Kind::Day,
        target_pct: None,
    };
    assert_eq!(management(&bare), without_a_target);
    assert_eq!(bare.bids(48), ["sell 10 at 0.46", "RUNG0"]);
}

/// The rule that has waited longest acts at once (13 §4: the age counts from the first fill).
#[test]
fn t_fsm_257_a_rule_that_is_breached_at_the_hand_back_acts_at_once() {
    let mut trade = guarded(day);
    cancels(&mut trade, 2);
    trade.leaves();
    trade.is_cancelled(2, 0);
    is_at(&mut trade, 61 * MINUTE);
    assert_eq!(sets(&mut trade, SYSTEM), ["sell 10 at the market", "MKT"]);
    assert_eq!(trade.exit().stop(), Some(StopExit::MaxHold));
}

/// 13 §5c, point 12. What is said before a hand-back is what the hand-back then does, for each rule
/// and at each age, and nothing is sold by saying it.
#[test]
fn t_fsm_257_what_a_hand_back_would_sell_at_once_is_said_before_it() {
    use OrderMark::*;
    let due = |trade: &Leaving| {
        let hand_back = trade.desk.account.hand_back(trade.trade());
        hand_back.map(|it| it.due)
    };
    let mut trade = guarded(day);
    assert_eq!(due(&trade), None, "the engine has it");
    cancels(&mut trade, 2);
    trade.leaves();
    trade.is_cancelled(2, 0);
    // The target is 1.50 and the hard stop 0.48. After the time stop the target is at 1.26 with a
    // profit and at 1.23 with a loss, and at 0.90 after the soft stop.
    let cases = [
        (1, 120, None),
        (1, 48, Some(HardStop)),
        (1, 49, None),
        (1, 150, Some(FillProtection)),
        (1, 149, None),
        (16, 126, Some(TimeStopProfitLock)),
        (16, 125, None),
        (16, 119, None),
        (16, 60, None),
        (59, 119, None),
        (60, 119, Some(MaxHold)),
        (61, 48, Some(HardStop)),
    ];
    for (minute, cents, expected) in cases {
        let mut trade = trade.copy();
        assert_eq!(bids_at(&mut trade, minute * MINUTE, cents), NOTHING);
        assert_eq!(due(&trade), Some(expected), "{minute} min at {cents}");
        sets(&mut trade, SYSTEM);
        assert_eq!(due(&trade), None);
        let sells_now = match trade.order(trade.orders.len()).asked_terms().price {
            OrderPrice::Limit(limit) => limit <= px(cents),
            OrderPrice::Market => true,
        };
        assert_eq!(sells_now, expected.is_some(), "{minute} min at {cents}");
    }
    // An old bid rules nothing out, but the longest hold needs none.
    trade.bids(119);
    is_at(&mut trade, 30 * MINUTE);
    trade.does(What::Tick);
    assert_eq!(due(&trade), None);
    is_at(&mut trade, 60 * MINUTE);
    trade.does(What::Tick);
    assert_eq!(due(&trade), Some(Some(MaxHold)));
    // Nothing is judged at night, and nothing is said about a position that is being sold.
    let mut flatten = trade.copy();
    flattens(&mut flatten);
    assert_eq!(due(&flatten), None);
    night_begins(&mut trade);
    assert_eq!(due(&trade), None);
}

/// It judges by the shield that the trade was made with, and by the target that rests again after
/// the hand-back.
#[test]
fn t_fsm_257_a_hand_back_is_judged_by_the_shield_and_the_target_of_the_trade() {
    let day_with_the_rescue: Settings = |_, _| shipped(Kind::Day);
    let as_shipped: Settings = |_, kind| shipped(kind);
    for (settings, minute, cents, expected) in [
        // The target of 1.23 is more than 20 % above it.
        (day_with_the_rescue, 16, 102, OrderMark::StaleSellRescue),
        // The Rapid Shield gives up at 0.96, and the Day Shield at 0.48.
        (as_shipped, 1, 96, OrderMark::HardStop),
    ] {
        let mut trade = guarded(settings);
        cancels(&mut trade, 2);
        trade.leaves();
        trade.is_cancelled(2, 0);
        for (cents, expected) in [(cents, Some(expected)), (cents + 1, None)] {
            let mut trade = trade.copy();
            bids_at(&mut trade, minute * MINUTE, cents);
            let due = trade.desk.account.hand_back(trade.trade());
            assert_eq!(due, Some(HandBack { due: expected }), "{cents}");
            // The hand-back does what was said before it. The rescue needs the target to rest.
            sets(&mut trade, SYSTEM);
            if trade.desk.account.exit(trade.trade()).is_none() {
                trade.arrives(3);
            }
            let exit = trade.desk.account.exit(trade.trade());
            assert_eq!(exit.map(Exit::mark), expected, "{cents}");
        }
    }
}

#[test]
fn t_fsm_302_the_owners_own_order_goes_on_at_a_takeover() {
    for with_target in [false, true] {
        let policy = Policy::UserManaged { with_target };
        let mut trade = over_a_stop();
        assert_eq!(sets(&mut trade, policy), NOTHING);
        let taken = |can_end| Some(NotClosed::TakenOver { can_end });
        assert_eq!(told(&trade), taken(false));
        assert_eq!(trade.stood(), "OWNER_ORDER");
        assert_eq!(exits(&trade).stop, None);
        assert_eq!(bids_at(&mut trade, 70 * MINUTE, 10), NOTHING);
        assert_eq!(trade.fills(4, "O", 4), NOTHING);
        // T-FSM-293, or T-FSM-269 with a target.
        let left = trade.is_cancelled(4, 4);
        if with_target {
            assert_eq!(left, ["sell 6 at 1.50", "DONE"]);
        } else {
            assert_eq!(left, ["DONE"]);
            assert_eq!(told(&trade), Some(NotClosed::OwnersEnded));
        }
    }
}

/// While a stop replaces it: a cancel that has not left never leaves, and one that has can end it.
#[test]
fn t_fsm_302_a_cancel_on_its_way_can_still_end_the_owners_order() {
    let mut trade = with_the_owners(guarded(day));
    trade.bids(48);
    let mut sent = trade.copy();
    let cancel = trade.held.remove(0);
    assert_eq!(sets(&mut trade, WITHOUT_A_TARGET), ["OWNER_ORDER"]);
    assert_eq!(told(&trade), Some(NotClosed::TakenOver { can_end: false }));
    let late = trade.desk.step(What::Release(cancel));
    assert_eq!(late.commands, []);
    assert_eq!(on_sale(&trade), 10);

    sent.leaves();
    assert_eq!(sets(&mut sent, WITHOUT_A_TARGET), ["OWNER_ORDER"]);
    assert_eq!(told(&sent), Some(NotClosed::TakenOver { can_end: true }));
    // It is not decided again when the venue refuses it.
    sent.is_said(3, ReportedStatus::CancelRefused, 0);
    sent.is_there(3, 0);
    assert_eq!(sent.waits(MINUTE), NOTHING);
}

#[test]
fn t_fsm_297_and_268_an_exit_of_the_owner_ends_with_its_session() {
    let mut trade = with_the_owners(guarded(day));
    trade.is_said(3, ReportedStatus::Expired, 0);
    let mut flatten = flattening();
    night_begins(&mut flatten);
    assert_eq!(flatten.stood(), "DONE");
    assert_eq!(told(&flatten), Some(NotClosed::SessionClosed));
    assert_eq!(exits(&flatten), StandingExits::default());
    // The next session begins with the target.
    flatten.is_said(3, ReportedStatus::Expired, 0);
    over_night(&mut flatten, |_| {}, 5 * MINUTE);
    flatten.bids(100);
    let target = flatten.order(4).created();
    assert_eq!(target.purpose, super::hold::PROTECTION);
}

/// The next step after a restart, when the engine has read its records.
#[test]
fn t_fsm_298_a_flatten_is_taken_up_again_in_its_session() {
    let mut trade = flattening();
    // It waits until the venue has said what became of its order.
    let held = ["HELD RUNG0 MARKET_SELL_REFUSED_LIVE_SELL"];
    assert_eq!(trade.restarts(), held);
    assert!(exits(&trade).flatten);
    assert_eq!(trade.bids(100), NOTHING);
    let clears = ["cancel 3 STOP_LADDER", "CLEARING RUNG0"];
    assert_eq!(trade.is_there(3, 0), clears);
    trade.leaves();
    assert_eq!(trade.is_cancelled(3, 0), ["sell 10 at 0.98", "RUNG0"]);

    // One without an order goes on at once, and no target comes before it.
    let mut trade = guarded(day);
    trade.bids(100);
    flattens(&mut trade);
    trade.leaves();
    trade.restarts();
    trade.bids(100);
    let cancelled = answered(trade.orders[1], ReportedStatus::Cancelled, 0);
    assert_eq!(trade.does(cancelled), ["sell 10 at 0.98", "RUNG0"]);

    // While nothing is held it still waits for the entry.
    let mut trade = Leaving::new();
    trade.enters(10, None);
    flattens(&mut trade);
    assert_eq!(trade.restarts(), NOTHING);
    trade.is_there(1, 0);
    trade.bids(100);
    assert_eq!(trade.fills(1, "A", 4), ["sell 4 at 0.98", "RUNG0"]);
}

/// In a later session it is dropped, and the owner is told.
#[test]
fn t_fsm_298_a_flatten_of_an_earlier_session_is_not_taken_up() {
    let mut trade = flattening();
    over_night(&mut trade, |_| {}, 5 * MINUTE);
    assert_eq!(told(&trade), Some(NotClosed::FlattenDropped));
    trade.bids(100);
    trade.does(answered(trade.orders[2], ReportedStatus::Expired, 0));
    let target = trade.order(4).created();
    assert_eq!(target.purpose, super::hold::PROTECTION);
}

/// A flatten that was over leaves nothing to take up.
#[test]
fn t_fsm_298_what_had_ended_is_not_taken_up() {
    let mut trade = flattening();
    trade.fills(3, "S", 10);
    assert_eq!(trade.restarts(), ["NONE"][..0]);
    assert!(trade.desk.account.exit(trade.trade()).is_none());

    let mut trade = flattening();
    sets(&mut trade, WITHOUT_A_TARGET);
    trade.leaves();
    trade.restarts();
    assert!(trade.desk.account.exit(trade.trade()).is_none());
    // The takeover stands, and so does its cancel.
    assert_eq!(trade.is_there(3, 0), ["cancel 3 OWNER_TAKES_OVER"]);
    let of_the_owner = Management::UserManaged { target_pct: None };
    assert_eq!(management(&trade), of_the_owner);
}

#[test]
fn t_fsm_298_the_owners_own_order_goes_on_after_a_restart() {
    let mut trade = with_the_owners(guarded(day));
    assert_eq!(trade.restarts(), NOTHING);
    assert_eq!(trade.stood(), "OWNER_ORDER");
    assert_eq!(
        told(&trade),
        Some(NotClosed::OwnersUnknown(trade.orders[2]))
    );
    assert_eq!(exits(&trade).limit_exit, Some(px(130)));
    assert_eq!(trade.is_there(3, 0), NOTHING);
    assert_eq!(told(&trade), None);
    assert_eq!(trade.bids(100), NOTHING);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    let clears = ["cancel 3 STOP_LADDER", "CLEARING RUNG0"];
    assert_eq!(trade.bids(48), clears);
}

/// Point 6 of the review, both sides of it: the same trade with a restart and without one. The
/// stop stood before the owner's order, and the price has recovered since.
#[test]
fn t_fsm_298_a_stop_before_the_owners_order_stands_on_only_while_it_is_breached() {
    let mut runs = over_a_stop();
    let mut starts = runs.copy();
    starts.restarts();
    starts.is_there(4, 0);
    let stop = Some(StopExit::HardStop);
    assert_eq!(starts.exit().stop(), stop);
    for trade in [&mut runs, &mut starts] {
        assert_eq!(trade.bids(100), NOTHING);
        assert_eq!(cancels(trade, 4), ["cancel 4 OWNER"]);
        trade.leaves();
    }
    // The engine that ran on sells: a stop that was decided stands until the position is flat.
    assert_eq!(runs.is_cancelled(4, 0), ["sell 10 at 0.98", "RUNG0"]);
    // After a restart nobody has confirmed it, and the target comes back.
    assert_eq!(starts.is_cancelled(4, 0), ["sell 10 at 1.50", "DONE"]);

    // Still breached after the restart: it is the same stop, and cancels nothing again.
    let mut breached = over_a_stop();
    breached.restarts();
    breached.is_there(4, 0);
    assert_eq!(breached.bids(48), NOTHING);
    let over = NotClosed::OverAStop(StopExit::HardStop);
    assert_eq!(told(&breached), Some(over));
    cancels(&mut breached, 4);
    breached.leaves();
    let goes_on = ["sell 10 at 0.46", "RUNG0"];
    assert_eq!(breached.is_cancelled(4, 0), goes_on);
}

/// 13 §5c, point 9: the order of the two commands decides.
#[test]
fn t_fsm_298_of_a_flatten_and_a_limit_exit_the_later_one_is_taken_up() {
    // The limit exit came later, and the venue had not answered yet.
    let mut trade = flattening();
    limits(&mut trade, 130);
    trade.leaves();
    trade.is_cancelled(3, 0);
    trade.leaves();
    trade.restarts();
    assert_eq!(trade.stood(), "OWNER_ORDER");
    trade.is_there(4, 0);
    assert!(!exits(&trade).flatten);
    assert_eq!(trade.waits(MINUTE), NOTHING);

    // The flatten came later.
    let mut trade = with_the_owners(guarded(day));
    flattens(&mut trade);
    trade.leaves();
    trade.restarts();
    trade.bids(100);
    let clears = ["cancel 3 STOP_LADDER", "CLEARING RUNG0"];
    assert_eq!(trade.is_there(3, 0), clears);
}

/// 13 §5c, point 10: no order of it exists, and its price can be old.
#[test]
fn t_fsm_298_a_limit_exit_that_waited_is_dropped() {
    let mut trade = guarded(day);
    limits(&mut trade, 130);
    trade.leaves();
    trade.restarts();
    assert_eq!(told(&trade), Some(NotClosed::LimitExitDropped));
    assert_eq!(exits(&trade), StandingExits::default());
    // The stops are judged first, for which they need a price.
    assert_eq!(trade.bids(100), NOTHING);
    let cancelled = answered(trade.orders[1], ReportedStatus::Cancelled, 0);
    // The engine had ended the target itself, so the venue has refused nothing.
    assert_eq!(trade.does(cancelled), ["sell 10 at 1.50"]);

    // Beside a flatten that waited for the venue's word on it the flatten goes on.
    let mut trade = flattening();
    limits(&mut trade, 130);
    trade.leaves();
    trade.restarts();
    trade.bids(100);
    assert!(told(&trade).is_some());
    let cancelled = answered(trade.orders[2], ReportedStatus::Cancelled, 0);
    assert_eq!(trade.does(cancelled), ["sell 10 at 0.98", "RUNG0"]);
    assert_eq!(told(&trade), Some(NotClosed::LimitExitDropped));

    // The new price of an order that works: the order is older than that wish, and ends.
    let mut trade = with_the_owners(guarded(day));
    let step = changes(&mut trade, 3, OrderPrice::Limit(px(125)));
    trade.reads(&step);
    trade.restarts();
    assert_eq!(
        told(&trade),
        Some(NotClosed::OwnersUnknown(trade.orders[2]))
    );
    trade.is_there(3, 0);
    assert_eq!(told(&trade), Some(NotClosed::LimitExitDropped));
}

/// The last record names no limit exit: a stop had replaced it, and its cancel has not left.
#[test]
fn t_fsm_298_an_order_that_a_stop_had_replaced_goes_on_until_the_stop_is_judged_again() {
    for (cents, follows, stands) in [
        (100, &[][..], "OWNER_ORDER"),
        // The stop came after that order, so it replaces it again.
        (
            48,
            &["cancel 3 STOP_LADDER", "CLEARING RUNG0"],
            "CLEARING RUNG0",
        ),
    ] {
        let mut trade = with_the_owners(guarded(day));
        trade.bids(48);
        trade.restarts();
        trade.is_there(3, 0);
        assert_eq!(trade.bids(cents), follows);
        assert_eq!(trade.stood(), stands);
    }
}

/// While the owner's order rests over a stop, the trade is exiting by that stop, also at a better
/// price. The shield says nothing new.
#[test]
fn t_fsm_291_the_shield_says_nothing_while_its_stop_stands() {
    let mut trade = over_a_stop();
    trade.bids(100);
    let said = trade.desk.journal.iter().filter_map(|it| match &it.event {
        Event::ShieldStateChanged(it) => Some(it.state),
        _ => None,
    });
    let once = [ShieldState::Armed, ShieldState::Exiting];
    assert_eq!(Vec::from_iter(said), once);
}

/// The journal says which of two is newer (13 §5c), so a new breach has a record of its own, also
/// where the stop had one before a restart.
#[test]
fn t_fsm_294_a_new_breach_after_a_restart_has_a_record_of_its_own() {
    let mut trade = over_a_stop();
    trade.restarts();
    trade.is_there(4, 0);
    trade.bids(48);
    let old = trade.desk.account.exit(trade.trade()).unwrap().decided_by();
    assert!(old.is_some());
    trade.bids(100);
    trade.bids(48);
    let exit = trade.desk.account.exit(trade.trade()).unwrap();
    assert_eq!(exit.stop(), Some(StopExit::HardStop));
    let mut records = trade.desk.journal.iter();
    let last = records.rfind(|it| matches!(it.event, Event::ShieldStateChanged(_)));
    assert_eq!(exit.decided_by(), last.map(|it| it.event_id));
    assert_ne!(exit.decided_by(), old);
}

/// 08, "Events that change no step": only the window starts an exit once more that the venue has
/// rejected for good.
#[test]
fn another_stop_does_not_start_an_exit_that_was_rejected_for_good() {
    let mut trade = Leaving::holding(10, 10);
    trade.stops();
    trade.leaves();
    trade.is_rejected(2, RejectClass::Permanent);
    assert_eq!(trade.exits_by(StopExit::MaxHold), NOTHING);
    assert_eq!(trade.stood(), "ENDED");
}

/// A policy that holds already gets no record, and the target is the one that was kept.
#[test]
fn the_target_of_a_policy_is_the_last_one_that_there_was() {
    let mut trade = guarded(day);
    bids_at(&mut trade, 15 * MINUTE, 125);
    sets(&mut trade, WITH_A_TARGET);
    let moved = management(&trade);
    let trade_id = trade.trade();
    let policy = WITH_A_TARGET;
    let step = trade.desk.step(What::Policy { trade_id, policy });
    assert_eq!(step.records, []);
    assert_eq!(management(&trade), moved);
    // It is the owner's target now, and no rule has moved it.
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 1.26"]);
    let mark = OrderMark::FillProtection;
    let purpose = trade.order(3).created().purpose;
    assert_eq!(purpose, OrderPurpose::Protect(mark));

    // After a time without one it is that of the plan.
    sets(&mut trade, WITHOUT_A_TARGET);
    sets(&mut trade, WITH_A_TARGET);
    let quarter = Management::UserManaged {
        target_pct: Some(Pct::from_micros(250_000)),
    };
    assert_eq!(management(&trade), quarter);
}

/// The owner has settled this order with the broker, which shows it working after all, and then it
/// ends. It is watched on, because it can still fill.
pub(super) fn ends_under_a_watch(trade: &mut Leaving, number: usize) {
    trade.restarts();
    let resolved = settled_with_the_broker(trade.orders[number - 1], "T-1");
    trade.does(What::ResolvedOffPlatform(resolved));
    trade.works(number, 0);
    trade.is_cancelled(number, 0);
    assert!(trade.order(number).has_ended() && trade.order(number).open_qty() > 0);
}

/// The cancel of a target that has ended takes nothing over, and a takeover asks nothing of one.
#[test]
fn t_fsm_270_a_target_that_has_ended_is_left_alone() {
    let mut trade = guarded(day);
    ends_under_a_watch(&mut trade, 2);
    let (order_id, cause) = (trade.orders[1], CancelCause::Owner);
    let mut cancelled = trade.copy();
    let step = cancelled.desk.step(What::Cancel { order_id, cause });
    assert_eq!(step.refused, Some(Refusal::NoOpenOrder(order_id)));
    assert_eq!(management(&cancelled), kept_by(Kind::Rapid));
    let (trade_id, policy) = (trade.trade(), WITHOUT_A_TARGET);
    let step = trade.desk.step(What::Policy { trade_id, policy });
    assert_eq!(step.refused, None);
}

/// T-FSM-257 for a trade that goes on after its end: what the owner had made of the one before it
/// is not how the first was planned.
#[test]
fn t_fsm_257_a_trade_that_continues_another_goes_back_to_the_plan_of_the_first() {
    let mut trade = Leaving::new();
    trade.desk.shield = day;
    trade.does(entry(Intent {
        entry: of_a_strategy(),
        ..intent(10)
    }));
    trade.arrives(1);
    sets(&mut trade, WITHOUT_A_TARGET);
    trade.is_cancelled(1, 0);
    trade.fills(1, "A", 4);
    let last = |trade: &Leaving| {
        let shares = trade.desk.account.trades.ledger.all();
        let share = shares.last().unwrap();
        (share.id.trade_id, share.management)
    };
    let (trade_id, before) = last(&trade);
    assert_ne!(trade_id, trade.trade());
    assert_eq!(before, Management::UserManaged { target_pct: None });
    let policy = SYSTEM;
    trade.does(What::Policy { trade_id, policy });
    assert_eq!(last(&trade).1, kept_by(Kind::Rapid));
}

/// T-FSM-257: a stop that stood before the takeover is decided anew.
#[test]
fn t_fsm_257_a_stop_that_the_takeover_ended_acts_again_at_the_hand_back() {
    let mut trade = over_a_stop();
    sets(&mut trade, WITHOUT_A_TARGET);
    let clears = ["cancel 4 STOP_LADDER", "CLEARING RUNG0"];
    assert_eq!(sets(&mut trade, SYSTEM), clears);
}

/// T-FSM-302: the flatten ends with the takeover, also when the venue never takes the owner's order.
#[test]
fn t_fsm_302_no_flatten_comes_back_when_the_owners_order_is_rejected() {
    let mut trade = flattening();
    limits(&mut trade, 130);
    trade.leaves();
    trade.is_cancelled(3, 0);
    trade.leaves();
    // The venue has not answered yet, so the flatten stands.
    assert!(exits(&trade).flatten);
    sets(&mut trade, WITHOUT_A_TARGET);
    assert_eq!(trade.is_rejected(4, RejectClass::Temporary), ["DONE"]);
}

/// The change of an order that is ended already for another one.
#[test]
fn an_order_that_gives_way_has_no_new_price() {
    let not_changed = |trade: &mut Leaving, number| {
        let before = (trade.stood().to_owned(), exits(trade));
        let step = changes(trade, number, OrderPrice::Limit(px(70)));
        let Some(Refusal::Because(reason)) = &step.refused else {
            panic!("{step:?}");
        };
        assert_eq!(reason.code, ReasonCode::OrderOfRunningExit);
        assert_eq!((trade.stood().to_owned(), exits(trade)), before);
    };
    let mut rung = stopping();
    limits(&mut rung, 60);
    not_changed(&mut rung, 3);
    let mut own = over_a_stop();
    own.bids(100);
    own.bids(48);
    assert_eq!(own.stood(), "CLEARING RUNG0");
    not_changed(&mut own, 4);
}

/// 10 §2: while the journal takes no records the cancel alone says that the owner took over.
#[test]
fn t_fsm_270_a_takeover_is_read_back_from_its_cancel() {
    for with_target in [false, true] {
        let mut trade = stopping();
        sets(&mut trade, Policy::UserManaged { with_target });
        let taken_over = management(&trade);
        let is_lost = |it: &Record| match &it.event {
            Event::AllocationChanged(changed) => changed.execution.is_none(),
            _ => false,
        };
        let known = trade.desk.journal.len();
        trade.desk.journal.retain(|it| !is_lost(it));
        assert_eq!(trade.desk.journal.len(), known - 1);
        trade.restarts();
        assert_eq!(management(&trade), taken_over);
    }
}

/// A takeover that was given back is over, whatever its cancel says later.
#[test]
fn a_takeover_that_was_given_back_does_not_come_back_after_a_restart() {
    let mut trade = guarded(day);
    cancels(&mut trade, 2);
    trade.leaves();
    sets(&mut trade, SYSTEM);
    // The venue refuses the cancel, and it is decided again: it lasts until the order is dead. It no
    // longer says that the owner takes over, since the hand-back is the newer word (ADR-0058).
    trade.is_said(2, ReportedStatus::CancelRefused, 0);
    trade.is_there(2, 0);
    assert_eq!(trade.waits(RUNG_INTERVAL), ["cancel 2 OWNER"]);
    trade.restarts();
    assert_eq!(management(&trade), kept_by(Kind::Rapid));
}

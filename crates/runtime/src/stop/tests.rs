//! What follows from a list, without a clock, a journal or a trading core. The stop that runs is
//! tested with a trading core (`trading_core/tests/planned_stop.rs`) and with an engine
//! (`engine/tests/planned_stop.rs`).

use super::*;
use intellect_core::contract::{ExposureKey, Holding};
use intellect_core::enums::{Environment, Side};
use intellect_core::id::OrderId;
use intellect_core::num::Qty;
use intellect_core::scope::{AccountRef, VenueId};
use intellect_core::trading_types::StopProtection::{
    AtBroker, AwaitsSettlement, ExitRuns, LegExposed, Unprotected, WithEngine,
};
use intellect_core::trading_types::{
    OpenOrderAtStop, OrderAtStop, OrderState, PositionAtStop, StopProtection,
};
use std::num::NonZeroU32;
use trading::account::WaitsAtStop::{Always, No, UntilKnown};
use trading::account::{AtEnd, WaitsAtStop};

const SINCE: TsNs = TsNs(1);

fn account() -> AccountRef {
    AccountRef::new(VenueId::Ibkr, Environment::Paper, "DU1234567").unwrap()
}

fn position(qty: i64, protection: StopProtection, waits: WaitsAtStop) -> AtEnd<PositionAtStop> {
    let contract = "SPXW:SPX:20270310:5900:C".parse().unwrap();
    AtEnd {
        shown: PositionAtStop {
            position: ExposureKey {
                account: account(),
                holding: Holding::Contract(contract),
            },
            qty: Qty::new(qty),
            simulated: false,
            protection,
        },
        waits,
    }
}

fn order(n: u8, open_qty: u32, at_stop: OrderAtStop, waits: WaitsAtStop) -> AtEnd<OpenOrderAtStop> {
    let mut id = *b"\x01\x9b\x76\xda\xa8\x7b\x7f\x5a\x87\x5c\0\0\0\0\0\0";
    id[15] = n;
    AtEnd {
        shown: OpenOrderAtStop {
            order_id: OrderId::from_bytes(id).unwrap(),
            account: account(),
            contract: "SPXW:SPX:20270310:5900:C".parse().unwrap(),
            side: Side::Buy,
            open_qty: NonZeroU32::new(open_qty).unwrap(),
            simulated: false,
            state: OrderState::Acked,
            at_stop,
        },
        waits,
    }
}

fn holds(position: AtEnd<PositionAtStop>) -> Seen {
    let mut seen = Seen::default();
    seen.at.open.positions.push(position);
    seen
}

fn works(order: AtEnd<OpenOrderAtStop>) -> Seen {
    let mut seen = Seen::default();
    seen.at.open.orders.push(order);
    seen
}

fn not_ready(venues: &[VenueId]) -> Seen {
    let mut seen = Seen::default();
    seen.at.venues_not_ready = venues.to_vec();
    seen
}

fn latched(causes: &[HaltCause]) -> Seen {
    Seen {
        halts: causes.iter().map(|cause| (*cause, SINCE)).collect(),
        ..Seen::default()
    }
}

fn hangs(cause: HaltCause) -> Seen {
    Seen {
        hangs: Some((cause, SINCE)),
        ..Seen::default()
    }
}

fn silent() -> Seen {
    Seen {
        is_silent: true,
        ..Seen::default()
    }
}

fn unnamed() -> Seen {
    let mut seen = Seen::default();
    seen.at.open.is_all_named = false;
    seen
}

/// 19 §4: each of the three reasons to ask, and what is none.
#[test]
fn t_rel_004_a_quit_asks_when_something_is_open_or_unknown_or_the_market_is_near() {
    let in_window = Seen {
        in_window: true,
        ..Seen::default()
    };
    let fees = {
        let mut seen = Seen::default();
        seen.at.open.fees_not_final = 3;
        seen
    };
    let unfinished = Seen {
        is_start_unfinished: true,
        ..Seen::default()
    };
    for (seen, asks) in [
        (Seen::default(), false),
        (in_window, true),
        (unfinished, true),
        (holds(position(1, WithEngine, No)), true),
        (holds(position(-1, AwaitsSettlement, No)), true),
        (works(order(1, 1, OrderAtStop::Ends, No)), true),
        (not_ready(&[VenueId::Ibkr]), true),
        (silent(), true),
        (unnamed(), true),
        // Receipts are information, and a halt stays the owner's.
        (fees, false),
        (latched(&[HaltCause::DatabaseIntegrity]), false),
    ] {
        assert_eq!(seen.needs_confirmation(), asks, "{seen:?}");
    }
}

/// The rule of the token, one change after the other.
#[test]
fn t_api_008_only_what_the_owner_has_not_seen_voids_a_token() {
    let long = |qty, protection| holds(position(qty, protection, UntilKnown));
    let entry = |n, qty, at_stop| works(order(n, qty, at_stop, UntilKnown));
    let nothing = Seen::default;
    let two = [HaltCause::DatabaseIntegrity, HaltCause::EngineHeartbeatAge];
    for (confirmed, now, is_void) in [
        (long(2, WithEngine), long(2, WithEngine), false),
        (nothing(), long(1, AtBroker), true),
        (long(2, AtBroker), long(3, AtBroker), true),
        (long(2, AtBroker), long(1, AtBroker), false),
        // Another side is another position.
        (long(2, AtBroker), long(-1, AtBroker), true),
        (long(-2, AtBroker), long(-1, AtBroker), false),
        (long(2, AtBroker), nothing(), false),
        // The protection.
        (long(2, AtBroker), long(2, Unprotected), true),
        (long(2, WithEngine), long(2, ExitRuns), true),
        (long(2, ExitRuns), long(2, LegExposed), true),
        (long(2, Unprotected), long(2, AtBroker), false),
        (long(2, ExitRuns), long(2, AwaitsSettlement), false),
        // The orders.
        (nothing(), entry(1, 1, OrderAtStop::Cancelled), true),
        (
            entry(1, 1, OrderAtStop::Cancelled),
            entry(2, 1, OrderAtStop::Cancelled),
            true,
        ),
        (
            entry(1, 2, OrderAtStop::Cancelled),
            entry(1, 3, OrderAtStop::Cancelled),
            true,
        ),
        (
            entry(1, 2, OrderAtStop::Cancelled),
            entry(1, 1, OrderAtStop::Cancelled),
            false,
        ),
        (
            entry(1, 1, OrderAtStop::Cancelled),
            entry(1, 1, OrderAtStop::MayFill),
            true,
        ),
        (
            entry(1, 1, OrderAtStop::MayFill),
            entry(1, 1, OrderAtStop::Cancelled),
            false,
        ),
        // The brokers, and what is not known.
        (nothing(), not_ready(&[VenueId::Ibkr]), true),
        (not_ready(&[VenueId::Ibkr]), nothing(), false),
        (
            not_ready(&[VenueId::Ibkr]),
            not_ready(&[VenueId::Tastytrade]),
            true,
        ),
        (nothing(), silent(), true),
        (silent(), silent(), false),
        (nothing(), unnamed(), true),
        // The halts, also one that only the list names.
        (nothing(), latched(&two[..1]), true),
        (latched(&two[..1]), latched(&two[..1]), false),
        (latched(&two[..1]), latched(&two), true),
        (latched(&two), nothing(), false),
        (nothing(), hangs(HaltCause::JournalAppendFailures), true),
        (
            hangs(HaltCause::EngineHeartbeatAge),
            hangs(HaltCause::EngineHeartbeatAge),
            false,
        ),
        (
            hangs(HaltCause::EngineHeartbeatAge),
            hangs(HaltCause::JournalAppendFailures),
            true,
        ),
    ] {
        assert_eq!(
            now.outgrows(&confirmed),
            is_void,
            "{confirmed:?} then {now:?}"
        );
    }
}

/// What the stop waits for (08 §Platform mode): `None` when it has finished. Else whether only the
/// owner's word is missing, which is asked for at once and not after the limit.
#[test]
fn t_fsm_319_a_stop_waits_for_what_runs_and_asks_at_once_for_what_is_new() {
    let nothing = Seen::default;
    let long = |qty, protection, waits| holds(position(qty, protection, waits));
    let buy = |at_stop, waits| works(order(1, 1, at_stop, waits));
    let comparing = {
        let mut seen = not_ready(&[VenueId::Ibkr]);
        seen.at.is_comparing = true;
        seen
    };
    let uncommitted = Seen {
        has_uncommitted: true,
        ..Seen::default()
    };
    let has_unwritten = {
        let mut seen = Seen::default();
        seen.at.has_unwritten = true;
        seen
    };
    for (confirmed, now, expected) in [
        (nothing(), nothing(), None),
        // A position that is held as the owner has seen it.
        (long(2, WithEngine, No), long(2, WithEngine, No), None),
        (nothing(), long(2, WithEngine, No), Some(true)),
        (long(1, WithEngine, No), long(2, WithEngine, No), Some(true)),
        // An exit is waited for, whether the owner has seen it or not.
        (nothing(), long(2, ExitRuns, Always), Some(false)),
        (
            long(2, ExitRuns, Always),
            long(2, ExitRuns, Always),
            Some(false),
        ),
        // Without protection: it holds the stop up until the owner has seen it so.
        (
            long(2, AtBroker, No),
            long(2, Unprotected, UntilKnown),
            Some(false),
        ),
        (
            long(2, Unprotected, UntilKnown),
            long(2, Unprotected, UntilKnown),
            None,
        ),
        // An entry has to be dead, and what may still fill has to be known.
        (
            buy(OrderAtStop::Cancelled, Always),
            buy(OrderAtStop::Cancelled, Always),
            Some(false),
        ),
        (
            buy(OrderAtStop::MayFill, UntilKnown),
            buy(OrderAtStop::MayFill, UntilKnown),
            None,
        ),
        (
            nothing(),
            buy(OrderAtStop::MayFill, UntilKnown),
            Some(false),
        ),
        (nothing(), buy(OrderAtStop::Stays, No), None),
        // A broker that the owner has seen away is waited for only while it compares.
        (
            not_ready(&[VenueId::Ibkr]),
            not_ready(&[VenueId::Ibkr]),
            None,
        ),
        (nothing(), not_ready(&[VenueId::Ibkr]), Some(false)),
        (not_ready(&[VenueId::Ibkr]), comparing, Some(false)),
        (nothing(), silent(), Some(false)),
        (unnamed(), unnamed(), None),
        (nothing(), unnamed(), Some(false)),
        (
            nothing(),
            latched(&[HaltCause::DatabaseIntegrity]),
            Some(false),
        ),
        (
            latched(&[HaltCause::DatabaseIntegrity]),
            latched(&[HaltCause::DatabaseIntegrity]),
            None,
        ),
        (
            nothing(),
            hangs(HaltCause::JournalAppendFailures),
            Some(false),
        ),
        (nothing(), uncommitted, Some(false)),
        (nothing(), has_unwritten, Some(false)),
    ] {
        let found = now.unfinished(&confirmed);
        let found = found.map(|left| left.is_only_news);
        assert_eq!(found, expected, "{confirmed:?} then {now:?}");
    }
}

/// The question names what is unfinished, and nothing that stays as it is.
#[test]
fn t_fsm_319_the_list_of_a_running_stop_holds_only_what_is_unfinished() {
    let mut confirmed = latched(&[HaltCause::DatabaseIntegrity]);
    let sell = order(1, 2, OrderAtStop::Stays, No);
    confirmed.at.open.positions = vec![position(2, AtBroker, No)];
    confirmed.at.open.orders = vec![sell.clone()];
    let mut now = confirmed.clone();
    let entry = order(2, 1, OrderAtStop::Cancelled, Always);
    now.at.open.orders = vec![sell, entry.clone()];
    let left = now.unfinished(&confirmed).unwrap().left;
    assert_eq!(left.at.open.orders, [entry]);
    assert!(left.at.open.positions.is_empty() && left.halts.is_empty());
    assert!(left.says_state_known());

    // Only a record waits: no line says so, and an empty list would say that all has finished.
    let mut unwritten = confirmed.clone();
    unwritten.has_uncommitted = true;
    let left = unwritten.unfinished(&confirmed).unwrap().left;
    assert!(left.at.open.positions.is_empty() && left.at.open.orders.is_empty());
    assert!(!left.says_state_known());
    // The owner's answer to a list without it holds all the same.
    assert!(!left.outgrows(&confirmed.with_nothing_left()));
    assert!(confirmed.with_nothing_left().says_state_known());
}

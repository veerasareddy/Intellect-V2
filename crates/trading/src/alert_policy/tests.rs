//! The keys and the texts of the alerts (17 §3, §8).

mod changes;

use super::*;
use crate::account::{AtEnd, AtStop, NotClosed, OpenGap, WaitsAtStop};
use intellect_core::contract::AllocationId;
use intellect_core::contract::VenueContractRef;
use intellect_core::enums::Environment;
use intellect_core::enums::{Book, Shield, Structure};
use intellect_core::event::{
    OrderCancelRequested, OrderCancelled, OrderFill, OrderRejected, ReconcileResolved, Stream,
    TradePlanned, TradeStateChanged,
};
use intellect_core::id::{EventId, IdempotencyKey, SeededIds};
use intellect_core::num::{CurrencyCode, Money, Pct, Px, Qty};
use intellect_core::scope::{AccountRef, ExecKey, UnderlyingId, VenueId};
use intellect_core::signal_types::OrderPrice;
use intellect_core::time::MonoNs;
use intellect_core::trading_types::{HaltCause, StopProtection};
use intellect_core::trading_types::{
    NativeOrderIdentity, OrderContract, OrderTerms, PositionAtStop, ReceiptFigures, ReceiptReturn,
    ReportedContract, ReportedIds, StandingExits, StopExit, TimeInForce, TradeSource,
};
use std::num::NonZeroU32;

const SPEC: &str = include_str!("../../../../docs/spec/interface/17-alerts.md");
const NUMBER: &str = "DU1234567";
const AT: TsNs = TsNs(1_800_000_000_000_000_000);

fn account() -> AccountRef {
    format!("ibkr:paper:{NUMBER}").parse().unwrap()
}

fn exposure() -> ExposureKey {
    ExposureKey {
        account: account(),
        holding: Holding::Contract("SPY:SPY:20261112:590:C".parse().unwrap()),
    }
}

fn trade_id() -> TradeId {
    TradeId::draw(&mut SeededIds::new(7), AT).unwrap()
}

fn order_id() -> OrderId {
    OrderId::draw(&mut SeededIds::new(8), AT).unwrap()
}

fn record(event: Event) -> Record {
    let event_id = EventId::draw(&mut SeededIds::new(9), AT).unwrap();
    Record {
        event_id,
        stream: Stream::System,
        ts_ns: AT,
        mono_ns: MonoNs(0),
        causation_id: None,
        correlation_id: None,
        idempotency_key: IdempotencyKey::of(event_id.as_bytes()),
        event,
    }
}

/// An order for 1 000 contracts on this side.
fn asks(policy: &mut AlertPolicy, side: Side, events: Vec<Event>) -> Vec<Wish> {
    let order = |_| {
        Some(OrderFacts {
            trade_id: trade_id(),
            is_entry: side == Side::Buy,
            side,
            qty: 1_000,
            exposure: Some(exposure()),
        })
    };
    let say = |reason: &Reason| format!("It is {}", reason.code);
    let known = Known {
        order: &order,
        say: &say,
        at: &|_| "10:31:00 New York".to_owned(),
    };
    let events = events.into_iter();
    events
        .flat_map(|event| policy.wishes(&record(event), &known))
        .collect()
}

fn of(side: Side, event: Event) -> Vec<Wish> {
    asks(&mut AlertPolicy::default(), side, vec![event])
}

fn raised(wishes: &[Wish]) -> Vec<&Raise> {
    let raised = wishes.iter().filter_map(|wish| match wish {
        Wish::Raise(raise) => Some(raise),
        Wish::End { .. } => None,
    });
    raised.collect()
}

/// The only one that is raised.
fn only(wishes: &[Wish]) -> &Raise {
    let [raise] = raised(wishes)[..] else {
        panic!("{wishes:?}");
    };
    raise
}

fn ended(wishes: &[Wish]) -> Vec<Key> {
    let ended = wishes.iter().filter_map(|wish| match wish {
        Wish::End { key, .. } => Some(*key),
        Wish::Raise(_) => None,
    });
    ended.collect()
}

fn fill(id: &str, side: Side, qty: i64, filled_qty: u32, state: OrderState) -> Event {
    Event::ExecutionConfirmed(ExecutionConfirmed {
        fact: BrokerFact::Fill {
            execution: execution(id, side, qty),
            order: OrderFill {
                order_id: order_id(),
                state,
                filled_qty,
                avg_px: Some(Px::from_micros(1_200_000)),
                reservation: Money::from_micros(0, CurrencyCode::Usd),
            },
        },
        trade_id: Some(trade_id()),
    })
}

fn execution(id: &str, side: Side, qty: i64) -> ExecutionReport {
    ExecutionReport {
        key: ExecKey::new(account(), id, NonZeroU32::MIN).unwrap(),
        ids: ReportedIds::default(),
        contract: ReportedContract {
            native: "756733".to_owned(),
            holding: Some(exposure().holding),
        },
        side,
        qty: Qty::new(qty),
        px: Px::from_micros(1_200_000),
        venue_ts: None,
    }
}

fn protected(state: ProtectionState, held: u32, sells: u32, overlap: Option<Reason>) -> Event {
    Event::ProtectionChanged(ProtectionChanged {
        allocation: allocation(),
        state,
        required_qty: held,
        working_qty: sells,
        executable_sell_qty: sells,
        desired: None,
        exits: StandingExits::default(),
        adjustments: Vec::new(),
        overlap,
    })
}

fn allocation() -> AllocationId {
    AllocationId {
        exposure: exposure(),
        trade_id: trade_id(),
    }
}

fn too_many(sells: &[i64]) -> Reason {
    let sells = sells.iter().enumerate().map(|(number, qty)| {
        let order = EvidenceValue::Text(format!("sell {number}"));
        Evidence::from([
            ("order".to_owned(), order),
            ("qty".to_owned(), EvidenceValue::Integer(*qty)),
        ])
    });
    let evidence = [
        ("sells", EvidenceValue::Items(sells.collect())),
        ("long_qty", EvidenceValue::Integer(5)),
    ];
    Reason::new(ReasonCode::SellOverlap, evidence)
}

fn shield(state: ShieldState) -> Event {
    Event::ShieldStateChanged(ShieldStateChanged {
        trade_id: trade_id(),
        state,
        judged_at: None,
        excursion: None,
        adjustments: Vec::new(),
        excursion_is_whole: true,
    })
}

fn receipt(status: ReceiptStatus, net: i128) -> Event {
    Event::ReceiptIssued(ReceiptIssued {
        receipt_id: intellect_core::id::ReceiptId::draw(&mut SeededIds::new(5), AT).unwrap(),
        trade_id: trade_id(),
        status,
        figures: figures(net),
        account: account(),
        book: intellect_core::enums::Book::Paper,
        strategy: None,
        config_version: 1,
    })
}

fn figures(net: i128) -> ReceiptFigures {
    let usd = |dollars: i128| Money::from_micros(dollars * 1_000_000, CurrencyCode::Usd);
    ReceiptFigures {
        lots: Vec::new(),
        entry_vwap: None,
        exit_vwap: None,
        gross: usd(net),
        fees: usd(0),
        fees_estimated: usd(0),
        net: usd(net),
        returns: ReceiptReturn::OnPremium {
            premium: usd(0),
            net_pct: None,
            gross_pct: None,
        },
        first_entry_ts: AT,
        last_exit_ts: AT,
        cycle_hold_s: 0,
    }
}

fn unknown_order(counted_qty: u32) -> Event {
    Event::OrderUnknown(OrderUnknown {
        order_id: order_id(),
        cause: UnknownCause::SubmitUnanswered,
        owner_acknowledged: false,
        host_ids: Vec::new(),
        counted_qty,
        reservation: Money::from_micros(0, CurrencyCode::Usd),
    })
}

fn every_reason_not_to_close() -> Vec<NotClosed> {
    let held = |code| {
        NotClosed::Held(Reason {
            ..Reason::new(code, [])
        })
    };
    vec![
        held(ReasonCode::MarketSellRefusedLiveSell),
        held(ReasonCode::ExposureReconciling),
        NotClosed::Held(too_many(&[5, 3])),
        NotClosed::NotCancelled(order_id()),
        NotClosed::RoundEnded,
        NotClosed::Rejected,
        NotClosed::SessionClosed,
        NotClosed::OverAStop(StopExit::HardStop),
        NotClosed::ReplacedTheOwners(StopExit::MaxHold),
        NotClosed::OwnersUnknown(order_id()),
        NotClosed::Uncovered(NonZeroU32::MIN.into()),
        NotClosed::OwnersEnded,
        NotClosed::TakenOver { can_end: true },
        NotClosed::TakenOver { can_end: false },
        NotClosed::LimitExitDropped,
        NotClosed::FlattenDropped,
    ]
}

fn told(why: Option<NotClosed>, is_left_to_the_owner: bool) -> Vec<Raise> {
    let exit = OpenExit {
        allocation: allocation(),
        held: 10,
        why,
        is_left_to_the_owner,
    };
    let known = Known {
        order: &|_| None,
        say: &|reason| format!("It is {}", reason.code),
        at: &|_| String::new(),
    };
    of_exits(&[exit], &known)
}

/// The severity that 17 §8 gives a key.
fn severity_of(key: &str) -> &'static str {
    let (_, table) = SPEC.split_once("\n## 8. ").unwrap();
    // The first table has a number before the key.
    let name = format!("`{key}`");
    let severities = table.lines().filter_map(|line| {
        let mut cells = line.split(" | ").map(|cell| cell.trim_start_matches("| "));
        cells.find(|cell| cell.starts_with(&name))?;
        cells.next()
    });
    let severities: Vec<_> = severities.collect();
    let [severity] = severities[..] else {
        panic!("{key} has {} rows in 17 §8", severities.len());
    };
    severity
}

#[test]
fn every_key_is_one_of_17_with_its_severity() {
    for key in ALL {
        let severity = match key.severity {
            AlertSeverity::Critical => "CRITICAL",
            AlertSeverity::Warning => "WARNING",
            AlertSeverity::Info => "INFO",
        };
        // Behind the first one stands when it is another.
        let of_17 = severity_of(key.name).split(';').next();
        assert_eq!(of_17, Some(severity), "{}", key.name);
        // Nothing critical waits behind something else.
        if key.severity == AlertSeverity::Critical {
            assert_eq!(key.lane, Lane::Critical, "{}", key.name);
        }
        assert_eq!(lane_of(key.name), key.lane);
        let same = ALL.iter().filter(|other| other.name == key.name);
        assert_eq!(same.count(), 1, "{}", key.name);
    }
    // One of an older build goes first.
    assert_eq!(lane_of("something.else.v1"), Lane::Critical);
}

#[test]
fn no_text_has_a_whole_account_and_each_can_be_read() {
    let mismatch = Event::ReconcileMismatch(ReconcileMismatch {
        exposure: exposure(),
        broker_qty: Some(Qty::new(3)),
        ledger_qty: Qty::new(5),
        allocated_qty: Qty::new(5),
    });
    let overlap = Some(too_many(&[5, 3]));
    let mut all: Vec<Raise> = Vec::new();
    for event in [
        mismatch,
        unknown_order(0),
        fill("a", Side::Sell, 5, 5, OrderState::Cancelled),
        protected(ProtectionState::Covered, 5, 5, overlap),
        protected(ProtectionState::Gap { waits_for: None }, 5, 2, None),
        shield(ShieldState::Exiting),
        receipt(ReceiptStatus::Void, 0),
    ] {
        for side in [Side::Buy, Side::Sell] {
            all.extend(raised(&of(side, event.clone())).into_iter().cloned());
        }
    }
    for why in every_reason_not_to_close() {
        all.extend(told(Some(why), true));
    }
    for cause in [
        HaltCause::JournalAppendFailures,
        HaltCause::DatabaseIntegrity,
        HaltCause::EngineHeartbeatAge,
        HaltCause::LedgerUnbalancedEntries,
    ] {
        all.push(halted_by(cause));
    }
    all.push(of_a_stranger(&account()));
    for raise in [
        lock_lost(),
        quote_at_stake(&exposure(), "Its bid is too old"),
    ] {
        assert!(is_checked(raise.key.name), "{raise:?}");
        all.push(raise);
    }
    for checked in [
        Checked::Books,
        Checked::Journal,
        Checked::Pace,
        Checked::Doctor,
    ] {
        for exposure in [None, Some(&exposure())] {
            let raise = of_a_check(checked, "a_check", exposure, "Something is wrong", 1);
            assert!(is_checked(raise.key.name), "{raise:?}");
            all.push(raise);
        }
    }
    assert!(!is_checked(GAP.name));
    for Raise { text, .. } in all {
        assert!(!text.contains(NUMBER), "{text}");
        // The UI ends the sentence (05 §5).
        assert!(!text.ends_with('.') && !text.contains(".."), "{text}");
        assert!(text.contains(". ") || text.contains(": "), "{text}");
    }
    // The last four digits say which account it is.
    let stranger = of_a_stranger(&account());
    assert!(stranger.text.contains("4567"), "{}", stranger.text);
}

/// AT-14: each genuine fill has an alert of its own. The journal has no second record of one fill.
/// AT-17: 1 000 are asked for, and 200 and then 300 fill.
#[test]
fn at_17_each_partial_fill_says_what_is_done_and_what_is_left() {
    let mut policy = AlertPolicy::default();
    let fills = vec![
        fill("a", Side::Buy, 200, 200, OrderState::Partial),
        fill("b", Side::Buy, 300, 500, OrderState::Partial),
        fill("c", Side::Buy, 500, 1_000, OrderState::Filled),
    ];
    let wishes = asks(&mut policy, Side::Buy, fills);
    let raised = raised(&wishes);
    let keys: Vec<_> = raised.iter().map(|raise| raise.key).collect();
    assert_eq!(keys, [ENTRY_PARTIAL, ENTRY_PARTIAL, ENTRY_FILLED]);
    for (raise, words) in raised.iter().zip([
        ["200 SPY 590 C", "makes 200 of 1000, and 800 have not"],
        ["300 SPY 590 C", "makes 500 of 1000, and 500 have not"],
        ["500 SPY 590 C", "The order is filled"],
    ]) {
        assert_eq!(raise.state, None);
        for word in words {
            assert!(raise.text.contains(word), "{}", raise.text);
        }
    }
    let sold = of(Side::Sell, fill("d", Side::Sell, 5, 5, OrderState::Filled));
    let sold = only(&sold);
    assert_eq!(sold.key, EXIT_FILLED);
    assert!(
        sold.text.contains("after the fees follows"),
        "{}",
        sold.text
    );
}

/// AT-16: the shield asks for an exit, and the broker refuses it.
#[test]
fn at_16_a_shield_never_says_that_it_sold() {
    for state in [
        ShieldState::TimeStopGreen,
        ShieldState::TimeStopRed,
        ShieldState::SoftStopDone,
        ShieldState::ExtensionLossDone,
        ShieldState::Exiting,
    ] {
        let wishes = of(Side::Sell, shield(state));
        let raise = only(&wishes);
        assert_eq!(raise.key, SHIELD);
        let text = &raise.text;
        assert!(
            text.contains("nothing is known to have been sold"),
            "{text}"
        );
        assert!(
            !text.contains("filled") && !text.contains("exited"),
            "{text}"
        );
    }
    let refused = told(Some(NotClosed::Rejected), false);
    let [refused] = &refused[..] else {
        panic!("{refused:?}");
    };
    assert_eq!(refused.key, NOT_CLOSED);
    assert!(refused.text.contains("are still open"), "{}", refused.text);
    assert!(
        refused.text.contains("Sell in the app of your broker"),
        "{}",
        refused.text
    );
}

/// A record that moves only the highest price is no news.
#[test]
fn a_shield_says_each_state_once() {
    let mut policy = AlertPolicy::default();
    let twice = vec![
        shield(ShieldState::Armed),
        shield(ShieldState::Exiting),
        shield(ShieldState::Exiting),
    ];
    assert_eq!(raised(&asks(&mut policy, Side::Sell, twice)).len(), 1);
}

/// AT-18: the correction names both results, and the first receipt has its own alert already.
#[test]
fn at_18_a_correction_says_what_it_is_now_and_what_it_was() {
    let last = of(Side::Sell, receipt(ReceiptStatus::Final, 90));
    assert_eq!(only(&last).key, FINAL);
    assert!(only(&last).text.contains("90.00 USD"), "{last:?}");
    let revised = ReceiptStatus::Revised {
        correction: NonZeroU32::MIN,
        before: Box::new(figures(90)),
    };
    let revised = of(Side::Sell, receipt(revised, 85));
    let raise = only(&revised);
    assert_eq!(raise.key, REVISED);
    for word in ["85.00 USD now", "was 90.00 USD before", "stays as it was"] {
        assert!(raise.text.contains(word), "{}", raise.text);
    }
}

/// AT-20: nobody knows what became of the order, and then the connection is lost too.
#[test]
fn at_20_an_unknown_order_is_never_called_refused_or_dead() {
    for side in [Side::Buy, Side::Sell] {
        let wishes = of(side, unknown_order(7));
        let raise = only(&wishes);
        assert_eq!((raise.key, raise.weight), (UNKNOWN, 7));
        assert!(raise.state.is_some());
        let text = &raise.text;
        assert!(text.contains("It can still fill"), "{text}");
        for word in ["refused", "rejected", "cancelled", "dead"] {
            assert!(!text.contains(word), "{text}");
        }
    }
    // What would sell a second time is named for a sell alone.
    let sell = of(Side::Sell, unknown_order(7));
    assert!(only(&sell).text.contains("leave the account short"));

    let state = VenueState::Disconnected {
        sign_in_refused: false,
    };
    let venue = VenueId::Ibkr;
    let lost = Event::VenueStateChanged(VenueStateChanged { venue, state });
    let lost = of(Side::Sell, lost);
    assert_eq!(only(&lost).key, DISCONNECTED);
    // The order stays as unknown as it was.
    assert_eq!(ended(&lost), []);
    let ready = VenueStateChanged {
        venue,
        state: VenueState::Ready,
    };
    let ready = of(Side::Sell, Event::VenueStateChanged(ready));
    let [
        Wish::End {
            key,
            then: Some(then),
            ..
        },
    ] = &ready[..]
    else {
        panic!("{ready:?}");
    };
    assert_eq!((*key, then.key), (DISCONNECTED, RECOVERED));
}

#[test]
fn an_answer_about_an_order_ends_that_it_is_unknown() {
    let rejected = Event::OrderRejected(OrderRejected {
        order_id: order_id(),
        class: RejectClass::Permanent,
        reason: Reason::new(ReasonCode::SizeBelowOneContract, []),
        venue_text: None,
        host_ids: Vec::new(),
    });
    let wishes = of(Side::Buy, rejected);
    assert_eq!(ended(&wishes), [UNKNOWN, REPLACE_STUCK]);
    assert_eq!(only(&wishes).key, REJECTED);
    let filled = fill("a", Side::Buy, 5, 5, OrderState::Partial);
    assert_eq!(ended(&of(Side::Buy, filled)), [UNKNOWN, REPLACE_STUCK]);
    // A fill of a part says nothing of the rest.
    let state = OrderState::Unknown(UnknownCause::SubmitUnanswered);
    assert_eq!(ended(&of(Side::Buy, fill("a", Side::Buy, 5, 5, state))), []);
}

#[test]
fn a_fill_after_the_end_of_its_order_is_said_as_both() {
    let late = of(Side::Buy, fill("a", Side::Buy, 5, 5, OrderState::Cancelled));
    let keys: Vec<_> = raised(&late).iter().map(|raise| raise.key).collect();
    assert_eq!(keys, [LATE_FILL, ENTRY_PARTIAL]);
}

#[test]
fn a_cancelled_entry_says_who_wanted_it() {
    let asked = Event::OrderCancelRequested(OrderCancelRequested {
        order_id: order_id(),
        cause: CancelCause::KillSwitch,
        is_wish: false,
    });
    let cancelled = || {
        Event::OrderCancelled(OrderCancelled {
            order_id: order_id(),
            venue_code: None,
            venue_text: None,
            host_ids: Vec::new(),
        })
    };
    let wishes = asks(
        &mut AlertPolicy::default(),
        Side::Buy,
        vec![asked, cancelled()],
    );
    assert!(only(&wishes).text.contains("the kill switch is engaged"));
    let unasked = of(Side::Buy, cancelled());
    assert!(only(&unasked).text.contains("the broker ended it"));
    // A sell that ends is told by what it leaves bare.
    assert_eq!(raised(&of(Side::Sell, cancelled())).len(), 0);
}

#[test]
fn a_gap_is_a_state_with_what_is_bare_and_cover_ends_it() {
    let gap = |held, sells| protected(ProtectionState::Gap { waits_for: None }, held, sells, None);
    let wishes = of(Side::Sell, gap(10, 4));
    let raise = only(&wishes);
    assert_eq!((raise.key, raise.weight), (GAP, 6));
    assert!(
        raise.text.starts_with("6 of 10 SPY 590 C"),
        "{}",
        raise.text
    );
    let cause = raise.state.as_deref().unwrap();
    assert!(is_repeated(GAP.name, cause));
    for state in [ProtectionState::Covered, ProtectionState::None] {
        let over = of(Side::Sell, protected(state, 10, 10, None));
        assert!(ended(&over).contains(&GAP), "{over:?}");
    }
    // In between the sell is on its way, and the gap stays what it is.
    let placing = of(Side::Sell, protected(ProtectionState::Placing, 10, 0, None));
    assert!(!ended(&placing).contains(&GAP) && raised(&placing).is_empty());
}

#[test]
fn one_sell_above_the_long_is_over_and_two_are_an_overlap() {
    for (sells, key, other, excess) in [
        (&[8][..], OVER, OVERLAP, 3),
        (&[5, 3][..], OVERLAP, OVER, 3),
    ] {
        let overlap = Some(too_many(sells));
        let wishes = of(
            Side::Sell,
            protected(ProtectionState::ExitMode, 5, 5, overlap),
        );
        let raise = only(&wishes);
        assert_eq!((raise.key, raise.weight), (key, excess));
        assert_eq!(ended(&wishes), [GAP, other]);
        assert!(
            raise.text.contains("are for 8, and you hold 5"),
            "{}",
            raise.text
        );
    }
    let none = of(Side::Sell, protected(ProtectionState::ExitMode, 5, 5, None));
    assert_eq!(ended(&none), [GAP, OVER, OVERLAP]);
}

/// The owner is reminded of what still stands in the way, and told once how an exit ended.
#[test]
fn each_open_exit_has_a_cause_of_its_own() {
    let mut causes = Vec::new();
    let mut once = Vec::new();
    for why in every_reason_not_to_close() {
        let is_an_end = why.is_an_end();
        let found = told(Some(why), false);
        let [raise] = &found[..] else {
            panic!("{found:?}");
        };
        let cause = raise.state.clone().unwrap();
        assert!(is_named(raise.key.name, &cause));
        // Of a position with an order of the owner's only the rest is bare.
        let weight = if cause == "uncovered" { 1 } else { 10 };
        assert_eq!(raise.weight, weight);
        if !is_repeated(raise.key.name, &cause) {
            once.push(cause.clone());
        }
        // The net under the rows takes the same ones for an end (13 §6).
        assert_eq!(is_an_end, once.last() == Some(&cause), "{cause}");
        causes.push(cause);
    }
    causes.dedup();
    // Both kinds of "taken over" are one.
    assert_eq!(causes.len(), every_reason_not_to_close().len() - 1);
    let expected = [
        "session_closed",
        "owners_order_ended",
        "taken_over",
        "taken_over",
        "limit_exit_dropped",
        "flatten_dropped",
    ];
    assert_eq!(once, expected);
    let left = told(None, true);
    assert_eq!(left.len(), 1);
    assert!(left.iter().all(|raise| raise.key == OWNER_AT_EXPIRY));
    // The core names all of these and an account of nobody. A record says every other state.
    let strange = of_a_stranger(&account());
    for raise in [&left[0], &strange] {
        let cause = raise.state.as_deref().unwrap_or_default();
        assert!(is_named(raise.key.name, cause), "{raise:?}");
    }
    assert!(!is_named(strange.key.name, "mismatch"));
}

/// 17 §3: an obligation that waits past the critical limit, and a position of which nothing says why
/// it has no cover.
#[test]
fn req_prt_013_a_gap_without_a_record_says_what_is_known_of_it() {
    let known = Known {
        order: &|_| None,
        say: &|reason| format!("It is {}", reason.code),
        at: &|_| String::new(),
    };
    let gap = |waits_for| OpenGap {
        allocation: allocation(),
        held: 10,
        uncovered: 4,
        waits_for,
    };
    let waits = Reason::new(ReasonCode::AccountSubmitHold, []);
    for (waits_for, cause, says) in [
        (Some(waits), "obligation_waits", "It is ACCOUNT_SUBMIT_HOLD"),
        (None, "unexplained", "no alert has said why"),
    ] {
        let raise = of_gap(&gap(waits_for), &known);
        assert_eq!((raise.key, raise.weight), (GAP, 4));
        assert_eq!(raise.state.as_deref(), Some(cause));
        assert!(raise.text.starts_with("4 of 10 "), "{}", raise.text);
        assert!(raise.text.contains(says), "{}", raise.text);
        assert!(is_named(GAP.name, cause) && is_repeated(GAP.name, cause));
    }
}

/// The duties of ADR-0056: what frees the exit, and no promise that it is at once.
#[test]
fn a_held_exit_says_what_frees_it() {
    let text = |why| told(Some(why), false).remove(0).text;
    let lost = NotClosed::Held(Reason::new(ReasonCode::MarketSellRefusedLiveSell, []));
    for why in [lost, NotClosed::OwnersUnknown(order_id())] {
        let text = text(why);
        assert!(
            text.contains(
                "Intellect cannot sell while this order may still fill. To close the position \
                 now, sell at the broker. If the lost order fills after that, you are short."
            ),
            "{text}"
        );
        assert!(text.contains("that can be later"), "{text}");
    }
    let sells = text(NotClosed::Held(too_many(&[5, 3])));
    for word in ["sell 0 for 5, sell 1 for 3", "that frees the exit too"] {
        assert!(sells.contains(word), "{sells}");
    }
}

/// 17 §3: CRITICAL with what was open, a warning with nothing. A lot that waits for its settlement
/// is nothing open.
#[test]
fn an_unplanned_stop_names_each_position_that_had_no_stop() {
    let holds = |protection| AtEnd {
        shown: PositionAtStop {
            position: exposure(),
            qty: Qty::new(2),
            simulated: false,
            protection,
        },
        waits: WaitsAtStop::No,
    };
    let told = |positions, is_all_named| {
        let open = AtStop {
            positions,
            is_all_named,
            ..AtStop::default()
        };
        unplanned_stop("10:31:00 New York", &open)
    };
    let settles = holds(StopProtection::AwaitsSettlement);
    let held = holds(StopProtection::Unprotected);
    let open = told(vec![settles.clone(), held], true);
    assert_eq!(open.key.severity, AlertSeverity::Critical);
    let position = format!(
        "no stop of Intellect ran for: 2 {}.",
        named(Some(&exposure()))
    );
    assert!(open.text.contains(&position), "{}", open.text);
    assert!(open.text.contains("no record since 10:31:00 New York"));
    let nothing = told(vec![settles], true);
    assert_eq!(nothing.key.severity, AlertSeverity::Warning);
    assert!(
        nothing.text.contains("Nothing was open"),
        "{}",
        nothing.text
    );
    assert_eq!(told(vec![], false).key.severity, AlertSeverity::Critical);
    for raise in [open, nothing] {
        assert_eq!((raise.key.name, raise.state), (UNPLANNED_STOP, None));
    }
}

#[test]
fn a_start_that_did_not_finish_names_the_fault_and_is_repeated() {
    let raise = did_not_finish(
        HaltCause::DatabaseIntegrity,
        "the checksum of row 3 is wrong",
    );
    for words in [
        "the checksum of row 3 is wrong (database_integrity)",
        "It knows no position, judges no stop and sends nothing",
        "in the app of your broker",
    ] {
        assert!(raise.text.contains(words), "{}", raise.text);
    }
    assert_eq!(raise.key, HALTED);
    assert!(is_repeated(HALTED.name, &raise.state.unwrap()));
    let of_a_halt = halted_by(HaltCause::DatabaseIntegrity).state.unwrap();
    assert!(!is_repeated(HALTED.name, &of_a_halt));
}

#[test]
fn a_halt_ends_with_the_resume_alone() {
    let halted = Event::ModeChanged(ModeChanged::Halted(HaltCause::JournalAppendFailures));
    let halted = of(Side::Buy, halted);
    assert_eq!(only(&halted), &halted_by(HaltCause::JournalAppendFailures));
    let resumed = of(Side::Buy, Event::ModeChanged(ModeChanged::Resume));
    assert_eq!(ended(&resumed), [HALTED]);
    assert_eq!(only(&resumed).key, RESUMED);
    let dry_run = ModeChanged::DryRun {
        environment: Environment::Live,
        on: true,
    };
    assert_eq!(ended(&of(Side::Buy, Event::ModeChanged(dry_run))), []);
}

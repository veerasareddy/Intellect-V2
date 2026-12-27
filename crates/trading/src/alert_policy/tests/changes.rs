//! What raises an alert, what ends it, and what makes a later record of the same state worse.

use super::*;
use intellect_core::event::{OrderAcked, OrderResolvedOffPlatform};
use intellect_core::trading_types::{AckOutcome, WorkingState};

fn managed(target_pct: Option<Pct>) -> Management {
    Management::UserManaged { target_pct }
}

const BY_INTELLECT: Management = Management::SystemManaged {
    shield: Shield::Day,
    target_pct: None,
};

fn allocated(management: Management, open: i64, by_a_fill: bool) -> Event {
    Event::AllocationChanged(AllocationChanged {
        allocation: allocation(),
        management,
        open_qty: Qty::new(open),
        avg_cost: None,
        lots: Vec::new(),
        execution: by_a_fill.then(|| ExecKey::new(account(), "a", NonZeroU32::MIN).unwrap()),
    })
}

fn planned(continuation_of: Option<TradeId>) -> Event {
    Event::TradePlanned(TradePlanned {
        trade_id: trade_id(),
        account: account(),
        book: Book::Paper,
        continuation_of,
        source: TradeSource::External,
        management: BY_INTELLECT,
        instrument: UnderlyingId::Spy,
        structure: Structure::Single,
        config_version: 1,
        vix_at_entry: None,
    })
}

fn cancel(cause: CancelCause) -> Event {
    Event::OrderCancelRequested(OrderCancelRequested {
        order_id: order_id(),
        cause,
        is_wish: false,
    })
}

fn rejected(class: RejectClass) -> Event {
    Event::OrderRejected(OrderRejected {
        order_id: order_id(),
        class,
        reason: Reason::new(ReasonCode::SizeBelowOneContract, []),
        venue_text: None,
        host_ids: Vec::new(),
    })
}

fn gap(waits_for: Option<ReasonCode>) -> Event {
    let waits_for = waits_for.map(|code| Reason::new(code, []));
    protected(ProtectionState::Gap { waits_for }, 5, 0, None)
}

fn retried() -> Event {
    let (after, next_try) = (order_id(), Some(AT));
    protected(ProtectionState::SlowRetry { after, next_try }, 5, 0, None)
}

fn given_up() -> Event {
    let after = order_id();
    protected(ProtectionState::CannotPlace { after }, 5, 0, None)
}

/// The last thing that these records raise.
fn last(events: Vec<Event>) -> Raise {
    let wishes = asks(&mut AlertPolicy::default(), Side::Sell, events);
    (*raised(&wishes).last().unwrap()).clone()
}

/// T-FSM-270: the owner sets "You manage" with TRG off. It is told by the record of the decision, so
/// it needs no order to cancel, and whatever the protection had come to makes no difference.
#[test]
fn t_fsm_270_a_take_over_without_a_target_is_a_gap_of_its_own() {
    let states = [gap(None), retried(), given_up()];
    for before in states.into_iter().map(Some).chain([None]) {
        let mut policy = AlertPolicy::default();
        let earlier = [Some(allocated(BY_INTELLECT, 5, true)), before];
        asks(
            &mut policy,
            Side::Sell,
            earlier.into_iter().flatten().collect(),
        );
        let told = asks(
            &mut policy,
            Side::Sell,
            vec![allocated(managed(None), 5, false)],
        );
        let raise = only(&told);
        assert_eq!((raise.key, raise.weight), (GAP, 5));
        assert_eq!(raise.state.as_deref(), Some(TAKEN_OVER));
        assert!(
            raise.text.contains("no stop and no target"),
            "{}",
            raise.text
        );
        // The protection has nothing to do any more, and that is no end of it.
        let none = protected(ProtectionState::None, 0, 0, None);
        let then = asks(&mut policy, Side::Sell, vec![none]);
        assert!(then.iter().all(|wish| !ends(wish, GAP, TAKEN_OVER)));
        assert!(then.iter().any(|wish| ends(wish, GAP, UNCOVERED)));
    }
    // With a target a sell stays, and the end of the target is told by the protection.
    let kept = managed(Some(Pct::from_micros(30_000)));
    assert!(raised(&of(Side::Sell, allocated(kept, 5, false))).is_empty());
    // The cancel of the sell is no second source.
    let target_pct = None;
    let cancelled = of(
        Side::Sell,
        cancel(CancelCause::OwnerTakesOver { target_pct }),
    );
    assert!(cancelled.is_empty());
}

fn ends(wish: &Wish, of: Key, by: &str) -> bool {
    matches!(wish, Wish::End { key, cause, .. }
        if *key == of && cause.is_none_or(|cause| cause == by))
}

/// 17 §3: an owner who took over with nothing open while the entry can still fill.
#[test]
fn a_take_over_before_the_first_fill_is_told_and_each_fill_is_worse() {
    let mut policy = AlertPolicy::default();
    let mut says = |event| asks(&mut policy, Side::Buy, vec![event]);
    assert!(raised(&says(planned(None))).is_empty());
    let told = says(allocated(managed(None), 0, false));
    let raise = only(&told);
    assert_eq!((raise.key, raise.weight), (GAP, 0));
    assert!(
        raise.text.contains("when its order to buy still fills"),
        "{}",
        raise.text
    );
    let filled = says(allocated(managed(None), 27, true));
    let raise = only(&filled);
    assert_eq!(raise.weight, 27);
    assert!(
        raise.text.contains("protects the 27 that are open"),
        "{}",
        raise.text
    );
    // Each of these ends it: all is sold, all is gone without a sale, somebody protects it again.
    for over in [
        allocated(managed(None), 0, true),
        allocated(managed(None), 0, false),
        allocated(BY_INTELLECT, 27, false),
    ] {
        let wishes = says(over);
        assert!(raised(&wishes).is_empty(), "{wishes:?}");
        assert!(wishes.iter().any(|wish| ends(wish, GAP, TAKEN_OVER)));
        says(allocated(managed(None), 27, true));
    }
}

/// 13 §6: the ticket of a manual trade has told it. Only the entry that fills again after the position
/// was flat is news (T-FSM-135).
#[test]
fn a_trade_that_began_without_a_target_was_not_taken_over() {
    let Event::TradePlanned(mut manual) = planned(None) else {
        unreachable!()
    };
    manual.management = managed(None);
    let mut policy = AlertPolicy::default();
    let mut says = |event| asks(&mut policy, Side::Buy, vec![event]);
    says(Event::TradePlanned(manual));
    for open in [3, 5, 2, 0] {
        let wishes = says(allocated(managed(None), open, true));
        assert!(raised(&wishes).is_empty(), "{open}: {wishes:?}");
    }
    let again = says(allocated(managed(None), 4, true));
    let raise = only(&again);
    assert_eq!((raise.key, raise.weight), (GAP, 4));
    // Given to Intellect and taken back, it is a take-over like every other.
    let given = says(allocated(BY_INTELLECT, 4, false));
    assert!(given.iter().any(|wish| ends(wish, GAP, TAKEN_OVER)));
    assert_eq!(only(&says(allocated(managed(None), 4, false))).key, GAP);
}

/// T-FSM-270: the gap says it, or the alert of the ladder when an exit ran. Never both.
#[test]
fn a_take_over_of_an_exit_is_told_by_the_exit_alone() {
    let exits = || protected(ProtectionState::ExitMode, 5, 0, None);
    let none = || protected(ProtectionState::None, 0, 0, None);
    let mut policy = AlertPolicy::default();
    let mut says = |event| asks(&mut policy, Side::Sell, vec![event]);
    says(allocated(BY_INTELLECT, 5, true));
    says(exits());
    let taken = says(allocated(managed(None), 5, false));
    assert!(raised(&taken).is_empty(), "{taken:?}");
    says(none());
    // The core names this one too, with what is open then.
    let filled = says(allocated(managed(None), 7, true));
    assert!(raised(&filled).is_empty(), "{filled:?}");

    // An exit that the owner orders after the take-over takes the place of the gap.
    says(allocated(BY_INTELLECT, 7, false));
    assert_eq!(only(&says(allocated(managed(None), 7, false))).weight, 7);
    let sells = says(exits());
    assert!(sells.iter().any(|wish| ends(wish, GAP, TAKEN_OVER)));
    let sold = says(allocated(managed(None), 3, true));
    assert!(raised(&sold).is_empty(), "{sold:?}");
}

/// 17 §3: what the take-over itself says is sent once.
#[test]
fn only_a_gap_of_the_protection_is_repeated() {
    assert!(is_repeated(GAP.name, UNCOVERED));
    assert!(!is_repeated(GAP.name, TAKEN_OVER));
}

#[test]
fn a_take_over_is_over_with_its_trade() {
    let trade_id = trade_id();
    let of_state = |state| {
        let changed = TradeStateChanged { trade_id, state };
        let wishes = of(Side::Buy, Event::TradeStateChanged(changed));
        wishes.iter().any(|wish| ends(wish, GAP, TAKEN_OVER))
    };
    for state in [
        TradeState::FlatPendingFinal,
        TradeState::ExpiryPendingSettlement,
        TradeState::ClosedFinal,
        TradeState::Abandoned(None),
    ] {
        assert!(of_state(state.clone()), "{state}");
    }
    // Here the entry can still fill.
    for state in [TradeState::Open, TradeState::FlatEntryWorking] {
        assert!(!of_state(state.clone()), "{state}");
    }
}

/// All of them are one alert, so an older and milder text never stands beside a newer one.
#[test]
fn each_step_of_a_gap_needs_the_owner_more() {
    let steps = [
        gap(None),
        gap(Some(ReasonCode::SessionClosed)),
        gap(Some(ReasonCode::SellWouldExceedLong)),
        retried(),
        given_up(),
    ];
    let found = steps.map(|event| last(vec![event]));
    for pair in found.windows(2) {
        assert_eq!(
            (&pair[0].key, &pair[0].state),
            (&pair[1].key, &pair[1].state)
        );
        assert_eq!(pair[0].weight, pair[1].weight);
        assert!(pair[0].need < pair[1].need, "{pair:?}");
        assert_ne!(pair[0].text, pair[1].text);
    }
}

/// 17 §3: the class of the rejection, the time of the next try, and whether a hard stop is armed.
#[test]
fn a_gap_after_a_rejection_names_its_class_and_the_stop() {
    for (class, words) in [
        (Some(RejectClass::Temporary), "for a reason that can pass"),
        (
            Some(RejectClass::Unclassified),
            "does not know whether the reason can pass",
        ),
        (None, "the class of the failure is not known"),
    ] {
        let events = class.map(rejected).into_iter().chain([retried()]);
        let raise = last(events.collect());
        assert!(raise.text.contains(words), "{}", raise.text);
        assert!(
            raise.text.contains("next try: 10:31:00 New York"),
            "{}",
            raise.text
        );
    }
    assert!(last(vec![given_up()]).text.contains("for good"));

    let armed = || vec![planned(None), shield(ShieldState::Armed)];
    let with = |more: Vec<Event>| last(armed().into_iter().chain(more).collect());
    let watched = with(vec![given_up()]);
    assert!(
        watched.text.contains("loss limit of this trade is set"),
        "{}",
        watched.text
    );
    // Under "You manage" with a target no rule runs.
    let kept = managed(Some(Pct::from_micros(30_000)));
    let bare = with(vec![allocated(kept, 5, false), given_up()]);
    assert!(bare.text.contains("No loss limit watches"), "{}", bare.text);
    let unknown = last(vec![given_up()]);
    assert!(unknown.text.contains("is not known"), "{}", unknown.text);
    assert!(watched.need < bare.need && bare.need == unknown.need);
}

#[test]
fn less_held_under_the_same_sells_is_worse() {
    let excess = |held| {
        let mut found = too_many(&[8]);
        let long = EvidenceValue::Integer(held);
        found.evidence.insert("long_qty".to_owned(), long);
        let state = ProtectionState::OverlapDetected;
        last(vec![protected(state, 5, 5, Some(found))]).weight
    };
    assert_eq!([excess(5), excess(3), excess(0)], [3, 5, 8]);
}

fn at_ibkr(state: VenueState) -> Raise {
    let venue = VenueId::Ibkr;
    let changed = VenueStateChanged { venue, state };
    last(vec![Event::VenueStateChanged(changed)])
}

/// Each says what is true of it, and the next one needs the owner more.
#[test]
fn a_venue_is_disturbed_then_lost_then_refuses_the_sign_in() {
    let lost = |sign_in_refused| at_ibkr(VenueState::Disconnected { sign_in_refused });
    let disturbed = at_ibkr(VenueState::Degraded);
    assert!(!disturbed.text.contains("has lost"), "{}", disturbed.text);
    assert!(
        disturbed.text.contains("stands, but not everything"),
        "{}",
        disturbed.text
    );
    let (lost, refused) = (lost(false), lost(true));
    assert_eq!(at_ibkr(VenueState::Down), lost);
    assert!(lost.text.contains("has lost") && lost.text.contains("again by itself"));
    assert!(refused.text.contains("refused the sign-in"));
    assert!(!refused.text.contains("by itself"), "{}", refused.text);
    assert!(disturbed.need < lost.need && lost.need < refused.need);
    assert_eq!(
        (&disturbed.state, &lost.state),
        (&lost.state, &refused.state)
    );
}

/// What the broker does not hold can be sold twice, so that is worse than the other way round.
#[test]
fn a_difference_is_a_state_that_ends_with_its_answer() {
    let found = |broker: Option<i64>| {
        last(vec![Event::ReconcileMismatch(ReconcileMismatch {
            exposure: exposure(),
            broker_qty: broker.map(Qty::new),
            ledger_qty: Qty::new(5),
            allocated_qty: Qty::new(5),
        })])
    };
    let (more, less) = (found(Some(8)), found(Some(2)));
    assert_eq!((more.weight, less.weight), (3, 3));
    assert!(more.need < less.need && found(None).need == more.need);
    // Only the parts of it differ.
    assert_eq!(found(Some(5)).need, more.need);
    let resolved = ReconcileResolved {
        exposure: exposure(),
    };
    let over = of(Side::Buy, Event::ReconcileResolved(resolved));
    let scope = AlertScope::Exposure(exposure());
    assert_eq!(over, [end(MISMATCH, scope)]);
}

/// What only waits for its settlement is not open: nobody can close it any more.
#[test]
fn a_stop_with_nothing_but_a_settlement_ahead_is_not_told() {
    let stop = |protection| {
        let position = PositionAtStop {
            position: exposure(),
            qty: Qty::new(5),
            simulated: false,
            protection,
        };
        Event::ModeChanged(ModeChanged::PlannedStop {
            positions: vec![position],
            orders: Vec::new(),
        })
    };
    assert_eq!(of(Side::Buy, stop(StopProtection::AwaitsSettlement)), []);
    let raise = last(vec![stop(StopProtection::AtBroker)]);
    assert_eq!(raise.key, STOPPED_OPEN);
    assert!(raise.text.contains("5 SPY 590 C"), "{}", raise.text);
}

/// 17 §2: a setup that ends for any other reason is on the page of the decisions alone.
#[test]
fn only_a_size_below_one_contract_is_told_of_the_setups_that_end() {
    let known = Known {
        order: &|_| None,
        say: &|reason| format!("{:?}", reason.code),
        at: &|_| String::new(),
    };
    let ended = |code| of_outcome(&Outcome::NoTrade(Reason::new(code, [])), &known);
    let told = ended(ReasonCode::SizeBelowOneContract);
    assert_eq!(only(told.as_slice()).key, BELOW_ONE);
    assert_eq!(ended(ReasonCode::SessionClosed), None);
}

/// ADR-0011 §6: only such an order gets its record when it is found.
#[test]
fn an_order_with_our_mark_and_no_record_is_named() {
    let created = |purpose| {
        Event::OrderCreated(OrderCreated {
            order_id: order_id(),
            trade_id: trade_id(),
            account: account(),
            contract: OrderContract {
                contract_id: "SPY:SPY:20261112:590:C".parse().unwrap(),
                series_version: NonZeroU32::MIN,
                reference: VenueContractRef::new(VenueId::Ibkr, "756733", NonZeroU32::MIN).unwrap(),
            },
            purpose,
            terms: OrderTerms {
                side: Side::Sell,
                qty: NonZeroU32::new(3).unwrap(),
                price: OrderPrice::Market,
                time_in_force: TimeInForce::Day,
            },
            identity: NativeOrderIdentity {
                connection: "7".parse().unwrap(),
                native_order_id: Some("30412".parse().unwrap()),
                client_ref: None,
            },
            wealth_plan: None,
            reservation: Money::from_micros(0, CurrencyCode::Usd),
            without_list: None,
        })
    };
    let raise = last(vec![created(OrderPurpose::Unknown)]);
    assert_eq!((raise.key, &raise.state), (ORPHAN, &None));
    assert_eq!(raise.scope, AlertScope::Order(order_id()));
    for words in ["to sell 3 SPY 590 C", "30412", "no record"] {
        assert!(raise.text.contains(words), "{}", raise.text);
    }
    assert!(!raise.text.contains(NUMBER), "{}", raise.text);
    assert_eq!(of(Side::Buy, created(OrderPurpose::Entry)), []);
    assert!(can_be_critical(&created(OrderPurpose::Unknown)));
    assert!(!can_be_critical(&created(OrderPurpose::Entry)));
}

/// T-FSM-149: only the old order of a replacement, and only when its cancel has no answer.
#[test]
fn t_fsm_149_a_replacement_without_an_answer_is_stuck() {
    let unanswered = |cause| {
        let Event::OrderUnknown(order) = unknown_order(4) else {
            panic!("no unknown order");
        };
        Event::OrderUnknown(OrderUnknown { cause, ..order })
    };
    let keys = |cancelled, cause| {
        let events = vec![cancel(cancelled), unanswered(cause)];
        let wishes = asks(&mut AlertPolicy::default(), Side::Sell, events);
        let raised = raised(&wishes).into_iter();
        raised
            .map(|raise| (raise.key, raise.weight))
            .collect::<Vec<_>>()
    };
    let unanswered = UnknownCause::CancelUnanswered;
    let stuck = keys(CancelCause::Replacement, unanswered);
    assert_eq!(stuck, [(UNKNOWN, 4), (REPLACE_STUCK, 4)]);
    assert_eq!(keys(CancelCause::StopLadder, unanswered), [(UNKNOWN, 4)]);
    let restarted = UnknownCause::Restarted;
    assert_eq!(keys(CancelCause::Replacement, restarted), [(UNKNOWN, 4)]);
}

/// A fill after the end of its trade has three ways, and each says that the result is not what it was.
#[test]
fn a_fill_after_the_end_of_its_trade_is_critical() {
    let earlier = TradeId::draw(&mut SeededIds::new(70), AT).unwrap();
    let after = last(vec![planned(Some(earlier))]);
    assert_eq!(
        (after.key, after.scope),
        (AFTER_FINAL, AlertScope::Trade(earlier))
    );
    assert!(raised(&of(Side::Buy, planned(None))).is_empty());

    let void = last(vec![receipt(ReceiptStatus::Void, 0)]);
    assert_eq!(void.key, AFTER_TERMINAL);
    assert!(
        void.text.contains("does not count any more"),
        "{}",
        void.text
    );

    let back = last(vec![cancel(CancelCause::CameBack)]);
    assert_eq!(
        (back.key, back.scope),
        (LATE_FILL, AlertScope::Order(order_id()))
    );
    assert!(back.text.contains("it can fill"), "{}", back.text);
}

/// The owner had settled it with the broker, and the venue shows it working all the same.
#[test]
fn t_fsm_255_a_settled_order_that_works_after_all_is_told_once() {
    let works = || {
        Event::OrderAcked(OrderAcked {
            order_id: order_id(),
            outcome: AckOutcome::Works(WorkingState::Acked),
            terms: OrderTerms {
                side: Side::Buy,
                qty: NonZeroU32::MIN,
                price: OrderPrice::Limit("3.70".parse().unwrap()),
                time_in_force: TimeInForce::Day,
            },
            host_ids: Vec::new(),
            reservation: Money::from_micros(0, CurrencyCode::Usd),
        })
    };
    let settled = Event::OrderResolvedOffPlatform(OrderResolvedOffPlatform {
        order_id: order_id(),
        broker_reference: "T-1".to_owned(),
        note: String::new(),
    });
    assert!(can_be_critical(&settled) && can_be_critical(&works()));
    let mut policy = AlertPolicy::default();
    assert_eq!(
        raised(&asks(&mut policy, Side::Buy, vec![works()])).len(),
        0
    );
    let told = asks(&mut policy, Side::Buy, vec![settled, works()]);
    let told = only(&told);
    assert_eq!(told.key, LATE_FILL);
    assert_eq!(told.scope, AlertScope::Order(order_id()));
    assert!(told.text.contains("works there after all"), "{}", told.text);
    // Later words on the same order say nothing new.
    assert_eq!(
        raised(&asks(&mut policy, Side::Buy, vec![works()])).len(),
        0
    );
}

/// A sale that nobody owns asks which trade it was. One that a trade has got since asks nothing.
#[test]
fn a_fill_of_nobody_asks_for_its_trade() {
    let unmatched = |trade_id| {
        Event::ExecutionConfirmed(ExecutionConfirmed {
            fact: BrokerFact::Unmatched(execution("a", Side::Sell, 5)),
            trade_id,
        })
    };
    let raise = last(vec![unmatched(None)]);
    assert_eq!((raise.key, &raise.state), (MISMATCH, &None));
    assert!(
        raise.text.contains("Say on the Positions page which trade"),
        "{}",
        raise.text
    );
    assert_eq!(of(Side::Sell, unmatched(Some(trade_id()))), []);
}

/// Without the order nobody knows how many it was for, and a buy is never told as an exit.
#[test]
fn a_fill_whose_order_cannot_be_read_is_told_by_its_side() {
    let known = Known {
        order: &|_| None,
        say: &|_| String::new(),
        at: &|_| String::new(),
    };
    for (side, key) in [(Side::Buy, ENTRY_PARTIAL), (Side::Sell, EXIT_PARTIAL)] {
        let filled = record(fill("a", side, 5, 5, OrderState::Partial));
        let wishes = AlertPolicy::default().wishes(&filled, &known);
        let raise = only(&wishes);
        assert_eq!(raise.key, key);
        assert!(
            raise.text.contains("cannot read now which order"),
            "{}",
            raise.text
        );
        assert!(!raise.text.contains(" of 0"), "{}", raise.text);
    }
}

/// What this says no to can be dropped when the journal has failed and nobody reads.
#[test]
fn every_record_that_raises_something_critical_is_kept() {
    let lost = VenueStateChanged {
        venue: VenueId::Ibkr,
        state: VenueState::Down,
    };
    let kept = [
        unknown_order(4),
        planned(Some(trade_id())),
        receipt(ReceiptStatus::Void, 0),
        cancel(CancelCause::CameBack),
        fill("a", Side::Sell, 5, 5, OrderState::Cancelled),
        allocated(managed(None), 5, false),
        given_up(),
        shield(ShieldState::Exiting),
        Event::VenueStateChanged(lost),
        Event::ModeChanged(ModeChanged::Halted(HaltCause::DatabaseIntegrity)),
    ];
    for event in kept {
        let wishes = of(Side::Sell, event.clone());
        let is_critical = |raise: &&Raise| raise.key.severity == AlertSeverity::Critical;
        assert!(raised(&wishes).iter().any(is_critical), "{event:?}");
        assert!(can_be_critical(&event), "{event:?}");
    }
    for event in [
        receipt(ReceiptStatus::Final, 0),
        planned(None),
        cancel(CancelCause::KillSwitch),
        rejected(RejectClass::Permanent),
    ] {
        assert!(!can_be_critical(&event), "{event:?}");
    }
}

#[test]
fn an_exit_that_needs_the_owner_more_is_worse() {
    let taken = |can_end| told(Some(NotClosed::TakenOver { can_end }), false).remove(0);
    assert_eq!(taken(false).state, taken(true).state);
    assert!(taken(false).need < taken(true).need);
    let bare = |count| told(Some(NotClosed::Uncovered(count)), false).remove(0);
    assert!(bare(2).weight < bare(4).weight);
}

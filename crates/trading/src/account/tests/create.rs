//! From an approval to the command: what is created, what leaves and what never does.

use super::*;
use intellect_core::enums::{Shield, WealthPlan};
use intellect_core::event::{OrderCreated, OrderNotSent};
use intellect_core::num::Pct;
use intellect_core::signal_types::{
    EntryBasis, EntryTerms, ExitTerms, ScannerRef, StrategyRef, Target, TargetSource, TradeProposal,
};

/// The entry of a strategy on the terms of `intent`, which counts for a wealth plan.
pub(super) fn of_a_strategy() -> Entry {
    let Entry::Manual {
        decision_id,
        config,
        ticket,
    } = intent(10).entry
    else {
        panic!("the ticket of the owner");
    };
    Entry::Strategy {
        proposal: TradeProposal {
            decision_id,
            strategy: StrategyRef {
                id: "spy_oss_2m".parse().unwrap(),
                version: intellect_core::definition::DefinitionVersion::FIRST,
            },
            scanner: ScannerRef {
                id: "spy_oss_call_2m".parse().unwrap(),
                version: intellect_core::definition::DefinitionVersion::FIRST,
            },
            config,
            contract: ticket.contract,
            series_version: ticket.series_version,
            entry: EntryTerms {
                basis: EntryBasis::Bid,
                limit: px(120),
                timeout_s: 300,
            },
            exit: ExitTerms {
                shield: Shield::Rapid,
                target: Target {
                    pct: Pct::from_micros(250_000),
                    source: TargetSource::Lane,
                },
            },
            market: ticket.market,
        },
        account: ticket.account,
        plan_epoch: 7,
        qty: ticket.qty,
        risk_fraction: Pct::from_micros(10_000),
        loss_per_unit: usd(24),
        plan_step: crate::risk::intent::PlanStep::NotConnected,
        wealth_plan: WealthPlan::Wm235k,
    }
}

#[test]
fn t_fsm_022_an_approved_entry_is_created_with_its_record_and_sends_nothing() {
    for (approved, wealth_plan) in [
        (intent(10), None),
        (
            Intent {
                entry: of_a_strategy(),
                ..intent(10)
            },
            Some(WealthPlan::Wm235k),
        ),
    ] {
        let mut desk = Desk::new();
        let step = desk.step(entry(approved));
        let created = only_records(&step);
        let [Event::OrderCreated(order)] = created.as_slice() else {
            panic!("{step:?}");
        };
        let expected = OrderCreated {
            order_id: order.order_id,
            trade_id: order.trade_id,
            account: ACCOUNT.parse().unwrap(),
            contract: OrderContract {
                contract_id: CONTRACT.parse().unwrap(),
                series_version: NonZeroU32::MIN,
                reference: reference(),
            },
            purpose: OrderPurpose::Entry,
            terms: OrderTerms {
                side: Side::Buy,
                qty: NonZeroU32::new(10).unwrap(),
                price: OrderPrice::Limit(px(120)),
                time_in_force: TimeInForce::Day,
            },
            identity: identity(1),
            wealth_plan,
            reservation: usd(240),
            without_list: Some(false),
        };
        assert_eq!(*order, expected);
        assert_eq!(desk.state(order.order_id), OrderState::Created);
        assert_eq!(desk.sums(order.order_id), (0, 10, 240));
    }
}

#[test]
fn t_fsm_022_a_record_names_its_account_its_trade_its_times_and_the_owners_command() {
    let of_the_owner = of_the_owner();
    let mut keys = Vec::new();
    for command in [None, None, Some(of_the_owner)] {
        let mut desk = Desk::new();
        desk.now = i64::try_from(keys.len()).unwrap() * MS;
        desk.command = command;
        let step = desk.step(entry(intent(10)));
        let [_, order] = step.records.as_slice() else {
            panic!("{step:?}");
        };
        keys.push(order.idempotency_key);
        let Event::OrderCreated(order) = &order.event else {
            panic!("{step:?}");
        };
        for record in &step.records {
            assert_eq!(record.stream, Stream::Account(ACCOUNT.parse().unwrap()));
            assert_eq!(record.ts_ns, TsNs(START + desk.now));
            assert_eq!(record.mono_ns, MonoNs(desk.now));
            assert_eq!(record.correlation_id, Some(order.trade_id.into()));
            let cause = command.map(|command| command.id.into());
            assert_eq!(record.causation_id, cause);
        }
    }
    // Two operations never have one key, and the owner's own key is kept.
    assert_ne!(keys[0], keys[1]);
    assert_eq!(keys[2], of_the_owner.key);
}

#[test]
fn t_fsm_022_an_order_of_the_dry_book_is_taken_by_the_simulator_alone() {
    let dry = || Intent {
        book: Book::Dry,
        ..intent(10)
    };
    for (own, approved, taken) in [
        (ACCOUNT, dry(), false),
        ("sim:paper:SIM1", dry(), true),
        ("sim:paper:SIM1", intent(10), false),
        ("ibkr:paper:DU7654321", intent(10), false),
        ("ibkr:live:DU1234567", intent(10), false),
        (ACCOUNT, intent(10), true),
    ] {
        let mut desk = Desk::new();
        desk.account = Account::new(own.parse().unwrap());
        let step = desk.step(entry(approved));
        // The trade and its order, or neither.
        assert_eq!(step.records.len(), 2 * usize::from(taken), "{step:?}");
        assert_eq!(step.refused.is_none(), taken);
    }
}

/// 30 §4: an intent without what the rails compared was not judged by them, whoever has made it.
#[test]
fn t_rsk_001_the_account_takes_no_intent_without_rails() {
    let mut desk = Desk::new();
    let unjudged = Intent {
        rails: Evidence::new(),
        ..intent(10)
    };
    let step = desk.step(entry(unjudged));
    let Some(Refusal::Because(reason)) = &step.refused else {
        panic!("{step:?}");
    };
    assert_eq!(reason.code, ReasonCode::VenueNotReady);
    assert!(step.records.is_empty() && step.commands.is_empty());
}

#[test]
fn a_refusal_names_the_venue_at_the_start_of_its_sentence() {
    for (own, name) in [
        ("ibkr:paper:DU7654321", "IBKR"),
        ("tastytrade:paper:5WT00001", "tastytrade"),
        ("sim:paper:SIM1", "The simulator"),
    ] {
        let mut desk = Desk::new();
        desk.account = Account::new(own.parse().unwrap());
        let text = |text: &str| EvidenceValue::Text(text.to_owned());
        let state = text("this trade was approved for another account");
        let evidence = [("venue", text(name)), ("state", state)];
        let reason = Reason::new(ReasonCode::VenueNotReady, evidence);
        let step = desk.step(entry(intent(10)));
        assert_eq!(step.refused, Some(Refusal::Because(reason)));
    }
}

/// An id cannot be drawn before 1970. Nothing comes out then that could be written or sent.
#[test]
fn without_an_id_no_step_comes_out() {
    let input = Input {
        ts_ns: TsNs(-1),
        mono_ns: MonoNs(0),
        command: None,
        what: entry(intent(10)),
    };
    let account = Account::new(ACCOUNT.parse().unwrap());
    let step = Desk::new().with_wiring(|_, wiring| account.step(input, wiring));
    assert_eq!(step.err(), Some(IdError::BeforeEpoch));
}

#[test]
fn t_fsm_022_nothing_is_created_that_could_not_be_sent_or_left_again() {
    let not_ready = |state: &str| {
        let text = |text: &str| EvidenceValue::Text(text.to_owned());
        let evidence = [("venue", text("IBKR")), ("state", text(state))];
        Reason::new(ReasonCode::VenueNotReady, evidence)
    };
    let refused = |desk: &mut Desk, reason: Reason| {
        assert!(reason.fits_schema(), "{reason:?}");
        let expected = Step {
            refused: Some(Refusal::Because(reason)),
            ..Step::default()
        };
        let before = format!("{:?}", desk.account);
        assert_eq!(desk.step(entry(intent(10))), expected);
        assert_eq!(format!("{:?}", desk.account), before);
    };

    let mut desk = Desk::new();
    desk.connected = false;
    refused(&mut desk, not_ready("not connected"));

    // The other classes are no part of a trade with one leg (13 §5a).
    for class in Desk::new().capabilities.day_orders {
        let mut desk = Desk::new();
        desk.capabilities.day_orders.retain(|other| *other != class);
        let state = "it cannot take every order that a position may need";
        refused(&mut desk, not_ready(state));
    }

    // From this moment on the approval is none any more, and one nanosecond earlier it is one.
    for (now, late_ms) in [(APPROVED_FOR, 0), (APPROVED_FOR + 7 * MS + 1, 7)] {
        let mut desk = Desk::new();
        desk.now = now;
        refused(&mut desk, expired(late_ms));
    }
    let mut desk = Desk::new();
    desk.now = APPROVED_FOR - 1;
    desk.enter(intent(10));
}

fn expired(late_ms: i64) -> Reason {
    let evidence = [("late_ms", EvidenceValue::Integer(late_ms))];
    Reason::new(ReasonCode::IntentExpired, evidence)
}

#[test]
fn t_fsm_023_the_command_leaves_once_and_only_when_it_is_released() {
    let mut desk = Desk::new();
    let (order_id, record) = desk.enter(intent(10));
    let step = desk.step(What::Release(record));
    let place = VenueCommand::Place {
        order: VenueOrder {
            order_id,
            account: ACCOUNT.parse().unwrap(),
            identity: identity(1),
            host_ids: vec![],
        },
        contract: OrderContract {
            contract_id: CONTRACT.parse().unwrap(),
            series_version: NonZeroU32::MIN,
            reference: reference(),
        },
        terms: OrderTerms {
            side: Side::Buy,
            qty: NonZeroU32::new(10).unwrap(),
            price: OrderPrice::Limit(px(120)),
            time_in_force: TimeInForce::Day,
        },
    };
    assert_eq!(step.commands, [place]);
    let submitted = Event::OrderSubmitted(OrderSubmitted { order_id });
    assert_eq!(events(&step), [submitted]);
    assert_eq!(desk.state(order_id), OrderState::Submitting);
    assert_eq!(desk.sums(order_id), (0, 10, 240));

    // Whatever comes for the same record afterwards, nothing leaves and nothing changes.
    let withdraw = || What::Withdraw {
        record,
        reason: reason(),
    };
    for again in [What::Release(record), withdraw(), What::Release(record)] {
        assert_eq!(desk.step(again), nothing_held(record));
        assert_eq!(desk.state(order_id), OrderState::Submitting);
    }
}

fn nothing_held(record: EventId) -> Step {
    Step {
        refused: Some(Refusal::NothingHeld(record)),
        ..Step::default()
    }
}

#[test]
fn t_fsm_023_the_release_of_one_order_sends_no_other() {
    let mut desk = Desk::new();
    let (first, record_of_first) = desk.enter(intent(10));
    let (second, record_of_second) = desk.enter(intent(3));
    let step = desk.step(What::Release(record_of_second));
    let [VenueCommand::Place { order, terms, .. }] = step.commands.as_slice() else {
        panic!("{step:?}");
    };
    assert_eq!((order.order_id, terms.qty.get()), (second, 3));
    assert_eq!(order.identity, identity(2));
    assert_eq!(desk.state(first), OrderState::Created);
    desk.step(What::Release(record_of_first));
    assert_eq!(desk.state(first), OrderState::Submitting);
}

#[test]
fn t_fsm_233_a_withdrawn_order_is_not_sent_and_holds_nothing() {
    let mut desk = Desk::new();
    let (order_id, record) = desk.enter(intent(10));
    let withdraw = || What::Withdraw {
        record,
        reason: reason(),
    };
    let step = desk.step(withdraw());
    let not_sent = Event::OrderNotSent(OrderNotSent {
        order_id,
        reason: reason(),
    });
    assert_eq!(only_records(&step), [not_sent, released(order_id)]);
    assert_eq!(desk.state(order_id), OrderState::NotSent);
    assert_eq!(desk.sums(order_id), (0, 0, 0));

    // The record can still become durable. That releases nothing any more (04 §5).
    for again in [What::Release(record), withdraw(), What::Release(record)] {
        assert_eq!(desk.step(again), nothing_held(record));
        assert_eq!(desk.state(order_id), OrderState::NotSent);
    }
}

#[test]
fn t_fsm_233_an_order_whose_approval_ended_while_it_waited_is_not_sent() {
    for (now, sent) in [(APPROVED_FOR - 1, true), (APPROVED_FOR, false)] {
        let mut desk = Desk::new();
        let (order_id, record) = desk.enter(intent(10));
        desk.now = now;
        let step = desk.step(What::Release(record));
        assert_eq!(step.commands.len(), usize::from(sent));
        if sent {
            assert_eq!(desk.state(order_id), OrderState::Submitting);
            continue;
        }
        let reason = expired(0);
        let not_sent = Event::OrderNotSent(OrderNotSent { order_id, reason });
        assert_eq!(only_records(&step), [not_sent, released(order_id)]);
        assert_eq!(desk.state(order_id), OrderState::NotSent);
        assert_eq!(desk.step(What::Release(record)), nothing_held(record));
    }
}

/// The reason of a release that let nothing go.
fn kept(step: &Step) -> ReasonCode {
    let Some(Refusal::Because(reason)) = &step.refused else {
        panic!("{step:?}");
    };
    assert!(reason.fits_schema(), "{reason:?}");
    assert_eq!(step.commands, []);
    reason.code
}

/// It can have become unknown after the approval. What reduces risk still leaves.
#[test]
fn t_fsm_233_no_entry_leaves_on_a_contract_with_an_order_of_unknown_fate() {
    let mut desk = Desk::new();
    let (_, lost) = desk.enter(intent(10));
    desk.step(What::Release(lost));
    desk.wait(ACK_TIMEOUT - MS);
    let [(entry, record), (other, elsewhere)] =
        [CONTRACT, "SPY:SPY:20261112:591:C"].map(|contract| {
            let step = super::unknown::enters(&mut desk, contract);
            created(&step)
        });
    let purpose = OrderPurpose::Protect(OrderMark::FillProtection);
    let (_, sell) = created(&desk.sell(purpose, 5));
    desk.wait(MS);

    let step = desk.step(What::Release(record));
    assert_eq!(kept(&step), ReasonCode::OrderUnknown);
    assert_eq!(desk.state(entry), OrderState::NotSent);
    for leaves in [elsewhere, sell] {
        assert_eq!(desk.step(What::Release(leaves)).commands.len(), 1);
    }
    assert_eq!(desk.state(other), OrderState::Submitting);
}

/// The venue would reject it. A cancel can still be of use there.
#[test]
fn t_fsm_233_no_order_leaves_outside_the_session_of_its_contract() {
    let closed = Some(Closed {
        ended: Some("20261111".parse().unwrap()),
        next_open: Some("2026-11-12 09:30 New York".to_owned()),
    });
    let mut desk = Desk::new();
    let [dead, changed] = [(); 2].map(|()| {
        let (working, record) = desk.enter(intent(10));
        desk.step(What::Release(record));
        desk.step(said(working, ReportedStatus::Working, 0));
        working
    });
    let cancel = record_of(&desk.wants_dead(dead, CancelCause::Owner));
    let change = record_of(&desk.wants_changed(changed, 5, 110));
    let purpose = OrderPurpose::Protect(OrderMark::FillProtection);
    let orders = [desk.enter(intent(10)), created(&desk.sell(purpose, 5))];

    desk.closed = closed;
    for (order_id, record) in orders {
        let step = desk.step(What::Release(record));
        assert_eq!(kept(&step), ReasonCode::SessionClosed);
        assert_eq!(desk.state(order_id), OrderState::NotSent);
    }
    // What works already is not a new order.
    for record in [cancel, change] {
        assert_eq!(desk.step(What::Release(record)).commands.len(), 1);
    }
}

#[test]
fn a_created_order_waits_through_any_time_and_a_lost_connection() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Created);
    let lost = VenueReport::Connection {
        venue: VenueId::Ibkr,
        change: ConnectionChange::Lost,
    };
    assert_eq!(desk.step(heard(lost)), Step::default());
    desk.now += 86_400_000 * MS;
    assert_eq!(desk.step(What::Tick), Step::default());
    assert_eq!(desk.state(order_id), OrderState::Created);
}

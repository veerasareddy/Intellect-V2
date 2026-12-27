//! What the RiskAuthority approves, up to the order at the broker (M1-27, M1-28).

use crate::harness::Harness;
use intellect_core::enums::Side;
use intellect_core::event::Event;
use intellect_core::num::{CurrencyCode, Money};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::signal_types::GateRecord;
use intellect_core::trading_types::{CancelCause, OrderState};

fn money(dollars: &str) -> EvidenceValue {
    EvidenceValue::Money(usd(dollars))
}

fn usd(dollars: &str) -> Money {
    Money::parse(dollars, "USD").unwrap()
}

fn value<'a>(gates: &'a [GateRecord], name: &str) -> &'a EvidenceValue {
    gates.iter().find_map(|gate| gate.values.get(name)).unwrap()
}

/// 30 §3a, over the simulated broker: what an entry may take is what the orders before it hold and
/// what is open have left.
#[test]
fn t_rsk_005_a_reservation_begins_and_ends_with_its_order() {
    let mut run = Harness::sized_by_the_stop(5_000, 2);
    run.settle();
    // Each one is for two contracts at 1.20. Gives what was committed before it.
    let enters = |run: &mut Harness| {
        let entry = run.propose("1.20", "1.20");
        run.settle();
        let of = |name| match value(&entry.gates, name) {
            EvidenceValue::Money(money) => *money,
            other => panic!("{other:?}"),
        };
        let committed = of("risk_capital").checked_sub(of("committed_risk_room"));
        (entry.order_id.unwrap(), committed.unwrap())
    };
    let (first, before) = enters(&mut run);
    assert_eq!(before, usd("0"));
    let (second, before) = enters(&mut run);
    assert_eq!(before, usd("240"));

    // What fills is paid now, and what can still fill stays reserved.
    run.fill(first, 1, "1.20");
    run.settle();
    let (third, before) = enters(&mut run);
    assert_eq!(before, usd("480"));

    for order_id in [first, second, third] {
        run.cancel(order_id, CancelCause::Owner);
    }
    run.settle();
    assert_eq!(run.state(second), Some(OrderState::Cancelled));
    let (_, before) = enters(&mut run);
    assert_eq!(before, usd("120"));
}

/// Scenario 75, `RISK_SIZE_ROUNDS_DOWN`.
#[test]
fn scenario_75_risk_size_rounds_down() {
    let mut run = Harness::sized_by_the_stop(5_000, 1);
    // The account reports its money.
    run.settle();
    let first = run.propose("1.20", "1.22");
    for (name, dollars) in [
        ("risk_capital", "5000"),
        ("risk_budget", "50"),
        ("loss_per_unit", "24"),
        ("position_cost", "240"),
        ("position_cost_allowed", "1000"),
        ("reservation", "240"),
    ] {
        assert_eq!(*value(&first.gates, name), money(dollars), "{name}");
    }
    assert_eq!(*value(&first.gates, "qty_risk"), EvidenceValue::Integer(2));

    // The price has moved by two ticks before the order may leave, so it never does.
    let void = first.order_id.unwrap();
    assert_eq!(run.state(void), Some(OrderState::NotSent));
    let nothing = Money::from_micros(0, CurrencyCode::Usd);
    let held = |run: &Harness, id| run.account().order(id).unwrap().reservation();
    assert_eq!(held(&run, void), nothing);
    let cause = EvidenceValue::Text("PRICE_MOVED".to_owned());
    let reason = Reason::new(ReasonCode::IntentVoid, [("cause", cause)]);
    let refused = run.records.iter().find_map(|record| match &record.event {
        Event::OrderNotSent(refused) => Some(&refused.reason),
        _ => None,
    });
    assert_eq!(refused, Some(&reason));
    run.settle();
    assert_eq!(run.resting(Side::Buy), []);

    // It is sized again at the new price. One tick more is no move.
    let second = run.propose("1.22", "1.23");
    assert_eq!(*value(&second.gates, "loss_per_unit"), money("24.40"));
    run.settle();
    let works = second.order_id.unwrap();
    assert_eq!(run.state(works), Some(OrderState::Acked));
    assert_eq!(held(&run, works), usd("244"));
    assert_eq!(run.resting(Side::Buy), [(2, "1.22".to_owned())]);
}

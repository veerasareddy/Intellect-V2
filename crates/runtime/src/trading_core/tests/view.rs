//! What the core shows the pages of its accounts, lap by lap.

use super::*;
use crate::trading_core::view::order_in;

#[test]
fn a_position_is_shown_with_its_stop_and_with_what_holds_its_exit() {
    let mut bench = Bench::new();
    bench.lap();
    assert_eq!(bench.to_core.view().unwrap().positions.len(), 0);
    bench.filled(CALL);
    bench.durable();
    let view = bench.to_core.view().unwrap();
    assert_eq!(view.seq, bench.written());
    let (_, position) = view.positions.first_key_value().unwrap();
    // Bought at 3.70. The hard stop of the Rapid Shield is 20 % below it.
    assert_eq!(position.hard_stop_px, Some(px("2.96")));
    assert!(position.next.is_some());
    assert_eq!(position.exit, None);
    assert_eq!(view.unassigned, []);
    // Nothing has changed, so it is the same one.
    bench.lap();
    assert!(Arc::ptr_eq(&view, &bench.to_core.view().unwrap()));

    // The stop is breached while the venue is away.
    bench.loses_the_venue();
    bench.quote((CALL, "2.90", "3.00"));
    bench.goes_on(3);
    let view = bench.to_core.view().unwrap();
    let exit = view.positions.values().next().unwrap().exit.as_ref();
    let exit = exit.unwrap();
    assert_eq!((exit.reason, exit.round.get()), (OrderMark::HardStop, 1));
    let (cause, order_id) = exit.waits_for.as_ref().unwrap();
    assert_eq!((cause.code, order_id), (ReasonCode::VenueNotReady, &None));
    assert!(!exit.only_owner_can_end && !exit.stop_stands);
    assert!(view.positions.values().all(|it| it.next.is_none()));

    // What has no place in the journal yet is not shown.
    bench.core.unwritten.push_back(Vec::new());
    let before = bench.to_core.view().unwrap();
    bench.core.taken_seq += 1;
    bench.core.tell_the_pages();
    assert!(Arc::ptr_eq(&before, &bench.to_core.view().unwrap()));
    bench.core.unwritten.clear();
    bench.core.tell_the_pages();
    assert_eq!(bench.to_core.view().unwrap().seq, before.seq + 1);

    bench.finds_the_venue();
    bench.goes_on(3);
    let view = bench.to_core.view().unwrap();
    let exit = view
        .positions
        .values()
        .next()
        .and_then(|it| it.exit.as_ref());
    assert!(exit.is_none_or(|it| it.waits_for.is_none()), "{exit:?}");

    bench.to_core.0.end();
    assert!(bench.to_core.view().is_none());
}

#[test]
fn an_order_that_holds_an_exit_is_named_by_its_id() {
    let id = OrderId::draw(&mut SeededIds::new(3), TsNs(1_900_000_000_000_000_000)).unwrap();
    let text = intellect_core::id::canonical_text(id.as_bytes());
    let lost = |order: &str| {
        let evidence = [("order_id", EvidenceValue::Text(order.to_owned()))];
        Reason::new(ReasonCode::MarketSellRefusedLiveSell, evidence)
    };
    assert_eq!(order_in(&lost(&text)), Some(id));
    assert_eq!(order_in(&lost("nobody")), None);
    let contract = [("contract", EvidenceValue::Text(text))];
    let other = Reason::new(ReasonCode::NoDurableRecord, contract);
    assert_eq!(order_in(&other), None);
}

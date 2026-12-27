//! What the core shows the pages of its accounts, lap by lap.

use super::*;
use crate::trading_core::view::order_in;

#[test]
fn a_position_is_shown_with_its_stop_and_with_what_holds_its_exit() {
    let mut bench = Bench::new();
    bench.lap();
    assert_eq!(bench.to_core.view().get().unwrap().positions.len(), 0);
    bench.filled(CALL);
    bench.durable();
    let view = bench.to_core.view().get().unwrap();
    assert_eq!(view.seq, bench.written());
    let (_, position) = view.positions.first_key_value().unwrap();
    // Bought at 3.70. The hard stop of the Rapid Shield is 20 % below it.
    assert_eq!(position.hard_stop_px, Some(px("2.96")));
    assert!(position.next.is_some());
    assert_eq!(position.exit, None);
    assert_eq!(view.unassigned, []);
    // Nothing has changed, so it is the same one.
    bench.lap();
    assert!(Arc::ptr_eq(&view, &bench.to_core.view().get().unwrap()));

    // The stop is breached while the venue is away.
    bench.loses_the_venue();
    bench.quote((CALL, "2.90", "3.00"));
    bench.goes_on(3);
    let view = bench.to_core.view().get().unwrap();
    let exit = view.positions.values().next().unwrap().exit.as_ref();
    let exit = exit.unwrap();
    assert_eq!((exit.reason, exit.round.get()), (OrderMark::HardStop, 1));
    let (cause, order_id) = exit.waits_for.as_ref().unwrap();
    assert_eq!((cause.code, order_id), (ReasonCode::VenueNotReady, &None));
    assert!(!exit.only_owner_can_end && !exit.stop_stands);
    assert!(view.positions.values().all(|it| it.next.is_none()));

    // What has no place in the journal yet is not shown.
    bench.core.unwritten.push_back(Vec::new());
    let before = bench.to_core.view().get().unwrap();
    bench.core.taken_seq += 1;
    bench.core.tell_the_pages();
    assert!(Arc::ptr_eq(&before, &bench.to_core.view().get().unwrap()));
    bench.core.unwritten.clear();
    bench.core.tell_the_pages();
    assert_eq!(bench.to_core.view().get().unwrap().seq, before.seq + 1);

    bench.finds_the_venue();
    bench.goes_on(3);
    let view = bench.to_core.view().get().unwrap();
    let exit = view
        .positions
        .values()
        .next()
        .and_then(|it| it.exit.as_ref());
    assert!(exit.is_none_or(|it| it.waits_for.is_none()), "{exit:?}");
}

/// The page then asks in other words before a flatten (19 §4, 13 §5c).
#[test]
fn an_exit_says_when_it_waits_for_a_position_that_the_broker_has_not_named() {
    let is_unconfirmed = |bench: &mut Bench| {
        bench.core.tell_the_pages();
        let view = bench.to_core.view().get().unwrap();
        let position = view.positions.values().next().unwrap();
        let exit = position.exit.as_ref().unwrap();
        let (cause, _) = exit.waits_for.as_ref().unwrap();
        assert_eq!(cause.code, ReasonCode::VenueNotReady);
        exit.position_unconfirmed
    };
    let mut bench = Bench::new();
    bench.filled(CALL);
    bench.loses_the_venue();
    bench.quote((CALL, "2.90", "3.00"));
    bench.goes_on(3);
    // First it is the connection that is missing. No confirmation helps then.
    assert!(!is_unconfirmed(&mut bench));

    bench.venue.lock().broker.connect(None);
    let mut positions = Vec::new();
    while let Some(event) = bench.venue.next_event() {
        if matches!(event.report, VenueReport::Positions { .. }) {
            positions.push(event);
        } else {
            bench.core.heard(event).unwrap();
        }
    }
    assert!(is_unconfirmed(&mut bench));
    assert!(!positions.is_empty());
    for event in positions {
        bench.core.heard(event).unwrap();
    }
    bench.goes_on(3);
    let view = bench.to_core.view().get().unwrap();
    let mut exits = view.positions.values().filter_map(|it| it.exit.as_ref());
    assert!(exits.all(|exit| !exit.position_unconfirmed));
}

/// It is counted at once after a record, and then once in a second.
#[test]
fn the_loss_follows_the_records_at_once_and_the_market_within_a_second() {
    let mut bench = Bench::new();
    let shown = |bench: &Bench| {
        let view = bench.to_core.view().get().unwrap();
        let [counted] = view.losses.as_slice() else {
            panic!("not one book: {:?}", view.losses);
        };
        assert_eq!(counted.accounts, [(view.accounts[0].clone(), counted.loss)]);
        counted.loss.unwrap().micros()
    };
    bench.lap();
    assert_eq!(shown(&bench), 0);
    bench.filled(CALL);
    bench.durable();
    let held = shown(&bench);
    assert!(held > 0);

    // Each contract would bring 0.20 less.
    bench.quote((CALL, "3.40", "3.50"));
    bench.advance(TICK);
    bench.lap();
    assert_eq!(shown(&bench), held);
    bench.advance(Duration::from_millis(900));
    bench.lap();
    let more = shown(&bench) - held;
    assert!(more > 0 && more % 20_000_000 == 0, "{more}");
}

/// The day of such an account is not known, and no page works it out from the rest.
#[test]
fn an_account_is_named_while_money_of_it_is_not_in_the_books() {
    let mut bench = Bench::new();
    bench.filled(CALL);
    bench.durable();
    let view = bench.to_core.view().get().unwrap();
    assert_eq!((view.accounts.len(), &view.unbooked), (1, &vec![]));
    bench.written();
    let reader = Reader::open(&bench.temp.0).unwrap();
    let records = reader.records_after(0).unwrap().into_iter();
    let mut fills = records.filter_map(|(_, record)| match record.event {
        Event::ExecutionConfirmed(confirmed) => match confirmed.fact {
            BrokerFact::Fill { execution, .. } => Some(execution),
            _ => None,
        },
        _ => None,
    });
    let fill = fills.next().unwrap();
    // The venue corrects its price to one that is none.
    let key = ExecKey::new(
        fill.key.account().clone(),
        fill.key.native_exec_id(),
        NonZeroU32::new(2).unwrap(),
    );
    let corrected = bench.event(VenueReport::Execution(ExecutionReport {
        key: key.unwrap(),
        px: px("-0.01"),
        ..fill
    }));
    bench.core.heard(corrected).unwrap();
    bench.goes_on(2);
    let view = bench.to_core.view().get().unwrap();
    assert_eq!(view.positions.len(), 1);
    assert_eq!(view.unbooked, view.accounts);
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

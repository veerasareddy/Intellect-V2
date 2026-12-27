//! Executions: each counts once, for the order that it belongs to.

use super::*;
use intellect_core::event::ExecutionCorrected;
use intellect_core::scope::UnderlyingId;

fn fact(execution: ExecutionReport, order: OrderFill, trade_id: TradeId) -> ExecutionConfirmed {
    ExecutionConfirmed {
        fact: BrokerFact::Fill { execution, order },
        trade_id: Some(trade_id),
    }
}

fn trade_of(step: &Step) -> TradeId {
    let trade = step.records.iter().find_map(|record| match &record.event {
        Event::ExecutionConfirmed(confirmed) => confirmed.trade_id,
        Event::ExecutionCorrected(corrected) => corrected.now.trade_id,
        _ => None,
    });
    trade.unwrap()
}

/// The records of an execution at 1.20 that leaves the order in `state`.
fn expected(
    step: &Step,
    execution: ExecutionReport,
    (order_id, state, filled_qty, reservation): (OrderId, OrderState, u32, Money),
) -> Vec<Event> {
    let order = OrderFill {
        order_id,
        state,
        filled_qty,
        avg_px: Some(px(120)),
        reservation,
    };
    let mut events = vec![Event::ExecutionConfirmed(fact(
        execution,
        order,
        trade_of(step),
    ))];
    if state == OrderState::Filled {
        events.push(released(order_id));
    }
    events
}

/// Fills `qty` of an order of 10 that stands in `from`, of which 4 have filled when it is PARTIAL.
fn fill(from: OrderState, qty: i64, to: OrderState) {
    let (mut desk, order_id) = Desk::with_order(from);
    let before = desk.sums(order_id).0;
    let step = desk.step(filled("b", qty));
    let after = before + u32::try_from(qty).unwrap();
    let held = if to == OrderState::Filled {
        0
    } else {
        24 * i128::from(10 - after)
    };
    let order = (order_id, to, after, usd(held));
    let expected = expected(&step, execution("b", qty), order);
    assert_eq!(only_records(&step), expected);
    assert_eq!(desk.state(order_id), to);
    assert_eq!(desk.sums(order_id), (after, 10 - after, held));

    // The same execution again is none.
    assert_eq!(desk.step(filled("b", qty)), Step::default());
    assert_eq!(desk.sums(order_id), (after, 10 - after, held));
}

#[test]
fn t_fsm_028_a_part_of_a_working_order_fills() {
    fill(OrderState::Acked, 1, OrderState::Partial);
    fill(OrderState::Acked, 9, OrderState::Partial);
}

#[test]
fn t_fsm_029_a_working_order_fills_at_once() {
    fill(OrderState::Acked, 10, OrderState::Filled);
}

#[test]
fn t_fsm_030_a_further_part_fills() {
    fill(OrderState::Partial, 5, OrderState::Partial);
}

#[test]
fn t_fsm_031_the_last_part_fills() {
    fill(OrderState::Partial, 6, OrderState::Filled);
}

#[test]
fn t_fsm_243_an_execution_proves_before_the_ack_that_the_order_works() {
    fill(OrderState::Submitting, 4, OrderState::Partial);

    // Its deadline is over with that, and the ack that comes now says nothing new.
    let (mut desk, order_id) = Desk::with_order(OrderState::Submitting);
    desk.step(filled("a", 4));
    desk.now += ACK_TIMEOUT;
    assert_eq!(desk.step(What::Tick), Step::default());
    let ack = said(order_id, ReportedStatus::Working, 4);
    assert_eq!(desk.step(ack), Step::default());
    assert_eq!(desk.state(order_id), OrderState::Partial);
}

#[test]
fn t_fsm_244_an_order_can_fill_completely_before_its_ack() {
    fill(OrderState::Submitting, 10, OrderState::Filled);

    // Nothing that the venue says afterwards changes it.
    let (mut desk, order_id) = Desk::with_order(OrderState::Submitting);
    desk.step(filled("a", 10));
    for status in every_status() {
        let step = desk.step(said(order_id, status.clone(), 11));
        assert_eq!(step, Step::default(), "{status:?}");
        assert_eq!(desk.state(order_id), OrderState::Filled);
    }
    desk.now += ACK_TIMEOUT;
    assert_eq!(desk.step(What::Tick), Step::default());
}

#[test]
fn the_history_repeats_what_the_stream_said_and_adds_what_it_lost() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Partial);
    let history = |executions| {
        heard(VenueReport::Executions {
            answer_to: NO,
            account: ACCOUNT.parse().unwrap(),
            since: TsNs(START),
            executions,
        })
    };
    let step = desk.step(history(vec![execution("a", 4), execution("b", 3)]));
    let order = (order_id, OrderState::Partial, 7, usd(72));
    let expected = expected(&step, execution("b", 3), order);
    assert_eq!(only_records(&step), expected);
    assert_eq!(desk.sums(order_id), (7, 3, 72));
}

/// It is not lost, and the venue is asked whether the order was made larger (T-FSM-369).
#[test]
fn an_execution_beyond_the_order_leaves_nothing_open_and_is_not_lost() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Partial);
    desk.step(filled("b", 7));
    let larger = OrderState::Unknown(UnknownCause::ChangeUnanswered);
    assert_eq!(desk.state(order_id), larger);
    assert_eq!(desk.sums(order_id), (11, 0, 0));
    desk.step(answered(order_id, ReportedStatus::Filled, 11));
    assert_eq!(desk.state(order_id), OrderState::Filled);
    assert_eq!(desk.sums(order_id), (11, 0, 0));
}

/// 08 §Order, the events that change no state: it is a fact of the broker all the same.
#[test]
fn an_execution_that_completes_an_ended_order_is_recorded_and_ends_nothing_again() {
    let class = RejectClass::Permanent;
    let reason = reason();
    let rejected = ReportedStatus::Rejected { class, reason };
    for (status, state) in [
        (ReportedStatus::Cancelled, OrderState::Cancelled),
        (ReportedStatus::Expired, OrderState::Expired),
        (rejected, OrderState::Rejected(class)),
    ] {
        let (mut desk, order_id) = Desk::with_order(OrderState::Partial);
        desk.step(said(order_id, status, 4));
        assert_eq!(desk.state(order_id), state);
        let step = desk.step(filled("b", 6));
        let order = (order_id, state, 10, usd(0));
        let expected = expected(&step, execution("b", 6), order);
        assert_eq!(only_records(&step), expected);
        assert_eq!(desk.state(order_id), state);
        assert_eq!(desk.sums(order_id), (10, 0, 0));
    }
}

fn corrected(seq: u32, qty: i64, price: Px) -> ExecutionReport {
    let seq = NonZeroU32::new(seq).unwrap();
    ExecutionReport {
        key: ExecKey::new(ACCOUNT.parse().unwrap(), "a", seq).unwrap(),
        px: price,
        ..execution("a", qty)
    }
}

#[test]
fn a_correction_takes_the_place_of_what_it_corrects() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Partial);
    let what = |execution| heard(VenueReport::Execution(execution));
    let cases = [
        // To another quantity and price, to another one again, and to nothing.
        (2, 1, 3, px(100), OrderState::Partial),
        (4, 2, 5, px(130), OrderState::Partial),
        (5, 4, 0, px(130), OrderState::Acked),
    ];
    for (seq, corrects, qty, price, state) in cases {
        let now = corrected(seq, qty, price);
        let step = desk.step(what(now.clone()));
        let filled_qty = u32::try_from(qty).unwrap();
        let order = OrderFill {
            order_id,
            state,
            filled_qty,
            avg_px: (qty != 0).then_some(price),
            reservation: usd(24 * i128::from(10 - qty)),
        };
        let record = Event::ExecutionCorrected(ExecutionCorrected {
            now: fact(now, order, trade_of(&step)),
            corrects: NonZeroU32::new(corrects).unwrap(),
        });
        assert_eq!(events(&step), [record]);
        assert_eq!(desk.state(order_id), state);
        // The same one again, and the ones before it, are old.
        for old in 1..=seq {
            let step = desk.step(what(corrected(old, 9, px(1))));
            assert_eq!(step, Step::default(), "{old} after {seq}");
        }
        assert_eq!(desk.sums(order_id).0, filled_qty);
    }
}

#[test]
fn a_correction_that_completes_the_order_ends_it() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Partial);
    let step = desk.step(heard(VenueReport::Execution(corrected(2, 10, px(120)))));
    let [Event::ExecutionCorrected(corrected), release] = &only_records(&step)[..] else {
        panic!("{step:?}");
    };
    let BrokerFact::Fill { order, .. } = &corrected.now.fact else {
        panic!("{corrected:?}");
    };
    assert_eq!(order.state, OrderState::Filled);
    assert_eq!(*release, released(order_id));
    assert_eq!(desk.sums(order_id), (10, 0, 0));
}

/// It is a fact of the broker, and it opens nothing: the venue had ended the order.
#[test]
fn a_correction_after_the_end_is_recorded_and_the_order_stays_ended() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    desk.step(filled("a", 10));
    // While the contract still trades, the order is unknown again (T-FSM-362).
    desk.now = CLOSE;
    let now = corrected(2, 4, px(120));
    let step = desk.step(heard(VenueReport::Execution(now.clone())));
    let order = OrderFill {
        order_id,
        state: OrderState::Filled,
        filled_qty: 4,
        avg_px: Some(px(120)),
        reservation: usd(0),
    };
    let record = Event::ExecutionCorrected(ExecutionCorrected {
        now: fact(now, order, trade_of(&step)),
        corrects: NonZeroU32::MIN,
    });
    assert_eq!(only_records(&step), [record]);
    assert_eq!(desk.sums(order_id), (4, 0, 0));
}

#[test]
fn the_average_price_is_that_of_every_contract_to_the_nearest_micro_dollar() {
    let (mut desk, _) = Desk::with_order(OrderState::Submitting);
    let mut average = |id, qty, micros| {
        let execution = ExecutionReport {
            px: Px::from_micros(micros),
            ..execution(id, qty)
        };
        let step = desk.step(heard(VenueReport::Execution(execution)));
        let [
            Event::ExecutionConfirmed(ExecutionConfirmed {
                fact: BrokerFact::Fill { order, .. },
                ..
            }),
        ] = only_records(&step)[..]
        else {
            panic!("{step:?}");
        };
        order.avg_px.unwrap().micros()
    };
    assert_eq!(average("a", 1, 100), 100);
    // 100.5 and 100.4
    assert_eq!(average("b", 1, 101), 101);
    assert_eq!(average("c", 3, 100), 100);
    // Of 9 contracts and not of 4 fills, which would be 126.
    assert_eq!(average("d", 4, 200), 145);
}

#[test]
fn what_is_held_for_the_open_part_is_never_rounded_down() {
    let mut desk = Desk::new();
    let (order_id, record) = desk.enter(Intent {
        reservation: Money::from_micros(100, CurrencyCode::Usd),
        ..intent(3)
    });
    desk.step(What::Release(record));
    let held = |desk: &Desk| {
        let order = desk.account.order(order_id).unwrap();
        order.reservation().micros()
    };
    assert_eq!(held(&desk), 100);
    desk.step(filled("a", 1));
    assert_eq!(held(&desk), 67);
    desk.step(filled("b", 1));
    assert_eq!(held(&desk), 34);
    desk.step(filled("c", 1));
    assert_eq!(held(&desk), 0);
}

/// Ids in the connection of every order of a test.
fn ids(native_order_id: Option<&str>, host_ids: &[&str], client_ref: Option<u32>) -> ReportedIds {
    ReportedIds {
        connection: Some(native("7")),
        native_order_id: native_order_id.map(native),
        host_ids: host_ids.iter().map(|id| native(id)).collect(),
        client_ref: client_ref.and_then(|number| identity(number).client_ref),
    }
}

/// Two orders of 10 work, the first with the host id H1 and the second with H2.
fn two_orders() -> (Desk, [OrderId; 2]) {
    let mut desk = Desk::new();
    let orders = ["H1", "H2"].map(|host_id| {
        let (order_id, record) = desk.enter(intent(10));
        desk.step(What::Release(record));
        let ack = OrderReport {
            ids: ids(None, &[host_id], None),
            ..report(order_id, ReportedStatus::Working, 0)
        };
        desk.step(heard(VenueReport::Order(ack)));
        order_id
    });
    (desk, orders)
}

#[test]
fn an_execution_belongs_to_the_order_that_one_of_its_ids_names() {
    let on = |connection: Option<&str>, ids| ReportedIds {
        connection: connection.map(native),
        ..ids
    };
    let by_number = OrderLookup::ByNativeId;
    let by_mark = OrderLookup::ByClientRef;
    let cases = [
        (by_number, ids(Some("2"), &[], None), Some(1)),
        (by_number, ids(None, &["H2"], None), Some(1)),
        (by_number, ids(None, &["H9", "H2"], None), Some(1)),
        // The venue's own id decides over the others, and the mark of the engine comes last.
        (by_number, ids(Some("1"), &["H2"], Some(1)), Some(1)),
        (by_mark, ids(None, &["H2"], Some(1)), Some(1)),
        (by_mark, ids(Some("2"), &[], Some(1)), Some(1)),
        // The number of an order counts in its own connection only.
        (by_number, on(None, ids(Some("2"), &[], None)), None),
        (by_number, on(Some("8"), ids(Some("2"), &[], None)), None),
        (by_number, on(Some("8"), ids(None, &["H2"], None)), Some(1)),
        // The mark counts where the venue finds an order by it, and not against another number.
        (by_number, ids(None, &[], Some(2)), None),
        (by_mark, ids(None, &[], Some(2)), Some(1)),
        (by_mark, on(None, ids(Some("9"), &[], Some(2))), Some(1)),
        (
            by_mark,
            on(Some("8"), ids(Some("9"), &[], Some(2))),
            Some(1),
        ),
        (by_mark, ids(Some("9"), &[], Some(2)), None),
        (by_mark, ids(Some("9"), &["H9"], None), None),
        (by_mark, ids(None, &[], None), None),
    ];
    for (lookup, ids, expected) in cases {
        let (mut desk, orders) = two_orders();
        desk.capabilities.lookup = lookup;
        let execution = ExecutionReport {
            ids: ids.clone(),
            ..execution("a", 4)
        };
        let step = desk.step(heard(VenueReport::Execution(execution.clone())));
        let mut open = [10, 10];
        if let Some(index) = expected {
            open[index] = 6;
        } else {
            assert_eq!(events(&step), [unmatched(execution)]);
            // Only the mark is a hint, and a hint leads to a question.
            let is_hint = lookup == by_number && ids.client_ref.is_some();
            assert_eq!(step.queries.len(), usize::from(is_hint));
        }
        let found = orders.map(|order_id| desk.sums(order_id).1);
        assert_eq!(found, open, "{lookup}, {ids:?}");
    }
}

fn unmatched(execution: ExecutionReport) -> Event {
    Event::ExecutionConfirmed(ExecutionConfirmed {
        fact: BrokerFact::Unmatched(execution),
        trade_id: None,
    })
}

/// It is recorded as it came. Taken for the order, it would free a quantity that is still open.
#[test]
fn an_execution_that_cannot_be_of_the_order_is_not_taken_for_it() {
    let of_another_account = ExecKey::new(
        "ibkr:paper:DU7654321".parse().unwrap(),
        "b",
        NonZeroU32::MIN,
    );
    let another_contract = |holding| ReportedContract {
        native: "1".to_owned(),
        holding: Some(holding),
    };
    let put = "SPY:SPY:20261112:590:P".parse().unwrap();
    let stock = Holding::DeliveredStock(UnderlyingId::Spy);
    let of = |qty| ExecutionReport {
        ids: ids(Some("1"), &["H1"], None),
        ..execution("b", qty)
    };
    let good = || of(4);
    for bad in [
        ExecutionReport {
            side: Side::Sell,
            ..good()
        },
        ExecutionReport {
            contract: another_contract(Holding::Contract(put)),
            ..good()
        },
        ExecutionReport {
            contract: another_contract(stock),
            ..good()
        },
        ExecutionReport {
            key: of_another_account.unwrap(),
            ..good()
        },
        of(-4),
        of(i64::from(u32::MAX) + 1),
    ] {
        let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
        let what = || heard(VenueReport::Execution(bad.clone()));
        let step = desk.step(what());
        assert_eq!(only_records(&step), [unmatched(bad.clone())]);
        assert_eq!(desk.sums(order_id), (0, 10, 240));
        // One record is enough, however often the history repeats it.
        assert_eq!(desk.step(what()), Step::default());
        // No id that the order learns later makes it one of the order.
        let ack = OrderReport {
            ids: ids(Some("1"), &["H1"], None),
            ..report(order_id, ReportedStatus::Working, 0)
        };
        desk.step(heard(VenueReport::Order(ack)));
        assert_eq!(desk.sums(order_id), (0, 10, 240));
    }

    // A reference that the mapping does not know contradicts nothing.
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    let unknown = ReportedContract {
        native: "1".to_owned(),
        holding: None,
    };
    desk.step(heard(VenueReport::Execution(ExecutionReport {
        contract: unknown,
        ..good()
    })));
    assert_eq!(desk.sums(order_id), (4, 6, 144));
}

#[test]
fn an_order_that_was_never_released_has_no_execution() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Created);
    let step = desk.step(filled("a", 4));
    assert_eq!(only_records(&step), [unmatched(execution("a", 4))]);
    assert_eq!(desk.sums(order_id), (0, 10, 240));
    assert_eq!(desk.state(order_id), OrderState::Created);
}

/// A venue that gives its id only in the answer can report the execution first (05 §1a).
#[test]
fn t_fsm_243_an_execution_that_came_before_the_id_of_its_order_is_not_lost() {
    let mut desk = Desk::new();
    desk.identity = Some(NativeOrderIdentity {
        native_order_id: None,
        client_ref: None,
        ..identity(1)
    });
    let (order_id, record) = desk.enter(intent(10));
    desk.step(What::Release(record));
    let of_host = |host_id, id, qty| ExecutionReport {
        ids: ids(None, &[host_id], None),
        ..execution(id, qty)
    };
    for execution in [of_host("H1", "a", 4), of_host("H2", "b", 1)] {
        let step = desk.step(heard(VenueReport::Execution(execution.clone())));
        assert_eq!(only_records(&step), [unmatched(execution)]);
    }
    // The end of the order is judged with it.
    let end = OrderReport {
        ids: ids(None, &["H1"], None),
        ..report(order_id, ReportedStatus::Cancelled, 4)
    };
    let step = desk.step(heard(VenueReport::Order(end)));
    let order = (order_id, OrderState::Partial, 4, usd(144));
    let expected = expected(&step, of_host("H1", "a", 4), order);
    assert_eq!(events(&step)[..1], expected);
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
    assert_eq!(desk.sums(order_id), (4, 0, 0));
    // The other one is still known, and one record of it is enough.
    let again = heard(VenueReport::Execution(of_host("H2", "b", 1)));
    assert_eq!(desk.step(again), Step::default());
}

/// Several can wait for the id of their order, and a correction of one of them too.
#[test]
fn t_fsm_243_every_execution_that_came_before_the_id_is_taken_with_its_corrections() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Submitting);
    let of_host = |execution| ExecutionReport {
        ids: ids(None, &["H1"], None),
        ..execution
    };
    for execution in [
        of_host(execution("a", 4)),
        of_host(execution("b", 2)),
        of_host(corrected(2, 3, px(120))),
    ] {
        let what = || heard(VenueReport::Execution(execution.clone()));
        assert_eq!(
            only_records(&desk.step(what())),
            [unmatched(execution.clone())]
        );
        assert_eq!(desk.step(what()), Step::default());
    }
    let ack = report(order_id, ReportedStatus::Working, 5);
    let step = desk.step(with_host_ids(ack, &["H1"]));
    assert_eq!(desk.sums(order_id), (5, 5, 120));
    let kinds = events(&step);
    assert!(matches!(
        kinds.as_slice(),
        [
            Event::ExecutionConfirmed(_),
            Event::ExecutionConfirmed(_),
            Event::ExecutionCorrected(_),
        ]
    ));
}

/// 05 §1a: the ids are a list, oldest first, and each of them names the order.
#[test]
fn an_order_goes_to_the_venue_with_every_id_and_is_found_by_each() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    for host_id in ["H1", "H2", "H3"] {
        let ack = report(order_id, ReportedStatus::Working, 0);
        desk.step(with_host_ids(ack, &[host_id]));
    }
    let every_id = || asked_for(order_id, 1, &["H1", "H2", "H3"]);
    let has_every_id = |step: &Step| {
        let [VenueCommand::Replace { order, .. } | VenueCommand::Cancel { order }] =
            step.commands.as_slice()
        else {
            panic!("{step:?}");
        };
        let order = order.clone();
        assert_eq!(VenueQuery::Order { no: NO, order }, every_id());
    };
    let mut changed = desk.copy();
    let step = changed.wants_changed(order_id, 5, 110);
    has_every_id(&changed.step(What::Release(record_of(&step))));
    assert_eq!(changed.wait(ACK_TIMEOUT).queries, [every_id()]);
    let mut dead = desk.copy();
    let step = dead.wants_dead(order_id, CancelCause::Owner);
    has_every_id(&dead.step(What::Release(record_of(&step))));

    for (number, host_id) in ["H1", "H2", "H3"].into_iter().enumerate() {
        let execution = ExecutionReport {
            ids: ids(None, &[host_id], None),
            ..execution(host_id, 1)
        };
        desk.step(heard(VenueReport::Execution(execution)));
        assert_eq!(desk.sums(order_id).0 as usize, number + 1);
        let end = OrderReport {
            order_id: None,
            ids: ids(None, &[host_id], None),
            ..report(order_id, ReportedStatus::Cancelled, 1)
        };
        // The end of an older id finds the order, and is not the end of it (T-FSM-162).
        let mut ended = desk.copy();
        let step = ended.step(told(end));
        let is_newest = host_id == "H3";
        assert_eq!(ended.state(order_id) == OrderState::Cancelled, is_newest);
        assert_eq!(step.queries == [every_id()], !is_newest);
    }
}

/// An execution too can be the first to name an id.
#[test]
fn an_id_that_comes_with_an_execution_names_the_order_from_then_on() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Submitting);
    let with_ids = |ids, id, qty| {
        heard(VenueReport::Execution(ExecutionReport {
            ids,
            ..execution(id, qty)
        }))
    };
    desk.step(with_ids(ids(Some("1"), &["H1"], None), "a", 4));
    desk.step(with_ids(ids(None, &["H1"], None), "b", 2));
    assert_eq!(desk.sums(order_id), (6, 4, 96));
}

//! The owner's own entry gets more contracts or a higher limit, which the RiskAuthority has
//! approved (30 §5). The higher amount of the two terms is held until nobody has to fear the raise.

use super::receipt::fee_table;
use super::*;
use intellect_core::event::OrderReplaceRequested;
use intellect_core::signal_types::{Target, TargetSource};

/// An entry of 3 at 1.20 that works, for what that can cost.
pub(super) fn an_entry() -> (Desk, OrderId) {
    let mut desk = Desk::new();
    let (order_id, record) = desk.enter(Intent {
        reservation: usd(360),
        ..intent(3)
    });
    desk.step(What::Release(record));
    desk.step(said(order_id, ReportedStatus::Working, 0));
    (desk, order_id)
}

impl Desk {
    pub(super) fn wants_raised(&mut self, order_id: OrderId, qty: u32, cents: i64) -> Step {
        self.step(What::Raise(raise(order_id, qty, cents, self.now)))
    }

    fn raises(&mut self, order_id: OrderId, qty: u32, cents: i64) {
        let step = self.wants_raised(order_id, qty, cents);
        self.step(What::Release(record_of(&step)));
        assert_eq!(self.state(order_id), OrderState::ReplacePending);
    }

    fn shows(&mut self, order_id: OrderId, qty: u32, cents: i64, filled: i64) -> Step {
        let new = terms(Side::Buy, qty, cents);
        self.step(told(shown(order_id, ReportSource::Stream, new, filled)))
    }
}

/// The same entry after 1 has filled, whose raise to 5 at 1.30 is on its way.
fn a_raise() -> (Desk, OrderId) {
    let (mut desk, order_id) = an_entry();
    desk.step(filled("a", 1));
    desk.raises(order_id, 5, 130);
    (desk, order_id)
}

fn expired() -> ReasonCode {
    ReasonCode::IntentExpired
}

#[test]
fn t_rsk_005_a_raise_holds_the_higher_amount_from_its_record_on() {
    let (mut desk, order_id) = an_entry();
    desk.step(filled("a", 1));
    assert_eq!(desk.sums(order_id), (1, 2, 240));
    let step = desk.wants_raised(order_id, 5, 130);
    // 4 of the 5 can still fill, for 130 dollars each.
    let requested = Event::OrderReplaceRequested(OrderReplaceRequested {
        order_id,
        terms: terms(Side::Buy, 5, 130),
        mark: None,
        reservation: usd(520),
        adds_exposure: Some(true),
    });
    assert_eq!(only_records(&step), [requested]);
    assert_eq!(desk.sums(order_id), (1, 4, 520));

    let step = desk.step(What::Release(record_of(&step)));
    let [VenueCommand::Replace { terms: sent, .. }] = step.commands.as_slice() else {
        panic!("{step:?}");
    };
    assert_eq!(*sent, terms(Side::Buy, 5, 130));
    assert_eq!(desk.sums(order_id), (1, 4, 520));
}

/// The terms that count are neither the new nor the old ones alone.
#[test]
fn t_rsk_005_the_higher_amount_can_be_that_of_the_terms_in_force() {
    let (mut desk, order_id) = an_entry();
    // One contract at 1.30 can cost less than 3 at 1.20. Nobody knows which of the two will fill.
    let step = desk.wants_raised(order_id, 1, 130);
    let [Event::OrderReplaceRequested(requested)] = only_records(&step)[..] else {
        panic!("{step:?}");
    };
    assert_eq!(requested.reservation, usd(360));
    desk.step(What::Release(record_of(&step)));
    assert_eq!(desk.sums(order_id), (0, 3, 360));
    // The confirmed terms are for one, and of the amount only the part for one is held.
    desk.shows(order_id, 1, 130, 0);
    let (_, open, held) = desk.exact_sums(order_id);
    assert_eq!(open, 1);
    assert!(held.micros() >= usd(130).micros(), "{held:?}");
    desk.step(filled("a", 1));
    assert_eq!(desk.sums(order_id), (1, 0, 0));
}

#[test]
fn t_rsk_005_a_confirmed_raise_is_what_the_order_holds() {
    let (mut desk, order_id) = a_raise();
    desk.shows(order_id, 5, 130, 1);
    assert_eq!(desk.state(order_id), OrderState::Partial);
    assert_eq!(desk.sums(order_id), (1, 4, 520));
    desk.step(filled("b", 1));
    assert_eq!(desk.sums(order_id), (2, 3, 390));
    // The next one is judged against the terms that are in force now.
    let step = desk.wants_changed(order_id, 5, 131);
    assert!(matches!(step.refused, Some(Refusal::Because(_))));
    desk.change(order_id, 4, 130);
    assert_eq!(desk.sums(order_id), (2, 3, 390));
    desk.shows(order_id, 4, 130, 2);
    assert_eq!(desk.sums(order_id), (2, 2, 260));
}

/// 30 §5: only evidence brings it down, and no time does.
#[test]
fn t_rsk_005_a_raise_without_an_answer_holds_the_higher_amount() {
    // The venue shows the old terms, which settles nothing.
    let (mut desk, order_id) = a_raise();
    desk.wait(ACK_TIMEOUT);
    assert_eq!(desk.sums(order_id), (1, 4, 520));
    let old = terms(Side::Buy, 3, 120);
    desk.step(told(shown(order_id, ReportSource::Query, old, 1)));
    assert_eq!(desk.state(order_id), OrderState::Partial);
    assert_eq!(desk.sums(order_id), (1, 4, 520));
    desk.wait(24 * 3_600_000 * MS);
    assert_eq!(desk.sums(order_id), (1, 4, 520));
    // What fills meanwhile leaves the most that the rest can cost.
    desk.step(filled("b", 1));
    assert_eq!(desk.sums(order_id), (2, 3, 390));

    // And nobody finds the order.
    let (mut desk, order_id) = a_raise();
    desk.wait(ACK_TIMEOUT);
    desk.step(answered(order_id, ReportedStatus::NotFound, 0));
    assert!(matches!(desk.state(order_id), OrderState::Unknown(_)));
    assert_eq!(desk.sums(order_id), (1, 4, 520));
    // The engine starts anew, and it is held as before.
    desk.restart();
    assert!(matches!(desk.state(order_id), OrderState::Unknown(_)));
    assert_eq!(desk.sums(order_id), (1, 4, 520));
}

#[test]
fn t_fsm_038_a_refused_raise_holds_again_what_the_order_held() {
    let (mut desk, order_id) = a_raise();
    desk.step(said(order_id, ReportedStatus::ChangeRefused, 1));
    assert_eq!(desk.state(order_id), OrderState::Partial);
    assert_eq!(desk.sums(order_id), (1, 2, 240));
    desk.restart();
    assert_eq!(desk.sums(order_id), (1, 2, 240));
}

/// No record says that it was withdrawn, so after a restart it counts until the venue has answered.
#[test]
fn t_fsm_252_a_withdrawn_raise_holds_again_what_the_order_held() {
    let (mut desk, order_id) = an_entry();
    let step = desk.wants_raised(order_id, 5, 130);
    assert_eq!(desk.sums(order_id), (0, 5, 650));
    desk.reads_back = false;
    let (record, reason) = (record_of(&step), reason());
    desk.step(What::Withdraw { record, reason });
    assert_eq!(desk.sums(order_id), (0, 3, 360));
    // One that gives way to another one was not sent either.
    desk.wants_raised(order_id, 5, 130);
    desk.wants_raised(order_id, 4, 130);
    assert_eq!(desk.sums(order_id), (0, 4, 520));

    let restored = desk.read_back_with_more();
    desk.resume(restored);
    assert_eq!(desk.sums(order_id), (0, 4, 520));
}

/// REQ-RISK-013: it is approved for terms and a time, as an entry is.
#[test]
fn t_rsk_004_the_approval_of_a_raise_ends() {
    let (mut desk, order_id) = an_entry();
    let approved = raise(order_id, 5, 130, 0);
    desk.now = APPROVED_FOR;
    let step = desk.step(What::Raise(approved));
    let Some(Refusal::Because(reason)) = &step.refused else {
        panic!("{step:?}");
    };
    assert_eq!(reason.code, expired());
    assert_eq!(step, not_done(Refusal::Because(reason.clone())));
    assert_eq!(desk.sums(order_id), (0, 3, 360));

    // It ends too while its record waits for its release. The order works on as it was.
    let step = desk.wants_raised(order_id, 5, 130);
    desk.reads_back = false;
    desk.now += APPROVED_FOR;
    let late = desk.step(What::Release(record_of(&step)));
    let Some(Refusal::Because(reason)) = &late.refused else {
        panic!("{late:?}");
    };
    assert_eq!((reason.code, &late.commands), (expired(), &vec![]));
    assert_eq!(desk.state(order_id), OrderState::Acked);
    assert_eq!(desk.sums(order_id), (0, 3, 360));

    // One moment before that, it leaves.
    let (mut desk, order_id) = an_entry();
    let step = desk.wants_raised(order_id, 5, 130);
    desk.now += APPROVED_FOR - 1;
    let step = desk.step(What::Release(record_of(&step)));
    assert_eq!(step.commands.len(), 1);
}

/// It can have become unknown after the approval of the raise. A change that adds nothing leaves.
#[test]
fn t_fsm_252_no_raise_leaves_on_a_contract_with_an_order_of_unknown_fate() {
    for (qty, cents, leaves) in [(5, 130, false), (2, 110, true)] {
        let (mut desk, order_id) = an_entry();
        let lost = created(&super::unknown::enters(&mut desk, CONTRACT)).1;
        desk.step(What::Release(lost));
        desk.wait(ACK_TIMEOUT - MS);
        let step = match leaves {
            true => desk.wants_changed(order_id, qty, cents),
            false => desk.wants_raised(order_id, qty, cents),
        };
        desk.wait(MS);
        desk.reads_back = false;
        let step = desk.step(What::Release(record_of(&step)));
        assert_eq!(step.commands.len(), usize::from(leaves), "{step:?}");
        if !leaves {
            let Some(Refusal::Because(reason)) = &step.refused else {
                panic!("{step:?}");
            };
            assert_eq!(reason.code, ReasonCode::OrderUnknown);
            assert_eq!(desk.state(order_id), OrderState::Acked);
        }
    }
}

/// REQ-PRT-018: nothing new goes out on a contract whose sells are too many. The raise is refused
/// like every other change, before its record is written.
#[test]
fn t_fsm_151_no_raise_on_a_contract_whose_sells_are_too_many() {
    let mut desk = Desk::new();
    let mut with_target = intent(3);
    let Entry::Manual { ticket, .. } = &mut with_target.entry else {
        panic!("{with_target:?}");
    };
    ticket.target = Some(Target {
        pct: "0.25".parse().unwrap(),
        source: TargetSource::Manual,
    });
    let (order_id, record) = desk.enter(with_target);
    desk.step(What::Release(record));
    desk.step(said(order_id, ReportedStatus::Working, 0));
    let bought = execution("a", 2);
    // The sell for both can still fill, and only one is held.
    let step = desk.step(heard(VenueReport::Execution(bought.clone())));
    let is_sell = |it: &&Record| matches!(it.event, Event::OrderCreated(_));
    let sell = step.records.iter().find(is_sell).unwrap();
    desk.step(What::Release(sell.event_id));
    desk.step(heard(VenueReport::Execution(corrected(&bought, 2, 1))));
    let before = desk.exact_sums(order_id);
    let step = desk.wants_raised(order_id, 4, 120);
    let Some(Refusal::Because(reason)) = &step.refused else {
        panic!("{step:?}");
    };
    assert_eq!(reason.code, ReasonCode::SellOverlap);
    assert_eq!(step, not_done(Refusal::Because(reason.clone())));
    assert_eq!(desk.exact_sums(order_id), before);
}

/// A change that adds nothing needs no approval, and has none that could end.
#[test]
fn a_change_that_adds_nothing_waits_as_long_as_it_has_to() {
    let (mut desk, order_id) = an_entry();
    let step = desk.wants_changed(order_id, 2, 110);
    desk.now += 10 * APPROVED_FOR;
    let step = desk.step(What::Release(record_of(&step)));
    assert_eq!(step.commands.len(), 1);
}

/// 30 §5: the venue shows more contracts than were approved. Each of them holds as much.
#[test]
fn t_rsk_005_more_contracts_at_the_venue_hold_the_approved_amount_for_each() {
    let (mut desk, order_id) = an_entry();
    desk.shows(order_id, 5, 120, 0);
    assert_eq!(desk.sums(order_id), (0, 5, 600));

    // While a raise is open all of them can have the new price.
    let (mut desk, order_id) = a_raise();
    desk.shows(order_id, 7, 130, 1);
    assert_eq!(desk.sums(order_id), (1, 6, 780));

    // A third of 100 dollars is held as the next higher micro-dollar.
    let mut desk = Desk::new();
    let (order_id, record) = desk.enter(Intent {
        reservation: usd(100),
        ..intent(3)
    });
    desk.step(What::Release(record));
    desk.shows(order_id, 5, 120, 0);
    let held = desk.account.order(order_id).unwrap().reservation();
    assert_eq!(held.micros(), 5 * 33_333_334);
}

/// Nobody knows by which terms the order has filled, or whether it works on with the larger ones.
#[test]
fn t_fsm_312_an_order_that_comes_back_after_a_raise_holds_the_higher_amount() {
    let (mut desk, order_id) = a_raise();
    desk.step(filled("b", 2));
    // All of the old quantity, and the raise can still take effect.
    assert_eq!(desk.sums(order_id), (3, 2, 260));
    desk.step(said(order_id, ReportedStatus::Filled, 3));
    assert_eq!(desk.state(order_id), OrderState::Filled);
    assert_eq!(desk.sums(order_id), (3, 0, 0));
    desk.shows(order_id, 5, 130, 3);
    assert_eq!(desk.sums(order_id), (3, 2, 260));
}

/// An execution without a price costs the most that was approved for a contract of its order.
#[test]
fn t_rsk_005_money_that_cannot_be_booked_after_a_raise_counts_at_the_higher_limit() {
    let paid = |desk: &Desk| desk.at_risk().open[0].paid;
    let without_a_price = || {
        heard(VenueReport::Execution(ExecutionReport {
            px: px(-1),
            ..execution("b", 1)
        }))
    };
    let (mut desk, order_id) = an_entry();
    desk.fees = Some(fee_table());
    desk.raises(order_id, 5, 130);
    desk.step(without_a_price());
    assert_eq!(paid(&desk), Some(usd(130)));
    // Also when the change has not taken effect: the execution can have come before its refusal.
    desk.step(said(order_id, ReportedStatus::ChangeRefused, 1));
    assert_eq!(paid(&desk), Some(usd(130)));

    // More contracts for less each do not make one cheaper that had filled before.
    for is_raised in [false, true] {
        let (mut desk, order_id) = an_entry();
        desk.fees = Some(fee_table());
        if is_raised {
            desk.raises(order_id, 5, 110);
        }
        desk.step(without_a_price());
        assert_eq!(paid(&desk), Some(usd(120)), "{is_raised}");
    }
}

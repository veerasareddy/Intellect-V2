//! The orders of the owner while the platform is HALTED and the journal takes nothing (16 §7, 10 §2).

use super::*;
use crate::trading_core::manual::{Consent, Order as Ticket};
use intellect_core::trading_types::ReplaceMode;
use trading::account::{LimitAt, Refusal};

type Order = (Both, OrderId);

/// An entry of a strategy that rests at the venue.
fn an_entry() -> Order {
    let mut both = Both::new();
    let entry = both.bench.approved(OTHER);
    both.settles();
    both.fails();
    (both, entry)
}

fn a_target() -> Order {
    let (mut both, target) = Both::with_a_position();
    both.fails();
    (both, target.order_id)
}

/// The hard stop has placed it before the journal failed.
fn a_ladder_order() -> Order {
    let (mut both, target) = Both::with_a_position();
    let late = Broken::Delayed(Duration::from_millis(600));
    both.bench.venue.lock().broker.fault(Call::Place, late);
    both.does(What::StopExit {
        trade_id: target.trade_id,
        stop: StopExit::HardStop,
        record: None,
    });
    both.goes_on(3);
    let exit = both.last_sell();
    assert_eq!(exit.purpose, OrderPurpose::Exit(OrderMark::HardStop));
    // The market has left it behind on its way, so it rests until the next step of the ladder.
    both.bench.quote((CALL, "2.90", "3.00"));
    both.goes_on(6);
    both.fails();
    assert_eq!(both.bench.state(exit.order_id), Some(OrderState::Acked));
    (both, exit.order_id)
}

/// Only memory has the record of it.
fn a_found_buy() -> Order {
    let (mut both, target) = without_a_target();
    both.fails();
    places_without_a_record(&both, &target, (Side::Buy, 5), "3.00");
    both.settles();
    let found = found_one(&both);
    (both, found)
}

fn cancels_all(both: &mut Both) {
    let own = owner_command(both.next());
    let done = both.bench.answer(|core| core.cancel_all(own));
    assert_eq!(done.unwrap(), Ok(Vec::new()));
}

fn open(both: &Both) -> Vec<OrderId> {
    let account = both.bench.core.seats[0].account();
    account.can_be_cancelled().collect()
}

fn held(both: &Both) -> Vec<TradeId> {
    both.bench.core.seats[0].account().holding().collect()
}

fn places(both: &Both) -> usize {
    let sent = both.bench.sent();
    sent.iter().filter(|kind| **kind == "place").count()
}

/// After the cancel nothing works and nothing is placed: at once, and after the Resume or a start in
/// its place. What is held stays held, and it is the owner's.
fn is_over(mut both: Both, order: OrderId, restarts: bool) {
    let (before, position) = (places(&both), held(&both));
    both.goes_on(12);
    assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Halted);
    assert_eq!(both.bench.state(order), Some(OrderState::Cancelled));
    assert_eq!(open(&both), []);
    both.nothing_left_without_a_record();
    let file = both.file();
    let is_cancel = |it: &Record| is_about(it, order) && created(it).is_none();
    assert!(file.iter().any(is_cancel));
    if restarts {
        both = both.restarts();
    } else {
        assert_eq!(both.resumes(), Ok(()));
    }
    both.goes_on(40);
    assert_eq!(both.bench.state(order), Some(OrderState::Cancelled));
    assert_eq!(open(&both), []);
    assert_eq!(places(&both), before, "nothing is placed in its stead");
    assert_eq!(held(&both), position);
    let journal = both.records_of_the_core();
    assert_eq!(times(&journal, &file), vec![1; file.len()]);
    assert_eq!(restored(journal, None).differences(), []);
    both.nothing_left_without_a_record();
}

/// 16 §7: the owner's cancel is allowed in HALTED, and it goes by the emergency log.
#[test]
fn t_api_032_t_api_033_the_owner_cancels_whatever_works_without_a_journal() {
    let orders: [fn() -> Order; 4] = [an_entry, a_target, a_ladder_order, a_found_buy];
    for begins in orders {
        for restarts in [false, true] {
            let (mut both, order) = begins();
            cancels_all(&mut both);
            is_over(both, order, restarts);

            let (mut both, order) = begins();
            owner_cancels(&mut both, order);
            is_over(both, order, restarts);
        }
    }
}

/// One press for all of them: an entry, the target of a position and a buy that was found.
#[test]
fn t_api_033_one_cancel_of_all_ends_orders_of_every_kind_without_a_journal() {
    for restarts in [false, true] {
        let (mut both, target) = Both::with_a_position();
        let entry = both.bench.approved(OTHER);
        both.settles();
        both.fails();
        places_without_a_record(&both, &target, (Side::Buy, 5), "3.00");
        both.settles();
        let found = found_one(&both);
        let all = [target.order_id, entry, found];
        assert_eq!(open(&both).len(), all.len());
        cancels_all(&mut both);
        both.goes_on(12);
        for order in all {
            assert_eq!(both.bench.state(order), Some(OrderState::Cancelled));
        }
        is_over(both, found, restarts);
    }
}

fn code(refused: Result<(), Refusal>) -> ReasonCode {
    match refused.unwrap_err() {
        Refusal::Because(reason) => reason.code,
        other => panic!("{other:?}"),
    }
}

fn modifies(both: &mut Both, order: OrderId, price: &str) -> Result<(), Refusal> {
    let own = owner_command(both.next());
    let terms = (Some(px(price)), None);
    let done = both.bench.answer(|core| core.modify(own, order, terms));
    both.settles();
    done.unwrap()
}

/// One contract under the ask, so it rests.
pub(super) fn ticket() -> Ticket {
    Ticket {
        account: simulated("RUN1"),
        contract: CALL.parse().unwrap(),
        qty: NonZeroU32::new(1).unwrap(),
        price: OrderPrice::Limit(px("3.70")),
        target: None,
    }
}

/// An entry of the owner that works at 3.70, at a venue which changes an order in its place.
fn can_be_changed() -> Order {
    let mut both = Both::new();
    both.bench.core.world.capabilities.replace_mode = ReplaceMode::AtomicAmend;
    // An order of the moment in which the venue came back has to be shown by it first.
    both.goes_on(1);
    let own = owner_command(both.next());
    let place = |core: &ToCore| core.place(own, ticket(), Consent::Quick);
    let placed = both.bench.answer(place).unwrap().unwrap();
    both.goes_on(3);
    let state = both.bench.state(placed.order_id);
    assert_eq!(state, Some(OrderState::Acked));
    (both, placed.order_id)
}

/// No row of 10 §2 has the change of an entry. So the owner hears that it was not done, whatever it
/// does to the risk, and it is not taken back behind an answer that said yes.
#[test]
fn t_api_031_no_entry_is_changed_without_a_journal() {
    let (mut both, entry) = can_be_changed();
    let terms = both.bench.order(entry).unwrap().terms();
    both.fails();
    let sent = both.bench.sent();
    for price in ["3.60", "3.80"] {
        let refused = modifies(&mut both, entry, price);
        assert_eq!(code(refused), ReasonCode::HaltedResumeRequired, "{price}");
    }
    both.goes_on(3);
    assert_eq!(both.bench.sent(), sent);
    assert_eq!(both.bench.order(entry).unwrap().terms(), terms);
    let is_change = |it: &Record| matches!(it.event, Event::OrderReplaceRequested(_));
    assert!(!both.file().iter().any(is_change));
    assert_eq!(both.resumes(), Ok(()));
    both.goes_on(3);
    assert_eq!(modifies(&mut both, entry, "3.60"), Ok(()));
    both.goes_on(3);
    assert_eq!(both.bench.sent().last(), Some(&"replace"));
}

/// "A higher price, and every other new target price, waits for the journal." It counts at once, and
/// a restart before the Resume forgets it, so the answer says "not confirmed" (10 §2).
#[test]
fn t_api_031_a_new_target_of_the_owner_is_not_confirmed_without_a_journal() {
    let limit = |both: &Both| match both.last_sell().terms.price {
        OrderPrice::Limit(limit) => limit.to_string(),
        OrderPrice::Market => panic!("a target has a limit"),
    };
    for price in ["5.20", "4.30"] {
        for restarts in [false, true] {
            let (mut both, target) = a_target();
            let (was, sent) = (limit(&both), both.bench.sent());
            let refused = modifies(&mut both, target, price);
            assert_eq!(code(refused), ReasonCode::HaltedResumeRequired);
            both.goes_on(12);
            assert_eq!(both.bench.state(target), Some(OrderState::Acked));
            assert_eq!(both.bench.sent(), sent, "the old one works on");
            if restarts {
                both = both.restarts();
            } else {
                assert_eq!(both.resumes(), Ok(()));
            }
            both.goes_on(20);
            let expected = if restarts { &*was } else { price };
            assert_eq!(limit(&both).parse(), Ok(px(expected)));
            assert_eq!(open(&both).len(), 1);
        }
    }
}

/// The owner's own limit exit is a sell of what is held, so another price of it goes by the file: a
/// cancel, and then a new order (13 §5c, point 8). An order of the ladder has no price of the owner.
#[test]
fn t_api_031_the_owners_limit_exit_gets_another_price_without_a_journal() {
    let (mut both, target) = Both::with_a_position();
    both.fails();
    both.does(What::LimitExit {
        trade_id: target.trade_id,
        at: LimitAt::Price(px("4.60")),
    });
    both.goes_on(3);
    let first = both.last_sell();
    assert_eq!(first.purpose, OrderPurpose::Exit(OrderMark::OwnerLimitExit));
    assert_eq!(modifies(&mut both, first.order_id, "4.40"), Ok(()));
    both.goes_on(12);
    let state = both.bench.state(first.order_id);
    assert_eq!(state, Some(OrderState::Cancelled));
    let next = both.last_sell();
    assert_ne!(next.order_id, first.order_id);
    assert_eq!(next.terms.price, OrderPrice::Limit(px("4.40")));
    assert_eq!(open(&both), [next.order_id]);
    both.nothing_left_without_a_record();

    let (mut both, exit) = a_ladder_order();
    let refused = modifies(&mut both, exit, "4.40");
    assert_eq!(code(refused), ReasonCode::OrderOfRunningExit);
}

/// No order of the owner opens a position in HALTED, and the check says so too. A working entry gets
/// smaller there as long as the journal can say so (16 §7).
#[test]
fn t_api_030_no_order_of_the_owner_adds_exposure_in_halted() {
    for has_failed in [false, true] {
        let (mut both, entry) = can_be_changed();
        if has_failed {
            both.fails();
        } else {
            both.bench.modes.halt(HaltCause::EngineHeartbeatAge);
        }
        let (sent, own) = (both.bench.sent(), owner_command(both.next()));
        let shown = both.bench.answer(|core| core.check(ticket()));
        let shown = shown.unwrap().unwrap();
        assert!(!shown.can_submit);
        for consent in [Consent::Token(shown.token), Consent::Quick] {
            let place = |core: &ToCore| core.place(own, ticket(), consent);
            let refused = both.bench.answer(place).unwrap().unwrap_err();
            assert_eq!(refused.code, ReasonCode::HaltedResumeRequired);
        }
        let raised = modifies(&mut both, entry, "3.80");
        assert_eq!(code(raised), ReasonCode::HaltedResumeRequired);
        both.goes_on(3);
        assert_eq!(both.bench.sent(), sent);
        if !has_failed {
            assert_eq!(modifies(&mut both, entry, "3.60"), Ok(()));
            both.goes_on(3);
            assert_eq!(both.bench.sent().last(), Some(&"replace"));
        }
    }
}

//! The open positions that a failed update names (25 §5, steps 4 and 5).

use super::*;
use crate::projection::testing;
use crate::projection::testing::trading::{
    allocation, contract, created, holds, planned, position,
};
use intellect_core::contract::{AllocationId, ExposureKey, Holding};
use intellect_core::event::AllocationChanged;
use intellect_core::scope::UnderlyingId;

const POSITIONS: &str = " No stop runs now. Open positions: -3 of 987654 at ibkr (paper); \
                         SPXW:SPX:20261112:5900:C at ibkr (paper): 10 in your trades, 4 in the \
                         broker's last report; STK:SPY at ibkr (paper): 0 in your trades, 100 in \
                         the broker's last report. Watch them in the broker's own app. ";

/// The earlier build traded. Its trade holds 10 contracts, of which the broker knew 4 so far. The
/// broker also holds 100 shares that the trade has given up, and something that no trade owns.
fn traded(test: &str) -> Temp {
    let stock = |of| Holding::DeliveredStock(of);
    let exposure = ExposureKey {
        holding: stock(UnderlyingId::Spy),
        ..allocation().exposure
    };
    let given_up = AllocationChanged {
        allocation: AllocationId {
            exposure,
            ..allocation()
        },
        ..holds(0, None, vec![])
    };
    let events = vec![
        Event::AllocationChanged(holds(10, None, vec![])),
        Event::AllocationChanged(given_up),
        at_the_broker(4),
        Event::BrokerPositionObserved(position(Some(stock(UnderlyingId::Spy)), "756733", 100)),
        Event::BrokerPositionObserved(position(Some(stock(UnderlyingId::Qqq)), "320227571", 0)),
        Event::BrokerPositionObserved(position(None, "987654", -3)),
    ];
    traded_with(test, events)
}

fn at_the_broker(qty: i64) -> Event {
    let option = Holding::Contract(contract());
    Event::BrokerPositionObserved(position(Some(option), "735184421", qty))
}

/// The data of the earlier build with a trade, its order and these events.
fn traded_with(test: &str, events: Vec<Event>) -> Temp {
    let temp = Temp::first_build(test);
    Start::of(EARLIER).run(&temp).unwrap();
    let is_decision = |event: &Event| matches!(event, Event::DecisionRecorded(_));
    let trade = [
        testing::examples().into_iter().find(is_decision).unwrap(),
        Event::TradePlanned(planned()),
        Event::OrderCreated(created()),
    ];
    let writer = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
    for (number, event) in (60_000..).zip(trade.into_iter().chain(events)) {
        let key = IdempotencyKey::from_bytes([9; 32]);
        writer
            .append(record(number, Stream::System, key, event))
            .unwrap();
    }
    writer.shutdown().unwrap();
    temp
}

fn message(temp: &Temp, migrations: &[M], before: Before) -> String {
    let start = Start {
        migrations,
        before,
        ..Start::of(LATER)
    };
    let text = start.open(temp).0.unwrap_err().to_string();
    assert!(!text.contains("DU1234567"), "{text}");
    text
}

#[test]
fn t_fsm_334_the_message_of_a_failed_copy_or_migration_names_each_open_position() {
    let temp = traded("positions-before");
    let mut wrong = MAIN.to_vec();
    wrong.push(M::up("SELECT nothing FROM nowhere"));
    let of_the_copy = message(&temp, &wrong, &full(Step::Copy));
    let of_the_migration = message(&temp, &wrong, &|_| Ok(()));
    for text in [of_the_copy, of_the_migration] {
        assert!(
            text.contains(&format!("nothing was sent.{POSITIONS}Free disk space")),
            "{text}"
        );
    }
}

#[test]
fn t_fsm_337_the_message_of_a_failed_check_names_each_open_position() {
    let temp = traded("positions-after");
    // The copy goes back in the first case. In the second one no migration ran.
    for migrations in [&one_more()[..], &MAIN[..]] {
        let text = message(&temp, migrations, &full(Step::Rebuild));
        assert!(
            text.contains(&format!("nothing was sent.{POSITIONS}Free disk space")),
            "{text}"
        );
    }
}

#[test]
fn t_fsm_360_the_message_of_a_copy_that_is_not_back_names_each_open_position() {
    let temp = traded("positions-not-back");
    let text = message(&temp, &one_more(), &full(Step::EndLog));
    let expected = format!("no storage space.{POSITIONS}That data is in \"");
    assert!(text.contains(&expected), "{text}");
}

/// Nobody can say from here which of two numbers is right, so the owner sees both.
#[test]
fn t_fsm_337_the_message_names_what_the_trades_hold_and_the_broker_when_they_differ() {
    let contract = "SPXW:SPX:20261112:5900:C at ibkr (paper)";
    let both = |held, reported| {
        format!("{contract}: {held} in your trades, {reported} in the broker's last report")
    };
    for (held, reported, expected) in [
        (4, Some(4), format!("4 of {contract}")),
        (4, None, format!("4 of {contract}")),
        (4, Some(10), both(4, 10)),
        (5, Some(-3), both(5, -3)),
        (4, Some(0), both(4, 0)),
        (0, Some(10), both(0, 10)),
    ] {
        let mut events = vec![Event::AllocationChanged(holds(held, None, vec![]))];
        events.extend(reported.map(at_the_broker));
        let test = format!("positions-of-{held}-and-{}", reported.unwrap_or(99));
        let text = message(&traded_with(&test, events), &MAIN, &full(Step::Rebuild));
        let expected = format!(" Open positions: {expected}. Watch them in the broker's own app. ");
        assert!(text.contains(&expected), "{text}");
    }
}

/// Then nobody may read out of the message that nothing is open.
#[test]
fn t_fsm_337_the_message_says_when_the_data_does_not_tell_what_is_open() {
    let temp = traded("positions-not-read");
    temp.edit("ALTER TABLE allocations RENAME COLUMN open_qty TO other");
    let text = message(&temp, &MAIN, &full(Step::Rebuild));
    let expected = " No stop runs now. Your data does not say which positions are open. Look in \
                    the broker's own app. Free disk space";
    assert!(text.contains(expected), "{text}");
}

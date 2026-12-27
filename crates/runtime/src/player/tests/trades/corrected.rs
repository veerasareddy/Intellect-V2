//! What the pages are told of a trade that ended on an earlier day, when its record is corrected.

use super::*;
use crate::engine::tests::{in_the_trades, record_an_account};
use crate::trades::tests::sources;
use intellect_core::event::{ExecutionConfirmed, ExecutionCorrected};
use intellect_core::id::{EventId, IdempotencyKey};
use intellect_core::scope::ExecKey;
use intellect_core::trading_types::ReceiptStatus;
use std::num::NonZeroU32;
use storage::journal::{CHECKPOINT_THRESHOLD, JournalWriter};

/// The records of a day with a trade that has its final receipt, in a new data directory.
fn the_day_before(temp: &Temp) {
    let writer = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
    let written = writer.hand_over(ONE.clone()).unwrap();
    writer.wait_durable(written.end - 1).unwrap();
    writer.shutdown().unwrap();
}

/// The next process, at 10:00 on the day after the trade.
fn next_day(temp: &Temp, seed: u64) -> Engine {
    let ten = TsNs(MIDNIGHT + 34 * 3_600 * SECOND);
    start(temp, seed, Arc::new(VirtualClock::new(ten, MonoNs(5)))).unwrap()
}

/// The same record with another event, as the next one of the journal.
fn happens(engine: &Engine, like: &Record, number: u8, event: Event) {
    let mut record = Record {
        event,
        idempotency_key: IdempotencyKey::from_bytes([number; 32]),
        ..like.clone()
    };
    in_the_trades(engine, move |trades| {
        let from = sources(trades);
        record.ts_ns = from.clock.ts_ns();
        let mut ids = SeededIds::new(100 + u64::from(number));
        record.event_id = EventId::draw(&mut ids, record.ts_ns).unwrap();
        let seq = from.journal.append(record).unwrap();
        from.journal.wait_durable(seq).unwrap();
    });
    send(engine, &call("positions.list", json!({})));
}

/// The one change that was told.
fn change(heard: &Subscription) -> Value {
    let mut message = next(heard);
    assert_eq!(message["kind"], "delta", "{message}");
    is_silent(heard);
    message["data"].take()
}

fn is_silent(heard: &Subscription) {
    assert!(heard.messages.try_recv().is_err());
}

/// An open story shows the trade of any day. The snapshot stays that of today, also for a page that
/// comes after the correction, and a process that began after the trade tells the same.
#[test]
fn a_correction_of_a_trade_of_an_earlier_day_is_told_once() {
    let temp = Temp::new("trades-corrected");
    the_day_before(&temp);
    let is_receipt = |it: &&Record| matches!(it.event, Event::ReceiptIssued(_));
    let last = ONE.iter().rfind(is_receipt).unwrap();
    let Event::ReceiptIssued(receipt) = &last.event else {
        unreachable!("it is a receipt");
    };
    let revised = |correction| {
        let mut receipt = receipt.clone();
        receipt.status = ReceiptStatus::Revised {
            correction: NonZeroU32::new(correction).unwrap(),
            before: Box::new(receipt.figures.clone()),
        };
        receipt.figures.net = usd(i128::from(correction) * 1_000_000);
        Event::ReceiptIssued(receipt)
    };
    let opens = |engine: &Engine| {
        let heard = engine.subscribe(Topic::Trades).unwrap();
        let first = next(&heard);
        assert_eq!(first["kind"], "snapshot");
        assert_eq!(first["data"]["trades"], json!([]));
        heard
    };

    let engine = next_day(&temp, 21);
    let heard = opens(&engine);
    happens(&engine, last, 1, revised(1));
    let told = change(&heard);
    let id = json!({"trade_id": told["trade_id"]});
    assert_eq!(told["receipt"]["status"], "REVISED");
    assert_eq!(told["net"]["amount"], "1.00");
    assert_eq!(told, send(&engine, &call("trades.get", id.clone())));
    let late = opens(&engine);
    // A record of something else is no reason to tell it again.
    record_an_account(&engine, IBKR);
    send(&engine, &call("positions.list", json!({})));
    is_silent(&heard);
    is_silent(&late);
    engine.shutdown().unwrap();
    drop((heard, late));

    let engine = next_day(&temp, 22);
    let heard = opens(&engine);
    happens(&engine, last, 2, revised(2));
    assert_eq!(change(&heard)["net"]["amount"], "2.00");

    // The venue corrects the price of the sell.
    let is_fill = |it: &&Record| matches!(it.event, Event::ExecutionConfirmed(_));
    let sold = ONE.iter().rfind(is_fill).unwrap();
    let Event::ExecutionConfirmed(before) = &sold.event else {
        unreachable!("it is an execution");
    };
    let mut fact = before.fact.clone();
    let BrokerFact::Fill { execution, .. } = &mut fact else {
        panic!("not a fill: {fact:?}");
    };
    let key = &execution.key;
    let two = NonZeroU32::new(2).unwrap();
    execution.key = ExecKey::new(key.account().clone(), key.native_exec_id(), two).unwrap();
    execution.px = "5.80".parse().unwrap();
    let corrected = ExecutionCorrected {
        now: ExecutionConfirmed {
            fact,
            ..before.clone()
        },
        corrects: NonZeroU32::MIN,
    };
    happens(&engine, sold, 3, Event::ExecutionCorrected(corrected));
    let told = change(&heard);
    assert_eq!(told, send(&engine, &call("trades.get", id)));

    // On the first moment of a new day everybody begins anew, and hears of it after that.
    in_the_trades(&engine, |trades| {
        let now = sources(trades).clock.ts_ns();
        let time = Arc::new(VirtualClock::new(
            TsNs(now.0 + 24 * 3_600 * SECOND),
            MonoNs(6),
        ));
        sources(trades).clock = time;
    });
    happens(&engine, last, 4, revised(3));
    assert_eq!(next(&heard)["kind"], "snapshot");
    assert_eq!(change(&heard)["net"]["amount"], "3.00");
    engine.shutdown().unwrap();
}

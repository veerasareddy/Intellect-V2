//! The account comes back from its records: what this build works out of them, against what they
//! say (08 §Trade cycle). That the two are alike is part of every step of a `Desk`.

use super::ledger::{charged, fees, heard_of, key, posted_in};
use super::receipt::{fee_table, table_of};
use super::sell_bound::refused;
use super::settlement::{SPY_CALL, end, intent_in, two_pending};
use super::trade::{Cycle, NOTHING, exposure, fill, holds, in_contract};
use super::*;
use intellect_core::event::LedgerEntryPosted;
use intellect_core::trading_types::{
    Delivery, EntryKind, ExpiryOutcome, ExpiryReport, LedgerLine, Posting,
};

/// What the account that comes back says of one record of the journal.
#[derive(Debug, PartialEq, Eq)]
enum Differs {
    /// The record stands, and something else was worked out, or nothing.
    Otherwise(EventId, Option<Event>),
    /// The one that had to follow this record is missing.
    Missing(EventId, Event),
}

fn differences(restored: &Restored) -> Vec<Differs> {
    let differences = restored.differences().iter().cloned();
    let one = |it: Difference| match (it.recorded, it.worked_out) {
        (Some(_), worked_out) => Differs::Otherwise(it.record, worked_out),
        (None, worked_out) => Differs::Missing(it.record, worked_out.unwrap()),
    };
    differences.map(one).collect()
}

/// The place in the journal of the last record like this.
fn last(cycle: &Cycle, is_it: impl Fn(&Event) -> bool) -> usize {
    let journal = cycle.desk.journal.iter();
    let mut found = journal.enumerate().filter(|(_, it)| is_it(&it.event));
    found.next_back().unwrap().0
}

fn is_entry(event: &Event) -> bool {
    matches!(event, Event::LedgerEntryPosted(_))
}

fn is_of_stock(event: &Event) -> bool {
    let Event::AllocationChanged(changed) = event else {
        return false;
    };
    let holding = &changed.allocation.exposure.holding;
    matches!(holding, Holding::DeliveredStock(_))
}

/// Bought so many calls on SPY at 500, at this price in cents.
fn holds_calls(qty: u32, cents: i64) -> Cycle {
    let mut cycle = Cycle::new();
    cycle.desk.contract = SPY_CALL;
    cycle.enters_with(intent_in(SPY_CALL, qty));
    cycle.does(heard_of(ExecutionReport {
        contract: in_contract(SPY_CALL),
        ..fill(1, "B1", qty.into(), cents, 1)
    }));
    cycle
}

/// So many calls became shares, plus of a long position, and the broker can name the price of SPY.
fn brings_shares(id: &str, qty: i64, settlement: Option<i64>) -> What {
    heard(VenueReport::Expiry(shares_of(id, qty, settlement)))
}

fn shares_of(id: &str, qty: i64, settlement: Option<i64>) -> ExpiryReport {
    let delivery = Delivery {
        cash: usd(i128::from(qty) * -50_000),
        settlement_px: settlement.map(px),
    };
    let outcome = if qty > 0 {
        ExpiryOutcome::Exercised(delivery)
    } else {
        ExpiryOutcome::Assigned(delivery)
    };
    end(SPY_CALL, id, qty, outcome)
}

/// The engine starts again on the journal as the test has changed it. Gives what differs.
fn starts_again(cycle: &mut Cycle) -> Vec<Differs> {
    let restored = cycle.desk.read_back().unwrap();
    let differences = differences(&restored);
    cycle.desk.reads_back = false;
    cycle.desk.resume(restored);
    differences
}

/// An entry with so many times its amounts.
fn times(factor: i128, entry: &LedgerEntryPosted) -> LedgerEntryPosted {
    let more = |money: Money| Money::from_micros(money.micros() * factor, money.currency());
    let line = |line: &LedgerLine| LedgerLine {
        account: line.account.clone(),
        amount: match line.amount {
            Posting::Debit(amount) => Posting::Debit(more(amount)),
            Posting::Credit(amount) => Posting::Credit(more(amount)),
        },
    };
    LedgerEntryPosted {
        lines: entry.lines.iter().map(line).collect(),
        ..entry.clone()
    }
}

/// Another build has booked this entry with another amount, or not at all. The books of the journal
/// stand, so what takes the entry back later mirrors them.
#[test]
fn a_recorded_entry_stands_where_another_one_was_worked_out() {
    let corrected = "FILL B1.2: Cr CASH 4100, Dr POS 4100";
    let mirrored = "REVERSAL B1.1: Dr CASH 8000, Cr POS 8000";
    for (is_there, expected) in [(true, vec![mirrored, corrected]), (false, vec![corrected])] {
        let mut cycle = Cycle::holding(10);
        let at = last(&cycle, is_entry);
        let worked_out = cycle.desk.journal[at].event.clone();
        let Event::LedgerEntryPosted(entry) = &worked_out else {
            panic!("{worked_out:?}");
        };
        let differs = if is_there {
            let id = cycle.desk.journal[at].event_id;
            cycle.desk.journal[at].event = Event::LedgerEntryPosted(times(2, entry));
            Differs::Otherwise(id, Some(worked_out))
        } else {
            cycle.desk.journal.remove(at);
            let executed = last(&cycle, |it| matches!(it, Event::ExecutionConfirmed(_)));
            Differs::Missing(cycle.desk.journal[executed].event_id, worked_out)
        };
        assert_eq!(starts_again(&mut cycle), [differs]);
        cycle.corrects(2, fill(1, "B1", 10, 410, 1));
        assert_eq!(cycle.posts(), expected);
    }
}

/// Another amount in an entry that takes one back says nothing of the entry that is in its place.
#[test]
fn a_recorded_reversal_changes_nothing_of_the_entry_after_it() {
    let mut cycle = Cycle::holding(10);
    cycle.corrects(2, fill(1, "B1", 10, 410, 1));
    let is_reversal = |event: &Event| match event {
        Event::LedgerEntryPosted(entry) => matches!(entry.kind, EntryKind::Reversal(_)),
        _ => false,
    };
    let at = last(&cycle, is_reversal);
    let worked_out = cycle.desk.journal[at].event.clone();
    let Event::LedgerEntryPosted(entry) = &worked_out else {
        panic!("{worked_out:?}");
    };
    cycle.desk.journal[at].event = Event::LedgerEntryPosted(times(2, entry));
    let id = cycle.desk.journal[at].event_id;
    let differs = Differs::Otherwise(id, Some(worked_out));
    assert_eq!(starts_again(&mut cycle), [differs]);
    cycle.corrects(3, fill(1, "B1", 10, 420, 1));
    let expected = [
        "REVERSAL B1.2: Dr CASH 4100, Cr POS 4100",
        "FILL B1.3: Cr CASH 4200, Dr POS 4200",
    ];
    assert_eq!(cycle.posts(), expected);
}

/// The owner's deposit is in no trade, wherever it stands.
#[test]
fn a_deposit_is_of_no_trade() {
    let cycle = Cycle::closed(10);
    let entry = &cycle.desk.journal[last(&cycle, is_entry)].event;
    let Event::LedgerEntryPosted(entry) = entry else {
        panic!("{entry:?}");
    };
    let deposit = LedgerEntryPosted {
        trade_id: None,
        kind: EntryKind::Deposit,
        ..entry.clone()
    };
    for at in 0..=cycle.desk.journal.len() {
        let mut desk = cycle.desk.copy();
        let some = Record {
            event: Event::LedgerEntryPosted(deposit.clone()),
            ..desk.journal[0].clone()
        };
        desk.journal.insert(at, some);
        desk.read_back_alike();
    }
}

/// This build books nothing of an execution whose price is below zero. The one that wrote the entry
/// did, and that stands.
#[test]
fn a_recorded_entry_stands_where_none_was_worked_out() {
    let mut cycle = Cycle::holding(10);
    let entry = cycle.desk.journal[last(&cycle, is_entry)].event.clone();
    let Event::LedgerEntryPosted(entry) = entry else {
        panic!("{entry:?}");
    };
    cycle.fills(1, "B2", 1, -1, 2);
    let executed = last(&cycle, |it| matches!(it, Event::ExecutionConfirmed(_)));
    let mut added = cycle.desk.journal[executed].clone();
    added.event_id = EventId::draw(&mut SeededIds::new(9), TsNs(START)).unwrap();
    added.causation_id = Some(cycle.desk.journal[executed].event_id.into());
    added.event = Event::LedgerEntryPosted(LedgerEntryPosted {
        kind: EntryKind::Fill(key("B2", 1)),
        ..entry
    });
    let id = added.event_id;
    cycle.desk.journal.insert(executed + 1, added);
    let differs = Differs::Otherwise(id, None);
    assert_eq!(starts_again(&mut cycle), [differs]);
    cycle.corrects(2, fill(1, "B2", 1, 300, 2));
    let expected = [
        "REVERSAL B2.1: Dr CASH 4000, Cr POS 4000",
        "FILL B2.2: Cr CASH 300, Dr POS 300",
    ];
    assert_eq!(cycle.posts(), expected);
}

/// The next report of the fees posts what is missing to it from the recorded ones.
#[test]
fn a_recorded_fee_stands() {
    // First 1.00 and 0.50, and then 3.00 and 1.50.
    for (recorded, posts) in [
        (
            Some(2),
            "Dr FEES:COMMISSION 1, Dr FEES:EXCHANGE 0.5, Cr CASH 1.5",
        ),
        (
            Some(4),
            "Cr FEES:COMMISSION 1, Cr FEES:EXCHANGE 0.5, Dr CASH 1.5",
        ),
        (
            None,
            "Dr FEES:COMMISSION 3, Dr FEES:EXCHANGE 1.5, Cr CASH 4.5",
        ),
    ] {
        let mut cycle = Cycle::holding(10);
        cycle.does(charged(fees("B1", 1, 100, Some(50))));
        let at = last(&cycle, is_entry);
        let worked_out = cycle.desk.journal[at].event.clone();
        let Event::LedgerEntryPosted(entry) = &worked_out else {
            panic!("{worked_out:?}");
        };
        let differs = if let Some(factor) = recorded {
            let id = cycle.desk.journal[at].event_id;
            cycle.desk.journal[at].event = Event::LedgerEntryPosted(times(factor, entry));
            Differs::Otherwise(id, Some(worked_out))
        } else {
            cycle.desk.journal.remove(at);
            Differs::Missing(cycle.desk.journal[at - 1].event_id, worked_out)
        };
        assert_eq!(starts_again(&mut cycle), [differs]);
        cycle.does(charged(fees("B1", 2, 300, Some(150))));
        assert_eq!(cycle.posts(), [format!("FEE_CORRECTION B1.2: {posts}")]);
    }
}

/// Of all that follows from a fact any one record can be missing. That is one difference, and the
/// others are still compared with what they are about.
#[test]
fn a_missing_record_is_one_difference() {
    // The correction takes back the entry of the sell too, and posts it anew.
    let mut corrected = Cycle::sold(10);
    corrected.corrects(2, fill(1, "B1", 10, 410, 1));
    // The trades of two and of three contracts share one outcome, with its shares.
    let mut shared = two_pending(SPY_CALL);
    shared.does(brings_shares("X1", 5, Some(50_300)));
    // One trade ends with two outcomes.
    let mut in_parts = holds_calls(2, 200);
    in_parts.desk.now = CLOSE;
    in_parts.does(brings_shares("X1", 1, Some(50_300)));
    in_parts.does(brings_shares("X2", 1, Some(50_300)));
    // The shares of a trade cost something else.
    let mut repriced = holds_calls(1, 200);
    repriced.desk.now = CLOSE;
    repriced.does(brings_shares("X1", 1, Some(50_300)));
    repriced.does(heard(VenueReport::Expiry(ExpiryReport {
        key: key("X1", 2),
        ..shares_of("X1", 1, Some(50_400))
    })));

    let is_fact = |event: &Event| {
        matches!(
            event,
            Event::ExecutionConfirmed(_) | Event::ExecutionCorrected(_)
        )
    };
    let all = [
        (corrected, 5, true),
        (shared, 5, false),
        (in_parts, 6, false),
        (repriced, 4, true),
    ];
    for (cycle, follows, has_shares) in all {
        let mut missing = 0;
        for at in last(&cycle, is_fact)..cycle.desk.journal.len() {
            let mut desk = cycle.desk.copy();
            let gone = desk.journal.remove(at);
            let is_changed = matches!(gone.event, Event::AllocationChanged(_));
            if !is_entry(&gone.event) && !is_changed {
                continue;
            }
            let restored = desk.read_back().unwrap();
            let [Differs::Missing(after, worked_out)] = &differences(&restored)[..] else {
                panic!("{gone:?}: {:?}", restored.differences());
            };
            assert_eq!(gone.causation_id, Some((*after).into()));
            // Which trade had the first shares was in that record alone.
            if has_shares || !is_of_stock(&gone.event) {
                assert_eq!(*worked_out, gone.event);
            }
            let held = |account: &Account| {
                let changed = |record: &Record| match &record.event {
                    Event::AllocationChanged(it) => {
                        account.trades.ledger.held(&it.allocation.exposure)
                    }
                    _ => None,
                };
                let held = cycle.desk.journal.iter().filter_map(changed);
                held.collect::<Vec<_>>()
            };
            assert_eq!(held(&restored.account), held(&cycle.desk.account));
            missing += 1;
        }
        assert_eq!(missing, follows);
    }
}

/// The quantities are those of the executions on both ways, whatever the record of the allocation
/// says. Nothing more is bought in that contract (10 §4), and what is held can be sold.
#[test]
fn a_recorded_quantity_does_not_stand() {
    let mut cycle = Cycle::holding(10);
    let at = last(&cycle, |it| matches!(it, Event::AllocationChanged(_)));
    let worked_out = cycle.desk.journal[at].event.clone();
    let Event::AllocationChanged(changed) = &mut cycle.desk.journal[at].event else {
        panic!("{worked_out:?}");
    };
    changed.open_qty = Qty::new(9);
    let exposure = changed.allocation.exposure.clone();
    let id = cycle.desk.journal[at].event_id;
    let differs = Differs::Otherwise(id, Some(worked_out));
    assert_eq!(starts_again(&mut cycle), [differs]);
    let ledger = &cycle.desk.account.trades.ledger;
    assert_eq!(ledger.held(&exposure), Some(10));
    let step = cycle.desk.step(entry(intent(10)));
    assert_eq!(refused(&step).code, ReasonCode::ExposureReconciling);
    let step = cycle.desk.step(entry(intent_in(SPY_CALL, 10)));
    assert_eq!(step.refused, None);
    assert_eq!(cycle.exits(10), ["T1 EXITING"]);
}

/// The average of an order, the figures of a receipt and what the trades hold against the broker's
/// word are worked out again too.
#[test]
fn every_number_that_was_worked_out_is_compared() {
    // Each changes one number of a record that has it.
    let changes: [fn(&mut Event); 4] = [
        |event| {
            if let Event::ExecutionConfirmed(ExecutionConfirmed {
                fact: BrokerFact::Fill { order, .. },
                ..
            }) = event
            {
                order.avg_px = Some(px(401));
            }
        },
        |event| {
            if let Event::ReceiptIssued(issued) = event {
                issued.figures.net = usd(1);
            }
        },
        |event| {
            if let Event::ReconcileMismatch(differs) = event {
                differs.ledger_qty = Qty::new(7);
            }
        },
        |event| {
            if let Event::ReconcileMismatch(differs) = event {
                differs.allocated_qty = Qty::new(7);
            }
        },
    ];
    let mut tried = 0;
    for (is_late, change) in [false, true].into_iter().flat_map(|is_late| {
        let changes = changes.into_iter();
        changes.map(move |change| (is_late, change))
    }) {
        let mut cycle = Cycle::flat(10);
        if is_late {
            // The receipt is void after it, and the broker holds too little.
            let said = cycle.fills(1, "B2", 2, 400, 3);
            assert!(said.contains(&"broker says 0, ledger 2".to_owned()));
        }
        let mut journal = cycle.desk.journal.iter_mut().rev();
        let changed = journal.find_map(|record| {
            let was = record.event.clone();
            change(&mut record.event);
            (record.event != was).then_some((record.event_id, was))
        });
        let Some((id, worked_out)) = changed else {
            continue;
        };
        let differs = Differs::Otherwise(id, Some(worked_out));
        assert_eq!(starts_again(&mut cycle), [differs]);
        tried += 1;
    }
    // Only after the late fill do the two differ.
    assert_eq!(tried, 6);
}

/// No build writes a fact that it has already.
#[test]
fn a_fact_that_stands_twice_in_the_journal_counts_once() {
    let mut cycle = Cycle::holding(10);
    cycle.pays("B1", 100);
    let of_nobody = ExecutionReport {
        ids: ReportedIds::default(),
        ..fill(1, "X1", 1, 400, 2)
    };
    cycle.does(heard_of(of_nobody));
    let of_another = ExpiryReport {
        contract: ReportedContract {
            native: "1".to_owned(),
            holding: None,
        },
        ..end(CONTRACT, "X2", 1, ExpiryOutcome::Worthless)
    };
    cycle.does(heard(VenueReport::Expiry(of_another)));
    let is_fact = |record: &&Record| {
        matches!(
            record.event,
            Event::ExecutionConfirmed(_) | Event::CommissionReported(_)
        )
    };
    let facts: Vec<_> = cycle.desk.journal.iter().filter(is_fact).cloned().collect();
    // The fees come second. What no trade owns can be in any contract.
    let is_known = [true, true, false, false];
    assert_eq!(facts.len(), is_known.len());
    for (fact, is_known) in facts.into_iter().zip(is_known) {
        let mut desk = cycle.desk.copy();
        desk.journal.push(fact.clone());
        let restored = desk.read_back().unwrap();
        let differs = Differs::Otherwise(fact.event_id, None);
        assert_eq!(differences(&restored), [differs]);
        let trades = |account: &Account| account.trades.by_the_records();
        assert_eq!(trades(&restored.account), trades(&desk.account));
        let other = ExposureKey {
            holding: Holding::Contract(SPY_CALL.parse().unwrap()),
            ..exposure()
        };
        assert!(restored.account.set_apart(&exposure()).is_some());
        assert_eq!(restored.account.set_apart(&other).is_none(), is_known);
    }
}

/// The estimate is read from its record, because nobody knows the fee table of then. The second one
/// has nothing to add, but it is in the books. The report of the venue puts that right.
#[test]
fn an_estimate_that_the_journal_has_twice_is_in_the_books_twice() {
    let mut cycle = Cycle::flat(10);
    cycle.desk.fees = Some(fee_table());
    cycle.pays("B1", 100);
    cycle.waits(30 * 60);
    let at = last(&cycle, is_entry);
    let again = cycle.desk.journal[at].clone();
    let id = again.event_id;
    cycle.desk.journal.insert(at + 1, again);
    let differs = starts_again(&mut cycle);
    // The receipt after it is of the first one alone.
    let [
        Differs::Otherwise(record, Some(Event::LedgerEntryPosted(entry))),
        Differs::Otherwise(_, Some(Event::ReceiptIssued(_))),
    ] = &differs[..]
    else {
        panic!("{differs:?}");
    };
    assert_eq!(*record, id);
    let expected = "FEE_ESTIMATE S1.1: Dr FEES:COMMISSION 0, Dr FEES:EXCHANGE 0, Dr CASH 0";
    assert_eq!(posted_in(CONTRACT, entry), expected);
    cycle.does(charged(fees("S1", 1, 650, Some(300))));
    let expected = "FEE_CORRECTION S1.1: Cr FEES:COMMISSION 6.5, Cr FEES:EXCHANGE 3, Dr CASH 9.5";
    assert_eq!(cycle.posts(), [expected]);
}

/// A journal in which the record that this one rests on is missing tells no account.
#[test]
fn a_record_without_the_one_that_it_rests_on_is_named() {
    let of_the_trade: [fn(&Event) -> bool; 4] = [
        |event| matches!(event, Event::TradeStateChanged(_)),
        |event| matches!(event, Event::ExecutionConfirmed(_)),
        |event| matches!(event, Event::ReceiptIssued(_)),
        |event| matches!(event, Event::TradePlanned(it) if it.continuation_of.is_some()),
    ];
    let mut cycle = Cycle::closed(10);
    cycle.fills(1, "B2", 1, 400, 9);
    let whole = cycle.desk.journal.clone();
    for is_it in of_the_trade {
        let has_order = |event: &Event| matches!(event, Event::OrderCreated(_));
        let rest = |event: &Event| has_order(event) || is_it(event);
        let records = whole.iter().filter(|it| rest(&it.event)).cloned();
        cycle.desk.journal = records.collect();
        let first = cycle.desk.journal.iter().find(|it| is_it(&it.event));
        let expected = RestoreError::NoSuchTrade(first.unwrap().event_id);
        assert_eq!(cycle.desk.read_back().unwrap_err(), expected);
    }

    cycle.desk.journal = whole;
    let is_entry_order = |event: &Event| match event {
        Event::OrderCreated(created) => created.terms.side == Side::Buy,
        _ => false,
    };
    let at = last(&cycle, is_entry_order);
    let Event::OrderCreated(created) = &mut cycle.desk.journal[at].event else {
        panic!("{at}");
    };
    created.contract.series_version = NonZeroU32::new(2).unwrap();
    let expected = RestoreError::NoSeries(cycle.desk.journal[at].event_id);
    assert_eq!(cycle.desk.read_back().unwrap_err(), expected);
}

/// What the broker has said about the positions is in no record. So a trade that only waited for
/// its fees asks again, and it does not end before the answer.
#[test]
fn after_a_restart_no_trade_ends_before_the_broker_has_answered_again() {
    let mut cycle = Cycle::flat(10);
    cycle.pays("B1", 100);
    let step = cycle.desk.restart();
    assert_eq!(cycle.reads(&step), ["asks"]);
    assert_eq!(cycle.pays("S1", 100), NOTHING);
    let end = ["R1.1 T1 FINAL 200 - 2 = 198", "T1 CLOSED_FINAL"];
    assert_eq!(cycle.does(holds(0)), end);

    // The same before it was flat.
    let mut cycle = Cycle::sold(10);
    let step = cycle.desk.restart();
    assert_eq!(cycle.reads(&step), ["asks"]);
    assert_eq!(cycle.does(What::Tick), NOTHING);
    assert_eq!(cycle.does(holds(0))[0], "T1 FLAT_PENDING_FINAL");
}

/// The wait for the fees runs from the record that says that the trade was flat, so a restart does
/// not begin it anew.
#[test]
fn a_restart_does_not_put_off_the_estimate() {
    let mut cycle = Cycle::flat(10);
    cycle.desk.fees = Some(fee_table());
    assert_eq!(cycle.waits(30 * 60 - 1), NOTHING);
    cycle.desk.restart();
    assert_eq!(cycle.does(holds(0)), NOTHING);
    assert_eq!(cycle.waits(1)[1], "T1 CLOSED_FINAL");
}

/// An estimate of nothing has a record, because no other one says that it was made. The fee is
/// known after it, and it is an estimate.
#[test]
fn an_estimate_of_nothing_comes_back() {
    let mut cycle = Cycle::flat(10);
    cycle.desk.fees = Some(table_of(0, 0));
    let end = ["R1.1 T1 FINAL 200 - 0 = 200", "T1 CLOSED_FINAL"];
    assert_eq!(cycle.waits(30 * 60), end);
    let posts = [
        "FEE_ESTIMATE B1.1: Dr FEES:COMMISSION 0, Dr FEES:EXCHANGE 0, Dr CASH 0",
        "FEE_ESTIMATE S1.1: Dr FEES:COMMISSION 0, Dr FEES:EXCHANGE 0, Dr CASH 0",
    ];
    assert_eq!(cycle.posts(), posts);
    assert_eq!(cycle.issued[1].figures.fees_estimated, usd(0));
    cycle.desk.restart();
    // The report that says the same changes nothing in the books or on the receipt.
    for id in ["B1", "S1"] {
        assert_eq!(cycle.does(charged(fees(id, 1, 0, Some(0)))), NOTHING);
        assert_eq!(cycle.posts(), NOTHING);
    }
    let posts = ["FEE_CORRECTION S1.2: Dr FEES:COMMISSION 1, Cr CASH 1"];
    let revised = cycle.does(charged(fees("S1", 2, 100, Some(0))));
    assert_eq!(revised, ["R1.2 T1 REVISED 200 - 1 = 199, was 200"]);
    assert_eq!(cycle.posts(), posts);
}

/// 09 §5a: shares at the official close, which is another one today. The lot of the shares says at
/// which they came, also when what was bought had no price and the end has no entry.
#[test]
fn an_end_comes_back_at_the_close_of_then() {
    for (cents, close_first) in [(200, false), (200, true), (-1, false), (-1, true)] {
        let mut cycle = holds_calls(2, cents);
        cycle.desk.now = CLOSE;
        cycle.desk.official_close = Some(px(50_300));
        // The broker names the price in one report, and none in the other one.
        let mut reports = [("X1", Some(50_200)), ("X2", None)];
        let shares = "Cr CASH 50000, Cr POS 200, Dr POS:STK:SPY";
        let mut expected = [
            format!("SETTLEMENT X1.1: {shares} 50200"),
            format!("SETTLEMENT X2.1: {shares} 50300, Cr PNL:REALIZED 100"),
        ];
        if close_first {
            reports.reverse();
            expected.reverse();
        }
        for (id, settlement) in reports {
            cycle.does(brings_shares(id, 1, settlement));
        }
        let expected = if cents > 0 { &expected[..] } else { &[] };
        assert_eq!(cycle.posts(), expected);

        // Another close today, or none.
        for today in [Some(px(50_400)), None] {
            cycle.desk.official_close = today;
            cycle.desk.restart();
        }
    }
}

/// What was bought had no price, so its end at the official close has no entry. At the restart that
/// close is not known yet, or another one is. The account goes on like one that never stopped: the
/// end is booked once, and with the price of what was bought at the close of then. A report that
/// says the same again brings no new record of the shares.
#[test]
fn an_end_without_an_entry_is_not_booked_again_after_a_restart() {
    for (today, comes_again) in [
        (None, false),
        (Some(50_400), false),
        (None, true),
        (Some(50_400), true),
    ] {
        let ends = |restarts: bool| {
            let mut cycle = holds_calls(1, -1);
            cycle.desk.reads_back = false;
            cycle.desk.now = CLOSE;
            cycle.desk.official_close = Some(px(50_300));
            cycle.does(brings_shares("X1", 1, None));
            if comes_again {
                cycle.does(heard(VenueReport::Expiry(ExpiryReport {
                    key: key("X1", 2),
                    ..shares_of("X1", 1, None)
                })));
            }
            assert_eq!(cycle.posts(), NOTHING);
            cycle.desk.official_close = today.map(px);
            if restarts {
                cycle.desk.restart();
            }
            cycle.desk.official_close = Some(px(50_400));
            cycle.does(What::Tick);
            cycle.corrects(
                2,
                ExecutionReport {
                    contract: in_contract(SPY_CALL),
                    ..fill(1, "B1", 1, 200, 1)
                },
            );
            let journal = cycle.desk.journal.iter();
            assert_eq!(journal.filter(|it| is_of_stock(&it.event)).count(), 1);
            cycle.posts()
        };
        let live = ends(false);
        let end = "Cr CASH 50000, Cr POS 200, Dr POS:STK:SPY 50300, Cr PNL:REALIZED 100";
        assert!(live.iter().any(|it| it.ends_with(end)), "{live:?}");
        assert_eq!(ends(true), live, "{today:?}, {comes_again}");
    }
}

/// One trade has bought the contract and another one has sold it. The end of the first had to wait
/// for the official close. It is known at the restart, but the journal has that end as open.
#[test]
fn an_end_that_waited_is_not_booked_before_the_restart_is_over() {
    let mut cycle = holds_calls(2, 200);
    cycle.enters_with(intent_in(SPY_CALL, 1));
    cycle.exits(1);
    cycle.does(heard_of(ExecutionReport {
        contract: in_contract(SPY_CALL),
        ..fill(3, "S1", -1, 200, 1)
    }));
    cycle.desk.now = CLOSE;
    cycle.does(brings_shares("X1", 2, None));
    cycle.does(brings_shares("X2", -1, Some(50_200)));
    let of_the_sold = "SETTLEMENT X2.1: Dr CASH 50000, Dr POS 200, Cr POS:STK:SPY 50200";
    assert_eq!(cycle.posts(), [of_the_sold]);
    cycle.desk.official_close = Some(px(50_300));
    let step = cycle.desk.restart();
    cycle.reads(&step);
    let of_the_bought = "SETTLEMENT X1.1: Cr CASH 100000, Cr POS 400, Dr POS:STK:SPY 100600";
    let gain = "Cr PNL:REALIZED 200";
    assert_eq!(cycle.posts(), [format!("{of_the_bought}, {gain}")]);
}

/// The official close comes for both contracts in one step.
#[test]
fn the_ends_of_two_contracts_in_one_step_come_back() {
    const ANOTHER: &str = "SPY:SPY:20261112:495:C";
    let mut cycle = holds_calls(1, 200);
    cycle.enters_with(intent_in(ANOTHER, 1));
    cycle.does(heard_of(ExecutionReport {
        contract: in_contract(ANOTHER),
        ..fill(2, "B2", 1, 700, 1)
    }));
    cycle.desk.now = CLOSE;
    cycle.does(brings_shares("X1", 1, None));
    let delivery = Delivery {
        cash: usd(-49_500),
        settlement_px: None,
    };
    let outcome = ExpiryOutcome::Exercised(delivery);
    let report = end(ANOTHER, "X2", 1, outcome);
    cycle.does(heard(VenueReport::Expiry(report)));
    cycle.desk.official_close = Some(px(50_300));
    let step = cycle.desk.step(What::Tick);
    let entries = step.records.iter().filter(|it| is_entry(&it.event));
    assert_eq!(entries.count(), 2);
}

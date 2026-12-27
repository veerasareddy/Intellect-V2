//! The trades here are written by hand, because the day has no strategy.

use super::*;
use crate::market_loop::Run;
use crate::market_loop::tests::{Driven, FIRST, at, day, logged};
use intellect_core::contract::{AllocationId, ExposureKey, Holding};
use intellect_core::enums::{Book, Side, Structure};
use intellect_core::event::{
    AllocationChanged, BrokerFact, Event, ExecutionConfirmed, LinkedId, Record, Stream,
    TradePlanned, TradeStateChanged,
};
use intellect_core::id::{EventId, IdempotencyKey, SeededIds};
use intellect_core::num::{Px, Qty};
use intellect_core::scope::{AccountRef, ExecKey, UnderlyingId};
use intellect_core::time::MonoNs;
use intellect_core::trading_types::{
    ExecutionReport, Lot, Management, ReportedContract, ReportedIds, TradeSource, TradeState,
};
use std::num::NonZeroU32;
use storage::journal::JournalError;
use storage::sql_for_tests::hold;

/// What the computer says when the day begins.
const NOW: i64 = 1_767_225_600_000_000_000;

const CALL: &str = "SPXW:SPX:20270310:5990:C";
const PUT: &str = "SPXW:SPX:20270310:5990:P";

/// Every five seconds SPX and two options have a price.
fn quiet() -> &'static str {
    let minutes = (9 * 60 + 30..=16 * 60 + 1).map(|minute| {
        let (hour, minute, more) = (minute / 60, minute % 60, minute % 7);
        let seconds = (0..60).step_by(5).map(|second| {
            format!(
                "{second:02} SPX 599{more}\n{second:02} 5990C 4.{more}0x1 4.{more}5x1\n\
                 {second:02} 5990P 3.{more}0x1 3.{more}5x1"
            )
        });
        let seconds: Vec<_> = seconds.collect();
        format!("@{hour:02}:{minute:02}\n{}", seconds.join("\n"))
    });
    let minutes: Vec<_> = minutes.collect();
    day(&format!("{FIRST}\n{}", minutes.join("\n")))
}

fn played(test: &str) -> Driven {
    Driven::new(test, quiet(), NOW)
}

fn to(driven: &mut Driven, time: TsNs) {
    driven.play_to((time.0 - at(9, 29, 0).0) / 1_000_000_000);
    settle(driven.run());
}

/// All that was handed to the journal is in the tables.
fn settle(run: &Run) {
    let next = run.records.journal.hand_over(Vec::new()).unwrap().start;
    run.records.journal.wait_durable(next - 1).unwrap();
}

fn trade_of(number: u8) -> TradeId {
    let mut bytes = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000_u128.to_be_bytes();
    bytes[15] = number;
    TradeId::from_bytes(bytes).unwrap()
}

/// A trade of one contract that was bought and sold at these times, and is final.
fn trades(run: &Run, number: u8, contract: &str, fills: [TsNs; 2]) {
    let trade_id = trade_of(number);
    let account: AccountRef = "sim:paper:RUN1".parse().unwrap();
    let exposure = ExposureKey {
        account: account.clone(),
        holding: Holding::Contract(contract.parse().unwrap()),
    };
    let planned = TradePlanned {
        trade_id,
        account: account.clone(),
        book: Book::Dry,
        continuation_of: None,
        source: TradeSource::External,
        management: Management::Unresolved,
        instrument: UnderlyingId::Spx,
        structure: Structure::Single,
        config_version: 1,
        vix_at_entry: None,
    };
    let key = |side: Side| {
        let native = format!("{number}{side:?}");
        ExecKey::new(account.clone(), &native, NonZeroU32::MIN).unwrap()
    };
    let price = Px::from_micros(4_000_000);
    let holds = AllocationChanged {
        allocation: AllocationId {
            exposure: exposure.clone(),
            trade_id,
        },
        management: Management::Unresolved,
        open_qty: Qty::new(0),
        avg_cost: None,
        lots: vec![Lot {
            opened_by: key(Side::Buy),
            qty_open: Qty::new(1),
            qty_remaining: Qty::new(0),
            cost: Some(price),
            opened_ts: fills[0],
        }],
        execution: None,
    };
    let [bought, sold] = [(Side::Buy, fills[0]), (Side::Sell, fills[1])].map(|(side, at)| {
        Event::ExecutionConfirmed(ExecutionConfirmed {
            fact: BrokerFact::Unmatched(ExecutionReport {
                key: key(side),
                ids: ReportedIds::default(),
                contract: ReportedContract {
                    native: contract.to_owned(),
                    holding: Some(exposure.holding.clone()),
                },
                side,
                qty: Qty::new(1),
                px: price,
                venue_ts: Some(at),
            }),
            trade_id: Some(trade_id),
        })
    });
    let is_final = TradeStateChanged {
        trade_id,
        state: TradeState::ClosedFinal,
    };
    let events = [
        (fills[0], Event::TradePlanned(planned)),
        (fills[0], bought),
        (fills[1], sold),
        (fills[1], Event::AllocationChanged(holds)),
        (fills[1], Event::TradeStateChanged(is_final)),
    ];
    let mut ids = SeededIds::new(1_000 + u64::from(number));
    for (ts_ns, event) in events {
        let event_id = EventId::draw(&mut ids, ts_ns).unwrap();
        let record = Record {
            event_id,
            stream: Stream::Account(account.clone()),
            ts_ns,
            mono_ns: MonoNs(0),
            causation_id: None,
            correlation_id: Some(trade_id.into()),
            idempotency_key: IdempotencyKey::of(event_id.as_bytes()),
            event,
        };
        run.records.journal.append(record).unwrap();
    }
    settle(run);
}

/// The windows in the journal, each with its record.
fn windows(run: &Run) -> Vec<(Record, TradeWindowCaptured)> {
    settle(run);
    let dir = DataDir::open(Some(run._folder.path())).unwrap();
    let records = Reader::open(&dir).unwrap().records_after(0).unwrap();
    let windows = records.into_iter().filter_map(|(_, record)| {
        let Event::TradeWindowCaptured(window) = &record.event else {
            return None;
        };
        let window = window.clone();
        Some((record, window))
    });
    windows.collect()
}

/// An earlier process ended here: the next one knows only what is in the tables.
fn starts_again(driven: &mut Driven) {
    let run = driven.market.run.as_mut().unwrap();
    settle(run);
    run.captures = Captures::of(run._folder.path());
}

const EARLY: [(i64, i64, i64); 2] = [(9, 45, 30), (9, 52, 10)];

fn early() -> [TsNs; 2] {
    EARLY.map(|(hour, minute, second)| at(hour, minute, second))
}

/// The bar of SPX that holds the last fill begins at 9:45, so the eighth after it ends at 12:00.
#[test]
fn t_study_002_the_window_of_each_trade_is_kept_when_its_later_bars_are_there() {
    let mut driven = played("two-windows");
    to(&mut driven, at(9, 53, 0));
    trades(driven.run(), 2, PUT, early());
    trades(driven.run(), 1, CALL, early());
    to(&mut driven, at(11, 59, 59));
    assert_eq!(windows(driven.run()), []);
    to(&mut driven, at(12, 30, 0));

    let kept = windows(driven.run());
    let of = |it: &(Record, TradeWindowCaptured)| (it.0.ts_ns, it.1.trade_id);
    let noon = at(12, 0, 0);
    assert_eq!(
        kept.iter().map(of).collect::<Vec<_>>(),
        [(noon, trade_of(1)), (noon, trade_of(2))]
    );
    for ((record, window), contract) in kept.iter().zip([CALL, PUT]) {
        assert_eq!(record.stream, Stream::Market);
        assert_eq!(record.correlation_id, Some(LinkedId::from(window.trade_id)));
        // The raw bars of the market as they are, with 8 and 20 after those of the last fill.
        let bars = driven.market.window(&contract.parse().unwrap(), early());
        let bars = bars.unwrap();
        assert_eq!(window.instrument_bars, StudyBars::of(&bars.instrument));
        assert_eq!(window.option_bars, StudyBars::of(&bars.option));
        let begins = |bars: &[intellect_core::market_types::Bar], count: usize| {
            bars[bars.len() - 1 - count].ts
        };
        assert_eq!(begins(&bars.instrument, 8), at(9, 45, 0));
        assert_eq!(begins(&bars.option, 20), at(9, 52, 0));
    }
}

/// 10 §3c: when the session is over, what is there is kept.
#[test]
fn at_the_end_of_the_session_a_window_is_kept_with_what_is_there() {
    let mut driven = played("late-window");
    to(&mut driven, at(15, 41, 0));
    let fills = [at(15, 35, 30), at(15, 40, 10)];
    trades(driven.run(), 1, CALL, fills);
    // No price of it ever came, so its beginning is nowhere.
    trades(driven.run(), 2, "SPXW:SPX:20270310:7000:C", fills);
    to(&mut driven, at(15, 59, 59));
    assert_eq!(windows(driven.run()), []);

    let lines = logged(|| {
        to(&mut driven, at(16, 0, 0));
        to(&mut driven, at(16, 0, 30));
    });
    let id = canonical_text(trade_of(2).as_bytes());
    let lost: Vec<_> = lines.iter().filter(|line| line.contains(&id)).collect();
    assert!(
        matches!(lost[..], [line] if line.starts_with("WARN")),
        "{lines:?}"
    );
    let kept = windows(driven.run());
    let [(record, window)] = &kept[..] else {
        panic!("not one: {kept:?}");
    };
    assert_eq!((record.ts_ns, window.trade_id), (at(16, 0, 0), trade_of(1)));
    let last = |bars: &StudyBars| bars.bars().last().unwrap().ts;
    assert_eq!(last(&window.instrument_bars), at(15, 45, 0));
    assert_eq!(last(&window.option_bars), at(15, 58, 0));

    // The venue can give its last fill a time just behind the close, and that session is over too.
    trades(driven.run(), 3, CALL, [at(15, 35, 30), at(16, 0, 1)]);
    to(&mut driven, at(16, 0, 31));
    let kept = windows(driven.run());
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[1].1.trade_id, trade_of(3));
}

/// The process ends between the final receipt and the window. A start makes up for it, and no later
/// start writes a second one.
#[test]
fn a_start_makes_up_for_a_window_once() {
    let mut driven = played("window-again");
    to(&mut driven, at(12, 10, 0));
    // As if the earlier process had not come to it.
    trades(driven.run(), 1, CALL, early());
    starts_again(&mut driven);
    assert_eq!(windows(driven.run()), []);
    to(&mut driven, at(12, 10, 1));
    let kept = windows(driven.run());
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].0.ts_ns, at(12, 10, 1));

    for second in [5, 10] {
        starts_again(&mut driven);
        to(&mut driven, at(12, 10, second));
        assert_eq!(windows(driven.run()), kept);
    }
}

/// The journal is brought back with nothing in the place of what the failed commit has lost.
fn comes_back(run: &Run) {
    let (done, told) = std::sync::mpsc::channel();
    let journal = &run.records.journal;
    journal
        .replay(Vec::new(), move |it| drop(done.send(it)))
        .unwrap();
    told.recv().unwrap();
}

/// The commit with the window fails, and nobody but this thread knows of the window (10 §2). It is
/// made again after the Resume, once. A window that a slow commit has stored is not.
#[test]
fn a_window_that_a_failed_commit_loses_is_made_again_after_the_resume() {
    for fails in [true, false] {
        let mut driven = played(&format!("window-lost-{fails}"));
        to(&mut driven, at(12, 10, 0));
        trades(driven.run(), 1, CALL, early());
        let run = driven.market.run.as_mut().unwrap();
        let held = hold(&DataDir::open(Some(run._folder.path())).unwrap()).unwrap();
        run.capture();
        let last = run.records.journal.hand_over(Vec::new()).unwrap().start - 1;
        if fails {
            // SQLite gives up after 5 s.
            assert!(run.records.journal.wait_durable(last).is_err());
            driven.play_to((at(12, 10, 1).0 - at(9, 29, 0).0) / 1_000_000_000);
            drop(held);
        } else {
            drop(held);
            run.records.journal.wait_durable(last).unwrap();
        }
        comes_back(driven.run());
        assert_eq!(windows(driven.run()).len(), usize::from(!fails));
        for second in [2, 3, 4] {
            to(&mut driven, at(12, 10, second));
            assert_eq!(windows(driven.run()).len(), 1, "{fails} {second}");
        }
    }
}

/// The journal comes back between the look into the tables and the hand-over: they can have it now.
#[test]
fn a_window_from_before_a_replay_is_not_taken() {
    let mut driven = played("window-replay");
    to(&mut driven, at(12, 10, 0));
    let replayed = driven.run().records.journal.replayed();
    comes_back(driven.run());
    let run = driven.market.run.as_mut().unwrap();
    let window = Event::TradeWindowCaptured(TradeWindowCaptured {
        trade_id: trade_of(1),
        instrument_bars: StudyBars::of(&[]),
        option_bars: StudyBars::of(&[]),
    });
    let taken = run
        .records
        .append(replayed, window, "WINDOW", None, &*run.time);
    assert!(matches!(taken, Err(JournalError::Replaying)), "{taken:?}");
}

/// The tables do not show a record before it is stored, and the journal can be behind.
#[test]
fn a_window_on_its_way_into_the_journal_is_not_written_again() {
    let mut driven = played("window-twice");
    to(&mut driven, at(12, 10, 0));
    trades(driven.run(), 1, CALL, early());
    let run = driven.market.run.as_mut().unwrap();
    let held = hold(&DataDir::open(Some(run._folder.path())).unwrap()).unwrap();
    for _ in 0..2 {
        // As if another record had come in between.
        run.captures.read_to = None;
        run.capture();
    }
    drop(held);
    assert_eq!(windows(run).len(), 1);
}

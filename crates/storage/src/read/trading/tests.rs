use super::*;
use crate::projection::testing::trading::{
    account, bought, created, entry, examples, exec, exposure, external, filled, holds, lot,
    order_fill, order_id, planned, px, receipt, state, trade_id, usd, with_order,
};
use crate::projection::testing::{self, Db};
use intellect_core::event::{
    Event, ExecutionConfirmed, TradePlanned, TradeStateChanged, TradeWindowCaptured,
};
use intellect_core::reason::ReasonCode;
use intellect_core::scope::UnderlyingId;
use intellect_core::time::MonoNs;
use intellect_core::trading_types::{
    EntryKind, LedgerAccount, OrderState, ReceiptStatus, TradeState,
};

/// The decision, and one trade with a row in every trading table.
fn one_trade() -> Db {
    let mut db = Db::with_decision();
    for event in examples() {
        db.apply(event).unwrap();
    }
    db
}

fn trade_of(number: u64) -> TradeId {
    TradeId::from_bytes(testing::id(number)).unwrap()
}

/// Trades that nobody decided, with these numbers in their ids.
fn with_trades(numbers: impl IntoIterator<Item = u64>) -> Db {
    let mut db = Db::new();
    for number in numbers {
        let planned = external(trade_of(number));
        db.apply(Event::TradePlanned(planned)).unwrap();
    }
    db
}

fn read<T>(db: Db, of: impl Fn(&Moment<'_>) -> Result<T, ReadError>) -> T {
    of(&Reader(db.db).moment().unwrap()).unwrap()
}

fn change(db: &Db, sql: &str) {
    assert_eq!(db.db.execute(sql, []).unwrap(), 1, "{sql}");
}

fn ids(trades: &[TradeRow]) -> Vec<TradeId> {
    trades.iter().map(|trade| trade.trade_id).collect()
}

fn asked(db: Db, asked: &TradesAsked, limit: usize) -> Vec<TradeId> {
    ids(&read(db, |it| it.trades(asked, limit, |_| true)))
}

#[test]
fn an_empty_database_has_an_empty_answer_to_everything() {
    let mut reader = Reader(Db::new().db);
    let it = reader.moment().unwrap();
    assert_eq!(it.seq().unwrap(), 0);
    let all = it.trades(&TradesAsked::default(), 100, |_| true).unwrap();
    assert!(all.is_empty());
    assert!(it.trade(&trade_id()).unwrap().is_none());
    assert!(it.trades_since(TsNs(0)).unwrap().is_empty());
    assert!(it.orders_since(TsNs(0)).unwrap().is_empty());
    assert!(it.orders_of(&[trade_id()]).unwrap().is_empty());
    assert!(it.executions_of(&[trade_id()]).unwrap().is_empty());
    assert!(it.unassigned().unwrap().is_empty());
    let receipt_id = receipt(ReceiptStatus::Provisional).receipt_id;
    assert!(it.receipt(&receipt_id).unwrap().is_empty());
    assert!(it.window(&trade_id()).unwrap().is_none());
    assert!(it.records_of(&trade_id()).unwrap().is_empty());
    let decision = DecisionId::from_bytes(testing::id(3)).unwrap();
    assert_eq!(it.vog(&decision).unwrap(), None);
    assert!(it.names().unwrap().is_empty());
    assert!(it.realized_since(TsNs(0)).unwrap().is_empty());
}

#[test]
fn a_trade_comes_with_what_stands_beside_it_in_the_other_tables() {
    let db = one_trade();
    change(
        &db,
        "UPDATE allocations SET required_qty = 4, working_qty = 3",
    );
    let trade = read(db, |it| it.trade(&trade_id())).unwrap();
    assert_eq!(trade.trade_id, trade_id());
    assert_eq!((trade.book, trade.account), (Book::Paper, account()));
    assert_eq!(trade.continues, None);
    assert_eq!(trade.origin, TradeOrigin::Strategy);
    assert_eq!(trade.policy, ManagementPolicy::SystemManaged);
    let strategy = trade.strategy.unwrap();
    assert_eq!(strategy.id.to_string(), "spx_oss_2m");
    assert_eq!(strategy.version, DefinitionVersion::new(3).unwrap());
    assert_eq!(trade.scanner.unwrap().id.to_string(), "spx_oss_call_2m");
    let decision = DecisionId::from_bytes(testing::id(3)).unwrap();
    assert_eq!(trade.decision_id, Some(decision));
    assert_eq!(trade.decided, Some(TsNs(10)));
    assert_eq!(trade.state, "OPEN");
    assert_eq!(trade.abandoned, None);
    assert_eq!(trade.shield, Some(Shield::Rapid));
    assert_eq!(trade.shield_state, Some(ShieldState::Armed));
    assert_eq!(trade.target_pct, Some(Pct::from_micros(30_000)));
    assert_eq!(trade.config_version, 43);
    assert_eq!(trade.vix_at_entry, Some(px(1_625)));
    assert_eq!((trade.opened, trade.closed), (Some(TsNs(80)), None));
    assert_eq!(trade.receipt, Some(receipt(ReceiptStatus::Provisional)));
    let share = trade.share.unwrap();
    assert_eq!(share.exposure, exposure());
    assert_eq!(
        (share.open_qty, share.avg_cost),
        (Qty::new(4), Some(px(400)))
    );
    assert_eq!((share.required, share.working), (4, 3));
    assert_eq!((share.waits_for, share.failed), (None, None));
    assert_eq!((share.next_try, share.target), (None, None));
    assert!(!share.reconciling);
}

#[test]
fn a_trade_that_nobody_decided_has_no_strategy_no_decision_and_no_share_yet() {
    let trade = read(with_trades([0x11]), |it| it.trade(&trade_id())).unwrap();
    assert_eq!(trade.origin, TradeOrigin::External);
    assert_eq!(trade.policy, ManagementPolicy::Unresolved);
    assert!(trade.strategy.is_none() && trade.scanner.is_none());
    assert_eq!((trade.decision_id, trade.decided), (None, None));
    assert_eq!((trade.shield, trade.shield_state), (None, None));
    assert_eq!((trade.opened, trade.vix_at_entry), (None, None));
    assert!(trade.share.is_none() && trade.receipt.is_none());
}

#[test]
fn a_share_says_what_it_waits_for_and_when_it_tries_again() {
    let db = one_trade();
    let order = canonical_text(order_id().as_bytes());
    change(
        &db,
        &format!(
            "UPDATE allocations SET open_qty = -4, wait_reason = 'OUT_OF_SCOPE', \
             wait_evidence_json = '{{\"n\":\"1\"}}', failed_order_id = '{order}', \
             next_try_ts = 55, target_px = '5.20'"
        ),
    );
    change(&db, "UPDATE broker_positions SET reconciling = 1");
    let trade = read(db, |it| it.trade(&trade_id())).unwrap();
    let share = trade.share.unwrap();
    assert_eq!(share.open_qty, Qty::new(-4));
    let reason = share.waits_for.unwrap();
    assert_eq!(reason.code, ReasonCode::OutOfScope);
    assert_eq!(Value::from(reason.evidence), serde_json::json!({"n": "1"}));
    assert_eq!(share.failed, Some(order_id()));
    assert_eq!(share.next_try, Some(TsNs(55)));
    assert_eq!(share.target, Some(px(520)));
    assert!(share.reconciling);
}

/// 09 §5a: shares that an exercise has delivered stand in no contract.
#[test]
fn the_holding_of_a_share_is_a_contract_or_delivered_shares() {
    let shares = |text: &str| exposure_of(text).map(|it| it.holding);
    let contract = "ibkr:paper:DU1234567:SPXW:SPX:20261112:5900:C";
    assert_eq!(exposure_of(contract), Some(exposure()));
    assert_eq!(
        shares("ibkr:paper:DU1234567:STK:SPY"),
        Some(Holding::DeliveredStock(UnderlyingId::Spy))
    );
    for text in ["", "ibkr:paper:DU1234567", "ibkr:paper:DU1234567:STK:IWM"] {
        assert_eq!(shares(text), None, "{text}");
    }
}

#[test]
fn the_receipt_of_a_trade_is_its_highest_revision_and_all_are_there_to_read() {
    let mut db = one_trade();
    db.apply(Event::ReceiptIssued(receipt(ReceiptStatus::Final)))
        .unwrap();
    let mut reader = Reader(db.db);
    let it = reader.moment().unwrap();
    let last = receipt(ReceiptStatus::Final);
    assert_eq!(it.trade(&trade_id()).unwrap().unwrap().receipt, Some(last));
    let all = it.receipt(&receipt(ReceiptStatus::Final).receipt_id);
    let revisions = all.unwrap().into_iter().map(|it| it.status.revision());
    assert_eq!(revisions.collect::<Vec<_>>(), [0, 1]);
}

#[test]
fn a_list_of_trades_begins_with_the_newest_and_goes_on_after_its_mark() {
    let all = TradesAsked::default();
    let numbers = [0x12, 0x15, 0x13, 0x14, 0x11];
    let of = |numbers: &[u64]| numbers.iter().copied().map(trade_of).collect::<Vec<_>>();
    assert_eq!(asked(with_trades(numbers), &all, 2), of(&[0x15, 0x14]));
    let next = TradesAsked {
        before: Some(trade_of(0x14)),
        ..all.clone()
    };
    assert_eq!(asked(with_trades(numbers), &next, 2), of(&[0x13, 0x12]));
    // A trade that came meanwhile moves nothing.
    let more = numbers.into_iter().chain([0x16]);
    assert_eq!(asked(with_trades(more), &next, 2), of(&[0x13, 0x12]));
    let last = TradesAsked {
        before: Some(trade_of(0x11)),
        ..all
    };
    assert!(asked(with_trades(numbers), &last, 2).is_empty());
}

/// The limit counts the trades that fit, not those that were looked at.
#[test]
fn a_list_is_filled_with_the_trades_that_fit() {
    let odd = |trade: &TradeRow| trade.trade_id.as_bytes()[15] % 2 == 1;
    let db = with_trades(0x11..=0x16);
    let trades = read(db, |it| it.trades(&TradesAsked::default(), 2, odd));
    assert_eq!(ids(&trades), [trade_of(0x15), trade_of(0x13)]);
}

#[test]
fn a_list_takes_one_book_one_strategy_one_scanner_and_a_time_of_opening() {
    let db = || {
        let mut db = one_trade();
        for (number, book) in [(0x12, Book::Dry), (0x13, Book::Live)] {
            let planned = TradePlanned {
                book,
                ..external(trade_of(number))
            };
            db.apply(Event::TradePlanned(planned)).unwrap();
        }
        db
    };
    let all = TradesAsked::default;
    let book = |book| TradesAsked {
        book: Some(book),
        ..all()
    };
    assert_eq!(asked(db(), &book(Book::Paper), 9), [trade_id()]);
    assert_eq!(asked(db(), &book(Book::Dry), 9), [trade_of(0x12)]);
    assert_eq!(asked(db(), &book(Book::Live), 9), [trade_of(0x13)]);
    let strategy = |id: &str| TradesAsked {
        strategy: Some(id.to_owned()),
        ..all()
    };
    assert_eq!(asked(db(), &strategy("spx_oss_2m"), 9), [trade_id()]);
    assert!(asked(db(), &strategy("spx_oss_call_2m"), 9).is_empty());
    let scanner = |id: &str| TradesAsked {
        scanner: Some(id.to_owned()),
        ..all()
    };
    assert_eq!(asked(db(), &scanner("spx_oss_call_2m"), 9), [trade_id()]);
    assert!(asked(db(), &scanner("spx_oss_2m"), 9).is_empty());
    // It was opened at 80. The trades that are not open have no such time.
    for (from, to, count) in [(80, 81, 1), (0, 80, 0), (81, 90, 0)] {
        let opened = TradesAsked {
            opened: Some([TsNs(from), TsNs(to)]),
            ..all()
        };
        assert_eq!(asked(db(), &opened, 9).len(), count, "{from} {to}");
    }
}

/// The first of them has ended yesterday, the second one today, the third has not ended, and the
/// fourth was given up today without having been open.
#[test]
fn the_trades_of_today_are_those_that_go_on_and_those_that_began_or_ended_today() {
    const DAY: i64 = 86_400_000_000_000;
    let db = with_trades([0x11, 0x12, 0x13, 0x14]);
    // The ids of the tests are of 2026-01-01.
    let born = 0x019b_76da_a87b_i64 * 1_000_000;
    let (yesterday, today) = (born + DAY, born + 2 * DAY);
    for (number, state, closed) in [
        (0x11, "CLOSED_FINAL", today - 1),
        (0x12, "CLOSED_FINAL", today),
        (0x13, "OPEN", 0),
        (0x14, "ABANDONED", 0),
    ] {
        let id = canonical_text(trade_of(number).as_bytes());
        let sql = format!(
            "UPDATE trades SET state = '{state}', closed_ts = nullif({closed}, 0) \
             WHERE trade_id = '{id}'"
        );
        change(&db, &sql);
    }
    let mut reader = Reader(db.db);
    let it = reader.moment().unwrap();
    let since = |at| ids(&it.trades_since(TsNs(at)).unwrap());
    assert_eq!(since(today), [trade_of(0x13), trade_of(0x12)]);
    assert_eq!(since(yesterday).len(), 3);
    assert_eq!(since(born).len(), 4);
}

/// The text of an id of version 7 begins with its milliseconds.
#[test]
fn the_first_id_of_a_moment_is_before_every_id_of_it_and_after_all_that_are_older() {
    let ms = 0x019b_76da_a87b_i64;
    let id = canonical_text(&testing::id(1));
    assert_eq!(first_id(TsNs(ms * 1_000_000)), "019b76da-a87b");
    assert!(first_id(TsNs(ms * 1_000_000)) <= id);
    assert!(first_id(TsNs((ms + 1) * 1_000_000)) > id);
    assert_eq!(first_id(TsNs(-1)), "00000000-0000");
}

/// What is held is never left out, whatever the state of its trade says.
#[test]
fn a_trade_that_holds_something_is_one_of_today() {
    for (qty, count) in [(4, 1), (-4, 1), (0, 0)] {
        let db = one_trade();
        change(&db, "UPDATE trades SET state = 'CLOSED_FINAL'");
        change(&db, &format!("UPDATE allocations SET open_qty = {qty}"));
        let trades = read(db, |it| it.trades_since(TsNs(i64::MAX)));
        assert_eq!(trades.len(), count, "{qty}");
    }
}

/// A window of bars is a record of its trade too, and shows nothing of it.
#[test]
fn the_trades_after_a_record_are_those_that_a_later_one_changed() {
    let mut db = with_trades([0x11, 0x12]);
    let mut happens = |number, event| {
        let mut record = db.next(event);
        record.correlation_id = Some(trade_of(number).into());
        db.apply_record(record).unwrap();
    };
    let opens = |number| {
        Event::TradeStateChanged(TradeStateChanged {
            trade_id: trade_of(number),
            state: TradeState::Open,
        })
    };
    happens(0x11, opens(0x11));
    happens(0x12, opens(0x12));
    happens(0x12, opens(0x12));
    let window = TradeWindowCaptured {
        trade_id: trade_of(0x11),
        instrument_bars: StudyBars::of(&[]),
        option_bars: StudyBars::of(&[]),
    };
    happens(0x11, Event::TradeWindowCaptured(window));
    let mut reader = Reader(db.db);
    let it = reader.moment().unwrap();
    let last = it.seq().unwrap();
    let after = |back| ids(&it.trades_after(last - back).unwrap());
    assert_eq!(after(0), []);
    assert_eq!(after(1), []);
    assert_eq!(after(3), [trade_of(0x12)]);
    assert_eq!(after(4), [trade_of(0x12), trade_of(0x11)]);
}

/// The time of a record is ten times its `seq`: the Decision has 10 and the first execution 50.
/// Their clock for latency reads what stands here.
#[test]
fn from_the_signal_to_the_fill_is_measured_inside_one_run_only() {
    const S: i64 = 1_000_000_000;
    for (decided, filled, expected) in [
        (0, 999_999, Some(0)),
        (7 * S, 7 * S + 250_900_000, Some(250)),
        (5, 4, None),
        // The engine has started again between them.
        (300 * S, 20 * S, None),
        (0, S + 100, None),
    ] {
        let mut db = Db::new();
        let is_decision = |event: &Event| matches!(event, Event::DecisionRecorded(_));
        let decision = testing::examples().into_iter().find(is_decision).unwrap();
        let mut decision = db.next(decision);
        decision.idempotency_key = IdempotencyKey::of(&testing::id(3));
        decision.mono_ns = MonoNs(decided);
        db.apply_record(decision).unwrap();
        for event in examples() {
            let mut record = db.next(event);
            record.mono_ns = MonoNs(filled);
            db.apply_record(record).unwrap();
        }
        let mut reader = Reader(db.db);
        let it = reader.moment().unwrap();
        let trade = it.trade(&trade_id()).unwrap().unwrap();
        let ms = it.signal_to_fill_ms(&trade).unwrap();
        assert_eq!(ms, expected, "{decided} {filled}");
    }
    let mut reader = Reader(with_trades([0x11]).db);
    let it = reader.moment().unwrap();
    let trade = it.trade(&trade_id()).unwrap().unwrap();
    assert_eq!(it.signal_to_fill_ms(&trade).unwrap(), None);
    let mut reader = Reader(with_order().db);
    let it = reader.moment().unwrap();
    let trade = it.trade(&trade_id()).unwrap().unwrap();
    assert_eq!(it.signal_to_fill_ms(&trade).unwrap(), None);
}

#[test]
fn an_order_comes_with_its_contract_its_book_and_what_it_still_holds() {
    let order = read(one_trade(), |it| it.orders_of(&[trade_id()]));
    let [order] = <[OrderRow; 1]>::try_from(order).unwrap();
    assert_eq!((order.order_id, order.trade_id), (order_id(), trade_id()));
    assert_eq!((order.book, order.account), (Book::Paper, account()));
    assert_eq!(order.contract, created().contract.contract_id);
    assert_eq!((order.role, order.mark), (OrderRole::Entry, None));
    assert_eq!((order.side, order.qty.get()), (Side::Buy, 10));
    assert_eq!((order.filled_qty, order.avg_px), (4, Some(px(400))));
    assert_eq!(order.limit_px, Some(px(400)));
    assert_eq!(order.created, TsNs(30));
    assert_eq!(order.state, "PARTIAL");
    assert_eq!(order.held, Some(usd(2_400)));
    assert!(order.not_sent.is_none() && order.reject.is_none());
    assert!(order.is_live);
}

#[test]
fn an_order_says_why_it_was_not_sent_or_rejected() {
    let db = with_order();
    change(
        &db,
        "UPDATE orders SET reject_reason = 'VENUE_REJECTED', reject_evidence_json = '{}', \
         reject_class = 'PERMANENT', reject_venue_text = 'no', \
         not_sent_reason = 'OUT_OF_SCOPE', not_sent_evidence_json = '{}'",
    );
    let order = read(db, |it| it.orders_of(&[trade_id()])).pop().unwrap();
    assert_eq!(order.not_sent.unwrap().code, ReasonCode::OutOfScope);
    let reject = order.reject.unwrap();
    assert_eq!(reject.reason.code, ReasonCode::VenueRejected);
    assert_eq!(reject.class, Some(RejectClass::Permanent));
    assert_eq!(reject.venue_text, Some(VenueText("no".to_owned())));
}

#[test]
fn an_order_says_what_the_venue_wrote_when_it_was_cancelled_and_that_nobody_knows_its_purpose() {
    let db = with_order();
    change(
        &db,
        "UPDATE orders SET role = 'UNKNOWN', cancel_code = '202', cancel_text = 'too far'",
    );
    let order = read(db, |it| it.orders_of(&[trade_id()])).pop().unwrap();
    assert_eq!((order.role, order.mark), (OrderRole::Unknown, None));
    assert_eq!(order.cancel_code.as_deref(), Some("202"));
    assert_eq!(order.cancel_text, Some(VenueText("too far".to_owned())));
}

/// 19 §4 (ADR-0060): an order carries the origin of its trade.
#[test]
fn an_order_has_the_origin_of_its_trade() {
    for origin in [
        TradeOrigin::Strategy,
        TradeOrigin::Manual,
        TradeOrigin::External,
    ] {
        let db = with_order();
        change(&db, &format!("UPDATE trades SET origin = '{origin}'"));
        let order = read(db, |it| it.orders_since(TsNs(0))).pop().unwrap();
        assert_eq!(order.origin, origin);
    }
}
/// 08 §Order. One that the owner settled with the broker can fill while its watch holds something.
#[test]
fn an_order_is_live_until_it_has_ended() {
    for (state, held, is_live) in [
        ("CREATED", "HELD", true),
        ("SUBMITTED", "HELD", true),
        ("PARTIAL", "HELD", true),
        ("CANCEL_PENDING", "HELD", true),
        ("UNKNOWN", "HELD", true),
        ("UNKNOWN_OWNER_ACKNOWLEDGED", "HELD", true),
        ("OFF_PLATFORM_RESOLVED", "HELD", true),
        ("OFF_PLATFORM_RESOLVED", "RELEASED", false),
        ("NOT_SENT", "RELEASED", false),
        ("FILLED", "RELEASED", false),
        ("REJECTED", "RELEASED", false),
        ("CANCELLED", "RELEASED", false),
        ("EXPIRED", "RELEASED", false),
        ("NOT_ACCEPTED", "RELEASED", false),
    ] {
        let db = with_order();
        change(&db, &format!("UPDATE orders SET state = '{state}'"));
        change(
            &db,
            &format!("UPDATE exposure_reservations SET state = '{held}'"),
        );
        let mut reader = Reader(db.db);
        let it = reader.moment().unwrap();
        let [order] = <[OrderRow; 1]>::try_from(it.orders_of(&[trade_id()]).unwrap()).unwrap();
        assert_eq!(order.is_live, is_live, "{state} {held}");
        assert_eq!(order.held.is_some(), held == "HELD", "{state}");
        // It was changed at 30.
        let later = it.orders_since(TsNs(31)).unwrap();
        assert_eq!(later.len(), usize::from(is_live), "{state} {held}");
        assert_eq!(it.orders_since(TsNs(30)).unwrap().len(), 1);
    }
}

/// 09 §3: a correction takes the place of the report before it and keeps its time.
#[test]
fn an_execution_is_read_as_its_last_correction_at_its_first_time() {
    let db = one_trade();
    change(
        &db,
        "INSERT INTO executions (venue, environment, account, native_exec_id, correction_seq, \
         corrects_seq, order_id, trade_id, native_contract, contract_id, side, qty, px, ts_ns, \
         venue_ts_ns) SELECT venue, environment, account, native_exec_id, 2, 1, order_id, \
         trade_id, native_contract, contract_id, side, 3, '4.10', 500, 499 FROM executions",
    );
    let all = read(db, |it| it.executions_of(&[trade_id()]));
    let [execution] = <[ExecutionRow; 1]>::try_from(all).unwrap();
    assert_eq!(execution.key, exec("E1", 2));
    assert_eq!(execution.order_id, Some(order_id()));
    assert_eq!(execution.trade_id, Some(trade_id()));
    assert_eq!(execution.native_contract, "735184421");
    assert_eq!(execution.contract, Some(created().contract.contract_id));
    assert_eq!(execution.side, Side::Buy);
    assert_eq!((execution.qty, execution.px), (Qty::new(3), Some(px(410))));
    assert_eq!(execution.at, TsNs(77));
    assert!(!execution.is_expiry);
}

/// One more report of an execution: its correction, its order and its trade by their last
/// numbers, how much at which price, and when it came in.
fn report(db: &Db, native: &str, correction: u32, [order, trade]: [Option<u8>; 2], of: &str) {
    let id = |number: Option<u8>| {
        let id = number.map(|it| canonical_text(&testing::id(it.into())));
        id.map_or("NULL".to_owned(), |id| format!("'{id}'"))
    };
    let sql = format!(
        "INSERT INTO executions (venue, environment, account, native_exec_id, correction_seq, \
         order_id, trade_id, native_contract, contract_id, side, qty, px, ts_ns, venue_ts_ns) \
         SELECT venue, environment, account, '{native}', {correction}, {}, {}, native_contract, \
         contract_id, {of} FROM executions WHERE native_exec_id = 'E1' AND correction_seq = 1",
        id(order),
        id(trade)
    );
    change(db, &sql);
}

fn parts(db: Db, trades: &[u64]) -> Vec<(TradeId, String, Side, i64, Option<Px>)> {
    let trades: Vec<_> = trades.iter().map(|it| trade_of(*it)).collect();
    let all = read(db, |it| it.executions_of(&trades)).into_iter();
    let part = |it: ExecutionRow| {
        let native = it.key.native_exec_id().to_owned();
        (it.trade_id.unwrap(), native, it.side, it.qty.get(), it.px)
    };
    all.map(part).collect()
}

/// 08: a correction that contradicts its order belongs to nobody. The ledger still books the fill.
#[test]
fn a_correction_that_nobody_owns_does_not_hide_the_fill() {
    let db = one_trade();
    report(&db, "E1", 2, [None, None], "'SELL', 4, '4.10', 500, 499");
    let own = (trade_id(), "E1".to_owned(), Side::Buy, 4, Some(px(400)));
    assert_eq!(parts(db, &[0x11]), [own]);

    // What nobody has owned from the first report on is still read by its last one.
    let db = one_trade();
    report(&db, "E7", 1, [None, None], "'BUY', 2, '4.10', 500, 499");
    report(&db, "E7", 2, [None, None], "'BUY', 1, '4.10', 501, 499");
    let alone = read(db, |it| it.unassigned());
    assert_eq!(alone.len(), 1);
    assert_eq!((&alone[0].key, alone[0].qty), (&exec("E7", 2), Qty::new(1)));
}

/// The venue counts whole seconds, so the order of two in one second is that of their first
/// reports, as in the ledger. A correction of the first one comes later and changes nothing.
#[test]
fn a_correction_keeps_its_place_among_those_of_the_same_second() {
    let db = one_trade();
    let own = [Some(0x21), Some(0x11)];
    report(&db, "E2", 1, own, "'SELL', 4, '4.20', 60, 77");
    report(&db, "E1", 2, own, "'BUY', 4, '4.10', 500, 499");
    let found = parts(db, &[0x11]);
    let order: Vec<_> = found.iter().map(|it| (it.1.as_str(), it.4)).collect();
    assert_eq!(order, [("E1", Some(px(410))), ("E2", Some(px(420)))]);
}

/// REQ-ACC-012: a trade that has ended keeps what it had, and the rest of a correction is of the
/// trade that continues it, at the price that is right now.
#[test]
fn each_trade_of_a_correction_has_its_own_part() {
    let (first, second) = (trade_id(), trade_of(0x12));
    let own = |trade| [Some(0x21), Some(trade)];
    for (last, (side, qty)) in [
        ("'BUY', 6, '4.00', 500, 499", (Side::Buy, 2)),
        ("'BUY', 4, '4.00', 500, 499", (Side::Buy, 0)),
        // The part that the first trade must not lose is taken from the second one.
        ("'BUY', 3, '4.00', 500, 499", (Side::Sell, 1)),
    ] {
        let db = one_trade();
        report(&db, "E1", 2, own(0x12), "'BUY', 9, '4.05', 400, 399");
        report(&db, "E1", 3, own(0x12), last);
        let price = Some(px(400));
        let kept = (first, "E1".to_owned(), Side::Buy, 4, price);
        let rest = (second, "E1".to_owned(), side, qty, price);
        let mut found = parts(db, &[0x11, 0x12]);
        found.sort_by_key(|it| it.0);
        assert_eq!(found, [kept, rest], "{last}");
    }
    // A correction of the price alone is of both.
    let db = one_trade();
    report(&db, "E1", 2, own(0x12), "'BUY', 6, '4.30', 500, 499");
    let prices: Vec<_> = parts(db, &[0x11]).into_iter().map(|it| it.4).collect();
    assert_eq!(prices, [Some(px(430))]);
}

/// The lots are those of the ledger, also of what is sold again.
#[test]
fn the_lots_of_a_trade_are_read_as_the_ledger_has_them() {
    let mut db = one_trade();
    let lots = vec![
        lot(exec("E1", 1), [4, 1], Some(px(405))),
        lot(exec("E2", 1), [3, 3], None),
    ];
    report(
        &db,
        "E2",
        1,
        [Some(0x21), Some(0x11)],
        "'BUY', 3, '-1', 60, 78",
    );
    db.apply(Event::AllocationChanged(holds(4, Some(px(405)), lots)))
        .unwrap();
    let mut reader = Reader(db.db);
    let it = reader.moment().unwrap();
    let found = it.lots_of(&[trade_id()]).unwrap().into_iter();
    let of = |it: LotRow| {
        (
            it.trade_id,
            it.qty_open.get(),
            it.qty_remaining.get(),
            it.cost,
        )
    };
    let expected = [(trade_id(), 4, 1, Some(px(405))), (trade_id(), 3, 3, None)];
    assert_eq!(found.map(of).collect::<Vec<_>>(), expected);
    assert!(it.lots_of(&[trade_of(0x12)]).unwrap().is_empty());
}

#[test]
fn an_execution_without_a_venue_time_has_that_of_its_record_and_an_expiry_says_so() {
    let db = one_trade();
    change(
        &db,
        "UPDATE executions SET venue_ts_ns = NULL, expiry_outcome = 'WORTHLESS', px = NULL",
    );
    let execution = read(db, |it| it.executions_of(&[trade_id()])).pop();
    let execution = execution.unwrap();
    assert_eq!((execution.at, execution.px), (TsNs(50), None));
    assert!(execution.is_expiry);
}

#[test]
fn an_execution_that_no_trade_owns_stands_alone() {
    let mut db = one_trade();
    let unmatched = ExecutionConfirmed {
        trade_id: None,
        ..filled(
            bought(exec("E7", 1), 2, 410),
            order_fill(OrderState::Partial, 4, Some(px(400)), 6),
        )
    };
    db.apply(Event::ExecutionConfirmed(unmatched)).unwrap();
    let mut reader = Reader(db.db);
    let it = reader.moment().unwrap();
    let alone = it.unassigned().unwrap();
    assert_eq!(alone.len(), 1);
    assert_eq!(alone[0].key, exec("E7", 1));
    assert_eq!(alone[0].trade_id, None);
    assert_eq!(it.executions_of(&[trade_id()]).unwrap().len(), 1);
}

/// 19 §4: the pages of single options show no spread and no leg of one.
#[test]
fn a_spread_is_in_none_of_the_lists() {
    let db = one_trade();
    change(&db, "UPDATE trades SET structure = 'VERTICAL_DEBIT'");
    let mut reader = Reader(db.db);
    let it = reader.moment().unwrap();
    assert!(it.trade(&trade_id()).unwrap().is_none());
    assert!(it.trades_since(TsNs(0)).unwrap().is_empty());
    assert!(it.orders_since(TsNs(0)).unwrap().is_empty());
}

#[test]
fn the_records_of_a_trade_are_those_that_name_it_in_their_order() {
    let mut db = one_trade();
    let mut other = db.next(state(TradeState::Open));
    other.correlation_id = Some(trade_of(0x12).into());
    db.apply_record(other).unwrap();
    let seq = db.seq;
    let mut reader = Reader(db.db);
    let it = reader.moment().unwrap();
    assert_eq!(it.seq().unwrap(), seq);
    let records = it.records_of(&trade_id()).unwrap();
    let seqs: Vec<u64> = records.iter().map(|(seq, _)| *seq).collect();
    assert_eq!(seqs, (1..seq).collect::<Vec<_>>());
    assert_eq!(it.records_of(&trade_of(0x12)).unwrap().len(), 1);
    assert_eq!(records[1].1.event, Event::TradePlanned(planned()));
}

#[test]
fn the_window_the_strike_check_and_the_names_are_read() {
    let mut db = Db::new();
    for event in testing::examples() {
        db.apply(event).unwrap();
    }
    let mut reader = Reader(db.db);
    let it = reader.moment().unwrap();
    let window = it.window(&trade_id()).unwrap().unwrap();
    assert_eq!(window.option, StudyBars::of(&[]));
    assert_eq!(window.instrument, StudyBars::of(&[]));
    let vog = |number| it.vog(&DecisionId::from_bytes(testing::id(number)).unwrap());
    assert_eq!(vog(3).unwrap(), Some(VogOutcome::Go));
    assert_eq!(vog(5).unwrap(), None);
    let names = it.names().unwrap();
    assert_eq!(names.values().collect::<Vec<_>>(), ["Calls"]);
}

/// 10 §3c: a trade gets its window once, when it is final, and a spread has no study.
#[test]
fn a_final_trade_waits_for_its_window_until_it_has_one() {
    let mut db = with_trades([0x13, 0x12, 0x14, 0x15]);
    let ends = |number: u64, state: &str, structure: &str| {
        let id = canonical_text(trade_of(number).as_bytes());
        format!(
            "UPDATE trades SET state = '{state}', structure = '{structure}' WHERE trade_id = '{id}'"
        )
    };
    change(&db, &ends(0x12, "CLOSED_FINAL", "SINGLE"));
    change(&db, &ends(0x13, "CLOSED_FINAL", "SINGLE"));
    change(&db, &ends(0x14, "EXPIRY_PENDING_SETTLEMENT", "SINGLE"));
    change(&db, &ends(0x15, "CLOSED_FINAL", "VERTICAL"));
    let waiting = |db: Db| {
        let mut reader = Reader(db.db);
        let waiting = reader.moment().unwrap().without_window().unwrap();
        (waiting, reader.0)
    };
    let seq = db.seq;
    let (found, connection) = waiting(db);
    assert_eq!(found, [trade_of(0x12), trade_of(0x13)]);
    db = Db {
        db: connection,
        seq,
    };
    let captured = Event::TradeWindowCaptured(TradeWindowCaptured {
        trade_id: trade_of(0x12),
        instrument_bars: StudyBars::of(&[]),
        option_bars: StudyBars::of(&[]),
    });
    db.apply(captured).unwrap();
    assert_eq!(waiting(db).0, [trade_of(0x13)]);
}

/// 09 §2: a gain is a credit and a fee is a debit. What a purchase books is no result.
#[test]
fn the_result_of_an_account_is_its_gains_less_its_fees() {
    let result = |since, book: Option<&str>| {
        let mut db = one_trade();
        let kind = || EntryKind::Fill(exec("E2", 1));
        let gain = [LedgerAccount::Cash, LedgerAccount::RealizedPnl];
        db.apply(entry(kind(), gain, [usd(200); 2])).unwrap();
        for account in [LedgerAccount::Commission, LedgerAccount::ExchangeFees] {
            let fee = EntryKind::Fee(exec("E2", 1));
            db.apply(entry(fee, [account, LedgerAccount::Cash], [usd(7); 2]))
                .unwrap();
        }
        if let Some(book) = book {
            let sql = format!(
                "DROP TRIGGER ledger_entries_no_update; UPDATE ledger_entries SET book = '{book}'"
            );
            db.db.execute_batch(&sql).unwrap();
        }
        read(db, |it| it.realized_since(TsNs(since)))
    };
    let of = |is_dry, dollars| [(account(), is_dry, usd(dollars))];
    assert_eq!(result(0, None), of(false, 186));
    // The gain is the record 13, at 130. The first moment of a day belongs to it.
    assert_eq!(result(130, None), of(false, 186));
    assert_eq!(result(131, None), of(false, -14));
    assert!(result(200, None).is_empty());
    assert_eq!(result(0, Some("DRY")), of(true, 186));
    assert_eq!(result(0, Some("LIVE")), of(false, 186));
}

/// A value that no build writes is an error. It is never left out or shown as something else.
#[test]
fn a_damaged_value_is_an_error() {
    for sql in [
        "UPDATE trades SET policy = 'SOME'",
        "UPDATE trades SET strategy_version = 0",
        "UPDATE trades SET target_pct = 'much'",
        "UPDATE receipts SET payload = x'00'",
        "UPDATE allocations SET exposure_key = 'ibkr:paper:DU1234567'",
        "UPDATE allocations SET failed_order_id = 'xyz'",
        "UPDATE allocations SET wait_reason = 'OUT_OF_SCOPE', wait_evidence_json = '{'",
    ] {
        let db = one_trade();
        db.db
            .execute_batch("PRAGMA foreign_keys = 0; DROP TRIGGER receipts_no_update")
            .unwrap();
        change(&db, sql);
        let mut reader = Reader(db.db);
        let it = reader.moment().unwrap();
        assert!(it.trade(&trade_id()).is_err(), "{sql}");
        assert!(it.trades_since(TsNs(0)).is_err(), "{sql}");
    }
    for sql in [
        "UPDATE orders SET mark = 'SOME'",
        "UPDATE orders SET qty = 0",
        "UPDATE orders SET limit_px = '4,00'",
        "UPDATE order_contract_refs SET contract_id = 'SPX'",
    ] {
        let db = one_trade();
        change(&db, sql);
        let mut reader = Reader(db.db);
        let it = reader.moment().unwrap();
        assert!(it.orders_of(&[trade_id()]).is_err(), "{sql}");
    }
}

/// While an answer is read a commit goes through, and the answer does not see it.
#[test]
fn an_answer_reads_all_its_tables_at_one_moment() {
    let dir = std::env::temp_dir().join(format!("intellect-moment-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("intellect.db");
    let writer = crate::open::write_connection(&path).unwrap();
    let mut reader = Reader(crate::read::read_connection(&path).unwrap());
    let it = reader.moment().unwrap();
    assert!(it.names().unwrap().is_empty());
    let sql = "INSERT INTO config_versions VALUES (1, 'h', '{}', 'OWNER_EDIT', 5)";
    writer.execute(sql, []).unwrap();
    let count = |it: &Moment<'_>| {
        let sql = "SELECT count(*) FROM config_versions";
        it.0.query_row(sql, [], |row| row.get::<_, i64>(0)).unwrap()
    };
    assert_eq!(count(&it), 0);
    drop(it);
    assert_eq!(count(&reader.moment().unwrap()), 1);
    drop((reader, writer));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// REQ-CFG-009 and -010: what was in force at the decision, and every change since.
#[test]
fn t_api_044_a_trade_has_its_config_receipt_with_the_changes_after_the_decision() {
    let db = with_order();
    change(
        &db,
        "UPDATE config_receipts SET adjustments_json = json_insert(adjustments_json, '$[#]', \
         json('{\"field\":\"target_px\",\"configured\":\"4.12\",\"applied\":\"4.20\",\
         \"reason_code\":\"ADJUSTED_TO_TICK\"}'))",
    );
    let receipt = read(db, |it| it.config_receipt(&trade_id())).unwrap();
    assert_eq!(receipt.config_version, 43);
    assert_eq!(receipt.config_hash.len(), 64);
    let capital = &receipt.resolved["risk_capital"];
    assert_eq!(
        (&capital.value, capital.source.as_str()),
        (&serde_json::json!("5000.00"), "account equity")
    );
    assert_eq!(receipt.waiting, ["instrument.SPX.strike_window"]);
    let changed: Vec<_> = receipt
        .adjustments
        .iter()
        .map(|it| {
            (
                it.field.as_str(),
                it.configured.as_str().unwrap(),
                it.reason_code,
            )
        })
        .collect();
    let expected = [
        ("target_pct", "0.25", ReasonCode::OutOfScope),
        ("target_px", "4.12", ReasonCode::AdjustedToTick),
    ];
    assert_eq!(changed, expected);
    assert!(read(with_order(), |it| it.config_receipt(&trade_of(0x77))).is_none());
}

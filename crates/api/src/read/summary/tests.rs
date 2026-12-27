use super::*;
use crate::read::trades::tests::{
    Fake, account, check, fill, json, order, order_id, paper, px, receipt, row, rows, trade_id,
    usd_text,
};
use intellect_core::contract::Holding;
use intellect_core::enums::Side;
use intellect_core::reason::ReasonCode;
use intellect_core::scope::UnderlyingId;
use intellect_core::signal_types::{ScannerRef, StrategyRef};
use intellect_core::trading_types::OrderMark;
use serde_json::{Map, Value, json};
use std::num::NonZeroU32;

/// A trade that ended so many nanoseconds after the first moment, with this result in cents.
fn ended(last: u8, net: i128) -> TradeRow {
    let mut trade = row(last, 0);
    trade.closed = Some(TsNs(i64::from(last)));
    let mut own = receipt(ReceiptStatus::Final, net);
    own.trade_id = trade.trade_id;
    trade.receipt = Some(own);
    trade
}

fn strategy(id: &str, version: u32) -> Option<StrategyRef> {
    Some(StrategyRef {
        id: id.parse().unwrap(),
        version: DefinitionVersion::new(version).unwrap(),
    })
}

fn of(trades: Vec<TradeRow>) -> Ended {
    Ended {
        rows: rows(trades),
        ..Ended::default()
    }
}

fn shown_of(ended: &Ended) -> Value {
    json(ended.statistics(&Fake(None)))
}

#[test]
fn nothing_has_no_summary_and_no_row() {
    let found = shown_of(&Ended::default());
    let buckets = json!([
        {"bucket": "under_15", "figures": null},
        {"bucket": "15_to_20", "figures": null},
        {"bucket": "20_to_25", "figures": null},
        {"bucket": "from_25", "figures": null},
    ]);
    let expected = json!({
        "provisional": 0, "other_currency": 0, "summary": null, "curve": [], "strategies": [],
        "scanners": [], "results": [], "exits": [], "sides": [], "entry_times": [],
        "vix": {"buckets": buckets, "without_reading": 0},
        "blocked": {"total": 0, "reasons": []},
        "execution": {"brokers": [], "fill_to_protection": null},
    });
    assert_eq!(found, expected);
    assert_eq!(
        json(Ended::default().growth(&Fake(None))),
        json!({"curves": []})
    );
}

/// By hand. The results: 10, 20, -40, 0, 5, -1, -2, 30. The curve: 10, 30, -10, -10, -5, -6, -8, 22.
#[test]
fn t_api_057_the_summary_of_eight_trades_is_that_of_a_calculation_by_hand() {
    let nets = [1_000, 2_000, -4_000, 0, 500, -100, -200, 3_000];
    let mut trades: Vec<_> = (1..)
        .zip(nets)
        .map(|(last, net)| ended(last, net))
        .collect();
    let holds = trades.iter_mut().zip([1, 2, 3, 4, 5, 6, 7, 9]);
    for (trade, hold) in holds {
        trade.receipt.as_mut().unwrap().figures.cycle_hold_s = hold;
    }
    let found = shown_of(&of(trades));
    check(
        &found,
        &[
            ("/summary/trades", json!(8)),
            ("/summary/wins", json!(4)),
            ("/summary/losses", json!(3)),
            ("/summary/flat", json!(1)),
            ("/summary/win_pct", json!("0.50")),
            ("/summary/net", usd_text("22.00")),
            ("/summary/expectancy", usd_text("2.75")),
            ("/summary/avg_win", usd_text("16.25")),
            // 43 / 3 and 65 / 43, and the average win by the average loss: 65 * 3 / (43 * 4).
            ("/summary/avg_loss", usd_text("-14.333333")),
            ("/summary/profit_factor", json!("1.511628")),
            ("/summary/risk_reward", json!("1.133721")),
            ("/summary/best", usd_text("30.00")),
            ("/summary/worst", usd_text("-40.00")),
            // 37 / 8 = 4.625
            ("/summary/avg_hold_s", json!(5)),
            ("/summary/win_streak", json!(2)),
            ("/summary/loss_streak", json!(2)),
            ("/summary/max_drawdown", usd_text("40.00")),
            ("/summary/from_peak", usd_text("8.00")),
            ("/curve/2/total", json!("-10.00")),
            ("/curve/7/total", json!("22.00")),
            ("/curve/7/closed", json!("s8")),
            ("/curve/7/closed_ts_ns", json!(8)),
            ("/results/0/of", json!("WIN")),
            ("/results/0/share_pct", json!("0.50")),
            ("/results/0/avg_net", usd_text("16.25")),
            ("/results/1/of", json!("LOSS")),
            ("/results/1/share_pct", json!("0.375")),
            ("/results/2/trades", json!(1)),
        ],
    );
}

/// Three wins, but no two of them follow one another. Neither do the losses.
#[test]
fn a_trade_that_brought_nothing_ends_a_streak() {
    let nets = [100, 0, 200, -100, 0, -100, 300];
    let trades = (1..).zip(nets).map(|(last, net)| ended(last, net));
    let streaks = [
        ("/summary/win_streak", json!(1)),
        ("/summary/loss_streak", json!(1)),
    ];
    check(&shown_of(&of(trades.collect())), &streaks);
}

/// The first trades lose, so the peak is the beginning.
#[test]
fn a_fall_from_the_beginning_counts_and_what_is_missing_is_not_zero() {
    let found = shown_of(&of(vec![ended(1, -300), ended(2, -200)]));
    check(
        &found,
        &[
            ("/summary/max_drawdown", usd_text("5.00")),
            ("/summary/from_peak", usd_text("5.00")),
            ("/summary/avg_win", Value::Null),
            ("/summary/risk_reward", Value::Null),
            ("/summary/profit_factor", json!("0.00")),
            ("/summary/win_streak", json!(0)),
        ],
    );
    let found = shown_of(&of(vec![ended(1, 300)]));
    check(
        &found,
        &[
            ("/summary/avg_loss", Value::Null),
            ("/summary/profit_factor", Value::Null),
            ("/summary/max_drawdown", usd_text("0.00")),
        ],
    );
}

/// 28 §5: the receipts FINAL and REVISED, at the last revision.
#[test]
fn only_a_final_receipt_is_counted_and_a_corrected_one_with_its_last_figures() {
    let with = |last, status| {
        let mut trade = ended(last, 1_000);
        trade.receipt.as_mut().unwrap().status = status;
        trade
    };
    let revised = ReceiptStatus::Revised {
        correction: NonZeroU32::MIN,
        before: Box::new(receipt(ReceiptStatus::Final, 9_900).figures),
    };
    let mut waits = with(3, ReceiptStatus::Provisional);
    waits.closed = None;
    let mut all = of(vec![
        ended(1, 200),
        with(2, revised),
        with(4, ReceiptStatus::Void),
        waits,
    ]);
    let found = shown_of(&all);
    check(
        &found,
        &[
            ("/summary/trades", json!(2)),
            ("/summary/net", usd_text("12.00")),
            ("/provisional", json!(1)),
            ("/other_currency", json!(0)),
        ],
    );
    // Its last sale was at 99.
    for (since, count) in [(99, 1), (100, 0)] {
        all.since = Some(TsNs(since));
        check(&shown_of(&all), &[("/provisional", json!(count))]);
    }
}

#[test]
fn a_strategy_has_one_row_over_its_versions_and_the_last_twenty_by_themselves() {
    // 1 to 22: the first two gain 100.00 each, and each of the others gains 1.00.
    let mut trades: Vec<_> = (1..=22)
        .map(|last| {
            let mut trade = ended(last, if last <= 2 { 10_000 } else { 100 });
            trade.strategy = strategy("spx_b", if last == 5 { 3 } else { 2 });
            trade
        })
        .collect();
    let mut other = ended(23, -100);
    other.strategy = strategy("spx_a", 1);
    other.scanner = Some(ScannerRef {
        id: "spx_calls".parse().unwrap(),
        version: DefinitionVersion::FIRST,
    });
    trades.extend([other, ended(24, -700)]);
    let found = shown_of(&of(trades));
    check(
        &found,
        &[
            ("/strategies/0/definition/id", json!("spx_a")),
            ("/strategies/1/definition/id", json!("spx_b")),
            ("/strategies/1/definition/version", json!(3)),
            ("/strategies/1/trades", json!(22)),
            ("/strategies/1/net", usd_text("220.00")),
            ("/strategies/1/expectancy", usd_text("10.00")),
            ("/strategies/1/last_20_expectancy", usd_text("1.00")),
            ("/strategies/2/definition", Value::Null),
            ("/strategies/2/net", usd_text("-7.00")),
            ("/scanners/0/definition/id", json!("spx_calls")),
            ("/scanners/0/trades", json!(1)),
            ("/scanners/1/definition", Value::Null),
            ("/scanners/1/trades", json!(23)),
        ],
    );
}

#[test]
fn the_exits_and_the_sides_have_their_share_of_all_trades() {
    let mut put = ended(2, 400);
    let share = put.share.as_mut().unwrap();
    share.exposure.holding = Holding::Contract("SPXW:SPX:20261112:5900:P".parse().unwrap());
    let mut shares = ended(3, -100);
    let share = shares.share.as_mut().unwrap();
    share.exposure.holding = Holding::DeliveredStock(UnderlyingId::Spy);
    let mut all = of(vec![ended(1, 100), put, shares, ended(4, 300)]);
    for (trade, by) in [(1, 11), (2, 11), (4, 12)] {
        let mut sold = fill("E2", Side::Sell, 4, 420);
        sold.order_id = Some(order_id(by));
        let fills = vec![fill("E1", Side::Buy, 4, 400), sold];
        all.rows.executions.insert(trade_id(trade), fills);
        let mark = match by {
            11 => OrderMark::HardStop,
            _ => OrderMark::FillProtection,
        };
        let sell = order(by, trade, OrderRole::Exit, Some(mark));
        all.rows.orders.insert(trade_id(trade), vec![sell]);
    }
    let of = |of: Value, trades, share: &str, avg_net: &str| json!({"of": of, "trades": trades, "share_pct": share, "avg_net": usd_text(avg_net)});
    let found = shown_of(&all);
    let exits = json!([
        of(json!("HARD_STOP"), 2, "0.50", "2.50"),
        of(Value::Null, 1, "0.25", "-1.00"),
        of(json!("FILL_PROTECTION"), 1, "0.25", "3.00"),
    ]);
    let sides = json!([
        of(json!("CALL"), 2, "0.50", "2.00"),
        of(json!("PUT"), 1, "0.25", "4.00"),
    ]);
    check(&found, &[("/exits", exits), ("/sides", sides)]);
}

/// The zone is that of the version that traded.
#[test]
fn a_trade_belongs_to_the_half_hour_of_its_first_fill_on_the_clocks_of_its_strategy() {
    let entered = |last, version: Option<u32>, at: i64| {
        let mut trade = ended(last, 100);
        trade.strategy = version.and_then(|version| strategy("spx_a", version));
        trade.opened = Some(TsNs(at));
        trade
    };
    // `Fake` has a minute for each nanosecond: 570 is 09:30.
    let mut all = of(vec![
        entered(1, None, 599),
        entered(2, Some(1), 600),
        entered(3, Some(2), 600),
        entered(4, None, 570),
        entered(5, None, 569),
    ]);
    let chicago = "America/Chicago".parse().unwrap();
    all.zones = BTreeMap::from([(("spx_a".to_owned(), 2), chicago)]);
    let found = shown_of(&all);
    let times = found["entry_times"].as_array().unwrap().iter();
    let times = times.map(|zone| {
        let hours = zone["half_hours"].as_array().unwrap().iter();
        let hours = hours.map(|it| (it["from"].clone(), it["trades"].clone()));
        (zone["time_zone"].clone(), hours.collect::<Vec<_>>())
    });
    let hour = |from: &str, trades: u32| (json!(from), json!(trades));
    let expected = [
        (json!("America/Chicago"), vec![hour("09:00", 1)]),
        (
            json!("America/New_York"),
            vec![hour("09:00", 1), hour("09:30", 2), hour("10:00", 1)],
        ),
    ];
    assert_eq!(times.collect::<Vec<_>>(), expected);
}

#[test]
fn a_reading_of_the_vix_on_a_border_is_in_the_higher_bucket() {
    let at = |last, vix: Option<i64>| {
        let mut trade = ended(last, 100);
        trade.vix_at_entry = vix.map(px);
        trade
    };
    let trades = [Some(1_499), Some(1_500), Some(2_499), Some(2_500), None];
    let trades = (1..).zip(trades).map(|(last, vix)| at(last, vix));
    let found = shown_of(&of(trades.collect()));
    let buckets = found["vix"]["buckets"].as_array().unwrap().iter();
    let counts: Vec<_> = buckets.map(|it| it["figures"]["trades"].clone()).collect();
    assert_eq!(counts, [json!(1), json!(1), json!(1), json!(1)]);
    check(&found, &[("/vix/without_reading", json!(1))]);
}

/// 0.10 over a limit of 4.00 is one step. 0.05 under one of 2.00 is one step the other way.
#[test]
fn the_slippage_is_counted_in_the_steps_of_each_contract() {
    let entry = |last, trade, limit: Option<i64>, paid: Option<i64>| {
        let mut order = order(last, trade, OrderRole::Entry, None);
        (order.limit_px, order.avg_px) = (limit.map(px), paid.map(px));
        order
    };
    let mut elsewhere = ended(3, 100);
    elsewhere.account = account("tastytrade:paper:5WT00001");
    let mut all = of(vec![ended(1, 100), ended(2, 100), elsewhere]);
    let mut target = entry(12, 1, Some(420), Some(500));
    target.role = OrderRole::Protect;
    let first = vec![entry(11, 1, Some(400), Some(420)), target];
    all.rows.orders.insert(trade_id(1), first);
    let second = vec![
        entry(13, 2, Some(200), Some(195)),
        entry(14, 2, Some(200), Some(200)),
        entry(15, 2, Some(200), None),
        entry(16, 2, None, Some(300)),
    ];
    all.rows.orders.insert(trade_id(2), second);
    let brokers = shown_of(&all)["execution"]["brokers"].clone();
    // (2 - 1 + 0) / 3
    let expected = json!([
        {"venue": "ibkr", "trades": 2, "slippage": {"entries": 3, "avg_ticks": "0.333333"}},
        {"venue": "tastytrade", "trades": 1, "slippage": null},
    ]);
    assert_eq!(brokers, expected);

    // The registry does not know the contract any more, so nobody knows the mean.
    let mut unknown = entry(17, 2, Some(200), Some(200));
    unknown.contract = "QQQ:QQQ:20261112:500:C".parse().unwrap();
    all.rows.orders.get_mut(&trade_id(2)).unwrap().push(unknown);
    let brokers = shown_of(&all)["execution"]["brokers"].clone();
    assert_eq!(brokers[0]["slippage"], Value::Null);
}

#[test]
fn a_blocked_signal_has_its_share_of_all_that_were_blocked() {
    let blocked = |code, count| {
        let evidence = Map::new();
        (ReasonRow { code, evidence }, count)
    };
    let all = Ended {
        blocked: vec![
            blocked(ReasonCode::FeedStale, 2),
            blocked(ReasonCode::QuoteNotQualified, 1),
        ],
        ..Ended::default()
    };
    check(
        &shown_of(&all),
        &[
            ("/blocked/total", json!(3)),
            ("/blocked/reasons/0/reason/reason_code", json!("FEED_STALE")),
            ("/blocked/reasons/0/share_pct", json!("0.6667")),
            ("/blocked/reasons/1/signals", json!(1)),
        ],
    );
}

/// 19 §4: one curve for each account, and Dry Run is in none.
#[test]
fn t_api_047_each_account_has_its_own_curve() {
    let mut dry = ended(2, 9_900);
    dry.book = Book::Dry;
    let mut live = ended(3, -50);
    (live.book, live.account) = (Book::Live, account("ibkr:live:U1234567"));
    let mut waits = ended(5, 100);
    waits.receipt.as_mut().unwrap().status = ReceiptStatus::Provisional;
    let all = of(vec![ended(1, 200), dry, live, ended(4, -300), waits]);
    let growth = json(all.growth(&Fake(None)));
    let curves = growth["curves"].as_array().unwrap();
    let totals = |at: usize| {
        let points = curves[at]["points"].as_array().unwrap().iter();
        points.map(|it| it["total"].clone()).collect::<Vec<_>>()
    };
    assert_eq!(curves.len(), 2);
    assert_eq!(totals(0), [json!("-0.50")]);
    assert_eq!(totals(1), [json!("2.00"), json!("-1.00")]);
    assert_eq!(curves[1]["account"], json(Masked(paper())));
    assert_eq!(curves[1]["currency"], json!("USD"));
}

use super::*;
use crate::types::text::Text;
use intellect_core::contract::ExposureKey;
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::{Book, ManagementPolicy, OrderRole, Shield, Side, TradeOrigin};
use intellect_core::num::Qty;
use intellect_core::reason::ReasonCode;
use intellect_core::scope::{ExecKey, UnderlyingId};
use intellect_core::signal_types::StrategyRef;
use intellect_core::trading_types::{LadderState, LadderStep, RejectClass, ShieldState, VenueText};
use serde_json::{Value, json};
use std::num::NonZeroU32;
use storage::read::trading::{LotRow, RejectRow, ShareRow};

/// The bid of every contract, if there is one. The ask is 0.10 above it.
pub(crate) struct Fake(pub(crate) Option<i64>);

impl Around for Fake {
    fn now(&self) -> TsNs {
        TsNs(10_000_000_000)
    }

    fn environment(&self) -> Environment {
        Environment::Paper
    }

    fn quote(&self, _: &ContractId) -> ContractQuote {
        ContractQuote {
            bid: self.0.map(|bid| Text(px(bid))),
            ask: self.0.map(|bid| Text(px(bid + 10))),
            age_ms: self.0.map(|_| 5),
        }
    }

    fn multiplier(&self, contract: &ContractId) -> Option<Multiplier> {
        (contract.underlying() != UnderlyingId::Qqq).then(|| Multiplier::new(100))
    }

    fn time(&self, at: TsNs) -> String {
        format!("s{}", at.0)
    }

    fn time_with_ms(&self, at: TsNs) -> String {
        format!("ms{}", at.0)
    }

    fn zone(&self) -> ZoneName {
        "America/New_York".parse().unwrap()
    }

    /// A minute for each nanosecond. The clocks of Chicago are an hour behind.
    fn clock(&self, zone: &ZoneName, at: TsNs) -> Option<ClockTime> {
        let behind = match zone.to_string().as_str() {
            "America/Chicago" => 60,
            _ => 0,
        };
        u16::try_from(at.0 - behind)
            .ok()
            .map(ClockTime::from_minutes)
    }

    fn tick(&self, contract: &ContractId, at: Px) -> Option<Px> {
        let tick = if at < px(300) { 5 } else { 10 };
        self.multiplier(contract).map(|_| px(tick))
    }
}

pub(crate) const CALL: &str = "SPXW:SPX:20261112:5900:C";

pub(crate) fn px(cents: i64) -> Px {
    Px::from_micros(cents * 10_000)
}

pub(crate) fn usd(cents: i128) -> Money {
    Money::from_micros(cents * 10_000, CurrencyCode::Usd)
}

fn id(last: u8) -> [u8; 16] {
    let mut id = [0; 16];
    (id[6], id[8], id[15]) = (0x70, 0x80, last);
    id
}

pub(crate) fn trade_id(last: u8) -> TradeId {
    TradeId::from_bytes(id(last)).unwrap()
}

pub(crate) fn order_id(last: u8) -> OrderId {
    OrderId::from_bytes(id(last)).unwrap()
}

pub(crate) fn account(text: &str) -> AccountRef {
    text.parse().unwrap()
}

pub(crate) fn paper() -> AccountRef {
    account("ibkr:paper:DU1234567")
}

fn reason() -> ReasonRow {
    let evidence = json!({ "field": "limit_px", "problem": "no price" });
    ReasonRow {
        code: ReasonCode::InvalidShape,
        evidence: evidence.as_object().unwrap().clone(),
    }
}

/// So much of the call, bought at 4.00 with a target of 4.12, and covered.
fn share(qty: i64) -> ShareRow {
    ShareRow {
        exposure: ExposureKey {
            account: paper(),
            holding: Holding::Contract(CALL.parse().unwrap()),
        },
        open_qty: Qty::new(qty),
        avg_cost: Some(px(400)),
        protection: "COVERED".to_owned(),
        required: 4,
        working: 4,
        waits_for: None,
        failed: None,
        next_try: None,
        target: Some(px(412)),
        reconciling: false,
    }
}

pub(crate) fn row(last: u8, qty: i64) -> TradeRow {
    TradeRow {
        trade_id: trade_id(last),
        book: Book::Paper,
        account: paper(),
        continues: None,
        origin: TradeOrigin::Manual,
        policy: ManagementPolicy::SystemManaged,
        strategy: None,
        scanner: None,
        decision_id: None,
        decided: None,
        state: "OPEN".to_owned(),
        abandoned: None,
        shield: Some(Shield::Rapid),
        shield_state: Some(ShieldState::Armed),
        target_pct: None,
        config_version: 43,
        vix_at_entry: None,
        opened: Some(TsNs(70)),
        closed: None,
        share: Some(share(qty)),
        receipt: None,
    }
}

pub(crate) fn order(last: u8, trade: u8, role: OrderRole, mark: Option<OrderMark>) -> OrderRow {
    OrderRow {
        order_id: order_id(last),
        trade_id: trade_id(trade),
        book: Book::Paper,
        account: paper(),
        contract: CALL.parse().unwrap(),
        origin: TradeOrigin::Manual,
        role,
        mark,
        side: Side::Buy,
        qty: NonZeroU32::new(4).unwrap(),
        filled_qty: 1,
        limit_px: Some(px(412)),
        avg_px: None,
        created: TsNs(60),
        state: "ACKED".to_owned(),
        not_sent: None,
        reject: None,
        cancel_code: None,
        cancel_text: None,
        held: None,
        is_live: true,
    }
}

pub(crate) fn fill(native: &str, side: Side, qty: i64, cents: i64) -> ExecutionRow {
    ExecutionRow {
        key: ExecKey::new(paper(), native, NonZeroU32::MIN).unwrap(),
        order_id: None,
        trade_id: Some(trade_id(1)),
        native_contract: "SPXW  261112C05900000".to_owned(),
        contract: Some(CALL.parse().unwrap()),
        side,
        qty: Qty::new(qty),
        px: Some(px(cents)),
        at: TsNs(70),
        is_expiry: false,
    }
}

pub(crate) fn receipt(status: trading_types::ReceiptStatus, net: i128) -> ReceiptIssued {
    ReceiptIssued {
        receipt_id: ReceiptId::from_bytes(id(0x31)).unwrap(),
        trade_id: trade_id(1),
        status,
        figures: figures(net),
        account: paper(),
        book: Book::Paper,
        strategy: None,
        config_version: 43,
    }
}

fn figures(net: i128) -> trading_types::ReceiptFigures {
    trading_types::ReceiptFigures {
        lots: vec![trading_types::ReceiptLot {
            opened_by: ExecKey::new(paper(), "E1", NonZeroU32::MIN).unwrap(),
            closed_by: vec![ExecKey::new(paper(), "E2", NonZeroU32::MIN).unwrap()],
            qty: Qty::new(4),
            cost: px(400),
            exit_vwap: px(420),
            realized: usd(8_000),
            hold_s: 128,
        }],
        // Another one than that of the executions below, so that it is seen which one is shown.
        entry_vwap: Some(px(402)),
        exit_vwap: Some(px(420)),
        gross: usd(8_000),
        fees: usd(500),
        fees_estimated: usd(100),
        net: usd(net),
        returns: ReceiptReturn::OnPremium {
            premium: usd(160_000),
            net_pct: Some(Pct::from_micros(46_800)),
            gross_pct: Some(Pct::from_micros(50_000)),
        },
        first_entry_ts: TsNs(77),
        last_exit_ts: TsNs(99),
        cycle_hold_s: 128,
    }
}

/// The trades, each with one lot of what it holds at its mean price.
pub(crate) fn rows(trades: Vec<TradeRow>) -> Rows {
    let lots = trades.iter().filter_map(|row| {
        let share = row.share.as_ref()?;
        let qty = share.open_qty.get();
        Some((row.trade_id, vec![lot(qty, qty, share.avg_cost)]))
    });
    Rows {
        seq: 9,
        lots: lots.collect(),
        trades,
        ..Rows::default()
    }
}

/// So much was opened and is left, at this price.
fn lot(open: i64, remaining: i64, cost: Option<Px>) -> LotRow {
    LotRow {
        trade_id: trade_id(1),
        qty_open: Qty::new(open),
        qty_remaining: Qty::new(remaining),
        cost,
    }
}

/// The core says that all money of this account is in its books.
fn booked(accounts: &[AccountRef]) -> AccountView {
    AccountView {
        accounts: accounts.to_vec(),
        ..AccountView::default()
    }
}

fn seen<'a>(rows: &'a Rows, around: &'a Fake) -> Seen<'a> {
    Seen {
        rows,
        around,
        view: None,
    }
}

pub(crate) fn json(value: impl serde::Serialize) -> Value {
    serde_json::to_value(value).unwrap()
}

fn position(rows: &Rows, bid: Option<i64>) -> Value {
    json(seen(rows, &Fake(bid)).positions().unwrap())["positions"][0].clone()
}

pub(crate) fn usd_text(amount: &str) -> Value {
    json!({ "amount": amount, "currency": "USD" })
}

/// Whatever is compared, and where in the message it stands.
pub(crate) fn check(message: &Value, expected: &[(&str, Value)]) {
    for (path, value) in expected {
        let found = message.pointer(path);
        assert_eq!(found, Some(value), "{path} in {message:#}");
    }
}

#[test]
fn nothing_is_an_empty_list_and_no_error() {
    let rows = rows(vec![]);
    let around = Fake(None);
    let seen = seen(&rows, &around);
    assert_eq!(
        json(seen.trades().unwrap()),
        json!({ "trades": [], "more": false })
    );
    assert_eq!(json(seen.orders().unwrap()), json!({ "orders": [] }));
    assert_eq!(json(seen.receipts().unwrap()), json!({ "receipts": [] }));
    let protections = json!({ "protections": [] });
    assert_eq!(json(seen.protections().unwrap()), protections);
    assert!(seen.first_trade().unwrap().is_none());
    assert!(seen.study(None, None, None).unwrap().is_none());
    let positions = json(seen.positions().unwrap());
    let zero = usd_text("0.00");
    check(
        &positions,
        &[
            ("/positions", json!([])),
            ("/unassigned", json!([])),
            ("/totals/real/positions", json!(0)),
            ("/totals/real/cost", zero.clone()),
            ("/totals/dry_run/net_pnl", zero),
            ("/totals/real/reward_to_risk", Value::Null),
        ],
    );
}

#[test]
fn a_position_is_worth_what_a_sale_at_the_bid_would_bring() {
    let rows = rows(vec![row(1, 4)]);
    check(
        &position(&rows, Some(403)),
        &[
            ("/side", json!("LONG")),
            ("/contract/contract_id", json!(CALL)),
            ("/other_contract", Value::Null),
            ("/qty", json!("4")),
            ("/avg_cost", json!("4.00")),
            ("/cost", usd_text("1600.00")),
            ("/value", usd_text("1612.00")),
            ("/pnl", usd_text("12.00")),
            ("/pnl_pct", json!("0.0075")),
            ("/quote/ask", json!("4.13")),
            ("/target/px", json!("4.12")),
            ("/target/if_fills", usd_text("48.00")),
            ("/target/to_go", json!("0.09")),
            ("/target/progress", json!("0.25")),
            ("/opened", json!("s70")),
            ("/hard_stop_armed", json!(true)),
            ("/shield/state", json!("ARMED")),
            ("/shield/hard_stop_px", Value::Null),
            ("/exit", Value::Null),
            ("/entry_working", json!(false)),
        ],
    );
    check(&position(&rows, Some(390)), &[("/pnl", usd_text("-40.00"))]);
}

#[test]
fn without_a_bid_nothing_is_said_of_a_value() {
    let without = rows(vec![row(1, 4)]);
    let missing = [
        ("/value", Value::Null),
        ("/pnl", Value::Null),
        ("/pnl_pct", Value::Null),
        ("/target/to_go", Value::Null),
        ("/target/progress", Value::Null),
        ("/cost", usd_text("1600.00")),
        ("/target/if_fills", usd_text("48.00")),
    ];
    check(&position(&without, None), &missing);
    // Neither without its multiplier.
    let mut unknown = row(1, 4);
    let qqq = Holding::Contract("QQQ:QQQ:20261112:500:C".parse().unwrap());
    unknown.share.as_mut().unwrap().exposure.holding = qqq;
    let unknown = position(&rows(vec![unknown]), Some(403));
    let missing = [("/cost", Value::Null), ("/value", Value::Null)];
    check(&unknown, &missing);
    check(&unknown, &[("/target", Value::Null), ("/pnl", Value::Null)]);
}

/// It has no value at the bid, and no sum pretends that it cannot lose more than it cost.
#[test]
fn a_short_does_not_look_like_a_long() {
    let mut short = row(1, -4);
    short.share.as_mut().unwrap().target = None;
    let rows = rows(vec![short, row(2, 1)]);
    let around = Fake(Some(403));
    let positions = json(seen(&rows, &around).positions().unwrap());
    check(
        &positions,
        &[
            ("/positions/0/side", json!("SHORT")),
            ("/positions/0/qty", json!("4")),
            ("/positions/0/value", Value::Null),
            ("/positions/0/pnl", Value::Null),
            ("/positions/0/target", Value::Null),
            ("/positions/1/value", usd_text("403.00")),
            ("/totals/real/contracts", json!(5)),
            ("/totals/real/cost", Value::Null),
            ("/totals/real/value", Value::Null),
            ("/totals/real/net_pnl", Value::Null),
            ("/totals/real/max_loss", Value::Null),
            ("/totals/real/reward_to_risk", Value::Null),
        ],
    );
}

#[test]
fn delivered_shares_are_named_in_words_and_counted_one_by_one() {
    let mut shares = row(1, 100);
    shares.opened = None;
    let share = shares.share.as_mut().unwrap();
    share.exposure.holding = Holding::DeliveredStock(UnderlyingId::Spy);
    share.avg_cost = Some(px(50_300));
    share.target = None;
    let rows = rows(vec![shares]);
    // The trade says it too: without words nobody knows it from one without an order.
    let trade = json(seen(&rows, &Fake(None)).first_trade().unwrap());
    let words = json!("SPY shares that were delivered");
    check(
        &trade,
        &[("/contract", Value::Null), ("/other_contract", words)],
    );
    check(
        &position(&rows, Some(403)),
        &[
            ("/contract", Value::Null),
            ("/other_contract", json!("SPY shares that were delivered")),
            ("/cost", usd_text("50300.00")),
            ("/quote/bid", Value::Null),
            ("/value", Value::Null),
            ("/opened", json!("s0")),
        ],
    );
}

/// 1.00 and twice 1.01 are 302.00 together. Their mean price is rounded, and it would say 302.0001.
#[test]
fn the_money_of_a_position_comes_from_its_lots_and_not_from_the_mean_price() {
    let mut trade = row(1, 3);
    let share = trade.share.as_mut().unwrap();
    (share.avg_cost, share.target) = (Some(Px::from_micros(1_006_667)), Some(px(110)));
    let mut rows = rows(vec![trade]);
    // What is sold again counts no more.
    let lots = vec![
        lot(5, 0, None),
        lot(1, 1, Some(px(100))),
        lot(4, 2, Some(px(101))),
    ];
    rows.lots.insert(trade_id(1), lots);
    let positions = json(seen(&rows, &Fake(Some(102))).positions().unwrap());
    check(
        &positions,
        &[
            ("/positions/0/avg_cost", json!("1.006667")),
            ("/positions/0/cost", usd_text("302.00")),
            ("/positions/0/value", usd_text("306.00")),
            ("/positions/0/pnl", usd_text("4.00")),
            ("/positions/0/pnl_pct", json!("0.0132")),
            ("/positions/0/target/if_fills", usd_text("28.00")),
            ("/totals/real/cost", usd_text("302.00")),
            ("/totals/real/max_loss", usd_text("302.00")),
            ("/totals/real/net_pnl", usd_text("4.00")),
            ("/totals/real/if_targets_fill", usd_text("28.00")),
        ],
    );
}

/// ADR-0052: the ledger has a mean price for the target and the stops then, and no cost.
#[test]
fn a_position_with_a_lot_without_a_price_has_no_money() {
    let mut rows = rows(vec![row(1, 4)]);
    let of = |lots: Vec<LotRow>| BTreeMap::from([(trade_id(1), lots)]);
    let priced = || lot(3, 3, Some(px(400)));
    // The second one: the lots are not those of what is held.
    for lots in [vec![priced(), lot(1, 1, None)], vec![priced()], vec![]] {
        rows.lots = of(lots);
        let positions = json(seen(&rows, &Fake(Some(403))).positions().unwrap());
        check(
            &positions,
            &[
                ("/positions/0/avg_cost", json!("4.00")),
                ("/positions/0/cost", Value::Null),
                ("/positions/0/value", usd_text("1612.00")),
                ("/positions/0/pnl", Value::Null),
                ("/positions/0/target", Value::Null),
                ("/totals/real/max_loss", Value::Null),
                ("/totals/real/net_pnl", Value::Null),
                ("/totals/real/if_targets_fill", Value::Null),
            ],
        );
    }
}

/// REQ-ACC-012: of an execution that two trades share each has its own lot.
#[test]
fn a_trade_has_the_quantity_and_the_price_of_its_own_lots() {
    let mut rows = rows(vec![row(1, 0), row(2, 2)]);
    let (four, five) = (Some(px(400)), Some(px(500)));
    for (lots, qty, entry) in [
        (vec![lot(10, 0, four)], "10", json!("4.00")),
        (vec![lot(3, 0, four), lot(1, 0, five)], "4", json!("4.25")),
        (vec![lot(-2, 0, four)], "2", json!("4.00")),
        // An execution that the venue took back has opened nothing.
        (vec![lot(2, 0, four), lot(0, 0, None)], "2", json!("4.00")),
        // Neither of these has one price at which the trade was opened.
        (vec![lot(3, 0, four), lot(1, 0, None)], "4", Value::Null),
        (vec![lot(3, 0, four), lot(-1, 0, five)], "4", Value::Null),
        (vec![], "0", Value::Null),
    ] {
        rows.lots.insert(trade_id(1), lots);
        let trade = json(seen(&rows, &Fake(None)).first_trade().unwrap());
        check(&trade, &[("/qty", json!(qty)), ("/entry_px", entry)]);
    }
}

/// Without that, a page would read "no exit was decided" where nobody has said it yet.
#[test]
fn a_view_knows_the_rows_when_it_has_every_trade_that_its_accounts_hold() {
    let mut elsewhere = row(3, 1);
    elsewhere.account = account("ibkr:live:U1234567");
    let rows = rows(vec![row(1, 4), row(2, 0), elsewhere]);
    let mut view = booked(&[paper()]);
    assert!(!rows.are_known_to(&view));
    view.positions.insert(trade_id(1), LivePosition::default());
    assert!(rows.are_known_to(&view));
    view.accounts.push(account("ibkr:live:U1234567"));
    assert!(!rows.are_known_to(&view));
}

/// The core has no exit for delivered shares, so its view never names them.
#[test]
fn an_option_is_served_beside_delivered_shares() {
    let mut shares = row(2, 100);
    let share = shares.share.as_mut().unwrap();
    share.exposure.holding = Holding::DeliveredStock(UnderlyingId::Spy);
    share.target = None;
    let rows = rows(vec![row(1, 4), shares]);
    let mut view = booked(&[paper()]);
    assert!(!rows.are_known_to(&view));
    let live = LivePosition {
        hard_stop_px: Some(px(300)),
        ..LivePosition::default()
    };
    view.positions.insert(trade_id(1), live);
    assert!(rows.are_known_to(&view));
    let around = Fake(Some(403));
    let mut seen = seen(&rows, &around);
    seen.view = Some(&view);
    let found = json(seen.positions().unwrap());
    let words = json!("SPY shares that were delivered");
    assert_eq!(found["positions"].as_array().unwrap().len(), 2);
    let positions = found["positions"].as_array().unwrap();
    let of = |is_option: bool| {
        let mut all = positions.iter();
        all.find(|it| it["contract"].is_null() != is_option)
            .unwrap()
    };
    check(
        of(true),
        &[
            ("/contract/contract_id", json!(CALL)),
            ("/exit", Value::Null),
        ],
    );
    check(
        of(false),
        &[
            ("/other_contract", words),
            ("/qty", json!("100")),
            ("/exit", Value::Null),
        ],
    );
}

/// A quote that no other one follows is shown as young until somebody says that it is not.
#[test]
fn the_contracts_whose_quote_is_too_old_are_those_that_a_page_shows() {
    let mut rows = rows(vec![row(1, 4)]);
    let around = Fake(Some(403));
    let call: ContractId = CALL.parse().unwrap();
    // The quote of `Fake` is 5 ms old.
    for (max_age_ms, old) in [(4, vec![call.clone()]), (5, vec![]), (6, vec![])] {
        assert_eq!(seen(&rows, &around).too_old(max_age_ms), old);
    }
    assert_eq!(seen(&rows, &Fake(None)).too_old(0), []);
    rows.trades = vec![row(1, 0)];
    assert_eq!(seen(&rows, &around).too_old(4), []);
    rows.recent = vec![order(11, 1, OrderRole::Entry, None)];
    assert_eq!(seen(&rows, &around).too_old(4), [call]);
}

/// The books are two figures, and real money of the environment that is not in force is in none.
#[test]
fn the_books_never_flow_into_one_figure() {
    let mut dry = row(2, 2);
    (dry.book, dry.account) = (Book::Dry, account("sim:paper:DRY1"));
    let mut live = row(3, 7);
    (live.book, live.account) = (Book::Live, account("ibkr:live:U1234567"));
    let mut without_target = row(4, 1);
    let share = without_target.share.as_mut().unwrap();
    (share.target, share.working) = (None, 9);
    let mut with_a_gap = row(1, 4);
    with_a_gap.share.as_mut().unwrap().working = 3;
    let mut rows = rows(vec![with_a_gap, dry, live, without_target, row(5, 0)]);
    let mut ended = order(12, 1, OrderRole::Entry, None);
    ended.is_live = false;
    rows.recent = vec![order(11, 1, OrderRole::Entry, None), ended];
    let around = Fake(Some(403));
    let positions = json(seen(&rows, &around).positions().unwrap());
    assert_eq!(positions["positions"].as_array().unwrap().len(), 4);
    check(
        &positions,
        &[
            ("/totals/real/positions", json!(2)),
            ("/totals/real/working_orders", json!(1)),
            ("/totals/real/contracts", json!(5)),
            ("/totals/real/covered", json!(4)),
            ("/totals/real/cost", usd_text("2000.00")),
            ("/totals/real/value", usd_text("2015.00")),
            ("/totals/real/net_pnl", usd_text("15.00")),
            ("/totals/real/if_targets_fill", usd_text("48.00")),
            ("/totals/real/max_loss", usd_text("2000.00")),
            ("/totals/real/reward_to_risk", json!("0.024")),
            ("/totals/dry_run/positions", json!(1)),
            ("/totals/dry_run/working_orders", json!(0)),
            ("/totals/dry_run/cost", usd_text("800.00")),
        ],
    );
}

#[test]
fn a_hard_stop_is_armed_only_while_the_shield_watches() {
    use ManagementPolicy::{ProtectionOnly, SystemManaged, UserManaged};
    let armed = Some(ShieldState::Armed);
    for (policy, shield, state, expected) in [
        (SystemManaged, Some(Shield::Rapid), armed, true),
        (ProtectionOnly, Some(Shield::Rapid), armed, true),
        (UserManaged, Some(Shield::Rapid), armed, false),
        (SystemManaged, None, armed, false),
        (SystemManaged, Some(Shield::Rapid), None, false),
        (
            SystemManaged,
            Some(Shield::Rapid),
            Some(ShieldState::Exiting),
            false,
        ),
    ] {
        let mut trade = row(1, 4);
        (trade.policy, trade.shield, trade.shield_state) = (policy, shield, state);
        let position = position(&rows(vec![trade]), None);
        check(&position, &[("/hard_stop_armed", json!(expected))]);
        let has_shield = shield.is_some() && state.is_some();
        assert_eq!(position["shield"].is_object(), has_shield);
    }
}

#[test]
fn what_only_the_core_knows_stands_beside_the_rows() {
    let mut rows = rows(vec![row(1, 4)]);
    rows.unassigned = vec![
        fill("E7", Side::Sell, 4, 390),
        fill("E8", Side::Buy, 3, 390),
    ];
    let exit = LiveExit {
        ladder: LadderState::At(LadderStep::Rung1),
        reason: OrderMark::HardStop,
        round: NonZeroU32::new(2).unwrap(),
        waits_for: None,
        only_owner_can_end: false,
        position_unconfirmed: false,
        next_try: Some(TsNs(80)),
        stop_stands: true,
    };
    let live = LivePosition {
        hard_stop_px: Some(px(340)),
        next: Some((OrderMark::TimeStopProfitLock, Some(TsNs(52_900_000_000)))),
        exit: Some(exit),
        hand_back: Some(Some(OrderMark::MaxHold)),
    };
    let left = NonZeroU32::new(1).unwrap();
    let view = AccountView {
        seq: 9,
        positions: BTreeMap::from([(trade_id(1), live)]),
        unassigned: vec![(rows.unassigned[0].key.clone(), left)],
        ..booked(&[paper()])
    };
    let around = Fake(Some(403));
    let mut seen = seen(&rows, &around);
    let before = json(seen.positions().unwrap());
    check(
        &before,
        &[
            ("/unassigned/0/qty", json!("4")),
            // Nobody knows it, and that is not "nothing would be sold".
            ("/positions/0/hand_back", Value::Null),
            ("/unassigned/0/trades/0", json(Id(trade_id(1)))),
            ("/unassigned/1/side", json!("BUY")),
            ("/unassigned/1/trades", json!([])),
        ],
    );
    seen.view = Some(&view);
    let with = json(seen.positions().unwrap());
    check(
        &with,
        &[
            ("/positions/0/shield/hard_stop_px", json!("3.40")),
            (
                "/positions/0/shield/next/rule",
                json!("TIME_STOP_PROFIT_LOCK"),
            ),
            ("/positions/0/shield/next/due_in_s", json!(42)),
            ("/positions/0/exit/step", json!("RUNG1")),
            ("/positions/0/exit/round", json!(2)),
            ("/positions/0/exit/reason", json!("HARD_STOP")),
            ("/positions/0/exit/next_try", json!("s80")),
            ("/positions/0/exit/stop_stands", json!(true)),
            ("/positions/0/hand_back/due", json!("MAX_HOLD")),
            ("/unassigned/0/qty", json!("1")),
        ],
    );
    assert_eq!(with["unassigned"].as_array().unwrap().len(), 1);
}

/// A sale can belong only to a trade that holds this contract in this account.
#[test]
fn a_sale_without_a_trade_names_the_trades_that_can_own_it() {
    let mut other_account = row(3, 4);
    let theirs = account("ibkr:paper:DU7654321");
    other_account.share.as_mut().unwrap().exposure.account = theirs;
    let mut other_contract = row(4, 4);
    let put = Holding::Contract("SPXW:SPX:20261112:5900:P".parse().unwrap());
    other_contract.share.as_mut().unwrap().exposure.holding = put;
    let trades = vec![row(1, 4), row(2, 1), other_account, other_contract];
    let mut rows = rows([trades, vec![row(5, -4), row(6, 0)]].concat());
    let mut unknown = fill("E8", Side::Sell, 1, 390);
    unknown.contract = None;
    let mut corrected_to_nothing = fill("E9", Side::Sell, 0, 390);
    corrected_to_nothing.px = None;
    rows.unassigned = vec![
        fill("E7", Side::Sell, 1, 390),
        unknown,
        corrected_to_nothing,
    ];
    let positions = json(seen(&rows, &Fake(None)).positions().unwrap());
    let both = json!([json(Id(trade_id(1))), json(Id(trade_id(2)))]);
    check(
        &positions,
        &[
            ("/unassigned/0/trades", both),
            ("/unassigned/0/px", json!("3.90")),
            ("/unassigned/1/trades", json!([])),
            ("/unassigned/1/contract", Value::Null),
            (
                "/unassigned/1/other_contract",
                json!("SPXW  261112C05900000"),
            ),
        ],
    );
    assert_eq!(positions["unassigned"].as_array().unwrap().len(), 2);
}

#[test]
fn an_order_says_what_it_can_still_cost_only_while_nobody_knows_its_end() {
    for (state, is_unknown) in [
        ("CREATED", false),
        ("NOT_SENT", false),
        ("SUBMITTING", false),
        ("ACKED", false),
        ("PARTIAL", false),
        ("FILLED", false),
        ("REJECTED", false),
        ("CANCEL_PENDING", false),
        ("CANCELLED", false),
        ("REPLACE_PENDING", false),
        ("EXPIRED", false),
        ("UNKNOWN", true),
        ("UNKNOWN_OWNER_ACKNOWLEDGED", true),
        ("OFF_PLATFORM_RESOLVED", true),
        ("NOT_ACCEPTED", false),
    ] {
        let mut rows = rows(vec![row(1, 4)]);
        let mut entry = order(11, 1, OrderRole::Entry, None);
        (entry.state, entry.held) = (state.to_owned(), Some(usd(164_800)));
        rows.recent = vec![entry];
        let orders = json(seen(&rows, &Fake(Some(403))).orders().unwrap());
        let worst = match is_unknown {
            true => usd_text("1648.00"),
            false => Value::Null,
        };
        let state = json!(state);
        let expected = [("/orders/0/worst_case", worst), ("/orders/0/state", state)];
        check(&orders, &expected);
    }
}

/// 19 §4 (ADR-0060): an order says who placed it, by the origin of its trade, also while its trade
/// holds nothing yet.
#[test]
fn t_api_150_an_order_says_the_origin_of_its_trade() {
    for (origin, word) in [
        (TradeOrigin::Strategy, "STRATEGY"),
        (TradeOrigin::Manual, "MANUAL"),
        (TradeOrigin::External, "EXTERNAL"),
    ] {
        let mut rows = rows(Vec::new());
        let mut entry = order(11, 1, OrderRole::Entry, None);
        entry.origin = origin;
        rows.recent = vec![entry];
        let orders = json(seen(&rows, &Fake(Some(403))).orders().unwrap());
        check(&orders, &[("/orders/0/origin", json!(word))]);
    }
}
#[test]
fn an_order_says_how_far_its_limit_is_over_the_entry() {
    let mut rows = rows(vec![row(1, 4)]);
    let lots = vec![lot(3, 3, Some(px(400))), lot(1, 1, Some(px(404)))];
    rows.lots = BTreeMap::from([(trade_id(1), lots)]);
    let target = Some(OrderMark::FillProtection);
    let mut without = order(12, 2, OrderRole::Exit, Some(OrderMark::OwnerFlatten));
    without.limit_px = None;
    without.reject = Some(RejectRow {
        reason: reason(),
        class: Some(RejectClass::Permanent),
        venue_text: None,
    });
    rows.recent = vec![order(11, 1, OrderRole::Protect, target), without];
    let around = Fake(Some(403));
    let seen = seen(&rows, &around);
    let orders = json(seen.orders().unwrap());
    check(
        &orders,
        &[
            ("/orders/0/role", json!("PROTECT")),
            ("/orders/0/reason", json!("FILL_PROTECTION")),
            ("/orders/0/limit_px", json!("4.12")),
            ("/orders/0/entry_px", json!("4.01")),
            ("/orders/0/over_entry_pct", json!("0.0274")),
            ("/orders/0/filled_qty", json!("1")),
            ("/orders/0/created", json!("s60")),
            ("/orders/0/reject", Value::Null),
            ("/orders/1/role", json!("EXIT")),
            ("/orders/1/entry_px", Value::Null),
            ("/orders/1/over_entry_pct", Value::Null),
            ("/orders/1/reject/reason_code", json!("INVALID_SHAPE")),
        ],
    );
    assert_eq!(json(seen.orders().unwrap()), orders);
}

#[test]
fn what_no_build_writes_is_an_error_and_no_guess() {
    let around = Fake(None);
    let mut state = row(1, 4);
    state.state = "ELSE".to_owned();
    let trades = rows(vec![state]);
    assert!(seen(&trades, &around).trades().is_err());
    let mut protection = row(1, 4);
    protection.share.as_mut().unwrap().protection = "ELSE".to_owned();
    let positions = rows(vec![protection]);
    assert!(seen(&positions, &around).positions().is_err());
    assert!(seen(&positions, &around).protections().is_err());
    let mut orders = rows(vec![]);
    orders.recent = vec![order(11, 1, OrderRole::Protect, None)];
    assert!(seen(&orders, &around).orders().is_err());
    let mut other = order(11, 1, OrderRole::Entry, None);
    other.state = "ELSE".to_owned();
    orders.recent = vec![other];
    assert!(seen(&orders, &around).orders().is_err());
    let mut spread = receipt(trading_types::ReceiptStatus::Final, 7_500);
    spread.figures.returns = ReceiptReturn::OnRisk {
        max_loss: usd(1),
        net_pct: None,
        credit_captured_pct: None,
        on_credit_pct: None,
    };
    let mut trade = row(1, 0);
    trade.receipt = Some(spread);
    let receipts = rows(vec![trade]);
    assert!(seen(&receipts, &around).receipts().is_err());
    assert!(seen(&receipts, &around).trades().is_err());
}

#[test]
fn the_protection_says_what_stands_in_its_way() {
    let failed = order(21, 1, OrderRole::Protect, Some(OrderMark::FillProtection));
    let failed = OrderRow {
        reject: Some(RejectRow {
            reason: reason(),
            class: None,
            venue_text: None,
        }),
        ..failed
    };
    for (state, path, value) in [
        ("NONE", "/state", json!("NONE")),
        (
            "OBLIGATED",
            "/waits_for/reason_code",
            json!("INVALID_SHAPE"),
        ),
        ("PLACING", "/state", json!("PLACING")),
        ("COVERED", "/state", json!("COVERED")),
        ("GAP", "/waits_for/reason_code", json!("INVALID_SHAPE")),
        ("REPLACING", "/state", json!("REPLACING")),
        ("OVERLAP_DETECTED", "/state", json!("OVERLAP_DETECTED")),
        ("SLOW_RETRY", "/next_try", json!("s99")),
        ("SLOW_RETRY", "/class", json!("UNCLASSIFIED")),
        (
            "CANNOT_PLACE",
            "/reject/reason_code",
            json!("INVALID_SHAPE"),
        ),
        ("EXIT_MODE", "/state", json!("EXIT_MODE")),
    ] {
        let mut trade = row(1, 4);
        let share = trade.share.as_mut().unwrap();
        state.clone_into(&mut share.protection);
        share.waits_for = Some(reason());
        (share.failed, share.next_try) = (Some(order_id(21)), Some(TsNs(99)));
        (share.required, share.working) = (4, 3);
        let mut rows = rows(vec![trade, row(2, 0)]);
        let missing = matches!(state, "SLOW_RETRY" | "CANNOT_PLACE");
        assert_eq!(seen(&rows, &Fake(None)).protections().is_err(), missing);
        rows.orders = BTreeMap::from([(trade_id(1), vec![failed.clone()])]);
        let all = json(seen(&rows, &Fake(None)).protections().unwrap());
        let all = all["protections"].as_array().unwrap();
        assert_eq!(all.len(), 2);
        let expected = [
            (path, value),
            ("/state", json!(state)),
            ("/required", json!("4")),
            ("/working", json!("3")),
        ];
        check(&all[0], &expected);
        check(&position(&rows, None)["protection"], &expected);
    }
}

/// The sell that failed need not have been rejected: Intellect can have kept it back, and the venue
/// can have ended it. No pause between slow tries has a value yet, so no time is known (ADR-0057).
#[test]
fn a_slow_retry_says_why_whoever_ended_the_sell_and_names_no_time_that_is_not_set() {
    let sell = order(21, 1, OrderRole::Protect, Some(OrderMark::FillProtection));
    let of = |state: &str| OrderRow {
        state: state.to_owned(),
        ..sell.clone()
    };
    let words = Some(VenueText("price check".to_owned()));
    let kept_back = OrderRow {
        not_sent: Some(reason()),
        ..of("NOT_SENT")
    };
    let cancelled = OrderRow {
        cancel_code: Some("202".to_owned()),
        cancel_text: words,
        ..of("CANCELLED")
    };
    for (sell, code, venue_code, text) in [
        (kept_back, "INVALID_SHAPE", None, None),
        (
            cancelled,
            "VENUE_REJECTED",
            Some("202"),
            Some("price check"),
        ),
        (of("EXPIRED"), "VENUE_REJECTED", Some("none"), None),
    ] {
        let mut trade = row(1, 4);
        let share = trade.share.as_mut().unwrap();
        "SLOW_RETRY".clone_into(&mut share.protection);
        (share.failed, share.next_try) = (Some(order_id(21)), None);
        let mut rows = rows(vec![trade]);
        rows.orders = BTreeMap::from([(trade_id(1), vec![sell])]);
        let shown = position(&rows, None)["protection"].take();
        let expected = [
            ("/reject/reason_code", json!(code)),
            ("/reject/venue_text", json!(text)),
            ("/class", json!("UNCLASSIFIED")),
            ("/next_try", Value::Null),
            ("/next_try_ts_ns", Value::Null),
        ];
        check(&shown, &expected);
        if let Some(venue_code) = venue_code {
            let message = shown["reject"]["message"].as_str().unwrap();
            assert!(
                message.contains(&format!("(code {venue_code})")),
                "{message}"
            );
        }
    }
    // One that still works has not failed.
    let mut trade = row(1, 4);
    let share = trade.share.as_mut().unwrap();
    "SLOW_RETRY".clone_into(&mut share.protection);
    share.failed = Some(order_id(21));
    let mut rows = rows(vec![trade]);
    rows.orders = BTreeMap::from([(trade_id(1), vec![sell])]);
    assert!(seen(&rows, &Fake(None)).protections().is_err());
}

/// A page never shows it as an entry or an exit (19 §4), and it counts as neither.
#[test]
fn an_order_whose_purpose_nobody_knows_is_shown_as_that() {
    let mut rows = rows(vec![row(1, 4)]);
    let imported = order(11, 1, OrderRole::Unknown, None);
    rows.recent = vec![imported.clone()];
    rows.orders = BTreeMap::from([(trade_id(1), vec![imported])]);
    let orders = json(seen(&rows, &Fake(None)).orders().unwrap());
    check(&orders, &[("/orders/0/role", json!("UNKNOWN"))]);
    assert_eq!(orders.pointer("/orders/0/reason"), None);
    assert_eq!(position(&rows, None)["entry_working"], json!(false));
}

/// Bought in two parts, sold by a stop.
fn whole() -> Rows {
    let mut trade = row(1, 0);
    trade.state = "CLOSED_FINAL".to_owned();
    trade.closed = Some(TsNs(99));
    trade.receipt = Some(receipt(trading_types::ReceiptStatus::Final, 7_500));
    let mut rows = rows(vec![trade]);
    let sold = ExecutionRow {
        order_id: Some(order_id(12)),
        ..fill("E3", Side::Sell, 4, 420)
    };
    let fills = [fill("E1", Side::Buy, 3, 400), fill("E2", Side::Buy, 1, 404)];
    let fills = [&fills[..], &[sold]].concat();
    rows.executions = BTreeMap::from([(trade_id(1), fills)]);
    let lots = vec![lot(3, 0, Some(px(400))), lot(1, 0, Some(px(404)))];
    rows.lots = BTreeMap::from([(trade_id(1), lots)]);
    let orders = vec![
        order(11, 1, OrderRole::Entry, None),
        order(12, 1, OrderRole::Exit, Some(OrderMark::HardStop)),
    ];
    rows.orders = BTreeMap::from([(trade_id(1), orders)]);
    rows.delays = BTreeMap::from([(trade_id(1), 250)]);
    rows
}

#[test]
fn a_closed_trade_has_the_figures_of_its_receipt() {
    let rows = whole();
    let around = Fake(None);
    let trade = json(seen(&rows, &around).first_trade().unwrap().unwrap());
    check(
        &trade,
        &[
            ("/state", json!("CLOSED_FINAL")),
            ("/qty", json!("4")),
            ("/entry_px", json!("4.02")),
            ("/exit_px", json!("4.20")),
            ("/exit_reason", json!("HARD_STOP")),
            ("/hold_s", json!(128)),
            ("/signal_to_fill_ms", json!(250)),
            ("/net", usd_text("75.00")),
            ("/return_on_premium_pct", json!("0.0468")),
            ("/closed", json!("s99")),
            ("/strategy", Value::Null),
            ("/receipt/status", json!("FINAL")),
        ],
    );
    let again = json(seen(&rows, &around).trades().unwrap());
    assert_eq!(again["trades"][0], trade);
}

#[test]
fn a_void_receipt_says_nothing_of_how_a_trade_went() {
    let mut rows = whole();
    let void = receipt(trading_types::ReceiptStatus::Void, 7_500);
    rows.trades[0].receipt = Some(void);
    let trade = json(seen(&rows, &Fake(None)).first_trade().unwrap());
    check(
        &trade,
        &[
            ("/net", Value::Null),
            ("/exit_px", Value::Null),
            ("/hold_s", Value::Null),
            ("/return_on_premium_pct", Value::Null),
            ("/entry_px", json!("4.01")),
            ("/receipt/status", json!("VOID")),
        ],
    );
}

#[test]
fn a_revised_receipt_shows_the_figures_before_it() {
    let mut rows = whole();
    let before = Box::new(figures(9_900));
    let status = trading_types::ReceiptStatus::Revised {
        correction: NonZeroU32::MIN,
        before,
    };
    rows.trades[0].receipt = Some(receipt(status, 7_500));
    let receipts = json(seen(&rows, &Fake(None)).receipts().unwrap());
    check(
        &receipts,
        &[
            ("/receipts/0/revision", json!(2)),
            ("/receipts/0/figures/net", usd_text("75.00")),
            ("/receipts/0/figures/premium", usd_text("1600.00")),
            ("/receipts/0/figures/gross", usd_text("80.00")),
            ("/receipts/0/figures/fees", usd_text("5.00")),
            ("/receipts/0/figures/fees_estimated", usd_text("1.00")),
            ("/receipts/0/figures/lots/0/opened_by", json!("E1")),
            ("/receipts/0/figures/lots/0/closed_by", json!(["E2"])),
            ("/receipts/0/figures/first_entry", json!("s77")),
        ],
    );
    let earlier = [("/receipts/0/before/net", usd_text("99.00"))];
    check(&receipts, &earlier);
}

#[test]
fn the_reason_of_an_exit_is_that_of_the_order_that_closed_the_trade() {
    let (buy, sell) = (Side::Buy, Side::Sell);
    let by = |order: u8, fill: ExecutionRow| ExecutionRow {
        order_id: Some(order_id(order)),
        ..fill
    };
    let expiry = ExecutionRow {
        is_expiry: true,
        ..fill("X", sell, 1, 0)
    };
    let bought = || fill("E1", buy, 4, 400);
    let orders = [
        order(12, 1, OrderRole::Exit, Some(OrderMark::HardStop)),
        order(13, 1, OrderRole::Protect, Some(OrderMark::FillProtection)),
    ];
    let stop = Some(OrderMark::HardStop);
    let target = Some(OrderMark::FillProtection);
    for (fills, expected) in [
        (vec![], None),
        (vec![bought()], None),
        (vec![bought(), by(12, fill("E2", sell, 4, 410))], stop),
        (
            vec![
                bought(),
                by(12, fill("E2", sell, 1, 410)),
                by(13, fill("E3", sell, 3, 412)),
            ],
            target,
        ),
        // A sale that a correction took back has closed nothing.
        (
            vec![
                bought(),
                by(12, fill("E2", sell, 4, 410)),
                by(13, fill("E3", sell, 0, 412)),
            ],
            stop,
        ),
        // The rest ended at its expiry, or by a sale outside Intellect.
        (
            vec![bought(), by(12, fill("E2", sell, 3, 410)), expiry.clone()],
            None,
        ),
        (vec![bought(), fill("E2", sell, 4, 410)], None),
        (vec![bought(), by(14, fill("E2", sell, 4, 410))], None),
    ] {
        assert_eq!(exit_mark(&fills, &orders), expected, "{fills:?}");
    }
    let mut rows = whole();
    rows.trades[0].share = Some(share(1));
    let trade = json(seen(&rows, &Fake(None)).first_trade().unwrap());
    check(&trade, &[("/exit_reason", Value::Null)]);
}

#[test]
fn a_filter_asks_for_the_side_and_the_result() {
    for (net, expected) in [
        (1, TradeResult::Win),
        (0, TradeResult::Flat),
        (-1, TradeResult::Loss),
    ] {
        let mut trade = row(1, 0);
        trade.receipt = Some(receipt(trading_types::ReceiptStatus::Provisional, net));
        assert_eq!(result_of(&trade), Some(expected));
        trade.receipt = Some(receipt(trading_types::ReceiptStatus::Void, net));
        assert_eq!(result_of(&trade), None);
    }
    let mut trade = row(1, 4);
    assert_eq!(side_of(&trade), Some(OptionSide::Call));
    trade.share = None;
    assert_eq!(side_of(&trade), None);
}

#[test]
fn a_share_has_two_decimals_of_a_percent() {
    for (part, whole, expected) in [
        (1, 3, Some(333_300)),
        (2, 3, Some(666_700)),
        (-2, 3, Some(-666_700)),
        (1, 20_000, Some(100)),
        (-1, 20_000, Some(-100)),
        (1, 20_001, Some(0)),
        (3, 2, Some(1_500_000)),
        (1, 0, None),
        (i128::MAX, 1, None),
    ] {
        let expected = expected.map(Pct::from_micros);
        assert_eq!(percent(part, whole), expected, "{part}/{whole}");
    }
}

#[test]
fn a_study_has_the_fills_and_no_expiry() {
    let mut rows = whole();
    let expiry = ExecutionRow {
        is_expiry: true,
        at: TsNs(500),
        ..fill("X", Side::Sell, 1, 0)
    };
    let fills = rows.executions.get_mut(&trade_id(1)).unwrap();
    fills[2].at = TsNs(90);
    fills.push(expiry);
    // The ledger books nothing at a price below zero, so it is no price here.
    fills.push(fill("E4", Side::Sell, 1, -100));
    fills[4].at = TsNs(90);
    let around = Fake(None);
    let study = seen(&rows, &around).study(Some(VogOutcome::Go), Some("x".to_owned()), None);
    let study = json(study.unwrap().unwrap());
    assert_eq!(study["fills"].as_array().unwrap().len(), 3);
    check(
        &study,
        &[
            ("/fills/0/at", json!("ms70")),
            ("/fills/2/side", json!("SELL")),
            ("/fills/2/px", json!("4.20")),
            ("/fills/0/instrument_px", Value::Null),
            ("/vog", json!("GO")),
            ("/currency", json!("USD")),
            ("/time_zone", json!("America/New_York")),
            ("/trigger", json!("x")),
            ("/charts", Value::Null),
        ],
    );
    let (contract, window) = studied(&rows).unwrap();
    assert_eq!(contract.to_string(), CALL);
    assert_eq!(window, [TsNs(70), TsNs(90)]);
}

#[test]
fn a_card_has_what_the_day_brought_and_what_is_open() {
    let other = || account("tastytrade:paper:5WT00001");
    let mut dry = row(2, 2);
    dry.book = Book::Dry;
    let mut second = row(3, 1);
    second.account = other();
    let mut rows = rows(vec![row(1, 4), dry, second]);
    let second = rows.trades.pop().unwrap();
    rows.realized = vec![
        (account("ibkr:live:U1234567"), false, usd(5)),
        (paper(), true, usd(9_900)),
        (paper(), false, usd(-2_000)),
    ];
    let view = booked(&[paper(), other()]);
    let cards = |rows: &Rows, bid, view: Option<&AccountView>| {
        let around = Fake(bid);
        let seen = Seen {
            view,
            ..seen(rows, &around)
        };
        json(seen.portfolio())
    };
    let found = cards(&rows, Some(403), Some(&view));
    assert_eq!(found["cards"].as_array().unwrap().len(), 2, "{found:#}");
    check(
        &found,
        &[
            ("/cards/0/venue", json!("ibkr")),
            ("/cards/0/account/positions", json!(1)),
            ("/cards/0/account/today_pnl", usd_text("-8.00")),
            ("/cards/0/account/balance", Value::Null),
            ("/cards/1/venue", json!("tastytrade")),
            ("/cards/1/account", Value::Null),
        ],
    );
    let unknown = [("/cards/0/account/today_pnl", Value::Null)];
    check(&cards(&rows, None, Some(&view)), &unknown);

    // A second account has its own card, and nothing of it is in the first one.
    rows.trades.push(second);
    let found = cards(&rows, Some(403), Some(&view));
    let of_second = [
        ("/cards/1/account/positions", json!(1)),
        ("/cards/1/account/today_pnl", usd_text("3.00")),
    ];
    check(
        &found,
        &[
            ("/cards/0/account/positions", json!(1)),
            ("/cards/0/account/today_pnl", usd_text("-8.00")),
        ],
    );
    check(&found, &of_second);

    // A sale whose money is not in the books is in no sum, so nobody knows what the day brought.
    let missing = AccountView {
        unbooked: vec![paper()],
        ..view
    };
    let found = cards(&rows, Some(403), Some(&missing));
    check(&found, &unknown);
    check(&found, &of_second);
    // Neither while the core has said nothing of the account.
    check(&cards(&rows, Some(403), None), &unknown);
    let of_other = booked(&[other()]);
    check(&cards(&rows, Some(403), Some(&of_other)), &unknown);
}

/// Neither book is in the other, and an account of the other environment is in none.
#[test]
fn the_day_on_the_dashboard_counts_each_book_by_itself() {
    let real = || account("ibkr:live:U1234567");
    let mut open = row(2, 1);
    open.share.as_mut().unwrap().protection = "GAP".to_owned();
    let (mut dry, mut live) = (row(3, 2), row(4, 7));
    dry.book = Book::Dry;
    (live.book, live.account) = (Book::Live, real());
    let mut rows = rows(vec![row(1, 4), open, dry, live, row(5, 0)]);
    let working = |last, book, account, is_live| OrderRow {
        book,
        account,
        is_live,
        ..order(last, 1, OrderRole::Protect, None)
    };
    rows.recent = vec![
        working(11, Book::Paper, paper(), true),
        working(12, Book::Paper, paper(), true),
        working(13, Book::Paper, paper(), false),
        working(14, Book::Dry, paper(), true),
        working(15, Book::Live, real(), true),
    ];
    rows.realized = vec![
        (real(), false, usd(5)),
        (paper(), true, usd(9_900)),
        (paper(), false, usd(-2_000)),
    ];
    let view = booked(&[paper(), real()]);
    let around = Fake(Some(403));
    let mut seen = seen(&rows, &around);
    seen.view = Some(&view);
    check(
        &json(seen.today()),
        &[
            ("/real/net_pnl", usd_text("-5.00")),
            ("/real/open_positions", json!(2)),
            ("/real/protected_positions", json!(1)),
            ("/real/working_orders", json!(2)),
            ("/dry_run/net_pnl", usd_text("105.00")),
            ("/dry_run/open_positions", json!(1)),
            ("/dry_run/protected_positions", json!(1)),
            ("/dry_run/working_orders", json!(1)),
        ],
    );
    seen.view = None;
    check(&json(seen.today()), &[("/real/net_pnl", Value::Null)]);
}

/// The ledger has no line of today when the money of its only sale could not be booked.
#[test]
fn an_open_trade_of_an_account_with_unbooked_money_makes_the_day_unknown() {
    let rows = rows(vec![row(1, 4)]);
    assert!(rows.realized.is_empty());
    let around = Fake(Some(403));
    let net = |unbooked: Vec<AccountRef>| {
        let view = AccountView {
            unbooked,
            ..booked(&[paper()])
        };
        let mut seen = seen(&rows, &around);
        seen.view = Some(&view);
        json(seen.today())["real"]["net_pnl"].clone()
    };
    assert_eq!(net(vec![]), usd_text("12.00"));
    assert_eq!(net(vec![paper()]), Value::Null);
}

/// As `Reader::open_trades` counts them: from the first fill to the end.
#[test]
fn a_trade_of_a_strategy_is_open_from_its_first_fill_to_its_end() {
    let of = |last: u8, strategy: &str| {
        let strategy = StrategyRef {
            id: strategy.parse().unwrap(),
            version: DefinitionVersion::new(1).unwrap(),
        };
        TradeRow {
            strategy: Some(strategy),
            ..row(last, 1)
        }
    };
    let (mut planned, mut over) = (of(1, "spx_a"), of(2, "spx_a"));
    planned.opened = None;
    over.closed = Some(TsNs(90));
    let rows = rows(vec![
        planned,
        over,
        of(3, "spx_a"),
        of(4, "spx_a"),
        of(5, "spx_b"),
        row(6, 1),
    ]);
    let expected = [("spx_a".to_owned(), 2), ("spx_b".to_owned(), 1)];
    assert_eq!(rows.open_by_strategy(), BTreeMap::from(expected));
}

#[test]
fn t_api_042_and_055_a_full_page_says_whether_others_follow() {
    for (there, given, more) in [(0, 0, false), (2, 2, false), (3, 2, true)] {
        let read = |limit| Ok((0..there).take(limit).collect());
        let (rows, follows): (Vec<u8>, bool) = page(2, read).unwrap();
        assert_eq!((rows.len(), follows), (given, more), "{there}");
    }
}

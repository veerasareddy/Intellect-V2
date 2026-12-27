//! One trade for the tests of the trading tables: 10 contracts bought at 4.00, on the decision 3 of
//! the examples.

use super::{Db, id};
use intellect_core::contract::{AllocationId, ContractId, ExposureKey, Holding, VenueContractRef};
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::{Book, Shield, Side, Structure, WealthPlan};
use intellect_core::event::{
    AllocationChanged, BrokerFact, BrokerPositionObserved, Event, ExecutionConfirmed,
    LedgerEntryPosted, OrderAcked, OrderCreated, OrderFill, ReceiptIssued, ShieldStateChanged,
    StudyBars, TradePlanned, TradeStateChanged, TradeWindowCaptured,
};
use intellect_core::id::{DecisionId, OrderId, ReceiptId, TradeId};
use intellect_core::num::{CurrencyCode, Money, Pct, Px, Qty};
use intellect_core::scope::{AccountRef, ExecKey, UnderlyingId, VenueId};
use intellect_core::signal_types::{OrderPrice, ScannerRef, StrategyRef};
use intellect_core::time::TsNs;
use intellect_core::trading_types::{
    AckOutcome, EntryKind, ExecutionReport, LedgerAccount, LedgerLine, Lot, Management, NativeId,
    NativeOrderIdentity, OrderContract, OrderPurpose, OrderState, OrderTerms, PositionReport,
    Posting, ReceiptFigures, ReceiptLot, ReceiptReturn, ReceiptStatus, ReportSource,
    ReportedContract, ReportedIds, ShieldState, TimeInForce, TradeSource, TradeState, WorkingState,
};
use std::num::NonZeroU32;

pub fn trade_id() -> TradeId {
    TradeId::from_bytes(id(0x11)).unwrap()
}

pub fn order_id() -> OrderId {
    OrderId::from_bytes(id(0x21)).unwrap()
}

pub fn account() -> AccountRef {
    "ibkr:paper:DU1234567".parse().unwrap()
}

pub fn contract() -> ContractId {
    "SPXW:SPX:20261112:5900:C".parse().unwrap()
}

pub fn exposure() -> ExposureKey {
    ExposureKey {
        account: account(),
        holding: Holding::Contract(contract()),
    }
}

pub fn allocation() -> AllocationId {
    AllocationId {
        exposure: exposure(),
        trade_id: trade_id(),
    }
}

pub fn px(cents: i64) -> Px {
    Px::from_micros(cents * 10_000)
}

pub fn usd(dollars: i128) -> Money {
    Money::from_micros(dollars * 1_000_000, CurrencyCode::Usd)
}

pub fn exec(native: &str, correction_seq: u32) -> ExecKey {
    let correction_seq = NonZeroU32::new(correction_seq).unwrap();
    ExecKey::new(account(), native, correction_seq).unwrap()
}

pub fn host_ids(ids: &str) -> Vec<NativeId> {
    let ids = ids.split_whitespace();
    ids.map(|id| id.parse().unwrap()).collect()
}

pub fn planned() -> TradePlanned {
    TradePlanned {
        trade_id: trade_id(),
        account: account(),
        book: Book::Paper,
        continuation_of: None,
        source: TradeSource::Strategy {
            strategy: StrategyRef {
                id: "spx_oss_2m".parse().unwrap(),
                version: DefinitionVersion::new(3).unwrap(),
            },
            scanner: ScannerRef {
                id: "spx_oss_call_2m".parse().unwrap(),
                version: DefinitionVersion::FIRST,
            },
            plan_epoch: 7,
            decision_id: DecisionId::from_bytes(id(3)).unwrap(),
            wealth_plan: WealthPlan::Wm235k,
        },
        management: Management::SystemManaged {
            shield: Shield::Rapid,
            target_pct: Some(Pct::from_micros(30_000)),
        },
        instrument: UnderlyingId::Spx,
        structure: Structure::Single,
        config_version: 43,
        vix_at_entry: Some(px(1_625)),
    }
}

/// A trade that needs no decision.
pub fn external(trade_id: TradeId) -> TradePlanned {
    TradePlanned {
        trade_id,
        source: TradeSource::External,
        management: Management::Unresolved,
        vix_at_entry: None,
        ..planned()
    }
}

pub fn state(state: TradeState) -> Event {
    let trade_id = trade_id();
    Event::TradeStateChanged(TradeStateChanged { trade_id, state })
}

pub fn terms(qty: u32, cents: i64) -> OrderTerms {
    OrderTerms {
        side: Side::Buy,
        qty: NonZeroU32::new(qty).unwrap(),
        price: OrderPrice::Limit(px(cents)),
        time_in_force: TimeInForce::Day,
    }
}

pub fn created() -> OrderCreated {
    let reference = VenueContractRef::new(VenueId::Ibkr, "735184421", NonZeroU32::MIN);
    OrderCreated {
        order_id: order_id(),
        trade_id: trade_id(),
        account: account(),
        contract: OrderContract {
            contract_id: contract(),
            series_version: NonZeroU32::new(5).unwrap(),
            reference: reference.unwrap(),
        },
        purpose: OrderPurpose::Entry,
        terms: terms(10, 400),
        identity: NativeOrderIdentity {
            connection: "701".parse().unwrap(),
            native_order_id: Some("30412".parse().unwrap()),
            client_ref: Some("I2K7Q3M9X1P0".parse().unwrap()),
        },
        wealth_plan: Some(WealthPlan::Wm235k),
        reservation: usd(4_000),
        without_list: Some(false),
    }
}

/// The venue says that the order works.
pub fn acked(outcome: AckOutcome, terms: OrderTerms, ids: &str, dollars: i128) -> Event {
    Event::OrderAcked(OrderAcked {
        order_id: order_id(),
        outcome,
        terms,
        host_ids: host_ids(ids),
        reservation: usd(dollars),
    })
}

/// A purchase of the contract.
pub fn bought(key: ExecKey, qty: i64, cents: i64) -> ExecutionReport {
    ExecutionReport {
        key,
        ids: ReportedIds {
            host_ids: host_ids("1840023391"),
            ..ReportedIds::default()
        },
        contract: ReportedContract {
            native: "735184421".to_owned(),
            holding: Some(Holding::Contract(contract())),
        },
        side: Side::Buy,
        qty: Qty::new(qty),
        px: px(cents),
        venue_ts: Some(TsNs(77)),
    }
}

/// The order as it stands with an execution. What it still holds is 400 dollars a contract.
pub fn order_fill(state: OrderState, filled_qty: u32, avg_px: Option<Px>, left: i128) -> OrderFill {
    OrderFill {
        order_id: order_id(),
        state,
        filled_qty,
        avg_px,
        reservation: usd(left * 400),
    }
}

pub fn filled(execution: ExecutionReport, order: OrderFill) -> ExecutionConfirmed {
    ExecutionConfirmed {
        fact: BrokerFact::Fill { execution, order },
        trade_id: Some(trade_id()),
    }
}

pub fn lot(key: ExecKey, [open, remaining]: [i64; 2], cost: Option<Px>) -> Lot {
    Lot {
        opened_by: key,
        qty_open: Qty::new(open),
        qty_remaining: Qty::new(remaining),
        cost,
        opened_ts: TsNs(77),
    }
}

pub fn holds(open_qty: i64, avg_cost: Option<Px>, lots: Vec<Lot>) -> AllocationChanged {
    AllocationChanged {
        allocation: allocation(),
        management: planned().management,
        open_qty: Qty::new(open_qty),
        avg_cost,
        lots,
        execution: None,
    }
}

/// An entry that debits the first account and credits the second one.
pub fn entry(kind: EntryKind, accounts: [LedgerAccount; 2], [debit, credit]: [Money; 2]) -> Event {
    let [debited, credited] = accounts;
    let line = |account, amount| LedgerLine { account, amount };
    Event::LedgerEntryPosted(LedgerEntryPosted {
        account: account(),
        book: Book::Paper,
        trade_id: Some(trade_id()),
        kind,
        lines: vec![
            line(debited, Posting::Debit(debit)),
            line(credited, Posting::Credit(credit)),
        ],
    })
}

pub fn position(holding: Option<Holding>, native: &str, qty: i64) -> BrokerPositionObserved {
    BrokerPositionObserved {
        account: account(),
        position: PositionReport {
            contract: ReportedContract {
                native: native.to_owned(),
                holding,
            },
            qty: Qty::new(qty),
            avg_cost: Some(px(401)),
        },
        source: ReportSource::Query,
        after_exec_seq: Some(6),
    }
}

/// Bought at 4.00, sold at 4.20.
pub fn figures() -> ReceiptFigures {
    ReceiptFigures {
        lots: vec![ReceiptLot {
            opened_by: exec("E1", 1),
            closed_by: vec![exec("E2", 1)],
            qty: Qty::new(10),
            cost: px(400),
            exit_vwap: px(420),
            realized: usd(200),
            hold_s: 128,
        }],
        entry_vwap: Some(px(400)),
        exit_vwap: Some(px(420)),
        gross: usd(200),
        fees: usd(19),
        fees_estimated: usd(9),
        net: usd(181),
        returns: ReceiptReturn::OnPremium {
            premium: usd(4_000),
            net_pct: Some(Pct::from_micros(45_300)),
            gross_pct: Some(Pct::from_micros(50_000)),
        },
        first_entry_ts: TsNs(77),
        last_exit_ts: TsNs(99),
        cycle_hold_s: 128,
    }
}

pub fn receipt(status: ReceiptStatus) -> ReceiptIssued {
    ReceiptIssued {
        receipt_id: ReceiptId::from_bytes(id(0x31)).unwrap(),
        trade_id: trade_id(),
        status,
        figures: figures(),
        account: account(),
        book: Book::Paper,
        strategy: None,
        config_version: 43,
    }
}

/// Events that leave a row in every trading table. The decision comes before them.
pub fn examples() -> Vec<Event> {
    let bought = bought(exec("E1", 1), 4, 400);
    let order = order_fill(OrderState::Partial, 4, Some(px(400)), 6);
    let position_at_cost = LedgerAccount::Position(Holding::Contract(contract()));
    let armed = ShieldStateChanged {
        trade_id: trade_id(),
        state: ShieldState::Armed,
        judged_at: None,
        excursion: None,
        adjustments: vec![],
        excursion_is_whole: true,
    };
    let window = TradeWindowCaptured {
        trade_id: trade_id(),
        instrument_bars: StudyBars::of(&[]),
        option_bars: StudyBars::of(&[]),
    };
    vec![
        Event::TradePlanned(planned()),
        Event::OrderCreated(created()),
        acked(
            AckOutcome::Works(WorkingState::Acked),
            terms(10, 400),
            "1840023391",
            4_000,
        ),
        Event::ExecutionConfirmed(filled(bought, order)),
        entry(
            EntryKind::Fill(exec("E1", 1)),
            [position_at_cost, LedgerAccount::Cash],
            [usd(1_600); 2],
        ),
        Event::AllocationChanged(holds(
            4,
            Some(px(400)),
            vec![lot(exec("E1", 1), [4, 4], Some(px(400)))],
        )),
        state(TradeState::Open),
        Event::ShieldStateChanged(armed),
        Event::BrokerPositionObserved(position(
            Some(Holding::Contract(contract())),
            "735184421",
            4,
        )),
        Event::ReceiptIssued(receipt(ReceiptStatus::Provisional)),
        Event::TradeWindowCaptured(window),
    ]
}

/// A database with the decision, the trade and its entry order: the records 1 to 3.
pub fn with_order() -> Db {
    let mut db = Db::with_decision();
    db.apply(Event::TradePlanned(planned())).unwrap();
    db.apply(Event::OrderCreated(created())).unwrap();
    db
}

//! What the pages see of the single-leg trades (19 §4), made from the rows of the tables. A value that
//! is not known is absent and never zero, and no sum counts it as zero.

mod held;
#[cfg(test)]
pub(crate) mod tests;

use held::held_in;
pub use held::{AccountView, LiveExit, LivePosition};

use crate::envelope::ShownReason;
use crate::read::events::journal_event;
use crate::types::identity::Id;
use crate::types::studio::EvaluatedDefinition;
use crate::types::text::{Masked, OptionSide, Text, Word};
use crate::types::trading::{
    Abandoned, ConfigReceipt, ContractQuote, HeldContract, OrderRoute, OrderTrace, Receipt,
    ReceiptFigures, ReceiptHistory, ReceiptLot, ReceiptStatus, Receipts, ResolvedSetting,
    SettingAdjustment, StudyCharts, StudyFill, Trade, TradeReceipt, TradeResult, TradeState,
    TradeStudy, TradeTimeline, Trades, TradesRequest,
};
use intellect_core::calendar::{ClockTime, ZoneName};
use intellect_core::contract::{ContractId, Holding};
use intellect_core::enums::{Environment, OrderRole, Side, VogOutcome};
use intellect_core::event::{Event, ReceiptIssued};
use intellect_core::id::{DecisionId, OrderId, ReceiptId, TradeId, canonical_text};
use intellect_core::market_types::Quote;
use intellect_core::num::{CurrencyCode, Money, Multiplier, Pct, Px, average_price};
use intellect_core::reason::EvidenceValue;
use intellect_core::scope::{AccountRef, VenueId};
use intellect_core::signal_types::{Gate, GateRecord, Judged, ScannerRef, StrategyRef};
use intellect_core::time::TsNs;
use intellect_core::trading_types::{self, OrderMark, ReceiptReturn};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;
use storage::read::ReadError;
use storage::read::trading::{
    ConfigReceiptRow, ExecutionRow, LotRow, Moment, OrderRow, ReasonRow, TradeRow, TradesAsked,
};

/// How many trades a page of `trades.list` has.
const PAGE: u32 = 100;

/// What the tables do not hold.
pub trait Around {
    fn now(&self) -> TsNs;
    /// The one in force.
    fn environment(&self) -> Environment;
    /// The newest one, with `None` for what is not known.
    fn quote(&self, contract: &ContractId) -> ContractQuote;
    /// `None` for a contract that the registry does not know any more.
    fn multiplier(&self, contract: &ContractId) -> Option<Multiplier>;
    /// As every page shows a time (REQ-UI-047), to the second.
    fn time(&self, at: TsNs) -> String;
    fn time_with_ms(&self, at: TsNs) -> String;
    /// That of the pages.
    fn zone(&self) -> ZoneName;
    /// What the clocks of a zone show. `None` when there is no such zone.
    fn clock(&self, zone: &ZoneName, at: TsNs) -> Option<ClockTime>;
    /// The price step of a contract at this price. `None` for a contract that the registry does not
    /// know any more.
    fn tick(&self, contract: &ContractId, at: Px) -> Option<Px>;
}

/// Why there is no answer. The tables say something that this build never writes.
#[derive(Debug)]
pub enum TradesError {
    NotRead(ReadError),
    /// A state that is in no list of 08.
    NoSuchState(String),
    /// An order that is no entry and does not say why it is there.
    NoMark(OrderId),
    /// A protection that says a rejection, whose order was not rejected.
    NoRejection(TradeId),
    /// The return of a spread on a trade of one leg.
    OfASpread(ReceiptId),
    /// A Decision without a signal and without a contract.
    NoContract(DecisionId),
}

impl From<ReadError> for TradesError {
    fn from(error: ReadError) -> Self {
        Self::NotRead(error)
    }
}

impl fmt::Display for TradesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let id = |id: &[u8; 16]| canonical_text(id);
        match self {
            Self::NotRead(error) => error.fmt(f),
            Self::NoSuchState(state) => write!(f, "the tables have the unknown state `{state}`"),
            Self::NoMark(order) => {
                write!(f, "the order {} has no reason", id(order.as_bytes()))
            }
            Self::NoRejection(trade) => {
                let trade = id(trade.as_bytes());
                write!(f, "the sell of the trade {trade} has no rejection")
            }
            Self::OfASpread(receipt) => {
                let receipt = id(receipt.as_bytes());
                write!(f, "the receipt {receipt} has the return of a spread")
            }
            Self::NoContract(decision) => {
                write!(
                    f,
                    "the decision {} is about nothing",
                    id(decision.as_bytes())
                )
            }
        }
    }
}

impl std::error::Error for TradesError {}

type Result<T> = std::result::Result<T, TradesError>;

/// The rows of some trades at one moment, and what belongs to them.
#[derive(Debug, Default)]
pub struct Rows {
    /// The `seq` of the newest record that they know.
    pub seq: u64,
    trades: Vec<TradeRow>,
    /// The request asks for more than these.
    more: bool,
    /// The orders that the topic `orders` has.
    recent: Vec<OrderRow>,
    /// Of each trade, the oldest first.
    pub(super) orders: BTreeMap<TradeId, Vec<OrderRow>>,
    pub(super) executions: BTreeMap<TradeId, Vec<ExecutionRow>>,
    /// Whatever is money or a quantity comes from these, and from no execution.
    lots: BTreeMap<TradeId, Vec<LotRow>>,
    unassigned: Vec<ExecutionRow>,
    /// From the signal to the first fill.
    delays: BTreeMap<TradeId, u64>,
    names: BTreeMap<String, String>,
    /// What each account has brought today.
    realized: Vec<(AccountRef, bool, Money)>,
}

impl Rows {
    /// What the topics have: all that is open, and the rest of the day that began at this time.
    pub fn of_today(moment: &Moment<'_>, midnight: TsNs) -> Result<Self> {
        let recent = moment.orders_since(midnight)?;
        let rows = Self::of(moment, moment.trades_since(midnight)?, &recent)?;
        Ok(Self {
            unassigned: moment.unassigned()?,
            realized: moment.realized_since(midnight)?,
            recent,
            ..rows
        })
    }

    /// What the topic `trades` says once: the trades that a record after this one changed and that
    /// are not among those of today.
    pub fn of_earlier(moment: &Moment<'_>, seq: u64, today: &Self) -> Result<Self> {
        let mut trades = moment.trades_after(seq)?;
        trades.retain(|it| today.trades.iter().all(|of| of.trade_id != it.trade_id));
        Self::of(moment, trades, &[])
    }

    /// The trades that the request asks for, the newest first. `day` is from its first moment to
    /// that of the next one.
    pub fn of_list(
        moment: &Moment<'_>,
        request: TradesRequest,
        day: Option<[TsNs; 2]>,
    ) -> Result<Self> {
        let asked = TradesAsked {
            before: request.before.map(|id| id.0),
            book: request.book.map(|book| book.0),
            strategy: request.strategy,
            scanner: request.scanner,
            opened: day,
        };
        let (side, result) = (request.side, request.result);
        let fits = |trade: &TradeRow| {
            let is_of_side = side.is_none_or(|side| side_of(trade) == Some(side));
            is_of_side && result.is_none_or(|result| result_of(trade) == Some(result))
        };
        let (trades, more) = page(PAGE, |limit| moment.trades(&asked, limit, fits))?;
        let rows = Self::of(moment, trades, &[])?;
        Ok(Self { more, ..rows })
    }

    /// One trade. `None`: there is none with this id.
    pub fn of_trade(moment: &Moment<'_>, trade_id: &TradeId) -> Result<Option<Self>> {
        let trade = moment.trade(trade_id)?;
        let rows = trade.map(|trade| Self::of(moment, vec![trade], &[]));
        rows.transpose()
    }

    fn of(moment: &Moment<'_>, trades: Vec<TradeRow>, others: &[OrderRow]) -> Result<Self> {
        let mut rows = Self::without_delays(moment, trades, others)?;
        for trade in &rows.trades {
            if let Some(delay) = moment.signal_to_fill_ms(trade)? {
                rows.delays.insert(trade.trade_id, delay);
            }
        }
        Ok(rows)
    }

    fn without_delays(
        moment: &Moment<'_>,
        trades: Vec<TradeRow>,
        others: &[OrderRow],
    ) -> Result<Self> {
        let mut ids: Vec<_> = trades.iter().map(|trade| trade.trade_id).collect();
        ids.extend(others.iter().map(|order| order.trade_id));
        ids.sort_unstable();
        ids.dedup();
        let mut orders = BTreeMap::<_, Vec<_>>::new();
        for order in moment.orders_of(&ids)? {
            orders.entry(order.trade_id).or_default().push(order);
        }
        let mut executions = BTreeMap::<_, Vec<_>>::new();
        for execution in moment.executions_of(&ids)? {
            // The query asks for those of a trade alone.
            if let Some(trade_id) = execution.trade_id {
                executions.entry(trade_id).or_default().push(execution);
            }
        }
        let mut lots = BTreeMap::<_, Vec<_>>::new();
        for lot in moment.lots_of(&ids)? {
            lots.entry(lot.trade_id).or_default().push(lot);
        }
        Ok(Self {
            seq: moment.seq()?,
            trades,
            orders,
            executions,
            lots,
            names: moment.names()?,
            ..Self::default()
        })
    }

    /// Those that a statistic is worked out from.
    pub(crate) fn of_ended(moment: &Moment<'_>, trades: Vec<TradeRow>) -> Result<Self> {
        Self::without_delays(moment, trades, &[])
    }

    pub(crate) fn trades(&self) -> &[TradeRow] {
        &self.trades
    }

    pub(crate) const fn names(&self) -> &BTreeMap<String, String> {
        &self.names
    }

    /// How many trades of each strategy are open, as `storage` counts them for the Studio.
    pub fn open_by_strategy(&self) -> BTreeMap<String, u32> {
        let mut open = BTreeMap::new();
        let trades = self.trades.iter();
        let running = trades.filter(|it| it.opened.is_some() && it.closed.is_none());
        for strategy in running.filter_map(|it| it.strategy.as_ref()) {
            *open.entry(strategy.id.to_string()).or_default() += 1;
        }
        open
    }

    /// The Decision of the first trade.
    pub fn decision_id(&self) -> Option<DecisionId> {
        self.trades.first()?.decision_id
    }

    /// The scanner of the first trade.
    pub fn scanner(&self) -> Option<&ScannerRef> {
        self.trades.first()?.scanner.as_ref()
    }

    pub(crate) fn orders_of(&self, trade_id: TradeId) -> &[OrderRow] {
        self.orders.get(&trade_id).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn executions_of(&self, trade_id: TradeId) -> &[ExecutionRow] {
        self.executions.get(&trade_id).map_or(&[], Vec::as_slice)
    }

    fn lots_of(&self, trade_id: TradeId) -> &[LotRow] {
        self.lots.get(&trade_id).map_or(&[], Vec::as_slice)
    }
}

/// The rows with what is around them, which makes the messages.
pub struct Seen<'a> {
    pub rows: &'a Rows,
    pub around: &'a dyn Around,
    /// `None` until there is one that is no newer than the rows.
    pub view: Option<&'a AccountView>,
}

impl Seen<'_> {
    /// The answer to `trades.list`, and the snapshot of the topic `trades`.
    pub fn trades(&self) -> Result<Trades> {
        let trades = self.rows.trades.iter().map(|trade| self.trade(trade));
        Ok(Trades {
            trades: trades.collect::<Result<_>>()?,
            more: self.rows.more,
        })
    }

    /// The answer to `trades.get`. `None`: the rows have no trade.
    pub fn first_trade(&self) -> Result<Option<Trade>> {
        let trade = self.rows.trades.first();
        trade.map(|trade| self.trade(trade)).transpose()
    }

    fn trade(&self, row: &TradeRow) -> Result<Trade> {
        let executions = self.rows.executions_of(row.trade_id);
        let lots = self.rows.lots_of(row.trade_id);
        let receipt = counted(row);
        let holds = row.share.as_ref().is_some_and(|it| it.open_qty.get() != 0);
        let state = state_of(row)?;
        Ok(Trade {
            trade_id: Id(row.trade_id),
            held: self.held_by(row),
            route: route_of(&row.account),
            book: Word(row.book),
            origin: Word(row.origin),
            strategy: row.strategy.as_ref().map(|it| self.strategy(it)),
            scanner: row.scanner.as_ref().map(|it| self.scanner(it)),
            decision_id: row.decision_id.map(Id),
            continues: row.continues.map(Id),
            config_version: row.config_version,
            vix_at_entry: row.vix_at_entry.map(Text),
            state,
            reconciling: row.share.as_ref().is_some_and(|share| share.reconciling),
            opened: row.opened.map(|at| self.around.time(at)),
            closed: row.closed.map(|at| self.around.time(at)),
            qty: Text(opened_qty(lots)),
            entry_px: entry_px(row, lots).map(Text),
            exit_px: receipt.and_then(|it| it.figures.exit_vwap).map(Text),
            exit_reason: (!holds)
                .then(|| exit_mark(executions, self.rows.orders_of(row.trade_id)))
                .flatten()
                .map(Word),
            hold_s: receipt.map(|it| it.figures.cycle_hold_s),
            signal_to_fill_ms: self.rows.delays.get(&row.trade_id).copied(),
            net: receipt.map(|it| it.figures.net.into()),
            return_on_premium_pct: match receipt {
                Some(receipt) => on_premium(receipt)?.net_pct.map(Text),
                None => None,
            },
            receipt: row.receipt.as_ref().map(|it| TradeReceipt {
                receipt_id: Id(it.receipt_id),
                status: (&it.status).into(),
            }),
        })
    }

    /// Before its first fill it is the option of its first order.
    fn held_by(&self, row: &TradeRow) -> HeldContract {
        if let Some(share) = &row.share {
            return held_in(share);
        }
        let first = self.rows.orders_of(row.trade_id).first();
        first.map_or_else(HeldContract::default, |order| {
            HeldContract::option(order.contract.clone())
        })
    }

    fn strategy(&self, it: &StrategyRef) -> EvaluatedDefinition {
        EvaluatedDefinition::named(it.id.to_string(), it.version, &self.rows.names)
    }

    fn scanner(&self, it: &ScannerRef) -> EvaluatedDefinition {
        EvaluatedDefinition::named(it.id.to_string(), it.version, &self.rows.names)
    }

    /// The snapshot of the topic `receipts`: the current one of each trade that has one.
    pub fn receipts(&self) -> Result<Receipts> {
        let receipts = self.rows.trades.iter().filter_map(|it| it.receipt.as_ref());
        let receipts = receipts.map(|receipt| self.receipt(receipt));
        Ok(Receipts {
            receipts: receipts.collect::<Result<_>>()?,
        })
    }

    fn receipt(&self, it: &ReceiptIssued) -> Result<Receipt> {
        let figures = |figures: &trading_types::ReceiptFigures| self.figures(it, figures);
        Ok(Receipt {
            receipt_id: Id(it.receipt_id),
            trade_id: Id(it.trade_id),
            revision: it.status.revision(),
            status: match &it.status {
                trading_types::ReceiptStatus::Provisional => ReceiptStatus::Provisional,
                trading_types::ReceiptStatus::Final => ReceiptStatus::Final,
                trading_types::ReceiptStatus::Void => ReceiptStatus::Void,
                trading_types::ReceiptStatus::Revised { before, .. } => {
                    ReceiptStatus::Revised(Box::new(figures(before)?))
                }
            },
            figures: figures(&it.figures)?,
            account: Masked(it.account.clone()),
            book: Word(it.book),
            strategy: it.strategy.as_ref().map(|it| self.strategy(it)),
            config_version: it.config_version,
        })
    }

    fn figures(
        &self,
        of: &ReceiptIssued,
        it: &trading_types::ReceiptFigures,
    ) -> Result<ReceiptFigures> {
        let returns = premium_of(of.receipt_id, &it.returns)?;
        let lots = it.lots.iter().map(|lot| ReceiptLot {
            opened_by: lot.opened_by.native_exec_id().to_owned(),
            closed_by: lot
                .closed_by
                .iter()
                .map(|key| key.native_exec_id().to_owned())
                .collect(),
            qty: Text(lot.qty),
            cost: Text(lot.cost),
            exit_vwap: Text(lot.exit_vwap),
            realized: lot.realized.into(),
            hold_s: lot.hold_s,
        });
        Ok(ReceiptFigures {
            lots: lots.collect(),
            entry_vwap: it.entry_vwap.map(Text),
            exit_vwap: it.exit_vwap.map(Text),
            gross: it.gross.into(),
            fees: it.fees.into(),
            fees_estimated: it.fees_estimated.into(),
            net: it.net.into(),
            premium: returns.premium.into(),
            return_on_premium_pct: returns.net_pct.map(Text),
            gross_return_on_premium_pct: returns.gross_pct.map(Text),
            first_entry: self.around.time(it.first_entry_ts),
            last_exit: self.around.time(it.last_exit_ts),
            hold_s: it.cycle_hold_s,
        })
    }

    /// The answer to `trades.study`. `None`: the rows have no trade.
    pub fn study(
        &self,
        vog: Option<VogOutcome>,
        trigger: Option<String>,
        charts: Option<StudyCharts>,
    ) -> Result<Option<TradeStudy>> {
        let Some(row) = self.rows.trades.first() else {
            return Ok(None);
        };
        let executions = self.rows.executions_of(row.trade_id).iter();
        let fills = executions.filter(|it| !it.is_expiry && it.qty.get() != 0);
        let fills = fills.filter_map(|it| {
            Some(StudyFill {
                at: self.around.time_with_ms(it.at),
                side: Word(it.side),
                qty: Text(it.qty),
                // The ledger books nothing at a price below zero (09 §3).
                px: Text(it.px.filter(|px| px.micros() >= 0)?),
                // No record has it, and the close of a bar is another moment.
                instrument_px: None,
            })
        });
        Ok(Some(TradeStudy {
            trade: self.trade(row)?,
            vog: vog.map(Word),
            shield: row.shield.map(Word),
            target_pct: row.target_pct.map(Text),
            fills: fills.collect(),
            // The ledger of a trade without a receipt is in USD too (REQ-A-016).
            currency: Text(counted(row).map_or(CurrencyCode::Usd, |it| it.figures.net.currency())),
            time_zone: Text(self.around.zone()),
            trigger,
            charts,
        }))
    }
}

/// The answer to `receipts.get`. `None`: there is no such receipt.
pub fn receipt_history(
    moment: &Moment<'_>,
    receipt_id: &ReceiptId,
    around: &dyn Around,
) -> Result<Option<ReceiptHistory>> {
    let revisions = moment.receipt(receipt_id)?;
    if revisions.is_empty() {
        return Ok(None);
    }
    let names = moment.names()?;
    let rows = Rows {
        names,
        ..Rows::default()
    };
    let seen = Seen {
        rows: &rows,
        around,
        view: None,
    };
    let revisions = revisions.iter().map(|receipt| seen.receipt(receipt));
    Ok(Some(ReceiptHistory {
        revisions: revisions.collect::<Result<_>>()?,
    }))
}

/// The answer to `trades.timeline`. `None`: no record names such a trade.
pub fn timeline(
    moment: &Moment<'_>,
    trade_id: &TradeId,
    around: &dyn Around,
) -> Result<Option<TradeTimeline>> {
    if moment.trade(trade_id)?.is_none() {
        return Ok(None);
    }
    let records = moment.records_of(trade_id)?;
    let events = records.iter().map(|(_, record)| {
        let at = around.time_with_ms(record.ts_ns);
        journal_event(record, at)
    });
    Ok(Some(TradeTimeline {
        events: events.collect(),
        config_receipt: moment.config_receipt(trade_id)?.map(config_receipt),
    }))
}

/// The first `limit` rows, and whether others follow: it reads one more than it gives.
pub(crate) fn page<T>(
    limit: u32,
    read: impl FnOnce(usize) -> std::result::Result<Vec<T>, ReadError>,
) -> Result<(Vec<T>, bool)> {
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let mut rows = read(limit.saturating_add(1))?;
    let more = rows.len() > limit;
    rows.truncate(limit);
    Ok((rows, more))
}

fn config_receipt(row: ConfigReceiptRow) -> ConfigReceipt {
    let resolved = row.resolved.into_iter().map(|(name, it)| {
        let (value, source) = (it.value, it.source);
        (name, ResolvedSetting { value, source })
    });
    let adjustments = row.adjustments.into_iter().map(|it| {
        // The evidence of these reasons is the adjustment itself (05 §5).
        let evidence = [
            ("field", Value::from(it.field.as_str())),
            ("configured", it.configured.clone()),
            ("applied", it.applied.clone()),
        ];
        let evidence = evidence.map(|(name, value)| (name.to_owned(), value));
        SettingAdjustment {
            field: it.field,
            configured: it.configured,
            applied: it.applied,
            reason: ShownReason::new(it.reason_code, &evidence.into_iter().collect()),
        }
    });
    ConfigReceipt {
        config_version: row.config_version,
        config_hash: row.config_hash,
        resolved: resolved.collect(),
        waiting: row.waiting,
        adjustments: adjustments.collect(),
    }
}

/// Whether the owner has sent the order from its checks. Of a quick order nobody knows what the page
/// has shown.
fn has_seen_the_checks(gates: &[GateRecord]) -> bool {
    gates.iter().any(|it| {
        let consent = it.values.get("consent");
        let is_token = |it: &EvidenceValue| matches!(it, EvidenceValue::Text(it) if it == "TOKEN");
        it.gate == Gate::IntentValid && consent.is_some_and(is_token)
    })
}

/// The answer to `orders.trace` (17b L-26). `None`: there is no such order.
///
/// The Decision has the last quote that is recorded before the send. The one of the release is not
/// in the journal, so the page is not told of another one.
pub fn order_trace(
    moment: &Moment<'_>,
    order_id: &OrderId,
    around: &dyn Around,
    at: &dyn Fn(Quote, TsNs) -> ContractQuote,
) -> Result<Option<OrderTrace>> {
    let Some(order) = moment.order(order_id)? else {
        return Ok(None);
    };
    let rows = Rows::of_trade(moment, &order.trade_id)?.unwrap_or_default();
    let is_entry = order.role == OrderRole::Entry;
    let decision_id = rows.decision_id().filter(|_| is_entry);
    let decision = decision_id
        .map(|id| moment.recorded_decision(&id))
        .transpose()?;
    let (mut shown, mut checked) = (None, None);
    if let Some((decided, decision)) = decision.flatten() {
        let was_shown = has_seen_the_checks(&decision.gates);
        match decision.judged {
            Judged::Manual(ticket) => {
                // A token holds only while the quote is the one that was shown (REQ-API-006).
                shown = was_shown.then(|| at(ticket.market.quote, decided));
                checked = Some(at(ticket.market.quote, decided));
            }
            Judged::Signal { proposal, .. } => {
                checked = proposal.map(|it| at(it.market.quote, decided));
            }
        }
    }
    let marketable = order
        .limit_px
        .and_then(|limit| match (order.side, &checked) {
            (Side::Buy, Some(quote)) => Some(limit >= quote.ask.as_ref()?.0),
            (Side::Sell, Some(quote)) => Some(limit <= quote.bid.as_ref()?.0),
            (_, None) => None,
        });
    let mut native_contract = String::new();
    let mut events = Vec::new();
    for (_, record) in moment.records_of(&order.trade_id)? {
        let event = journal_event(&record, around.time_with_ms(record.ts_ns));
        if event.order_id.as_ref().is_none_or(|id| id.0 != *order_id) {
            continue;
        }
        if let Event::OrderCreated(created) = &record.event {
            created
                .contract
                .reference
                .native_id()
                .clone_into(&mut native_contract);
        }
        events.push(event);
    }
    let seen = Seen {
        rows: &rows,
        around,
        view: None,
    };
    Ok(Some(OrderTrace {
        order: seen.order(&order)?,
        shown,
        checked,
        native_contract,
        marketable,
        events,
    }))
}

/// The option of the trade and the window of its bars, from the first fill to the last one.
pub fn studied(rows: &Rows) -> Option<(ContractId, [TsNs; 2])> {
    let row = rows.trades.first()?;
    let Holding::Contract(contract) = &row.share.as_ref()?.exposure.holding else {
        return None;
    };
    let executions = rows.executions_of(row.trade_id).iter();
    let mut fills = executions.filter(|it| !it.is_expiry && it.qty.get() != 0);
    let first = fills.next()?.at;
    let last = fills.next_back().map_or(first, |it| it.at);
    Some((contract.clone(), [first, last]))
}

pub(crate) fn shown(reason: &ReasonRow) -> ShownReason {
    ShownReason::new(reason.code, &reason.evidence)
}

/// The receipt that says how the trade went. A void one says nothing: the trade was opened again.
pub(crate) fn counted(row: &TradeRow) -> Option<&ReceiptIssued> {
    let receipt = row.receipt.as_ref();
    receipt.filter(|it| it.status != trading_types::ReceiptStatus::Void)
}

pub(crate) fn side_of(row: &TradeRow) -> Option<OptionSide> {
    match &row.share.as_ref()?.exposure.holding {
        Holding::Contract(contract) => Some(contract.right().into()),
        Holding::DeliveredStock(_) => None,
    }
}

pub(crate) fn result_of(row: &TradeRow) -> Option<TradeResult> {
    let net = counted(row)?.figures.net.micros();
    Some(match net.signum() {
        1 => TradeResult::Win,
        -1 => TradeResult::Loss,
        _ => TradeResult::Flat,
    })
}

fn state_of(row: &TradeRow) -> Result<TradeState> {
    Ok(match row.state.as_str() {
        "PLANNED" => TradeState::Planned,
        "ENTRY_WORKING" => TradeState::EntryWorking,
        "OPEN" => TradeState::Open,
        "EXITING" => TradeState::Exiting,
        "FLAT_ENTRY_WORKING" => TradeState::FlatEntryWorking,
        "FLAT_PENDING_FINAL" => TradeState::FlatPendingFinal,
        "EXPIRY_PENDING_SETTLEMENT" => TradeState::ExpiryPendingSettlement,
        "CLOSED_FINAL" => TradeState::ClosedFinal,
        "ABANDONED" => TradeState::Abandoned(Abandoned {
            not_sent: row.abandoned.as_ref().map(shown),
        }),
        other => return Err(TradesError::NoSuchState(other.to_owned())),
    })
}

/// The return of an option that was bought (09 §3).
struct OnPremium {
    premium: Money,
    net_pct: Option<Pct>,
    gross_pct: Option<Pct>,
}

fn on_premium(receipt: &ReceiptIssued) -> Result<OnPremium> {
    premium_of(receipt.receipt_id, &receipt.figures.returns)
}

fn premium_of(receipt_id: ReceiptId, returns: &ReceiptReturn) -> Result<OnPremium> {
    match *returns {
        ReceiptReturn::OnPremium {
            premium,
            net_pct,
            gross_pct,
        } => Ok(OnPremium {
            premium,
            net_pct,
            gross_pct,
        }),
        ReceiptReturn::OnRisk { .. } => Err(TradesError::OfASpread(receipt_id)),
    }
}

fn route_of(account: &AccountRef) -> OrderRoute {
    match account.venue() {
        VenueId::Sim => OrderRoute::Sim,
        _ => account.clone().into(),
    }
}

/// The executions that opened the trade: those of the side of its first one. Only what no lot says
/// is read from them.
fn opening(executions: &[ExecutionRow]) -> impl Iterator<Item = &ExecutionRow> {
    let fills = || executions.iter().filter(|it| !it.is_expiry);
    let side = fills().next().map(|first| first.side);
    fills().filter(move |it| Some(it.side) == side)
}

fn opened_qty(lots: &[LotRow]) -> u32 {
    let qty = lots.iter().map(|it| it.qty_open.get().unsigned_abs());
    u32::try_from(qty.sum::<u64>()).unwrap_or(u32::MAX)
}

/// What was paid on the average, also for what is sold again. The receipt says the same.
fn entry_px(row: &TradeRow, lots: &[LotRow]) -> Option<Px> {
    let of_receipt = counted(row).and_then(|it| it.figures.entry_vwap);
    of_receipt.or_else(|| average_of(lots))
}

/// The mean price of what has opened the trade. `None` while a part of it has no price, and when
/// the trade was opened both ways.
fn average_of(lots: &[LotRow]) -> Option<Px> {
    let opened = || lots.iter().filter(|it| it.qty_open.get() != 0);
    let sign = opened().next()?.qty_open.get().signum();
    let is_one_way = opened().all(|it| it.qty_open.get().signum() == sign);
    let parts = opened().map(|it| Some((it.qty_open.get(), it.cost?)));
    let parts: Vec<_> = parts.collect::<Option<_>>()?;
    average_price(parts.into_iter()).filter(|_| is_one_way)
}

/// Why the order was there that has closed the trade. `None` when no order of Intellect did.
pub(crate) fn exit_mark(executions: &[ExecutionRow], orders: &[OrderRow]) -> Option<OrderMark> {
    let opened_by = opening(executions).next()?.side;
    let closed = |it: &&ExecutionRow| it.is_expiry || it.side != opened_by && it.qty.get() != 0;
    let last = executions.iter().rfind(closed)?;
    let order_id = last.order_id?;
    orders.iter().find(|it| it.order_id == order_id)?.mark
}

/// So much of the contract at this price. No result is out of the range of an amount.
fn amount(px: Px, qty: i64, multiplier: Multiplier) -> Option<Money> {
    let paid = i128::from(px.micros()).checked_mul(qty.into())?;
    let paid = paid.checked_mul(multiplier.get().into())?;
    Some(Money::from_micros(paid, CurrencyCode::Usd))
}

/// The share in hundredths of a percent, a half away from zero. `None` of nothing.
pub(crate) fn percent(part: i128, whole: i128) -> Option<Pct> {
    let steps = rounded(part.checked_mul(10_000)?, whole)?;
    i64::try_from(steps.checked_mul(100)?)
        .ok()
        .map(Pct::from_micros)
}

/// The quotient, a half away from zero.
pub(crate) fn rounded(numerator: i128, denominator: i128) -> Option<i128> {
    let sign = numerator.signum() * denominator.signum();
    let (numerator, denominator) = (numerator.checked_abs()?, denominator.checked_abs()?);
    let twice = numerator.checked_mul(2)?.checked_add(denominator)?;
    let whole = twice.checked_div(denominator.checked_mul(2)?)?;
    Some(sign * whole)
}

/// The sum, `None` as soon as one part is not known.
fn sum(parts: impl Iterator<Item = Option<Money>>) -> Option<Money> {
    let nothing = Money::from_micros(0, CurrencyCode::Usd);
    let mut parts = parts;
    parts.try_fold(nothing, |all, part| all.checked_add(part?).ok())
}

fn less(all: Option<Money>, part: Option<Money>) -> Option<Money> {
    all?.checked_sub(part?).ok()
}

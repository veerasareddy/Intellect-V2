//! The trade cycle (08 §Trade cycle): where each trade stands. That is read off its orders, its
//! executions and the broker's own word on the position, at the end of every step, so nobody ever
//! sees an order or the ledger without the state that belongs to it.
//!
//! A trade that has ended is never opened again (REQ-ACC-012). An execution that comes after its
//! end opens a trade that continues it, and every later one goes to the newest of that chain.

mod position;
mod replay;

pub(super) use replay::Replay;
pub use replay::{Difference, Lent};

use super::ladder::LadderSettings;
use super::ledger::{Allocation, Booked, Counts, Ledger};
use super::orders::{Orders, Standing};
use super::owner_target::OwnerTargets;
use super::reconcile::Sync;
use super::settlement::{self, Ending, Judged, Outcome, Part};
use super::shield::ShieldSettings;
use super::window::Held;
use super::{Turn, management_of, receipt};
use crate::risk::intent::{Entry, Intent};
use intellect_core::contract::{AllocationId, ContractId, ExposureKey, Holding, OptionSeries};
use intellect_core::enums::{Shield, Structure};
use intellect_core::event::{
    AllocationChanged, BrokerFact, Event, ExecutionConfirmed, ExecutionCorrected, ReceiptIssued,
    TradePlanned, TradeStateChanged,
};
use intellect_core::id::{IdError, OrderId, ReceiptId, TradeId};
use intellect_core::num::{Pct, Px};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::{AccountRef, ExecKey};
use intellect_core::signal_types::StrategyRef;
use intellect_core::time::TsNs;
use intellect_core::trading_types::{
    ExecutionReport, ExpiryReport, Lot, Management, OrderMark, PositionReport, QuestionNo,
    ReceiptFigures, ReceiptStatus, StandingExits, TradeSource, TradeState,
};
use position::{Positions, Unsettled};
use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::num::NonZeroU32;

#[derive(Debug, Default)]
#[cfg_attr(test, derive(Clone, PartialEq))]
pub(super) struct Trades {
    pub(super) ledger: Ledger,
    trades: Vec<Trade>,
    pub(super) positions: Positions,
    /// The exits that stand. Only the ladder writes them, and a restart forgets them (07 §6).
    pub(super) exits: BTreeMap<TradeId, StandingExit>,
    /// The targets that a rule of a shield has moved. Only the shields write them, and after a
    /// restart they do so in the first step.
    pub(super) moved: BTreeMap<TradeId, MovedTarget>,
    /// The targets that the owner has set. They count before those.
    pub(super) owner_targets: OwnerTargets,
    /// The trades whose stop rules could not all be judged in this step. The shields write it anew
    /// in each.
    pub(super) unjudged: BTreeSet<TradeId>,
    /// What the venue still owes since the start or its last return.
    pub(super) sync: Sync,
}

/// Where a target is now: so much above the entry price, or below it, and which rule says so.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub(super) struct MovedTarget {
    pub(super) pct: Pct,
    pub(super) mark: OrderMark,
}

/// An exit of a trade that is decided and has not ended (13 §5c).
#[derive(Clone, Copy, Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub(super) struct StandingExit {
    pub(super) exits: StandingExits,
    /// It still sells, or will. One that the venue has rejected for good does not.
    pub(super) sells_on: bool,
    /// The owner's flatten stands, and the owner knows that the broker may not have said yet what
    /// is held.
    pub(super) is_confirmed: bool,
}

#[derive(Debug)]
#[cfg_attr(test, derive(Clone, PartialEq))]
struct Trade {
    planned: TradePlanned,
    /// The trades that this one continues, and itself. What the orders of all of them still fill
    /// comes here.
    chain: Vec<TradeId>,
    exposure: ExposureKey,
    state: TradeState,
    seen: Seen,
    /// Since when none of its orders can fill any more, and none of those of the trades that it
    /// continues.
    quiet: Option<QuestionNo>,
    /// The time of the record that said that the trade is flat. The wait for the fees runs from it.
    flat_at: TsNs,
    /// The newest revision.
    receipt: Option<ReceiptIssued>,
}

/// What the last step has left, so that this one knows what is new.
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(test, derive(PartialEq))]
struct Seen {
    counts: Counts,
    exits: usize,
}

/// The plan of a new trade, as its approval names it.
pub(super) fn planned(trade_id: TradeId, account: AccountRef, intent: &Intent) -> TradePlanned {
    let (contract, source, config, market) = match &intent.entry {
        Entry::Strategy {
            proposal,
            plan_epoch,
            wealth_plan,
            ..
        } => {
            let source = TradeSource::Strategy {
                strategy: proposal.strategy.clone(),
                scanner: proposal.scanner.clone(),
                plan_epoch: *plan_epoch,
                decision_id: proposal.decision_id,
                wealth_plan: *wealth_plan,
            };
            (
                &proposal.contract,
                source,
                proposal.config,
                &proposal.market,
            )
        }
        Entry::Manual {
            decision_id,
            config,
            ticket,
        } => {
            let source = TradeSource::Manual {
                decision_id: *decision_id,
                wealth_plan: ticket.wealth_plan,
            };
            (&ticket.contract, source, *config, &ticket.market)
        }
    };
    TradePlanned {
        trade_id,
        account,
        book: intent.book,
        continuation_of: None,
        source,
        management: management_of(&intent.entry),
        instrument: contract.underlying(),
        structure: Structure::Single,
        config_version: config.number,
        vix_at_entry: market.vix,
    }
}

impl Trades {
    /// Opens the trade of a new entry.
    pub(super) fn enter(
        &mut self,
        planned: TradePlanned,
        contract: ContractId,
        series: OptionSeries,
    ) {
        let exposure = ExposureKey {
            account: planned.account.clone(),
            holding: Holding::Contract(contract),
        };
        self.open(planned, exposure, series);
    }

    /// Opens a trade that continues one that has ended, in the same contract. `None` when there is
    /// no such trade.
    fn go_on(&mut self, planned: TradePlanned) -> Option<()> {
        let ended = self.ledger.get(planned.continuation_of?)?;
        let (exposure, series) = (ended.id.exposure.clone(), ended.series.clone());
        self.open(planned, exposure, series);
        Some(())
    }

    fn open(&mut self, planned: TradePlanned, exposure: ExposureKey, series: OptionSeries) {
        let before = planned.continuation_of.and_then(|id| self.newest(id));
        let mut chain = before.map_or_else(Vec::new, |trade| trade.chain.clone());
        chain.push(planned.trade_id);
        let id = AllocationId {
            exposure: exposure.clone(),
            trade_id: planned.trade_id,
        };
        let allocation = Allocation::new(id, planned.book, planned.management, series);
        self.ledger.open(allocation);
        self.trades.push(Trade {
            planned,
            chain,
            exposure,
            state: TradeState::Planned,
            seen: Seen::default(),
            quiet: None,
            flat_at: TsNs(0),
            receipt: None,
        });
    }

    /// The newest trade that takes what an order of this trade fills.
    fn newest(&self, trade_id: TradeId) -> Option<&Trade> {
        let mut trades = self.trades.iter().rev();
        trades.find(|trade| trade.chain.contains(&trade_id))
    }

    /// Whether the owner has opened it.
    pub(super) fn is_manual(&self, trade_id: TradeId) -> bool {
        let trade = self.newest(trade_id);
        trade.is_some_and(|trade| matches!(trade.planned.source, TradeSource::Manual { .. }))
    }

    /// The version of the strategy that has opened it.
    pub(super) fn strategy_of(&self, trade_id: TradeId) -> Option<&StrategyRef> {
        match &self.newest(trade_id)?.planned.source {
            TradeSource::Strategy { strategy, .. } => Some(strategy),
            TradeSource::Manual { .. } | TradeSource::External => None,
        }
    }

    /// The trades whose orders fill for this one, itself last.
    pub(super) fn chain(&self, trade_id: TradeId) -> &[TradeId] {
        let trade = self.newest(trade_id);
        trade.map_or(&[], |trade| trade.chain.as_slice())
    }

    /// The same of every trade.
    pub(super) fn chains(&self) -> BTreeMap<TradeId, &[TradeId]> {
        let trades = self.trades.iter();
        let chains = trades.flat_map(|it| it.chain.iter().map(|id| (*id, it.chain.as_slice())));
        // The newest one stays.
        chains.collect()
    }

    /// The values that an exit of this trade goes by: those of the version that it was made under.
    pub(super) fn ladder(&self, trade_id: TradeId, turn: &Turn) -> Option<LadderSettings> {
        let trade = self.newest(trade_id)?;
        Some((turn.wiring.ladder)(trade.planned.config_version))
    }

    /// The values of its shield, from the same version.
    pub(super) fn shield(
        &self,
        trade_id: TradeId,
        shield: Shield,
        turn: &Turn,
    ) -> Option<ShieldSettings> {
        let trade = self.newest(trade_id)?;
        Some((turn.wiring.shield)(trade.planned.config_version, shield))
    }

    /// What the window before the close asks about a trade.
    pub(super) fn held(&self, trade_id: TradeId) -> Option<Held<'_>> {
        let share = self.ledger.get(trade_id)?;
        let planned = &self.newest(trade_id)?.planned;
        Some(Held {
            series: &share.series,
            management: &share.management,
            version: planned.config_version,
            strategy: match &planned.source {
                TradeSource::Strategy { strategy, .. } => Some(strategy),
                TradeSource::Manual { .. } | TradeSource::External => None,
            },
        })
    }

    /// How the oldest of the trades that this one continues was planned.
    pub(super) fn first_plan(&self, trade_id: TradeId) -> Option<&TradePlanned> {
        let first = self.chain(trade_id).first()?;
        let mut trades = self.trades.iter();
        let trade = trades.find(|trade| trade.planned.trade_id == *first)?;
        Some(&trade.planned)
    }

    /// What the broker holds of a contract, by an answer that is newer than the last execution in
    /// it. `None` while there is no such answer (REQ-PRT-017).
    pub(super) fn broker_long(&self, exposure: &ExposureKey) -> Option<i64> {
        self.positions.broker_long(exposure)
    }

    /// Whether the connection to the venue is lost.
    pub(super) const fn is_cut_off(&self) -> bool {
        self.positions.is_cut_off()
    }

    /// Takes an execution of an order of this trade. When all that share it have ended, another one
    /// goes on after them. `None` when the ledger has it already.
    pub(super) fn book(
        &mut self,
        trade_id: TradeId,
        order_id: OrderId,
        report: &ExecutionReport,
        turn: &mut Turn,
    ) -> Result<Option<Booked>, IdError> {
        let newest = self.newest(trade_id);
        if self.ledger.can_be_taken(&report.key)
            && let Some(newest) = newest
            && self.ledger.needs_another(&newest.chain, report)
        {
            self.go_on_after(newest.planned.trade_id, turn)?;
        }
        Ok(self.take(trade_id, order_id, report, turn.ts_ns))
    }

    /// The part of `book` that a restart does again.
    fn take(
        &mut self,
        trade_id: TradeId,
        order_id: OrderId,
        report: &ExecutionReport,
        now: TsNs,
    ) -> Option<Booked> {
        if !self.ledger.can_be_taken(&report.key) {
            return None;
        }
        let newest = self.newest(trade_id)?;
        let (chain, exposure) = (newest.chain.clone(), newest.exposure.clone());
        let long = self.ledger.long(&exposure);
        let mut follows = self.ledger.give_back(&report.key, order_id);
        let mut booked = self.ledger.book(&chain, order_id, report, now)?;
        follows.append(&mut booked.follows);
        booked.follows = follows;
        if booked.moves {
            let by = self.ledger.long(&exposure) - long;
            let id = report.key.native_exec_id();
            self.positions.executed(&exposure, id, by);
        }
        Some(booked)
    }

    /// Keeps an execution of which nobody knows whose it is. Gives what follows from it for the
    /// trades, and `None` when it is known. A sale lowers what is held of its contract at once.
    pub(super) fn keep_unmatched(
        &mut self,
        report: &ExecutionReport,
        now: TsNs,
    ) -> Option<Vec<(TradeId, Event)>> {
        let exposure = report.contract.holding.clone().map(|holding| ExposureKey {
            account: report.key.account().clone(),
            holding,
        });
        let long = exposure.as_ref().map(|it| self.ledger.long(it));
        let follows = self.ledger.keep_unmatched(report, now)?;
        if let Some((exposure, long)) = exposure.zip(long) {
            let by = self.ledger.long(&exposure) - long;
            let id = report.key.native_exec_id();
            self.positions.executed(&exposure, id, by);
        }
        Some(follows)
    }

    /// Gives each sale that no order of the engine can have made to the trade that it was of, as
    /// soon as arithmetic says which. Until then the contract is set apart, and the owner is asked
    /// (13 §1).
    pub(super) fn assign_sales(&mut self, orders: &Orders, turn: &mut Turn) -> Result<(), IdError> {
        for exposure in self.ledger.sold_by_nobody(&turn.account) {
            let can_be_ours =
                |(sale, _): (&ExecutionReport, i64)| orders.can_have_sold(&exposure, &sale.ids);
            if self.ledger.sales_of_nobody(&exposure).any(can_be_ours) {
                continue;
            }
            while let Some((key, trade_id, qty)) = self.ledger.whose(&exposure) {
                self.assign(&key, trade_id, qty, turn)?;
            }
            self.positions.reopened(&exposure, &self.ledger, turn)?;
        }
        Ok(())
    }

    /// The owner says that this sale, or this outcome at expiry, was of this trade. It takes no more
    /// than the trade holds. The rest stays open.
    pub(super) fn assign_sale(
        &mut self,
        key: &ExecKey,
        trade_id: TradeId,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        if let Some((exposure, part)) = self.part_named(key, trade_id, turn) {
            self.positions.moved(&exposure);
            // What is left for the others follows by arithmetic, in the same step.
            return self.ends(&part, turn);
        }
        let unknown = |kind: &str, id: String| {
            let evidence = [("kind", kind.to_owned()), ("id", id)];
            let evidence = evidence.map(|(name, text)| (name, EvidenceValue::Text(text)));
            Reason::new(ReasonCode::UnknownId, evidence)
        };
        let of_a_trade = || {
            let (exposure, _, qty) = self.ledger.oversold(key)?;
            Some((exposure, qty))
        };
        let Some((exposure, open)) = self.ledger.unassigned(key).or_else(of_a_trade) else {
            turn.refuse(unknown("sale", key.native_exec_id().to_owned()));
            return Ok(());
        };
        // Neither one that is over nor the one that has sold it holds anything.
        let share = self.ledger.get(trade_id);
        let share = share.filter(|it| it.id.exposure == exposure);
        let Some(held) = share.map(Allocation::held).filter(|held| *held > 0) else {
            turn.refuse(unknown("position", trade_id.to_string()));
            return Ok(());
        };
        self.assign(key, trade_id, open.min(held), turn)?;
        self.positions.reopened(&exposure, &self.ledger, turn)
    }

    /// The part of an outcome at expiry that this trade gets when the owner says so.
    fn part_named(
        &self,
        key: &ExecKey,
        trade_id: TradeId,
        turn: &Turn,
    ) -> Option<(ExposureKey, Part)> {
        let share = self.ledger.get(trade_id).filter(|it| !it.is_over())?;
        let (exposure, series) = (&share.id.exposure, &share.series);
        if turn.ts_ns.0 < series.times.last_trade().0 {
            return None;
        }
        let close = official_close(series, turn);
        let part = settlement::named((key, trade_id), exposure, &self.ledger, series, close)?;
        Some((exposure.clone(), part))
    }

    fn assign(
        &mut self,
        key: &ExecKey,
        trade_id: TradeId,
        qty: i64,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let mut events = self.ledger.assign(key, trade_id, qty).into_iter();
        if let Some((_, assigned)) = events.next() {
            let record = turn.record(Some(trade_id), assigned)?;
            for (trade_id, entry) in events.chain(self.ledger.charge_what_waited()) {
                turn.record_after(record, Some(trade_id), [entry])?;
            }
        }
        Ok(())
    }

    /// Opens a trade that continues one that has ended, with the same source and the same policy
    /// (T-FSM-139, T-FSM-313).
    fn go_on_after(&mut self, ended: TradeId, turn: &mut Turn) -> Result<(), IdError> {
        let (Some(trade), Some(allocation)) = (self.newest(ended), self.ledger.get(ended)) else {
            return Ok(());
        };
        let trade_id = TradeId::draw(turn.wiring.ids, turn.ts_ns)?;
        let planned = TradePlanned {
            trade_id,
            continuation_of: Some(ended),
            management: allocation.management,
            ..trade.planned.clone()
        };
        turn.record(Some(trade_id), Event::TradePlanned(planned.clone()))?;
        self.go_on(planned);
        Ok(())
    }

    /// Asks the broker what it holds, at the end of this step, and once more when its answer does
    /// not name the contract. Gives the last question before that: for the two functions below only
    /// an answer to a later one counts.
    pub(super) fn ask_positions(&mut self, exposure: &ExposureKey) -> QuestionNo {
        self.positions.want(exposure)
    }

    /// Whether the broker has said since then that it holds what the trades hold. One that has left
    /// the contract out twice in a row holds nothing (09 §5).
    pub(super) fn agrees(&self, exposure: &ExposureKey, since: QuestionNo) -> bool {
        self.positions.agrees(exposure, since, &self.ledger)
    }

    /// Whether the broker has named the contract since then, with what the trades hold. A watch for
    /// late fills ends only on that: a contract that no answer names is not zero there (T-FSM-168).
    pub(super) fn shows_what_is_held(&self, exposure: &ExposureKey, since: QuestionNo) -> bool {
        self.positions.names_it(exposure, since) && self.agrees(exposure, since)
    }

    /// Takes what the broker says about the end of a position at its expiry. The report is recorded
    /// at once, and it is booked when it fits what the trades hold.
    pub(super) fn expired(&mut self, report: ExpiryReport, turn: &mut Turn) -> Result<(), IdError> {
        if self.ledger.has_outcome(&report.key) {
            return Ok(());
        }
        let exposure = settlement::exposure_of(&report);
        let holders = exposure.as_ref().map(|it| self.ledger.holders(it));
        // Of several nobody knows yet whose it is.
        let trade_id = match holders.as_deref() {
            Some([(trade_id, _)]) => Some(*trade_id),
            _ => None,
        };
        let series = exposure.as_ref().and_then(|it| self.ledger.series_in(it));
        let ending = series.and_then(|it| Ending::of(&report, it, official_close(it, turn)));
        let fact = BrokerFact::Expiry {
            report: report.clone(),
            closed_at: ending.map(|it| it.closed_at()),
        };
        let now = ExecutionConfirmed { fact, trade_id };
        let event = event_of(now, self.ledger.corrects(&report.key));
        let record = turn.record(trade_id, event)?;
        let outcome = Outcome::new(report, turn.ts_ns, record);
        self.ledger.keep_outcome(outcome);
        Ok(())
    }

    /// The connection to the venue is lost or made.
    pub(super) fn connection(&mut self, is_lost: bool) {
        self.positions.connection(is_lost);
    }

    /// The broker says what it holds, and nobody has asked for it on this connection.
    pub(super) fn sent(&mut self, positions: &[PositionReport]) {
        self.positions.sent(positions, &self.ledger);
    }

    /// The broker has answered what it holds.
    pub(super) fn answered(
        &mut self,
        to: QuestionNo,
        positions: &[PositionReport],
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        self.positions.answered(to, positions, &self.ledger, turn)
    }

    /// Lets every trade go where its orders and the ledger stand now, and asks the broker what it
    /// holds when that decides something.
    pub(super) fn follow(&mut self, orders: &mut Orders, turn: &mut Turn) -> Result<(), IdError> {
        let mut lacks = self.follow_each(orders, turn)?;
        if self.settle(turn)? {
            lacks = self.follow_each(orders, turn)?;
        }
        self.positions.ask(lacks, turn);
        Ok(())
    }

    fn follow_each(
        &mut self,
        orders: &mut Orders,
        turn: &mut Turn,
    ) -> Result<Vec<QuestionNo>, IdError> {
        let Self {
            ledger,
            trades,
            positions,
            exits,
            ..
        } = self;
        let mut lacks = Vec::new();
        for trade in trades {
            let exit_stands = exits.contains_key(&trade.planned.trade_id);
            lacks.extend(trade.follow(exit_stands, orders, ledger, positions, turn)?);
        }
        Ok(lacks)
    }

    /// Books the ends of the positions whose contract has expired, as far as they are known, and
    /// says of the others that they are open. Gives whether anything was booked.
    fn settle(&mut self, turn: &mut Turn) -> Result<bool, IdError> {
        let pending = self.trades.iter();
        let pending = pending.filter(|it| it.state == TradeState::ExpiryPendingSettlement);
        let mut exposures: Vec<_> = pending.map(|it| it.exposure.clone()).collect();
        exposures.extend(self.ledger.outcomes().iter().filter_map(Outcome::exposure));
        let mut is_booked = false;
        for (at, exposure) in exposures.iter().enumerate() {
            if !exposures.iter().take(at).any(|it| it == exposure) {
                is_booked |= self.settle_in(exposure, turn)?;
            }
        }
        Ok(is_booked)
    }

    fn settle_in(&mut self, exposure: &ExposureKey, turn: &mut Turn) -> Result<bool, IdError> {
        let Some(series) = self.ledger.series_in(exposure) else {
            return Ok(false);
        };
        let over_for = turn.ts_ns.0.saturating_sub(series.times.last_trade().0);
        if over_for < 0 {
            return Ok(false);
        }
        let Judged { parts, differs } =
            settlement::judge(exposure, &self.ledger, series, official_close(series, turn));
        let holders = self.ledger.holders(exposure);
        for part in &parts {
            self.ends(part, turn)?;
        }
        let left = self.ledger.holders(exposure);
        if left != holders {
            self.positions.moved(exposure);
        }
        let wait = i64::try_from(turn.wiring.waits.settlement_report.as_nanos());
        let is_late = over_for >= wait.unwrap_or(i64::MAX) && !left.is_empty();
        let unsettled = match differs {
            None if is_late => Some(Unsettled(None)),
            differs => differs.map(|ended| Unsettled(Some(ended))),
        };
        self.positions
            .expired(exposure, unsettled, &self.ledger, turn)?;
        Ok(!parts.is_empty())
    }

    fn ends(&mut self, part: &Part, turn: &mut Turn) -> Result<(), IdError> {
        let follows = self.ledger.end(part);
        turn.record_after(part.outcome.record, Some(part.trade_id), follows)?;
        for (trade_id, entry) in self.ledger.charge_what_waited() {
            turn.record_after(part.outcome.record, Some(trade_id), [entry])?;
        }
        self.deliver(part, turn)
    }

    /// The stock that an end of this trade delivers.
    fn stock_of(&self, trade_id: TradeId) -> Option<ExposureKey> {
        let trade = self.newest(trade_id)?;
        Some(ExposureKey {
            account: trade.exposure.account.clone(),
            holding: Holding::DeliveredStock(trade.planned.instrument),
        })
    }

    /// The shares that come with an outcome are a position of their own. Nobody planned it and no
    /// order ever touches it (09 §5a, REQ-A-023).
    fn deliver(&mut self, part: &Part, turn: &mut Turn) -> Result<(), IdError> {
        let Some((known, lot)) = self.ledger.delivery(part) else {
            return Ok(());
        };
        let (Some(trade), Some(exposure)) =
            (self.newest(part.trade_id), self.stock_of(part.trade_id))
        else {
            return Ok(());
        };
        let cause = part.outcome.record;
        let trade_id = match known {
            Some(trade_id) => trade_id,
            None => {
                let trade_id = TradeId::draw(turn.wiring.ids, turn.ts_ns)?;
                let planned = of_nobody(trade_id, &trade.planned);
                let state = TradeState::Open;
                let opened = TradeStateChanged { trade_id, state };
                let events = [
                    Event::TradePlanned(planned),
                    Event::TradeStateChanged(opened),
                ];
                turn.record_after(cause, Some(trade_id), events)?;
                self.positions.moved(&exposure);
                trade_id
            }
        };
        let id = AllocationId { exposure, trade_id };
        let changed = delivered(id, lot, part);
        self.ledger.keep_delivered(changed.clone());
        turn.record_after(cause, Some(trade_id), [Event::AllocationChanged(changed)])
    }
}

/// A trade that nobody planned, on the account of this one.
pub(super) fn of_nobody(trade_id: TradeId, beside: &TradePlanned) -> TradePlanned {
    TradePlanned {
        trade_id,
        continuation_of: None,
        source: TradeSource::External,
        management: Management::Unresolved,
        vix_at_entry: None,
        ..beside.clone()
    }
}

/// The event of a fact, which can correct an earlier one.
const fn event_of(now: ExecutionConfirmed, corrects: Option<NonZeroU32>) -> Event {
    match corrects {
        Some(corrects) => Event::ExecutionCorrected(ExecutionCorrected { now, corrects }),
        None => Event::ExecutionConfirmed(now),
    }
}

/// The position of the shares that came with an outcome.
fn delivered(allocation: AllocationId, lot: Lot, part: &Part) -> AllocationChanged {
    AllocationChanged {
        allocation,
        management: Management::Unresolved,
        open_qty: lot.qty_open,
        avg_cost: lot.cost,
        lots: vec![lot],
        execution: Some(part.outcome.report.key.clone()),
    }
}

/// The official close of the day on which a series expires, as the market data has it.
fn official_close(series: &OptionSeries, turn: &Turn) -> Option<Px> {
    (turn.wiring.official_close)(series.underlying, series.expiry)
}

impl Trade {
    const fn is_over(&self) -> bool {
        matches!(
            self.state,
            TradeState::ClosedFinal | TradeState::Abandoned(_)
        )
    }

    /// Goes through the rows of the table as long as one applies. Gives since when an answer of the
    /// broker is needed that is not there. `exit_stands` says that an exit of it is decided.
    fn follow(
        &mut self,
        exit_stands: bool,
        orders: &mut Orders,
        ledger: &mut Ledger,
        positions: &mut Positions,
        turn: &mut Turn,
    ) -> Result<Option<QuestionNo>, IdError> {
        let trade_id = self.planned.trade_id;
        let Some(allocation) = ledger.get(trade_id) else {
            return Ok(None);
        };
        let counts = allocation.counts();
        if self.is_over() {
            if counts != self.seen.counts {
                self.seen.counts = counts;
                self.revise(ledger, turn)?;
            }
            return Ok(None);
        }
        let standing = orders.standing(&self.chain, ledger);
        self.quiet = match self.quiet {
            _ if standing.can_fill => None,
            None => Some(positions.now()),
            quiet => quiet,
        };
        self.estimate(&standing, ledger, positions, turn)?;
        let mut has_moved = counts.moves > self.seen.counts.moves;
        // The money of an execution was missing when the trade went flat.
        if self.state == TradeState::FlatPendingFinal && self.receipt.is_none() && !has_moved {
            self.issue(ReceiptStatus::Provisional, ledger, turn)?;
        }
        let is_exiting = exit_stands
            || counts.sells > self.seen.counts.sells
            || standing.exits > self.seen.exits;
        let now = turn.ts_ns;
        while let Some(state) = self.next(&standing, has_moved, is_exiting, ledger, positions, now)
        {
            // It opens a trade once in a step. No other row goes back, so this comes to an end.
            has_moved &= state != TradeState::Open;
            self.go(state, orders, ledger, positions, turn)?;
        }
        self.seen = Seen {
            counts: ledger.get(trade_id).map_or(counts, Allocation::counts),
            exits: standing.exits,
        };
        Ok(self.lacks(&standing, ledger, positions))
    }

    /// The state that the trade goes to, by the rows of 08 §Trade cycle. `has_moved` says that what
    /// it holds has changed since the last step, and `is_exiting` that an exit is decided or sells.
    fn next(
        &self,
        standing: &Standing,
        has_moved: bool,
        is_exiting: bool,
        ledger: &Ledger,
        positions: &Positions,
        now: TsNs,
    ) -> Option<TradeState> {
        let allocation = ledger.get(self.planned.trade_id)?;
        let is_expired = now.0 >= allocation.series.times.last_trade().0;
        let counts = allocation.counts();
        let is_flat = || self.is_flat(QuestionNo::default(), ledger, positions);
        let can_be_final = || self.can_be_final(ledger, positions);
        match &self.state {
            // It opens with an execution.
            TradeState::Planned if self.planned.continuation_of.is_some() => Some(TradeState::Open),
            TradeState::Planned if standing.not_sent.is_some() => {
                Some(TradeState::Abandoned(standing.not_sent.clone()))
            }
            TradeState::Planned if standing.is_sent => Some(TradeState::EntryWorking),
            TradeState::EntryWorking if counts.moves > 0 => Some(TradeState::Open),
            TradeState::EntryWorking if !standing.entry_can_fill => {
                Some(TradeState::Abandoned(None))
            }
            TradeState::FlatEntryWorking | TradeState::FlatPendingFinal if has_moved => {
                Some(TradeState::Open)
            }
            TradeState::Open | TradeState::Exiting if standing.entry_can_fill && is_flat() => {
                Some(TradeState::FlatEntryWorking)
            }
            TradeState::Open
            | TradeState::Exiting
            | TradeState::FlatEntryWorking
            | TradeState::ExpiryPendingSettlement
                if can_be_final() =>
            {
                Some(TradeState::FlatPendingFinal)
            }
            // Nothing can be sold any more. What is left ends as the broker says.
            TradeState::Open | TradeState::Exiting if is_expired && allocation.held() != 0 => {
                Some(TradeState::ExpiryPendingSettlement)
            }
            TradeState::Open if is_exiting && allocation.held() > 0 => Some(TradeState::Exiting),
            TradeState::FlatPendingFinal
                if ledger.is_charged(allocation) && self.can_end(standing, ledger, positions) =>
            {
                Some(TradeState::ClosedFinal)
            }
            _ => None,
        }
    }

    /// Whether everything is sold again, and the broker, asked after `since` and after the last
    /// execution, holds what the trades hold.
    fn is_flat(&self, since: QuestionNo, ledger: &Ledger, positions: &Positions) -> bool {
        let allocation = ledger.get(self.planned.trade_id);
        allocation.is_some_and(Allocation::is_closed)
            && positions.agrees(&self.exposure, since, ledger)
    }

    /// The closure barrier (REQ-ACC-011): it is flat, no order can fill any more, and the broker
    /// was asked after the last one had ended.
    fn can_be_final(&self, ledger: &Ledger, positions: &Positions) -> bool {
        let quiet = self.quiet;
        quiet.is_some_and(|quiet| self.is_flat(quiet, ledger, positions))
    }

    /// Whether the trade ends as soon as its fees are known: all its other money is in the books,
    /// and nobody has taken an execution in its contract, which can turn out to be its own. One in
    /// a contract that the mapping does not know counts only when it names one of its orders: the
    /// owner can hold anything in the same account, and what the broker holds of this contract is
    /// asked for anyway.
    fn can_end(&self, standing: &Standing, ledger: &Ledger, positions: &Positions) -> bool {
        let allocation = ledger.get(self.planned.trade_id);
        self.can_be_final(ledger, positions)
            && allocation.is_some_and(|it| it.work_out().is_booked)
            && !standing.is_named
            && !ledger.has_unmatched_in(&self.exposure)
    }

    /// Books an estimate for the fees that no report has named in time (09 §5).
    fn estimate(
        &self,
        standing: &Standing,
        ledger: &mut Ledger,
        positions: &Positions,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let wait = i64::try_from(turn.wiring.waits.fee_report.as_nanos()).unwrap_or(i64::MAX);
        let is_time = turn.ts_ns.0 >= self.flat_at.0.saturating_add(wait);
        let is_waiting = self.state == TradeState::FlatPendingFinal;
        if !is_waiting || !is_time || !self.can_end(standing, ledger, positions) {
            return Ok(());
        }
        let schedule = (turn.wiring.fees)(self.planned.instrument);
        let entries = schedule.and_then(|schedule| ledger.estimate(&self.chain, &schedule));
        for entry in entries.into_iter().flatten() {
            turn.record(Some(self.planned.trade_id), entry)?;
        }
        Ok(())
    }

    fn go(
        &mut self,
        state: TradeState,
        orders: &mut Orders,
        ledger: &mut Ledger,
        positions: &mut Positions,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let trade_id = self.planned.trade_id;
        if state == TradeState::ClosedFinal {
            self.issue(ReceiptStatus::Final, ledger, turn)?;
        }
        let was = self.stand(state.clone(), turn.ts_ns, ledger);
        let changed = TradeStateChanged { trade_id, state };
        turn.record(Some(trade_id), Event::TradeStateChanged(changed))?;
        match &self.state {
            TradeState::FlatPendingFinal => {
                self.issue(ReceiptStatus::Provisional, ledger, turn)?;
            }
            TradeState::Open if was == TradeState::FlatPendingFinal => {
                self.void(turn)?;
                positions.reopened(&self.exposure, ledger, turn)?;
            }
            // The version of the entry decides, whatever is in force now.
            TradeState::FlatEntryWorking
                if (turn.wiring.cancels_remainder)(self.planned.config_version) =>
            {
                orders.cancel_remainder(trade_id, turn)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Stands in this state, by a record of this time. Gives the state before it.
    fn stand(&mut self, state: TradeState, at: TsNs, ledger: &mut Ledger) -> TradeState {
        if state == TradeState::FlatPendingFinal {
            self.flat_at = at;
        }
        let was = mem::replace(&mut self.state, state);
        if self.is_over() {
            ledger.close(self.planned.trade_id);
        }
        was
    }

    /// Since when an answer of the broker is needed that is not there.
    fn lacks(
        &self,
        standing: &Standing,
        ledger: &Ledger,
        positions: &Positions,
    ) -> Option<QuestionNo> {
        let allocation = ledger.get(self.planned.trade_id)?;
        let since = match self.quiet {
            _ if self.is_over() || !allocation.is_closed() => return None,
            Some(quiet) => quiet,
            // A sell that still works has to end first.
            None if !standing.entry_can_fill => return None,
            None => QuestionNo::default(),
        };
        positions.lacks(&self.exposure, since)
    }

    /// A correction after the end is a new revision, and no earlier one is changed (REQ-ACC-005).
    fn revise(&mut self, ledger: &Ledger, turn: &mut Turn) -> Result<(), IdError> {
        let Some(last) = &self.receipt else {
            return Ok(());
        };
        let allocation = ledger.get(self.planned.trade_id);
        if allocation.and_then(receipt::figures).as_ref() == Some(&last.figures) {
            return Ok(());
        }
        let correction = match &last.status {
            ReceiptStatus::Revised { correction, .. } => correction.saturating_add(1),
            _ => NonZeroU32::MIN,
        };
        let before = Box::new(last.figures.clone());
        let status = ReceiptStatus::Revised { correction, before };
        self.issue(status, ledger, turn)
    }

    /// The trade was opened again, so its receipt ends. The next one is another receipt (09 §4).
    fn void(&mut self, turn: &mut Turn) -> Result<(), IdError> {
        if let Some(last) = self.receipt.take() {
            let void = ReceiptIssued {
                status: ReceiptStatus::Void,
                ..last
            };
            turn.record(Some(void.trade_id), Event::ReceiptIssued(void))?;
        }
        Ok(())
    }

    fn issue(
        &mut self,
        status: ReceiptStatus,
        ledger: &Ledger,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let allocation = ledger.get(self.planned.trade_id);
        let Some(figures) = allocation.and_then(receipt::figures) else {
            return Ok(());
        };
        let receipt_id = match &self.receipt {
            Some(last) => last.receipt_id,
            None => ReceiptId::draw(turn.wiring.ids, turn.ts_ns)?,
        };
        let issued = self.receipt_with(receipt_id, status, figures);
        self.receipt = Some(issued.clone());
        turn.record(Some(issued.trade_id), Event::ReceiptIssued(issued))?;
        Ok(())
    }

    fn receipt_with(
        &self,
        receipt_id: ReceiptId,
        status: ReceiptStatus,
        figures: ReceiptFigures,
    ) -> ReceiptIssued {
        let strategy = match &self.planned.source {
            TradeSource::Strategy { strategy, .. } => Some(strategy.clone()),
            TradeSource::Manual { .. } | TradeSource::External => None,
        };
        ReceiptIssued {
            receipt_id,
            trade_id: self.planned.trade_id,
            status,
            figures,
            account: self.planned.account.clone(),
            book: self.planned.book,
            strategy,
            config_version: self.planned.config_version,
        }
    }
}

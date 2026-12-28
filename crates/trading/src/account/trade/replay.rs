//! Reads the trades and their ledger back from the records of the account.
//!
//! A fact goes through the function that the running engine gave it to, and what follows from it is
//! worked out again. The records of what followed are compared with that, and never read as a
//! second way to the state. Two things follow from no fact, because no record says that their time
//! has come: the end of a position at its expiry, and an estimate of fees. Their own records do.

use super::super::ledger::{Allocation, Charged, Ledger, key_of};
use super::super::orders::{Order, Orders};
use super::super::settlement::{self, Judged, Outcome, Part};
use super::super::{RestoreError, receipt};
use super::{Trade, Trades, delivered, event_of};
use intellect_core::contract::{AllocationId, ContractId, ExposureKey, OptionSeries};
use intellect_core::event::{
    AllocationChanged, BrokerFact, CommissionReported, Event, ExecutionConfirmed,
    OrderCancelRequested, OrderCreated, OrderFill, ReceiptIssued, ReconcileMismatch, Record,
    TradePlanned,
};
use intellect_core::id::{EventId, OrderId, TradeId};
use intellect_core::num::{Pct, Px, Qty};
use intellect_core::reason::Reason;
use intellect_core::scope::ExecKey;
use intellect_core::signal_types::StrategyRef;
use intellect_core::trading_types::{
    CancelCause, EntryKind, ExpiryOutcome, Management, ReceiptStatus, TradeSource, TradeState,
};
use std::collections::HashSet;
use std::mem;
use std::num::NonZeroU32;
use std::time::Duration;

/// What the wiring lends to a restart.
pub struct Lent<'a> {
    /// The record of a contract in the version that is named, or why there is none.
    pub series: &'a dyn Fn(&ContractId, NonZeroU32) -> Result<OptionSeries, Reason>,
    /// `lane.{lane}.order_timeout_s` in this version of the strategy, whichever is in force now.
    /// `None` when the version cannot be read. It is asked once for each entry of a strategy.
    pub entry_timeout: &'a dyn Fn(&StrategyRef) -> Option<Duration>,
}

/// A record that this build would have written otherwise.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    /// The record itself. When it is missing, the one that it had to follow.
    pub record: EventId,
    pub recorded: Option<Event>,
    pub worked_out: Option<Event>,
}

pub(in crate::account) struct Replay<'a> {
    lent: &'a Lent<'a>,
    trades: Trades,
    /// The plans of trades whose order has not said yet in which contract they are. The record of an
    /// order that never left can have been lost with its commit, and then its plan stays here.
    planned: Vec<TradePlanned>,
    /// The trades that only hold delivered shares.
    of_shares: Vec<TradeId>,
    /// The sells with whose cancel the owner has taken a position over.
    taken_over: HashSet<OrderId>,
    /// What has to follow the facts so far, with the record that it follows from.
    expected: Vec<(EventId, Event)>,
    /// What the journal says about ends at the expiry, until all of it is there.
    ends: Vec<End>,
    differences: Vec<Difference>,
}

/// A record that follows from an outcome.
struct End {
    outcome: EventId,
    exposure: ExposureKey,
    record: EventId,
    event: Event,
}

impl<'a> Replay<'a> {
    pub(in crate::account) fn new(lent: &'a Lent<'a>) -> Self {
        Self {
            lent,
            trades: Trades::default(),
            planned: Vec::new(),
            of_shares: Vec::new(),
            taken_over: HashSet::new(),
            expected: Vec::new(),
            ends: Vec::new(),
            differences: Vec::new(),
        }
    }

    /// Takes the next record of the account, which the orders have read already.
    pub(in crate::account) fn read(
        &mut self,
        record: &Record,
        orders: &Orders,
    ) -> Result<(), RestoreError> {
        let id = record.event_id;
        let positions = &mut self.trades.positions;
        match &record.event {
            // A deposit is of no trade.
            Event::LedgerEntryPosted(entry) if entry.trade_id.is_none() => return Ok(()),
            // No fact did it: somebody else manages the position from here on.
            Event::AllocationChanged(changed) if changed.execution.is_none() => {
                let worked_out = self.managed(changed);
                self.compare(id, Some(&record.event), worked_out);
                return Ok(());
            }
            Event::LedgerEntryPosted(_) | Event::AllocationChanged(_) => {
                if !self.is_assigned(record) {
                    self.followed(record);
                }
                return Ok(());
            }
            // Its order follows when it came with one. Without an order it is of shares.
            Event::TradePlanned(planned)
                if planned.source == TradeSource::External && planned.continuation_of.is_none() =>
            {
                self.of_shares.push(planned.trade_id);
                self.planned.push(planned.clone());
                return Ok(());
            }
            Event::TradeStateChanged(changed) if self.of_shares.contains(&changed.trade_id) => {
                return Ok(());
            }
            Event::ReconcileMismatch(it) => positions.recorded(&it.exposure, Some(it.clone())),
            Event::ReconcileResolved(it) => positions.recorded(&it.exposure, None),
            _ => {}
        }
        self.nothing_follows();
        match &record.event {
            Event::TradePlanned(planned) if planned.continuation_of.is_some() => {
                let is_known = self.trades.go_on(planned.clone()).is_some();
                return is_known.then_some(()).ok_or(RestoreError::NoSuchTrade(id));
            }
            Event::TradePlanned(planned) => self.planned.push(planned.clone()),
            Event::OrderCreated(created) => return self.ordered(created, id),
            // Without an order it has bought nothing.
            Event::TradeStateChanged(changed) if self.has_no_order(changed.trade_id) => {}
            Event::TradeStateChanged(changed) => {
                let (trade, ledger) = self.trade(changed.trade_id, id)?;
                trade.stand(changed.state.clone(), record.ts_ns, ledger);
                // An exit of after that is still to be seen: it takes the trade to EXITING.
                if trade.state == TradeState::Open {
                    trade.seen.exits = orders.standing(&trade.chain, ledger).exits;
                }
            }
            Event::OrderCancelRequested(OrderCancelRequested {
                order_id,
                cause: CancelCause::OwnerTakesOver { target_pct },
                ..
            }) => self.taken_over(*order_id, *target_pct, orders),
            Event::ExecutionConfirmed(now) => return self.happened(now, record),
            Event::ExecutionCorrected(corrected) => return self.happened(&corrected.now, record),
            Event::CommissionReported(CommissionReported(fees)) => {
                let charged = self.trades.ledger.charge(fees.clone());
                let is_news = charged.is_some();
                self.compare(
                    id,
                    Some(&record.event),
                    is_news.then(|| record.event.clone()),
                );
                let entry = charged.and_then(|Charged { entry, .. }| entry);
                self.expected.extend(entry.map(|entry| (id, entry)));
            }
            Event::ReceiptIssued(issued) => return self.issued(issued, id),
            Event::ReconcileMismatch(mismatch) => {
                let ledger = &self.trades.ledger;
                let held = Qty::new(ledger.allocated(&mismatch.exposure));
                let worked_out = Event::ReconcileMismatch(ReconcileMismatch {
                    ledger_qty: Qty::new(ledger.long(&mismatch.exposure)),
                    allocated_qty: held,
                    ..mismatch.clone()
                });
                self.compare(id, Some(&record.event), Some(worked_out));
            }
            _ => {}
        }
        Ok(())
    }

    /// The trades after the last record, and where the records differ from them. What the broker
    /// had said about the positions is in no record, so no trade closes before it says it again.
    pub(in crate::account) fn done(mut self) -> (Trades, Vec<Difference>) {
        self.nothing_follows();
        let Trades {
            ledger,
            trades,
            sync,
            ..
        } = &mut self.trades;
        for trade in trades {
            // Every step ends with all of it seen.
            let allocation = ledger.get(trade.planned.trade_id);
            trade.seen.counts = allocation.map(Allocation::counts).unwrap_or_default();
        }
        for it in &self.differences {
            let mut both = it.recorded.iter().chain(&it.worked_out);
            let exposure = both.find_map(|event| exposure_of(event, ledger));
            if !sync.in_doubt.contains(&exposure) {
                sync.in_doubt.push(exposure);
            }
        }
        (self.trades, self.differences)
    }

    /// The first order of a trade says in which contract it is.
    fn ordered(&mut self, created: &OrderCreated, record: EventId) -> Result<(), RestoreError> {
        let is_its = |planned: &TradePlanned| planned.trade_id == created.trade_id;
        if let Some(at) = self.planned.iter().position(is_its) {
            let planned = self.planned.remove(at);
            self.of_shares
                .retain(|trade_id| *trade_id != planned.trade_id);
            let contract = &created.contract;
            let series = (self.lent.series)(&contract.contract_id, contract.series_version);
            let series = series.map_err(|_| RestoreError::NoSeries(record))?;
            self.trades
                .enter(planned, contract.contract_id.clone(), series);
        }
        Ok(())
    }

    fn has_no_order(&self, trade_id: TradeId) -> bool {
        self.planned.iter().any(|it| it.trade_id == trade_id)
    }

    /// Of the owner's takeover only the word counts. Out of `emergency.log` its quantities can rest
    /// on fills that no record has yet (10 §2, ADR-0057).
    fn managed(&mut self, recorded: &AllocationChanged) -> Option<Event> {
        self.nothing_follows();
        let share = self.trades.ledger.get_mut(recorded.allocation.trade_id)?;
        let worked_out = share.is_managed_by(recorded.management);
        let is_a_takeover = matches!(recorded.management, Management::UserManaged { .. });
        Some(Event::AllocationChanged(match is_a_takeover {
            true => recorded.clone(),
            false => worked_out,
        }))
    }

    /// The cancel with which the owner has taken a position over says the policy too: it is the
    /// only record of that while the journal takes none (10 §2). A cancel that was refused is
    /// decided again, also after the owner has given the position back, so only the first counts.
    fn taken_over(&mut self, order_id: OrderId, target_pct: Option<Pct>, orders: &Orders) {
        let order = orders.get(order_id).map(Order::created);
        let trade = order.and_then(|created| self.trades.newest(created.trade_id));
        let trade_id = trade.map(|trade| trade.planned.trade_id);
        if self.taken_over.insert(order_id)
            && let Some(share) = trade_id.and_then(|id| self.trades.ledger.get_mut(id))
        {
            share.management = Management::UserManaged { target_pct };
        }
    }

    fn happened(&mut self, now: &ExecutionConfirmed, record: &Record) -> Result<(), RestoreError> {
        let id = record.event_id;
        let ledger = &mut self.trades.ledger;
        let worked_out = match &now.fact {
            BrokerFact::Fill { execution, order } => {
                let trade_id = now.trade_id.filter(|id| ledger.get(*id).is_some());
                let trade_id = trade_id.ok_or(RestoreError::NoSuchTrade(id))?;
                let heard = record.ts_ns;
                let booked = self.trades.take(trade_id, order.order_id, execution, heard);
                booked.map(|booked| {
                    let follows = booked.follows.into_iter();
                    self.expected.extend(follows.map(|(_, event)| (id, event)));
                    let order = OrderFill {
                        avg_px: booked.avg_px,
                        ..*order
                    };
                    let fact = BrokerFact::Fill {
                        execution: execution.clone(),
                        order,
                    };
                    let trade_id = Some(booked.trade_id);
                    event_of(ExecutionConfirmed { fact, trade_id }, booked.corrects)
                })
            }
            BrokerFact::Unmatched(execution) => {
                let follows = ledger.keep_unmatched(execution, record.ts_ns);
                follows.map(|follows| {
                    let follows = follows.into_iter().map(|(_, event)| (id, event));
                    self.expected.extend(follows);
                    record.event.clone()
                })
            }
            BrokerFact::Expiry { report, .. } => {
                let is_new = !ledger.has_outcome(&report.key);
                let event = event_of(now.clone(), ledger.corrects(&report.key));
                ledger.keep_outcome(Outcome::new(report.clone(), record.ts_ns, id));
                is_new.then_some(event)
            }
        };
        self.compare(id, Some(&record.event), worked_out);
        Ok(())
    }

    fn issued(&mut self, issued: &ReceiptIssued, record: EventId) -> Result<(), RestoreError> {
        let (trade, ledger) = self.trade(issued.trade_id, record)?;
        let is_void = issued.status == ReceiptStatus::Void;
        let last = mem::replace(&mut trade.receipt, (!is_void).then(|| issued.clone()));
        let figures = if is_void {
            last.map(|last| last.figures)
        } else {
            ledger.get(issued.trade_id).and_then(receipt::figures)
        };
        let worked_out = figures.map(|figures| {
            let status = issued.status.clone();
            Event::ReceiptIssued(trade.receipt_with(issued.receipt_id, status, figures))
        });
        let recorded = Event::ReceiptIssued(issued.clone());
        self.compare(record, Some(&recorded), worked_out);
        Ok(())
    }

    fn trade(
        &mut self,
        trade_id: TradeId,
        record: EventId,
    ) -> Result<(&mut Trade, &mut Ledger), RestoreError> {
        let Trades { ledger, trades, .. } = &mut self.trades;
        let mut trades = trades.iter_mut();
        let trade = trades.find(|it| it.planned.trade_id == trade_id);
        let trade = trade.ok_or(RestoreError::NoSuchTrade(record))?;
        Ok((trade, ledger))
    }

    /// Gives a sale of nobody to the trade of this record, when it says so and follows from nothing
    /// before it.
    fn is_assigned(&mut self, record: &Record) -> bool {
        let Event::AllocationChanged(changed) = &record.event else {
            return false;
        };
        let mut expected = self.expected.iter();
        let follows = expected.any(|(_, worked_out)| is_about(worked_out, &record.event));
        let sale = changed.execution.as_ref().filter(|_| !follows);
        let ledger = &self.trades.ledger;
        let is_open =
            |key: &&ExecKey| ledger.unassigned(key).is_some() || ledger.oversold(key).is_some();
        let Some(key) = sale.filter(is_open) else {
            return false;
        };
        self.nothing_follows();
        let (id, ledger) = (record.event_id, &mut self.trades.ledger);
        let trade_id = changed.allocation.trade_id;
        let held = ledger.get(trade_id).map_or(0, Allocation::held);
        let mut follows = ledger
            .assign(key, trade_id, held - changed.open_qty.get())
            .into_iter();
        let worked_out = follows.next().map(|(_, event)| event);
        self.expected.extend(follows.map(|(_, event)| (id, event)));
        let charged = ledger.charge_what_waited().into_iter();
        self.expected.extend(charged.map(|(_, entry)| (id, entry)));
        self.compare(id, Some(&record.event), worked_out);
        true
    }

    /// Takes a record of what followed from a fact.
    fn followed(&mut self, record: &Record) {
        let (id, event) = (record.event_id, record.event.clone());
        let ledger = &mut self.trades.ledger;
        let mut outcomes = ledger.outcomes().iter();
        let outcome = outcomes.find(|it| record.causation_id == Some(it.record.into()));
        let end = outcome.and_then(|it| Some((it.record, it.exposure()?)));
        match (&record.event, end) {
            (_, Some((outcome, exposure))) => self.ends.push(End {
                outcome,
                exposure,
                record: id,
                event,
            }),
            (Event::LedgerEntryPosted(entry), None)
                if matches!(entry.kind, EntryKind::FeeEstimate(_)) =>
            {
                let worked_out = ledger.estimated(entry);
                self.compare(id, Some(&event), worked_out);
            }
            _ => self.matched(id, event),
        }
    }

    /// Everything that follows from the facts so far has been read.
    fn nothing_follows(&mut self) {
        let ends = mem::take(&mut self.ends);
        // Again for each record of the same contract, but then nothing is left to book.
        for End { exposure, .. } in &ends {
            self.end_in(exposure, &ends);
        }
        for End { record, event, .. } in ends {
            self.matched(record, event);
        }
        for (record, event) in mem::take(&mut self.expected) {
            self.compare(record, None, Some(event));
        }
    }

    /// Books the ends in this contract that the journal has as booked.
    fn end_in(&mut self, exposure: &ExposureKey, ends: &[End]) {
        while let Some(parts) = self.next_ends(exposure, ends) {
            self.book(&parts, ends);
        }
    }

    /// What arithmetic divides comes first, as in the running engine. Where it cannot, the owner has
    /// said whose an outcome was, and only the record of the trade says that. `None` when nothing is
    /// left to book.
    fn next_ends(&self, exposure: &ExposureKey, ends: &[End]) -> Option<Vec<Part>> {
        let ledger = &self.trades.ledger;
        let series = ledger.series_in(exposure)?;
        let own = ends.iter().filter(|end| end.exposure == *exposure);
        // The close of then, and not the one that is known today. Only an end in shares needs it,
        // and they have it as their cost, also when what was bought has no price and no entry.
        let mut ended = own.clone();
        let close = ended.find_map(|end| close_by_shares(end, ends, ledger));
        let Judged { mut parts, .. } = settlement::judge(exposure, ledger, series, close);
        // Of the others nothing was known then.
        parts.retain(|part| own.clone().any(|end| end.outcome == part.outcome.record));
        if !parts.is_empty() {
            return Some(parts);
        }
        own.clone().find_map(|end| {
            let Event::AllocationChanged(changed) = &end.event else {
                return None;
            };
            let said = (changed.execution.as_ref()?, changed.allocation.trade_id);
            settlement::named(said, exposure, ledger, series, close).map(|part| vec![part])
        })
    }

    fn book(&mut self, parts: &[Part], ends: &[End]) {
        for part in parts {
            let ledger = &mut self.trades.ledger;
            let mut follows = ledger.end(part);
            let charged = ledger.charge_what_waited().into_iter();
            follows.extend(charged.map(|(_, entry)| entry));
            let cause = part.outcome.record;
            let stock = self.trades.stock_of(part.trade_id);
            if let Some((known, lot)) = self.trades.ledger.delivery(part)
                && let Some(exposure) = stock
            {
                // Which trade has new shares, only the record says.
                let mut ends = ends.iter().filter(|end| end.outcome == cause);
                let new = ends.find_map(|end| holder_of(&exposure, &end.event));
                let trade_id = known.or(new).unwrap_or(part.trade_id);
                self.trades.positions.moved(&exposure);
                let id = AllocationId { exposure, trade_id };
                let changed = delivered(id, lot, part);
                self.trades.ledger.keep_delivered(changed.clone());
                follows.push(Event::AllocationChanged(changed));
            }
            self.expected
                .extend(follows.into_iter().map(|event| (cause, event)));
        }
    }

    /// Compares a record with what had to follow about the same thing.
    fn matched(&mut self, record: EventId, event: Event) {
        let mut expected = self.expected.iter();
        let at = expected.position(|(_, worked_out)| is_about(worked_out, &event));
        let worked_out = at.map(|at| self.expected.remove(at).1);
        self.compare(record, Some(&event), worked_out);
    }

    /// Keeps a difference. The quantities are those of the executions, and the money is that of the
    /// records.
    fn compare(&mut self, record: EventId, recorded: Option<&Event>, worked_out: Option<Event>) {
        if recorded == worked_out.as_ref() {
            return;
        }
        let entries = [recorded, worked_out.as_ref()].map(|it| match it {
            Some(Event::LedgerEntryPosted(entry)) => Some(entry),
            _ => None,
        });
        let [is, was] = entries;
        self.trades.ledger.stand(is, was);
        self.differences.push(Difference {
            record,
            recorded: recorded.cloned(),
            worked_out,
        });
    }
}

#[cfg(test)]
impl Trades {
    /// Only what the records say. The rest is lost with a restart, and it leads to new questions.
    pub(in crate::account) fn by_the_records(&self) -> Self {
        let mut trades = self.trades.clone();
        for trade in &mut trades {
            trade.quiet = None;
            // It is read only while the trade is open.
            if trade.state != TradeState::Open {
                trade.seen.exits = 0;
            }
        }
        Self {
            ledger: self.ledger.clone(),
            trades,
            positions: self.positions.by_the_records(&self.ledger),
            ..Self::default()
        }
    }
}

/// The official close, as the cost of the shares that came with this end. `None` when the broker
/// named a price itself. A report that changed nothing about the shares has no record of them.
fn close_by_shares(end: &End, ends: &[End], ledger: &Ledger) -> Option<Px> {
    let mut outcomes = ledger.outcomes().iter();
    let report = &outcomes.find(|it| it.record == end.outcome)?.report;
    let (ExpiryOutcome::Exercised(delivery) | ExpiryOutcome::Assigned(delivery)) = report.outcome
    else {
        return None;
    };
    if delivery.settlement_px.is_some() {
        return None;
    }
    let mut of_it = ends.iter().filter(|it| it.outcome == end.outcome);
    let recorded = of_it.find_map(|it| match &it.event {
        Event::AllocationChanged(changed) if changed.allocation.exposure != end.exposure => {
            changed.avg_cost
        }
        _ => None,
    });
    recorded.or_else(|| ledger.shares_by(&report.key)?.1.cost)
}

/// The trade that has this stock by the record.
fn holder_of(stock: &ExposureKey, event: &Event) -> Option<TradeId> {
    match event {
        Event::AllocationChanged(AllocationChanged { allocation, .. }) => {
            (allocation.exposure == *stock).then_some(allocation.trade_id)
        }
        _ => None,
    }
}

/// The contract that the record is about. `None` when only the broker could say it.
fn exposure_of(event: &Event, ledger: &Ledger) -> Option<ExposureKey> {
    let trade_id = match event {
        Event::AllocationChanged(it) => return Some(it.allocation.exposure.clone()),
        Event::ReconcileMismatch(it) => return Some(it.exposure.clone()),
        Event::LedgerEntryPosted(it) => it.trade_id,
        Event::ExecutionConfirmed(it) => it.trade_id,
        Event::ExecutionCorrected(it) => it.now.trade_id,
        Event::ReceiptIssued(it) => Some(it.trade_id),
        Event::CommissionReported(it) => return Some(ledger.payer(&it.0.key)?.id.exposure.clone()),
        _ => None,
    };
    Some(ledger.get(trade_id?)?.id.exposure.clone())
}

/// Whether two of the records that follow from a fact are about the same thing, whatever they say.
fn is_about(one: &Event, other: &Event) -> bool {
    match (one, other) {
        (Event::LedgerEntryPosted(one), Event::LedgerEntryPosted(other)) => {
            one.trade_id == other.trade_id
                && mem::discriminant(&one.kind) == mem::discriminant(&other.kind)
                && key_of(&one.kind) == key_of(&other.kind)
        }
        (Event::AllocationChanged(one), Event::AllocationChanged(other)) => {
            one.execution == other.execution && one.allocation == other.allocation
        }
        _ => false,
    }
}

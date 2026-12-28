//! The double-entry ledger of the account (09): each execution once, the lots of each trade first
//! in, first out, and the balanced entries.
//!
//! An allocation keeps its executions, and its lots and its entries are worked out from them. So a
//! correction, and a buy that is reported after its sell, need no rule of their own: the execution
//! takes its place, and every entry that is other than before is reversed and posted anew.
//!
//! What a trade that has ended holds of an execution never changes in quantity (REQ-ACC-012). The
//! rest of a correction belongs to the trade that continues it, like a late execution of that size.
//!
//! A quantity counts at once, also when its money cannot be booked. Then the execution has no
//! entry, what it opened has no cost, and neither has a sell of that an entry (ADR-0052).

pub(super) mod at_risk;

use super::settlement::{Ending, Outcome, Part, Shares};
use intellect_core::contract::{AllocationId, ExposureKey, Holding, OptionSeries};
use intellect_core::enums::{Book, Side};
use intellect_core::event::{AllocationChanged, Event, LedgerEntryPosted};
use intellect_core::fees::{FeeSchedule, Fill};
use intellect_core::id::{OrderId, TradeId};
use intellect_core::num::{Money, Px, Qty, average_price};
use intellect_core::scope::{AccountRef, ExecKey};
use intellect_core::time::TsNs;
use intellect_core::trading_types::{
    EntryKind, ExecutionReport, ExpiryReport, FeeReport, LedgerAccount, LedgerLine, Lot,
    Management, Posting, ReportedContract, ReportedIds,
};
use std::mem;
use std::num::NonZeroU32;

#[derive(Clone, Debug, Default)]
#[cfg_attr(test, derive(PartialEq))]
pub(super) struct Ledger {
    allocations: Vec<Allocation>,
    /// Executions that no order has taken, so they have moved nothing. A venue can report one
    /// before it has answered with the id of its order; whose the others are, the reconciliation
    /// says.
    unmatched: Vec<Unmatched>,
    /// The last word on the fees of an execution that is not booked, or that has no room for them.
    unmatched_fees: Vec<FeeReport>,
    /// What the broker said about the ends of positions, until it is booked.
    outcomes: Vec<Outcome>,
    /// The shares that expiries have delivered. Each lot of them is an allocation of its own, as
    /// its last record says it, and no order is ever made for one (09 §5a).
    delivered: Vec<AllocationChanged>,
}

#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq))]
struct Unmatched {
    report: ExecutionReport,
    heard: TsNs,
}

/// The share of one trade in one contract.
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub(super) struct Allocation {
    pub(super) id: AllocationId,
    pub(super) book: Book,
    pub(super) management: Management,
    /// The record of the contract that the trade was made under.
    pub(super) series: OptionSeries,
    /// In the order of the venue's time, and of two at the same time in that of the journal.
    executions: Vec<Execution>,
    counts: Counts,
    /// The trade has ended.
    is_over: bool,
    /// The execution whose entry a test has made wrong. No input does that.
    #[cfg(test)]
    pub(super) mistaken: Option<ExecKey>,
}

/// How often something has happened to an allocation, for those who follow it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Counts {
    /// Anything at all.
    pub(super) changes: u64,
    /// A quantity has changed.
    pub(super) moves: u64,
    /// An execution of a sell began to take something away.
    pub(super) sells: u64,
}

/// An execution, or what a trade has of it. The end of a position at its expiry is one (09 §5a).
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq))]
struct Execution {
    source: Source,
    /// The key of the first report. It names the execution in the lots, whatever is corrected.
    first: ExecKey,
    /// The key of what is right now.
    key: ExecKey,
    /// Of its order. A trade that has only what a correction changed can have the other sign.
    is_sell: bool,
    /// Plus is bought, minus is sold.
    qty: i64,
    /// `None` while what the venue names cannot be booked.
    px: Option<Px>,
    /// The last price that could be booked. The target and the stops count with it.
    counted_px: Option<Px>,
    ts: TsNs,
    /// Its entry as the journal has it. What takes it back mirrors these lines, also when a later
    /// build would work out others.
    posted: Option<Vec<LedgerLine>>,
    /// Only one of the trades that share an execution has them.
    fees: Option<Fees>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Order(OrderId),
    Expiry(Ending),
    /// A sale at the broker that no order of the engine has made (13 §1).
    Other,
}

#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq))]
struct Fees {
    report: FeeReport,
    /// The commission and the exchange fees that are in the books, by all entries together.
    posted: (Amount, Amount),
    /// No venue has reported them: they come from the fee table (09 §5).
    are_estimated: bool,
}

/// What an execution does to the ledger.
pub(super) struct Booked {
    /// The trade that it counts for.
    pub(super) trade_id: TradeId,
    /// The `correction_seq` that it replaces.
    pub(super) corrects: Option<NonZeroU32>,
    /// Whether what is held is other than before.
    pub(super) moves: bool,
    /// Of all that its order has filled, the mean of the prices that count (09 §3). `None` when
    /// none does.
    pub(super) avg_px: Option<Px>,
    /// To be recorded after the execution itself, each for its trade.
    pub(super) follows: Vec<(TradeId, Event)>,
}

/// What a report of a fee does to the ledger.
pub(super) struct Charged {
    /// `None` while its execution is not booked.
    pub(super) trade_id: Option<TradeId>,
    pub(super) entry: Option<Event>,
}

/// What an entry does to an account in micro-dollars: plus is a debit, minus a credit.
pub(super) type Amount = i128;

/// The entry of an execution. Each of the four is worked out by itself, so that their sum can show
/// a mistake (REQ-ACC-002).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    cash: Amount,
    /// The shares that an expiry delivered, at the settlement price.
    stock: Amount,
    /// At the cost of the lots.
    position: Amount,
    /// Of the lots that it closes. A gain is a credit.
    result: Amount,
}

/// The lots of an allocation, what closed them, and each execution with its entry. One of zero
/// contracts has none, and neither has one whose money cannot be booked.
pub(super) struct WorkedOut {
    pub(super) lots: Vec<Lot>,
    pub(super) closings: Vec<Closing>,
    entries: Vec<(ExecKey, Option<Entry>)>,
    /// Whether the money of every execution is in the books.
    pub(super) is_booked: bool,
}

/// What one execution closed of one lot, when the price of both is known.
pub(super) struct Closing {
    /// The name of the lot.
    pub(super) opened_by: ExecKey,
    pub(super) closed_by: ExecKey,
    /// Plus of a long lot, minus of a short one.
    pub(super) qty: i64,
    pub(super) px: Px,
    pub(super) ts: TsNs,
    /// The price less the cost, for one share of each contract. A gain is plus.
    pub(super) realized: Amount,
}

impl Ledger {
    pub(super) fn open(&mut self, allocation: Allocation) {
        self.allocations.push(allocation);
    }

    pub(super) fn get(&self, trade_id: TradeId) -> Option<&Allocation> {
        let mut allocations = self.allocations.iter();
        allocations.find(|it| it.id.trade_id == trade_id)
    }

    pub(super) fn get_mut(&mut self, trade_id: TradeId) -> Option<&mut Allocation> {
        let mut allocations = self.allocations.iter_mut();
        allocations.find(|it| it.id.trade_id == trade_id)
    }

    /// The trade has ended, so nothing changes its quantity any more.
    pub(super) fn close(&mut self, trade_id: TradeId) {
        if let Some(allocation) = self.get_mut(trade_id) {
            allocation.is_over = true;
        }
    }

    /// The share of every trade, the oldest first, also of those that have ended.
    pub(super) fn all(&self) -> impl Iterator<Item = &Allocation> {
        self.allocations.iter()
    }

    fn in_exposure(&self, exposure: &ExposureKey) -> impl Iterator<Item = &Allocation> + Clone {
        let allocations = self.allocations.iter();
        allocations.filter(move |it| it.id.exposure == *exposure)
    }

    /// What the trades hold of a contract, or of a stock, together. `None` when no trade that has
    /// not ended was ever in it.
    pub(super) fn held(&self, exposure: &ExposureKey) -> Option<i64> {
        let of_it = self.in_exposure(exposure);
        let is_live = |it: &Allocation| !it.is_over && it.counts.moves > 0;
        let live = of_it.clone().any(is_live);
        let of_stock = |it: &&AllocationChanged| it.allocation.exposure == *exposure;
        let shares = self.delivered.iter().filter(of_stock);
        let shares = shares.map(|it| it.open_qty.get());
        live.then(|| of_it.map(Allocation::held).sum())
            .or_else(|| shares.reduce(i64::saturating_add))
    }

    /// The sales in the contract that can be of a trade and of which nobody knows whose they are,
    /// and how much of each is in no trade. What is held falls by them at once, and what each trade
    /// holds only when it is known which one it was.
    pub(super) fn sales_of_nobody(
        &self,
        exposure: &ExposureKey,
    ) -> impl Iterator<Item = (&ExecutionReport, i64)> {
        let all = self.last_unmatched(&exposure.account);
        let sales = all.filter(|it| sold_in(&it.report).as_ref() == Some(exposure));
        let sales = sales.filter(|it| self.sellers(exposure, it).next().is_some());
        let open = sales.map(|it| (&it.report, self.open_of(&it.report)));
        open.filter(|(_, qty)| *qty > 0)
    }

    /// What the trades say that they hold of a contract. One that has sold more than it held says
    /// nothing while another one holds some: the rest of its sale is of no trade (13 §1).
    pub(super) fn allocated(&self, exposure: &ExposureKey) -> i64 {
        let held = self.held(exposure).unwrap_or(0);
        let live = self.in_exposure(exposure).filter(|it| !it.is_over);
        let positive: i64 = live.map(|it| it.held().max(0)).sum();
        if positive == 0 {
            held
        } else {
            positive.max(held)
        }
    }

    /// The sale of this name when a trade has sold more with it than it held: the trade, and how
    /// much was too many.
    pub(super) fn oversold(&self, key: &ExecKey) -> Option<(ExposureKey, TradeId, i64)> {
        let mut live = self.allocations.iter().filter(|it| !it.is_over);
        live.find_map(|it| {
            let part = it.part(key)?;
            let qty = it.held().max(part.qty);
            let is_it = matches!(part.source, Source::Order(_)) && qty < 0;
            let exposure = || it.id.exposure.clone();
            is_it.then(|| (exposure(), it.id.trade_id, -qty))
        })
    }

    /// The contracts with a sale of nobody, and those in which a trade has sold what another one
    /// holds, each once.
    pub(super) fn sold_by_nobody(&self, account: &AccountRef) -> Vec<ExposureKey> {
        let mut all: Vec<ExposureKey> = Vec::new();
        let short = self.allocations.iter().filter(|it| it.held() < 0);
        for exposure in short.map(|it| &it.id.exposure) {
            let is_oversold = self.allocated(exposure) != self.held(exposure).unwrap_or(0);
            if is_oversold && !all.contains(exposure) {
                all.push(exposure.clone());
            }
        }
        for sale in self.last_unmatched(account) {
            if let Some((exposure, _)) = self.unassigned(&sale.report.key)
                && !all.contains(&exposure)
                && self.sellers(&exposure, sale).next().is_some()
            {
                all.push(exposure);
            }
        }
        all
    }

    /// The trades that this can be a sale of, the oldest first, and what each holds. A trade that
    /// bought nothing until after the sale is none.
    fn sellers(
        &self,
        exposure: &ExposureKey,
        sale: &Unmatched,
    ) -> impl Iterator<Item = (TradeId, i64)> {
        let at = sale.report.venue_ts.unwrap_or(sale.heard);
        let had_some = move |it: &&Allocation| {
            let mut bought = it.executions.iter().filter(|it| it.qty > 0);
            !it.is_over && it.held() > 0 && bought.any(|it| it.ts.0 <= at.0)
        };
        let sellers = self.in_exposure(exposure).filter(had_some);
        sellers.map(|it| (it.id.trade_id, it.held()))
    }

    /// What of an execution that no order has taken is in no trade.
    pub(super) fn open_of(&self, report: &ExecutionReport) -> i64 {
        let parts = self
            .allocations
            .iter()
            .filter_map(|it| it.part(&report.key));
        let taken = parts.filter(|it| it.source == Source::Other);
        let taken: i64 = taken.map(|it| it.qty.abs()).sum();
        (report.qty.get() - taken).max(0)
    }

    /// The sale of this name, when something of it is in no trade: its contract, and how much. One
    /// that contradicts an execution of an order is no sale of somebody else.
    pub(super) fn unassigned(&self, key: &ExecKey) -> Option<(ExposureKey, i64)> {
        if self.order_of(key).is_some() {
            return None;
        }
        let mut all = self.last_unmatched(key.account());
        let report = &all.find(|it| is_same(&it.report.key, key))?.report;
        let open = self.open_of(report);
        sold_in(report).filter(|_| open > 0).zip(Some(open))
    }

    /// A sale in the contract of which arithmetic says whose it is, with that trade and the
    /// quantity: only one can have sold it, or everything is sold (13 §1).
    pub(super) fn whose(&self, exposure: &ExposureKey) -> Option<(ExecKey, TradeId, i64)> {
        let sold: i64 = self.sales_of_nobody(exposure).map(|(_, qty)| qty).sum();
        let is_all = sold >= self.held(exposure).unwrap_or(0);
        let mut sales = self.last_unmatched(&exposure.account);
        sales.find_map(|it| {
            let key = &it.report.key;
            let (_, open) = self.unassigned(key).filter(|(of, _)| of == exposure)?;
            let mut sellers = self.sellers(exposure, it);
            let (trade_id, held) = sellers.next()?;
            let is_its = is_all || sellers.next().is_none();
            is_its.then(|| (key.clone(), trade_id, open.min(held)))
        })
    }

    /// Takes so many of a sale out of what the trade holds: of one that no order has made, or of
    /// one with which another trade has sold too much. The first event says how many. No other
    /// record does, so the others follow from it, each for its trade.
    pub(super) fn assign(
        &mut self,
        key: &ExecKey,
        trade_id: TradeId,
        qty: i64,
    ) -> Vec<(TradeId, Event)> {
        let from = self.oversold(key).map(|(_, from, _)| from);
        let lent = from.and_then(|from| self.get(from)?.part(key)).cloned();
        let last = self
            .last_unmatched(key.account())
            .find(|it| is_same(&it.report.key, key));
        let of_nobody = last.map(|Unmatched { report, heard }| {
            let px = self.bookable_px(&[trade_id], report);
            Execution {
                source: Source::Other,
                first: report.key.clone(),
                key: report.key.clone(),
                is_sell: true,
                qty: 0,
                px,
                counted_px: px,
                ts: report.venue_ts.unwrap_or(*heard),
                posted: None,
                fees: None,
            }
        });
        let of_an_order = lent.clone().map(|part| Execution {
            source: Source::Other,
            posted: None,
            fees: None,
            ..part
        });
        let sale = of_an_order.or(of_nobody);
        let Some((sale, allocation)) = sale.zip(self.get_mut(trade_id)) else {
            return Vec::new();
        };
        let known = allocation.part(key).map_or(0, |it| it.qty);
        let mut follows = allocation.takes(Execution {
            qty: known - qty,
            ..sale
        });
        follows.rotate_right(1);
        let mut follows: Vec<_> = follows.into_iter().map(|it| (trade_id, it)).collect();
        if let Some((from, part)) = from.zip(lent)
            && let Some(allocation) = self.get_mut(from)
        {
            let qty = part.qty + qty;
            let now = allocation.takes(Execution { qty, ..part });
            follows.extend(now.into_iter().map(|it| (from, it)));
        }
        follows
    }

    /// Lets the trades follow a correction of a sale that they have parts of. One that has ended
    /// keeps its part.
    fn correct(&mut self, report: &ExecutionReport) -> Vec<(TradeId, Event)> {
        let part_in = |it: &Allocation| {
            let part = it.part(&report.key);
            part.filter(|it| it.source == Source::Other).cloned()
        };
        let all = self.allocations.iter();
        let all = all.filter_map(|it| Some((it.id.trade_id, it.is_over, part_in(it)?)));
        let (ended, open): (Vec<_>, Vec<_>) = all.partition(|(_, is_over, _)| *is_over);
        let sold = -signed(report).min(0);
        let mut left = sold + ended.iter().map(|(_, _, part)| part.qty).sum::<i64>();
        let mut follows = Vec::new();
        for (trade_id, _, part) in open {
            let px = self.bookable_px(&[trade_id], report);
            let qty = part.qty.max(-left.max(0));
            left += qty;
            if let Some(allocation) = self.get_mut(trade_id) {
                let now = allocation.takes(Execution {
                    key: report.key.clone(),
                    qty,
                    px,
                    counted_px: px.or(part.counted_px),
                    ..part
                });
                follows.extend(now.into_iter().map(|event| (trade_id, event)));
            }
        }
        follows
    }

    /// Whether the trades took it for a sale of somebody else, and all of them can give it back.
    fn is_lent(&self, key: &ExecKey) -> bool {
        let of_it = |it: &Allocation| it.part(key).is_some_and(|it| it.source == Source::Other);
        let mut all = self.allocations.iter().filter(|it| of_it(it)).peekable();
        all.peek().is_some() && all.all(|it| !it.is_over)
    }

    /// Whether an order can still take this execution.
    pub(super) fn can_be_taken(&self, key: &ExecKey) -> bool {
        !self.has(key) || self.is_lent(key) && self.order_of(key).is_none()
    }

    /// Takes what this order has sold back from the trades that it was given to.
    pub(super) fn give_back(&mut self, key: &ExecKey, order_id: OrderId) -> Vec<(TradeId, Event)> {
        let mut follows = Vec::new();
        if !self.is_lent(key) {
            return follows;
        }
        for allocation in &mut self.allocations {
            let part = allocation.part(key).cloned();
            if let Some(part) = part.filter(|it| it.source == Source::Other) {
                let now = allocation.takes(Execution {
                    source: Source::Order(order_id),
                    qty: 0,
                    ..part
                });
                let trade_id = allocation.id.trade_id;
                follows.extend(now.into_iter().map(|event| (trade_id, event)));
            }
        }
        follows
    }

    /// What is held of the contract by the executions alone. No sale of nobody can be of more than
    /// the trades hold.
    pub(super) fn long(&self, exposure: &ExposureKey) -> i64 {
        let sales: i64 = self.sales_of_nobody(exposure).map(|(_, qty)| qty).sum();
        let held = self.held(exposure).unwrap_or(0);
        held - sales.min(held.max(0))
    }

    /// The trades that hold something of a contract, and how much.
    pub(super) fn holders(&self, exposure: &ExposureKey) -> Vec<(TradeId, i64)> {
        let holders = self.in_exposure(exposure).filter(|it| !it.is_over);
        let holders = holders.map(|it| (it.id.trade_id, it.held()));
        holders.filter(|(_, qty)| *qty != 0).collect()
    }

    /// The record of a contract that some trade was made in.
    pub(super) fn series_in(&self, exposure: &ExposureKey) -> Option<&OptionSeries> {
        self.in_exposure(exposure).next().map(|it| &it.series)
    }

    fn of_chain(&self, chain: &[TradeId]) -> impl Iterator<Item = &Allocation> {
        let is_in = |it: &&Allocation| chain.contains(&it.id.trade_id);
        self.allocations.iter().filter(is_in)
    }

    /// The price of an execution when it can be booked: the one place that decides it (09 §3). One
    /// below zero is no price, and an amount that does not fit the journal is never cut (10 §3).
    fn bookable_px(&self, chain: &[TradeId], report: &ExecutionReport) -> Option<Px> {
        let mut allocations = self.of_chain(chain);
        let has_room = |it: &Allocation| {
            let replaced = it.part(&report.key).map_or(0, |part| it.moved_by(part));
            it.has_room(it.moves(report.qty.get(), report.px, None), replaced)
        };
        let is_bookable = report.px.micros() >= 0 && allocations.all(has_room);
        is_bookable.then_some(report.px)
    }

    /// Whether the execution has contracts that no trade of the chain can take, because all of them
    /// have ended.
    pub(super) fn needs_another(&self, chain: &[TradeId], report: &ExecutionReport) -> bool {
        signed(report) != self.taken(chain, &report.key)
            && self.of_chain(chain).all(|it| it.is_over)
    }

    /// What the trades of a chain have of an execution together.
    fn taken(&self, chain: &[TradeId], key: &ExecKey) -> i64 {
        let parts = self.of_chain(chain).filter_map(|it| it.part(key));
        parts.map(|part| part.qty).sum()
    }

    /// Whether an execution in this contract counts whose money cannot be booked (09 §3).
    pub(super) fn lacks_money(&self, exposure: &ExposureKey) -> bool {
        let executions = self.in_exposure(exposure).flat_map(|it| &it.executions);
        executions
            .into_iter()
            .any(|it| it.qty != 0 && it.px.is_none())
    }

    /// The time of the last execution that is booked.
    pub(super) fn last_execution(&self) -> Option<TsNs> {
        let last = self
            .allocations
            .iter()
            .filter_map(|it| it.executions.last());
        last.map(|it| it.ts).max_by_key(|it| it.0)
    }

    /// Takes an execution of an order for the trades that share it: the trade of the order and
    /// those that continue it, the newest last.
    pub(super) fn book(
        &mut self,
        chain: &[TradeId],
        order_id: OrderId,
        report: &ExecutionReport,
        now: TsNs,
    ) -> Option<Booked> {
        let newest = *chain.last()?;
        let px = self.bookable_px(chain, report);
        let parts = || self.of_chain(chain).filter_map(|it| it.part(&report.key));
        let earlier = parts().map(|part| part.key.correction_seq());
        // One that was given back has the same number.
        let corrects = earlier
            .filter(|seq| *seq < report.key.correction_seq())
            .max();
        // What it corrects can still wait for an order, and has the time of the execution.
        let waiting = self.unmatched.iter();
        let own = waiting.filter(|it| is_at_least(&report.key, &it.report.key));
        let in_order = |it: &&Unmatched| it.report.key.correction_seq();
        let first = own.clone().min_by_key(in_order);
        let (first, heard) = first.map_or((report, now), |it| (&it.report, it.heard));
        // Its price counts while no later one can be booked. That of another contract never does.
        let holding = &self.get(newest)?.id.exposure.holding;
        let is_alike = |it: &ExecutionReport| {
            it.side == report.side && it.contract.holding.as_ref().is_none_or(|it| it == holding)
        };
        let priced = own.filter(|it| is_alike(&it.report));
        let priced = priced.filter(|it| self.bookable_px(chain, &it.report).is_some());
        let waited_px = priced.max_by_key(in_order).map(|it| it.report.px);
        let taken = Execution {
            source: Source::Order(order_id),
            first: report.key.clone(),
            key: report.key.clone(),
            is_sell: report.side == Side::Sell,
            qty: signed(report),
            px,
            counted_px: px.or(waited_px),
            ts: first.venue_ts.unwrap_or(heard),
            posted: None,
            fees: None,
        };
        // The rest of a correction has its place where the execution has it.
        let taken = parts().next().map_or(taken.clone(), |known| Execution {
            first: known.first.clone(),
            counted_px: taken.counted_px.or(known.counted_px),
            ts: known.ts,
            ..taken
        });
        let mut booked = Booked {
            trade_id: newest,
            corrects,
            moves: false,
            avg_px: None,
            follows: Vec::new(),
        };
        for (trade_id, qty) in self.shares(chain, newest, &taken) {
            let Some(allocation) = self.get_mut(trade_id) else {
                continue;
            };
            let before = allocation.work_out();
            let known = allocation.counts.moves;
            allocation.put(Execution {
                qty,
                ..taken.clone()
            });
            booked.trade_id = trade_id;
            booked.moves |= allocation.counts.moves > known;
            let follows = allocation.changed(before, &report.key);
            booked
                .follows
                .extend(follows.into_iter().map(|event| (trade_id, event)));
        }
        self.unmatched
            .retain(|it| !is_at_least(&report.key, &it.report.key));
        booked.follows.extend(self.charge_what_waited());
        booked.avg_px = self.average_price_of(chain, order_id);
        Some(booked)
    }

    /// The price at which an order has filled, over the trades that share what it filled.
    fn average_price_of(&self, chain: &[TradeId], order_id: OrderId) -> Option<Px> {
        let executions = self.of_chain(chain).flat_map(|it| &it.executions);
        let own = executions.filter(|it| it.source == Source::Order(order_id));
        average_price(own.filter_map(|it| Some((it.qty, it.counted_px?))))
    }

    /// Books the fees that were reported before their execution was booked.
    pub(super) fn charge_what_waited(&mut self) -> Vec<(TradeId, Event)> {
        let mut follows = Vec::new();
        for fees in mem::take(&mut self.unmatched_fees) {
            // One that still waits has no trade.
            if let Some(Charged {
                trade_id: Some(trade_id),
                entry,
            }) = self.charge(fees)
            {
                follows.extend(entry.map(|entry| (trade_id, entry)));
            }
        }
        follows
    }

    /// Keeps what the broker says about the end of a position, in the place of what it corrects.
    pub(super) fn keep_outcome(&mut self, outcome: Outcome) {
        let key = &outcome.report.key;
        self.outcomes.retain(|it| !is_same(&it.report.key, key));
        self.outcomes.push(outcome);
    }

    /// Whether this report of an end, or a later correction of it, is known.
    pub(super) fn has_outcome(&self, key: &ExecKey) -> bool {
        let mut waiting = self.outcomes.iter();
        self.has(key) || waiting.any(|it| is_at_least(&it.report.key, key))
    }

    /// The `correction_seq` of what is known about the end that this key names.
    pub(super) fn corrects(&self, key: &ExecKey) -> Option<NonZeroU32> {
        let booked = self.allocations.iter().filter_map(|it| it.part(key));
        let waiting = self.outcomes.iter().map(|it| &it.report.key);
        let known = booked.map(|it| &it.key).chain(waiting);
        let of_it = known.filter(|it| is_same(it, key));
        of_it.map(ExecKey::correction_seq).max()
    }

    /// The outcomes that are not booked, in the order in which they were heard.
    pub(super) fn outcomes(&self) -> &[Outcome] {
        &self.outcomes
    }

    /// What the trades have of an outcome that is booked, plus of a long position.
    pub(super) fn ended_by(&self, key: &ExecKey) -> Vec<(TradeId, i64)> {
        let parts = self.allocations.iter();
        let parts = parts.filter_map(|it| Some((it.id.trade_id, -it.part(key)?.qty)));
        parts.filter(|(_, qty)| *qty != 0).collect()
    }

    /// What no trade has of an outcome. The parts of an earlier report of it take nothing away: this
    /// one stands in its place.
    pub(super) fn left_of(&self, end: &ExpiryReport) -> i64 {
        let parts = self.allocations.iter().filter_map(|it| it.part(&end.key));
        let own = parts.filter(|part| part.key == end.key);
        end.qty.get() + own.map(|part| part.qty).sum::<i64>()
    }

    /// Whether every amount of these ends fits the journal.
    pub(super) fn can_end(&self, parts: &[Part]) -> bool {
        parts.iter().all(|part| {
            let of_trade = || parts.iter().filter(|it| it.trade_id == part.trade_id);
            self.get(part.trade_id).is_some_and(|it| {
                let moves =
                    of_trade().map(|of| it.moves(of.qty, of.ending.value, of.ending.shares));
                let known = of_trade().filter_map(|of| it.part(&of.outcome.report.key));
                let replaced = known.map(|known| it.moved_by(known));
                it.has_room(
                    moves.fold(0, u128::saturating_add),
                    replaced.fold(0, u128::saturating_add),
                )
            })
        })
    }

    /// Closes a part of a trade at its expiry, and gives what is to be recorded for it.
    pub(super) fn end(&mut self, part: &Part) -> Vec<Event> {
        let key = &part.outcome.report.key;
        let Some(allocation) = self.get_mut(part.trade_id) else {
            return Vec::new();
        };
        let before = allocation.work_out();
        // It can have a part of it already, when the owner has divided the outcome.
        let known = allocation.part(key).filter(|known| known.key == *key);
        let known = known.map_or(0, |known| known.qty);
        allocation.put(Execution {
            source: Source::Expiry(part.ending),
            first: key.clone(),
            key: key.clone(),
            is_sell: false,
            qty: known - part.qty,
            px: Some(part.ending.value),
            counted_px: Some(part.ending.value),
            ts: part.outcome.ts,
            posted: None,
            fees: None,
        });
        let follows = allocation.changed(before, key);
        if self.left_of(&part.outcome.report) == 0 {
            self.outcomes.retain(|it| it.report.key != *key);
        }
        follows
    }

    /// The lot of shares that an outcome brings, and the trade that has it when only its price is
    /// new. `None` when it brings none, or none that is not in the books as it is.
    pub(super) fn delivery(&self, part: &Part) -> Option<(Option<TradeId>, Lot)> {
        let Outcome { report, ts, .. } = &part.outcome;
        let shares = part.ending.shares?;
        let multiplier = self.get(part.trade_id)?.series.multiplier.get();
        let known = self.shares_by(&report.key);
        // The holder of a call takes the shares, and that of a put gives them.
        let each = multiplier.saturating_mul(shares.strike.micros().signum());
        let qty = Qty::new(report.qty.get().saturating_mul(each));
        let lot = Lot {
            opened_by: known.map_or(&report.key, |(_, lot)| &lot.opened_by).clone(),
            qty_open: qty,
            qty_remaining: qty,
            cost: Some(part.ending.underlying?.price),
            opened_ts: known.map_or(*ts, |(_, lot)| lot.opened_ts),
        };
        let is_new = known.is_none_or(|(_, known)| *known != lot);
        is_new.then(|| (known.map(|(it, _)| it.allocation.trade_id), lot))
    }

    /// The shares in the books that this outcome brought, by whichever of its reports.
    pub(super) fn shares_by(&self, outcome: &ExecKey) -> Option<(&AllocationChanged, &Lot)> {
        let of_it = |it: &&Lot| is_same(&it.opened_by, outcome);
        let mut delivered = self.delivered.iter();
        delivered.find_map(|it| Some((it, it.lots.iter().find(of_it)?)))
    }

    /// Keeps what the record of a stock position says, in the place of an earlier one.
    pub(super) fn keep_delivered(&mut self, position: AllocationChanged) {
        self.delivered
            .retain(|it| it.allocation != position.allocation);
        self.delivered.push(position);
    }

    /// Which trades take what of an execution: each whose part is other than before.
    fn shares(
        &self,
        chain: &[TradeId],
        newest: TradeId,
        execution: &Execution,
    ) -> Vec<(TradeId, i64)> {
        let mut left = execution.qty;
        let mut shares = Vec::new();
        let mut last = (newest, 0);
        for allocation in self.of_chain(chain) {
            let trade_id = allocation.id.trade_id;
            let known = allocation.part(&execution.key);
            let held = known.map_or(0, |part| part.qty);
            let qty = if allocation.is_over { held } else { left };
            left -= qty;
            if known.is_some() {
                last = (trade_id, qty);
            }
            if qty != held || known.is_some_and(|part| part.px != execution.px) {
                shares.push((trade_id, qty));
            }
        }
        if shares.is_empty() {
            // Nobody has other numbers, but the key is new, and it is known from here on.
            shares.push(last);
        }
        shares
    }

    /// Whether this report, or a later correction of it, is booked.
    pub(super) fn has(&self, key: &ExecKey) -> bool {
        let mut executions = self.allocations.iter().flat_map(|it| &it.executions);
        executions.any(|it| is_at_least(&it.key, key))
    }

    /// The order that an execution was booked for, in whatever correction.
    pub(super) fn order_of(&self, key: &ExecKey) -> Option<OrderId> {
        let mut parts = self.allocations.iter().filter_map(|it| it.part(key));
        parts.find_map(|part| match part.source {
            Source::Order(order_id) => Some(order_id),
            Source::Expiry(_) | Source::Other => None,
        })
    }

    /// Keeps an execution that no order takes. Gives what follows for the trades that have parts of
    /// it, and `None` when it is known.
    pub(super) fn keep_unmatched(
        &mut self,
        report: &ExecutionReport,
        heard: TsNs,
    ) -> Option<Vec<(TradeId, Event)>> {
        if self.has(&report.key) || self.unmatched().any(|it| it.key == report.key) {
            return None;
        }
        let kept = report.clone();
        self.unmatched.push(Unmatched {
            report: kept,
            heard,
        });
        Some(self.correct(report))
    }

    /// The executions that nobody has taken, as they were heard.
    pub(super) fn unmatched(&self) -> impl Iterator<Item = &ExecutionReport> {
        self.unmatched.iter().map(|it| &it.report)
    }

    /// Whether the broker says of an end that there was none, and takes nothing back with it.
    pub(super) fn is_nothing(&self, end: &ExpiryReport) -> bool {
        end.qty.get() == 0 && self.ended_by(&end.key).is_empty()
    }

    /// Whether nobody has taken an execution in this contract, or an end of a position in it.
    pub(super) fn has_unmatched_in(&self, exposure: &ExposureKey) -> bool {
        let mut all = self.unmatched_holdings(&exposure.account);
        all.any(|holding| holding == Some(&exposure.holding))
    }

    /// Whether there is one that can be in this contract: where the mapping does not know the
    /// contract, it can be any.
    pub(super) fn may_have_unmatched_in(&self, exposure: &ExposureKey) -> bool {
        let mut all = self.unmatched_holdings(&exposure.account);
        all.any(|holding| holding.is_none_or(|holding| *holding == exposure.holding))
    }

    /// What the executions and the ends of positions are in that nobody has taken.
    fn unmatched_holdings(&self, account: &AccountRef) -> impl Iterator<Item = Option<&Holding>> {
        let all = self.unmatched_contracts(account);
        all.map(|contract| contract.holding.as_ref())
    }

    /// The same as the venue names them.
    pub(super) fn unmatched_contracts(
        &self,
        account: &AccountRef,
    ) -> impl Iterator<Item = &ReportedContract> {
        let executions = self.open_unmatched(account).map(|it| &it.contract);
        let outcomes = self.outcomes.iter().map(|it| &it.report);
        let outcomes = outcomes.filter(|it| !self.is_nothing(it));
        let outcomes = outcomes.filter(move |it| it.key.account() == account);
        executions.chain(outcomes.map(|it| &it.contract))
    }

    /// The ids of the executions that nobody has taken in a contract that the mapping does not
    /// know. Nothing else says whose they are.
    pub(super) fn ids_in_unknown_contracts(
        &self,
        account: &AccountRef,
    ) -> impl Iterator<Item = &ReportedIds> {
        let all = self.open_unmatched(account);
        let unknown = all.filter(|it| it.contract.holding.is_none());
        unknown.map(|it| &it.ids)
    }

    /// The executions that no order has taken and that are not in the trades as a whole.
    pub(super) fn open_unmatched(
        &self,
        account: &AccountRef,
    ) -> impl Iterator<Item = &ExecutionReport> {
        let all = self.of_no_order(account);
        all.filter(|it| self.open_of(it) > 0)
    }

    /// The executions that no order has taken, also those that a trade has.
    pub(super) fn of_no_order(
        &self,
        account: &AccountRef,
    ) -> impl Iterator<Item = &ExecutionReport> {
        self.last_unmatched(account).map(|it| &it.report)
    }

    /// Only the last word on each execution counts, and one that was a mistake is nothing.
    fn last_unmatched(&self, account: &AccountRef) -> impl Iterator<Item = &Unmatched> {
        let is_last = |it: &&Unmatched| {
            let key = &it.report.key;
            let mut all = self.unmatched();
            !all.any(|other| other.key != *key && is_at_least(&other.key, key))
        };
        let executions = self.unmatched.iter().filter(is_last);
        executions.filter(move |it| it.report.qty.get() != 0 && it.report.key.account() == account)
    }

    /// Takes the fees that the venue reports for an execution. `None` when that is what it said
    /// last, or older than that.
    pub(super) fn charge(&mut self, report: FeeReport) -> Option<Charged> {
        let mut waiting = self.unmatched_fees.iter();
        let waits = waiting.position(|it| is_same(&it.key, &report.key));
        let payer = self.payer(&report.key);
        let last = match waits {
            Some(at) => self.unmatched_fees.get(at),
            None => payer.and_then(|it| it.reported_fees(&report.key)),
        };
        let payer = payer.map(|it| it.id.trade_id);
        let is_older = |last: &FeeReport| last.key.correction_seq() > report.key.correction_seq();
        if last.is_some_and(|last| *last == report || is_older(last)) {
            return None;
        }
        if let Some(at) = waits {
            self.unmatched_fees.remove(at);
        }
        if let Some(allocation) = payer.and_then(|trade_id| self.get_mut(trade_id))
            && allocation.can_charge(&report)
        {
            return Some(Charged {
                trade_id: payer,
                entry: allocation.charge(report, false),
            });
        }
        self.unmatched_fees.push(report);
        Some(Charged {
            trade_id: None,
            entry: None,
        })
    }

    /// The trade that the fees of an execution belong to: the one that has them, or else the first
    /// one that has contracts of it. The venue can have taken it back until a trade ended.
    pub(super) fn payer(&self, key: &ExecKey) -> Option<&Allocation> {
        let parts = self.allocations.iter();
        let parts = parts.filter_map(|it| Some((it, it.part(key)?)));
        let payer = parts.min_by_key(|(_, part)| (part.fees.is_none(), part.qty == 0));
        payer.map(|(allocation, _)| allocation)
    }

    fn has_fees(&self, key: &ExecKey) -> bool {
        let mut parts = self.allocations.iter().filter_map(|it| it.part(key));
        parts.any(|part| part.fees.is_some())
    }

    /// Whether the fees of every execution of the trade are known, reported or estimated.
    pub(super) fn is_charged(&self, allocation: &Allocation) -> bool {
        let is_charged = |it: &Execution| it.qty == 0 || self.has_fees(&it.key);
        allocation.executions.iter().all(is_charged)
    }

    /// Books an estimate for each execution of the newest trade that no report has named the fees
    /// of (09 §5). `None` when one of them cannot be worked out: then all stay unknown, and none is
    /// zero.
    pub(super) fn estimate(
        &mut self,
        chain: &[TradeId],
        schedule: &FeeSchedule,
    ) -> Option<Vec<Event>> {
        let of_chain: Vec<_> = self.of_chain(chain).collect();
        let estimates = estimates(
            &of_chain,
            *chain.last()?,
            &|key| self.has_fees(key),
            schedule,
        )?;
        let allocation = self.get_mut(*chain.last()?)?;
        let all = estimates.iter().map(|it| volume(parts(it)));
        if !allocation.has_room(all.fold(0, u128::saturating_add), 0) {
            return None;
        }
        let booked = estimates.into_iter();
        let booked = booked.filter_map(|report| allocation.charge(report, true));
        Some(booked.collect())
    }

    /// Books the estimate that this entry tells of, after a restart: the fee table of then is not
    /// known any more.
    pub(super) fn estimated(&mut self, entry: &LedgerEntryPosted) -> Option<Event> {
        let EntryKind::FeeEstimate(key) = &entry.kind else {
            return None;
        };
        let allocation = self.get_mut(entry.trade_id?)?;
        let (commission, exchange) = fees_in(entry);
        let report = FeeReport {
            key: key.clone(),
            commission: allocation.money(commission),
            exchange: Some(allocation.money(exchange)),
        };
        allocation.charge(report, true)
    }

    /// Goes on with the lines that the journal has for an entry, where others were worked out after
    /// a restart. What is posted later starts from them. No quantity comes from here.
    pub(super) fn stand(
        &mut self,
        recorded: Option<&LedgerEntryPosted>,
        worked_out: Option<&LedgerEntryPosted>,
    ) {
        let entry = recorded.or(worked_out);
        let part = entry.and_then(|entry| {
            let key = key_of(&entry.kind)?;
            Some((&entry.kind, self.get_mut(entry.trade_id?)?.part_mut(key)?))
        });
        match part {
            Some((EntryKind::Fill(_) | EntryKind::Settlement { .. }, execution)) => {
                execution.posted = recorded.map(|entry| entry.lines.clone());
            }
            Some((EntryKind::Reversal(_), _)) | None => {}
            Some((_, execution)) => {
                if let Some(fees) = &mut execution.fees {
                    let [is, was] = [recorded, worked_out].map(|it| it.map_or((0, 0), fees_in));
                    fees.posted.0 += is.0 - was.0;
                    fees.posted.1 += is.1 - was.1;
                }
            }
        }
    }
}

impl Allocation {
    pub(super) fn new(
        id: AllocationId,
        book: Book,
        management: Management,
        series: OptionSeries,
    ) -> Self {
        Self {
            id,
            book,
            management,
            series,
            executions: Vec::new(),
            counts: Counts::default(),
            is_over: false,
            #[cfg(test)]
            mistaken: None,
        }
    }

    pub(super) const fn counts(&self) -> Counts {
        self.counts
    }

    /// Plus is long, minus is short.
    pub(super) fn held(&self) -> i64 {
        self.executions.iter().map(|it| it.qty).sum()
    }

    /// The same at an earlier time.
    pub(super) fn held_at(&self, at: TsNs) -> i64 {
        let earlier = self.executions.iter().filter(|it| it.ts.0 <= at.0);
        earlier.map(|it| it.qty).sum()
    }

    /// Whether all that was bought is sold again, or the venue has taken every execution back.
    pub(super) fn is_closed(&self) -> bool {
        self.held() == 0 && !self.executions.is_empty()
    }

    /// Whether its trade has ended.
    pub(super) const fn is_over(&self) -> bool {
        self.is_over
    }

    /// The mean price of all that was bought, also of what is sold again (13 §2). An execution
    /// without a price that counts is left out, and without any there is none.
    pub(super) fn entry_vwap(&self) -> Option<Px> {
        let bought = self.executions.iter().filter(|it| it.qty > 0);
        average_price(bought.filter_map(|it| Some((it.qty, it.counted_px?))))
    }

    /// All fees that are known, and the part of them that is estimated.
    pub(super) fn fees(&self) -> (Amount, Amount) {
        let known = self.executions.iter().filter_map(|it| it.fees.as_ref());
        known.fold((0, 0), |(all, estimated), fees| {
            let fee = fees.posted.0 + fees.posted.1;
            let estimate = if fees.are_estimated { fee } else { 0 };
            (all + fee, estimated + estimate)
        })
    }

    /// What was bought (plus) and sold (minus) at a price that can be booked, in its order.
    pub(super) fn fills(&self) -> impl Iterator<Item = (i64, Px, TsNs)> {
        let fills = self.executions.iter().filter(|it| it.qty != 0);
        fills.filter_map(|it| Some((it.qty, it.px?, it.ts)))
    }

    /// The time of the first execution and of the last one, whatever the venue has taken back.
    pub(super) fn span(&self) -> Option<(TsNs, TsNs)> {
        let (first, last) = (self.executions.first()?, self.executions.last()?);
        Some((first.ts, last.ts))
    }

    /// What the trade has of an execution, whatever its correction is.
    fn part(&self, key: &ExecKey) -> Option<&Execution> {
        self.executions.iter().find(|it| is_same(&it.key, key))
    }

    fn part_mut(&mut self, key: &ExecKey) -> Option<&mut Execution> {
        self.executions.iter_mut().find(|it| is_same(&it.key, key))
    }

    /// The money that an execution moves, or an end at the expiry, without its sign. Shares cost
    /// more than the option that delivers them.
    fn moves(&self, qty: i64, px: Px, shares: Option<Shares>) -> u128 {
        let shares = shares.map_or([Px::from_micros(0); 2], |it| [it.strike, it.price]);
        let moved = [px].into_iter().chain(shares);
        let moved = moved.map(|px| self.at_multiplier(times(qty, px)).unsigned_abs());
        moved.fold(0, u128::saturating_add)
    }

    /// The amount for a number of shares. A contract that would have too many of them has no room.
    pub(super) fn at_multiplier(&self, per_share: Amount) -> Amount {
        per_share.saturating_mul(self.series.multiplier.get().into())
    }

    /// The money that an execution has moved, without its fees.
    fn moved_by(&self, execution: &Execution) -> u128 {
        let moved = execution.px;
        moved.map_or(0, |px| self.moves(execution.qty, px, execution.shares()))
    }

    /// Whether every amount that can follow with so much more fits the 64 bits of the journal: none
    /// is larger than all that the executions move together. What it replaces is out of the books
    /// by then.
    fn has_room(&self, more: u128, replaced: u128) -> bool {
        let moved = self.executions.iter().map(|it| {
            let fees = it.fees.as_ref().map_or(0, |fees| volume(fees.posted));
            self.moved_by(it).saturating_add(fees)
        });
        let moved = moved.fold(more, u128::saturating_add);
        fits(moved.saturating_sub(replaced))
    }

    /// Puts the execution into its place, or into that of the one that it corrects.
    fn put(&mut self, execution: Execution) {
        let known = self.part(&execution.key).map_or(0, |it| it.qty);
        let begins = execution.is_sell && known >= 0 && execution.qty < 0;
        self.counts.changes += 1;
        self.counts.moves += u64::from(known != execution.qty);
        self.counts.sells += u64::from(begins);
        if let Some(known) = self.part_mut(&execution.key) {
            known.source = execution.source;
            known.key = execution.key;
            known.qty = execution.qty;
            known.px = execution.px;
            known.counted_px = execution.counted_px;
            return;
        }
        let at = self
            .executions
            .partition_point(|it| it.ts.0 <= execution.ts.0);
        self.executions.insert(at, execution);
    }

    /// The same, and what follows from it.
    fn takes(&mut self, execution: Execution) -> Vec<Event> {
        let before = self.work_out();
        let key = execution.key.clone();
        self.put(execution);
        self.changed(before, &key)
    }

    /// The one place that matches lots.
    pub(super) fn work_out(&self) -> WorkedOut {
        let mut out = WorkedOut {
            lots: Vec::new(),
            closings: Vec::new(),
            entries: Vec::new(),
            is_booked: true,
        };
        for execution in &self.executions {
            let known = out.closings.len();
            let (left, closed_at_cost) = execution.match_up(&mut out.lots, &mut out.closings);
            let closings = out.closings.iter().skip(known);
            let realized = closings.map(|it| it.realized).sum();
            let at_cost = closed_at_cost.zip(execution.px);
            let at_cost = at_cost.map(|(closed, px)| closed + times(left, px));
            let entry = at_cost.filter(|_| execution.qty != 0);
            let entry = entry.and_then(|at_cost| self.entry(execution, at_cost, realized));
            // One that does not balance is never written, so nothing of it is in the books.
            let is_written = entry.is_some_and(Entry::is_balanced);
            out.is_booked &= is_written || execution.qty == 0;
            if left != 0 {
                out.lots.push(Lot {
                    opened_by: execution.first.clone(),
                    qty_open: Qty::new(left),
                    qty_remaining: Qty::new(left),
                    cost: execution.px.filter(|_| is_written),
                    opened_ts: execution.ts,
                });
            }
            out.entries.push((execution.key.clone(), entry));
        }
        out
    }

    /// The entry of an execution that adds so much to the position, and realizes so much, for one
    /// share of each contract.
    fn entry(&self, execution: &Execution, at_cost: Amount, realized: Amount) -> Option<Entry> {
        let of = |px| self.at_multiplier(times(execution.qty, px));
        // Shares are paid at the strike and stand in the books at the settlement price.
        let (cash, stock) = match execution.shares() {
            Some(shares) => (of(shares.strike), -of(shares.price)),
            None => (-of(execution.px?), 0),
        };
        #[cfg(test)]
        let cash = cash + Amount::from(self.mistaken.as_ref() == Some(&execution.key));
        Some(Entry {
            cash,
            stock,
            position: self.at_multiplier(at_cost),
            result: -self.at_multiplier(realized),
        })
    }

    /// The entries and the lots that are other than before the execution `cause`.
    fn changed(&mut self, before: WorkedOut, cause: &ExecKey) -> Vec<Event> {
        let now = self.work_out();
        let mut follows = Vec::new();
        for (key, entry) in &now.entries {
            let known = before.entries.iter().find(|(was, _)| is_same(was, key));
            if known.is_some_and(|known| known.0 == *key && known.1 == *entry) {
                continue;
            }
            let lines = entry.map(|entry| self.lines(entry));
            // One that does not balance is handed over to be refused, and is in no book.
            let posted = lines.clone();
            let posted = posted.filter(|_| entry.is_some_and(Entry::is_balanced));
            let Some(execution) = self.part_mut(key) else {
                continue;
            };
            let kind = execution.kind();
            let was_posted = mem::replace(&mut execution.posted, posted);
            if let (Some((was, _)), Some(lines)) = (known, was_posted) {
                let lines = lines.into_iter().map(|line| self.mirrored(line));
                let kind = EntryKind::Reversal(was.clone());
                follows.push(self.post(kind, lines.collect()));
            }
            follows.extend(lines.map(|lines| self.post(kind, lines)));
        }
        let is_new = |lot: &&Lot| !before.lots.contains(lot);
        let mut lots: Vec<Lot> = now.lots.iter().filter(is_new).cloned().collect();
        // One that the corrected order of events never opened.
        let is_gone = |lot: &Lot| now.lots.iter().all(|it| it.opened_by != lot.opened_by);
        let gone = before.lots.into_iter().filter(is_gone);
        lots.extend(gone.map(|lot| Lot {
            qty_open: Qty::new(0),
            qty_remaining: Qty::new(0),
            ..lot
        }));
        follows.push(Event::AllocationChanged(AllocationChanged {
            allocation: self.id.clone(),
            management: self.management,
            open_qty: Qty::new(self.held()),
            avg_cost: self.cost_of(&now.lots),
            lots,
            execution: Some(cause.clone()),
        }));
        follows
    }

    /// The mean price of what is open (09 §3).
    pub(super) fn avg_cost(&self) -> Option<Px> {
        self.cost_of(&self.work_out().lots)
    }

    fn cost_of(&self, lots: &[Lot]) -> Option<Px> {
        // An earlier price of what cannot be booked counts too.
        average_price(lots.iter().filter_map(|lot| {
            let px = self.part(&lot.opened_by)?.counted_px?;
            Some((lot.qty_remaining.get(), px))
        }))
    }

    /// Somebody else manages the position from now on. No execution did it, and no lot changed.
    pub(super) fn is_managed_by(&mut self, management: Management) -> AllocationChanged {
        self.management = management;
        AllocationChanged {
            allocation: self.id.clone(),
            management,
            open_qty: Qty::new(self.held()),
            avg_cost: self.avg_cost(),
            lots: Vec::new(),
            execution: None,
        }
    }

    fn lines(&self, entry: Entry) -> Vec<LedgerLine> {
        let position = LedgerAccount::Position(self.id.exposure.holding.clone());
        let stock = Holding::DeliveredStock(self.series.underlying);
        let mut lines = vec![
            self.line(LedgerAccount::Cash, entry.cash),
            self.line(position, entry.position),
        ];
        let others = [
            (LedgerAccount::Position(stock), entry.stock),
            (LedgerAccount::RealizedPnl, entry.result),
        ];
        let others = others.into_iter().filter(|(_, amount)| *amount != 0);
        lines.extend(others.map(|(account, amount)| self.line(account, amount)));
        lines
    }

    fn mirrored(&self, line: LedgerLine) -> LedgerLine {
        let amount = -signed_amount(&line);
        self.line(line.account, amount)
    }

    fn line(&self, account: LedgerAccount, amount: Amount) -> LedgerLine {
        let amount = if amount < 0 {
            Posting::Credit(self.money(-amount))
        } else {
            Posting::Debit(self.money(amount))
        };
        LedgerLine { account, amount }
    }

    pub(super) const fn money(&self, amount: Amount) -> Money {
        Money::from_micros(amount, self.series.currency)
    }

    fn post(&self, kind: EntryKind, lines: Vec<LedgerLine>) -> Event {
        Event::LedgerEntryPosted(LedgerEntryPosted {
            account: self.id.exposure.account.clone(),
            book: self.book,
            trade_id: Some(self.id.trade_id),
            kind,
            lines,
        })
    }

    /// What the venue said last about the fees of an execution. An estimate is no word of it: a
    /// report that says the same is news.
    fn reported_fees(&self, key: &ExecKey) -> Option<&FeeReport> {
        let known = self.part(key)?.fees.as_ref();
        known
            .filter(|fees| !fees.are_estimated)
            .map(|fees| &fees.report)
    }

    /// Whether these fees fit the journal, and the difference to those that they replace, which is
    /// what is posted.
    fn can_charge(&self, report: &FeeReport) -> bool {
        let known = self.part(&report.key).and_then(|it| it.fees.as_ref());
        let was = known.map_or((0, 0), |fees| fees.posted);
        let now = parts(report);
        self.has_room(volume(now), volume(was)) && fits(volume((now.0 - was.0, now.1 - was.1)))
    }

    /// Books the fees of an execution, or the difference to those that it had. A fee is never
    /// netted into a fill.
    fn charge(&mut self, report: FeeReport, are_estimated: bool) -> Option<Event> {
        let execution = self.part_mut(&report.key)?;
        let (commission, exchange) = parts(&report);
        let fees = Fees {
            report: report.clone(),
            posted: (commission, exchange),
            are_estimated,
        };
        let known = execution.fees.replace(fees);
        self.counts.changes += 1;
        let kind = match &known {
            _ if are_estimated => EntryKind::FeeEstimate(report.key),
            None => EntryKind::Fee(report.key),
            Some(_) => EntryKind::FeeCorrection(report.key),
        };
        let was = known.map_or((0, 0), |known| known.posted);
        let (commission, exchange) = (commission - was.0, exchange - was.1);
        let lines = [
            (LedgerAccount::Commission, commission),
            (LedgerAccount::ExchangeFees, exchange),
            (LedgerAccount::Cash, -(commission + exchange)),
        ];
        // An estimate of nothing is said too: no other record tells that it was made.
        let is_free = are_estimated && commission == 0 && exchange == 0;
        let is_said = |(_, amount): &(_, Amount)| *amount != 0 || is_free;
        let lines: Vec<_> = lines
            .into_iter()
            .filter(is_said)
            .map(|(account, amount)| self.line(account, amount))
            .collect();
        (!lines.is_empty()).then(|| self.post(kind, lines))
    }
}

impl Execution {
    /// What an expiry delivered.
    fn shares(&self) -> Option<Shares> {
        match self.source {
            Source::Order(_) | Source::Other => None,
            Source::Expiry(ending) => ending.shares,
        }
    }

    /// The kind of its entry.
    fn kind(&self) -> EntryKind {
        let key = self.key.clone();
        match self.source {
            Source::Order(_) | Source::Other => EntryKind::Fill(key),
            Source::Expiry(Ending { underlying, .. }) => EntryKind::Settlement { key, underlying },
        }
    }

    /// Closes lots of the other side, the oldest first (09 §3). Gives the quantity that is left,
    /// which opens a lot, and what the closed ones add to the position, at cost and for one share
    /// of each contract. `None` when one of them has no cost.
    fn match_up(&self, lots: &mut [Lot], closings: &mut Vec<Closing>) -> (i64, Option<Amount>) {
        let mut left = self.qty;
        let mut at_cost = Some(0);
        for lot in lots.iter_mut() {
            let open = lot.qty_remaining.get();
            if open.signum() * left.signum() == -1 {
                let closes = left.clamp(-open.abs(), open.abs());
                lot.qty_remaining = Qty::new(open + closes);
                left -= closes;
                let more = lot.cost.map(|cost| times(closes, cost));
                at_cost = at_cost.zip(more).map(|(known, more)| known + more);
                let prices = self.px.zip(lot.cost);
                closings.extend(prices.map(|(px, cost)| Closing {
                    opened_by: lot.opened_by.clone(),
                    closed_by: self.first.clone(),
                    qty: -closes,
                    px,
                    ts: self.ts,
                    realized: times(-closes, px) - times(-closes, cost),
                }));
            }
        }
        (left, at_cost)
    }
}

impl Entry {
    const fn is_balanced(self) -> bool {
        self.cash + self.stock + self.position + self.result == 0
    }
}

/// Whether both sides of an entry are the same (REQ-ACC-002).
pub(super) fn is_balanced(entry: &LedgerEntryPosted) -> bool {
    entry.lines.iter().map(signed_amount).sum::<Amount>() == 0
}

const fn signed_amount(line: &LedgerLine) -> Amount {
    match line.amount {
        Posting::Debit(amount) => amount.micros(),
        Posting::Credit(amount) => -amount.micros(),
    }
}

/// The execution that an entry is about.
pub(super) const fn key_of(kind: &EntryKind) -> Option<&ExecKey> {
    match kind {
        EntryKind::Fill(key)
        | EntryKind::Reversal(key)
        | EntryKind::Fee(key)
        | EntryKind::FeeEstimate(key)
        | EntryKind::FeeCorrection(key)
        | EntryKind::Settlement { key, .. } => Some(key),
        EntryKind::Deposit | EntryKind::Withdrawal => None,
    }
}

/// What the lines of an entry say about the commission and the exchange fees.
fn fees_in(entry: &LedgerEntryPosted) -> (Amount, Amount) {
    let of = |account: LedgerAccount| {
        let lines = entry.lines.iter().filter(|it| it.account == account);
        lines.map(signed_amount).sum()
    };
    (
        of(LedgerAccount::Commission),
        of(LedgerAccount::ExchangeFees),
    )
}

/// Whether two keys name one execution, corrected or not. The account is a part of the name: an id
/// of a venue is unique only inside one.
fn is_same(one: &ExecKey, other: &ExecKey) -> bool {
    one.account() == other.account() && one.native_exec_id() == other.native_exec_id()
}

/// Whether the first key names the execution of the other, in the same correction or a later one.
fn is_at_least(one: &ExecKey, other: &ExecKey) -> bool {
    is_same(one, other) && one.correction_seq() >= other.correction_seq()
}

/// The contract of a sale, as far as the mapping knows it.
fn sold_in(report: &ExecutionReport) -> Option<ExposureKey> {
    let holding = report.contract.holding.clone();
    let holding = holding.filter(|_| report.side == Side::Sell)?;
    let account = report.key.account().clone();
    Some(ExposureKey { account, holding })
}

/// Plus is bought, minus is sold.
pub(super) const fn signed(report: &ExecutionReport) -> i64 {
    match report.side {
        Side::Buy => report.qty.get(),
        Side::Sell => -report.qty.get(),
    }
}

pub(super) fn times(qty: i64, px: Px) -> Amount {
    i128::from(qty) * i128::from(px.micros())
}

/// What the fee table says for each execution of the newest trade of a chain whose fees nobody has
/// named (09 §5). It books nothing.
fn estimates(
    chain: &[&Allocation],
    newest: TradeId,
    has_fees: &dyn Fn(&ExecKey) -> bool,
    schedule: &FeeSchedule,
) -> Option<Vec<FeeReport>> {
    let mut estimates = Vec::new();
    // The least and the most of an order count once for all that it filled.
    let mut fills: Vec<(&Execution, Fill)> = Vec::new();
    for allocation in chain {
        let mut held: i64 = 0;
        for execution in &allocation.executions {
            let closes = held.signum() == -execution.qty.signum();
            held += execution.qty;
            let is_it = |(it, _): &(&Execution, Fill)| is_same(&it.key, &execution.key);
            // A correction can have left a part of it to each trade. For its order it is one.
            let all = chain.iter().filter_map(|it| it.part(&execution.key));
            let qty: i64 = all.map(|part| part.qty).sum();
            if execution.qty == 0 || qty == 0 || fills.iter().any(is_it) {
                continue;
            }
            let is_open = allocation.id.trade_id == newest && !has_fees(&execution.key);
            let order_id = match execution.source {
                Source::Order(order_id) => Some(order_id),
                // Nobody knows which sales are of one order, so each has the whole fees of one.
                Source::Other => None,
                Source::Expiry(ending) => {
                    // One amount for the whole outcome, whoever shares it.
                    estimates.extend(is_open.then(|| FeeReport {
                        key: execution.key.clone(),
                        commission: ending.fee(schedule),
                        exchange: Some(allocation.money(0)),
                    }));
                    continue;
                }
            };
            let fill = Fill {
                qty: Qty::new(qty.abs()),
                px: execution.px?,
            };
            if is_open {
                let is_of_order = |(it, _): &&(&Execution, Fill)| {
                    order_id.is_some_and(|id| it.source == Source::Order(id))
                };
                let of_order = fills.iter().filter(is_of_order);
                let earlier: Vec<Fill> = of_order.map(|(_, fill)| *fill).collect();
                let side = if qty > 0 { Side::Buy } else { Side::Sell };
                let multiplier = allocation.series.multiplier;
                let fees = schedule.of_execution((side, closes), multiplier, &earlier, fill);
                let fees = fees.ok()?;
                estimates.push(FeeReport {
                    key: execution.key.clone(),
                    commission: fees.commission,
                    exchange: Some(fees.exchange),
                });
            }
            fills.push((execution, fill));
        }
    }
    Some(estimates)
}

/// The commission and the exchange fees. A venue that names one sum names it as the commission.
fn parts(fees: &FeeReport) -> (Amount, Amount) {
    let exchange = fees.exchange.map_or(0, Money::micros);
    (fees.commission.micros(), exchange)
}

fn volume((commission, exchange): (Amount, Amount)) -> u128 {
    let commission = commission.unsigned_abs();
    commission.saturating_add(exchange.unsigned_abs())
}

/// Whether the journal can hold an amount, without its sign.
fn fits(amount: u128) -> bool {
    amount <= i64::MAX.unsigned_abs().into()
}

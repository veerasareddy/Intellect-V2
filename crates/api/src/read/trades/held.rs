//! What the trades hold and what stands at the venue for them: the orders, the positions, their
//! protection and the cards of the accounts.

use super::{
    Result, Rows, Seen, TradesError, amount, entry_px, less, percent, route_of, shown, sum,
};
use crate::read::overview::CountedLoss;
use crate::types::identity::Id;
use crate::types::system::{PerBook, Today};
use crate::types::text::{Masked, Text, Word};
use crate::types::trading::{
    AccountCard, BrokerCard, ContractQuote, ExitStep, ExitWait, FailedSell, HandBack, HeldContract,
    HeldProtection, NextRule, Order, OrderPurpose, OrderState, Orders, Portfolio, Position,
    PositionShield, PositionSide, PositionTarget, PositionTotals, Positions, Protection,
    ProtectionState, ProtectionWait, Protections, Reject, RunningExit, SlowRetry, UnassignedSale,
};
use intellect_core::contract::{ContractId, Holding};
use intellect_core::enums::{Book, ManagementPolicy, OrderRole, Side};
use intellect_core::id::{OrderId, TradeId};
use intellect_core::num::{Carried, Money, Multiplier, Px, fraction};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::{AccountRef, ExecKey, VenueId};
use intellect_core::time::TsNs;
use intellect_core::trading_types::{LadderState, OrderMark, RejectClass, ShieldState, VenueState};
use std::collections::BTreeMap;
use std::num::NonZeroU32;
use storage::read::trading::{ExecutionRow, OrderRow, RejectRow, ShareRow, TradeRow};

/// What only the trading core knows, as it was after one of its laps. A page never asks the core.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountView {
    /// The `seq` of the last record that was there. The tables have to know it first.
    pub seq: u64,
    /// The venue of this core, and where the connection to it stands.
    pub venue: Option<(VenueId, VenueState)>,
    pub positions: BTreeMap<TradeId, LivePosition>,
    /// The executions that no trade owns, each with what is still open of it.
    pub unassigned: Vec<(ExecKey, NonZeroU32)>,
    /// Those that the core looks after.
    pub accounts: Vec<AccountRef>,
    /// Those of them with an execution whose money is not in the books (09 §3).
    pub unbooked: Vec<AccountRef>,
    pub losses: Vec<CountedLoss>,
    /// What the risk settings apply to (30 §3), or why nobody knows it.
    pub capitals: Vec<(AccountRef, std::result::Result<Money, Reason>)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LivePosition {
    pub hard_stop_px: Option<Px>,
    /// The next rule of the shield, and when it is due if it waits for a time.
    pub next: Option<(OrderMark, Option<TsNs>)>,
    pub exit: Option<LiveExit>,
    /// What a hand-back would sell it by, if it is known whether one would.
    pub hand_back: Option<Option<OrderMark>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveExit {
    pub ladder: LadderState,
    pub reason: OrderMark,
    /// Counts from 1.
    pub round: NonZeroU32,
    pub waits_for: Option<(Reason, Option<OrderId>)>,
    pub only_owner_can_end: bool,
    pub position_unconfirmed: bool,
    pub next_try: Option<TsNs>,
    pub stop_stands: bool,
}

/// The figures of one position before they are texts.
#[derive(Clone, Copy)]
struct Figures {
    cost: Option<Money>,
    value: Option<Money>,
    pnl: Option<Money>,
}

impl Rows {
    /// Whether the view has every trade that an account of the core holds here. Before that, a trade
    /// without an exit would look like one whose exit nobody has decided.
    pub fn are_known_to(&self, view: &AccountView) -> bool {
        let of_core = held(self).filter(|(row, _)| view.accounts.contains(&row.account));
        // The core decides no exit for delivered shares and never names them.
        let mut options =
            of_core.filter(|(_, share)| matches!(share.exposure.holding, Holding::Contract(_)));
        options.all(|(row, _)| view.positions.contains_key(&row.trade_id))
    }
}

impl Seen<'_> {
    /// The contracts of the shown orders and positions whose quote is older than this.
    pub fn too_old(&self, max_age_ms: u64) -> Vec<ContractId> {
        let orders = self.rows.recent.iter().map(|order| &order.contract);
        let positions = held(self.rows).filter_map(|(_, share)| match &share.exposure.holding {
            Holding::Contract(contract) => Some(contract),
            Holding::DeliveredStock(_) => None,
        });
        let is_old = |contract: &&ContractId| {
            let age_ms = self.around.quote(contract).age_ms;
            age_ms.is_some_and(|age_ms| age_ms > max_age_ms)
        };
        orders.chain(positions).filter(is_old).cloned().collect()
    }

    /// The snapshot of the topic `orders`.
    pub fn orders(&self) -> Result<Orders> {
        let orders = self.rows.recent.iter().map(|order| self.order(order));
        Ok(Orders {
            orders: orders.collect::<Result<_>>()?,
        })
    }

    pub(super) fn order(&self, row: &OrderRow) -> Result<Order> {
        let trade = self.rows.trades.iter();
        let trade = trade.clone().find(|it| it.trade_id == row.trade_id);
        let lots = self.rows.lots_of(row.trade_id);
        let entry = trade.map_or_else(|| super::average_of(lots), |trade| entry_px(trade, lots));
        let nobody_knows = matches!(
            row.state.as_str(),
            "UNKNOWN" | "UNKNOWN_OWNER_ACKNOWLEDGED" | "OFF_PLATFORM_RESOLVED"
        );
        Ok(Order {
            order_id: Id(row.order_id),
            trade_id: Id(row.trade_id),
            contract: row.contract.clone().into(),
            route: route_of(&row.account),
            purpose: match (row.role, row.mark) {
                (OrderRole::Protect, Some(mark)) => OrderPurpose::Protect(Word(mark)),
                (OrderRole::Exit, Some(mark)) => OrderPurpose::Exit(Word(mark)),
                (OrderRole::Protect | OrderRole::Exit, None) => {
                    return Err(TradesError::NoMark(row.order_id));
                }
                (OrderRole::Entry | OrderRole::Leg, _) => OrderPurpose::Entry,
                (OrderRole::Unknown, _) => OrderPurpose::Unknown,
            },
            side: Word(row.side),
            qty: Text(row.qty),
            filled_qty: Text(row.filled_qty),
            limit_px: row.limit_px.map(Text),
            avg_px: row.avg_px.map(Text),
            created: self.around.time(row.created),
            state: order_state(&row.state)?,
            // The tables keep the words of a rejection alone.
            venue_status: None,
            worst_case: row.held.filter(|_| nobody_knows).map(Into::into),
            not_sent: row.not_sent.as_ref().map(shown),
            reject: row.reject.as_ref().map(rejected),
            quote: self.around.quote(&row.contract),
            entry_px: entry.map(Text),
            over_entry_pct: row.limit_px.zip(entry).and_then(|(limit, entry)| {
                let (limit, entry) = (i128::from(limit.micros()), i128::from(entry.micros()));
                percent(limit - entry, entry).map(Text)
            }),
        })
    }

    /// The answer to `positions.list`, and the snapshot of the topic `positions`.
    pub fn positions(&self) -> Result<Positions> {
        let positions = held(self.rows).map(|(row, share)| self.position(row, share));
        Ok(Positions {
            positions: positions.collect::<Result<_>>()?,
            totals: PerBook {
                real: self.totals(|book, account| {
                    book != Book::Dry && account.environment() == self.around.environment()
                }),
                dry_run: self.totals(|book, _| book == Book::Dry),
            },
            unassigned: self.unassigned(),
        })
    }

    fn position(&self, row: &TradeRow, share: &ShareRow) -> Result<Position> {
        let Figures { cost, value, pnl } = self.figures_of(row, share);
        let live = self.view.and_then(|it| it.positions.get(&row.trade_id));
        let qty = qty_of(share);
        let mut orders = self.rows.orders_of(row.trade_id).iter();
        Ok(Position {
            trade_id: Id(row.trade_id),
            held: held_in(share),
            side: if share.open_qty.get() < 0 {
                PositionSide::Short
            } else {
                PositionSide::Long
            },
            route: route_of(&row.account),
            book: Word(row.book),
            origin: Word(row.origin),
            strategy: row.strategy.as_ref().map(|it| self.strategy(it)),
            // Shares that were delivered came with no execution of this trade.
            opened: self.around.time(row.opened.unwrap_or(born(row.trade_id))),
            qty: Text(qty),
            avg_cost: share.avg_cost.map(Text),
            cost: cost.map(Into::into),
            quote: self.quote_of(share),
            value: value.map(Into::into),
            pnl: pnl.map(Into::into),
            pnl_pct: pnl
                .zip(cost)
                .and_then(|(pnl, cost)| percent(pnl.micros(), cost.micros()))
                .map(Text),
            policy: Word(row.policy),
            protection: self.protection(row, share)?,
            hard_stop_armed: is_armed(row),
            shield: row
                .shield
                .zip(row.shield_state)
                .map(|(shield, state)| PositionShield {
                    shield: Word(shield),
                    state: Word(state),
                    hard_stop_px: live.and_then(|it| it.hard_stop_px).map(Text),
                    next: live.and_then(|it| it.next).map(|(rule, due)| NextRule {
                        rule: Word(rule),
                        due_in_s: due.map(|due| self.seconds_until(due)),
                    }),
                }),
            target: self.target(row, share),
            exit: live
                .and_then(|it| it.exit.as_ref())
                .and_then(|exit| self.exit(exit)),
            hand_back: live
                .and_then(|it| it.hand_back)
                .map(|due| HandBack { due: due.map(Word) }),
            entry_working: orders.any(|it| it.is_live && it.role == OrderRole::Entry),
            reconciling: share.reconciling,
        })
    }

    /// What it cost, and what a sale of it at the bid would bring. Nobody closes a short at the bid.
    fn figures_of(&self, row: &TradeRow, share: &ShareRow) -> Figures {
        let (qty, multiplier) = (i64::from(qty_of(share).get()), self.multiplier(share));
        let at = |px: Option<Px>| amount(px?, qty, multiplier?);
        let bid = self.quote_of(share).bid.map(|bid| bid.0);
        let paid = self.paid_for(row, share);
        let cost = paid.and_then(|paid| match paid.micros() {
            ..0 => paid.checked_neg().ok(),
            _ => Some(paid),
        });
        let value = at(bid.filter(|_| share.open_qty.get() > 0));
        Figures {
            cost,
            value,
            pnl: less(value, cost),
        }
    }

    /// What the lots that are open have cost, below zero for what a short brought in. `None` while one
    /// of them has no price, and when they are not all of what is held.
    fn paid_for(&self, row: &TradeRow, share: &ShareRow) -> Option<Money> {
        let multiplier = self.multiplier(share)?;
        let lots = self.rows.lots_of(row.trade_id).iter();
        let open = lots.map(|it| (it.qty_remaining.get(), it.cost));
        let open: Vec<_> = open.filter(|(qty, _)| *qty != 0).collect();
        let qty: i64 = open.iter().map(|(qty, _)| qty).sum();
        let paid = open.iter();
        let paid = sum(paid.map(|(qty, cost)| amount((*cost)?, *qty, multiplier)));
        paid.filter(|_| qty == share.open_qty.get())
    }

    fn quote_of(&self, share: &ShareRow) -> ContractQuote {
        match &share.exposure.holding {
            Holding::Contract(contract) => self.around.quote(contract),
            Holding::DeliveredStock(_) => ContractQuote {
                bid: None,
                ask: None,
                age_ms: None,
            },
        }
    }

    fn multiplier(&self, share: &ShareRow) -> Option<Multiplier> {
        match &share.exposure.holding {
            Holding::Contract(contract) => self.around.multiplier(contract),
            Holding::DeliveredStock(_) => Some(Multiplier::new(1)),
        }
    }

    fn target(&self, row: &TradeRow, share: &ShareRow) -> Option<PositionTarget> {
        let (target, cost) = (share.target?, share.avg_cost?);
        let gain = self.gain(row, share)?;
        let bid = self.quote_of(share).bid.map(|bid| bid.0);
        let from_cost = |px: Px| i128::from(px.micros()) - i128::from(cost.micros());
        Some(PositionTarget {
            px: Text(target),
            if_fills: gain.into(),
            to_go: bid.and_then(|bid| target.checked_sub(bid).ok()).map(Text),
            progress: bid
                .and_then(|bid| percent(from_cost(bid), from_cost(target)))
                .map(Text),
        })
    }

    /// What its target would bring over the cost.
    fn gain(&self, row: &TradeRow, share: &ShareRow) -> Option<Money> {
        let qty = share.open_qty.get();
        let at_target = amount(share.target?, qty, self.multiplier(share)?);
        less(at_target, self.paid_for(row, share))
    }

    fn seconds_until(&self, due: TsNs) -> u64 {
        let left = due.0.saturating_sub(self.around.now().0).max(0);
        u64::try_from(left / 1_000_000_000).unwrap_or(0)
    }

    fn exit(&self, exit: &LiveExit) -> Option<RunningExit> {
        Some(RunningExit {
            step: ExitStep::of(&exit.ladder)?,
            reason: Word(exit.reason),
            round: exit.round,
            waits_for: exit.waits_for.clone().map(|(reason, order_id)| ExitWait {
                reason: reason.into(),
                order_id: order_id.map(Id),
                only_owner_can_end: exit.only_owner_can_end,
                position_unconfirmed: exit.position_unconfirmed,
            }),
            next_try_ts_ns: exit.next_try,
            next_try: exit.next_try.map(|at| self.around.time(at)),
            stop_stands: exit.stop_stands,
        })
    }

    fn totals(&self, is_in: impl Fn(Book, &AccountRef) -> bool) -> PositionTotals {
        let of_book = held(self.rows).filter(|(row, _)| is_in(row.book, &row.account));
        let of_book: Vec<_> = of_book.collect();
        let figures = of_book
            .iter()
            .map(|(row, share)| self.figures_of(row, share));
        let figures: Vec<_> = figures.collect();
        let orders = self.rows.recent.iter();
        let working = orders.filter(|it| it.is_live && is_in(it.book, &it.account));
        // A position without a target adds nothing.
        let targets = of_book.iter().filter(|(_, share)| share.target.is_some());
        let gains = sum(targets.map(|(row, share)| self.gain(row, share)));
        // What a short brought in is no cost, and what it can lose has no end. A long can lose what it
        // cost.
        let is_bought = of_book.iter().all(|(_, share)| share.open_qty.get() > 0);
        let cost = sum(figures.iter().map(|it| it.cost)).filter(|_| is_bought);
        PositionTotals {
            positions: count(of_book.len()),
            working_orders: count(working.count()),
            contracts: of_book
                .iter()
                .fold(0, |all: u32, (_, it)| all.saturating_add(qty_of(it).get())),
            covered: of_book.iter().fold(0, |all: u32, (_, share)| {
                all.saturating_add(share.working.min(qty_of(share).get()))
            }),
            cost: cost.map(Into::into),
            value: sum(figures.iter().map(|it| it.value)).map(Into::into),
            net_pnl: sum(figures.iter().map(|it| it.pnl)).map(Into::into),
            if_targets_fill: gains.map(Into::into),
            max_loss: cost.map(Into::into),
            reward_to_risk: gains
                .zip(cost)
                .and_then(|(gains, cost)| {
                    let gains = gains.micros().checked_mul(Carried::SCALE)?;
                    fraction(gains, cost.micros()).ok()
                })
                .and_then(|share| share.read().ok())
                .map(Text),
        }
    }

    /// The executions that no trade owns. A sale names the trades that it can belong to.
    fn unassigned(&self) -> Vec<UnassignedSale> {
        let open_qty = |it: &ExecutionRow| match self.view {
            Some(view) => {
                let mut open = view.unassigned.iter();
                open.find(|(key, _)| *key == it.key).map(|(_, qty)| *qty)
            }
            None => {
                let qty = u32::try_from(it.qty.get()).ok();
                qty.and_then(NonZeroU32::new)
            }
        };
        let all = self.rows.unassigned.iter();
        let open = all.filter_map(|it| Some((it, open_qty(it)?)));
        let sales = open.map(|(it, qty)| UnassignedSale {
            exec_key: Id(it.key.clone()),
            account: Masked(it.key.account().clone()),
            held: match &it.contract {
                Some(contract) => HeldContract::option(contract.clone()),
                None => HeldContract::other(it.native_contract.clone()),
            },
            side: Word(it.side),
            at: self.around.time(it.at),
            qty: Text(qty),
            px: it.px.map(Text),
            trades: self.owners_of(it),
        });
        sales.collect()
    }

    fn owners_of(&self, sale: &ExecutionRow) -> Vec<Id<TradeId>> {
        let holds = held(self.rows).filter(|(_, share)| {
            let is_of_contract = match &share.exposure.holding {
                Holding::Contract(contract) => sale.contract.as_ref() == Some(contract),
                Holding::DeliveredStock(_) => false,
            };
            sale.side == Side::Sell
                && share.open_qty.get() > 0
                && is_of_contract
                && share.exposure.account == *sale.key.account()
        });
        holds.map(|(row, _)| Id(row.trade_id)).collect()
    }

    /// The snapshot of the topic `protection`. A trade that holds nothing any more stays in it for
    /// the day, so whoever has seen it covered also sees that nothing is required now.
    pub fn protections(&self) -> Result<Protections> {
        let trades = self.rows.trades.iter();
        let shares = trades.filter_map(|row| Some((row, row.share.as_ref()?)));
        let protections = shares.map(|(row, share)| {
            Ok(HeldProtection {
                exposure: Masked(share.exposure.clone()),
                trade_id: Id(row.trade_id),
                protection: self.protection(row, share)?,
            })
        });
        Ok(Protections {
            protections: protections.collect::<Result<_>>()?,
        })
    }

    fn protection(&self, row: &TradeRow, share: &ShareRow) -> Result<Protection> {
        let wait = || ProtectionWait {
            waits_for: share.waits_for.as_ref().map(shown),
        };
        let failed = || {
            let mut orders = self.rows.orders_of(row.trade_id).iter();
            let failed = orders.find(|it| Some(it.order_id) == share.failed);
            let sell = failed.and_then(why_it_failed);
            sell.ok_or(TradesError::NoRejection(row.trade_id))
        };
        let state = match share.protection.as_str() {
            "NONE" => ProtectionState::None,
            "OBLIGATED" => ProtectionState::Obligated(wait()),
            "PLACING" => ProtectionState::Placing,
            "COVERED" => ProtectionState::Covered,
            "GAP" => ProtectionState::Gap(wait()),
            "REPLACING" => ProtectionState::Replacing,
            "OVERLAP_DETECTED" => ProtectionState::OverlapDetected,
            "SLOW_RETRY" => {
                let next = share.next_try;
                ProtectionState::SlowRetry(SlowRetry {
                    failed: failed()?,
                    next_try_ts_ns: next,
                    next_try: next.map(|at| self.around.time(at)),
                })
            }
            "CANNOT_PLACE" => ProtectionState::CannotPlace(failed()?),
            "EXIT_MODE" => ProtectionState::ExitMode,
            other => return Err(TradesError::NoSuchState(other.to_owned())),
        };
        Ok(Protection {
            required: Text(share.required),
            working: Text(share.working),
            state,
        })
    }

    /// The answer to `portfolio.summary`. The balances are those of the broker, and no part of the
    /// engine gives them out yet.
    pub fn portfolio(&self) -> Portfolio {
        let in_force = |account: &&AccountRef| account.environment() == self.around.environment();
        let trades = self.rows.trades.iter().filter(|it| it.book != Book::Dry);
        let of_trades = trades.map(|it| &it.account);
        let of_ledger = self.rows.realized.iter().filter(|(_, is_dry, _)| !is_dry);
        let of_ledger = of_ledger.map(|(account, ..)| account);
        let mut accounts: Vec<_> = of_trades.chain(of_ledger).filter(in_force).collect();
        accounts.sort_by_key(|account| account.full_text());
        accounts.dedup();
        let linked = accounts.iter().map(|account| BrokerCard {
            venue: Word(account.venue()),
            account: Some(self.account_card(account)),
        });
        let mut cards: Vec<_> = linked.collect();
        for venue in [VenueId::Ibkr, VenueId::Tastytrade] {
            if accounts.iter().all(|account| account.venue() != venue) {
                cards.push(BrokerCard {
                    venue: Word(venue),
                    account: None,
                });
            }
        }
        Portfolio { cards }
    }

    fn account_card(&self, account: &AccountRef) -> AccountCard {
        let open =
            held(self.rows).filter(|(row, _)| row.book != Book::Dry && row.account == *account);
        let today = self.brought_today(|is_dry, of| !is_dry && of == account);
        AccountCard {
            account: Masked(account.clone()),
            balance: None,
            positions: count(open.count()),
            today_pnl: today.map(Into::into),
        }
    }

    /// What the day has brought to these accounts, with what is open now. `None` when a position has
    /// no price, and when money of one of them is not in the books.
    fn brought_today(&self, is_in: impl Fn(bool, &AccountRef) -> bool) -> Option<Money> {
        let is_booked = |account: &AccountRef| {
            let view = self.view;
            view.is_some_and(|it| it.accounts.contains(account) && !it.unbooked.contains(account))
        };
        let own = |row: &&TradeRow| is_in(row.book == Book::Dry, &row.account);
        let mut of_trades = self.rows.trades.iter().filter(own);
        let of_ledger = self.rows.realized.iter();
        let of_ledger = of_ledger.filter(|(account, is_dry, _)| is_in(*is_dry, account));
        if !of_trades.all(|row| is_booked(&row.account))
            || !of_ledger.clone().all(|(account, ..)| is_booked(account))
        {
            return None;
        }
        let open = held(self.rows).filter(|(row, _)| own(row));
        let open = open.map(|(row, share)| self.figures_of(row, share).pnl);
        sum(open.chain(of_ledger.map(|(.., realized)| Some(*realized))))
    }

    /// The day on the Dashboard, for the accounts of the environment in force and for Dry Run.
    pub fn today(&self) -> PerBook<Today> {
        let in_force = self.around.environment();
        PerBook {
            real: self.day_of(|is_dry, of| !is_dry && of.environment() == in_force),
            dry_run: self.day_of(|is_dry, _| is_dry),
        }
    }

    fn day_of(&self, is_in: impl Fn(bool, &AccountRef) -> bool) -> Today {
        let open = held(self.rows).filter(|(row, _)| is_in(row.book == Book::Dry, &row.account));
        let states: Vec<_> = open.map(|(_, share)| share.protection.as_str()).collect();
        let working = self.rows.recent.iter();
        let working = working.filter(|it| it.is_live && is_in(it.book == Book::Dry, &it.account));
        Today {
            net_pnl: self.brought_today(&is_in).map(Into::into),
            open_positions: count(states.len()),
            protected_positions: count(states.iter().filter(|it| **it == "COVERED").count()),
            working_orders: count(working.count()),
        }
    }
}

pub(super) fn held_in(share: &ShareRow) -> HeldContract {
    match &share.exposure.holding {
        Holding::Contract(contract) => HeldContract::option(contract.clone()),
        Holding::DeliveredStock(of) => {
            HeldContract::other(format!("{of} shares that were delivered"))
        }
    }
}

/// The trades that hold something.
fn held(rows: &Rows) -> impl Iterator<Item = (&TradeRow, &ShareRow)> {
    let shares = rows.trades.iter().filter_map(|row| {
        let share = row.share.as_ref()?;
        Some((row, share))
    });
    shares.filter(|(_, share)| share.open_qty.get() != 0)
}

fn qty_of(share: &ShareRow) -> NonZeroU32 {
    let qty = u32::try_from(share.open_qty.get().unsigned_abs()).unwrap_or(u32::MAX);
    // `held` leaves out what is zero.
    NonZeroU32::new(qty).unwrap_or(NonZeroU32::MIN)
}

fn count(items: usize) -> u32 {
    u32::try_from(items).unwrap_or(u32::MAX)
}

/// Whether the hard stop of a shield still watches it. The owner's policy has none, and an exit has
/// taken its place.
fn is_armed(row: &TradeRow) -> bool {
    let watches = matches!(
        row.policy,
        ManagementPolicy::SystemManaged | ManagementPolicy::ProtectionOnly
    );
    let state = row.shield_state.filter(|_| row.shield.is_some());
    watches && state.is_some_and(|state| state != ShieldState::Exiting)
}

/// When the id was drawn: it begins with its milliseconds.
fn born(trade_id: TradeId) -> TsNs {
    let [a, b, c, d, e, f, ..] = *trade_id.as_bytes();
    let ms = i64::from_be_bytes([0, 0, a, b, c, d, e, f]);
    TsNs(ms.saturating_mul(1_000_000))
}

/// Why a sell that protects a position stands no longer. Only a rejection by the venue has a class.
/// Intellect itself can have kept the order back (T-FSM-307), and the venue can have ended one that
/// worked, which counts as a rejection (13 §3a).
fn why_it_failed(order: &OrderRow) -> Option<FailedSell> {
    let unclassified = |reject| FailedSell {
        reject,
        class: Word(RejectClass::Unclassified),
    };
    if let Some(row) = &order.reject {
        return Some(FailedSell {
            class: Word(row.class.unwrap_or(RejectClass::Unclassified)),
            ..unclassified(rejected(row))
        });
    }
    if let Some(reason) = &order.not_sent {
        return Some(unclassified(Reject {
            reason: shown(reason),
            venue_text: None,
        }));
    }
    let is_ended = matches!(order.state.as_str(), "CANCELLED" | "EXPIRED");
    is_ended.then(|| {
        let code = order.cancel_code.as_deref().unwrap_or("none").to_owned();
        let evidence = [
            ("venue", order.account.venue().to_string()),
            ("venue_code", code),
        ];
        let evidence = evidence.map(|(name, text)| (name, EvidenceValue::Text(text)));
        unclassified(Reject {
            reason: Reason::new(ReasonCode::VenueRejected, evidence).into(),
            venue_text: order.cancel_text.clone(),
        })
    })
}

fn rejected(row: &RejectRow) -> Reject {
    Reject {
        reason: shown(&row.reason),
        venue_text: row.venue_text.clone(),
    }
}

fn order_state(state: &str) -> Result<OrderState> {
    Ok(match state {
        "CREATED" => OrderState::Created,
        "NOT_SENT" => OrderState::NotSent,
        "SUBMITTING" => OrderState::Submitting,
        "ACKED" => OrderState::Acked,
        "PARTIAL" => OrderState::Partial,
        "FILLED" => OrderState::Filled,
        "REJECTED" => OrderState::Rejected,
        "CANCEL_PENDING" => OrderState::CancelPending,
        "CANCELLED" => OrderState::Cancelled,
        "REPLACE_PENDING" => OrderState::ReplacePending,
        "EXPIRED" => OrderState::Expired,
        "UNKNOWN" => OrderState::Unknown,
        "UNKNOWN_OWNER_ACKNOWLEDGED" => OrderState::UnknownOwnerAcknowledged,
        "OFF_PLATFORM_RESOLVED" => OrderState::OffPlatformResolved,
        "NOT_ACCEPTED" => OrderState::NotAccepted,
        other => return Err(TradesError::NoSuchState(other.to_owned())),
    })
}

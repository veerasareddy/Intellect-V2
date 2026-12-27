//! What is open on an account when the app is about to end, and what a planned stop waits for (08
//! §Platform mode, 19 §4). It only reads.

use super::ledger::{Allocation, signed};
use super::orders::Order;
use super::sell_bound::Bound;
use super::{Account, Why};
use intellect_core::contract::ExposureKey;
use intellect_core::id::OrderId;
use intellect_core::num::Qty;
use intellect_core::scope::VenueId;
use intellect_core::time::TsNs;
use intellect_core::trading_types::{
    CancelCause, Management, OpenOrderAtStop, OrderAtStop, OrderMark, OrderPurpose, OrderState,
    PositionAtStop, StopProtection,
};
use std::collections::BTreeMap;
use std::num::NonZeroU32;

/// Everything that is open on some accounts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtStop {
    pub positions: Vec<AtEnd<PositionAtStop>>,
    pub orders: Vec<AtEnd<OpenOrderAtStop>>,
    /// `false`: something is open that has no name here, such as an order that no record names or an
    /// execution in a contract that the mapping does not know.
    pub is_all_named: bool,
    /// The receipts with fees that are missing or estimated.
    pub fees_not_final: u32,
}

/// One position or order, and whether a planned stop waits for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtEnd<T> {
    pub shown: T,
    pub waits: Waits,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Waits {
    /// It can be left as it is.
    No,
    /// The owner has to know of it. Once they do, the stop goes on without it.
    UntilKnown,
    /// Something is under way that the stop does not cut off.
    Always,
}

impl Default for AtStop {
    fn default() -> Self {
        Self {
            positions: Vec::new(),
            orders: Vec::new(),
            is_all_named: true,
            fees_not_final: 0,
        }
    }
}

impl AtStop {
    /// Adds what is open on another account.
    pub fn add(&mut self, other: Self) {
        self.positions.extend(other.positions);
        self.orders.extend(other.orders);
        self.is_all_named &= other.is_all_named;
        self.fees_not_final = self.fees_not_final.saturating_add(other.fees_not_final);
    }
}

impl Account {
    /// Every entry that a planned stop has to cancel now: it works at the venue, and nothing wants
    /// it dead for longer than the reason lasts. One that has not left yet is withdrawn instead, and
    /// one of unknown fate comes back here when it is found working.
    pub fn entries_to_end(&self) -> Vec<OrderId> {
        let entries = self.orders.all().filter(|order| {
            let is_entry = order.created().purpose == OrderPurpose::Entry;
            let works = matches!(order.keeps_open(), Some(Why::Working(_)));
            let has_left = order.state() != OrderState::Created;
            let ends = !matches!(
                order.wanted_dead_by(),
                None | Some(CancelCause::TradeWindowClosed)
            );
            is_entry && works && has_left && !ends
        });
        entries.map(|order| order.created().order_id).collect()
    }

    pub fn at_stop(&self, now: TsNs) -> AtStop {
        let shares = || self.trades.ledger.all();
        let held = shares().filter(|share| !share.is_over() && share.held() != 0);
        // More than one trade can hold the same contract, and it is one position.
        let mut positions = BTreeMap::new();
        for share in held {
            let (protection, waits) = self.protection_at_stop(share, now);
            self.holds(
                &mut positions,
                &share.id.exposure,
                (share.held(), protection, waits),
            );
        }
        let ledger = &self.trades.ledger;
        let mut others = self.orders.others();
        // What the broker holds beside the trades has no name either (09 §6).
        let mut is_all_named =
            !self.has_differences() && !others.any(|it| it.is_open(&self.account, ledger));
        for execution in ledger.open_unmatched(&self.account) {
            let Some(holding) = &execution.contract.holding else {
                is_all_named = false;
                continue;
            };
            let exposure = ExposureKey {
                account: self.account.clone(),
                holding: holding.clone(),
            };
            // The trades have the rest of it.
            let qty = signed(execution).signum() * ledger.open_of(execution);
            let nothing = (qty, StopProtection::Unprotected, Waits::UntilKnown);
            self.holds(&mut positions, &exposure, nothing);
        }
        positions.retain(|_, it| it.shown.qty.get() != 0);
        let is_listed = |share: &Allocation| positions.contains_key(&share.id.exposure.full_text());
        let orders = self.orders.all();
        let orders: Vec<_> = orders
            .filter_map(|order| self.order_at_stop(order, is_listed))
            .collect();
        let is_final = |share: &Allocation| {
            let (_, estimated) = share.fees();
            self.trades.ledger.is_charged(share) && estimated == 0
        };
        let fees_not_final = shares()
            .filter(|it| it.is_closed() && !is_final(it))
            .count();
        AtStop {
            positions: positions.into_values().collect(),
            orders,
            is_all_named,
            fees_not_final: u32::try_from(fees_not_final).unwrap_or(u32::MAX),
        }
    }

    fn holds(
        &self,
        positions: &mut BTreeMap<String, AtEnd<PositionAtStop>>,
        exposure: &ExposureKey,
        (qty, protection, waits): (i64, StopProtection, Waits),
    ) {
        let new = || AtEnd {
            shown: PositionAtStop {
                position: exposure.clone(),
                qty: Qty::new(0),
                simulated: self.is_simulated(),
                protection,
            },
            waits,
        };
        let entry = positions.entry(exposure.full_text());
        let position = entry.or_insert_with(new);
        let shown = &mut position.shown;
        shown.qty = Qty::new(shown.qty.get().saturating_add(qty));
        // What is said of the whole is what holds for its worst part.
        if severity(protection) > severity(shown.protection) {
            shown.protection = protection;
        }
        position.waits = position.waits.max(waits);
    }

    fn is_simulated(&self) -> bool {
        self.account.venue() == VenueId::Sim
    }

    fn protection_at_stop(&self, share: &Allocation, now: TsNs) -> (StopProtection, Waits) {
        if self.exit_runs(share) {
            return (StopProtection::ExitRuns, Waits::Always);
        }
        let (protection, waits) = if now.0 >= share.series.times.last_trade().0 {
            (StopProtection::AwaitsSettlement, Waits::No)
        } else if self.is_covered(share) {
            (StopProtection::AtBroker, Waits::No)
        } else if asks_for_none(share) {
            (StopProtection::Unprotected, Waits::No)
        } else {
            (StopProtection::Unprotected, Waits::UntilKnown)
        };
        match self.is_simulated() {
            true => (StopProtection::WithEngine, waits),
            false => (protection, waits),
        }
    }

    /// One that the venue has rejected for good runs no more, and the owner's own limit order is
    /// none: it rests and covers what it can (13 §5c).
    fn exit_runs(&self, share: &Allocation) -> bool {
        let standing = self.trades.exits.get(&share.id.trade_id);
        let stands =
            standing.is_some_and(|it| it.sells_on && (it.exits.stop.is_some() || it.exits.flatten));
        stands || self.sells_of(share).any(is_of_an_exit)
    }

    fn sells_of(&self, share: &Allocation) -> impl Iterator<Item = &Order> {
        let bound = Bound {
            orders: &self.orders,
            trades: &self.trades,
        };
        bound.sells_of(share)
    }

    /// Whether orders for all of it rest at the venue. Of one that was imported nobody knows what it
    /// is for (13 §1).
    fn is_covered(&self, share: &Allocation) -> bool {
        let is_cover = |it: &&Order| rests(it) && !it.is_imported();
        let resting = self.sells_of(share).filter(is_cover);
        let working: i64 = resting.map(|it| i64::from(it.working_qty())).sum();
        share.held() > 0 && working >= share.held()
    }

    /// `None` for an order that can fill no more, and for one of an exit that runs while its position
    /// is listed, which says that. After a sale of the owner at the broker there can be none.
    fn order_at_stop(
        &self,
        order: &Order,
        is_listed: impl Fn(&Allocation) -> bool,
    ) -> Option<AtEnd<OpenOrderAtStop>> {
        let why = order.keeps_open()?;
        let created = order.created();
        let mut shares = self.trades.ledger.all();
        let share = shares.find(|it| it.id.trade_id == created.trade_id);
        let is_of_a_position = |share: &&Allocation| !share.is_over() && share.held() != 0;
        let is_entry = created.purpose == OrderPurpose::Entry;
        let share = share.filter(is_of_a_position).filter(|_| !is_entry);
        let exits = share.filter(|share| self.exit_runs(share));
        if exits.is_some_and(is_listed) {
            return None;
        }
        let is_lost = !matches!(why, Why::Working(_));
        let waits = if exits.is_some() {
            Waits::Always
        } else if is_lost {
            Waits::UntilKnown
        } else if is_entry || !rests(order) {
            Waits::Always
        } else {
            Waits::No
        };
        let at_stop = match (self.is_simulated(), is_lost, is_entry) {
            (true, ..) => OrderAtStop::Ends,
            (false, true, _) => OrderAtStop::MayFill,
            (false, false, true) => OrderAtStop::Cancelled,
            (false, false, false) => OrderAtStop::Stays,
        };
        Some(AtEnd {
            shown: OpenOrderAtStop {
                order_id: created.order_id,
                account: self.account.clone(),
                contract: created.contract.contract_id.clone(),
                side: created.terms.side,
                // One that was settled with the broker counts as filled whole, and it can still
                // bring what it was for.
                open_qty: NonZeroU32::new(order.open_qty()).unwrap_or(created.terms.qty),
                simulated: self.is_simulated(),
                state: order.state(),
                at_stop,
            },
            waits,
        })
    }
}

/// The policy of its trade asks for no protection (13 §1).
const fn asks_for_none(share: &Allocation) -> bool {
    matches!(
        share.management,
        Management::UserManaged { target_pct: None }
    )
}

/// It works at the venue, and nothing about it is under way.
fn rests(order: &Order) -> bool {
    matches!(order.state(), OrderState::Acked | OrderState::Partial) && !order.is_being_ended()
}

fn is_of_an_exit(order: &Order) -> bool {
    match order.created().purpose {
        OrderPurpose::Exit(mark) => mark != OrderMark::OwnerLimitExit,
        OrderPurpose::Entry | OrderPurpose::Protect(_) | OrderPurpose::Unknown => false,
    }
}

const fn severity(protection: StopProtection) -> u8 {
    match protection {
        StopProtection::AtBroker => 0,
        StopProtection::WithEngine => 1,
        StopProtection::AwaitsSettlement => 2,
        StopProtection::Unprotected => 3,
        StopProtection::ExitRuns => 4,
        StopProtection::LegExposed => 5,
    }
}

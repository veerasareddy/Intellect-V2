//! The net under the rows (13 §6): whether a position is covered, judged from the ledger and from
//! the engine's own sells alone.
//!
//! A state that is wrong cannot report itself. So nothing here reads the state of the protection or
//! of the stop ladder to say what covers a position. The net speaks and blocks. It sends no order
//! and changes none.

use super::ladder::{closes_by_itself, is_closed, is_the_owners};
use super::ledger::Allocation;
use super::orders::{Order, Orders};
use super::protection::{Protection, is_protected, unknown};
use super::sell_bound::{Bound, contract_of, is_exit};
use super::{Account, OpenExit, Turn};
use crate::alert_policy::{AlertPolicy, GAP, Known, OrderFacts, REPLACE_STUCK, Raise, Wish};
use intellect_core::contract::{AllocationId, ExposureKey};
use intellect_core::event::{Event, Record};
use intellect_core::id::{OrderId, TradeId};
use intellect_core::reason::Reason;
use intellect_core::time::MonoNs;
use intellect_core::trading_types::{
    AlertScope, Management, OrderPurpose, OrderState, StandingExits,
};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

/// The critical limit of `unprotected_exposure_seconds_over_budget` (20).
const CRITICAL: Duration = Duration::from_secs(2);

/// A position without full cover for longer than the critical limit, of which no other alert says
/// why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenGap {
    pub allocation: AllocationId,
    pub held: u32,
    pub uncovered: u32,
    /// What its protective sell waits for (T-FSM-045). `None`: nothing says why it is missing.
    pub waits_for: Option<Reason>,
}

#[derive(Debug, Default)]
#[cfg_attr(test, derive(Clone))]
pub(super) struct Net {
    told: Told,
    stretches: BTreeMap<TradeId, Stretch>,
}

/// The time without full cover, in one piece.
#[derive(Clone, Debug)]
struct Stretch {
    found: OpenGap,
    lasts: Duration,
    /// Since when no alert says why. A sell that follows such an alert gets the time to leave.
    untold: Duration,
    judged_at: MonoNs,
    /// Its own alert is open. Only the end of the stretch closes it (17 §3).
    has_spoken: bool,
}

/// What the owner has been told, by the rules that make the alerts. The records of the account say
/// it, so a played day comes out the same.
#[derive(Debug, Default)]
#[cfg_attr(test, derive(Clone))]
struct Told {
    policy: AlertPolicy,
    /// The open alerts `protection.gap`, each with its cause.
    gaps: BTreeSet<(TradeId, String)>,
    /// The orders with an open `protection.replace_stuck`.
    stuck: BTreeSet<OrderId>,
    /// The trades with an open `position.exit_not_closed`, and whether it says only how the exit
    /// has ended.
    not_closed: BTreeMap<TradeId, bool>,
    trades: BTreeMap<TradeId, Heard>,
}

/// What the records say of a trade.
#[derive(Clone, Debug, Default)]
struct Heard {
    open_qty: i64,
    management: Option<Management>,
    exits: StandingExits,
    /// The position became flat, an exit of it was decided, or the policy changed to one that asks
    /// for no protection, and no alert came with it or after it. The order of the records says so,
    /// and no clock.
    needs_a_word: bool,
}

impl Account {
    /// What the net has to say, in the order of the trades.
    pub fn open_gaps(&self) -> impl Iterator<Item = &OpenGap> {
        let stretches = self.net.stretches.values();
        stretches
            .filter(|it| it.has_spoken || it.is_critical() && it.found.waits_for.is_some())
            .map(|stretch| &stretch.found)
    }

    /// Each exposure whose position has had no full cover for longer than the critical limit, once,
    /// with why nothing new is bought in it (16 §7, ADR-0060).
    pub fn uncovered(&self) -> Vec<(ExposureKey, Reason)> {
        let mut all: Vec<(ExposureKey, Reason)> = Vec::new();
        for stretch in self.net.stretches.values().filter(|it| it.is_critical()) {
            let exposure = &stretch.found.allocation.exposure;
            let is_new = all.iter().all(|(key, _)| key != exposure);
            if let Some(reason) = self.net.blocks(exposure).filter(|_| is_new) {
                all.push((exposure.clone(), reason));
            }
        }
        all
    }
    /// For how long a position of it has had no full cover, the longest of them (20).
    pub fn longest_without_cover(&self) -> Duration {
        let stretches = self.net.stretches.values();
        stretches
            .map(|stretch| stretch.lasts)
            .max()
            .unwrap_or_default()
    }
}

impl Net {
    pub(super) fn replay(&mut self, record: &Record, orders: &Orders) {
        self.told.reads(record, orders);
    }

    /// Judges every position by what is so at the end of this step.
    pub(super) fn follow(
        &mut self,
        exits: &[OpenExit],
        protection: &Protection,
        bound: Bound,
        turn: &Turn,
    ) {
        for record in &turn.step.records {
            self.told.reads(record, bound.orders);
        }
        self.told.hears(exits);
        let mut before = std::mem::take(&mut self.stretches);
        for share in bound.trades.ledger.all() {
            let Some(mut found) = without_cover(share, bound, turn) else {
                continue;
            };
            let trade_id = share.id.trade_id;
            let is_told = self.told.has_said(share, bound);
            if is_told && !is_protected(&share.management) {
                continue;
            }
            if !is_told {
                found.waits_for = protection.waits_for(trade_id).cloned();
            }
            let (lasts, untold, has_spoken) = match before.remove(&trade_id) {
                Some(stretch) => {
                    let passed = stretch.passed(turn);
                    let untold = stretch.untold + passed;
                    (stretch.lasts + passed, untold, stretch.has_spoken)
                }
                None => (Duration::ZERO, Duration::ZERO, false),
            };
            // Below the limit nobody was told what it waits for.
            let untold = if is_told || found.waits_for.is_some() && lasts > CRITICAL {
                Duration::ZERO
            } else {
                untold
            };
            let stretch = Stretch {
                found,
                lasts,
                untold,
                judged_at: turn.mono_ns,
                has_spoken: has_spoken || untold > CRITICAL,
            };
            self.stretches.insert(trade_id, stretch);
        }
    }

    /// Why nothing new is bought in a contract whose position has no full cover for too long (16
    /// §7).
    pub(super) fn blocks(&self, exposure: &ExposureKey) -> Option<Reason> {
        let mut stretches = self.stretches.values();
        let is_uncovered =
            |it: &Stretch| it.is_critical() && it.found.allocation.exposure == *exposure;
        let contract = contract_of(exposure)?;
        stretches
            .any(is_uncovered)
            .then(|| unknown(contract.to_string(), "order_unknown"))
    }
}

/// What a test has to see or to plant, and no input shows or does.
#[cfg(test)]
impl Net {
    /// How many are not covered, in each stretch.
    pub(super) fn uncovered(&self) -> Vec<u32> {
        let stretches = self.stretches.values();
        stretches.map(|it| it.found.uncovered).collect()
    }

    pub(super) fn needs_a_word(&self, trade_id: TradeId) -> bool {
        self.told.trades[&trade_id].needs_a_word
    }

    /// Every `protection.gap` is closed. What the owner has read stands.
    pub(super) fn closes_the_gaps(&mut self) {
        self.told.gaps.clear();
    }

    pub(super) fn was_never_told(&mut self, trade_id: TradeId) {
        self.told.of(trade_id).needs_a_word = true;
    }
}

impl Stretch {
    /// After a Resume the time stands still until the journal has what was missing.
    fn passed(&self, turn: &Turn) -> Duration {
        if turn.wiring.is_replaying {
            return Duration::ZERO;
        }
        let passed = turn.mono_ns.0.saturating_sub(self.judged_at.0);
        Duration::from_nanos(u64::try_from(passed).unwrap_or(0))
    }

    fn is_critical(&self) -> bool {
        self.lasts > CRITICAL
    }
}

/// What of a long the engine's sells do not cover. `None`: they cover all of it, or it cannot be
/// sold now.
fn without_cover(share: &Allocation, bound: Bound, turn: &Turn) -> Option<OpenGap> {
    let held = u32::try_from(share.held()).ok().filter(|held| *held > 0)?;
    if is_closed(share, turn) {
        return None;
    }
    let sells = bound.every_sell_of(share);
    let covered = sells.fold(0, |sum: u32, order| {
        sum.saturating_add(cover_of(order, held, &share.management, turn))
    });
    let uncovered = held.saturating_sub(covered);
    (uncovered > 0).then(|| OpenGap {
        allocation: share.id.clone(),
        held,
        uncovered,
        waits_for: None,
    })
}

/// The table of 13 §6.
fn cover_of(order: &Order, held: u32, management: &Management, turn: &Turn) -> u32 {
    if order.is_imported() || order.came_back() {
        return 0;
    }
    let left = match order.state() {
        OrderState::Created if is_believed(order, turn) => order.open_qty(),
        OrderState::Submitting => order.open_qty(),
        OrderState::CancelPending if !is_exit(order) => 0,
        _ => order.working_qty(),
    };
    let is_small = is_the_owners(order.created().purpose) && !closes_by_itself(management);
    let sells_all = is_exit(order) && !is_small;
    if sells_all && left > 0 { held } else { left }
}

/// An order that has not left is believed for `journal.hang_limit_ms` from its record on, by the
/// clock of the wall. A clock that was set back since then gives it nothing.
fn is_believed(order: &Order, turn: &Turn) -> bool {
    let since = turn.ts_ns.0.saturating_sub(order.created_at().0);
    let limit = i64::try_from(turn.wiring.hang_limit.as_nanos()).unwrap_or(i64::MAX);
    (0..limit).contains(&since)
}

impl Told {
    fn reads(&mut self, record: &Record, orders: &Orders) {
        self.follows(record);
        let known = Known {
            order: &|id| facts_of(orders.get(id)?),
            say: &|_| String::new(),
            at: &|_| String::new(),
        };
        for wish in self.policy.wishes(record, &known) {
            match wish {
                Wish::Raise(raise) => self.is_raised(raise),
                Wish::End {
                    key, cause, scope, ..
                } => match scope {
                    AlertScope::Trade(trade_id) if key == GAP => {
                        self.gaps.retain(|(of, open)| {
                            *of != trade_id || cause.is_some_and(|cause| cause != open.as_str())
                        });
                    }
                    AlertScope::Order(order_id) if key == REPLACE_STUCK => {
                        self.stuck.remove(&order_id);
                    }
                    _ => {}
                },
            }
        }
    }

    fn is_raised(&mut self, raise: Raise) {
        match raise.scope {
            AlertScope::Trade(trade_id) if raise.key == GAP => {
                self.gaps
                    .insert((trade_id, raise.state.unwrap_or_default()));
                self.of(trade_id).needs_a_word = false;
            }
            AlertScope::Order(order_id) if raise.key == REPLACE_STUCK => {
                self.stuck.insert(order_id);
            }
            _ => {}
        }
    }

    fn follows(&mut self, record: &Record) {
        match &record.event {
            Event::TradePlanned(planned) => {
                self.of(planned.trade_id).management = Some(planned.management);
            }
            Event::AllocationChanged(changed) => {
                let heard = self.of(changed.allocation.trade_id);
                let open_qty = changed.open_qty.get();
                let before = heard.management.replace(changed.management);
                let is_flat = heard.open_qty > 0 && open_qty <= 0;
                let is_left_alone = before.is_some_and(|it| it != changed.management)
                    && !is_protected(&changed.management);
                heard.open_qty = open_qty;
                if is_flat {
                    heard.needs_a_word = true;
                } else if is_left_alone {
                    // While an exit stands its own alert says so (17 §3).
                    heard.needs_a_word = heard.exits == StandingExits::default();
                }
            }
            Event::ProtectionChanged(changed) => {
                let heard = self.of(changed.allocation.trade_id);
                let before = std::mem::replace(&mut heard.exits, changed.exits);
                let now = changed.exits;
                let is_decided = now.stop.is_some() && now.stop != before.stop
                    || now.flatten && !before.flatten
                    || now.limit_exit.is_some() && now.limit_exit != before.limit_exit;
                let has_ended = now == StandingExits::default() && before != now;
                if is_decided {
                    heard.needs_a_word = true;
                } else if has_ended && heard.open_qty > 0 {
                    // The end of an exit that leaves something says so, and no record has that word.
                    heard.needs_a_word = false;
                }
            }
            _ => {}
        }
    }

    /// The exits have no record that says what they wait for (17 §1).
    fn hears(&mut self, exits: &[OpenExit]) {
        self.not_closed.clear();
        for exit in exits {
            if let Some(why) = &exit.why {
                let trade_id = exit.allocation.trade_id;
                self.not_closed.insert(trade_id, why.is_an_end());
                self.of(trade_id).needs_a_word = false;
            }
        }
    }

    /// Whether the owner knows that this position is not covered (13 §6).
    fn has_said(&self, share: &Allocation, bound: Bound) -> bool {
        let trade_id = share.id.trade_id;
        let of_the_trade = |id: &OrderId| {
            let order = bound.orders.get(*id);
            let chain = bound.trades.chain(trade_id);
            order.is_some_and(|order| chain.contains(&order.created().trade_id))
        };
        // Where the policy protects, a target or a stop follows the end of an exit.
        let still_stands = self.not_closed.get(&trade_id) == Some(&false);
        let is_open = self.gaps.iter().any(|(of, _)| *of == trade_id)
            || still_stands
            || self.stuck.iter().any(of_the_trade);
        if is_open || is_protected(&share.management) {
            return is_open;
        }
        // Without such a change the ticket of the owner says it, or the alert of an imported
        // position or of a late fill.
        let heard = self.trades.get(&trade_id);
        heard.is_none_or(|heard| !heard.needs_a_word)
    }

    fn of(&mut self, trade_id: TradeId) -> &mut Heard {
        self.trades.entry(trade_id).or_default()
    }
}

fn facts_of(order: &Order) -> Option<OrderFacts> {
    let created = order.created();
    Some(OrderFacts {
        trade_id: created.trade_id,
        is_entry: created.purpose == OrderPurpose::Entry,
        side: created.terms.side,
        qty: created.terms.qty.get(),
        exposure: None,
    })
}

//! What the owner is told of a record of the journal, and of an exit that has not closed its position
//! (17 §1, §1a, §3). It is pure: it decides no trade and writes nothing.
//!
//! An alert names an event, which has happened and cannot end, or a state, which stands until a
//! later record ends it. The texts say what did not happen and what the owner can do next, by the
//! rules of 05 §5. An account in them is masked, and nothing in them is a secret.

mod checks;
mod exits;
#[cfg(test)]
mod tests;

pub use checks::{Checked, is_checked, of_a_check};
pub use exits::{OpenExit, of_exits};

use exits::TAKEN_OVER;

use intellect_core::contract::{ExposureKey, Holding};
use intellect_core::enums::{FeedQuality, Side};
use intellect_core::event::{
    AllocationChanged, BrokerFact, ConfigCause, Event, ExecutionConfirmed, ModeChanged,
    OrderCreated, OrderUnknown, ProtectionChanged, ReceiptIssued, ReconcileMismatch, Record,
    ShieldStateChanged, VenueStateChanged,
};
use intellect_core::id::{OrderId, TradeId};
use intellect_core::reason::{Evidence, EvidenceValue, Reason, ReasonCode};
use intellect_core::signal_types::Outcome;
use intellect_core::time::TsNs;
use intellect_core::trading_types::{
    AlertScope, AlertSeverity, CancelCause, ExecutionReport, HaltCause, Management, OrderPurpose,
    OrderState, ProtectionState, ReceiptStatus, RejectClass, ShieldState, StopProtection,
    TradeState, UnknownCause, VenueState,
};
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU32;

/// The three ways of 17 §2. An alert of the first one is stored and shown before the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lane {
    Critical,
    Trade,
    Info,
}

/// A canonical key of 17 §8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub name: &'static str,
    pub severity: AlertSeverity,
    pub lane: Lane,
}

macro_rules! keys {
    ($($constant:ident = $name:literal, $severity:ident, $lane:ident;)+) => {
        $(pub(crate) const $constant: Key = Key {
            name: $name,
            severity: AlertSeverity::$severity,
            lane: Lane::$lane,
        };)+

        const ALL: &[Key] = &[$($constant),+];
    };
}

keys! {
    PLAN_APPROVED = "strategy.trade.plan_approved.v1", Info, Info;
    BELOW_ONE = "risk.size_below_one_contract.v1", Info, Info;
    ENTRY_SUBMITTED = "order.entry.submitted.v1", Info, Trade;
    ENTRY_PARTIAL = "order.entry.partial_fill.v1", Info, Trade;
    ENTRY_FILLED = "order.entry.filled.v1", Info, Trade;
    REJECTED = "order.rejected.v1", Warning, Trade;
    CANCELLED = "order.cancelled.v1", Info, Trade;
    PROTECTED = "order.protection.accepted.v1", Info, Trade;
    EXIT_PARTIAL = "order.exit.partial_fill.v1", Info, Trade;
    EXIT_FILLED = "order.exit.filled.v1", Info, Trade;
    SHIELD = "risk.shield.triggered.v1", Critical, Critical;
    UNKNOWN = "order.submission_unknown.v1", Critical, Critical;
    LATE_FILL = "order.late_fill_after_resolution.v1", Critical, Critical;
    ORPHAN = "order.orphan_intellect.v1", Critical, Critical;
    REPLACE_STUCK = "risk.protection.replace_stuck.v1", Critical, Critical;
    GAP = "risk.protection.coverage_gap.v1", Critical, Critical;
    OVER = "risk.protection.over_coverage.v1", Critical, Critical;
    OVERLAP = "risk.protection.sell_overlap.v1", Critical, Critical;
    NOT_CLOSED = "position.exit_not_closed.v1", Critical, Critical;
    OWNER_AT_EXPIRY = "position.owner_managed_at_expiry.v1", Critical, Critical;
    AFTER_TERMINAL ="trade.cycle.fill_after_terminal.v1", Critical, Critical;
    AFTER_FINAL = "trade.cycle.fill_after_final.v1", Critical, Critical;
    PROVISIONAL = "trade.cycle.provisional_close.v1", Info, Trade;
    FINAL = "trade.cycle.finalized.v1", Info, Trade;
    REVISED = "trade.cycle.corrected.v1", Warning, Trade;
    MISMATCH = "engine.reconciliation.incomplete.v1", Critical, Critical;
    DISCONNECTED = "broker.disconnected.v1", Critical, Critical;
    RECOVERED = "broker.recovered.v1", Info, Critical;
    STALE = "marketdata.stale.v1", Warning, Info;
    LIVE_AGAIN = "marketdata.recovered.v1", Info, Info;
    DRY_RUN = "engine.mode.dry_run_changed.v1", Warning, Info;
    STARTED_SAFE = "engine.mode.started_safe.v1", Info, Info;
    CONFIG = "config.version.activated.v1", Info, Info;
    HALTED = "safety.halted.v1", Critical, Critical;
    RESUMED = "safety.resumed.v1", Info, Critical;
    STOPPED_OPEN = "engine.stop.exposure_open.v1", Critical, Critical;
    DEGRADED = "safety.degraded.v1", Warning, Info;
    FLUSH_LAG = "engine.journal.flush_lag.v1", Critical, Critical;
    LATENCY = "engine.latency.breach.v1", Warning, Critical;
    DOCTOR = "engine.doctor.warning.v1", Warning, Info;
}

/// What one record, or one named state of the engine, asks of the inbox.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wish {
    Raise(Raise),
    /// The state is over.
    End {
        key: Key,
        /// Only the state of this cause. `None`: whatever its cause was.
        cause: Option<&'static str>,
        scope: AlertScope,
        /// Said only when it was open.
        then: Option<Box<Raise>>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raise {
    pub key: Key,
    /// The cause of a state. `None`: it is an event, and each one is an alert of its own.
    pub state: Option<String>,
    pub scope: AlertScope,
    pub text: String,
    /// The quantity it is about. A larger one is worse, so the owner is asked again.
    pub weight: u64,
    /// How much of it is left to the owner. More is worse too, at the same quantity: "it passes by
    /// itself" has become "it does not".
    pub need: u8,
}

/// What the owner is told of an order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderFacts {
    pub trade_id: TradeId,
    pub is_entry: bool,
    pub side: Side,
    pub qty: u32,
    /// `None` for an order on a whole spread.
    pub exposure: Option<ExposureKey>,
}

/// What a text needs and a record does not hold.
pub struct Known<'a> {
    pub order: &'a dyn Fn(OrderId) -> Option<OrderFacts>,
    /// The registered text of a reason.
    pub say: &'a dyn Fn(&Reason) -> String,
    /// A moment as the owner reads it.
    pub at: &'a dyn Fn(TsNs) -> String,
}

/// The way of an alert by its stored key. One that no key of this build has goes first.
pub fn lane_of(key: &str) -> Lane {
    let known = ALL.iter().find(|known| known.name == key);
    known.map_or(Lane::Critical, |known| known.lane)
}

/// Whether the trading core names this state, and no record does. Such a state is over as soon as
/// the core does not name it any more.
pub fn is_named(key: &str, cause: &str) -> bool {
    key == NOT_CLOSED.name || key == OWNER_AT_EXPIRY.name || cause == UNKNOWN_ACCOUNT
}

const UNKNOWN_ACCOUNT: &str = "unknown_account";

/// Whether an open alert is repeated every 60 s (17 §3). What the end of an exit says is sent once.
pub fn is_repeated(key: &str, cause: &str) -> bool {
    [GAP.name, NOT_CLOSED.name].contains(&key) && !exits::is_said_once(cause)
}

/// The two causes of a gap. Each says all that is wrong now, so that no older text stands beside a
/// newer one.
const UNCOVERED: &str = "uncovered";

/// Whether a record can raise a CRITICAL alert, or is what one rests on. Such a one is never dropped
/// for want of room.
pub fn can_be_critical(event: &Event) -> bool {
    match event {
        Event::OrderCreated(created) => created.purpose == OrderPurpose::Unknown,
        Event::TradePlanned(planned) => planned.continuation_of.is_some(),
        Event::ReceiptIssued(receipt) => receipt.status == ReceiptStatus::Void,
        Event::OrderCancelRequested(asked) => {
            matches!(
                asked.cause,
                CancelCause::CameBack | CancelCause::Replacement
            )
        }
        Event::OrderUnknown(_)
        | Event::OrderAcked(_)
        | Event::OrderResolvedOffPlatform(_)
        | Event::ExecutionConfirmed(_)
        | Event::AllocationChanged(_)
        | Event::ProtectionChanged(_)
        | Event::ShieldStateChanged(_)
        | Event::ReconcileMismatch(_)
        | Event::VenueStateChanged(_)
        | Event::ModeChanged(_) => true,
        _ => false,
    }
}

/// What it remembers is of the records before, and only for the words. After a start it is empty,
/// and a text says then what is not known.
#[derive(Debug, Default)]
pub struct AlertPolicy {
    cancels: HashMap<OrderId, CancelCause>,
    /// Why the broker refused a sell.
    refused: HashMap<OrderId, RejectClass>,
    /// Orders that the owner has settled with the broker.
    settled: HashSet<OrderId>,
    shields: HashMap<TradeId, ShieldState>,
    managed: HashMap<TradeId, Management>,
    /// Trades with an exit that is decided.
    exiting: HashSet<TradeId>,
    /// Trades that nothing protects, and whether the gap says so. `false`: an exit ran at the
    /// take-over, so its own alert does.
    bare: HashMap<TradeId, bool>,
}

impl AlertPolicy {
    pub fn wishes(&mut self, record: &Record, known: &Known) -> Vec<Wish> {
        match &record.event {
            Event::DecisionRecorded(decision) => {
                of_outcome(&decision.outcome, known).into_iter().collect()
            }
            Event::OrderCreated(created) if created.purpose == OrderPurpose::Unknown => {
                vec![orphan(created)]
            }
            Event::OrderSubmitted(sent) => self.submitted(sent.order_id, known),
            Event::OrderAcked(acked) => {
                let mut wishes = no_more_unknown(acked.order_id);
                // It works after all, so the word of the owner on it is void (08 T-FSM-255).
                if self.settled.remove(&acked.order_id) {
                    wishes.push(works_after_all(acked.order_id, known));
                }
                wishes
            }
            Event::OrderReplaced(replaced) => no_more_unknown(replaced.order_id),
            Event::OrderNotAccepted(order) => no_more_unknown(order.order_id),
            Event::OrderOwnerAcknowledged(order) => no_more_unknown(order.order_id),
            Event::OrderResolvedOffPlatform(order) => {
                self.settled.insert(order.order_id);
                no_more_unknown(order.order_id)
            }
            Event::OrderUnknown(order) if order.owner_acknowledged => Vec::new(),
            Event::OrderUnknown(order) => self.unknown(order, known),
            Event::OrderRejected(order) => {
                self.refused.insert(order.order_id, order.class);
                let why = (known.say)(&order.reason);
                let text = |what| format!("The broker refused the order to buy {what}. {why}");
                self.entry_ended(order.order_id, REJECTED, text, known)
            }
            Event::OrderNotSent(order) => {
                let why = (known.say)(&order.reason);
                let text = |what| format!("The order to buy {what} was not sent. {why}");
                self.entry_ended(order.order_id, CANCELLED, text, known)
            }
            Event::OrderExpired(order) => {
                let text = |what| {
                    format!(
                        "The order to buy {what} ended with the day at the broker. What had \
                         filled before stays. Nothing to do"
                    )
                };
                self.entry_ended(order.order_id, CANCELLED, text, known)
            }
            Event::OrderCancelRequested(asked) => {
                self.cancels.insert(asked.order_id, asked.cause);
                match asked.cause {
                    CancelCause::CameBack => vec![came_back(asked.order_id, known)],
                    _ => Vec::new(),
                }
            }
            Event::OrderCancelled(order) => {
                let why = by_whom(self.cancels.get(&order.order_id));
                let text = |what| {
                    format!(
                        "The order to buy {what} is cancelled, because {why}. What had filled \
                         before stays. Nothing to do"
                    )
                };
                self.entry_ended(order.order_id, CANCELLED, text, known)
            }
            Event::ExecutionConfirmed(confirmed) => executed(confirmed, known),
            Event::TradePlanned(planned) => {
                self.managed.insert(planned.trade_id, planned.management);
                match planned.continuation_of {
                    Some(earlier) => vec![event(
                        AFTER_FINAL,
                        AlertScope::Trade(earlier),
                        "A fill came in for a trade that was finished already. Its receipt stays \
                         as it was, and the fill is counted in a new trade, which Intellect \
                         protects like every other. Compare the position with the app of your broker"
                            .to_owned(),
                    )],
                    None => Vec::new(),
                }
            }
            Event::AllocationChanged(changed) => vec![self.allocation(changed)],
            Event::TradeStateChanged(changed) => match changed.state {
                // Nothing of it is open or can fill any more, or nothing can be sold.
                TradeState::FlatPendingFinal
                | TradeState::ExpiryPendingSettlement
                | TradeState::ClosedFinal
                | TradeState::Abandoned(_) => {
                    let scope = AlertScope::Trade(changed.trade_id);
                    vec![end_of(GAP, TAKEN_OVER, scope)]
                }
                _ => Vec::new(),
            },
            Event::ProtectionChanged(changed) => self.protection(changed, known),
            Event::ShieldStateChanged(changed) => self.shield(changed),
            Event::ReceiptIssued(receipt) => vec![receipt_text(receipt)],
            Event::ReconcileMismatch(found) => vec![mismatch(found)],
            Event::ReconcileResolved(resolved) => {
                vec![end(
                    MISMATCH,
                    AlertScope::Exposure(resolved.exposure.clone()),
                )]
            }
            Event::VenueStateChanged(changed) => venue(*changed).into_iter().collect(),
            Event::FeedQualityChanged(changed) => {
                let scope = AlertScope::Instrument(changed.instrument);
                let name = changed.instrument;
                match changed.to {
                    FeedQuality::Stale | FeedQuality::Down => vec![state(
                        STALE,
                        "stale",
                        scope,
                        format!(
                            "No fresh prices of {name} arrive. No new trade is opened by old \
                             prices. The loss limit of an open position can act late, so watch \
                             open positions until prices arrive again"
                        ),
                        0,
                    )],
                    FeedQuality::Live => {
                        let text = format!("Fresh prices of {name} arrive again. Nothing to do");
                        vec![end_with(
                            STALE,
                            scope.clone(),
                            raise(LIVE_AGAIN, scope, text),
                        )]
                    }
                    FeedQuality::Warming | FeedQuality::Recovering => Vec::new(),
                }
            }
            Event::ModeChanged(changed) => mode(changed),
            Event::ConfigVersionApplied(applied) => {
                let how = match applied.cause {
                    // The first start of all. The owner has chosen nothing yet.
                    ConfigCause::Defaults => return Vec::new(),
                    ConfigCause::OwnerEdit => "Your changed settings are stored",
                    ConfigCause::Update => "The update has fitted your settings to this version",
                    ConfigCause::Rollback => "You went back to earlier settings",
                    ConfigCause::Import => "The imported settings are stored",
                };
                let number = applied.number;
                let text = format!(
                    "{how} as version {number}. A value that waits for something takes effect \
                     later, and the Config page says for what. Nothing to do"
                );
                vec![event(CONFIG, AlertScope::Platform, text)]
            }
            _ => Vec::new(),
        }
    }

    fn submitted(&self, order_id: OrderId, known: &Known) -> Vec<Wish> {
        let Some(order) = (known.order)(order_id).filter(|order| order.is_entry) else {
            return Vec::new();
        };
        let what = named(order.exposure.as_ref());
        let text = format!(
            "An order to buy {what} went to the broker. That is no fill: nothing is known to have \
             been bought yet. Nothing to do"
        );
        vec![event(ENTRY_SUBMITTED, AlertScope::Order(order_id), text)]
    }

    /// The end of a sell is told by what it leaves uncovered.
    fn entry_ended(
        &mut self,
        order_id: OrderId,
        key: Key,
        text: impl FnOnce(String) -> String,
        known: &Known,
    ) -> Vec<Wish> {
        self.cancels.remove(&order_id);
        let mut wishes = no_more_unknown(order_id);
        if let Some(order) = (known.order)(order_id).filter(|order| order.is_entry) {
            let text = text(named(order.exposure.as_ref()));
            wishes.push(event(key, AlertScope::Order(order_id), text));
        }
        wishes
    }

    /// A record that only moves the highest price says the same state again.
    fn shield(&mut self, changed: &ShieldStateChanged) -> Vec<Wish> {
        if self.shields.insert(changed.trade_id, changed.state) == Some(changed.state) {
            return Vec::new();
        }
        let what = match changed.state {
            // It waits longer, and nothing is asked of the broker.
            ShieldState::Armed | ShieldState::Extended => return Vec::new(),
            ShieldState::TimeStopGreen => {
                "The planned time of this trade is up, and it stands at a profit. Its sell order \
                 is moved to keep a part of that profit"
            }
            ShieldState::TimeStopRed => {
                "The planned time of this trade is up, and it stands at a loss. Its sell order is \
                 moved closer to the price"
            }
            ShieldState::SoftStopDone => {
                "This trade has lost as much as its first loss limit allows. Its sell order is \
                 moved down to get out sooner"
            }
            ShieldState::ExtensionLossDone => {
                "This trade fell to a loss in its extra time. Its sell order is moved down to get \
                 out sooner"
            }
            ShieldState::Exiting => {
                "A stop of this trade was reached, and Intellect tries to sell the position now"
            }
        };
        let text = format!(
            "{what}. That is a request: nothing is known to have been sold by it. Look at the \
             trade on the Positions page"
        );
        vec![event(SHIELD, AlertScope::Trade(changed.trade_id), text)]
    }

    /// Under "You manage" without a target nothing sells the position, whatever protected it before
    /// (T-FSM-270). While nothing is open, the entry can still fill. It is told when the owner takes
    /// the position over and when the entry fills again after the position was flat (T-FSM-135). Of
    /// the first fill of a trade that began so, the ticket has told it (13 §6).
    fn allocation(&mut self, changed: &AllocationChanged) -> Wish {
        let trade_id = changed.allocation.trade_id;
        let before = self.managed.insert(trade_id, changed.management);
        let scope = AlertScope::Trade(trade_id);
        let what = named(Some(&changed.allocation.exposure));
        let open = u64::try_from(changed.open_qty.get()).unwrap_or(0);
        let is_decided = changed.execution.is_none() && before != Some(changed.management);
        let is_bare = matches!(
            changed.management,
            Management::UserManaged { target_pct: None }
        );
        let has_exit = self.exiting.contains(&trade_id);
        if !is_bare {
            self.bare.remove(&trade_id);
        } else if is_decided {
            self.bare.insert(trade_id, !has_exit);
        } else if open == 0 && changed.execution.is_some() {
            self.bare.entry(trade_id).or_insert(true);
        }
        let is_told_here = !has_exit && self.bare.get(&trade_id) == Some(&true);
        let text = if !is_told_here || open == 0 && !is_decided {
            return end_of(GAP, TAKEN_OVER, scope);
        } else if open == 0 {
            format!(
                "You manage the trade in {what} now. Nothing of it is open, but when its order to \
                 buy still fills, no stop and no target protects what was bought. Cancel that order \
                 on the Positions page, or let Intellect manage the trade again there"
            )
        } else {
            format!(
                "You manage the position in {what} now, and Intellect sells nothing of it by \
                 itself: no stop and no target protects the {open} that are open. Sell them \
                 yourself on the Positions page, or let Intellect manage the position again there"
            )
        };
        state(GAP, TAKEN_OVER, scope, text, open)
    }

    /// `None`: the records since the start do not say it.
    fn has_a_stop(&self, trade_id: TradeId) -> Option<bool> {
        match self.managed.get(&trade_id) {
            Some(Management::UserManaged { .. } | Management::Unresolved) => Some(false),
            _ => self.shields.get(&trade_id).map(|_| true),
        }
    }

    fn unknown(&self, order: &OrderUnknown, known: &Known) -> Vec<Wish> {
        let (order_id, counted) = (order.order_id, order.counted_qty);
        let mut wishes = vec![unknown(order_id, counted, known)];
        let is_replaced = self.cancels.get(&order_id) == Some(&CancelCause::Replacement);
        // T-FSM-149.
        if is_replaced && order.cause == UnknownCause::CancelUnanswered {
            let facts = (known.order)(order_id);
            let what = named(facts.as_ref().and_then(|order| order.exposure.as_ref()));
            let text = format!(
                "The sell order for {what} was to be replaced by a new one, and the broker has not \
                 confirmed in time that the old one is cancelled. The new one waits for that, so \
                 do not count on a sell order for this position. Look at the orders in the app of \
                 your broker"
            );
            let scope = AlertScope::Order(order_id);
            wishes.push(state(REPLACE_STUCK, "unknown", scope, text, counted.into()));
        }
        wishes
    }

    fn protection(&mut self, changed: &ProtectionChanged, known: &Known) -> Vec<Wish> {
        let trade_id = changed.allocation.trade_id;
        if changed.state == ProtectionState::ExitMode {
            self.exiting.insert(trade_id);
        } else {
            self.exiting.remove(&trade_id);
        }
        let scope = AlertScope::Trade(trade_id);
        let what = named(Some(&changed.allocation.exposure));
        let (held, sells) = (changed.required_qty, changed.working_qty);
        let bare = held.saturating_sub(sells);
        let stop = self.has_a_stop(trade_id);
        let stop_is_missing = stop != Some(true);
        let gap = |need: u8, why: String| {
            let stop = match stop {
                Some(true) => "The loss limit of this trade is set and goes on watching the price",
                Some(false) => "No loss limit watches this trade",
                None => "Whether a loss limit watches this trade is not known",
            };
            let text = format!(
                "{bare} of {held} {what} have no sell order that protects them. {why}. {stop}. \
                 Look at the position on the Positions page now"
            );
            Wish::Raise(Raise {
                state: Some(UNCOVERED.to_owned()),
                weight: bare.into(),
                // Without a stop each of them is worse.
                need: 2 * need + u8::from(stop_is_missing),
                ..raise(GAP, scope.clone(), text)
            })
        };
        let mut wishes = match &changed.state {
            ProtectionState::Covered => {
                let text = format!(
                    "A sell order for {sells} {what} rests at the broker. It has not filled. \
                     Nothing to do"
                );
                vec![
                    end_of(GAP, UNCOVERED, scope.clone()),
                    event(PROTECTED, scope.clone(), text),
                ]
            }
            ProtectionState::None => vec![end_of(GAP, UNCOVERED, scope.clone())],
            ProtectionState::Gap { waits_for: None } => vec![gap(
                0,
                "Intellect places the missing sell order by itself".to_owned(),
            )],
            ProtectionState::Gap {
                waits_for: Some(reason),
            } => {
                // The next open ends it, and nothing that the owner does.
                let passes = reason.code == ReasonCode::SessionClosed;
                vec![gap(if passes { 1 } else { 2 }, (known.say)(reason))]
            }
            ProtectionState::SlowRetry { after, next_try } => {
                let next = next_try.map_or_else(|| "—".to_owned(), |at| (known.at)(at));
                let why = match self.refused.get(after) {
                    Some(RejectClass::Temporary) => {
                        "The broker refused it several times, for a reason that can pass"
                    }
                    Some(RejectClass::Permanent) => "The broker refused it for good",
                    Some(RejectClass::Unclassified) => {
                        "The broker refused it several times, and Intellect does not know whether \
                         the reason can pass"
                    }
                    None => "Several tries have failed, and the class of the failure is not known",
                };
                vec![gap(3, format!("{why}. The next try: {next}"))]
            }
            ProtectionState::CannotPlace { .. } => vec![gap(
                4,
                "The broker refuses such an order for good, and Intellect does not try it again. \
                 You can sell at a price of your own"
                    .to_owned(),
            )],
            ProtectionState::Obligated { .. }
            | ProtectionState::Placing
            | ProtectionState::Replacing
            | ProtectionState::OverlapDetected => Vec::new(),
            // From here on the exit tells what it cannot do, and never both.
            ProtectionState::ExitMode => vec![end_of(GAP, TAKEN_OVER, scope.clone())],
        };
        wishes.extend(overlap(changed.overlap.as_ref(), &what, &scope));
        wishes
    }
}

pub(crate) fn raise(key: Key, scope: AlertScope, text: String) -> Raise {
    Raise {
        key,
        state: None,
        scope,
        text,
        weight: 0,
        need: 0,
    }
}

fn event(key: Key, scope: AlertScope, text: String) -> Wish {
    Wish::Raise(raise(key, scope, text))
}

fn state(key: Key, cause: &str, scope: AlertScope, text: String, weight: u64) -> Wish {
    Wish::Raise(Raise {
        state: Some(cause.to_owned()),
        weight,
        ..raise(key, scope, text)
    })
}

fn end(key: Key, scope: AlertScope) -> Wish {
    let (cause, then) = (None, None);
    Wish::End {
        key,
        cause,
        scope,
        then,
    }
}

fn end_of(key: Key, cause: &'static str, scope: AlertScope) -> Wish {
    let (cause, then) = (Some(cause), None);
    Wish::End {
        key,
        cause,
        scope,
        then,
    }
}

fn end_with(key: Key, scope: AlertScope, then: Raise) -> Wish {
    let (cause, then) = (None, Some(Box::new(then)));
    Wish::End {
        key,
        cause,
        scope,
        then,
    }
}

/// The platform is halted by this. The engine asks for it also at a start, where no new record says
/// so.
pub fn halted_by(cause: HaltCause) -> Raise {
    let what = match cause {
        HaltCause::JournalAppendFailures => {
            "Intellect cannot store what it does. Look whether the disk of this computer is full"
        }
        HaltCause::DatabaseIntegrity => {
            "The stored data of Intellect did not pass a check, so records can be wrong or missing"
        }
        HaltCause::EngineHeartbeatAge => {
            "The part of Intellect that trades stood still or has ended, so stops may not run"
        }
        HaltCause::LedgerUnbalancedEntries => {
            "The books of Intellect did not balance, so its figures can be wrong"
        }
    };
    Raise {
        state: Some(cause.to_string()),
        ..raise(
            HALTED,
            AlertScope::Platform,
            format!(
                "Intellect is halted and opens no new trade. {what}. Compare your positions with \
                 the app of your broker. It does not end by itself: when you have found the cause, \
                 press Resume"
            ),
        )
    }
}

/// A broker reported about an account that this engine does not have. No record holds that.
pub fn of_a_stranger(account: &intellect_core::scope::AccountRef) -> Raise {
    Raise {
        state: Some(UNKNOWN_ACCOUNT.to_owned()),
        ..raise(
            MISMATCH,
            AlertScope::Account(account.clone()),
            format!(
                "Your broker reported about the account {account}, which Intellect does not trade. \
                 Nothing of the report was counted, and Intellect protects nothing there. If \
                 something is open in that account, look after it in the app of your broker"
            ),
        )
    }
}

/// `SPXW 5900 C of 2026-11-12`.
pub(crate) fn named(exposure: Option<&ExposureKey>) -> String {
    match exposure.map(|exposure| &exposure.holding) {
        Some(Holding::Contract(contract)) => {
            let text = contract.to_string();
            let strike = text.rsplit(':').nth(1).unwrap_or_default().to_owned();
            let (class, right) = (contract.class(), contract.right());
            let day = contract.expiry().to_string();
            let part = |digits| day.get(digits).unwrap_or_default();
            let (year, month, day) = (part(0..4), part(4..6), part(6..8));
            format!("{class} {strike} {right} of {year}-{month}-{day}")
        }
        Some(Holding::DeliveredStock(underlying)) => format!("shares of {underlying}"),
        None => "a spread".to_owned(),
    }
}

fn of_outcome(outcome: &Outcome, known: &Known) -> Option<Wish> {
    match outcome {
        Outcome::Approved => Some(event(
            PLAN_APPROVED,
            AlertScope::Platform,
            "A setup passed every check, and its order is made now. That is no fill, and the order \
             can still be stopped before it is sent. Nothing to do"
                .to_owned(),
        )),
        Outcome::NoTrade(reason) if reason.code == ReasonCode::SizeBelowOneContract => {
            Some(event(BELOW_ONE, AlertScope::Platform, (known.say)(reason)))
        }
        // They are on the page of the decisions. A list of them all is a digest (17 §2).
        Outcome::NoTrade(_) | Outcome::Suppressed(_) => None,
    }
}

fn no_more_unknown(order_id: OrderId) -> Vec<Wish> {
    let keys = [UNKNOWN, REPLACE_STUCK];
    let ends = keys.map(|key| end(key, AlertScope::Order(order_id)));
    ends.into()
}

/// A venue order with the mark of Intellect that no record knew (ADR-0011 §6). The record that was
/// made for it says what it is.
fn orphan(created: &OrderCreated) -> Wish {
    let what = named(Some(&ExposureKey {
        account: created.account.clone(),
        holding: Holding::Contract(created.contract.contract_id.clone()),
    }));
    let side = match created.terms.side {
        Side::Buy => "buy",
        Side::Sell => "sell",
    };
    let number = created.identity.native_order_id.as_ref();
    let number = number.map_or_else(|| "—".to_owned(), ToString::to_string);
    let text = format!(
        "An order to {side} {} {what} works at the broker. It has the mark of Intellect, and \
         Intellect has no record that it sent it. Its number at the broker: {number}. Nothing new \
         is bought in this contract while it can fill. If you do not want it, cancel it in the app \
         of your broker",
        created.terms.qty
    );
    event(ORPHAN, AlertScope::Order(created.order_id), text)
}

fn unknown(order_id: OrderId, counted_qty: u32, known: &Known) -> Wish {
    let order = (known.order)(order_id);
    let what = named(order.as_ref().and_then(|order| order.exposure.as_ref()));
    let is_sell = order.is_some_and(|order| order.side == Side::Sell);
    let text = if is_sell {
        format!(
            "Nobody knows what became of a sell order for {what}. It can still fill, so Intellect \
             places no second sell beside it until that is known. The position can be without a \
             stop for that time, and when you hold nothing any more, the order can still fill and \
             leave the account short. Look at the orders in the app of your broker"
        )
    } else {
        format!(
            "Nobody knows what became of an order for {what}. It can still fill. Intellect asks \
             the broker again and again, and sends it no second time. Look at the orders in the \
             app of your broker"
        )
    };
    let scope = AlertScope::Order(order_id);
    state(UNKNOWN, "unknown", scope, text, counted_qty.into())
}

fn came_back(order_id: OrderId, known: &Known) -> Wish {
    let order = (known.order)(order_id);
    let what = named(order.as_ref().and_then(|order| order.exposure.as_ref()));
    let text = format!(
        "An order for {what} works at the broker again, after it had ended. Intellect cancels it, \
         and until the broker confirms that, it can fill. Look at the orders in the app of your \
         broker"
    );
    event(LATE_FILL, AlertScope::Order(order_id), text)
}

fn works_after_all(order_id: OrderId, known: &Known) -> Wish {
    let order = (known.order)(order_id);
    let what = named(order.as_ref().and_then(|order| order.exposure.as_ref()));
    let text = format!(
        "An order for {what} that you had settled with your broker works there after all, so it \
         can fill. Intellect counts it as an open order again. Look at the orders in the app of \
         your broker, and cancel it on the Positions page if you do not want it"
    );
    event(LATE_FILL, AlertScope::Order(order_id), text)
}

fn by_whom(cause: Option<&CancelCause>) -> &'static str {
    match cause {
        Some(CancelCause::Owner | CancelCause::OwnerTakesOver { .. }) => "you cancelled it",
        Some(CancelCause::EntryTimeout) => "it did not fill in the time that its strategy gives it",
        Some(CancelCause::KillSwitch) => "the kill switch is engaged",
        Some(CancelCause::TradeWindowClosed) => "it is too late in the day to buy",
        Some(CancelCause::PlatformStopping) => "Intellect was about to stop",
        Some(CancelCause::StrategyNotActive) => "its strategy does not run any more",
        Some(CancelCause::EntryRemainder) => "the position was sold again before all was bought",
        Some(CancelCause::CameBack) => "it had come back after its end",
        Some(CancelCause::Replacement | CancelCause::StopLadder | CancelCause::ExcessRule) => {
            "another order came in its place"
        }
        None => "the broker ended it, or it was asked for before the last start",
    }
}

fn executed(confirmed: &ExecutionConfirmed, known: &Known) -> Vec<Wish> {
    match &confirmed.fact {
        BrokerFact::Fill { execution, order } => {
            let mut wishes = Vec::new();
            let is_unknown = matches!(
                order.state,
                OrderState::Unknown(_) | OrderState::UnknownOwnerAcknowledged
            );
            if !is_unknown {
                wishes.extend(no_more_unknown(order.order_id));
            }
            let has_ended = matches!(
                order.state,
                OrderState::Rejected(_)
                    | OrderState::Cancelled
                    | OrderState::Expired
                    | OrderState::NotSent
                    | OrderState::NotAccepted
                    | OrderState::OffPlatformResolved
            );
            let scope = AlertScope::Order(order.order_id);
            let what = fill_text(execution);
            let done = order.state == OrderState::Filled;
            let filled = order.filled_qty;
            if has_ended {
                let text = format!(
                    "{what}, after the order had ended. The fill counts in its trade. Compare the \
                     position with the app of your broker"
                );
                wishes.push(event(LATE_FILL, scope.clone(), text));
            }
            let known = (known.order)(order.order_id);
            let so_far = known.as_ref().map_or_else(
                || {
                    "Intellect cannot read now which order that was. Look at the trade on the \
                     Positions page"
                        .to_owned()
                },
                |order| {
                    let of = order.qty.max(filled);
                    format!(
                        "That makes {filled} of {of}, and {} have not filled. Nothing to do",
                        of - filled
                    )
                },
            );
            // Intellect sells only to close, so the side says it for an order that cannot be read.
            let is_buy = execution.side == Side::Buy;
            let is_entry = known.map_or(is_buy, |order| order.is_entry);
            let (key, rest) = match (is_entry, done) {
                (true, true) => (ENTRY_FILLED, "The order is filled. Nothing to do".into()),
                (true, false) => (ENTRY_PARTIAL, so_far),
                (false, true) => (
                    EXIT_FILLED,
                    "The order is filled. What is left of it after the fees follows with the \
                     receipt"
                        .to_owned(),
                ),
                (false, false) => (EXIT_PARTIAL, so_far),
            };
            wishes.push(event(key, scope, format!("{what}. {rest}")));
            wishes
        }
        BrokerFact::Unmatched(execution) if confirmed.trade_id.is_none() => {
            let what = fill_text(execution);
            let text = format!(
                "{what} at the broker, and not by Intellect. More than one of your trades holds \
                 it, or none does, so it is counted in none. Say on the Positions page which trade \
                 it was: until then an exit there can wait"
            );
            vec![event(MISMATCH, AlertScope::Platform, text)]
        }
        BrokerFact::Unmatched(_) | BrokerFact::Expiry { .. } => Vec::new(),
    }
}

fn fill_text(execution: &ExecutionReport) -> String {
    let what = match &execution.contract.holding {
        Some(Holding::Contract(contract)) => named(Some(&ExposureKey {
            account: execution.key.account().clone(),
            holding: Holding::Contract(contract.clone()),
        })),
        Some(Holding::DeliveredStock(underlying)) => format!("shares of {underlying}"),
        None => "something that Intellect does not trade".to_owned(),
    };
    let done = match execution.side {
        Side::Buy => "bought",
        Side::Sell => "sold",
    };
    format!("{} {what} were {done} at {}", execution.qty, execution.px)
}

/// One sell alone above the long is `protection.over`, and more of them are `sell_overlap`.
fn overlap(found: Option<&Reason>, what: &str, scope: &AlertScope) -> Vec<Wish> {
    let sells = found.and_then(|reason| match reason.evidence.get("sells") {
        Some(EvidenceValue::Items(sells)) => Some(sells),
        _ => None,
    });
    let Some(sells) = sells else {
        return vec![end(OVER, scope.clone()), end(OVERLAP, scope.clone())];
    };
    let held = found.and_then(|reason| match reason.evidence.get("long_qty") {
        Some(EvidenceValue::Integer(held)) => Some(*held),
        _ => None,
    });
    let (listed, total) = listed(sells);
    // Less held under the same sells is worse. Without a figure nothing counts as held.
    let long = held.map_or(0, |held| u64::try_from(held).unwrap_or(0));
    let excess = total.saturating_sub(long);
    let held = held.map_or_else(|| "—".to_owned(), |held| held.to_string());
    let text = format!(
        "The sells of {what} that can still fill are for {total}, and you hold {held}: {listed}. \
         Intellect cancels those of its own that are too many. One that fills before its cancel \
         leaves the account short. Look at the orders in the app of your broker, and cancel there \
         a sell that is your own and that you do not want"
    );
    let (key, other) = if sells.len() > 1 {
        (OVERLAP, OVER)
    } else {
        (OVER, OVERLAP)
    };
    vec![
        end(other, scope.clone()),
        state(key, "too_many_sells", scope.clone(), text, excess),
    ]
}

/// The sells of an evidence in words, and what they are for together.
fn listed(sells: &[Evidence]) -> (String, u64) {
    let mut total = 0_u64;
    let listed = sells.iter().map(|sell| {
        let order = match sell.get("order") {
            Some(EvidenceValue::Text(order)) => order.as_str(),
            _ => "—",
        };
        let qty = match sell.get("qty") {
            Some(EvidenceValue::Integer(qty)) => u64::try_from(*qty).unwrap_or(0),
            _ => 0,
        };
        total = total.saturating_add(qty);
        format!("{order} for {qty}")
    });
    let listed: Vec<_> = listed.collect();
    (listed.join(", "), total)
}

fn receipt_text(receipt: &ReceiptIssued) -> Wish {
    let net = |figures: &intellect_core::trading_types::ReceiptFigures| {
        let net = figures.net;
        format!("{} {}", net.amount_text(), net.currency())
    };
    let now = net(&receipt.figures);
    let (key, text) = match &receipt.status {
        ReceiptStatus::Provisional => (
            PROVISIONAL,
            format!(
                "The trade is closed. Its result after fees is {now} for now, because fees can \
                 still change. Nothing to do"
            ),
        ),
        ReceiptStatus::Final => (
            FINAL,
            format!("The trade is finished. Its result after fees is {now}. Nothing to do"),
        ),
        ReceiptStatus::Void => (
            AFTER_TERMINAL,
            "A fill came in for an order that had ended, so a trade that was closed is open again. \
             The result shown before does not count any more. Compare the position with the app of \
             your broker"
                .to_owned(),
        ),
        ReceiptStatus::Revised { before, .. } => (
            REVISED,
            format!(
                "The broker corrected a finished trade. Its result after fees is {now} now and was \
                 {} before. The earlier receipt stays as it was. Compare the two on the page of \
                 the trade",
                net(before)
            ),
        ),
    };
    event(key, AlertScope::Trade(receipt.trade_id), text)
}

fn mismatch(found: &ReconcileMismatch) -> Wish {
    let what = named(Some(&found.exposure));
    let shown = found.broker_qty.map_or_else(
        || "has not said what it holds".to_owned(),
        |qty| format!("shows {qty}"),
    );
    let broker = found.broker_qty.map_or(0, |qty| qty.get());
    let differs = broker.abs_diff(found.ledger_qty.get());
    let text = format!(
        "Your broker {shown} of {what} in the account {}, and Intellect counts {}. Until the two \
         agree nothing new is bought there, and no more is sold than both leave. Compare the \
         contract with the app of your broker",
        found.exposure.account, found.ledger_qty
    );
    // What Intellect holds and the broker does not can be sold twice.
    let is_less = found.broker_qty.is_some_and(|qty| qty < found.ledger_qty);
    Wish::Raise(Raise {
        state: Some("mismatch".to_owned()),
        weight: differs,
        need: u8::from(is_less),
        ..raise(MISMATCH, AlertScope::Exposure(found.exposure.clone()), text)
    })
}

fn venue(VenueStateChanged { venue, state: now }: VenueStateChanged) -> Option<Wish> {
    let scope = AlertScope::Venue(venue);
    let lost = |why| {
        format!(
            "Intellect has lost {venue}. It cannot sell there now, and orders that rest at the \
             broker stay there. {why}. To close a position now, use the app of your broker"
        )
    };
    let (need, text) = match now {
        VenueState::Disconnected {
            sign_in_refused: true,
        } => (
            2,
            lost("The broker refused the sign-in. Check it in Config, under Connect"),
        ),
        VenueState::Disconnected { .. } | VenueState::Down => (
            1,
            lost(
                "Intellect connects again by itself. If it stays, look whether the program of your \
                 broker runs and whether this computer is online",
            ),
        ),
        VenueState::Degraded => (
            0,
            format!(
                "The connection to {venue} stands, but not everything arrives over it. No new \
                 trade is opened there, and an exit can be late. If it stays, start the program of \
                 your broker again. To close a position now, use the app of your broker"
            ),
        ),
        VenueState::Ready => {
            let text = format!(
                "The connection to {venue} is back, and its orders and positions were compared. \
                 Nothing to do"
            );
            let then = raise(RECOVERED, scope.clone(), text);
            return Some(end_with(DISCONNECTED, scope, then));
        }
        VenueState::Connecting
        | VenueState::Authenticated
        | VenueState::Syncing
        | VenueState::ProtectionSweep => return None,
    };
    Some(Wish::Raise(Raise {
        state: Some("not_ready".to_owned()),
        need,
        ..raise(DISCONNECTED, scope, text)
    }))
}

fn mode(changed: &ModeChanged) -> Vec<Wish> {
    let platform = AlertScope::Platform;
    match changed {
        ModeChanged::Halted(cause) => vec![Wish::Raise(halted_by(*cause))],
        ModeChanged::Resume => vec![
            end(HALTED, platform.clone()),
            event(
                RESUMED,
                platform,
                "You ended the halt. New trades are possible again where nothing else blocks them: \
                 the Dashboard names what still does"
                    .to_owned(),
            ),
        ],
        ModeChanged::DryRun { environment, on } => {
            let now = if *on {
                "on. Trades are only simulated there, and nothing goes to the broker"
            } else {
                "off. From now on trades go to the account at the broker"
            };
            let text = format!("Dry Run for {environment} is {now}");
            vec![event(DRY_RUN, platform, text)]
        }
        ModeChanged::StartSafe => vec![event(
            STARTED_SAFE,
            platform,
            "Intellect started safely: Dry Run for live trading is on, so no strategy trades with \
             real money. To change that, use Go Live"
                .to_owned(),
        )],
        ModeChanged::PlannedStop { positions, orders } => {
            let is_open = |it: &StopProtection| *it != StopProtection::AwaitsSettlement;
            let positions = positions.iter().filter(|it| is_open(&it.protection));
            let positions = positions.map(|it| {
                let what = named(Some(&it.position));
                let rests = match it.protection {
                    StopProtection::AtBroker => "a sell order for all of it rests at the broker",
                    StopProtection::WithEngine => "it was simulated and ended with the app",
                    _ => "unprotected",
                };
                format!("{} {what} ({rests})", it.qty)
            });
            let orders = orders.iter().map(|it| {
                let what = named(Some(&ExposureKey {
                    account: it.account.clone(),
                    holding: Holding::Contract(it.contract.clone()),
                }));
                let qty: NonZeroU32 = it.open_qty;
                format!("an order for {qty} {what} that can still fill")
            });
            let open: Vec<_> = positions.chain(orders).collect();
            if open.is_empty() {
                return Vec::new();
            }
            let open = open.join("; ");
            let text = format!(
                "Intellect was stopped while something was open: {open}. No stop of Intellect ran \
                 from then on. Compare your positions with the app of your broker"
            );
            vec![event(STOPPED_OPEN, platform, text)]
        }
        ModeChanged::GoLive { .. }
        | ModeChanged::NoPaperAccount
        | ModeChanged::ManualRoute { .. }
        | ModeChanged::Environment(_)
        | ModeChanged::KillSwitch { .. }
        | ModeChanged::UnplannedStopFound { .. } => Vec::new(),
    }
}

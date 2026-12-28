//! What the owner is told of an exit that has not closed its position, of a position that is not
//! covered although nothing has said why, and of an account that this engine does not have. The
//! trading core names these states, because no record holds them (17 §3).

use super::{GAP, Known, MISMATCH, NOT_CLOSED, OWNER_AT_EXPIRY, Raise, named, raise};
pub use crate::account::OpenExit;
use crate::account::{NotClosed, OpenGap};
use intellect_core::id::{OrderId, canonical_text};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::AccountRef;
use intellect_core::trading_types::{AlertScope, StopExit};

pub(super) const TAKEN_OVER: &str = "taken_over";
const OWNERS_ENDED: &str = "owners_order_ended";
const SESSION_CLOSED: &str = "session_closed";
const LIMIT_DROPPED: &str = "limit_exit_dropped";
const FLATTEN_DROPPED: &str = "flatten_dropped";

/// The end of an exit says it, and not something that still stands in the way (17 §3).
pub(super) fn is_said_once(cause: &str) -> bool {
    [
        TAKEN_OVER,
        OWNERS_ENDED,
        SESSION_CLOSED,
        LIMIT_DROPPED,
        FLATTEN_DROPPED,
    ]
    .contains(&cause)
}

/// Every state that stands now. One that is missing from the next list is over.
pub fn of_exits(open: &[OpenExit], known: &Known) -> Vec<Raise> {
    let mut found = Vec::new();
    for exit in open {
        let what = named(Some(&exit.allocation.exposure));
        let what = format!("{} {what}", exit.held);
        let scope = AlertScope::Trade(exit.allocation.trade_id);
        if let Some(why) = &exit.why {
            let (cause, text) = of_one(why, &what, known);
            found.push(Raise {
                state: Some(cause),
                weight: match why {
                    NotClosed::Uncovered(count) => u64::from(*count),
                    _ => exit.held,
                },
                // Then even the owner's own order may be gone.
                need: u8::from(matches!(why, NotClosed::TakenOver { can_end: true })),
                ..raise(NOT_CLOSED, scope.clone(), text)
            });
        }
        if exit.is_left_to_the_owner {
            let text = format!(
                "{what} are close to their last trading minute, and Intellect does not sell them, \
                 because you manage this position. An option on SPY or QQQ that is in the money \
                 can be exercised, and you hold shares then. Sell it on the Positions page if you \
                 do not want that"
            );
            found.push(Raise {
                state: Some("left_to_the_owner".to_owned()),
                weight: exit.held,
                ..raise(OWNER_AT_EXPIRY, scope, text)
            });
        }
    }
    found
}

/// Whether the trading core names this state, and no record does. Such a state is over as soon as
/// the core does not name it any more.
pub fn is_named(key: &str, cause: &str) -> bool {
    [NOT_CLOSED.name, OWNER_AT_EXPIRY.name].contains(&key)
        || [UNKNOWN_ACCOUNT, UNEXPLAINED, WAITS].contains(&cause)
}

const UNKNOWN_ACCOUNT: &str = "unknown_account";

/// A broker reported about an account that this engine does not have. No record holds that.
pub fn of_a_stranger(account: &AccountRef) -> Raise {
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

/// The causes of the alerts of the net. No record raises or ends them.
const UNEXPLAINED: &str = "unexplained";
const WAITS: &str = "obligation_waits";

/// The alert of the net (13 §6), or of an obligation that has waited past the critical limit
/// (17 §3).
pub fn of_gap(found: &OpenGap, known: &Known) -> Raise {
    let OpenGap {
        allocation,
        held,
        uncovered,
        waits_for,
    } = found;
    let what = named(Some(&allocation.exposure));
    let (cause, text) = match waits_for {
        Some(reason) => (
            WAITS,
            format!(
                "{uncovered} of {held} {what} have had no sell order that protects them for more \
                 than 2 seconds. {}. Intellect places it by itself as soon as that is over, and \
                 opens no new trade in this contract before. Look at the position on the Positions \
                 page now",
                (known.say)(reason)
            ),
        ),
        None => (
            UNEXPLAINED,
            format!(
                "{uncovered} of {held} {what} are not covered by a sell order, and no alert has \
                 said why. That is a fault of Intellect. It sends no order because of this, and it \
                 opens no new trade in this contract until the position is covered. Look at the \
                 orders in the app of your broker, and sell there if you do not want to wait"
            ),
        ),
    };
    Raise {
        state: Some(cause.to_owned()),
        weight: (*uncovered).into(),
        ..raise(GAP, AlertScope::Trade(allocation.trade_id), text)
    }
}

fn of_one(why: &NotClosed, what: &str, known: &Known) -> (String, String) {
    let open = format!("{what} are still open, although their exit was decided.");
    let (cause, text) = match why {
        NotClosed::Held(reason) => return held(reason, &open, known),
        NotClosed::NotCancelled(order) => (
            "not_cancelled",
            format!(
                "{open} The broker does not cancel the sell order {}, which works there and \
                 stands in the way. Intellect tries again. Cancel it in the app of your broker: \
                 then the exit goes on by itself",
                id_of(*order)
            ),
        ),
        NotClosed::RoundEnded => (
            "round_ended",
            format!(
                "{open} Every try of this round has ended without a full sale, the one at the \
                 market price too. Intellect begins the next round by itself after a short pause. \
                 To be faster, sell in the app of your broker"
            ),
        ),
        NotClosed::Rejected => (
            "rejected",
            format!(
                "{open} The broker refuses the sale for good, so Intellect does not try it again. \
                 Sell in the app of your broker"
            ),
        ),
        NotClosed::SessionClosed => (
            SESSION_CLOSED,
            format!(
                "{open} The market has closed over it, so nothing can be sold now. Look at the \
                 position before the next open"
            ),
        ),
        NotClosed::OverAStop(stop) => (
            "over_a_stop",
            format!(
                "{open} Your own sell order works in the place of the exit that {} had asked for. \
                 It can stay unfilled. For a sale at once, use Close now on the Positions page",
                rule(*stop)
            ),
        ),
        NotClosed::ReplacedTheOwners(stop) => (
            "replaced_the_owners",
            format!(
                "{open} Your own sell order was taken back, because {} was reached after it. \
                 Intellect sells the position now. To stop that, cancel its order on the Positions \
                 page: then you manage the position",
                rule(*stop)
            ),
        ),
        NotClosed::OwnersUnknown(order) => (
            "owners_unknown",
            format!(
                "{open} Nobody knows what became of your own sell order {}. {}",
                id_of(*order),
                lost_sell()
            ),
        ),
        NotClosed::Uncovered(count) => (
            "uncovered",
            format!(
                "{open} Your own sell order is smaller than the position, and no stop protects the \
                 other {count}. Raise your order, or sell the rest, on the Positions page"
            ),
        ),
        NotClosed::OwnersEnded => (
            OWNERS_ENDED,
            format!(
                "{open} Your own sell order has ended, you manage the position, and nothing \
                 protects it now. Place another one on the Positions page, or let Intellect manage \
                 the position again there"
            ),
        ),
        NotClosed::TakenOver { can_end } => {
            let own = if *can_end {
                " Your own order can still be ended by a cancel that had left already: look \
                 whether it works."
            } else {
                ""
            };
            (
                TAKEN_OVER,
                format!(
                    "{open} You took the position over, so Intellect has stopped selling it, and \
                     no stop protects it.{own} Sell it on the Positions page, or let Intellect \
                     manage it again there"
                ),
            )
        }
        NotClosed::LimitExitDropped => (
            LIMIT_DROPPED,
            format!(
                "{open} Your own sell order still waited when Intellect stopped, and it is not \
                 sent any more. Order it again on the Positions page if you still want it"
            ),
        ),
        NotClosed::FlattenDropped => (
            FLATTEN_DROPPED,
            format!(
                "{open} You had asked to close it on an earlier day, and that is not carried on. \
                 Ask again on the Positions page if you still want it"
            ),
        ),
    };
    (cause.to_owned(), text)
}

fn held(reason: &Reason, open: &str, known: &Known) -> (String, String) {
    let why = (known.say)(reason);
    let frees = match reason.code {
        ReasonCode::MarketSellRefusedLiveSell => format!(" {}", lost_sell()),
        ReasonCode::SellOverlap | ReasonCode::SellWouldExceedLong => format!(
            " These sells can still fill: {}. When a sale at the broker is counted in none of your \
             trades yet, say on the Positions page which trade it was: that frees the exit too",
            sells(reason)
        ),
        ReasonCode::ExposureReconciling => " When a sale at the broker is counted in none of your \
             trades yet, say on the Positions page which trade it was: that frees the exit too"
            .to_owned(),
        _ => String::new(),
    };
    let dot = if frees.is_empty() { "" } else { "." };
    let text = format!("{open} {why}{dot}{frees}");
    (format!("held_{}", reason.code), text)
}

/// ADR-0056. To have settled the order with the broker frees nothing at once: a late fill of it is
/// possible until its watch has ended.
fn lost_sell() -> &'static str {
    "Intellect cannot sell while this order may still fill. To close the position now, sell at the \
     broker. If the lost order fills after that, you are short. When you have settled that order \
     with the broker, tell Intellect: the exit goes on once it is certain that nothing of it can \
     fill any more, and that can be later"
}

fn id_of(order: OrderId) -> String {
    canonical_text(order.as_bytes())
}

fn sells(reason: &Reason) -> String {
    let Some(EvidenceValue::Items(sells)) = reason.evidence.get("sells") else {
        return "—".to_owned();
    };
    super::listed(sells).0
}

const fn rule(stop: StopExit) -> &'static str {
    match stop {
        StopExit::HardStop => "the loss limit of the trade",
        StopExit::MaxHold => "the longest time that the trade may last",
        StopExit::StaleSellRescue => "the rule for a sell order that is too far from the price",
        StopExit::LiquidationWindow => "the last sale before the close",
    }
}

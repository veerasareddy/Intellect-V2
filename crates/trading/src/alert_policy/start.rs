//! What a start has to say (17 §3): how the run before it ended, that a log of the database was put
//! aside, and that it did not finish.

use super::exits::{TAKEN_OVER, is_said_once};
use super::{
    AlertPolicy, GAP, HALTED, Key, LOG_SET_ASIDE, NOT_CLOSED, Raise, STOPPED_OPEN, UNPLANNED, Wish,
    event, named, orphan, raise, state,
};
use crate::account::AtStop;
use intellect_core::contract::{ExposureKey, Holding};
use intellect_core::event::{AlertIntentCreated, OrderCreated};
use intellect_core::id::OrderId;
use intellect_core::trading_types::{
    AlertScope, AlertSeverity, HaltCause, OpenOrderAtStop, OrderMark, OrderPurpose, PositionAtStop,
    StopProtection,
};
use std::collections::HashSet;
use std::num::NonZeroU32;

impl AlertPolicy {
    /// What a run knows of the records before it: the orders that the owner had settled with the
    /// broker, and the alerts that stand.
    pub fn behind<'a>(
        settled: HashSet<OrderId>,
        standing: impl Iterator<Item = &'a AlertIntentCreated>,
    ) -> Self {
        let taken = standing.filter(|it| it.key == GAP.name && it.cause == TAKEN_OVER);
        let bare = taken.filter_map(|it| match it.scope {
            AlertScope::Trade(trade_id) => Some((trade_id, true)),
            _ => None,
        });
        Self {
            settled,
            bare: bare.collect(),
            ..Self::default()
        }
    }

    /// The engine sells nothing by itself of what the owner manages. A record of such a sell comes
    /// from a run that ended before the Resume: it had heard the hand-back, which no record holds,
    /// so this run takes the position for the owner's again (10 §2).
    pub(super) fn created(&self, created: &OrderCreated) -> Option<Wish> {
        let is_its_own = match created.purpose {
            OrderPurpose::Unknown => return Some(orphan(created)),
            OrderPurpose::Entry => false,
            OrderPurpose::Protect(_) => true,
            OrderPurpose::Exit(mark) => {
                ![OrderMark::OwnerFlatten, OrderMark::OwnerLimitExit].contains(&mark)
            }
        };
        if !is_its_own || self.bare.get(&created.trade_id) != Some(&true) {
            return None;
        }
        let (what, qty) = (named(Some(&ordered(created))), created.terms.qty.get());
        let text = format!(
            "You manage the position in {what} again, because Intellect ended before it could \
             store that you had handed it back. Its own order to sell {qty} of it can still work \
             at your broker and fill. Cancel that order on the Positions page if you do not want \
             it. No stop protects the position: sell it yourself there, or let Intellect manage it \
             again"
        );
        let scope = AlertScope::Trade(created.trade_id);
        Some(state(GAP, TAKEN_OVER, scope, text, qty.into()))
    }
}

pub(super) fn ordered(created: &OrderCreated) -> ExposureKey {
    ExposureKey {
        account: created.account.clone(),
        holding: Holding::Contract(created.contract.contract_id.clone()),
    }
}

/// Whose stored key [`unplanned_stop`] has.
pub const UNPLANNED_STOP: &str = UNPLANNED.name;

/// The state of [`did_not_finish`]. It is no cause of a halt, because it has a text of its own.
const DID_NOT_FINISH: &str = "start_did_not_finish";

/// Whether an open alert is repeated every 60 s (17 §3). What the end of an exit says is sent once.
pub fn is_repeated(key: &str, cause: &str) -> bool {
    let is_of_a_trade = [GAP.name, NOT_CLOSED.name].contains(&key);
    is_of_a_trade && !is_said_once(cause) || key == HALTED.name && cause == DID_NOT_FINISH
}

/// The run before this one ended without its mark, at `last` as the owner reads it. `open` is what
/// this start has found. A lot that only waits for its settlement counts as nothing open.
pub fn unplanned_stop(last: &str, open: &AtStop) -> Raise {
    let positions = open.positions.iter().map(|it| &it.shown);
    let positions = positions.filter(|it| it.protection != StopProtection::AwaitsSettlement);
    let positions: Vec<_> = positions
        .map(|it| format!("{} {}", it.qty, named(Some(&it.position))))
        .collect();
    let since = format!("Intellect did not end as planned. It has no record since {last}");
    let (severity, text) = if !positions.is_empty() {
        let positions = positions.join("; ");
        let text = format!(
            "{since}. From then until this start no stop of Intellect ran for: {positions}. \
             Compare your positions with the app of your broker"
        );
        (AlertSeverity::Critical, text)
    } else if !open.orders.is_empty() || !open.is_all_named {
        let text = format!(
            "{since}. An order was open that could fill meanwhile, or something is not known yet. \
             Compare your orders and positions with the app of your broker"
        );
        (AlertSeverity::Critical, text)
    } else {
        let text = format!("{since}. Nothing was open that Intellect knows of. Nothing to do");
        (AlertSeverity::Warning, text)
    };
    let key = Key {
        severity,
        ..UNPLANNED
    };
    raise(key, AlertScope::Platform, text)
}

/// The start ended with this fault before it knew any position (04 §6).
pub fn did_not_finish(cause: HaltCause, fault: &str) -> Raise {
    Raise {
        state: Some(DID_NOT_FINISH.to_owned()),
        ..raise(
            HALTED,
            AlertScope::Platform,
            format!(
                "Intellect is halted, because its start did not finish: {fault} ({cause}). It \
                 knows no position, judges no stop and sends nothing. What rests at your broker \
                 works on. Watch your positions in the app of your broker, and close them there. \
                 When the cause is gone, press Resume: Intellect then starts again from the \
                 beginning"
            ),
        )
    }
}
/// The mark of the planned stop names what was open, and that no stop ran from then on.
pub(super) fn stopped_open(positions: &[PositionAtStop], orders: &[OpenOrderAtStop]) -> Vec<Wish> {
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
        "Intellect was stopped while something was open: {open}. No stop of Intellect ran from \
         then on. Compare your positions with the app of your broker"
    );
    vec![event(STOPPED_OPEN, AlertScope::Platform, text)]
}
/// A start found a log of the database that SQLite cannot read whole (10 §4, ADR-0056). `file` is
/// the name of its copy, `None` when it could not be put aside.
pub(super) fn log_set_aside(file: Option<&str>) -> Raise {
    let kept = match file {
        Some(file) => {
            format!("The log was put aside beside the database as {file}. Keep that file")
        }
        None => {
            "The log could not be put aside, so what it held behind the damage is lost".to_owned()
        }
    };
    let text = format!(
        "At this start the log of the database could not be read whole. The newest records may \
         be missing, also a kill switch, a halt or a lowered limit: check these settings, and \
         compare your positions with the app of your broker. Intellect opens no new trade until \
         you press Resume, and a limit can be changed only after that. So when one has to be \
         lowered again, engage the kill switch first, press Resume, then lower the limit, then \
         release the kill switch. {kept}"
    );
    raise(LOG_SET_ASIDE, AlertScope::Platform, text)
}

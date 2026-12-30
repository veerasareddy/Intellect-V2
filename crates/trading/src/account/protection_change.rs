//! What becomes of the protection when its sell is lost or has to change (13 §3, §3a).
//!
//! `Protection` decides what is wanted. Here stands how a sell was lost, when one with the same
//! terms may go again, and how one that works gets other terms.

use super::Turn;
use super::orders::{NewOrder, Order, Orders};
use intellect_core::event::Event;
use intellect_core::id::{IdError, OrderId};
use intellect_core::num::Px;
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::signal_types::OrderPrice;
use intellect_core::time::MonoNs;
use intellect_core::trading_types::{CancelCause, OrderPurpose, ProtectionState, RejectClass};
use std::mem;
use std::num::NonZeroU32;
use std::time::Duration;

/// The pauses before the three quick tries. 13 §3a fixes them, and no setting changes them.
const QUICK_TRIES: [Duration; 3] = [
    Duration::from_millis(100),
    Duration::from_millis(400),
    Duration::from_millis(1_600),
];

/// How a protective sell has ended that the engine did not end.
pub(super) enum Lost {
    /// The venue or the account does not take orders now. That is waited for (T-FSM-045).
    Awaits(Reason),
    Failed(Failure, Reason),
}

pub(super) enum Failure {
    Rejected(RejectClass),
    /// The venue has cancelled it, or let it expire inside the session.
    EndedByVenue,
    /// The re-check before dispatch has refused it (T-FSM-307).
    KeptBack,
}

/// How the order was lost, by the records of this step. `None` when it stands, when the engine or
/// the owner wanted its end, and when nobody has refused its terms. `is_its_time`: its session is
/// over, so a day order ends by itself (T-FSM-267).
pub(super) fn how_lost(order: &Order, is_its_time: bool, turn: &Turn) -> Option<Lost> {
    // A restart forgets who wants it dead, and the records do not. However the venue names the end
    // then, the order had to go (T-FSM-148).
    if order.has_a_recorded_wish() {
        return None;
    }
    let order_id = order.created().order_id;
    let mut events = turn.step.records.iter().map(|record| &record.event).rev();
    let (failure, reason) = events.find_map(|event| match event {
        Event::OrderNotSent(it) if it.order_id == order_id => {
            Some((Failure::KeptBack, it.reason.clone()))
        }
        Event::OrderRejected(it) if it.order_id == order_id => {
            Some((Failure::Rejected(it.class), it.reason.clone()))
        }
        Event::OrderCancelled(it) if it.order_id == order_id && !is_its_time => {
            let reason = ended_by_venue(it.venue_code.as_deref(), turn);
            Some((Failure::EndedByVenue, reason))
        }
        Event::OrderExpired(it) if it.order_id == order_id && !is_its_time => {
            Some((Failure::EndedByVenue, ended_by_venue(None, turn)))
        }
        _ => None,
    })?;
    match (&failure, reason.code) {
        (Failure::KeptBack, ReasonCode::VenueNotReady | ReasonCode::AccountSubmitHold) => {
            Some(Lost::Awaits(reason))
        }
        // It was withdrawn before it left: for want of a record (T-FSM-258), or because somebody
        // wanted that. The end of a session has a name of its own, and the order goes at the next
        // open (13 §3).
        (
            Failure::KeptBack,
            ReasonCode::NoDurableRecord
            | ReasonCode::CancelledBeforeSend
            | ReasonCode::SessionClosed,
        ) => None,
        _ => Some(Lost::Failed(failure, reason)),
    }
}

/// The tries of one version of the protection: of a quantity at a price. A restart begins them anew
/// (T-FSM-272).
#[derive(Clone, Debug)]
pub(super) struct Tries {
    /// What was left of the order.
    qty: u32,
    price: OrderPrice,
    /// The last order that failed, and why.
    after: OrderId,
    reason: Reason,
    /// How many of the quick ones are used.
    quick: usize,
    /// The venue ends an order by itself once before that counts as a rejection.
    is_repaired: bool,
    next: Next,
}

#[derive(Clone, Copy, Debug)]
enum Next {
    AtOnce,
    NotBefore(MonoNs),
    /// The quick ones are used up. The time of a slow one comes with M1-91.
    Slowly,
    /// The venue rejects these terms for good.
    Never,
}

/// What decides the next try, without ids and times: for the searches of the exit path (M1-36).
#[cfg(test)]
impl Tries {
    pub(super) fn in_short(&self) -> String {
        let next = match self.next {
            Next::AtOnce => "at once",
            Next::NotBefore(_) => "later",
            Next::Slowly => "slowly",
            Next::Never => "never",
        };
        format!("{} {} {} {next}", self.qty, self.quick, self.is_repaired)
    }
}
impl Tries {
    /// The tries after one more order has failed. Those before it count when they had its terms.
    pub(super) fn after(
        before: Option<Self>,
        order: &Order,
        (failure, reason): (Failure, Reason),
        turn: &Turn,
    ) -> Self {
        let terms = order.terms();
        let qty = terms.qty.get().saturating_sub(order.filled_qty());
        let before = before.filter(|it| it.are_of(qty, terms.price));
        let quick = before.as_ref().map_or(0, |it| it.quick);
        let is_repaired = before.is_some_and(|it| it.is_repaired);
        let mut tries = Self {
            qty,
            price: terms.price,
            after: order.created().order_id,
            reason,
            quick,
            is_repaired,
            next: Next::Slowly,
        };
        tries.next = match failure {
            Failure::KeptBack => Next::Slowly,
            Failure::Rejected(RejectClass::Permanent) => Next::Never,
            Failure::EndedByVenue if !is_repaired => {
                tries.is_repaired = true;
                Next::AtOnce
            }
            Failure::EndedByVenue
            | Failure::Rejected(RejectClass::Temporary | RejectClass::Unclassified) => {
                QUICK_TRIES.get(quick).map_or(Next::Slowly, |pause| {
                    tries.quick += 1;
                    Next::NotBefore(turn.after(*pause))
                })
            }
        };
        tries
    }

    pub(super) fn are_of(&self, qty: u32, price: OrderPrice) -> bool {
        (self.qty, self.price) == (qty, price)
    }

    pub(super) const fn go_at_once(&self) -> bool {
        matches!(self.next, Next::AtOnce)
    }

    /// Why a sell with these terms may not go now.
    pub(super) fn hold_back(&self, turn: &Turn) -> Option<Reason> {
        let may_go = match self.next {
            Next::AtOnce => true,
            Next::NotBefore(time) => time.0 <= turn.mono_ns.0,
            Next::Slowly | Next::Never => false,
        };
        (!may_go).then(|| self.reason.clone())
    }

    /// The state once no quick try is left. It stands until something else is wanted (T-FSM-263):
    /// another price, or another quantity. Without any room no quantity is known, so then only
    /// fewer than before is another one.
    pub(super) fn given_up(
        &self,
        price: Option<Px>,
        required: NonZeroU32,
        room: i64,
    ) -> Option<ProtectionState> {
        let after = self.after;
        let state = match self.next {
            Next::AtOnce | Next::NotBefore(_) => return None,
            Next::Slowly => ProtectionState::SlowRetry {
                after,
                next_try: None,
            },
            Next::Never => ProtectionState::CannotPlace { after },
        };
        let required = i64::from(required.get());
        let wanted = if room > 0 {
            required.min(room)
        } else {
            required.min(self.qty.into())
        };
        let is_same_price = price.is_none_or(|price| self.price == OrderPrice::Limit(price));
        (is_same_price && wanted == i64::from(self.qty)).then_some(state)
    }
}

/// Gives the sell the terms of the new one in the way that its venue declares (13 §3). In place,
/// where that is declared and its answer could not be mistaken for another one (08 §Order). Else it
/// ends first, also at a venue that changes an order by a second one: those would be two sells.
pub(super) fn change(
    order_id: OrderId,
    new: &NewOrder,
    orders: &mut Orders,
    turn: &mut Turn,
) -> Result<(), IdError> {
    // The venue takes the whole quantity, with what has filled.
    let filled = orders.get(order_id).map_or(0, Order::filled_qty);
    let terms = (new.terms.qty.saturating_add(filled), new.terms.price);
    let mark = match new.purpose {
        OrderPurpose::Protect(mark) => Some(mark),
        OrderPurpose::Entry | OrderPurpose::Exit(_) | OrderPurpose::Unknown => None,
    };
    // What the input asked for has its own answer.
    let answer = turn.step.refused.take();
    orders.change_as(mark, order_id, terms, None, turn)?;
    if mem::replace(&mut turn.step.refused, answer).is_none() {
        return Ok(());
    }
    orders.cancel(order_id, CancelCause::Replacement, turn)
}

/// The reason of an order that the venue has ended by itself.
fn ended_by_venue(code: Option<&str>, turn: &Turn) -> Reason {
    let code = code.unwrap_or("none").to_owned();
    let evidence = [
        ("venue", EvidenceValue::Text(turn.venue().to_owned())),
        ("venue_code", EvidenceValue::Text(code)),
    ];
    Reason::new(ReasonCode::VenueRejected, evidence)
}

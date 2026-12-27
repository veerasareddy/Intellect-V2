//! What the pages show of the accounts beside the tables (19 §4). Only the core knows it, and only
//! here it is given out: a finished value that nobody asks for and nobody waits for.

use super::Core;
use api::read::trades::{AccountView, LiveExit, LivePosition};
use intellect_core::id::{OrderId, TradeId};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use std::sync::Arc;
use trading::account::{Account, Exit, NotClosed};
use trading::risk::approve::Seat;
use uuid::Uuid;

impl Core {
    /// What was decided and has no place in the journal yet is not shown: the tables have to know it
    /// first.
    pub(super) fn tell_the_pages(&self) {
        if !self.unwritten.is_empty() {
            return;
        }
        let mut view = AccountView {
            seq: self.taken_seq,
            ..AccountView::default()
        };
        for account in self.seats.iter().map(Seat::account) {
            let positions = account.holding().map(|id| (id, position(account, id)));
            view.positions.extend(positions);
            let unassigned = account.unassigned();
            let unassigned = unassigned.map(|(key, qty)| (key.clone(), qty));
            view.unassigned.extend(unassigned);
            view.accounts.push(account.named().clone());
            if !account.is_booked() {
                view.unbooked.push(account.named().clone());
            }
        }
        let shown = &self.inbox.view;
        if shown.get().is_none_or(|before| *before != view) {
            shown.put(Some(Arc::new(view)));
        }
    }
}

fn position(account: &Account, trade_id: TradeId) -> LivePosition {
    let shield = account.shield(trade_id);
    LivePosition {
        hard_stop_px: shield.and_then(|it| it.hard_stop_px()),
        next: shield
            .and_then(|it| it.next_rule())
            .map(|next| (next.mark, next.due)),
        exit: account.exit(trade_id).map(running),
    }
}

/// An exit that is done has no step, and the page shows none then.
fn running(exit: &Exit) -> LiveExit {
    let not_closed = exit.not_closed();
    let cause = match &not_closed {
        Some(NotClosed::Held(cause)) => Some(cause),
        _ => None,
    };
    LiveExit {
        ladder: exit.state(),
        reason: exit.mark(),
        round: exit.round(),
        waits_for: cause.map(|cause| (cause.clone(), order_in(cause))),
        only_owner_can_end: cause.is_some_and(|cause| cause.code == ReasonCode::SellOverlap),
        // The comparison with the broker that knows it comes with M1-35.
        position_unconfirmed: false,
        // No build before M1-90 begins a next round by the time.
        next_try: None,
        stop_stands: matches!(not_closed, Some(NotClosed::OverAStop(_))),
    }
}

/// The one order that the cause names, by its id.
pub(super) fn order_in(cause: &Reason) -> Option<OrderId> {
    match cause.evidence.get("order_id")? {
        EvidenceValue::Text(id) => OrderId::from_bytes(*Uuid::parse_str(id).ok()?.as_bytes()).ok(),
        _ => None,
    }
}

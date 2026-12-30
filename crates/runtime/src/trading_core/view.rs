//! What the pages show of the accounts beside the tables (19 §4). Only the core knows it, and only
//! here it is given out: a finished value that nobody asks for and nobody waits for.

use super::Core;
use crate::mode_controller::Action;
use api::read::overview::CountedLoss;
use api::read::trades::{AccountView, LiveExit, LivePosition};
use intellect_core::id::{OrderId, TradeId};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::time::MonoNs;
use std::sync::Arc;
use trading::account::{Account, Exit, NotClosed};
use trading::risk::approve::{RiskAuthority, Seat};
use trading::risk::today::losses_today;
use uuid::Uuid;

/// How long the counted money of the pages stands.
const COUNTED_NS: i64 = 1_000_000_000;

impl Core {
    /// It goes with the market and by the time, so it is counted once in a second, and at once after
    /// a record. A played day has a tick in each lap: that often it takes two thirds of the time.
    fn count_the_money(&mut self) {
        let now = self.now();
        let is_new = |(seq, due): (u64, MonoNs)| seq != self.taken_seq || due.0 <= now.mono_ns.0;
        if !self.counted.is_none_or(is_new) {
            return;
        }
        let due = MonoNs(now.mono_ns.0.saturating_add(COUNTED_NS));
        self.counted = Some((self.taken_seq, due));
        let (world, seats) = (&self.world, &self.seats);
        let settings = world.in_force.now();
        let settings = settings.settings();
        (self.losses, self.capitals) = world.lend(Action::AutomatedEntry, |sources| {
            let losses = losses_today(seats, now.ts_ns, sources).into_iter();
            let losses = losses.map(|it| CountedLoss {
                environment: it.environment,
                is_dry: it.is_dry,
                loss: it.loss,
                accounts: it.accounts,
            });
            let capitals = RiskAuthority.risk_capitals(settings, now, seats, sources);
            (losses.collect(), capitals)
        });
    }

    /// What was decided and has no place in the journal yet is not shown: the tables have to know it
    /// first.
    pub(super) fn tell_the_pages(&mut self) {
        if !self.unwritten.is_empty() {
            return;
        }
        self.count_the_money();
        let mut view = AccountView {
            seq: self.taken_seq,
            venue: Some((self.world.venue, self.world.link.state())),
            losses: self.losses.clone(),
            capitals: self.capitals.clone(),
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
        exit: account
            .exit(trade_id)
            .map(|exit| running(exit, account.waits_for_its_position(trade_id))),
        hand_back: account.hand_back(trade_id).map(|it| it.due),
    }
}

/// An exit that is done has no step, and the page shows none then.
fn running(exit: &Exit, position_unconfirmed: bool) -> LiveExit {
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
        position_unconfirmed,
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

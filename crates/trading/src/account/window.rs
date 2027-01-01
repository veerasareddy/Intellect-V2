//! The window before the last close of a contract (13 §5d). What the engine manages is sold in it,
//! and nothing is bought that would be sold at once.
//!
//! It is a state and no moment, so it is judged in every step, before the exits and the protection.
//! An exit goes to the stop ladder. Which moment is the close says the record of the contract, and
//! that has it from the calendar.

use super::Turn;
use super::ladder::{Ladder, closes_by_itself, is_closed};
use super::ledger::Allocation;
use super::orders::Orders;
use super::sell_bound::Bound;
use super::shield::HandBack;
use super::trade::Trades;
use intellect_core::contract::{Deliverable, ExposureKey, OptionSeries};
use intellect_core::id::{IdError, OrderId, TradeId};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::signal_types::StrategyRef;
use intellect_core::trading_types::{CancelCause, LadderState, Management, OrderMark, StopExit};
use std::collections::{BTreeSet, HashSet};

#[derive(Debug, Default)]
#[cfg_attr(test, derive(Clone))]
pub(super) struct Window {
    /// The contracts whose window has opened, each with the version of the configuration that says
    /// when. It stays open when the clock is set back.
    opened: HashSet<(ExposureKey, u64)>,
    /// The trades whose exit has run while their window was open. One of them that has ended since
    /// ended inside the window, and the window does not start it again (08 T-FSM-288).
    ran_in_it: BTreeSet<TradeId>,
}

/// What the window asks about a position, or about one that an entry would open.
pub(super) struct Held<'a> {
    pub(super) series: &'a OptionSeries,
    pub(super) management: &'a Management,
    /// Of the configuration that the trade was made under.
    pub(super) version: u64,
    /// `None` when the owner has opened it.
    pub(super) strategy: Option<&'a StrategyRef>,
}

impl Held<'_> {
    /// Whether the window has opened by the clock.
    fn is_due(&self, turn: &Turn) -> bool {
        let offset = (turn.wiring.liquidation_offset)(self.version).as_nanos();
        let offset = i64::try_from(offset).unwrap_or(i64::MAX);
        turn.ts_ns.0 >= self.series.times.last_trade().0.saturating_sub(offset)
    }

    /// Whether the window sells it.
    fn is_sold(&self, turn: &Turn) -> bool {
        closes_by_itself(self.management) && !self.is_held_to_settlement(turn)
    }

    /// Only what ends in cash can be.
    fn is_held_to_settlement(&self, turn: &Turn) -> bool {
        let holds = |strategy| (turn.wiring.holds_to_settlement)(strategy);
        self.series.deliverable == Deliverable::Cash && self.strategy.is_some_and(holds)
    }
}

impl Window {
    /// Exits every position that the window sells, and ends the entries that would bring more.
    /// Gives whether an exit was decided.
    pub(super) fn follow(
        &mut self,
        ladder: &mut Ladder,
        orders: &mut Orders,
        trades: &mut Trades,
        turn: &mut Turn,
    ) -> Result<bool, IdError> {
        let live = trades.ledger.all().filter(|share| !share.is_over());
        let live: Vec<_> = live.map(|share| share.id.trade_id).collect();
        let mut decides = false;
        for trade_id in live {
            let (Some(share), Some(held)) = (trades.ledger.get(trade_id), trades.held(trade_id))
            else {
                continue;
            };
            if held.is_due(turn) {
                let exposure = share.id.exposure.clone();
                self.opened.insert((exposure, held.version));
            }
            let has_opened = self.has_opened(share, held.version);
            let is_sold = has_opened && !is_closed(share, turn) && held.is_sold(turn);
            let entries = Bound { orders, trades }.entries_of(share);
            let entries = entries.filter(|order| !order.has_ended());
            let entries: Vec<OrderId> = entries.map(|it| it.created().order_id).collect();
            for order_id in entries {
                let cause = CancelCause::TradeWindowClosed;
                if is_sold {
                    orders.cancel(order_id, cause, turn)?;
                } else if has_opened {
                    // The owner manages the position now, or the contract trades no more.
                    orders.no_longer_wanted(order_id, cause, turn);
                }
            }
            if is_sold {
                if !self.has_ended_in_it(ladder, trade_id) {
                    let stop = StopExit::LiquidationWindow;
                    ladder.starts(trade_id, stop, None, orders, trades, turn);
                    decides = true;
                }
            } else if let Some(exit) = ladder.running(trade_id) {
                exit.stands_on(StopExit::LiquidationWindow, false, None);
            }
            let state = ladder.running(trade_id).map(|exit| exit.state());
            if has_opened && state.is_some_and(|state| state != LadderState::Ended) {
                self.ran_in_it.insert(trade_id);
            }
        }
        Ok(decides)
    }

    /// Whether its exit ran while the window was open and has ended since: the window does not
    /// start it again (08 T-FSM-288).
    fn has_ended_in_it(&self, ladder: &Ladder, trade_id: TradeId) -> bool {
        let state = ladder.exit(trade_id).map(|exit| exit.state());
        self.ran_in_it.contains(&trade_id) && state == Some(LadderState::Ended)
    }

    fn has_opened(&self, share: &Allocation, version: u64) -> bool {
        (self.opened).contains(&(share.id.exposure.clone(), version))
    }

    /// Whether the owner alone can close this position before it expires, and has to now (13 §5d).
    pub(super) fn leaves_to_the_owner(&self, share: &Allocation, version: u64) -> bool {
        let is_open = self.has_opened(share, version) && share.held() > 0;
        is_open && !closes_by_itself(&share.management)
    }

    /// What the window would do to a position of the owner's that the engine managed. Nothing is
    /// said of one whose exit ended inside it, which it does not start again.
    pub(super) fn would_sell(
        &self,
        share: &Allocation,
        held: &Held,
        ladder: &Ladder,
        turn: &Turn,
    ) -> Option<HandBack> {
        let is_open = self.has_opened(share, held.version) && !is_closed(share, turn);
        let is_open = is_open && !self.has_ended_in_it(ladder, share.id.trade_id);
        let due = OrderMark::LiquidationWindow;
        (is_open && !held.is_held_to_settlement(turn)).then_some(HandBack { due: Some(due) })
    }

    /// Why no entry for this position is made now.
    pub(super) fn against(
        &self,
        held: &Held,
        exposure: &ExposureKey,
        turn: &Turn,
    ) -> Option<Reason> {
        let has_opened = self.opened.iter().any(|(opened, _)| opened == exposure);
        let is_open = has_opened || held.is_due(turn);
        (is_open && held.is_sold(turn)).then(|| {
            let cause = "positions in this contract are sold now, before it expires";
            let cause = EvidenceValue::Text(cause.to_owned());
            Reason::new(ReasonCode::TradeWindowClosed, [("cause", cause)])
        })
    }
}

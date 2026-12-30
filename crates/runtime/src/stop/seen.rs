//! What is open when the app would end (19 §4), and what follows from it: whether the owner is asked,
//! whether an answer still holds, and whether everything has finished (08 §Platform mode). Nothing
//! here waits, reads a clock or changes anything.

use crate::trading_core::OpenAtStop;
use api::envelope::canonical_text;
use api::types::identity::Id;
use api::types::system::{Halt, StopList, StopOrder, StopPosition};
use api::types::text::{Masked, Text, Word};
use api::types::trading::PositionSide;
use intellect_core::num::Qty;
use intellect_core::reason::{Evidence, EvidenceValue, Reason, ReasonCode};
use intellect_core::time::TsNs;
use intellect_core::trading_types::{
    HaltCause, OpenOrderAtStop, OrderAtStop, PositionAtStop, StopProtection,
};
use std::num::NonZeroU32;
use trading::account::{AtEnd, AtStop, WaitsAtStop};

/// One look at everything that a stop meets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Seen {
    pub in_window: bool,
    /// The trading core has not said what is open, or no longer does. The rest is its last word.
    pub is_silent: bool,
    /// The start has not finished (19 §4): a Resume replays its records, and after "Keep running"
    /// the platform is RECONCILING or BOOTING until the steps of 04 §6 that the stop left out have
    /// run (08 T-FSM-322, T-FSM-323). Until then what is open is not known.
    pub is_start_unfinished: bool,
    pub at: OpenAtStop,
    /// Every latched cause since the last Resume.
    pub halts: Vec<(HaltCause, TsNs)>,
    /// A commit or the trading core has not answered for as long as `NO_ANSWER`. Nothing has
    /// latched that.
    pub hangs: Option<(HaltCause, TsNs)>,
    /// A record waits for its commit.
    pub has_uncommitted: bool,
    /// Of what has not finished nothing is left but such a record. No line of the list says that,
    /// and an empty list says that everything has finished (19 §4). So the list says that the state
    /// is not known. It is nothing new that the owner has to see, so the token holds.
    pub is_only_unwritten: bool,
}

/// A list with the token that confirms it. The owner has seen this one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Asked {
    pub token: String,
    pub seen: Seen,
}

/// What a running stop still waits for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Unfinished {
    /// Nothing but that.
    pub left: Seen,
    /// Only the owner's word is missing, on a position or on a quantity that is new.
    pub is_only_news: bool,
}

impl Seen {
    pub fn is_state_known(&self) -> bool {
        !self.is_silent
            && !self.is_start_unfinished
            && self.at.open.is_all_named
            && self.at.venues_not_ready.is_empty()
    }

    /// What the list says of it.
    pub fn says_state_known(&self) -> bool {
        self.is_state_known() && !self.is_only_unwritten
    }

    /// Whether the owner has to confirm the stop. No setting turns it off.
    pub fn needs_confirmation(&self) -> bool {
        let AtStop {
            positions, orders, ..
        } = &self.at.open;
        self.in_window || !positions.is_empty() || !orders.is_empty() || !self.is_state_known()
    }

    /// The halt that a list names: the first one that is latched, or what does not answer.
    pub fn halt(&self) -> Option<(HaltCause, TsNs)> {
        self.halts.first().copied().or(self.hangs)
    }

    /// Whether this list has something that the owner has not seen in the confirmed one, so that
    /// its token does not hold any more. A shorter list is no reason, and it holds no price.
    pub fn outgrows(&self, confirmed: &Self) -> bool {
        let position = |now: &AtEnd<PositionAtStop>| {
            let Some(old) = confirmed.position(now) else {
                return true;
            };
            let (now, old) = (now.shown.protection, old.shown.protection);
            let is_safe = matches!(
                now,
                StopProtection::AtBroker | StopProtection::AwaitsSettlement
            );
            now != old && !is_safe
        };
        let order = |now: &AtEnd<OpenOrderAtStop>| {
            let Some(old) = confirmed.order(now) else {
                return true;
            };
            let (now, old) = (now.shown.at_stop, old.shown.at_stop);
            now != old && now == OrderAtStop::MayFill
        };
        self.at.open.positions.iter().any(position)
            || self.at.open.orders.iter().any(order)
            || !self.venues_that_are_new(confirmed).is_empty()
            || (!self.is_state_known() && confirmed.is_state_known())
            || self.has_a_new_halt(confirmed)
    }

    /// What has not finished yet, `None` when everything has. `confirmed` is the list with which
    /// the stop was accepted.
    pub fn unfinished(&self, confirmed: &Self) -> Option<Unfinished> {
        let open = &self.at.open;
        let (mut news, mut waits) = (Vec::new(), Vec::new());
        for position in &open.positions {
            let old = confirmed.position(position);
            // Of a new one the owner's word is missing, and it accepts what the list then says.
            if is_waited_for(position.waits, old.is_none_or(is_accepted)) {
                waits.push(position.clone());
            } else if old.is_none() {
                news.push(position.clone());
            }
        }
        let orders = open.orders.iter().filter(|order| {
            let old = confirmed.order(order);
            is_waited_for(
                order.waits,
                old.is_some_and(|old| old.waits == WaitsAtStop::UntilKnown),
            )
        });
        let orders: Vec<_> = orders.cloned().collect();
        let venues = match self.at.is_comparing {
            true => self.at.venues_not_ready.clone(),
            false => self.venues_that_are_new(confirmed),
        };
        let has_no_name = !open.is_all_named && confirmed.at.open.is_all_named;
        let has_a_halt = self.hangs.is_some() || self.has_a_new_halt(confirmed);
        let is_written = !self.has_uncommitted && !self.at.has_unwritten;

        let is_only_news = waits.is_empty()
            && orders.is_empty()
            && venues.is_empty()
            && !has_no_name
            && !has_a_halt
            && is_written
            && !self.is_silent
            && !self.is_start_unfinished;
        if is_only_news && news.is_empty() {
            return None;
        }
        let has_a_line = !news.is_empty()
            || !waits.is_empty()
            || !orders.is_empty()
            || !venues.is_empty()
            || has_a_halt;
        waits.extend(news);
        let left = Self {
            in_window: self.in_window,
            is_silent: self.is_silent,
            is_start_unfinished: self.is_start_unfinished,
            at: OpenAtStop {
                open: AtStop {
                    positions: waits,
                    orders,
                    is_all_named: !has_no_name,
                    fees_not_final: open.fees_not_final,
                },
                venues_not_ready: venues,
                ..OpenAtStop::default()
            },
            halts: match self.has_a_new_halt(confirmed) {
                true => self.halts.clone(),
                false => Vec::new(),
            },
            hangs: self.hangs,
            has_uncommitted: false,
            is_only_unwritten: !is_written && !has_a_line,
        };
        Some(Unfinished { left, is_only_news })
    }

    /// The list that says that everything has finished.
    pub fn with_nothing_left(&self) -> Self {
        Self {
            in_window: self.in_window,
            at: OpenAtStop {
                open: AtStop {
                    fees_not_final: self.at.open.fees_not_final,
                    ..AtStop::default()
                },
                ..OpenAtStop::default()
            },
            ..Self::default()
        }
    }

    /// The same position with at least the quantity that it has now.
    fn position(&self, now: &AtEnd<PositionAtStop>) -> Option<&AtEnd<PositionAtStop>> {
        let mut positions = self.at.open.positions.iter();
        positions.find(|old| {
            let (old, now) = (&old.shown, &now.shown);
            let (had, has) = (old.qty.get(), now.qty.get());
            old.position == now.position
                && had.signum() == has.signum()
                && had.unsigned_abs() >= has.unsigned_abs()
        })
    }

    fn order(&self, now: &AtEnd<OpenOrderAtStop>) -> Option<&AtEnd<OpenOrderAtStop>> {
        let mut orders = self.at.open.orders.iter();
        orders.find(|old| {
            let (old, now) = (&old.shown, &now.shown);
            old.order_id == now.order_id && old.open_qty >= now.open_qty
        })
    }

    fn venues_that_are_new(&self, confirmed: &Self) -> Vec<intellect_core::scope::VenueId> {
        let is_new = |venue: &&_| !confirmed.at.venues_not_ready.contains(venue);
        let venues = self.at.venues_not_ready.iter();
        venues.filter(is_new).copied().collect()
    }

    /// One that was latched before is the owner's to end, and it holds up no stop.
    fn has_a_new_halt(&self, confirmed: &Self) -> bool {
        let is_new = |halt: &(HaltCause, TsNs)| !confirmed.halts.contains(halt);
        let cause = |seen: &Self| seen.hangs.map(|(cause, _)| cause);
        self.halts.iter().any(is_new) || (self.hangs.is_some() && cause(self) != cause(confirmed))
    }
}

/// `is_accepted`: the owner has confirmed a list that named it so.
fn is_waited_for(waits: WaitsAtStop, is_accepted: bool) -> bool {
    match waits {
        WaitsAtStop::No => false,
        WaitsAtStop::UntilKnown => !is_accepted,
        WaitsAtStop::Always => true,
    }
}

fn is_accepted(old: &AtEnd<PositionAtStop>) -> bool {
    old.waits == WaitsAtStop::UntilKnown || old.shown.protection == StopProtection::Unprotected
}

impl Asked {
    /// The refusal that carries the list (19 §4).
    pub fn refusal(&self) -> Reason {
        let seen = &self.seen;
        let text = |text: String| EvidenceValue::Text(text);
        let flag = EvidenceValue::Flag;
        let AtStop {
            positions,
            orders,
            fees_not_final,
            ..
        } = &seen.at.open;
        let positions = positions.iter().map(|it| {
            let PositionAtStop {
                position,
                qty,
                simulated,
                protection,
            } = &it.shown;
            let (side, qty) = side_of(*qty);
            named([
                ("position", text(position.to_string())),
                ("side", text(side.to_owned())),
                ("qty", text(qty.to_string())),
                ("simulated", flag(*simulated)),
                ("protection", text(protection.to_string())),
            ])
        });
        let orders = orders.iter().map(|it| {
            let order = &it.shown;
            named([
                ("order_id", text(canonical_text(order.order_id.as_bytes()))),
                ("account", text(order.account.to_string())),
                ("contract", text(order.contract.to_string())),
                ("side", text(order.side.to_string())),
                ("open_qty", text(order.open_qty.to_string())),
                ("simulated", flag(order.simulated)),
                ("state", text(order.state.to_string())),
                ("at_stop", text(order.at_stop.to_string())),
            ])
        });
        let venues = seen.at.venues_not_ready.iter().map(ToString::to_string);
        let halt = match seen.halt() {
            Some((cause, _)) => text(cause.to_string()),
            None => EvidenceValue::Absent,
        };
        let evidence = [
            ("token", text(self.token.clone())),
            ("in_session_window", flag(seen.in_window)),
            ("state_known", flag(seen.says_state_known())),
            ("positions", EvidenceValue::Items(positions.collect())),
            ("orders", EvidenceValue::Items(orders.collect())),
            ("venues_not_ready", EvidenceValue::Texts(venues.collect())),
            ("halt", halt),
            (
                "fees_not_final",
                EvidenceValue::Integer((*fees_not_final).into()),
            ),
        ];
        Reason::new(ReasonCode::StopNeedsConfirmation, evidence)
    }

    /// The same list as the topic `system` has it.
    pub fn list(&self, halt: Option<Halt>) -> StopList {
        let seen = &self.seen;
        let AtStop {
            positions,
            orders,
            fees_not_final,
            ..
        } = &seen.at.open;
        let positions = positions.iter().filter_map(|it| {
            let PositionAtStop {
                position,
                qty,
                simulated,
                protection,
            } = &it.shown;
            let size = u32::try_from(qty.get().unsigned_abs()).unwrap_or(u32::MAX);
            Some(StopPosition {
                position: Masked(position.clone()),
                side: match qty.get() < 0 {
                    true => PositionSide::Short,
                    false => PositionSide::Long,
                },
                // No position is empty (`AtStop`).
                qty: Text(NonZeroU32::new(size)?),
                simulated: *simulated,
                protection: Word(*protection),
            })
        });
        let orders = orders.iter().map(|it| {
            let order = &it.shown;
            StopOrder {
                order_id: Id(order.order_id),
                account: Masked(order.account.clone()),
                contract: Text(order.contract.clone()),
                side: Word(order.side),
                open_qty: Text(order.open_qty),
                simulated: order.simulated,
                state: order.state.into(),
                at_stop: Word(order.at_stop),
            }
        });
        StopList {
            token: self.token.clone(),
            in_session_window: seen.in_window,
            state_known: seen.says_state_known(),
            positions: positions.collect(),
            orders: orders.collect(),
            venues_not_ready: seen.at.venues_not_ready.iter().copied().map(Word).collect(),
            halt,
            fees_not_final: *fees_not_final,
        }
    }
}

fn side_of(qty: Qty) -> (&'static str, u64) {
    let side = match qty.get() < 0 {
        true => "SHORT",
        false => "LONG",
    };
    (side, qty.get().unsigned_abs())
}

fn named<const N: usize>(fields: [(&str, EvidenceValue); N]) -> Evidence {
    let fields = fields.into_iter();
    fields
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

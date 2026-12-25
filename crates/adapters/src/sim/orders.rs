//! An order as the simulated broker keeps it, and the words in which it refuses a command.

use intellect_core::contract::{ContractId, OptionSeries};
use intellect_core::fees::{FeeSchedule, Fill};
use intellect_core::id::OrderId;
use intellect_core::num::Qty;
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::{AccountRef, VenueId};
use intellect_core::signal_types::OrderPrice;
use intellect_core::time::TsNs;
use intellect_core::trading_types::{
    OrderReport, OrderTerms, RejectClass, ReportSource, ReportedContract, ReportedIds,
    ReportedStatus, ReportedTerms, VenueText,
};
use std::sync::Arc;

/// A series that the broker trades, with the fee table for it.
pub(super) struct Listed {
    pub series: OptionSeries,
    pub fees: FeeSchedule,
}

impl Listed {
    pub fn holds(&self, contract: &ContractId) -> bool {
        self.series.class == *contract.class() && self.series.expiry == contract.expiry()
    }

    /// Whether an order can have this price. A sale for nothing is none.
    pub fn takes(&self, price: OrderPrice) -> bool {
        match price {
            OrderPrice::Market => true,
            OrderPrice::Limit(limit) => {
                limit.micros() > 0 && self.series.tick_grid.down(limit) == Some(limit)
            }
        }
    }
}

/// Why a command was refused, in the words of a venue.
#[derive(Clone, Copy, Debug)]
pub(super) struct Refusal {
    pub class: RejectClass,
    pub code: &'static str,
    pub text: &'static str,
}

/// To send any of these again can never help.
const fn refusal(code: &'static str, text: &'static str) -> Refusal {
    let class = RejectClass::Permanent;
    Refusal { class, code, text }
}

pub(super) const WRONG_ACCOUNT: Refusal =
    refusal("WRONG_ACCOUNT", "The order is for another account");
pub(super) const NOT_LISTED: Refusal = refusal("NOT_LISTED", "The contract is not listed here");
pub(super) const NOT_TRADING: Refusal = refusal("NOT_TRADING", "The contract no longer trades");
pub(super) const PRICE_OFF_TICK: Refusal =
    refusal("PRICE_OFF_TICK", "The price is on no step of the contract");
pub(super) const DUPLICATE_ORDER_ID: Refusal =
    refusal("DUPLICATE_ORDER_ID", "An order has this id already");
pub(super) const NO_SUCH_ORDER: Refusal = refusal("NO_SUCH_ORDER", "No order has this id");
pub(super) const ORDER_ENDED: Refusal = refusal("ORDER_ENDED", "The order has ended");
pub(super) const CHANGE_NOT_SUPPORTED: Refusal =
    refusal("CHANGE_NOT_SUPPORTED", "An order cannot be changed here");
pub(super) const CHANGE_UNDER_WAY: Refusal =
    refusal("CHANGE_UNDER_WAY", "The order is being replaced");
pub(super) const NOT_THE_SAME_ORDER: Refusal = refusal(
    "NOT_THE_SAME_ORDER",
    "A change keeps the contract and the side",
);
pub(super) const QUANTITY_BELOW_FILLED: Refusal = refusal(
    "QUANTITY_BELOW_FILLED",
    "More than the new quantity has filled",
);

pub(super) struct Order {
    pub order_id: OrderId,
    /// False for one that the owner made at the broker, past the engine. Its reports name no order.
    pub ours: bool,
    pub account: AccountRef,
    pub ids: ReportedIds,
    /// What its host ids and its execution ids begin with. No other order has it.
    pub stem: String,
    pub contract_id: ContractId,
    /// How the order named the contract.
    pub native: String,
    /// `None` for one that was refused because of it.
    pub listed: Option<Arc<Listed>>,
    pub terms: OrderTerms,
    pub placed: TsNs,
    /// Each with whether all of it closed what was held.
    pub fills: Vec<(Fill, bool)>,
    pub status: ReportedStatus,
    pub refusal: Option<Refusal>,
    /// Its broker has cancelled it for a change, and the order that takes its place is not there
    /// yet. Nothing of it can fill.
    pub between: bool,
}

impl Order {
    pub fn works(&self) -> bool {
        self.status == ReportedStatus::Working
    }

    pub fn filled(&self) -> i64 {
        self.fills.iter().map(|(fill, _)| fill.qty.get()).sum()
    }

    pub fn qty(&self) -> i64 {
        self.terms.qty.get().into()
    }

    /// The venue gives it another id of its own.
    pub fn add_host_id(&mut self) {
        let next = format!("{}-{}", self.stem, self.ids.host_ids.len() + 1);
        self.ids.host_ids.extend(next.parse().ok());
    }

    /// Ends an order that the venue does not take.
    pub fn reject(&mut self, venue: VenueId, why: Refusal) {
        let evidence = [
            ("venue", EvidenceValue::Text(venue.to_string())),
            ("venue_code", EvidenceValue::Text(why.code.to_owned())),
        ];
        self.status = ReportedStatus::Rejected {
            class: why.class,
            reason: Reason::new(ReasonCode::VenueRejected, evidence),
        };
        self.refusal = Some(why);
    }

    pub fn contract(&self) -> ReportedContract {
        ReportedContract {
            native: self.native.clone(),
            holding: Some(intellect_core::contract::Holding::Contract(
                self.contract_id.clone(),
            )),
        }
    }

    /// What the venue knows about it, which is not the order of the engine. Every end names what has
    /// filled, a rejection too: without it no end counts (T-FSM-256).
    pub fn report(&self, source: ReportSource, at: TsNs) -> OrderReport {
        let report = OrderReport {
            account: self.account.clone(),
            order_id: None,
            ids: self.ids.clone(),
            source,
            terms: Some(ReportedTerms {
                contract: self.contract(),
                side: self.terms.side,
                qty: Qty::new(self.qty()),
                price: Some(self.terms.price),
                placed_ts: Some(self.placed),
            }),
            filled: Some(Qty::new(self.filled())),
            status: self.status.clone(),
            venue_ts: Some(at),
            venue_code: None,
            venue_text: None,
        };
        match self.refusal {
            Some(why) => with_code(report, why),
            None => report,
        }
    }
}

pub(super) fn with_code(report: OrderReport, why: Refusal) -> OrderReport {
    OrderReport {
        venue_code: Some(why.code.to_owned()),
        venue_text: Some(VenueText(why.text.to_owned())),
        ..report
    }
}

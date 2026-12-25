//! What the journal keeps about an order (08 §Order). A record that tells of a state names it only
//! where 08 allows more than one.

use crate::enums::WealthPlan;
use crate::id::{OrderId, TradeId};
use crate::num::Money;
use crate::reason::Reason;
use crate::scope::AccountRef;
use crate::trading_types::{
    NativeId, NativeOrderIdentity, OrderContract, OrderEnd, OrderMark, OrderPurpose, OrderTerms,
    RejectClass, UnknownCause, VenueText, WorkingState,
};
use serde::{Deserialize, Serialize};
use std::fmt;

/// The record that comes before the order. Once it is durable the order may be sent, once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderCreated {
    pub order_id: OrderId,
    pub trade_id: TradeId,
    pub account: AccountRef,
    pub contract: OrderContract,
    pub purpose: OrderPurpose,
    pub terms: OrderTerms,
    pub identity: NativeOrderIdentity,
    /// The plan of the trade, for which the reservation counts (30 §5).
    pub wealth_plan: Option<WealthPlan>,
    /// The most that the order can lose, held from here on. Zero for one that only reduces risk.
    pub reservation: Money,
}

/// The trading core released the order to its venue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderSubmitted {
    pub order_id: OrderId,
}

/// The order was refused or withdrawn before its release: no command of it went to a venue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderNotSent {
    pub order_id: OrderId,
    pub reason: Reason,
}

/// The venue says that the order works, with these terms: it accepted it, a query found it, or a
/// change was refused and the old terms go on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderAcked {
    pub order_id: OrderId,
    pub state: WorkingState,
    /// The terms in force.
    pub terms: OrderTerms,
    /// The ids of the venue that are new with this, oldest first.
    pub host_ids: Vec<NativeId>,
    /// What the order holds of its reservation now.
    pub reservation: Money,
    /// When a change did not take effect: why.
    pub change_refused: Option<ChangeRefused>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeRefused {
    pub reason: Reason,
    pub venue_text: Option<VenueText>,
}

/// The venue rejected the order, by a code of its list of terminal codes. What filled stands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderRejected {
    pub order_id: OrderId,
    pub class: RejectClass,
    pub reason: Reason,
    pub venue_text: Option<VenueText>,
}

/// It is not known what became of the order, so it is UNKNOWN from here on or still. An order that
/// the owner has acknowledged gets no such record: it would lose that state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderUnknown {
    pub order_id: OrderId,
    pub cause: UnknownCause,
}

/// It is proven that the venue never accepted the order (T-FSM-140).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderNotAccepted {
    pub order_id: OrderId,
}

/// The owner knows the risk of an UNKNOWN order. Nothing is released by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderOwnerAcknowledged {
    pub order_id: OrderId,
    /// The exposure that the owner had to repeat.
    pub worst_case: Money,
}

/// The owner settled the order with the broker. What it held goes over to a late-fill watch.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderResolvedOffPlatform {
    pub order_id: OrderId,
    /// The number of the broker's ticket, chat or confirmation.
    pub broker_reference: String,
    pub note: String,
}

/// The owner's texts can hold an account number, so they are not shown (17 §5).
impl fmt::Debug for OrderResolvedOffPlatform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = f.debug_struct("OrderResolvedOffPlatform");
        shown.field("order_id", &self.order_id);
        shown.finish_non_exhaustive()
    }
}

/// The late-fill watch of the order has ended, on the only evidence that can end it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LateFillWatchReleased {
    pub order_id: OrderId,
    pub evidence: WatchEvidence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WatchEvidence {
    /// The venue showed the order itself in this end, and the ledger has all it filled (T-FSM-162).
    OrderEnded(OrderEnd),
    /// T-FSM-168.
    ContractExpired,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderCancelRequested {
    pub order_id: OrderId,
    /// `None` when the owner asked for it.
    pub reason: Option<Reason>,
}

/// The venue ended the order, whether the engine had asked for it or not.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderCancelled {
    pub order_id: OrderId,
    pub venue_code: Option<String>,
    pub venue_text: Option<VenueText>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderReplaceRequested {
    pub order_id: OrderId,
    pub terms: OrderTerms,
    /// The mark that the order has from here on. `None` for an entry, which has none.
    pub mark: Option<OrderMark>,
    /// The higher amount of the old and the new terms, until the venue has answered (30 §5).
    pub reservation: Money,
}

/// The change took effect.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderReplaced {
    pub order_id: OrderId,
    pub state: WorkingState,
    /// The terms in force, as the venue named them.
    pub terms: OrderTerms,
    /// As in `OrderAcked`.
    pub host_ids: Vec<NativeId>,
    pub reservation: Money,
}

/// The venue ended the order at the end of its day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderExpired {
    pub order_id: OrderId,
}

/// The order holds nothing any more, of the risk and of the quantity. Its end is proven.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RiskReservationReleased {
    pub order_id: OrderId,
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::contract::VenueContractRef;
    use crate::enums::Side;
    use crate::event::Event;
    use crate::event::samples::{account, contract, order_id, px, reason, trade_id, usd};
    use crate::scope::VenueId;
    use crate::signal_types::OrderPrice;
    use crate::trading_types::TimeInForce;
    use std::num::NonZeroU32;

    fn terms(qty: u32, price: OrderPrice) -> OrderTerms {
        OrderTerms {
            side: Side::Buy,
            qty: NonZeroU32::new(qty).unwrap(),
            price,
            time_in_force: TimeInForce::Day,
        }
    }

    fn text() -> VenueText {
        VenueText("Order cancelled".to_owned())
    }

    pub fn samples() -> Vec<(Event, &'static str)> {
        let order_id = order_id();
        let limit = terms(10, OrderPrice::Limit(px(400)));
        let entry = OrderCreated {
            order_id,
            trade_id: trade_id(),
            account: account(),
            contract: OrderContract {
                contract_id: contract(),
                series_version: NonZeroU32::MIN,
                reference: VenueContractRef::new(VenueId::Sim, "SPXW 5900C", NonZeroU32::MIN)
                    .unwrap(),
            },
            purpose: OrderPurpose::Entry,
            terms: limit,
            identity: NativeOrderIdentity {
                connection: "7".parse().unwrap(),
                native_order_id: Some("30412".parse().unwrap()),
                client_ref: Some("I2K7Q3M9X1P0".parse().unwrap()),
            },
            wealth_plan: Some(WealthPlan::Wm231k),
            reservation: usd(4_000),
        };
        let exit = OrderCreated {
            purpose: OrderPurpose::Exit(OrderMark::HardStop),
            terms: OrderTerms {
                side: Side::Sell,
                ..terms(10, OrderPrice::Market)
            },
            identity: NativeOrderIdentity {
                connection: "7".parse().unwrap(),
                native_order_id: None,
                client_ref: None,
            },
            wealth_plan: None,
            reservation: usd(0),
            ..entry.clone()
        };
        let acked = OrderAcked {
            order_id,
            state: WorkingState::Acked,
            terms: limit,
            host_ids: vec!["1840023391".parse().unwrap()],
            reservation: usd(4_000),
            change_refused: None,
        };
        let unchanged = OrderAcked {
            state: WorkingState::Partial,
            host_ids: vec![],
            change_refused: Some(ChangeRefused {
                reason: reason(),
                venue_text: Some(text()),
            }),
            ..acked.clone()
        };
        let released =
            |evidence| Event::LateFillWatchReleased(LateFillWatchReleased { order_id, evidence });
        vec![
            (
                Event::OrderCreated(entry),
                "019b76daa87b7f5a875ca9ea93f1ed02019b76daa87b7f5a875ca9ea93f1ed010e73696d3a706170\
                 65723a53494d3118535058573a5350583a32303236313131323a353930303a4301020a5350585720\
                 35393030430100000a0080a4e80300013701053330343132010c49324b3751334d39583150300100\
                 80a0d9e61d00",
            ),
            (
                Event::OrderCreated(exit),
                "019b76daa87b7f5a875ca9ea93f1ed02019b76daa87b7f5a875ca9ea93f1ed010e73696d3a706170\
                 65723a53494d3118535058573a5350583a32303236313131323a353930303a4301020a5350585720\
                 3539303043010205010a010001370000000000",
            ),
            (
                Event::OrderSubmitted(OrderSubmitted { order_id }),
                "019b76daa87b7f5a875ca9ea93f1ed02",
            ),
            (
                Event::OrderAcked(acked),
                "019b76daa87b7f5a875ca9ea93f1ed0200000a0080a4e80300010a3138343030323333393180a0d9\
                 e61d0000",
            ),
            (
                Event::OrderAcked(unchanged),
                "019b76daa87b7f5a875ca9ea93f1ed0201000a0080a4e803000080a0d9e61d00011648414c544544\
                 5f524553554d455f5245515549524544010b68616c745f726561736f6e001264617461626173655f\
                 696e74656772697479010f4f726465722063616e63656c6c6564",
            ),
            (
                Event::OrderRejected(OrderRejected {
                    order_id,
                    class: RejectClass::Permanent,
                    reason: reason(),
                    venue_text: Some(text()),
                }),
                "019b76daa87b7f5a875ca9ea93f1ed02011648414c5445445f524553554d455f5245515549524544\
                 010b68616c745f726561736f6e001264617461626173655f696e74656772697479010f4f72646572\
                 2063616e63656c6c6564",
            ),
            (
                Event::OrderUnknown(OrderUnknown {
                    order_id,
                    cause: UnknownCause::NotFound {
                        attempt: NonZeroU32::MIN,
                    },
                }),
                "019b76daa87b7f5a875ca9ea93f1ed020301",
            ),
            (
                Event::OrderNotSent(OrderNotSent {
                    order_id,
                    reason: reason(),
                }),
                "019b76daa87b7f5a875ca9ea93f1ed021648414c5445445f524553554d455f524551554952454401\
                 0b68616c745f726561736f6e001264617461626173655f696e74656772697479",
            ),
            (
                Event::OrderNotAccepted(OrderNotAccepted { order_id }),
                "019b76daa87b7f5a875ca9ea93f1ed02",
            ),
            (
                Event::OrderOwnerAcknowledged(OrderOwnerAcknowledged {
                    order_id,
                    worst_case: usd(4_000),
                }),
                "019b76daa87b7f5a875ca9ea93f1ed0280a0d9e61d00",
            ),
            (
                Event::OrderResolvedOffPlatform(OrderResolvedOffPlatform {
                    order_id,
                    broker_reference: "T-1".to_owned(),
                    note: "No such order".to_owned(),
                }),
                "019b76daa87b7f5a875ca9ea93f1ed0203542d310d4e6f2073756368206f72646572",
            ),
            (
                released(WatchEvidence::OrderEnded(OrderEnd::Cancelled)),
                "019b76daa87b7f5a875ca9ea93f1ed020001",
            ),
            (
                released(WatchEvidence::ContractExpired),
                "019b76daa87b7f5a875ca9ea93f1ed0201",
            ),
            (
                Event::OrderCancelRequested(OrderCancelRequested {
                    order_id,
                    reason: None,
                }),
                "019b76daa87b7f5a875ca9ea93f1ed0200",
            ),
            (
                Event::OrderCancelRequested(OrderCancelRequested {
                    order_id,
                    reason: Some(reason()),
                }),
                "019b76daa87b7f5a875ca9ea93f1ed02011648414c5445445f524553554d455f5245515549524544\
                 010b68616c745f726561736f6e001264617461626173655f696e74656772697479",
            ),
            (
                Event::OrderCancelled(OrderCancelled {
                    order_id,
                    venue_code: Some("202".to_owned()),
                    venue_text: Some(text()),
                }),
                "019b76daa87b7f5a875ca9ea93f1ed020103323032010f4f726465722063616e63656c6c6564",
            ),
            (
                Event::OrderReplaceRequested(OrderReplaceRequested {
                    order_id,
                    terms: terms(12, OrderPrice::Limit(px(410))),
                    mark: Some(OrderMark::OwnerModify),
                    reservation: usd(4_920),
                }),
                "019b76daa87b7f5a875ca9ea93f1ed02000c00c0bef40300010980f889d42400",
            ),
            (
                Event::OrderReplaced(OrderReplaced {
                    order_id,
                    state: WorkingState::Partial,
                    terms: terms(12, OrderPrice::Limit(px(410))),
                    host_ids: vec!["1840023392".parse().unwrap()],
                    reservation: usd(4_920),
                }),
                "019b76daa87b7f5a875ca9ea93f1ed0201000c00c0bef40300010a3138343030323333393280f889\
                 d42400",
            ),
            (
                Event::OrderExpired(OrderExpired { order_id }),
                "019b76daa87b7f5a875ca9ea93f1ed02",
            ),
            (
                Event::RiskReservationReleased(RiskReservationReleased { order_id }),
                "019b76daa87b7f5a875ca9ea93f1ed02",
            ),
        ]
    }

    #[test]
    fn the_owners_texts_about_an_order_are_not_shown_by_debug() {
        let resolved = OrderResolvedOffPlatform {
            order_id: order_id(),
            broker_reference: "DU1234567".to_owned(),
            note: "DU1234567".to_owned(),
        };
        let shown = format!("{resolved:?}");
        assert!(shown.starts_with("OrderResolvedOffPlatform { order_id: "));
        assert!(!shown.contains("DU1234567"), "{shown}");
    }
}

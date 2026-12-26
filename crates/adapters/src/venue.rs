//! `ExecutionVenue`: the one way to a broker or to the simulated one (04 §3, 06 L15).
//!
//! The trading core calls a venue; a venue calls nobody. No call waits for the broker: what comes
//! back is an event.

use intellect_core::id::OrderId;
use intellect_core::trading_types::{
    DurableCommand, NativeId, NativeOrderIdentity, VenueCapabilities, VenueEvent, VenueQuery,
};

/// One connection to a venue.
pub trait ExecutionVenue: Send {
    fn capabilities(&self) -> &VenueCapabilities;

    /// Opens the connection, at the start and again after it was lost. When to try again is for
    /// the engine to say.
    ///
    /// `last_recorded` is the native order id that the journal took last for this venue and
    /// environment. No id is ever given twice: a venue that allocates them goes on above this one
    /// and above all that it has given out itself (05 §1a).
    fn connect(&mut self, last_recorded: Option<&NativeId>);

    /// Allocates how the venue will know a new order. It goes into the record of the order, before
    /// anything is sent (REQ-A-028).
    ///
    /// `None` while the venue can give none, because it is not connected. Asked again for the same
    /// order it gives another one, for a client reference that the journal has already.
    fn identify(&mut self, order_id: OrderId) -> Option<NativeOrderIdentity>;

    /// Writes a command to the venue. It takes one whose record is durable and nothing else
    /// (REQ-A-013).
    fn send(&mut self, command: DurableCommand);

    /// Asks the venue. A question changes nothing there, so it needs no record.
    ///
    /// The answer names the number of its question. An adapter whose venue has no numbers asks one
    /// question of a kind at a time and names the oldest that is open. It never gives an answer a
    /// higher number than that of its question: the engine would take it for newer than it is.
    ///
    /// The answer about one order that the venue has names its terms, also when the order has
    /// ended: without them a filled order can stay in doubt for good.
    fn ask(&mut self, query: VenueQuery);

    /// The next event, in the order in which they came. `None` when there is none now.
    fn next_event(&mut self) -> Option<VenueEvent>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::contract::{ContractId, Holding, VenueContractRef};
    use intellect_core::enums::Side;
    use intellect_core::num::Px;
    use intellect_core::scope::VenueId;
    use intellect_core::signal_types::OrderPrice;
    use intellect_core::time::{MonoNs, TsNs};
    use intellect_core::trading_types::{
        OrderClass, OrderContract, OrderLookup, OrderReport, OrderTerms, QuestionNo, ReplaceMode,
        ReportedContract, ReportedIds, ReportedStatus, ReportedTerms, TimeInForce, VenueCommand,
        VenueOrder, VenueReport,
    };
    use std::collections::VecDeque;
    use std::num::NonZeroU32;

    /// A venue that accepts everything at once. It can be written with nothing but the shared
    /// types, and the engine can hold it without knowing it.
    struct Accepting {
        capabilities: VenueCapabilities,
        last_native_id: u32,
        terms: Option<ReportedTerms>,
        events: VecDeque<VenueEvent>,
    }

    impl Accepting {
        fn working(&mut self, order: &VenueOrder, answer_to: Option<QuestionNo>) {
            let report = OrderReport {
                account: order.account.clone(),
                order_id: Some(order.order_id),
                ids: ReportedIds {
                    native_order_id: order.identity.native_order_id.clone(),
                    ..ReportedIds::default()
                },
                answer_to,
                terms: self.terms.clone(),
                filled: None,
                status: ReportedStatus::Working,
                venue_ts: None,
                venue_code: None,
                venue_text: None,
            };
            self.events.push_back(VenueEvent {
                ts_ns: TsNs(1),
                mono_ns: MonoNs(1),
                report: VenueReport::Order(report),
            });
        }
    }

    impl ExecutionVenue for Accepting {
        fn capabilities(&self) -> &VenueCapabilities {
            &self.capabilities
        }

        fn connect(&mut self, last_recorded: Option<&NativeId>) {
            let recorded = last_recorded.map_or(0, |id| id.to_string().parse().unwrap());
            self.last_native_id = self.last_native_id.max(recorded);
        }

        fn identify(&mut self, _order_id: OrderId) -> Option<NativeOrderIdentity> {
            self.last_native_id += 1;
            Some(NativeOrderIdentity {
                connection: "701".parse().unwrap(),
                native_order_id: Some(self.last_native_id.to_string().parse().unwrap()),
                client_ref: None,
            })
        }

        fn send(&mut self, command: DurableCommand) {
            match command.command() {
                VenueCommand::Place {
                    order,
                    contract,
                    terms,
                } => {
                    self.terms = Some(ReportedTerms {
                        contract: ReportedContract {
                            native: contract.reference.native_id().to_owned(),
                            holding: Some(Holding::Contract(contract.contract_id.clone())),
                        },
                        side: terms.side,
                        qty: intellect_core::num::Qty::new(terms.qty.get().into()),
                        price: Some(terms.price),
                        placed_ts: None,
                    });
                    self.working(order, None);
                }
                VenueCommand::Cancel { .. } | VenueCommand::Replace { .. } => {}
            }
        }

        fn ask(&mut self, query: VenueQuery) {
            if let VenueQuery::Order { no, order } = query {
                self.working(&order, Some(no));
            }
        }

        fn next_event(&mut self) -> Option<VenueEvent> {
            self.events.pop_front()
        }
    }

    fn venue() -> Box<dyn ExecutionVenue> {
        Box::new(Accepting {
            capabilities: VenueCapabilities {
                replace_mode: ReplaceMode::CancelThenPlace,
                lookup: OrderLookup::ByNativeId,
                knows_ended_orders: true,
                day_orders: vec![OrderClass::Entry],
            },
            last_native_id: 0,
            terms: None,
            events: VecDeque::new(),
        })
    }

    fn order_id() -> OrderId {
        let id = 0x019b_76da_a87b_7f5a_875c_a9ea_93f1_edc5_u128;
        OrderId::from_bytes(id.to_be_bytes()).unwrap()
    }

    fn native(id: &str) -> Option<NativeId> {
        Some(id.parse().unwrap())
    }

    #[test]
    fn a_venue_can_go_on_above_the_native_id_that_the_journal_took_last() {
        let mut venue = venue();
        for (last_recorded, next) in [
            (native("30411"), "30412"),
            // It gave out 30412, and no record of it was made.
            (native("30411"), "30413"),
            (None, "30414"),
        ] {
            venue.connect(last_recorded.as_ref());
            let identity = venue.identify(order_id()).unwrap();
            assert_eq!(identity.native_order_id, native(next));
        }
    }

    #[test]
    fn an_order_goes_to_a_venue_and_its_acknowledgement_comes_back_as_an_event() {
        let mut venue = venue();
        assert_eq!(venue.capabilities().lookup, OrderLookup::ByNativeId);
        venue.connect(None);
        let order_id = order_id();
        let identity = venue.identify(order_id).unwrap();
        let contract_id: ContractId = "SPXW:SPX:20261112:5900:C".parse().unwrap();
        let one = NonZeroU32::MIN;
        let order = VenueOrder {
            order_id,
            account: "ibkr:paper:DU1234567".parse().unwrap(),
            identity,
            host_ids: vec![],
        };
        let place = VenueCommand::Place {
            order: order.clone(),
            contract: OrderContract {
                contract_id: contract_id.clone(),
                series_version: one,
                reference: VenueContractRef::new(VenueId::Ibkr, "735184421", one).unwrap(),
            },
            terms: OrderTerms {
                side: Side::Buy,
                qty: NonZeroU32::new(200).unwrap(),
                price: OrderPrice::Limit(Px::from_micros(4_000_000)),
                time_in_force: TimeInForce::Day,
            },
        };
        venue.send(DurableCommand::after_durable_record(place));
        let no = QuestionNo(7);
        venue.ask(VenueQuery::Order { no, order });

        for answer_to in [None, Some(no)] {
            let Some(VenueReport::Order(report)) = venue.next_event().map(|event| event.report)
            else {
                panic!("no report of an order");
            };
            assert_eq!(
                (report.order_id, report.answer_to),
                (Some(order_id), answer_to)
            );
            assert_eq!(report.ids.native_order_id, native("1"));
            assert_eq!(report.status, ReportedStatus::Working);
            let holding = report.terms.and_then(|terms| terms.contract.holding);
            let expected = Holding::Contract(contract_id.clone());
            assert_eq!(holding, Some(expected));
        }
        assert_eq!(venue.next_event(), None);
    }
}

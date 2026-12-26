//! When each order passed each stage of its way (03 §3, REQ-PERF-005). It is measured beside the
//! work and decides nothing. It is not in the journal: a restart forgets it.

use intellect_core::event::{BrokerFact, Event, Record};
use intellect_core::id::OrderId;
use intellect_core::scope::VenueId;
use intellect_core::signal_types::{PipelineTrace, Stage, Stamp};
use intellect_core::time::MonoNs;
use intellect_core::trading_types::OrderPurpose;
use std::collections::BTreeMap;
use trading::account::BoundSource;

/// The way of one order, from what caused it to the first answer of the venue. The one of an entry
/// goes on to its first fill.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderTrace {
    pub order_id: OrderId,
    pub purpose: OrderPurpose,
    pub venue: VenueId,
    /// When that came in which made the engine create the order: a fill, a proposal, a price or the
    /// timer. A fill counts from its receipt, also when the core came to it later.
    pub caused_at: MonoNs,
    /// In their order. A stage that the order did not pass is not there.
    pub stamps: PipelineTrace,
    /// What bounded the quantity of a sell when it was created.
    pub bound: Option<BoundSource>,
}

/// The orders whose way is not over.
#[derive(Default)]
pub(super) struct Traces(BTreeMap<OrderId, OrderTrace>);

/// The core has just made the records of one step.
pub(super) struct Made<'a> {
    pub records: &'a [Record],
    /// When it began with the step.
    pub begun: MonoNs,
    pub now: MonoNs,
}

pub(super) const fn stamp(stage: Stage, at: MonoNs) -> Stamp {
    Stamp {
        stage,
        at,
        queued_ns: None,
    }
}

/// How long something stood in a queue. A clock that went back counts as no wait.
pub(super) fn waited(since: MonoNs, until: MonoNs) -> Option<u64> {
    Some(u64::try_from(until.0.saturating_sub(since.0)).unwrap_or(0))
}

impl Traces {
    /// Follows the orders by their records. Gives each trace that is complete.
    pub fn follow(
        &mut self,
        Made {
            records,
            begun,
            now,
        }: Made,
        bound: impl Fn(OrderId) -> Option<BoundSource>,
    ) -> Vec<OrderTrace> {
        let mut decided = Vec::new();
        let mut done = Vec::new();
        let has_fill = |it: &Record| matches!(it.event, Event::ExecutionConfirmed(_));
        let is_by_a_fill = records.iter().any(has_fill);
        for record in records {
            let received = record.mono_ns;
            match &record.event {
                Event::DecisionRecorded(decision) => decided.clone_from(&decision.trace),
                Event::OrderCreated(created) => {
                    let stamps = match created.purpose {
                        OrderPurpose::Entry => decided.clone(),
                        OrderPurpose::Protect(_) if is_by_a_fill => vec![
                            Stamp {
                                queued_ns: waited(received, begun),
                                ..stamp(Stage::FirstFill, received)
                            },
                            stamp(Stage::OrderBuilt, now),
                        ],
                        _ => vec![stamp(Stage::OrderBuilt, now)],
                    };
                    let trace = OrderTrace {
                        order_id: created.order_id,
                        purpose: created.purpose,
                        venue: created.account.venue(),
                        caused_at: received,
                        stamps,
                        bound: bound(created.order_id),
                    };
                    self.0.insert(created.order_id, trace);
                }
                Event::OrderAcked(acked) => {
                    self.passes(acked.order_id, Stage::VenueAck, received);
                    let trace = self.0.get(&acked.order_id);
                    if trace.is_some_and(|it| it.purpose != OrderPurpose::Entry) {
                        done.extend(self.0.remove(&acked.order_id));
                    }
                }
                Event::ExecutionConfirmed(confirmed) => {
                    if let BrokerFact::Fill { order, .. } = &confirmed.fact {
                        self.passes(order.order_id, Stage::FirstFill, received);
                        done.extend(self.0.remove(&order.order_id));
                    }
                }
                event => done.extend(ended(event).and_then(|order_id| self.0.remove(&order_id))),
            }
        }
        done
    }

    /// The order has passed this stage. Only the first time counts. The two last stages of a sell
    /// that protects a fill have names of their own.
    pub fn passes(&mut self, order_id: OrderId, stage: Stage, at: MonoNs) {
        let Some(trace) = self.0.get_mut(&order_id) else {
            return;
        };
        let stage = match (trace.purpose, stage) {
            (OrderPurpose::Protect(_), Stage::SocketWritten) => Stage::ProtectWritten,
            (OrderPurpose::Protect(_), Stage::VenueAck) => Stage::ProtectAck,
            (_, stage) => stage,
        };
        if trace.stamps.iter().all(|it| it.stage != stage) {
            trace.stamps.push(stamp(stage, at));
        }
    }
}

/// The order that ends with this record.
fn ended(event: &Event) -> Option<OrderId> {
    match event {
        Event::OrderNotSent(it) => Some(it.order_id),
        Event::OrderRejected(it) => Some(it.order_id),
        Event::OrderNotAccepted(it) => Some(it.order_id),
        Event::OrderCancelled(it) => Some(it.order_id),
        Event::OrderExpired(it) => Some(it.order_id),
        Event::OrderResolvedOffPlatform(it) => Some(it.order_id),
        _ => None,
    }
}

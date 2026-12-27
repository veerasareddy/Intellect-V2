//! What the topic `events` and the timeline of a trade show of a record of the journal (19 §4, §5).

use crate::types::identity::Id;
use crate::types::trading::{Fact, FactValue, JournalEvent, Reject};
use intellect_core::event::{
    BrokerFact, CommissionReported, Event, ExecutionConfirmed, OrderCreated, ProtectionChanged,
    Record, TradePlanned, UpdateStateChanged, WatchEvidence,
};
use intellect_core::id::{OrderId, TradeId};
use intellect_core::num::{Money, Pct, Px, Qty};
use intellect_core::reason::Reason;
use intellect_core::signal_types::OrderPrice;
use intellect_core::trading_types::{
    AckOutcome, CancelCause, ExecutionReport, ExpiryOutcome, Management, OrderPurpose, OrderState,
    OrderTerms, Posting, ProtectionState, TradeState,
};

/// `at` is the time of the record as a page writes it.
///
/// The task that writes the first record of another type adds what it shows. Until then a page has
/// its name and its time.
pub fn journal_event(record: &Record, at: String) -> JournalEvent {
    let (order_id, mut facts) = of_order(&record.event).unwrap_or_else(|| (None, Vec::new()));
    if order_id.is_none() {
        facts = facts_of(&record.event);
    }
    JournalEvent {
        event_id: Id(record.event_id),
        at,
        event: format!("{:?}", record.event.event_type()),
        trade_id: trade_of(record).map(Id),
        order_id: order_id.map(Id),
        facts,
        reject: match &record.event {
            Event::OrderRejected(rejected) => Some(Reject {
                reason: rejected.reason.clone().into(),
                venue_text: rejected.venue_text.clone(),
            }),
            _ => None,
        },
    }
}

/// The trade that the engine wrote beside the record. The same place holds the decision of a
/// signal, and that is no trade.
fn trade_of(record: &Record) -> Option<TradeId> {
    let is_of_a_trade = matches!(
        record.event,
        Event::TradePlanned(_)
            | Event::TradeStateChanged(_)
            | Event::OrderCreated(_)
            | Event::OrderSubmitted(_)
            | Event::OrderNotSent(_)
            | Event::OrderAcked(_)
            | Event::OrderRejected(_)
            | Event::OrderUnknown(_)
            | Event::OrderNotAccepted(_)
            | Event::OrderOwnerAcknowledged(_)
            | Event::OrderResolvedOffPlatform(_)
            | Event::LateFillWatchReleased(_)
            | Event::OrderCancelRequested(_)
            | Event::OrderCancelled(_)
            | Event::OrderReplaceRequested(_)
            | Event::OrderReplaced(_)
            | Event::OrderExpired(_)
            | Event::RiskReservationReleased(_)
            | Event::ExecutionConfirmed(_)
            | Event::ExecutionCorrected(_)
            | Event::CommissionReported(_)
            | Event::LedgerEntryPosted(_)
            | Event::AllocationChanged(_)
            | Event::ProtectionChanged(_)
            | Event::ShieldStateChanged(_)
            | Event::ReceiptIssued(_)
            | Event::TradeWindowCaptured(_)
    );
    let id = record.correlation_id.filter(|_| is_of_a_trade)?;
    TradeId::from_bytes(*id.as_bytes()).ok()
}

/// The order of a record that tells of one, with what the record says.
fn of_order(event: &Event) -> Option<(Option<OrderId>, Vec<Fact>)> {
    let (order_id, facts) = match event {
        Event::OrderCreated(created) => (created.order_id, created_facts(created)),
        Event::OrderSubmitted(it) => (it.order_id, Vec::new()),
        Event::OrderNotSent(it) => (it.order_id, vec![reason("reason", &it.reason)]),
        Event::OrderAcked(it) => {
            let mut facts = vec![text("state", it.outcome.state())];
            facts.extend(match &it.outcome {
                AckOutcome::Works(_) => None,
                AckOutcome::ChangeRefused { reason: why, .. } => {
                    Some(reason("change_refused", why))
                }
                AckOutcome::ChangeUnsettled { reason: why, .. } => {
                    Some(reason("change_unsettled", why))
                }
                AckOutcome::IncreaseNeverTookEffect => {
                    Some(text("change", "INCREASE_NEVER_TOOK_EFFECT"))
                }
                AckOutcome::SmallerTotalFilled => Some(text("change", "SMALLER_TOTAL_FILLED")),
            });
            facts.extend(terms(&it.terms));
            (it.order_id, facts)
        }
        // Its reason stands in `reject`.
        Event::OrderRejected(it) => (it.order_id, vec![text("class", it.class)]),
        Event::OrderUnknown(it) => {
            let facts = vec![
                text("cause", it.cause),
                money("reservation", it.reservation),
            ];
            (it.order_id, facts)
        }
        Event::OrderNotAccepted(it) => (it.order_id, Vec::new()),
        Event::OrderOwnerAcknowledged(it) => {
            (it.order_id, vec![money("worst_case", it.worst_case)])
        }
        Event::OrderResolvedOffPlatform(it) => {
            let reference = text("broker_reference", &it.broker_reference);
            (it.order_id, vec![reference, text("note", &it.note)])
        }
        Event::LateFillWatchReleased(it) => {
            let end = match &it.evidence {
                WatchEvidence::OrderEnded { end, .. } => OrderState::from(*end).to_string(),
                WatchEvidence::ContractExpired => "CONTRACT_EXPIRED".to_owned(),
            };
            (it.order_id, vec![text("evidence", end)])
        }
        Event::OrderCancelRequested(it) => {
            let mut facts = vec![text("cause", it.cause)];
            if let CancelCause::OwnerTakesOver { target_pct } = it.cause {
                facts.extend(target_pct.map(|pct| percent("target_pct", pct)));
            }
            (it.order_id, facts)
        }
        Event::OrderCancelled(it) => {
            let code = it.venue_code.as_ref().map(|code| text("venue_code", code));
            let words = it.venue_text.as_ref().map(|it| text("venue_text", &it.0));
            (it.order_id, code.into_iter().chain(words).collect())
        }
        Event::OrderReplaceRequested(it) => {
            let mark = it.mark.map(|mark| text("reason", mark));
            let facts = mark.into_iter().chain(terms(&it.terms));
            (it.order_id, facts.collect())
        }
        Event::OrderReplaced(it) => (it.order_id, terms(&it.terms).into()),
        Event::OrderExpired(it) => (it.order_id, Vec::new()),
        Event::RiskReservationReleased(it) => (it.order_id, Vec::new()),
        Event::ExecutionConfirmed(ExecutionConfirmed {
            fact: BrokerFact::Fill { execution, order },
            ..
        }) => {
            let mut facts = executed(execution);
            facts.push(text("state", order.state));
            (order.order_id, facts)
        }
        Event::ExecutionCorrected(it) => match &it.now.fact {
            BrokerFact::Fill { execution, order } => {
                let mut facts = executed(execution);
                facts.push(count("corrects", it.corrects.get().into()));
                (order.order_id, facts)
            }
            _ => return None,
        },
        _ => return None,
    };
    Some((Some(order_id), facts))
}

fn created_facts(created: &OrderCreated) -> Vec<Fact> {
    let (role, mark) = match created.purpose {
        OrderPurpose::Entry => ("ENTRY", None),
        OrderPurpose::Protect(mark) => ("PROTECT", Some(mark)),
        OrderPurpose::Exit(mark) => ("EXIT", Some(mark)),
        OrderPurpose::Unknown => ("UNKNOWN", None),
    };
    let mut facts = vec![text("role", role)];
    facts.extend(mark.map(|mark| text("reason", mark)));
    facts.push(text("contract", &created.contract.contract_id));
    facts.push(text("account", &created.account));
    facts.extend(terms(&created.terms));
    facts.push(money("reservation", created.reservation));
    facts
}

fn terms(terms: &OrderTerms) -> [Fact; 3] {
    [
        text("side", terms.side),
        count("qty", terms.qty.get().into()),
        match terms.price {
            OrderPrice::Limit(limit) => price("limit_px", limit),
            OrderPrice::Market => text("limit_px", "MKT"),
        },
    ]
}

fn executed(execution: &ExecutionReport) -> Vec<Fact> {
    vec![
        text("side", execution.side),
        quantity("qty", execution.qty),
        price("px", execution.px),
        text("execution", execution.key.native_exec_id()),
    ]
}

fn facts_of(event: &Event) -> Vec<Fact> {
    match event {
        Event::ConfigVersionApplied(applied) => vec![
            count("number", applied.number),
            text("cause", applied.cause),
        ],
        Event::FeedQualityChanged(change) => {
            let from = change.from.map(|from| text("from", from));
            let of = [
                text("instrument", change.instrument),
                text("provider", change.provider),
            ];
            let to = text("to", change.to);
            of.into_iter().chain(from).chain([to]).collect()
        }
        Event::VenueStateChanged(it) => vec![text("venue", it.venue), text("state", it.state)],
        Event::UpdateStateChanged(UpdateStateChanged::Installed { build }) => {
            vec![text("build", build)]
        }
        Event::TradePlanned(planned) => planned_facts(planned),
        Event::TradeStateChanged(it) => {
            let mut facts = vec![text("state", &it.state)];
            if let TradeState::Abandoned(Some(why)) = &it.state {
                facts.push(reason("not_sent", why));
            }
            facts
        }
        Event::ExecutionConfirmed(ExecutionConfirmed { fact, .. }) => broker_facts(fact),
        Event::ExecutionCorrected(it) => {
            let mut facts = broker_facts(&it.now.fact);
            facts.push(count("corrects", it.corrects.get().into()));
            facts
        }
        Event::CommissionReported(CommissionReported(fees)) => {
            let mut facts = vec![
                text("execution", fees.key.native_exec_id()),
                money("commission", fees.commission),
            ];
            facts.extend(fees.exchange.map(|fee| money("exchange_fee", fee)));
            facts
        }
        Event::LedgerEntryPosted(posted) => {
            let first = posted.lines.first().map(|line| match line.amount {
                Posting::Debit(amount) | Posting::Credit(amount) => money("amount", amount),
            });
            [text("kind", &posted.kind)]
                .into_iter()
                .chain(first)
                .collect()
        }
        Event::AllocationChanged(it) => {
            let cost = it.avg_cost.map(|cost| price("avg_cost", cost));
            let policy = text("policy", it.management.policy());
            let open = [policy, quantity("open_qty", it.open_qty)];
            open.into_iter().chain(cost).collect()
        }
        Event::ProtectionChanged(changed) => protection_facts(changed),
        Event::ShieldStateChanged(it) => {
            let judged = it.judged_at.map(|at| price("judged_at", at.price));
            [text("state", it.state)]
                .into_iter()
                .chain(judged)
                .collect()
        }
        Event::BrokerPositionObserved(it) => vec![
            text("account", &it.account),
            text("contract", &it.position.contract.native),
            quantity("qty", it.position.qty),
        ],
        Event::ReconcileMismatch(it) => {
            let broker = it.broker_qty.map(|qty| quantity("broker_qty", qty));
            let ours = [
                text("position", &it.exposure),
                quantity("ledger_qty", it.ledger_qty),
                quantity("allocated_qty", it.allocated_qty),
            ];
            ours.into_iter().chain(broker).collect()
        }
        Event::ReconcileResolved(it) => vec![text("position", &it.exposure)],
        Event::ReceiptIssued(it) => vec![
            text("status", &it.status),
            money("net", it.figures.net),
            money("fees", it.figures.fees),
        ],
        _ => Vec::new(),
    }
}

fn planned_facts(planned: &TradePlanned) -> Vec<Fact> {
    let (shield, target) = match planned.management {
        Management::SystemManaged { shield, target_pct }
        | Management::ProtectionOnly { shield, target_pct } => (Some(shield), target_pct),
        Management::UserManaged { target_pct } => (None, target_pct),
        Management::Unresolved => (None, None),
    };
    let mut facts = vec![
        text("book", planned.book),
        text("origin", planned.source.origin()),
        text("instrument", planned.instrument),
        text("policy", planned.management.policy()),
    ];
    facts.extend(shield.map(|shield| text("shield", shield)));
    facts.extend(target.map(|pct| percent("target_pct", pct)));
    facts.push(count("config_version", planned.config_version));
    facts
}

fn broker_facts(fact: &BrokerFact) -> Vec<Fact> {
    match fact {
        BrokerFact::Fill { execution, .. } | BrokerFact::Unmatched(execution) => {
            executed(execution)
        }
        BrokerFact::Expiry { report, closed_at } => {
            let (outcome, delivery) = match report.outcome {
                ExpiryOutcome::Worthless => ("WORTHLESS", None),
                ExpiryOutcome::CashSettled(delivery) => ("CASH_SETTLED", Some(delivery)),
                ExpiryOutcome::Exercised(delivery) => ("EXERCISED", Some(delivery)),
                ExpiryOutcome::Assigned(delivery) => ("ASSIGNED", Some(delivery)),
            };
            let mut facts = vec![text("outcome", outcome), quantity("qty", report.qty)];
            facts.extend(delivery.map(|delivery| money("cash", delivery.cash)));
            facts.extend(closed_at.map(|closed| price("px", closed.price)));
            facts
        }
    }
}

fn protection_facts(changed: &ProtectionChanged) -> Vec<Fact> {
    let mut facts = vec![
        text("state", &changed.state),
        count("required", changed.required_qty.into()),
        count("working", changed.working_qty.into()),
    ];
    facts.extend(
        changed
            .desired
            .map(|target| price("target_px", target.price)),
    );
    let waits_for = match &changed.state {
        ProtectionState::Obligated { waits_for } | ProtectionState::Gap { waits_for } => waits_for,
        _ => &None,
    };
    facts.extend(waits_for.as_ref().map(|why| reason("waits_for", why)));
    facts.extend(changed.exits.stop.map(|stop| text("exit", stop)));
    facts
}

fn text(name: &str, value: impl ToString) -> Fact {
    fact(name, FactValue::Text(value.to_string()))
}

fn count(name: &str, value: u64) -> Fact {
    fact(name, FactValue::Count(value))
}

fn quantity(name: &str, value: Qty) -> Fact {
    fact(name, FactValue::Qty(crate::types::text::Text(value)))
}

fn price(name: &str, value: Px) -> Fact {
    fact(name, FactValue::Price(crate::types::text::Text(value)))
}

fn percent(name: &str, value: Pct) -> Fact {
    fact(name, FactValue::Percent(crate::types::text::Text(value)))
}

fn money(name: &str, value: Money) -> Fact {
    fact(name, FactValue::Money(value.into()))
}

fn reason(name: &str, value: &Reason) -> Fact {
    fact(name, FactValue::Reason(value.clone().into()))
}

fn fact(name: &str, value: FactValue) -> Fact {
    Fact {
        name: name.to_owned(),
        value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::contract::{AllocationId, ExposureKey, Holding, VenueContractRef};
    use intellect_core::enums::{Book, FeedQuality, Shield, Side, Structure};
    use intellect_core::event::{
        AllocationChanged, CommissionReported, ConfigCause, ConfigVersionApplied,
        LedgerEntryPosted, OrderAcked, OrderCancelRequested, OrderCancelled, OrderFill,
        OrderRejected, OwnerProfileChanged, ReconcileMismatch, Stream, TradeStateChanged,
        VenueStateChanged,
    };
    use intellect_core::id::{EventId, IdempotencyKey};
    use intellect_core::market_types::{FeedQualityChanged, Provider};
    use intellect_core::num::CurrencyCode;
    use intellect_core::reason::ReasonCode;
    use intellect_core::scope::{ExecKey, InstrumentId, UnderlyingId, VenueId};
    use intellect_core::time::{MonoNs, TsNs};
    use intellect_core::trading_types::{
        EntryKind, ExpiryReport, FeeReport, LedgerAccount, LedgerLine, NativeOrderIdentity,
        OrderContract, OrderMark, RejectClass, ReportedContract, ReportedIds, StandingExits,
        TimeInForce, TradeSource, VenueState, VenueText, WorkingState,
    };
    use serde_json::{Value, json, to_value};
    use std::num::NonZeroU32;

    const ID: &str = "019b76da-a87b-7f5a-875c-a9ea93f1ed01";
    const TRADE: &str = "019b76da-a87b-7f5a-875c-a9ea93f1ed02";
    const ORDER: &str = "019b76da-a87b-7f5a-875c-a9ea93f1ed03";
    const AT: &str = "2027-03-10T09:29:15.250-05:00";
    const OPTION: &str = "SPXW:SPX:20261112:5900:C";

    fn bytes(last: u128) -> [u8; 16] {
        (0x019b_76da_a87b_7f5a_875c_a9ea_93f1_ed00_u128 + last).to_be_bytes()
    }

    /// Every record stands beside the trade.
    fn shown(event: Event) -> Value {
        let record = Record {
            event_id: EventId::from_bytes(bytes(1)).unwrap(),
            stream: Stream::System,
            ts_ns: TsNs(5),
            mono_ns: MonoNs(6),
            causation_id: None,
            correlation_id: Some(trade_id().into()),
            idempotency_key: IdempotencyKey::from_bytes([7; 32]),
            event,
        };
        to_value(journal_event(&record, AT.to_owned())).unwrap()
    }

    fn trade_id() -> TradeId {
        TradeId::from_bytes(bytes(2)).unwrap()
    }

    fn order_id() -> OrderId {
        OrderId::from_bytes(bytes(3)).unwrap()
    }

    fn px(cents: i64) -> Px {
        Px::from_micros(cents * 10_000)
    }

    fn usd(dollars: i128) -> Money {
        Money::from_micros(dollars * 1_000_000, CurrencyCode::Usd)
    }

    fn feed(from: Option<FeedQuality>, to: FeedQuality) -> Event {
        Event::FeedQualityChanged(FeedQualityChanged {
            instrument: InstrumentId::Spx,
            provider: Provider::Synthetic,
            from,
            to,
        })
    }

    fn of(kind: &str, name: &str, value: Value) -> Value {
        json!({"name": name, "value": {"kind": kind, "value": value}})
    }

    fn word(name: &str, value: &str) -> Value {
        of("TEXT", name, json!(value))
    }

    fn cash(name: &str, amount: &str) -> Value {
        of("MONEY", name, json!({"amount": amount, "currency": "USD"}))
    }

    #[test]
    fn t_api_157_a_record_is_shown_with_its_name_its_time_and_the_fields_that_it_has() {
        let expected = |name: &str, facts: Value| {
            json!({
                "event_id": ID, "at": AT, "event": name, "trade_id": null, "order_id": null,
                "facts": facts, "reject": null,
            })
        };
        let [instrument, provider] = [word("instrument", "SPX"), word("provider", "synthetic")];
        let changed = feed(Some(FeedQuality::Live), FeedQuality::Stale);
        let facts = json!([
            instrument,
            provider,
            word("from", "LIVE"),
            word("to", "STALE")
        ]);
        assert_eq!(shown(changed), expected("FeedQualityChanged", facts));
        // At the start of a subscription there is no state before.
        let facts = json!([instrument, provider, word("to", "WARMING")]);
        let begun = feed(None, FeedQuality::Warming);
        assert_eq!(shown(begun), expected("FeedQualityChanged", facts));

        let (venue, state) = (VenueId::Ibkr, VenueState::Down);
        let lost = Event::VenueStateChanged(VenueStateChanged { venue, state });
        let facts = json!([word("venue", "ibkr"), word("state", "DOWN")]);
        assert_eq!(shown(lost), expected("VenueStateChanged", facts));

        let applied = Event::ConfigVersionApplied(ConfigVersionApplied {
            number: 3,
            body: "{}".to_owned(),
            cause: ConfigCause::OwnerEdit,
            changes: Vec::new(),
        });
        let facts = json!([of("COUNT", "number", json!(3)), word("cause", "OWNER_EDIT")]);
        assert_eq!(shown(applied), expected("ConfigVersionApplied", facts));
        let build = "2.1.0 0123abc".to_owned();
        let installed = Event::UpdateStateChanged(UpdateStateChanged::Installed { build });
        let facts = json!([word("build", "2.1.0 0123abc")]);
        assert_eq!(shown(installed), expected("UpdateStateChanged", facts));

        let other = Event::OwnerProfileChanged(OwnerProfileChanged::PasswordChanged);
        assert_eq!(shown(other), expected("OwnerProfileChanged", json!([])));
    }

    /// The shown record of an order or of the trade alone.
    fn is_shown(event: Event, order: Option<&str>, facts: &[Value]) {
        let shown = shown(event);
        assert_eq!(shown["trade_id"], TRADE, "{shown}");
        assert_eq!(shown["order_id"], json!(order), "{shown}");
        assert_eq!(shown["facts"], json!(facts), "{shown}");
        assert_eq!(shown["reject"], Value::Null, "{shown}");
    }

    fn sell(price: OrderPrice) -> OrderTerms {
        OrderTerms {
            side: Side::Sell,
            qty: NonZeroU32::new(10).unwrap(),
            price,
            time_in_force: TimeInForce::Day,
        }
    }

    fn sold(limit: Value) -> [Value; 3] {
        [word("side", "SELL"), of("COUNT", "qty", json!(10)), limit]
    }

    #[test]
    fn t_api_044_each_record_of_an_order_names_it_and_says_what_was_asked_and_answered() {
        let order_id = order_id();
        let account: intellect_core::scope::AccountRef = "ibkr:paper:DU1234567".parse().unwrap();
        let created = |purpose, price| {
            Event::OrderCreated(OrderCreated {
                order_id,
                trade_id: trade_id(),
                account: account.clone(),
                contract: OrderContract {
                    contract_id: OPTION.parse().unwrap(),
                    series_version: NonZeroU32::MIN,
                    reference: VenueContractRef::new(VenueId::Ibkr, "735184421", NonZeroU32::MIN)
                        .unwrap(),
                },
                purpose,
                terms: sell(price),
                identity: NativeOrderIdentity {
                    connection: "7".parse().unwrap(),
                    native_order_id: None,
                    client_ref: None,
                },
                wealth_plan: None,
                reservation: usd(0),
                without_list: Some(false),
            })
        };
        let [side, qty, market] = sold(word("limit_px", "MKT"));
        let known = [
            word("contract", OPTION),
            word("account", "ibkr:paper:••••4567"),
        ];
        let [contract, on] = known;
        let facts = [
            word("role", "EXIT"),
            word("reason", "HARD_STOP"),
            contract.clone(),
            on.clone(),
            side.clone(),
            qty.clone(),
            market,
            cash("reservation", "0.00"),
        ];
        let stop = OrderPurpose::Exit(OrderMark::HardStop);
        is_shown(created(stop, OrderPrice::Market), Some(ORDER), &facts);
        let limit = of("PRICE", "limit_px", json!("4.10"));
        for (purpose, role) in [
            (OrderPurpose::Entry, "ENTRY"),
            (OrderPurpose::Unknown, "UNKNOWN"),
        ] {
            let facts = [
                word("role", role),
                contract.clone(),
                on.clone(),
                side.clone(),
                qty.clone(),
                limit.clone(),
                cash("reservation", "0.00"),
            ];
            let order = created(purpose, OrderPrice::Limit(px(410)));
            is_shown(order, Some(ORDER), &facts);
        }

        let acked = |outcome| {
            Event::OrderAcked(OrderAcked {
                order_id,
                outcome,
                terms: sell(OrderPrice::Limit(px(410))),
                host_ids: vec![],
                reservation: usd(0),
            })
        };
        let works = AckOutcome::Works(WorkingState::Acked);
        let facts = [word("state", "ACKED"), side, qty, limit];
        is_shown(acked(works), Some(ORDER), &facts);
        let late = shown(acked(AckOutcome::ChangeRefused {
            state: WorkingState::Partial,
            reason: Reason::new(ReasonCode::VenueNotReady, []),
            venue_text: None,
        }));
        assert_eq!(late["facts"][0]["value"]["value"], "PARTIAL");
        assert_eq!(late["facts"][1]["name"], "change_refused");
        assert_eq!(late["facts"][1]["value"]["kind"], "REASON");

        let cause = CancelCause::OwnerTakesOver {
            target_pct: Some(Pct::from_micros(250_000)),
        };
        let asked = Event::OrderCancelRequested(OrderCancelRequested {
            order_id,
            cause,
            is_wish: false,
        });
        let facts = [
            word("cause", &cause.to_string()),
            of("PERCENT", "target_pct", json!("0.25")),
        ];
        is_shown(asked, Some(ORDER), &facts);
        let cancelled = Event::OrderCancelled(OrderCancelled {
            order_id,
            venue_code: Some("202".to_owned()),
            venue_text: Some(VenueText("Order Canceled".to_owned())),
            host_ids: vec![],
        });
        let facts = [
            word("venue_code", "202"),
            word("venue_text", "Order Canceled"),
        ];
        is_shown(cancelled, Some(ORDER), &facts);

        let rejected = shown(Event::OrderRejected(OrderRejected {
            order_id,
            class: RejectClass::Temporary,
            reason: Reason::new(ReasonCode::VenueNotReady, []),
            venue_text: Some(VenueText("Not now".to_owned())),
            host_ids: vec![],
        }));
        assert_eq!(rejected["facts"], json!([word("class", "TEMPORARY")]));
        assert_eq!(rejected["reject"]["reason_code"], "VENUE_NOT_READY");
        assert_eq!(rejected["reject"]["venue_text"], "Not now");
        assert_eq!(rejected["order_id"], ORDER);
    }

    #[test]
    fn t_api_044_an_execution_its_correction_and_an_end_at_expiry_are_told_apart() {
        let key = |seq| {
            let seq = NonZeroU32::new(seq).unwrap();
            ExecKey::new("ibkr:paper:DU1234567".parse().unwrap(), "E1", seq).unwrap()
        };
        let contract = || ReportedContract {
            native: "735184421".to_owned(),
            holding: None,
        };
        let execution = |seq, cents| ExecutionReport {
            key: key(seq),
            ids: ReportedIds::default(),
            contract: contract(),
            side: Side::Sell,
            qty: Qty::new(4),
            px: px(cents),
            venue_ts: None,
        };
        let order = OrderFill {
            order_id: order_id(),
            state: OrderState::Partial,
            filled_qty: 4,
            avg_px: None,
            reservation: usd(0),
        };
        let fact = BrokerFact::Fill {
            execution: execution(1, 410),
            order,
        };
        let confirmed = |fact| ExecutionConfirmed {
            fact,
            trade_id: Some(trade_id()),
        };
        let filled = |price: &str| {
            [
                word("side", "SELL"),
                of("QTY", "qty", json!("4")),
                of("PRICE", "px", json!(price)),
                word("execution", "E1"),
            ]
        };
        let with = |facts: [Value; 4], more: Value| [facts.to_vec(), vec![more]].concat();
        let state = word("state", "PARTIAL");
        let facts = with(filled("4.10"), state);
        is_shown(
            Event::ExecutionConfirmed(confirmed(fact)),
            Some(ORDER),
            &facts,
        );
        let corrects = of("COUNT", "corrects", json!(1));
        let corrected = |fact| {
            Event::ExecutionCorrected(intellect_core::event::ExecutionCorrected {
                now: confirmed(fact),
                corrects: NonZeroU32::MIN,
            })
        };
        let facts = with(filled("4.05"), corrects);
        let fact = BrokerFact::Fill {
            execution: execution(2, 405),
            order,
        };
        is_shown(corrected(fact), Some(ORDER), &facts);
        // It has no order, and the page still sees that it is a correction.
        let fact = BrokerFact::Unmatched(execution(2, 405));
        is_shown(corrected(fact), None, &facts);
        let fact = BrokerFact::Unmatched(execution(1, 410));
        let event = Event::ExecutionConfirmed(confirmed(fact));
        is_shown(event, None, &filled("4.10"));

        let fact = BrokerFact::Expiry {
            report: ExpiryReport {
                key: key(1),
                contract: contract(),
                qty: Qty::new(4),
                outcome: ExpiryOutcome::Worthless,
                venue_ts: None,
            },
            closed_at: None,
        };
        let facts = [word("outcome", "WORTHLESS"), of("QTY", "qty", json!("4"))];
        is_shown(Event::ExecutionConfirmed(confirmed(fact)), None, &facts);

        let fees = CommissionReported(FeeReport {
            key: key(1),
            commission: usd(6),
            exchange: Some(usd(2)),
        });
        let facts = [
            word("execution", "E1"),
            cash("commission", "6.00"),
            cash("exchange_fee", "2.00"),
        ];
        is_shown(Event::CommissionReported(fees), None, &facts);
        let line = |amount| LedgerLine {
            account: LedgerAccount::Cash,
            amount,
        };
        let posted = Event::LedgerEntryPosted(LedgerEntryPosted {
            account: "ibkr:paper:DU1234567".parse().unwrap(),
            book: Book::Paper,
            trade_id: Some(trade_id()),
            kind: EntryKind::Fee(key(1)),
            lines: vec![line(Posting::Debit(usd(8))), line(Posting::Credit(usd(8)))],
        });
        let facts = [word("kind", "FEE"), cash("amount", "8.00")];
        is_shown(posted, None, &facts);
    }

    #[test]
    fn t_api_044_a_trade_says_how_it_was_planned_what_it_holds_and_what_protects_it() {
        let management = Management::SystemManaged {
            shield: Shield::Rapid,
            target_pct: Some(Pct::from_micros(30_000)),
        };
        let planned = Event::TradePlanned(TradePlanned {
            trade_id: trade_id(),
            account: "ibkr:paper:DU1234567".parse().unwrap(),
            book: Book::Paper,
            continuation_of: None,
            source: TradeSource::External,
            management,
            instrument: UnderlyingId::Spx,
            structure: Structure::Single,
            config_version: 43,
            vix_at_entry: None,
        });
        let facts = [
            word("book", "PAPER"),
            word("origin", "EXTERNAL"),
            word("instrument", "SPX"),
            word("policy", "SYSTEM_MANAGED"),
            word("shield", "RAPID"),
            of("PERCENT", "target_pct", json!("0.03")),
            of("COUNT", "config_version", json!(43)),
        ];
        is_shown(planned, None, &facts);

        let why = Reason::new(ReasonCode::VenueNotReady, []);
        let abandoned = shown(Event::TradeStateChanged(TradeStateChanged {
            trade_id: trade_id(),
            state: TradeState::Abandoned(Some(why.clone())),
        }));
        assert_eq!(abandoned["facts"][0], word("state", "ABANDONED"));
        let not_sent = &abandoned["facts"][1];
        assert_eq!(not_sent["name"], "not_sent");
        assert_eq!(not_sent["value"]["value"]["reason_code"], "VENUE_NOT_READY");

        let exposure = ExposureKey {
            account: "ibkr:paper:DU1234567".parse().unwrap(),
            holding: Holding::Contract(OPTION.parse().unwrap()),
        };
        let allocation = AllocationId {
            exposure: exposure.clone(),
            trade_id: trade_id(),
        };
        let held = Event::AllocationChanged(AllocationChanged {
            allocation: allocation.clone(),
            management,
            open_qty: Qty::new(10),
            avg_cost: Some(px(400)),
            lots: vec![],
            execution: None,
        });
        let facts = [
            word("policy", "SYSTEM_MANAGED"),
            of("QTY", "open_qty", json!("10")),
            of("PRICE", "avg_cost", json!("4.00")),
        ];
        is_shown(held, None, &facts);

        let gap = shown(Event::ProtectionChanged(ProtectionChanged {
            allocation,
            state: ProtectionState::Gap {
                waits_for: Some(why),
            },
            required_qty: 10,
            working_qty: 4,
            executable_sell_qty: 4,
            desired: None,
            exits: StandingExits::default(),
            adjustments: vec![],
            overlap: None,
        }));
        let facts = &gap["facts"];
        assert_eq!(facts[0], word("state", "GAP"));
        assert_eq!(facts[1], of("COUNT", "required", json!(10)));
        assert_eq!(facts[2], of("COUNT", "working", json!(4)));
        assert_eq!(facts[3]["name"], "waits_for");
        assert_eq!(facts.as_array().unwrap().len(), 4);

        // What is beside a trade but belongs to the account names no trade.
        let mismatch = shown(Event::ReconcileMismatch(ReconcileMismatch {
            exposure,
            broker_qty: Some(Qty::new(9)),
            ledger_qty: Qty::new(10),
            allocated_qty: Qty::new(10),
        }));
        assert_eq!(mismatch["trade_id"], Value::Null);
        let position = "ibkr:paper:••••4567:SPXW:SPX:20261112:5900:C";
        assert_eq!(mismatch["facts"][0], word("position", position));
        assert_eq!(mismatch["facts"][3], of("QTY", "broker_qty", json!("9")));
    }
}

//! What the pages get and send about trades (19 §4, §5).

use crate::envelope::ShownReason;
use crate::types::identity::Id;
use crate::types::text::{Text, words};
use intellect_core::enums::Side;
use intellect_core::id::{EventId, OrderId, TradeId};
use intellect_core::num::{CurrencyCode, Money, Pct, Px, Qty};
use intellect_core::trading_types;
use serde::{Deserialize, Serialize};
use ts_rs::{Config, TS};

words! {
    Side { Buy, Sell }
}

/// The state of an order by its name in 08, without the cause that `core` keeps with some.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OrderState {
    Created,
    NotSent,
    Submitting,
    Acked,
    Partial,
    Filled,
    Rejected,
    CancelPending,
    Cancelled,
    ReplacePending,
    Expired,
    Unknown,
    UnknownOwnerAcknowledged,
    OffPlatformResolved,
    NotAccepted,
}

impl From<trading_types::OrderState> for OrderState {
    fn from(state: trading_types::OrderState) -> Self {
        use trading_types::OrderState as Core;
        match state {
            Core::Created => Self::Created,
            Core::NotSent => Self::NotSent,
            Core::Submitting => Self::Submitting,
            Core::Acked => Self::Acked,
            Core::Partial => Self::Partial,
            Core::Filled => Self::Filled,
            Core::Rejected(_) => Self::Rejected,
            Core::CancelPending => Self::CancelPending,
            Core::Cancelled => Self::Cancelled,
            Core::ReplacePending => Self::ReplacePending,
            Core::Expired => Self::Expired,
            Core::Unknown(_) => Self::Unknown,
            Core::UnknownOwnerAcknowledged => Self::UnknownOwnerAcknowledged,
            Core::OffPlatformResolved => Self::OffPlatformResolved,
            Core::NotAccepted => Self::NotAccepted,
        }
    }
}

/// The sign of a position in words. Its quantity stands beside it without one.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum PositionSide {
    Long,
    Short,
}

/// An amount of money with its currency (05 §2).
#[derive(Debug, Serialize, TS)]
pub struct Amount {
    amount: String,
    currency: Text<CurrencyCode>,
}

impl From<Money> for Amount {
    fn from(money: Money) -> Self {
        Self {
            amount: money.amount_text(),
            currency: Text(money.currency()),
        }
    }
}

/// Why the venue rejected an order (ADR-0040).
#[derive(Debug, Serialize, TS)]
pub struct Reject {
    #[serde(flatten)]
    pub reason: ShownReason,
    // The broker's own words, unchanged: a page shows them as text, never as markup.
    pub venue_text: Option<String>,
}

/// One record of the journal: a step of `trades.timeline`, and an entry of the topic `events`.
#[derive(Debug, Serialize, TS)]
pub struct JournalEvent {
    pub event_id: Id<EventId>,
    // With milliseconds.
    pub at: String,
    // The type of the record (10 §2), such as `OrderAcked`. Each milestone adds some, so a page
    // shows one that it has no words for under this name.
    pub event: String,
    pub trade_id: Option<Id<TradeId>>,
    pub order_id: Option<Id<OrderId>>,
    pub facts: Vec<Fact>,
    // `null` unless the venue rejected the order.
    pub reject: Option<Reject>,
}

/// A value of a record, under the name of its field there.
#[derive(Debug, Serialize, TS)]
pub struct Fact {
    pub name: String,
    pub value: FactValue,
}

/// The kind says how a page writes the value, also of a record that it does not know.
#[derive(Debug, Serialize, TS)]
#[serde(tag = "kind", content = "value", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FactValue {
    // An account in it is masked.
    Text(String),
    Count(u64),
    Qty(Text<Qty>),
    Price(Text<Px>),
    Percent(Text<Pct>),
    Money(Amount),
    Reason(ShownReason),
}

/// The request of every query about one trade.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct TradeRequest {
    pub trade_id: Id<TradeId>,
}

/// The answer to `trades.timeline`: every record of the trade, the oldest first.
#[derive(Debug, Serialize, TS)]
pub struct TradeTimeline {
    pub events: Vec<JournalEvent>,
}

pub(crate) fn declarations(cfg: &Config) -> Vec<String> {
    vec![
        OrderState::decl(cfg),
        PositionSide::decl(cfg),
        Amount::decl(cfg),
        Reject::decl(cfg),
        JournalEvent::decl(cfg),
        Fact::decl(cfg),
        FactValue::decl(cfg),
        TradeRequest::decl(cfg),
        TradeTimeline::decl(cfg),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::typescript_config;
    use intellect_core::reason::ReasonCode;
    use serde::de::DeserializeOwned;
    use serde_json::{Value, from_value, json, to_value};

    const CONTRACT: &str = include_str!("../../../../docs/spec/interface/19-ui-contract.md");
    const AT: &str = "2026-11-12T10:31:05.123-05:00";
    const EVENT: &str = "019b76da-a87b-7f5a-875c-a9ea93f1ed01";
    const TRADE: &str = "019b76da-a87b-7f5a-875c-a9ea93f1ed02";
    const ORDER: &str = "019b76da-a87b-7f5a-875c-a9ea93f1ed03";

    fn id<T>(text: &str) -> Id<T>
    where
        Id<T>: DeserializeOwned,
    {
        from_value(json!(text)).unwrap()
    }

    /// The first example of 19 after `start`.
    fn example(start: &str) -> Value {
        let (_, rest) = CONTRACT.split_once(start).unwrap();
        let (_, rest) = rest.split_once("```json\n").unwrap();
        serde_json::from_str(rest.split_once("```").unwrap().0).unwrap()
    }

    fn rejected() -> Reject {
        let evidence = json!({"venue": "ibkr", "venue_code": "201"});
        Reject {
            reason: ShownReason::new(ReasonCode::VenueRejected, evidence.as_object().unwrap()),
            venue_text: Some("The broker's own words, unchanged".to_owned()),
        }
    }

    #[test]
    fn t_api_044_a_rejected_order_is_shown_as_in_19() {
        let example = &example("**A rejected order.**")["reject"];
        let written = to_value(rejected()).unwrap();
        // The example cuts the text of the registry short.
        let start = example["message"].as_str().unwrap().strip_suffix('…');
        let message = written["message"].as_str().unwrap();
        assert!(message.starts_with(start.unwrap()), "{message}");
        let mut expected = example.clone();
        expected["message"] = written["message"].clone();
        assert_eq!(written, expected);

        let silent = Reject {
            venue_text: None,
            ..rejected()
        };
        expected["venue_text"] = Value::Null;
        assert_eq!(to_value(silent).unwrap(), expected);
    }

    #[test]
    fn t_api_044_a_record_shows_its_type_and_each_value_by_its_kind() {
        let fact = |name: &str, value| Fact {
            name: name.to_owned(),
            value,
        };
        let fees = Money::parse("-6.5", "USD").unwrap();
        let share = Text("0.25".parse().unwrap());
        let seconds = json!({"seconds_left": 7});
        let reason = ShownReason::new(ReasonCode::SignInWait, seconds.as_object().unwrap());
        let record = JournalEvent {
            event_id: id(EVENT),
            at: AT.to_owned(),
            event: "OrderRejected".to_owned(),
            trade_id: Some(id(TRADE)),
            order_id: Some(id(ORDER)),
            facts: vec![
                fact("state", FactValue::Text("REJECTED".to_owned())),
                fact("revision", FactValue::Count(2)),
                fact("qty", FactValue::Qty(Text("10".parse().unwrap()))),
                fact("limit_px", FactValue::Price(Text("4.20".parse().unwrap()))),
                fact("target_pct", FactValue::Percent(share)),
                fact("fees", FactValue::Money(fees.into())),
                fact("reason", FactValue::Reason(reason)),
            ],
            reject: Some(rejected()),
        };
        let mut written = to_value(&record).unwrap();
        assert_eq!(written["reject"], to_value(rejected()).unwrap());
        written["reject"] = Value::Null;
        let wait = "Too many wrong entries. Try again in 7 seconds";
        assert_eq!(
            written,
            json!({
                "event_id": EVENT, "at": AT, "event": "OrderRejected",
                "trade_id": TRADE, "order_id": ORDER,
                "facts": [
                    {"name": "state", "value": {"kind": "TEXT", "value": "REJECTED"}},
                    {"name": "revision", "value": {"kind": "COUNT", "value": 2}},
                    {"name": "qty", "value": {"kind": "QTY", "value": "10"}},
                    {"name": "limit_px", "value": {"kind": "PRICE", "value": "4.20"}},
                    {"name": "target_pct", "value": {"kind": "PERCENT", "value": "0.25"}},
                    {"name": "fees", "value": {
                        "kind": "MONEY", "value": {"amount": "-6.50", "currency": "USD"}}},
                    {"name": "reason", "value": {
                        "kind": "REASON",
                        "value": {"reason_code": "SIGN_IN_WAIT", "message": wait}}},
                ],
                "reject": null,
            })
        );

        // What a record does not have is null and never left out.
        let of_no_trade = JournalEvent {
            event: "ConfigApplied".to_owned(),
            trade_id: None,
            order_id: None,
            facts: Vec::new(),
            reject: None,
            ..record
        };
        assert_eq!(
            to_value(of_no_trade).unwrap(),
            json!({
                "event_id": EVENT, "at": AT, "event": "ConfigApplied",
                "trade_id": null, "order_id": null, "facts": [], "reject": null,
            })
        );
    }

    #[test]
    fn the_state_of_an_order_has_the_name_that_core_gives_it() {
        use intellect_core::trading_types::{OrderState as Core, RejectClass, UnknownCause};
        let states = [
            Core::Created,
            Core::NotSent,
            Core::Submitting,
            Core::Acked,
            Core::Partial,
            Core::Filled,
            Core::Rejected(RejectClass::Permanent),
            Core::CancelPending,
            Core::Cancelled,
            Core::ReplacePending,
            Core::Expired,
            Core::Unknown(UnknownCause::SubmitUnanswered),
            Core::UnknownOwnerAcknowledged,
            Core::OffPlatformResolved,
            Core::NotAccepted,
        ];
        let mut names = Vec::new();
        for state in states {
            let name = state.to_string();
            assert_eq!(to_value(OrderState::from(state)).unwrap(), json!(name));
            names.push(format!("\"{name}\""));
        }
        // So the page knows all of them and no other.
        assert_eq!(
            OrderState::decl(&typescript_config()),
            format!("type OrderState = {};", names.join(" | "))
        );
    }

    #[test]
    fn t_api_044_a_query_about_a_trade_names_it_and_nothing_else() {
        let read = from_value::<TradeRequest>;
        let request = read(json!({"trade_id": TRADE})).unwrap();
        assert_eq!(request.trade_id, id(TRADE));
        let refused = |body: Value| read(body).unwrap_err().to_string();
        let more = refused(json!({"trade_id": TRADE, "limit": 5}));
        assert!(more.starts_with("unknown field `limit`"), "{more}");
        assert_eq!(refused(json!({})), "missing field `trade_id`");
        // The short name that a page shows is no identity.
        let short = refused(json!({"trade_id": "T-F1EDC5"}));
        assert_eq!(short, "not the lower-case text of a version-7 UUID");
    }

    #[test]
    fn in_typescript_a_fact_has_a_kind_with_its_value() {
        let cfg = &typescript_config();
        assert_eq!(
            FactValue::decl(cfg),
            "type FactValue = { \"kind\": \"TEXT\", \"value\": string } | \
             { \"kind\": \"COUNT\", \"value\": number } | \
             { \"kind\": \"QTY\", \"value\": string } | \
             { \"kind\": \"PRICE\", \"value\": string } | \
             { \"kind\": \"PERCENT\", \"value\": string } | \
             { \"kind\": \"MONEY\", \"value\": Amount } | \
             { \"kind\": \"REASON\", \"value\": ShownReason };"
        );
        assert_eq!(
            Reject::decl(cfg),
            "type Reject = { venue_text: string | null, reason_code: string, message: string, };"
        );
    }
}

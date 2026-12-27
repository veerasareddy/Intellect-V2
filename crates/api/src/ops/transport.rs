//! The calls of the bridge for topics (19 §5). They are not operations and have no owner.

use crate::types::text::NoFields;
use intellect_core::contract::ExpiryDate;
use intellect_core::rule::TimeFrame;
use serde::de::value::Error as ValueError;
use serde::de::{Error, IntoDeserializer};
use serde::{Deserialize, Deserializer, Serialize};
use std::fmt;
use ts_rs::TS;

// The variants hold types of their own because `ts-rs` warns about `deny_unknown_fields` on an enum.
#[derive(Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum TopicCall {
    Subscribe(TopicList),
    Unsubscribe(TopicList),
    Resync(OneTopic),
    /// The page still reads: its answer to a heartbeat (ADR-0053).
    Heartbeat(NoFields),
}

#[derive(Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct TopicList {
    pub topics: Vec<Topic>,
}

#[derive(Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct OneTopic {
    pub topic: Topic,
}

/// Every topic of this build. On the wire it is its name, and its key behind a colon.
///
/// A symbol is a plain text here, because one that this build does not trade has a refusal of its
/// own.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, TS)]
#[ts(
    type = r#""system" | "config" | "mode" | "safety" | "alerts" | "health" | "latency" | "studio" | "events" | "player" | "orders" | "positions" | "protection" | "trades" | "receipts" | "decisions" | "scanners" | "risk" | `quotes:${string}` | `${"chain" | "bars"}:${string}:${string}`"#
)]
pub enum Topic {
    /// The platform mode, the sessions of today and the planned stop.
    System,
    Config,
    Mode,
    Safety,
    /// Those that wait for the owner.
    Alerts,
    /// The invariants, the ages of the feeds and Doctor.
    Health,
    /// How long the orders take from stage to stage.
    Latency,
    Studio,
    /// The newest records of the journal.
    Events,
    /// The session that is played.
    Player,
    /// Those of the single-leg trades that work, and the recent ones.
    Orders,
    /// What the single-leg trades hold.
    Positions,
    /// What protects it.
    Protection,
    /// The single-leg trades that are open, and those of today.
    Trades,
    /// Theirs of today.
    Receipts,
    /// What became of the last signals and orders.
    Decisions,
    /// Those that were applied, and each signal.
    Scanners,
    /// The loss counted today with its limits.
    Risk,
    /// Of the instrument with this symbol.
    Quotes(String),
    /// Of the options on this symbol that expire on this date.
    Chain(String, ExpiryDate),
    /// Of an instrument or of a contract on this time frame.
    Bars(String, TimeFrame),
}

impl Topic {
    fn read(text: &str) -> Option<Self> {
        // The name of a contract has colons itself.
        if let Some(chart) = text.strip_prefix("bars:") {
            let (of, time_frame) = chart.rsplit_once(':')?;
            let time_frame = IntoDeserializer::<ValueError>::into_deserializer(time_frame);
            let time_frame = TimeFrame::deserialize(time_frame).ok()?;
            return Some(Self::Bars(of.to_owned(), time_frame));
        }
        let mut parts = text.split(':');
        let topic = match parts.next()? {
            "system" => Self::System,
            "config" => Self::Config,
            "mode" => Self::Mode,
            "safety" => Self::Safety,
            "alerts" => Self::Alerts,
            "health" => Self::Health,
            "latency" => Self::Latency,
            "studio" => Self::Studio,
            "events" => Self::Events,
            "player" => Self::Player,
            "orders" => Self::Orders,
            "positions" => Self::Positions,
            "protection" => Self::Protection,
            "trades" => Self::Trades,
            "receipts" => Self::Receipts,
            "decisions" => Self::Decisions,
            "scanners" => Self::Scanners,
            "risk" => Self::Risk,
            "quotes" => Self::Quotes(parts.next()?.to_owned()),
            "chain" => Self::Chain(parts.next()?.to_owned(), parts.next()?.parse().ok()?),
            _ => return None,
        };
        parts.next().is_none().then_some(topic)
    }
}

impl fmt::Display for Topic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::System => f.write_str("system"),
            Self::Config => f.write_str("config"),
            Self::Mode => f.write_str("mode"),
            Self::Safety => f.write_str("safety"),
            Self::Alerts => f.write_str("alerts"),
            Self::Health => f.write_str("health"),
            Self::Latency => f.write_str("latency"),
            Self::Studio => f.write_str("studio"),
            Self::Events => f.write_str("events"),
            Self::Player => f.write_str("player"),
            Self::Orders => f.write_str("orders"),
            Self::Positions => f.write_str("positions"),
            Self::Protection => f.write_str("protection"),
            Self::Trades => f.write_str("trades"),
            Self::Receipts => f.write_str("receipts"),
            Self::Decisions => f.write_str("decisions"),
            Self::Scanners => f.write_str("scanners"),
            Self::Risk => f.write_str("risk"),
            Self::Quotes(symbol) => write!(f, "quotes:{symbol}"),
            Self::Chain(symbol, expiry) => write!(f, "chain:{symbol}:{expiry}"),
            Self::Bars(of, time_frame) => {
                write!(f, "bars:{of}:")?;
                time_frame.serialize(f)
            }
        }
    }
}

impl<'de> Deserialize<'de> for Topic {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        let topic = Self::read(&text);
        topic.ok_or_else(|| D::Error::custom(format_args!("there is no topic `{text}`")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::typescript_config;
    use serde_json::{Value, from_value, json};

    const SPEC: &str = include_str!("../../../../docs/spec/interface/19-ui-contract.md");

    fn refused(call: Value) -> String {
        from_value::<TopicCall>(call).unwrap_err().to_string()
    }

    fn chain() -> Topic {
        Topic::Chain("SPX".to_owned(), "20261112".parse().unwrap())
    }

    fn bars(of: &str, time_frame: TimeFrame) -> Topic {
        Topic::Bars(of.to_owned(), time_frame)
    }

    #[test]
    fn the_calls_are_read_as_19_writes_them() {
        let (_, after) = SPEC.split_once("three transport calls").unwrap();
        let (_, block) = after.split_once("```json\n").unwrap();
        let written = block.split_once("```").unwrap().0.lines();
        let written = written.map(|line| serde_json::from_str::<TopicCall>(line).unwrap());
        let quotes = Topic::Quotes("SPX".to_owned());
        let expected = [
            TopicCall::Subscribe(TopicList {
                topics: vec![
                    Topic::Mode,
                    Topic::Safety,
                    Topic::Positions,
                    Topic::Orders,
                    quotes,
                    chain(),
                ],
            }),
            TopicCall::Unsubscribe(TopicList {
                topics: vec![chain()],
            }),
            TopicCall::Resync(OneTopic {
                topic: Topic::Orders,
            }),
        ];
        assert_eq!(written.collect::<Vec<_>>(), expected);
        // The fourth one stands in the rule of the heartbeat.
        let (_, after) = SPEC.split_once("with the transport call\n  `").unwrap();
        let (call, _) = after.split_once('`').unwrap();
        assert_eq!(
            serde_json::from_str::<TopicCall>(call).unwrap(),
            TopicCall::Heartbeat(NoFields {})
        );
    }

    #[test]
    fn a_topic_prints_the_name_that_it_was_read_from() {
        for (name, topic) in [
            ("system", Topic::System),
            ("config", Topic::Config),
            ("mode", Topic::Mode),
            ("safety", Topic::Safety),
            ("alerts", Topic::Alerts),
            ("health", Topic::Health),
            ("latency", Topic::Latency),
            ("studio", Topic::Studio),
            ("events", Topic::Events),
            ("player", Topic::Player),
            ("orders", Topic::Orders),
            ("positions", Topic::Positions),
            ("protection", Topic::Protection),
            ("trades", Topic::Trades),
            ("receipts", Topic::Receipts),
            ("decisions", Topic::Decisions),
            ("scanners", Topic::Scanners),
            ("risk", Topic::Risk),
            // Whether it is traded is for the engine to say.
            ("quotes:ES", Topic::Quotes("ES".to_owned())),
            ("chain:SPX:20261112", chain()),
            ("bars:SPX:5m", bars("SPX", TimeFrame::Min5)),
            // The name of a contract has colons itself.
            (
                "bars:SPXW:SPX:20261112:6000:C:2m",
                bars("SPXW:SPX:20261112:6000:C", TimeFrame::Min2),
            ),
        ] {
            assert_eq!(from_value::<Topic>(json!(name)).unwrap(), topic);
            assert_eq!(topic.to_string(), name);
        }
        for name in [
            "",
            "Config",
            "system:",
            "config:",
            "config:SPX",
            "mode:paper",
            "safety:",
            "alerts:SPX",
            "health:SPX",
            "latency:",
            "studio:sc_a",
            "events:SPX",
            "player:sample",
            "orders:SPX",
            "positions:",
            "quotes",
            "quotes:SPX:20261112",
            "chain",
            "chain:SPX",
            "chain:SPX:",
            "chain:SPX:20261131",
            "chain:SPX:20261112:6000",
            "bars",
            "bars:SPX",
            "bars:SPX:",
            "bars:SPX:3m",
            "bars:SPX:5M",
            "bars:SPX:5m:",
        ] {
            let problem = from_value::<Topic>(json!(name)).unwrap_err().to_string();
            assert_eq!(problem, format!("there is no topic `{name}`"));
        }
    }

    #[test]
    fn a_fifth_call_a_second_topic_and_an_unknown_field_are_refused() {
        // serde names the whole closed list.
        assert_eq!(
            refused(json!({"op": "publish", "topic": "config"})),
            "unknown variant `publish`, expected one of `subscribe`, `unsubscribe`, `resync`, \
             `heartbeat`"
        );
        assert_eq!(
            refused(json!({"op": "resync", "topic": "spreads"})),
            "there is no topic `spreads`"
        );
        for call in [
            json!({"op": "subscribe", "topics": ["config"], "from": 1}),
            json!({"op": "unsubscribe", "topics": ["config"], "from": 1}),
            json!({"op": "resync", "topic": "config", "from": 1}),
            json!({"op": "heartbeat", "from": 1}),
        ] {
            assert!(refused(call).starts_with("unknown field `from`"));
        }
    }

    #[test]
    fn the_typescript_types_are_the_closed_lists() {
        let cfg = &typescript_config();
        assert_eq!(
            Topic::decl(cfg),
            "type Topic = \"system\" | \"config\" | \"mode\" | \"safety\" | \"alerts\" | \
             \"health\" | \"latency\" | \"studio\" | \"events\" | \"player\" | \"orders\" | \
             \"positions\" | \"protection\" | \"trades\" | \"receipts\" | \"decisions\" | \
             \"scanners\" | \"risk\" | `quotes:${string}` | `${\"chain\" | \"bars\"}:${string}:${string}`;"
        );
        assert_eq!(
            TopicCall::decl(cfg),
            "type TopicCall = { \"op\": \"subscribe\" } & TopicList | \
             { \"op\": \"unsubscribe\" } & TopicList | \
             { \"op\": \"resync\" } & OneTopic | \
             { \"op\": \"heartbeat\" } & NoFields;"
        );
        assert_eq!(
            TopicList::decl(cfg),
            "type TopicList = { topics: Array<Topic>, };"
        );
        assert_eq!(OneTopic::decl(cfg), "type OneTopic = { topic: Topic, };");
    }
}

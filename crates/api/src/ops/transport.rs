//! The three calls of the bridge for topics (19 §5). They are not operations and have no owner.

use serde::Deserialize;
use ts_rs::TS;

// The variants hold types of their own because `ts-rs` warns about `deny_unknown_fields` on an enum.
#[derive(Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum TopicCall {
    Subscribe(TopicList),
    Unsubscribe(TopicList),
    Resync(OneTopic),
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

/// Every topic of this build.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Topic {
    Config,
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

    #[test]
    fn the_calls_are_read_as_19_writes_them() {
        let (_, after) = SPEC.split_once("three transport calls").unwrap();
        let (_, block) = after.split_once("```json\n").unwrap();
        let written = block.split_once("```").unwrap().0.lines().map(|line| {
            let mut call: Value = serde_json::from_str(line).unwrap();
            // The example names topics that this build does not have.
            for (field, topic) in [("topics", json!(["config"])), ("topic", json!("config"))] {
                if let Some(value) = call.get_mut(field) {
                    *value = topic;
                }
            }
            from_value::<TopicCall>(call).unwrap()
        });
        let topic = Topic::Config;
        let list = || TopicList {
            topics: vec![topic],
        };
        let expected = [
            TopicCall::Subscribe(list()),
            TopicCall::Unsubscribe(list()),
            TopicCall::Resync(OneTopic { topic }),
        ];
        assert_eq!(written.collect::<Vec<_>>(), expected);
    }

    #[test]
    fn a_fourth_call_a_second_topic_and_an_unknown_field_are_refused() {
        // serde names the whole closed list.
        assert_eq!(
            refused(json!({"op": "publish", "topic": "config"})),
            "unknown variant `publish`, expected one of `subscribe`, `unsubscribe`, `resync`"
        );
        assert_eq!(
            refused(json!({"op": "resync", "topic": "orders"})),
            "unknown variant `orders`, expected `config`"
        );
        for call in [
            json!({"op": "subscribe", "topics": ["config"], "from": 1}),
            json!({"op": "unsubscribe", "topics": ["config"], "from": 1}),
            json!({"op": "resync", "topic": "config", "from": 1}),
        ] {
            assert!(refused(call).starts_with("unknown field `from`"));
        }
    }

    #[test]
    fn the_typescript_types_are_the_closed_lists() {
        let cfg = &typescript_config();
        assert_eq!(Topic::decl(cfg), "type Topic = \"config\";");
        assert_eq!(
            TopicCall::decl(cfg),
            "type TopicCall = { \"op\": \"subscribe\" } & TopicList | \
             { \"op\": \"unsubscribe\" } & TopicList | \
             { \"op\": \"resync\" } & OneTopic;"
        );
        assert_eq!(
            TopicList::decl(cfg),
            "type TopicList = { topics: Array<Topic>, };"
        );
        assert_eq!(OneTopic::decl(cfg), "type OneTopic = { topic: Topic, };");
    }
}

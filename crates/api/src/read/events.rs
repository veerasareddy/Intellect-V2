//! What the topic `events` shows of a record of the journal (19 §5).

use crate::types::identity::Id;
use crate::types::trading::{Fact, FactValue, JournalEvent};
use intellect_core::event::{Event, Record, UpdateStateChanged};

/// `at` is the time of the record as a page writes it.
///
/// The task that writes the first record of another type adds what it shows, with the trade and the
/// order that it belongs to. Until then a page has its name and its time.
pub fn journal_event(record: &Record, at: String) -> JournalEvent {
    let facts = match &record.event {
        Event::ConfigVersionApplied(applied) => vec![
            fact("number", FactValue::Count(applied.number)),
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
        Event::UpdateStateChanged(UpdateStateChanged::Installed { build }) => {
            vec![text("build", build)]
        }
        _ => Vec::new(),
    };
    JournalEvent {
        event_id: Id(record.event_id),
        at,
        event: format!("{:?}", record.event.event_type()),
        trade_id: None,
        order_id: None,
        facts,
        reject: None,
    }
}

fn text(name: &str, value: impl ToString) -> Fact {
    fact(name, FactValue::Text(value.to_string()))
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
    use intellect_core::enums::FeedQuality;
    use intellect_core::event::{ConfigCause, ConfigVersionApplied, OwnerProfileChanged, Stream};
    use intellect_core::id::{EventId, IdempotencyKey};
    use intellect_core::market_types::{FeedQualityChanged, Provider};
    use intellect_core::scope::InstrumentId;
    use intellect_core::time::{MonoNs, TsNs};
    use serde_json::{Value, json, to_value};

    const ID: &str = "019b76da-a87b-7f5a-875c-a9ea93f1ed01";
    const AT: &str = "2027-03-10T09:29:15.250-05:00";

    fn shown(event: Event) -> Value {
        let id = 0x019b_76da_a87b_7f5a_875c_a9ea_93f1_ed01_u128;
        let record = Record {
            event_id: EventId::from_bytes(id.to_be_bytes()).unwrap(),
            stream: Stream::System,
            ts_ns: TsNs(5),
            mono_ns: MonoNs(6),
            causation_id: None,
            correlation_id: None,
            idempotency_key: IdempotencyKey::from_bytes([7; 32]),
            event,
        };
        to_value(journal_event(&record, AT.to_owned())).unwrap()
    }

    fn feed(from: Option<FeedQuality>, to: FeedQuality) -> Event {
        Event::FeedQualityChanged(FeedQualityChanged {
            instrument: InstrumentId::Spx,
            provider: Provider::Synthetic,
            from,
            to,
        })
    }

    #[test]
    fn t_api_157_a_record_is_shown_with_its_name_its_time_and_the_fields_that_it_has() {
        let fact = |name: &str, value: &str| json!({"name": name, "value": {"kind": "TEXT", "value": value}});
        let of = [fact("instrument", "SPX"), fact("provider", "synthetic")];
        let expected = |name: &str, facts: Value| {
            json!({
                "event_id": ID, "at": AT, "event": name, "trade_id": null, "order_id": null,
                "facts": facts, "reject": null,
            })
        };
        let [instrument, provider] = of;
        let changed = feed(Some(FeedQuality::Live), FeedQuality::Stale);
        let facts = json!([
            instrument,
            provider,
            fact("from", "LIVE"),
            fact("to", "STALE")
        ]);
        assert_eq!(shown(changed), expected("FeedQualityChanged", facts));
        // At the start of a subscription there is no state before.
        let facts = json!([instrument, provider, fact("to", "WARMING")]);
        let begun = feed(None, FeedQuality::Warming);
        assert_eq!(shown(begun), expected("FeedQualityChanged", facts));

        let applied = Event::ConfigVersionApplied(ConfigVersionApplied {
            number: 3,
            body: "{}".to_owned(),
            cause: ConfigCause::OwnerEdit,
            changes: Vec::new(),
        });
        let number = json!({"name": "number", "value": {"kind": "COUNT", "value": 3}});
        let facts = json!([number, fact("cause", "OWNER_EDIT")]);
        assert_eq!(shown(applied), expected("ConfigVersionApplied", facts));
        let build = "2.1.0 0123abc".to_owned();
        let installed = Event::UpdateStateChanged(UpdateStateChanged::Installed { build });
        let facts = json!([fact("build", "2.1.0 0123abc")]);
        assert_eq!(shown(installed), expected("UpdateStateChanged", facts));

        let other = Event::OwnerProfileChanged(OwnerProfileChanged::PasswordChanged);
        assert_eq!(shown(other), expected("OwnerProfileChanged", json!([])));
    }
}

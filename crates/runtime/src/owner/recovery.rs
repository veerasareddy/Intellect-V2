//! What the use of the recovery code leaves in the journal: the fact, and the alert that tells the
//! owner of it (17 §8, 21 §5). Both are one item of the journal, so neither is there alone.

use intellect_core::event::{
    AlertIntentCreated, Event, LinkedId, OwnerProfileChanged, Record, Stream,
};
use intellect_core::id::{CommandId, EventId, IdError, IdSource, IdempotencyKey, canonical_text};
use intellect_core::time::{Clock, TsNs};
use intellect_core::trading_types::{AlertScope, AlertSeverity};

const ALERT: &str = "security.owner_password.recovered.v1";

/// When the password was set again, as far as the record can know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum When {
    Now(CommandId),
    /// Nobody knew at first whether this command had been stored, and now the item shows it.
    Seen(CommandId),
    /// The command had no record, and this is the moment that found it: the item of the owner has
    /// no code any more, and the journal still names one, in force since this time.
    Earlier(TsNs),
}

impl When {
    /// What was found belongs to one code, so it is recorded once, whoever finds it again.
    pub(crate) fn key_of_what_was_found(since: TsNs) -> IdempotencyKey {
        IdempotencyKey::of(format!("OWNER_RECOVERED {}", since.0).as_bytes())
    }
}

/// `local` gives a moment on the clocks of New York.
pub(crate) fn records(
    ids: &mut dyn IdSource,
    clock: &dyn Clock,
    when: When,
    key: IdempotencyKey,
    local: impl FnOnce(TsNs) -> String,
) -> Result<Vec<Record>, IdError> {
    let (ts_ns, mono_ns) = (clock.ts_ns(), clock.mono_ns());
    let (fact, alert) = (EventId::draw(ids, ts_ns)?, EventId::draw(ids, ts_ns)?);
    let record = |event_id, causation_id: Option<LinkedId>, idempotency_key, event| Record {
        event_id,
        stream: Stream::System,
        ts_ns,
        mono_ns,
        causation_id,
        correlation_id: None,
        idempotency_key,
        event,
    };
    let caused_by = match when {
        When::Now(command_id) | When::Seen(command_id) => Some(command_id.into()),
        When::Earlier(_) => None,
    };
    let recovered = Event::OwnerProfileChanged(OwnerProfileChanged::Recovered);
    let raised = AlertIntentCreated {
        alert_id: alert,
        key: ALERT.to_owned(),
        // An event and no state: each one is an alert of its own (17 §1a).
        cause: canonical_text(fact.as_bytes()),
        scope: AlertScope::Platform,
        severity: AlertSeverity::Critical,
        text: text(when, &local(ts_ns)),
        first_ts: ts_ns,
        last_ts: ts_ns,
        times: 1,
        last_event_id: fact,
        acknowledged_ts: None,
    };
    let alert_key = IdempotencyKey::of(format!("{ALERT} {key}").as_bytes());
    let raised = Event::AlertIntentCreated(raised);
    Ok(vec![
        record(fact, caused_by, key, recovered),
        record(alert, Some(fact.into()), alert_key, raised),
    ])
}

/// `local` is a moment as `2026-11-12T10:31:05-05:00`.
fn text(when: When, local: &str) -> String {
    let (date, time) = local.split_once('T').unwrap_or((local, ""));
    let minute = time.get(..5).unwrap_or(time);
    let at = format!("on {date} at {minute}, New York time");
    let what = match when {
        When::Now(_) => format!("The password was set again with the recovery code {at}."),
        When::Seen(_) | When::Earlier(_) => format!(
            "Intellect found {at} that the password had been set again with the recovery code. \
             When that was is not recorded."
        ),
    };
    format!(
        "{what} If it was not you, somebody else has your recovery code. That code is used up. \
         Sign in and write down the new one"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::id::SeededIds;
    use intellect_core::time::{MonoNs, VirtualClock};

    const NOW: TsNs = TsNs(1_767_225_600_000_000_000);

    fn made(when: When, key: IdempotencyKey) -> (Record, Record, AlertIntentCreated) {
        let clock = VirtualClock::new(NOW, MonoNs(5));
        let local = |ts| {
            assert_eq!(ts, NOW);
            "2026-11-12T10:31:05-05:00".to_owned()
        };
        let made = records(&mut SeededIds::new(7), &clock, when, key, local).unwrap();
        let [fact, alert] = <[Record; 2]>::try_from(made).unwrap();
        let Event::AlertIntentCreated(raised) = alert.event.clone() else {
            panic!("{alert:?}");
        };
        (fact, alert, raised)
    }

    #[test]
    fn t_api_176_the_alert_names_the_fact_the_moment_and_what_to_do() {
        let command = 0x019b_76da_a87b_7f5a_875c_a9ea_93f1_edc5_u128;
        let command = CommandId::from_bytes(command.to_be_bytes()).unwrap();
        let key = IdempotencyKey::of(b"a command");
        let (fact, alert, raised) = made(When::Now(command), key);
        let recovered = Event::OwnerProfileChanged(OwnerProfileChanged::Recovered);
        assert_eq!((&fact.event, fact.idempotency_key), (&recovered, key));
        assert_eq!(fact.causation_id, Some(command.into()));
        assert_eq!(alert.causation_id, Some(fact.event_id.into()));
        assert_ne!(alert.idempotency_key, key);
        assert_eq!(raised.alert_id, alert.event_id);
        assert_eq!(raised.last_event_id, fact.event_id);
        assert_eq!(raised.cause, canonical_text(fact.event_id.as_bytes()));
        assert_eq!(raised.scope, AlertScope::Platform);
        assert_eq!(raised.severity, AlertSeverity::Critical);
        assert_eq!(
            (raised.first_ts, raised.last_ts, raised.times),
            (NOW, NOW, 1)
        );
        assert_eq!(raised.acknowledged_ts, None);
        assert_eq!(
            raised.text,
            "The password was set again with the recovery code on 2026-11-12 at 10:31, New York \
             time. If it was not you, somebody else has your recovery code. That code is used up. \
             Sign in and write down the new one"
        );
        let spec = include_str!("../../../../docs/spec/interface/17-alerts.md");
        assert!(spec.contains(&format!("| `{}` | CRITICAL |", raised.key)));
    }

    #[test]
    fn t_api_176_a_recovery_that_was_found_later_does_not_claim_a_time() {
        let key = When::key_of_what_was_found(NOW);
        assert_eq!(key, When::key_of_what_was_found(NOW));
        assert_ne!(key, When::key_of_what_was_found(TsNs(NOW.0 + 1)));
        let (fact, _, raised) = made(When::Earlier(NOW), key);
        assert_eq!((fact.causation_id, fact.idempotency_key), (None, key));
        assert!(raised.text.starts_with(
            "Intellect found on 2026-11-12 at 10:31, New York time that the password had been set \
             again with the recovery code. When that was is not recorded. If it was not you,"
        ));
    }
}

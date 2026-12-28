//! What becomes of the alerts by the rules of 17 §1a: opened, raised again, closed, repeated and
//! acknowledged. Each change is one record.

use super::{COMES_BACK, Entry, Fact, Notify, REPEATS};
use intellect_core::event::{
    AlertAcknowledged, AlertClosed, AlertIntentCreated, Event, LinkedId, Record, Stream,
};
use intellect_core::id::{EventId, IdempotencyKey, canonical_text};
use intellect_core::time::TsNs;
use intellect_core::trading_types::{AlertScope, AlertSeverity};
use storage::read::StoredAlert;
use trading::alert_policy::{Raise, Wish, is_repeated, lane_of};

impl Notify {
    pub(super) fn apply(&mut self, wish: Wish, fact: Fact) {
        match wish {
            Wish::Raise(raise) => self.raise(raise, fact),
            Wish::End {
                key,
                cause,
                scope,
                then,
            } => {
                let open = self.open(|alert| {
                    let is_it = cause.is_none_or(|cause| alert.cause == cause);
                    is_it && alert.key == key.name && alert.scope == scope
                });
                for id in &open {
                    self.close(*id, fact);
                }
                if let Some(then) = then.filter(|_| !open.is_empty()) {
                    self.raise(*then, fact);
                }
            }
        }
    }

    /// The states that stand and that this asks for.
    fn open(&self, wanted: impl Fn(&AlertIntentCreated) -> bool) -> Vec<EventId> {
        let open = self.book.iter();
        let open = open.filter(|(_, it)| it.stands() && wanted(&it.row.alert));
        open.map(|(id, _)| *id).collect()
    }

    pub(super) fn raise(&mut self, mut raise: Raise, fact: Fact) {
        let is_event = raise.state.is_none();
        let of_fact = || fact.id.map(|id| canonical_text(id.as_bytes()));
        let cause = raise.state.take().or_else(of_fact).unwrap_or_default();
        let last = self.last(raise.key.name, &cause, &raise.scope);
        // The same event told twice is one alert.
        if is_event && last.is_some() {
            return;
        }
        let is_of_this_run = self.finds(fact);
        let entry = last.and_then(|id| Some((id, self.book.get_mut(&id)?)));
        let Some((id, entry)) = entry.filter(|(_, it)| it.can_go_on(fact.at)) else {
            // The first record of an alert gives it its id, whose time is that of the first fact.
            let Some(id) = self.draw(fact.at) else {
                return;
            };
            let alert = AlertIntentCreated {
                alert_id: id,
                last_event_id: fact.id.unwrap_or(id),
                key: raise.key.name.to_owned(),
                cause,
                scope: raise.scope,
                severity: raise.key.severity,
                text: raise.text,
                first_ts: fact.at,
                last_ts: fact.at,
                times: 1,
                acknowledged_ts: None,
            };
            let worst = (raise.weight, raise.need);
            return self.open_new(alert, worst, fact);
        };
        let is_back = entry.row.closed_ts.take().is_some();
        let is_worse = is_back || entry.is_worse(&raise);
        entry.says(&raise);
        let alert = &mut entry.row.alert;
        alert.times = alert.times.saturating_add(1);
        alert.last_ts = TsNs(alert.last_ts.0.max(fact.at.0));
        if is_worse {
            alert.acknowledged_ts = None;
        }
        entry.is_found = is_of_this_run;
        self.record_row(id, fact);
    }

    /// What a record of the run before says is found by this run only when it says it again.
    fn finds(&self, fact: Fact) -> bool {
        fact.id.is_none() || self.read > self.inbox.found
    }

    /// The newest alert of this cause and scope.
    fn last(&self, key: &str, cause: &str, scope: &AlertScope) -> Option<EventId> {
        let is_it =
            |it: &AlertIntentCreated| it.key == key && it.cause == cause && it.scope == *scope;
        let mut newest = self.book.iter().rev();
        newest
            .find(|(_, it)| is_it(&it.row.alert))
            .map(|(id, _)| *id)
    }

    fn open_new(&mut self, alert: AlertIntentCreated, worst: (u64, u8), fact: Fact) {
        let id = alert.alert_id;
        let entry = Entry {
            row: StoredAlert {
                alert: alert.clone(),
                closed_ts: None,
            },
            worst: Some(worst),
            is_found: self.finds(fact),
        };
        self.book.insert(id, entry);
        let key = IdempotencyKey::of(id.as_bytes());
        self.make(id, id, fact.id.map(LinkedId::from), key, |_| {
            Event::AlertIntentCreated(alert)
        });
    }

    /// Writes the whole row of an alert as it is now.
    pub(super) fn record_row(&mut self, id: EventId, fact: Fact) {
        let Some(event_id) = self.draw(self.clock.ts_ns()) else {
            return;
        };
        let Some(entry) = self.book.get_mut(&id) else {
            return;
        };
        entry.row.alert.last_event_id = fact.id.unwrap_or(event_id);
        let alert = entry.row.alert.clone();
        let key = IdempotencyKey::of(event_id.as_bytes());
        self.make(id, event_id, fact.id.map(LinkedId::from), key, |_| {
            Event::AlertIntentCreated(alert)
        });
    }

    fn close(&mut self, id: EventId, fact: Fact) {
        let Some(event_id) = self.draw(self.clock.ts_ns()) else {
            return;
        };
        let key = IdempotencyKey::of(event_id.as_bytes());
        self.make(id, event_id, fact.id.map(LinkedId::from), key, |row| {
            let (row, now) = row;
            row.closed_ts = Some(now);
            Event::AlertClosed(AlertClosed { alert_id: id })
        });
    }

    /// Changes nothing but the alert (17 §1a). The time of the first one stands.
    pub(super) fn acknowledge(&mut self, id: EventId, command: LinkedId, key: IdempotencyKey) {
        let Some(event_id) = self.draw(self.clock.ts_ns()) else {
            return;
        };
        self.make(id, event_id, Some(command), key, |row| {
            let (row, now) = row;
            row.alert.acknowledged_ts = Some(now);
            Event::AlertAcknowledged(AlertAcknowledged { alert_id: id })
        });
    }

    fn draw(&mut self, at: TsNs) -> Option<EventId> {
        let drawn = EventId::draw(&mut *self.ids, at);
        let drawn = drawn.inspect_err(|error| tracing::error!("an alert is lost: {error}"));
        drawn.ok()
    }

    /// The time of the record is that which its row shows.
    fn make(
        &mut self,
        id: EventId,
        event_id: EventId,
        causation_id: Option<LinkedId>,
        idempotency_key: IdempotencyKey,
        change: impl FnOnce((&mut StoredAlert, TsNs)) -> Event,
    ) {
        let (ts_ns, mono_ns) = (self.clock.ts_ns(), self.clock.mono_ns());
        let Some(entry) = self.book.get_mut(&id) else {
            return;
        };
        let event = change((&mut entry.row, ts_ns));
        let alert = &entry.row.alert;
        // The topic holds only what waits, and nothing else ever has.
        if alert.severity == AlertSeverity::Critical {
            self.changed.push(id);
        }
        let lane = lane_of(&alert.key);
        let record = Record {
            event_id,
            stream: Stream::System,
            ts_ns,
            mono_ns,
            causation_id,
            correlation_id: None,
            idempotency_key,
            event,
        };
        self.made.push((lane, record));
    }

    /// States that the engine names stand from the moment it names them until it does not any more.
    /// `of_these` says which states belong to the one who names them.
    pub(super) fn named(&mut self, states: Vec<Raise>, of_these: impl Fn(&str, &str) -> bool) {
        let now = self.now();
        let is_one = |alert: &AlertIntentCreated, raise: &Raise| {
            alert.key == raise.key.name
                && Some(&alert.cause) == raise.state.as_ref()
                && alert.scope == raise.scope
        };
        let over = self.open(|alert| {
            of_these(&alert.key, &alert.cause) && !states.iter().any(|it| is_one(alert, it))
        });
        for id in over {
            self.close(id, now);
        }
        for state in states {
            self.stands(state);
        }
    }

    /// A state that is there already is no news, unless it is worse. Its text follows it all the
    /// same.
    pub(super) fn stands(&mut self, raise: Raise) {
        let cause = raise.state.as_deref().unwrap_or_default();
        let last = self.last(raise.key.name, cause, &raise.scope);
        let entry = last.and_then(|id| Some((id, self.book.get_mut(&id)?)));
        if let Some((id, entry)) = entry.filter(|(_, it)| it.stands()) {
            // One of the run before is found again, with its count and its acknowledgement.
            entry.is_found = true;
            if !entry.is_worse(&raise) {
                if entry.says(&raise) {
                    self.record_row(id, self.now());
                }
                return;
            }
        }
        self.raise(raise, self.now());
    }

    pub(super) fn now(&self) -> Fact {
        Fact {
            id: None,
            at: self.clock.ts_ns(),
        }
    }

    /// Each repeat is an event of its own (17 §3).
    pub(super) fn repeat(&mut self) {
        let now = self.now();
        let is_due = |entry: &Entry| {
            let alert = &entry.row.alert;
            let since = now.at.0.saturating_sub(alert.last_ts.0);
            entry.waits()
                && entry.stands()
                && since >= REPEATS
                && is_repeated(&alert.key, &alert.cause)
        };
        let due = self.book.iter().filter(|(_, it)| is_due(it));
        let due: Vec<_> = due.map(|(id, _)| *id).collect();
        for id in due {
            if let Some(entry) = self.book.get_mut(&id) {
                entry.row.alert.times = entry.row.alert.times.saturating_add(1);
                entry.row.alert.last_ts = now.at;
            }
            self.record_row(id, now);
        }
    }

    /// The start has finished: a state that this run has not found again is over (17 §1a).
    pub(super) fn start_has_finished(&mut self) {
        let now = self.now();
        let gone = self.book.iter();
        let gone = gone.filter(|(_, it)| it.stands() && !it.is_found);
        let gone: Vec<_> = gone.map(|(id, _)| *id).collect();
        for id in gone {
            self.close(id, now);
        }
    }
}

impl Entry {
    /// Whether the owner is asked again. After a start only the text says what they were told.
    fn is_worse(&self, raise: &Raise) -> bool {
        self.worst
            .map_or(self.row.alert.text != raise.text, |(weight, need)| {
                weight < raise.weight || need < raise.need
            })
    }

    /// The newest facts, also when they are no worse. Gives whether the text is another one.
    fn says(&mut self, raise: &Raise) -> bool {
        // The most stays, so what goes up and down asks once.
        let (weight, need) = self.worst.unwrap_or_default();
        self.worst = Some((weight.max(raise.weight), need.max(raise.need)));
        let alert = &mut self.row.alert;
        alert.severity = raise.key.severity;
        let is_other = alert.text != raise.text;
        if is_other {
            alert.text.clone_from(&raise.text);
        }
        is_other
    }

    /// Whether the same cause raises this alert again, and opens no other one.
    fn can_go_on(&self, at: TsNs) -> bool {
        let since = at.0.saturating_sub(self.row.alert.first_ts.0);
        self.row.closed_ts.is_none() || self.waits() || since < COMES_BACK
    }
}

//! One topic as the thread that owns its state publishes it (19 §5): the count of its deltas and
//! those who listen. It never waits for one of them.

use crate::engine::{EngineError, written};
use api::envelope::EventEnvelope;
use intellect_core::time::TsNs;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

/// How many messages of a topic can wait for one subscriber.
pub(crate) const MESSAGES: usize = 64;

pub(crate) struct Publisher {
    topic: String,
    /// The `seq` of the last delta, 0 before the first.
    seq: u64,
    subscribers: BTreeMap<u64, SyncSender<String>>,
}

impl Publisher {
    pub(crate) fn new(topic: String) -> Self {
        Self {
            topic,
            seq: 0,
            subscribers: BTreeMap::new(),
        }
    }

    pub(crate) fn has_nobody(&self) -> bool {
        self.subscribers.is_empty()
    }

    pub(crate) fn has(&self, number: u64) -> bool {
        self.subscribers.contains_key(&number)
    }

    /// The number is the caller's, one for each subscriber of all its topics.
    pub(crate) fn add(&mut self, number: u64) -> Receiver<String> {
        let (subscriber, messages) = sync_channel(MESSAGES);
        self.subscribers.insert(number, subscriber);
        messages
    }

    pub(crate) fn remove(&mut self, number: u64) {
        self.subscribers.remove(&number);
    }

    pub(crate) fn remove_all(&mut self) {
        self.subscribers.clear();
    }

    /// `false` says that there is no such subscriber, or none any more.
    pub(crate) fn snapshot(&mut self, number: u64, ts_ns: TsNs, state: impl Serialize) -> bool {
        let snapshot = EventEnvelope::snapshot(&self.topic, self.seq, ts_ns, state);
        let snapshot = written(&snapshot);
        let subscriber = self.subscribers.get(&number);
        let sent = subscriber.is_some_and(|subscriber| was_sent(subscriber, &snapshot));
        if !sent {
            self.remove(number);
        }
        sent
    }

    /// Everybody begins anew, because no delta says what became of the state.
    pub(crate) fn snapshot_to_all(&mut self, ts_ns: TsNs, state: impl Serialize) {
        let snapshot = EventEnvelope::snapshot(&self.topic, self.seq, ts_ns, state);
        self.send_to_all(&written(&snapshot));
    }

    pub(crate) fn delta(&mut self, ts_ns: TsNs, change: impl Serialize) {
        self.seq += 1;
        let delta = EventEnvelope::delta(&self.topic, self.seq, ts_ns, change);
        self.send_to_all(&written(&delta));
    }

    /// A subscriber without room for the message is ended.
    fn send_to_all(&mut self, message: &Result<String, EngineError>) {
        self.subscribers
            .retain(|_, subscriber| was_sent(subscriber, message));
    }
}

fn was_sent(subscriber: &SyncSender<String>, message: &Result<String, EngineError>) -> bool {
    let message = message.as_ref();
    message.is_ok_and(|message| subscriber.try_send(message.clone()).is_ok())
}

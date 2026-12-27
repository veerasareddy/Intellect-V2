//! After a change of the sign-in whose outcome nobody knows, the engine asks the store by itself
//! what it has, until it shows the change (21 §5, ADR-0056). Otherwise an old password would count
//! for as long as nobody signs in.
//!
//! One thread does it for as long as the engine runs. It sleeps while the outcome of every change
//! is known, it asks again only when it has the answer to its last question, and it ends with the
//! engine. No entry waits for it.

use super::store::{Read, StoreError, Word, Written, owner_item};
use super::{Owner, SignIn, State};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::Duration;

/// The pause after each of the first answers. Most stores that are late are late by seconds.
pub(super) const SHORT: Duration = Duration::from_millis(200);
/// About a minute.
const SHORT_ONES: u32 = 300;
/// The pause from then on. It has no end but that of the app, because a wallet that waits for a
/// person can store the change hours later.
const LONG: Duration = Duration::from_secs(5);

fn pause_after(asks: u32) -> Duration {
    match asks <= SHORT_ONES {
        true => SHORT,
        false => LONG,
    }
}

#[derive(Default)]
struct Watch {
    /// The question that has no answer yet.
    asked: Option<Receiver<Read>>,
    /// How often it has asked since the number of states changed.
    asks: u32,
    states: usize,
}

impl Owner {
    /// Returns when the engine ends.
    pub fn watch(&self, words: &Receiver<Word>) {
        let mut watch = Watch::default();
        let mut pause = None;
        loop {
            let word = match pause {
                Some(pause) => words.recv_timeout(pause),
                None => words.recv().map_err(RecvTimeoutError::from),
            };
            let is_entry = match word {
                Ok(Word::Entry) => true,
                Ok(Word::Ended) | Err(RecvTimeoutError::Timeout) => false,
                Ok(Word::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            };
            pause = self.look(&mut watch, is_entry);
        }
    }

    /// Takes the answer that has come, or asks. It gives the pause until it asks again by itself,
    /// and none when a word wakes it.
    fn look(&self, watch: &mut Watch, is_entry: bool) -> Option<Duration> {
        let mut sign_in = self.sign_in();
        self.take_late_write(&mut sign_in);
        let answer = match watch.asked.as_ref().map(Receiver::try_recv) {
            // One question at a time.
            Some(Err(TryRecvError::Empty)) => return None,
            Some(Ok(answer)) => Some(answer),
            Some(Err(TryRecvError::Disconnected)) => Some(Err(StoreError::Refused)),
            None => None,
        };
        watch.asked = None;
        if let Some(Ok(Some(item))) = &answer {
            let shown = |state: &State| {
                let text = state.item.written();
                text.is_ok_and(|text| text.text() == item.text())
            };
            // The oldest state ends nothing, because a write can still arrive.
            if let Some(at) = sign_in.states.iter().position(shown) {
                self.is_seen(&mut sign_in, at);
            }
        }
        if watch.states != sign_in.states.len() {
            *watch = Watch {
                states: sign_in.states.len(),
                ..Watch::default()
            };
        }
        let install_id = sign_in.install_id.filter(|_| sign_in.has_several())?;
        if sign_in.waits.is_some() || sign_in.under_way.is_some() {
            // The write has the store, and its end is a word.
            return None;
        }
        let asks_each_time = self.store.asks_each_time();
        match answer {
            // It asks a person, or a person has said no. The next one is for an entry.
            Some(Err(StoreError::Locked | StoreError::Refused)) => None,
            Some(_) if asks_each_time => None,
            Some(_) => Some(pause_after(watch.asks)),
            None if asks_each_time && !is_entry => None,
            None => {
                watch.asks = watch.asks.saturating_add(1);
                watch.asked = sign_in.calls.ask(owner_item(&install_id)).ok();
                // Without a thread there is no word, so it tries again after the pause.
                watch.asked.is_none().then_some(LONG)
            }
        }
    }

    /// The end of a write that nobody waited for any more.
    fn take_late_write(&self, sign_in: &mut SignIn) {
        let ended = sign_in.under_way.as_ref().map(Receiver::try_recv);
        let Some(Ok(_) | Err(TryRecvError::Disconnected)) = ended else {
            return;
        };
        sign_in.under_way = None;
        if ended == Some(Ok(Written::Stored)) {
            let newest = sign_in.states.len().saturating_sub(1);
            self.is_seen(sign_in, newest);
        }
    }

    fn is_seen(&self, sign_in: &mut SignIn, at: usize) {
        if let Err(error) = self.is_stored(sign_in, at, None) {
            tracing::error!("a change of the owner's sign-in has no record: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_asks_often_for_a_minute_and_then_every_five_seconds() {
        let first: Duration = (1..=SHORT_ONES).map(pause_after).sum();
        assert_eq!(first, Duration::from_secs(60));
        for asks in [SHORT_ONES + 1, u32::MAX] {
            assert_eq!(pause_after(asks), Duration::from_secs(5));
        }
    }
}

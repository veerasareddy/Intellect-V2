//! A commit or a replay that does not come back (10 §2). Whoever watches the writer decides when it
//! has waited too long. From then on nobody waits for the writer, and it takes only the replay of the
//! owner's Resume.

#[cfg(test)]
mod tests;

use super::{Answer, End, JournalError, JournalWriter, Progress, State, locked};

impl<R> JournalWriter<R> {
    /// The last item that was handed over and the last one with an answer, and the same of the
    /// replays. An item goes by its last `seq`.
    pub fn awaited(&self) -> [(u64, u64); 2] {
        let next = locked(&self.handover).as_ref().map(|open| open.next_seq);
        let state = locked(&self.progress.state);
        state.awaited(next.unwrap_or(state.next_at_end))
    }

    /// Whether the writer still owes an answer. Then there is no Resume.
    pub fn is_outstanding(&self) -> bool {
        owes(self.awaited())
    }

    /// What was handed over counts as failed, although the writer may still store it, and nothing
    /// more is taken. Gives the word for the trading core, `None` when there is nothing new to say.
    pub fn give_up(&self) -> Option<Answer> {
        if !self.is_outstanding() {
            return None;
        }
        let mut durable_seq = None;
        self.progress.change(|state| {
            durable_seq = (!state.has_given_up).then_some(state.durable_seq);
            state.has_given_up = true;
        });
        Some(Answer::Failed {
            durable_seq: durable_seq?,
            error: JournalError::Hangs,
        })
    }
}

fn owes(awaited: [(u64, u64); 2]) -> bool {
    awaited.iter().any(|(last, done)| last > done)
}

impl Progress {
    /// After the last hand-over: waits until the thread commits nothing more. `true`: it was given
    /// up before that.
    pub(super) fn ends_in_a_hang(&self) -> bool {
        self.wait_for(|state| match state.end {
            Some(_) if !state.replays => Some(false),
            _ => (state.has_given_up && owes(state.awaited(state.next_at_end))).then_some(true),
        })
    }
}

impl State {
    /// `next` is the `seq` that the next record would get.
    fn awaited(&self, next: Option<u64>) -> [(u64, u64); 2] {
        let done = self.durable_seq;
        // A replay takes the place of every item before it, and an end leaves none.
        let commits = self.end.is_none() && !self.replays;
        let last = next.filter(|_| commits).map_or(done, |next| next - 1);
        let replays = self.replayed + u64::from(self.replays);
        [(last.max(done), done), (replays, self.replayed)]
    }

    /// Why nobody waits for the writer any more.
    pub(super) fn over(&self) -> Option<JournalError> {
        let hangs = self.has_given_up.then_some(JournalError::Hangs);
        self.end.as_ref().map(End::error).or(hangs)
    }
}

//! The watchdog (04 §7a): a thread of its own that needs nothing of what it watches. It says when the
//! trading core stands still, and when one of the two logs does not answer. It touches no order and
//! no position, and it waits for nobody.

use crate::mode_controller::{ModeController, STANDS_STILL};
use crate::trading_core::{Pulse, ROUND, ToCore};
use intellect_core::event::{Event, ModeChanged, Record, Stream};
use intellect_core::id::{EventId, IdSource, IdempotencyKey};
use intellect_core::time::Clock;
use std::collections::VecDeque;
use std::io;
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use storage::emergency::{Admitted, EmergencyWriter, Ground};
use storage::journal::JournalWriter;

/// `journal.hang_limit_ms` (10 §2). It is the owner's figure, and he has not given it (18, "Open
/// figures"). Until then no log is called silent.
pub(crate) const HANG_LIMIT: Option<Duration> = None;

pub(crate) struct Watched {
    pub(crate) to_core: ToCore,
    pub(crate) journal: Arc<JournalWriter>,
    pub(crate) modes: ModeController,
    /// The clock and the ids of its own records.
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) ids: Box<dyn IdSource>,
    pub(crate) hang_limit: Option<Duration>,
}

/// The thread. It ends with this.
pub(crate) struct Watchdog {
    /// `None` at the end alone.
    running: Option<(Sender<()>, JoinHandle<()>)>,
}

impl Watchdog {
    /// Before the core, which takes the way to the emergency log away.
    pub(crate) fn start(watched: Watched) -> io::Result<Self> {
        let mut rounds = Rounds::new(watched);
        let (end, is_to_end) = channel();
        let thread = thread::Builder::new().name("watchdog".to_owned());
        let thread = thread.spawn(move || {
            while is_to_end.recv_timeout(ROUND) == Err(RecvTimeoutError::Timeout) {
                rounds.next();
            }
            rounds.watched.to_core.is_unwatched();
        })?;
        Ok(Self {
            running: Some((end, thread)),
        })
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        if let Some((end, thread)) = self.running.take() {
            drop(end);
            if thread.join().is_err() {
                tracing::error!("the watchdog had panicked");
            }
        }
    }
}

/// What the thread does.
pub(crate) struct Rounds {
    watched: Watched,
    emergency: Option<Arc<EmergencyWriter>>,
    core: Pulse,
    /// The commits, the replays and the emergency log.
    waits: [Waits; 3],
}

impl Rounds {
    pub(crate) fn new(watched: Watched) -> Self {
        Self {
            emergency: watched.to_core.emergency_of_the_next(),
            watched,
            core: Pulse::default(),
            waits: Default::default(),
        }
    }

    pub(crate) fn next(&mut self) {
        let Watched { to_core, modes, .. } = &self.watched;
        match self.core.look(to_core.watches()) {
            Some(true) => self.latches(),
            Some(false) => modes.healthy(STANDS_STILL),
            None => {}
        }
        if let Some(limit) = self.watched.hang_limit {
            self.looks_at_the_logs(limit);
        }
    }

    /// The file gets it first: the journal can hang too, and the core that would write there is the
    /// one that stands still.
    fn latches(&mut self) {
        tracing::error!("the trading core stands still, so stops do not run");
        let Watched {
            modes, clock, ids, ..
        } = &mut self.watched;
        let ts_ns = clock.ts_ns();
        let Ok(event_id) = EventId::draw(&mut **ids, ts_ns) else {
            return modes.halt(STANDS_STILL);
        };
        let record = Record {
            event_id,
            stream: Stream::System,
            ts_ns,
            mono_ns: clock.mono_ns(),
            causation_id: None,
            correlation_id: None,
            idempotency_key: IdempotencyKey::of(event_id.as_bytes()),
            event: Event::ModeChanged(ModeChanged::Halted(STANDS_STILL)),
        };
        if let Some(writer) = &self.emergency
            && let Ok(latch) = Admitted::new(record.clone(), Ground::Latches)
            && let Err(error) = writer.append(vec![latch])
        {
            tracing::error!("the emergency log does not have the halt: {error}");
        }
        modes.halts_by(record);
    }

    fn looks_at_the_logs(&mut self, limit: Duration) {
        let Watched {
            to_core, journal, ..
        } = &self.watched;
        let limit = limit.as_millis().div_ceil(ROUND.as_millis());
        let [commits, replays, file] = &mut self.waits;
        let [items, brought] = journal.awaited();
        let waits = commits.look(items).max(replays.look(brought));
        if waits >= limit
            && let Some(answer) = journal.give_up()
        {
            tracing::error!("the journal has not answered for {waits} rounds of {ROUND:?}");
            to_core.answered(answer);
        }
        if let Some(writer) = &self.emergency
            && file.look(writer.awaited()) >= limit
            && writer.give_up()
        {
            tracing::error!("the emergency log does not answer");
            to_core.file_is_silent();
        }
    }
}

/// How long the oldest thing that one of the logs was asked for has no answer.
#[derive(Default)]
struct Waits {
    rounds: u128,
    /// The last number of each round that brought new ones, with that round.
    asked: VecDeque<(u64, u128)>,
}

impl Waits {
    /// Once in each round, with the last number that was asked and the last one with an answer.
    /// Gives the wait in rounds.
    fn look(&mut self, (last, answered): (u64, u64)) -> u128 {
        self.rounds += 1;
        // Behind a failure or a replay the numbers begin again after the last answer.
        self.asked
            .retain(|(number, _)| (answered + 1..=last).contains(number));
        if last > self.asked.back().map_or(answered, |(number, _)| *number) {
            self.asked.push_back((last, self.rounds));
        }
        let oldest = self.asked.front();
        oldest.map_or(0, |(_, since)| self.rounds - since)
    }
}

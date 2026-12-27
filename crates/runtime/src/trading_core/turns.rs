//! The trading core of a day that is played (33 §1, §5). There the time of the core moves only by a
//! turn: whoever plays the day gives it a moment, and gives the next one when the core has come to
//! rest. So the records of the core do not depend on how fast this computer or its disk is.
//!
//! The core itself waits for nothing here either (04 §4). It says that it rests, and the one who
//! plays waits for that. Only [`start_played`] makes [`Turns`], so no core of a normal start can be
//! waited for.

use super::inbox::{Inbox, Stopped};
use super::{Core, End, Fault, Parts, ToCore};
use intellect_core::market_types::MarketSnapshot;
use intellect_core::time::VirtualClock;
use std::io;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use trading::risk::Now;

/// The one way to let the core of a played day go on.
pub struct Turns(Arc<Inbox>);

impl Turns {
    /// The time of the core is `at` from here on, and `market` is the newest snapshot. Returns when
    /// all has been done that this moment gives, commits included: nothing is left to do, and no
    /// command waits for its record.
    pub fn turn(&self, at: Now, market: Option<Arc<MarketSnapshot>>) -> Result<(), Stopped> {
        self.0.turn(at, market)
    }

    /// Whether somebody wanted the end of the core. If not, it has ended by a fault.
    pub fn is_wanted_to_end(&self) -> bool {
        self.0.is_to_end()
    }
}

/// The same as `start` for a day that is played. The core and its venue have a clock of their own,
/// `time`, which only the core sets.
pub fn start_played(
    to_core: &ToCore,
    parts: Parts,
    time: Arc<VirtualClock>,
) -> io::Result<(JoinHandle<()>, Turns)> {
    let inbox = Arc::clone(&to_core.0);
    inbox.is_played();
    let end = End::of(&inbox, &parts);
    let turns = Turns(Arc::clone(&inbox));
    let life = move || match Core::new(inbox, parts) {
        Ok(core) => core.play(end, &time),
        Err(fault) => tracing::error!("the trading core does not start: {fault:?}"),
    };
    let thread = thread::Builder::new().name("trading-core".to_owned());
    Ok((thread.spawn(life)?, turns))
}

impl Core {
    fn play(mut self, mut end: End, time: &VirtualClock) {
        while !self.inbox.is_to_end() {
            match self.lap_of_a_turn(time) {
                Ok(true) => {}
                Ok(false) => self.inbox.wait_for_news(),
                Err(fault) => {
                    tracing::error!("the trading core ends: {fault:?}");
                    return;
                }
            }
        }
        end.is_wanted = true;
    }

    /// One lap. `false`: until something comes in there is nothing to do.
    ///
    /// The word of the journal is taken when nothing else is left to do and it is about every
    /// record that holds a command. So neither a slow commit nor two for the same records change
    /// what comes first.
    fn lap_of_a_turn(&mut self, time: &VirtualClock) -> Result<bool, Fault> {
        if let Some(at) = self.inbox.begin_turn() {
            time.set(at.ts_ns, at.mono_ns);
        }
        if self.lap()? {
            return Ok(true);
        }
        let mut last = self.waiting.iter().map(|held| held.seq);
        let needed = last.try_fold(0, |most, seq| Some(seq?.max(most)));
        if let Some(answer) = self.inbox.answer_from(needed) {
            self.answered(answer)?;
            return Ok(true);
        }
        let has_all = needed.is_some_and(|seq| seq <= self.durable_seq);
        if has_all && self.unwritten.is_empty() {
            self.inbox.rests();
        }
        Ok(false)
    }
}

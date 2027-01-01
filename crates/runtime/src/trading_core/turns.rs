//! The trading core of a day that is played (33 §1, §5). There the time of the core moves only by a
//! turn: whoever plays the day gives it a moment, and gives the next one when the core has come to
//! rest. So the records of the core do not depend on how fast this computer or its disk is.
//!
//! The core itself waits for nothing here either (04 §4). It says that it rests, and the one who
//! plays waits for that. Only [`start_played`] makes [`Turns`], so no core of a normal start can be
//! waited for. In a backtest the one who plays makes the laps too, and waits for the journal in the
//! place of the core ([`OnThisThread`], 33 §4).

use super::inbox::{Inbox, Stopped};
use super::release::Held;
use super::{Core, End, Fault, Parts, TICK, ToCore};
use crate::config_authority::SeenVenue;
use intellect_core::market_types::MarketSnapshot;
use intellect_core::time::VirtualClock;
use std::io;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use trading::risk::Now;

/// How the signals of a day let their core go on.
pub trait Pace: Send {
    /// The time of the core is `at` from here on, and `market` is the newest snapshot. Returns when
    /// all has been done that this moment gives, commits included: nothing is left to do, and no
    /// command waits for its record.
    fn turn(&mut self, at: Now, market: Option<Arc<MarketSnapshot>>) -> Result<(), Stopped>;

    /// What is open at every venue.
    fn open(&self) -> Vec<SeenVenue>;

    /// Whether somebody wanted the end of the core. If not, it has ended by a fault.
    fn is_wanted_to_end(&self) -> bool;
}

/// The one way to let the core of a played day go on.
pub struct Turns(Arc<Inbox>);

impl Pace for Turns {
    fn turn(&mut self, at: Now, market: Option<Arc<MarketSnapshot>>) -> Result<(), Stopped> {
        self.0.turn(at, market)
    }

    fn open(&self) -> Vec<SeenVenue> {
        ToCore(Arc::clone(&self.0)).open()
    }

    fn is_wanted_to_end(&self) -> bool {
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

/// The same core without a thread. It makes its laps in the turns, and ends when this is dropped.
pub(crate) struct OnThisThread {
    core: Core,
    time: Arc<VirtualClock>,
    /// `None` after a fault, which has halted.
    end: Option<End>,
}

impl OnThisThread {
    pub(crate) fn new(
        to_core: &ToCore,
        parts: Parts,
        time: Arc<VirtualClock>,
    ) -> Result<Self, Stopped> {
        let inbox = Arc::clone(&to_core.0);
        inbox.is_played();
        let end = End::of(&inbox, &parts);
        let core = Core::new(inbox, parts).map_err(|fault| {
            tracing::error!("the trading core does not start: {fault:?}");
            Stopped
        })?;
        let mut own = Self {
            core,
            time,
            end: Some(end),
        };
        // A turn begins when the core rests.
        own.rest()?;
        Ok(own)
    }

    /// Makes laps until the core rests.
    fn rest(&mut self) -> Result<(), Stopped> {
        while self.end.is_some() && self.core.inbox.works() {
            match self.core.lap_of_a_turn(&self.time) {
                Ok(true) => {}
                Ok(false) if self.core.inbox.works() => self.core.inbox.wait(TICK),
                Ok(false) => {}
                Err(fault) => {
                    tracing::error!("the trading core ends: {fault:?}");
                    self.end = None;
                }
            }
        }
        self.end.as_ref().map(|_| ()).ok_or(Stopped)
    }
}

impl Pace for OnThisThread {
    fn turn(&mut self, at: Now, market: Option<Arc<MarketSnapshot>>) -> Result<(), Stopped> {
        self.core.inbox.begins(at, market)?;
        self.rest()
    }

    fn open(&self) -> Vec<SeenVenue> {
        self.core.open()
    }

    /// Nobody else can.
    fn is_wanted_to_end(&self) -> bool {
        false
    }
}

impl Drop for OnThisThread {
    fn drop(&mut self) {
        if let Some(end) = &mut self.end {
            end.is_wanted = true;
        }
    }
}

impl Core {
    fn play(mut self, mut end: End, time: &VirtualClock) {
        while !self.inbox.is_to_end() {
            self.inbox.beats();
            match self.lap_of_a_turn(time) {
                Ok(true) => {}
                Ok(false) => self.inbox.wait(TICK),
                Err(fault) => {
                    tracing::error!("the trading core ends: {fault:?}");
                    return;
                }
            }
        }
        end.is_wanted = true;
    }

    /// What waits for its record. A command that the core makes while it rests, for the kill switch,
    /// a plan or the planned stop, holds the day as a request does (33 §5).
    pub(super) fn hold(&mut self, held: impl Iterator<Item = Held>) {
        let before = self.waiting.len();
        self.waiting.extend(held);
        if self.waiting.len() > before {
            self.inbox.owes();
        }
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
        let mut last = self.waiting.iter().map(|held| held.awaits());
        let needed = last.try_fold(0, |most, seq| Some(seq?.max(most)));
        if let Some(answer) = self.inbox.answer_from(needed) {
            self.answered(answer)?;
            return Ok(true);
        }
        let has_all = needed.is_some_and(|seq| seq <= self.durable_seq);
        if has_all && self.unwritten.is_empty() && !self.failure.waits() {
            self.inbox.rests();
        }
        Ok(false)
    }
}

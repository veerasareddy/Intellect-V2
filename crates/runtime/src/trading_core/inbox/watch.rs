//! What the watchdog and the trading core see of each other (04 §7a). Both write it and read it under
//! the lock of the inbox, which nobody holds while they work.

use super::{Inbox, OfTheFile, ToCore};
use std::sync::Arc;
use std::time::Duration;
use storage::emergency::EmergencyWriter;

/// How often each of them looks at the other one.
pub(crate) const ROUND: Duration = Duration::from_millis(100);

/// The critical limit of `engine_heartbeat_age` (20) in rounds. They are counted, because a clock
/// jumps when the computer wakes, and nobody has stood still by that.
pub(crate) const STILL: u32 = 50;

/// `None`: this one does not run, or it has ended by itself.
#[derive(Default)]
pub(super) struct Beats {
    core: Option<u64>,
    watchdog: Option<u64>,
}

/// How long one that beats has not done so.
#[derive(Default)]
pub(crate) struct Pulse {
    last: Option<u64>,
    looks: u32,
}

impl Pulse {
    /// Once in each round. `Some(true)`: it has stood still for too long. `Some(false)`: it goes on
    /// after that. `None`: nothing is new.
    pub fn look(&mut self, beat: Option<u64>) -> Option<bool> {
        if beat.is_none() || beat != self.last {
            let has_stood = self.looks >= STILL;
            *self = Self {
                last: beat,
                looks: 0,
            };
            return (has_stood && beat.is_some()).then_some(false);
        }
        self.looks = self.looks.saturating_add(1);
        (self.looks == STILL).then_some(true)
    }
}

fn beat(of: &mut Option<u64>) {
    *of = Some(of.map_or(0, |beats| beats.wrapping_add(1)));
}

impl ToCore {
    /// The watchdog has begun a round. Gives the last beat of the core.
    pub(crate) fn watches(&self) -> Option<u64> {
        let beats = &mut self.0.lock().beats;
        beat(&mut beats.watchdog);
        beats.core
    }

    /// The watchdog ends because somebody wants it.
    pub(crate) fn is_unwatched(&self) {
        self.0.lock().beats.watchdog = None;
    }

    /// The log for the core that starts next. That one takes it away.
    pub(crate) fn emergency_of_the_next(&self) -> Option<Arc<EmergencyWriter>> {
        self.0.lock().emergency.clone()
    }

    /// The emergency log does not answer in time.
    pub(crate) fn file_is_silent(&self) {
        self.0
            .put(|places| places.of_the_file.push_back(OfTheFile::Silent));
    }
}

impl Inbox {
    /// The core has begun a lap. Gives the last beat of the watchdog.
    pub fn beats(&self) -> Option<u64> {
        let beats = &mut self.lock().beats;
        beat(&mut beats.core);
        beats.watchdog
    }
}

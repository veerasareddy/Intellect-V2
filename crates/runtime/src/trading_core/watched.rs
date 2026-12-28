//! The life of the core in a normal start. The watchdog looks at it, and it looks at the watchdog
//! (04 §7a): the one that goes on says that the other one stands still.

use super::inbox::watch::{Pulse, ROUND};
use super::{Core, End};
use crate::mode_controller::STANDS_STILL;
use intellect_core::time::MonoNs;

impl Core {
    pub(super) fn work(mut self, mut end: End) {
        let (mut watchdog, mut next_look) = (Pulse::default(), self.clock.mono_ns());
        while !self.inbox.is_to_end() {
            let beat = self.inbox.beats();
            let now = self.clock.mono_ns();
            if next_look.0 <= now.0 {
                let round = i64::try_from(ROUND.as_nanos()).unwrap_or(i64::MAX);
                next_look = MonoNs(now.0.saturating_add(round));
                match watchdog.look(beat) {
                    Some(true) => self.world.modes.halt(STANDS_STILL),
                    Some(false) => self.world.modes.healthy(STANDS_STILL),
                    None => {}
                }
            }
            match self.lap() {
                Ok(true) => {}
                // The time only wakes it. What is due is read from the clock.
                Ok(false) => self.inbox.wait(ROUND),
                Err(fault) => {
                    tracing::error!("the trading core ends: {fault:?}");
                    return;
                }
            }
        }
        end.is_wanted = true;
    }
}

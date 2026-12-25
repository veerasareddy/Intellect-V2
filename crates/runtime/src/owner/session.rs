//! The owner's session (21 §5). It belongs to the core thread, like everything that changes.

use intellect_core::time::{Clock, MonoNs, TsNs};

/// How long a session stays open after its last use. M1-52 takes it into the manifest, as
/// `owner.session_hours`.
const LIFETIME_NS: i64 = 12 * 3_600 * 1_000_000_000;

/// The last use on both clocks, `None` while the app is locked.
#[derive(Default)]
pub struct Session(Option<(TsNs, MonoNs)>);

impl Session {
    /// Opens it, or moves the end of an open one.
    pub fn renew(&mut self, clock: &dyn Clock) {
        self.0 = Some((clock.ts_ns(), clock.mono_ns()));
    }

    pub fn end(&mut self) {
        self.0 = None;
    }

    /// The monotonic clock can stand still while the computer sleeps, and the other one can be set
    /// back. So the session has ended as soon as one of the two says so.
    pub fn is_open(&self, clock: &dyn Clock) -> bool {
        self.0.is_some_and(|(ts, mono)| {
            let unused = [
                clock.ts_ns().0.saturating_sub(ts.0),
                clock.mono_ns().0.saturating_sub(mono.0),
            ];
            unused.iter().all(|ns| *ns < LIFETIME_NS)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::time::VirtualClock;

    #[test]
    fn a_session_is_open_until_one_of_the_two_clocks_says_that_12_hours_are_over() {
        let clock = VirtualClock::new(TsNs(1_000), MonoNs(5));
        let mut session = Session::default();
        assert!(!session.is_open(&clock));
        session.renew(&clock);
        assert!(session.is_open(&clock));
        for (ts, mono, is_open) in [
            (LIFETIME_NS - 1, LIFETIME_NS - 1, true),
            (LIFETIME_NS, LIFETIME_NS, false),
            // The computer slept.
            (LIFETIME_NS, 7, false),
            // Somebody set the clock back.
            (-LIFETIME_NS, LIFETIME_NS - 1, true),
            (-LIFETIME_NS, LIFETIME_NS, false),
        ] {
            clock.set(TsNs(1_000 + ts), MonoNs(5 + mono));
            assert_eq!(session.is_open(&clock), is_open, "{ts} {mono}");
        }
        session.renew(&clock);
        assert!(session.is_open(&clock));
        session.end();
        assert!(!session.is_open(&clock));
    }
}

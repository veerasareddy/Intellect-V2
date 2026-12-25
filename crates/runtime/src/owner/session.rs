//! The owner's session (21 §5). The core thread opens and ends it. Every thread that gives
//! something out asks for it.

use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::time::{Clock, MonoNs, TsNs};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// How long a session stays open after its last use. M1-52 takes it into the manifest, as
/// `owner.session_hours`.
const LIFETIME_NS: i64 = 12 * 3_600 * 1_000_000_000;

#[derive(Default)]
pub struct Session {
    /// The last use on both clocks, `None` while the app is locked.
    used: Option<(TsNs, MonoNs)>,
    /// How many were opened until now. So nobody takes one for the one before it.
    number: u64,
}

impl Session {
    /// Opens it, or moves the end of an open one.
    pub fn renew(&mut self, clock: &dyn Clock) {
        if !self.is_open(clock) {
            self.number += 1;
        }
        self.used = Some((clock.ts_ns(), clock.mono_ns()));
    }

    pub fn end(&mut self) {
        self.used = None;
    }

    /// The monotonic clock can stand still while the computer sleeps, and the other one can be set
    /// back. So the session has ended as soon as one of the two says so.
    pub fn is_open(&self, clock: &dyn Clock) -> bool {
        self.used.is_some_and(|(ts, mono)| {
            let unused = [
                clock.ts_ns().0.saturating_sub(ts.0),
                clock.mono_ns().0.saturating_sub(mono.0),
            ];
            unused.iter().all(|ns| *ns < LIFETIME_NS)
        })
    }
}

/// The one session, for all threads of the engine.
#[derive(Clone)]
pub struct SharedSession {
    clock: Arc<dyn Clock>,
    session: Arc<Mutex<Session>>,
}

impl SharedSession {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        let session = Arc::default();
        Self { clock, session }
    }

    pub fn renew(&self) {
        self.locked().renew(&*self.clock);
    }

    pub fn end(&self) {
        self.locked().end();
    }

    /// Runs `work` with the number of the open session, or with `None` while the app is locked.
    /// Nobody ends the session meanwhile, so nothing that `work` sends comes after a sign-out.
    pub fn with<T>(&self, work: impl FnOnce(Option<u64>) -> T) -> T {
        let mut session = self.locked();
        let is_open = session.is_open(&*self.clock);
        if !is_open {
            // Once over, it stays over: a clock that is set back opens nothing again.
            session.end();
        }
        work(is_open.then_some(session.number))
    }

    /// The same for a call that a locked app refuses. It is no use of the session: that is for
    /// `renew` to say.
    pub fn while_open<T>(&self, call: &str, work: impl FnOnce(u64) -> T) -> Result<T, Reason> {
        self.with(|open| open.map(work)).ok_or_else(|| {
            let evidence = [("operation", EvidenceValue::Text(call.to_owned()))];
            Reason::new(ReasonCode::NotLoggedIn, evidence)
        })
    }

    fn locked(&self) -> MutexGuard<'_, Session> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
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

    #[test]
    fn each_session_has_a_number_of_its_own_whatever_ended_the_one_before() {
        let clock = Arc::new(VirtualClock::new(TsNs(0), MonoNs(0)));
        let session = SharedSession::new(clock.clone());
        let number = || session.with(|open| open);
        assert_eq!(number(), None);
        session.renew();
        let first = number();
        assert!(first.is_some());
        // A use of it makes no new one.
        clock.set(TsNs(LIFETIME_NS - 1), MonoNs(0));
        session.renew();
        assert_eq!(number(), first);
        // Its time is over, and nobody asked before the next one was opened.
        clock.set(TsNs(2 * LIFETIME_NS), MonoNs(0));
        session.renew();
        let second = number();
        assert!(second.is_some() && second != first);
        session.end();
        assert_eq!(number(), None);
        session.renew();
        assert!(number().is_some() && number() != second);
    }

    #[test]
    fn a_clock_that_is_set_back_opens_no_session_that_was_over() {
        let clock = Arc::new(VirtualClock::new(TsNs(0), MonoNs(0)));
        let session = SharedSession::new(clock.clone());
        session.renew();
        // The computer slept, so only this clock has gone on.
        clock.set(TsNs(LIFETIME_NS), MonoNs(0));
        assert_eq!(session.with(|open| open), None);
        clock.set(TsNs(1), MonoNs(1));
        assert_eq!(session.with(|open| open), None);
    }
}

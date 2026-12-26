//! The owner's session (21 §5). The core thread opens and ends it. Every thread that gives
//! something out asks for it.

use crate::config_authority::InForce;
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::time::{Clock, MonoNs, TsNs};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

const HOUR_NS: i64 = 3_600 * 1_000_000_000;

#[derive(Default)]
pub struct Session {
    /// The last use on both clocks, `None` while the app is locked.
    used: Option<(TsNs, MonoNs)>,
    /// How many were opened until now. So nobody takes one for the one before it.
    number: u64,
}

impl Session {
    /// Opens it, or moves the end of an open one. `hours` is how long it stays open after its last
    /// use.
    pub fn renew(&mut self, clock: &dyn Clock, hours: u32) {
        if !self.is_open(clock, hours) {
            self.number += 1;
        }
        self.used = Some((clock.ts_ns(), clock.mono_ns()));
    }

    pub fn end(&mut self) {
        self.used = None;
    }

    /// The monotonic clock can stand still while the computer sleeps, and the other one can be set
    /// back. So the session has ended as soon as one of the two says so.
    pub fn is_open(&self, clock: &dyn Clock, hours: u32) -> bool {
        let lifetime = i64::from(hours).saturating_mul(HOUR_NS);
        self.used.is_some_and(|(ts, mono)| {
            let unused = [
                clock.ts_ns().0.saturating_sub(ts.0),
                clock.mono_ns().0.saturating_sub(mono.0),
            ];
            unused.iter().all(|ns| *ns < lifetime)
        })
    }
}

/// The one session, for all threads of the engine.
#[derive(Clone)]
pub struct SharedSession {
    clock: Arc<dyn Clock>,
    in_force: InForce,
    session: Arc<Mutex<Session>>,
}

impl SharedSession {
    pub fn new(clock: Arc<dyn Clock>, in_force: InForce) -> Self {
        Self {
            clock,
            in_force,
            session: Arc::default(),
        }
    }

    pub fn renew(&self) {
        self.locked().renew(&*self.clock, self.hours());
    }

    fn hours(&self) -> u32 {
        self.in_force.now().settings().owner_session_hours
    }

    pub fn end(&self) {
        self.locked().end();
    }

    /// Runs `work` with the number of the open session, or with `None` while the app is locked.
    /// Nobody ends the session meanwhile, so nothing that `work` sends comes after a sign-out.
    pub fn with<T>(&self, work: impl FnOnce(Option<u64>) -> T) -> T {
        let mut session = self.locked();
        let is_open = session.is_open(&*self.clock, self.hours());
        if !is_open {
            // Once over, it stays over: a clock that is set back opens nothing again.
            session.end();
        }
        work(is_open.then_some(session.number))
    }

    /// The same for a call that a locked app refuses. It is no use of the session: that is for
    /// `renew` to say.
    pub fn while_open<T>(&self, call: &str, work: impl FnOnce(u64) -> T) -> Result<T, Reason> {
        let done = self.with(|open| open.map(work));
        done.ok_or_else(|| not_logged_in(call))
    }

    /// The check in front of an operation that is done on the thread of its caller. It moves the
    /// end of the session.
    pub fn used_for(&self, operation: &str) -> Result<(), Reason> {
        let mut session = self.locked();
        // Under one lock, so a sign-out in between is not undone.
        if !session.is_open(&*self.clock, self.hours()) {
            session.end();
            return Err(not_logged_in(operation));
        }
        session.renew(&*self.clock, self.hours());
        Ok(())
    }

    fn locked(&self) -> MutexGuard<'_, Session> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn not_logged_in(call: &str) -> Reason {
    let evidence = [("operation", EvidenceValue::Text(call.to_owned()))];
    Reason::new(ReasonCode::NotLoggedIn, evidence)
}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::config::SettingValue;
    use intellect_core::time::VirtualClock;

    /// The shipped `owner.session_hours`.
    const LIFETIME_NS: i64 = 12 * HOUR_NS;

    #[test]
    fn a_session_is_open_until_one_of_the_two_clocks_says_that_its_hours_are_over() {
        for hours in [1, 12, 24] {
            let lifetime = i64::from(hours) * HOUR_NS;
            let clock = VirtualClock::new(TsNs(1_000), MonoNs(5));
            let mut session = Session::default();
            assert!(!session.is_open(&clock, hours));
            session.renew(&clock, hours);
            assert!(session.is_open(&clock, hours));
            for (ts, mono, is_open) in [
                (lifetime - 1, lifetime - 1, true),
                (lifetime, lifetime, false),
                // The computer slept.
                (lifetime, 7, false),
                // Somebody set the clock back.
                (-lifetime, lifetime - 1, true),
                (-lifetime, lifetime, false),
            ] {
                clock.set(TsNs(1_000 + ts), MonoNs(5 + mono));
                let found = session.is_open(&clock, hours);
                assert_eq!(found, is_open, "{hours}: {ts} {mono}");
            }
            session.renew(&clock, hours);
            assert!(session.is_open(&clock, hours));
            session.end();
            assert!(!session.is_open(&clock, hours));
        }
    }

    #[test]
    fn a_change_of_the_hours_counts_for_the_session_that_is_open() {
        let clock = Arc::new(VirtualClock::new(TsNs(0), MonoNs(0)));
        let in_force = InForce::shipped();
        let session = SharedSession::new(clock.clone(), in_force.clone());
        session.renew();
        let is_open = || session.with(|open| open.is_some());
        clock.set(TsNs(2 * HOUR_NS), MonoNs(2 * HOUR_NS));
        assert!(is_open());
        in_force.set("owner.session_hours", SettingValue::Int(3));
        assert!(is_open());
        in_force.set("owner.session_hours", SettingValue::Int(2));
        assert!(!is_open());
        // It was over, so a longer time opens nothing again.
        in_force.set("owner.session_hours", SettingValue::Int(24));
        assert!(!is_open());
    }

    #[test]
    fn each_session_has_a_number_of_its_own_whatever_ended_the_one_before() {
        let clock = Arc::new(VirtualClock::new(TsNs(0), MonoNs(0)));
        let session = SharedSession::new(clock.clone(), InForce::shipped());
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
    fn a_use_moves_the_end_of_an_open_session_and_opens_none() {
        let clock = Arc::new(VirtualClock::new(TsNs(0), MonoNs(0)));
        let session = SharedSession::new(clock.clone(), InForce::shipped());
        let refused = session.used_for("mode.get").unwrap_err();
        assert_eq!(refused.code, ReasonCode::NotLoggedIn);
        assert!(refused.fits_schema());
        assert_eq!(session.with(|open| open), None);

        session.renew();
        clock.set(TsNs(LIFETIME_NS - 1), MonoNs(0));
        session.used_for("mode.get").unwrap();
        clock.set(TsNs(2 * LIFETIME_NS - 2), MonoNs(0));
        session.used_for("mode.get").unwrap();
        clock.set(TsNs(3 * LIFETIME_NS), MonoNs(0));
        assert!(session.used_for("mode.get").is_err());
        // Once over, it stays over.
        clock.set(TsNs(1), MonoNs(1));
        assert!(session.used_for("mode.get").is_err());
    }

    #[test]
    fn a_clock_that_is_set_back_opens_no_session_that_was_over() {
        let clock = Arc::new(VirtualClock::new(TsNs(0), MonoNs(0)));
        let session = SharedSession::new(clock.clone(), InForce::shipped());
        session.renew();
        // The computer slept, so only this clock has gone on.
        clock.set(TsNs(LIFETIME_NS), MonoNs(0));
        assert_eq!(session.with(|open| open), None);
        clock.set(TsNs(1), MonoNs(1));
        assert_eq!(session.with(|open| open), None);
    }
}

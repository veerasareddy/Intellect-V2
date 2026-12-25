//! Time stamps (05 §3) and the clock that the wiring injects (REQ-A-012, 04 §4).

use serde::{Deserialize, Serialize};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// `ts_ns`: UTC wall clock, nanoseconds since the Unix epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TsNs(pub i64);

/// `mono_ns`: monotonic clock in nanoseconds, for latency only. Its zero is chosen by the clock, so
/// only two readings of one clock can be compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonoNs(pub i64);

/// The only source of time. One clock is shared by the threads of the engine.
pub trait Clock: Send + Sync {
    fn ts_ns(&self) -> TsNs;
    fn mono_ns(&self) -> MonoNs;
}

/// The clock of the machine.
pub struct SystemClock {
    started: Instant,
}

impl SystemClock {
    /// `mono_ns` counts from this call.
    pub fn start() -> Self {
        Self {
            started: instant_now(),
        }
    }
}

impl Clock for SystemClock {
    #[expect(clippy::disallowed_methods, reason = "the system clock reads it here")]
    fn ts_ns(&self) -> TsNs {
        let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH);
        TsNs(signed_ns(since_epoch.map_err(|before| before.duration())))
    }

    fn mono_ns(&self) -> MonoNs {
        MonoNs(signed_ns(Ok(instant_now().duration_since(self.started))))
    }
}

#[expect(clippy::disallowed_methods, reason = "the system clock reads it here")]
fn instant_now() -> Instant {
    Instant::now()
}

/// The distance from a zero point: `Ok` after it, `Err` before it. A distance that i64 cannot hold
/// becomes the nearest end of i64.
fn signed_ns(distance: Result<Duration, Duration>) -> i64 {
    match distance {
        Ok(after) => i64::try_from(after.as_nanos()).unwrap_or(i64::MAX),
        Err(before) => i64::try_from(before.as_nanos()).map_or(i64::MIN, |ns| -ns),
    }
}

/// A clock for replay, backtest and tests: it returns what it was last set to.
pub struct VirtualClock {
    now: Mutex<(TsNs, MonoNs)>,
}

impl VirtualClock {
    pub fn new(ts: TsNs, mono: MonoNs) -> Self {
        Self {
            now: Mutex::new((ts, mono)),
        }
    }

    pub fn set(&self, ts: TsNs, mono: MonoNs) {
        *self.now() = (ts, mono);
    }

    fn now(&self) -> MutexGuard<'_, (TsNs, MonoNs)> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Clock for VirtualClock {
    fn ts_ns(&self) -> TsNs {
        self.now().0
    }

    fn mono_ns(&self) -> MonoNs {
        self.now().1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;

    fn read(clock: &dyn Clock) -> (TsNs, MonoNs) {
        (clock.ts_ns(), clock.mono_ns())
    }

    #[test]
    fn the_virtual_clock_moves_only_when_it_is_set() {
        let clock = Arc::new(VirtualClock::new(TsNs(10), MonoNs(20)));
        let engine: Arc<dyn Clock> = Arc::clone(&clock) as _;
        assert_eq!(read(&*engine), (TsNs(10), MonoNs(20)));

        clock.set(TsNs(-5), MonoNs(7));
        let in_thread = thread::spawn(move || {
            let first = read(&*engine);
            thread::sleep(Duration::from_millis(2));
            (first, read(&*engine))
        });
        let expected = (TsNs(-5), MonoNs(7));
        assert_eq!(in_thread.join().unwrap(), (expected, expected));
    }

    #[test]
    fn a_wall_time_becomes_nanoseconds_and_stops_at_the_ends_of_i64() {
        const LAST: u64 = i64::MAX as u64;
        let after = |ns| signed_ns(Ok(Duration::from_nanos(ns)));
        let before = |ns| signed_ns(Err(Duration::from_nanos(ns)));
        assert_eq!([after(0), after(1), after(LAST)], [0, 1, i64::MAX]);
        assert_eq!(
            [after(LAST + 1), signed_ns(Ok(Duration::MAX))],
            [i64::MAX; 2]
        );
        assert_eq!([before(1), before(LAST)], [-1, i64::MIN + 1]);
        assert_eq!([before(LAST + 1), before(LAST + 2)], [i64::MIN; 2]);
        assert_eq!(signed_ns(Err(Duration::MAX)), i64::MIN);
    }

    #[test]
    fn the_system_clock_reads_the_machine() {
        const START_OF_2026: i64 = 1_767_225_600_000_000_000;
        const START_OF_2100: i64 = 4_102_444_800_000_000_000;
        let clock = SystemClock::start();
        let (ts, first) = read(&clock);
        assert!((START_OF_2026..START_OF_2100).contains(&ts.0), "{ts:?}");
        assert!(first.0 >= 0, "{first:?}");
        thread::sleep(Duration::from_millis(5));
        let second = clock.mono_ns();
        assert!(second.0 - first.0 >= 1_000_000, "{first:?} {second:?}");
    }
}

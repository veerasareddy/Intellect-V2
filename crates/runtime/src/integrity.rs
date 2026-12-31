//! The check of `intellect.db` every hour while the engine runs (10 §4, "Integrity while running").
//! It has a thread of its own: on a file of a year the check takes seconds, and no page and no order
//! waits for it. A failure is HALT `database_integrity` (20, T-FSM-092).
use crate::mode_controller::ModeController;
use intellect_core::trading_types::HaltCause;
use std::io;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use storage::checks;
use storage::paths::DataDir;
/// How often (10 §4).
const EVERY: Duration = Duration::from_secs(3_600);
/// The thread. It ends with this, after the check that runs.
pub(crate) struct Integrity {
    /// `None` at the end alone.
    running: Option<(Sender<()>, JoinHandle<()>)>,
}
impl Integrity {
    /// The first check is an hour after the start, whose own check is the full one (10 §4).
    pub(crate) fn start(dir: DataDir, modes: ModeController) -> io::Result<Self> {
        let (end, is_to_end) = channel();
        let thread = thread::Builder::new().name("integrity".to_owned());
        let thread = thread.spawn(move || {
            while is_to_end.recv_timeout(EVERY) == Err(RecvTimeoutError::Timeout) {
                check(&dir, &modes);
            }
        })?;
        Ok(Self {
            running: Some((end, thread)),
        })
    }
}
impl Drop for Integrity {
    fn drop(&mut self) {
        if let Some((end, thread)) = self.running.take() {
            drop(end);
            if thread.join().is_err() {
                tracing::error!("the check of the database had panicked");
            }
        }
    }
}
/// One check. The halt stays until the owner's Resume, whatever a later check finds.
fn check(dir: &DataDir, modes: &ModeController) {
    if let Err(error) = checks::hourly(dir) {
        tracing::error!("the hourly check of the database failed: {error}");
        modes.halt(HaltCause::DatabaseIntegrity);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_authority::InForce;
    use crate::owner::session::SharedSession;
    use intellect_core::event::{Event, ModeChanged};
    use intellect_core::id::SeededIds;
    use intellect_core::time::{MonoNs, TsNs, VirtualClock};
    use market::registry::Registry;
    use std::fs;
    use std::sync::Arc;
    use storage::journal::{CHECKPOINT_THRESHOLD, JournalWriter};
    use storage::read::Reader;
    use storage::sql_for_tests;
    /// An engine's data and its modes, in a folder of the test that is removed at its end.
    struct Bench {
        dir: DataDir,
        journal: Arc<JournalWriter>,
        modes: ModeController,
    }
    impl Bench {
        fn new(test: &str) -> Self {
            let name = format!("intellect-integrity-{}-{test}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            fs::create_dir(&folder).unwrap();
            let dir = DataDir::open(Some(&folder)).unwrap();
            let journal = Arc::new(JournalWriter::start(&dir, CHECKPOINT_THRESHOLD).unwrap());
            let clock = Arc::new(VirtualClock::new(TsNs(1_000), MonoNs(5)));
            let modes = ModeController::start(
                Reader::open(&dir).unwrap(),
                Arc::clone(&journal),
                clock.clone(),
                Box::new(SeededIds::new(1)),
                SharedSession::new(clock, InForce::shipped()),
                Registry::shipped().unwrap(),
                false,
            );
            let modes = modes.unwrap();
            Self {
                dir,
                journal,
                modes,
            }
        }
        /// The halts of the journal.
        fn halts(&self) -> Vec<HaltCause> {
            let last = self.journal.hand_over(Vec::new()).unwrap().end - 1;
            self.journal.wait_durable(last).unwrap();
            let records = Reader::open(&self.dir).unwrap().records_after(0).unwrap();
            let halts = records
                .into_iter()
                .filter_map(|(_, record)| match record.event {
                    Event::ModeChanged(ModeChanged::Halted(cause)) => Some(cause),
                    _ => None,
                });
            halts.collect()
        }
    }
    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.dir.path());
        }
    }
    #[test]
    fn t_fsm_092_a_sound_file_halts_nothing_and_the_thread_ends_without_waiting_for_its_hour() {
        let bench = Bench::new("sound");
        check(&bench.dir, &bench.modes);
        assert_eq!(bench.modes.halt_causes(), []);
        assert_eq!(bench.halts(), []);
        let thread = Integrity::start(bench.dir.clone(), bench.modes.clone()).unwrap();
        assert!(thread.running.is_some());
        drop(thread);
        assert_eq!(bench.modes.halt_causes(), []);
    }
    #[test]
    fn t_fsm_092_a_check_that_fails_halts_with_database_integrity_and_journals_it() {
        let bench = Bench::new("damaged");
        let held_back = sql_for_tests::hold(&bench.dir).unwrap();
        held_back
            .write(
                "PRAGMA ignore_check_constraints = ON; \
                 INSERT INTO config_effective VALUES ('a', '1', '2', 2, 'HOT')",
            )
            .unwrap();
        check(&bench.dir, &bench.modes);
        assert_eq!(bench.modes.halt_causes(), [HaltCause::DatabaseIntegrity]);
        // The next hour finds the same, and says nothing new.
        check(&bench.dir, &bench.modes);
        assert_eq!(bench.halts(), [HaltCause::DatabaseIntegrity]);
    }
}

//! The free disk space as the engine measures it (25 §9, T-REL-009, ADR-0058): what the system answers
//! is planted, and the ModeController, the inbox and Doctor are the real ones.
use super::*;
use crate::health::disk::{Free, PACE};
use crate::mode_controller::blocks::disk_space_low;
use api::envelope::ShownReason;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::SyncSender;
const MB: u64 = 1 << 20;
/// What reduces risk, which the disk never holds up.
const EXITS: [Action; 4] = [
    Action::RiskReducingExit,
    Action::ProtectiveExit,
    Action::Flatten,
    Action::Protection,
];
/// A system that answers only what the test gives it, and waits for that.
struct Planted {
    answers: SyncSender<io::Result<u64>>,
    calls: Arc<AtomicU32>,
}
fn planted() -> (Planted, Measure) {
    let (answers, given) = sync_channel(8);
    let given = Mutex::new(given);
    let calls = Arc::new(AtomicU32::new(0));
    let counted = Arc::clone(&calls);
    let measure: Measure = Box::new(move |_: &Path| {
        counted.fetch_add(1, Ordering::SeqCst);
        let given = given.lock().unwrap();
        let ended = || Err(io::Error::other("the test has ended"));
        given.recv().unwrap_or_else(|_| ended())
    });
    (Planted { answers, calls }, measure)
}
impl Bench {
    /// Waits until the thread of the disk has taken its answer in.
    fn disk_is(&self, free: &Free) {
        for _ in 0..10_000 {
            if self.health.parts.free_space.free() == *free {
                return;
            }
            thread::sleep(Duration::from_millis(1));
        }
        panic!("the disk is not {free:?}");
    }
    fn folder(&self) -> PathBuf {
        self.health.parts.data.clone()
    }
    /// The refusal of an entry, or `Ok`; every exit goes all the same.
    fn entry(&self) -> Result<(), Reason> {
        for action in EXITS {
            assert_eq!(self.modes.permits(action), Ok(()), "{action:?}");
        }
        self.modes.permits(Action::ManualEntry)
    }
    /// The text of the alert of the disk that the inbox was told of last.
    fn alert_of_the_disk(&self) -> String {
        let told = self
            .health
            .parts
            .notify
            .last_checked()
            .into_iter()
            .flatten();
        let mut own =
            told.filter(|it| it.state.as_deref().is_some_and(|it| it.starts_with("disk")));
        own.next().unwrap().text
    }
}
/// Scenario 102, `SAFETY_CONTROLS`, its half about the disk: free space at the warning limit is an
/// alert and no block. At the critical limit the alert of the warning ends and one of its own begins,
/// entries are refused with `DISK_SPACE_LOW` on the whole platform, and exits go on. With room again
/// all of it ends.
#[test]
fn scenario_102_a_disk_that_fills_up_alerts_then_blocks_the_entries_and_exits_go_on() {
    let (planted, measure) = planted();
    planted.answers.send(Ok(1_000 * MB)).unwrap();
    let mut bench = Bench::with("disk-fills", measure);
    bench.modes.ready();
    assert_eq!(bench.level(&invariants::DISK), "WARNING");
    assert_eq!(bench.told(), ["disk_free_low"]);
    assert!(
        bench
            .alert_of_the_disk()
            .contains("Trading goes on as before")
    );
    assert_eq!(bench.entry(), Ok(()));
    planted.answers.send(Ok(400 * MB)).unwrap();
    bench.pass(PACE);
    bench.looks();
    bench.disk_is(&Free::Mb(400));
    assert_eq!(bench.level(&invariants::DISK), "CRITICAL");
    assert_eq!(bench.told(), ["disk_free"]);
    let alert = bench.alert_of_the_disk();
    assert!(alert.contains("No new trade is opened"), "{alert}");
    let folder = bench.folder();
    let answer = format!("Only 400 MB are free on the disk of {}", folder.display());
    let full = disk_space_low(Some(&folder), Some(400), &answer);
    assert!(full.fits_schema());
    assert_eq!(bench.entry(), Err(full.clone()));
    let message = to_value(ShownReason::from(full)).unwrap()["message"].clone();
    let expected = format!(
        "{answer}. While 512 MB or less are free on the disk that holds Intellect's data, or this \
         is not known, no new entry is taken"
    );
    assert!(
        message.as_str().unwrap().starts_with(&expected),
        "{message}"
    );
    let safety = to_value(bench.modes.safety()).unwrap();
    assert_eq!(safety["state"], "DEGRADED");
    let blocks = safety["blocks"].as_array().unwrap();
    let is_it = |it: &&Value| it["reason_code"] == "DISK_SPACE_LOW";
    assert_eq!(blocks.iter().find(is_it).unwrap()["scope"], "PLATFORM");
    planted.answers.send(Ok(3_000 * MB)).unwrap();
    bench.pass(PACE);
    bench.looks();
    bench.disk_is(&Free::Mb(3_000));
    assert_eq!(bench.level(&invariants::DISK), "ON_TARGET");
    assert_eq!(bench.told(), [""; 0]);
    assert_eq!(bench.entry(), Ok(()));
}
/// T-REL-009: when the system answers with an error, the check fails and names the folder and the
/// answer, never a number, an entry is refused with `DISK_SPACE_LOW`, and an exit goes. "Check
/// again" measures anew, and the good answer ends all of it.
#[test]
fn t_rel_009_an_error_of_the_system_fails_the_check_until_the_next_good_measurement() {
    let (planted, measure) = planted();
    let gone = io::Error::other("the disk is gone");
    planted.answers.send(Err(gone)).unwrap();
    let mut bench = Bench::with("disk-error", measure);
    bench.modes.ready();
    let folder = bench.folder();
    let answer = format!(
        "The free space on the disk of {} cannot be measured: the system answered \"the disk is \
         gone\"",
        folder.display()
    );
    assert_eq!(
        bench.entry(),
        Err(disk_space_low(Some(&folder), None, &answer))
    );
    assert_eq!(bench.level(&invariants::DISK), "NOT_MEASURED");
    assert_eq!(bench.told(), ["disk_free"]);
    let calls = planted.calls.load(Ordering::SeqCst);
    assert!(bench.health.may_run(IdempotencyKey::of(b"check again")));
    bench.health.doctor_has_found(Ok(()));
    let report = to_value(bench.health.report()).unwrap();
    let row = &report["checks"][1];
    assert_eq!(row["result"], "FAIL");
    let found = format!("{answer}. The data of Intellect takes");
    assert!(row["found"].as_str().unwrap().starts_with(&found), "{row}");
    planted.answers.send(Ok(3_000 * MB)).unwrap();
    bench.disk_is(&Free::Mb(3_000));
    assert_eq!(planted.calls.load(Ordering::SeqCst), calls + 1);
    assert_eq!(bench.entry(), Ok(()));
    bench.looks();
    let told = bench.told();
    assert!(!told.iter().any(|it| it.starts_with("disk")), "{told:?}");
}
/// T-REL-009, 25 §9: after a start entries wait for the first answer, and the check fails with its
/// alert only once the next measurement is due without it. One that hangs is not started a second
/// time and holds no look up, and its late answer ends the fault. A later one that hangs leaves no
/// older value in force.
#[test]
fn t_rel_009_a_system_that_does_not_answer_fails_the_check_from_the_next_due_measurement() {
    let (planted, measure) = planted();
    let mut bench = Bench::with("disk-silent", measure);
    bench.modes.ready();
    let folder = bench.folder();
    let refused = |words: &str| {
        let answer = format!("The free space on the disk of {} {words}", folder.display());
        Err(disk_space_low(Some(&folder), None, &answer))
    };
    let not_yet = "has not been measured since Intellect started";
    assert_eq!(bench.entry(), refused(not_yet));
    assert_eq!(bench.level(&invariants::DISK), "NOT_MEASURED");
    assert_eq!(bench.told(), [""; 0]);
    let silent = "cannot be measured: the system does not answer";
    for _ in 0..3 {
        bench.pass(PACE);
        bench.looks();
        assert_eq!(bench.entry(), refused(silent));
        assert_eq!(bench.told(), ["disk_free"]);
    }
    planted.answers.send(Ok(3_000 * MB)).unwrap();
    bench.disk_is(&Free::Mb(3_000));
    assert_eq!(planted.calls.load(Ordering::SeqCst), 1);
    assert_eq!(bench.entry(), Ok(()));
    bench.pass(PACE);
    bench.looks();
    assert_eq!(bench.entry(), Ok(()), "it has not been due yet");
    bench.pass(PACE);
    bench.looks();
    assert_eq!(bench.entry(), refused(silent));
}

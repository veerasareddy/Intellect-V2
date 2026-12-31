//! The checks of Doctor that need no broker (25 §9). It changes nothing: each check says what it
//! found, and what it cannot measure has failed.

use crate::owner::store::StoreError;
use api::envelope::Refusal;
use api::types::system::{DoctorCheck, DoctorItem, DoctorReport, DoctorResult};
use intellect_core::scope::InstrumentId;
use intellect_core::time::TsNs;
use market::registry::{self, Registry};
use std::path::Path;
use std::{fs, io};
use trading::alert_policy::{Checked, Raise, of_a_check};

/// What the checks are about.
pub(super) struct Asked<'a> {
    /// What came of the test item in the secret store.
    pub store: Result<(), StoreError>,
    /// How many bytes the owner's data has. `None`: nobody could count them.
    pub kept: Option<u64>,
    /// What the newest measurement of the free disk space found.
    pub disk: (DoctorResult, String),
    pub started: TsNs,
    pub now: TsNs,
    pub registry: &'a Registry,
}

pub(super) fn report(asked: &Asked) -> DoctorReport {
    let not_measured = |check, what: &str| DoctorCheck {
        check,
        result: DoctorResult::Fail,
        found: format!(
            "Not measured. This version of Intellect cannot find out {what} yet, so look at it \
             yourself"
        ),
    };
    let local = |at| asked.registry.local_time(InstrumentId::Spy, at);
    DoctorReport {
        ran: local(asked.now),
        checks: vec![
            not_measured(
                DoctorItem::ClockDrift,
                "whether the clock of this computer is right",
            ),
            disk(asked.kept, asked.disk.clone()),
            secret_store(asked.store),
            not_measured(
                DoctorItem::Power,
                "whether this computer runs on its battery or goes to sleep",
            ),
            engine(asked, &local(asked.started)),
        ],
    }
}

/// 10 §5: beside what is free it says what Intellect keeps itself.
fn disk(kept: Option<u64>, (result, found): (DoctorResult, String)) -> DoctorCheck {
    let kept = match kept {
        Some(bytes) => format!("The data of Intellect takes {} MB", bytes.div_ceil(1 << 20)),
        None => "How much the data of Intellect takes is not known".to_owned(),
    };
    DoctorCheck {
        check: DoctorItem::DiskFree,
        result,
        found: format!("{found}. {kept}"),
    }
}

/// Of every file in this folder and those below it. A link is not followed.
pub(super) fn size_of(folder: &Path) -> io::Result<u64> {
    let mut all: u64 = 0;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let size = match entry.file_type()?.is_dir() {
            true => size_of(&entry.path())?,
            false => entry.metadata()?.len(),
        };
        all = all.saturating_add(size);
    }
    Ok(all)
}

fn secret_store(found: Result<(), StoreError>) -> DoctorCheck {
    let (result, found) = match found {
        Ok(()) => (
            DoctorResult::Pass,
            "The password store of this computer took a test item, gave it back and deleted it"
                .to_owned(),
        ),
        Err(error) => (DoctorResult::Fail, Refusal::from(error).to_string()),
    };
    DoctorCheck {
        check: DoctorItem::SecretStore,
        result,
        found,
    }
}

/// It answers, so it runs. A start of today is shown, because nobody else says that it stopped.
fn engine(asked: &Asked, started: &str) -> DoctorCheck {
    let zone = asked.registry.zone(InstrumentId::Spy);
    let day = |at| registry::date(zone, at);
    let is_of_today = day(asked.started) == day(asked.now);
    DoctorCheck {
        check: DoctorItem::Engine,
        result: match is_of_today {
            true => DoctorResult::Warn,
            false => DoctorResult::Pass,
        },
        found: match is_of_today {
            true => format!("Intellect runs. It started today, at {started}"),
            false => format!("Intellect has run since {started}"),
        },
    }
}

/// The states for the inbox: one for each check that did not pass (17 §8). That of the disk follows
/// its measurement and not the run (`disk::FreeSpace::alert`).
pub(super) fn alerts(report: &DoctorReport) -> Vec<Raise> {
    let raise = |check: &DoctorCheck| {
        let weight = match check.result {
            DoctorResult::Pass => return None,
            DoctorResult::Warn => 1,
            DoctorResult::Fail => 2,
        };
        let name = match check.check {
            DoctorItem::ClockDrift => "clock_drift",
            DoctorItem::DiskFree => return None,
            DoctorItem::SecretStore => "secret_store",
            DoctorItem::Power => "power",
            DoctorItem::Engine => "engine",
        };
        let found = format!("A check of Doctor did not pass. {}", check.found);
        Some(of_a_check(Checked::Doctor, name, None, &found, weight))
    };
    report.checks.iter().filter_map(raise).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::to_value;

    const DAY: i64 = 24 * 3_600 * 1_000_000_000;
    const NOW: i64 = 1_800_000_000_000_000_000;

    fn found(store: Result<(), StoreError>, started: i64) -> DoctorReport {
        let registry = Registry::shipped().unwrap();
        report(&Asked {
            store,
            kept: Some(3 << 20),
            disk: (DoctorResult::Pass, "9 MB are free".to_owned()),
            started: TsNs(started),
            now: TsNs(NOW),
            registry: &registry,
        })
    }

    fn results(report: &DoctorReport) -> Vec<(String, String)> {
        let checks = to_value(report).unwrap()["checks"].clone();
        let checks = checks.as_array().unwrap().iter();
        let text = |of: &serde_json::Value| of.as_str().unwrap().to_owned();
        checks
            .map(|it| (text(&it["check"]), text(&it["result"])))
            .collect()
    }

    #[test]
    fn t_rel_009_what_cannot_be_measured_fails_and_says_so() {
        let report = found(Ok(()), NOW - 2 * DAY);
        let expected = [
            ("CLOCK_DRIFT", "FAIL"),
            ("DISK_FREE", "PASS"),
            ("SECRET_STORE", "PASS"),
            ("POWER", "FAIL"),
            ("ENGINE", "PASS"),
        ];
        let expected = expected.map(|(check, result)| (check.to_owned(), result.to_owned()));
        assert_eq!(results(&report), expected);
        for check in &report.checks {
            let is_failed = matches!(check.result, DoctorResult::Fail);
            assert_eq!(check.found.starts_with("Not measured."), is_failed);
        }
        let disk = &report.checks[1].found;
        assert_eq!(disk, "9 MB are free. The data of Intellect takes 3 MB");
        // Each that did not pass is one state, which the next run can end. That of the disk follows
        // its measurement.
        let mut report = report;
        report.checks[1].result = DoctorResult::Fail;
        let states = alerts(&report).into_iter().map(|it| it.state.unwrap());
        let states: Vec<_> = states.collect();
        assert_eq!(states, ["clock_drift", "power"]);
    }

    #[test]
    fn t_rel_009_a_store_that_fails_is_named_as_the_sign_in_names_it() {
        for error in [StoreError::Locked, StoreError::Missing, StoreError::Refused] {
            let report = found(Err(error), NOW - 2 * DAY);
            assert_eq!(results(&report)[2].1, "FAIL");
            assert_eq!(report.checks[2].found, Refusal::from(error).to_string());
        }
    }

    #[test]
    fn t_rel_009_an_engine_that_started_today_is_a_warning() {
        assert_eq!(results(&found(Ok(()), NOW))[4].1, "WARN");
        assert_eq!(results(&found(Ok(()), NOW - DAY))[4].1, "PASS");
    }
}

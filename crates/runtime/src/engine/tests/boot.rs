//! A start that fails, one behind an end that nobody had planned (04 §6, 10 §2), and one that finds
//! a damaged log of the database (10 §4, scenario 116).

use super::*;
use crate::owner::store::SecretStore;
use std::fs::File;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};
use storage::boot::log::set_aside;
use storage::instance::InstanceLock;
use storage::sql_for_tests::{hold, keep_log};

pub const PASSWORD: &str = "correct horse battery";
const HALTED: &str = "HALTED_RESUME_REQUIRED";
/// The journal takes no record from here on.
const NO_RECORD: &str =
    "CREATE TRIGGER no BEFORE INSERT ON journal BEGIN SELECT RAISE(ABORT, 'no'); END";

/// One data directory with the keychain of its owner, over several starts.
struct Install {
    temp: Temp,
    store: Arc<MemoryStore>,
    clock: Arc<VirtualClock>,
}

impl Install {
    /// Its first run had an owner and ended with its mark.
    fn new(test: &str) -> Self {
        let install = Self {
            temp: Temp::new(test),
            store: Arc::default(),
            clock: clock(),
        };
        let engine = install.start().unwrap();
        create_owner(&engine, 1);
        change(&engine, 0x40, 15);
        install.stops(&engine);
        install
    }

    fn writes(&self, sql: &str) {
        hold(&self.temp.0).unwrap().write(sql).unwrap();
    }

    /// As a run would that ends right behind it.
    fn records(&self, event: Event) {
        let writer = JournalWriter::start(&self.temp.0, CHECKPOINT_THRESHOLD).unwrap();
        let event_id = EventId::draw(&mut SeededIds::new(70), TsNs(NOW)).unwrap();
        let seq = writer.append(Record {
            event_id,
            stream: Stream::System,
            ts_ns: self.clock.ts_ns(),
            idempotency_key: IdempotencyKey::of(event_id.as_bytes()),
            event,
            ..foreign()
        });
        writer.wait_durable(seq.unwrap()).unwrap();
    }

    fn start(&self) -> Result<Engine, StartError> {
        self.start_as(THIS_BUILD)
    }

    /// A second passes before each start.
    fn start_as(&self, build: &str) -> Result<Engine, StartError> {
        let (ts, mono) = (self.clock.ts_ns().0, self.clock.mono_ns().0);
        let second = 1_000_000_000;
        self.clock.set(TsNs(ts + second), MonoNs(mono + second));
        let store = Arc::clone(&self.store) as Arc<dyn SecretStore>;
        let clock = self.clock.clone();
        let (build, ids) = (Some(build.to_owned()), Box::new(SeededIds::new(7)));
        let engine = Engine::start_as(build, &self.temp.0, clock, ids, store)?;
        open_session(&engine);
        Ok(engine)
    }

    fn stops(&self, engine: &Engine) {
        // It is the hour of a session, so the stop is asked for twice.
        // Every run has seconds of its own, so no command comes twice.
        let second = u32::try_from((self.clock.ts_ns().0 - NOW) / 1_000_000_000).unwrap();
        let (first, confirms) = (0x80 + 2 * second, 0x81 + 2 * second);
        let asked = send(engine, &command(first, "system.shutdown", json!({})));
        let body = json!({"token": asked["evidence"]["token"]});
        let answer = send(engine, &command(confirms, "system.shutdown", body));
        assert_eq!(answer, json!({"command_id": id(confirms)}));
        assert!(engine.waits_for_stop());
        engine.shutdown().unwrap();
    }

    fn content(&self) -> Vec<u8> {
        fs::read(self.temp.0.intellect_db()).unwrap()
    }

    /// The row of its version of the settings in the journal is another one than its checksum says.
    fn is_damaged(&self) {
        self.flips(0x019b_76da_a87b_7f5a_875c_0000_0000_0041);
    }

    /// The same bit once more.
    fn is_mended(&self) {
        self.flips(0x019b_76da_a87b_7f5a_875c_0000_0000_0051);
    }

    fn flips(&self, command_id: u128) {
        self.temp.edit(|content| {
            let mut windows = content.windows(16);
            let at = windows.position(|bytes| bytes == command_id.to_be_bytes());
            content[at.unwrap() + 15] ^= 0x10;
        });
    }

    fn findings(&self) -> Vec<(TsNs, TsNs)> {
        let records = self.temp.journal().into_iter();
        let found = records.filter_map(|it| match it.event {
            Event::ModeChanged(ModeChanged::UnplannedStopFound { last_record }) => {
                Some((it.ts_ns, last_record))
            }
            _ => None,
        });
        found.collect()
    }
}

fn safety(engine: &Engine) -> Value {
    send(engine, &call("safety.state", json!({})))
}

/// The key and the text of every alert that waits or stands.
fn alerts(engine: &Engine) -> Vec<(String, String)> {
    alerts_are_written(engine);
    let page = send(engine, &call("alerts.inbox", json!({"before": null})));
    let alerts = page["alerts"].as_array().unwrap().iter();
    let text = |it: &Value| it.as_str().unwrap().to_owned();
    alerts
        .map(|it| (text(&it["key"]), text(&it["text"])))
        .collect()
}

fn the_one<'a>(alerts: &'a [(String, String)], key: &str) -> &'a str {
    let mut of_it = alerts.iter().filter(|(it, _)| it == key);
    let (_, text) = of_it.next().unwrap_or_else(|| panic!("{alerts:?}"));
    assert_eq!(of_it.next(), None);
    text
}

pub fn resume(engine: &Engine, n: u32, password: &str) -> Value {
    let body = json!({"reauth": {"password": password}});
    send(engine, &command(n, "safety.resume", body))
}

/// The engine answers, and everything that it says is that it knows nothing.
#[test]
fn t_fsm_093_a_failed_check_of_the_file_ends_in_an_engine_that_is_halted_and_says_why() {
    let install = Install::new("t-fsm-093");
    install.is_damaged();
    let before = install.content();
    let engine = install.start().unwrap();
    let halted = safety(&engine);
    assert_eq!(halted["state"], "HALTED", "{halted}");
    assert_eq!(halted["halt"]["cause"], "database_integrity", "{halted}");
    let alerts = alerts(&engine);
    let text = the_one(&alerts, "safety.halted.v1");
    for part in [
        "the checksum of journal row ",
        "It knows no position, judges no stop and sends nothing",
        "What rests at your broker works on",
    ] {
        assert!(text.contains(part), "{text}");
    }
    // No page can take an answer for "nothing is open".
    for (op, body) in [
        ("positions.list", json!({})),
        ("trades.list", json!({})),
        ("config.section", json!({"section": BACKUPS})),
        ("health.summary", json!({})),
    ] {
        let refused = send(&engine, &call(op, body));
        assert_eq!(refused["reason_code"], HALTED, "{op}: {refused}");
    }
    let load = json!({"action": "PLAY"});
    assert_eq!(
        send(&engine, &command(2, "player.control", load))["reason_code"],
        HALTED
    );
    for topic in [Topic::Positions, Topic::Config, Topic::Health] {
        assert_eq!(
            refused(engine.subscribe(topic).err().unwrap())["reason_code"],
            HALTED
        );
    }
    for topic in [Topic::System, Topic::Mode, Topic::Safety, Topic::Alerts] {
        engine.subscribe(topic).unwrap();
    }
    // The owner is known, and a locked app says nothing but that.
    end_session(&engine);
    assert_eq!(
        refused(engine.subscribe(Topic::Positions).err().unwrap())["reason_code"],
        "NOT_LOGGED_IN"
    );
    let status = send(&engine, &call("system.status", json!({})));
    assert_eq!(status["owner"]["state"], "PRESENT", "{status}");
    let login = command(3, "session.login", json!({"password": PASSWORD}));
    assert_eq!(send(&engine, &login), json!({"command_id": id(3)}));
    // The data belongs to it all the same, and it has changed nothing there.
    let second = install.start().err().unwrap();
    assert!(matches!(second, StartError::AlreadyRunning), "{second:?}");
    engine.shutdown().unwrap();
    assert_eq!(install.content(), before);
}

/// It is asked again every minute, for as long as nobody has said that they know.
#[test]
fn the_alert_of_a_failed_start_is_repeated() {
    let install = Install::new("failed-repeats");
    install.is_damaged();
    let engine = install.start().unwrap();
    let times = || {
        alerts_are_written(&engine);
        let page = send(&engine, &call("alerts.inbox", json!({"before": null})));
        page["alerts"][0]["times"].as_u64().unwrap()
    };
    assert_eq!(times(), 1);
    let now = install.clock.ts_ns().0;
    let minute = 60_000_000_000;
    let mono = install.clock.mono_ns().0;
    install.clock.set(TsNs(now + minute), MonoNs(mono + minute));
    assert_eq!(times(), 2);
}

/// Only the password ends it, by a new start from the first step. While the data is damaged that
/// one fails too, and a data directory that is sound again is released with the command itself.
#[test]
fn t_fsm_309_the_resume_of_a_failed_start_begins_from_the_first_step() {
    let install = Install::new("t-fsm-309");
    install.is_damaged();
    let engine = install.start().unwrap();
    let wrong = resume(&engine, 4, "wrong");
    assert_eq!(wrong["reason_code"], "SIGN_IN_REFUSED", "{wrong}");
    let missing = send(&engine, &command(4, "safety.resume", json!({})));
    assert_eq!(missing["reason_code"], "REAUTH_REQUIRED", "{missing}");
    assert!(!engine.stop_is_over());
    assert_eq!(resume(&engine, 5, PASSWORD), json!({"command_id": id(5)}));
    assert!(engine.waits_for_stop() && engine.restart_asked());
    assert_eq!(engine.shutdown_for_restart(), Restart::Normal);
    let engine = install.start().unwrap();
    assert_eq!(safety(&engine)["state"], "HALTED");
    // The word was good for that start.
    engine.shutdown().unwrap();
    install.is_mended();
    let engine = install.start().unwrap();
    assert_eq!(safety(&engine)["state"], "HALTED");
    engine.shutdown().unwrap();

    install.is_damaged();
    let engine = install.start().unwrap();
    assert_eq!(resume(&engine, 6, PASSWORD), json!({"command_id": id(6)}));
    assert!(engine.waits_for_stop());
    engine.shutdown_for_restart();
    install.is_mended();
    let engine = install.start().unwrap();
    assert_ne!(safety(&engine)["state"], "HALTED");
    let journal = install.temp.journal();
    let resumes = journal.iter();
    let resumes = resumes.filter(|it| it.event == Event::ModeChanged(ModeChanged::Resume));
    let resumes: Vec<_> = resumes.collect();
    let [resume] = resumes[..] else {
        panic!("{resumes:?}");
    };
    assert_eq!(
        resume.idempotency_key,
        format!("{:064x}", 6).parse().unwrap()
    );
    let by = resume.causation_id.unwrap();
    assert_eq!(canonical_text(by.as_bytes()), id(6));
}

/// The latch of a start that failed outlives it, though the next one finds nothing wrong. That one
/// goes through all its steps, and it blames nobody for an end without a mark.
#[test]
fn t_fsm_230_the_latch_of_a_failed_start_holds_a_start_that_finishes() {
    let install = Install::new("t-fsm-230");
    install.is_damaged();
    install.start().unwrap().shutdown().unwrap();
    install.is_mended();
    let engine = install.start().unwrap();
    let halted = safety(&engine);
    assert_eq!(halted["state"], "HALTED");
    assert_eq!(halted["halt"]["cause"], "database_integrity");
    assert!(engine.modes.has_finished_its_start());
    let positions = send(&engine, &call("positions.list", json!({})));
    assert!(positions.get("reason_code").is_none(), "{positions}");
    assert_eq!(install.findings(), []);
    // With the password this one goes on at once.
    assert_eq!(resume(&engine, 7, PASSWORD), json!({"command_id": id(7)}));
    assert_ne!(safety(&engine)["state"], "HALTED");
}

/// Each step that reads or writes the data fails in a start of its own. The halt holds the next one
/// too. The step of the accounts is in the tests of the trading core.
#[test]
fn a_fault_in_each_step_of_the_start_halts_and_the_next_start_is_halted_too() {
    let (integrity, journal) = ("database_integrity", "journal_append_failures");
    for (step, sql, cause) in [
        ("versions", "DROP TABLE definition_versions", integrity),
        ("first-record", NO_RECORD, journal),
        ("settings", "DROP TABLE config_effective", integrity),
        ("modes", "DROP TABLE mode_state", integrity),
        ("alerts", "DROP TABLE alert_inbox", integrity),
    ] {
        let install = Install::new(&format!("each-step-{step}"));
        // Its end has no mark, so the next start has a record to write.
        let engine = install.start().unwrap();
        change(&engine, 11, 16);
        engine.shutdown().unwrap();
        install.writes(sql);
        let engine = install.start();
        let engine = engine.unwrap_or_else(|error| panic!("{step}: {error}"));
        the_one(&alerts(&engine), "safety.halted.v1");
        let halted = safety(&engine);
        assert_eq!(halted["halt"]["cause"], cause, "{step}: {halted}");
        engine.shutdown().unwrap();
        let engine = install.start().unwrap();
        assert_eq!(safety(&engine)["state"], "HALTED", "{step}");
    }
}

/// Nothing says who could sign in, so no engine can stand in.
#[test]
fn without_an_owner_a_failed_start_leaves_no_engine() {
    let temp = Temp::new("failed-nobody");
    temp.start().shutdown().unwrap();
    let error = StartError::Integrity(IntegrityError::Checksum { seq: 1 });
    assert!(Failed::of(&error, &temp.0, None, &*clock()).is_none());
}

/// The journal cannot take the record of the finding. Once it can, only the owner ends the halt.
#[test]
fn t_fsm_093_a_record_of_the_first_step_that_is_not_committed_leaves_its_latch() {
    let install = Install::new("first-record");
    let engine = install.start().unwrap();
    change(&engine, 11, 16);
    engine.shutdown().unwrap();
    install.writes(NO_RECORD);
    install.start().unwrap().shutdown().unwrap();
    install.writes("DROP TRIGGER no");
    let engine = install.start().unwrap();
    let halted = safety(&engine);
    assert_eq!(halted["state"], "HALTED", "{halted}");
    let cause = &halted["halt"]["cause"];
    assert_eq!(cause, "journal_append_failures", "{halted}");
    assert_eq!(install.findings().len(), 1);
}

/// A start that failed has written records of its own, and they are no run: behind a planned stop
/// nothing was cut off, and behind a crash that is found once.
#[test]
fn what_a_failed_start_has_written_is_no_run() {
    for (test, is_planned) in [("wrote-planned", true), ("wrote-crash", false)] {
        let install = Install::new(test);
        let engine = install.start().unwrap();
        change(&engine, 11, 16);
        let last = install.temp.journal().pop().unwrap().ts_ns;
        match is_planned {
            true => install.stops(&engine),
            false => engine.shutdown().unwrap(),
        }
        // The first record of the start damages a row that a later step reads.
        install.writes(
            "CREATE TRIGGER damages AFTER INSERT ON journal \
             BEGIN UPDATE alert_inbox SET alert_id = 'x' || alert_id; END",
        );
        let before = install.temp.journal().len();
        for _ in 0..2 {
            let engine = install.start_as(NEXT_BUILD).unwrap();
            assert_eq!(safety(&engine)["state"], "HALTED");
            engine.shutdown().unwrap();
        }
        assert!(install.temp.journal().len() > before);
        install.writes("DROP TRIGGER damages");
        install.writes("UPDATE alert_inbox SET alert_id = ltrim(alert_id, 'x')");
        let engine = install.start_as(NEXT_BUILD).unwrap();
        let found: Vec<_> = install.findings().iter().map(|it| it.1).collect();
        let is_told = alerts(&engine).iter().any(|(key, _)| key == UNPLANNED_STOP);
        match is_planned {
            true => assert_eq!((found, is_told), (Vec::new(), false)),
            false => assert_eq!((found, is_told), (vec![last], true)),
        }
    }
}

/// A run that ended without its mark is told once, with its last sign of life. One with its mark is
/// not, and neither is a directory that never had an owner.
#[test]
fn t_fsm_091_a_start_behind_a_crash_says_so_and_one_behind_a_planned_stop_does_not() {
    let install = Install::new("t-fsm-091");
    let engine = install.start().unwrap();
    assert_eq!(install.findings(), []);
    change(&engine, 11, 16);
    let last = install.temp.journal().pop().unwrap().ts_ns;
    engine.shutdown().unwrap();
    let engine = install.start().unwrap();
    let at = install.clock.ts_ns();
    assert_eq!(install.findings(), [(at, last)]);
    let first_of_the_run = install.temp.journal();
    let first_of_the_run = first_of_the_run.iter().find(|it| it.ts_ns == at).unwrap();
    let found = ModeChanged::UnplannedStopFound { last_record: last };
    assert_eq!(first_of_the_run.event, Event::ModeChanged(found));
    let shown = crate::sessions::shown(&engine.registry, last);
    let told = alerts(&engine);
    let told = the_one(&told, UNPLANNED_STOP);
    assert!(
        told.contains(&format!("no record since {shown}. Nothing was open")),
        "{told}"
    );
    install.stops(&engine);
    let engine = install.start().unwrap();
    assert_eq!(install.findings().len(), 1);
    let again = alerts(&engine);
    assert!(
        again
            .iter()
            .filter(|(key, _)| key == UNPLANNED_STOP)
            .count()
            <= 1
    );
    drop(engine);

    let nobody = Temp::new("t-fsm-091-nobody");
    change(&nobody.start(), 1, 15);
    drop(nobody.start());
    let is_found = |it: &Record| {
        matches!(
            it.event,
            Event::ModeChanged(ModeChanged::UnplannedStopFound { .. })
        )
    };
    assert!(!nobody.journal().iter().any(is_found));
}

/// A run that was cut off before it could tell leaves its finding to the next one, which names the
/// earlier time.
#[test]
fn a_finding_that_was_not_told_is_told_by_the_next_start() {
    let install = Install::new("untold");
    let last_record = TsNs(NOW - 3_600_000_000_000);
    let found = Event::ModeChanged(ModeChanged::UnplannedStopFound { last_record });
    install.records(found);
    let engine = install.start().unwrap();
    assert_eq!(install.findings().len(), 2);
    let shown = crate::sessions::shown(&engine.registry, last_record);
    let told = alerts(&engine);
    let told = the_one(&told, UNPLANNED_STOP);
    assert!(
        told.contains(&format!("no record since {shown}. ")),
        "{told}"
    );
}

/// The mark that was on its way when the owner kept Intellect running is not the last record.
#[test]
fn a_mark_that_the_run_outlives_hides_no_crash() {
    let install = Install::new("late-mark");
    let engine = install.start().unwrap();
    engine.modes.begin_stop(false);
    let command_id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0031_u128.to_be_bytes();
    let command_id = CommandId::from_bytes(command_id).unwrap();
    let mark = (command_id, IdempotencyKey::of(b"mark"));
    engine.modes.mark(mark, Vec::new(), Vec::new());
    engine.modes.keep_running(true);
    engine.shutdown().unwrap();
    let engine = install.start().unwrap();
    assert_eq!(install.findings().len(), 1);
    the_one(&alerts(&engine), UNPLANNED_STOP);
}

const LOG_SET_ASIDE: &str = "engine.journal.log_set_aside.v1";

impl Install {
    /// A run that changes a setting and ends as a process that is killed: its newest records are in
    /// the log alone. Returns the log.
    fn is_killed(&self, n: u32, keep: i64) -> Vec<u8> {
        let kept = keep_log(&self.temp.0).unwrap();
        let engine = self.start().unwrap();
        change(&engine, n, keep);
        engine.shutdown().unwrap();
        kept.close().unwrap();
        let log = fs::read(self.log()).unwrap();
        assert!(log.len() > 32);
        log
    }

    fn log(&self) -> PathBuf {
        let mut log = self.temp.0.intellect_db().into_os_string();
        log.push("-wal");
        log.into()
    }

    /// The names of the files that were put aside.
    fn aside(&self) -> Vec<String> {
        let names = fs::read_dir(self.temp.0.path()).unwrap();
        let names = names.map(|it| it.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<_> = names
            .filter(|it| it.starts_with("intellect-log_set-aside_"))
            .collect();
        names.sort();
        names
    }

    /// What the records of the logs that were put aside name.
    fn set_aside(&self) -> Vec<Option<String>> {
        let records = self.temp.journal().into_iter();
        let named = records.filter_map(|it| match it.event {
            Event::ModeChanged(ModeChanged::LogSetAside { file }) => Some(file),
            _ => None,
        });
        named.collect()
    }
}

/// One byte of the middle frame of this round of the log is wrong.
fn in_the_middle(log: &mut [u8]) {
    let page = usize::try_from(u32::from_be_bytes(log[8..12].try_into().unwrap())).unwrap();
    let frames = log[32..].chunks(page + 24);
    let of_this_round = frames.take_while(|it| it.len() > 16 && it[8..16] == log[16..24]);
    let middle = of_this_round.count() / 2;
    log[32 + middle * (page + 24) + 24 + 100] ^= 1;
}

fn is_halted_by_the_data(engine: &Engine) {
    let halted = safety(engine);
    assert_eq!(halted["state"], "HALTED", "{halted}");
    assert_eq!(halted["halt"]["cause"], "database_integrity", "{halted}");
}

/// Scenario 116: the log lies beside the database byte for byte, the start goes on and is halted.
/// A stop and an exit run, no entry goes before the Resume, also after a second restart, and the
/// Resume is accepted. A whole log gives neither a file nor a record.
#[test]
fn scenario_116_a_damaged_log_is_put_aside_and_no_entry_goes_before_the_resume() {
    let install = Install::new("scenario-116");
    install.is_killed(0x42, 16);
    let engine = install.start().unwrap();
    assert_ne!(safety(&engine)["state"], "HALTED");
    assert!(alerts(&engine).iter().all(|(key, _)| key != LOG_SET_ASIDE));
    engine.shutdown().unwrap();
    assert_eq!((install.aside(), install.set_aside()), (vec![], vec![]));

    let mut log = install.is_killed(0x44, 17);
    in_the_middle(&mut log);
    fs::write(install.log(), &log).unwrap();
    let engine = install.start().unwrap();
    let aside = install.aside();
    let [name] = &aside[..] else {
        panic!("{aside:?}");
    };
    assert!(fs::read(install.temp.0.path().join(name)).unwrap() == log);
    assert_eq!(install.set_aside(), [Some(name.clone())]);
    is_halted_by_the_data(&engine);
    assert!(engine.modes.has_finished_its_start());
    let entries = [
        Action::AutomatedEntry,
        Action::ManualEntry,
        Action::AddToEntry,
    ];
    for action in entries {
        let refused = engine.modes.permits(action).unwrap_err();
        assert_eq!(refused.code.to_string(), HALTED, "{action:?}");
    }
    for action in [
        Action::RiskReducingExit,
        Action::ProtectiveExit,
        Action::Flatten,
    ] {
        assert_eq!(engine.modes.permits(action), Ok(()), "{action:?}");
    }
    let alerts = alerts(&engine);
    let told = the_one(&alerts, LOG_SET_ASIDE);
    for part in [
        "could not be read whole",
        "a kill switch, a halt or a lowered limit",
        "until you press Resume",
        "engage the kill switch first",
        &format!("as {name}. Keep that file"),
    ] {
        assert!(told.contains(part), "{told}");
    }
    the_one(&alerts, "safety.halted.v1");
    engine.shutdown().unwrap();

    // The writer emptied the log, so nothing of the old damage is left.
    let engine = install.start().unwrap();
    is_halted_by_the_data(&engine);
    assert_eq!(install.aside(), [name.as_str()]);
    assert_eq!(install.set_aside(), [Some(name.clone())]);
    assert_eq!(
        resume(&engine, 0x50, PASSWORD),
        json!({"command_id": id(0x50)})
    );
    assert_ne!(safety(&engine)["state"], "HALTED");
    // No venue is linked, so the platform is not READY, and the halt is no reason any more.
    for action in entries {
        let refused = engine.modes.permits(action).err();
        assert_ne!(
            refused.map(|it| it.code.to_string()).as_deref(),
            Some(HALTED)
        );
    }
    engine.shutdown().unwrap();
    let engine = install.start().unwrap();
    assert_ne!(safety(&engine)["state"], "HALTED");
    assert_eq!(install.set_aside().len(), 1);
}

/// Scenario 116: the process was killed after the copy and before the record. The next start says
/// it once, and makes no second file.
#[test]
fn scenario_116_a_start_killed_after_the_copy_leaves_the_record_to_the_next() {
    let install = Install::new("scenario-116-killed");
    let mut log = install.is_killed(0x42, 16);
    log[20] ^= 1;
    fs::write(install.log(), &log).unwrap();
    let lock = InstanceLock::take(&install.temp.0).unwrap();
    let found = set_aside(&install.temp.0, &lock).unwrap();
    drop(lock);
    let [name] = &found.files[..] else {
        panic!("{:?}", found.files);
    };
    let engine = install.start().unwrap();
    is_halted_by_the_data(&engine);
    assert_eq!(install.aside(), [name.as_str()]);
    assert_eq!(install.set_aside(), [Some(name.clone())]);
    let told = alerts(&engine);
    assert!(the_one(&told, LOG_SET_ASIDE).contains(name.as_str()));
}

/// Scenario 116: the copy cannot be written. The start goes on in the same way, with its record,
/// no part of a file stays, and the alert says that the rest of the log is lost.
#[test]
fn scenario_116_a_log_that_cannot_be_put_aside_is_said_and_the_start_goes_on() {
    let install = Install::new("scenario-116-full");
    let mut log = install.is_killed(0x42, 16);
    log[20] ^= 1;
    fs::write(install.log(), &log).unwrap();
    let time = UNIX_EPOCH + Duration::new(1_798_296_843, 123_456_700);
    let file = File::options().write(true).open(install.log()).unwrap();
    file.set_modified(time).unwrap();
    drop(file);
    let name = "intellect-log_set-aside_2026-12-26T14-54-03.123456700Z.partial";
    let part = install.temp.0.path().join(name);
    fs::create_dir(&part).unwrap();
    let engine = install.start().unwrap();
    is_halted_by_the_data(&engine);
    assert!(engine.modes.has_finished_its_start());
    assert_eq!(install.set_aside(), [None]);
    assert_eq!(install.aside(), [name]);
    let told = alerts(&engine);
    let told = the_one(&told, LOG_SET_ASIDE);
    assert!(told.contains("could not be put aside, so what it held behind the damage is lost"));
    engine.shutdown().unwrap();
    fs::remove_dir(&part).unwrap();
    // The log is whole again, and nothing more is said.
    let engine = install.start().unwrap();
    is_halted_by_the_data(&engine);
    assert_eq!((install.aside(), install.set_aside()), (vec![], vec![None]));
}

/// Scenario 116 (ADR-0057): a log that cannot be read at all is a failed start. Here the data
/// directory cannot be listed, so nobody knows whether a copy was put aside before.
#[test]
#[cfg(unix)]
fn scenario_116_a_log_that_cannot_be_read_is_a_failed_start() {
    use std::os::unix::fs::PermissionsExt;
    let install = Install::new("scenario-116-unread");
    let folder = install.temp.0.path();
    let before = install.content();
    fs::set_permissions(folder, fs::Permissions::from_mode(0o300)).unwrap();
    let engine = install.start();
    fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).unwrap();
    let engine = engine.unwrap();
    is_halted_by_the_data(&engine);
    let told = alerts(&engine);
    let told = the_one(&told, "safety.halted.v1");
    assert!(
        told.contains("the log of the database cannot be read"),
        "{told}"
    );
    assert!(told.contains("It knows no position"), "{told}");
    engine.shutdown().unwrap();
    assert_eq!(install.content(), before);
    assert_eq!(install.set_aside(), []);
}

/// SQLite cannot read the database without its log either, so not even the owner is known, and no
/// engine starts (04 §6, 25 §7). Every file stays as it was.
#[test]
fn a_log_that_nobody_can_read_starts_no_engine_and_is_named() {
    let install = Install::new("unread-log");
    fs::create_dir(install.log()).unwrap();
    let before = install.content();
    let refused = install.start().err().unwrap();
    assert!(matches!(
        refused,
        StartError::Integrity(IntegrityError::Log(_))
    ));
    let said = refused.to_string();
    assert!(
        said.starts_with("the log of the database cannot be read"),
        "{said}"
    );
    assert_eq!(install.content(), before);
    assert!(install.log().is_dir());
}

//! The log of a whole process. Each test runs its body in a child process, because a process has
//! one log. They are here and not beside the code because a child that starts holds the open files
//! of its parent for a moment, also the lock of an engine: in this program no parent has one.

#![forbid(unsafe_code)]

// A module, because clippy knows the helpers of a test only inside one.
#[cfg(test)]
mod tests {
    use api::envelope::CommandEnvelope;
    use intellect_core::event::{ConfigCause, ConfigVersionApplied, Event, Record, Stream};
    use intellect_core::id::{EventId, IdSource, IdempotencyKey, SeededIds};
    use intellect_core::time::{Clock, MonoNs, TsNs, VirtualClock};
    use runtime::config_authority::ConfigAuthority;
    use runtime::engine::{Engine, EngineError, ShutdownError, StartError};
    use runtime::log::{self, LogError};
    use serde_json::{Value, json};
    use std::io::{Seek, SeekFrom, Write};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};
    use std::sync::Arc;
    use std::{env, fs, io};
    use storage::journal::{CHECKPOINT_THRESHOLD, JournalWriter};
    use storage::paths::DataDir;

    /// Tells a test that it is the child, and which folder it works in.
    const CHILD: &str = "INTELLECT_LOG_TEST";
    /// 2026-01-01.
    const NOW: i64 = 1_767_225_600_000_000_000;

    /// A fresh folder under the system's temporary folder, removed at the end of the test.
    struct Temp(PathBuf);

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-log-{}-{test}", std::process::id());
            let folder = env::temp_dir().join(name);
            fs::create_dir(&folder).unwrap();
            Self(folder)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn child_folder() -> Option<PathBuf> {
        env::var_os(CHILD).map(PathBuf::from)
    }

    /// Runs one test of this file alone in a process of its own.
    fn run_alone(test: &str) -> Output {
        let temp = Temp::new(test);
        let mut child = Command::new(env::current_exe().unwrap());
        child
            .args([&format!("tests::{test}"), "--exact", "--nocapture"])
            .env(CHILD, &temp.0);
        let output = child.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let shown = String::from_utf8_lossy(&output.stdout);
        assert!(shown.contains("1 passed"), "{shown}");
        output
    }

    fn data(folder: &Path, name: &str) -> DataDir {
        DataDir::open(Some(&folder.join(name))).unwrap()
    }

    fn clock() -> Arc<VirtualClock> {
        Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)))
    }

    fn try_start(dir: &DataDir, clock: Arc<dyn Clock>) -> Result<Engine, StartError> {
        Engine::start(dir, clock, Box::new(SeededIds::new(7)))
    }

    fn engine(dir: &DataDir, clock: Arc<dyn Clock>) -> Engine {
        try_start(dir, clock).unwrap()
    }

    /// Command `n` has an id and a key of its own.
    fn command(n: u32, body: Value) -> Value {
        let id = format!("019b76da-a87b-7f5a-875c-{n:012x}");
        json!({"command_id": id, "idempotency_key": format!("{n:064x}"), "body": body})
    }

    fn try_send(engine: &Engine, op: &str, request: Value) -> Result<Value, EngineError> {
        let answer = engine.dispatch(&json!({"op": op, "request": request}).to_string());
        answer.map(|answer| serde_json::from_str(&answer).unwrap())
    }

    /// Saves the value with command `n` and applies it with command `n + 1`.
    fn change(engine: &Engine, n: u32, keep: u32) -> Result<Value, EngineError> {
        let draft = command(n, json!({"values": {"backups.keep": keep}}));
        let saved = try_send(engine, "config.save_draft", draft)?;
        let apply = command(n + 1, json!({"draft_hash": saved["draft_hash"]}));
        try_send(engine, "config.apply", apply)
    }

    /// It has no time once the engine has started, so a request that needs one ends the core.
    struct NoTime;

    impl Clock for NoTime {
        fn ts_ns(&self) -> TsNs {
            panic!("no time")
        }

        fn mono_ns(&self) -> MonoNs {
            panic!("no time")
        }
    }

    /// Version 2, with the id that the next record of an engine draws at `NOW + 1`.
    fn with_the_next_id() -> Record {
        let mut ids = SeededIds::new(7);
        ids.continue_at(2);
        Record {
            event_id: EventId::draw(&mut ids, TsNs(NOW + 1)).unwrap(),
            stream: Stream::Config,
            ts_ns: TsNs(NOW),
            mono_ns: MonoNs(5),
            causation_id: None,
            correlation_id: None,
            idempotency_key: IdempotencyKey::from_bytes([250; 32]),
            event: Event::ConfigVersionApplied(ConfigVersionApplied {
                number: 2,
                body: r#"{"backups.keep":20}"#.to_owned(),
                cause: ConfigCause::OwnerEdit,
                changes: Vec::new(),
            }),
        }
    }

    #[test]
    fn the_file_has_the_start_the_applied_versions_and_the_end_of_every_engine() {
        let Some(folder) = child_folder() else {
            let output = run_alone(
                "the_file_has_the_start_the_applied_versions_and_the_end_of_every_engine",
            );
            // Standard output belongs to the answers of the headless binary.
            let shown = String::from_utf8(output.stdout).unwrap();
            assert!(!shown.contains("the engine"), "{shown}");
            return;
        };
        let (dir, other) = (data(&folder, "data"), data(&folder, "other"));
        let file = folder.join("data").join("logs").join("intellect.log");
        // A new start of the app goes on in the same file.
        fs::create_dir(dir.logs()).unwrap();
        fs::write(&file, "before\n").unwrap();
        let clock = clock();
        let mut expected = "before\n".to_owned();
        let mut logged = |lines: &str| {
            expected.push_str(lines);
            assert_eq!(fs::read_to_string(&file).unwrap(), expected);
        };

        log::start(&dir, Arc::clone(&clock) as _).unwrap();
        let first = engine(&dir, Arc::clone(&clock) as _);
        let build = try_send(&first, "system.version", json!({})).unwrap();
        let started = format!(
            "  INFO runtime::engine: the engine started: SystemVersion {{ build_version: {}, \
             build_commit: {}, contract_version: {} }}\n",
            build["build_version"], build["build_commit"], build["contract_version"]
        );
        logged(&format!("2026-01-01T00:00:00.000000000Z{started}"));
        let time = "2026-01-01T00:00:00.000000001Z";
        clock.set(TsNs(NOW + 1), MonoNs(6));
        change(&first, 1, 15).unwrap();
        logged(&format!(
            "{time}  INFO runtime::config_authority: configuration version 2 is applied\n"
        ));
        // A rejected draft makes no version.
        change(&first, 3, 2).unwrap();
        logged("");
        // Its caller logs a start that failed.
        let error = try_start(&dir, Arc::clone(&clock) as _).err().unwrap();
        assert!(matches!(error, StartError::AlreadyRunning), "{error:?}");
        logged("");

        let error = log::start(&other, Arc::clone(&clock) as _).unwrap_err();
        assert!(matches!(error, LogError::AlreadyStarted), "{error:?}");
        let second = engine(&other, Arc::clone(&clock) as _);
        logged(&format!("{time}{started}"));
        second.shutdown().unwrap();
        let ended = format!("{time}  INFO runtime::engine: the engine ended\n");
        logged(&ended);
        first.shutdown().unwrap();
        logged(&ended);
        // The handle ends once.
        drop(first);
        logged("");

        let journal = JournalWriter::start(&other, CHECKPOINT_THRESHOLD).unwrap();
        journal.append(with_the_next_id()).unwrap();
        journal.shutdown().unwrap();
        drop(journal);
        let failing = engine(&other, Arc::clone(&clock) as _);
        logged(&format!("{time}{started}"));
        change(&failing, 1, 15).unwrap();
        let cause = "the journal commit failed: UNIQUE constraint failed: journal.event_id";
        logged(&format!(
            "{time} ERROR runtime::config_authority: the command is not confirmed, and no more \
             changes are taken until a restart: {cause}\n"
        ));
        change(&failing, 3, 16).unwrap();
        logged("");
        let error = failing.shutdown().unwrap_err();
        assert!(matches!(error, ShutdownError::Journal(_)), "{error:?}");
        logged(&format!(
            "{time} ERROR storage::journal: the journal writer had failed: {cause}\n\
             {time} ERROR runtime::engine: the engine ended early: {cause}\n"
        ));

        let broken = engine(&other, Arc::new(NoTime));
        logged(&format!("{time}{started}"));
        change(&broken, 1, 15).unwrap_err();
        let error = broken.shutdown().unwrap_err();
        assert!(matches!(error, ShutdownError::Panicked), "{error:?}");
        logged(&format!(
            "{time} ERROR runtime::engine: the engine ended early: the engine core panicked\n"
        ));
    }

    #[test]
    fn one_event_is_one_line_whatever_its_text_holds() {
        let Some(folder) = child_folder() else {
            run_alone("one_event_is_one_line_whatever_its_text_holds");
            return;
        };
        let dir = data(&folder, "data");
        log::start(&dir, clock()).unwrap();
        // The library escapes some of these in the message, and none in another field.
        let text = "é\\\r\n2026  INFO x: y\0\t\u{b}\u{1b}[2K\u{7f}\u{85}\u{2028}\u{2029}\n";
        let error = io::Error::other(text);
        tracing::debug!("not kept");
        tracing::warn!(cause = %error, "a\n{error}");
        tracing::info!("b");
        let message = r"é\\r\n2026  INFO x: y\u{0}\t\u{b}\x1b[2K\x7f\u{85}\u{2028}\u{2029}\n";
        let field = r"é\\r\n2026  INFO x: y\u{0}\t\u{b}\u{1b}[2K\u{7f}\u{85}\u{2028}\u{2029}\n";
        let time = "2026-01-01T00:00:00.000000000Z";
        let expected = format!(
            "{time}  WARN log::tests: a\\n{message} cause={field}\n\
             {time}  INFO log::tests: b\n"
        );
        let found = fs::read_to_string(dir.logs().join("intellect.log")).unwrap();
        assert_eq!(found, expected);
    }

    #[test]
    fn a_halt_is_logged_once_and_a_later_fault_is_not() {
        let Some(folder) = child_folder() else {
            run_alone("a_halt_is_logged_once_and_a_later_fault_is_not");
            return;
        };
        let dir = data(&folder, "data");
        log::start(&dir, clock()).unwrap();
        let start = |clock: &Arc<VirtualClock>| {
            let journal = JournalWriter::start(&dir, CHECKPOINT_THRESHOLD).unwrap();
            let ids = Box::new(SeededIds::new(7));
            ConfigAuthority::start(&dir, Arc::new(journal), Arc::clone(clock) as _, ids).unwrap()
        };
        let change = |authority: &mut ConfigAuthority, n: u32, keep: u32| {
            let draft = command(n, json!({"values": {"backups.keep": keep}}));
            let saved = authority.save_draft(CommandEnvelope::read(draft).unwrap());
            let hash = match &*saved {
                runtime::config_authority::Answer::DraftSaved(saved) => saved.draft_hash.clone(),
                _ => String::new(),
            };
            let apply = command(n + 1, json!({"draft_hash": hash}));
            authority.apply(CommandEnvelope::read(apply).unwrap());
        };
        let clock = clock();
        let mut authority = start(&clock);
        change(&mut authority, 1, 15);
        // The start reads the newest record itself, so that one stays sound.
        change(&mut authority, 7, 17);
        drop(authority);
        // The writer, closing as the last connection, moves the write-ahead log into the file.
        drop(JournalWriter::start(&dir, CHECKPOINT_THRESHOLD).unwrap());
        // The id of command 2 is only in its journal row, which cannot be read after this.
        let mut content = fs::read(dir.intellect_db()).unwrap();
        let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0002_u128.to_be_bytes();
        let at = content.windows(16).position(|bytes| bytes == id).unwrap();
        content[at + 15] ^= 1;
        fs::write(dir.intellect_db(), content).unwrap();

        let errors = || {
            let lines = fs::read_to_string(dir.logs().join("intellect.log")).unwrap();
            let errors = lines.lines().filter(|line| line.contains(" ERROR "));
            errors.map(str::to_owned).collect::<Vec<_>>()
        };
        let halted = |cause: &str| {
            format!(
                "2026-01-01T00:00:00.000000000Z ERROR runtime::config_authority: the command is \
                 not confirmed, and no more changes are taken until a restart: {cause}"
            )
        };
        let no_id = halted("an identifier cannot hold a time before 1970");
        let not_read = halted("the checksum of journal row 2 is wrong");
        let mut authority = start(&clock);
        clock.set(TsNs(-1), MonoNs(6));
        change(&mut authority, 3, 16);
        // The first finds its record unreadable, and the second is refused.
        change(&mut authority, 1, 15);
        assert_eq!(errors(), [no_id.as_str()]);
        drop(authority);

        clock.set(TsNs(NOW), MonoNs(7));
        let mut authority = start(&clock);
        change(&mut authority, 1, 15);
        change(&mut authority, 5, 16);
        assert_eq!(errors(), [no_id, not_read]);
    }

    #[test]
    fn a_section_that_cannot_be_read_is_logged() {
        let Some(folder) = child_folder() else {
            run_alone("a_section_that_cannot_be_read_is_logged");
            return;
        };
        let dir = data(&folder, "data");
        engine(&dir, clock()).shutdown().unwrap();
        log::start(&dir, clock()).unwrap();
        let engine = engine(&dir, clock());
        // The first digit of the value. The hash before the body is only in the table, and the
        // connection of the queries has not read it yet.
        let content = fs::read(dir.intellect_db()).unwrap();
        let row =
            br#"e54282c7a313e017ee84b6fe4bc702f0fac6fc8775a8ea26a37bf06d9718924c{"backups.keep":1"#;
        let mut windows = content.windows(row.len());
        let at = windows.position(|bytes| bytes == row).unwrap() + row.len() - 1;
        let mut file = fs::File::options()
            .write(true)
            .open(dir.intellect_db())
            .unwrap();
        file.seek(SeekFrom::Start(at.try_into().unwrap())).unwrap();
        file.write_all(b"9").unwrap();

        let request = json!({"section": "Updates & Backups"});
        let error = try_send(&engine, "config.section", request).unwrap_err();
        let cause = "the configuration cannot be read: the stored value of `backups.keep`: 94 is \
                     outside the bounds 3 to 90";
        assert_eq!(error.to_string(), cause);
        let log = fs::read_to_string(dir.logs().join("intellect.log")).unwrap();
        let line = format!("2026-01-01T00:00:00.000000000Z ERROR runtime::engine: {cause}");
        assert_eq!(log.lines().skip(1).collect::<Vec<_>>(), [line]);
        // A request that is refused is no fault.
        let unknown = json!({"section": "None"});
        try_send(&engine, "config.section", unknown).unwrap();
        assert_eq!(
            fs::read_to_string(dir.logs().join("intellect.log")).unwrap(),
            log
        );
    }

    /// Makes every later write to this file fail once the log has it open. On Windows a lock of
    /// another handle does that. Elsewhere the file is a pipe, and its one reader goes away.
    struct Unwritable {
        path: PathBuf,
        reader: Option<fs::File>,
    }

    impl Unwritable {
        fn before_the_log(path: PathBuf) -> Self {
            let mut reader = None;
            if !cfg!(windows) {
                let made = Command::new("mkfifo").arg(&path).status().unwrap();
                assert!(made.success());
                // With both sides open, neither this open nor that of the log waits.
                reader = Some(both_sides(&path));
            }
            Self { path, reader }
        }

        /// The lock, which has to live as long as nothing may be written.
        fn close(self) -> Option<fs::File> {
            drop(self.reader);
            cfg!(windows).then(|| {
                let file = both_sides(&self.path);
                file.lock().unwrap();
                file
            })
        }
    }

    fn both_sides(path: &Path) -> fs::File {
        let mut options = fs::File::options();
        options.read(true).write(true).open(path).unwrap()
    }

    #[test]
    fn a_line_that_cannot_be_written_changes_nothing_and_says_nothing() {
        let Some(folder) = child_folder() else {
            let output =
                run_alone("a_line_that_cannot_be_written_changes_nothing_and_says_nothing");
            // A message about the log would itself need a standard error that still takes one.
            assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
            return;
        };
        let dir = data(&folder, "data");
        fs::create_dir(dir.logs()).unwrap();
        let file = Unwritable::before_the_log(dir.logs().join("intellect.log"));
        log::start(&dir, clock()).unwrap();
        let lock = file.close();
        let engine = engine(&dir, clock());
        change(&engine, 1, 15).unwrap();
        let request = json!({"section": "Updates & Backups"});
        let section = try_send(&engine, "config.section", request).unwrap();
        assert_eq!(section["version"], 2);
        engine.shutdown().unwrap();
        if let Some(lock) = lock {
            drop(lock);
            assert_eq!(fs::read(dir.logs().join("intellect.log")).unwrap(), b"");
        }
    }
}

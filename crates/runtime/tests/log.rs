//! The log of a whole process. Each test runs its body in a child process, because a process has
//! one log. They are here and not beside the code because a child that starts holds the open files
//! of its parent for a moment, also the lock of an engine: in this program no parent has one.

#![forbid(unsafe_code)]

#[cfg(test)]
#[path = "../src/memory_store.rs"]
mod memory_store;

// A module, because clippy knows the helpers of a test only inside one.
#[cfg(test)]
mod tests {
    use crate::memory_store::MemoryStore;
    use api::envelope::CommandEnvelope;
    use api::ops::session::Secret;
    use intellect_core::event::{
        ConfigCause, ConfigVersionApplied, Event, ModeChanged, Record, Stream, UpdateStateChanged,
    };
    use intellect_core::id::{EventId, IdSource, IdempotencyKey, PayloadHash, SeededIds};
    use intellect_core::time::{Clock, MonoNs, TsNs, VirtualClock};
    use runtime::config_authority::ConfigAuthority;
    use runtime::definitions::Back;
    use runtime::engine::{Engine, EngineError, InstanceLock, ShutdownError, StartError, Starting};
    use runtime::log::{self, LogError};
    use runtime::owner::store::{SecretStore, StoreError, owner_item};
    use runtime::player::Restart;
    use serde_json::{Value, json};
    use std::io::{Seek, SeekFrom, Write};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, LazyLock, Mutex};
    use std::time::Duration;
    use std::{env, fs, io, thread};
    use storage::journal::{CHECKPOINT_THRESHOLD, JournalWriter};
    use storage::paths::DataDir;
    use storage::read::Reader;

    /// Tells a test that it is the child, and which folder it works in.
    const CHILD: &str = "INTELLECT_LOG_TEST";
    /// Where the child has its temporary files, in its folder.
    const FILES: &str = "temporary";
    const PASSWORD: &str = "correct horse battery";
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
        // SQLite opens no path of more than 260 characters on Windows, and a run has a long folder.
        let short: String = test.chars().take(20).collect();
        let temp = Temp::new(&short);
        let mut child = Command::new(env::current_exe().unwrap());
        child
            .args([&format!("tests::{test}"), "--exact", "--nocapture"])
            .env(CHILD, &temp.0);
        // Its own folder for temporary files, by the name that each system has for it.
        let files = temp.0.join(FILES);
        fs::create_dir(&files).unwrap();
        child.env("TMPDIR", &files).env("TMP", &files);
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

    /// Every engine of a process uses the same one.
    static STORE: LazyLock<Arc<MemoryStore>> = LazyLock::new(Arc::default);

    fn try_start(dir: &DataDir, clock: Arc<dyn Clock>) -> Result<Engine, StartError> {
        Engine::start(dir, clock, Box::new(SeededIds::new(7)), STORE.clone())
    }

    /// With an open session: the first engine of a data directory creates the owner.
    fn engine(dir: &DataDir, clock: Arc<dyn Clock>) -> Engine {
        let engine = try_start(dir, clock).unwrap();
        let new = json!({"password": PASSWORD, "password_again": PASSWORD});
        let created = try_send(&engine, "owner.create", command(0, new)).unwrap();
        if created["recovery_code"].is_null() {
            let login = command(1_000, json!({"password": PASSWORD}));
            let opened = try_send(&engine, "session.login", login).unwrap();
            assert!(opened["recovery_code"].is_string(), "{opened}");
        }
        engine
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

    /// It has no time any more once it is broken, so a request that needs one ends the core. The
    /// thread of the trades still has it: it reads the time on its own tick and logs each panic,
    /// so how many lines it would add depends on the speed of the machine.
    struct Breaks(AtomicBool);

    impl Breaks {
        fn time(&self) -> i64 {
            let is_of_the_trades = thread::current().name() == Some("trades");
            assert!(
                is_of_the_trades || !self.0.load(Ordering::SeqCst),
                "no time"
            );
            NOW
        }
    }

    impl Clock for Breaks {
        fn ts_ns(&self) -> TsNs {
            TsNs(self.time())
        }

        fn mono_ns(&self) -> MonoNs {
            MonoNs(self.time())
        }
    }

    const OF_THE_MARKET: &str = " runtime::market_loop";

    /// What the thread says that reads the owner's item at the start.
    const OF_THE_STORE: &str = " INFO runtime::owner: the owner's sign-in was read";

    /// These two threads log what they do in their own time.
    fn without_the_market(log: &str) -> String {
        let lines = log.split_inclusive('\n');
        let is_other = |line: &&str| !line.contains(OF_THE_MARKET) && !line.contains(OF_THE_STORE);
        lines.filter(is_other).collect()
    }

    /// The smoke test of the installed app waits for this line.
    #[test]
    fn t_sec_001_the_start_says_that_it_has_read_the_owners_item() {
        let Some(folder) = child_folder() else {
            run_alone("t_sec_001_the_start_says_that_it_has_read_the_owners_item");
            return;
        };
        let dir = data(&folder, "data");
        engine(&dir, clock()).shutdown().unwrap();
        log::start(&dir, clock()).unwrap();
        let _engine = engine(&dir, clock());
        let line = format!("{OF_THE_STORE} from the secret store\n");
        for _ in 0..5_000 {
            let log = fs::read_to_string(dir.logs().join("intellect.log")).unwrap();
            if log.contains(&line) {
                return;
            }
            thread::sleep(Duration::from_millis(1));
        }
        panic!("the line is not there");
    }

    /// Version 2, with the id that the next record of an engine draws at `NOW + 1`. Version 1 has
    /// drawn one id, the owner two, this record one and the mark behind it one.
    fn with_the_next_id() -> Record {
        let mut ids = SeededIds::new(7);
        ids.continue_at(5);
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
                // Every setting of the build, so that the next start writes no version.
                body: concat!(
                    r#"{"backups.keep":20,"expiry.liquidation_offset_min":15,"#,
                    r#""journal.hang_limit_ms":1000,"ladder.reprices":3,"#,
                    r#""ladder.rung_interval_ms":1000,"#,
                    r#""ladder.ticks_below_bid":2,"manual.preflight_token_ttl_s":10,"#,
                    r#""market.feed_down_s":60,"#,
                    r#""market.feed_stale_s":15,"market.option_bar_sessions":10,"#,
                    r#""md.exec_quote_max_age_ms":2000,"#,
                    r#""md.history.entry_gate_coverage_pct":"100.00","owner.session_hours":12,"#,
                    r#""risk.capital_cap":null,"risk.fat_finger_pct":"0.20","#,
                    r#""risk.intent_ttl_ms":2000,"risk.max_daily_loss_account":"0.00","#,
                    r#""risk.max_daily_loss_owner":"1000.00","risk.max_open_positions":5,"#,
                    r#""risk.max_orders_per_second":5,"risk.max_position_cost_pct":"20.00","#,
                    r#""risk.max_qty_per_contract":50,"risk.per_trade_risk_pct":"1.00","#,
                    r#""risk.size_on_full_premium":true,"#,
                    r#""shield.day.extension_loss_enabled":false,"shield.day.extension_loss_pct":"0.08","#,
                    r#""shield.day.hard_stop_pct":"0.60","shield.day.max_hold_action":"market_sell","#,
                    r#""shield.day.max_hold_custom_pct":"0.00","shield.day.max_hold_minutes":60,"#,
                    r#""shield.day.soft_stop_enabled":true,"shield.day.soft_stop_modify_pct":"0.25","#,
                    r#""shield.day.soft_stop_pct":"0.30","shield.day.stale_sell_enabled":true,"#,
                    r#""shield.day.stale_sell_gap_pct":"0.20","#,
                    r#""shield.day.time_stop_extension_minutes":5,"shield.day.time_stop_minutes":15,"#,
                    r#""shield.day.time_stop_negative_trail_pct":"0.02","#,
                    r#""shield.day.time_stop_trail_pct":"0.05","shield.fresh_bid_max_age_s":15,"#,
                    r#""shield.rapid.extension_loss_enabled":false,"#,
                    r#""shield.rapid.extension_loss_pct":"0.06","shield.rapid.hard_stop_pct":"0.20","#,
                    r#""shield.rapid.max_hold_action":"market_sell","#,
                    r#""shield.rapid.max_hold_custom_pct":"0.00","shield.rapid.max_hold_minutes":10,"#,
                    r#""shield.rapid.soft_stop_enabled":false,"#,
                    r#""shield.rapid.soft_stop_modify_pct":"0.20","shield.rapid.soft_stop_pct":"0.25","#,
                    r#""shield.rapid.stale_sell_enabled":false,"#,
                    r#""shield.rapid.stale_sell_gap_pct":"0.20","#,
                    r#""shield.rapid.time_stop_extension_minutes":2,"#,
                    r#""shield.rapid.time_stop_minutes":6,"#,
                    r#""shield.rapid.time_stop_negative_trail_pct":"0.01","#,
                    r#""shield.rapid.time_stop_trail_pct":"0.03","#,
                    r#""sim.latency_ms":250,"sim.slippage_ticks":1,"#,
                    r#""studio.max_conditions_per_scanner":12,"studio.max_group_depth":3,"#,
                    r#""trade.cancel_entry_remainder_on_flat":true,"#,
                    r#""venue.ibkr.account_summary_max_age_s":200,"#,
                    r#""venue.tastytrade.account_summary_max_age_s":30}"#,
                )
                .to_owned(),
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
            let mut lines: Vec<_> = lines.split_inclusive('\n').collect();
            let found = without_the_market(&fs::read_to_string(&file).unwrap());
            // Who looks first at a journal that has failed halts the platform, so this line can
            // stand before that of the command.
            if lines.iter().any(|line| line.contains("the platform halts")) {
                let new = found.strip_prefix(expected.as_str()).unwrap();
                let place = |line: &&str| new.find(*line);
                lines.sort_by_key(place);
            }
            expected.extend(lines);
            assert_eq!(found, expected);
        };

        log::start(&dir, Arc::clone(&clock) as _).unwrap();
        let first = engine(&dir, Arc::clone(&clock) as _);
        let build = try_send(&first, "system.version", json!({})).unwrap();
        let started = format!(
            "  INFO runtime::engine::start: the engine started: SystemVersion {{ \
             build_version: {}, build_commit: {}, contract_version: {} }}\n",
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
        let (positions, orders) = (Vec::new(), Vec::new());
        let mark = Record {
            event_id: EventId::draw(&mut SeededIds::new(8), TsNs(NOW)).unwrap(),
            stream: Stream::System,
            idempotency_key: IdempotencyKey::from_bytes([251; 32]),
            event: Event::ModeChanged(ModeChanged::PlannedStop { positions, orders }),
            ..with_the_next_id()
        };
        journal.append(mark).unwrap();
        journal.shutdown().unwrap();
        drop(journal);
        let failing = engine(&other, Arc::clone(&clock) as _);
        logged(&format!("{time}{started}"));
        change(&failing, 1, 15).unwrap();
        let cause = "the journal commit failed: UNIQUE constraint failed: journal.event_id";
        let lost = |change: &str| {
            format!(
                "{time} ERROR runtime::mode_controller::state: a change has no record, and \
                 without one a restart loses it: {change}: {cause}\n"
            )
        };
        logged(&format!(
            "{time} ERROR runtime::config_authority: the command is not confirmed, and no more \
             changes are taken until a restart: {cause}\n\
             {time} ERROR runtime::mode_controller::latch: the platform halts: \
             journal_append_failures\n{}",
            lost("the platform is halted by journal_append_failures")
        ));
        change(&failing, 3, 16).unwrap();
        logged("");
        // What counts without a record is said once each, and a refused command is not.
        let send = |n, op: &str, body| try_send(&failing, op, command(n, body)).unwrap();
        for n in [5, 5] {
            let engaged = send(n, "mode.set_kill_switch", json!({"engaged": true}));
            assert!(engaged["command_id"].is_string(), "{engaged}");
        }
        logged(&lost("the kill switch is on"));
        let on = json!({"environment": "paper", "enabled": true});
        send(6, "mode.set_dry_run", on);
        logged(&lost("paper Dry Run is on"));
        let finished = send(7, "owner.finish_setup", json!({"show_again": true}));
        assert_eq!(finished["reason_code"], "HALTED_RESUME_REQUIRED");
        logged("");
        let error = failing.shutdown().unwrap_err();
        assert!(matches!(error, ShutdownError::Journal(_)), "{error:?}");
        logged(&format!(
            "{time} ERROR storage::journal: the journal writer had failed: {cause}\n\
             {time} ERROR runtime::engine: the engine ended early: {cause}\n"
        ));

        let clock = Arc::new(Breaks(AtomicBool::new(false)));
        let broken = engine(&other, Arc::clone(&clock) as _);
        let cut = "WARN runtime::boot: the run before this one was cut off";
        logged(&format!("{time}  {cut}\n{time}{started}"));
        clock.0.store(true, Ordering::SeqCst);
        change(&broken, 1, 15).unwrap_err();
        // A slow machine takes this long to end the engine: the threads that read the time on
        // their own tick of 100 ms read it in the meantime.
        thread::sleep(Duration::from_millis(300));
        let error = broken.shutdown().unwrap_err();
        assert!(matches!(error, ShutdownError::Panicked), "{error:?}");
        logged(&format!(
            "{time} ERROR runtime::engine: the engine ended early: a thread of the engine \
             panicked\n"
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
            let apply = CommandEnvelope::read(apply).unwrap();
            authority.apply(apply, &Back::default(), Ok(()), &mut Vec::new);
        };
        let clock = clock();
        let mut authority = start(&clock);
        change(&mut authority, 1, 15);
        // The start reads the newest record itself, so that one stays sound.
        change(&mut authority, 7, 17);
        drop(authority);
        // The writer, closing as the last connection, moves the write-ahead log into the file.
        drop(JournalWriter::start(&dir, CHECKPOINT_THRESHOLD).unwrap());
        // The id of command 2 is only in its journal row, which cannot be read after this. A page
        // that was split can keep an old copy of it.
        let mut content = fs::read(dir.intellect_db()).unwrap();
        let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0002_u128.to_be_bytes();
        let windows = content.windows(16).enumerate();
        let places: Vec<usize> = windows
            .filter(|(_, bytes)| *bytes == id)
            .map(|(at, _)| at)
            .collect();
        assert!(!places.is_empty());
        for at in places {
            content[at + 15] ^= 1;
        }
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
            br#"16515bbf165cd23ed999b12f323eb0a57a3be46ce7a31a76a2d15cd796a581e0{"backups.keep":1"#;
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
        let logged = || {
            let log = fs::read_to_string(dir.logs().join("intellect.log")).unwrap();
            let lines = without_the_market(&log);
            // The run before has no mark, and then the engine has started.
            lines.lines().skip(2).map(str::to_owned).collect::<Vec<_>>()
        };
        let line = format!("2026-01-01T00:00:00.000000000Z ERROR runtime::engine: {cause}");
        assert_eq!(logged(), [line.as_str()]);
        // A request that is refused is no fault.
        let unknown = json!({"section": "None"});
        try_send(&engine, "config.section", unknown).unwrap();
        assert_eq!(logged(), [line]);
    }

    /// T-FSM-088 and T-FSM-090, the part of the log: the alert of a change comes with M1-55. Each
    /// line of a run says that it is one, and no other line does.
    #[test]
    fn t_fsm_088_each_change_of_a_feed_is_logged_and_a_played_day_marks_its_lines() {
        let Some(folder) = child_folder() else {
            run_alone("t_fsm_088_each_change_of_a_feed_is_logged_and_a_played_day_marks_its_lines");
            return;
        };
        let (dir, clock) = (data(&folder, "data"), clock());
        log::start(&dir, Arc::clone(&clock) as _).unwrap();
        let mut seen = 0;
        // The lines since the last call, without their time.
        let mut logged = || {
            let log = fs::read_to_string(dir.logs().join("intellect.log")).unwrap();
            let lines = log.lines().skip(seen);
            let lines = lines.map(|line| line.split_once("Z ").unwrap().1.to_owned());
            let mut lines: Vec<_> = lines.collect();
            seen += lines.len();
            // The thread that reads the owner's item says so in its own time.
            lines.retain(|line| !line.contains(OF_THE_STORE.trim_start()));
            lines
        };
        // Without its mark, which each line has. On a busy computer the day can wait for its disk.
        let of_the_run = |lines: Vec<String>| {
            let lines = lines.iter().map(|line| {
                let line = line.strip_prefix("[plays sample-day] ").unwrap();
                line.trim_start().to_owned()
            });
            let lines = lines.filter(|line| !line.contains("the day stands still"));
            lines.collect::<Vec<_>>()
        };
        // In the time before and after the regular session, and in it, the engine asks first.
        let control = |engine: &Engine, n: u32, mut body: Value| {
            let send = |command| try_send(engine, "player.control", command).unwrap();
            let mut answer = send(command(n, body.clone()));
            if answer["reason_code"] == "STOP_NEEDS_CONFIRMATION" {
                body["token"] = answer["evidence"]["token"].take();
                answer = send(command(n + 100, body));
            }
            let log = || fs::read_to_string(dir.logs().join("intellect.log"));
            assert!(answer["reason_code"].is_null(), "{answer}: {:?}", log());
        };
        let load = json!({"action": "LOAD", "session": "sample-day", "start_capital": "25000.00",
            "runs": "SHIPPED"});
        let health = |engine: &Engine, second: i64| {
            clock.set(TsNs(NOW), MonoNs(5 + second * 1_000_000_000));
            let mut found = try_send(engine, "market.feed_health", json!({})).unwrap();
            found["instruments"][0]["quality"].take()
        };
        let normal = engine(&dir, Arc::clone(&clock) as _);
        assert_eq!(health(&normal, 0), "DOWN");
        control(&normal, 10, load.clone());
        let restart = normal.shutdown_for_restart();
        assert!(matches!(restart, Restart::Load(_)), "{restart:?}");
        let before = logged();
        assert!(
            !before.iter().any(|line| line.contains("plays")),
            "{before:?}"
        );

        let again = |restart| {
            let (lock, clock) = (InstanceLock::take(&dir).unwrap(), clock.clone());
            let (ids, store) = (Box::new(SeededIds::new(7)), STORE.clone());
            let starting = Starting::default();
            Engine::start_locked(lock, &starting, &dir, clock, ids, store, restart).unwrap()
        };
        let playing = again(restart);
        let login = command(11, json!({"password": PASSWORD}));
        try_send(&playing, "session.login", login).unwrap();
        control(&playing, 12, json!({"action": "PLAY"}));
        // The day goes from 09:29:00 to its last message at 16:00:59.
        const LAST: i64 = 23_519;
        health(&playing, LAST + 15);
        let mut lines = of_the_run(logged());
        let loaded = "the session sample-day of 20270310 is loaded, and it is Synthetic";
        assert_eq!(lines[0], format!("INFO runtime::engine: {loaded}"));
        let started = "INFO runtime::engine::start: the engine started: ";
        // The thread of the market writes beside the one that starts the engine, so this line can stand
        // between its first ones.
        let at = lines.iter().position(|line| line.starts_with(started));
        lines.remove(at.unwrap_or_else(|| panic!("{lines:?}")));
        let of = |instrument: &str, level: &str, change: &str| {
            let feed = format!("the feed synthetic of {instrument} went {change}");
            format!("{level}{OF_THE_MARKET}::books: {feed}")
        };
        let both = |level, change| ["SPX", "VIX"].map(|instrument| of(instrument, level, change));
        let not_all = ["SPX", "VIX"].map(|instrument| {
            format!(
                "INFO{OF_THE_MARKET}::books: not all old bars of {instrument} go: {instrument} has \
                 no session for this in its calendar, which goes from 20260102 to 20271231"
            )
        });
        let begun = [
            both("INFO", "to Warming"),
            not_all,
            both("INFO", "from Warming to Live"),
        ];
        assert_eq!(lines[1..], begun.concat());
        health(&playing, LAST + 16);
        assert_eq!(of_the_run(logged()), both("WARN", "from Live to Stale"));
        health(&playing, LAST + 61);
        assert_eq!(of_the_run(logged()), both("ERROR", "from Stale to Down"));
        control(&playing, 13, json!({"action": "LEAVE", "token": null}));
        assert_eq!(playing.shutdown_for_restart(), Restart::Normal);
        let signals = "INFO runtime::signals: the signals of the day have ended. The traces of 0 \
                       orders were dropped, and 0 more had no room";
        assert_eq!(
            of_the_run(logged()),
            [
                "INFO runtime::stop: the planned stop begins, and it ends in a Leave",
                "INFO runtime::stop: the planned stop is over",
                signals,
                "INFO runtime::engine: the engine ended"
            ]
        );

        // The run has left nothing behind, and now there is no place for the folder of another.
        fs::remove_dir(env::temp_dir()).unwrap();
        let without = engine(&dir, Arc::clone(&clock) as _);
        control(&without, 14, load.clone());
        let restart = without.shutdown_for_restart();
        let Restart::NotLoaded(shown) = &restart else {
            panic!("{restart:?}");
        };
        let shown: Value = serde_json::from_str(shown).unwrap();
        assert_eq!(shown["reason_code"], "SESSION_NOT_LOADED");
        assert_eq!(shown["evidence"]["session"], "sample-day");
        let problem = shown["evidence"]["problem"].as_str().unwrap();
        assert!(
            problem.starts_with("the folder of the run cannot be used: "),
            "{shown}"
        );
        let why = " WARN runtime::engine: the session sample-day is not loaded, and the app starts \
                   normally: the folder of the run cannot be used: ";
        let lines = logged();
        assert!(lines.iter().any(|line| line.starts_with(why)), "{lines:?}");
        assert!(
            !lines.iter().any(|line| line.contains("plays")),
            "{lines:?}"
        );

        // The next process finds an account, so its run ends before it begins, and its mark too.
        fs::create_dir(env::temp_dir()).unwrap();
        let without = engine(&dir, Arc::clone(&clock) as _);
        control(&without, 15, load);
        let restart = without.shutdown_for_restart();
        assert!(matches!(restart, Restart::Load(_)), "{restart:?}");
        let journal = JournalWriter::start(&dir, CHECKPOINT_THRESHOLD).unwrap();
        let build = "2.0.1 0123abc".to_owned();
        let account = journal.append(Record {
            event_id: EventId::draw(&mut SeededIds::new(8), TsNs(NOW)).unwrap(),
            stream: Stream::Account("ibkr:paper:DU1234567".parse().unwrap()),
            event: Event::UpdateStateChanged(UpdateStateChanged::Installed { build }),
            ..with_the_next_id()
        });
        journal.wait_durable(account.unwrap()).unwrap();
        // It has the lock too.
        drop(journal);
        logged();
        again(restart).shutdown().unwrap();
        let lines = logged();
        let why = " WARN runtime::engine: the session sample-day is not loaded, and the app starts \
                   normally: ";
        assert!(lines[0].starts_with(why), "{lines:?}");
        assert!(
            !lines.iter().any(|line| line.contains("plays")),
            "{lines:?}"
        );
    }

    /// Every file in the folder and below it.
    fn files(folder: &Path) -> Vec<PathBuf> {
        let entries = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap());
        let files = entries.map(|entry| match entry.file_type().unwrap().is_dir() {
            true => files(&entry.path()),
            false => vec![entry.path()],
        });
        files.flatten().collect()
    }

    /// What the owner types, and what it is checked against, is in the secret store and nowhere
    /// else (19 §4, 21 §2).
    #[test]
    fn no_password_no_code_and_no_hash_is_in_a_file_in_a_later_answer_or_in_an_error() {
        const WRONG: &str = "a wrong password";
        const NEW: &str = "staple the battery twice";
        let Some(folder) = child_folder() else {
            let output = run_alone(
                "no_password_no_code_and_no_hash_is_in_a_file_in_a_later_answer_or_in_an_error",
            );
            for shown in [output.stdout, output.stderr] {
                let shown = String::from_utf8(shown).unwrap();
                assert!(
                    ![PASSWORD, WRONG, NEW]
                        .iter()
                        .any(|word| shown.contains(word))
                );
            }
            return;
        };
        let dir = data(&folder, "data");
        log::start(&dir, clock()).unwrap();
        let store = Arc::new(MemoryStore::default());
        let ids = Box::new(SeededIds::new(7));
        let engine = Engine::start(&dir, clock(), ids, Arc::clone(&store) as _).unwrap();
        let (create, login) = ("owner.create", "session.login");
        let confirm = "owner.confirm_recovery_code";
        let send = |n, op, body| try_send(&engine, op, command(n, body));
        let twice = |again| json!({"password": PASSWORD, "password_again": again});
        let password = |password: &str| json!({"password": password});
        let code = |code: &str| json!({"recovery_code": code});
        let offered = |answer: Result<Value, EngineError>| {
            let answer = answer.unwrap();
            answer["recovery_code"].as_str().unwrap().to_owned()
        };

        let refused = send(1, create, twice(WRONG));
        let mut codes = vec![
            offered(send(2, create, twice(PASSWORD))),
            offered(send(3, login, password(PASSWORD))),
        ];
        // All that is said after a code was shown once, the same keys among it.
        let mut said = vec![
            refused,
            send(2, create, twice(PASSWORD)),
            send(3, login, password(PASSWORD)),
            send(4, login, password(WRONG)),
            send(5, login, json!({"password": [PASSWORD]})),
            send(6, login, json!(PASSWORD)),
            send(7, confirm, code(&codes[0])),
            send(8, confirm, code(&codes[1])),
            send(8, confirm, code(&codes[1])),
            send(9, login, password(PASSWORD)),
            send(10, create, twice(PASSWORD)),
        ];
        // The three changes, each with an entry that is wrong first.
        let (new, change) = ("owner.new_recovery_code", "owner.set_password");
        let reauth = |entry| json!({"reauth": password(entry)});
        let set = |entry| {
            let mut body = json!({"password": NEW, "password_again": NEW});
            body["reauth"] = password(entry);
            body
        };
        let recover = |code: &str| json!({"recovery_code": code, "password": PASSWORD, "password_again": PASSWORD});
        said.push(send(20, new, reauth(WRONG)));
        codes.push(offered(send(21, new, reauth(PASSWORD))));
        said.extend([
            send(21, new, reauth(PASSWORD)),
            send(22, confirm, code(&codes[2])),
            send(23, change, set(WRONG)),
            send(24, change, set(PASSWORD)),
            send(25, "owner.recover", recover(&codes[1])),
            send(26, "owner.recover", recover(&codes[2])),
            send(27, "owner.recover", recover(&codes[2])),
        ]);
        codes.push(offered(send(28, login, password(PASSWORD))));
        said.extend([
            send(29, confirm, code(&codes[3])),
            send(11, "session.logout", json!({})),
            send(12, confirm, code(&codes[1])),
        ]);
        said.push(try_send(&engine, "system.status", json!({})));
        engine.shutdown().unwrap();
        said.push(send(13, login, password(PASSWORD)));

        let install_id = Reader::open(&dir).unwrap().owner().unwrap().unwrap();
        let item = store.read(&owner_item(&install_id)).unwrap().unwrap();
        let item: Value = serde_json::from_str(item.text()).unwrap();
        let mut secrets = Vec::new();
        let mut hashes = Vec::new();
        let codes = codes.iter().map(String::as_str);
        for text in [PASSWORD, WRONG, NEW].into_iter().chain(codes) {
            secrets.push(text.as_bytes().to_vec());
            hashes.push(PayloadHash::of(text.as_bytes()).as_bytes().to_vec());
        }
        for part in ["/password", "/recovery_code"] {
            for part in [format!("{part}/hash"), format!("{part}/salt")] {
                let bytes = item.pointer(&part).unwrap();
                hashes.push(serde_json::from_value(bytes.clone()).unwrap());
            }
        }
        // As the bytes, and as JSON, `Debug` and hex write them.
        for bytes in hashes {
            let json = serde_json::to_vec(&bytes).unwrap();
            let debug = format!("{bytes:?}").into_bytes();
            let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            secrets.extend([json, debug, hex.into_bytes(), bytes]);
        }
        let holds = |content: &[u8], part: &[u8]| {
            let mut windows = content.windows(part.len());
            windows.any(|bytes| bytes == part)
        };
        let mut read = Vec::new();
        for file in files(dir.path()) {
            let content = fs::read(&file).unwrap();
            for secret in &secrets {
                assert!(
                    !holds(&content, secret),
                    "{} in {file:?}",
                    secret.escape_ascii()
                );
            }
            read.extend(content);
        }
        for answer in &said {
            let shown = format!("{answer:?}");
            for secret in &secrets {
                assert!(!holds(shown.as_bytes(), secret), "{shown}");
            }
        }
        // The files are those that were written: the journal names the install, the log the start.
        assert!(holds(&read, install_id.as_bytes()));
        assert!(holds(&read, b"the engine started"));
    }

    /// A secret store that refuses every item whose name has this end.
    struct Refuses {
        end: Mutex<&'static str>,
        store: MemoryStore,
    }

    impl Refuses {
        fn check(&self, name: &str) -> Result<(), StoreError> {
            match name.ends_with(*self.end.lock().unwrap()) {
                true => Err(StoreError::Refused),
                false => Ok(()),
            }
        }
    }

    impl SecretStore for Refuses {
        fn read(&self, name: &str) -> Result<Option<Secret>, StoreError> {
            self.check(name)?;
            self.store.read(name)
        }

        fn write(&self, name: &str, item: &Secret) -> Result<(), StoreError> {
            self.check(name)?;
            self.store.write(name, item)
        }
    }

    #[test]
    fn a_fault_around_the_sign_in_is_logged() {
        let Some(folder) = child_folder() else {
            run_alone("a_fault_around_the_sign_in_is_logged");
            return;
        };
        let (dir, other) = (data(&folder, "data"), data(&folder, "other"));
        log::start(&dir, clock()).unwrap();
        let faults = || {
            let lines = fs::read_to_string(dir.logs().join("intellect.log")).unwrap();
            // An engine that is stopped at once can leave its market data behind.
            let lines = without_the_market(&lines);
            let faults = lines.lines().filter(|line| !line.contains("  INFO "));
            faults.map(str::to_owned).collect::<Vec<_>>()
        };
        let line = |level, text| format!("2026-01-01T00:00:00.000000000Z {level} {text}");
        let clock = clock();
        let store = Arc::new(Refuses {
            end: Mutex::new(".marker"),
            store: MemoryStore::default(),
        });
        let start = |dir| {
            let ids = Box::new(SeededIds::new(7));
            Engine::start(dir, Arc::clone(&clock) as _, ids, Arc::clone(&store) as _).unwrap()
        };
        let (first, second) = (start(&dir), start(&other));
        let new = json!({"password": PASSWORD, "password_again": PASSWORD});
        let created = try_send(&first, "owner.create", command(1, new.clone())).unwrap();
        let marker = "runtime::owner: the marker is not in the secret store: it refused";
        let mut expected = vec![line(" WARN", marker)];
        assert_eq!(faults(), expected);

        // An id cannot hold a time before 1970, so there is no record.
        clock.set(TsNs(-1), MonoNs(5));
        let code = json!({"recovery_code": created["recovery_code"]});
        let confirm = "owner.confirm_recovery_code";
        let confirmed = try_send(&first, confirm, command(2, code)).unwrap();
        assert!(confirmed["command_id"].is_string(), "{confirmed}");
        let code = "runtime::owner: a change of the owner's sign-in has no record: an identifier \
                    cannot hold a time before 1970";
        let halts = "runtime::mode_controller::latch: the platform halts: journal_append_failures";
        let lost = "runtime::mode_controller::state: a change has no record, and without one a \
                    restart loses it: the platform is halted by journal_append_failures: an \
                    identifier cannot hold a time before 1970";
        expected.extend([halts, lost, code].map(|text| line("ERROR", text)));
        assert_eq!(faults(), expected);
        let refused = try_send(&second, "owner.create", command(1, new)).unwrap();
        assert_eq!(refused["reason_code"], "HALTED_RESUME_REQUIRED");
        let owner = "runtime::owner: no owner was created: an identifier cannot hold a time before \
                     1970";
        expected.extend([halts, lost, owner].map(|text| line("ERROR", text)));
        assert_eq!(faults(), expected);

        first.shutdown().unwrap();
        *store.end.lock().unwrap() = ".owner";
        clock.set(TsNs(NOW), MonoNs(6));
        let _again = start(&dir);
        let start = "runtime::owner: the start could not read the owner's sign-in: Intellect \
                     cannot use the password store of this computer: it refused. Allow Intellect \
                     to use it, then try again";
        let item =
            "runtime::owner: the owner's item was not read from the secret store: it refused";
        let cut = "runtime::boot: the run before this one was cut off";
        expected.push(line(" WARN", cut));
        expected.extend([item, start].map(|text| line("ERROR", text)));
        // The start does not wait for the store.
        for _ in 0..5_000 {
            if faults().len() == expected.len() {
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(faults(), expected);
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

    /// Crashes a thread with this name. One that has not ended after 30 seconds ends the program: a
    /// panic here would hang as that one does.
    fn crash(name: &str, work: impl FnOnce() + Send + 'static) {
        let thread = thread::Builder::new().name(name.to_owned());
        let crashed = thread.spawn(work).unwrap();
        for _ in 0..3_000 {
            if crashed.is_finished() {
                crashed.join().unwrap_err();
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        std::process::exit(1);
    }

    /// T-SEC-003 and T-SEC-007: where it happened and on which thread, and of its text only what
    /// stands in the source. The engine answers a crash of its core as it did before.
    #[test]
    fn t_sec_007_a_crash_is_one_line_with_its_place_and_only_a_text_of_the_source() {
        const TEST: &str =
            "t_sec_007_a_crash_is_one_line_with_its_place_and_only_a_text_of_the_source";
        let Some(folder) = child_folder() else {
            let output = run_alone(TEST);
            let errors = String::from_utf8(output.stderr).unwrap();
            assert!(!errors.contains(PASSWORD), "{errors}");
            assert!(errors.starts_with("a crash in the thread \"one\" at "));
            return;
        };
        let dir = data(&folder, "data");
        log::crashes();
        log::start(&dir, clock()).unwrap();
        let (secret, not_a_number) = (PASSWORD.to_owned(), format!("7 {PASSWORD}"));
        let place = |line: u32| format!("{}:{line}:", file!());
        let first = line!() + 1;
        crash("one", || panic!("a text\nof the source"));
        crash("two", move || panic!("the password is {secret}"));
        let refuse = |text: String| -> Result<(), String> { Err(text) };
        crash("three", move || refuse(not_a_number).unwrap());
        crash("four", || std::panic::panic_any(7));
        let unnamed = thread::spawn(|| panic!("no name")).join();
        unnamed.unwrap_err();

        let clock = Arc::new(Breaks(AtomicBool::new(false)));
        let broken = engine(&dir, Arc::clone(&clock) as _);
        clock.0.store(true, Ordering::SeqCst);
        change(&broken, 1, 15).unwrap_err();
        let error = broken.shutdown().unwrap_err();
        assert!(matches!(error, ShutdownError::Panicked), "{error:?}");

        let log = fs::read_to_string(dir.logs().join("intellect.log")).unwrap();
        assert!(!log.contains(PASSWORD), "{log}");
        let start = "2026-01-01T00:00:00.000000000Z ERROR runtime::log: a crash in ";
        let lines = log.lines().filter_map(|line| line.strip_prefix(start));
        let lines: Vec<_> = lines.collect();
        const LEFT_OUT: &str = "its text is left out, because it can hold a secret";
        let expected = [
            ("the thread \"one\"", first, r"a text\nof the source"),
            ("the thread \"two\"", first + 1, LEFT_OUT),
            ("the thread \"three\"", first + 3, LEFT_OUT),
            ("the thread \"four\"", first + 4, LEFT_OUT),
            ("a thread without a name", first + 5, "no name"),
        ];
        for (line, (thread, at, text)) in lines.iter().zip(expected) {
            assert!(
                line.starts_with(&format!("{thread} at {}", place(at))),
                "{line}"
            );
            assert!(line.ends_with(&format!(": {text}")), "{line}");
        }
        let core = format!("the thread \"engine-core\" at {}:", file!());
        // Another thread of this engine can ask for the time too, before or after it.
        let mut of_the_engine = lines[expected.len()..].iter();
        let of_the_core = |line: &&str| line.starts_with(&core) && line.ends_with(": no time");
        assert!(of_the_engine.any(of_the_core), "{log}");
    }

    /// The clock of the log crashes, also while the line of a crash is written.
    #[test]
    fn a_crash_of_the_log_itself_neither_hangs_nor_crashes_again() {
        let Some(folder) = child_folder() else {
            run_alone("a_crash_of_the_log_itself_neither_hangs_nor_crashes_again");
            return;
        };
        let dir = data(&folder, "data");
        log::crashes();
        let clock = Arc::new(Breaks(AtomicBool::new(false)));
        log::start(&dir, Arc::clone(&clock) as _).unwrap();
        clock.0.store(true, Ordering::SeqCst);
        crash("log", || tracing::info!("a line"));
        // The log works again once its clock does.
        clock.0.store(false, Ordering::SeqCst);
        crash("later", || panic!("later"));
        let log = fs::read_to_string(dir.logs().join("intellect.log")).unwrap();
        assert_eq!(log.lines().count(), 1, "{log}");
        assert!(log.contains("\"later\""), "{log}");
    }

    /// The file is a pipe that nobody reads, so every line waits once it is full. Windows has no
    /// such file.
    #[cfg(unix)]
    #[test]
    fn a_crash_while_the_log_takes_no_line_ends_all_the_same() {
        use std::sync::atomic::AtomicU32;

        let Some(folder) = child_folder() else {
            run_alone("a_crash_while_the_log_takes_no_line_ends_all_the_same");
            return;
        };
        let dir = data(&folder, "data");
        fs::create_dir(dir.logs()).unwrap();
        let _pipe = Unwritable::before_the_log(dir.logs().join("intellect.log"));
        log::crashes();
        log::start(&dir, clock()).unwrap();
        let written = Arc::new(AtomicU32::new(0));
        let count = Arc::clone(&written);
        thread::spawn(move || {
            loop {
                tracing::info!("{}", "x".repeat(1_000));
                count.fetch_add(1, Ordering::SeqCst);
            }
        });
        let mut before = 0;
        while before == 0 || before != written.load(Ordering::SeqCst) {
            before = written.load(Ordering::SeqCst);
            thread::sleep(Duration::from_millis(300));
        }
        crash("waits", || panic!("why"));
        assert_eq!(written.load(Ordering::SeqCst), before);
    }

    /// As on a full disk: the line is lost, and nothing else happens.
    #[test]
    fn a_crash_whose_line_cannot_be_written_is_only_on_standard_error() {
        let Some(folder) = child_folder() else {
            let output =
                run_alone("a_crash_whose_line_cannot_be_written_is_only_on_standard_error");
            let errors = String::from_utf8(output.stderr).unwrap();
            assert!(
                errors.starts_with("a crash in the thread \"full\" at "),
                "{errors}"
            );
            assert_eq!(errors.lines().count(), 1, "{errors}");
            return;
        };
        let dir = data(&folder, "data");
        fs::create_dir(dir.logs()).unwrap();
        let file = Unwritable::before_the_log(dir.logs().join("intellect.log"));
        log::crashes();
        log::start(&dir, clock()).unwrap();
        let _lock = file.close();
        crash("full", || panic!("why"));
    }
}

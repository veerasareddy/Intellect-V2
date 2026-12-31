//! The program `intellect-headless` as a caller starts it: over its arguments, its pipes and its
//! exit code.

#![cfg(test)]
#![forbid(unsafe_code)]

use api::read::config::section;
use intellect_core::event::{Event, ModeChanged};
use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Lines, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use storage::paths::DataDir;
use storage::read::Reader;
use storage::sql_for_tests::hold;

const BACKUPS: &str = "Updates & Backups";

/// SHA-256 of `1 {"backups.keep":15}`, computed outside this program.
const DRAFT: &str = "b6bc3bfc36ef8eccf95294926e77af8e8c7215be84ddc8b7da83964b0fd0a635";

/// SHA-256 of the body with the defaults of 18, computed outside this program. Only
/// `config_versions` has it.
const HASH_OF_VERSION_1: &[u8] =
    b"05f2b715cbd034352f54fec8fe6c9b018be816eb9977a4b238bdbf69ebda46ec";

/// A fresh folder under the system's temporary folder, removed at the end of the test.
struct Temp(PathBuf);

impl Temp {
    fn new(test: &str) -> Self {
        let name = format!("intellect-headless-{}-{test}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        fs::create_dir(dir.join("new")).unwrap();
        Self(dir)
    }

    /// `serve` creates it.
    fn data(&self) -> PathBuf {
        self.0.join("data")
    }

    /// The target folder of a rebuild.
    fn folder(&self) -> PathBuf {
        self.0.join("new")
    }

    fn new_file(&self) -> PathBuf {
        self.folder().join("intellect-rebuilt.db")
    }

    fn start(&self) -> Child {
        start(&["serve".as_ref(), &self.data()])
    }

    /// One session on a first run: creates the owner, writes all the lines, ends the input and
    /// reads the output to its end. The answers are those to the lines.
    fn serve(&self, lines: &[String]) -> Session {
        let mut child = self.start();
        let mut input = child.stdin.take().unwrap();
        let lines = [&[owner()], lines].concat();
        input.write_all(lines.join("\n").as_bytes()).unwrap();
        drop(input);
        Session::of_the_owner(child)
    }

    /// The settings that are stored. No second process can sign in to answer it: the program of the
    /// tests keeps the owner's secrets in its memory.
    fn stored(&self) -> Value {
        let dir = DataDir::open(Some(&self.data())).unwrap();
        let section = section(&mut Reader::open(&dir).unwrap(), BACKUPS).unwrap();
        json!({"answer": section})
    }

    fn rebuild(&self) -> End {
        let command = "rebuild-projections";
        End::of(start(&[command.as_ref(), &self.data(), &self.folder()]))
    }

    /// The lines of the log without their times.
    fn log(&self) -> Vec<String> {
        let text = fs::read_to_string(self.data().join("logs").join("intellect.log")).unwrap();
        let lines = text.lines().map(|line| line.split_once("Z ").unwrap().1);
        lines.map(|line| line.trim_start().to_owned()).collect()
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn start(args: &[&Path]) -> Child {
    start_with(args, Stdio::piped, Stdio::piped)
}

/// One start at a time. On macOS a process that another test starts can inherit a pipe that is
/// just being made, and then a pipe that is closed here stays open there.
fn start_with(args: &[&Path], output: fn() -> Stdio, errors: fn() -> Stdio) -> Child {
    start_as(args, output, errors, &[])
}

/// With `more` in its environment.
fn start_as(
    args: &[&Path],
    output: fn() -> Stdio,
    errors: fn() -> Stdio,
    more: &[(&str, &str)],
) -> Child {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap();
    let mut program = Command::new(env!("CARGO_BIN_EXE_intellect-headless"));
    program.args(args).stdin(Stdio::piped());
    program.envs(more.iter().copied());
    program.stdout(output()).stderr(errors());
    // A process that is killed leaves the folder of its run. It goes with the test's folder.
    let test = args.get(1).and_then(|data| data.parent());
    if let Some(folder) = test.filter(|folder| folder.is_absolute()) {
        for name in ["TMPDIR", "TMP", "TEMP"] {
            program.env(name, folder);
        }
    }
    program.spawn().unwrap()
}

/// An output, or a standard error, that nobody reads.
fn closed() -> Stdio {
    let (_, writer) = std::io::pipe().unwrap();
    writer.into()
}

/// What a process has left. Its input is closed first, so the wait ends.
struct End {
    code: Option<i32>,
    output: String,
    errors: String,
}

impl End {
    fn of(child: Child) -> Self {
        let ended = child.wait_with_output().unwrap();
        Self {
            code: ended.status.code(),
            output: String::from_utf8(ended.stdout).unwrap(),
            errors: String::from_utf8(ended.stderr).unwrap(),
        }
    }
}

/// The two kinds of lines of a session, each in its order.
struct Session {
    answers: Vec<Value>,
    events: Vec<Value>,
}

impl Session {
    fn read(output: &str) -> Self {
        let lines = output
            .lines()
            .map(|line| serde_json::from_str(line).unwrap());
        let (events, answers) = lines.partition(|line: &Value| line.get("topic").is_some());
        Self { answers, events }
    }

    /// That of a program which ends well and whose first line was `owner()`, without its answer.
    fn of_the_owner(child: Child) -> Self {
        let ended = End::of(child);
        assert_eq!((ended.code, ended.errors.as_str()), (Some(0), ""));
        let mut session = Self::read(&ended.output);
        let created = session.answers.remove(0);
        assert!(created["answer"]["recovery_code"].is_string(), "{created}");
        session
    }

    /// The kind and the `seq` of each event, and the version in it.
    fn steps(&self) -> Vec<Value> {
        let step = |event: &Value| json!([event["kind"], event["seq"], event["data"]["version"]]);
        self.events.iter().map(step).collect()
    }
}

fn id(n: u32) -> String {
    format!("019b76da-a87b-7f5a-875c-{n:012x}")
}

/// Command `n` has an id and a key of its own.
fn command(n: u32, op: &str, body: Value) -> String {
    let key = format!("{n:064x}");
    let envelope = json!({"command_id": id(n), "idempotency_key": key, "body": body});
    json!({"op": op, "request": envelope}).to_string()
}

/// Creates the owner and opens their session.
fn owner() -> String {
    let password = "correct horse battery";
    let new = json!({"password": password, "password_again": password});
    command(0, "owner.create", new)
}

fn save(n: u32, keep: i64) -> String {
    command(
        n,
        "config.save_draft",
        json!({"values": {"backups.keep": keep}}),
    )
}

fn apply(n: u32) -> String {
    command(n, "config.apply", json!({"draft_hash": DRAFT}))
}

fn ask_section() -> String {
    json!({"op": "config.section", "request": {"section": BACKUPS}}).to_string()
}

fn topics(op: &str) -> String {
    json!({"op": op, "topics": ["config"]}).to_string()
}

fn section_with(version: u64, keep: i64) -> Value {
    json!({"answer": {"version": version, "values": {"backups.keep": keep}, "waiting": []}})
}

fn accepted(n: u32) -> Value {
    json!({"answer": {"command_id": id(n)}})
}

fn saved(n: u32) -> Value {
    json!({"answer": {"command_id": id(n), "draft_hash": DRAFT}})
}

#[test]
fn a_session_applies_a_setting_and_the_next_process_is_locked() {
    let temp = Temp::new("again");
    let first = temp.serve(&[ask_section(), save(1, 15), apply(2), ask_section()]);
    let expected = [
        section_with(1, 14),
        saved(1),
        accepted(2),
        section_with(2, 15),
    ];
    assert_eq!(first.answers, expected);
    assert!(first.events.is_empty());
    assert_eq!(temp.stored(), section_with(2, 15));

    // The owner is that of the data directory, and a session ends with its process.
    let mut child = temp.start();
    let mut input = child.stdin.take().unwrap();
    let lines = [owner(), save(1, 16), topics("subscribe")].join("\n");
    input.write_all(lines.as_bytes()).unwrap();
    drop(input);
    let second = Session::read(&End::of(child).output);
    let codes = second.answers.iter();
    let codes: Vec<_> = codes
        .map(|line| line["answer"]["reason_code"].clone())
        .collect();
    // The key of the owner's record has its answer also here, and it opens nothing.
    assert_eq!(second.answers[0], accepted(0));
    assert_eq!(codes[1..], ["NOT_LOGGED_IN", "NOT_LOGGED_IN"]);
    assert!(second.events.is_empty());
    assert_eq!(temp.stored(), section_with(2, 15));
}

#[test]
fn what_was_read_before_the_input_ended_is_answered_with_its_events() {
    let temp = Temp::new("end");
    // The same command twice: one effect, and the same answer.
    let lines = [topics("subscribe"), save(1, 15), apply(2), apply(2)];
    let session = temp.serve(&lines);
    let done = json!({"answer": null});
    assert_eq!(session.answers, [done, saved(1), accepted(2), accepted(2)]);
    let steps = [json!(["snapshot", 0, 1]), json!(["delta", 1, 2])];
    assert_eq!(session.steps(), steps);
}

/// The sign-out ends the subscription. Whether the sign-in comes before the thread of the events
/// has noticed is open, so the call brings a snapshot or it is an error, and never neither.
#[test]
fn a_resync_after_a_new_sign_in_is_never_silent() {
    let temp = Temp::new("resync");
    let lines = [
        topics("subscribe"),
        command(1, "session.logout", json!({})),
        command(
            2,
            "session.login",
            json!({"password": "correct horse battery"}),
        ),
        save(3, 15),
        apply(4),
        json!({"op": "resync", "topic": "config"}).to_string(),
    ];
    let session = temp.serve(&lines);
    let answer = session.answers.last().unwrap();
    let is_error = answer.get("error").is_some();
    assert!(is_error || session.events.len() > 1, "{answer}");
}

#[test]
fn every_bad_line_has_its_answer_in_its_place_and_the_session_goes_on() {
    let temp = Temp::new("bad");
    let mut child = temp.start();
    let mut input = child.stdin.take().unwrap();
    writeln!(input, "{}", owner()).unwrap();
    let list = json!({"op": "subscribe", "request": {"topics": ["config"]}}).to_string();
    let bad: [&[u8]; 6] = [
        b"",
        b"no JSON",
        b"\"\xff\"",
        b"7",
        b"{\"op\":\"none\"}",
        list.as_bytes(),
    ];
    for line in bad {
        input.write_all(line).unwrap();
        input
            .write_all(format!("\n{}\n", ask_section()).as_bytes())
            .unwrap();
    }
    drop(input);
    let session = Session::of_the_owner(child);
    assert!(session.events.is_empty());
    assert_eq!(session.answers.len(), 12);
    for pair in session.answers.chunks(2) {
        assert_eq!(pair[0]["answer"]["reason_code"], "INVALID_SHAPE");
        assert_eq!(pair[0]["answer"]["evidence"]["field"], "request");
        assert_eq!(pair[1], section_with(1, 14));
    }
    let problem = |n: usize| session.answers[2 * n]["answer"]["evidence"]["problem"].as_str();
    let not_utf_8 = "not UTF-8: invalid utf-8 sequence of 1 bytes from index 1";
    assert_eq!(problem(2), Some(not_utf_8));
    // Read as the call that it names, and not as an operation.
    assert!(problem(5).unwrap().contains("`request`"));
}

#[test]
fn only_one_process_uses_a_data_directory() {
    let temp = Temp::new("second");
    let mut first = temp.start();
    let mut input = first.stdin.take().unwrap();
    let version = json!({"op": "system.version", "request": {}});
    writeln!(input, "{version}").unwrap();
    // With the answer the first engine runs.
    let mut output = BufReader::new(first.stdout.take().unwrap());
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    let answer: Value = serde_json::from_str(&line).unwrap();
    assert!(answer["answer"]["contract_version"].is_string(), "{answer}");

    for second in [End::of(temp.start()), temp.rebuild()] {
        assert_eq!((second.code, second.output.as_str()), (Some(1), ""));
        assert_eq!(second.errors, "intellect-headless: already running\n");
    }
    assert!(!temp.new_file().exists());
    // The rebuild writes no log, and a second start is no error of the engine.
    let second = "INFO intellect_headless: the engine did not start: already running";
    assert_eq!(temp.log()[2..], [second]);
    drop(input);
    assert_eq!(End::of(first).code, Some(0));
    assert_eq!(temp.rebuild().code, Some(0));
}

/// The running app is not asked then, so the second start says more than that one runs.
#[test]
fn a_request_to_the_running_app_that_cannot_be_written_has_an_error_of_its_own() {
    let temp = Temp::new("no-request");
    let talk = Talk::start(&temp);
    let request = temp.data().join("raise.request");
    fs::create_dir(&request).unwrap();
    let start = format!(
        "Another Intellect is open on this data, and this one cannot ask it to show its window: \
         cannot write \"{}\": ",
        request.display()
    );
    for second in [End::of(temp.start()), temp.rebuild()] {
        assert_eq!((second.code, second.output.as_str()), (Some(1), ""));
        let error = second.errors.strip_prefix("intellect-headless: ").unwrap();
        assert!(error.starts_with(&start), "{error}");
    }
    // It is a fault of the folder, so it is an error in the log.
    let start = format!("ERROR intellect_headless: the engine did not start: {start}");
    assert!(temp.log().iter().any(|line| line.starts_with(&start)));
    let Talk { child, input, .. } = talk;
    drop(input);
    assert_eq!(End::of(child).code, Some(0));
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

/// T-SEC-003 and T-SEC-007, the crash: a sign-in, a changed setting and a played day, and then a
/// thread and the program itself crash with every secret in the text of the panic.
#[test]
fn t_sec_007_a_crash_is_in_the_log_with_its_place_and_no_secret_is_in_any_file() {
    const PASSWORD: &str = "correct horse battery";
    const OF_THE_ENVIRONMENT: &str = "token-of-the-environment-7319";
    let temp = Temp::new("crash");
    let more = [
        ("INTELLECT_TEST_TOKEN", OF_THE_ENVIRONMENT),
        ("RUST_BACKTRACE", "full"),
    ];
    let mut talk = Talk::of(start_as(
        &["serve".as_ref(), &temp.data()],
        Stdio::piped,
        Stdio::piped,
        &more,
    ));
    let created = talk.ask(&owner());
    let mut secrets = vec![PASSWORD.to_owned(), OF_THE_ENVIRONMENT.to_owned()];
    secrets.push(created["recovery_code"].as_str().unwrap().to_owned());
    talk.ask(&save(1, 15));
    assert_eq!(talk.ask(&apply(2))["command_id"], id(2));
    let mut load = json!({"action": "LOAD", "session": "sample-day", "start_capital": "25000.00",
        "runs": "SHIPPED"});
    let mut loaded = talk.ask(&command(3, "player.control", load.clone()));
    // The program has the time of the computer, so it asks first while the market is open.
    if loaded["reason_code"] == "STOP_NEEDS_CONFIRMATION" {
        load["token"] = loaded["evidence"]["token"].take();
        loaded = talk.ask(&command(4, "player.control", load));
    }
    assert!(loaded["command_id"].is_string(), "{loaded}");
    let login = command(5, "session.login", json!({"password": PASSWORD}));
    let opened = talk.ask(&login);
    secrets.extend(opened["recovery_code"].as_str().map(str::to_owned));
    let step = talk.ask(&command(6, "player.control", json!({"action": "STEP"})));
    assert_eq!(step["command_id"], id(6));

    let text = secrets.join(" ");
    let crash = |on: &str| json!({"op": "crash", "on": on, "text": text}).to_string();
    // The engine goes on after the crash of another thread.
    assert_eq!(talk.ask(&crash("thread")), Value::Null);
    let status = json!({"op": "system.status", "request": {}}).to_string();
    assert!(talk.ask(&status).is_object());
    writeln!(talk.input, "{}", crash("main")).unwrap();
    let (code, errors) = talk.end();
    assert_eq!(code, Some(101), "{errors}");

    let log = temp.log();
    let crashes: Vec<_> = log
        .iter()
        .filter(|line| line.contains(" a crash "))
        .collect();
    let [thread, main] = crashes[..] else {
        panic!("not two crashes: {log:#?}");
    };
    let place = Path::new("src").join("bin").join("headless.rs");
    let place = format!("{}:", place.display());
    for (line, name) in [(thread, "\"crash\""), (main, "\"main\"")] {
        let start = format!("ERROR runtime::log: a crash in the thread {name} at ");
        assert!(line.contains(&start), "{line}");
        assert!(line.contains(&place), "{line}");
        // Whoever reads standard error finds the same.
        let shown = line.split_once("runtime::log: ").unwrap().1;
        assert!(errors.lines().any(|line| line == shown), "{errors}");
    }
    let holds = |content: &[u8], secret: &str| {
        let mut windows = content.windows(secret.len());
        windows.any(|bytes| bytes == secret.as_bytes())
    };
    let files = files(&temp.0);
    assert!(files.iter().any(|file| file.ends_with("intellect.log")));
    for secret in &secrets {
        assert!(!errors.contains(secret), "{errors}");
        for file in &files {
            let content = fs::read(file).unwrap();
            assert!(!holds(&content, secret), "{secret} in {file:?}");
        }
    }
}

#[test]
fn a_session_leaves_its_start_the_applied_version_and_its_end_in_the_log() {
    let temp = Temp::new("log");
    temp.serve(&[save(1, 15), apply(2)]);
    let mut log = temp.log();
    // The thread that reads the owner's item at the start logs in its own time, and this session
    // can end before it.
    log.retain(|line| !line.contains(" runtime::owner: the owner's sign-in was read"));
    let feeds = "INFO runtime::market_loop: every feed is down, because no broker is connected";
    assert_eq!(log[0], feeds);
    let start = "INFO runtime::engine::start: the engine started: ";
    assert!(log[1].starts_with(start), "{log:?}");
    let more = [
        "INFO runtime::config_authority: configuration version 2 is applied",
        "INFO runtime::engine: the engine ended",
    ];
    assert_eq!(log[2..], more);
}

#[test]
fn a_log_that_cannot_be_opened_is_reported_and_the_session_works() {
    for (test, errors) in [
        ("no-log", Stdio::piped as fn() -> Stdio),
        ("no-log-closed", closed),
    ] {
        let temp = Temp::new(test);
        let logs = temp.data().join("logs");
        fs::create_dir(temp.data()).unwrap();
        fs::write(&logs, "a file").unwrap();
        let mut child = start_with(&["serve".as_ref(), &temp.data()], Stdio::piped, errors);
        let mut input = child.stdin.take().unwrap();
        let lines = [owner(), ask_section()].join("\n");
        input.write_all(lines.as_bytes()).unwrap();
        drop(input);
        let is_read = child.stderr.is_some();
        let ended = End::of(child);
        assert_eq!(ended.code, Some(0));
        let answers = Session::read(&ended.output).answers;
        assert_eq!(answers[1..], [section_with(1, 14)]);
        if is_read {
            let start = format!(
                "intellect-headless: cannot open the log \"{}\": ",
                logs.display()
            );
            assert!(ended.errors.starts_with(&start), "{}", ended.errors);
            assert_eq!(ended.errors.lines().count(), 1);
        }
    }
}

#[test]
fn a_start_that_fails_is_reported_and_is_an_error_in_the_log() {
    let temp = Temp::new("failed");
    fs::create_dir(temp.data()).unwrap();
    let database = temp.data().join("intellect.db");
    fs::write(database, "not a database\n".repeat(100)).unwrap();
    let ended = End::of(temp.start());
    assert_eq!((ended.code, ended.output.as_str()), (Some(1), ""));
    let error = ended.errors.strip_prefix("intellect-headless: ").unwrap();
    assert!(error.contains("not a database"), "{error}");
    let line = format!("ERROR intellect_headless: the engine did not start: {error}");
    assert_eq!(temp.log().join("\n") + "\n", line);
}

/// Every entry of the folder with its content, `None` for a folder. The lock file has `None` too:
/// Windows lets nobody read a file that another process has locked.
fn entries(folder: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let paths = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    let mut entries: Vec<_> = paths
        .map(|path| {
            let is_lock = path.ends_with("instance.lock");
            let content = fs::read(&path).ok().filter(|_| !is_lock);
            (path, content)
        })
        .collect();
    entries.sort();
    entries
}

/// 33 §5, point 2: also a process that nobody could ask to end has changed nothing of the owner's,
/// and the next start takes away what it left.
#[test]
fn a_process_that_is_killed_while_it_plays_a_day_leaves_the_data_of_the_owner_as_it_was() {
    let temp = Temp::new("killed");
    let runs = || {
        let names = fs::read_dir(&temp.0).unwrap();
        let names = names.map(|entry| entry.unwrap().path());
        let is_run = |path: &PathBuf| path.to_string_lossy().contains("intellect-run-");
        names.filter(is_run).collect::<Vec<_>>()
    };
    let mut child = temp.start();
    let mut input = child.stdin.take().unwrap();
    let load = |token: &Value| {
        json!({"action": "LOAD", "session": "sample-day", "start_capital": "25000.00",
            "runs": "SHIPPED", "token": token})
    };
    let control = |n, action: &str| command(n, "player.control", json!({"action": action}));
    let password = json!({"password": "correct horse battery"});
    let lines = [owner(), command(1, "player.control", load(&Value::Null))];
    writeln!(input, "{}", lines.join("\n")).unwrap();
    let output = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut output = output.map(|line| serde_json::from_str::<Value>(&line.unwrap()).unwrap());
    let mut next = |field: &str| output.find(|line| line.get(field).is_some()).unwrap();
    assert_eq!(next("answer")["answer"]["command_id"], id(0));
    let mut loaded = next("answer");
    // The program has the time of the computer, so it asks first while the market is open.
    if loaded["answer"]["reason_code"] == "STOP_NEEDS_CONFIRMATION" {
        let load = load(&loaded["answer"]["evidence"]["token"]);
        writeln!(input, "{}", command(9, "player.control", load)).unwrap();
        loaded = next("answer");
    }
    assert!(loaded["answer"]["command_id"].is_string(), "{loaded}");
    let lines = [
        command(2, "session.login", password),
        json!({"op": "subscribe", "topics": ["player"]}).to_string(),
    ];
    writeln!(input, "{}", lines.join("\n")).unwrap();
    assert_eq!(next("answer")["answer"]["command_id"], id(2));
    // The engine of the owner has ended, and the one of the run has begun.
    let before = entries(&temp.data());
    let mut position = move || next("topic")["data"]["loaded"]["position"].clone();
    let mut positions = vec![position()];
    // The data of the owner stays locked, so no second start takes the run away.
    let run = runs();
    let second = End::of(temp.start());
    assert_eq!((second.code, second.output.as_str()), (Some(1), ""));
    assert_eq!(second.errors, "intellect-headless: already running\n");
    assert_eq!((run.len(), runs()), (1, run));
    // Its request to the running app, which is all that it writes beside the log.
    fs::remove_file(temp.data().join("raise.request")).unwrap();
    for (n, action) in (3..).zip(["STEP", "STEP", "PLAY"]) {
        writeln!(input, "{}", control(n, action)).unwrap();
        positions.push(position());
    }
    // The day goes on by itself.
    positions.push(position());
    let at = |second: u32| json!(format!("2027-03-10T09:29:0{second}.000-05:00"));
    assert_eq!(positions, [0, 1, 2, 2, 3].map(at));
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(entries(&temp.data()), before);
    let [run] = &runs()[..] else {
        panic!("not one run");
    };
    assert!(run.join("intellect.db").exists());

    let next = End::of(temp.start());
    assert_eq!((next.code, next.errors.as_str()), (Some(0), ""));
    assert!(runs().is_empty());
    let marked = |line: &String| line.starts_with("[plays sample-day] ");
    assert!(temp.log().iter().any(marked));
    assert!(!temp.log().last().is_some_and(marked));
}

/// A program that is told line by line what to do, while its input stays open.
struct Talk {
    child: Child,
    input: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
}

impl Talk {
    /// With an owner who is signed in.
    fn start(temp: &Temp) -> Self {
        let mut talk = Self::of(temp.start());
        assert!(talk.ask(&owner())["recovery_code"].is_string());
        talk
    }

    fn of(mut child: Child) -> Self {
        let input = child.stdin.take().unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        Self {
            child,
            input,
            lines,
        }
    }

    fn next(&mut self) -> Value {
        serde_json::from_str(&self.lines.next().unwrap().unwrap()).unwrap()
    }

    fn ask(&mut self, line: &str) -> Value {
        writeln!(self.input, "{line}").unwrap();
        loop {
            let mut next = self.next();
            if let Some(answer) = next.get_mut("answer") {
                return answer.take();
            }
        }
    }

    /// The program has the time of the computer, so it asks first while the market is open.
    fn quits(&mut self, n: u32) {
        let shutdown = |n, token| command(n, "system.shutdown", json!({"token": token}));
        let mut answer = self.ask(&shutdown(n, Value::Null));
        if answer["reason_code"] == "STOP_NEEDS_CONFIRMATION" {
            answer = self.ask(&shutdown(n + 1, answer["evidence"]["token"].take()));
        }
        assert!(answer["command_id"].is_string(), "{answer}");
    }

    /// Nobody closes the input before the program has ended.
    fn end(mut self) -> (Option<i32>, String) {
        let code = self.child.wait().unwrap().code();
        let mut errors = String::new();
        let mut read = self.child.stderr.take().unwrap();
        read.read_to_string(&mut errors).unwrap();
        (code, errors)
    }
}

/// Whether the last record is the mark of a planned stop.
fn is_marked(temp: &Temp) -> bool {
    let dir = DataDir::open(Some(&temp.data())).unwrap();
    let records = Reader::open(&dir).unwrap().records_after(0).unwrap();
    let last = &records.last().unwrap().1.event;
    matches!(last, Event::ModeChanged(ModeChanged::PlannedStop { .. }))
}

#[test]
fn t_fsm_318_the_program_ends_by_itself_once_the_mark_is_stored() {
    let temp = Temp::new("quit");
    let mut talk = Talk::start(&temp);
    // The program ends with them, and waits for no other end of theirs.
    let topics = ["config", "mode", "safety", "system"];
    talk.ask(&json!({"op": "subscribe", "topics": topics}).to_string());
    talk.quits(1);
    assert_eq!(talk.end(), (Some(0), String::new()));
    assert!(is_marked(&temp));

    // An input that ends is no planned stop. The next start counts it as a crash.
    let other = Temp::new("no-quit");
    other.serve(&[]);
    assert!(!is_marked(&other));
}

/// The test has the file of the journal, and the program waits for it. That is the time of the
/// computer: 30 s pass before the owner is asked.
#[test]
fn t_fsm_320_quit_anyway_ends_the_program_while_the_journal_hangs() {
    let temp = Temp::new("quit-anyway");
    let mut talk = Talk::start(&temp);
    talk.ask(&json!({"op": "subscribe", "topics": ["system"]}).to_string());
    let held = hold(&DataDir::open(Some(&temp.data())).unwrap()).unwrap();
    talk.quits(1);
    let list = loop {
        let mut event = talk.next();
        let asked = event["data"]["stop"]["asked"].take();
        if asked.is_object() {
            break asked;
        }
    };
    assert_eq!(list["halt"]["cause"], "journal_append_failures", "{list}");
    let answer = json!({"answer": "QUIT_ANYWAY", "token": list["token"]});
    let answer = talk.ask(&command(3, "system.answer_stop", answer));
    assert_eq!(answer["command_id"], id(3));
    let (code, errors) = talk.end();
    assert_eq!(code, Some(1), "{errors}");
    drop(held);
    assert!(!is_marked(&temp));
}

#[test]
fn a_rebuild_changes_nothing_in_a_folder_that_is_no_data_directory() {
    let temp = Temp::new("other");
    let data = temp.data();
    fs::create_dir(&data).unwrap();
    fs::write(data.join("raise.request"), "somebody's").unwrap();
    let database = data.join("intellect.db");
    let message = format!(
        "intellect-headless: \"{}\" is not a data directory: \"{}\" is not a file\n",
        data.display(),
        database.display()
    );
    for has_folder in [false, true] {
        if has_folder {
            fs::create_dir(&database).unwrap();
        }
        let before = entries(&data);
        let ended = temp.rebuild();
        assert_eq!((ended.code, ended.output.as_str()), (Some(1), ""));
        assert_eq!(ended.errors, message);
        assert_eq!(entries(&data), before);
        assert!(entries(&temp.folder()).is_empty());
    }
}

#[test]
fn a_closed_output_ends_the_process_with_an_error_and_without_a_panic() {
    let temp = Temp::new("closed");
    let mut child = start_with(&["serve".as_ref(), &temp.data()], closed, Stdio::piped);
    let mut input = child.stdin.take().unwrap();
    // The process can be gone before the last line.
    let lines = [owner(), save(1, 15), apply(2), ask_section()].join("\n");
    let _ = input.write_all(lines.as_bytes());
    drop(input);
    let ended = End::of(child);
    assert_eq!(ended.code, Some(1));
    let start = "intellect-headless: cannot write the output: ";
    assert!(ended.errors.starts_with(start), "{}", ended.errors);
    assert_eq!(ended.errors.lines().count(), 1);
    let help = End::of(start_with(&["--help".as_ref()], closed, Stdio::piped));
    assert_eq!((help.code, help.errors), (Some(1), ended.errors));
    // Nor does a standard error that nobody reads change the exit code.
    let usage = End::of(start_with(&[], Stdio::piped, closed));
    assert_eq!((usage.code, usage.output.as_str()), (Some(2), ""));
    // Nothing was done after the answer that could not be written, and the lock is free.
    assert_eq!(temp.stored(), section_with(1, 14));
    assert_eq!(temp.rebuild().code, Some(0));
}

#[test]
fn a_rebuild_removes_an_equal_file_and_keeps_and_names_one_that_differs() {
    let temp = Temp::new("rebuild");
    temp.serve(&[save(1, 15), apply(2)]);
    let tables = "alert_inbox allocations broker_positions config_audit config_effective \
                  config_receipts config_versions decisions definition_refs definition_versions \
                  definitions evaluation_plans executions exposure_reservations journal \
                  ledger_entries ledger_lines lots mode_state native_host_ids native_order_ids \
                  order_contract_refs orders owner_profile plan_members receipts shield_state \
                  trade_windows trades update_state";
    let equal = format!("{}: equal\n", tables.replace(' ', ": equal\n"));
    let logs = temp.data().join("logs");
    fs::remove_dir_all(&logs).unwrap();
    for _ in 0..2 {
        let ended = temp.rebuild();
        assert_eq!((ended.code, ended.errors.as_str()), (Some(0), ""));
        assert_eq!(ended.output, equal);
        assert!(entries(&temp.folder()).is_empty());
    }
    assert!(!logs.exists());

    let database = temp.data().join("intellect.db");
    let mut content = fs::read(&database).unwrap();
    // Only one of the places is read: a page that was split can keep an old copy.
    let windows = content.windows(HASH_OF_VERSION_1.len()).enumerate();
    let places = windows.filter(|(_, bytes)| *bytes == HASH_OF_VERSION_1);
    let places: Vec<usize> = places.map(|(at, _)| at).collect();
    assert!(!places.is_empty());
    for at in places {
        content[at] = b'f';
    }
    fs::write(&database, content).unwrap();
    let ended = temp.rebuild();
    assert_eq!(ended.code, Some(1));
    let one_differs = "config_versions: different";
    assert_eq!(
        ended.output,
        equal.replace("config_versions: equal", one_differs)
    );
    let new = temp.new_file();
    let message = format!(
        "intellect-headless: the tables are not equal; the new file is kept: \"{}\"\n",
        new.display()
    );
    assert_eq!(ended.errors, message);

    // Now it is in the way of the next run, as the file of a killed one is.
    let kept = fs::read(&new).unwrap();
    let ended = temp.rebuild();
    assert_eq!((ended.code, ended.output.as_str()), (Some(1), ""));
    let message = format!(
        "intellect-headless: \"{}\" is there from an earlier run; if no other rebuild is \
         running, it can be removed\n",
        new.display()
    );
    assert_eq!(ended.errors, message);
    assert!(fs::read(&new).unwrap() == kept);
}

#[test]
fn a_rebuild_without_a_data_directory_or_a_folder_is_an_error_and_creates_nothing() {
    let temp = Temp::new("nothing");
    let ended = temp.rebuild();
    assert_eq!((ended.code, ended.output.as_str()), (Some(1), ""));
    let data = temp.data();
    let message = format!(
        "intellect-headless: there is no data directory \"{}\"\n",
        data.display()
    );
    assert_eq!(ended.errors, message);
    assert!(!data.exists());

    temp.serve(&[]);
    fs::remove_dir(temp.folder()).unwrap();
    let ended = temp.rebuild();
    assert_eq!((ended.code, ended.output.as_str()), (Some(1), ""));
    let start = format!(
        "intellect-headless: cannot create \"{}\": ",
        temp.new_file().display()
    );
    assert!(ended.errors.starts_with(&start), "{}", ended.errors);
}

#[test]
fn wrong_arguments_have_their_own_exit_code_and_one_line() {
    let temp = Temp::new("usage");
    let data = &*temp.data();
    let (serve, rebuild) = (Path::new("serve"), Path::new("rebuild-projections"));
    // Only a build with the feature knows the command.
    let measures = cfg!(feature = "measure");
    let usage = "usage: intellect-headless serve <data directory> | \
                 rebuild-projections <data directory> <folder> | --help";
    let more = if measures {
        " | measure-commit <new folder>"
    } else {
        ""
    };
    let usage = &*format!("{usage}{more}");
    let measure = Path::new("measure-commit");
    let relative = "not an absolute path: \"data\"";
    let new_folder = if measures { relative } else { usage };
    for (args, message) in [
        (&[][..], usage),
        (&["sevre".as_ref(), data], usage),
        (&[serve], usage),
        (&[serve, data, data], usage),
        (&[rebuild, data], usage),
        (&[rebuild, data, data, data], usage),
        (&[serve, "data".as_ref()], relative),
        (&[rebuild, "data".as_ref(), data], relative),
        (&[rebuild, data, "data".as_ref()], relative),
        (&[measure], usage),
        (&[measure, data, data], usage),
        (&[measure, "data".as_ref()], new_folder),
    ] {
        let ended = End::of(start(args));
        assert_eq!(
            (ended.code, ended.output.as_str()),
            (Some(2), ""),
            "{args:?}"
        );
        assert_eq!(ended.errors, format!("intellect-headless: {message}\n"));
    }
    assert!(!data.exists());

    for args in [&["--help".as_ref()][..], &[rebuild, "--help".as_ref()]] {
        let help = End::of(start(args));
        assert_eq!((help.code, help.errors.as_str()), (Some(0), ""));
        assert!(help.output.contains("about twice the size of the database"));
        assert_eq!(help.output.contains("measure-commit"), measures);
    }
}

/// The run itself is tested in `runtime::measure`: the declared day takes minutes.
#[test]
fn a_measurement_never_uses_a_folder_that_is_there() {
    let temp = Temp::new("measure");
    let folder = temp.folder();
    fs::write(folder.join("intellect.db"), "somebody's").unwrap();
    let before = entries(&folder);
    let ended = End::of(start(&["measure-commit".as_ref(), &folder]));
    assert_eq!(ended.output, "");
    assert_eq!(entries(&folder), before);
    if cfg!(feature = "measure") {
        assert_eq!(ended.code, Some(1));
        let start = format!("intellect-headless: \"{}\": ", folder.display());
        assert!(ended.errors.starts_with(&start), "{}", ended.errors);
        assert_eq!(ended.errors.lines().count(), 1);
    } else {
        assert_eq!(ended.code, Some(2));
    }
}

//! `intellect-headless`: the contract of 19 over standard input and output, and the rebuild of the
//! projections (10 §4). It is not a trading service (ADR-0025).

#![forbid(unsafe_code)]

use api::envelope::{Refusal, read_request};
use api::ops::transport::{OneTopic, Topic, TopicCall, TopicList};
use runtime::engine::{
    DataDir, Engine, EngineError, RandomIds, ShutdownError, StartError, Starting, SubscriberId,
    Subscription, SystemClock,
};
use runtime::log;
use runtime::owner::store::SecretStore;
use runtime::player::Restart;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::env;
use std::fmt::Display;
use std::fs;
use std::io::{self, BufRead, BufReader, ErrorKind, Write};
use std::mem;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use storage::instance::InstanceLock;
use storage::rebuild::{RebuildError, Rebuilt, rebuild};

#[cfg(any(test, feature = "contract-suite"))]
#[path = "../memory_store.rs"]
mod memory_store;

const USAGE: &str = "usage: intellect-headless serve <data directory> | \
                     rebuild-projections <data directory> <folder> | --help";

const HELP: &str = "\
intellect-headless serve <data directory>
  Runs the engine until the input ends. Each line of the input is one request, as JSON:
    {\"op\": \"config.section\", \"request\": {\"section\": \"Updates & Backups\"}}
    {\"op\": \"subscribe\", \"topics\": [\"config\"]}
  Each request gets one line {\"answer\": ...}, or {\"error\": <text>} when there is no answer, in
  the order of the requests. Every other line of the output is an event and has a \"topic\".
  After a LOAD or a LEAVE of player.control the engine starts again and is locked.

intellect-headless rebuild-projections <data directory> <folder>
  Rebuilds the database from its journal into a new file in the folder and compares every table.
  The engine must not run. The folder needs about twice the size of the database for a time.
  The new file is removed when all tables are equal, and kept when one differs.

Both paths are absolute. Exit code: 0 success, 1 failure or a table that differs, 2 wrong
arguments.
";

/// The usage and the help of what only a build with the feature `measure` can do.
const MORE: (&str, &str) = if cfg!(feature = "measure") {
    (
        " | measure-commit <new folder>",
        "
intellect-headless measure-commit <new folder>
  Measures how long a commit of the journal takes, with the declared load, on the disk of the
  folder. It creates the folder, and leaves only the folder \"results\" in it. It takes minutes.
",
    )
} else {
    ("", "")
};

/// Why the program does not end with 0, for a person to read.
#[derive(Clone, Debug, PartialEq)]
enum Failure {
    Usage(String),
    Failed(String),
}

fn failed(error: impl Display) -> Failure {
    Failure::Failed(error.to_string())
}

fn main() -> ExitCode {
    log::crashes();
    let args: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    let (message, code) = match run(&args) {
        Ok(()) => return ExitCode::SUCCESS,
        Err(Failure::Failed(message)) => (message, 1),
        Err(Failure::Usage(message)) => (message, 2),
    };
    complain(message);
    ExitCode::from(code)
}

fn complain(message: impl Display) {
    // `eprintln` panics when nobody can read it.
    let _ = writeln!(io::stderr(), "intellect-headless: {message}");
}

fn run(args: &[PathBuf]) -> Result<(), Failure> {
    let is = |arg: &Path, name: &str| arg == Path::new(name);
    match args {
        [.., last] if is(last, "--help") => print(&mut io::stdout(), &[HELP, MORE.1].concat()),
        [command, dir] if is(command, "serve") => {
            let host = Host::open(absolute(dir)?)?;
            let again = |restart| host.restart(restart);
            serve(
                host.start()?,
                again,
                BufReader::new(io::stdin()),
                io::stdout(),
            )
        }
        [command, dir, folder] if is(command, "rebuild-projections") => {
            rebuild_projections(absolute(dir)?, absolute(folder)?, &mut io::stdout())
        }
        #[cfg(feature = "measure")]
        [command, folder] if is(command, "measure-commit") => {
            let summary = runtime::measure::measure(absolute(folder)?).map_err(failed)?;
            // The results are complete in their files, also when nobody reads this.
            let _ = print(&mut io::stdout(), &summary);
            Ok(())
        }
        _ => Err(Failure::Usage([USAGE, MORE.0].concat())),
    }
}

/// What every engine of this program gets.
struct Host {
    dir: DataDir,
    clock: Arc<SystemClock>,
    store: Arc<dyn SecretStore>,
}

impl Host {
    /// With its log. The engine starts without one too.
    fn open(dir: &Path) -> Result<Self, Failure> {
        let dir = DataDir::open(Some(dir)).map_err(failed)?;
        let clock = Arc::new(SystemClock::start());
        if let Err(error) = log::start(&dir, clock.clone()) {
            complain(error);
        }
        let store = secret_store();
        Ok(Self { dir, clock, store })
    }

    fn start(&self) -> Result<Engine, Failure> {
        let (ids, store) = (Box::new(RandomIds), Arc::clone(&self.store));
        Engine::start(&self.dir, self.clock.clone(), ids, store).map_err(not_started)
    }

    /// After a LOAD or a LEAVE. The app begins a new process for it. This program has no shell and
    /// only one pair of pipes, so its next engine begins in the same process.
    fn restart(&self, restart: Restart) -> Result<Engine, Failure> {
        let lock = InstanceLock::take(&self.dir).map_err(failed)?;
        let (ids, store) = (Box::new(RandomIds), Arc::clone(&self.store));
        let (starting, clock) = (Starting::default(), self.clock.clone());
        let next = Engine::start_locked(lock, &starting, &self.dir, clock, ids, store, restart);
        next.map_err(not_started)
    }
}

fn not_started(error: StartError) -> Failure {
    let message = format!("the engine did not start: {error}");
    match error {
        // The line is in the log of the engine that runs, and that one has no fault.
        StartError::AlreadyRunning => tracing::info!("{message}"),
        _ => tracing::error!("{message}"),
    }
    failed(error)
}

/// That of the computer.
#[cfg(not(any(test, feature = "contract-suite")))]
fn secret_store() -> Arc<dyn SecretStore> {
    Arc::new(runtime::owner::keychain::Keychain)
}

/// The tests start this program too, and none may touch the store of the computer.
#[cfg(any(test, feature = "contract-suite"))]
fn secret_store() -> Arc<dyn SecretStore> {
    Arc::new(memory_store::MemoryStore::default())
}

/// `cargo xtask` starts the program in another folder than the caller's.
fn absolute(path: &Path) -> Result<&Path, Failure> {
    if path.is_absolute() {
        return Ok(path);
    }
    let message = format!("not an absolute path: \"{}\"", path.display());
    Err(Failure::Usage(message))
}

fn print(output: &mut impl Write, text: &str) -> Result<(), Failure> {
    output.write_all(text.as_bytes()).map_err(not_written)
}

fn not_written(error: io::Error) -> Failure {
    failed(format!("cannot write the output: {error}"))
}

fn rebuild_projections(dir: &Path, folder: &Path, output: &mut impl Write) -> Result<(), Failure> {
    // `DataDir::open` would create it.
    if !dir.is_dir() {
        let message = format!("there is no data directory \"{}\"", dir.display());
        return Err(failed(message));
    }
    let dir = DataDir::open(Some(dir)).map_err(failed)?;
    // The lock leaves files behind, and the path can be a mistake.
    let database = dir.intellect_db();
    if !database.is_file() {
        return Err(failed(format!(
            "\"{}\" is not a data directory: \"{}\" is not a file",
            dir.path().display(),
            database.display()
        )));
    }
    // Held until the end: this program never opens a data directory that the app has open (21 §3).
    let _lock = InstanceLock::take(&dir).map_err(failed)?;
    let rebuilt = rebuild(&dir, folder).map_err(|error| match error {
        RebuildError::NotCreated(file, cause) if cause.kind() == ErrorKind::AlreadyExists => {
            failed(format!(
                "\"{}\" is there from an earlier run; if no other rebuild is running, it can be \
                 removed",
                file.display()
            ))
        }
        other => failed(other),
    })?;
    report(rebuilt, output)
}

fn report(rebuilt: Rebuilt, output: &mut impl Write) -> Result<(), Failure> {
    let (mut lines, mut all_equal) = (String::new(), true);
    for table in rebuilt.tables {
        let equal = table.are_equal();
        let result = if equal { "equal" } else { "different" };
        lines.push_str(&format!("{}: {result}\n", table.table));
        all_equal &= equal;
    }
    let file = rebuilt.file.display();
    if all_equal {
        let removed = fs::remove_file(&rebuilt.file);
        removed.map_err(|error| failed(format!("cannot remove \"{file}\": {error}")))?;
        return print(output, &lines);
    }
    // The exit code and the name of the file count more than an output that nobody reads.
    let _ = print(output, &lines);
    let message = format!("the tables are not equal; the new file is kept: \"{file}\"");
    Err(failed(message))
}

/// The next line of the input, `None` at its end, or why the session must end.
type Signal = Result<Option<Vec<u8>>, Failure>;

/// Answers every line of the input in its order. At the end of the input, or when the output
/// takes no more, the engine is shut down. After a Restart, a LOAD or a LEAVE `again` gives the
/// engine that answers the lines which follow. It is locked, and nobody has a subscription there.
fn serve(
    mut engine: Engine,
    again: impl Fn(Restart) -> Result<Engine, Failure>,
    input: impl BufRead + Send + 'static,
    output: impl Write + Send + 'static,
) -> Result<(), Failure> {
    let (signals, queue) = sync_channel(1);
    let lines = signals.clone();
    // Nobody waits for this thread: a read of the input can last for ever.
    thread::spawn(move || read_lines(input, &lines));
    let output = Arc::new(Mutex::new(Ok(output)));
    loop {
        let session = Arc::new(Session {
            engine,
            output: Arc::clone(&output),
            signals: signals.clone(),
        });
        let mut events = Events::new();
        let ended = answer_all(&session, &queue, &mut events);
        let restart = session.engine.shutdown_for_restart();
        // It has ended already, and this says how.
        let stopped = session.engine.shutdown();
        if let Err(hangs @ ShutdownError::Hangs) = stopped {
            // The owner has quit all the same, and what hangs may never end its events.
            return Err(failed(hangs));
        }
        // Only now is the last event written, or not.
        let written = join(&mut events);
        stopped.map_err(failed).and(ended).and(written)?;
        if !session.engine.restart_asked() {
            return Ok(());
        }
        engine = again(restart)?;
    }
}

fn read_lines(input: impl BufRead, signals: &SyncSender<Signal>) {
    for line in input.split(b'\n') {
        let line = line.map(Some);
        let line = line.map_err(|error| failed(format!("cannot read the input: {error}")));
        if signals.send(line).is_err() {
            return;
        }
    }
    let _ = signals.send(Ok(None));
}

/// The subscriptions of the caller, one of each topic.
type Events = BTreeMap<Topic, Forwarder>;

/// The thread that writes the events of one subscription.
struct Forwarder {
    /// The subscription that it follows, `None` once it has ended.
    current: Arc<Mutex<Option<SubscriberId>>>,
    thread: JoinHandle<Result<(), Failure>>,
}

impl Forwarder {
    fn join(self) -> Result<(), Failure> {
        let result = self.thread.join();
        result.unwrap_or_else(|_| Err(failed("the thread of the events panicked")))
    }
}

/// Waits for all of them, and gives the first error.
fn join(events: &mut Events) -> Result<(), Failure> {
    let ended = mem::take(events).into_values().map(Forwarder::join);
    ended.fold(Ok(()), Result::and)
}

fn answer_all<W: Write + Send + 'static>(
    session: &Arc<Session<W>>,
    queue: &Receiver<Signal>,
    events: &mut Events,
) -> Result<(), Failure> {
    while let Ok(signal) = queue.recv() {
        let Some(line) = signal? else { break };
        let answer = match session.answer(&line, events) {
            Ok(answer) => format!("{{\"answer\":{answer}}}"),
            Err(error) => json!({"error": error.to_string()}).to_string(),
        };
        session.write(answer)?;
        // The next line is for the engine after this one, or it answers the question of the stop.
        if session.engine.waits_for_stop() {
            break;
        }
    }
    Ok(())
}

struct Session<W> {
    engine: Engine,
    /// The first write that fails puts its error here, and nothing is written after it.
    output: Arc<Mutex<Result<W, Failure>>>,
    signals: SyncSender<Signal>,
}

impl<W: Write + Send + 'static> Session<W> {
    fn write(&self, mut line: String) -> Result<(), Failure> {
        line.push('\n');
        let mut output = locked(&self.output);
        let open = output.as_mut().map_err(|failure| failure.clone())?;
        let result = print(open, &line);
        if let Err(failure) = &result {
            *output = Err(failure.clone());
        }
        result
    }

    fn answer(self: &Arc<Self>, line: &[u8], events: &mut Events) -> Result<String, EngineError> {
        let line = match str::from_utf8(line) {
            Ok(line) => line,
            Err(error) => return refused(&format!("not UTF-8: {error}")),
        };
        // The engine refuses what is not JSON.
        let call: Value = serde_json::from_str(line).unwrap_or_default();
        match call.get("op").and_then(Value::as_str) {
            Some(name @ ("subscribe" | "unsubscribe" | "resync" | "heartbeat")) => {
                let read = read_request(call.clone());
                let read = read.map_err(|refusal| self.engine.refuse(name, refusal));
                match read.and_then(|call| self.transport(call, events)) {
                    Err(EngineError::Refused(refusal)) => written(&refusal),
                    done => done.map(|()| "null".to_owned()),
                }
            }
            #[cfg(feature = "contract-suite")]
            Some("crash") => {
                crash(&call);
                Ok("null".to_owned())
            }
            _ => self.engine.dispatch(line),
        }
    }

    fn transport(
        self: &Arc<Self>,
        call: TopicCall,
        events: &mut Events,
    ) -> Result<(), EngineError> {
        match call {
            TopicCall::Subscribe(TopicList { topics }) => {
                let subscribe = |topic| self.engine.subscribe(topic);
                let unsubscribe = |id| self.engine.unsubscribe(id);
                let new = Subscription::to_each(topics, subscribe, unsubscribe)?;
                for (topic, subscription) in new {
                    // One subscription of a topic at a time, so no event comes twice.
                    self.unsubscribe(&topic, events)?;
                    let forwarder = self.follow(topic.clone(), subscription);
                    events.insert(topic, forwarder);
                }
                Ok(())
            }
            TopicCall::Unsubscribe(TopicList { topics }) => {
                let mut topics = topics.iter();
                topics.try_for_each(|topic| self.unsubscribe(topic, events))
            }
            TopicCall::Resync(OneTopic { topic }) => {
                let current = events.get(&topic).map(|it| locked(&it.current));
                let subscriber = current.as_deref().copied().flatten();
                match self.engine.resync(subscriber) {
                    // It has fallen behind, and `forward` starts a new one with a snapshot.
                    Err(EngineError::NotSubscribed) if subscriber.is_some() => Ok(()),
                    result => result,
                }
            }
            // On purpose this engine sends no heartbeat and silences nobody: its caller is a program
            // on a pipe and no page (19 §5).
            TopicCall::Heartbeat(_) => Ok(()),
        }
    }

    /// When it returns, the events of the topic that waited are written and no other follows.
    fn unsubscribe(&self, topic: &Topic, events: &mut Events) -> Result<(), EngineError> {
        let Some(forwarder) = events.remove(topic) else {
            return Ok(());
        };
        let subscriber = locked(&forwarder.current).take();
        // An error says that the engine has stopped, and then the events have ended too.
        let ended = subscriber.map_or(Ok(()), |id| self.engine.unsubscribe(id));
        // An output that has failed refuses the answer to this call too.
        let _ = forwarder.join();
        ended
    }

    fn follow(self: &Arc<Self>, topic: Topic, subscription: Subscription) -> Forwarder {
        let current = Arc::new(Mutex::new(Some(subscription.id)));
        let (session, followed) = (Arc::clone(self), Arc::clone(&current));
        let thread = thread::spawn(move || session.forward(&topic, &followed, subscription));
        Forwarder { current, thread }
    }

    /// Writes the events until the caller unsubscribes, the engine ends or one cannot be written.
    fn forward(
        &self,
        topic: &Topic,
        current: &Mutex<Option<SubscriberId>>,
        subscription: Subscription,
    ) -> Result<(), Failure> {
        let mut written = Ok(());
        let write = |event| {
            written = self.write(event);
            if let Err(failure) = &written {
                // This wakes a session that waits for a line. It never waits for room, because
                // `join` waits for this thread. Without room the session meets the error with its
                // next answer, or in the result of `join`.
                let _ = self.signals.try_send(Err(failure.clone()));
            }
            written.is_ok()
        };
        let subscribe = || self.engine.subscribe(topic.clone());
        let unsubscribe = |id| self.engine.unsubscribe(id);
        subscription.follow(current, write, subscribe, unsubscribe);
        written
    }
}

/// For the test of a crash (T-SEC-007): this thread or another one panics with the given text.
#[cfg(feature = "contract-suite")]
fn crash(call: &Value) {
    let text = call.get("text").and_then(Value::as_str).unwrap_or_default();
    let text = text.to_owned();
    let panics = move || assert!(text.is_empty(), "{text}");
    if call.get("on").and_then(Value::as_str) == Some("main") {
        panics();
    }
    let crashed = thread::Builder::new()
        .name("crash".to_owned())
        .spawn(panics);
    let _ = crashed.map(JoinHandle::join);
}

fn refused(problem: &str) -> Result<String, EngineError> {
    written(&Refusal::invalid_shape("request", problem))
}

fn written(refusal: &Refusal) -> Result<String, EngineError> {
    serde_json::to_string(refusal).map_err(EngineError::NotWritten)
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::id::PayloadHash;
    use intellect_core::time::{MonoNs, TsNs, VirtualClock};
    use std::io::{Cursor, Read};
    use std::sync::mpsc::{Sender, channel};
    use std::time::Duration;
    use storage::instance::InstanceError;
    use storage::rebuild::TableHashes;

    /// A fresh data directory under the system's temporary folder, removed at the end of the test,
    /// and the secret store that all its engines use.
    struct Temp(DataDir, Arc<dyn SecretStore>);

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-serve-{}-{test}", std::process::id());
            let dir = env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(DataDir::open(Some(&dir)).unwrap(), secret_store())
        }

        /// It is always 20:00 in New York on 2026-01-02, a Friday. No market is near, so a LOAD
        /// asks nothing.
        fn start(&self) -> Result<Engine, StartError> {
            let now = TsNs(1_767_402_000_000_000_000);
            let clock = Arc::new(VirtualClock::new(now, MonoNs(0)));
            Engine::start(&self.0, clock, Box::new(RandomIds), Arc::clone(&self.1))
        }

        /// With an open session: the first engine creates the owner.
        fn engine(&self) -> Engine {
            let engine = self.start().unwrap();
            let password = "correct horse battery";
            let new = json!({"password": password, "password_again": password});
            let created = engine.dispatch(&command(0, "owner.create", new)).unwrap();
            if !created.contains("recovery_code") {
                let login = command(1_000, "session.login", json!({"password": password}));
                assert!(engine.dispatch(&login).unwrap().contains("recovery_code"));
            }
            engine
        }

        /// A session without a reader of its input.
        fn session<B>(&self, output: Output<B>, signals: SyncSender<Signal>) -> Shared<B> {
            Arc::new(Session {
                engine: self.engine(),
                output: Arc::new(Mutex::new(Ok(output))),
                signals,
            })
        }
    }

    /// Without a LOAD.
    fn serve(
        engine: Engine,
        input: impl BufRead + Send + 'static,
        output: impl Write + Send + 'static,
    ) -> Result<(), Failure> {
        super::serve(engine, |_| panic!("nobody has asked for it"), input, output)
    }

    type Shared<B> = Arc<Session<Output<B>>>;

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.path());
        }
    }

    /// What an output does before it takes a write: it can wait or refuse.
    trait Before: FnMut(&str) -> io::Result<()> + Send + 'static {}

    impl<T: FnMut(&str) -> io::Result<()> + Send + 'static> Before for T {}

    /// Hands over every write by itself.
    struct Output<B> {
        before: B,
        lines: Sender<String>,
    }

    impl<B: Before> Write for Output<B> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let line = str::from_utf8(bytes).unwrap();
            (self.before)(line)?;
            let sent = self.lines.send(line.to_owned());
            sent.map_err(io::Error::other)?;
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn output<B: Before>(before: B) -> (Output<B>, Receiver<String>) {
        let (lines, written) = channel();
        (Output { before, lines }, written)
    }

    fn is_event(line: &str) -> bool {
        line.starts_with("{\"v\"")
    }

    /// The limit only turns a wait for ever into a failed test.
    fn wait<T>(receiver: &Receiver<T>) -> T {
        receiver.recv_timeout(Duration::from_secs(60)).unwrap()
    }

    /// The next write, which is one whole line.
    fn next(written: &Receiver<String>) -> Value {
        let line = wait(written);
        assert_eq!(line.find('\n'), Some(line.len() - 1));
        serde_json::from_str(&line).unwrap()
    }

    /// The kind and the `seq` of the next event.
    fn next_step(written: &Receiver<String>) -> (String, u64) {
        let event = next(written);
        let kind = event["kind"].as_str().unwrap().to_owned();
        (kind, event["seq"].as_u64().unwrap())
    }

    fn step(kind: &str, seq: u64) -> (String, u64) {
        (kind.to_owned(), seq)
    }

    fn topics(op: &str) -> String {
        json!({"op": op, "topics": ["config"]}).to_string()
    }

    const RESYNC: &str = r#"{"op": "resync", "topic": "config"}"#;

    fn command(n: u64, op: &str, body: Value) -> String {
        let id = format!("019b76da-a87b-7f5a-875c-{n:012x}");
        let key = format!("{n:064x}");
        let envelope = json!({"command_id": id, "idempotency_key": key, "body": body});
        json!({"op": op, "request": envelope}).to_string()
    }

    fn save(n: u64, keep: u64) -> String {
        let values = json!({"values": {"backups.keep": keep}});
        command(n, "config.save_draft", values)
    }

    /// Saves the value and gives the request that applies it.
    fn apply(engine: &Engine, n: u64, keep: u64) -> String {
        let saved = engine.dispatch(&save(2 * n, keep)).unwrap();
        let saved: Value = serde_json::from_str(&saved).unwrap();
        let body = json!({"draft_hash": saved["draft_hash"]});
        command(2 * n + 1, "config.apply", body)
    }

    /// An apply of a value outside the bounds: one delta and no commit.
    fn reject(engine: &Engine, n: u64) {
        engine.dispatch(&apply(engine, n, 2)).unwrap();
    }

    #[test]
    fn the_transport_calls_follow_one_subscription() {
        let temp = Temp::new("calls");
        // Slow enough that a call which does not wait for a write answers before it.
        let other = Temp::new("calls-other");
        let (output, written) = output(move |_| {
            other.start().unwrap();
            Ok(())
        });
        let session = temp.session(output, sync_channel(1).0);
        let events = &mut Events::new();
        let mut call = |line: &str| session.answer(line.as_bytes(), events);
        let done = |answer: Result<String, EngineError>| assert_eq!(answer.unwrap(), "null");
        let not_subscribed = |answer: Result<String, EngineError>| {
            assert!(matches!(answer, Err(EngineError::NotSubscribed)));
        };
        not_subscribed(call(RESYNC));
        done(call(&topics("unsubscribe")));
        done(call(&topics("subscribe")));
        assert_eq!(next_step(&written), step("snapshot", 0));
        done(call(RESYNC));
        assert_eq!(next_step(&written), step("snapshot", 0));
        // The second subscription takes the place of the first: each delta comes once.
        done(call(&topics("subscribe")));
        assert_eq!(next_step(&written), step("snapshot", 0));
        reject(&session.engine, 1);
        assert_eq!(next_step(&written), step("delta", 1));
        reject(&session.engine, 2);
        // What happened before the answer is written, and nothing follows it.
        done(call(&topics("unsubscribe")));
        let last = written.try_recv().unwrap();
        assert!(last.contains(r#""seq":2"#), "{last}");
        reject(&session.engine, 3);
        not_subscribed(call(RESYNC));
        done(call(&topics("subscribe")));
        assert_eq!(next_step(&written), step("snapshot", 3));
        done(call(&topics("unsubscribe")));
        assert!(written.try_recv().is_err());
    }

    #[test]
    fn a_subscription_that_fell_behind_goes_on_with_a_new_snapshot() {
        const MANY: u64 = 100;
        let temp = Temp::new("behind");
        let (open, gate) = channel::<()>();
        let (output, written) = output(move |_| {
            let _ = gate.recv();
            Ok(())
        });
        let session = temp.session(output, sync_channel(1).0);
        let events = &mut Events::new();
        let subscribe = topics("subscribe");
        session.answer(subscribe.as_bytes(), events).unwrap();
        // The output takes nothing, and the engine does not wait for it.
        for n in 1..=MANY {
            reject(&session.engine, n);
        }
        // The subscription has ended, and the snapshot comes all the same.
        assert_eq!(session.answer(RESYNC.as_bytes(), events).unwrap(), "null");
        drop(open);
        assert_eq!(next_step(&written), step("snapshot", 0));
        let mut seq = 0;
        let again = loop {
            let next = next_step(&written);
            if next.0 == "snapshot" {
                break next;
            }
            seq += 1;
            assert_eq!(next, step("delta", seq));
        };
        assert!(seq < MANY);
        assert_eq!(again, step("snapshot", MANY));
        // The new subscription is the one that the calls name.
        session.answer(RESYNC.as_bytes(), events).unwrap();
        assert_eq!(next_step(&written), step("snapshot", MANY));
        reject(&session.engine, MANY + 1);
        assert_eq!(next_step(&written), step("delta", MANY + 1));
        session.engine.shutdown().unwrap();
        join(events).unwrap();
        assert!(written.try_recv().is_err());
    }

    /// Gives its lines and then waits as long as the sender lives, as an open pipe does.
    struct Open(Cursor<String>, Receiver<()>);

    impl Read for Open {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let read = self.0.read(buffer)?;
            if read == 0 {
                let _ = self.1.recv();
            }
            Ok(read)
        }
    }

    /// Refuses the first event and takes everything else, also what comes later.
    fn refuses_one_event() -> (Output<impl Before>, Receiver<String>) {
        let mut refused = false;
        output(move |line| {
            if refused || !is_event(line) {
                return Ok(());
            }
            refused = true;
            Err(io::Error::other("closed"))
        })
    }

    #[test]
    fn an_event_that_cannot_be_written_ends_the_session_with_an_error() {
        for (more, is_open) in [(0, true), (0, false), (3, true), (3, false)] {
            let temp = Temp::new(&format!("refuses-{more}-{is_open}"));
            let (open, input) = channel();
            let _open = is_open.then_some(open);
            let lines = topics("subscribe") + "\n" + &"{}\n".repeat(more);
            let input = BufReader::new(Open(Cursor::new(lines), input));
            let (output, _written) = refuses_one_event();
            let (ended, end) = channel();
            let engine = temp.engine();
            thread::spawn(move || ended.send(serve(engine, input, output)));
            let message = "cannot write the output: closed";
            assert_eq!(wait(&end), Err(failed(message)), "{more} {is_open}");
            // The engine has ended.
            temp.engine();
        }
    }

    #[test]
    fn a_panic_while_an_event_is_written_is_a_failure() {
        let temp = Temp::new("panics");
        let input = Cursor::new(topics("subscribe"));
        let (output, _written) = output(|line| {
            assert!(!is_event(line), "on purpose");
            Ok(())
        });
        let ended = serve(temp.engine(), input, output);
        assert_eq!(ended, Err(failed("the thread of the events panicked")));
    }

    #[test]
    fn an_event_that_cannot_be_written_waits_for_no_room_and_nothing_follows_it() {
        let temp = Temp::new("no-room");
        let (output, written) = refuses_one_event();
        let (signals, queue) = sync_channel(1);
        // A line waits, and nobody takes it: the session is busy with `unsubscribe`.
        signals.send(Ok(Some(Vec::new()))).unwrap();
        let session = temp.session(output, signals);
        let (ended, end) = channel();
        thread::spawn(move || {
            let events = &mut Events::new();
            for op in ["subscribe", "unsubscribe"] {
                let answer = session.answer(topics(op).as_bytes(), events).unwrap();
                assert_eq!(answer, "null");
            }
            // The output would take a line again, but half an event can stand in it.
            ended.send([session.write("a".to_owned()), session.write("b".to_owned())])
        });
        let closed = || Err(failed("cannot write the output: closed"));
        assert_eq!(wait(&end), [closed(), closed()]);
        assert!(written.try_recv().is_err());
        assert_eq!(queue.try_iter().count(), 1);
    }

    #[test]
    fn an_event_that_cannot_be_written_ends_its_subscription() {
        let temp = Temp::new("ends");
        let session = temp.session(refuses_one_event().0, sync_channel(1).0);
        let events = &mut Events::new();
        let subscribe = topics("subscribe");
        session.answer(subscribe.as_bytes(), events).unwrap();
        join(events).unwrap_err();
        // The answer to one that fell behind is `null`: a new snapshot follows. Here none does.
        let answer = session.answer(RESYNC.as_bytes(), events);
        assert!(
            matches!(answer, Err(EngineError::NotSubscribed)),
            "{answer:?}"
        );
    }

    /// The lines that follow a LOAD are for the next engine. One that does not start answers none.
    #[test]
    fn a_load_ends_the_engine_and_the_next_one_goes_on() {
        let temp = Temp::new("load");
        let load = json!({"action": "LOAD", "session": "sample-day", "start_capital": "1.00",
            "runs": "SHIPPED"});
        let lines = [
            topics("subscribe"),
            command(1, "player.control", load),
            topics("unsubscribe"),
        ];
        for starts in [true, false] {
            let (engine, input) = (temp.engine(), Cursor::new(lines.join("\n")));
            let (output, written) = output(|_| Ok(()));
            let again = |restart: Restart| {
                let Restart::Load(load) = restart else {
                    panic!("{restart:?}");
                };
                assert_eq!(load.session, "sample-day");
                // The one before has let go of the data directory.
                starts.then(|| temp.start().unwrap()).ok_or(failed("why"))
            };
            let ended = super::serve(engine, again, input, output);
            let mut answers = written.try_iter().filter(|line| !is_event(line));
            assert_eq!(answers.next().unwrap(), "{\"answer\":null}\n");
            assert!(answers.next().unwrap().contains("command_id"));
            let more = if starts {
                vec!["{\"answer\":null}\n"]
            } else {
                Vec::new()
            };
            assert_eq!(answers.collect::<Vec<_>>(), more);
            assert_eq!(ended, starts.then_some(()).ok_or(failed("why")));
        }
        // It takes away what the last LOAD has left for it.
        temp.start().unwrap().shutdown().unwrap();
    }

    #[test]
    fn a_rebuild_holds_the_lock_until_its_last_line() {
        let temp = Temp::new("lock");
        temp.engine().shutdown().unwrap();
        let folder = temp.0.path().join("new");
        fs::create_dir(&folder).unwrap();
        let dir = DataDir::open(Some(temp.0.path())).unwrap();
        let (mut output, written) = output(move |_| {
            let taken = InstanceLock::take(&dir);
            assert!(matches!(taken, Err(InstanceError::AlreadyRunning)));
            Ok(())
        });
        rebuild_projections(temp.0.path(), &folder, &mut output).unwrap();
        assert_eq!(written.try_iter().count(), 1);
        InstanceLock::take(&temp.0).unwrap();
    }

    #[test]
    fn a_report_comes_after_the_removal_and_never_hides_a_result() {
        let temp = Temp::new("report");
        let file = temp.0.path().join("new.db");
        let rebuilt = |live: &[u8]| Rebuilt {
            file: file.clone(),
            tables: vec![TableHashes {
                table: "t".to_owned(),
                live: Some(PayloadHash::of(live)),
                rebuilt: Some(PayloadHash::of(b"a")),
            }],
        };
        let closed = |_: &str| Err(io::Error::other("closed"));

        fs::write(&file, "").unwrap();
        let removed = file.clone();
        let (mut open, written) = output(move |_| {
            assert!(!removed.exists());
            Ok(())
        });
        report(rebuilt(b"a"), &mut open).unwrap();
        assert_eq!(written.try_recv().unwrap(), "t: equal\n");
        // It is gone already, so it cannot be removed.
        let Err(Failure::Failed(message)) = report(rebuilt(b"a"), &mut open) else {
            panic!("a removal that failed is no error");
        };
        let start = format!("cannot remove \"{}\": ", file.display());
        assert!(message.starts_with(&start), "{message}");
        assert!(written.try_recv().is_err());

        fs::write(&file, "").unwrap();
        let ended = report(rebuilt(b"a"), &mut output(closed).0);
        assert_eq!(ended, Err(failed("cannot write the output: closed")));
        fs::write(&file, "").unwrap();
        let ended = report(rebuilt(b"b"), &mut output(closed).0);
        let message = format!(
            "the tables are not equal; the new file is kept: \"{}\"",
            file.display()
        );
        assert_eq!(ended, Err(failed(message)));
        assert!(file.exists());
    }

    /// An input that fails after its lines.
    struct Fails(Cursor<String>);

    impl Read for Fails {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            match self.0.read(buffer)? {
                0 => Err(io::Error::other("why")),
                read => Ok(read),
            }
        }
    }

    #[test]
    fn an_input_that_cannot_be_read_is_not_its_end() {
        let temp = Temp::new("fails");
        // The subscription is open when the input fails, and it does not keep the session.
        let lines = "x\n".to_owned() + &topics("subscribe") + "\n";
        let input = BufReader::new(Fails(Cursor::new(lines)));
        let (output, written) = output(|_| Ok(()));
        let (ended, end) = channel();
        let engine = temp.engine();
        thread::spawn(move || ended.send(serve(engine, input, output)));
        assert_eq!(wait(&end), Err(failed("cannot read the input: why")));
        assert_eq!(next(&written)["answer"]["reason_code"], "INVALID_SHAPE");
    }

    // Windows does not remove a file that is open.
    #[cfg(unix)]
    #[test]
    fn a_shutdown_that_reports_an_error_is_a_failure_and_the_first_to_be_named() {
        for (output_is_open, takes_events) in [(true, true), (true, false), (false, true)] {
            let temp = Temp::new(&format!("shutdown-{output_is_open}-{takes_events}"));
            let engine = temp.engine();
            // Without the lock file a second engine starts, and it takes the next number first.
            fs::remove_file(temp.0.instance_lock()).unwrap();
            let other = temp.engine();
            other.dispatch(&apply(&other, 1, 15)).unwrap();
            let input = Cursor::new(apply(&engine, 2, 16) + "\n" + &topics("subscribe"));
            let (output, written) = output(move |line| {
                let is_taken = takes_events || !is_event(line);
                is_taken.then_some(()).ok_or(io::Error::other("closed"))
            });
            let _written = output_is_open.then_some(written);
            let ended = serve(engine, input, output);
            let cause = "the journal commit failed: UNIQUE constraint failed: journal.seq";
            assert_eq!(ended, Err(failed(cause)));
        }
    }

    #[test]
    fn a_session_ends_only_when_its_last_event_is_written() {
        // Either of the two lines can come first. Nearly always it is the answer.
        for round in 0..100 {
            let temp = Temp::new(&format!("late-{round}"));
            let (engine, input) = (temp.engine(), Cursor::new(topics("subscribe")));
            let mut answered = false;
            let (output, written) = output(move |line| {
                // An event after the answer is taken only when the engine has ended for a while:
                // another one starts and ends first.
                while answered && is_event(line) && temp.start().is_err() {
                    thread::yield_now();
                }
                answered = true;
                Ok(())
            });
            serve(engine, input, output).unwrap();
            let lines: Vec<String> = written.try_iter().collect();
            assert_eq!(lines.len(), 2, "{lines:?}");
            if is_event(&lines[1]) {
                return;
            }
        }
        panic!("the answer never came first");
    }

    #[test]
    fn a_request_without_an_answer_is_an_error_line() {
        let temp = Temp::new("stopped");
        let engine = temp.engine();
        engine.shutdown().unwrap();
        let input = Cursor::new(r#"{"op": "system.version", "request": {}}"#.to_owned());
        let (output, written) = output(|_| Ok(()));
        serve(engine, input, output).unwrap();
        let text = "the engine has stopped, and the request is not confirmed";
        assert_eq!(next(&written), json!({"error": text}));
    }
}

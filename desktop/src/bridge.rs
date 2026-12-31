//! The bridge between the page and the engine: one command for each operation of 19 and for each of
//! the transport calls of §5. It holds no business logic (REQ-API-010): the engine checks the
//! session and the body and answers, and the messages of a topic go on as they come, as long as the
//! page reads them (`pages`).
//!
//! Tauri calls a handler on the thread of the window, and the engine can wait for a commit before
//! it answers. So a handler only queues the call, and one thread of the bridge makes the calls in
//! the order in which they came. Until the engine runs, `Starting` answers in its place and at once.
//!
//! The calls that check a password or a code go on to a second thread, and those that change the
//! sign-in to a third one. They can wait for the secret store of the computer. A kill switch, a halt
//! or a sign-out must not wait behind them, and no sign-in behind a change (21 §2).
//!
//! The calls of the planned stop wait behind nothing, each on a thread of its own. A call before
//! them can wait for a journal that hangs, and "Quit anyway" ends the app all the same (08 §Platform
//! mode). A preview has such a thread too, because it replays whole days before it answers.

mod pages;

use crate::start_screen::Quit;
use api::envelope::{Refusal, read_request};
use api::ops::OPERATIONS;
use api::ops::transport::{OneTopic, Topic, TopicCall, TopicList};
use api::types::text::NoFields;
use pages::{Pages, ToPage};
use runtime::engine::{Clock, Engine, EngineError, Starting, SubscriberId, Subscription};
use runtime::owner::store::StoreError;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::mpsc::{Sender, SyncSender, TrySendError, channel, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::thread::{self, JoinHandle};
use tauri::ipc::{
    Invoke, InvokeBody, InvokeMessage, InvokeResolver, InvokeResponseBody, JavaScriptChannelId,
};
use tauri::webview::PageLoadEvent;
use tauri::{Builder, Runtime};

/// What the bridge calls: the engine handle. Only the tests put something else in its place.
pub trait Backend: Send + Sync + 'static {
    fn dispatch(&self, request: &str) -> Result<String, EngineError>;
    /// How many halts there have been, for `dispatch_since`.
    fn halts(&self) -> u64;
    /// The same as `dispatch` for a request that came when there had been this many halts.
    fn dispatch_since(&self, request: &str, halts: u64) -> Result<String, EngineError>;
    fn refuse(&self, call: &str, refusal: Refusal) -> EngineError;
    fn subscribe(&self, topic: Topic) -> Result<Subscription, EngineError>;
    fn unsubscribe(&self, id: SubscriberId) -> Result<(), EngineError>;
    fn resync(&self, id: Option<SubscriberId>) -> Result<(), EngineError>;
}

impl Backend for Engine {
    fn dispatch(&self, request: &str) -> Result<String, EngineError> {
        Engine::dispatch(self, request)
    }

    fn halts(&self) -> u64 {
        Engine::halts(self)
    }

    fn dispatch_since(&self, request: &str, halts: u64) -> Result<String, EngineError> {
        Engine::dispatch_since(self, request, halts)
    }

    fn refuse(&self, call: &str, refusal: Refusal) -> EngineError {
        Engine::refuse(self, call, refusal)
    }

    fn subscribe(&self, topic: Topic) -> Result<Subscription, EngineError> {
        Engine::subscribe(self, topic)
    }

    fn unsubscribe(&self, id: SubscriberId) -> Result<(), EngineError> {
        Engine::unsubscribe(self, id)
    }

    fn resync(&self, id: Option<SubscriberId>) -> Result<(), EngineError> {
        Engine::resync(self, id)
    }
}

/// The place of the engine until it runs. There is no topic then: only `unsubscribe` and
/// `heartbeat`, which do nothing for a page without one, are answered as always.
impl Backend for Starting {
    fn dispatch(&self, request: &str) -> Result<String, EngineError> {
        Starting::dispatch(self, request)
    }

    fn halts(&self) -> u64 {
        0
    }

    fn dispatch_since(&self, request: &str, _: u64) -> Result<String, EngineError> {
        Starting::dispatch(self, request)
    }

    fn refuse(&self, call: &str, refusal: Refusal) -> EngineError {
        Starting::refuse(call, refusal)
    }

    fn subscribe(&self, _: Topic) -> Result<Subscription, EngineError> {
        Err(Starting::not_ready())
    }

    fn unsubscribe(&self, _: SubscriberId) -> Result<(), EngineError> {
        Err(Starting::not_ready())
    }

    fn resync(&self, _: Option<SubscriberId>) -> Result<(), EngineError> {
        Err(Starting::not_ready())
    }
}

/// Work for the thread of the bridge.
type Job = Box<dyn FnOnce(&mut Worker) + Send>;

/// The operations that can check a password or a code, or write to the secret store: those whose
/// body has a field for one, which a test compares. Signing out does neither.
const ENTRIES: [&str; 11] = [
    "owner.create",
    "owner.confirm_recovery_code",
    "owner.set_password",
    "owner.recover",
    "owner.new_recovery_code",
    "session.login",
    "config.apply",
    "config.rollback",
    "safety.resume",
    "studio.restore",
    "orders.owner_resolution",
];

/// The operations that are answered each on a thread of its own: those of the planned stop, and the
/// preview, which replays whole days. The kill switch waits for none of them.
const ASIDE: [&str; 4] = [
    "system.shutdown",
    "system.restart",
    "system.answer_stop",
    "studio.preview",
];

/// Those of `ENTRIES` that write to the secret store. The rest is judged by what is in memory.
const CHANGES: &str = "owner.";

/// How many entries can wait behind the one that is being checked. The page sends one at a time, so
/// more of them say that the store does not answer.
const WAITING: usize = 4;

/// A call for the second or the third thread.
struct Entry {
    engine: Arc<dyn Backend>,
    request: String,
    /// The number of halts when the call came.
    halts: u64,
    reply: Box<dyn FnOnce(Result<String, Value>) + Send>,
}

/// The handle of the bridge. Its thread and its subscriptions end when the last clone is dropped.
#[derive(Clone)]
pub struct Bridge {
    jobs: Sender<Job>,
    pages: Arc<Pages>,
    /// What answers while the engine starts. It is gone from the end of the start on.
    early: Weak<dyn Backend>,
    /// What answers from then on, to ask it for the halts when a call comes.
    running: Arc<OnceLock<Weak<dyn Backend>>>,
    /// What ends the app where the engine did not start.
    quit: Quit,
}

impl Bridge {
    /// `clock` counts the seconds in which a page is silent.
    pub fn new(engine: Arc<dyn Backend>, clock: Arc<dyn Clock>) -> Self {
        Self::with(clock, Weak::<Starting>::new(), || Ok(engine))
    }

    /// A bridge without an engine: every call is rejected with `why`, which the start screen shows.
    pub fn unavailable(why: String, clock: Arc<dyn Clock>) -> Self {
        Self::with(clock, Weak::<Starting>::new(), || Err(why))
    }

    /// The thread of the bridge makes the start first. A call that comes before its end gets the
    /// answer of `early` at once (19 §4).
    pub fn starting(
        clock: Arc<dyn Clock>,
        early: Arc<dyn Backend>,
        start: impl FnOnce() -> Result<Arc<dyn Backend>, String> + Send + 'static,
    ) -> Self {
        Self::with(clock, Arc::downgrade(&early), move || {
            // It goes with the end of the start, also when that one panics.
            let _early = early;
            start()
        })
    }

    fn with(
        clock: Arc<dyn Clock>,
        early: Weak<dyn Backend>,
        start: impl FnOnce() -> Result<Arc<dyn Backend>, String> + Send + 'static,
    ) -> Self {
        let (jobs, queue) = channel::<Job>();
        let pages = Pages::start(clock);
        let reading = Arc::clone(&pages);
        let running = Arc::new(OnceLock::new());
        let runs = Arc::clone(&running);
        let quit = Quit::default();
        let ends = quit.clone();
        thread::spawn(move || {
            let engine = start();
            if let Ok(engine) = &engine {
                let _ = runs.set(Arc::downgrade(engine));
            }
            let mut worker = Worker::new(engine, &reading);
            worker.quit = ends;
            for job in queue {
                job(&mut worker);
            }
        });
        Self {
            jobs,
            pages,
            early,
            running,
            quit,
        }
    }

    /// What ends the app where the engine did not start: a Quit of the page ends the process at once there.
    pub fn ends_with(&self, end: impl Fn() + Send + Sync + 'static) {
        self.quit.set(end);
    }

    /// Registers the handlers, and ends the subscriptions of a page that is loaded again.
    pub fn attach<R: Runtime>(&self, builder: Builder<R>) -> Builder<R> {
        let (calls, loads) = (self.clone(), self.clone());
        builder
            .invoke_handler(move |invoke| calls.handle(invoke))
            .on_page_load(move |webview, page| {
                if page.event() == PageLoadEvent::Started {
                    loads.end(webview.label());
                }
            })
    }

    /// Ends the subscriptions of the page in this window, which is gone.
    pub fn end(&self, window: &str) {
        let window = window.to_owned();
        self.queue(move |worker| worker.stop_all(&window));
    }

    fn queue(&self, job: impl FnOnce(&mut Worker) + Send + 'static) {
        // The thread lives as long as this handle, unless a job has panicked. Then the job is dropped,
        // and with it the reply, which rejects the call.
        let _ = self.jobs.send(Box::new(job));
    }

    /// `false` says that there is no such command. The capability check of Tauri comes before.
    fn handle<R: Runtime>(&self, invoke: Invoke<R>) -> bool {
        let Some(command) = Command::of(invoke.message.command()) else {
            return false;
        };
        let Invoke {
            message, resolver, ..
        } = invoke;
        let mut reply = Reply(Some(resolver));
        // At once, because the page makes no second call before the answer, and the calls before
        // this one can take longer than it may be silent.
        if is_heartbeat(command, message.payload())
            && self.pages.hear(message.webview_ref().label())
        {
            reply.send(Ok("null".to_owned()));
            return true;
        }
        if let Some(early) = self.early.upgrade() {
            reply.send(Worker::new(Ok(early), &self.pages).answer(command, &message));
            return true;
        }
        let running = self.running.get().and_then(Weak::upgrade);
        if let Some(engine) = running.clone().filter(|_| ASIDE.contains(&command.name())) {
            let mut one = Worker::new(Ok(engine), &self.pages);
            // Nobody waits for its end. A call that gets no thread is rejected.
            let answer = move || reply.send(one.answer(command, &message));
            let _ = thread::Builder::new().spawn(answer);
            return true;
        }
        // Now, because a halt can come while this call waits for the calls before it.
        let halts = running.map(|engine| engine.halts());
        self.queue(move |worker| match worker.entry(command, &message) {
            Some((engine, request)) => {
                let halts = halts.unwrap_or_else(|| engine.halts());
                worker.hand_on(engine, command, request, halts, reply);
            }
            None => reply.send(worker.answer(command, &message)),
        });
        true
    }
}

/// Where the answer of one call goes. A call that is dropped without one is rejected, or its page
/// would wait for ever.
struct Reply<R: Runtime>(Option<InvokeResolver<R>>);

impl<R: Runtime> Reply<R> {
    fn send(&mut self, answer: Result<String, Value>) {
        let Some(page) = self.0.take() else { return };
        match answer {
            Ok(answer) => page.resolve(InvokeResponseBody::Json(answer)),
            Err(why) => page.reject(why),
        }
    }
}

impl<R: Runtime> Drop for Reply<R> {
    fn drop(&mut self) {
        let why = "the bridge has stopped, and the request is not confirmed";
        self.send(Err(why.into()));
    }
}

#[derive(Clone, Copy)]
enum Command {
    /// An operation of the contract, by its name.
    Operation(&'static str),
    Subscribe,
    Unsubscribe,
    Resync,
    Heartbeat,
}

impl Command {
    fn of(name: &str) -> Option<Self> {
        Some(match name {
            "subscribe" => Self::Subscribe,
            "unsubscribe" => Self::Unsubscribe,
            "resync" => Self::Resync,
            "heartbeat" => Self::Heartbeat,
            // Tauri takes no dot in a name.
            _ => {
                let mut operations = OPERATIONS.iter();
                let operation = operations.find(|one| one.name.replace('.', "_") == name)?;
                Self::Operation(operation.name)
            }
        })
    }

    /// The name that the engine knows it by.
    fn name(self) -> &'static str {
        match self {
            Self::Operation(name) => name,
            Self::Subscribe => "subscribe",
            Self::Unsubscribe => "unsubscribe",
            Self::Resync => "resync",
            Self::Heartbeat => "heartbeat",
        }
    }
}

/// The arguments of a call: `request`, and for `subscribe` also `channel`.
fn arguments(command: Command, body: &InvokeBody) -> Result<(Value, Option<Value>), Refusal> {
    let InvokeBody::Json(Value::Object(fields)) = body else {
        return Err(Refusal::invalid_shape("request", "not a JSON object"));
    };
    let mut fields = fields.clone();
    let request = fields.remove("request");
    let request = request.ok_or_else(|| Refusal::invalid_shape("request", "missing"))?;
    let channel = match command {
        Command::Subscribe => fields.remove("channel"),
        _ => None,
    };
    match fields.keys().next() {
        Some(unknown) => Err(Refusal::invalid_shape(unknown, "unknown field")),
        None => Ok((request, channel)),
    }
}

fn is_heartbeat(command: Command, body: &InvokeBody) -> bool {
    let read = |(request, _)| read_request(request);
    matches!(command, Command::Heartbeat)
        && matches!(
            arguments(command, body).and_then(read),
            Ok(TopicCall::Heartbeat(NoFields {}))
        )
}

/// What the thread of the bridge owns.
struct Worker {
    engine: Result<Arc<dyn Backend>, String>,
    /// The one subscription to each topic, by the label of the window and the topic.
    topics: BTreeMap<(String, Topic), Forwarder>,
    pages: Arc<Pages>,
    /// The ways to the second and the third thread, `None` until the first entry for it. Nobody waits
    /// for the end of these threads: the store can hold them for as long as it likes.
    entries: Option<SyncSender<Entry>>,
    changes: Option<SyncSender<Entry>>,
    quit: Quit,
}

/// The thread that hands the messages of one subscription to its page.
struct Forwarder {
    /// The subscription it follows, `None` once the bridge has ended it.
    current: Arc<Mutex<Option<SubscriberId>>>,
    thread: JoinHandle<()>,
}

impl Worker {
    fn new(engine: Result<Arc<dyn Backend>, String>, pages: &Arc<Pages>) -> Self {
        Self {
            engine,
            topics: BTreeMap::new(),
            pages: Arc::clone(pages),
            entries: None,
            changes: None,
            quit: Quit::default(),
        }
    }

    /// The engine and the request, when this call belongs on one of the other threads. One with wrong
    /// arguments is refused here and at once.
    fn entry<R: Runtime>(
        &self,
        command: Command,
        message: &InvokeMessage<R>,
    ) -> Option<(Arc<dyn Backend>, Value)> {
        let is_entry = ENTRIES.contains(&command.name());
        let engine = self.engine.as_ref().ok().filter(|_| is_entry)?;
        let (request, _) = arguments(command, message.payload()).ok()?;
        Some((Arc::clone(engine), request))
    }

    fn hand_on<R: Runtime>(
        &mut self,
        engine: Arc<dyn Backend>,
        command: Command,
        request: Value,
        halts: u64,
        mut reply: Reply<R>,
    ) {
        let entry = Entry {
            request: json!({"op": command.name(), "request": request}).to_string(),
            halts,
            engine,
            reply: Box::new(move |answer| reply.send(answer)),
        };
        let way = match command.name().starts_with(CHANGES) {
            true => &mut self.changes,
            false => &mut self.entries,
        };
        let entries = way.get_or_insert_with(|| {
            let (entries, queue) = sync_channel::<Entry>(WAITING);
            thread::spawn(move || {
                for entry in queue {
                    let done = entry.engine.dispatch_since(&entry.request, entry.halts);
                    (entry.reply)(told(done));
                }
            });
            entries
        });
        // Without the thread the entry is dropped, and with it the reply, which rejects the call.
        if let Err(TrySendError::Full(entry)) = entries.try_send(entry) {
            let refused = entry
                .engine
                .refuse(command.name(), StoreError::NoAnswer.into());
            (entry.reply)(told(Err(refused)));
        }
    }

    /// The answer as JSON, a refusal among them, or why there is none: a text, or `StartFailure`
    /// when the engine did not start.
    fn answer<R: Runtime>(
        &mut self,
        command: Command,
        message: &InvokeMessage<R>,
    ) -> Result<String, Value> {
        let engine = self.engine.as_ref();
        let engine = engine.map_err(|why| self.quit.rejects(command.name(), why))?;
        let engine = Arc::clone(engine);
        told(self.call(&engine, command, message))
    }

    fn call<R: Runtime>(
        &mut self,
        engine: &Arc<dyn Backend>,
        command: Command,
        message: &InvokeMessage<R>,
    ) -> Result<String, EngineError> {
        let refuse = |refusal| engine.refuse(command.name(), refusal);
        let (request, channel) = arguments(command, message.payload()).map_err(refuse)?;
        if let Command::Operation(operation) = command {
            return engine.dispatch(&json!({"op": operation, "request": request}).to_string());
        }
        let window = message.webview_ref().label();
        match (command, read_request(request).map_err(refuse)?) {
            (Command::Subscribe, TopicCall::Subscribe(TopicList { topics })) => {
                let channel = channel.as_ref().and_then(Value::as_str);
                let Some(Ok(channel)) = channel.map(str::parse::<JavaScriptChannelId>) else {
                    return Err(refuse(Refusal::invalid_shape("channel", "not a channel")));
                };
                // One for all topics of the call: the page puts its messages in the order in which
                // this one counted them.
                let page = channel.channel_on(message.webview());
                let to_page: ToPage =
                    Arc::new(move |event| page.send(InvokeResponseBody::Json(event)).is_ok());
                self.subscribe(engine, window, topics, &to_page)?;
            }
            (Command::Unsubscribe, TopicCall::Unsubscribe(TopicList { topics })) => {
                for topic in topics {
                    self.stop(&(window.to_owned(), topic))?;
                }
            }
            (Command::Resync, TopicCall::Resync(OneTopic { topic })) => {
                let followed = self.topics.get(&(window.to_owned(), topic));
                let id = followed.and_then(|forwarder| *locked(&forwarder.current));
                match engine.resync(id) {
                    // It has fallen behind, and its thread starts a new one with a snapshot.
                    Err(EngineError::NotSubscribed) if id.is_some() => {}
                    result => result?,
                }
            }
            (Command::Heartbeat, TopicCall::Heartbeat(NoFields {})) => {
                if self.pages.is_silent(window) {
                    self.begin_again(engine, window)?;
                }
            }
            _ => {
                let refusal = Refusal::invalid_shape("op", "not the call of this command");
                return Err(refuse(refusal));
            }
        }
        Ok("null".to_owned())
    }

    /// Each new subscription takes the place of the one that the window had to the same topic.
    fn subscribe(
        &mut self,
        engine: &Arc<dyn Backend>,
        window: &str,
        topics: Vec<Topic>,
        to_page: &ToPage,
    ) -> Result<(), EngineError> {
        let subscribe = |topic| engine.subscribe(topic);
        let new = Subscription::to_each(topics, subscribe, |id| engine.unsubscribe(id))?;
        for (topic, subscription) in new {
            let of_window = (window.to_owned(), topic.clone());
            self.stop(&of_window)?;
            self.pages.add(window, topic.clone(), Arc::clone(to_page));
            let current = Arc::new(Mutex::new(Some(subscription.id)));
            let (engine, followed) = (Arc::clone(engine), Arc::clone(&current));
            let (pages, to_page) = (Arc::clone(&self.pages), Arc::clone(to_page));
            let label = window.to_owned();
            let thread = thread::spawn(move || {
                // What a silent page misses is not sent later: its topics begin again.
                let send = |event| !pages.takes(&label, &topic) || to_page(event);
                let subscribe = || engine.subscribe(topic.clone());
                let unsubscribe = |id| engine.unsubscribe(id);
                if subscription.follow(&followed, send, subscribe, unsubscribe) {
                    pages.end(&label, &topic);
                }
            });
            let forwarder = Forwarder { current, thread };
            self.topics.insert(of_window, forwarder);
        }
        Ok(())
    }

    /// For a silent page that answers. The old subscriptions end first, while it still counts as
    /// silent, so no message from before comes after the new snapshots.
    fn begin_again(&mut self, engine: &Arc<dyn Backend>, window: &str) -> Result<(), EngineError> {
        let topics = self.pages.topics(window);
        self.stop_all(window);
        for (topic, to_page) in topics {
            let begun = self.subscribe(engine, window, vec![topic], &to_page);
            begun.map_err(|error| match error {
                // The page has made this call and no other.
                EngineError::Refused(refusal) => {
                    refusal.for_operation(Command::Heartbeat.name()).into()
                }
                error => error,
            })?;
        }
        Ok(())
    }

    /// Ends every subscription of the window.
    fn stop_all(&mut self, window: &str) {
        let topics = self.topics.keys().filter(|(of, _)| of == window);
        for topic in topics.cloned().collect::<Vec<_>>() {
            // It fails only when the engine has stopped, and then nothing is left to end.
            let _ = self.stop(&topic);
        }
    }

    /// When it returns, the messages that waited are sent, no other follows and the thread is gone.
    fn stop(&mut self, topic: &(String, Topic)) -> Result<(), EngineError> {
        let (Some(forwarder), Ok(engine)) = (self.topics.remove(topic), &self.engine) else {
            return Ok(());
        };
        let id = locked(&forwarder.current).take();
        // An error says that the engine has stopped, and then the messages have ended too.
        let ended = id.map_or(Ok(()), |id| engine.unsubscribe(id));
        let _ = forwarder.thread.join();
        self.pages.remove(&topic.0, &topic.1);
        ended
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        while let Some(topic) = self.topics.keys().next().cloned() {
            let _ = self.stop(&topic);
        }
    }
}

/// What the page gets: a refusal is an answer too.
fn told(answered: Result<String, EngineError>) -> Result<String, Value> {
    let answered = match answered {
        Err(EngineError::Refused(refusal)) => written(&refusal),
        answered => answered,
    };
    answered.map_err(|error| error.to_string().into())
}

fn written(refusal: &Refusal) -> Result<String, EngineError> {
    serde_json::to_string(refusal).map_err(EngineError::NotWritten)
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the mock window of `tests/contract.rs` cannot show: its page takes every message.
#[cfg(test)]
mod tests {
    use super::*;
    use runtime::contract_suite::OWNER;
    use runtime::engine::{DataDir, RandomIds, SystemClock};
    use runtime::memory_store::MemoryStore;
    use std::fs;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Receiver;
    use std::time::Duration;

    fn pages() -> Arc<Pages> {
        Pages::start(Arc::new(SystemClock::start()))
    }

    /// A worker on a real engine with an open session, whose data directory is removed at the end.
    fn worker(test: &str) -> (Worker, Arc<Engine>, DataDir) {
        let name = format!("intellect-bridge-unit-{}-{test}", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        let dir = DataDir::open(Some(&path)).unwrap();
        let (clock, store) = (Arc::new(SystemClock::start()), MemoryStore::default());
        let engine = Engine::start(&dir, clock, Box::new(RandomIds), Arc::new(store));
        let engine = Arc::new(engine.unwrap());
        engine.dispatch(OWNER).unwrap();
        let worker = Worker::new(Ok(engine.clone()), &pages());
        (worker, engine, dir)
    }

    fn remove(engine: &Engine, dir: &DataDir) {
        engine.shutdown().unwrap();
        fs::remove_dir_all(dir.path()).unwrap();
    }

    /// Subscribes the topic `config`.
    fn subscribe(
        worker: &mut Worker,
        window: &str,
        send: impl Fn(String) -> bool + Send + Sync + 'static,
    ) {
        let engine = worker.engine.clone().unwrap();
        let (topics, to_page): (_, ToPage) = (vec![Topic::Config], Arc::new(send));
        worker.subscribe(&engine, window, topics, &to_page).unwrap();
    }

    fn config(window: &str) -> (String, Topic) {
        (window.to_owned(), Topic::Config)
    }

    /// The limit only turns a thread that runs for ever into a failed test.
    fn assert_ends(forwarder: &Forwarder) {
        for _ in 0..1_000 {
            if forwarder.thread.is_finished() {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("the thread still runs");
    }

    /// The engine, which also writes down the subscriptions it was asked to end.
    struct Ended(Arc<Engine>, Arc<Mutex<Vec<SubscriberId>>>);

    impl Backend for Ended {
        fn dispatch(&self, request: &str) -> Result<String, EngineError> {
            self.0.dispatch(request)
        }

        fn halts(&self) -> u64 {
            self.0.halts()
        }

        fn dispatch_since(&self, request: &str, halts: u64) -> Result<String, EngineError> {
            self.0.dispatch_since(request, halts)
        }

        fn refuse(&self, call: &str, refusal: Refusal) -> EngineError {
            self.0.refuse(call, refusal)
        }

        fn subscribe(&self, topic: Topic) -> Result<Subscription, EngineError> {
            self.0.subscribe(topic)
        }

        fn unsubscribe(&self, id: SubscriberId) -> Result<(), EngineError> {
            locked(&self.1).push(id);
            self.0.unsubscribe(id)
        }

        fn resync(&self, id: Option<SubscriberId>) -> Result<(), EngineError> {
            self.0.resync(id)
        }
    }

    #[test]
    fn a_page_that_takes_no_more_ends_its_subscription() {
        let (mut worker, engine, dir) = worker("takes-no-more");
        let ended = Arc::new(Mutex::new(Vec::new()));
        worker.engine = Ok(Arc::new(Ended(engine.clone(), ended.clone())));
        let (sent, messages) = channel();
        let (open, gate) = channel::<()>();
        let gate = Mutex::new(gate);
        subscribe(&mut worker, "main", move |message| {
            sent.send(message).unwrap();
            let _ = locked(&gate).recv_timeout(Duration::from_secs(60));
            false
        });
        messages.recv_timeout(Duration::from_secs(60)).unwrap();
        let forwarder = &worker.topics[&config("main")];
        let id = locked(&forwarder.current).unwrap();
        drop(open);
        assert_ends(forwarder);
        assert_eq!(*locked(&forwarder.current), None);
        assert_eq!(*locked(&ended), [id]);
        remove(&engine, &dir);
    }

    /// The engine, whose subscriptions after the first are announced and wait for the gate.
    struct Slow {
        engine: Arc<Engine>,
        subscribed: AtomicBool,
        asked: Sender<()>,
        gate: Mutex<Receiver<()>>,
    }

    impl Backend for Slow {
        fn dispatch(&self, request: &str) -> Result<String, EngineError> {
            self.engine.dispatch(request)
        }

        fn halts(&self) -> u64 {
            self.engine.halts()
        }

        fn dispatch_since(&self, request: &str, halts: u64) -> Result<String, EngineError> {
            self.engine.dispatch_since(request, halts)
        }

        fn refuse(&self, call: &str, refusal: Refusal) -> EngineError {
            self.engine.refuse(call, refusal)
        }

        fn subscribe(&self, topic: Topic) -> Result<Subscription, EngineError> {
            if self.subscribed.swap(true, Ordering::SeqCst) {
                self.asked.send(()).unwrap();
                let _ = locked(&self.gate).recv_timeout(Duration::from_secs(60));
            }
            self.engine.subscribe(topic)
        }

        fn unsubscribe(&self, id: SubscriberId) -> Result<(), EngineError> {
            self.engine.unsubscribe(id)
        }

        fn resync(&self, id: Option<SubscriberId>) -> Result<(), EngineError> {
            self.engine.resync(id)
        }
    }

    /// The end of a subscription meets the moment in which its thread asks for a new one.
    #[test]
    fn a_subscription_that_is_being_renewed_ends_too() {
        let (mut worker, engine, dir) = worker("renewed");
        let (asked, asks) = channel();
        let (open, gate) = channel::<()>();
        worker.engine = Ok(Arc::new(Slow {
            engine: engine.clone(),
            subscribed: AtomicBool::new(false),
            asked,
            gate: Mutex::new(gate),
        }));
        subscribe(&mut worker, "main", |_| true);
        let id = locked(&worker.topics[&config("main")].current).unwrap();
        engine.unsubscribe(id).unwrap();
        asks.recv_timeout(Duration::from_secs(60)).unwrap();
        let (done, stopped) = channel();
        thread::spawn(move || {
            worker.stop(&config("main")).unwrap();
            done.send(()).unwrap();
        });
        // Time to take the old id, which must not be possible now.
        thread::sleep(Duration::from_millis(100));
        drop(open);
        stopped.recv_timeout(Duration::from_secs(10)).unwrap();
        remove(&engine, &dir);
    }

    /// Off the list it would count as one that reads, and what has waited for it would come after
    /// the new snapshots.
    #[test]
    fn a_silent_page_stays_on_the_list_until_its_thread_has_ended() {
        let (mut worker, engine, dir) = worker("silent-ends");
        let (sent, messages) = channel();
        let (open, gate) = channel::<()>();
        let gate = Mutex::new(gate);
        subscribe(&mut worker, "main", move |message| {
            sent.send(message).unwrap();
            let _ = locked(&gate).recv_timeout(Duration::from_secs(60));
            true
        });
        messages.recv_timeout(Duration::from_secs(60)).unwrap();
        worker.pages.end("main", &Topic::Config);
        let id = *locked(&worker.topics[&config("main")].current);
        engine.resync(id).unwrap();
        let (done, stopped) = channel();
        thread::spawn(move || {
            worker.stop(&config("main")).unwrap();
            done.send(()).unwrap();
        });
        // Time to take the page off the list, which must not be possible now.
        thread::sleep(Duration::from_millis(100));
        drop(open);
        stopped.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(messages.try_recv().is_err(), "the page got a snapshot more");
        remove(&engine, &dir);
    }

    #[test]
    fn a_thread_ends_with_the_engine_and_with_the_bridge() {
        let (mut first, engine, dir) = worker("ends");
        let market = || vec![Topic::Quotes("SPX".to_owned()), Topic::Config];
        let to_page: ToPage = Arc::new(|_| true);
        let backend = first.engine.clone().unwrap();
        let begun = first.subscribe(&backend, "main", market(), &to_page);
        begun.unwrap();
        drop(backend);
        subscribe(&mut first, "other", |_| true);
        // The engine, the test and the three threads.
        assert_eq!(Arc::strong_count(&engine), 5);
        // On a thread of its own, so that an end that never comes fails the test.
        let (done, dropped) = channel();
        thread::spawn(move || {
            drop(first);
            done.send(())
        });
        dropped.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(Arc::strong_count(&engine), 1);

        let mut second = Worker::new(Ok(engine.clone()), &pages());
        let backend = second.engine.clone().unwrap();
        let begun = second.subscribe(&backend, "main", market(), &to_page);
        begun.unwrap();
        engine.shutdown().unwrap();
        assert_eq!(second.topics.len(), 2);
        second.topics.values().for_each(assert_ends);
        let stopped = second.stop(&config("main"));
        assert!(matches!(stopped, Err(EngineError::Stopped)));
        // What is left goes all the same.
        second.stop_all("main");
        assert!(second.topics.is_empty());
        remove(&engine, &dir);
    }
}

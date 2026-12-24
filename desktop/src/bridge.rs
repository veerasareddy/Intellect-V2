//! The bridge between the page and the engine: the seven commands of 19, the four operations and
//! the three transport calls of §5. It holds no business logic (REQ-API-010): a body is checked
//! with the types of `api`, the engine answers, and the messages of a topic go on as they come.
//!
//! Tauri calls a handler on the thread of the window, and the engine can wait for a commit before
//! it answers. So a handler only queues the call, and one thread of the bridge makes the calls in
//! the order in which they came.

use api::envelope::{CommandEnvelope, Refusal, read_request};
use api::ops::config::{ConfigApply, ConfigSaveDraft, ConfigSectionRequest};
use api::ops::system::SystemVersionRequest;
use api::ops::transport::{OneTopic, Topic, TopicCall, TopicList};
use runtime::engine::{Engine, EngineError, SubscriberId, Subscription};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use tauri::ipc::{
    Invoke, InvokeBody, InvokeMessage, InvokeResolver, InvokeResponseBody, JavaScriptChannelId,
};
use tauri::webview::PageLoadEvent;
use tauri::{Builder, Runtime};

/// What the bridge calls: the engine handle. Only the tests put something else in its place.
pub trait Backend: Send + Sync + 'static {
    fn dispatch(&self, request: &str) -> Result<String, EngineError>;
    fn subscribe(&self, topic: Topic) -> Result<Subscription, EngineError>;
    fn unsubscribe(&self, id: SubscriberId) -> Result<(), EngineError>;
    fn resync(&self, id: SubscriberId) -> Result<(), EngineError>;
}

impl Backend for Engine {
    fn dispatch(&self, request: &str) -> Result<String, EngineError> {
        Engine::dispatch(self, request)
    }

    fn subscribe(&self, topic: Topic) -> Result<Subscription, EngineError> {
        Engine::subscribe(self, topic)
    }

    fn unsubscribe(&self, id: SubscriberId) -> Result<(), EngineError> {
        Engine::unsubscribe(self, id)
    }

    fn resync(&self, id: SubscriberId) -> Result<(), EngineError> {
        Engine::resync(self, id)
    }
}

/// Work for the thread of the bridge.
type Job = Box<dyn FnOnce(&mut Worker) + Send>;

/// The handle of the bridge. Its thread and its subscriptions end when the last clone is dropped.
#[derive(Clone)]
pub struct Bridge {
    jobs: Sender<Job>,
}

impl Bridge {
    pub fn new(engine: Arc<dyn Backend>) -> Self {
        Self::start(Ok(engine))
    }

    /// A bridge without an engine: every call is rejected with `why`, which the start screen shows.
    pub fn unavailable(why: String) -> Self {
        Self::start(Err(why))
    }

    fn start(engine: Result<Arc<dyn Backend>, String>) -> Self {
        let (jobs, queue) = channel::<Job>();
        thread::spawn(move || {
            let mut worker = Worker {
                engine,
                topics: BTreeMap::new(),
            };
            for job in queue {
                job(&mut worker);
            }
        });
        Self { jobs }
    }

    /// Registers the handlers, and ends the subscription of a page that is loaded again.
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

    /// Ends the subscription of the page in this window, which is gone.
    pub fn end(&self, window: &str) {
        let window = window.to_owned();
        self.queue(move |worker| {
            // It fails only when the engine has stopped, and then nothing is left to end.
            let _ = worker.stop(&window);
        });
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
        self.queue(move |worker| reply.send(worker.answer(command, &message)));
        true
    }
}

/// Where the answer of one call goes. A call that is dropped without one is rejected, or its page
/// would wait for ever.
struct Reply<R: Runtime>(Option<InvokeResolver<R>>);

impl<R: Runtime> Reply<R> {
    fn send(&mut self, answer: Result<String, String>) {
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
        self.send(Err(why.to_owned()));
    }
}

#[derive(Clone, Copy)]
enum Command {
    /// An operation of the contract, by its name, with the check of its request.
    Operation(&'static str, fn(Value) -> Result<(), Refusal>),
    Subscribe,
    Unsubscribe,
    Resync,
}

impl Command {
    fn of(name: &str) -> Option<Self> {
        Some(match name {
            "system_version" => Self::Operation("system.version", request::<SystemVersionRequest>),
            "config_section" => Self::Operation("config.section", request::<ConfigSectionRequest>),
            "config_save_draft" => Self::Operation("config.save_draft", command::<ConfigSaveDraft>),
            "config_apply" => Self::Operation("config.apply", command::<ConfigApply>),
            "subscribe" => Self::Subscribe,
            "unsubscribe" => Self::Unsubscribe,
            "resync" => Self::Resync,
            _ => return None,
        })
    }
}

fn request<T: DeserializeOwned>(value: Value) -> Result<(), Refusal> {
    read_request::<T>(value).map(drop)
}

fn command<B: DeserializeOwned>(value: Value) -> Result<(), Refusal> {
    CommandEnvelope::<B>::read(value).map(drop)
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

/// What the thread of the bridge owns.
struct Worker {
    engine: Result<Arc<dyn Backend>, String>,
    /// The subscription to the one topic of this build, by the label of the window.
    topics: BTreeMap<String, Forwarder>,
}

/// The thread that hands the messages of one subscription to its page.
struct Forwarder {
    /// The subscription it follows, `None` once the bridge has ended it.
    current: Arc<Mutex<Option<SubscriberId>>>,
    thread: JoinHandle<()>,
}

impl Worker {
    /// The answer as JSON, a refusal among them, or why there is none.
    fn answer<R: Runtime>(
        &mut self,
        command: Command,
        message: &InvokeMessage<R>,
    ) -> Result<String, String> {
        let engine = Arc::clone(self.engine.as_ref().map_err(String::clone)?);
        let answered = self.call(&engine, command, message);
        answered.map_err(|error| error.to_string())
    }

    fn call<R: Runtime>(
        &mut self,
        engine: &Arc<dyn Backend>,
        command: Command,
        message: &InvokeMessage<R>,
    ) -> Result<String, EngineError> {
        let (request, channel) = match arguments(command, message.payload()) {
            Ok(arguments) => arguments,
            Err(refusal) => return written(&refusal),
        };
        if let Command::Operation(operation, check) = command {
            return match check(request.clone()) {
                Ok(()) => {
                    engine.dispatch(&json!({"op": operation, "request": request}).to_string())
                }
                Err(refusal) => written(&refusal),
            };
        }
        let call = match read_request(request) {
            Ok(call) => call,
            Err(refusal) => return written(&refusal),
        };
        let window = message.webview_ref().label();
        match (command, call) {
            (Command::Subscribe, TopicCall::Subscribe(TopicList { topics })) => {
                let channel = channel.as_ref().and_then(Value::as_str);
                let Some(Ok(channel)) = channel.map(str::parse::<JavaScriptChannelId>) else {
                    return written(&Refusal::invalid_shape("channel", "not a channel"));
                };
                // Named twice, it is still one subscription.
                for Topic::Config in topics.into_iter().take(1) {
                    let page = channel.channel_on(message.webview());
                    self.subscribe(engine, window, move |event| {
                        page.send(InvokeResponseBody::Json(event)).is_ok()
                    })?;
                }
            }
            (Command::Unsubscribe, TopicCall::Unsubscribe(TopicList { topics })) => {
                for Topic::Config in topics {
                    self.stop(window)?;
                }
            }
            (
                Command::Resync,
                TopicCall::Resync(OneTopic {
                    topic: Topic::Config,
                }),
            ) => {
                let followed = self.topics.get(window);
                let id = followed.and_then(|forwarder| *locked(&forwarder.current));
                match engine.resync(id.ok_or(EngineError::NotSubscribed)?) {
                    // It has fallen behind, and its thread starts a new one with a snapshot.
                    Err(EngineError::NotSubscribed) => {}
                    result => result?,
                }
            }
            _ => {
                let refusal = Refusal::invalid_shape("op", "not the call of this command");
                return written(&refusal);
            }
        }
        Ok("null".to_owned())
    }

    /// Takes the place of the subscription that the window had.
    fn subscribe(
        &mut self,
        engine: &Arc<dyn Backend>,
        window: &str,
        send: impl Fn(String) -> bool + Send + 'static,
    ) -> Result<(), EngineError> {
        self.stop(window)?;
        let subscription = engine.subscribe(Topic::Config)?;
        let current = Arc::new(Mutex::new(Some(subscription.id)));
        let (engine, followed) = (Arc::clone(engine), Arc::clone(&current));
        let thread = thread::spawn(move || forward(&*engine, &followed, subscription, send));
        let forwarder = Forwarder { current, thread };
        self.topics.insert(window.to_owned(), forwarder);
        Ok(())
    }

    /// When it returns, the messages that waited are sent, no other follows and the thread is gone.
    fn stop(&mut self, window: &str) -> Result<(), EngineError> {
        let (Some(forwarder), Ok(engine)) = (self.topics.remove(window), &self.engine) else {
            return Ok(());
        };
        let id = locked(&forwarder.current).take();
        // An error says that the engine has stopped, and then the messages have ended too.
        let ended = id.map_or(Ok(()), |id| engine.unsubscribe(id));
        let _ = forwarder.thread.join();
        ended
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        while let Some(window) = self.topics.keys().next().cloned() {
            let _ = self.stop(&window);
        }
    }
}

/// Sends the messages until the bridge ends the subscription, the engine stops or the page takes
/// no more. The engine also ends a subscription that has fallen too far behind. Then a new one
/// follows, and its snapshot is the whole state.
fn forward(
    engine: &dyn Backend,
    current: &Mutex<Option<SubscriberId>>,
    mut subscription: Subscription,
    send: impl Fn(String) -> bool,
) {
    loop {
        let taken = subscription.messages.into_iter().all(&send);
        // Held until the new id is in place, or `stop` would end the old one and wait for ever.
        let mut current = locked(current);
        if current.is_none() {
            return;
        }
        if !taken {
            if let Some(id) = current.take() {
                let _ = engine.unsubscribe(id);
            }
            return;
        }
        subscription = match engine.subscribe(Topic::Config) {
            Ok(subscription) => subscription,
            Err(_) => return,
        };
        *current = Some(subscription.id);
    }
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
    use runtime::engine::{DataDir, RandomIds, SystemClock};
    use std::fs;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Receiver;
    use std::time::Duration;

    /// A worker on a real engine whose data directory is removed at the end.
    fn worker(test: &str) -> (Worker, Arc<Engine>, DataDir) {
        let name = format!("intellect-bridge-unit-{}-{test}", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        let dir = DataDir::open(Some(&path)).unwrap();
        let clock = Arc::new(SystemClock::start());
        let engine = Arc::new(Engine::start(&dir, clock, Box::new(RandomIds)).unwrap());
        let worker = Worker {
            engine: Ok(engine.clone()),
            topics: BTreeMap::new(),
        };
        (worker, engine, dir)
    }

    fn remove(engine: &Engine, dir: &DataDir) {
        engine.shutdown().unwrap();
        fs::remove_dir_all(dir.path()).unwrap();
    }

    fn subscribe(
        worker: &mut Worker,
        window: &str,
        send: impl Fn(String) -> bool + Send + 'static,
    ) {
        let engine = worker.engine.clone().unwrap();
        worker.subscribe(&engine, window, send).unwrap();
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

        fn subscribe(&self, topic: Topic) -> Result<Subscription, EngineError> {
            self.0.subscribe(topic)
        }

        fn unsubscribe(&self, id: SubscriberId) -> Result<(), EngineError> {
            locked(&self.1).push(id);
            self.0.unsubscribe(id)
        }

        fn resync(&self, id: SubscriberId) -> Result<(), EngineError> {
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
        let forwarder = &worker.topics["main"];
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

        fn resync(&self, id: SubscriberId) -> Result<(), EngineError> {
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
        let id = locked(&worker.topics["main"].current).unwrap();
        engine.unsubscribe(id).unwrap();
        asks.recv_timeout(Duration::from_secs(60)).unwrap();
        let (done, stopped) = channel();
        thread::spawn(move || {
            worker.stop("main").unwrap();
            done.send(()).unwrap();
        });
        // Time to take the old id, which must not be possible now.
        thread::sleep(Duration::from_millis(100));
        drop(open);
        stopped.recv_timeout(Duration::from_secs(10)).unwrap();
        remove(&engine, &dir);
    }

    #[test]
    fn a_thread_ends_with_the_engine_and_with_the_bridge() {
        let (mut first, engine, dir) = worker("ends");
        subscribe(&mut first, "main", |_| true);
        subscribe(&mut first, "other", |_| true);
        // The engine, the test and the two threads.
        assert_eq!(Arc::strong_count(&engine), 4);
        // On a thread of its own, so that an end that never comes fails the test.
        let (done, dropped) = channel();
        thread::spawn(move || {
            drop(first);
            done.send(())
        });
        dropped.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(Arc::strong_count(&engine), 1);

        let mut second = Worker {
            engine: Ok(engine.clone()),
            topics: BTreeMap::new(),
        };
        subscribe(&mut second, "main", |_| true);
        engine.shutdown().unwrap();
        assert_ends(&second.topics["main"]);
        assert!(matches!(second.stop("main"), Err(EngineError::Stopped)));
        assert!(second.topics.is_empty());
        remove(&engine, &dir);
    }
}

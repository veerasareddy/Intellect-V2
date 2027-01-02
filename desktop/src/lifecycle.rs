//! The life of the app: once it holds the data directory the window opens, and the engine starts
//! beside it and runs on when the window is closed (REQ-REL-004), until the engine's planned stop is
//! over. Quit in each of its forms leads to that stop through the page (`quit`). A second start
//! raises the window of the first (REQ-REL-016).
//!
//! An engine that cannot start still gets a window: the start screen of the page shows why.
//! A self-check is this same app, and ends with its result instead.

mod alerts;
mod quit;
use crate::bridge::{Backend, Bridge};
use crate::self_check::{self, Check};
use crate::{context, dev_server, download, may_follow, restart, start_screen};
use quit::Entry;
use runtime::engine::{
    Clock, DataDir, Engine, InstanceError, InstanceLock, RaiseAnswer, RandomIds, Starting,
    SystemClock, wait_for_answer,
};
use runtime::log;
use runtime::owner::keychain::Keychain;
use runtime::owner::store::SecretStore;
use runtime::player::Restart;
use std::env;
use std::fmt::Display;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{self, ExitCode};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::webview::{NewWindowResponse, PermissionKind, PermissionResponse};
use tauri::{
    App, AppHandle, Manager, RunEvent, Runtime, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

/// How often the running app looks for the request of a second start.
const LOOK: Duration = Duration::from_millis(200);
/// How often, and how often at most, a raised window is looked at before its focus is asked for.
const FOCUS_LOOK: Duration = Duration::from_millis(50);
const FOCUS_LOOKS: u32 = 40;

const SHOW: &str = "show";
const QUIT: &str = "quit";

/// Starts the engine and then the app, and returns when the app has quit. A start beside a running
/// app only asks that one for its window. The arguments are those of `self_check::options`.
///
/// A crash is in the log, because an installed app has no console. Tauri also panics when the
/// window or the tray cannot be made.
pub fn run() -> ExitCode {
    log::crashes();
    let options = match self_check::options(env::args_os().skip(1)) {
        Ok(options) => options,
        Err(error) => {
            complain(&error);
            return ExitCode::from(self_check::REFUSED);
        }
    };
    // A self-check always has a data directory (`options`).
    let check = options.check.zip(options.data_dir.as_deref());
    let check =
        check.map(|((step, file), dir)| Arc::new(Check::new(step, file, dir, tauri::is_dev())));
    if let (Some(check), Some(dir)) = (&check, &options.data_dir)
        && !check.may_use(dir)
    {
        check.fail("the data directory is new", "it has a database".to_owned());
        return check.finish();
    }
    let clock: Arc<dyn Clock> = Arc::new(SystemClock::start());
    let opened = open(
        options.data_dir.as_deref(),
        options.restart.is_some(),
        &clock,
        |dir| match &check {
            None => Ok(Arc::new(Keychain)),
            Some(check) => check.secret_store(dir),
        },
    );
    let (starting, bridge) = match opened {
        Opened::Elsewhere => {
            return check.map_or(ExitCode::SUCCESS, |check| {
                let why = "another app runs on this data directory".to_owned();
                check.fail("the engine started", why);
                check.finish()
            });
        }
        Opened::Held(held) => {
            let (started, raise_request) = (Started::default(), held.raise_request());
            let (starts, checks) = (started.clone(), check.clone());
            let seen = move |backend: Arc<dyn Backend>| match &checks {
                Some(check) => check.watched(backend),
                None => backend,
            };
            let (starting, checks) = (started.tells(Starting::default()), check.clone());
            let early = seen(Arc::new(starting.clone()));
            let restart = options.restart.unwrap_or(Restart::Normal);
            let bridge = Bridge::starting(Arc::clone(&clock), early, move || {
                let engine = starts.run(|| {
                    start_engine(held, &starting, clock, restart).inspect_err(|why| {
                        if let Some(check) = &checks {
                            check.fail("the engine started", why.clone());
                        }
                    })
                })?;
                Ok(seen(engine))
            });
            (Some((started, raise_request)), bridge)
        }
        Opened::Failed(why) => {
            if let Some(check) = check {
                check.fail("the engine started", why);
                return check.finish();
            }
            (None, Bridge::unavailable(why, clock))
        }
    };
    // A given data directory holds all that the app keeps, so the web view keeps nothing of its own.
    let private = options.data_dir.is_some();
    let started = starting.as_ref().map(|(started, _)| started.clone());
    let has_run = match build(&bridge, starting, private, check.clone()) {
        Ok(app) => {
            let (kept, seen) = (started.clone(), check.clone());
            let data_dir = options.data_dir;
            app.run_return(move |app, event| {
                let failed = self_check::quits_a_failed_check(&event, seen.as_deref());
                let again = |restart| begin_again(app, &restart, data_dir.as_deref());
                on_event(app, event, kept.as_ref(), again);
                if failed {
                    process::exit(1);
                }
            });
            true
        }
        Err(error) => {
            complain(&error);
            tracing::error!("the app did not start: {error}");
            if let Some(check) = &check {
                check.fail("the app started", error.to_string());
            }
            false
        }
    };
    // It has ended already when the app has run, and says how.
    let engine = started.and_then(|started| started.wait());
    let ended = engine.map(|engine| engine.shutdown());
    match (check, ended) {
        (Some(check), _) => check.finish(),
        (None, Some(Ok(()))) if has_run => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

/// Ends this process, whose engine has ended, and starts the app again.
fn begin_again(app: &AppHandle, restart: &Restart, data_dir: Option<&Path>) -> ! {
    let mut env = app.env();
    env.args_os.truncate(1);
    env.args_os.extend(restart::arguments(restart, data_dir));
    tracing::info!("the app starts again");
    app.cleanup_before_exit();
    tauri::process::restart(&env)
}

/// The app with its window. With an engine that is `starting` it also has the tray entry, answers
/// a second start and makes the checks of a self-check.
fn build(
    bridge: &Bridge,
    starting: Option<(Started, PathBuf)>,
    private: bool,
    checked: Option<Arc<Check>>,
) -> tauri::Result<App> {
    let ends = bridge.clone();
    bridge
        .attach(tauri::Builder::default())
        .setup(move |app| {
            let handle = app.handle().clone();
            ends.ends_with(move || handle.exit(0));
            let dev_server = dev_server(app.config(), tauri::is_dev());
            let title = title(&app.package_info().version);
            for window in &app.config().app.windows {
                let dev_server = dev_server.clone();
                let page = dev_server.clone();
                let seen = checked.clone();
                // A self-check saves into a folder of its own, never into the person's.
                let own = seen.as_ref().map(|check| check.downloads());
                let checking = own.is_some();
                let decided = seen.clone();
                let mut builder = WebviewWindowBuilder::from_config(app, window)?
                    .title(&title)
                    .incognito(private)
                    .on_navigation(move |url| {
                        let allowed = may_follow(url, dev_server.as_ref());
                        seen.as_ref()
                            .map_or(allowed, |check| check.navigated(url, allowed))
                    })
                    .on_download(move |webview, event| {
                        let folder = own.clone().or_else(|| webview.path().download_dir().ok());
                        let allowed = download::answer(event, page.as_ref(), folder.as_deref());
                        decided
                            .as_ref()
                            .map_or(allowed, |check| check.downloaded(allowed))
                    });
                // A self-check's scripts save several files and click nothing, which WebView2
                // would ask about. A person's click needs no such answer.
                if checking {
                    builder = builder
                        .initialization_script(self_check::PAGE_SCRIPT)
                        .on_permission_request(|_, kind| match kind {
                            PermissionKind::AutomaticDownloads => PermissionResponse::Allow,
                            _ => PermissionResponse::Default,
                        });
                }
                builder
                    .on_new_window(|_, _| NewWindowResponse::Deny)
                    .build()?;
            }
            if let Some((started, raise_request)) = starting {
                // Where the system has no tray, the menu of the app is the way to quit.
                if let Err(error) = tray(app.handle(), &title, &started) {
                    tracing::warn!("the app has no tray: {error}");
                }
                app.set_menu(quit::menu(app.handle())?)?;
                let menu_started = started.clone();
                app.on_menu_event(move |app, event| {
                    if event.id().as_ref() == quit::MENU {
                        quit::quit(app, &menu_started, Entry::Menu);
                    }
                });
                let leaving = started.clone();
                let exit = move |app: &AppHandle| {
                    leaving.leave();
                    app.exit(0);
                };
                accompany(
                    app.handle(),
                    &raise_request,
                    &started,
                    checked.clone(),
                    raise,
                    exit,
                );
            }
            Ok(())
        })
        .build(context())
}

/// Answers second starts from now on, and does what has to wait for the end of the start, also the
/// end of the app behind a planned stop. `raise` brings the window to the front, and `exit` ends
/// the app.
fn accompany<R: Runtime>(
    app: &AppHandle<R>,
    raise_request: &Path,
    started: &Started,
    checked: Option<Arc<Check>>,
    raise: impl Fn(&AppHandle<R>) -> tauri::Result<()> + Clone + Send + 'static,
    exit: impl FnOnce(&AppHandle<R>) + Send + 'static,
) {
    let (handle, request, watched) = (app.clone(), raise_request.to_owned(), started.clone());
    let answer = raise.clone();
    thread::spawn(move || watch(&request, &watched, || answer(&handle)));
    let (app, request, started) = (app.clone(), raise_request.to_owned(), started.clone());
    thread::spawn(move || match (started.wait(), checked) {
        (Some(engine), Some(check)) => self_check::drive(check, app, request, engine),
        (None, Some(_)) => exit(&app),
        // The start screen says why, also when the window was closed meanwhile.
        (None, None) => {
            let _ = raise(&app);
        }
        (Some(engine), None) => {
            alerts::watch(app.clone(), engine.clone());
            // The one way in which the app ends by itself is the planned stop (08 §Platform mode).
            while !engine.stop_is_over() {
                thread::sleep(LOOK);
            }
            // The page gets the answer of its command.
            thread::sleep(LOOK);
            exit(&app);
        }
    });
}

/// The data directory, locked for this process.
struct Held {
    lock: InstanceLock,
    dir: DataDir,
    store: Arc<dyn SecretStore>,
}

impl Held {
    fn raise_request(&self) -> PathBuf {
        self.dir.raise_request()
    }
}

enum Opened {
    Held(Held),
    /// Another process runs the engine of this data directory, and has raised its window.
    Elsewhere,
    Failed(String),
}

/// What the owner reads when the first process does not answer (25 §7).
const NO_ANSWER: &str = "Another Intellect process holds the data of this app and has not \
    answered for 10 seconds. Its stops may not be running. Check your open positions in the \
    broker's own app now. To close one there, first cancel its resting orders. End that process in \
    Activity Monitor or in the Task Manager, or restart the computer. Then open Intellect again.";
/// The same when that process has ended meanwhile.
const FIRST_IS_GONE: &str = "The Intellect process that was running has ended. No stop runs now. Open \
    Intellect again.";

/// Takes the data directory of this system or `given`, and starts the log there. Nothing in it is
/// touched before the lock is held, except for the request of a second start and, once that one has
/// its answer, a line in the log. `secret_store` gives the store for this directory, or why there is
/// none.
fn open(
    given: Option<&Path>,
    is_restart: bool,
    clock: &Arc<dyn Clock>,
    secret_store: impl FnOnce(&DataDir) -> Result<Arc<dyn SecretStore>, String>,
) -> Opened {
    match hold(given, is_restart, clock, secret_store) {
        Ok(Some(held)) => {
            start_log(&held.dir, clock);
            Opened::Held(held)
        }
        Ok(None) => Opened::Elsewhere,
        Err(why) => {
            complain(&why);
            Opened::Failed(why)
        }
    }
}

/// The app runs without a log too.
fn start_log(dir: &DataDir, clock: &Arc<dyn Clock>) {
    if let Err(error) = log::start(dir, clock.clone()) {
        complain(&error);
    }
}

/// `None` when another process has raised its window.
fn hold(
    given: Option<&Path>,
    is_restart: bool,
    clock: &Arc<dyn Clock>,
    secret_store: impl FnOnce(&DataDir) -> Result<Arc<dyn SecretStore>, String>,
) -> Result<Option<Held>, String> {
    let dir = DataDir::open(given).map_err(|error| start_screen::folder(&error))?;
    let store = secret_store(&dir)?;
    let lock = if is_restart {
        InstanceLock::wait(&dir, &**clock)
    } else {
        InstanceLock::take(&dir)
    };
    match lock {
        Ok(lock) => Ok(Some(Held { lock, dir, store })),
        Err(InstanceError::AlreadyRunning) => match wait_for_answer(&dir, &**clock) {
            RaiseAnswer::Raised => {
                // The line is in the log of the app that runs, and that one has no fault.
                start_log(&dir, clock);
                tracing::info!("the engine did not start: already running");
                Ok(None)
            }
            RaiseAnswer::None => Err(NO_ANSWER.to_owned()),
            RaiseAnswer::Ended => Err(FIRST_IS_GONE.to_owned()),
        },
        Err(error) => Err(start_screen::lock(&error)),
    }
}

/// The engine does what `restart` says, if it still may.
fn start_engine(
    held: Held,
    starting: &Starting,
    clock: Arc<dyn Clock>,
    restart: Restart,
) -> Result<Arc<Engine>, String> {
    let Held { lock, dir, store } = held;
    let ids = Box::new(RandomIds);
    let engine = Engine::start_locked(lock, starting, &dir, clock, ids, store, restart);
    engine.map(Arc::new).map_err(|error| {
        let why = format!("the engine did not start: {error}");
        complain(&why);
        tracing::error!("{why}");
        why
    })
}

/// How far the start of the engine is. The window, the tray and the watch are there before it has
/// ended (04 §6).
#[derive(Clone, Default)]
struct Started(Arc<(Mutex<State>, Condvar)>);

#[derive(Default)]
struct State {
    /// Without an engine when it did not start.
    ended: Option<Option<Arc<Engine>>>,
    /// The app has begun to end.
    ending: bool,
    /// The start that answers until the engine runs; it is told of a Quit that waits.
    told: Option<Starting>,
    /// The app ends itself: the planned stop is over. A request to exit that comes then is its own.
    leaving: bool,
}

impl Started {
    /// Makes the start and tells its end, also when it panics: a Quit waits for it.
    fn run(
        &self,
        start: impl FnOnce() -> Result<Arc<Engine>, String>,
    ) -> Result<Arc<Engine>, String> {
        struct End<'a>(&'a Started, Option<Arc<Engine>>);
        impl Drop for End<'_> {
            fn drop(&mut self) {
                self.0.end(self.1.take());
            }
        }
        let mut end = End(self, None);
        let engine = start()?;
        end.1 = Some(engine.clone());
        Ok(engine)
    }

    fn end(&self, engine: Option<Arc<Engine>>) {
        self.state().ended = Some(engine);
        self.0.1.notify_all();
    }

    /// Keeps `starting`, which says that a Quit waits once there is one (19 §4).
    fn tells(&self, starting: Starting) -> Starting {
        self.state().told = Some(starting.clone());
        starting
    }

    /// Waits for the end of the start.
    fn wait(&self) -> Option<Arc<Engine>> {
        let is_starting = |state: &mut State| state.ended.is_none();
        let state = self.0.1.wait_while(self.state(), is_starting);
        let state = state.unwrap_or_else(PoisonError::into_inner);
        state.ended.clone().flatten()
    }

    fn has_failed(&self) -> bool {
        matches!(self.state().ended, Some(None))
    }

    /// A Quit that comes while the data is checked waits for the end of that, and the start says
    /// so to the page (19 §4).
    fn quit_waits(&self) {
        let state = self.state();
        if let (None, Some(starting)) = (&state.ended, &state.told) {
            starting.quit_follows();
        }
    }
    fn leave(&self) {
        self.state().leaving = true;
    }
    fn is_leaving(&self) -> bool {
        self.state().leaving
    }
    fn is_ending(&self) -> bool {
        self.state().ending
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn complain(problem: &impl Display) {
    // `eprintln` panics when nobody can read it.
    let _ = writeln!(io::stderr(), "intellect-v2: {problem}");
}

/// Every build of M0 has no certificate of the owner (25 §1).
fn title(version: impl Display) -> String {
    format!("Intellect V2 {version} OWNER BUILD")
}

/// `begin_again` starts the next process of the app and ends this one.
fn on_event<R: Runtime>(
    app: &AppHandle<R>,
    event: RunEvent,
    started: Option<&Started>,
    begin_again: impl FnOnce(Restart),
) {
    // Without an engine there is nothing to keep running: the window closes and the app ends.
    let Some(started) = started.filter(|started| !started.has_failed()) else {
        return;
    };
    match event {
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::CloseRequested { api, .. },
            ..
        } => {
            api.prevent_close();
            if let Some(window) = app.get_webview_window(&label) {
                let _ = window.hide();
            }
        }
        // The system asks the app to quit. The engine's planned stop ends it, with a code.
        RunEvent::ExitRequested {
            api, code: None, ..
        } if !started.is_leaving() => {
            api.prevent_exit();
            quit::quit(app, started, Entry::System);
        }
        // The icon in the Dock, or the app opened a second time, which starts no process there.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => {
            let _ = raise(app);
        }
        // The last event. The system's own quit ends the process right after it, so the engine
        // ends here, once it has started: `shutdown` returns after the last commit, and it logs
        // its error.
        RunEvent::Exit => {
            started.state().ending = true;
            let Some(engine) = started.wait() else {
                return;
            };
            if engine.restart_asked() {
                begin_again(engine.shutdown_for_restart());
            }
            if engine.shutdown().is_err() {
                process::exit(1);
            }
        }
        _ => {}
    }
}

fn tray<R: Runtime>(app: &AppHandle<R>, title: &str, started: &Started) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, SHOW, "Show", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT, "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;
    let started = started.clone();
    let mut tray = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip(title)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            SHOW => {
                let _ = raise(app);
            }
            QUIT => quit::quit(app, &started, Entry::Tray),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// Brings the window to the front, also when it is closed, minimized or the app is hidden.
fn raise<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    app.show()?;
    for window in app.webview_windows().into_values() {
        window.show()?;
        window.unminimize()?;
        // The toolkit only queues the two requests above, and `set_focus` does nothing while it
        // still reads the window as hidden or minimized. So the focus is asked for once the window
        // has come back, and not from the handler that asked it to.
        thread::spawn(move || focus_when_back(&window));
    }
    Ok(())
}

/// Asks for the focus of a window that has been shown and unminimized, for as long as it takes
/// the toolkit to have done both.
fn focus_when_back<R: Runtime>(window: &WebviewWindow<R>) {
    for _ in 0..FOCUS_LOOKS {
        let is_back =
            matches!(window.is_visible(), Ok(true)) && matches!(window.is_minimized(), Ok(false));
        if is_back {
            break;
        }
        thread::sleep(FOCUS_LOOK);
    }
    let _ = window.set_focus();
}

/// Answers the request that a second start leaves (21 §3), as long as this process keeps the lock: an
/// engine that did not start has given it back, and an app that is ending gives it back soon. A
/// second start that has its answer ends, and then nothing would run.
fn watch(raise_request: &Path, started: &Started, raise: impl Fn() -> tauri::Result<()>) {
    loop {
        thread::sleep(LOOK);
        // Looked for first: a request that comes when the end has begun is never taken.
        let is_asked = raise_request.exists();
        if started.has_failed() || started.is_ending() {
            return;
        }
        if is_asked && raise().is_ok() {
            // A request that stays is answered again at the next look.
            let _ = fs::remove_file(raise_request);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use runtime::contract_suite::OWNER;
    use runtime::engine::{EngineError, MonoNs, TsNs};
    use runtime::memory_store::MemoryStore;
    use serde_json::{Value, json};
    use std::fs;
    use std::panic;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::channel;
    use std::thread;
    use std::time::Duration;
    use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
    use tauri::webview::DownloadEvent;
    use tauri::{App, WebviewWindow, WebviewWindowBuilder};

    /// A fresh folder under the system's temporary folder, removed at the end of the test.
    struct Temp(PathBuf);

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-lifecycle-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn engine(dir: &Temp) -> Arc<Engine> {
        let dir = DataDir::open(Some(&dir.0)).unwrap();
        let (clock, store) = (Arc::new(SystemClock::start()), MemoryStore::default());
        Arc::new(Engine::start(&dir, clock, Box::new(RandomIds), Arc::new(store)).unwrap())
    }

    /// A start that has ended, with this engine or without one.
    fn ended(engine: Option<Arc<Engine>>) -> Started {
        let started = Started::default();
        started.end(engine);
        started
    }

    /// The first time that it is read is the start of a wait, and every later one is `later`.
    struct Jumps(AtomicBool, i64);

    impl Clock for Jumps {
        fn ts_ns(&self) -> TsNs {
            TsNs(0)
        }

        fn mono_ns(&self) -> MonoNs {
            let is_later = self.0.swap(true, Ordering::SeqCst);
            MonoNs(if is_later { self.1 } else { 0 })
        }
    }

    fn after(seconds: i64) -> Arc<Jumps> {
        Arc::new(Jumps(AtomicBool::new(false), seconds * 1_000_000_000))
    }

    fn open(given: &Path, is_restart: bool, clock: Arc<dyn Clock>) -> Opened {
        let store = |_: &DataDir| Ok(Arc::new(MemoryStore::default()) as Arc<dyn SecretStore>);
        super::open(Some(given), is_restart, &clock, store)
    }

    /// An app without the icon of the real one: a debug build puts that icon into the Dock when its
    /// loop starts, and AppKit can crash when a test thread does that.
    fn app() -> (App<MockRuntime>, WebviewWindow<MockRuntime>) {
        let app = mock_builder().build(mock_context(noop_assets())).unwrap();
        let window = WebviewWindowBuilder::new(&app, "main", Default::default());
        let window = window.build().unwrap();
        (app, window)
    }

    /// Runs the loop of the mock with `on_event`, and `steps` on a second thread once it runs: a
    /// `close` that comes before the loop is handled by the mock itself, without an event. The
    /// Restart is the one with which the app begins again.
    fn run_loop(
        app: App<MockRuntime>,
        started: Option<Started>,
        steps: impl FnOnce() + Send + 'static,
    ) -> Option<Restart> {
        let (ready, running) = channel();
        thread::spawn(move || {
            running.recv().unwrap();
            steps();
        });
        let (begins, again) = channel();
        app.run_return(move |app, event| {
            if matches!(event, RunEvent::Ready) {
                ready.send(()).unwrap();
            }
            let begin_again = |restart| begins.send(restart).unwrap();
            on_event(app, event, started.as_ref(), begin_again);
        });
        again.try_recv().ok()
    }

    const LOGIN: &str = r#"{"op":"session.login","request":{
        "command_id":"019b76da-a87b-7f5a-875c-000000000002",
        "idempotency_key":"0000000000000000000000000000000000000000000000000000000000000002",
        "body":{"password":"correct horse battery"}
    }}"#;

    /// The owner loads the sample day.
    fn load(engine: &Engine) {
        engine.dispatch(OWNER).unwrap();
        let load = |n: u32, token: &Value| {
            let body = json!({
                "action": "LOAD", "session": "sample-day", "start_capital": "25000.00",
                "runs": "SHIPPED", "token": token,
            });
            let command = json!({
                "command_id": format!("019b76da-a87b-7f5a-875c-{n:012x}"),
                "idempotency_key": format!("{n:064x}"),
                "body": body,
            });
            let request = json!({"op": "player.control", "request": command});
            let answer = engine.dispatch(&request.to_string()).unwrap();
            serde_json::from_str::<Value>(&answer).unwrap()
        };
        let mut answer = load(1, &Value::Null);
        // The engine has the time of the computer, so it asks first while the market is open.
        if answer["reason_code"] == "STOP_NEEDS_CONFIRMATION" {
            answer = load(3, &answer["evidence"]["token"]);
        }
        assert!(
            engine.waits_for_stop() && engine.restart_asked(),
            "{answer}"
        );
    }

    fn held(opened: Opened) -> Held {
        match opened {
            Opened::Held(held) => held,
            _ => panic!("it is not held"),
        }
    }

    fn failure(opened: Opened) -> String {
        match opened {
            Opened::Failed(why) => why,
            _ => panic!("it did not fail"),
        }
    }

    /// A folder that cannot be made or locked is no engine, and the screen says what to do (25 §7, scenario 106).
    #[test]
    fn a_folder_that_cannot_be_used_says_what_to_do_and_changes_nothing() {
        let temp = Temp::new("folder");
        let now: Arc<dyn Clock> = after(0);
        let blocked = temp.0.join("not-a-folder");
        fs::write(&blocked, "a file").unwrap();
        let why = failure(open(&blocked.join("IntellectV2"), false, now.clone()));
        let start = format!(
            "cannot create the data directory \"{}\": ",
            blocked.join("IntellectV2").display()
        );
        assert!(why.starts_with(&start), "{why}");
        assert!(why.ends_with(start_screen::ACCESS), "{why}");
        // The lock file is a folder.
        let data = temp.0.join("data");
        fs::create_dir_all(data.join("instance.lock")).unwrap();
        let why = failure(open(&data, false, now));
        assert!(why.starts_with("cannot lock \""), "{why}");
        assert!(why.ends_with(start_screen::ACCESS), "{why}");
        assert!(data.join("instance.lock").is_dir());
        assert!(!data.join("raise.request").exists());
    }

    /// One test for every start, because the log of a process is that of its first engine.
    #[test]
    fn t_rel_016_a_start_runs_the_engine_or_leaves_it_to_the_one_that_runs() {
        let temp = Temp::new("start");
        let (request, now) = (temp.0.join("raise.request"), after(0));
        let first = held(open(&temp.0, false, now.clone()));
        assert_eq!(first.raise_request(), request);
        assert!(!request.exists());
        // No answer comes, also while the engine of the first one has not started yet.
        let why = failure(open(&temp.0, false, after(10)));
        assert!(why.starts_with("Another Intellect process holds"), "{why}");
        assert!(request.exists());
        // An answer comes.
        fs::remove_file(&request).unwrap();
        let (watched, answered) = (request.clone(), Arc::new(AtomicBool::new(false)));
        let seen = answered.clone();
        let answers = thread::spawn(move || {
            while fs::remove_file(&watched).is_err() {
                thread::sleep(Duration::from_millis(10));
            }
            seen.store(true, Ordering::SeqCst);
        });
        assert!(matches!(open(&temp.0, false, after(9)), Opened::Elsewhere));
        answers.join().unwrap();
        assert!(answered.load(Ordering::SeqCst));
        let log = || fs::read_to_string(temp.0.join("logs").join("intellect.log")).unwrap();
        assert!(log().contains("the engine did not start: already running"));
        // The new process of a Restart asks for nothing. The owner can have opened the first one by
        // hand meanwhile, so it can be healthy.
        let why = failure(open(&temp.0, true, after(30)));
        let is_healthy = "Intellect did not start again, because the old Intellect still runs. If \
                          its window works, close this one and go on there. ";
        assert!(why.starts_with(is_healthy), "{why}");
        assert!(!request.exists());

        let start = |held| {
            let starting = Starting::default();
            start_engine(held, &starting, now.clone(), Restart::Normal)
        };
        let engine = start(first).unwrap();
        assert!(log().contains("the engine started"), "{}", log());
        // The starts without an answer have written nothing, not even into the log.
        assert!(!log().contains("ntellect process"), "{}", log());
        engine.shutdown().unwrap();
        drop(engine);
        // The lock is free now.
        start(held(open(&temp.0, true, after(30))))
            .unwrap()
            .shutdown()
            .unwrap();

        let damaged = Temp::new("damaged");
        fs::write(damaged.0.join("intellect.db"), "not a database".repeat(100)).unwrap();
        let why = start(held(open(&damaged.0, false, now.clone())));
        let why = why.err().unwrap();
        assert!(why.starts_with("the engine did not start: "), "{why}");
        assert!(log().contains("ERROR") && log().contains(&why), "{}", log());

        let why = failure(open(Path::new("relative"), false, now.clone()));
        assert!(why.contains("not an absolute path"), "{why}");

        // A folder that is refused stays as it is.
        let other = Temp::new("other");
        let refused = |_: &DataDir| Err("not this folder".to_owned());
        let now: Arc<dyn Clock> = now;
        assert_eq!(
            failure(super::open(Some(&other.0), false, &now, refused)),
            "not this folder"
        );
        assert_eq!(fs::read_dir(&other.0).unwrap().count(), 0);

        // The running app cannot be asked, and that has an error of its own.
        let first = held(open(&temp.0, false, now.clone()));
        fs::create_dir(&request).unwrap();
        let why = failure(open(&temp.0, false, now.clone()));
        let start = format!(
            "Another Intellect is open on this data, and this one cannot ask it to show its \
             window: cannot write \"{}\": ",
            request.display()
        );
        assert!(why.starts_with(&start), "{why}");
        fs::remove_dir(&request).unwrap();
        drop(first);

        log::crashes();
        let secret = "correct horse battery".to_owned();
        let panicked = thread::spawn(|| panic!("no tray")).join();
        let with_a_secret = thread::spawn(move || panic!("not {secret}")).join();
        drop(panic::take_hook());
        panicked.unwrap_err();
        with_a_secret.unwrap_err();
        let log = fs::read_to_string(temp.0.join("logs").join("intellect.log")).unwrap();
        let place = format!("a crash in a thread without a name at {}:", file!());
        assert_eq!(log.matches(&place).count(), 2, "{log}");
        assert!(log.contains(": no tray\n"), "{log}");
        assert!(!log.contains("horse"), "{log}");

        // A refused and a failed download stand nowhere else.
        let address = tauri::Url::parse(if cfg!(windows) {
            "blob:http://tauri.localhost/x"
        } else {
            "blob:tauri://localhost/x"
        });
        let address = address.unwrap();
        let mut destination = PathBuf::from("CON.json");
        let asked = DownloadEvent::Requested {
            url: address.clone(),
            destination: &mut destination,
        };
        assert!(!download::answer(asked, None, Some(&temp.0)));
        let failed = DownloadEvent::Finished {
            url: address,
            path: None,
            success: false,
        };
        download::answer(failed, None, None);
        let log = fs::read_to_string(temp.0.join("logs").join("intellect.log")).unwrap();
        let refused = "a download was refused: its name is one that Windows keeps";
        assert!(log.contains(refused), "{log}");
        assert!(log.contains("a download failed"), "{log}");
    }

    /// The source of `run` and `build` without its spaces: the wiring that neither the mock runtime
    /// nor the self-check on the real window shows.
    #[test]
    fn the_wiring_of_the_window_the_data_directory_and_the_secret_store_is_the_specified_one() {
        let source = include_str!("lifecycle.rs");
        let source = source.split("#[cfg(test)]").next().unwrap();
        let source: String = source.split_whitespace().collect();
        assert_eq!(source.matches("WebviewWindowBuilder::").count(), 1);
        assert_eq!(source.matches("WebviewWindow::builder").count(), 0);
        assert!(source.contains(".on_new_window(|_,_|NewWindowResponse::Deny).build()?;"));
        assert!(source.contains("may_follow(url,dev_server.as_ref())"));
        assert!(source.contains("letown=seen.as_ref().map(|check|check.downloads());"));
        assert!(source.contains("letchecking=own.is_some();"));
        assert!(source.contains("letdecided=seen.clone();"));
        let folder = "letfolder=own.clone().or_else(||webview.path().download_dir().ok());\
                      letallowed=download::answer(event,page.as_ref(),folder.as_deref());\
                      decided.as_ref().map_or(allowed,|check|check.downloaded(allowed))";
        assert!(source.contains(folder), "{source}");
        // Only a self-check answers a question of the web view, and only that one.
        assert_eq!(source.matches("on_permission_request").count(), 1);
        // And only there does a script of ours run before the page's own.
        assert_eq!(source.matches("initialization_script").count(), 1);
        let asked = "ifchecking{builder=builder\
                     .initialization_script(self_check::PAGE_SCRIPT)\
                     .on_permission_request(|_,kind|matchkind{\
                     PermissionKind::AutomaticDownloads=>PermissionResponse::Allow,\
                     _=>PermissionResponse::Default,});}";
        assert!(source.contains(asked), "{source}");
        assert!(source.contains(".incognito(private)"));
        assert!(source.contains("letprivate=options.data_dir.is_some();"));
        assert!(source.contains("pubfnrun()->ExitCode{log::crashes();"));
        // Only a self-check has another secret store than that of the computer, and only its option
        // makes one (`options`).
        let check = "letcheck=options.check.zip(options.data_dir.as_deref());\
                     letcheck=check.map(|((step,file),dir)|\
                     Arc::new(Check::new(step,file,dir,tauri::is_dev())));";
        assert!(source.contains(check), "{source}");
        assert_eq!(source.matches("Check::new(").count(), 1);
        let store = "letopened=open(options.data_dir.as_deref(),options.restart.is_some(),&clock,\
                     |dir|match&check{\
                     None=>Ok(Arc::new(Keychain)),Some(check)=>check.secret_store(dir),},);";
        assert!(source.contains(store), "{source}");
        assert_eq!(source.matches("Engine::start_locked(").count(), 1);
        assert_eq!(source.matches("Engine::start(").count(), 0);
        // The tray and the watch wait for nothing of the engine.
        let begins = "app.set_menu(quit::menu(app.handle())?)?;";
        assert!(source.contains(begins), "{source}");
        let begins = "letexit=move|app:&AppHandle|{leaving.leave();app.exit(0);};\
                      accompany(app.handle(),&raise_request,&started,checked.clone(),raise,exit,);";
        assert!(source.contains(begins), "{source}");
        assert!(source.contains("QUIT=>quit::quit(app,&started,Entry::Tray),"));
        let quit = "letfailed=self_check::quits_a_failed_check(&event,seen.as_deref());\
                    letagain=|restart|begin_again(app,&restart,data_dir.as_deref());\
                    on_event(app,event,kept.as_ref(),again);iffailed{process::exit(1);}";
        assert!(source.contains(quit), "{source}");
        // The next process gets the program's name of this one and no other argument of it.
        let again = "letmutenv=app.env();env.args_os.truncate(1);\
                     env.args_os.extend(restart::arguments(restart,data_dir));";
        assert!(source.contains(again), "{source}");
        assert!(source.contains("app.cleanup_before_exit();tauri::process::restart(&env)}"));
        // The page asks for the version before the engine runs, and a self-check sees that too.
        let early = "letearly=seen(Arc::new(starting.clone()));\
                     letrestart=options.restart.unwrap_or(Restart::Normal);\
                     letbridge=Bridge::starting(Arc::clone(&clock),early,move||{\
                     letengine=starts.run(||{start_engine(held,&starting,clock,restart)";
        assert!(source.contains(early), "{source}");
        // The engine reports to the same state that the bridge reads.
        let engine = "letHeld{lock,dir,store}=held;letids=Box::new(RandomIds);letengine=\
                      Engine::start_locked(lock,starting,&dir,clock,ids,store,restart);";
        assert!(source.contains(engine), "{source}");
    }

    #[test]
    fn t_fsm_326_a_start_without_an_answer_opens_no_log() {
        let temp = Temp::new("no-answer");
        let dir = DataDir::open(Some(&temp.0)).unwrap();
        let _first = InstanceLock::take(&dir).unwrap();
        for (is_restart, seconds) in [(true, 30), (false, 10)] {
            failure(open(&temp.0, is_restart, after(seconds)));
            assert!(!temp.0.join("logs").exists(), "{is_restart}");
        }
    }

    #[test]
    fn the_title_names_the_version_and_the_owner_build() {
        assert_eq!(title("2.0.0"), "Intellect V2 2.0.0 OWNER BUILD");
    }

    #[test]
    fn closing_the_window_keeps_the_engine_and_the_end_of_the_app_ends_it() {
        let temp = Temp::new("close");
        let engine = engine(&temp);
        let (app, window) = app();
        let destroyed = Arc::new(AtomicBool::new(false));
        let by_hand = destroyed.clone();
        let started = ended(Some(engine.clone()));
        let leaving = started.clone();
        run_loop(app, Some(started), move || {
            window.close().unwrap();
            // The mock loop takes a message a second.
            thread::sleep(Duration::from_millis(2_500));
            by_hand.store(true, Ordering::SeqCst);
            leaving.leave();
            window.destroy().unwrap();
        });
        // The loop ends with its last window: a close that was not held back would have ended it.
        assert!(destroyed.load(Ordering::SeqCst), "the window was closed");
        let asked = engine.dispatch(r#"{"op":"system.version","request":{}}"#);
        assert!(matches!(asked, Err(EngineError::Stopped)), "{asked:?}");
    }

    /// Nothing holds the data directory, or its engine did not start.
    #[test]
    fn without_an_engine_the_window_closes() {
        for started in [None, Some(ended(None))] {
            let (app, window) = app();
            let destroyed = Arc::new(AtomicBool::new(false));
            let by_hand = destroyed.clone();
            run_loop(app, started, move || {
                window.close().unwrap();
                // Only a close that was held back leaves the loop running until here.
                thread::sleep(Duration::from_secs(10));
                by_hand.store(true, Ordering::SeqCst);
                let _ = window.destroy();
            });
            assert!(!destroyed.load(Ordering::SeqCst), "the close was held back");
        }
    }

    /// The limit only turns something that never comes into a failed test.
    fn comes(what: impl Fn() -> bool) -> bool {
        (0..1_000).any(|_| {
            thread::sleep(Duration::from_millis(10));
            what()
        })
    }

    #[test]
    fn t_rel_016_a_second_start_is_answered_while_the_data_is_still_checked() {
        let temp = Temp::new("raise");
        let request = temp.0.join("raise.request");
        let (app, _window) = app();
        let started = Started::default();
        accompany(app.handle(), &request, &started, None, raise, |_| ());
        for engine in [None, Some(engine(&temp))] {
            if engine.is_some() {
                started.end(engine);
            }
            for _ in 0..2 {
                fs::write(&request, "").unwrap();
                assert!(comes(|| !request.exists()));
            }
        }
        started.wait().unwrap().shutdown().unwrap();
    }

    /// It has let go of the data directory, so a request there is for another process.
    #[test]
    fn t_rel_016_an_app_whose_engine_did_not_start_answers_no_second_start() {
        let temp = Temp::new("raise-failed");
        let request = temp.0.join("raise.request");
        let (app, _window) = app();
        accompany(app.handle(), &request, &ended(None), None, raise, |_| ());
        fs::write(&request, "").unwrap();
        thread::sleep(LOOK * 5);
        assert!(request.exists());
    }

    /// The second start would end, and the owner would see no window at all.
    #[test]
    fn t_rel_016_a_request_stays_as_long_as_the_window_cannot_be_raised() {
        let temp = Temp::new("not-raised");
        let request = temp.0.join("raise.request");
        let (app, _window) = app();
        let can = Arc::new(AtomicBool::new(false));
        let shows = can.clone();
        let raise = move |_: &AppHandle<_>| match shows.load(Ordering::SeqCst) {
            true => Ok(()),
            false => Err(tauri::Error::WindowNotFound),
        };
        accompany(
            app.handle(),
            &request,
            &Started::default(),
            None,
            raise,
            |_| (),
        );
        fs::write(&request, "").unwrap();
        thread::sleep(LOOK * 5);
        assert!(request.exists());
        can.store(true, Ordering::SeqCst);
        assert!(comes(|| !request.exists()));
    }

    /// The system's own quit, while the data is still checked. After the end nothing runs, so the
    /// second start has to say that.
    #[test]
    fn t_rel_016_an_app_that_is_ending_answers_no_second_start() {
        let temp = Temp::new("raise-ending");
        let request = temp.0.join("raise.request");
        let (engine, started) = (engine(&temp), Started::default());
        let (app, window) = app();
        accompany(app.handle(), &request, &started, None, raise, |_| ());
        let (start, left) = (started.clone(), request.clone());
        let (send, seen) = channel();
        run_loop(app, Some(started.clone()), move || {
            start.leave();
            window.destroy().unwrap();
            let is_ending = comes(|| start.is_ending());
            fs::write(&left, "").unwrap();
            thread::sleep(LOOK * 5);
            send.send((is_ending, left.exists())).unwrap();
            // The loop waits for this, so what was seen is judged after it.
            start.end(Some(engine));
        });
        let (is_ending, stays) = seen.recv().unwrap();
        assert!(is_ending, "it waits for the start and does not say so");
        assert!(stays, "it said that it has raised its window");
    }

    /// The owner may have closed it while the data was checked, and only it says what happened.
    #[test]
    fn the_window_comes_back_when_the_engine_did_not_start() {
        let temp = Temp::new("comes-back");
        let (app, _window) = app();
        let (started, (send, raised)) = (Started::default(), channel());
        let raise = move |_: &AppHandle<_>| {
            send.send(()).unwrap();
            Ok(())
        };
        let request = temp.0.join("raise.request");
        accompany(app.handle(), &request, &started, None, raise, |_| ());
        assert!(raised.recv_timeout(LOOK * 2).is_err());
        started.end(None);
        raised.recv_timeout(Duration::from_secs(60)).unwrap();
    }

    /// The page says that the Quit waits (19 §4, ADR-0056).
    #[test]
    fn a_quit_while_the_data_is_checked_is_told_to_the_page_until_the_data_is_ready() {
        let (app, _window) = app();
        let started = Started::default();
        let starting = started.tells(Starting::default());
        let status = || {
            let request = r#"{"op":"system.status","request":{}}"#;
            serde_json::from_str::<Value>(&starting.dispatch(request).unwrap()).unwrap()
        };
        assert_eq!(status(), json!({"data_state": "CHECKING"}));
        assert_eq!(
            quit::ask(app.handle(), &started, Entry::Tray),
            quit::Asked::Pages(1)
        );
        assert_eq!(
            status(),
            json!({"data_state": "CHECKING", "quit_waits": true})
        );
    }

    /// Nobody is there who reads the start screen.
    #[test]
    fn a_self_check_whose_engine_did_not_start_ends_the_app() {
        let temp = Temp::new("check-failed");
        let (app, _window) = app();
        let result = temp.0.join("result.json");
        let check = Check::new(self_check::Step::First, result, &temp.0, false);
        let (check, request) = (Some(Arc::new(check)), temp.0.join("raise.request"));
        let (send, exits) = channel();
        accompany(
            app.handle(),
            &request,
            &ended(None),
            check,
            raise,
            move |_| {
                send.send(()).unwrap();
            },
        );
        exits.recv_timeout(Duration::from_secs(60)).unwrap();
    }

    /// The system's own quit asks nobody, so its last event waits. A closed window is only hidden.
    #[test]
    fn the_end_of_the_app_waits_for_the_start_and_ends_its_engine() {
        let temp = Temp::new("system-quit");
        let (engine, started) = (engine(&temp), Started::default());
        let (start, given) = (started.clone(), engine.clone());
        let (app, window) = app();
        let [closed, has_started] = [(); 2].map(|()| Arc::new(AtomicBool::new(false)));
        let (by_hand, at_last) = (closed.clone(), has_started.clone());
        let leaving = started.clone();
        run_loop(app, Some(started), move || {
            window.close().unwrap();
            // The mock loop takes a message a second.
            thread::sleep(Duration::from_millis(2_500));
            by_hand.store(true, Ordering::SeqCst);
            leaving.leave();
            window.destroy().unwrap();
            thread::sleep(Duration::from_millis(2_500));
            at_last.store(true, Ordering::SeqCst);
            start.end(Some(given));
        });
        assert!(closed.load(Ordering::SeqCst), "the window was closed");
        assert!(has_started.load(Ordering::SeqCst), "it did not wait");
        let asked = engine.dispatch(r#"{"op":"system.version","request":{}}"#);
        assert!(matches!(asked, Err(EngineError::Stopped)), "{asked:?}");
    }

    #[test]
    fn a_load_ends_the_app_once_the_page_has_its_answer() {
        let temp = Temp::new("load");
        let engine = engine(&temp);
        let (app, _window) = app();
        let (started, request) = (ended(Some(engine.clone())), temp.0.join("raise.request"));
        let (send, exits) = channel();
        // They look one after the other, so one of them does right after the LOAD.
        for _ in 0..4 {
            let send = send.clone();
            accompany(app.handle(), &request, &started, None, raise, move |_| {
                send.send(()).unwrap();
            });
            thread::sleep(LOOK / 4);
        }
        assert!(exits.recv_timeout(LOOK * 5).is_err());
        load(&engine);
        assert!(exits.recv_timeout(LOOK / 2).is_err());
        for _ in 0..4 {
            exits.recv_timeout(Duration::from_secs(60)).unwrap();
        }
        engine.shutdown().unwrap();
    }

    /// The next process plays what the last one was asked for.
    #[test]
    fn an_app_that_ends_after_a_load_begins_again_with_the_session() {
        for loads in [true, false] {
            let temp = Temp::new(&format!("again-{loads}"));
            let store = Arc::new(MemoryStore::default());
            let start = |restart| {
                let dir = DataDir::open(Some(&temp.0)).unwrap();
                let lock = InstanceLock::take(&dir).unwrap();
                let (store, starting) = (store.clone(), Starting::default());
                start_engine(Held { lock, dir, store }, &starting, after(0), restart).unwrap()
            };
            let (engine, (app, window)) = (start(Restart::Normal), app());
            if loads {
                load(&engine);
            }
            let started = ended(Some(engine.clone()));
            let leaving = started.clone();
            let again = run_loop(app, Some(started), move || {
                leaving.leave();
                window.destroy().unwrap();
            });
            let asked = engine.dispatch(r#"{"op":"system.version","request":{}}"#);
            assert!(matches!(asked, Err(EngineError::Stopped)), "{asked:?}");
            assert_eq!(again.is_some(), loads);
            let Some(restart) = again else {
                continue;
            };
            let next = start(restart);
            next.dispatch(LOGIN).unwrap();
            let feeds = next.dispatch(r#"{"op":"market.feed_health","request":{}}"#);
            next.shutdown().unwrap();
            let feeds = feeds.unwrap();
            let is_played = feeds.contains(r#"{"symbol":"SPX","quality":"LIVE"}"#);
            assert!(is_played, "{feeds}");
        }
    }

    /// Or a Quit would wait for ever, and the page would hear for ever that the data is checked.
    #[test]
    fn a_start_that_panics_has_ended_too() {
        let (started, (send, waited)) = (Started::default(), channel());
        let (starts, early) = (started.clone(), Arc::new(Starting::default()));
        let answers = Arc::downgrade(&early);
        let _bridge = Bridge::starting(Arc::new(SystemClock::start()), early, move || {
            starts.run(|| panic!("the start panics"))?;
            Err(String::new())
        });
        thread::spawn(move || send.send(started.wait().is_none()));
        assert!(waited.recv_timeout(Duration::from_secs(60)).unwrap());
        assert!(comes(|| answers.upgrade().is_none()));
    }
}

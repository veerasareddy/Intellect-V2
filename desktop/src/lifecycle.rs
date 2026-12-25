//! The life of the app: the engine starts before the window and runs on when the window is closed
//! (REQ-REL-004), until Quit in the tray or the system's own quit. A second start raises the
//! window of the first (REQ-REL-016).
//!
//! An engine that cannot start still gets a window: the start screen of the page shows why.
//! A self-check is this same app, and ends with its result instead.

use crate::bridge::{Backend, Bridge};
use crate::self_check::{self, Check};
use crate::{context, dev_server, download, may_follow};
use runtime::engine::{DataDir, Engine, RandomIds, StartError, SystemClock};
use runtime::log;
use runtime::owner::keychain::Keychain;
use runtime::owner::store::SecretStore;
use std::env;
use std::fmt::Display;
use std::fs;
use std::io::{self, Write};
use std::panic;
use std::path::{Path, PathBuf};
use std::process::{self, ExitCode};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::webview::{NewWindowResponse, PermissionKind, PermissionResponse};
use tauri::{App, AppHandle, Manager, RunEvent, Runtime, WebviewWindowBuilder, WindowEvent};

/// How often the running app looks for the request of a second start.
const LOOK: Duration = Duration::from_millis(200);

const SHOW: &str = "show";
const QUIT: &str = "quit";

/// Starts the engine and then the app, and returns when the app has quit. A start beside a running
/// app only asks that one for its window. The arguments are those of `self_check::options`.
pub fn run() -> ExitCode {
    log_panics();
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
    let started = start(options.data_dir.as_deref(), |dir| match &check {
        None => Ok(Arc::new(Keychain)),
        Some(check) => check.secret_store(dir),
    });
    let (engine, raise_request, bridge) = match started {
        Start::Elsewhere => {
            return check.map_or(ExitCode::SUCCESS, |check| {
                let why = "another app runs on this data directory".to_owned();
                check.fail("the engine started", why);
                check.finish()
            });
        }
        Start::Running {
            engine,
            raise_request,
        } => {
            let backend: Arc<dyn Backend> = engine.clone();
            let backend = match &check {
                Some(check) => check.watched(backend),
                None => backend,
            };
            (Some(engine), Some(raise_request), Bridge::new(backend))
        }
        Start::Failed(why) => {
            if let Some(check) = check {
                check.fail("the engine started", why);
                return check.finish();
            }
            (None, None, Bridge::unavailable(why))
        }
    };
    // A given data directory holds all that the app keeps, so the web view keeps nothing of its own.
    let private = options.data_dir.is_some();
    let checked = check.clone().zip(engine.clone());
    match build(&bridge, raise_request, private, checked) {
        Ok(app) => {
            let (kept, seen) = (engine.clone(), check.clone());
            app.run_return(move |app, event| {
                let failed = self_check::quits_a_failed_check(&event, seen.as_deref());
                on_event(app, event, kept.as_deref());
                if failed {
                    process::exit(1);
                }
            });
        }
        Err(error) => {
            complain(&error);
            tracing::error!("the app did not start: {error}");
            if let Some(check) = check {
                check.fail("the app started", error.to_string());
            }
            return ExitCode::FAILURE;
        }
    }
    // It has ended already, and says how.
    let ended = engine.map(|engine| engine.shutdown());
    match (check, ended) {
        (Some(check), _) => check.finish(),
        (None, Some(Ok(()))) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

/// The app with its window. With a `raise_request` to watch, which only a running engine has, it
/// also has the tray entry and makes the checks of a self-check.
fn build(
    bridge: &Bridge,
    raise_request: Option<PathBuf>,
    private: bool,
    checked: Option<(Arc<Check>, Arc<Engine>)>,
) -> tauri::Result<App> {
    bridge
        .attach(tauri::Builder::default())
        .setup(move |app| {
            let dev_server = dev_server(app.config(), tauri::is_dev());
            let title = title(&app.package_info().version);
            for window in &app.config().app.windows {
                let dev_server = dev_server.clone();
                let page = dev_server.clone();
                let seen = checked.as_ref().map(|(check, _)| check.clone());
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
            if let Some(raise_request) = raise_request {
                if let Some((check, engine)) = &checked {
                    let (check, engine) = (check.clone(), engine.clone());
                    self_check::drive(check, app.handle().clone(), raise_request.clone(), engine);
                }
                tray(app.handle(), &title)?;
                let handle = app.handle().clone();
                thread::spawn(move || watch(&handle, &raise_request));
            }
            Ok(())
        })
        .build(context())
}

/// Writes every panic into the log: an installed app has no console. Tauri also panics when the
/// window or the tray cannot be made.
fn log_panics() {
    panic::set_hook(Box::new(|panic| {
        complain(panic);
        tracing::error!("{panic}");
    }));
}

enum Start {
    Running {
        engine: Arc<Engine>,
        raise_request: PathBuf,
    },
    /// Another process runs the engine of this data directory, and was asked for its window.
    Elsewhere,
    Failed(String),
}

/// Starts the engine with its log, as `intellect-headless` does, on the data directory of this
/// system or on `given`. `secret_store` gives the store for this directory, or why there is none.
fn start(
    given: Option<&Path>,
    secret_store: impl FnOnce(&DataDir) -> Result<Arc<dyn SecretStore>, String>,
) -> Start {
    let opened = DataDir::open(given).map_err(|error| error.to_string());
    let opened = opened.and_then(|dir| Ok((secret_store(&dir)?, dir)));
    let (store, dir) = match opened {
        Ok(opened) => opened,
        Err(why) => {
            complain(&why);
            return Start::Failed(why);
        }
    };
    let clock = Arc::new(SystemClock::start());
    // The engine starts without a log too.
    if let Err(error) = log::start(&dir, clock.clone()) {
        complain(&error);
    }
    match Engine::start(&dir, clock, Box::new(RandomIds), store) {
        Ok(engine) => Start::Running {
            engine: Arc::new(engine),
            raise_request: dir.raise_request(),
        },
        Err(error) => {
            let why = format!("the engine did not start: {error}");
            if matches!(error, StartError::AlreadyRunning) {
                // The line is in the log of the engine that runs, and that one has no fault.
                tracing::info!("{why}");
                Start::Elsewhere
            } else {
                complain(&why);
                tracing::error!("{why}");
                Start::Failed(why)
            }
        }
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

fn on_event<R: Runtime>(app: &AppHandle<R>, event: RunEvent, engine: Option<&Engine>) {
    // Without an engine there is nothing to keep running: the window closes and the app ends.
    let Some(engine) = engine else { return };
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
        // The icon in the Dock, or the app opened a second time, which starts no process there.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => {
            let _ = raise(app);
        }
        // The last event. The system's own quit ends the process right after it, so the engine
        // ends here: `shutdown` returns after the last commit, and it logs its error.
        RunEvent::Exit if engine.shutdown().is_err() => process::exit(1),
        _ => {}
    }
}

fn tray<R: Runtime>(app: &AppHandle<R>, title: &str) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, SHOW, "Show", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT, "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;
    let mut tray = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip(title)
        .on_menu_event(|app, event| match event.id().as_ref() {
            SHOW => {
                let _ = raise(app);
            }
            QUIT => app.exit(0),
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
    for window in app.webview_windows().values() {
        window.show()?;
        window.unminimize()?;
        window.set_focus()?;
    }
    Ok(())
}

/// Answers the request that a second start leaves (21 §3).
fn watch<R: Runtime>(app: &AppHandle<R>, raise_request: &Path) {
    loop {
        thread::sleep(LOOK);
        if raise_request.exists() && raise(app).is_ok() {
            // A request that stays is answered again at the next look.
            let _ = fs::remove_file(raise_request);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use runtime::engine::{DataDir, EngineError, RandomIds, SystemClock};
    use runtime::memory_store::MemoryStore;
    use std::fs;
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

    fn start(given: &Path) -> Start {
        super::start(Some(given), |_| Ok(Arc::new(MemoryStore::default())))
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
    /// `close` that comes before the loop is handled by the mock itself, without an event.
    fn run_loop(
        app: App<MockRuntime>,
        engine: Option<Arc<Engine>>,
        steps: impl FnOnce() + Send + 'static,
    ) {
        let (ready, running) = channel();
        thread::spawn(move || {
            running.recv().unwrap();
            steps();
        });
        app.run_return(move |app, event| {
            if matches!(event, RunEvent::Ready) {
                ready.send(()).unwrap();
            }
            on_event(app, event, engine.as_deref());
        });
    }

    fn failure(start: Start) -> String {
        match start {
            Start::Failed(why) => why,
            _ => panic!("it did not fail"),
        }
    }

    /// One test for every start, because the log of a process is that of its first engine.
    #[test]
    fn t_rel_016_a_start_runs_the_engine_or_leaves_it_to_the_one_that_runs() {
        let temp = Temp::new("start");
        let Start::Running {
            engine,
            raise_request,
        } = start(&temp.0)
        else {
            panic!("no engine");
        };
        assert_eq!(raise_request, temp.0.join("raise.request"));
        assert!(!raise_request.exists());
        assert!(matches!(start(&temp.0), Start::Elsewhere));
        assert!(raise_request.exists());
        let log = fs::read_to_string(temp.0.join("logs").join("intellect.log")).unwrap();
        assert!(log.contains("the engine started"), "{log}");
        assert!(
            log.contains("the engine did not start: already running"),
            "{log}"
        );
        engine.shutdown().unwrap();

        let damaged = Temp::new("damaged");
        fs::write(damaged.0.join("intellect.db"), "not a database".repeat(100)).unwrap();
        let why = failure(start(&damaged.0));
        assert!(why.starts_with("the engine did not start: "), "{why}");
        let log = fs::read_to_string(temp.0.join("logs").join("intellect.log")).unwrap();
        assert!(log.contains("ERROR") && log.contains(&why), "{log}");

        let why = failure(start(Path::new("relative")));
        assert!(why.contains("not an absolute path"), "{why}");

        // A folder that is refused stays as it is.
        let other = Temp::new("other");
        let refused = |_: &DataDir| Err("not this folder".to_owned());
        assert_eq!(
            failure(super::start(Some(&other.0), refused)),
            "not this folder"
        );
        assert_eq!(fs::read_dir(&other.0).unwrap().count(), 0);

        log_panics();
        let panicked = thread::spawn(|| panic!("no tray")).join();
        drop(panic::take_hook());
        panicked.unwrap_err();
        let log = fs::read_to_string(temp.0.join("logs").join("intellect.log")).unwrap();
        assert!(log.contains("no tray"), "{log}");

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
        assert!(source.contains("pubfnrun()->ExitCode{log_panics();"));
        // Only a self-check has another secret store than that of the computer, and only its option
        // makes one (`options`).
        let check = "letcheck=options.check.zip(options.data_dir.as_deref());\
                     letcheck=check.map(|((step,file),dir)|\
                     Arc::new(Check::new(step,file,dir,tauri::is_dev())));";
        assert!(source.contains(check), "{source}");
        assert_eq!(source.matches("Check::new(").count(), 1);
        let store = "letstarted=start(options.data_dir.as_deref(),|dir|match&check{\
                     None=>Ok(Arc::new(Keychain)),Some(check)=>check.secret_store(dir),});";
        assert!(source.contains(store), "{source}");
        assert_eq!(source.matches("Engine::start(").count(), 1);
        let quit = "letfailed=self_check::quits_a_failed_check(&event,seen.as_deref());\
                    on_event(app,event,kept.as_deref());iffailed{process::exit(1);}";
        assert!(source.contains(quit), "{source}");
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
        run_loop(app, Some(engine.clone()), move || {
            window.close().unwrap();
            // The mock loop takes a message a second.
            thread::sleep(Duration::from_millis(2_500));
            by_hand.store(true, Ordering::SeqCst);
            window.destroy().unwrap();
        });
        // The loop ends with its last window: a close that was not held back would have ended it.
        assert!(destroyed.load(Ordering::SeqCst), "the window was closed");
        let asked = engine.dispatch(r#"{"op":"system.version","request":{}}"#);
        assert!(matches!(asked, Err(EngineError::Stopped)), "{asked:?}");
    }

    #[test]
    fn without_an_engine_the_window_closes() {
        let (app, window) = app();
        let destroyed = Arc::new(AtomicBool::new(false));
        let by_hand = destroyed.clone();
        run_loop(app, None, move || {
            window.close().unwrap();
            // Only a close that was held back leaves the loop running until here.
            thread::sleep(Duration::from_secs(10));
            by_hand.store(true, Ordering::SeqCst);
            let _ = window.destroy();
        });
        assert!(!destroyed.load(Ordering::SeqCst), "the close was held back");
    }

    #[test]
    fn a_raise_request_is_removed_once_the_window_is_raised() {
        let temp = Temp::new("raise");
        let request = temp.0.join("raise.request");
        let (app, _window) = app();
        let (handle, watched) = (app.handle().clone(), request.clone());
        thread::spawn(move || watch(&handle, &watched));
        for _ in 0..2 {
            fs::write(&request, "").unwrap();
            for _ in 0..500 {
                if !request.exists() {
                    break;
                }
                thread::sleep(Duration::from_millis(10));
            }
            assert!(!request.exists());
        }
    }
}

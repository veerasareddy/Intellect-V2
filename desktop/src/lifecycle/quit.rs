//! Quit in each of its forms (08 §Platform mode, 19 §4): the entry of the tray, the entry of the
//! app's own menu with its shortcut, and the system's own quit. None of them ends the app. Each
//! brings the window forward and tells the page, which sends `system.shutdown` and shows the
//! engine's list. The app ends when the engine says that its stop is over (`accompany`).
//!
//! A page that is locked asks for the password first, and keeps the question until it is signed in.
use super::{Started, raise};
use std::fmt::{self, Display};
use tauri::menu::{Menu, MenuItem, Submenu};
use tauri::{AppHandle, Manager, Runtime};

/// The id of the entry of the app's own menu. The tray has an id of its own, because every menu
/// event goes to every handler.
pub(super) const MENU: &str = "quit-app";
/// What the page reads. A page that is not loaded yet finds the flag when it is, and takes it.
const PAGE_ASKED: &str =
    "window.__intellectQuit = true; window.dispatchEvent(new Event('intellect-quit'));";

/// Where a Quit came from, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Entry {
    Tray,
    Menu,
    /// The Dock, or any other quit that the system asks of the app. It is held back where the
    /// system lets the app hold it back.
    System,
}

impl Display for Entry {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str(match self {
            Self::Tray => "the tray",
            Self::Menu => "the menu",
            Self::System => "the system",
        })
    }
}

/// What a Quit has led to.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Asked {
    /// No engine runs, so nothing can be asked, and the app ends at once (19 §4).
    Ends,
    /// The windows that have been told.
    Pages(usize),
}

/// The app's own menu. Its Quit takes the place of the standard one, which ends the process past
/// the confirmation, and is the way to quit where the system has no tray.
pub(super) fn menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let quit = MenuItem::with_id(app, MENU, "Quit Intellect", true, Some("CmdOrCtrl+Q"))?;
    let menu = Menu::with_items(
        app,
        &[&Submenu::with_items(app, "Intellect", true, &[&quit])?],
    )?;
    #[cfg(target_os = "macos")]
    menu.append(&edit(app)?)?;
    Ok(menu)
}

/// The web view of macOS has copy and paste only through the entries of Edit.
#[cfg(target_os = "macos")]
fn edit<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Submenu<R>> {
    use tauri::menu::PredefinedMenuItem as Item;
    Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &Item::undo(app, None)?,
            &Item::redo(app, None)?,
            &Item::separator(app)?,
            &Item::cut(app, None)?,
            &Item::copy(app, None)?,
            &Item::paste(app, None)?,
            &Item::select_all(app, None)?,
        ],
    )
}

/// Brings the window forward and tells the pages. Without an engine it asks nothing.
pub(super) fn ask<R: Runtime>(app: &AppHandle<R>, started: &Started, entry: Entry) -> Asked {
    tracing::info!("quit asked by {entry}");
    if started.has_failed() {
        return Asked::Ends;
    }
    started.quit_waits();
    let _ = raise(app);
    let told = app
        .webview_windows()
        .values()
        .filter(|window| window.eval(PAGE_ASKED).is_ok())
        .count();
    Asked::Pages(told)
}

/// `ask`, and the end of the app where nothing can be asked.
pub(super) fn quit<R: Runtime>(app: &AppHandle<R>, started: &Started, entry: Entry) {
    if ask(app, started, entry) == Asked::Ends {
        app.exit(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use runtime::engine::{
        Clock, DataDir, Engine, EngineError, MonoNs, RandomIds, SystemClock, TsNs,
    };
    use runtime::memory_store::MemoryStore;
    use serde_json::{Value, json};
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::mpsc::channel;
    use std::time::Duration;
    use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
    use tauri::{App, WebviewWindowBuilder};

    /// A fresh folder under the system's temporary folder, removed at the end of the test.
    struct Temp(PathBuf);
    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-quit-{}-{test}", std::process::id());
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

    /// 10:30 in New York on Tuesday, 2026-12-29: inside the session window of REQ-API-007, at any
    /// time of the real day. The monotonic time runs on with the real one, for the engine's threads.
    struct InTheWindow(SystemClock);
    impl Clock for InTheWindow {
        fn ts_ns(&self) -> TsNs {
            TsNs(1_798_558_200_000_000_000 + self.mono_ns().0)
        }
        fn mono_ns(&self) -> MonoNs {
            self.0.mono_ns()
        }
    }

    const OWNER: &str = runtime::contract_suite::OWNER;
    const LOGIN: &str = r#"{"op":"session.login","request":{
        "command_id":"019b76da-a87b-7f5a-875c-000000000002",
        "idempotency_key":"0000000000000000000000000000000000000000000000000000000000000002",
        "body":{"password":"correct horse battery"}
    }}"#;

    fn engine(dir: &Temp) -> Arc<Engine> {
        let dir = DataDir::open(Some(&dir.0)).unwrap();
        let clock = Arc::new(InTheWindow(SystemClock::start()));
        let store = Arc::new(MemoryStore::default());
        Arc::new(Engine::start(&dir, clock, Box::new(RandomIds), store).unwrap())
    }

    fn app() -> App<MockRuntime> {
        let app = mock_builder().build(mock_context(noop_assets())).unwrap();
        WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        app
    }

    fn command(n: u32, op: &str, body: &Value) -> String {
        let command = json!({
            "command_id": format!("019b76da-a87b-7f5a-875c-{n:012x}"),
            "idempotency_key": format!("{n:064x}"),
            "body": body,
        });
        json!({"op": op, "request": command}).to_string()
    }

    fn send(engine: &Engine, n: u32, op: &str, body: &Value) -> Value {
        let answer = engine.dispatch(&command(n, op, body));
        match answer {
            Ok(answer) => serde_json::from_str(&answer).unwrap(),
            Err(EngineError::Refused(refusal)) => json!(refusal),
            Err(other) => panic!("{other}"),
        }
    }

    #[test]
    fn each_entry_tells_the_page_and_the_engine_ends_nothing() {
        let temp = Temp::new("entries");
        let engine = engine(&temp);
        engine.dispatch(OWNER).unwrap();
        let app = app();
        let started = Started::default();
        started.end(Some(engine.clone()));
        let (exits, ended) = channel();
        let (handle, request) = (app.handle().clone(), temp.0.join("raise.request"));
        super::super::accompany(&handle, &request, &started, None, raise, move |_| {
            exits.send(()).unwrap()
        });
        let mut n = 0;
        for entry in [Entry::Tray, Entry::Menu, Entry::System] {
            assert_eq!(ask(&handle, &started, entry), Asked::Pages(1), "{entry}");
            // The page asks the engine, which wants the list confirmed, and nothing has ended.
            // A token that is not of the list that was shown is no way on either.
            for token in [json!({}), json!({"token": "st_other"})] {
                n += 1;
                let asked = send(&engine, n, "system.shutdown", &token);
                assert_eq!(asked["reason_code"], "STOP_NEEDS_CONFIRMATION", "{asked}");
                assert!(ended.recv_timeout(Duration::from_millis(300)).is_err());
                assert!(!engine.waits_for_stop());
            }
        }
        engine.shutdown().unwrap();
    }

    #[test]
    fn a_confirmed_list_ends_the_app_and_nothing_before_it() {
        let temp = Temp::new("confirmed");
        let engine = engine(&temp);
        engine.dispatch(OWNER).unwrap();
        let app = app();
        let started = Started::default();
        started.end(Some(engine.clone()));
        let (exits, ended) = channel();
        let (handle, request) = (app.handle().clone(), temp.0.join("raise.request"));
        super::super::accompany(&handle, &request, &started, None, raise, move |_| {
            exits.send(()).unwrap()
        });
        assert_eq!(ask(&handle, &started, Entry::Menu), Asked::Pages(1));
        let asked = send(&engine, 1, "system.shutdown", &json!({}));
        let token = &asked["evidence"]["token"];
        assert!(token.is_string(), "{asked}");
        assert!(ended.recv_timeout(Duration::from_millis(600)).is_err());
        let done = send(&engine, 2, "system.shutdown", &json!({"token": token}));
        assert!(done.get("command_id").is_some(), "{done}");
        ended.recv_timeout(Duration::from_secs(60)).unwrap();
        engine.shutdown().unwrap();
    }

    #[test]
    fn a_locked_app_asks_for_the_password_first_and_nothing_stops_until_then() {
        let temp = Temp::new("locked");
        let engine = engine(&temp);
        engine.dispatch(OWNER).unwrap();
        let out = send(&engine, 11, "session.logout", &json!({}));
        assert!(out.get("command_id").is_some(), "{out}");
        let app = app();
        let started = Started::default();
        started.end(Some(engine.clone()));
        // The window comes forward and the page keeps the question for the sign-in.
        assert_eq!(ask(app.handle(), &started, Entry::Tray), Asked::Pages(1));
        let locked = send(&engine, 12, "system.shutdown", &json!({}));
        assert_eq!(locked["reason_code"], "NOT_LOGGED_IN", "{locked}");
        assert!(!engine.waits_for_stop());
        engine.dispatch(LOGIN).unwrap();
        let asked = send(&engine, 13, "system.shutdown", &json!({}));
        assert_eq!(asked["reason_code"], "STOP_NEEDS_CONFIRMATION", "{asked}");
        assert!(!engine.waits_for_stop());
        engine.shutdown().unwrap();
    }

    /// An update that is cut short would have to begin again at the next start (19 §4). The page
    /// shows the start and keeps the question until it can ask.
    #[test]
    fn a_quit_while_the_data_is_checked_is_kept_by_the_page_and_ends_nothing() {
        let app = app();
        let started = Started::default();
        assert_eq!(ask(app.handle(), &started, Entry::Tray), Asked::Pages(1));
        assert!(!started.has_failed());
    }

    #[test]
    fn without_an_engine_nothing_can_be_asked_and_the_app_ends() {
        let app = app();
        let started = Started::default();
        started.end(None);
        for entry in [Entry::Tray, Entry::Menu, Entry::System] {
            assert_eq!(ask(app.handle(), &started, entry), Asked::Ends);
        }
    }
    /// The window of the mock is always visible, so this one runs the real runtime on a display.
    #[test]
    fn a_quit_asked_while_the_window_is_hidden_shows_it() {
        let builder = tauri::Builder::<tauri::Wry>::new().any_thread();
        let app = builder.build(mock_context(noop_assets())).unwrap();
        let window = WebviewWindowBuilder::new(&app, "main", Default::default());
        window.build().unwrap().hide().unwrap();
        let (seen, visible) = channel();
        let started = Started::default();
        app.run_return(move |app, event| {
            if let tauri::RunEvent::Ready = event {
                let (app, seen, started) = (app.clone(), seen.clone(), started.clone());
                std::thread::spawn(move || {
                    assert_eq!(ask(&app, &started, Entry::Tray), Asked::Pages(1));
                    let window = app.get_webview_window("main").unwrap();
                    let mut shown = false;
                    for _ in 0..50 {
                        shown = window.is_visible().unwrap();
                        if shown {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    seen.send((shown, window.is_minimized().unwrap())).unwrap();
                    app.exit(0);
                });
            }
        });
        assert_eq!(visible.recv().unwrap(), (true, false));
    }
}

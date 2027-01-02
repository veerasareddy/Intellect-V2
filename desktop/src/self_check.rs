//! The self-check of the shipped app, which stands where a test driver would (25 §4, ADR-0036):
//! `--self-check <step> <result file>` runs the real shell, window and engine on the data directory
//! of `--data-dir`, writes what held and ends the app. It reaches the engine only as the page does,
//! through the page's own bridge, and the page cannot reach it.

mod pages;
mod store;

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{self, ExitCode};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::Duration;

use api::envelope::Refusal;
use api::ops::transport::Topic;
use runtime::engine::{DataDir, Engine, EngineError, SubscriberId, Subscription};
use runtime::owner::store::SecretStore;
use runtime::player::Restart;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, RunEvent, Runtime, Url, WebviewWindow};

use crate::bridge::Backend;
use crate::restart;
use store::FileStore;

/// What the web view of a self-check runs before the page's own scripts: it hears each error from
/// the first line on, and holds what `pages` asks and presses.
pub(crate) const PAGE_SCRIPT: &str = include_str!("self_check/pages.js");

/// The exit code of arguments that are refused.
pub(crate) const REFUSED: u8 = 2;

/// The limit of every wait of a self-check.
const LIMIT: Duration = Duration::from_secs(60);
/// How long one script has to answer before it is sent again: a page that is still loading gives
/// no answer at all.
const ATTEMPT: Duration = Duration::from_secs(1);
/// The pause between two looks.
const LOOK: Duration = Duration::from_millis(50);

/// What `instance` prints once its window is closed, and a second start may come.
const READY: &str = "intellect-v2: ready for a second start";
/// The notice of REQ-UI-005.
const BANNER: &str = "SIMULATED DATA — NO LIVE TRADING / NO MESSAGES SENT";
/// The value that `first` saves and `second` reads.
const KEEP: u64 = 15;
/// Another origin, at a name that never resolves (RFC 2606).
const AWAY: &str = "https://self-check.invalid/";

/// Characters of one to four bytes, repeated to about a megabyte.
const PIECE: &str = "Grüße, \"1 €\" = 漢字 𝄞\n";
const PIECES: usize = 1_000_000 / PIECE.len();
/// How often the second export repeats it: it differs from the first.
const PIECES_AGAIN: usize = 3;

/// The export that `first` saves twice, and the name that the second one gets. The web view
/// numbers a name that the person's Downloads folder holds, so the process id is part of it.
fn export() -> String {
    format!("self-check-{}.json", process::id())
}

fn export_again() -> String {
    format!("self-check-{} (1).json", process::id())
}

/// The text of the notice that can be seen: `textContent` alone also reads a hidden one.
const READ_BANNER: &str = r#"[...document.querySelectorAll('[role="note"][aria-label="Simulated data notice"]')].find((notice) => notice.checkVisibility({ opacityProperty: true, visibilityProperty: true }))?.textContent ?? null"#;
const LEAVE: &str = r#"(() => { window.__selfCheckPage = true; window.location.assign("https://self-check.invalid/"); return true })()"#;
const STILL_HERE: &str = "window.__selfCheckPage === true";
const OUTCOME: &str =
    r#"window.__selfCheck?.events?.find((message) => message.kind === "delta")?.data ?? null"#;
const SUBSCRIBE: &str = r#"{ request: { op: "subscribe", topics: ["config"] }, channel: "__CHANNEL__:" + window.__TAURI_INTERNALS__.transformCallback((raw) => { if (raw.message?.kind === "heartbeat") window.__TAURI_INTERNALS__.invoke("heartbeat", { request: { op: "heartbeat" } }); else if (raw.message !== undefined) (s.events ??= []).push(raw.message) }) }"#;
const SECTION: &str = r#"{ request: { section: "Updates & Backups" } }"#;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Step {
    First,
    Second,
    Instance,
}

impl Step {
    const ALL: [Self; 3] = [Self::First, Self::Second, Self::Instance];

    fn name(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Second => "second",
            Self::Instance => "instance",
        }
    }
}

/// What the command line asked for.
#[derive(Debug, PartialEq)]
pub(crate) struct Options {
    pub data_dir: Option<PathBuf>,
    pub check: Option<(Step, PathBuf)>,
    pub restart: Option<Restart>,
}

/// Why the command line is refused.
#[derive(Debug, PartialEq)]
pub(crate) enum BadArguments {
    /// Not an option, or one that was given before.
    Unexpected(OsString),
    NoValue(&'static str),
    NoStep(PathBuf),
    NoDataDir,
    /// Only the shell itself loads a session or says why not, to the new process of a Restart.
    NoRestart,
    NoLoad(String),
}

impl fmt::Display for BadArguments {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unexpected(argument) => write!(f, "unexpected argument {argument:?}"),
            Self::NoValue(option) => write!(f, "{option} lacks a value"),
            Self::NoStep(step) => write!(f, "no self-check step {step:?}"),
            Self::NoDataDir => f.write_str("--self-check needs --data-dir"),
            Self::NoRestart => f.write_str("--load and --not-loaded need --after-restart"),
            Self::NoLoad(value) => write!(f, "--load cannot have {value:?}"),
        }?;
        f.write_str(
            "; usage: intellect-v2 [--data-dir <path>] \
             [--self-check <first|second|instance> <result file>] \
             [--after-restart [--load <session> <starting capital> <SHIPPED|OWN> <command> | \
             --not-loaded <refusal>]]",
        )
    }
}

impl std::error::Error for BadArguments {}

/// Reads the arguments after the program's name.
pub(crate) fn options(args: impl IntoIterator<Item = OsString>) -> Result<Options, BadArguments> {
    let mut args = args.into_iter();
    let mut options = Options {
        data_dir: None,
        check: None,
        restart: None,
    };
    let mut told = None;
    while let Some(argument) = args.next() {
        if argument == "--data-dir" && options.data_dir.is_none() {
            options.data_dir = Some(value(&mut args, "--data-dir")?);
        } else if argument == "--self-check" && options.check.is_none() {
            let named = value(&mut args, "--self-check")?;
            let mut steps = Step::ALL.into_iter();
            let step = steps.find(|step| named.as_os_str() == step.name());
            let step = step.ok_or(BadArguments::NoStep(named))?;
            options.check = Some((step, value(&mut args, "--self-check")?));
        } else if argument == "--after-restart" && options.restart.is_none() {
            options.restart = Some(Restart::Normal);
        } else if argument == "--not-loaded" && told.is_none() {
            // Whatever it is: a text that cannot be read is no reason not to start.
            let why = args.next().ok_or(BadArguments::NoValue("--not-loaded"))?;
            told = Some(Restart::NotLoaded(why.to_string_lossy().into_owned()));
        } else if argument == "--load" && told.is_none() {
            let mut text = || {
                let text = value(&mut args, "--load")?.into_os_string().into_string();
                text.map_err(|_| BadArguments::NoValue("--load"))
            };
            let values = [text()?, text()?, text()?, text()?];
            let load = restart::load(values).map_err(BadArguments::NoLoad)?;
            told = Some(Restart::Load(load));
        } else {
            return Err(BadArguments::Unexpected(argument));
        }
    }
    if told.is_some() {
        if options.restart.is_none() {
            return Err(BadArguments::NoRestart);
        }
        options.restart = told;
    }
    if options.check.is_some() && options.data_dir.is_none() {
        return Err(BadArguments::NoDataDir);
    }
    Ok(options)
}

/// The next argument, which is not empty and not the name of an option.
fn value(
    args: &mut impl Iterator<Item = OsString>,
    option: &'static str,
) -> Result<PathBuf, BadArguments> {
    let value = args.next().filter(|value| {
        let bytes = value.as_encoded_bytes();
        !bytes.is_empty() && !bytes.starts_with(b"--")
    });
    value
        .map(PathBuf::from)
        .ok_or(BadArguments::NoValue(option))
}

/// What the check asks of the window.
pub(crate) trait Page {
    /// The value of `script` as JSON, if the page gives one within `limit`.
    fn eval(&self, script: &str, limit: Duration) -> Option<String>;
    /// Asks the window to close, as its close button does.
    fn close(&self) -> Result<(), String>;
    /// `None` when there is no window to ask.
    fn is_visible(&self) -> Option<bool>;
}

impl<R: Runtime> Page for WebviewWindow<R> {
    fn eval(&self, script: &str, limit: Duration) -> Option<String> {
        let (answered, answers) = channel();
        let sent = self.eval_with_callback(script, move |value| {
            let _ = answered.send(value);
        });
        sent.ok()?;
        answers.recv_timeout(limit).ok()
    }

    fn close(&self) -> Result<(), String> {
        WebviewWindow::close(self).map_err(|error| error.to_string())
    }

    fn is_visible(&self) -> Option<bool> {
        WebviewWindow::is_visible(self).ok()
    }
}

/// A check did not hold, and no further one is made.
struct Stopped;

#[derive(Default)]
struct Report {
    /// Each check by name, with the reason if it did not hold.
    checks: Vec<(&'static str, Option<String>)>,
    /// Set when the result file is written, which happens once.
    passed: Option<bool>,
}

/// One self-check.
pub(crate) struct Check {
    step: Step,
    file: PathBuf,
    /// Where the downloads of this check go.
    downloads: PathBuf,
    /// Whether this is a development build, which loads the dev server.
    dev: bool,
    limit: Duration,
    /// The page's own `system.version` call was answered.
    asked: AtomicBool,
    /// The window refused to go to `AWAY`.
    refused: AtomicBool,
    /// A download was refused.
    kept_out: AtomicBool,
    /// The stand-in for the secret store, once it has been handed out.
    store: OnceLock<Arc<dyn SecretStore>>,
    report: Mutex<Report>,
}

impl Check {
    pub(crate) fn new(step: Step, file: PathBuf, data_dir: &Path, dev: bool) -> Self {
        // The result of an earlier run must not stand for this one.
        let _ = fs::remove_file(&file);
        Self {
            step,
            file,
            downloads: data_dir.join("downloads"),
            dev,
            limit: LIMIT,
            asked: AtomicBool::new(false),
            refused: AtomicBool::new(false),
            kept_out: AtomicBool::new(false),
            store: OnceLock::new(),
            report: Mutex::default(),
        }
    }

    /// The folder below the data directory that stands where the person's Downloads folder does.
    pub(crate) fn downloads(&self) -> PathBuf {
        self.downloads.clone()
    }

    /// `first` saves a setting, so it takes only a folder without a database, never the owner's
    /// (25 §4).
    pub(crate) fn may_use(&self, data_dir: &Path) -> bool {
        let is_new = matches!(data_dir.join("intellect.db").try_exists(), Ok(false));
        self.step != Step::First || is_new
    }

    /// Never the store of the computer. The later steps take only a directory that the first one
    /// made, so no step opens anybody's own data (25 §4).
    pub(crate) fn secret_store(&self, dir: &DataDir) -> Result<Arc<dyn SecretStore>, String> {
        let store = if self.step == Step::First {
            let created = FileStore::create(dir);
            created.map_err(|error| format!("no stand-in for the secret store: {error}"))?
        } else {
            let made = FileStore::of_the_first_step(dir);
            made.ok_or("the first step did not make this data directory")?
        };
        let store: Arc<dyn SecretStore> = Arc::new(store);
        let _ = self.store.set(store.clone());
        Ok(store)
    }

    /// The engine as the bridge gets it, watched for the page's own call.
    pub(crate) fn watched(self: &Arc<Self>, engine: Arc<dyn Backend>) -> Arc<dyn Backend> {
        let check = Arc::clone(self);
        Arc::new(Watched { engine, check })
    }

    /// Notes what the window decided about `url`, and gives the decision back.
    pub(crate) fn navigated(&self, url: &Url, allowed: bool) -> bool {
        if !allowed && url.as_str() == AWAY {
            self.refused.store(true, Ordering::SeqCst);
        }
        allowed
    }

    /// Notes what was decided about a download, and gives the decision back.
    pub(crate) fn downloaded(&self, allowed: bool) -> bool {
        if !allowed {
            self.kept_out.store(true, Ordering::SeqCst);
        }
        allowed
    }

    /// Makes the checks of the step, ends the engine with `end` and writes the result.
    fn run(
        &self,
        page: &impl Page,
        raise_request: &Path,
        end: impl FnOnce() -> Result<(), String>,
    ) {
        // A check that did not hold is in the report.
        let _ = self.steps(page, raise_request);
        let _ = self.record("the engine ended cleanly", end());
        self.write();
    }

    /// Writes the result of a check that could not be made.
    pub(crate) fn fail(&self, name: &'static str, why: String) {
        let _ = self.record(name, Err::<(), _>(why));
        self.write();
    }

    /// Whether every check held. A check that has no result yet did not finish, and gets one.
    fn settle(&self) -> bool {
        if self.report().passed.is_none() {
            let why = "the app ended before the check was done".to_owned();
            self.fail("the check finished", why);
        }
        self.report().passed == Some(true)
    }

    /// The exit code of the process.
    pub(crate) fn finish(&self) -> ExitCode {
        if self.settle() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }

    fn report(&self) -> MutexGuard<'_, Report> {
        self.report.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn record<T>(&self, name: &'static str, result: Result<T, String>) -> Result<T, Stopped> {
        let why = result.as_ref().err().cloned();
        self.report().checks.push((name, why));
        result.map_err(|_| Stopped)
    }

    /// Writes the file complete or not at all, and only the first time.
    fn write(&self) {
        let mut report = self.report();
        if report.passed.is_some() {
            return;
        }
        let checks = report.checks.iter().map(|(name, why)| match why {
            None => json!({"name": name, "held": true}),
            Some(why) => json!({"name": name, "held": false, "reason": why}),
        });
        let checks: Vec<Value> = checks.collect();
        let text = json!({"step": self.step.name(), "checks": checks}).to_string();
        let mut temporary = self.file.clone().into_os_string();
        temporary.push(".tmp");
        let written = fs::write(&temporary, text).and_then(|()| fs::rename(&temporary, &self.file));
        if let Err(error) = &written {
            let _ = writeln!(io::stderr(), "intellect-v2: no result file: {error}");
        }
        let held = report.checks.iter().all(|(_, why)| why.is_none());
        report.passed = Some(held && written.is_ok());
    }

    fn steps(&self, page: &impl Page, raise_request: &Path) -> Result<(), Stopped> {
        if self.step == Step::First {
            let built = (!self.dev).then_some(());
            let built = built.ok_or("tauri::is_dev() is true".to_owned());
            self.record("the app is not a development build", built)?;
        }
        let asked = self.until(|| self.asked.load(Ordering::SeqCst).then_some(()));
        self.record("the page asked for system.version", asked)?;
        match self.step {
            Step::First => {
                self.record("the simulated-data banner is shown", self.banner(page))?;
                self.record("the window stayed on the bundled pages", self.stays(page))?;
                self.record("an owner is made on the sign-in page", self.enters(page))?;
                self.record("backups.keep = 15 is applied", self.applies(page))?;
                self.record("an export is saved and read back", self.exports(page))?;
                self.record("a second export keeps the first", self.keeps(page))?;
                self.record("a refused download leaves no file", self.leaves_none())?;
                self.pages(page)
            }
            Step::Second => {
                self.record(
                    "the password signs in on the sign-in page",
                    self.enters(page),
                )?;
                self.record("backups.keep is 15", self.kept(page))?;
                self.pages(page)
            }
            Step::Instance => self.instance(page, raise_request),
        }
    }

    /// The pages that the milestone has built, and no error on any that was opened.
    fn pages(&self, page: &impl Page) -> Result<(), Stopped> {
        let config = self.opens_config(page);
        self.record("the page Config shows Backups kept", config)?;
        let options = self.opens_options(page);
        self.record("the page Options shows the signal of the engine", options)?;
        let manual = self.opens_manual(page);
        self.record("the page Manual says why there is no chain", manual)?;
        self.record("no page raised a script error", self.raised_nothing(page))
    }

    fn banner(&self, page: &impl Page) -> Result<(), String> {
        let text = self.value(page, READ_BANNER);
        let text = text.map_err(|late| format!("no banner on the page {late}"))?;
        if text == BANNER {
            Ok(())
        } else {
            Err(format!("the banner reads {text}"))
        }
    }

    /// Sends the window away. It has to refuse, and the page has to be the one it was.
    fn stays(&self, page: &impl Page) -> Result<(), String> {
        self.value(page, LEAVE)?;
        let refused = self.until(|| self.refused.load(Ordering::SeqCst).then_some(()));
        refused.map_err(|late| format!("going to {AWAY} was not refused {late}"))?;
        if self.value(page, STILL_HERE)? == true {
            Ok(())
        } else {
            Err("the page is not the one it was".to_owned())
        }
    }

    /// Saves and applies the setting. An accepted apply is not yet a stored one, so the outcome
    /// is awaited on the topic.
    fn applies(&self, page: &impl Page) -> Result<(), String> {
        self.call(page, "subscribe", "subscribe", SUBSCRIBE)?;
        let body = format!(r#"{{ values: {{ "backups.keep": {KEEP} }} }}"#);
        let saved = self.call(page, "save", "config_save_draft", &envelope(&body))?;
        let hash = saved.get("draft_hash").ok_or("the draft has no hash")?;
        let body = format!("{{ draft_hash: {hash} }}");
        self.call(page, "apply", "config_apply", &envelope(&body))?;
        let outcome = self.value(page, OUTCOME);
        let outcome = outcome.map_err(|late| format!("no outcome on the topic config {late}"))?;
        if outcome.get("state").is_some_and(|state| state == "APPLIED") {
            Ok(())
        } else {
            Err(format!("the apply ended with {outcome}"))
        }
    }

    /// Saves about a megabyte as the pages do, and compares the whole file.
    fn exports(&self, page: &impl Page) -> Result<(), String> {
        let made = fs::create_dir_all(&self.downloads);
        made.map_err(|error| format!("no folder for the downloads: {error}"))?;
        self.value(page, &save("export", &export(), &blob(PIECES)))?;
        self.holds(&export(), PIECES)
    }

    /// Asks for two downloads that are refused, and then for one of the same name as the first. The
    /// others wait for the first refusal: with its second download the page makes WebView2 ask
    /// whether it may save several files, and one that comes meanwhile can be lost. WebKitGTK drops
    /// the `data:` one without asking the app, so nothing waits for that.
    fn keeps(&self, page: &impl Page) -> Result<(), String> {
        self.value(page, &save("text", "refused.txt", &blob(PIECES_AGAIN)))?;
        let refused = self.until(|| self.kept_out.load(Ordering::SeqCst).then_some(()));
        refused.map_err(|late| format!("refused.txt was not refused {late}"))?;
        let away = "\"data:application/json,%7B%7D\"";
        self.value(page, &save("away", "away.json", away))?;
        self.value(page, &save("again", &export(), &blob(PIECES_AGAIN)))?;
        self.holds(&export_again(), PIECES_AGAIN)?;
        self.holds(&export(), PIECES)
    }

    /// Looked at once the later export is there, so the refused ones have had their turn.
    fn leaves_none(&self) -> Result<(), String> {
        let files = self.files();
        if files == [export_again(), export()] {
            Ok(())
        } else {
            Err(format!("the folder has {files:?}"))
        }
    }

    /// Waits until the file `name` holds exactly `pieces` pieces.
    fn holds(&self, name: &str, pieces: usize) -> Result<(), String> {
        let (path, expected) = (self.downloads.join(name), PIECE.repeat(pieces));
        let held = self.until(|| {
            let read = fs::read(&path).ok()?;
            (read == expected.as_bytes()).then_some(())
        });
        held.map_err(|late| {
            let files = self.files();
            format!("{name} did not arrive whole {late}; the folder has {files:?}")
        })
    }

    fn files(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.downloads)
            .into_iter()
            .flatten()
            .flatten();
        let names = entries.map(|entry| entry.file_name().to_string_lossy().into_owned());
        let mut names: Vec<String> = names.collect();
        names.sort();
        names
    }

    fn kept(&self, page: &impl Page) -> Result<(), String> {
        let section = self.call(page, "read", "config_section", SECTION)?;
        match section.pointer("/values/backups.keep") {
            Some(value) if *value == KEEP => Ok(()),
            _ => Err(format!("the section is {section}")),
        }
    }

    fn instance(&self, page: &impl Page, raise_request: &Path) -> Result<(), Stopped> {
        let closed = page.close().and_then(|()| {
            let hidden = self.until(|| (page.is_visible() == Some(false)).then_some(()));
            hidden.map_err(|late| format!("the window was not hidden {late}"))
        });
        self.record("the closed window is hidden and the app runs", closed)?;
        let _ = writeln!(io::stdout(), "{READY}");
        let raised = self.until(|| (page.is_visible() == Some(true)).then_some(()));
        let raised = raised.map_err(|late| format!("no second start showed the window {late}"));
        self.record("the second start raised the window", raised)?;
        let removed = self.until(|| (!raise_request.exists()).then_some(()));
        let removed = removed.map_err(|late| format!("raise.request is still there {late}"));
        self.record("the raise request is removed", removed)
    }

    /// Calls a command through the page's bridge, once, and gives its answer. A refusal of the
    /// engine and a rejection of the shell are both a failure.
    fn call(
        &self,
        page: &impl Page,
        key: &str,
        command: &str,
        arguments: &str,
    ) -> Result<Value, String> {
        let got = self.value(page, &invoke(key, command, arguments));
        let got = got.map_err(|late| format!("no answer to {command} {late}"))?;
        match got.get("answer") {
            Some(answer) if answer.get("reason_code").is_none() => Ok(answer.clone()),
            _ => Err(format!("{command} answered {got}")),
        }
    }

    /// The first value of `script` that is not `null`.
    fn value(&self, page: &impl Page, script: &str) -> Result<Value, String> {
        self.until(|| {
            let text = page.eval(script, ATTEMPT.min(self.limit))?;
            let value: Value = serde_json::from_str(&text).ok()?;
            (!value.is_null()).then_some(value)
        })
    }

    /// Looks again and again until there is something or the limit has passed. A thread tells
    /// the time, because the clock is not read here.
    fn until<T>(&self, mut look: impl FnMut() -> Option<T>) -> Result<T, String> {
        let (tell, passed) = channel();
        let limit = self.limit;
        thread::spawn(move || {
            thread::sleep(limit);
            let _ = tell.send(());
        });
        loop {
            if let Some(found) = look() {
                return Ok(found);
            }
            if passed.recv_timeout(LOOK) != Err(RecvTimeoutError::Timeout) {
                return Err(format!("within {limit:?}"));
            }
        }
    }
}

/// A script that saves `address` under `name`, once. It does what `downloadText` of
/// `ui/src/shared/download.ts` does: the two belong together.
fn save(key: &str, name: &str, address: &str) -> String {
    format!(
        r#"(() => {{ const s = (window.__selfCheck ??= {{}}); if (!s.{key}) {{ s.{key} = true; const link = document.createElement("a"); link.href = {address}; link.download = "{name}"; link.click() }} return true }})()"#
    )
}

/// The address of a blob that holds `pieces` pieces.
fn blob(pieces: usize) -> String {
    let piece = json!(PIECE);
    format!(
        r#"URL.createObjectURL(new Blob([{piece}.repeat({pieces})], {{ type: "application/json" }}))"#
    )
}

/// A script that calls `command` through the bridge of the page the first time it runs, and gives
/// `null` until the answer is there. `arguments` is JavaScript and may use the store `s`.
fn invoke(key: &str, command: &str, arguments: &str) -> String {
    format!(
        r#"(() => {{ const s = (window.__selfCheck ??= {{}}); if (!("{key}" in s)) {{ s.{key} = null; window.__TAURI_INTERNALS__.invoke("{command}", {arguments}).then((answer) => {{ s.{key} = {{ answer }} }}, (error) => {{ s.{key} = {{ error: String(error) }} }}) }} return s.{key} }})()"#
    )
}

/// The arguments of a command: a new id and key, made as the page makes them (05 §1).
fn envelope(body: &str) -> String {
    format!(
        r#"(() => {{ const hex = (n) => Array.from(crypto.getRandomValues(new Uint8Array(n)), (b) => b.toString(16).padStart(2, "0")).join(""); const t = Date.now().toString(16).padStart(12, "0"); const r = hex(9); return {{ request: {{ command_id: `${{t.slice(0, 8)}}-${{t.slice(8)}}-7${{r.slice(0, 3)}}-8${{r.slice(3, 6)}}-${{r.slice(6)}}`, idempotency_key: hex(32), body: {body} }} }} }})()"#
    )
}

/// The engine behind the bridge of a self-check.
struct Watched {
    engine: Arc<dyn Backend>,
    check: Arc<Check>,
}

impl Backend for Watched {
    fn dispatch(&self, request: &str) -> Result<String, EngineError> {
        let answer = self.engine.dispatch(request);
        let asked: Option<Value> = serde_json::from_str(request).ok();
        let asked = asked.as_ref().and_then(|request| request.get("op"));
        if answer.is_ok() && asked.is_some_and(|op| op == "system.version") {
            self.check.asked.store(true, Ordering::SeqCst);
        }
        answer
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
        self.engine.subscribe(topic)
    }

    fn unsubscribe(&self, id: SubscriberId) -> Result<(), EngineError> {
        self.engine.unsubscribe(id)
    }

    fn resync(&self, id: Option<SubscriberId>) -> Result<(), EngineError> {
        self.engine.resync(id)
    }
}

/// Runs the check on the window `main`, on a thread of its own, and then ends the app.
pub(crate) fn drive<R: Runtime>(
    check: Arc<Check>,
    app: AppHandle<R>,
    raise_request: PathBuf,
    engine: Arc<Engine>,
) {
    thread::spawn(move || {
        on_window(&check, &app, &raise_request, &engine);
        app.exit(0);
    });
}

fn on_window<R: Runtime>(check: &Check, app: &AppHandle<R>, raise_request: &Path, engine: &Engine) {
    match app.get_webview_window("main") {
        Some(window) => check.run(&window, raise_request, || {
            engine.shutdown().map_err(|error| error.to_string())
        }),
        None => check.fail("the window opened", "there is no window main".to_owned()),
    }
}

/// The system's own quit ends the process right after its last event, with the exit code 0. So a
/// check that has not held by then ends it itself.
pub(crate) fn quits_a_failed_check(event: &RunEvent, check: Option<&Check>) -> bool {
    matches!(event, RunEvent::Exit) && check.is_some_and(|check| !check.settle())
}

#[cfg(test)]
mod tests {
    use super::*;
    use api::ops::session::Secret;
    use api::types::market::PlayedWith;
    use runtime::contract_suite::OWNER;
    use runtime::engine::{RandomIds, SystemClock};
    use runtime::memory_store::MemoryStore;
    use runtime::owner::store::StoreError;
    use runtime::player::Load;
    use std::cell::RefCell;
    use std::sync::atomic::AtomicU32;
    use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
    use tauri::{App, WebviewWindowBuilder};

    /// A fresh folder under the system's temporary folder, removed at the end of the test.
    struct Temp(PathBuf);

    impl Temp {
        fn new(test: &str) -> Self {
            static FOLDERS: AtomicU32 = AtomicU32::new(0);
            let number = FOLDERS.fetch_add(1, Ordering::Relaxed);
            let name = format!("intellect-check-{}-{number}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        fn result(&self) -> PathBuf {
            self.0.join("result.json")
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn data(folder: &Path) -> DataDir {
        DataDir::open(Some(folder)).unwrap()
    }

    /// An engine as a person starts it, but with a store in memory.
    fn engine(folder: &Path) -> Arc<Engine> {
        let (clock, store) = (Arc::new(SystemClock::start()), MemoryStore::default());
        let ids = Box::new(RandomIds);
        Arc::new(Engine::start(&data(folder), clock, ids, Arc::new(store)).unwrap())
    }

    fn words(line: &str) -> Vec<OsString> {
        line.split_whitespace().map(OsString::from).collect()
    }

    #[test]
    fn the_arguments_are_read_in_any_order() {
        let none = options(Vec::new()).unwrap();
        assert_eq!((none.data_dir, none.check), (None, None));
        let data = options(words("--data-dir /d")).unwrap();
        assert_eq!((data.data_dir, data.check), (Some("/d".into()), None));
        for step in Step::ALL {
            let name = step.name();
            for line in [
                format!("--data-dir /d --self-check {name} r.json"),
                format!("--self-check {name} r.json --data-dir /d"),
            ] {
                let read = options(words(&line)).unwrap();
                assert_eq!(read.data_dir, Some("/d".into()), "{line}");
                assert_eq!(read.check, Some((step, "r.json".into())), "{line}");
            }
        }
        assert_eq!(Step::ALL.map(Step::name), ["first", "second", "instance"]);
    }

    /// What the old process of a Restart gives is what the new one reads, on the same folder.
    #[test]
    fn the_new_process_of_a_restart_reads_what_the_old_one_gives() {
        let load = |runs| Load {
            session: "2026-11-12 SPX \"full\"".to_owned(),
            start_capital: "25000.50".parse().unwrap(),
            runs,
            command_id: "019b76da-a87b-7f5a-875c-000000000001".to_owned(),
        };
        let restarts = [
            Restart::Normal,
            Restart::Load(load(PlayedWith::Shipped)),
            Restart::Load(load(PlayedWith::Own)),
            // Also one that nobody can read: the engine says so and starts.
            Restart::NotLoaded(r#"{"reason_code":"A \"B\" — 日本 \\"}"#.to_owned()),
            Restart::NotLoaded("--load".to_owned()),
            Restart::NotLoaded(String::new()),
        ];
        for data_dir in [None, Some(Path::new("/a folder/d"))] {
            for restart in restarts.iter().cloned() {
                let read = options(restart::arguments(&restart, data_dir)).unwrap();
                assert_eq!(read.data_dir.as_deref(), data_dir);
                assert_eq!(read.restart, Some(restart));
                assert_eq!(read.check, None);
            }
        }
        assert_eq!(options(words("--data-dir /d")).unwrap().restart, None);
    }

    #[test]
    fn anything_else_is_refused_with_one_line() {
        use BadArguments::{NoDataDir, NoLoad, NoRestart, NoStep, NoValue, Unexpected};
        let unexpected = |word: &str| Unexpected(word.into());
        let cases = [
            ("--load sample 25000.00 SHIPPED c", NoRestart),
            ("--data-dir /d --load sample 25000.00 SHIPPED c", NoRestart),
            ("--not-loaded why", NoRestart),
            ("--after-restart --not-loaded", NoValue("--not-loaded")),
            (
                "--after-restart --not-loaded why --load s 1.00 OWN c",
                unexpected("--load"),
            ),
            ("--after-restart --load", NoValue("--load")),
            ("--after-restart --load s 1.00 OWN", NoValue("--load")),
            ("--after-restart --load s 0.00 OWN c", NoLoad("0.00".into())),
            ("--after-restart --load s 1.00 own c", NoLoad("own".into())),
            (
                "--after-restart --load sample --data-dir /d",
                NoValue("--load"),
            ),
            (
                "--after-restart --after-restart",
                unexpected("--after-restart"),
            ),
            (
                "--after-restart --load s 1.00 OWN c --load s 1.00 OWN c",
                unexpected("--load"),
            ),
            ("--nonsense", unexpected("--nonsense")),
            ("/d", unexpected("/d")),
            ("--data-dir /d more", unexpected("more")),
            ("--data-dir=/d", unexpected("--data-dir=/d")),
            ("--data-dir /d --data-dir /e", unexpected("--data-dir")),
            (
                "--data-dir /d --self-check first r --self-check first r",
                unexpected("--self-check"),
            ),
            ("--data-dir", NoValue("--data-dir")),
            ("--data-dir --self-check first r", NoValue("--data-dir")),
            ("--data-dir /d --self-check", NoValue("--self-check")),
            ("--data-dir /d --self-check first", NoValue("--self-check")),
            ("--self-check first --data-dir /d", NoValue("--self-check")),
            ("--data-dir /d --self-check third r", NoStep("third".into())),
            ("--self-check first r", NoDataDir),
        ];
        for (line, expected) in cases {
            let refused = options(words(line)).unwrap_err();
            assert_eq!(refused, expected, "{line}");
            let said = refused.to_string();
            assert!(!said.contains('\n') && said.contains("usage: "), "{said}");
        }
        let empty = vec![OsString::from("--data-dir"), OsString::new()];
        assert_eq!(options(empty).unwrap_err(), NoValue("--data-dir"));
    }

    /// A page that answers each script as the real one would, unless a test says otherwise.
    struct Fake {
        check: Arc<Check>,
        banner: Option<Value>,
        refuses: bool,
        /// Whether the window refuses `refused.txt`.
        keeps_out: bool,
        still_here: bool,
        subscribe: Value,
        save: Value,
        apply: Value,
        read: Value,
        outcome: Option<Value>,
        /// What `close` does to the window.
        close: Result<(), String>,
        visible: RefCell<Vec<Option<bool>>>,
        scripts: RefCell<Vec<String>>,
        /// The files that the web view writes for each download, by the key of its script.
        writes: Vec<(&'static str, String, String)>,
        /// A script that holds this text never finds what it needs.
        missing: Option<&'static str>,
        /// What the page noted of its errors.
        errors: Value,
    }

    impl Fake {
        fn new(check: &Arc<Check>) -> Self {
            Self {
                check: check.clone(),
                banner: Some(json!(BANNER)),
                refuses: true,
                keeps_out: true,
                still_here: true,
                subscribe: json!({"answer": null}),
                save: json!({"answer": {"command_id": "c", "draft_hash": "9f"}}),
                apply: json!({"answer": {"command_id": "c"}}),
                read: json!({"answer": {"values": {"backups.keep": 15}}}),
                outcome: Some(json!({"state": "APPLIED", "version": 2})),
                close: Ok(()),
                // Taken from the end; the last one stays.
                visible: RefCell::new(vec![Some(true), Some(false), Some(true)]),
                scripts: RefCell::default(),
                writes: vec![
                    ("export", export(), PIECE.repeat(PIECES)),
                    ("again", export_again(), PIECE.repeat(PIECES_AGAIN)),
                ],
                missing: None,
                errors: json!([]),
            }
        }
    }

    impl Page for Fake {
        fn eval(&self, script: &str, _: Duration) -> Option<String> {
            self.scripts.borrow_mut().push(script.to_owned());
            if self.missing.is_some_and(|text| script.contains(text)) {
                return None;
            }
            let value = if script == pages::DRAW {
                json!(DRAWN)
            } else if script == pages::ERRORS {
                self.errors.clone()
            } else if [
                pages::SIGNED_IN,
                pages::CONFIG_SHOWN,
                pages::OPTIONS_SHOWN,
                pages::MANUAL_SHOWN,
            ]
            .contains(&script)
                || script.starts_with("window.__selfCheck.fill(")
                || script.starts_with("window.__selfCheck.press(")
            {
                json!(true)
            } else if script == READ_BANNER {
                self.banner.clone()?
            } else if script == LEAVE {
                let away = Url::parse(AWAY).unwrap();
                if self.refuses {
                    self.check.navigated(&away, false);
                }
                json!(true)
            } else if script.contains("link.click()") {
                // As on Linux, nobody asks about the `data:` one.
                if script.contains("s.text = true") {
                    self.check.downloaded(!self.keeps_out);
                } else if !script.contains("s.away = true") {
                    self.check.downloaded(true);
                }
                for (key, name, text) in &self.writes {
                    if script.contains(&format!("s.{key} = true")) {
                        fs::write(self.check.downloads.join(name), text).unwrap();
                    }
                }
                json!(true)
            } else if script == STILL_HERE {
                json!(self.still_here)
            } else if script == OUTCOME {
                self.outcome.clone()?
            } else if script.contains(r#"invoke("subscribe""#) {
                self.subscribe.clone()
            } else if script.contains(r#"invoke("config_save_draft""#) {
                self.save.clone()
            } else if script.contains(r#"invoke("config_apply""#) {
                self.apply.clone()
            } else if script.contains(r#"invoke("config_section""#) {
                self.read.clone()
            } else {
                panic!("{script}")
            };
            Some(value.to_string())
        }

        fn close(&self) -> Result<(), String> {
            self.close.clone()
        }

        fn is_visible(&self) -> Option<bool> {
            let mut visible = self.visible.borrow_mut();
            if visible.len() > 1 {
                visible.pop().unwrap()
            } else {
                visible[0]
            }
        }
    }

    fn check(temp: &Temp, step: Step) -> Arc<Check> {
        let mut check = Check::new(step, temp.result(), &temp.0, false);
        assert_eq!(check.limit, LIMIT);
        assert_eq!(check.downloads(), temp.0.join("downloads"));
        check.limit = Duration::from_millis(200);
        check.asked.store(true, Ordering::SeqCst);
        // What the stand-in holds after the first step.
        let store = MemoryStore::default();
        let item = Secret::new(DRAWN.to_owned());
        store.write(pages::PASSWORD_ITEM, &item).unwrap();
        assert!(check.store.set(Arc::new(store)).is_ok());
        Arc::new(check)
    }

    const DRAWN: &str = "0123456789abcdef";

    /// The checks of the written result.
    fn written(temp: &Temp, step: &str) -> Vec<(String, bool, String)> {
        let text = fs::read_to_string(temp.result()).unwrap();
        let result: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(result["step"], step);
        assert!(!temp.0.join("result.json.tmp").exists());
        let checks = result["checks"].as_array().unwrap().iter();
        checks
            .map(|check| {
                let name = check["name"].as_str().unwrap().to_owned();
                let held = check["held"].as_bool().unwrap();
                let reason = check["reason"].as_str().unwrap_or_default().to_owned();
                assert_eq!(held, check.get("reason").is_none(), "{text}");
                (name, held, reason)
            })
            .collect()
    }

    fn code(code: ExitCode) -> String {
        format!("{code:?}")
    }

    const FIRST: [&str; 14] = [
        "the app is not a development build",
        "the page asked for system.version",
        "the simulated-data banner is shown",
        "the window stayed on the bundled pages",
        "an owner is made on the sign-in page",
        "backups.keep = 15 is applied",
        "an export is saved and read back",
        "a second export keeps the first",
        "a refused download leaves no file",
        "the page Config shows Backups kept",
        "the page Options shows the signal of the engine",
        "the page Manual says why there is no chain",
        "no page raised a script error",
        "the engine ended cleanly",
    ];

    #[test]
    fn the_first_step_saves_as_the_pages_do_and_asks_for_two_refused_downloads() {
        let temp = Temp::new("saves");
        let check = check(&temp, Step::First);
        let page = Fake::new(&check);
        check.run(&page, &temp.0.join("raise.request"), || Ok(()));
        let scripts = page.scripts.borrow();
        let saves: Vec<&String> = scripts
            .iter()
            .filter(|s| s.contains("link.click()"))
            .collect();
        let piece = json!(PIECE).to_string();
        let blob = |n: usize| format!("new Blob([{piece}.repeat({n})]");
        // The id keeps a file of the person's Downloads folder from changing the name.
        let file = format!("self-check-{}.json", std::process::id());
        let expected = [
            ("export", file.as_str(), blob(PIECES)),
            ("text", "refused.txt", blob(PIECES_AGAIN)),
            (
                "away",
                "away.json",
                "\"data:application/json,%7B%7D\"".to_owned(),
            ),
            ("again", file.as_str(), blob(PIECES_AGAIN)),
        ];
        assert_eq!(saves.len(), expected.len());
        for (script, (key, name, address)) in saves.iter().zip(expected) {
            assert!(script.contains(&format!("if (!s.{key}) {{ s.{key} = true;")));
            assert!(
                script.contains(&format!("link.download = \"{name}\"")),
                "{script}"
            );
            assert!(script.contains(&address), "{key}");
        }
        // About a megabyte, with characters of two, three and four bytes.
        assert!((999_000..=1_000_000).contains(&PIECE.repeat(PIECES).len()));
        for length in 1..=4 {
            assert!(PIECE.chars().any(|c| c.len_utf8() == length), "{length}");
        }
    }

    /// Each row: what the web view writes wrongly, the check that fails and a part of its reason.
    #[test]
    fn a_download_that_is_not_as_asked_fails_its_check() {
        type Spoil = fn(&mut Fake);
        let first = format!("{} did not arrive whole", export());
        let second = format!("{} did not arrive whole", export_again());
        let cut = format!("{first} within 200ms; the folder has [\"{}\"]", export());
        let cases: [(Spoil, usize, &str); 10] = [
            // Nothing arrives.
            (|page| page.writes.clear(), 6, &first),
            // Cut short.
            (|page| page.writes[0].2.truncate(PIECE.len()), 6, &cut),
            // Of the same length, with one byte that differs.
            (
                |page| page.writes[0].2 = page.writes[0].2.replacen('G', "H", 1),
                6,
                &first,
            ),
            (
                |page| page.writes[0].1 = "uuid.json".to_owned(),
                6,
                "[\"uuid.json\"]",
            ),
            (|page| page.writes.truncate(1), 7, &second),
            // The second one waits for a refusal.
            (
                |page| page.keeps_out = false,
                7,
                "refused.txt was not refused within 200ms",
            ),
            // The second one replaced the first.
            (|page| page.writes[1].1 = export(), 7, &second),
            // Both stand, and the first was changed.
            (
                |page| page.writes.push(("again", export(), "x".to_owned())),
                7,
                &first,
            ),
            (
                |page| {
                    page.writes
                        .push(("away", "away.json".to_owned(), "{}".to_owned()));
                },
                8,
                "the folder has [\"away.json\", ",
            ),
            (
                |page| {
                    page.writes
                        .push(("text", "refused.txt".to_owned(), String::new()));
                },
                8,
                "\"refused.txt\"",
            ),
        ];
        for (spoil, failed, reason) in cases {
            let temp = Temp::new("download");
            let check = check(&temp, Step::First);
            let mut page = Fake::new(&check);
            spoil(&mut page);
            check.run(&page, &temp.0.join("raise.request"), || Ok(()));
            let checks = written(&temp, "first");
            assert_eq!(checks.len(), failed + 2, "{reason}: {checks:?}");
            let (name, held, why) = &checks[failed];
            assert_eq!((name.as_str(), *held), (FIRST[failed], false), "{reason}");
            assert!(why.contains(reason), "{reason}: {why}");
        }

        let temp = Temp::new("no-folder");
        fs::write(temp.0.join("downloads"), "").unwrap();
        let check = check(&temp, Step::First);
        check.run(&Fake::new(&check), &temp.0.join("raise.request"), || Ok(()));
        let checks = written(&temp, "first");
        assert!(
            checks[6].2.starts_with("no folder for the downloads"),
            "{checks:?}"
        );
    }

    #[test]
    fn every_check_of_the_first_step_holds_on_a_good_page() {
        let temp = Temp::new("good");
        let check = check(&temp, Step::First);
        let page = Fake::new(&check);
        check.run(&page, &temp.0.join("raise.request"), || Ok(()));
        let checks = written(&temp, "first");
        let names: Vec<_> = checks.iter().map(|(name, ..)| name.as_str()).collect();
        assert_eq!(names, FIRST);
        assert!(checks.iter().all(|(_, held, _)| *held), "{checks:?}");
        assert_eq!(code(check.finish()), code(ExitCode::SUCCESS));

        let scripts = page.scripts.borrow().join("\n");
        // The page's own bridge, with the setting and the hash of the saved draft.
        assert!(scripts.contains(r#"body: { values: { "backups.keep": 15 } }"#));
        assert!(scripts.contains(r#"body: { draft_hash: "9f" }"#));
        let order = ["subscribe", "config_save_draft", "config_apply"];
        let at = order.map(|command| scripts.find(&format!(r#"invoke("{command}""#)).unwrap());
        assert!(at[0] < at[1] && at[1] < at[2], "{at:?}");
        assert!(LEAVE.contains(AWAY));
    }

    /// Each row: what is wrong, the check that fails and a part of its reason.
    #[test]
    fn a_step_stops_at_the_first_check_that_does_not_hold_and_says_why() {
        type Spoil = fn(&mut Fake);
        let cases: [(Spoil, usize, &str); 25] = [
            (
                // The script of the web view did not run, so nothing listened.
                |page| page.missing = Some("?.errors"),
                12,
                "within 200ms",
            ),
            (|page| page.missing = Some(".draw()"), 4, "within 200ms"),
            (
                |page| page.missing = Some(".fill("),
                4,
                "no 2 password fields within 200ms",
            ),
            (
                |page| page.missing = Some(r#"press("create")"#),
                4,
                "no button to press for create",
            ),
            (
                |page| page.missing = Some(r#"press("written")"#),
                4,
                "no button to press for written",
            ),
            (
                |page| page.missing = Some(".signedIn()"),
                4,
                "the pages did not open within 200ms",
            ),
            (
                |page| page.missing = Some(".configShown()"),
                9,
                "no heading, or no Backups kept of 15",
            ),
            (
                |page| page.missing = Some(r#"press("options")"#),
                10,
                "no button to press for options",
            ),
            (
                |page| page.missing = Some(".optionsShown()"),
                10,
                "no heading, or no signal on the page Options",
            ),
            (
                |page| page.missing = Some(r#"press("manual")"#),
                11,
                "no button to press for manual",
            ),
            (
                |page| page.missing = Some(".manualShown()"),
                11,
                "no heading, or not why there is no chain",
            ),
            (
                |page| page.errors = json!(["TypeError: x is not a function"]),
                12,
                "the page raised [\"TypeError: x is not a function\"]",
            ),
            (
                |page| page.banner = None,
                2,
                "no banner on the page within 200ms",
            ),
            (
                |page| page.banner = Some(json!("SIMULATED DATA")),
                2,
                "the banner reads",
            ),
            (
                |page| page.refuses = false,
                3,
                "was not refused within 200ms",
            ),
            (|page| page.still_here = false, 3, "not the one it was"),
            (
                |page| page.subscribe = json!({"error": "not allowed"}),
                5,
                "subscribe answered",
            ),
            (
                |page| page.save = json!({"answer": {"reason_code": "INVALID_SHAPE"}}),
                5,
                "config_save_draft answered",
            ),
            (
                |page| page.save = json!({"answer": {"command_id": "c"}}),
                5,
                "the draft has no hash",
            ),
            (
                |page| page.save = json!(null),
                5,
                "no answer to config_save_draft within",
            ),
            (
                |page| page.apply = json!({"answer": {"reason_code": "UNKNOWN_ID"}}),
                5,
                "config_apply answered",
            ),
            (
                |page| page.outcome = None,
                5,
                "no outcome on the topic config within",
            ),
            (|page| page.outcome = Some(json!(null)), 5, "no outcome"),
            (
                |page| page.outcome = Some(json!({"state": "REJECTED"})),
                5,
                "the apply ended with",
            ),
            (
                |page| page.outcome = Some(json!({"version": 2})),
                5,
                "the apply ended with",
            ),
        ];
        for (spoil, failed, reason) in cases {
            let temp = Temp::new("spoilt");
            let check = check(&temp, Step::First);
            let mut page = Fake::new(&check);
            spoil(&mut page);
            check.run(&page, &temp.0.join("raise.request"), || Ok(()));
            let checks = written(&temp, "first");
            // The failed check, and after it only the end of the engine.
            assert_eq!(checks.len(), failed + 2, "{reason}: {checks:?}");
            let (name, held, why) = &checks[failed];
            assert_eq!((name.as_str(), *held), (FIRST[failed], false), "{reason}");
            assert!(why.contains(reason), "{reason}: {why}");
            assert!(checks[failed + 1].1, "{checks:?}");
            assert_eq!(code(check.finish()), code(ExitCode::FAILURE), "{reason}");
        }
    }

    #[test]
    fn a_development_build_a_silent_page_and_a_bad_end_fail() {
        let temp = Temp::new("dev");
        let mut dev = Check::new(Step::First, temp.result(), &temp.0, true);
        dev.limit = Duration::from_millis(200);
        let dev = Arc::new(dev);
        dev.run(&Fake::new(&dev), &temp.0, || Ok(()));
        let checks = written(&temp, "first");
        assert_eq!((checks[0].0.as_str(), checks[0].1), (FIRST[0], false));
        assert_eq!(checks.len(), 2, "{checks:?}");

        let temp = Temp::new("silent");
        let silent = check(&temp, Step::Second);
        silent.asked.store(false, Ordering::SeqCst);
        silent.run(&Fake::new(&silent), &temp.0, || Ok(()));
        let checks = written(&temp, "second");
        assert_eq!((checks[0].0.as_str(), checks[0].1), (FIRST[1], false));
        assert_eq!(code(silent.finish()), code(ExitCode::FAILURE));

        let temp = Temp::new("end");
        let badly = check(&temp, Step::Second);
        badly.run(&Fake::new(&badly), &temp.0, || {
            Err("the core panicked".to_owned())
        });
        let checks = written(&temp, "second");
        let last = checks.last().unwrap();
        assert_eq!(
            (last.0.as_str(), last.1),
            ("the engine ended cleanly", false)
        );
        assert_eq!(last.2, "the core panicked");
        assert_eq!(code(badly.finish()), code(ExitCode::FAILURE));
    }

    #[test]
    fn the_second_step_reads_the_setting_through_the_handler() {
        let temp = Temp::new("second");
        let check_15 = check(&temp, Step::Second);
        let page = Fake::new(&check_15);
        check_15.run(&page, &temp.0, || Ok(()));
        let checks = written(&temp, "second");
        let names: Vec<_> = checks.iter().map(|(name, ..)| name.as_str()).collect();
        let expected = [
            FIRST[1],
            "the password signs in on the sign-in page",
            "backups.keep is 15",
            FIRST[9],
            FIRST[10],
            FIRST[11],
            FIRST[12],
            FIRST[13],
        ];
        assert_eq!(names, expected);
        assert!(checks.iter().all(|(_, held, _)| *held), "{checks:?}");
        assert_eq!(code(check_15.finish()), code(ExitCode::SUCCESS));
        let scripts = page.scripts.borrow().join("\n");
        assert!(scripts.contains(r#"request: { section: "Updates & Backups" }"#));
        // It signs in with the password that the first step kept, leaves the set-up list, and makes
        // no owner.
        assert!(scripts.contains(&pages::fill(1, DRAWN)));
        assert!(scripts.contains(&pages::press("sign_in")));
        assert!(scripts.contains(&pages::press("dashboard")));
        assert!(!scripts.contains(&pages::press("create")) && !scripts.contains(pages::DRAW));

        // Without that password, or without the stand-in, nothing is typed.
        for stored in [true, false] {
            let temp = Temp::new("no-password");
            let mut none = Check::new(Step::Second, temp.result(), &temp.0, false);
            none.limit = Duration::from_millis(200);
            none.asked.store(true, Ordering::SeqCst);
            if stored {
                assert!(none.store.set(Arc::new(MemoryStore::default())).is_ok());
            }
            let none = Arc::new(none);
            let page = Fake::new(&none);
            none.run(&page, &temp.0, || Ok(()));
            let why = &written(&temp, "second")[1].2;
            let expected = if stored {
                "no password of the first step"
            } else {
                "no stand-in for the secret store"
            };
            assert_eq!(why, expected);
            let scripts = page.scripts.borrow().join("\n");
            assert!(!scripts.contains(r#"input[type="password"]"#), "{scripts}");
        }

        for values in [json!({"backups.keep": 14}), json!({})] {
            let temp = Temp::new("other");
            let check = check(&temp, Step::Second);
            let mut page = Fake::new(&check);
            page.read = json!({"answer": {"values": values}});
            check.run(&page, &temp.0, || Ok(()));
            let checks = written(&temp, "second");
            assert!(!checks[2].1 && checks[2].2.starts_with("the section is"));
        }
    }

    /// The first step types its own password twice, keeps it for the second, and presses each
    /// button once, in the order a person would. No result file holds the password.
    #[test]
    fn the_first_step_makes_the_owner_as_a_person_would_and_opens_the_page_config() {
        let temp = Temp::new("enters");
        let check = check(&temp, Step::First);
        let kept = check.store.get().unwrap().clone();
        let old = Secret::new("old".to_owned());
        kept.write(pages::PASSWORD_ITEM, &old).unwrap();
        let page = Fake::new(&check);
        check.run(&page, &temp.0.join("raise.request"), || Ok(()));
        let item = kept.read(pages::PASSWORD_ITEM).unwrap().unwrap();
        assert_eq!(item.text(), DRAWN);

        let scripts = page.scripts.borrow();
        let filled = pages::fill(2, DRAWN);
        let order = [
            pages::DRAW.to_owned(),
            filled.clone(),
            pages::press("create"),
            pages::press("written"),
            pages::press("dashboard"),
            pages::SIGNED_IN.to_owned(),
            pages::press("config"),
            pages::press("section"),
            pages::CONFIG_SHOWN.to_owned(),
            pages::press("options"),
            pages::OPTIONS_SHOWN.to_owned(),
            pages::press("manual"),
            pages::MANUAL_SHOWN.to_owned(),
            pages::ERRORS.to_owned(),
        ];
        let at = order.map(|script| scripts.iter().position(|one| *one == script).unwrap());
        assert!(at.is_sorted(), "{at:?}");
        assert_eq!(filled, format!(r#"window.__selfCheck.fill(2, "{DRAWN}")"#));
        // What these scripts do on a page is tried in a browser, on `pages.js` as it stands.
        assert!(PAGE_SCRIPT.contains(&format!("=== '{KEEP}'")));
        assert!(!fs::read_to_string(temp.result()).unwrap().contains(DRAWN));
    }

    /// The password goes into the stand-in that the engine was given.
    #[test]
    fn the_stand_in_that_is_handed_out_keeps_the_password() {
        let temp = Temp::new("handed-out");
        let mut first = Check::new(Step::First, temp.result(), &temp.0, false);
        first.limit = Duration::from_millis(200);
        first.asked.store(true, Ordering::SeqCst);
        let first = Arc::new(first);
        let store = first.secret_store(&data(&temp.0)).unwrap();
        first.run(&Fake::new(&first), &temp.0.join("raise.request"), || Ok(()));
        let item = store.read(pages::PASSWORD_ITEM).unwrap().unwrap();
        assert_eq!(item.text(), DRAWN);
    }

    #[test]
    fn the_instance_step_closes_waits_for_the_window_and_for_the_request_to_go() {
        const CHECKS: [&str; 3] = [
            "the closed window is hidden and the app runs",
            "the second start raised the window",
            "the raise request is removed",
        ];
        let temp = Temp::new("instance");
        let request = temp.0.join("raise.request");
        let good = check(&temp, Step::Instance);
        good.run(&Fake::new(&good), &request, || Ok(()));
        let checks = written(&temp, "instance");
        let names: Vec<_> = checks.iter().map(|(name, ..)| name.as_str()).collect();
        assert_eq!(names[1..4], CHECKS);
        assert_eq!(code(good.finish()), code(ExitCode::SUCCESS));

        type Spoil = fn(&mut Fake);
        let cases: [(Spoil, usize, &str); 5] = [
            // Still shown after the close: nothing hides it.
            (
                |page| *page.visible.borrow_mut() = vec![Some(true)],
                0,
                "was not hidden within",
            ),
            // The window is gone.
            (
                |page| *page.visible.borrow_mut() = vec![None],
                0,
                "was not hidden within",
            ),
            (
                |page| page.close = Err("no such window".to_owned()),
                0,
                "no such window",
            ),
            (
                |page| *page.visible.borrow_mut() = vec![Some(false)],
                1,
                "no second start showed the window",
            ),
            // Hidden, and then gone.
            (
                |page| *page.visible.borrow_mut() = vec![None, Some(false)],
                1,
                "no second start showed the window",
            ),
        ];
        for (spoil, failed, reason) in cases {
            let temp = Temp::new("not-raised");
            let check = check(&temp, Step::Instance);
            let mut page = Fake::new(&check);
            spoil(&mut page);
            check.run(&page, &temp.0.join("raise.request"), || Ok(()));
            let checks = written(&temp, "instance");
            let (name, held, why) = &checks[failed + 1];
            assert_eq!((name.as_str(), *held), (CHECKS[failed], false), "{reason}");
            assert!(why.contains(reason), "{reason}: {why}");
            assert_eq!(checks.len(), failed + 3, "{checks:?}");
        }

        let temp = Temp::new("request-stays");
        let request = temp.0.join("raise.request");
        fs::write(&request, "").unwrap();
        let stays = check(&temp, Step::Instance);
        stays.run(&Fake::new(&stays), &request, || Ok(()));
        let checks = written(&temp, "instance");
        assert_eq!((checks[3].0.as_str(), checks[3].1), (CHECKS[2], false));
        assert!(checks[3].2.contains("raise.request is still there"));
    }

    #[test]
    fn a_result_is_written_once_and_a_check_without_one_or_without_a_file_fails() {
        let temp = Temp::new("once");
        let ended = check(&temp, Step::Instance);
        assert_eq!(code(ended.finish()), code(ExitCode::FAILURE));
        let checks = written(&temp, "instance");
        assert_eq!(checks[0].0, "the check finished");
        assert!(checks[0].2.contains("ended before the check was done"));
        ended.fail("late", "too late".to_owned());
        assert_eq!(written(&temp, "instance").len(), 1);

        let temp = Temp::new("nowhere");
        let result = temp.0.join("missing/result");
        let mut nowhere = Check::new(Step::Second, result, &temp.0, false);
        nowhere.limit = Duration::from_millis(200);
        nowhere.asked.store(true, Ordering::SeqCst);
        let nowhere = Arc::new(nowhere);
        nowhere.run(&Fake::new(&nowhere), &temp.0, || Ok(()));
        assert_eq!(code(nowhere.finish()), code(ExitCode::FAILURE));
    }

    #[test]
    fn a_new_check_removes_the_result_of_an_earlier_one() {
        let temp = Temp::new("earlier");
        fs::write(temp.result(), "held").unwrap();
        check(&temp, Step::First);
        assert!(!temp.result().exists());
    }

    #[test]
    fn only_the_step_that_saves_needs_a_folder_without_a_database() {
        let temp = Temp::new("owner");
        let may_use = |dir: &Path| Step::ALL.map(|step| check(&temp, step).may_use(dir));
        assert_eq!(may_use(&temp.0), [true; 3]);
        assert_eq!(may_use(&temp.0.join("missing")), [true; 3]);
        drop(engine(&temp.0));
        assert_eq!(may_use(&temp.0), [false, true, true]);
    }

    /// A normal start has no `Check`, and nothing else gives a stand-in out.
    #[test]
    fn the_stand_in_is_made_by_the_first_step_and_kept_for_the_later_ones_in_its_folder_only() {
        let temp = Temp::new("stand-in");
        let store = |step, folder: &str| {
            let store = check(&temp, step).secret_store(&data(&temp.0.join(folder)));
            store.map_err(|why| why.split(':').next().unwrap().to_owned())
        };
        let made = store(Step::First, "run").unwrap();
        let text = |item: Option<Secret>| item.map(|item| item.text().to_owned());
        assert_eq!(text(made.read("a").unwrap()), None);
        for (name, item) in [("a", "1"), ("b", "2"), ("a", "3")] {
            made.write(name, &Secret::new(item.to_owned())).unwrap();
        }
        for step in [Step::Second, Step::Instance] {
            let kept = store(step, "run").unwrap();
            assert_eq!(text(kept.read("a").unwrap()).as_deref(), Some("3"));
            assert_eq!(text(kept.read("b").unwrap()).as_deref(), Some("2"));
            // The folder of somebody who uses the app.
            drop(engine(&temp.0.join("person")));
            let refused = store(step, "person").err().unwrap();
            assert_eq!(refused, "the first step did not make this data directory");
        }
        // The first step takes no folder a second time.
        let refused = store(Step::First, "run").err().unwrap();
        assert_eq!(refused, "no stand-in for the secret store");
        // An item that cannot be written is an error, and the one before it stays.
        let file = temp.0.join("run").join("self-check-secrets.json");
        let item = Secret::new("4".to_owned());
        let writable = fs::metadata(&file).unwrap().permissions();
        let mut read_only = writable.clone();
        read_only.set_readonly(true);
        fs::set_permissions(&file, read_only).unwrap();
        assert_eq!(made.write("a", &item), Err(StoreError::Refused));
        assert_eq!(text(made.read("a").unwrap()).as_deref(), Some("3"));
        fs::set_permissions(&file, writable).unwrap();
        // A file that is damaged or gone is a store that refuses, not one without items.
        for spoil in [
            |file: &Path| fs::write(file, "{"),
            |file: &Path| fs::remove_file(file),
        ] {
            spoil(&file).unwrap();
            assert_eq!(made.read("a").err(), Some(StoreError::Refused));
            assert_eq!(made.write("a", &item), Err(StoreError::Refused));
        }
    }

    #[test]
    fn only_the_refusal_of_the_other_origin_counts_and_the_decision_is_passed_on() {
        let temp = Temp::new("navigated");
        let check = check(&temp, Step::First);
        let away = Url::parse(AWAY).unwrap();
        let other = Url::parse("https://example.com/").unwrap();
        assert!(check.navigated(&away, true));
        assert!(!check.navigated(&other, false));
        assert!(!check.refused.load(Ordering::SeqCst));
        assert!(!check.navigated(&away, false));
        assert!(check.refused.load(Ordering::SeqCst));
    }

    #[test]
    fn the_engine_behind_the_bridge_notes_the_answered_system_version() {
        let temp = Temp::new("watched");
        let engine = engine(&temp.0);
        let check = Arc::new(Check::new(Step::First, temp.result(), &temp.0, false));
        let watched = check.watched(engine.clone());
        // It is the engine that knows whether the app is locked.
        let refuse = || watched.refuse("resync", Refusal::invalid_shape("request", "why"));
        let locked = "The app is locked. Sign in to go on";
        assert_eq!(refuse().to_string(), locked);
        engine.dispatch(OWNER).unwrap();
        let wrong = "Intellect could not read a part of this request, so the request changed nothing. If \
                     you typed a value, correct it; if not, open the page again";
        assert_eq!(refuse().to_string(), wrong);
        let section = r#"{"op":"config.section","request":{"section":"Updates & Backups"}}"#;
        assert!(watched.dispatch(section).unwrap().contains("backups.keep"));
        assert!(!check.asked.load(Ordering::SeqCst));
        let version = r#"{"op":"system.version","request":{}}"#;
        assert!(
            watched
                .dispatch(version)
                .unwrap()
                .contains("contract_version")
        );
        assert!(check.asked.load(Ordering::SeqCst));

        let subscription = watched.subscribe(Topic::Config).unwrap();
        subscription.messages.recv().unwrap();
        watched.resync(Some(subscription.id)).unwrap();
        subscription.messages.recv().unwrap();
        watched.unsubscribe(subscription.id).unwrap();
        assert!(subscription.messages.recv().is_err());

        engine.shutdown().unwrap();
        check.asked.store(false, Ordering::SeqCst);
        assert!(watched.dispatch(version).is_err());
        assert!(!check.asked.load(Ordering::SeqCst), "no answer, no call");
    }

    fn mock(label: &str) -> App<MockRuntime> {
        let app = mock_builder().build(mock_context(noop_assets())).unwrap();
        let window = WebviewWindowBuilder::new(&app, label, Default::default());
        window.build().unwrap();
        app
    }

    /// The window of the mock answers no script and is always visible; the real one is checked by
    /// the CI step.
    #[test]
    fn a_quit_of_the_system_does_not_end_a_failed_check_well() {
        let temp = Temp::new("quit");
        let running = check(&temp, Step::First);
        assert!(!quits_a_failed_check(&RunEvent::Ready, Some(&running)));
        assert!(!quits_a_failed_check(&RunEvent::Exit, None));
        assert!(!temp.result().exists());
        assert!(quits_a_failed_check(&RunEvent::Exit, Some(&running)));
        assert_eq!(written(&temp, "first")[0].0, "the check finished");

        let temp = Temp::new("held");
        let held = check(&temp, Step::Second);
        held.run(&Fake::new(&held), &temp.0, || Ok(()));
        assert!(!quits_a_failed_check(&RunEvent::Exit, Some(&held)));
    }

    /// The mock ends no app on `exit`, so the thread's work is called here without its end.
    #[test]
    fn the_window_of_tauri_is_asked_and_the_engine_is_ended_after_the_check() {
        let app = mock("main");
        let window = app.get_webview_window("main").unwrap();
        assert_eq!(Page::eval(&window, "1", Duration::from_millis(20)), None);
        assert_eq!(Page::is_visible(&window), Some(true));
        assert_eq!(Page::close(&window), Ok(()));

        for (label, name) in [("main", FIRST[0]), ("other", "the window opened")] {
            let temp = Temp::new(label);
            let engine = engine(&temp.0);
            let check = Arc::new(Check::new(Step::First, temp.result(), &temp.0, true));
            let app = mock(label);
            on_window(&check, app.handle(), &temp.0.join("raise.request"), &engine);
            let checks = written(&temp, "first");
            assert_eq!(checks[0].0, name);
            // A window that is not there leaves the engine to the end of the app.
            let asked = engine.dispatch(r#"{"op":"system.version","request":{}}"#);
            assert_eq!(asked.is_err(), label == "main", "{asked:?}");
            assert_eq!(code(check.finish()), code(ExitCode::FAILURE));
            engine.shutdown().unwrap();
        }
    }
}

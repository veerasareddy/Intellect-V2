//! What the installed app finds in the secret store of the computer after a restart and after an
//! update (21 §2). The self-check of the app never opens that store, and the app has no way to be
//! given a password. So `intellect-headless` creates the owner, as the page would on a first run,
//! and the app is started on that data directory. Its log says whether it could read the item.
//!
//! The item stays in the store, so only the workflow runs this, on machines that are thrown away.

use super::started::{LOOK, comes_true};
use super::{Smoke, failed};
use serde_json::{Value, json};
use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::thread;

/// Where the workflow says which `intellect-headless` to use. Without it the step does not run.
pub(super) const HEADLESS: &str = "INTELLECT_SMOKE_HEADLESS";

/// How many looks the log of the app has: a minute. The app waits 20 seconds for the store.
const LOOKS: u32 = 600;

/// What the app logs at its start.
pub(super) const READ: &str = "the owner's sign-in was read from the secret store";
pub(super) const NOT_READ: &str = "the owner's item was not read from the secret store: ";
/// So that nobody takes a green run for a store that was read.
pub(super) const TOLERATED: &str = "macOS may ask a person, so this does not fail the test";
/// When the store works and has no such item, among other reasons.
pub(super) const NO_START: &str = "the start could not read the owner's sign-in: ";

impl Smoke<'_> {
    fn headless(&self) -> Option<PathBuf> {
        let program = (self.tool)(HEADLESS);
        program.is_absolute().then_some(program)
    }

    /// Creates an owner, signs in again in a second process, and starts the app twice.
    pub(super) fn owner(&self, app: &Path) -> Result<(), String> {
        let Some(headless) = self.headless() else {
            return self.note("store", "the store of the computer", "not measured here");
        };
        // It is in the input of the two programs and nowhere else.
        let password = format!("{:016x}{:016x}", drawn(), drawn());
        let new = json!({"password": password, "password_again": password});
        self.asks(&headless, 1, "owner.create", new)?;
        self.note("store", "a first run", "it has created the owner")?;
        let entry = json!({"password": password});
        self.asks(&headless, 2, "session.login", entry)?;
        self.note("store", "the same program again", "the password is right")?;
        self.reads(app, "store-first")?;
        self.reads(app, "store-second")
    }

    /// Starts the app once more, after the installer ran again.
    pub(super) fn owner_after_an_update(&self, app: &Path) -> Result<(), String> {
        match self.headless() {
            Some(_) => self.reads(app, "store-update"),
            None => Ok(()),
        }
    }

    /// Has a new process do one command. Its answer can hold a recovery code, so nothing of it is
    /// kept, and only the code of a refusal is said.
    fn asks(&self, headless: &Path, n: u32, op: &str, body: Value) -> Result<(), String> {
        self.goes_on()?;
        let request = json!({
            "command_id": format!("019b76da-a87b-7f5a-875c-{n:012x}"),
            "idempotency_key": format!("{n:064x}"),
            "body": body,
        });
        let line = json!({"op": op, "request": request}).to_string();
        let mut command = Command::new(headless);
        command.arg("serve").arg(self.owner_folder());
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let child = command.stderr(Stdio::null()).spawn();
        let mut child = child.map_err(|error| failed("start", headless, &error))?;
        let (input, output) = (child.stdin.take(), child.stdout.take());
        let (sent, answers) = channel();
        thread::spawn(move || {
            // The end of the input ends the program.
            let written = input.is_some_and(|mut input| writeln!(input, "{line}").is_ok());
            let mut text = String::new();
            let read = output.is_some_and(|mut output| output.read_to_string(&mut text).is_ok());
            sent.send((written && read).then_some(text))
        });
        let mut answer = None;
        let looks = self.limits.program.as_millis() / LOOK.as_millis();
        comes_true(u32::try_from(looks).unwrap_or(u32::MAX), || {
            answer = answers.try_recv().ok().flatten();
            answer.is_some() || self.goes_on().is_err()
        });
        let _ = child.kill();
        let _ = child.wait();
        self.goes_on()?;
        let answer = answer.ok_or_else(|| format!("{op}: the program gave no answer"))?;
        let mut lines = answer.lines();
        let answer = lines.find_map(|line| {
            let line: Value = serde_json::from_str(line).ok()?;
            line.get("answer").cloned()
        });
        let answer = answer.ok_or_else(|| format!("{op}: the answer has no such form"))?;
        match answer.get("reason_code").and_then(Value::as_str) {
            Some(code) => Err(format!("{op} was refused: {code}")),
            None => Ok(()),
        }
    }

    /// The data directory with that owner. The one of the other steps has none in the store.
    fn owner_folder(&self) -> PathBuf {
        self.temp.join("owner")
    }

    /// Starts the app and says what it found. On macOS another build has made the item, as before
    /// each update, and macOS may ask a person. A missing item is wrong on every system.
    fn reads(&self, app: &Path, name: &str) -> Result<(), String> {
        let log = self.owner_folder().join("logs").join("intellect.log");
        let text = || fs::read_to_string(&log).unwrap_or_default();
        let before = text().lines().count();
        let running = self.start_app_on(&self.owner_folder(), app, name, None)?;
        let mut found = None;
        comes_true(LOOKS, || {
            found = text().lines().skip(before).find_map(found_in);
            found.is_some() || self.goes_on().is_err()
        });
        drop(running);
        self.goes_on()?;
        let found = found.ok_or("the app did not say what it found in the secret store")?;
        let (said, fails) = match found {
            Ok(said) => (said, false),
            Err(why) if self.ending != "dmg" || why.starts_with(NO_START) => (why, true),
            Err(why) => (format!("{why} ({TOLERATED})"), false),
        };
        self.note("store", name, &said)?;
        if fails { Err(said) } else { Ok(()) }
    }
}

/// What a line of the log says about the item: that it was read, or why it was not.
fn found_in(line: &str) -> Option<Result<String, String>> {
    if line.contains(READ) {
        return Some(Ok("the app has read the item".to_owned()));
    }
    if let Some((_, why)) = line.split_once(NOT_READ) {
        return Some(Err(format!("the app has not read the item: {why}")));
    }
    let start = line.find(NO_START)?;
    line.get(start..).map(|why| Err(why.to_owned()))
}

/// A number that nobody can guess, from the keys that the system gives each new hasher.
fn drawn() -> u64 {
    RandomState::new().build_hasher().finish()
}

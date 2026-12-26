//! What the secret store of a real computer answers (21 §2): an item that is stored, read again by
//! another process, replaced or missing, a store that is locked and one that is not there. The
//! workflow runs it on machines that are thrown away. It writes to the store, so nobody runs it on
//! the computer of a person: without the variable `STATE` it does nothing but fail.

#![cfg(test)]
#![forbid(unsafe_code)]

use api::ops::session::Secret;
use runtime::owner::keychain::Keychain;
use runtime::owner::store::{Calls, SecretStore};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Duration;
use std::{env, fs, process, thread};

/// The state in which the workflow has brought the store: `open`, `locked` or `none`.
const STATE: &str = "INTELLECT_STORE_TEST";
/// Set in the processes that this test starts.
const PART: &str = "INTELLECT_STORE_TEST_PART";
/// No install id has this form.
const ITEM: &str = "com.intellect.v2.test.owner";

/// More than a read may take. A write has no limit of its own.
const LIMIT: Duration = Duration::from_secs(60);

const READ: &str = "the item";
const OTHER: &str = "another item";
const MISSING: &str = "no item";
const WRITTEN: &str = "written";
const SILENT: &str = "no answer within the limit of the test";

/// A value that nobody has seen. It goes to the other processes through their input only.
fn drawn() -> String {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).unwrap();
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Has a new process of `program` do `part` with `value`, and gives its answer in words.
fn asks(program: &Path, part: &str, value: &str) -> String {
    let mut command = Command::new(program);
    command.args(["--exact", "a_part_in_a_process_of_its_own"]);
    command.args(["--ignored", "--nocapture"]);
    command.env(PART, part).stdin(Stdio::piped());
    let mut child = command.stdout(Stdio::piped()).spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(value.as_bytes())
        .unwrap();
    let mut output = child.stdout.take().unwrap();
    let (sent, printed) = channel();
    thread::spawn(move || {
        let mut text = String::new();
        let _ = output.read_to_string(&mut text);
        let _ = sent.send(text);
    });
    let printed = printed.recv_timeout(LIMIT);
    let _ = child.kill();
    child.wait().unwrap();
    let Ok(printed) = printed else {
        return SILENT.to_owned();
    };
    let answer = printed
        .lines()
        .find_map(|line| line.split_once("answer: ").map(|(_, answer)| answer));
    answer.expect(&printed).to_owned()
}

#[test]
#[ignore = "a part of the test below"]
fn a_part_in_a_process_of_its_own() {
    let part = env::var(PART).expect("only the test below starts it");
    let mut value = String::new();
    io::stdin().read_to_string(&mut value).unwrap();
    let answer = if part == "write" {
        match Keychain.write(ITEM, &Secret::new(value)) {
            Ok(()) => WRITTEN.to_owned(),
            Err(error) => error.to_string(),
        }
    } else {
        match Calls::new(Arc::new(Keychain), channel().0).read(ITEM) {
            Ok(Some(item)) if item.text() == value => READ.to_owned(),
            Ok(Some(_)) => OTHER.to_owned(),
            Ok(None) => MISSING.to_owned(),
            Err(error) => error.to_string(),
        }
    };
    println!("\nanswer: {answer}");
}

/// A copy of this program in the temporary folder, removed at the end.
struct Copied(PathBuf);

impl Copied {
    fn new(name: &str) -> Self {
        let name = format!("intellect-store-{}-{name}", process::id());
        let to = env::temp_dir()
            .join(name)
            .with_extension(env::consts::EXE_EXTENSION);
        fs::copy(env::current_exe().unwrap(), &to).unwrap();
        Self(to)
    }

    /// Signs it as the bundler signs the app, without a certificate. One flag is another one, so
    /// macOS takes it for another build.
    fn signed_as_the_next_build(self) -> Self {
        let mut sign = Command::new("codesign");
        sign.args(["--force", "--sign", "-", "--options", "runtime"]);
        assert!(sign.arg(&self.0).status().unwrap().success());
        self
    }
}

impl Drop for Copied {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn say(what: &str, answer: &str) {
    println!("store of {}: {what}: {answer}", env::consts::OS);
}

#[test]
#[ignore = "it writes to the secret store of the computer: only for the machines of the workflow"]
fn t_sec_001_the_store_of_this_system_gives_each_state_an_answer_of_its_own() {
    let state = env::var(STATE).expect("only the workflow runs it, on a machine of its own");
    let this = env::current_exe().unwrap();
    let (first, second) = (drawn(), drawn());
    if state != "open" {
        let answers = [asks(&this, "write", &first), asks(&this, "read", &first)];
        say(&format!("{state}, a write"), &answers[0]);
        say(&format!("{state}, a read"), &answers[1]);
        // Above all it never looks like a first run.
        for answer in &answers {
            assert!(![READ, OTHER, MISSING, WRITTEN].contains(&answer.as_str()));
        }
        assert_eq!(answers[1] == "there is none", state == "none");
        return;
    }
    let is = |what: &str, answer: String, expected: &str| {
        say(what, &answer);
        assert_eq!(answer, expected, "{what}");
    };
    is("missing", asks(&this, "read", &first), MISSING);
    is("stored", asks(&this, "write", &first), WRITTEN);
    is("read after a restart", asks(&this, "read", &first), READ);
    is("replaced", asks(&this, "write", &second), WRITTEN);
    is("read after that", asks(&this, "read", &second), READ);
    is("the one before", asks(&this, "read", &first), OTHER);
    let moved = Copied::new("moved");
    let answer = asks(&moved.0, "read", &second);
    is("the same build in another folder", answer, READ);
    if cfg!(target_os = "macos") {
        // A measurement: only a person can answer the question that macOS may ask.
        let next = Copied::new("next").signed_as_the_next_build();
        let answer = asks(&next.0, "read", &second);
        say("the next build", &answer);
        assert!(![OTHER, MISSING].contains(&answer.as_str()), "{answer}");
        is("this build after it", asks(&this, "read", &second), READ);
    }
}

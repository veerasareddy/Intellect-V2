//! What the old process of a Restart gives arrives whole in the new one, through the rules by which
//! each system hands arguments over. The new process is this test program again: no test starts the
//! app.
//!
//! It is not beside the code because a child that starts holds the open files of its parent for a
//! moment, also the lock of an engine: in this program no parent has one.

#![cfg(test)]
#![forbid(unsafe_code)]

#[path = "../src/restart.rs"]
mod restart;

use api::envelope::Refusal;
use api::types::market::PlayedWith;
use runtime::player::{Load, Restart};
use serde_json::json;
use std::env;
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

/// Tells the test that it is the new process, and which of the restarts it is.
const CHILD: &str = "INTELLECT_ARGUMENTS_TEST";

/// Whatever a system could cut or change: quotes, spaces, a backslash before a quote and at the
/// end, signs of a shell, and letters that are not ASCII.
const ODD: &str = r#"a "day"  of \"SPX\" & 100% $HOME 'x' — ••••4567 日本 \"#;

fn restarts() -> [Restart; 3] {
    let load = Load {
        session: ODD.to_owned(),
        start_capital: "25000.50".parse().unwrap(),
        runs: PlayedWith::Shipped,
        command_id: "019b76da-a87b-7f5a-875c-000000000001".to_owned(),
    };
    let why = Refusal::unknown_id("session", ODD.to_owned());
    [
        Restart::Normal,
        Restart::Load(load),
        Restart::NotLoaded(json!(why).to_string()),
    ]
}

#[test]
fn the_arguments_of_a_restart_arrive_whole() {
    let data_dir = Some(Path::new("/a \"folder\"/日本 "));
    if let Ok(number) = env::var(CHILD) {
        let restart = &restarts()[number.parse::<usize>().unwrap()];
        let given = env::args_os().skip_while(|argument| argument != "--");
        let given: Vec<OsString> = given.skip(1).collect();
        assert_eq!(given, restart::arguments(restart, data_dir));
        let last = given.last().unwrap().to_str().unwrap();
        match restart {
            Restart::Normal => {}
            Restart::Load(load) => {
                let values = given.last_chunk::<4>().unwrap().clone();
                let values = values.map(|value| value.into_string().unwrap());
                assert_eq!(restart::load(values).as_ref(), Ok(load));
            }
            Restart::NotLoaded(_) => {
                let why = Refusal::unknown_id("session", ODD.to_owned());
                assert_eq!(Refusal::read(last), Ok(why));
            }
        }
        return;
    }
    for (number, restart) in restarts().iter().enumerate() {
        let mut child = Command::new(env::current_exe().unwrap());
        // Behind the two dashes the test program takes everything for the name of a test.
        child.args(["the_arguments_of_a_restart_arrive_whole", "--exact", "--"]);
        child.args(restart::arguments(restart, data_dir));
        let output = child.env(CHILD, number.to_string()).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let shown = String::from_utf8_lossy(&output.stdout);
        assert!(shown.contains("1 passed"), "{shown}");
    }
}

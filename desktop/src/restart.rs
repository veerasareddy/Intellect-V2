//! What the old process of a Restart gives the new one (33 §5): the arguments of the new process.
//! They are written to no file and to no log.
//!
//! While that process runs, the computer shows its arguments to every program. Nothing here is a
//! secret, and a secret must never go this way.

use api::types::market::PlayedWith;
use runtime::player::{Load, Restart};
use std::ffi::OsString;
use std::path::Path;

/// What `self_check::options` reads again. A data directory that was given goes on.
pub(crate) fn arguments(restart: &Restart, data_dir: Option<&Path>) -> Vec<OsString> {
    let mut arguments = vec!["--after-restart".into()];
    if let Some(dir) = data_dir {
        arguments.extend(["--data-dir".into(), dir.into()]);
    }
    match restart {
        Restart::Normal => {}
        Restart::Load(load) => {
            let capital = load.start_capital.to_string();
            let values = [&load.session, &capital, word(load.runs), &load.command_id];
            arguments.push("--load".into());
            arguments.extend(values.map(OsString::from));
        }
        Restart::NotLoaded(why) => arguments.extend(["--not-loaded".into(), why.into()]),
    }
    arguments
}

/// Reads the four values of `--load` again. The error is the value that is none.
pub(crate) fn load(values: [String; 4]) -> Result<Load, String> {
    let [session, start_capital, runs, command_id] = values;
    let mut known = [PlayedWith::Shipped, PlayedWith::Own].into_iter();
    Ok(Load {
        session,
        start_capital: start_capital.parse().map_err(|_| start_capital)?,
        runs: known.find(|it| word(*it) == runs).ok_or(runs)?,
        command_id,
    })
}

/// As `player.control` has it.
const fn word(runs: PlayedWith) -> &'static str {
    match runs {
        PlayedWith::Shipped => "SHIPPED",
        PlayedWith::Own => "OWN",
    }
}

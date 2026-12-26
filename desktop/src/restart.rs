//! What the old process of a Restart gives the new one (33 §5): the arguments of the new process.
//! They are written to no file and to no log.
//!
//! While that process runs, the computer shows its arguments to every program. Nothing here is a
//! secret, and a secret must never go this way.

use std::ffi::OsString;
use std::path::Path;

/// The mark of a Restart. A process without it is a start by hand (21 §3).
#[derive(Clone, Debug, PartialEq)]
pub struct Restart {
    /// The session to play, or none for a normal start. Until M1-42 a start with one is a normal
    /// start too, without a word about it.
    pub load: Option<Load>,
}

/// The fields of `player.control` with the action LOAD (19 §4), as the engine took them.
#[derive(Clone, Debug, PartialEq)]
pub struct Load {
    pub session: String,
    pub start_capital: String,
    pub runs: String,
}

impl Restart {
    /// What `self_check::options` reads again. A data directory that was given goes on.
    pub fn arguments(&self, data_dir: Option<&Path>) -> Vec<OsString> {
        let mut arguments = vec!["--after-restart".into()];
        if let Some(dir) = data_dir {
            arguments.extend(["--data-dir".into(), dir.into()]);
        }
        if let Some(load) = &self.load {
            let values = [&load.session, &load.start_capital, &load.runs];
            arguments.push("--load".into());
            arguments.extend(values.map(OsString::from));
        }
        arguments
    }
}

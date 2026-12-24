//! `cargo xtask smoke` as cargo starts it, with what it refuses before it touches anything.

#![cfg(test)]
#![forbid(unsafe_code)]

use std::process::Command;

#[test]
fn smoke_takes_one_installer_of_this_system() {
    let refused = |args: &[&str]| {
        let mut xtask = Command::new(env!("CARGO_BIN_EXE_xtask"));
        let ended = xtask.arg("smoke").args(args).output().unwrap();
        assert_eq!(ended.status.code(), Some(1), "{args:?}");
        String::from_utf8(ended.stderr).unwrap()
    };
    for args in [&[][..], &["a.dmg", "b.dmg"]] {
        let usage = refused(args);
        assert!(usage.starts_with("usage: "), "{usage}");
        assert!(usage.contains("\n  smoke <installer>\n"), "{usage}");
    }
    let message = refused(&["no-such-folder/a.zip"]);
    let expected = format!("xtask: a.zip is no installer of {}", std::env::consts::OS);
    assert_eq!(message.trim_end(), expected);
}

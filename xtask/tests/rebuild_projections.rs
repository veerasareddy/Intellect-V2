//! `cargo xtask rebuild-projections` as cargo starts it.

#![cfg(all(test, unix))]
#![forbid(unsafe_code)]

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// A fresh folder under the system's temporary folder, removed at the end of the test.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_program_gets_the_arguments_and_its_exit_code_is_returned() {
    let name = format!("intellect-xtask-rebuild-{}", std::process::id());
    let root = std::env::temp_dir().join(name);
    fs::create_dir(&root).unwrap();
    let temp = Temp(root);
    // `sh` stands in for cargo. Its first argument is `run`, so it runs this file of the root.
    let run = |script: &str| -> Output {
        fs::write(temp.0.join("run"), script).unwrap();
        let mut xtask = Command::new(env!("CARGO_BIN_EXE_xtask"));
        xtask.args(["rebuild-projections", "/a b", "--help"]);
        xtask.env("CARGO", "sh");
        xtask.env("CARGO_MANIFEST_DIR", temp.0.join("xtask"));
        xtask.output().unwrap()
    };
    for code in [0, 1, 2, 101] {
        let ended = run(&format!("printf '%s\\n' \"$@\"\nexit {code}\n"));
        assert_eq!(ended.status.code(), Some(code));
        let args = "--quiet\n--package\nruntime\n--bin\nintellect-headless\n--\n\
                    rebuild-projections\n/a b\n--help\n";
        assert_eq!(String::from_utf8(ended.stdout).unwrap(), args);
        assert!(ended.stderr.is_empty());
    }
    // Without an exit code it is no success either.
    let killed = run("kill -9 $$\n");
    assert_eq!(killed.status.code(), Some(1));
    let errors = String::from_utf8(killed.stderr).unwrap();
    let program = "`cargo run --quiet --package runtime --bin intellect-headless -- \
                   rebuild-projections`";
    assert!(
        errors.starts_with(&format!("xtask: {program} failed: ")),
        "{errors}"
    );
}

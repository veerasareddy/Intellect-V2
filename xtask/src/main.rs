//! The one developer entry point. It runs cargo and the other tools as processes.
//!
//! May depend on: no workspace crate (04 §3).

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::float_arithmetic))]

use std::env;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus};

const USAGE: &str = "\
usage: cargo xtask <subcommand>

subcommands:
  check    format, clippy, tests, cargo-deny";

const NOT_FROM_CARGO: &str = "xtask: start it with `cargo xtask`";

const CHECK: [&[&str]; 4] = [
    &["fmt", "--check"],
    &[
        "clippy",
        "--workspace",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ],
    &["test", "--workspace"],
    &["deny", "check"],
];

fn main() -> ExitCode {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    match subcommand(&args).and_then(|run| run()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn subcommand(args: &[OsString]) -> Result<fn() -> Result<(), String>, String> {
    match args {
        [name] if name == "check" => Ok(check),
        _ => Err(USAGE.to_owned()),
    }
}

fn check() -> Result<(), String> {
    // Cargo names itself and the folder at run time; a path compiled in would go stale in a copied
    // checkout.
    check_from(env::var_os("CARGO"), env::var_os("CARGO_MANIFEST_DIR"))
}

fn check_from(cargo: Option<OsString>, manifest_dir: Option<OsString>) -> Result<(), String> {
    let cargo = cargo.ok_or(NOT_FROM_CARGO)?;
    let root = workspace_root(manifest_dir)?;
    run_steps(&CHECK, |step| run_step(&cargo, &root, step))
}

/// `cargo fmt` covers only the current package when it starts inside one, so the steps run in the
/// workspace root.
fn workspace_root(manifest_dir: Option<OsString>) -> Result<PathBuf, String> {
    let mut root = PathBuf::from(manifest_dir.ok_or(NOT_FROM_CARGO)?);
    root.pop();
    Ok(root)
}

fn run_steps(
    steps: &[&[&str]],
    mut run: impl FnMut(&[&str]) -> Result<(), String>,
) -> Result<(), String> {
    for step in steps {
        run(step)?;
    }
    Ok(())
}

fn run_step(cargo: &OsStr, root: &Path, step: &[&str]) -> Result<(), String> {
    let status = Command::new(cargo).args(step).current_dir(root).status();
    step_result(&step.join(" "), status)
}

fn step_result(name: &str, status: io::Result<ExitStatus>) -> Result<(), String> {
    let status =
        status.map_err(|error| format!("xtask: `cargo {name}` could not be started: {error}"))?;
    // A child killed by a signal has no exit code and does not count as a success.
    if !status.success() {
        return Err(format!("xtask: `cargo {name}` failed: {status}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_unknown_subcommand_lists_the_subcommands() {
        for args in [
            vec![],
            vec!["chek".into()],
            vec!["check".into(), "x".into()],
        ] {
            assert_eq!(subcommand(&args).unwrap_err(), USAGE);
        }
    }

    #[cfg(unix)]
    #[test]
    fn check_runs_its_steps_with_the_cargo_it_is_given() {
        // `true` and `false` stand in for cargo, and the steps run in the folder of the test.
        let check = |cargo: &str| check_from(Some(cargo.into()), Some("./xtask".into()));
        assert_eq!(check("true"), Ok(()));
        assert!(check("false").unwrap_err().contains("`cargo fmt --check`"));
        // No such folder: if a real cargo is ever started here, it must not run this test again.
        let refused = check_from(None, Some("no-such-folder/xtask".into()));
        assert_eq!(refused, Err(NOT_FROM_CARGO.to_owned()));
    }

    #[test]
    fn the_steps_run_in_the_folder_above_xtask() {
        let root = workspace_root(Some("w/xtask".into()));
        assert_eq!(root, Ok(PathBuf::from("w")));
        assert!(workspace_root(None).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_step_gets_its_arguments_and_runs_in_the_folder_given() {
        // `main.rs` lies in `src`, and cargo starts this test in the folder of `xtask`.
        let found = |folder| run_step(OsStr::new("test"), Path::new(folder), &["-f", "main.rs"]);
        assert_eq!(found("src"), Ok(()));
        assert!(found(".").is_err());
    }

    #[test]
    fn the_first_failing_step_stops_the_run() {
        let mut started = Vec::new();
        let result = run_steps(&[&["passes"], &["fails"], &["never-reached"]], |step| {
            started.push(step.join(" "));
            if step == ["fails"] {
                return Err("failed".to_owned());
            }
            Ok(())
        });
        assert_eq!(result, Err("failed".to_owned()));
        assert_eq!(started, ["passes", "fails"]);
    }

    #[test]
    fn a_step_that_cannot_be_started_is_a_failure_and_is_named() {
        let program = OsStr::new("no-such-program");
        let message = run_step(program, Path::new("."), &["--version"]).unwrap_err();
        assert!(message.contains("`cargo --version`"), "{message}");
    }

    #[cfg(unix)]
    #[test]
    fn a_step_that_ends_non_zero_or_by_a_signal_is_a_failure_and_is_named() {
        use std::os::unix::process::ExitStatusExt;
        let ended = |wait_status| step_result("fmt", Ok(ExitStatus::from_raw(wait_status)));
        let (exit_1, killed) = (1 << 8, 9);
        assert_eq!(ended(0), Ok(()));
        assert!(ended(exit_1).unwrap_err().contains("`cargo fmt` failed"));
        assert!(ended(killed).unwrap_err().contains("`cargo fmt` failed"));
    }
}

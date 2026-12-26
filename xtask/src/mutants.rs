//! The mutation run of T-TEST-013 (26 §1 layer 5, ADR-0026). `cargo-mutants` turns each comparison of
//! the evaluator and of the exit rules around, one at a time, and the tests of the crate have to
//! fail each time. It sees no comparison inside a macro, `matches!` too.

use crate::NOT_FROM_CARGO;
use serde_json::Value;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::process::Command;

const CRATE: &str = "crates/trading/src";

/// Each with the modules in it. The tool leaves test modules out by itself. The protection is one
/// of the exit rules: it makes the target.
const MODULES: [&str; 3] = ["signal", "account/ladder", "account/protection"];

/// An exit rule that is not written yet (M1-32). It joins `MODULES` when it is, and this goes.
const NOT_YET: &str = "account/shield";

const COMPARISONS: &str = "replace (<|<=|>|>=|==|!=) with ";

/// There were 228 when this was written. A run that finds fewer than this many has lost some.
const LEAST: usize = 220;

const OUT: &str = "target/mutants";

/// A mutant that changes nothing that any input can show.
struct Equivalent {
    /// As the tool names it, without line and column.
    mutant: &'static str,
    /// The source line, without the spaces around it.
    line: &'static str,
    why: &'static str,
}

const EQUIVALENTS: &[Equivalent] = &[];

/// Runs one part of them: `0/4` to `3/4`. `0/1` is all.
pub fn run(part: &str) -> Result<(), String> {
    let cargo = env::var_os("CARGO").ok_or(NOT_FROM_CARGO)?;
    let root = crate::workspace_root(env::var_os("CARGO_MANIFEST_DIR"))?;
    let part = part_of(part)?;
    modules_are_there(&root)?;

    let mut list = tool(&cargo, &root);
    let list = list.args(["--list", "--json"]).output();
    let list = list.map_err(|error| format!("xtask: cargo could not be started: {error}"))?;
    if !list.status.success() {
        let said = String::from_utf8_lossy(&list.stderr);
        return Err(format!("xtask: `cargo mutants --list` failed: {said}"));
    }
    let of_part = expected(&list.stdout, &root, EQUIVALENTS, part)?;

    let out = root.join(OUT);
    let outcomes = out.join("mutants.out/outcomes.json");
    let clean = fs::remove_dir_all(&out);
    if out.exists() {
        return Err(format!("xtask: {} is in the way: {clean:?}", out.display()));
    }
    fs::create_dir_all(&out).map_err(|error| format!("{}: {error}", out.display()))?;
    let (at, of) = part;
    let mut all = tool(&cargo, &root);
    all.args(["--sharding", "round-robin", "--no-shuffle", "--shard"]);
    all.arg(format!("{at}/{of}")).arg("--output").arg(&out);
    // Only the slow tests gain by it. Overflows and debug assertions are found as in every test.
    all.env("CARGO_PROFILE_TEST_OPT_LEVEL", "1")
        .env("CARGO_PROFILE_DEV_OPT_LEVEL", "1");
    let status = all.status();
    let status = status.map_err(|error| format!("xtask: cargo could not be started: {error}"))?;
    let outcomes = fs::read(&outcomes)
        .map_err(|error| format!("xtask: `cargo mutants` ended with {status}: {error}"))?;
    judge(&outcomes, &root, EQUIVALENTS, of_part)?;
    println!("xtask: each of {of_part} comparisons that were turned around fails a test");
    Ok(())
}

fn part_of(text: &str) -> Result<(usize, usize), String> {
    let part = text.split_once('/');
    let part = part.and_then(|(at, of)| Some((at.parse().ok()?, of.parse().ok()?)));
    part.filter(|(at, of)| at < of)
        .ok_or_else(|| format!("xtask: `{text}` is no part: `0/4` is the first of four"))
}

/// The tool says nothing about a file that is not there.
fn modules_are_there(root: &Path) -> Result<(), String> {
    let is_there = |module: &str| {
        let folder = root.join(CRATE).join(module);
        folder.is_dir() || folder.with_extension("rs").is_file()
    };
    if let Some(gone) = MODULES.iter().find(|module| !is_there(module)) {
        return Err(format!(
            "xtask: {CRATE}/{gone} is gone, and `MODULES` names it"
        ));
    }
    if is_there(NOT_YET) {
        return Err(format!(
            "xtask: {CRATE}/{NOT_YET} is there. It is an exit rule, so `MODULES` has to name it"
        ));
    }
    Ok(())
}

fn tool(cargo: &OsStr, root: &Path) -> Command {
    let mut command = Command::new(cargo);
    command.args(["mutants", "--no-config", "--package", "trading"]);
    for module in MODULES {
        command.args(["--file", &format!("{CRATE}/{module}.rs")]);
        command.args(["--file", &format!("{CRATE}/{module}/**")]);
    }
    command.args(["--re", COMPARISONS]).current_dir(root);
    command
}

/// How many the part has. An equivalent mutant has to be there, and once: it is a name and no
/// pattern.
fn expected(
    list: &[u8],
    root: &Path,
    equivalents: &[Equivalent],
    (at, of): (usize, usize),
) -> Result<usize, String> {
    let list = json(list)?;
    let mutants = list.as_array().ok_or("xtask: no list of mutants")?;
    if mutants.len() < LEAST {
        return Err(format!(
            "xtask: only {} comparisons were found, and there are at least {LEAST}",
            mutants.len()
        ));
    }
    for one in equivalents {
        let mut times = 0;
        for mutant in mutants {
            times += usize::from(is_named(one, mutant, root)?);
        }
        if times != 1 {
            return Err(format!(
                "xtask: `{}` in `{}` is named as equivalent, and it is there {times} times",
                one.mutant, one.line
            ));
        }
    }
    Ok((at..mutants.len()).step_by(of).count())
}

fn is_named(one: &Equivalent, mutant: &Value, root: &Path) -> Result<bool, String> {
    let (name, line) = named(mutant, root)?;
    Ok(one.mutant == name && one.line == line)
}

/// The name without line and column, and the source line.
fn named(mutant: &Value, root: &Path) -> Result<(String, String), String> {
    let place = || {
        let file = mutant.get("file")?.as_str()?;
        let line = mutant.pointer("/span/start/line")?.as_u64()?;
        let name = mutant.get("name")?.as_str()?;
        let (_, what) = name.split_once(": ")?;
        Some((file, usize::try_from(line).ok()?, format!("{file}: {what}")))
    };
    let (file, line, name) = place().ok_or_else(|| format!("xtask: no mutant: {mutant}"))?;
    let text = fs::read_to_string(root.join(file)).map_err(|error| format!("{file}: {error}"))?;
    let line = text.lines().nth(line.saturating_sub(1)).unwrap_or_default();
    Ok((name, line.trim().to_owned()))
}

/// Only a mutant that a test caught is good. One that ran out of time, or that did not compile,
/// shows nothing.
fn judge(
    outcomes: &[u8],
    root: &Path,
    equivalents: &[Equivalent],
    of_part: usize,
) -> Result<(), String> {
    let outcomes = json(outcomes)?;
    let outcomes = outcomes.get("outcomes").and_then(Value::as_array);
    let (mut judged, mut bad) = (0, Vec::new());
    for outcome in outcomes.ok_or("xtask: no outcomes")? {
        let ended = outcome.get("summary").and_then(Value::as_str);
        let ended = ended.unwrap_or("no summary");
        let Some(mutant) = outcome.pointer("/scenario/Mutant") else {
            if ended != "Success" {
                bad.push(format!("the tests fail without any change: {ended}"));
            }
            continue;
        };
        judged += 1;
        let mut same = None;
        for one in equivalents {
            if is_named(one, mutant, root)? {
                same = Some(one);
            }
        }
        let name = mutant.get("name").and_then(Value::as_str);
        let name = name.unwrap_or("no name");
        match (ended, same) {
            ("CaughtMutant", None) => {}
            ("CaughtMutant", Some(one)) => bad.push(format!(
                "{name}: a test catches it, so this is wrong: {}",
                one.why
            )),
            (_, Some(one)) => println!("xtask: {name}: {ended}, equivalent: {}", one.why),
            _ => bad.push(format!("{name}: {ended}")),
        }
    }
    if judged != of_part {
        bad.push(format!("{judged} of {of_part} mutants were tried"));
    }
    if bad.is_empty() {
        return Ok(());
    }
    Err(format!(
        "xtask: a comparison that is turned around has to fail a test (T-TEST-013):\n  {}",
        bad.join("\n  ")
    ))
}

fn json(text: &[u8]) -> Result<Value, String> {
    serde_json::from_slice(text).map_err(|error| format!("xtask: no JSON of the tool: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Temp;
    use serde_json::json;

    const LINE: &str = "if a < b && c < d {";

    fn mutant(line: usize, change: &str) -> Value {
        json!({
            "name": format!("src/a.rs:{line}:6: replace {change} in f"),
            "file": "src/a.rs",
            "span": {"start": {"line": line, "column": 6}},
        })
    }

    fn list(of: usize) -> Vec<Value> {
        (1..=of).map(|line| mutant(line, "< with >")).collect()
    }

    /// Line 2 of its file is `LINE`.
    fn root() -> Temp {
        let root = Temp::new("mutants");
        fs::create_dir(root.0.join("src")).unwrap();
        fs::write(root.0.join("src/a.rs"), format!("fn f() {{\n    {LINE}\n")).unwrap();
        root
    }

    fn equivalent(mutant: &'static str) -> [Equivalent; 1] {
        [Equivalent {
            mutant,
            line: LINE,
            why: "a reason",
        }]
    }

    const NAMED: &str = "src/a.rs: replace < with > in f";

    fn ran(ended: &[(Value, &str)]) -> Vec<u8> {
        let mutants = ended
            .iter()
            .map(|(mutant, summary)| json!({"scenario": {"Mutant": mutant}, "summary": summary}));
        let baseline = json!({"scenario": "Baseline", "summary": "Success"});
        let all: Vec<Value> = [baseline].into_iter().chain(mutants).collect();
        json!({"outcomes": all}).to_string().into_bytes()
    }

    #[test]
    fn t_test_013_every_mutant_that_no_test_caught_fails_the_run() {
        let root = root();
        let judge = |ended: &[(Value, &str)], of| judge(&ran(ended), &root.0, &[], of);
        let caught = (mutant(1, "< with >"), "CaughtMutant");
        assert_eq!(judge(&[caught.clone(), caught.clone()], 2), Ok(()));
        for ended in ["MissedMutant", "Timeout", "Unviable", "Failure", "Success"] {
            let other = (mutant(2, "< with =="), ended);
            let message = judge(&[caught.clone(), other], 2).unwrap_err();
            let line = format!("src/a.rs:2:6: replace < with == in f: {ended}");
            assert!(message.ends_with(&line), "{message}");
        }
        // A run that broke off, and one without any mutant.
        for (ended, of) in [(vec![caught], 2), (vec![], 1)] {
            let message = judge(&ended, of).unwrap_err();
            assert!(message.contains("mutants were tried"), "{message}");
        }
    }

    #[test]
    fn t_test_013_tests_that_fail_without_a_change_prove_nothing() {
        let outcomes = json!({"outcomes": [{"scenario": "Baseline", "summary": "Failure"}]});
        let message = judge(outcomes.to_string().as_bytes(), Path::new("."), &[], 0);
        assert!(message.unwrap_err().contains("without any change: Failure"));
        assert!(judge(b"{}", Path::new("."), &[], 0).is_err());
        assert!(judge(b"", Path::new("."), &[], 0).is_err());
    }

    #[test]
    fn t_test_013_a_list_that_lost_mutants_fails_the_run() {
        let count = |of: usize, part| {
            let list = Value::from(list(of)).to_string();
            expected(list.as_bytes(), Path::new("."), &[], part)
        };
        assert!(count(0, (0, 1)).is_err());
        assert!(count(LEAST - 1, (0, 1)).is_err());
        assert_eq!(count(LEAST, (0, 1)), Ok(LEAST));
        // The parts are the whole, also when they are not equal.
        let of_parts = (0..7).map(|at| count(LEAST + 1, (at, 7)).unwrap());
        assert_eq!(of_parts.sum::<usize>(), LEAST + 1);
    }

    #[test]
    fn t_test_013_an_equivalent_mutant_is_named_once_and_is_not_caught() {
        let root = root();
        let is_there = |mutants: Vec<Value>, name| {
            let list = Value::from(mutants).to_string();
            expected(list.as_bytes(), &root.0, &equivalent(name), (0, 1))
        };
        // Only line 2 has that text.
        assert_eq!(is_there(list(LEAST), NAMED), Ok(LEAST));
        let other = "src/a.rs: replace < with == in f";
        assert!(
            is_there(list(LEAST), other)
                .unwrap_err()
                .contains("0 times")
        );
        let twice = [list(LEAST), vec![mutant(2, "< with >")]].concat();
        assert!(is_there(twice, NAMED).unwrap_err().contains("2 times"));

        let judge = |line, ended| {
            let outcomes = ran(&[(mutant(line, "< with >"), ended)]);
            judge(&outcomes, &root.0, &equivalent(NAMED), 1)
        };
        assert_eq!(judge(2, "MissedMutant"), Ok(()));
        assert_eq!(judge(2, "Timeout"), Ok(()));
        assert!(judge(2, "CaughtMutant").unwrap_err().contains("a reason"));
        assert!(judge(1, "MissedMutant").is_err());
    }

    #[test]
    fn a_part_is_one_of_so_many() {
        assert_eq!(part_of("0/1"), Ok((0, 1)));
        assert_eq!(part_of("3/4"), Ok((3, 4)));
        for wrong in ["", "4", "4/4", "0/0", "-1/4", "a/4", "0/4/8"] {
            assert!(part_of(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn t_test_013_a_module_that_is_gone_or_not_named_fails_the_run() {
        let root = Temp::new("modules");
        let modules = root.0.join(CRATE);
        fs::create_dir_all(modules.join("signal")).unwrap();
        fs::create_dir(modules.join("account")).unwrap();
        fs::write(modules.join("account/protection.rs"), "").unwrap();
        let message = modules_are_there(&root.0).unwrap_err();
        assert!(message.contains("account/ladder is gone"), "{message}");
        fs::write(modules.join("account/ladder.rs"), "").unwrap();
        assert_eq!(modules_are_there(&root.0), Ok(()));
        for shield in ["account/shield.rs", "account/shield"] {
            let path = modules.join(shield);
            if shield.ends_with(".rs") {
                fs::write(&path, "").unwrap();
            } else {
                fs::create_dir(&path).unwrap();
            }
            let message = modules_are_there(&root.0).unwrap_err();
            assert!(message.contains("shield is there"), "{message}");
            if path.is_file() {
                fs::remove_file(&path).unwrap();
            }
        }
    }

    #[test]
    fn t_test_013_the_tool_gets_every_module_as_file_and_as_folder() {
        let command = tool(OsStr::new("cargo"), Path::new(".."));
        let args: Vec<&str> = command.get_args().filter_map(OsStr::to_str).collect();
        for module in MODULES {
            for path in [
                format!("{CRATE}/{module}.rs"),
                format!("{CRATE}/{module}/**"),
            ] {
                assert!(
                    args.windows(2).any(|two| two == ["--file", &path]),
                    "{path}"
                );
            }
        }
        assert!(args.windows(2).any(|two| two == ["--re", COMPARISONS]));
        assert_eq!(command.get_current_dir(), Some(Path::new("..")));
    }
}

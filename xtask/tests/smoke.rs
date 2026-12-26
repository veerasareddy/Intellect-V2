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
        assert!(usage.contains("what stays when it is killed"), "{usage}");
    }
    // The second process refuses it, and the first ends with an error too. It makes no difference
    // whether the file is there.
    let folder = std::env::temp_dir().join(format!("intellect-refused-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let there = folder.join("a.zip");
    std::fs::write(&there, "").unwrap();
    for file in ["no-such-folder/a.zip", there.to_str().unwrap()] {
        let message = refused(&[file]);
        let expected = format!("xtask: a.zip is no installer of {}", std::env::consts::OS);
        assert_eq!(message.lines().next(), Some(&*expected));
    }
    std::fs::remove_dir_all(folder).unwrap();
}

/// Ctrl-C ends the first process and all of its group, and a kill ends it alone. Both times the
/// second process then ends the app and the watch, removes its folder and ends too. The app is a
/// script that hangs.
///
/// It is for Linux only on purpose, and must not be made to run on macOS. It starts the smoke test
/// itself, and that is never done on the owner's computer, where the gate runs all tests: it
/// installs and opens the app.
#[cfg(target_os = "linux")]
#[test]
fn nothing_is_left_when_the_test_is_interrupted() {
    use std::os::unix::process::CommandExt;
    use std::{env, fs, process::Stdio, thread, time::Duration};

    // It hangs for longer than this test waits, or it would end without the help of anybody.
    const APP: &str = r#"
if [ "$1" = --appimage-extract ]; then
  mkdir squashfs-root && : > squashfs-root/THIRD-PARTY-NOTICES.txt; exit
fi
echo $$ > "$HOME/app"; exec sleep 100"#;
    let comes_true = |look: &dyn Fn() -> bool| {
        (0..300).any(|_| {
            thread::sleep(Duration::from_millis(100));
            look()
        })
    };
    let kill = |arguments: &[&str]| {
        let kill = Command::new("kill").args(arguments).output().unwrap();
        kill.status.success()
    };
    for (signal, whole_group) in [("INT", true), ("KILL", false)] {
        let name = format!("intellect-interrupt-{}-{signal}", std::process::id());
        let dir = env::temp_dir().join(name);
        fs::create_dir_all(dir.join("tmp")).unwrap();
        // Another process writes the scripts: Linux may refuse to start one that is open here.
        for (name, text) in [
            ("x.AppImage", APP),
            // No program waits for an answer, so this one ends at the end of its input.
            ("node", "cat > /dev/null; echo 5a5a"),
            (
                "ss",
                "echo $PPID > \"$HOME/watch\"; PATH=${PATH#*:}; exec ss \"$@\"",
            ),
        ] {
            let write = "printf '#!/bin/sh\\n%s\\n' \"$1\" > \"$0\" && chmod +x \"$0\"";
            let mut sh = Command::new("sh");
            let sh = sh.args(["-c", write]).arg(dir.join(name)).arg(text);
            assert!(sh.status().unwrap().success());
        }
        fs::write(dir.join("SHA256SUMS"), "5a5a  x.AppImage\n").unwrap();
        let path = format!("{}:{}", dir.display(), env::var("PATH").unwrap());
        let mut xtask = Command::new(env!("CARGO_BIN_EXE_xtask"));
        xtask.arg("smoke").arg(dir.join("x.AppImage"));
        xtask.env("PATH", path).env("HOME", &dir);
        xtask.env("TMPDIR", dir.join("tmp"));
        xtask.stdout(Stdio::null()).stderr(Stdio::null());
        let mut first = xtask.process_group(0).spawn().unwrap();

        let id = |file: &str| {
            let text = fs::read_to_string(dir.join(file)).unwrap_or_default();
            text.trim().to_owned()
        };
        let started = comes_true(&|| !id("app").is_empty() && !id("watch").is_empty());
        // The folder of the test has the id of the second process in its name.
        let made = || fs::read_dir(dir.join("tmp")).unwrap().next();
        let folder = made().map(|folder| folder.unwrap().file_name());
        let group = if whole_group { "-" } else { "" };
        let to = format!("{group}{}", first.id());
        assert!(kill(&["-s", signal, "--", &to]));
        assert!(!first.wait().unwrap().success());
        assert!(started, "{signal}: the app did not start");
        let folder = folder.unwrap().into_string().unwrap();
        let second = folder.rsplit('-').next().unwrap();
        for (what, id) in [
            ("the app", &*id("app")),
            ("the watch", &*id("watch")),
            ("the second process", second),
        ] {
            let ended = comes_true(&|| !kill(&["-0", id]));
            assert!(ended, "{signal}: {what} runs on");
        }
        assert!(made().is_none(), "{signal}: {folder} is still there");
        fs::remove_dir_all(dir).unwrap();
    }
}

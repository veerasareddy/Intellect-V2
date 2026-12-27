//! The whole smoke test on installers whose app is a script that behaves as the real one, or as the
//! file `mode` says. The tools that install are stand-ins too. The lists of processes and sockets
//! are those of the system, but without the sockets of anybody else on the computer.

use super::*;
use crate::tests::Temp;
use started::LOOK;
use std::fs::Permissions;
use std::net::{Ipv4Addr, TcpListener};
use std::os::unix::fs::PermissionsExt;

/// `mode` names what goes wrong, and after a `@` the step in which it does.
const APP: &str = r#"
mode=$(cat "$dir/mode" 2>/dev/null)
if [ "$1" = --appimage-extract ]; then
  mkdir squashfs-root && : > squashfs-root/THIRD-PARTY-NOTICES.txt
  [ "$mode" != database ] || printf 'SQLite format 3\000' > squashfs-root/fees.dat
  exit
fi
data=$2; step=$4; file=$5
result() {
  echo "{\"step\":\"$step\",\"checks\":[{\"name\":\"the banner\",\"held\":$1,\"reason\":\"gone\"}]}" > "$file"
}
echo "app in $(basename "$PWD") on $(basename "$data"): ${step:-a second start}" >> "$dir/calls"
if [ "$(basename "$data")" = owner ]; then
  echo "a time $(cat "$dir/finds")" >> "$data/logs/intellect.log"; echo $$ > "$dir/hangs"; exec sleep 20
fi
case "$mode $step" in
"banner first") result false; exit 1 ;;
"code first" | "ends instance") result true; exit 4 ;;
"skips instance") result true; exit ;;
"silent first") exit 0 ;;
"stuck first") mkdir -p "$data/kept/file"; chmod 500 "$data/kept"; exit 1 ;;
"killed first") result true; kill -9 $$ ;;
# Shorter than the limit: only the stop can end it with the right message.
"hangs first") echo $$ > "$dir/hangs"; exec sleep 200 ;;
esac
case "$mode $file" in
"early "*/over.json) exit ;;
"after "*/over.json)
  echo 'intellect-v2: ready for a second start'; : > "$data/ready"
  echo $$ > "$dir/hangs"; exec sleep 600 ;;
"late "*/over-data.json) echo $$ > "$dir/hangs"; exec sleep 600 ;;
"loses "*/over-data.json | "spare "*/over-data.json) result false; exit 1 ;;
"spare "*/over-data-spare.json) echo $$ > "$dir/hangs"; exec sleep 600 ;;
esac
case "$mode" in *@"$step")
  case "$mode" in
  tcp@*) node -e "require('net').createServer().listen(0, '127.0.0.1', $listens" "$dir/listens" & ;;
  udp@*) node -e "require('dgram').createSocket('udp6').bind(0, '::1', $listens" "$dir/listens" & ;;
  to-*) port=${mode#to-}; port=${port%@*}
    node -e "require('net').connect($port, '127.0.0.1', $listens" "$dir/listens" & ;;
  esac
  node=$!
  until [ -e "$dir/listens" ]; do sleep 0.05; done ;;
esac
# The web view, and Node with its socket, until two looks of the watch have seen them. The step
# `over` has no watch, and a second start waits only if it is to hold a socket.
if [ "$step" ] && [ "$mode" != blind ]; then
  "$dir/WebKitNetworkProcess" & web_view=$!
fi
looks() { cat "$dir"/smoke-*/watch.log | grep -c '^== look'; }
case "$file $mode" in
*/over* | " "*[!@] | " ") ;;
*)
  seen=$(looks) tries=0
  until [ "$(looks)" -gt $((seen + 1)) ] || [ $((tries += 1)) -gt 6000 ]; do sleep 0.05; done ;;
esac
[ -z "$node" ] || { kill "$node"; wait "$node"; } 2>/dev/null
case "$step" in
first) mkdir -p "$data/logs" && : > "$data/setting" || exit 9 ;;
second) [ -e "$data/setting" ] || result false ;;
instance)
  echo $$ > "$dir/pid"
  : > "$data/ready"; echo 'intellect-v2: ready for a second start'
  tries=0
  until [ -e "$data/raise.request" ] || [ $((tries += 1)) -gt 6000 ]; do sleep 0.05; done
  rm "$data/raise.request" ;;
"")
  [ -e "$data/ready" ] || exit 6
  if [ "$mode" = waits ] && [ -e "$dir"/smoke-*/over.txt ]; then
    echo $$ > "$dir/hangs"; exec sleep 600
  fi
  [ "$mode" = mute ] || said='the engine did not start: already running'
  echo "$said" > "$data/logs/intellect.log"
  : > "$data/raise.request"
  [ "$mode" != again ] || exit 5
  exit ;;
esac
[ -z "$web_view" ] || kill "$web_view"
[ -e "$file" ] || result true"#;

/// `intellect-headless`, which makes an owner and lets them in again, or refuses with the code in
/// `refuses`. Its log says what an app that has read the item says.
const HEADLESS: &str = r#"
read -r line
mkdir -p "$2/logs"; echo "a time the owner's sign-in was read from the secret store" >> "$2/logs/intellect.log"
password=$(printf '%s' "$line" | sed 's/.*"password":"\([^"]*\)".*/\1/')
echo "$1 $(basename "$2"): $(printf '%s' "$line" | sed 's/.*"op":"\([^"]*\)".*/\1/')" >> "$dir/calls"
if [ -e "$dir/refuses" ]; then echo "{\"answer\":{\"reason_code\":\"$(cat "$dir/refuses")\"}}"; exit; fi
case "$line" in
*owner.create*) echo "$password" > "$dir/password"; code=',"recovery_code":"a new code"' ;;
*) [ "$password" = "$(cat "$dir/password")" ] || exit 1 ;;
esac
echo "{\"answer\":{\"command_id\":\"an id\"$code}}""#;

/// The app ends it. When the test has ended the app, it ends with the folder of the test, and after
/// ten minutes when nobody has removed that.
const WEB_VIEW: &str =
    "tries=0; while [ -e \"$0\" ] && [ $((tries += 1)) -le 1200 ]; do sleep 0.5; done";

/// Node says that its socket is open. It ends as the web view does.
const LISTENS: &str = "() => { const { existsSync, writeFileSync } = require('fs'); \
    const file = process.argv[1]; writeFileSync(file, ''); \
    setTimeout(() => process.exit(), 600000); \
    setInterval(() => existsSync(file) || process.exit(), 500) })";

const TOOLS: &str = r#"
name=$(basename "$0")
case "$name $*" in
"node "*) cat "$dir/sum"; exit ;;
"powershell.exe "*Start-Process*) call="msiexec $SMOKE_ARGUMENTS" ;;
"powershell.exe "*Uninstall*) call="products" ;;
*) call="$name $*" ;;
esac
printf '%s\n' "$call" | sed "s|$dir|DIR|g" >> "$dir/calls"
unpack() {
  mkdir -p "$1/bin" && cp "$dir/app" "$1/bin/intellect-v2" && : > "$1/THIRD-PARTY-NOTICES.txt"
}
# What a test has this change of the system do.
change() { [ -e "$dir/$1" ] && . "$dir/$1"; }
case "$call" in
"hdiutil attach "*)
  app="$6/Intellect V2.app/Contents"
  unpack "$app" && mv "$app/bin" "$app/MacOS"
  mkdir "$dir/disk" && : > "$dir/disk/owner.db" && ln -s "$dir/disk" "$6/Applications"
  change change ;;
"hdiutil detach "*) rm -r "$3"/* ;;
"ditto "*) mkdir -p "$2" && cp -R "$1/." "$2" ;;
"dpkg-deb "*) unpack "$3" ;;
"msiexec /a "*) unpack "$dir/run/unpacked" ;;
"msiexec /i "*)
  mkdir "$dir/run/installed" && cp "$dir/app" "$dir/run/installed/intellect-v2.exe"
  echo 'Intellect V2' >> "$dir/packages" ;;
"sudo -n apt-get install -y --reinstall "* | "msiexec /fa "*) change over ;;
"sudo -n apt-get "*) change change || echo intellect-v2 >> "$dir/packages" ;;
"sudo -n dpkg "* | "msiexec /x "*) echo other > "$dir/packages" ;;
products | "dpkg-query "*) cat "$dir/packages" ;;
esac
if [ "$(cat "$dir/fails" 2>/dev/null)" = "$name $1" ]; then echo "no luck" >&2; exit 1; fi"#;

/// macOS names a script by its shell unless the whole command is asked for.
const PS: &str = "exec /bin/ps -axww -o pid=,ppid=,command=";

/// The watch of macOS holds its flow to this computer here.
const OSASCRIPT: &str =
    "echo $$ > \"$0.id\"; exec /usr/bin/osascript \"$1\" \"$2\" \"$3\" \"$4\" 127.0.0.1";

/// Of the sockets of the system only those of this program, of the flow of this watch and of what
/// has the folder of this test in its command. Anybody else on the computer, another test too, can
/// open one and end before a list of processes has its owner, and the watch rightly fails then.
const OURS: &str = r#"
ours=$(/bin/ps -axww -o pid=,command= | grep -F "$dir/" | awk '{ print $1 }')
ours=$(echo $ours $this $(cat "$dir/osascript.id" 2> /dev/null) | tr ' ' '|')
"#;
const NETTOP: &str = r#"/usr/bin/nettop "$@" |
  awk -v ours="[.]($ours),+\$" '!/<->/ { keep = $0 ~ ours } keep'"#;
const SS: &str = r#"ss "$@" | grep -E "pid=($ours),""#;

/// For what ends by itself. Nothing takes so long but on a computer that hardly gets on.
const LONG: Duration = Duration::from_secs(300);
/// The same time in looks.
const LONG_LOOKS: u32 = 3000;
/// Only for a program that hangs. Any other may need longer on a busy computer, so a test with this
/// limit takes single steps.
const SHORT: Duration = Duration::from_millis(300);

fn limits(program: Duration, together: Duration) -> Limits {
    Limits { program, together }
}

/// A folder with an installer of that ending, its checksum and the tools.
fn setup(ending: &str) -> Temp {
    let temp = Temp::new(ending);
    let (dir, this) = (temp.0.display(), process::id());
    let start = format!("dir='{dir}'; this={this}; listens=\"{LISTENS}\"");
    temp.script("app", &format!("{start}{APP}"));
    // A downloaded file is not executable.
    let installer = temp.script(&format!("x.{ending}"), &format!("{start}{APP}"));
    fs::set_permissions(installer, Permissions::from_mode(0o644)).unwrap();
    let tools = format!("{start}{TOOLS}");
    for name in [
        "node",
        "hdiutil",
        "ditto",
        "codesign",
        "powershell.exe",
        "dpkg-deb",
        "dpkg-query",
        "sudo",
    ] {
        temp.script(name, &tools);
    }
    temp.script("ps", PS);
    // The second name is for a test that has a `nettop` of its own, which asks this one.
    for name in ["nettop", "ours"] {
        temp.script(name, &format!("{start}{OURS}{NETTOP}"));
    }
    temp.script("ss", &format!("{start}{OURS}{SS}"));
    temp.script("osascript", OSASCRIPT);
    temp.script("WebKitNetworkProcess", WEB_VIEW);
    // Where the package of Linux has its program.
    temp.script("intellect-v2", &format!("{start}{APP}"));
    fs::write(temp.0.join("sum"), "5a5a\n").unwrap();
    fs::write(temp.0.join("packages"), "other\n").unwrap();
    let sums = format!("0000  y.{ending}\n5a5a  x.{ending}\n");
    fs::write(temp.0.join(CHECKSUMS), sums).unwrap();
    temp
}

/// Gives a tool as its stand-in, if it has one.
fn tool(temp: &Temp) -> impl Fn(&str) -> PathBuf {
    |name| {
        let name = Path::new(name).file_name().unwrap();
        let stand_in = temp.0.join(name);
        if stand_in.exists() {
            stand_in
        } else {
            name.into()
        }
    }
}

fn test(temp: &Temp, os: &str, ending: &str) -> Result<(), String> {
    test_until(temp, os, ending, Stop::default())
}

fn test_until(temp: &Temp, os: &str, ending: &str, stop: Stop) -> Result<(), String> {
    let installer = temp.0.join(format!("x.{ending}"));
    let run = temp.0.join("run");
    let limits = limits(LONG, 10 * LONG);
    smoke(&installer, os, run, limits, stop, &tool(temp))
}

/// Runs the test and stops it as soon as the file `moment` is there. The file `stopped` says so to
/// the stand-ins. Says why it failed, and gives the calls after that moment.
fn stopped(temp: &Temp, os: &str, ending: &str, moment: &str) -> (String, String) {
    let (stop, file) = (Stop::default(), temp.0.join(moment));
    let (there, dir) = (Arc::clone(&stop), temp.0.clone());
    let stops = thread::spawn(move || {
        let came = comes_true(LONG_LOOKS, || file.exists());
        let before = fs::read_to_string(dir.join("calls")).unwrap_or_default();
        there.store(true, SeqCst);
        fs::write(dir.join("stopped"), "").unwrap();
        came.then_some(before)
    });
    let failed = test_until(temp, os, ending, stop).unwrap_err();
    let before = stops.join().unwrap();
    let before = before.unwrap_or_else(|| panic!("`{moment}` never came: {failed}"));
    let after = calls(temp).strip_prefix(&before).unwrap().to_owned();
    (failed, after)
}

/// Whether the process whose id is in that file still runs.
fn runs(temp: &Temp, file: &str) -> bool {
    let id = fs::read_to_string(temp.0.join(file)).unwrap();
    let asked = Command::new("kill").args(["-0", id.trim()]).output();
    asked.unwrap().status.success()
}

/// The test on an AppImage, whose installer is its app.
fn image(mode: &str) -> (Temp, Result<(), String>) {
    let temp = setup("AppImage");
    fs::write(temp.0.join("mode"), mode).unwrap();
    let result = test(&temp, "linux", "AppImage");
    (temp, result)
}

fn calls(temp: &Temp) -> String {
    fs::read_to_string(temp.0.join("calls")).unwrap_or_default()
}

/// The logs of this run.
fn logs(temp: &Temp, ending: &str) -> PathBuf {
    temp.0.join(format!("smoke-{ending}-{}", process::id()))
}

const RUNS: &str = "\
app in run on data: first
app in run on data: second
app in run on data: instance
app in run on data: a second start
app in run on data: instance
";

const OVER: &str = "\
app in run on data: a second start
app in run on data: second
";

#[test]
fn t_rel_015_each_installer_is_installed_checked_and_removed() {
    let process = process::id();
    let msi = |action: &str, property: &str| {
        format!(
            "msiexec /{action} \"DIR/x.msi\" /qn /norestart /l*v \
             \"DIR/smoke-msi-{process}/msiexec-{action}.log\" {property}\n"
        )
    };
    let folder = "INSTALLDIR=\"DIR/run/installed\"";
    let ditto = "ditto DIR/run/unpacked/Intellect V2.app DIR/run/installed/Intellect V2.app\n";
    for (os, ending, before, again, after) in [
        (
            "linux",
            "AppImage",
            String::new(),
            String::new(),
            String::new(),
        ),
        (
            "linux",
            "deb",
            "dpkg-deb -x DIR/x.deb DIR/run/unpacked\n\
             dpkg-query -W --showformat=${Package}\\n\n\
             sudo -n apt-get install -y DIR/x.deb\n\
             dpkg-query -W --showformat=${Package}\\n\n"
                .to_owned(),
            "sudo -n apt-get install -y --reinstall DIR/x.deb\n".to_owned(),
            "sudo -n dpkg --purge intellect-v2\n".to_owned(),
        ),
        (
            "macos",
            "dmg",
            format!(
                "hdiutil attach -nobrowse -noautoopen -readonly -mountpoint \
                 DIR/run/unpacked DIR/x.dmg\n{ditto}\
                 codesign --verify --deep --strict DIR/run/installed/Intellect V2.app\n"
            ),
            ditto.to_owned(),
            "hdiutil detach -force DIR/run/unpacked\n".to_owned(),
        ),
        (
            "windows",
            "msi",
            msi("a", "TARGETDIR=\"DIR/run/unpacked\"")
                + "products\n"
                + &msi("i", folder)
                + "products\n",
            msi("fa", folder),
            msi("x", folder),
        ),
    ] {
        let temp = setup(ending);
        // What an earlier run left stays, and does not stand for this one.
        let earlier = temp.0.join(format!("smoke-{ending}-1")).join("first.json");
        fs::create_dir(earlier.parent().unwrap()).unwrap();
        fs::write(&earlier, "").unwrap();
        assert_eq!(test(&temp, os, ending), Ok(()), "{ending}");
        let expected = format!("{before}{RUNS}{again}{OVER}{after}");
        assert_eq!(calls(&temp), expected, "{ending}");
        assert!(!temp.0.join("run").exists(), "{ending}");
        assert!(earlier.exists());
        let over = fs::read_to_string(logs(&temp, ending).join("over.txt")).unwrap();
        let expected = "the installer: it ended well\n\
                        the running app: still runs\n\
                        a second start: it ended well\n\
                        the running app after it: it ended well\n\
                        the data: the installed app has read it back\n";
        assert_eq!(over, expected, "{ending}");
    }
}

/// The test on an installer with an owner in the secret store, about which the log of the app says
/// `finds`. Gives how it ended, and what the measurement says.
fn with_an_owner(os: &str, ending: &str, finds: &str) -> (Temp, Result<(), String>, String) {
    let temp = setup(ending);
    let dir = temp.0.display();
    temp.script(store::HEADLESS, &format!("dir='{dir}'{HEADLESS}"));
    fs::write(temp.0.join("finds"), finds).unwrap();
    let result = test(&temp, os, ending);
    let said = fs::read_to_string(logs(&temp, ending).join("store.txt")).unwrap_or_default();
    (temp, result, said)
}

const FOUND: &str = "INFO the owner's sign-in was read from the secret store";
const SILENT: &str =
    "ERROR the owner's item was not read from the secret store: it does not answer";
const LOST: &str = "ERROR the start could not read the owner's sign-in: there is no item";

/// The answer of the program can hold a recovery code, and its input holds the password.
#[test]
fn t_sec_001_the_installed_app_reads_the_item_after_a_restart_and_after_an_update() {
    let (temp, result, said) = with_an_owner("linux", "AppImage", FOUND);
    assert_eq!(result, Ok(()));
    let expected = "a first run: it has created the owner\n\
                    the same program again: the password is right\n\
                    store-first: the app has read the item\n\
                    store-second: the app has read the item\n\
                    store-update: the app has read the item\n";
    assert_eq!(said, expected);
    let on_owner = "app in run on owner: a second start\n";
    let created = "serve owner: owner.create\nserve owner: session.login\n";
    let (before, over) = RUNS.split_at(RUNS.rfind("app in run").unwrap());
    let expected = format!("{before}{created}{on_owner}{on_owner}{over}{OVER}{on_owner}");
    assert_eq!(calls(&temp), expected);
    assert!(!runs(&temp, "hangs"), "the last app");
    let password = fs::read_to_string(temp.0.join("password")).unwrap();
    assert_eq!(password.trim().len(), 32);
    for file in fs::read_dir(logs(&temp, "AppImage")).unwrap() {
        let text = fs::read_to_string(file.unwrap().path()).unwrap();
        assert!(!text.contains(password.trim()) && !text.contains("a new code"));
    }
}

/// macOS may ask a person after an update, which is measured. Everywhere else the item has to be
/// read, and nowhere may it look as if it were missing.
#[test]
fn t_sec_001_an_item_that_the_installed_app_cannot_read_is_said_and_only_macos_may_ask() {
    let silent = "the app has not read the item: it does not answer";
    let (_, result, said) = with_an_owner("macos", "dmg", SILENT);
    assert_eq!(result, Ok(()));
    assert_eq!(said.matches(silent).count(), 3, "{said}");
    assert_eq!(said.matches(store::TOLERATED).count(), 3, "{said}");
    for (os, ending) in [("linux", "AppImage"), ("windows", "msi")] {
        let (_, result, said) = with_an_owner(os, ending, SILENT);
        assert!(result.unwrap_err().contains(&format!("store: {silent}")));
        assert_eq!(said.matches(silent).count(), 1, "{said}");
        assert!(!said.contains(store::TOLERATED), "{said}");
    }
    let (_, result, _) = with_an_owner("macos", "dmg", LOST);
    assert!(result.unwrap_err().contains("there is no item"));
}

#[test]
fn t_sec_001_an_owner_who_is_not_created_fails_with_the_code_of_the_refusal() {
    let temp = setup("AppImage");
    let dir = temp.0.display();
    temp.script(store::HEADLESS, &format!("dir='{dir}'{HEADLESS}"));
    fs::write(temp.0.join("refuses"), "SECRET_STORE_UNAVAILABLE").unwrap();
    let failed = test(&temp, "linux", "AppImage").unwrap_err();
    let said = "store: owner.create was refused: SECRET_STORE_UNAVAILABLE";
    assert!(failed.contains(said), "{failed}");
}

/// Each row: what is wrong, and what the failure says.
#[test]
fn a_failed_step_is_named_with_its_reason_and_leaves_nothing_behind() {
    for (mode, said) in [
        (
            "database",
            "contents: it ships a database: squashfs-root/fees.dat",
        ),
        (
            "banner",
            "first: the check \"the banner\" did not hold: gone",
        ),
        ("code", "first: `first` ended with exit status: 4"),
        ("killed", "first: `first` ended with signal: 9 (SIGKILL)"),
        ("silent", "first: the app wrote no result"),
        ("ends", "instance: `instance` ended with exit status: 4"),
        (
            "skips",
            "instance: the app ended before a second start could come",
        ),
        ("mute", "instance: the second start did not say"),
        (
            "again",
            "instance: `second-start` ended with exit status: 5",
        ),
        (
            "early",
            "over: the app ended before the installer could run",
        ),
        // This installer unpacks to its notices alone.
        ("loses", "over: there is no other program to read the data"),
    ] {
        let (temp, result) = image(mode);
        let failed = result.unwrap_err();
        assert!(failed.contains(&format!("failed: {said}")), "{failed}");
        let logs = logs(&temp, "AppImage").display().to_string();
        assert!(
            failed.ends_with(&format!("its logs are in {logs}")),
            "{failed}"
        );
        assert!(!temp.0.join("run").exists(), "{mode}");
    }
}

#[test]
fn a_program_that_passes_a_limit_is_ended() {
    for (limits, said) in [
        (
            limits(SHORT, LONG),
            "`first` passed the limit of 300ms and was ended as process ",
        ),
        (
            limits(LONG, SHORT),
            "the whole test passed its limit, and `first` was ended as process ",
        ),
    ] {
        let temp = setup("AppImage");
        fs::write(temp.0.join("mode"), "hangs").unwrap();
        let (app, run, tool) = (temp.0.join("x.AppImage"), temp.0.join("run"), tool(&temp));
        let mut smoke = Smoke::new(&app, "linux", run, limits, &tool).unwrap();
        let app = temp.0.join("app");
        let failed = smoke.self_check(&app, "first", "first").unwrap_err();
        let id = failed.strip_prefix(said).expect(&failed);
        let alive = Command::new("kill").args(["-0", id]).output().unwrap();
        assert!(!alive.status.success(), "process {id} still runs");
        // The removal has time of its own.
        smoke.limits.program = LONG;
        smoke.undo = Some(("the installed app", smoke.tool("true")));
        assert_eq!(smoke.remove(), Ok(()));
        assert!(!temp.0.join("run").exists());
    }
}

/// The app is ended at once and no other start of it follows.
#[test]
fn a_test_that_is_stopped_ends_the_app_and_removes_everything() {
    let temp = setup("deb");
    fs::write(temp.0.join("mode"), "hangs").unwrap();
    let watch = temp.0.join("watch");
    temp.script("ps", &format!("echo $PPID > '{}'\n{PS}", watch.display()));
    let (failed, after) = stopped(&temp, "linux", "deb", "hangs");
    let said = "failed: first: the test was stopped, and `first` was ended as process ";
    assert!(failed.contains(said), "{failed}");
    assert_eq!(after, "sudo -n dpkg --purge intellect-v2\n");
    assert!(!temp.0.join("run").exists());
    assert!(!runs(&temp, "hangs"), "the app still runs");
    let ended = comes_true(LONG_LOOKS, || !runs(&temp, "watch"));
    assert!(ended, "the watch still runs");
}

/// What changes the system goes on to its end, since a half of it could not be undone. Then nothing
/// new begins but the removal, which is not stopped.
#[test]
fn a_change_goes_on_when_the_test_is_stopped_and_is_then_undone() {
    // After the stop it still needs a second.
    let slow = ": > \"$dir/changing\"; tries=0
        until [ -e \"$dir/stopped\" ] || [ $((tries += 1)) -gt 6000 ]; do sleep 0.05; done
        sleep 1; echo intellect-v2 >> \"$dir/packages\"; echo changed >> \"$dir/calls\"";
    let temp = setup("deb");
    fs::write(temp.0.join("change"), slow).unwrap();
    let (failed, after) = stopped(&temp, "linux", "deb", "changing");
    let said = "failed: install: the test was stopped\n";
    assert!(failed.contains(said), "{failed}");
    assert_eq!(after, "changed\nsudo -n dpkg --purge intellect-v2\n");
    assert!(!temp.0.join("run").exists());

    // So does the installer over the running app. The app is ended, and nothing is said of it.
    let temp = setup("deb");
    fs::write(temp.0.join("over"), slow).unwrap();
    let (failed, after) = stopped(&temp, "linux", "deb", "changing");
    let said = "failed: over: the test was stopped\n";
    assert!(failed.contains(said), "{failed}");
    assert_eq!(after, "changed\nsudo -n dpkg --purge intellect-v2\n");
    assert!(!runs(&temp, "pid"), "the app still runs");
    assert!(!logs(&temp, "deb").join("over.txt").exists());
}

/// The last program that reads the data is ended by the stop, so it does not mean that the data is
/// lost.
#[test]
fn a_test_that_is_stopped_does_not_judge_the_data() {
    let temp = setup("deb");
    fs::write(temp.0.join("mode"), "spare").unwrap();
    let (failed, _) = stopped(&temp, "linux", "deb", "hangs");
    let said = "failed: over: the test was stopped\n";
    assert!(failed.contains(said), "{failed}");
}

/// A tool of the watch that hangs from the start, and one that hangs after the last look at the
/// app and when the test is stopped.
#[test]
fn a_watch_that_hangs_ends_with_an_error() {
    let temp = setup("AppImage");
    temp.script("ps", "exec sleep 600");
    let (app, run, tool) = (temp.0.join("x.AppImage"), temp.0.join("run"), tool(&temp));
    let smoke = Smoke::new(&app, "linux", run, limits(SHORT, LONG), &tool).unwrap();
    let failed = Watch::start(&smoke).err().unwrap();
    let said = "`watch` passed the limit of 300ms and was ended";
    assert!(failed.starts_with(said), "{failed}");

    let temp = setup("AppImage");
    // It says that it hangs, once, and for less than the limit: only the stop can end it.
    let hangs =
        "[ ! -e \"$0.hang\" ] || { rm \"$0.hang\"; echo $$ > \"$0.hangs\"; exec sleep 200; }";
    temp.script("ps", &format!("{hangs}\n{PS}"));
    let (app, run, tool) = (
        temp.0.join("x.AppImage"),
        temp.0.join("run"),
        self::tool(&temp),
    );
    let smoke = Smoke::new(&app, "linux", run, limits(LONG, LONG), &tool).unwrap();
    let watch = Watch::start(&smoke).unwrap_or_else(|error| panic!("{error}"));
    fs::write(temp.0.join("ps.hang"), "").unwrap();
    assert!(comes_true(LONG_LOOKS, || temp.0.join("ps.hangs").exists()));
    smoke.stop.store(true, SeqCst);
    let failed = watch.end(&[]).unwrap_err();
    let said = "the test was stopped, and `watch` was ended";
    assert!(failed.starts_with(said), "{failed}");
    let ended = comes_true(1000, || !runs(&temp, "ps.hangs"));
    assert!(ended, "the tool of the watch still runs");

    let temp = setup("AppImage");
    temp.script("sh", "echo 'no such tool'");
    let failed = test(&temp, "linux", "AppImage").unwrap_err();
    let said = "failed: watch: the watch ended by itself: no such tool";
    assert!(failed.contains(said), "{failed}");
}

/// Windows keeps the files of a program for a moment after its end. Here the folder opens after half
/// a second, of the five that the removal waits.
#[test]
fn a_folder_that_opens_after_a_moment_is_removed() {
    assert_eq!(ENDING * LOOK, Duration::from_secs(5));
    let temp = setup("AppImage");
    let (app, run, tool) = (temp.0.join("x.AppImage"), temp.0.join("run"), tool(&temp));
    let mut smoke = Smoke::new(&app, "linux", run.clone(), limits(LONG, LONG), &tool).unwrap();
    let kept = run.join("kept");
    fs::create_dir_all(kept.join("file")).unwrap();
    fs::set_permissions(&kept, Permissions::from_mode(0o500)).unwrap();
    let opens = thread::spawn(move || {
        thread::sleep(5 * LOOK);
        fs::set_permissions(kept, Permissions::from_mode(0o700)).unwrap();
    });
    assert_eq!(smoke.remove(), Ok(()));
    assert!(!run.exists());
    opens.join().unwrap();
}

#[test]
fn a_folder_that_cannot_be_removed_is_said() {
    let (temp, result) = image("stuck");
    let kept = temp.0.join("run/data/kept");
    fs::set_permissions(kept, Permissions::from_mode(0o700)).unwrap();
    let failed = result.unwrap_err();
    let run = temp.0.join("run");
    let said = format!("\nxtask: remove: {} is not removed\n", run.display());
    assert!(failed.contains(&said), "{failed}");
}

#[test]
fn a_folder_that_this_run_did_not_make_is_refused_and_stays() {
    for theirs in ["logs", "run"] {
        let temp = setup("AppImage");
        let folder = if theirs == "run" {
            temp.0.join("run")
        } else {
            logs(&temp, "AppImage")
        };
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("theirs"), "").unwrap();
        let failed = test(&temp, "linux", "AppImage").unwrap_err();
        let said = format!("could not create {}: ", folder.display());
        assert!(failed.starts_with(&said), "{failed}");
        assert!(folder.join("theirs").exists());
        assert_eq!(calls(&temp), "");
    }
}

#[test]
fn the_sockets_in_these_tests_are_not_those_of_anybody_else() {
    let temp = setup("AppImage");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().to_string();
    let this = process::id();
    let (tool, arguments, this) = if cfg!(target_os = "macos") {
        ("nettop", "-L 1 -n -J state", format!(".{this},,"))
    } else {
        ("ss", "-H -t -u -a -n -p", format!("pid={this},"))
    };
    // A busy computer leaves out a part of a list now and then.
    let shown = comes_true(LONG_LOOKS, || {
        let mut list = Command::new(temp.0.join(tool));
        let list = list.args(arguments.split(' ')).output().unwrap();
        let list = String::from_utf8(list.stdout).unwrap();
        // On macOS the owner has a line of its own before its sockets.
        let mut owners = list.lines().filter(|line| !line.contains("<->"));
        assert!(owners.all(|line| line.contains(&this)), "{list}");
        list.contains(&port)
    });
    assert!(shown);
}

/// In each step, not only at one moment. CI has Node, which plays the process that the app starts.
#[test]
fn t_sec_002_a_socket_that_the_app_opens_is_found_from_outside() {
    if Command::new("node").arg("--version").output().is_err() {
        return;
    }
    let gateway = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = gateway.local_addr().unwrap().port();
    let to = format!("->127.0.0.1:{port} of process ");
    for (mode, start, address, to) in [
        ("tcp@first", "first", "tcp 127.0.0.1:", ""),
        ("udp@second", "second", "udp [::1]:", ""),
        (
            &format!("to-{port}@instance"),
            "instance",
            "tcp 127.0.0.1:",
            &to,
        ),
        ("udp@", "second-start", "udp [::1]:", ""),
    ] {
        let (_temp, result) = image(mode);
        let failed = result.unwrap_err();
        let said = format!("failed: sockets: `{start}` holds a network socket: {address}");
        assert!(failed.contains(&said), "{failed}");
        assert!(
            failed.contains(to) && failed.contains("node -e"),
            "{failed}"
        );
    }
}

/// A process can still begin after the first list and end before the second.
#[test]
fn t_sec_002_a_socket_of_a_process_that_no_list_of_processes_has_is_found() {
    if Command::new("node").arg("--version").output().is_err() {
        return;
    }
    let temp = setup("AppImage");
    fs::write(temp.0.join("mode"), "tcp@first").unwrap();
    // Of what the app has started only the web view is listed. The names do not say what that is:
    // Node has that of the app before it begins, and both lose theirs while they end. So the id of
    // a process that was left out once is kept, and it is left out from then on.
    let hides = "BEGIN { while ((getline id < ids) > 0) hidden[id] }
        { line[NR] = $0 } index($0, app) { apps[$1] } END { for (n = 1; n <= NR; n++) {
        split(line[n], word); if (line[n] !~ /WebKit/ && (word[1] in hidden || word[2] in apps))
        print word[1] >> ids; else print line[n] } }";
    let [app, ids] = ["run/app.AppImage", "hidden"].map(|name| temp.0.join(name));
    let (app, ids) = (app.display(), ids.display());
    let shows = format!("({PS}) | awk -v app='{app}' -v ids='{ids}' '{hides}'");
    temp.script("ps", &shows);
    let failed = test(&temp, "linux", "AppImage").unwrap_err();
    let said = "sockets: no list of processes has the owner of tcp 127.0.0.1:";
    assert!(failed.contains(said), "{failed}");
}

#[test]
fn a_wrong_or_missing_checksum_stops_before_anything_is_started() {
    for (file, text) in [("sum", "5a5b\n"), (CHECKSUMS, "5a5a  y.deb\n")] {
        let temp = setup("deb");
        fs::write(temp.0.join(file), text).unwrap();
        let failed = test(&temp, "linux", "deb").unwrap_err();
        assert!(failed.contains("failed: checksum: "), "{failed}");
        assert_eq!(calls(&temp), "");
        assert!(!temp.0.join("run").exists());
    }
    let temp = setup("deb");
    let failed = test(&temp, "macos", "deb").unwrap_err();
    assert!(
        failed.contains("x.deb is no installer of macos"),
        "{failed}"
    );
    assert!(!logs(&temp, "deb").exists());
}

#[test]
fn an_installed_app_is_neither_replaced_nor_removed() {
    let installed = format!(
        "install: Intellect V2 is already installed here. If you did not install it, see \
         {CLEANING}\n"
    );
    for (os, ending, package, said) in [
        ("linux", "deb", "intellect-v2\nother\n", &*installed),
        ("windows", "msi", "other\r\nIntellect V2\r\n", &installed),
        ("linux", "deb", "\n", "list of installed packages is empty"),
    ] {
        let temp = setup(ending);
        fs::write(temp.0.join("packages"), package).unwrap();
        let failed = test(&temp, os, ending).unwrap_err();
        assert!(failed.contains(said), "{failed}");
        let calls = calls(&temp);
        let changes = ["sudo", "msiexec /i", "msiexec /x", "app "];
        assert!(!changes.iter().any(|call| calls.contains(call)), "{calls}");
    }
}

#[test]
fn what_could_not_be_removed_is_said_and_a_broken_seal_fails() {
    let temp = setup("dmg");
    fs::write(temp.0.join("fails"), "hdiutil detach").unwrap();
    let failed = test(&temp, "macos", "dmg").unwrap_err();
    let left = temp.0.join("run").display().to_string();
    let said = format!("failed: remove: the disk image and {left} are not removed: `remove`");
    assert!(failed.contains(&said), "{failed}");
    assert!(failed.contains("exit status: 1: no luck\n"), "{failed}");
    assert!(temp.0.join("run").exists());

    let temp = setup("dmg");
    fs::write(temp.0.join("fails"), "codesign --verify").unwrap();
    let failed = test(&temp, "macos", "dmg").unwrap_err();
    assert!(failed.contains("failed: install: `seal` ended"), "{failed}");
    assert!(calls(&temp).ends_with("hdiutil detach -force DIR/run/unpacked\n"));

    // An install that failed half-way is removed too.
    let temp = setup("deb");
    fs::write(temp.0.join("fails"), "sudo -n").unwrap();
    let failed = test(&temp, "linux", "deb").unwrap_err();
    assert!(
        failed.contains("failed: install: `install` ended"),
        "{failed}"
    );
    assert!(failed.contains("the installed app and "), "{failed}");
    assert!(calls(&temp).ends_with("sudo -n dpkg --purge intellect-v2\n"));
}

/// Runs the test with what `change` does in place of the install or after the attach. Says why it
/// failed, and whether the change was undone.
fn changed(os: &str, ending: &str, change: &str) -> (String, bool) {
    let temp = setup(ending);
    fs::write(temp.0.join("change"), change).unwrap();
    let failed = test(&temp, os, ending).unwrap_err();
    assert!(!temp.0.join("run").exists(), "{change}: {failed}");
    let calls = calls(&temp);
    let undone = ["hdiutil detach", "sudo -n dpkg --purge"]
        .iter()
        .any(|undo| calls.contains(undo));
    (failed, undone)
}

#[test]
fn a_package_that_the_system_does_not_list_fails_and_is_removed() {
    let ended = "install: `install` ended with exit status: 1";
    for (change, said, undone) in [
        (":", "install: the system does not list Intellect V2", true),
        (
            ": > \"$dir/packages\"",
            "install: the list of installed packages is empty",
            true,
        ),
        (": > \"$dir/packages\"; exit 1", ended, true),
        ("exit 1", ended, false),
    ] {
        let (failed, found) = changed("linux", "deb", change);
        assert!(failed.contains(&format!("failed: {said}")), "{failed}");
        assert_eq!(found, undone, "{change}");
    }
}

#[test]
fn a_change_that_passed_the_limit_is_undone_and_a_failed_attach_is_not() {
    for (os, ending) in [("macos", "dmg"), ("linux", "deb")] {
        let temp = setup(ending);
        fs::write(temp.0.join("change"), "exec sleep 600").unwrap();
        let installer = temp.0.join(format!("x.{ending}"));
        let (run, tool) = (temp.0.join("run"), tool(&temp));
        let mut smoke = Smoke::new(&installer, os, run, limits(SHORT, LONG), &tool).unwrap();
        let failed = if ending == "dmg" {
            smoke.unpack().unwrap_err()
        } else {
            let (install, remove) = (smoke.apt_install(&[]), smoke.tool("true"));
            smoke.install_package(install, remove).unwrap_err()
        };
        assert!(failed.contains("passed the limit of 300ms"), "{failed}");
        assert!(smoke.undo.is_some(), "{ending}");
    }
    let (failed, undone) = changed("macos", "dmg", "exit 1");
    assert!(failed.contains("ended with"), "{failed}");
    assert!(!undone);

    // Nor is one that could not be started.
    let temp = setup("dmg");
    let tool = temp.0.join("hdiutil");
    fs::set_permissions(tool, Permissions::from_mode(0o644)).unwrap();
    let failed = test(&temp, "macos", "dmg").unwrap_err();
    assert!(failed.contains("could not be started"), "{failed}");
    assert!(!failed.contains("not removed"), "{failed}");
}

/// Runs the test with what `over` has the installer do to the running app.
fn over(over: &str) -> (Result<(), String>, String) {
    let temp = setup("deb");
    fs::write(temp.0.join("over"), over).unwrap();
    let result = test(&temp, "linux", "deb");
    assert!(calls(&temp).ends_with("sudo -n dpkg --purge intellect-v2\n"));
    let said = fs::read_to_string(logs(&temp, "deb").join("over.txt"));
    let said = said.unwrap_or_else(|_| panic!("it never came to `over`: {result:?}"));
    (result, said.replace(&temp.0.display().to_string(), "DIR"))
}

/// Whatever the installer does to the running app is said, and none of it fails.
#[test]
fn what_an_installer_does_over_the_running_app_is_measured() {
    let (result, said) = over("echo busy; exit 3");
    assert_eq!(result, Ok(()));
    let first = "the installer: `over-install` ended with exit status: 3: busy\n\
                 the running app: still runs\n";
    assert!(said.starts_with(first), "{said}");

    // Windows can ask for a restart, because the running app keeps the old files until then.
    let (result, said) = over(&format!("echo '{RESTART}'"));
    assert_eq!(result, Ok(()));
    let first = "the installer: it ended well, but a restart is needed\n";
    assert!(said.starts_with(first), "{said}");

    // It ends the app and takes the program away, so an unpacked copy reads the data.
    let ends = "kill -9 \"$(cat \"$dir/pid\")\"; rm \"$dir/intellect-v2\"; sleep 0.5";
    let (result, said) = over(ends);
    assert_eq!(result, Ok(()));
    let first = "the installer: it ended well\n\
                 the running app: ended with signal: 9 (SIGKILL): the app wrote no result: \
                 No such file or directory (os error 2)\n\
                 the installed app: does not open the data: ";
    assert!(said.starts_with(first), "{said}");
    let last = "\nthe data: an unpacked copy of the app has read it back\n";
    assert!(said.ends_with(last), "{said}");
}

/// A second start beside an app that is ending gets no answer and stays in its window.
#[test]
fn an_app_that_the_windows_installer_ends_has_time_for_its_end() {
    let temp = setup("msi");
    let ends = "(sleep 0.5; kill -9 \"$(cat \"$dir/pid\")\") &";
    fs::write(temp.0.join("over"), ends).unwrap();
    assert_eq!(test(&temp, "windows", "msi"), Ok(()));
    let said = fs::read_to_string(logs(&temp, "msi").join("over.txt")).unwrap();
    let first = "the installer: it ended well\nthe running app: ended with signal: 9 (SIGKILL): ";
    assert!(said.starts_with(first), "{said}");
    assert!(!said.contains("a second start"), "{said}");
}

/// The package has a second program that could read the data after a hang, and it does not count.
/// The limit is for every program of this step, so what is slow before it is left out.
fn hangs_over_the_running_app(mode: &str, over: &str, name: &str) {
    let temp = setup("deb");
    fs::write(temp.0.join("mode"), mode).unwrap();
    fs::write(temp.0.join("over"), over).unwrap();
    let (package, run, tool) = (temp.0.join("x.deb"), temp.0.join("run"), tool(&temp));
    let mut smoke = Smoke::new(&package, "linux", run, limits(LONG, LONG), &tool).unwrap();
    let spare = smoke.unpack().unwrap().join("bin/intellect-v2");
    let app = smoke.install().unwrap();
    fs::create_dir_all(temp.0.join("run/data/logs")).unwrap();
    fs::write(temp.0.join("run/data/setting"), "").unwrap();
    smoke.limits.program = Duration::from_secs(20);
    let failed = smoke.over(&app, Some(&spare)).unwrap_err();
    let said = format!("`{name}` passed the limit of 20s and was ended as process ");
    assert!(failed.starts_with(&said), "{failed}");
    assert!(!runs(&temp, "hangs"));
    assert_eq!(smoke.remove(), Ok(()));
}

#[test]
fn an_installer_that_hangs_over_the_running_app_fails() {
    let hangs = "echo $$ > \"$dir/hangs\"; exec sleep 600";
    hangs_over_the_running_app("", hangs, "over-install");
}

#[test]
fn a_second_start_that_hangs_after_the_installer_fails() {
    hangs_over_the_running_app("waits", "", "over-second-start");
}

#[test]
fn a_running_app_that_hangs_after_the_second_start_fails() {
    hangs_over_the_running_app("after", "", "over");
}

#[test]
fn an_app_that_hangs_when_it_reads_the_data_back_fails() {
    hangs_over_the_running_app("late", "", "over-data");
}

/// Both can hang, so what came before is there already.
#[test]
fn a_failure_is_said_before_the_removal_and_the_removal_is_a_step() {
    tests::PRINTED.take();
    let (_temp, result) = image("silent");
    let failed = "first: the app wrote no result: No such file or directory (os error 2)";
    let result = result.unwrap_err();
    assert!(result.contains(&format!("failed: {failed}\n")), "{result}");
    let lines = tests::PRINTED.take();
    let expected = [
        "xtask: smoke: first".to_owned(),
        format!("xtask: smoke: failed: {failed}"),
        "xtask: smoke: remove".to_owned(),
        "xtask: smoke: remove: ok".to_owned(),
    ];
    assert!(lines.ends_with(&expected), "{lines:?}");
}

#[test]
fn data_that_an_installer_has_lost_fails() {
    let (result, _) = over("rm \"$dir/run/data/setting\"");
    let failed = result.unwrap_err();
    let said = "failed: over: the data is lost: the check \"the banner\" did not hold: gone";
    assert!(failed.contains(said), "{failed}");
}

/// The app starts no web view here, but `launchctl` says that the system runs one for it, with the
/// id 999999, and for that one another service.
#[cfg(target_os = "macos")]
#[test]
fn t_sec_002_a_web_view_that_macos_runs_for_the_app_is_seen_with_its_own_services() {
    const LAUNCHCTL: &str = r#"
case "$2" in
pid/999999) service=999998; name=com.apple.audio.SandboxHelper ;;
*) service=999999; name=com.apple.WebKit.Networking.B71E ;;
esac
printf '%s = {\n\ttype = pid\n\tenvironment = {\n\t\tTOKEN => SECRET\n\t}\n' "$2"
printf '\tservices = {\n\t\t   %s      - \t%s\n\t}\n\tservice stubs = {\n\t}\n}\n' $service $name"#;
    let (ours, all) = ("*) service=999999", "*) service=0");
    // Every second list has a gap: the flow of the watch, or the UDP sockets of this test.
    let (flow, own) = ("<->127.0.0.1:9,", "udp. .*<->[*].[*],");
    // One that nobody has answered yet, and one that is no socket for the system. Only the lists
    // with the gap have it.
    let tcp = "echo x.999998,,; echo 'tcp4 10.0.0.4:7<->192.0.2.1:443,SynSent,'";
    let quic = "echo x.999998,,; echo 'quic4 10.0.0.4:8<->192.0.2.1:443,,'";
    let held = |socket: &str| {
        format!("{socket}->192.0.2.1:443 of process 999998 (com.apple.audio.SandboxHelper)")
    };
    let (held_tcp, held_quic) = (held("tcp 10.0.0.4:7"), held("quic 10.0.0.4:8"));
    // Of this process alone. The `ps` of a test lists whole commands, and one of them can be that
    // which writes this script for another run of the same test.
    let secret = format!("of-the-app-{}", process::id());
    for (launchctl, gap, sockets, said) in [
        (LAUNCHCTL.to_owned(), flow, ":", None),
        (LAUNCHCTL.to_owned(), own, ":", None),
        (LAUNCHCTL.to_owned(), flow, tcp, Some(&held_tcp[..])),
        (LAUNCHCTL.to_owned(), own, quic, Some(&held_quic)),
        (
            LAUNCHCTL.replace(ours, all),
            flow,
            ":",
            Some("no web view is among the processes of `first`"),
        ),
    ] {
        let temp = setup("AppImage");
        fs::write(temp.0.join("mode"), "blind").unwrap();
        temp.script("launchctl", &launchctl.replace("SECRET", &secret));
        // It is there from the first start of the app on.
        let started = format!("[ -e '{}' ] || exit 0", temp.0.join("calls").display());
        let pgrep =
            format!("[ \"$1\" = -P ] && exec /usr/bin/pgrep \"$@\"; {started}; echo 999999");
        temp.script("pgrep", &pgrep);
        let nettop = format!(
            "ours=${{0%nettop}}ours; [ -e \"$0.gap\" ] && rm \"$0.gap\" && exec \"$ours\" \"$@\"
            : > \"$0.gap\"; \"$ours\" \"$@\" | grep -v '{gap}'; {started}; {sockets}"
        );
        temp.script("nettop", &nettop);
        let result = test(&temp, "linux", "AppImage");
        match said {
            None => assert_eq!(result, Ok(())),
            Some(said) => {
                let failed = result.unwrap_err();
                assert!(failed.contains(said), "{failed}");
            }
        }
        // The logs are uploaded, and the environment of a process can hold a secret.
        let log = fs::read_to_string(logs(&temp, "AppImage").join("watch.log")).unwrap();
        assert!(log.contains("\n\tservices = {\n"));
        assert!(!log.contains(&secret));
        // The flow of the watch ends with it.
        let wait = "for n in $(seq 300); do kill -0 $(cat \"$0\") || exit 0; sleep 1; done; exit 1";
        let mut sh = Command::new("sh");
        sh.args(["-c", wait]).arg(temp.0.join("osascript.id"));
        assert!(sh.output().unwrap().status.success());
    }
}

/// A process that begins after the first list of processes and ends before the last. Here it lives
/// from a list of sockets with a gap until the next one is asked for.
#[cfg(target_os = "macos")]
#[test]
fn t_sec_002_a_process_that_lives_only_while_macos_is_asked_again_is_named() {
    let socket = "udp 127.0.0.1:7->127.0.0.1:9 of process 999997";
    for (listed, said) in [
        ("echo 999997 1 short", None),
        (
            "echo 999997 $(cat \"$dir/pid\") short",
            Some(format!(
                "sockets: `instance` holds a network socket: {socket} (short)"
            )),
        ),
        // It ended before any list of processes, so it may have been the app's.
        (
            ":",
            Some(format!(
                "sockets: no list of processes has the owner of {socket},"
            )),
        ),
    ] {
        let temp = setup("AppImage");
        let dir = format!("dir='{}'", temp.0.display());
        let ps = format!("{dir}; [ ! -e \"$dir/lives\" ] || {listed}\n{PS}");
        temp.script("ps", &ps);
        let nettop = format!(
            "{dir}; rm \"$dir/lives\" 2>/dev/null || [ ! -e \"$dir/pid\" ] &&
            exec \"$dir/ours\" \"$@\"
            : > \"$dir/lives\"; \"$dir/ours\" \"$@\" | grep -v '<->127.0.0.1:9,'
            echo short.999997,,; echo 'udp4 127.0.0.1:7<->127.0.0.1:9,,'"
        );
        temp.script("nettop", &nettop);
        let result = test(&temp, "linux", "AppImage");
        match said {
            None => assert_eq!(result, Ok(())),
            Some(said) => {
                let failed = result.unwrap_err();
                assert!(failed.contains(&said), "{failed}");
            }
        }
    }
}

#[test]
fn t_sec_002_without_a_web_view_among_its_processes_the_look_proves_nothing() {
    let (_temp, result) = image("blind");
    let failed = result.unwrap_err();
    let said = "failed: sockets: no web view is among the processes of `first`, so this proves \
                nothing:";
    assert!(failed.contains(said), "{failed}");
    // It names what was seen.
    assert!(failed.contains("app.AppImage --data-dir"), "{failed}");
}

#[test]
fn t_sec_004_a_file_that_cannot_be_read_is_an_error() {
    let temp = Temp::new("unreadable");
    fs::write(temp.0.join(NOTICES), "").unwrap();
    let file = temp.0.join("fees.dat");
    fs::write(&file, "").unwrap();
    fs::set_permissions(&file, Permissions::from_mode(0o000)).unwrap();
    // Nothing is closed to root.
    if File::open(&file).is_err() {
        let failed = contents(&temp.0).unwrap_err();
        assert!(failed.starts_with("could not read "), "{failed}");
        assert!(failed.contains("fees.dat"), "{failed}");
    }
}

#[test]
fn t_sec_002_a_list_that_misses_what_is_there_proves_nothing() {
    // On macOS every socket of this test is there, but of the flows only that of another watch.
    let sockets = if cfg!(target_os = "macos") {
        let said = "misses the flow to 192.0.2.1, so it proves nothing: there is no network route,";
        let shows = "/usr/bin/nettop \"$@\" | grep -v '<->127.0.0.1:9,'
            echo osascript.1,,; echo 'udp4 10.0.0.4:7<->192.0.2.1:9,,'";
        ("nettop", shows, said)
    } else {
        ("ss", "true", "sockets: a list of sockets misses tcp")
    };
    let processes = "sockets: a list of processes misses this test";
    for (tool, shows, said) in [("ps", "echo '1 0 other'", processes), sockets] {
        let temp = setup("AppImage");
        temp.script(tool, shows);
        let failed = test(&temp, "linux", "AppImage").unwrap_err();
        assert!(failed.contains(said), "{failed}");
    }
}

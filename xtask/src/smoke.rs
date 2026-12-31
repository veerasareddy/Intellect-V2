//! `cargo xtask smoke <installer>` installs it as a user would, runs the self-check of the shipped
//! app and removes it again (25 §4; T-REL-015, T-REL-016 and T-SEC-004). It opens the app's window.

#[cfg(test)]
#[cfg(unix)]
mod stand_ins;
mod started;
mod store;
mod watch;

use crate::release::{CHECKSUMS, INSTALLERS, NOTICES, Tool, sha256};
use serde_json::Value;
use started::{ENDING, LOOK, Started, Stop, broken_off, comes_true, gone, kill_tree};
use std::cell::{Cell, RefCell};
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{self, Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;
use watch::{App, Watch};

/// The product, which is also the name of the app on macOS and in the list of Windows.
const PRODUCT: &str = "Intellect V2";
/// Its program, which is also the name of the package on Linux.
const PROGRAM: &str = "intellect-v2";
/// What the step `instance` prints when a second start may come.
const READY: &str = "intellect-v2: ready for a second start";
/// What a second start leaves in the log of the data directory. It ends with the exit code 0.
const ALREADY: &str = "the engine did not start: already running";

#[derive(Clone, Copy)]
struct Limits {
    /// Of one program, and of all that the removal takes. A self-check has shorter ones of its own.
    program: Duration,
    /// Of all programs together, without the removal.
    together: Duration,
}

const LIMITS: Limits = Limits {
    program: Duration::from_secs(3 * 60),
    together: Duration::from_secs(8 * 60),
};
/// For what is no program and still hangs, such as a disk image that does not answer.
const LAST: Duration = Duration::from_secs(14 * 60);
/// How many looks the second process has to be gone: 15 minutes. By then it has passed `LAST`, and
/// it hangs in its own end. The CI job has time for the three of these that Linux needs.
const LOOKS: u32 = 15 * 60 * 10;

/// `Start-Process` passes the arguments on as they are. Any other start quotes them in a way that
/// msiexec does not read. With the code 3010 its work is done, but files that were in use change
/// only at the next start of Windows.
const MSIEXEC: &str = "$ErrorActionPreference = 'Stop'; \
    $run = Start-Process msiexec.exe -ArgumentList $env:SMOKE_ARGUMENTS -Wait -PassThru; \
    if ($run.ExitCode -eq 3010) { 'a restart is needed'; exit 0 }; \
    exit $run.ExitCode";
/// What it prints then.
const RESTART: &str = "a restart is needed";
const PRODUCTS: &str = "$list = 'Microsoft\\Windows\\CurrentVersion\\Uninstall\\*'; \
    Get-ItemProperty \"HKLM:\\SOFTWARE\\$list\", \"HKLM:\\SOFTWARE\\WOW6432Node\\$list\", \
    \"HKCU:\\SOFTWARE\\$list\" -ErrorAction SilentlyContinue | \
    ForEach-Object { $_.DisplayName }; exit 0";

/// Set in the second process.
const SECOND: &str = "INTELLECT_SMOKE_SECOND";
/// Where to read what stays of a run that could not clean up.
const CLEANING: &str = "README.md on a smoke test that was killed";

/// Leaves the work to a second process, which cleans up when this one ends early.
///
/// A terminal sends Ctrl-C to the whole group of processes that it runs, and no safe Rust can catch
/// it. So this process and what started it end at once. The second has a group of its own. It sees
/// the end of this one at its standard input, stops the test and removes what it has made.
///
/// Nothing cleans up after a second process that is killed. `README.md` says what stays then, and
/// how to remove it.
pub fn run(installer: &Path) -> Result<(), String> {
    if env::var_os(SECOND).is_some() {
        return second(installer);
    }
    let program = env::current_exe().map_err(|error| format!("xtask: {error}"))?;
    let mut second = Command::new(program);
    second.arg("smoke").arg(installer).env(SECOND, "");
    first(second, LOOKS)
}

/// Waits for the second process, but not without end. One that has done its work can still hang:
/// Windows ends no process while one of its threads waits for a device. As long as this one waits,
/// so do cargo and the CI step.
fn first(mut second: Command, looks: u32) -> Result<(), String> {
    // It stays open until this process ends, because nothing here takes or closes it.
    second.stdin(Stdio::piped());
    group_of_its_own(&mut second);
    let second = second.spawn();
    let mut second =
        second.map_err(|error| format!("xtask: could not start the smoke test: {error}"))?;
    gone(&mut second, looks);
    let why = match second.try_wait() {
        Ok(Some(ended)) if ended.success() => return Ok(()),
        Ok(Some(ended)) => format!("the smoke test ended with {ended}"),
        Ok(None) => {
            kill_all(second.id());
            let _ = second.kill();
            let why = format!("the smoke test passed the limit of {:?} and", looks * LOOK);
            broken_off(&why, second.id(), gone(&mut second, ENDING))
        }
        Err(error) => format!("the smoke test was lost: {error}"),
    };
    // A killed process cannot say it, and on Windows its exit code looks like any other.
    Err(format!(
        "xtask: {why}. If no line above says more, it has removed nothing: see {CLEANING}"
    ))
}

/// Kills the second process with all that it has started. On macOS and Linux that is its group,
/// without the watch, which ends by itself.
fn kill_all(second: u32) {
    if cfg!(windows) {
        kill_tree(second);
        return;
    }
    let mut kill = Command::new("kill");
    kill.args(["-s", "KILL", "--", &format!("-{second}")]);
    if let Ok(mut kill) = kill.stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        gone(&mut kill, ENDING);
    }
}

fn second(installer: &Path) -> Result<(), String> {
    let installer = path::absolute(installer).map_err(|error| format!("xtask: {error}"))?;
    let temp = env::temp_dir().join(format!("intellect-smoke-{}", process::id()));
    let stop = Stop::default();
    let first_ended = Arc::clone(&stop);
    thread::spawn(move || {
        let _ = io::copy(&mut io::stdin(), &mut io::sink());
        first_ended.store(true, SeqCst);
    });
    let work = move || {
        smoke(&installer, env::consts::OS, temp, LIMITS, stop, &|name| {
            // Only the workflow names this one, by the whole path.
            let named = (name == store::HEADLESS).then(|| env::var_os(name));
            named.flatten().unwrap_or_else(|| name.into()).into()
        })
    };
    // Its programs would go on without it, and on Windows nobody could find them any more.
    within(LAST, work, || kill_all(process::id()))
}

#[cfg(unix)]
fn group_of_its_own(command: &mut Command) {
    std::os::unix::process::CommandExt::process_group(command, 0);
}

/// With `CREATE_NEW_PROCESS_GROUP`, which turns Ctrl-C off for the program and all that it starts.
#[cfg(windows)]
fn group_of_its_own(command: &mut Command) {
    std::os::windows::process::CommandExt::creation_flags(command, 0x200);
}

/// Prints a line. After Ctrl-C there may be no terminal left, and `println!` would break off then.
fn print_line(line: &str) {
    #[cfg(test)]
    tests::PRINTED.with_borrow_mut(|lines| lines.push(line.to_owned()));
    let _ = writeln!(io::stdout(), "{line}");
}

/// Does `work` on a thread of its own and leaves it behind when it does not end. The process then
/// says so and ends with `end`, or else with the error, and that thread with it.
fn within(
    limit: Duration,
    work: impl FnOnce() -> Result<(), String> + Send + 'static,
    end: impl FnOnce(),
) -> Result<(), String> {
    let (tell, ended) = channel();
    thread::spawn(move || tell.send(work()));
    ended.recv_timeout(limit).unwrap_or_else(|error| {
        let why = format!(
            "xtask: the smoke test gave no result within {limit:?} ({error}). It was in the step \
             that the last line above names, and may have removed nothing: see {CLEANING}"
        );
        print_line(&why);
        end();
        Err(why)
    })
}

/// Tests `installer`, which has to be one of `os`. `temp` is made and removed again. `stop` breaks
/// the test off, but not the removal.
fn smoke(
    installer: &Path,
    os: &str,
    temp: PathBuf,
    limits: Limits,
    stop: Stop,
    tool: Tool,
) -> Result<(), String> {
    let name = installer.file_name().unwrap_or_default().to_string_lossy();
    let mut smoke = Smoke::new(installer, os, temp, limits, tool)?;
    smoke.stop = stop;
    let tested = smoke.test().err();
    // Said before the removal, which can hang too.
    if let Some(why) = &tested {
        print_line(&format!("xtask: smoke: failed: {why}"));
    }
    let left = step("remove", || smoke.remove()).err();
    let failures: Vec<String> = tested.into_iter().chain(left).collect();
    if failures.is_empty() {
        print_line(&format!("xtask: the smoke test of {name} passed"));
        return Ok(());
    }
    Err(format!(
        "xtask: the smoke test of {name} failed: {}\nxtask: its logs are in {}",
        failures.join("\nxtask: "),
        smoke.logs.display()
    ))
}

struct Smoke<'a> {
    installer: &'a Path,
    ending: &'a str,
    /// Beside the installer: what each program printed, and the result of each self-check.
    logs: PathBuf,
    /// Holds all else that this run makes, but for a package that the system installs.
    temp: PathBuf,
    limits: Limits,
    /// What is left of the time for all programs together.
    left: Rc<Cell<Duration>>,
    stop: Stop,
    tool: Tool<'a>,
    /// What this run has attached or installed, and what undoes that.
    undo: Option<(&'static str, Command)>,
    /// Every start of the app.
    apps: RefCell<Vec<App>>,
}

impl<'a> Smoke<'a> {
    /// Refuses an installer that is not one of `os`, and makes the two folders of the run.
    fn new(
        installer: &'a Path,
        os: &str,
        temp: PathBuf,
        limits: Limits,
        tool: Tool<'a>,
    ) -> Result<Self, String> {
        let name = installer.file_name().unwrap_or_default().to_string_lossy();
        let known = INSTALLERS.iter().find(|(system, _, ending)| {
            *system == os && installer.extension().is_some_and(|found| found == *ending)
        });
        let (.., ending) = known.ok_or_else(|| format!("xtask: {name} is no installer of {os}"))?;
        // New for each run, so nothing that is there has to go. It is an error if there is one.
        let logs = installer.with_file_name(format!("smoke-{ending}-{}", process::id()));
        for folder in [&logs, &temp] {
            fs::create_dir(folder).map_err(|error| failed("create", folder, &error))?;
        }
        Ok(Self {
            installer,
            ending,
            logs,
            temp,
            limits,
            left: Rc::new(Cell::new(limits.together)),
            stop: Stop::default(),
            tool,
            undo: None,
            apps: RefCell::default(),
        })
    }

    fn test(&mut self) -> Result<(), String> {
        step("checksum", || self.checksum())?;
        let unpacked = step("unpack", || self.unpack())?;
        let files = step("contents", || contents(&unpacked))?;
        let app = step("install", || self.install())?;
        let watch = step("watch", || Watch::start(self))?;
        step("first", || self.self_check(&app, "first", "first"))?;
        step("second", || self.self_check(&app, "second", "second"))?;
        step("instance", || self.instance(&app))?;
        print_line(&step("sockets", || watch.end(&self.apps.borrow()))?);
        step("store", || self.owner(&app))?;
        step("over", || self.over(&app, program(&files)))?;
        step("update", || self.owner_after_an_update(&app))
    }

    fn checksum(&self) -> Result<(), String> {
        let list = self.installer.with_file_name(CHECKSUMS);
        let list = fs::read_to_string(&list).map_err(|error| failed("read", &list, &error))?;
        let name = self.installer.file_name().unwrap_or_default();
        let mut lines = list.lines().filter_map(|line| line.split_once("  "));
        let line = lines.find(|(_, named)| name == *named);
        let (expected, _) = line.ok_or(format!("{CHECKSUMS} does not name the installer"))?;
        let found = self.run("checksum", sha256(&[self.installer.into()], self.tool))?;
        if found.trim() == expected {
            return Ok(());
        }
        Err(format!("the installer is not the one of {CHECKSUMS}"))
    }

    /// Unpacks the installer without installing it, and gives the folder.
    fn unpack(&mut self) -> Result<PathBuf, String> {
        let folder = self.temp.join("unpacked");
        fs::create_dir(&folder).map_err(|error| failed("create", &folder, &error))?;
        match self.ending {
            "dmg" => {
                let mut attach = self.tool("hdiutil");
                attach.args(["attach", "-nobrowse", "-noautoopen", "-readonly"]);
                attach.arg("-mountpoint").arg(&folder).arg(self.installer);
                let mut detach = self.tool("hdiutil");
                detach.args(["detach", "-force"]).arg(&folder);
                let attached = self.change("unpack", attach, ("the disk image", detach))?;
                if attached.is_err() {
                    self.undo = None;
                }
                attached?;
            }
            "msi" => {
                self.run("unpack", self.msiexec("a", "TARGETDIR", &folder))?;
            }
            "deb" => {
                let mut unpack = self.tool("dpkg-deb");
                unpack.arg("-x").arg(self.installer).arg(&folder);
                self.run("unpack", unpack)?;
            }
            _ => {
                self.run("copy", self.copy())?;
                let mut allow = self.tool("chmod");
                allow.arg("+x").arg(self.image());
                self.run("allow", allow)?;
                let mut unpack = Command::new(self.image());
                unpack.arg("--appimage-extract").current_dir(&folder);
                self.run("unpack", unpack)?;
            }
        }
        Ok(folder)
    }

    /// Where an AppImage is kept: it is started as it is.
    fn image(&self) -> PathBuf {
        self.temp.join("app.AppImage")
    }

    /// Puts the app into its place where no installer runs: from the disk image, or the AppImage.
    fn copy(&self) -> Command {
        if self.ending == "dmg" {
            let app = format!("{PRODUCT}.app");
            let mut copy = self.tool("ditto");
            copy.arg(self.temp.join("unpacked").join(&app));
            copy.arg(self.installed_folder().join(&app));
            return copy;
        }
        let mut copy = self.tool("cp");
        copy.arg(self.installer).arg(self.image());
        copy
    }

    /// Where a `.dmg` and a `.msi` are installed.
    fn installed_folder(&self) -> PathBuf {
        self.temp.join("installed")
    }

    /// Installs the app, and gives its program.
    fn install(&mut self) -> Result<PathBuf, String> {
        // A package has one place on a machine, so this run would replace the owner's app and then
        // remove it. The other two run from the temporary folder and touch no installed app.
        if self.installed()? {
            return Err(format!(
                "{PRODUCT} is already installed here. If you did not install it, see {CLEANING}"
            ));
        }
        let folder = self.installed_folder();
        match self.ending {
            "dmg" => {
                self.run("install", self.copy())?;
                let app = folder.join(format!("{PRODUCT}.app"));
                // macOS calls a downloaded app whose seal is broken "damaged" and never opens it.
                let mut verify = self.tool("codesign");
                verify.args(["--verify", "--deep", "--strict"]).arg(&app);
                self.run("seal", verify)?;
                Ok(app.join("Contents/MacOS").join(PROGRAM))
            }
            "msi" => {
                let install = self.msiexec("i", "INSTALLDIR", &folder);
                self.install_package(install, self.msiexec("x", "INSTALLDIR", &folder))?;
                Ok(folder.join(PROGRAM).with_extension("exe"))
            }
            "deb" => {
                let mut remove = self.tool("sudo");
                remove.args(["-n", "dpkg", "--purge", PROGRAM]);
                self.install_package(self.apt_install(&[]), remove)?;
                Ok((self.tool)(&format!("/usr/bin/{PROGRAM}")))
            }
            _ => Ok(self.image()),
        }
    }

    fn apt_install(&self, more: &[&str]) -> Command {
        // `-n` fails where `sudo` would wait for a password.
        let mut install = self.tool("sudo");
        install.args(["-n", "apt-get", "install", "-y"]);
        install.args(more).arg(self.installer);
        install
    }

    fn install_package(&mut self, install: Command, remove: Command) -> Result<(), String> {
        let installed = self.change("install", install, ("the installed app", remove))?;
        let listed = self.installed();
        // One that failed half-way is removed too.
        if installed.is_err() && listed == Ok(false) {
            self.undo = None;
        }
        installed?;
        if listed? {
            return Ok(());
        }
        Err(format!(
            "the system does not list {PRODUCT} after its install, so the look for an installed \
             one proved nothing"
        ))
    }

    /// Runs a program that changes more than the temporary folder, and gives how it ended. One that
    /// passed the limit may have done its work or still do it, so its `undo` stays.
    fn change(
        &mut self,
        name: &str,
        command: Command,
        undo: (&'static str, Command),
    ) -> Result<Result<String, String>, String> {
        let mut started = self.start(name, command)?;
        self.undo = Some(undo);
        started.wait()?;
        Ok(started.end())
    }

    /// Whether the system lists a package of the app.
    fn installed(&self) -> Result<bool, String> {
        let question = match self.ending {
            "msi" => self.powershell(PRODUCTS),
            "deb" => {
                let mut query = self.tool("dpkg-query");
                query.args(["-W", "--showformat=${Package}\\n"]);
                query
            }
            _ => return Ok(false),
        };
        let packages = self.run("installed", question)?;
        // No system is without any package, so an empty list says nothing.
        if packages.trim().is_empty() {
            return Err("the list of installed packages is empty".to_owned());
        }
        Ok(packages
            .lines()
            .any(|name| [PRODUCT, PROGRAM].contains(&name)))
    }

    /// Makes the step `step` of the self-check. Its log and its result are called `name`.
    fn self_check(&self, app: &Path, name: &str, step: &str) -> Result<(), String> {
        let ended = self.start_app(app, name, Some(step))?.end();
        self.verdict(name, step, ended)
    }

    /// Two starts on one data directory: the second leaves it to the first, which raises its
    /// window.
    fn instance(&self, app: &Path) -> Result<(), String> {
        let mut first = self.start_app(app, "instance", Some("instance"))?;
        let ready = first.prints(|text| text.contains(READY))?;
        if ready {
            self.start_app(app, "second-start", None)?.end()?;
            let log = self.temp.join("data").join("logs").join("intellect.log");
            let text = fs::read_to_string(&log).map_err(|error| failed("read", &log, &error))?;
            if !text.contains(ALREADY) {
                return Err("the second start did not say that the app already runs".to_owned());
            }
        }
        self.verdict("instance", "instance", first.end())?;
        if ready {
            return Ok(());
        }
        Err("the app ended before a second start could come".to_owned())
    }

    /// Runs the installer again while the app runs with its window hidden, and says what became of
    /// the program and of the data (25 §5). It is a measurement: it fails only if the data cannot be
    /// read back or a program hangs. `spare` is a program that no installer has touched.
    fn over(&self, app: &Path, spare: Option<&PathBuf>) -> Result<(), String> {
        let mut running = self.start_app(app, "over", Some("instance"))?;
        if !running.prints(|text| text.contains(READY))? {
            return Err("the app ended before the installer could run".to_owned());
        }
        let again = match self.ending {
            // `/i` of the same build does nothing. `/fa` installs every file anew.
            "msi" => self.msiexec("fa", "INSTALLDIR", &self.installed_folder()),
            "deb" => self.apt_install(&["--reinstall"]),
            _ => self.copy(),
        };
        let again = self.end_of(self.start("over-install", again))?;
        self.say("the installer", &how(again))?;
        // The Windows Installer ends the app. One that is still at it would not answer a second
        // start, which then waits in its window for the user.
        let looks = if self.ending == "msi" { ENDING } else { 1 };
        comes_true(looks, || running.ended().is_some());
        let ended = running.ended();
        let now = ended.map_or("still runs".to_owned(), |status| {
            // It also ends by itself, and says so, when no second start comes for a minute.
            let result = self.verdict("over", "instance", Ok(String::new()));
            format!("ended with {status}: {}", result.err().unwrap_or_default())
        });
        self.say("the running app", &now)?;
        if ended.is_none() {
            // It lets the running app show its window again and end by itself.
            let second = self.end_of(self.start_app(app, "over-second-start", None))?;
            self.say("a second start", &how(second))?;
            let running = self.end_of(Ok(running))?;
            self.say("the running app after it", &how(running))?;
        }
        let Err(why) = self.read_back(app, "over-data")? else {
            return self.say("the data", "the installed app has read it back");
        };
        self.say(
            "the installed app",
            &format!("does not open the data: {why}"),
        )?;
        let spare = spare.ok_or("there is no other program to read the data with")?;
        let read = self.read_back(spare, "over-data-spare")?;
        read.map_err(|again| format!("the data is lost: {again}"))?;
        self.say("the data", "an unpacked copy of the app has read it back")
    }

    /// Whether this program reads the data back.
    fn read_back(&self, app: &Path, name: &str) -> Result<Result<(), String>, String> {
        let ended = self.end_of(self.start_app(app, name, Some("second")))?;
        Ok(self.verdict(name, "second", ended))
    }

    /// How a program of the measurement ended, or why it did not start. One that hangs is no
    /// measurement but a failure.
    fn end_of(&self, started: Result<Started, String>) -> Result<Result<String, String>, String> {
        let ended = match started {
            Ok(mut program) => program.wait().map(|_| program.end()),
            Err(why) => Ok(Err(why)),
        };
        self.goes_on()?;
        ended
    }

    /// Prints a line of the measurement and keeps it with the logs. After a stop there is nothing
    /// to say: what ended then did so because of it.
    fn say(&self, what: &str, found: &str) -> Result<(), String> {
        self.note("over", what, found)
    }

    /// The same for the measurement of the step `step`.
    fn note(&self, step: &str, what: &str, found: &str) -> Result<(), String> {
        self.goes_on()?;
        let line = format!("{what}: {found}");
        print_line(&format!("xtask: smoke: {step}: {line}"));
        let file = self.logs.join(format!("{step}.txt"));
        let opened = OpenOptions::new().create(true).append(true).open(&file);
        let written = opened.and_then(|mut file| writeln!(file, "{line}"));
        written.map_err(|error| failed("write", &file, &error))
    }

    /// Starts the app on the data directory of this run, for one step of the self-check or as a
    /// user starts it.
    fn start_app(&self, app: &Path, name: &str, step: Option<&str>) -> Result<Started, String> {
        self.start_app_on(&self.temp.join("data"), app, name, step)
    }

    fn start_app_on(
        &self,
        data: &Path,
        app: &Path,
        name: &str,
        step: Option<&str>,
    ) -> Result<Started, String> {
        let mut command = Command::new(app);
        // Not in the checkout, whose files no user has.
        command.current_dir(&self.temp);
        command.arg("--data-dir").arg(data);
        if let Some(step) = step {
            command.args(["--self-check", step]).arg(self.result(name));
        }
        let started = self.start(name, command)?.ends_with(&self.stop);
        self.apps.borrow_mut().push(App {
            name: name.to_owned(),
            id: started.id(),
            window: step.is_some(),
        });
        Ok(started)
    }

    fn result(&self, name: &str) -> PathBuf {
        self.logs.join(format!("{name}.json"))
    }

    fn verdict(&self, name: &str, step: &str, ended: Result<String, String>) -> Result<(), String> {
        // It names the check that did not hold, which says more than the exit code.
        let result = fs::read_to_string(self.result(name));
        if let Ok(result) = &result {
            held(step, result)?;
        }
        ended?;
        result
            .map(drop)
            .map_err(|error| format!("the app wrote no result: {error}"))
    }

    /// Undoes the install and removes the temporary folder.
    fn remove(&mut self) -> Result<(), String> {
        // Also after the test has used up its time or was stopped.
        self.left.set(self.limits.program);
        self.stop = Stop::default();
        let temp = self.temp.display().to_string();
        if let Some((what, undo)) = self.undo.take() {
            let undone = self.run("remove", undo);
            undone.map_err(|error| format!("{what} and {temp} are not removed: {error}"))?;
        }
        // Windows keeps the files of a program for a moment after its end.
        if comes_true(ENDING, || fs::remove_dir_all(&self.temp).is_ok()) {
            return Ok(());
        }
        Err(format!("{temp} is not removed"))
    }

    fn tool(&self, name: &str) -> Command {
        Command::new((self.tool)(name))
    }

    fn powershell(&self, script: &str) -> Command {
        let mut command = self.tool("powershell.exe");
        command.args(["-NoProfile", "-NonInteractive", "-Command", script]);
        // PowerShell 7 leaves its own modules here, which this one cannot load.
        command.env_remove("PSModulePath");
        command
    }

    /// Runs the Windows Installer without its window.
    fn msiexec(&self, action: &str, property: &str, folder: &Path) -> Command {
        let (installer, folder) = (self.installer.display(), folder.display());
        let log = self.logs.join(format!("msiexec-{action}.log"));
        let log = log.display();
        let mut command = self.powershell(MSIEXEC);
        let arguments = format!(
            "/{action} \"{installer}\" /qn /norestart /l*v \"{log}\" {property}=\"{folder}\""
        );
        command.env("SMOKE_ARGUMENTS", arguments);
        command
    }

    /// Runs the program to its end, and gives what it printed.
    fn run(&self, name: &str, command: Command) -> Result<String, String> {
        self.start(name, command)?.end()
    }

    fn goes_on(&self) -> Result<(), String> {
        if self.stop.load(SeqCst) {
            return Err("the test was stopped".to_owned());
        }
        Ok(())
    }

    fn start(&self, name: &str, command: Command) -> Result<Started, String> {
        self.goes_on()?;
        Started::new(name, command, &self.logs, self.limits.program, &self.left)
    }
}

/// How a program of the measurement ended, in words.
fn how(ended: Result<String, String>) -> String {
    match ended {
        Ok(text) if text.contains(RESTART) => format!("it ended well, but {RESTART}"),
        Ok(_) => "it ended well".to_owned(),
        Err(why) => why,
    }
}

/// The program of the app among the files of an installer.
fn program(files: &[PathBuf]) -> Option<&PathBuf> {
    let names = [PROGRAM.to_owned(), format!("{PROGRAM}.exe")];
    let mut programs = files
        .iter()
        .filter(|file| names.iter().any(|name| file.ends_with(name)));
    programs.next()
}

/// Gives the files of the installer. The notices have to be among them, and no database may be.
fn contents(unpacked: &Path) -> Result<Vec<PathBuf>, String> {
    let files = without_database(unpacked)?;
    if !files.iter().any(|file| file.ends_with(NOTICES)) {
        return Err(format!("it ships no {NOTICES}"));
    }
    Ok(files)
}

/// Names and gives every file that ships in the folder. None may be a database.
pub fn without_database(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    collect(folder, &mut files).map_err(|error| failed("read", folder, &error))?;
    let mut databases = Vec::new();
    for file in &files {
        let name = file.strip_prefix(folder).unwrap_or(file).display();
        print_line(&format!("  {name}"));
        if is_database(file).map_err(|error| failed("read", file, &error))? {
            databases.push(name.to_string());
        }
    }
    if databases.is_empty() {
        return Ok(files);
    }
    Err(format!("it ships a database: {}", databases.join(", ")))
}

/// Every entry that is not a folder. A link is not followed: the disk image has one to
/// `/Applications`.
fn collect(folder: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            collect(&entry.path(), files)?;
        } else {
            files.push(entry.path());
        }
    }
    Ok(())
}

fn is_database(file: &Path) -> io::Result<bool> {
    let name = file.to_string_lossy().to_lowercase();
    let endings = [".db", ".db-wal", ".db-shm", ".sqlite"];
    if endings.iter().any(|ending| name.ends_with(ending)) {
        return Ok(true);
    }
    if file.is_symlink() {
        return Ok(false);
    }
    let mut start = Vec::new();
    File::open(file)?.take(16).read_to_end(&mut start)?;
    Ok(start == b"SQLite format 3\0")
}

/// Whether every check of the step held. A result without a check proves nothing.
fn held(step: &str, result: &str) -> Result<(), String> {
    let unusable = || format!("the result of the app is not one of `{step}`: {result}");
    let parsed: Value = serde_json::from_str(result).map_err(|_| unusable())?;
    let checks = parsed.get("checks").and_then(Value::as_array);
    let checks = checks
        .filter(|checks| !checks.is_empty())
        .ok_or_else(unusable)?;
    if parsed.get("step").is_none_or(|name| name != step) {
        return Err(unusable());
    }
    let holds = |check: &&Value| check.get("held").is_some_and(|held| *held == true);
    let Some(check) = checks.iter().find(|check| !holds(check)) else {
        return Ok(());
    };
    let text = |key| check.get(key).and_then(Value::as_str).unwrap_or("unknown");
    Err(format!(
        "the check \"{}\" did not hold: {}",
        text("name"),
        text("reason")
    ))
}

/// The first line is there before the work, so the output of a test that hangs ends with its step.
fn step<T>(name: &str, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    print_line(&format!("xtask: smoke: {name}"));
    let result = work();
    if result.is_ok() {
        print_line(&format!("xtask: smoke: {name}: ok"));
    }
    result.map_err(|error| format!("{name}: {error}"))
}

fn failed(what: &str, path: &Path, error: &io::Error) -> String {
    format!("could not {what} {}: {error}", path.display())
}

#[cfg(test)]
mod tests {
    use super::started::KILLING;
    use super::*;
    use crate::tests::Temp;

    thread_local! {
        /// What the thread of a test has printed.
        pub(super) static PRINTED: RefCell<Vec<String>> = RefCell::default();
    }

    /// The output of a test that hangs ends with its step.
    #[test]
    fn a_step_is_named_before_its_work_and_only_a_good_one_after_it() {
        let printed = || PRINTED.take();
        printed();
        let good = step("a", || {
            assert_eq!(printed(), ["xtask: smoke: a"]);
            Ok(())
        });
        assert_eq!(
            (good, printed()),
            (Ok(()), vec!["xtask: smoke: a: ok".to_owned()])
        );
        let bad = step("b", || Err::<(), _>("why".to_owned()));
        assert_eq!(
            (bad, printed()),
            (Err("b: why".to_owned()), vec!["xtask: smoke: b".to_owned()])
        );
    }

    /// The texts that belong to the app, which `xtask` may not depend on.
    #[test]
    fn the_names_and_the_lines_of_the_app_are_those_it_has() {
        let config: Value =
            serde_json::from_str(include_str!("../../desktop/tauri.conf.json")).unwrap();
        assert_eq!(config["productName"], PRODUCT);
        let manifest = include_str!("../../desktop/Cargo.toml");
        assert!(manifest.contains(&format!("[[bin]]\nname = \"{PROGRAM}\"\n")));
        // The name of the package is the product in lower case, joined by `-`.
        assert_eq!(PRODUCT.to_lowercase().replace(' ', "-"), PROGRAM);
        let check = include_str!("../../desktop/src/self_check.rs");
        assert!(check.contains(&format!("const READY: &str = \"{READY}\";")));
        let life = include_str!("../../desktop/src/lifecycle.rs");
        assert!(life.contains(ALREADY) && life.contains(".join(\"intellect.log\")"));
        let owner = include_str!("../../crates/runtime/src/owner.rs");
        for line in [store::READ, store::NOT_READ, store::NO_START] {
            assert!(owner.contains(&format!("\"{line}")), "{line}");
        }
    }

    /// The job that builds the installers.
    fn job() -> &'static str {
        let ci = include_str!("../../.github/workflows/ci.yml");
        ci.split_once("\n  installer:\n").unwrap().1
    }

    /// One of its steps, up to the comment of the next.
    fn step_of_job(name: &str) -> &'static str {
        let step = job().split_once(&format!("\n      - name: {name}\n"));
        step.unwrap().1.split_once("\n      # ").unwrap().0
    }

    /// The program that creates the owner is named by its whole path, and it is built in the same
    /// job. The test of the store itself runs in the workflow and nowhere else.
    #[test]
    fn t_sec_001_the_workflow_measures_the_secret_store_of_each_system() {
        let creates = step_of_job("the program that creates an owner");
        let named = format!("echo \"{}=$headless\" >> \"$GITHUB_ENV\"", store::HEADLESS);
        assert!(creates.contains("cargo build -p runtime --bin intellect-headless\n"));
        assert!(creates.contains("headless=\"$PWD/target/debug/intellect-headless\"\n"));
        assert!(creates.contains(&named) && !creates.contains("        if: "));
        let linux = step_of_job("smoke test on a clean Ubuntu");
        let headless = "/usr/local/bin/intellect-headless";
        assert!(linux.contains(&format!("{}={headless} ", store::HEADLESS)));

        let ci = include_str!("../../.github/workflows/ci.yml");
        let (_, step) = ci.split_once("\n      - name: secret store\n").unwrap();
        let step = step.split_once("\n  # ").unwrap().0;
        let test = include_str!("../../crates/runtime/tests/keychain.rs");
        let name = "t_sec_001_the_store_of_this_system_gives_each_state_an_answer_of_its_own";
        assert!(step.contains(&format!(" {name}\n")));
        assert!(test.contains(&format!("fn {name}()")));
        // Also after a test that failed, or a red run would say nothing about the store. Of the parts
        // of the check, the lints build the app, and the store is measured there.
        assert_eq!(step.matches("        if: ").count(), 1);
        assert!(step.contains("        if: ${{ !cancelled() && matrix.part == 'lints' }}\n"));
        assert!(step.contains("INTELLECT_STORE_TEST=$1 "));
        assert!(test.contains("const STATE: &str = \"INTELLECT_STORE_TEST\";"));
        for state in ["store open", "store locked", "store none"] {
            assert!(step.contains(state), "{state}");
        }
    }

    /// The job of CI has to outlast its tests. Linux has two installers, and tests each one twice.
    #[test]
    fn the_limits_fit_into_each_other_and_into_the_job() {
        let minutes = |text: &str| {
            let (_, rest) = text.split_once("timeout-minutes: ").unwrap();
            let number = rest.split_whitespace().next().unwrap();
            Duration::from_secs(60 * number.parse::<u64>().unwrap())
        };
        assert!(LIMITS.program < LIMITS.together);
        assert!(LIMITS.together + LIMITS.program < LAST);
        // The second process ends by itself first, and says why.
        // With the time that the end of all its programs takes on Windows.
        let ending = (KILLING + 2 * ENDING) * LOOK;
        assert!(LAST + ending < LOOKS * LOOK);
        for (tests, step) in [(1, "smoke test"), (4, "smoke test on a clean Ubuntu")] {
            let step = minutes(step_of_job(step));
            assert!(tests * (LOOKS * LOOK + ending) < step && step < minutes(job()));
        }
        // The limits are around the whole test.
        let code = include_str!("smoke.rs");
        assert!(code.contains("\n    within(LAST, work, || kill_all(process::id()))\n"));
        assert!(code.contains("\n    first(second, LOOKS)\n}\n"));
    }

    /// Each system tests its installers, and a failure makes the job red.
    #[test]
    fn t_rel_015_the_job_tests_the_installers_of_the_three_systems() {
        for system in ["linux-x64", "macos-arm64", "windows-x64"] {
            assert!(job().contains(&format!("\n          - {{ system: {system}, image: ")));
        }
        assert!(!job().contains("continue-on-error"));
        assert!(!job().lines().any(|line| line.starts_with("    if:")));
        for (step, system, run) in [
            (
                "smoke test",
                "!=",
                "run: cargo xtask smoke target/installers/*_OWNER-BUILD.*",
            ),
            ("smoke test on a clean Ubuntu", "==", "run: |"),
        ] {
            let lines = step_of_job(step).lines().map(str::trim);
            let lines = lines.filter(|line| !line.starts_with("timeout-minutes: "));
            let expected = [
                &*format!("if: runner.os {system} 'Linux'"),
                "shell: bash",
                run,
            ];
            assert_eq!(lines.take(3).collect::<Vec<_>>(), expected);
        }
        // `cargo tauri` may rewrite a manifest, and the installer is then not that of the commit.
        // A `#` comes next, so the step has no condition.
        let (_, built) = job()
            .split_once("\n      - run: cargo xtask release\n")
            .unwrap();
        assert!(built.contains("\n      - run: git diff --exit-code\n      # "));
    }

    /// A dependency that an installer does not name shows only on a machine without the packages
    /// that build the app. So a look that none of them is there comes before each installer of
    /// Linux, and the first one is a `.deb` that has to fail, because it names one too few.
    ///
    /// The step runs here as it is, but for `sudo`, which starts all that it does to the machine. A
    /// function stands in for it, so nothing is started.
    #[cfg(unix)]
    #[test]
    fn t_rel_015_linux_tests_its_installers_on_a_machine_that_cannot_build_them() {
        const SUDO: &str = r#"sudo() {
  printf '%s\n' "$*" >> calls
  case "$*" in
    $FAILS) return 1 ;;
    *dpkg-query*) echo "$PACKAGES" ;;
    *cut/cut.deb) echo "$CUT"; return "$CODE" ;;
    'tee '*) cat > /dev/null ;;
  esac
}
"#;
        const CUT: &str = "xtask: the smoke test of cut.deb failed: first: `first` ended with \
            exit status: 127: x: libwebkit2gtk-4.1.so.0: cannot open shared object file";
        const PACKAGES: &str = "bash\nxvfb";
        let step = step_of_job("smoke test on a clean Ubuntu");
        let (_, script) = step.split_once("run: |\n").unwrap();
        let system = "\n          . /etc/os-release\n";
        assert!(script.contains(system));
        let script = format!("{SUDO}{}", script.replace(system, "\nVERSION_CODENAME=x\n"));
        let run = |fails: &str, packages: &str, cut: &str, code: &str| {
            let temp = Temp::new("ubuntu");
            let installers = temp.0.join("target/installers");
            fs::create_dir_all(&installers).unwrap();
            for ending in ["deb", "AppImage"] {
                fs::write(installers.join("a").with_extension(ending), "").unwrap();
            }
            let mut bash = Command::new("bash");
            bash.args(["--noprofile", "--norc", "-eo", "pipefail", "-c", &script]);
            bash.env("FAILS", fails).env("PACKAGES", packages);
            bash.env("CUT", cut).env("CODE", code).current_dir(&temp.0);
            let ended = bash.output().unwrap();
            let calls = fs::read_to_string(temp.0.join("calls")).unwrap();
            (ended.status.success(), calls)
        };
        let (passed, calls) = run("", PACKAGES, CUT, "1");
        assert!(passed, "{calls}");
        assert!(calls.starts_with("debootstrap --variant=minbase --force-check-gpg "));
        // As a user of a desktop, with nothing from the environment of this machine.
        let as_user = "chroot /clean runuser -u tester -- env -i USER=tester ";
        let mut smokes = calls.lines().filter(|call| call.contains(" smoke "));
        assert!(smokes.all(|call| call.starts_with(as_user)), "{calls}");
        let of_root = calls.lines().filter_map(|call| {
            let call = call.strip_prefix("chroot /clean ")?;
            let smoke = call.split_once(" xtask ").map(|(_, smoke)| smoke);
            smoke.or(call.starts_with("apt-get ").then_some(call))
        });
        let expected = [
            "apt-get install -y --no-install-recommends sudo procps iproute2 xvfb xauth \
             dbus-daemon at-spi2-core fuse3",
            "apt-get autoremove -y --purge",
            "smoke /home/tester/cut/cut.deb",
            "apt-get autoremove -y --purge",
            "smoke /installers/a.deb",
            "apt-get autoremove -y --purge",
            "apt-get install -y --no-install-recommends libegl1 libgles2 glycin-loaders",
            "smoke /installers/a.AppImage",
            // With a wallet, whose packages would hide what the installers fail to name.
            "apt-get install -y --no-install-recommends gnome-keyring",
            "smoke /installers/a.AppImage",
        ];
        assert_eq!(of_root.collect::<Vec<_>>(), expected);

        for (fails, packages, cut, code) in [
            ("debootstrap *", PACKAGES, CUT, "1"),
            ("*autoremove*", PACKAGES, CUT, "1"),
            ("*dpkg-query*", PACKAGES, CUT, "1"),
            ("*glycin-loaders", PACKAGES, CUT, "1"),
            ("*smoke /installers/a.deb", PACKAGES, CUT, "1"),
            ("*smoke /installers/a.AppImage", PACKAGES, CUT, "1"),
            ("*install*gnome-keyring", PACKAGES, CUT, "1"),
            ("*HEADLESS=*smoke *", PACKAGES, CUT, "1"),
            ("", "", CUT, "1"),
            ("", "xvfb\nlibssl-dev", CUT, "1"),
            ("", "xvfb\nlibwebkit2gtk-4.1-0", CUT, "1"),
            ("", "xvfb\nlibgtk-3-0t64", CUT, "1"),
            ("", "xvfb\nlibayatana-appindicator3-1", CUT, "1"),
            ("", PACKAGES, CUT, "0"),
            ("", PACKAGES, "xtask: no luck", "1"),
        ] {
            let (passed, calls) = run(fails, packages, cut, code);
            let wrong = format!("{fails}, {packages}, {cut}, {code}");
            assert!(!passed, "{wrong}: {calls}");
            // The other installer is tested all the same.
            let image = calls.ends_with("smoke /installers/a.AppImage\n");
            assert_eq!(image, fails.contains("smoke "), "{wrong}: {calls}");
        }
    }

    /// `script` in the shell of this system.
    fn shell(script: &str) -> Command {
        let (shell, run) = if cfg!(windows) {
            ("cmd", "/c")
        } else {
            ("sh", "-c")
        };
        let mut command = Command::new(shell);
        command.args([run, script]);
        command
    }

    /// It has started a program that hangs too, and both hold the output. Whoever reads that, as
    /// the CI step does, waits for the end of both. `cat` would end if its input were closed.
    #[test]
    fn a_second_process_that_hangs_is_ended_with_all_that_holds_the_output() {
        let script = if cfg!(windows) {
            "ping -n 60 127.0.0.1"
        } else {
            "(echo begun; sleep 60; echo over) & cat; echo over"
        };
        let (mut output, held) = io::pipe().unwrap();
        let mut second = shell(script);
        second.stdout(held);
        let failed = first(second, 20).unwrap_err();
        let said = "xtask: the smoke test passed the limit of 2s and was ended as process ";
        assert!(failed.starts_with(said), "{failed}");
        let mut text = String::new();
        output.read_to_string(&mut text).unwrap();
        if cfg!(windows) {
            // In every language `ping` says at its end how many it has sent.
            assert!(!text.contains("= 60"), "{text}");
        } else {
            assert_eq!(text, "begun\n");
        }
    }

    #[test]
    fn only_a_second_process_that_ended_well_passes() {
        assert_eq!(first(shell("exit 0"), LOOKS), Ok(()));
        let mut others = vec![shell("exit 1"), shell("exit 3")];
        if cfg!(unix) {
            others.push(shell("kill -s KILL $$"));
        }
        for other in others {
            let failed = first(other, LOOKS).unwrap_err();
            let said = "xtask: the smoke test ended with ";
            assert!(failed.starts_with(said), "{failed}");
            assert!(failed.ends_with(CLEANING), "{failed}");
        }
        let missing = first(Command::new("no-such-program"), LOOKS).unwrap_err();
        assert!(missing.starts_with("xtask: could not start "), "{missing}");
    }

    #[test]
    fn the_readme_names_what_a_killed_test_leaves() {
        let readme = include_str!("../../README.md");
        for left in [
            "One that was killed",
            "`hdiutil detach <folder>/unpacked`",
            &format!("`sudo dpkg --purge {PROGRAM}`"),
            &format!("\"{PRODUCT}\" in the list of installed apps"),
            "`intellect-smoke-<number>`",
        ] {
            assert!(readme.contains(left), "{left}");
        }
    }

    #[test]
    fn a_test_that_hangs_outside_a_program_ends_with_an_error() {
        let short = Duration::from_millis(50);
        let mut said = Vec::new();
        PRINTED.take();
        let hangs = || {
            thread::sleep(Duration::from_secs(3));
            Ok(())
        };
        // Its programs are ended when it has said why: the end can take this process too.
        let hung = within(short, hangs, || said = PRINTED.take()).unwrap_err();
        let start = "xtask: the smoke test gave no result within 50ms";
        assert!(
            hung.starts_with(start) && hung.ends_with(CLEANING),
            "{hung}"
        );
        assert_eq!(said, [hung]);
        let long = Duration::from_secs(60);
        let never = || panic!("it has ended its programs itself");
        assert_eq!(within(long, || Ok(()), never), Ok(()));
        let why = Err("why".to_owned());
        let failed = why.clone();
        assert_eq!(within(long, || failed, never), why);
        // So does one that breaks off without a result.
        let broken = within(long, || panic!("on purpose"), || ());
        assert!(broken.unwrap_err().contains("gave no result"));
    }

    /// Made-up processes stand in for those of Windows, and the numbers of those that would be ended
    /// are printed. Windows gives the number of an ended process to a new one, so a program of the
    /// user can name one of these as its parent.
    #[cfg(windows)]
    #[test]
    fn only_what_a_program_has_started_is_ended_with_it() {
        const ALL: &str = "@(@(10, 1, 5), @(11, 10, 6), @(12, 11, 6), @(13, 10, 4), @(14, 13, 7), \
            @(15, 1, 8), @(16, 10, $null), @(17, 16, 9), @($PID, 10, 8), @(18, 10, 5)) | \
            ForEach-Object { [pscustomobject]@{ ProcessId = $_[0]; ParentProcessId = $_[1]; \
            CreationDate = $(if ($_[2]) { [datetime]::new(2026, 1, $_[2]) }) } }";
        let script = started::KILL
            .replace("Get-CimInstance -Query $query", ALL)
            .replace(
                "Stop-Process -Id $_.ProcessId -Force",
                "Write-Output $_.ProcessId",
            );
        assert!(script.contains(ALL) && script.contains("Write-Output"));
        for (root, ended) in [
            ("10", &["10", "11", "18", "12"][..]),
            ("16", &["16"]),
            ("9", &[]),
        ] {
            let mut powershell = Command::new("powershell.exe");
            powershell.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
            powershell
                .env_remove("PSModulePath")
                .env("SMOKE_PROCESS", root);
            let found = powershell.output().unwrap();
            let found = String::from_utf8_lossy(&found.stdout).into_owned();
            assert_eq!(
                found.split_whitespace().collect::<Vec<_>>(),
                ended,
                "{root}: {found}"
            );
        }
    }

    /// `cmd.exe` stands in for the Windows Installer and ends with the code that it is told.
    #[cfg(windows)]
    #[test]
    fn the_windows_installer_may_ask_for_a_restart_and_every_other_code_stays() {
        let script = MSIEXEC.replace("msiexec.exe", "cmd.exe");
        for code in [0, 3010, 1, 1603, 1618, 1641, 3011] {
            let mut powershell = Command::new("powershell.exe");
            powershell.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
            powershell.env_remove("PSModulePath");
            powershell.env("SMOKE_ARGUMENTS", format!("/c exit {code}"));
            let ended = powershell.output().unwrap();
            let (restart, said) = (code == 3010, String::from_utf8_lossy(&ended.stdout));
            let expected = if restart { 0 } else { code };
            assert_eq!(ended.status.code(), Some(expected), "{code}: {said}");
            assert_eq!(said.contains(RESTART), restart, "{code}: {said}");
        }
    }

    #[test]
    fn a_result_counts_only_with_checks_of_the_step_that_all_held() {
        let result =
            |step: &str, checks: &str| format!("{{\"step\":\"{step}\",\"checks\":[{checks}]}}");
        let good = "{\"name\":\"a\",\"held\":true}";
        let bad = "{\"name\":\"the banner\",\"held\":false,\"reason\":\"gone\"}";
        assert_eq!(held("first", &result("first", good)), Ok(()));
        let named = held("first", &result("first", &format!("{good},{bad}")));
        let reason = "the check \"the banner\" did not hold: gone";
        assert_eq!(named, Err(reason.to_owned()));
        for other in [
            result("second", good),
            result("first", ""),
            "{\"checks\":[{\"held\":true}]}".to_owned(),
            "{\"step\":\"first\"}".to_owned(),
            "no JSON".to_owned(),
        ] {
            let refused = held("first", &other).unwrap_err();
            assert!(refused.contains("is not one of `first`"), "{refused}");
        }
        let silent = held("first", &result("first", "{\"name\":\"a\"}"));
        assert!(silent.unwrap_err().contains("did not hold"));
    }

    #[test]
    fn the_program_among_the_files_is_not_its_icon() {
        for name in ["intellect-v2", "intellect-v2.exe"] {
            let files = ["share/intellect-v2.png", "intellect-v2.desktop"].map(PathBuf::from);
            assert_eq!(program(&files), None);
            let ours = Path::new("bin").join(name);
            let files = [&files[..], &[ours.clone()][..]].concat();
            assert_eq!(program(&files), Some(&ours));
        }
    }

    #[test]
    fn t_sec_004_a_database_is_found_by_its_first_bytes_and_by_its_name() {
        let temp = Temp::new("contents");
        fs::create_dir_all(temp.0.join("a/b")).unwrap();
        fs::write(temp.0.join("a").join(NOTICES), "").unwrap();
        fs::write(temp.0.join("a/b/program"), "holds SQLite format 3\0 inside").unwrap();
        fs::write(temp.0.join("a/b/short"), "SQLite format 3").unwrap();
        assert_eq!(contents(&temp.0).unwrap().len(), 3);

        let file = temp.0.join("a/b/calendar.dat");
        fs::write(&file, "SQLite format 3\0and more").unwrap();
        let refused = contents(&temp.0).unwrap_err();
        assert!(refused.starts_with("it ships a database: "), "{refused}");
        assert!(refused.ends_with("calendar.dat"), "{refused}");
        fs::remove_file(&file).unwrap();
        for name in ["x.db", "x.DB-WAL", "x.db-shm", "x.sqlite"] {
            let file = temp.0.join("a").join(name);
            fs::write(&file, "").unwrap();
            assert!(contents(&temp.0).unwrap_err().ends_with(name), "{name}");
            fs::remove_file(&file).unwrap();
        }

        fs::remove_file(temp.0.join("a").join(NOTICES)).unwrap();
        assert!(contents(&temp.0).unwrap_err().contains(NOTICES));
        assert!(contents(&temp.0.join("missing")).is_err());
    }
}

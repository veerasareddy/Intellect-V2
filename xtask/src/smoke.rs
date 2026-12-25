//! `cargo xtask smoke <installer>` installs it as a user would, runs the self-check of the shipped
//! app and removes it again (25 §4; T-REL-015, T-REL-016 and T-SEC-004). It opens the app's window.

#[cfg(test)]
#[cfg(unix)]
mod stand_ins;
mod started;
mod watch;

use crate::release::{CHECKSUMS, INSTALLERS, NOTICES, Tool, sha256};
use serde_json::Value;
use started::{ENDING, Started, Stop, comes_true};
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
/// For what is no program and still hangs, such as a disk image that does not answer. The CI job
/// has time for the three of these that Linux needs.
const LAST: Duration = Duration::from_secs(15 * 60);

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

/// Leaves the work to a second process, which cleans up when this one ends early.
///
/// A terminal sends Ctrl-C to the whole group of processes that it runs, and no safe Rust can catch
/// it. So this process and what started it end at once. The second has a group of its own. It sees
/// the end of this one at its standard input, stops the test and removes what it has made.
pub fn run(installer: &Path) -> Result<(), String> {
    if env::var_os(SECOND).is_some() {
        return second(installer);
    }
    let could_not = |error: io::Error| format!("xtask: could not start the smoke test: {error}");
    let mut second = Command::new(env::current_exe().map_err(could_not)?);
    second.arg("smoke").arg(installer).env(SECOND, "");
    second.stdin(Stdio::piped());
    group_of_its_own(&mut second);
    let mut second = second.spawn().map_err(could_not)?;
    // `wait` would close it, and the second would take that for the end of this process.
    let _open = second.stdin.take();
    let ended = second.wait().map_err(could_not)?;
    match ended.code() {
        Some(0) => Ok(()),
        // It has said why.
        Some(code) => process::exit(code),
        None => Err(format!(
            "xtask: the smoke test ended with {ended}. What it installed may still be there"
        )),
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
    within(LAST, move || {
        smoke(&installer, env::consts::OS, temp, LIMITS, stop, &|name| {
            name.into()
        })
    })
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
    let _ = writeln!(io::stdout(), "{line}");
}

/// Does `work` on a thread of its own and leaves it behind when it does not end. The process then
/// ends with the error, and that thread with it.
fn within(
    limit: Duration,
    work: impl FnOnce() -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    let (tell, ended) = channel();
    thread::spawn(move || tell.send(work()));
    ended.recv_timeout(limit).unwrap_or_else(|error| {
        Err(format!(
            "xtask: the smoke test gave no result within {limit:?} ({error}). What it installed \
             may still be there"
        ))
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
    let left = smoke.remove().err();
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
        step("checksum", self.checksum())?;
        let unpacked = step("unpack", self.unpack())?;
        let files = step("contents", contents(&unpacked))?;
        let app = step("install", self.install())?;
        let watch = step("watch", Watch::start(self))?;
        step("first", self.self_check(&app, "first", "first"))?;
        step("second", self.self_check(&app, "second", "second"))?;
        step("instance", self.instance(&app))?;
        print_line(&step("sockets", watch.end(&self.apps.borrow()))?);
        step("over", self.over(&app, program(&files)))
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
            return Err(format!("{PRODUCT} is already installed here"));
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
    /// read back. `spare` is a program that no installer has touched.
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
        let result = |ended: Result<String, String>| match ended {
            Ok(text) if text.contains(RESTART) => format!("it ended well, but {RESTART}"),
            Ok(_) => "it ended well".to_owned(),
            Err(why) => why,
        };
        self.say("the installer", &result(self.run("over-install", again)))?;
        let ended = running.ended();
        let now = ended.map_or("still runs".to_owned(), |status| {
            // It also ends by itself, and says so, when no second start comes for a minute.
            let result = self.verdict("over", "instance", Ok(String::new()));
            format!("ended with {status}: {}", result.err().unwrap_or_default())
        });
        self.say("the running app", &now)?;
        if ended.is_none() {
            // It lets the running app show its window again and end by itself.
            let second = self.start_app(app, "over-second-start", None);
            self.say("a second start", &result(second.and_then(Started::end)))?;
            self.say("the running app after it", &result(running.end()))?;
        }
        let Err(why) = self.self_check(app, "over-data", "second") else {
            return self.say("the data", "the installed app has read it back");
        };
        self.say(
            "the installed app",
            &format!("does not open the data: {why}"),
        )?;
        let spare = spare.ok_or("there is no other program to read the data with")?;
        let read = self.self_check(spare, "over-data-spare", "second");
        self.goes_on()?;
        read.map_err(|again| format!("the data is lost: {again}"))?;
        self.say("the data", "an unpacked copy of the app has read it back")
    }

    /// Prints a line of the measurement and keeps it with the logs. After a stop there is nothing
    /// to say: what ended then did so because of it.
    fn say(&self, what: &str, found: &str) -> Result<(), String> {
        self.goes_on()?;
        let line = format!("{what}: {found}");
        print_line(&format!("xtask: smoke: over: {line}"));
        let file = self.logs.join("over.txt");
        let opened = OpenOptions::new().create(true).append(true).open(&file);
        let written = opened.and_then(|mut file| writeln!(file, "{line}"));
        written.map_err(|error| failed("write", &file, &error))
    }

    /// Starts the app on the data directory of this run, for one step of the self-check or as a
    /// user starts it.
    fn start_app(&self, app: &Path, name: &str, step: Option<&str>) -> Result<Started, String> {
        let mut command = Command::new(app);
        // Not in the checkout, whose files no user has.
        command.current_dir(&self.temp);
        command.arg("--data-dir").arg(self.temp.join("data"));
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

fn step<T>(name: &str, result: Result<T, String>) -> Result<T, String> {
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
    use super::*;
    use crate::tests::Temp;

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
    }

    /// The job of CI has to outlast its tests. Linux has two installers, and one of them runs twice.
    #[test]
    fn the_limits_fit_into_each_other_and_into_the_job() {
        let ci = include_str!("../../.github/workflows/ci.yml");
        let minutes = |before: &str| {
            let (_, rest) = ci.split_once(before).unwrap();
            let (_, rest) = rest.split_once("timeout-minutes: ").unwrap();
            let number = rest.split_whitespace().next().unwrap();
            Duration::from_secs(60 * number.parse::<u64>().unwrap())
        };
        assert!(LIMITS.program < LIMITS.together);
        assert!(LIMITS.together + LIMITS.program < LAST);
        for (tests, step) in [(1, "smoke test\n"), (3, "smoke test on a clean Ubuntu\n")] {
            let step = minutes(&format!("\n      - name: {step}"));
            assert!(tests * LAST < step && step < minutes("\n  installer:\n"));
        }
        // The limit is around the whole test, and the job fails with it.
        assert!(include_str!("smoke.rs").contains("\n    within(LAST, move || {\n"));
        let one = "\n        run: cargo xtask smoke target/installers/*_OWNER-BUILD.*\n";
        assert!(ci.contains(one));
    }

    /// A dependency that an installer does not name shows only on a machine without the packages
    /// that build the app. So a look that none of them is there comes before each installer of
    /// Linux, and the first one is a `.deb` that has to fail, because it names one too few.
    #[test]
    fn t_rel_015_linux_tests_its_installers_on_a_machine_that_cannot_build_them() {
        let ci = include_str!("../../.github/workflows/ci.yml");
        let step = ci.split_once("\n      - name: smoke test on a clean Ubuntu\n");
        let step = step.unwrap().1.split_once("\n      # ").unwrap().0;
        let commands = step.lines().map(str::trim).filter(|line| {
            let starts = |with| line.starts_with(with);
            *line == "clean" || starts("smoke ") || starts("grep -q ") || starts("exit ")
        });
        let expected = [
            "clean",
            "smoke /home/tester/cut/cut.deb 2>&1 | tee cut.log || true",
            "grep -q 'failed: first: .* libwebkit2gtk-4.1.so.0: cannot open' cut.log",
            "clean",
            "smoke \"/installers/$deb\" || status=1",
            "clean",
            "smoke \"/installers/$image\" || status=1",
            "exit \"$status\"",
        ];
        assert_eq!(commands.collect::<Vec<_>>(), expected);
    }

    #[test]
    fn a_test_that_hangs_outside_a_program_ends_with_an_error() {
        let short = Duration::from_millis(50);
        let hung = within(short, || {
            thread::sleep(Duration::from_secs(3));
            Ok(())
        });
        let said = "xtask: the smoke test gave no result within 50ms";
        assert!(hung.unwrap_err().starts_with(said));
        let long = Duration::from_secs(60);
        assert_eq!(within(long, || Ok(())), Ok(()));
        assert_eq!(
            within(long, || Err("why".to_owned())),
            Err("why".to_owned())
        );
        // So does one that breaks off without a result.
        let broken = within(long, || panic!("on purpose"));
        assert!(broken.unwrap_err().contains("gave no result"));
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

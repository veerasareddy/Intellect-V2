//! `cargo xtask smoke <installer>` installs it as a user would, runs the self-check of the shipped
//! app and removes it again (25 §4; T-REL-015, T-REL-016 and T-SEC-004). It opens the app's window.

use crate::release::{CHECKSUMS, INSTALLERS, NOTICES, Tool, sha256};
use serde_json::Value;
use std::collections::BTreeSet;
use std::env;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, UdpSocket};
use std::path::{self, Path, PathBuf};
use std::process::{self, Child, Command, ExitStatus};
use std::thread;
use std::time::Duration;

/// The product, which is also the name of the app on macOS and in the list of Windows.
const PRODUCT: &str = "Intellect V2";
/// Its program, which is also the name of the package on Linux.
const PROGRAM: &str = "intellect-v2";
/// What the step `instance` prints when a second start may come.
const READY: &str = "intellect-v2: ready for a second start";
/// What a second start leaves in the log of the data directory. It ends with the exit code 0.
const ALREADY: &str = "the engine did not start: already running";

/// What names a process of a web view on macOS, Linux and Windows.
const WEB_VIEWS: [&str; 3] = ["com.apple.WebKit", "WebKitNetworkProcess", "msedgewebview2"];

/// The limit of every program. A self-check has shorter ones of its own.
const LIMIT: Duration = Duration::from_secs(300);
/// The pause between two looks.
const LOOK: Duration = Duration::from_millis(100);

/// `Start-Process` passes the arguments on as they are. Any other start quotes them in a way that
/// msiexec does not read.
const MSIEXEC: &str = "$ErrorActionPreference = 'Stop'; \
    $run = Start-Process msiexec.exe -ArgumentList $env:SMOKE_ARGUMENTS -Wait -PassThru; \
    exit $run.ExitCode";
const PRODUCTS: &str = "$list = 'Microsoft\\Windows\\CurrentVersion\\Uninstall\\*'; \
    Get-ItemProperty \"HKLM:\\SOFTWARE\\$list\", \"HKLM:\\SOFTWARE\\WOW6432Node\\$list\", \
    \"HKCU:\\SOFTWARE\\$list\" -ErrorAction SilentlyContinue | \
    ForEach-Object { $_.DisplayName }; exit 0";
const PROCESSES: &str = "$ErrorActionPreference = 'Stop'; Get-CimInstance Win32_Process | \
    ForEach-Object { \"$($_.ProcessId) $($_.ParentProcessId) $($_.Name)\" }; exit 0";
const SOCKETS: &str = "$ErrorActionPreference = 'Stop'; Get-NetTCPConnection -State Listen | \
    ForEach-Object { \"tcp $($_.OwningProcess) $($_.LocalAddress) $($_.LocalPort)\" }; \
    Get-NetUDPEndpoint | \
    ForEach-Object { \"udp $($_.OwningProcess) $($_.LocalAddress) $($_.LocalPort)\" }; exit 0";

pub fn run(installer: &Path) -> Result<(), String> {
    let installer = path::absolute(installer).map_err(|error| format!("xtask: {error}"))?;
    let temp = env::temp_dir().join(format!("intellect-smoke-{}", process::id()));
    smoke(&installer, env::consts::OS, temp, LIMIT, &|name| {
        name.into()
    })
}

/// Tests `installer`, which has to be one of `os`. `temp` is made and removed again.
fn smoke(
    installer: &Path,
    os: &str,
    temp: PathBuf,
    limit: Duration,
    tool: Tool,
) -> Result<(), String> {
    let name = installer.file_name().unwrap_or_default().to_string_lossy();
    let known = INSTALLERS.iter().find(|(system, _, ending)| {
        *system == os && installer.extension().is_some_and(|found| found == *ending)
    });
    let (.., ending) = known.ok_or_else(|| format!("xtask: {name} is no installer of {os}"))?;
    let logs = installer.with_file_name(format!("smoke-{ending}"));
    if logs.exists() {
        fs::remove_dir_all(&logs).map_err(|error| failed("remove", &logs, &error))?;
    }
    for folder in [&logs, &temp] {
        fs::create_dir(folder).map_err(|error| failed("create", folder, &error))?;
    }
    let mut smoke = Smoke {
        installer,
        ending,
        logs,
        temp,
        limit,
        tool,
        undo: None,
    };
    let tested = smoke.test().err();
    let left = smoke.remove().err();
    let failures: Vec<String> = tested.into_iter().chain(left).collect();
    if failures.is_empty() {
        println!("xtask: the smoke test of {name} passed");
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
    limit: Duration,
    tool: Tool<'a>,
    /// What this run has attached or installed, and what undoes that.
    undo: Option<(&'static str, Command)>,
}

impl Smoke<'_> {
    fn test(&mut self) -> Result<(), String> {
        step("checksum", self.checksum())?;
        let unpacked = step("unpack", self.unpack())?;
        step("contents", contents(&unpacked))?;
        let app = step("install", self.install())?;
        step("first", self.self_check(&app, "first"))?;
        step("second", self.self_check(&app, "second"))?;
        step("instance", self.instance(&app))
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
                let mut copy = self.tool("cp");
                copy.arg(self.installer).arg(self.image());
                self.run("copy", copy)?;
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

    /// Installs the app, and gives its program.
    fn install(&mut self) -> Result<PathBuf, String> {
        // A package has one place on a machine, so this run would replace the owner's app and then
        // remove it. The other two run from the temporary folder and touch no installed app.
        if self.installed()? {
            return Err(format!("{PRODUCT} is already installed here"));
        }
        let folder = self.temp.join("installed");
        match self.ending {
            "dmg" => {
                let app = format!("{PRODUCT}.app");
                let mut copy = self.tool("ditto");
                copy.arg(self.temp.join("unpacked").join(&app));
                copy.arg(folder.join(&app));
                self.run("install", copy)?;
                // macOS calls a downloaded app whose seal is broken "damaged" and never opens it.
                let mut verify = self.tool("codesign");
                verify.args(["--verify", "--deep", "--strict"]);
                verify.arg(folder.join(&app));
                self.run("seal", verify)?;
                Ok(folder.join(app).join("Contents/MacOS").join(PROGRAM))
            }
            "msi" => {
                let install = self.msiexec("i", "INSTALLDIR", &folder);
                self.install_package(install, self.msiexec("x", "INSTALLDIR", &folder))?;
                Ok(folder.join(PROGRAM).with_extension("exe"))
            }
            "deb" => {
                // `-n` fails where `sudo` would wait for a password.
                let mut install = self.tool("sudo");
                install.args(["-n", "apt-get", "install", "-y"]);
                install.arg(self.installer);
                let mut remove = self.tool("sudo");
                remove.args(["-n", "dpkg", "--purge", PROGRAM]);
                self.install_package(install, remove)?;
                Ok((self.tool)(&format!("/usr/bin/{PROGRAM}")))
            }
            _ => Ok(self.image()),
        }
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

    fn self_check(&self, app: &Path, name: &str) -> Result<(), String> {
        let ended = self.start(name, self.app(app, Some(name)))?.end();
        self.verdict(name, ended)
    }

    /// Two starts on one data directory: the second leaves it to the first, which raises its
    /// window. Meanwhile the first is looked at from outside.
    fn instance(&self, app: &Path) -> Result<(), String> {
        let before = self.processes()?;
        let mut first = self.start("instance", self.app(app, Some("instance")))?;
        let ready = first.says(READY)?;
        if ready {
            self.holds_no_socket(first.child.id(), &before)?;
            self.run("second-start", self.app(app, None))?;
            let log = self.temp.join("data").join("logs").join("intellect.log");
            let text = fs::read_to_string(&log).map_err(|error| failed("read", &log, &error))?;
            if !text.contains(ALREADY) {
                return Err("the second start did not say that the app already runs".to_owned());
            }
        }
        self.verdict("instance", first.end())?;
        if ready {
            return Ok(());
        }
        Err("the app ended before a second start could come".to_owned())
    }

    /// The app on the data directory of this run, for one step of the self-check or as a user
    /// starts it.
    fn app(&self, app: &Path, step: Option<&str>) -> Command {
        let mut command = Command::new(app);
        // Not in the checkout, whose files no user has.
        command.current_dir(&self.temp);
        command.arg("--data-dir").arg(self.temp.join("data"));
        if let Some(step) = step {
            command.args(["--self-check", step]).arg(self.result(step));
        }
        command
    }

    fn result(&self, step: &str) -> PathBuf {
        self.logs.join(format!("{step}.json"))
    }

    fn verdict(&self, step: &str, ended: Result<String, String>) -> Result<(), String> {
        // It names the check that did not hold, which says more than the exit code.
        let result = fs::read_to_string(self.result(step));
        if let Ok(result) = &result {
            held(step, result)?;
        }
        ended?;
        result
            .map(drop)
            .map_err(|error| format!("the app wrote no result: {error}"))
    }

    /// Neither the app nor a process it started may wait for the network (REQ-SEC-002).
    fn holds_no_socket(&self, app: u32, before: &[Process]) -> Result<(), String> {
        // They stay open until the list is there.
        let (own, _open) = own_sockets()
            .map_err(|error| format!("this test could not open a socket of its own: {error}"))?;
        let now = self.processes()?;
        let family = family(app, &now, before);
        println!("{}", with_web_view(&family, &now)?);
        judge(&self.sockets()?, &own, &family)
    }

    fn processes(&self) -> Result<Vec<Process>, String> {
        let question = if cfg!(windows) {
            self.powershell(PROCESSES)
        } else {
            let mut ps = self.tool("ps");
            ps.args(["-axww", "-o", "pid=,ppid=,command="]);
            ps
        };
        let found = processes(&self.run("processes", question)?);
        if found.iter().any(|process| process.pid == process::id()) {
            return Ok(found);
        }
        Err("the list of processes misses this one, so it proves nothing".to_owned())
    }

    /// Every TCP socket that listens, and every UDP socket.
    fn sockets(&self) -> Result<Vec<Socket>, String> {
        if cfg!(windows) {
            return Ok(from_powershell(
                &self.run("sockets", self.powershell(SOCKETS))?,
            ));
        }
        if cfg!(target_os = "macos") {
            let mut lsof = self.tool("lsof");
            lsof.args(["-nP", "-iTCP", "-iUDP", "-sTCP:LISTEN", "-FpPn"]);
            return Ok(from_lsof(&self.run("sockets", lsof)?));
        }
        let mut ss = self.tool("ss");
        ss.args(["-H", "-t", "-u", "-a", "-n", "-p"]);
        Ok(from_ss(&self.run("sockets", ss)?))
    }

    /// Undoes the install and removes the temporary folder.
    fn remove(&mut self) -> Result<(), String> {
        let temp = self.temp.display().to_string();
        if let Some((what, undo)) = self.undo.take() {
            let undone = self.run("remove", undo);
            undone.map_err(|error| format!("{what} and {temp} are not removed: {error}"))?;
        }
        // Windows keeps the files of a program for a moment after its end.
        for _ in 0..50 {
            if fs::remove_dir_all(&self.temp).is_ok() {
                return Ok(());
            }
            thread::sleep(LOOK);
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

    fn start(&self, name: &str, mut command: Command) -> Result<Started, String> {
        let log = self.logs.join(format!("{name}.log"));
        let file = File::create(&log).map_err(|error| failed("create", &log, &error))?;
        let errors = file
            .try_clone()
            .map_err(|error| failed("open", &log, &error))?;
        let child = command.stdout(file).stderr(errors).spawn();
        let child = child.map_err(|error| {
            let program = command.get_program().display();
            format!("{program} could not be started: {error}")
        })?;
        Ok(Started {
            name: name.to_owned(),
            child,
            log,
            limit: self.limit,
        })
    }
}

/// A program that runs. It does not outlive this value.
struct Started {
    name: String,
    child: Child,
    /// What it prints.
    log: PathBuf,
    limit: Duration,
}

impl Started {
    /// Waits for its end.
    fn wait(&mut self) -> Result<ExitStatus, String> {
        let status = self.until(|started| started.child.try_wait().transpose())?;
        status.map_err(|error| format!("`{}` was lost: {error}", self.name))
    }

    /// Waits for its end, and gives what it printed.
    fn end(mut self) -> Result<String, String> {
        let status = self.wait()?;
        let text = self.printed();
        if status.success() {
            return Ok(text);
        }
        let last = text.lines().last().unwrap_or("it printed nothing");
        Err(format!("`{}` ended with {status}: {last}", self.name))
    }

    /// Waits until it has printed `text`. `false` when it has ended without.
    fn says(&mut self, text: &str) -> Result<bool, String> {
        self.until(|started| {
            let said = started.printed().contains(text);
            let ended = !matches!(started.child.try_wait(), Ok(None));
            (said || ended).then_some(said)
        })
    }

    fn printed(&self) -> String {
        let mut text = Vec::new();
        let _ = File::open(&self.log).and_then(|mut log| log.read_to_end(&mut text));
        String::from_utf8_lossy(&text).into_owned()
    }

    fn until<T>(&mut self, mut look: impl FnMut(&mut Self) -> Option<T>) -> Result<T, String> {
        // The clock is not read here.
        for _ in 0..self.limit.as_millis().div_ceil(LOOK.as_millis()) {
            if let Some(found) = look(self) {
                return Ok(found);
            }
            thread::sleep(LOOK);
        }
        let (name, id, limit) = (&self.name, self.child.id(), self.limit);
        Err(format!(
            "`{name}` passed the limit of {limit:?} and was ended as process {id}"
        ))
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        // Neither does anything once it has ended.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Process {
    pid: u32,
    parent: u32,
    command: String,
}

fn processes(text: &str) -> Vec<Process> {
    let process = |line: &str| {
        let (pid, line) = line.trim_start().split_once(' ')?;
        let (parent, command) = line.trim_start().split_once(' ')?;
        Some(Process {
            pid: pid.parse().ok()?,
            parent: parent.parse().ok()?,
            command: command.to_owned(),
        })
    };
    text.lines().filter_map(process).collect()
}

/// The app and what it has started since `before`. On macOS the system starts the processes of a
/// web view, so there every new one of them counts.
fn family(app: u32, now: &[Process], before: &[Process]) -> BTreeSet<u32> {
    let is_new = |process: &&Process| before.iter().all(|old| old.pid != process.pid);
    let mut family = BTreeSet::from([app]);
    loop {
        let known = family.len();
        for process in now.iter().filter(is_new) {
            let web_view = process.command.contains("com.apple.WebKit");
            if web_view || family.contains(&process.parent) {
                family.insert(process.pid);
            }
        }
        if family.len() == known {
            return family;
        }
    }
}

/// Names the processes of the app. The web view is the part of it that can use the network, so
/// without one among them the look at their sockets has missed what matters.
fn with_web_view(family: &BTreeSet<u32>, now: &[Process]) -> Result<String, String> {
    let seen = now.iter().filter(|process| family.contains(&process.pid));
    let seen: Vec<String> = seen
        .map(|process| format!("  {} {}", process.pid, process.command))
        .collect();
    let seen = seen.join("\n");
    if WEB_VIEWS.iter().any(|name| seen.contains(name)) {
        return Ok(seen);
    }
    Err(format!(
        "no web view is among the processes of the app, so this proves nothing:\n{seen}"
    ))
}

/// A TCP socket that listens, or a UDP socket.
#[derive(Debug, PartialEq)]
struct Socket {
    protocol: String,
    pid: u32,
    address: String,
}

impl Socket {
    fn new(protocol: &str, pid: &str, address: &str) -> Option<Self> {
        Some(Self {
            protocol: protocol.to_lowercase(),
            pid: pid.parse().ok()?,
            address: address.to_owned(),
        })
    }

    /// One that this program has opened.
    fn own(protocol: &str, address: SocketAddr) -> Self {
        Self {
            protocol: protocol.to_owned(),
            pid: process::id(),
            address: address.to_string(),
        }
    }
}

type Open = Vec<(TcpListener, UdpSocket)>;

/// Opens one socket of each kind, and says how a list of all sockets has to name it.
fn own_sockets() -> io::Result<(Vec<Socket>, Open)> {
    let (mut own, mut open) = (Vec::new(), Vec::new());
    let loopback = [
        IpAddr::from(Ipv4Addr::LOCALHOST),
        Ipv6Addr::LOCALHOST.into(),
    ];
    for ip in loopback {
        let (tcp, udp) = (TcpListener::bind((ip, 0))?, UdpSocket::bind((ip, 0))?);
        own.push(Socket::own("tcp", tcp.local_addr()?));
        own.push(Socket::own("udp", udp.local_addr()?));
        open.push((tcp, udp));
    }
    Ok((own, open))
}

impl fmt::Display for Socket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} of process {}",
            self.protocol, self.address, self.pid
        )
    }
}

/// Each line is one field: the process, then for each of its sockets the protocol and the address.
fn from_lsof(text: &str) -> Vec<Socket> {
    let (mut pid, mut protocol) = ("", "");
    let mut found = Vec::new();
    for line in text.lines() {
        match line.split_at_checked(1) {
            Some(("p", id)) => pid = id,
            Some(("P", name)) => protocol = name,
            Some(("n", address)) => found.extend(Socket::new(protocol, pid, address)),
            _ => {}
        }
    }
    found
}

/// `tcp LISTEN 0 4096 127.0.0.1:80 0.0.0.0:* users:(("name",pid=1,fd=3),("other",pid=2,fd=3))`
fn from_ss(text: &str) -> Vec<Socket> {
    let mut found = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [protocol, state, _, _, address, _, users @ ..] = &words[..] else {
            continue;
        };
        if *protocol == "udp" || *state == "LISTEN" {
            for user in users.join(" ").split("pid=").skip(1) {
                let (pid, _) = user.split_once(',').unwrap_or((user, ""));
                found.extend(Socket::new(protocol, pid, address));
            }
        }
    }
    found
}

/// `tcp 1 ::1 80`
fn from_powershell(text: &str) -> Vec<Socket> {
    let mut found = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if let [protocol, pid, ip, port] = &words[..] {
            let address = if ip.contains(':') {
                format!("[{ip}]:{port}")
            } else {
                format!("{ip}:{port}")
            };
            found.extend(Socket::new(protocol, pid, &address));
        }
    }
    found
}

/// The list proves something only if it has the sockets that this program has opened.
fn judge(found: &[Socket], own: &[Socket], family: &BTreeSet<u32>) -> Result<(), String> {
    if let Some(missed) = own.iter().find(|socket| !found.contains(socket)) {
        return Err(format!(
            "the list of sockets misses {missed}, so it proves nothing"
        ));
    }
    let held = found.iter().filter(|socket| family.contains(&socket.pid));
    let held: Vec<String> = held.map(ToString::to_string).collect();
    if held.is_empty() {
        println!("xtask: smoke: no socket is held by the processes {family:?}");
        return Ok(());
    }
    Err(format!(
        "the app holds a network socket: {}",
        held.join(", ")
    ))
}

/// The notices have to be in the installer, and no database may be.
fn contents(unpacked: &Path) -> Result<(), String> {
    let files = without_database(unpacked)?;
    if !files.iter().any(|file| file.ends_with(NOTICES)) {
        return Err(format!("it ships no {NOTICES}"));
    }
    Ok(())
}

/// Names and gives every file that ships in the folder. None may be a database.
pub fn without_database(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    collect(folder, &mut files).map_err(|error| failed("read", folder, &error))?;
    let mut databases = Vec::new();
    for file in &files {
        let name = file.strip_prefix(folder).unwrap_or(file).display();
        println!("  {name}");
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
        println!("xtask: smoke: {name}: ok");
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

    fn socket(protocol: &str, pid: u32, address: &str) -> Socket {
        Socket::new(protocol, &pid.to_string(), address).unwrap()
    }

    #[test]
    fn the_answer_of_each_tool_is_read() {
        let lsof = "p770\nf12\nPTCP\nn*:56931\nf14\nPUDP\nn*:*\np781\nf6\nPUDP\nn[::1]:3283\n";
        assert_eq!(
            from_lsof(lsof),
            [
                socket("tcp", 770, "*:56931"),
                socket("udp", 770, "*:*"),
                socket("udp", 781, "[::1]:3283"),
            ]
        );
        let ss = "\
udp   UNCONN 0      0          127.0.0.53%lo:53         0.0.0.0:*    users:((\"a b\",pid=5,fd=13))
udp   ESTAB  0      0              10.0.0.4:68        10.0.0.1:67   users:((\"net\",pid=6,fd=20))
udp   UNCONN 0      0               0.0.0.0:123        0.0.0.0:*
tcp   LISTEN 0      4096              [::1]:631           [::]:*    users:((\"c\",pid=7,fd=3),(\"d\",pid=8,fd=3))
tcp   ESTAB  0      0              10.0.0.4:22        10.0.0.1:50000 users:((\"e\",pid=9,fd=4))
";
        assert_eq!(
            from_ss(ss),
            [
                socket("udp", 5, "127.0.0.53%lo:53"),
                socket("udp", 6, "10.0.0.4:68"),
                socket("tcp", 7, "[::1]:631"),
                socket("tcp", 8, "[::1]:631"),
            ]
        );
        assert_eq!(
            from_powershell("tcp 4 0.0.0.0 445\r\nudp 12 ::1 5353\r\n"),
            [
                socket("tcp", 4, "0.0.0.0:445"),
                socket("udp", 12, "[::1]:5353")
            ]
        );
    }

    #[test]
    fn the_family_is_the_app_with_all_that_it_started_and_each_new_web_view() {
        let text = |lines: &[&str]| processes(&lines.join("\n"));
        let web_view = "1 /System/WebKit.framework/com.apple.WebKit.Networking.xpc/x";
        let old = format!("  40   {web_view}");
        let new = format!("60 {web_view}");
        let before = text(&[
            "    1     0 /sbin/launchd",
            "30 100 older than its parent",
            &old,
        ]);
        let now = text(&[
            "    1     0 /sbin/launchd",
            "30 100 older than its parent",
            &old,
            // Named before its parent.
            "102 101 grandchild",
            "101 100 child",
            "100 7 app",
            "103 1 stranger",
            &new,
        ]);
        assert_eq!(now.len(), 8);
        assert_eq!(
            family(100, &now, &before),
            BTreeSet::from([60, 100, 101, 102])
        );
    }

    #[test]
    fn t_sec_002_the_web_view_of_each_system_is_known_and_has_to_be_of_the_app() {
        for web_view in [
            "/System/WebKit.framework/com.apple.WebKit.GPU.xpc/x",
            "/usr/lib/webkit2gtk-4.1/WebKitNetworkProcess 7 20",
            "msedgewebview2.exe",
        ] {
            let now = processes(&format!("5 1 app\n6 5 {web_view}\n7 1 other"));
            let seen = with_web_view(&BTreeSet::from([5, 6]), &now);
            assert_eq!(seen, Ok(format!("  5 app\n  6 {web_view}")));
            let refused = with_web_view(&BTreeSet::from([5, 7]), &now).unwrap_err();
            assert!(refused.ends_with(":\n  5 app\n  7 other"), "{refused}");
        }
    }

    #[test]
    fn t_sec_002_a_socket_of_the_family_fails_and_a_list_without_ours_proves_nothing() {
        let own = [socket("tcp", 1, "127.0.0.1:1"), socket("udp", 1, "[::1]:2")];
        let family = BTreeSet::from([5, 6]);
        let list = |more: Vec<Socket>| {
            let mut list = vec![socket("tcp", 1, "127.0.0.1:1"), socket("udp", 1, "[::1]:2")];
            list.extend(more);
            list
        };
        assert_eq!(
            judge(&list(vec![socket("tcp", 7, "*:80")]), &own, &family),
            Ok(())
        );
        let held = judge(&list(vec![socket("udp", 6, "*:*")]), &own, &family).unwrap_err();
        assert_eq!(held, "the app holds a network socket: udp *:* of process 6");
        for missing in 0..own.len() {
            let mut short = list(vec![]);
            short.remove(missing);
            let refused = judge(&short, &own, &family).unwrap_err();
            assert!(refused.contains("proves nothing"), "{refused}");
        }
    }

    #[test]
    fn the_list_has_to_name_a_socket_of_each_protocol_and_each_kind_of_address() {
        let (own, _open) = own_sockets().unwrap();
        let of = |protocol: &str, ip: &str| {
            let ours = |socket: &&Socket| {
                socket.protocol == protocol
                    && socket.address.starts_with(ip)
                    && socket.pid == process::id()
            };
            own.iter().filter(ours).count()
        };
        for ip in ["127.0.0.1:", "[::1]:"] {
            assert_eq!([of("tcp", ip), of("udp", ip)], [1, 1], "{ip}");
        }
    }

    #[test]
    fn t_sec_004_a_database_is_found_by_its_first_bytes_and_by_its_name() {
        let temp = Temp::new("contents");
        fs::create_dir_all(temp.0.join("a/b")).unwrap();
        fs::write(temp.0.join("a").join(NOTICES), "").unwrap();
        fs::write(temp.0.join("a/b/program"), "holds SQLite format 3\0 inside").unwrap();
        fs::write(temp.0.join("a/b/short"), "SQLite format 3").unwrap();
        assert_eq!(contents(&temp.0), Ok(()));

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

    /// The whole test on installers whose app is a script that behaves as the real one, or as the
    /// file `mode` says. The tools that install are stand-ins too. The lists of processes and
    /// sockets are those of the system.
    #[cfg(unix)]
    mod with_stand_ins {
        use super::*;
        use std::fs::Permissions;
        use std::os::unix::fs::PermissionsExt;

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
case "$mode $step" in
"banner first") result false; exit 1 ;;
"code first" | "ends instance") result true; exit 4 ;;
"skips instance") result true; exit ;;
"silent first") exit 0 ;;
"stuck first") mkdir -p "$data/kept/file"; chmod 500 "$data/kept"; exit 1 ;;
"hangs first") echo $$ > "$dir/pid"; sleep 5; : > "$dir/ended-by-itself"; exit ;;
esac
case "$step" in
first) mkdir -p "$data/logs" && : > "$data/setting" || exit 9 ;;
second) [ -e "$data/setting" ] || exit 9 ;;
instance)
  case "$mode" in
  tcp) node -e "require('net').createServer().listen(0, '127.0.0.1', $listens" "$dir/listens" & ;;
  udp) node -e "require('dgram').createSocket('udp6').bind(0, '::1', $listens" "$dir/listens" & ;;
  esac
  case "$mode" in tcp | udp) until [ -e "$dir/listens" ]; do sleep 0.05; done ;; esac
  if [ "$mode" != blind ]; then
    "$dir/WebKitNetworkProcess" "$data" &
    until [ -e "$data/drawn" ]; do sleep 0.05; done
  fi
  sleep 0.5; : > "$data/ready"; echo 'intellect-v2: ready for a second start'
  looks=0
  until [ -e "$data/raise.request" ] || [ $((looks += 1)) -gt 100 ]; do sleep 0.05; done ;;
"")
  [ -e "$data/ready" ] || exit 6
  [ "$mode" = mute ] || said='the engine did not start: already running'
  echo "$said" > "$data/logs/intellect.log"
  : > "$data/raise.request"
  [ "$mode" != again ] || exit 5
  exit ;;
esac
result true"#;

        /// The web view of the app. It ends by itself, also when the test ends its parent.
        const WEB_VIEW: &str = r#"
: > "$1/drawn"
looks=0
until [ -e "$1/raise.request" ] || [ $((looks += 1)) -gt 100 ]; do sleep 0.05; done"#;

        /// Node ends by itself, also when the test ends its parent.
        const LISTENS: &str = "() => { require('fs').writeFileSync(process.argv[1], ''); \
            setTimeout(() => process.exit(), 5000) })";

        const TOOLS: &str = r#"
name=$(basename "$0")
case "$name $*" in
"node "*) cat "$dir/sum"; exit ;;
"powershell.exe "*Start-Process*) call="msiexec $SMOKE_ARGUMENTS" ;;
"powershell.exe "*Uninstall*) call="products" ;;
*) call="$name $*" ;;
esac
printf '%s\n' "$call" | sed "s|$dir|DIR|g" >> "$dir/calls"
unpack() { mkdir -p "$1/bin" && cp "$dir/app" "$1/bin/intellect-v2" && : > "$1/THIRD-PARTY-NOTICES.txt"; }
# What a test has this change of the system do.
change() { [ -e "$dir/change" ] && . "$dir/change"; }
case "$call" in
"hdiutil attach "*)
  app="$6/Intellect V2.app/Contents"
  unpack "$app" && mv "$app/bin" "$app/MacOS"
  mkdir "$dir/disk" && : > "$dir/disk/owner.db" && ln -s "$dir/disk" "$6/Applications"
  change ;;
"hdiutil detach "*) rm -r "$3"/* ;;
"ditto "*) mkdir -p "$(dirname "$2")" && cp -R "$1" "$2" ;;
"dpkg-deb "*) unpack "$3" ;;
"msiexec /a "*) unpack "$dir/run/unpacked" ;;
"msiexec /i "*)
  mkdir "$dir/run/installed" && cp "$dir/app" "$dir/run/installed/intellect-v2.exe"
  echo 'Intellect V2' >> "$dir/packages" ;;
"sudo -n apt-get "*) change || echo intellect-v2 >> "$dir/packages" ;;
"sudo -n dpkg "* | "msiexec /x "*) echo other > "$dir/packages" ;;
products | "dpkg-query "*) cat "$dir/packages" ;;
esac
if [ "$(cat "$dir/fails" 2>/dev/null)" = "$name $1" ]; then echo "no luck" >&2; exit 1; fi"#;

        /// A folder with an installer of that ending, its checksum and the tools.
        fn setup(ending: &str) -> Temp {
            let temp = Temp::new(ending);
            let start = format!("dir='{}'; listens=\"{LISTENS}\"", temp.0.display());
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
            temp.script("WebKitNetworkProcess", WEB_VIEW);
            // Where the package of Linux has its program.
            temp.script("intellect-v2", &format!("{start}{APP}"));
            fs::write(temp.0.join("sum"), "5a5a\n").unwrap();
            fs::write(temp.0.join("packages"), "other\n").unwrap();
            let sums = format!("0000  y.{ending}\n5a5a  x.{ending}\n");
            fs::write(temp.0.join(CHECKSUMS), sums).unwrap();
            temp
        }

        fn test(temp: &Temp, os: &str, ending: &str, limit: Duration) -> Result<(), String> {
            let installer = temp.0.join(format!("x.{ending}"));
            smoke(&installer, os, temp.0.join("run"), limit, &|name| {
                let name = Path::new(name).file_name().unwrap();
                let stand_in = temp.0.join(name);
                if stand_in.exists() {
                    stand_in
                } else {
                    name.into()
                }
            })
        }

        /// The test on an AppImage, whose installer is its app.
        fn image(mode: &str) -> (Temp, Result<(), String>) {
            let temp = setup("AppImage");
            fs::write(temp.0.join("mode"), mode).unwrap();
            let limit = Duration::from_secs(if mode == "hangs" { 1 } else { 20 });
            let result = test(&temp, "linux", "AppImage", limit);
            (temp, result)
        }

        fn calls(temp: &Temp) -> String {
            fs::read_to_string(temp.0.join("calls")).unwrap_or_default()
        }

        const RUNS: &str = "\
app in run on data: first
app in run on data: second
app in run on data: instance
app in run on data: a second start
";

        #[test]
        fn t_rel_015_each_installer_is_installed_checked_and_removed() {
            let msi = |action: &str, property: &str| {
                format!(
                    "msiexec /{action} \"DIR/x.msi\" /qn /norestart /l*v \
                     \"DIR/smoke-msi/msiexec-{action}.log\" {property}\n"
                )
            };
            let folder = "INSTALLDIR=\"DIR/run/installed\"";
            for (os, ending, before, after) in [
                ("linux", "AppImage", String::new(), String::new()),
                (
                    "linux",
                    "deb",
                    "dpkg-deb -x DIR/x.deb DIR/run/unpacked\n\
                     dpkg-query -W --showformat=${Package}\\n\n\
                     sudo -n apt-get install -y DIR/x.deb\n\
                     dpkg-query -W --showformat=${Package}\\n\n"
                        .to_owned(),
                    "sudo -n dpkg --purge intellect-v2\n".to_owned(),
                ),
                (
                    "macos",
                    "dmg",
                    "hdiutil attach -nobrowse -noautoopen -readonly -mountpoint \
                     DIR/run/unpacked DIR/x.dmg\n\
                     ditto DIR/run/unpacked/Intellect V2.app DIR/run/installed/Intellect V2.app\n\
                     codesign --verify --deep --strict DIR/run/installed/Intellect V2.app\n"
                        .to_owned(),
                    "hdiutil detach -force DIR/run/unpacked\n".to_owned(),
                ),
                (
                    "windows",
                    "msi",
                    msi("a", "TARGETDIR=\"DIR/run/unpacked\"")
                        + "products\n"
                        + &msi("i", folder)
                        + "products\n",
                    msi("x", folder),
                ),
            ] {
                let temp = setup(ending);
                // What an earlier run left must not stand for this one.
                fs::create_dir(temp.0.join(format!("smoke-{ending}"))).unwrap();
                let earlier = temp.0.join(format!("smoke-{ending}")).join("earlier.json");
                fs::write(&earlier, "").unwrap();
                assert_eq!(test(&temp, os, ending, LIMIT), Ok(()), "{ending}");
                assert_eq!(calls(&temp), format!("{before}{RUNS}{after}"), "{ending}");
                assert!(!temp.0.join("run").exists(), "{ending}");
                assert!(!earlier.exists());
                let logs = temp.0.join(format!("smoke-{ending}"));
                assert!(logs.join("instance.json").exists(), "{ending}");
            }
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
            ] {
                let (temp, result) = image(mode);
                let failed = result.unwrap_err();
                assert!(failed.contains(&format!("failed: {said}")), "{failed}");
                let logs = temp.0.join("smoke-AppImage").display().to_string();
                assert!(
                    failed.ends_with(&format!("its logs are in {logs}")),
                    "{failed}"
                );
                assert!(!temp.0.join("run").exists(), "{mode}");
            }
        }

        #[test]
        fn a_program_that_passes_the_limit_is_ended() {
            let (temp, result) = image("hangs");
            let failed = result.unwrap_err();
            let said = "failed: first: `first` passed the limit of 1s and was ended as process";
            assert!(failed.contains(said), "{failed}");
            let id = fs::read_to_string(temp.0.join("pid")).unwrap();
            let alive = Command::new("kill")
                .args(["-0", id.trim()])
                .output()
                .unwrap();
            assert!(!alive.status.success(), "process {id} still runs");
            assert!(!temp.0.join("ended-by-itself").exists());
        }

        #[test]
        fn a_folder_that_cannot_be_removed_is_said() {
            let (temp, result) = image("stuck");
            let kept = temp.0.join("run/data/kept");
            fs::set_permissions(kept, Permissions::from_mode(0o700)).unwrap();
            let failed = result.unwrap_err();
            let said = format!("\nxtask: {} is not removed\n", temp.0.join("run").display());
            assert!(failed.contains(&said), "{failed}");
        }

        /// CI has Node, which plays the process that the app starts.
        #[test]
        fn t_sec_002_a_socket_that_the_app_opens_is_found_from_outside() {
            if Command::new("node").arg("--version").output().is_err() {
                return;
            }
            for (mode, address) in [("tcp", "tcp 127.0.0.1:"), ("udp", "udp [::1]:")] {
                let (_temp, result) = image(mode);
                let failed = result.unwrap_err();
                let said = format!("instance: the app holds a network socket: {address}");
                assert!(failed.contains(&said), "{failed}");
            }
        }

        #[test]
        fn a_wrong_or_missing_checksum_stops_before_anything_is_started() {
            for (file, text) in [("sum", "5a5b\n"), (CHECKSUMS, "5a5a  y.deb\n")] {
                let temp = setup("deb");
                fs::write(temp.0.join(file), text).unwrap();
                let failed = test(&temp, "linux", "deb", LIMIT).unwrap_err();
                assert!(failed.contains("failed: checksum: "), "{failed}");
                assert_eq!(calls(&temp), "");
                assert!(!temp.0.join("run").exists());
            }
            let temp = setup("deb");
            let failed = test(&temp, "macos", "deb", LIMIT).unwrap_err();
            assert!(
                failed.contains("x.deb is no installer of macos"),
                "{failed}"
            );
            assert!(!temp.0.join("smoke-deb").exists());
        }

        #[test]
        fn an_installed_app_is_neither_replaced_nor_removed() {
            for (os, ending, package) in [
                ("linux", "deb", "intellect-v2\nother\n"),
                ("windows", "msi", "other\r\nIntellect V2\r\n"),
            ] {
                let temp = setup(ending);
                fs::write(temp.0.join("packages"), package).unwrap();
                let failed = test(&temp, os, ending, LIMIT).unwrap_err();
                let said = "install: Intellect V2 is already installed here";
                assert!(failed.contains(said), "{failed}");
                let calls = calls(&temp);
                let changes = ["sudo", "msiexec /i", "msiexec /x", "app "];
                assert!(!changes.iter().any(|call| calls.contains(call)), "{calls}");

                fs::write(temp.0.join("packages"), "\n").unwrap();
                let failed = test(&temp, os, ending, LIMIT).unwrap_err();
                assert!(
                    failed.contains("list of installed packages is empty"),
                    "{failed}"
                );
            }
        }

        #[test]
        fn what_could_not_be_removed_is_said_and_a_broken_seal_fails() {
            let temp = setup("dmg");
            fs::write(temp.0.join("fails"), "hdiutil detach").unwrap();
            let failed = test(&temp, "macos", "dmg", LIMIT).unwrap_err();
            let left = temp.0.join("run").display().to_string();
            let said = format!("failed: the disk image and {left} are not removed: `remove`");
            assert!(failed.contains(&said), "{failed}");
            assert!(failed.contains("exit status: 1: no luck\n"), "{failed}");
            assert!(temp.0.join("run").exists());

            let temp = setup("dmg");
            fs::write(temp.0.join("fails"), "codesign --verify").unwrap();
            let failed = test(&temp, "macos", "dmg", LIMIT).unwrap_err();
            assert!(failed.contains("failed: install: `seal` ended"), "{failed}");
            assert!(calls(&temp).ends_with("hdiutil detach -force DIR/run/unpacked\n"));

            // An install that failed half-way is removed too.
            let temp = setup("deb");
            fs::write(temp.0.join("fails"), "sudo -n").unwrap();
            let failed = test(&temp, "linux", "deb", LIMIT).unwrap_err();
            assert!(
                failed.contains("failed: install: `install` ended"),
                "{failed}"
            );
            assert!(failed.contains("the installed app and "), "{failed}");
            assert!(calls(&temp).ends_with("sudo -n dpkg --purge intellect-v2\n"));
        }

        /// Runs the test with what `change` does in place of the install or after the attach. Says
        /// why it failed, and whether the change was undone.
        fn changed(os: &str, ending: &str, change: &str, limit: Duration) -> (String, bool) {
            let temp = setup(ending);
            fs::write(temp.0.join("change"), change).unwrap();
            let failed = test(&temp, os, ending, limit).unwrap_err();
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
                let (failed, found) = changed("linux", "deb", change, LIMIT);
                assert!(failed.contains(&format!("failed: {said}")), "{failed}");
                assert_eq!(found, undone, "{change}");
            }
        }

        #[test]
        fn a_change_that_passed_the_limit_is_undone_and_a_failed_attach_is_not() {
            let (hangs, limit) = ("exec sleep 5", Duration::from_secs(2));
            let passed = "passed the limit of 2s";
            for (os, ending, change, limit, said, undone) in [
                ("macos", "dmg", hangs, limit, passed, true),
                ("linux", "deb", hangs, limit, passed, true),
                ("macos", "dmg", "exit 1", LIMIT, "ended with", false),
            ] {
                let (failed, found) = changed(os, ending, change, limit);
                assert!(failed.contains(said), "{failed}");
                assert_eq!(found, undone, "{ending}: {change}");
            }

            // Nor is one that could not be started.
            let temp = setup("dmg");
            let tool = temp.0.join("hdiutil");
            fs::set_permissions(tool, Permissions::from_mode(0o644)).unwrap();
            let failed = test(&temp, "macos", "dmg", LIMIT).unwrap_err();
            assert!(failed.contains("could not be started"), "{failed}");
            assert!(!failed.contains("not removed"), "{failed}");
        }

        #[test]
        fn t_sec_002_without_a_web_view_among_its_processes_the_look_proves_nothing() {
            let temp = setup("AppImage");
            fs::write(temp.0.join("mode"), "blind").unwrap();
            // Another app may start a web view meanwhile.
            temp.script("ps", "/bin/ps \"$@\" | grep -v com.apple.WebKit");
            let failed = test(&temp, "linux", "AppImage", LIMIT).unwrap_err();
            assert!(failed.contains("failed: instance: no web view"), "{failed}");
            assert!(failed.contains("proves nothing"), "{failed}");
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
            for (tools, said) in [
                (&["ps"][..], "instance: the list of processes misses this"),
                (&["lsof", "ss"], "instance: the list of sockets misses tcp"),
            ] {
                let temp = setup("AppImage");
                for tool in tools {
                    temp.script(tool, "echo '1 0 other'");
                }
                let failed = test(&temp, "linux", "AppImage", LIMIT).unwrap_err();
                assert!(failed.contains(said), "{failed}");
            }
        }
    }
}

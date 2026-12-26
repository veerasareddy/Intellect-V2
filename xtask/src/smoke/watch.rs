//! Looks from outside at the processes and the network sockets of the app, again and again for as
//! long as its self-check runs. The engine connects no venue then and the app needs no network
//! (25 §4), so none of its processes may hold a TCP or UDP socket. One to this computer counts
//! too: a listener is forbidden (REQ-SEC-002), and the gateway of a broker would be here.
//!
//! What this cannot see:
//! - a socket that lives shorter than a look, of which there are several in a second. On Windows
//!   that holds for all of the second start;
//! - a socket that the list leaves out or gives no owner: on Linux each line without `users:`, on
//!   macOS now and then any one, which the next look then has, and on all three nearly every closed
//!   connection that only waits out its time (TIME_WAIT). One that has the app as its owner counts;
//! - a child of the app that detached itself before a look saw whose it was;
//! - what a service of the system does for the app: it looks up a name, checks a certificate, or is
//!   asked over D-Bus or through the kernel of Windows (process 4).
//!
//! On macOS a connection that the system's own library makes to another computer is no socket but a
//! channel, and a list can miss all of these without a word. So the watch holds one itself there,
//! and every look has to show it: a UDP flow to 192.0.2.1, on which it sends nothing. That address
//! is nobody's, since it is reserved for documentation (RFC 5737). The flow needs a network route.
//! It proves that the list has the channels of UDP. That it has those of TCP and QUIC is measured,
//! and no run proves it.

use super::started::Started;
use super::{Smoke, group_of_its_own};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io;
use std::mem;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpListener, TcpStream, UdpSocket};
use std::process::{self, Command};

/// What names the process of a web view that uses the network, on macOS, Linux and Windows. Linux
/// keeps 15 characters. On Windows all processes of a web view have one name.
const WEB_VIEWS: [&str; 3] = [
    "com.apple.WebKit.Networking",
    "WebKitNetworkPr",
    "msedgewebview2",
];

/// The marks in the log: a list of sockets begins, the processes after it begin, that list of
/// sockets had a gap and all is asked again, and the look is whole. Each list of sockets stands
/// between two lists of processes. Otherwise another program that began and ended meanwhile would
/// leave a socket that nobody can name.
const SOCKETS: &str = "== sockets";
const AGAIN: &str = "== again";
const GAP: &str = "== gap";
const LOOKED: &str = "== look";

/// Each script ends with its parent, which is this program, also when that is killed. On macOS and
/// Linux it has a guard for a tool that hangs then, or when the script itself was killed. The guard
/// ends their whole group of processes, which has the id of the script. Without a group of its own
/// the script has no such group, and the guard ends nothing. On Windows a `netstat` that hangs
/// stays.
///
/// The system, not the app, starts the processes of a web view on macOS: their parent is process 1.
/// But `launchctl` lists for a process the services that run for it alone. A service can have some
/// of its own, so the web views are asked too. Of the answer only its first line and the services
/// are kept, because the rest holds the environment of the process. The pattern for `pgrep` is not
/// the plain name, or whoever looks for it in whole commands takes this script for a web view.
///
/// Only `nettop` has every channel: `lsof` has none, and `netstat` none that carries QUIC. The
/// script for `osascript` holds the flow of the watch, and ends with its parent too. It sleeps
/// without `delay`, which would ask the system for a right. The flow is known by the id of its
/// process, since another watch can hold one to the same address.
///
/// On a busy computer `nettop` leaves out a part of about one list in a hundred. So it is asked
/// again until a list has the flow and every socket of this program, which are the other arguments.
/// What a list with a gap shows counts too.
const MACOS: &str = r#"ps=$1; nettop=$2; pgrep=$3; launchctl=$4; osascript=$5; shift 5
{ while kill -0 "$PPID" && kill -0 "$$"; do sleep 0.2; done
kill -s KILL -- "-$$"; } 2>/dev/null &
processes() {
"$ps" -axc -o pid=,ppid=,comm=
for id in $("$pgrep" -P "$PPID") $("$pgrep" 'com[.]apple[.]WebKit'); do
"$launchctl" print "pid/$id" 2>/dev/null | sed -n '1p; /^.services = {$/,/^.}$/p'
done
}
"$osascript" -l JavaScript -e 'function run([to]) {
  const c = (type, name, ...args) => {
    ObjC.bindFunction(name, [type, args.map((arg) => typeof arg === "string" ? "char *" : "id")]);
    return $[name](...args);
  };
  ObjC.import("Network");
  const udp = c("id", "nw_parameters_create");
  const stack = c("id", "nw_parameters_copy_default_protocol_stack", udp);
  c("void", "nw_protocol_stack_set_transport_protocol", stack, c("id", "nw_udp_create_options"));
  const flow = c("id", "nw_connection_create", c("id", "nw_endpoint_create_host", to, "9"), udp);
  c("void", "nw_connection_set_queue", flow, c("id", "dispatch_queue_create", "flow", $()));
  c("void", "nw_connection_start", flow);
  while (c("int", "getppid") !== 1) $.NSThread.sleepForTimeInterval(0.2);
}' 192.0.2.1 &
flow=".$!,,
udp4 "
has() { for one in "$@"; do case $sockets in *"$one"*) ;; *) return 1 ;; esac; done; }
while kill -0 "$PPID" 2>/dev/null; do
tries=0
until processes
echo '== sockets'; sockets=$("$nettop" -L 1 -n -J state); printf '%s\n' "$sockets"
echo '== again'; processes
has "$flow" "$@"; do
[ $((tries += 1)) -lt 50 ] || break; echo '== gap'; sleep 0.1
done
has "$flow" || { echo 'a list of sockets misses the flow to 192.0.2.1, so it proves nothing:' \
'there is no network route, or nettop does not show every connection'; exit 1; }
echo '== look'; sleep 0.1
done"#;
const LINUX: &str = r#"
{ while kill -0 "$PPID" && kill -0 "$$"; do sleep 0.2; done
kill -s KILL -- "-$$"; } 2>/dev/null &
while kill -0 "$PPID" 2>/dev/null; do
"$1" -ax -o pid=,ppid=,comm=
echo '== sockets'; "$2" -H -t -u -a -n -p
echo '== again'; "$1" -ax -o pid=,ppid=,comm=
echo '== look'; sleep 0.1
done"#;
const WINDOWS: &str = "$ErrorActionPreference = 'Stop'; \
    $query = 'SELECT ProcessId, ParentProcessId, Name FROM Win32_Process'; \
    function Processes { Get-CimInstance -Query $query | \
    ForEach-Object { \"$($_.ProcessId) $($_.ParentProcessId) $($_.Name)\" } }; \
    $this_one = Get-CimInstance -Query \"$query WHERE ProcessId = $PID\"; \
    $parent = Get-Process -Id $this_one.ParentProcessId; $null = $parent.Handle; \
    while (-not $parent.HasExited) { Processes; '== sockets'; netstat.exe -ano; \
    '== again'; Processes; '== look'; Start-Sleep -Milliseconds 100 }";

type Read = fn(&str) -> Vec<Socket>;

/// The script of this system, and what reads its sockets.
fn script(smoke: &Smoke, own: &[Socket]) -> (Command, Read) {
    if cfg!(windows) {
        return (smoke.powershell(WINDOWS), from_netstat);
    }
    let (script, tools, read): (_, &[&str], Read) = if cfg!(target_os = "macos") {
        let tools = &["ps", "nettop", "pgrep", "launchctl", "osascript"];
        (MACOS, tools, from_nettop)
    } else {
        (LINUX, &["ps", "ss"], from_ss)
    };
    let mut sh = smoke.tool("sh");
    sh.args(["-c", script, "sh"]);
    sh.args(tools.iter().map(|name| (smoke.tool)(name)));
    if cfg!(target_os = "macos") {
        sh.args(own.iter().map(in_nettop));
    }
    (sh, read)
}

/// A start of the app.
pub(super) struct App {
    pub(super) name: String,
    pub(super) id: u32,
    /// Whether it opens its window. A second start beside a running app does not.
    pub(super) window: bool,
}

pub(super) struct Watch {
    script: Started,
    read: Read,
    own: Vec<Socket>,
    /// They stay open for as long as the watch goes on.
    _open: Open,
}

impl Watch {
    /// Comes back after the first look, which has to be before the first start of the app.
    pub(super) fn start(smoke: &Smoke) -> Result<Self, String> {
        let (own, open) = own_sockets()
            .map_err(|error| format!("this test could not open a socket of its own: {error}"))?;
        let (mut script, read) = script(smoke, &own);
        // Its guard ends this group.
        group_of_its_own(&mut script);
        let mut watch = Self {
            script: smoke.start("watch", script)?.ends_with(&smoke.stop),
            read,
            own,
            _open: open,
        };
        watch.look()?;
        Ok(watch)
    }

    /// Waits until one more look is whole, so a tool that hangs is found here.
    fn look(&mut self) -> Result<(), String> {
        let count = |text: &str| text.lines().filter(|line| *line == LOOKED).count();
        let seen = count(&self.script.printed());
        if self.script.prints(|text| count(text) > seen)? {
            return Ok(());
        }
        let text = self.script.printed();
        let last = text.lines().last().unwrap_or("it printed nothing");
        Err(format!("the watch ended by itself: {last}"))
    }

    /// Ends the watch, and says what it saw of these starts of the app, or what it must not see.
    pub(super) fn end(mut self, apps: &[App]) -> Result<String, String> {
        self.look()?;
        judge(&looks(&self.script.printed(), self.read), &self.own, apps)
    }
}

#[derive(Default)]
struct Look {
    /// The lists before and after each list of sockets.
    processes: Vec<Vec<Process>>,
    sockets: Vec<Socket>,
}

impl Look {
    fn known(&self) -> impl Iterator<Item = &Process> {
        self.processes.iter().flatten()
    }
}

/// The whole looks. The watch is ended in the middle of its last one.
fn looks(text: &str, read: Read) -> Vec<Look> {
    let (mut looks, mut look, mut part) = (Vec::new(), Look::default(), String::new());
    // A mark is a line of its own: the name of a process can hold the same words.
    for line in text.lines() {
        match line {
            SOCKETS | GAP => look.processes.push(from_ps(&mem::take(&mut part))),
            AGAIN => look.sockets.extend(read(&mem::take(&mut part))),
            LOOKED => {
                look.processes.push(from_ps(&mem::take(&mut part)));
                looks.push(mem::take(&mut look));
            }
            _ => {
                part.push_str(line);
                part.push('\n');
            }
        }
    }
    looks
}

/// Two are the same only if the whole entry is: a system gives the id of an ended process to a new
/// one.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Process {
    id: u32,
    parent: u32,
    name: String,
}

/// `  12   1 name`, and what `launchctl` says after its line `pid/12 = {` of each service that runs
/// for process 12: `   34      -   com.apple.WebKit.GPU.B71E`. One with the id 0 does not run.
fn from_ps(text: &str) -> Vec<Process> {
    let mut found = Vec::new();
    let mut served: Option<u32> = None;
    for line in text.lines() {
        let words = line.trim_start().split_once(char::is_whitespace);
        let Some((first, rest)) = words else { continue };
        if let Some(id) = first.strip_prefix("pid/") {
            served = id.parse().ok();
            continue;
        }
        let Some((second, name)) = rest.trim_start().split_once(char::is_whitespace) else {
            continue;
        };
        let parent = served.or_else(|| second.parse().ok());
        let (Ok(id), Some(parent)) = (first.parse(), parent) else {
            continue;
        };
        if served.is_none() || id != 0 {
            found.push(Process {
                id,
                parent,
                name: name.trim().to_owned(),
            });
        }
    }
    found
}

/// A TCP or UDP socket in any state.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Socket {
    protocol: String,
    id: u32,
    /// Its own address, and after `->` the other end if it is connected.
    address: String,
    /// A closed connection that only waits out its time (TIME_WAIT). Its process may have ended
    /// before any list, so it does not have to be in one.
    closed: bool,
}

impl Socket {
    fn new(protocol: &str, id: &str, address: String) -> Option<Self> {
        Some(Self {
            protocol: protocol.to_lowercase(),
            id: id.parse().ok()?,
            address,
            closed: false,
        })
    }

    /// One of a list with a column for the other end, which has the port `*` or 0 if there is none.
    fn of_columns(protocol: &str, id: &str, address: &str, other: &str) -> Option<Self> {
        let alone = other.ends_with(":*") || other.ends_with(":0");
        let address = if alone {
            address.to_owned()
        } else {
            format!("{address}->{other}")
        };
        Self::new(protocol, id, address)
    }
}

impl fmt::Display for Socket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (protocol, address, id) = (&self.protocol, &self.address, self.id);
        let closed = if self.closed { "closed " } else { "" };
        write!(f, "{closed}{protocol} {address} of process {id}")
    }
}

/// `name.12,,` for a process, and then a line for each socket or channel that it holds, such as
/// `tcp4 127.0.0.1:80<->*:*,Listen,` and `quic6 ::1.50000<->::2.443,,`.
fn from_nettop(text: &str) -> Vec<Socket> {
    let (mut id, mut found) = ("0", Vec::new());
    for line in text.lines() {
        let Some((own, other)) = line.split_once("<->") else {
            let (_, last) = line
                .trim_end_matches(',')
                .rsplit_once('.')
                .unwrap_or_default();
            // No list of processes has the id 0 here, so an owner that cannot be read is an error.
            id = if last.parse::<u32>().is_ok() {
                last
            } else {
                "0"
            };
            continue;
        };
        let (protocol, own) = own.split_once(' ').unwrap_or((own, ""));
        let (other, state) = other.split_once(',').unwrap_or((other, ""));
        let address = |text: &str| match text.rsplit_once('.') {
            Some(("*", port)) if protocol.ends_with('6') => format!("*:{port}"),
            Some((ip, port)) if protocol.ends_with('6') => format!("[{ip}]:{port}"),
            _ => text.to_owned(),
        };
        let (own, other) = (address(own), address(other));
        let protocol = protocol.trim_end_matches(['4', '6']);
        let closed = state == "TimeWait,";
        let socket = Socket::of_columns(protocol, id, &own, &other);
        found.extend(socket.map(|socket| Socket { closed, ..socket }));
    }
    found
}

/// What a line of `nettop` says of this socket.
fn in_nettop(socket: &Socket) -> String {
    let address = socket.address.replace('[', "").replace("]:", ".");
    match address.split_once("->") {
        Some((own, other)) => format!(" {own}<->{other},"),
        None => format!(" {address}<->*"),
    }
}

/// `tcp LISTEN 0 4096 127.0.0.1:80 0.0.0.0:* users:(("name",pid=1,fd=3),("other",pid=2,fd=3))`
fn from_ss(text: &str) -> Vec<Socket> {
    let mut found = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [protocol, _, _, _, address, other, users @ ..] = &words[..] else {
            continue;
        };
        for user in users.join(" ").split("pid=").skip(1) {
            let (id, _) = user.split_once(',').unwrap_or((user, ""));
            found.extend(Socket::of_columns(protocol, id, address, other));
        }
    }
    found
}

/// `TCP 127.0.0.1:80 0.0.0.0:0 LISTENING 12`, and without a state `UDP [::1]:53 *:* 12`.
fn from_netstat(text: &str) -> Vec<Socket> {
    let mut found = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if let [protocol @ ("TCP" | "UDP"), address, other, .., id] = &words[..] {
            found.extend(Socket::of_columns(protocol, id, address, other));
        }
    }
    found
}

type Open = Vec<(TcpListener, TcpStream, UdpSocket)>;

/// Opens a listener, a connection and a UDP socket for each kind of address, and says how a list of
/// all sockets has to name them.
fn own_sockets() -> io::Result<(Vec<Socket>, Open)> {
    let (mut own, mut open) = (Vec::new(), Vec::new());
    let mut add = |protocol: &str, address: String| {
        own.push(Socket {
            protocol: protocol.to_owned(),
            id: process::id(),
            address,
            closed: false,
        });
    };
    let loopback = [
        IpAddr::from(Ipv4Addr::LOCALHOST),
        Ipv6Addr::LOCALHOST.into(),
    ];
    for ip in loopback {
        let (listener, udp) = (TcpListener::bind((ip, 0))?, UdpSocket::bind((ip, 0))?);
        let connection = TcpStream::connect(listener.local_addr()?)?;
        let (from, to) = (connection.local_addr()?, connection.peer_addr()?);
        add("tcp", to.to_string());
        add("tcp", format!("{from}->{to}"));
        add("udp", udp.local_addr()?.to_string());
        open.push((listener, connection, udp));
    }
    Ok((own, open))
}

/// The process of the app with all that descend from it.
fn family(app: u32, new: &BTreeSet<&Process>) -> BTreeSet<u32> {
    let mut family = BTreeSet::from([app]);
    loop {
        let known = family.len();
        for process in new {
            if family.contains(&process.parent) {
                family.insert(process.id);
            }
        }
        if family.len() == known {
            return family;
        }
    }
}

/// Says which processes each start of the app had. A look proves something only if this program is
/// in each of its lists of processes, and if it has the sockets that this program has opened. The
/// web view is the part of the app that uses the network, so a start with a window has to show one.
fn judge(looks: &[Look], own: &[Socket], apps: &[App]) -> Result<String, String> {
    for look in looks {
        if let Some(missed) = own.iter().find(|socket| !look.sockets.contains(socket)) {
            return Err(format!(
                "a list of sockets misses {missed}, so it proves nothing"
            ));
        }
        let has_this = |list: &Vec<Process>| list.iter().any(|found| found.id == process::id());
        if !look.processes.iter().all(has_this) {
            return Err("a list of processes misses this test, so it proves nothing".to_owned());
        }
    }
    let mut new: BTreeSet<&Process> = looks.iter().flat_map(Look::known).collect();
    // What was there before the app does not belong to it, whatever its parent was.
    for old in looks.first().into_iter().flat_map(Look::known) {
        new.remove(old);
    }
    // On macOS a connection can outlive its process, which then is in no list. So a socket is asked
    // for its owner when it appears, and the owner has to be in a list of that time: another process
    // can have its id later.
    let (mut sockets, mut nameless) = (BTreeSet::new(), None);
    for (before, look) in looks.iter().zip(looks.iter().skip(1)) {
        let near = before.known().chain(look.known());
        let named: BTreeSet<u32> = near.map(|process| process.id).collect();
        for socket in &look.sockets {
            if !before.sockets.contains(socket) {
                sockets.insert(socket);
                if !socket.closed && !named.contains(&socket.id) {
                    nameless.get_or_insert(socket);
                }
            }
        }
    }
    let mut said = format!("no network socket of the app in {} looks", looks.len());
    for app in apps {
        let family = family(app.id, &new);
        // One process has several names when it starts another program, and once it has ended.
        let mut seen: BTreeMap<u32, Vec<&str>> = BTreeMap::new();
        for process in new.iter().filter(|process| family.contains(&process.id)) {
            seen.entry(process.id).or_default().push(&process.name);
        }
        let held = sockets.iter().filter(|socket| family.contains(&socket.id));
        let held = held.map(|socket| {
            let names = seen.get(&socket.id).map(|names| names.join(" | "));
            format!("{socket} ({})", names.unwrap_or_default())
        });
        let held: Vec<String> = held.collect();
        if !held.is_empty() {
            let (name, held) = (&app.name, held.join(", "));
            return Err(format!("`{name}` holds a network socket: {held}"));
        }
        let mut list: Vec<String> = seen
            .iter()
            .map(|(id, names)| format!("{id} {}", names.join(" | ")))
            .collect();
        if list.is_empty() {
            list.push("no look saw it".to_owned());
        }
        let list = format!("\n  {}: {}", app.name, list.join(", "));
        if app.window && !WEB_VIEWS.iter().any(|name| list.contains(name)) {
            return Err(format!(
                "no web view is among the processes of `{}`, so this proves nothing:{list}",
                app.name
            ));
        }
        said.push_str(&list);
    }
    if let Some(socket) = nameless {
        return Err(format!(
            "no list of processes has the owner of {socket}, so it may be the app"
        ));
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::{
        smoke::started::{LOOK, comes_true},
        tests::Temp,
    };
    #[cfg(unix)]
    use std::{cell::Cell, rc::Rc, thread, time::Duration};

    fn process(id: u32, parent: u32, name: &str) -> Process {
        Process {
            id,
            parent,
            name: name.to_owned(),
        }
    }

    fn socket(protocol: &str, id: u32, address: &str) -> Socket {
        Socket::new(protocol, &id.to_string(), address.to_owned()).unwrap()
    }

    fn closed(socket: Socket) -> Socket {
        Socket {
            closed: true,
            ..socket
        }
    }

    /// As macOS 27.2 answered; the stranger is made up.
    #[test]
    fn t_sec_002_macos_says_which_web_view_belongs_to_which_app() {
        let text = "
    1     0 launchd
63530  4711 intellect-v2
63567     1 com.apple.WebKit.GPU
63576     1 com.apple.WebKit.Networking
70001     1 com.apple.WebKit.Networking
  901   900 Other App
pid/63530 = {
	services = {
		       0      - 	com.apple.WebKit.WebContent
		   63567      - 	com.apple.WebKit.GPU.B71E7FA1-52AB-4979-93D9-BBE099B8AE7F
		       0   (pe) 	com.apple.SetStoreUpdateService
		   63576     -9 	com.apple.WebKit.Networking.651511CB-AF79-49B3-A105-21ECE3F9EC55
	}
pid/901 = {
	services = {
		   70001      0 	com.apple.WebKit.Networking.AAAAAAAA-0000-0000-0000-000000000000
	}
";
        let found = from_ps(text);
        let gpu = "com.apple.WebKit.GPU.B71E7FA1-52AB-4979-93D9-BBE099B8AE7F";
        let network = "com.apple.WebKit.Networking.651511CB-AF79-49B3-A105-21ECE3F9EC55";
        let stranger = "com.apple.WebKit.Networking.AAAAAAAA-0000-0000-0000-000000000000";
        assert_eq!(
            found,
            [
                process(1, 0, "launchd"),
                process(63530, 4711, "intellect-v2"),
                process(63567, 1, "com.apple.WebKit.GPU"),
                process(63576, 1, "com.apple.WebKit.Networking"),
                process(70001, 1, "com.apple.WebKit.Networking"),
                process(901, 900, "Other App"),
                process(63567, 63530, gpu),
                process(63576, 63530, network),
                process(70001, 901, stranger),
            ]
        );
        let ours = family(63530, &found.iter().collect());
        assert_eq!(ours, BTreeSet::from([63530, 63567, 63576]));
        // An answer in another form gives no parent, and so no web view.
        let changed = from_ps(&text.replace("pid/63530 = {", "pid/x = {"));
        let ours = family(63530, &changed.iter().collect());
        assert_eq!(ours, BTreeSet::from([63530]));
        assert_eq!(changed.len(), found.len() - 2);
        // On Windows a process has the id 0, and `netstat` gives it what no process holds any more.
        let windows = from_ps("0 0 System Idle Process\r\n4 0 System\r\n");
        let expected = [
            process(0, 0, "System Idle Process"),
            process(4, 0, "System"),
        ];
        assert_eq!(windows, expected);
    }

    #[test]
    fn t_sec_002_the_sockets_of_each_system_are_read_in_every_state() {
        // The last three hold channels. The owner of the last cannot be read. `curl` has ended.
        let nettop = "\
,state,
curl.5947,,
tcp4 127.0.0.1:55317<->127.0.0.1:5173,TimeWait,
rapportd.770,,
tcp4 *:56931<->*:*,Listen,
tcp6 *.56931<->*.*,Listen,
udp4 *:*<->*:*,,
udp6 fe80::1%lo0.3283<->*.*,,
a, b.3.13.92269,,
tcp4 127.0.0.1:51115<->127.0.0.1:51114,Established,
tcp6 ::1.51117<->::1.51116,FinWait2,
tcp4 127.0.0.1:51119<->127.0.0.1:51118,CloseWait,
nscurl.98971,,
tcp4 10.0.0.4:59549<->192.0.2.1:443,SynSent,
net prog:x.38495,,
quic6 2001:db8::4.54624<->2001:db8::1.443,,
changed,,
udp4 10.0.0.4:61885<->192.0.2.1:9,,
";
        assert_eq!(
            from_nettop(nettop),
            [
                closed(socket("tcp", 5947, "127.0.0.1:55317->127.0.0.1:5173")),
                socket("tcp", 770, "*:56931"),
                socket("tcp", 770, "*:56931"),
                socket("udp", 770, "*:*"),
                socket("udp", 770, "[fe80::1%lo0]:3283"),
                socket("tcp", 92269, "127.0.0.1:51115->127.0.0.1:51114"),
                socket("tcp", 92269, "[::1]:51117->[::1]:51116"),
                socket("tcp", 92269, "127.0.0.1:51119->127.0.0.1:51118"),
                socket("tcp", 98971, "10.0.0.4:59549->192.0.2.1:443"),
                socket("quic", 38495, "[2001:db8::4]:54624->[2001:db8::1]:443"),
                socket("udp", 0, "10.0.0.4:61885->192.0.2.1:9"),
            ]
        );
        // The script finds a socket by these words. The other end of a connection to a listener has
        // the address of the listener too.
        let words = |address: &str| in_nettop(&socket("tcp", 1, address));
        assert_eq!(words("[::1]:51117->[::1]:51116"), " ::1.51117<->::1.51116,");
        assert_eq!(words("127.0.0.1:51114"), " 127.0.0.1:51114<->*");
        let ss = "\
udp   UNCONN 0      0          127.0.0.53%lo:53         0.0.0.0:*    users:((\"a b\",pid=5,fd=13))
udp   UNCONN 0      0               0.0.0.0:123        0.0.0.0:*
tcp   LISTEN 0      4096              [::1]:631           [::]:*    users:((\"c\",pid=7,fd=3),(\"d\",pid=8,fd=3))
tcp   SYN-SENT 0    1              10.0.0.4:40022     192.0.2.1:443  users:((\"e\",pid=9,fd=4))
tcp   TIME-WAIT 0   0              10.0.0.4:40023     192.0.2.1:443
";
        assert_eq!(
            from_ss(ss),
            [
                socket("udp", 5, "127.0.0.53%lo:53"),
                socket("tcp", 7, "[::1]:631"),
                socket("tcp", 8, "[::1]:631"),
                socket("tcp", 9, "10.0.0.4:40022->192.0.2.1:443"),
            ]
        );
        let netstat = "\r\nActive Connections\r\n\r\n  \
            Proto  Local Address          Foreign Address        State           PID\r\n  \
            TCP    0.0.0.0:445            0.0.0.0:0              LISTENING       4\r\n  \
            TCP    [::]:445               [::]:0                 LISTENING       4\r\n  \
            TCP    10.1.0.4:49790         192.0.2.1:443          ESTABLISHED     2464\r\n  \
            TCP    10.1.0.4:49791         192.0.2.1:50000        TIME_WAIT       0\r\n  \
            UDP    [::1]:5353             *:*                                    12\r\n";
        assert_eq!(
            from_netstat(netstat),
            [
                socket("tcp", 4, "0.0.0.0:445"),
                socket("tcp", 4, "[::]:445"),
                socket("tcp", 2464, "10.1.0.4:49790->192.0.2.1:443"),
                socket("tcp", 0, "10.1.0.4:49791->192.0.2.1:50000"),
                socket("udp", 12, "[::1]:5353"),
            ]
        );
    }

    #[test]
    fn only_whole_looks_count() {
        // A name with the words of a mark ends nothing.
        let name = "sh == sockets == look";
        let look = |id: u32| {
            let sockets = format!("b.8,,\r\ntcp4 *:{id}<->*:*,Listen,\r\n");
            format!(
                "{id} 1 {name}\r\n== sockets\r\n{sockets}== again\r\n{id} 2 {name}\r\n== look\r\n"
            )
        };
        let half = "9 1 half\n== sockets\nb.9,,\n== again\n9 1 half\n";
        let text = format!("{}{}{half}", look(5), look(6));
        let found = looks(&text, from_nettop);
        assert_eq!(found.len(), 2);
        for (look, id) in found.iter().zip([5, 6]) {
            assert_eq!(
                look.processes,
                [[process(id, 1, name)], [process(id, 2, name)]]
            );
            assert_eq!(look.sockets, [socket("tcp", 8, &format!("*:{id}"))]);
        }
    }

    /// No line of the script comes after a tool that hangs. The parent has to be a process that
    /// this test can kill, and `detached` gives the script a group of its own.
    #[cfg(unix)]
    #[test]
    fn a_tool_that_hangs_ends_with_the_parent_of_the_watch() {
        if Command::new("node").arg("--version").output().is_err() {
            return;
        }
        let parent = "const [script, shell, ...tools] = process.argv.slice(1);
            const options = { detached: true, stdio: 'ignore' };
            require('child_process').spawn(shell, ['-c', script, 'sh', ...tools], options);
            setTimeout(() => {}, 30000)";
        // Linux often has `dash` as its `sh`, and macOS has it too.
        for (name, script, shell, hanging) in [
            ("linux", LINUX, "sh", 1),
            ("linux", LINUX, "dash", 1),
            ("macos", MACOS, "sh", 2),
        ] {
            let temp = Temp::new(name);
            let tool = temp.script("tool", "echo $$ >> \"$0.ids\"; exec sleep 30");
            let mut node = Command::new("node");
            node.args(["-e", parent, script, shell]).args([&tool; 5]);
            let mut node = node.spawn().unwrap();
            let ids = || std::fs::read_to_string(temp.0.join("tool.ids")).unwrap_or_default();
            let hang = comes_true(100, || ids().lines().count() == hanging);
            node.kill().unwrap();
            node.wait().unwrap();
            assert!(hang, "{name}, {shell}: {}", ids());
            for id in ids().lines() {
                let runs = || Command::new("kill").args(["-0", id]).output().unwrap();
                let ended = comes_true(50, || !runs().status.success());
                assert!(ended, "{name}, {shell}: process {id} still runs");
            }
        }
    }

    /// A socket that lives shorter than a look is not seen, so the pause has to stay short.
    #[test]
    fn the_watch_looks_again_after_a_tenth_of_a_second() {
        for (script, pause) in [
            (LINUX, "echo '== look'; sleep 0.1\ndone"),
            (MACOS, "echo '== look'; sleep 0.1\ndone"),
            (WINDOWS, "'== look'; Start-Sleep -Milliseconds 100 }"),
        ] {
            assert!(script.ends_with(pause), "{script}");
        }
    }

    /// The script for Linux, on any system that has a shell. Its `ps` says how often it was asked.
    #[cfg(unix)]
    #[test]
    fn t_sec_002_linux_lists_the_processes_again_after_the_sockets() {
        let temp = Temp::new("again");
        let ps = "echo x >> \"$0.calls\"; echo \"$(grep -c x \"$0.calls\") 1 a\"";
        let ss = "echo 'udp UNCONN 0 0 *:1 *:* users:((\"b\",pid=7,fd=3))'";
        let mut sh = Command::new("sh");
        sh.args(["-c", LINUX, "sh"]);
        sh.args([temp.script("ps", ps), temp.script("ss", ss)]);
        let limit = Duration::from_secs(60);
        let left = Rc::new(Cell::new(limit));
        let mut script = Started::new("watch", sh, &temp.0, limit, &left).unwrap();
        let two = script.prints(|text| looks(text, from_ss).len() > 1);
        assert_eq!(two, Ok(true));
        for (look, id) in looks(&script.printed(), from_ss).iter().zip([1, 3]) {
            assert_eq!(
                look.processes,
                [[process(id, 1, "a")], [process(id + 1, 1, "a")]]
            );
            assert_eq!(look.sockets, [socket("udp", 7, "*:1")]);
        }
    }

    /// The same for the script of macOS, also when a list of sockets has a gap, as here the first one
    /// of the second look. Each list has what `launchctl` says too.
    #[cfg(unix)]
    #[test]
    fn t_sec_002_macos_lists_the_processes_around_each_list_of_sockets() {
        let temp = Temp::new("around");
        let ps = "echo x >> \"$0.calls\"; echo \"$(grep -c x \"$0.calls\") 1 a\"";
        let nettop = "echo x >> \"$0.calls\"; calls=$(grep -c x \"$0.calls\")
            until [ -s \"${0%nettop}osascript.id\" ]; do sleep 0.05; done
            echo \"osascript.$(cat \"${0%nettop}osascript.id\"),,\"
            [ \"$calls\" = 2 ] || echo 'udp4 *:1<->*:*,,'
            echo b.7,,; echo \"udp4 *:$calls<->*:*,,\"";
        let mut sh = Command::new("sh");
        sh.args(["-c", MACOS, "sh"]);
        sh.args([temp.script("ps", ps), temp.script("nettop", nettop)]);
        let launchctl = "printf 'pid/9 = {\\n\\tservices = {\\n\\t\\t42 - web\\n\\t}\\n}\\n'";
        let launchctl = temp.script("launchctl", launchctl);
        sh.args([
            temp.script("pgrep", "[ \"$1\" != -P ] || echo 9"),
            launchctl,
        ]);
        sh.arg(temp.script("osascript", "echo $$ > \"$0.id\""));
        let limit = Duration::from_secs(60);
        let left = Rc::new(Cell::new(limit));
        let mut script = Started::new("watch", sh, &temp.0, limit, &left).unwrap();
        let two = script.prints(|text| looks(text, from_nettop).len() > 1);
        assert_eq!(two, Ok(true));
        let looks = looks(&script.printed(), from_nettop);
        for (look, lists, found) in [
            (&looks[0], 1..=2, &[1][..]),
            // What the list with the gap shows counts too.
            (&looks[1], 3..=6, &[2, 3]),
        ] {
            let list = |id| [process(id, 1, "a"), process(42, 9, "web")];
            let lists: Vec<_> = lists.map(list).collect();
            assert_eq!(look.processes, lists);
            let of_b = look.sockets.iter().filter(|socket| socket.id == 7);
            let of_b: Vec<_> = of_b.map(|socket| socket.address.clone()).collect();
            let found: Vec<_> = found.iter().map(|call| format!("*:{call}")).collect();
            assert_eq!(of_b, found);
        }
    }

    /// The parent here is a shell that ends after the first look, as this program does when it is
    /// killed.
    #[cfg(unix)]
    #[test]
    fn t_sec_002_the_watch_ends_with_its_parent() {
        let temp = Temp::new("orphan");
        // Stands for every tool, and shows the flow that the script for macOS asks for.
        let tool = "[ \"$1\" != -l ] || echo $$ > \"$0.id\"
            printf 'osascript.%s,,\\nudp4 \\n' \"$(cat \"$0.id\")\"";
        let tool = temp.script("tool", tool);
        let parent = "sh -c \"$0\" sh \"$1\" \"$1\" \"$1\" \"$1\" \"$1\" > \"$2\" 2>&1 & echo $!
            tries=0
            until grep -q '^== look' \"$2\" || [ $((tries += 1)) -gt 100 ]; do sleep 0.1; done";
        for (name, script) in [("linux", LINUX), ("macos", MACOS)] {
            let mut sh = Command::new("sh");
            sh.args(["-c", parent, script]);
            let log = temp.0.join(name);
            sh.args([&tool, &log]);
            let id = String::from_utf8(sh.output().unwrap().stdout).unwrap();
            let log = std::fs::read_to_string(log).unwrap();
            assert!(log.contains("\n== look\n"), "{name} made no look: {log}");
            let kill = |signal: &str| {
                let sent = Command::new("kill").args([signal, id.trim()]).output();
                sent.unwrap().status.success()
            };
            let ended = (0..100).any(|_| {
                thread::sleep(LOOK);
                !kill("-0")
            });
            if !ended {
                kill("-9");
            }
            assert!(ended, "the watch of {name} runs on");
        }
    }

    /// The same on Windows. The parent is a PowerShell, and the watch prints to a file, so that
    /// this test does not wait for a watch that goes on.
    #[cfg(windows)]
    #[test]
    fn t_sec_002_the_watch_of_windows_ends_with_its_parent() {
        let temp = crate::tests::Temp::new("orphan");
        let (log, id) = (temp.0.join("log"), temp.0.join("id"));
        let parent = "$ErrorActionPreference = 'Stop'; $arguments = '-NoProfile', \
            '-NonInteractive', '-Command', 'Invoke-Expression $env:WATCH'; \
            $watch = Start-Process powershell.exe -ArgumentList $arguments -NoNewWindow -PassThru \
            -RedirectStandardOutput $env:WATCH_LOG; Set-Content $env:WATCH_ID $watch.Id; \
            foreach ($try in 1..300) { Start-Sleep -Milliseconds 100; \
            if (Select-String -Quiet '^== look' $env:WATCH_LOG) { exit 0 } }; exit 1";
        let powershell = |script: &str| {
            let mut powershell = Command::new("powershell.exe");
            powershell.args(["-NoProfile", "-NonInteractive", "-Command", script]);
            powershell.env_remove("PSModulePath").env("WATCH", WINDOWS);
            powershell.env("WATCH_LOG", &log).env("WATCH_ID", &id);
            powershell.status().unwrap().code()
        };
        assert_eq!(powershell(parent), Some(0), "it made no look");
        let gone = "$id = Get-Content $env:WATCH_ID; \
            if (Get-Process -Id $id -ErrorAction SilentlyContinue) { exit 7 }; exit 0";
        let ended = crate::smoke::started::comes_true(50, || powershell(gone) == Some(0));
        assert!(ended, "the watch runs on");
    }

    #[test]
    fn t_sec_002_the_list_has_to_name_a_socket_of_each_kind_that_this_test_holds() {
        let (own, open) = own_sockets().unwrap();
        assert_eq!((own.len(), open.len()), (6, 2));
        for (ip, (listener, connection, udp)) in ["127.0.0.1:", "[::1]:"].iter().zip(&open) {
            let to = listener.local_addr().unwrap().to_string();
            assert!(to.starts_with(ip), "{to}");
            let from = connection.local_addr().unwrap();
            for (protocol, address) in [
                ("tcp", to.clone()),
                ("tcp", format!("{from}->{to}")),
                ("udp", udp.local_addr().unwrap().to_string()),
            ] {
                assert!(own.contains(&socket(protocol, process::id(), &address)));
            }
        }
    }

    const WEB_VIEW: &str = "com.apple.WebKit.Networking.B71E";

    fn own() -> Vec<Socket> {
        let id = process::id();
        vec![
            socket("tcp", id, "127.0.0.1:1"),
            socket("udp", id, "[::1]:2"),
        ]
    }

    /// Four looks at an app with the id 100 and its web view 101. The first is before its start. In
    /// the second the web view still has the name of the app, and in the last it is gone.
    fn seen() -> Vec<Look> {
        let app = || process(100, process::id(), "intellect-v2");
        let web_view = |name: &str| process(101, 100, name);
        let look = |more: Vec<Process>| {
            let mut processes = vec![
                process(0, 0, "System Idle Process"),
                process(process::id(), 1, "xtask"),
                // Older than the app that has the id of its parent now.
                process(30, 100, WEB_VIEW),
            ];
            processes.extend(more);
            let mut sockets = own();
            sockets.push(socket("tcp", 30, "10.0.0.4:5->192.0.2.1:443"));
            // Its process has ended before the first look.
            sockets.push(socket("tcp", 32, "10.0.0.4:8->192.0.2.1:443"));
            let again = vec![
                process(process::id(), 1, "xtask"),
                // Older than the app too, but it began after the first list.
                process(31, 100, WEB_VIEW),
            ];
            Look {
                processes: vec![processes, again],
                sockets,
            }
        };
        let mut looks = vec![
            look(vec![]),
            look(vec![app(), web_view("intellect-v2")]),
            look(vec![app(), web_view(WEB_VIEW)]),
            look(vec![app()]),
        ];
        // Windows gives a socket that no process holds any more to the process 0.
        let closed = socket("tcp", 0, "10.0.0.4:6->192.0.2.1:443");
        looks[1].sockets.push(closed);
        looks
    }

    fn remove_web_view(looks: &mut [Look]) {
        for look in looks {
            look.processes[0].retain(|process| process.id != 101);
        }
    }

    /// Judges the starts of these ids, each with whether it opens a window.
    fn judged(looks: &[Look], starts: &[(u32, bool)]) -> Result<String, String> {
        let app = |(id, window): &(u32, bool)| App {
            name: format!("start-{id}"),
            id: *id,
            window: *window,
        };
        let apps: Vec<App> = starts.iter().map(app).collect();
        judge(looks, &own(), &apps)
    }

    #[test]
    fn t_sec_002_an_app_without_a_socket_passes_and_its_processes_are_named() {
        let said = judged(&seen(), &[(100, true), (300, false)]);
        let expected = format!(
            "no network socket of the app in 4 looks\n  \
             start-100: 100 intellect-v2, 101 {WEB_VIEW} | intellect-v2\n  \
             start-300: no look saw it"
        );
        assert_eq!(said, Ok(expected));
    }

    /// In whichever look it was, and whichever process of the family held it.
    #[test]
    fn t_sec_002_a_socket_of_the_family_fails_and_is_named() {
        for (id, name) in [
            (100, "intellect-v2"),
            (101, &format!("{WEB_VIEW} | intellect-v2")),
            (102, "child"),
            // Its id is lower than that of its parent.
            (50, "grandchild"),
        ] {
            for at in 1..4 {
                let mut looks = seen();
                let more = [process(102, 101, "child"), process(50, 102, "grandchild")];
                looks[1].processes[0].extend(more);
                let address = "10.0.0.4:7->192.0.2.1:443";
                looks[at].sockets.push(socket("tcp", id, address));
                let said = format!(
                    "`start-100` holds a network socket: tcp {address} of process {id} ({name})"
                );
                assert_eq!(judged(&looks, &[(100, true)]), Err(said));
            }
        }
        // A second start is looked at as well.
        let mut looks = seen();
        let second = process(200, process::id(), "intellect-v2");
        looks[1].processes[0].push(second);
        looks[1].sockets.push(socket("udp", 200, "*:*"));
        let said = "`start-200` holds a network socket: udp *:* of process 200 (intellect-v2)";
        let judged = judged(&looks, &[(100, true), (200, false)]);
        assert_eq!(judged, Err(said.to_owned()));
    }

    #[test]
    fn t_sec_002_a_new_web_view_of_another_app_is_not_taken_for_ours() {
        let mut looks = seen();
        looks[1].processes[0].push(process(40, 1, WEB_VIEW));
        looks[1].processes[0].push(process(40, 39, WEB_VIEW));
        let address = "10.0.0.4:7->192.0.2.1:443";
        looks[1].sockets.push(socket("tcp", 40, address));
        assert!(judged(&looks, &[(100, true)]).is_ok());
        // Nor does it stand for ours.
        remove_web_view(&mut looks);
        let said = "no web view is among the processes of `start-100`, so this proves nothing:\n  \
                    start-100: 100 intellect-v2";
        assert_eq!(judged(&looks, &[(100, true)]), Err(said.to_owned()));
    }

    #[test]
    fn t_sec_002_the_web_view_of_each_system_is_known() {
        for (name, known) in [
            ("com.apple.WebKit.Networking", true),
            ("WebKitNetworkPr", true),
            ("msedgewebview2.exe", true),
            // Of the same web view, but it uses no network.
            (
                "com.apple.WebKit.GPU.B71E7FA1-52AB-4979-93D9-BBE099B8AE7F",
                false,
            ),
        ] {
            let mut looks = seen();
            remove_web_view(&mut looks);
            looks[1].processes[0].push(process(101, 100, name));
            assert_eq!(judged(&looks, &[(100, true)]).is_ok(), known, "{name}");
        }
    }

    #[test]
    fn t_sec_002_a_look_that_misses_what_is_there_proves_nothing() {
        for at in 0..4 {
            for list in 0..2 {
                let mut looks = seen();
                looks[at].processes[list].retain(|found| found.id != process::id());
                let refused = judged(&looks, &[(100, true)]).unwrap_err();
                assert!(refused.contains("misses this test"), "{refused}");
            }
            for missing in own() {
                let mut looks = seen();
                looks[at].sockets.retain(|socket| *socket != missing);
                let said = format!("a list of sockets misses {missing}, so it proves nothing");
                assert_eq!(judged(&looks, &[(100, true)]), Err(said));
            }
        }
    }

    /// A look has more than two lists of processes when a list of sockets had a gap.
    #[test]
    fn t_sec_002_a_list_in_the_middle_of_a_look_has_to_be_whole_too() {
        for (middle, whole) in [
            (vec![process(process::id(), 1, "xtask")], true),
            (vec![], false),
        ] {
            let mut looks = seen();
            looks[1].processes.insert(1, middle);
            let judged = judged(&looks, &[(100, true)]);
            assert_eq!(judged.is_ok(), whole, "{judged:?}");
        }
    }

    #[test]
    fn t_sec_002_a_socket_whose_process_is_in_no_list_may_be_of_the_app() {
        let mut looks = seen();
        let address = "10.0.0.4:7->192.0.2.1:443";
        looks[1].sockets.push(socket("tcp", 555, address));
        let refused = judged(&looks, &[(100, true)]).unwrap_err();
        let said = format!("has the owner of tcp {address} of process 555,");
        assert!(refused.contains(&said), "{refused}");
        // A process that began between the two lists is known from the second one.
        looks[1].processes[1].push(process(555, 1, "another"));
        assert!(judged(&looks, &[(100, true)]).is_ok());
        looks[1].processes[1].push(process(555, 101, "ours"));
        let refused = judged(&looks, &[(100, true)]).unwrap_err();
        assert!(refused.contains(" of process 555 ("), "{refused}");
    }

    /// Its process may have ended before any list, so a closed connection counts only by its owner.
    #[test]
    fn t_sec_002_a_closed_connection_counts_if_a_process_of_the_app_had_it() {
        let address = "10.0.0.4:7->192.0.2.1:443";
        for (id, passes) in [(100, false), (101, false), (30, true), (555, true)] {
            let mut looks = seen();
            looks[1].sockets.push(closed(socket("tcp", id, address)));
            let judged = judged(&looks, &[(100, true)]);
            assert_eq!(judged.is_ok(), passes, "{id}: {judged:?}");
            if let Err(refused) = judged {
                let said =
                    format!("holds a network socket: closed tcp {address} of process {id} (");
                assert!(refused.contains(&said), "{refused}");
            }
        }
    }

    /// The system gives the id of an ended process to a new one. So another program with that id
    /// names the owner of a socket only near the time at which it was there.
    #[test]
    fn t_sec_002_a_process_of_another_time_does_not_name_the_owner_of_a_socket() {
        for (seen_at, named) in [(0, false), (1, true), (2, true), (3, false)] {
            let mut looks = seen();
            looks[seen_at].processes[1].push(process(555, 1, "another"));
            looks[2].sockets.push(socket("udp", 555, "*:*"));
            let judged = judged(&looks, &[(100, true)]);
            assert_eq!(judged.is_ok(), named, "{seen_at}: {judged:?}");
        }
        // Nor does a socket that looks the same and was gone in between.
        for (gone, passes) in [(false, true), (true, false)] {
            let mut looks = seen();
            for (at, look) in looks.iter_mut().enumerate() {
                if at != 1 || !gone {
                    look.sockets.push(socket("udp", 555, "*:*"));
                }
            }
            let judged = judged(&looks, &[(100, true)]);
            assert_eq!(judged.is_ok(), passes, "{gone}: {judged:?}");
        }
    }

    /// The same address can come back with another owner, or stand beside the first one.
    #[test]
    fn t_sec_002_a_socket_with_the_address_of_an_older_one_is_asked_for_its_own_owner() {
        // Another program holds it before the app starts, and then the web view holds one too.
        let mut looks = seen();
        for look in &mut looks {
            look.sockets.push(socket("udp", 30, "*:*"));
        }
        looks[2].sockets.push(socket("udp", 101, "*:*"));
        let said = format!(
            "`start-100` holds a network socket: udp *:* of process 101 ({WEB_VIEW} | intellect-v2)"
        );
        assert_eq!(judged(&looks, &[(100, true)]), Err(said));
        // It was named once, went, and is there again when nobody has that id.
        let mut looks = seen();
        looks[1].processes[1].push(process(555, 1, "another"));
        for at in [1, 3] {
            looks[at].sockets.push(socket("udp", 555, "*:*"));
        }
        let refused = judged(&looks, &[(100, true)]).unwrap_err();
        let said = "no list of processes has the owner of udp *:* of process 555,";
        assert!(refused.contains(said), "{refused}");
    }
}

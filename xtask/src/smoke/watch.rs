//! Looks from outside at the processes and the network sockets of the app, again and again for as
//! long as its self-check runs. The engine connects no venue then and the app needs no network
//! (25 §4), so none of its processes may hold a TCP or UDP socket. One to this computer counts
//! too: a listener is forbidden (REQ-SEC-002), and the gateway of a broker would be here.
//!
//! What this cannot see: a socket that is opened and closed again between two looks, of which there
//! are several in a second; a name that the system looks up for the app; and what a service of the
//! system does for the app, such as the check of a certificate.

use super::Smoke;
use super::started::Started;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io;
use std::mem;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpListener, TcpStream, UdpSocket};
use std::process::{self, Command};

/// What names a process of a web view on macOS, Linux and Windows. Linux keeps 15 characters.
const WEB_VIEWS: [&str; 3] = ["com.apple.WebKit", "WebKitNetworkPr", "msedgewebview2"];

/// The marks in the log: the sockets begin, the second list of processes begins, and the look is
/// whole. With one list, another program that began and ended between two looks would leave a
/// socket that nobody can name.
const SOCKETS: &str = "== sockets";
const AGAIN: &str = "== again";
const LOOKED: &str = "== look";

/// The system, not the app, starts the processes of a web view on macOS: their parent is process 1.
/// But `launchctl` lists for a process the services that run for it alone. A service can have some
/// of its own, so the web views are asked too. Of the answer only its first line and the services
/// are kept, because the rest holds the environment of the process.
///
/// `lsof` says itself whose process holds a socket, so no second list is needed here.
const MACOS: &str = r#"while :; do
"$1" -axc -o pid=,ppid=,comm=
for id in $("$3" -P "$PPID") $("$3" com.apple.WebKit); do
"$4" print "pid/$id" 2>/dev/null | sed -n '1p; /^.services = {$/,/^.}$/p'
done
echo '== sockets'; "$2" -nP -iTCP -iUDP -FpRcPn
echo '== again'; echo '== look'; sleep 0.1
done"#;
const LINUX: &str = r#"while :; do
"$1" -ax -o pid=,ppid=,comm=
echo '== sockets'; "$2" -H -t -u -a -n -p
echo '== again'; "$1" -ax -o pid=,ppid=,comm=
echo '== look'; sleep 0.1
done"#;
const WINDOWS: &str = "$ErrorActionPreference = 'Stop'; \
    $query = 'SELECT ProcessId, ParentProcessId, Name FROM Win32_Process'; \
    function Processes { Get-CimInstance -Query $query | \
    ForEach-Object { \"$($_.ProcessId) $($_.ParentProcessId) $($_.Name)\" } }; \
    while ($true) { Processes; '== sockets'; netstat.exe -ano; '== again'; Processes; \
    '== look'; Start-Sleep -Milliseconds 100 }";

/// Sockets, and what their list says of the processes that hold them.
type Found = (Vec<Process>, Vec<Socket>);
type Read = fn(&str) -> Found;

/// The script of this system, and what reads its sockets.
fn script(smoke: &Smoke) -> (Command, Read) {
    if cfg!(windows) {
        return (smoke.powershell(WINDOWS), from_netstat);
    }
    let (script, tools, read): (_, &[&str], Read) = if cfg!(target_os = "macos") {
        (MACOS, &["ps", "lsof", "pgrep", "launchctl"], from_lsof)
    } else {
        (LINUX, &["ps", "ss"], from_ss)
    };
    let mut sh = smoke.tool("sh");
    sh.args(["-c", script, "sh"]);
    sh.args(tools.iter().map(|name| (smoke.tool)(name)));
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
        let (script, read) = script(smoke);
        let mut watch = Self {
            script: smoke.start("watch", script)?,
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
    processes: Vec<Process>,
    sockets: Vec<Socket>,
    /// The processes once more, as they were after the list of sockets.
    again: Vec<Process>,
}

impl Look {
    fn known(&self) -> impl Iterator<Item = &Process> {
        self.processes.iter().chain(&self.again)
    }
}

/// The whole looks. The watch is ended in the middle of its last one.
fn looks(text: &str, read: Read) -> Vec<Look> {
    let (mut looks, mut look, mut part) = (Vec::new(), Look::default(), String::new());
    // A mark is a line of its own: the name of a process can hold the same words.
    for line in text.lines() {
        match line {
            SOCKETS => look.processes = from_ps(&mem::take(&mut part)),
            AGAIN => (look.again, look.sockets) = read(&mem::take(&mut part)),
            LOOKED => {
                look.again.extend(from_ps(&mem::take(&mut part)));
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
}

impl Socket {
    fn new(protocol: &str, id: &str, address: String) -> Option<Self> {
        Some(Self {
            protocol: protocol.to_lowercase(),
            id: id.parse().ok()?,
            address,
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
        write!(f, "{protocol} {address} of process {id}")
    }
}

/// Each line is one field: the process with its parent and its name, then for each of its sockets
/// the protocol and the address.
fn from_lsof(text: &str) -> Found {
    let (mut id, mut parent, mut protocol) = ("", "", "");
    let (mut owners, mut found) = (Vec::new(), Vec::new());
    for line in text.lines() {
        match line.split_at_checked(1) {
            Some(("p", field)) => id = field,
            Some(("R", field)) => parent = field,
            Some(("c", name)) => owners.extend(from_ps(&format!("{id} {parent} {name}"))),
            Some(("P", field)) => protocol = field,
            Some(("n", field)) => found.extend(Socket::new(protocol, id, field.to_owned())),
            _ => {}
        }
    }
    (owners, found)
}

/// `tcp LISTEN 0 4096 127.0.0.1:80 0.0.0.0:* users:(("name",pid=1,fd=3),("other",pid=2,fd=3))`
fn from_ss(text: &str) -> Found {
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
    (Vec::new(), found)
}

/// `TCP 127.0.0.1:80 0.0.0.0:0 LISTENING 12`, and without a state `UDP [::1]:53 *:* 12`.
fn from_netstat(text: &str) -> Found {
    let mut found = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if let [protocol @ ("TCP" | "UDP"), address, other, .., id] = &words[..] {
            found.extend(Socket::of_columns(protocol, id, address, other));
        }
    }
    (Vec::new(), found)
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

/// Says which processes each start of the app had. A look proves something only if it has this
/// program, before the sockets and after them, and the sockets that it has opened. The web view is the part of the app that uses the
/// network, so a start with a window has to show one.
fn judge(looks: &[Look], own: &[Socket], apps: &[App]) -> Result<String, String> {
    for look in looks {
        if let Some(missed) = own.iter().find(|socket| !look.sockets.contains(socket)) {
            return Err(format!(
                "a list of sockets misses {missed}, so it proves nothing"
            ));
        }
        let has_this = |list: &[Process]| list.iter().any(|found| found.id == process::id());
        if !has_this(&look.processes) || !has_this(&look.again) {
            return Err("a list of processes misses this test, so it proves nothing".to_owned());
        }
    }
    let sockets: BTreeSet<&Socket> = looks.iter().flat_map(|look| &look.sockets).collect();
    let mut new: BTreeSet<&Process> = looks.iter().flat_map(Look::known).collect();
    let named: BTreeSet<u32> = new.iter().map(|process| process.id).collect();
    // What was there before the app does not belong to it, whatever its parent was.
    for old in looks.first().into_iter().flat_map(Look::known) {
        new.remove(old);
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
        let list: Vec<String> = seen
            .iter()
            .map(|(id, names)| format!("{id} {}", names.join(" | ")))
            .collect();
        let list = format!("\n  {}: {}", app.name, list.join(", "));
        if app.window && !WEB_VIEWS.iter().any(|name| list.contains(name)) {
            return Err(format!(
                "no web view is among the processes of `{}`, so this proves nothing:{list}",
                app.name
            ));
        }
        said.push_str(&list);
    }
    if let Some(socket) = sockets.iter().find(|socket| !named.contains(&socket.id)) {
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
    use crate::tests::Temp;
    #[cfg(unix)]
    use std::{cell::Cell, rc::Rc, time::Duration};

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
        let lsof = "p770\nR1\ncrapportd\nf12\nPTCP\nn*:56931\nf14\nPUDP\nn*:*\n\
                    p92269\nR92263\nca b\nf4\nPTCP\n\
                    n127.0.0.1:51115->127.0.0.1:51114\nf6\nPUDP\nn[::1]:3283\n";
        // This list also says whose processes they are, which a list of processes can miss.
        let owners = vec![process(770, 1, "rapportd"), process(92269, 92263, "a b")];
        let sockets = vec![
            socket("tcp", 770, "*:56931"),
            socket("udp", 770, "*:*"),
            socket("tcp", 92269, "127.0.0.1:51115->127.0.0.1:51114"),
            socket("udp", 92269, "[::1]:3283"),
        ];
        assert_eq!(from_lsof(lsof), (owners, sockets));
        let ss = "\
udp   UNCONN 0      0          127.0.0.53%lo:53         0.0.0.0:*    users:((\"a b\",pid=5,fd=13))
udp   UNCONN 0      0               0.0.0.0:123        0.0.0.0:*
tcp   LISTEN 0      4096              [::1]:631           [::]:*    users:((\"c\",pid=7,fd=3),(\"d\",pid=8,fd=3))
tcp   SYN-SENT 0    1              10.0.0.4:40022     192.0.2.1:443  users:((\"e\",pid=9,fd=4))
tcp   TIME-WAIT 0   0              10.0.0.4:40023     192.0.2.1:443
";
        assert_eq!(
            from_ss(ss).1,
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
            from_netstat(netstat).1,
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
            let sockets = format!("p8\r\nR{id}\r\ncb\r\nPTCP\r\nn*:{id}\r\n");
            format!(
                "{id} 1 {name}\r\n== sockets\r\n{sockets}== again\r\n{id} 2 {name}\r\n== look\r\n"
            )
        };
        let half = "9 1 half\n== sockets\np9\n== again\n9 1 half\n";
        let text = format!("{}{}{half}", look(5), look(6));
        let found = looks(&text, from_lsof);
        assert_eq!(found.len(), 2);
        for (look, id) in found.iter().zip([5, 6]) {
            assert_eq!(look.processes, [process(id, 1, name)]);
            assert_eq!(look.sockets, [socket("tcp", 8, &format!("*:{id}"))]);
            assert_eq!(look.again, [process(8, id, "b"), process(id, 2, name)]);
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
            assert_eq!(look.processes, [process(id, 1, "a")]);
            assert_eq!(look.sockets, [socket("udp", 7, "*:1")]);
            assert_eq!(look.again, [process(id + 1, 1, "a")]);
        }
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
            sockets.push(socket("tcp", 0, "10.0.0.4:6->192.0.2.1:443"));
            let again = vec![
                process(process::id(), 1, "xtask"),
                // Older than the app too, but it began after the first list.
                process(31, 100, WEB_VIEW),
            ];
            Look {
                processes,
                sockets,
                again,
            }
        };
        vec![
            look(vec![]),
            look(vec![app(), web_view("intellect-v2")]),
            look(vec![app(), web_view(WEB_VIEW)]),
            look(vec![app()]),
        ]
    }

    fn remove_web_view(looks: &mut [Look]) {
        for look in looks {
            look.processes.retain(|process| process.id != 101);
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
             start-100: 100 intellect-v2, 101 {WEB_VIEW} | intellect-v2\n  start-300: "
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
                looks[1].processes.extend(more);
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
        looks[1].processes.push(second);
        looks[1].sockets.push(socket("udp", 200, "*:*"));
        let said = "`start-200` holds a network socket: udp *:* of process 200 (intellect-v2)";
        let judged = judged(&looks, &[(100, true), (200, false)]);
        assert_eq!(judged, Err(said.to_owned()));
    }

    #[test]
    fn t_sec_002_a_new_web_view_of_another_app_is_not_taken_for_ours() {
        let mut looks = seen();
        looks[1].processes.push(process(40, 1, WEB_VIEW));
        looks[1].processes.push(process(40, 39, WEB_VIEW));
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
        for name in [
            "com.apple.WebKit.GPU.B71E7FA1-52AB-4979-93D9-BBE099B8AE7F",
            "WebKitNetworkPr",
            "msedgewebview2.exe",
        ] {
            let mut looks = seen();
            remove_web_view(&mut looks);
            looks[1].processes.push(process(101, 100, name));
            assert!(judged(&looks, &[(100, true)]).is_ok(), "{name}");
        }
    }

    #[test]
    fn t_sec_002_a_look_that_misses_what_is_there_proves_nothing() {
        for at in 0..4 {
            let lists: [fn(&mut Look) -> &mut Vec<Process>; 2] =
                [|look| &mut look.processes, |look| &mut look.again];
            for list in lists {
                let mut looks = seen();
                list(&mut looks[at]).retain(|found| found.id != process::id());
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

    #[test]
    fn t_sec_002_a_socket_whose_process_is_in_no_list_may_be_of_the_app() {
        let mut looks = seen();
        let address = "10.0.0.4:7->192.0.2.1:443";
        looks[1].sockets.push(socket("tcp", 555, address));
        let refused = judged(&looks, &[(100, true)]).unwrap_err();
        let said = format!("has the owner of tcp {address} of process 555,");
        assert!(refused.contains(&said), "{refused}");
        // A process that began between the two lists is known from the second one.
        looks[1].again.push(process(555, 1, "another"));
        assert!(judged(&looks, &[(100, true)]).is_ok());
        looks[1].again.push(process(555, 101, "ours"));
        let refused = judged(&looks, &[(100, true)]).unwrap_err();
        assert!(refused.contains(" of process 555 ("), "{refused}");
    }
}

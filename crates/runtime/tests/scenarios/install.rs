//! The whole engine as its host runs it, for the scenarios that go through the sign-in and a played
//! day (104, 107): a data folder, the secret store of the computer and a clock that outlive each
//! process. Every call goes through `dispatch`, as the bridge of the app sends it.
use api::ops::session::Secret;
use intellect_core::event::Record;
use intellect_core::id::{PayloadHash, SeededIds};
use intellect_core::time::{Clock, MonoNs, TsNs, VirtualClock};
use runtime::engine::{Engine, InstanceLock, Starting};
use runtime::owner::store::{SecretStore, StoreError, owner_item};
use runtime::player::Restart;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use std::{env, fs, process, thread};
use storage::paths::DataDir;
use storage::read::Reader;
pub const PASSWORD: &str = "correct horse battery";
pub const SECOND: i64 = 1_000_000_000;
/// 2026-01-01 00:00 UTC, the 31st of December at 19:00 in New York.
const NOW: i64 = 1_767_225_600_000_000_000;
/// The venue of a run answers after a quarter of a second, and its core looks at each tenth.
const ANSWERED: i64 = 300_000_000;
const FEEDS: &str = r#"{"op":"market.feed_health","request":{}}"#;
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
/// How a write of the store ends.
#[derive(Clone, Copy, Debug, Default)]
pub enum Ends {
    #[default]
    Well,
    /// Nothing is stored.
    Fails(StoreError),
    /// The item is stored all the same.
    StoresAndFails(StoreError),
    /// It gives no answer, and the item is stored when the test says so.
    StoresLater,
}
/// The secret store of the computer, which can fail, hang and show what it holds.
#[derive(Default)]
pub struct Store {
    items: Mutex<BTreeMap<String, String>>,
    /// The answer to every call.
    fault: Mutex<Option<StoreError>>,
    ends: Mutex<Ends>,
    /// What the store has taken and does not show yet.
    taken: Mutex<Vec<(String, String)>>,
    /// Whoever has it holds up every call from its beginning on.
    pub turn: Mutex<()>,
    /// Whether the engine waits for a moment only.
    is_impatient: AtomicBool,
    pub writes: AtomicUsize,
}
impl Store {
    pub fn fails(&self, fault: Option<StoreError>) {
        *locked(&self.fault) = fault;
    }
    pub fn writes_end(&self, ends: Ends) {
        *locked(&self.ends) = ends;
    }
    pub fn is_impatient(&self, is_impatient: bool) {
        self.is_impatient.store(is_impatient, Ordering::SeqCst);
    }
    /// The first of what was taken arrives.
    pub fn arrives(&self) {
        let item = locked(&self.taken).remove(0);
        locked(&self.items).extend([item]);
    }
    /// What was taken never arrives.
    pub fn loses_what_it_took(&self) {
        locked(&self.taken).clear();
    }
    pub fn items(&self) -> BTreeMap<String, String> {
        locked(&self.items).clone()
    }
    pub fn keeps(&self, items: BTreeMap<String, String>) {
        *locked(&self.items) = items;
    }
    fn put(&self, name: &str, item: &Secret) -> Result<(), StoreError> {
        let item = (name.to_owned(), item.text().to_owned());
        match *locked(&self.ends) {
            Ends::Fails(error) => return Err(error),
            Ends::StoresAndFails(error) => {
                locked(&self.items).extend([item]);
                return Err(error);
            }
            Ends::StoresLater => {
                locked(&self.taken).push(item);
                return Err(StoreError::NoAnswer);
            }
            Ends::Well => {}
        }
        if let Some(error) = *locked(&self.fault) {
            return Err(error);
        }
        locked(&self.items).extend([item]);
        Ok(())
    }
}
impl SecretStore for Store {
    fn read(&self, name: &str) -> Result<Option<Secret>, StoreError> {
        let _turn = locked(&self.turn);
        if let Some(error) = *locked(&self.fault) {
            return Err(error);
        }
        Ok(locked(&self.items).get(name).cloned().map(Secret::new))
    }
    fn write(&self, name: &str, item: &Secret) -> Result<(), StoreError> {
        let _turn = locked(&self.turn);
        self.writes.fetch_add(1, Ordering::SeqCst);
        self.put(name, item)
    }
    fn patience(&self) -> Duration {
        match self.is_impatient.load(Ordering::SeqCst) {
            true => Duration::from_millis(100),
            false => Duration::from_secs(60),
        }
    }
    fn patience_with_a_person(&self) -> Duration {
        self.patience()
    }
}
/// A data folder under the temporary folder of the system, removed at the end.
pub struct Folder(pub DataDir);
impl Folder {
    pub fn new(name: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("intellect-scenario-{}-{name}-{next}", process::id());
        let path = env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        Self(DataDir::open(Some(&path)).unwrap())
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.path());
    }
}
/// Every file of a folder and its subfolders, but those that SQLite and the lock change by opening.
pub fn content(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if !path.ends_with("instance.lock") && !path.ends_with("intellect.db-shm") {
                files.insert(path.clone(), fs::read(path).unwrap());
            }
        }
    }
    files
}
/// Until this holds, for at most a minute.
#[track_caller]
pub fn until(holds: impl Fn() -> bool) {
    for _ in 0..6_000 {
        if holds() {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("it never came");
}
pub fn code(answer: &Value) -> &str {
    answer["reason_code"].as_str().unwrap_or_default()
}
#[track_caller]
pub fn refused(answer: &Value, code: &str, evidence: Value) {
    assert_eq!(answer["reason_code"], code, "{answer}");
    assert_eq!(answer["evidence"], evidence, "{answer}");
}
#[track_caller]
pub fn wrong(answer: &Value, in_a_row: i64) {
    refused(
        answer,
        "SIGN_IN_REFUSED",
        json!({"wrong_in_a_row": in_a_row}),
    );
}
/// The recovery code of an answer that must have one.
#[track_caller]
pub fn offered(answer: &Value) -> String {
    let code = answer["recovery_code"].as_str();
    code.unwrap_or_else(|| panic!("no code: {answer}"))
        .to_owned()
}
/// The engine of one data folder on one computer, started and ended as its host does it.
pub struct Install {
    /// Before the folder, so that its files are closed when they are removed.
    pub engine: Engine,
    pub folder: Folder,
    pub store: Arc<Store>,
    pub clock: Arc<VirtualClock>,
    starts: u64,
    /// The number of the last command.
    pub last: u32,
    /// How far a played day is, since 09:29:00 in New York, and whether it goes on.
    day: i64,
    plays: bool,
}
impl Install {
    /// A first run on this computer.
    pub fn new(name: &str, store: Arc<Store>) -> Self {
        let (folder, clock) = (
            Folder::new(name),
            Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5))),
        );
        let engine = begin(&folder, &store, &clock, 1, Restart::Normal);
        Self {
            engine,
            folder,
            store,
            clock,
            starts: 1,
            last: 0,
            day: 0,
            plays: false,
        }
    }
    /// The process ends, and the next one starts as its host starts it.
    pub fn follow(&mut self, restart: Restart) {
        // The next process removes the folders of the runs, and Windows removes none in which a
        // file is open. A process that has ended has none open.
        let open = open_in_runs(self.folder.0.path());
        assert!(open.is_empty(), "the process before has open: {open:?}");
        self.starts += 1;
        let next = begin(&self.folder, &self.store, &self.clock, self.starts, restart);
        drop(std::mem::replace(&mut self.engine, next));
        (self.day, self.plays) = (0, false);
    }
    /// The app is quit and opened again.
    pub fn restart(&mut self) {
        // The error is that of a journal that the test has stopped.
        let _ = self.engine.shutdown();
        self.follow(Restart::Normal);
    }
    pub fn send(&mut self, op: &str, body: Value) -> Value {
        self.last += 1;
        self.resend(op, body)
    }
    /// The last command once more, with the same key.
    pub fn resend(&self, op: &str, body: Value) -> Value {
        let n = self.last;
        let id = format!("019b76da-a87b-7f5a-875c-{n:012x}");
        let envelope =
            json!({"command_id": id, "idempotency_key": format!("{n:064x}"), "body": body});
        self.ask(op, envelope)
    }
    pub fn ask(&self, op: &str, request: Value) -> Value {
        let line = json!({"op": op, "request": request}).to_string();
        serde_json::from_str(&self.engine.dispatch(&line).unwrap()).unwrap()
    }
    pub fn accepted(&self) -> Value {
        json!({"command_id": format!("019b76da-a87b-7f5a-875c-{:012x}", self.last)})
    }
    pub fn create(&mut self, password: &str) -> Value {
        self.send(
            "owner.create",
            json!({"password": password, "password_again": password}),
        )
    }
    pub fn login(&mut self, password: &str) -> Value {
        self.send("session.login", json!({"password": password}))
    }
    pub fn logout(&mut self) {
        assert_eq!(self.send("session.logout", json!({})), self.accepted());
    }
    pub fn confirm(&mut self, code: &str) -> Value {
        self.send(
            "owner.confirm_recovery_code",
            json!({"recovery_code": code}),
        )
    }
    pub fn set_password(&mut self, old: &str, new: &str) -> Value {
        let body = json!({"password": new, "password_again": new, "reauth": {"password": old}});
        self.send("owner.set_password", body)
    }
    pub fn recover(&mut self, code: &str, new: &str) -> Value {
        let body = json!({"recovery_code": code, "password": new, "password_again": new});
        self.send("owner.recover", body)
    }
    pub fn new_code(&mut self, password: &str) -> Value {
        self.send(
            "owner.new_recovery_code",
            json!({"reauth": {"password": password}}),
        )
    }
    /// Whether this password opens a session. A wrong one counts.
    pub fn opens(&mut self, password: &str) -> bool {
        let answer = self.login(password);
        assert!(
            answer["reason_code"].is_null() || code(&answer) == "SIGN_IN_REFUSED",
            "{answer}"
        );
        answer["reason_code"].is_null()
    }
    pub fn status(&self) -> Value {
        self.ask("system.status", json!({}))
    }
    pub fn owner(&self) -> Value {
        self.status()["owner"].take()
    }
    /// Whether a session is open: a locked app may not read a section of the settings.
    pub fn is_open(&self) -> bool {
        let section = self.ask("config.section", json!({"section": "Updates & Backups"}));
        code(&section) != "NOT_LOGGED_IN"
    }
    /// The record that command `n` has made, if it has.
    pub fn record_of(&self, n: u32) -> Option<Record> {
        let key = format!("{n:064x}").parse().unwrap();
        let found = Reader::open(&self.folder.0)
            .unwrap()
            .record_by_key(&key)
            .unwrap();
        found.map(|(_, record)| record)
    }
    /// The name of the owner's item in the store.
    pub fn item_name(&self) -> String {
        let install_id = Reader::open(&self.folder.0)
            .unwrap()
            .owner()
            .unwrap()
            .unwrap();
        owner_item(&install_id)
    }
    /// Both clocks move on, and a day that plays goes on with them.
    pub fn wait(&mut self, ns: i64) {
        let (ts, mono) = (self.clock.ts_ns().0, self.clock.mono_ns().0);
        self.clock.set(TsNs(ts + ns), MonoNs(mono + ns));
        if self.plays {
            self.day += ns;
            // A call to the market plays the day up to now.
            self.engine.dispatch(FEEDS).unwrap();
        }
    }
    // A played day.
    /// A LOAD or a LEAVE, or a Quit, that the owner confirms when the engine asks (19 §4).
    pub fn confirmed(&mut self, op: &str, body: Value) {
        let asked = self.send(op, body.clone());
        let mut body = body;
        if code(&asked) == "STOP_NEEDS_CONFIRMATION" {
            body["token"] = asked["evidence"]["token"].clone();
            let done = self.send(op, body);
            assert_eq!(done, self.accepted());
        } else {
            assert_eq!(asked, self.accepted());
        }
        assert!(self.engine.waits_for_stop());
    }
    /// The owner loads the sample day, and the process ends for the one that plays it.
    pub fn asks_to_load(&mut self) -> Restart {
        self.confirmed("player.control", the_load());
        let restart = self.engine.shutdown_for_restart();
        assert!(matches!(restart, Restart::Load(_)), "{restart:?}");
        restart
    }
    /// The same, and the next process plays it. Nobody is signed in there.
    pub fn loads(&mut self) {
        let restart = self.asks_to_load();
        self.follow(restart);
    }
    pub fn control(&mut self, action: &str) -> Value {
        self.send("player.control", json!({"action": action}))
    }
    pub fn plays(&mut self) {
        assert_eq!(self.control("PLAY"), self.accepted());
        self.plays = true;
    }
    /// The played day goes on to this time of New York, by steps of a tenth of a second at the end,
    /// so that the venue of the run answers.
    pub fn plays_to(&mut self, (hour, minute, second): (i64, i64, i64)) {
        let at = ((hour * 60 + minute - (9 * 60 + 29)) * 60 + second) * SECOND;
        assert!(at >= self.day && self.plays);
        self.wait(at - self.day - ANSWERED);
        for _ in 0..3 {
            self.wait(ANSWERED / 3);
        }
    }
    /// The folder of the run that plays on this data folder, if there is one.
    pub fn run(&self) -> Option<DataDir> {
        let name = run_name(self.folder.0.path());
        let entries = fs::read_dir(env::temp_dir()).unwrap();
        let mut paths = entries.map(|entry| entry.unwrap().path());
        let is_it = |path: &PathBuf| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(&name)
        };
        paths
            .find(is_it)
            .map(|path| DataDir::open(Some(&path)).unwrap())
    }
    /// What the run holds, as the Positions page lists it.
    pub fn positions(&self) -> Vec<Value> {
        let list = self.ask("positions.list", json!({}));
        list["positions"]
            .as_array()
            .unwrap_or_else(|| panic!("{list}"))
            .clone()
    }
    /// The owner signs in to the run, plays it, and buys this at the limit at 12:01. Gives the folder of
    /// the run and the trade.
    pub fn holds(&mut self, contract: &str, limit: &str) -> (DataDir, Value) {
        let run = self.run().expect("the run has a folder");
        assert_eq!(self.login(PASSWORD), self.accepted());
        self.plays();
        self.plays_to((12, 1, 0));
        let trade_id = self.buys(contract, 1, limit)["trade_id"].clone();
        // The venue of the run answers on its time.
        self.wait(SECOND);
        until(|| {
            let positions = self.positions();
            positions.iter().any(|it| it["trade_id"] == trade_id)
        });
        (run, trade_id)
    }
    /// A buy of the owner's ticket at the limit, checked first, without a target.
    pub fn buys(&mut self, contract: &str, qty: u32, limit: &str) -> Value {
        let ticket = json!({"account": "sim:paper:RUN1", "contract": contract, "side": "BUY",
            "qty": qty.to_string(), "type": "LMT", "limit_px": limit,
            "target": {"enabled": false, "pct": "0.25"}});
        let check = self.send("orders.preflight", ticket.clone());
        assert_eq!(check["can_submit"], true, "{check}");
        let mut order = ticket;
        order["preflight_token"] = check["token"].clone();
        let placed = self.send("orders.place", order);
        assert!(placed["order_id"].is_string(), "{placed}");
        placed
    }
}
/// The LOAD of the sample day, with a capital for orders by hand beside its trade.
pub fn the_load() -> Value {
    json!({"action": "LOAD", "session": "sample-day", "start_capital": "200000", "runs": "SHIPPED",
        "token": null})
}
/// What the folders of the runs on this data folder begin with.
fn run_name(data: &Path) -> String {
    let hash = PayloadHash::of(data.as_os_str().as_encoded_bytes());
    let hash = hash.as_bytes().iter().map(|byte| format!("{byte:02x}"));
    format!("intellect-run-{}", hash.collect::<String>())
}
/// The files in the folders of the runs on this data folder that this process has open. Linux tells
/// it under `/proc/self/fd`; elsewhere none are found.
fn open_in_runs(data: &Path) -> Vec<PathBuf> {
    let Ok(open) = fs::read_dir("/proc/self/fd") else {
        return Vec::new();
    };
    let name = run_name(data);
    let files = open.filter_map(|entry| fs::read_link(entry.ok()?.path()).ok());
    files
        .filter(|file| file.to_string_lossy().contains(&name))
        .collect()
}
fn begin(
    folder: &Folder,
    store: &Arc<Store>,
    clock: &Arc<VirtualClock>,
    seed: u64,
    restart: Restart,
) -> Engine {
    let lock = InstanceLock::take(&folder.0).unwrap();
    let (starting, ids) = (Starting::default(), Box::new(SeededIds::new(seed)));
    let (clock, store) = (Arc::clone(clock), Arc::clone(store));
    Engine::start_locked(lock, &starting, &folder.0, clock, ids, store, restart).unwrap()
}

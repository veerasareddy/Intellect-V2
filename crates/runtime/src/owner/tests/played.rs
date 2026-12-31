//! The sign-in while a session is played. It is that of the owner, on the item of the owner, and
//! the way out of the session needs neither (33 §5, point 4).

use super::changes::NEW;
use super::unknown::assert_unknown;
use super::*;
use crate::engine::{DataDir, InstanceLock, Starting};
use crate::market_loop::tests::folders;
use crate::player::Restart;
use std::sync::mpsc::channel;

impl Install {
    /// The owner is asked first, because the calendar does not know this day, and confirms (19 §4).
    fn confirm_end(&mut self, mut body: Value) {
        let mut asked = self.send("player.control", body.clone());
        body["token"] = asked["evidence"]["token"].take();
        assert!(body["token"].is_string(), "{asked}");
        assert_eq!(self.send("player.control", body), self.accepted());
    }

    /// Ends the engine for the LOAD or the LEAVE that it was asked for, and starts the next one as
    /// its host does.
    fn follow(&mut self) -> Restart {
        assert!(self.engine.waits_for_stop() && self.engine.restart_asked());
        let restart = self.engine.shutdown_for_restart();
        let lock = InstanceLock::take(&self.temp.0).unwrap();
        let (starting, ids) = (Starting::of(None), Box::new(SeededIds::new(7)));
        let (clock, store) = (self.clock.clone(), self.store.clone());
        let next = restart.clone();
        self.engine =
            Engine::start_locked(lock, &starting, &self.temp.0, clock, ids, store, next).unwrap();
        restart
    }

    /// The next engine plays the sample day, and nobody is signed in.
    fn play(&mut self) {
        let load = json!({"action": "LOAD", "session": "sample-day", "start_capital": "25000",
            "runs": "SHIPPED"});
        self.confirm_end(load);
        assert!(matches!(self.follow(), Restart::Load(_)));
        assert_eq!(folders(self.temp.0.path()).len(), 1);
    }

    /// From the card of the sign-in, without a password.
    fn leave(&mut self) {
        assert!(!self.is_open());
        self.confirm_end(json!({"action": "LEAVE"}));
        assert_eq!(self.follow(), Restart::Normal);
        assert_eq!(folders(self.temp.0.path()).len(), 0);
    }
}

/// How often the journal of this folder says that the password was set with the code.
fn recoveries(dir: &DataDir) -> usize {
    let records = Reader::open(dir).unwrap().records_after(0).unwrap();
    let recovered = Event::OwnerProfileChanged(OwnerProfileChanged::Recovered);
    let found = records.iter().filter(|(_, it)| it.event == recovered);
    found.count()
}

/// Also with a sign-in that waits for the store at that moment.
#[test]
fn t_api_140_a_locked_app_leaves_a_session_while_the_store_hangs() {
    let (mut install, _) = Install::with_owner("leave-hangs");
    let store = Arc::clone(&install.store);
    let turn = store.turn.lock().unwrap();
    install.play();
    let engine = &install.engine;
    let left = thread::scope(|scope| {
        let login = command(60, "session.login", json!({"password": PASSWORD}));
        // It has no answer once the engine has ended.
        let entry = scope.spawn(move || engine.dispatch(&login).is_err());
        thread::sleep(Duration::from_millis(100));
        let (done, left) = channel();
        scope.spawn(move || {
            let leave = |n, token: Value| {
                let body = json!({"action": "LEAVE", "token": token});
                send(engine, &command(n, "player.control", body))
            };
            let asked = leave(62, Value::Null);
            let answer = leave(61, asked["evidence"]["token"].clone());
            let is_over = engine.waits_for_stop();
            let _ = done.send((answer, is_over, engine.shutdown_for_restart()));
        });
        let left = left.recv_timeout(Duration::from_secs(30));
        let waits = !entry.is_finished();
        // Before the checks: a thread that waits for the store would keep a failed test open.
        drop(turn);
        assert!(waits && entry.join().unwrap());
        left
    });
    let done = json!({"command_id": id(61)});
    assert_eq!(left, Ok((done, true, Restart::Normal)));
    assert_eq!(folders(install.temp.0.path()).len(), 0);
    install.follow();
    offered(&install.login(PASSWORD));
}

/// The change was unknown when the day was loaded. The run knows only what the item held at its
/// start, and the way out needs no answer to that.
#[test]
fn t_api_140_a_locked_app_leaves_a_session_that_was_loaded_while_a_change_was_unknown() {
    let (mut install, _) = Install::with_code("leave-unknown");
    install.store.writes_end(Ends::StoresLater);
    assert_unknown(&install.set_password(PASSWORD, NEW));
    install.play();
    assert!(install.opens(PASSWORD));
    install.logout();
    install.store.arrives();
    install.leave();
    assert!(!install.opens(PASSWORD) && install.opens(NEW));
}

/// The run asks for the owner's own item. It makes none, changes none, offers no code that nobody
/// could confirm there, and what it finds missing in the history is left for the owner's engine.
#[test]
fn t_api_140_a_played_session_has_no_item_of_its_own_and_records_nothing_of_the_owner() {
    let (mut install, _) = Install::with_code("played-item");
    // The code was used, and a stop has lost the record of it.
    let name = owner_item(&install.install_id());
    let mut item = install.item();
    item["recovery_code"] = Value::Null;
    let mut items = install.store.items.lock().unwrap();
    items.insert(name.clone(), item.to_string());
    drop(items);
    let before = install.store.items();
    assert_eq!(before.keys().collect::<Vec<_>>(), [name.as_str(), MARKER]);
    let writes = install.store.writes.load(Ordering::SeqCst);

    install.play();
    // While it is played the set-up list is not due (ADR-0063).
    let played = json!({"state": "PRESENT", "earlier_install": false, "setup_due": false});
    assert_eq!(install.owner(), played);
    assert_wrong(&install.login(NEW), 1);
    assert_eq!(install.login(PASSWORD), install.accepted());
    let run = folders(install.temp.0.path()).remove(0);
    let run = DataDir::open(Some(&run)).unwrap();
    assert_eq!((recoveries(&run), recoveries(&install.temp.0)), (0, 0));
    install.logout();
    install.leave();
    assert_eq!(install.store.items(), before);
    assert_eq!(install.store.writes.load(Ordering::SeqCst), writes);

    offered(&install.login(PASSWORD));
    assert_eq!(recoveries(&install.temp.0), 1);
}

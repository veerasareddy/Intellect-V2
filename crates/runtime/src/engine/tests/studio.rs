//! The Studio inside the engine: what it may do in a halt, and the password of a restore.

use super::*;
use crate::definitions::tests::applied;
use crate::owner::store::{SecretStore, StoreError};
use api::ops::session::{Reauth, Secret};
use intellect_core::trading_types::HaltCause;
use std::sync::Mutex;
use std::sync::mpsc::Sender;

const PASSWORD: &str = "correct horse battery";
/// The stored session has SPX, so this one has a preview.
const SCANNER: &str = "spx_oss_call_2m";
const LEDGER: HaltCause = HaltCause::LedgerUnbalancedEntries;

fn made(engine: &Engine, n: u32) -> String {
    let create = command(n, "studio.create", json!({"template": SCANNER}));
    send(engine, &create)["id"].as_str().unwrap().to_owned()
}

/// Makes a scanner that this command can be done on, and gives the body of the command.
pub(super) fn ready(engine: &Engine, n: u32, operation: &str) -> Value {
    let n = 10_000 + 10 * n;
    let id = made(engine, n);
    let does = |place, operation: &str, body| {
        let done = send(engine, &command(n + place, operation, body));
        assert_eq!(done, json!({"command_id": super::id(n + place)}));
    };
    let one = json!({"id": id});
    let applied = || drop(applied(engine, n + 1, &id).unwrap());
    let body = || send(engine, &call("studio.definition", one.clone()))["body"].take();
    let version = json!({"id": id, "version": 2});
    match operation {
        "studio.create" => json!({"kind": "SCANNER", "name": "Mine"}),
        "studio.duplicate" | "studio.archive" | "studio.preview" => one,
        "studio.apply" => {
            let shown = send(engine, &command(n + 1, "studio.preview", one.clone()));
            json!({"id": id, "draft_hash": shown["draft_hash"], "base_version": null})
        }
        "studio.save_draft" => json!({"id": id, "base_version": null, "body": body()}),
        "studio.rename" => json!({"id": id, "name": "Mine"}),
        "studio.validate" => json!({"id": id, "draft_version": 1}),
        "studio.discard_draft" => {
            applied();
            let draft = json!({"id": id, "base_version": 2, "body": body()});
            does(2, "studio.save_draft", draft);
            one
        }
        "studio.pause" => {
            applied();
            version
        }
        "studio.resume" => {
            applied();
            does(2, "studio.pause", version.clone());
            version
        }
        "studio.restore" => {
            does(1, "studio.archive", one);
            json!({"id": id, "reauth": {"password": PASSWORD}})
        }
        other => panic!("`{other}` is not tried here"),
    }
}

fn state(engine: &Engine, id: &str) -> Value {
    send(engine, &call("studio.definition", json!({"id": id})))["state"].take()
}

/// 16 §7. An apply and a resume bring something into the plan, as a config apply does. Everything
/// else takes from it or leaves it.
#[test]
fn t_saf_001_in_a_halt_the_studio_does_everything_but_an_apply_and_a_resume() {
    let temp = Temp::new("halted-studio");
    let engine = temp.start();
    create_owner(&engine, 0);
    let commands = OPERATIONS
        .iter()
        .filter(|one| one.kind == api::ops::Kind::Command && one.name.starts_with("studio."));
    let mut refused = Vec::new();
    for (n, operation) in (1..).zip(commands) {
        let body = ready(&engine, n, operation.name);
        engine.modes.halt(LEDGER);
        let answer = send(&engine, &command(n, operation.name, body.clone()));
        if answer["command_id"] == id(n) {
            engine.modes.healthy(LEDGER);
        } else {
            assert_eq!(answer["reason_code"], "HALTED_RESUME_REQUIRED");
            let evidence = json!({"halt_reason": "ledger_unbalanced_entries"});
            assert_eq!(answer["evidence"], evidence);
            let scanner = body["id"].as_str().unwrap();
            let before = match operation.name {
                "studio.apply" => "DRAFT",
                _ => "PAUSED",
            };
            assert_eq!(state(&engine, scanner), before);
            refused.push(operation.name);
            engine.modes.healthy(LEDGER);
        }
        let end = json!({"reauth": {"password": PASSWORD}});
        let ended = send(&engine, &command(1_000 + n, "safety.resume", end));
        assert_eq!(ended, json!({"command_id": id(1_000 + n)}));
        // The first answer stays, and a new command after the halt is done.
        let again = send(&engine, &command(n, operation.name, body.clone()));
        assert_eq!(again, answer);
        if refused.contains(&operation.name) {
            let new = send(&engine, &command(2_000 + n, operation.name, body.clone()));
            assert_eq!(new, json!({"command_id": id(2_000 + n)}));
            assert_eq!(state(&engine, body["id"].as_str().unwrap()), "ACTIVE");
        }
    }
    assert_eq!(refused, ["studio.apply", "studio.resume"]);
}

fn password() -> Option<Reauth> {
    let password = Secret::new(PASSWORD.to_owned());
    Some(Reauth { password })
}

/// When the question comes the definition is not archived, so nobody is asked for the password. Then
/// another page archives it, before the restore itself is done.
#[test]
fn a_password_that_was_not_asked_for_confirms_nothing() {
    let temp = Temp::new("not-asked");
    let engine = temp.start();
    create_owner(&engine, 0);
    for (n, given) in (1..).zip([None, password()]) {
        let (id, n) = (made(&engine, 10 * n), 10 * n);
        let is_asked = || {
            let (key, one) = (IdempotencyKey::of(b"restore"), id.clone());
            let asks = move |core: &mut Core| core.studio.definitions.asks_for_password(&key, &one);
            let asks = engine.core.ask(asks);
            let archive = command(n + 1, "studio.archive", json!({"id": id}));
            send(&engine, &archive);
            asks
        };
        let restore = json!({
            "command_id": super::id(n + 2), "idempotency_key": format!("{:064x}", n + 2),
            "body": {"id": id},
        });
        let restore = CommandEnvelope::<StudioRestore>::read(restore).unwrap();
        let done = engine
            .owner
            .confirmed("studio.restore", given, is_asked, |confirmed| {
                on_the_definitions(&engine, |own| Ok(own.restore(restore, confirmed)))
            });
        assert_eq!(done.unwrap().unwrap_err().code, ReasonCode::ReauthRequired);
        assert_eq!(state(&engine, &id), "ARCHIVED");
    }
}

/// Entries that come at the same time are counted one after the other, so none may begin before the
/// command of the one before it has ended. One without a password is no entry and holds up nobody.
#[test]
fn no_other_entry_begins_while_a_confirmed_command_runs() {
    let temp = Temp::new("one-at-a-time");
    let engine = temp.start();
    create_owner(&engine, 0);
    let wrong = || {
        let password = Secret::new("wrong".to_owned());
        Some(Reauth { password })
    };
    // The thread that watches the store has the lock for a moment after an entry, so one look says
    // nothing.
    let is_held = || {
        (0..100).all(|_| {
            thread::sleep(Duration::from_millis(1));
            engine.owner.is_busy()
        })
    };
    for (given, is_confirmed, is_entry) in [
        (password(), true, true),
        (wrong(), false, true),
        (None, false, false),
    ] {
        let then = |confirmed: Result<(), Reason>| Ok((confirmed.is_ok(), is_held()));
        let seen = engine
            .owner
            .confirmed("studio.restore", given, || Ok(true), then);
        assert_eq!(seen.unwrap(), (is_confirmed, is_entry));
    }
    assert!(!is_held());
}

/// A store that takes so long that the session ends meanwhile. It is asked once at the start, and
/// has nothing to say then.
struct Slow {
    items: Arc<MemoryStore>,
    clock: Mutex<Option<Arc<VirtualClock>>>,
    asked: Sender<()>,
}

impl SecretStore for Slow {
    fn read(&self, name: &str) -> Result<Option<Secret>, StoreError> {
        let clock = self.clock.lock().unwrap();
        self.asked.send(()).unwrap();
        let clock = clock.as_ref().ok_or(StoreError::Locked)?;
        clock.set(TsNs(NOW + 2 * HOURS_12), MonoNs(5 + 2 * HOURS_12));
        self.items.read(name)
    }

    fn write(&self, name: &str, item: &Secret) -> Result<(), StoreError> {
        self.items.write(name, item)
    }
}

#[test]
fn a_restore_is_refused_when_the_session_ends_during_the_check_of_the_password() {
    let temp = Temp::new("slow-password");
    let items = Arc::new(MemoryStore::default());
    let (time, store) = (clock(), Arc::clone(&items));
    let start = |store: Arc<dyn SecretStore>, seed| {
        let ids = Box::new(SeededIds::new(seed));
        let engine = Engine::start_as(None, &temp.0, time.clone(), ids, store).unwrap();
        open_session(&engine);
        engine
    };
    let engine = start(store, 7);
    create_owner(&engine, 0);
    let restore = ready(&engine, 1, "studio.restore");
    engine.shutdown().unwrap();

    let (asked, was_asked) = channel();
    let slow = Arc::new(Slow {
        items,
        clock: Mutex::default(),
        asked,
    });
    let engine = start(Arc::clone(&slow) as _, 8);
    was_asked.recv_timeout(LIMIT).unwrap();
    *slow.clock.lock().unwrap() = Some(time.clone());
    let refused = send(&engine, &command(1, "studio.restore", restore.clone()));
    assert_eq!(refused, not_logged_in("studio.restore"));
    open_session(&engine);
    assert_eq!(state(&engine, restore["id"].as_str().unwrap()), "ARCHIVED");
    let done = send(&engine, &command(1, "studio.restore", restore));
    assert_eq!(done, json!({"command_id": id(1)}));
}

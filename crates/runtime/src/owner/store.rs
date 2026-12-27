//! Where the owner's item is kept (21 §2).

use api::envelope::{Refusal, canonical_text};
use api::ops::session::Secret;
use intellect_core::id::InstallId;
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

/// The one item without an install id. It says that an owner was once created on this computer.
pub const MARKER: &str = "com.intellect.v2.marker";

/// The item that Doctor writes, reads and deletes. It holds no secret.
const TEST_ITEM: &str = "com.intellect.v2.doctor";

/// The secret store of the computer. A call can last as long as a person takes to answer a question
/// of the system, so it is never made on the core thread.
pub trait SecretStore: Send + Sync {
    /// `None` says that the store works and has no such item.
    fn read(&self, name: &str) -> Result<Option<Secret>, StoreError>;

    /// Puts the whole item in the place of the one before.
    fn write(&self, name: &str, item: &Secret) -> Result<(), StoreError>;

    /// Only Doctor deletes, and only its own test item. A store that cannot has failed its check.
    fn delete(&self, _name: &str) -> Result<(), StoreError> {
        Err(StoreError::Refused)
    }

    /// How long the start waits for a read, and a change of the sign-in for its write.
    fn patience(&self) -> Duration {
        Duration::from_secs(20)
    }

    /// How long an entry waits for the first read of the item. The system can ask the person for
    /// the password of the computer first, and after an update it does so on macOS.
    fn patience_with_a_person(&self) -> Duration {
        Duration::from_secs(180)
    }

    /// Whether this store, while it is locked, can say of an item that there is none.
    fn hides_items(&self) -> bool {
        false
    }

    /// Whether the system can ask the person at every single read. Such a store is read only for an
    /// entry, when somebody is at the screen, and never by the engine alone.
    fn asks_each_time(&self) -> bool {
        false
    }
}

pub type Read = Result<Option<Secret>, StoreError>;

/// What wakes the thread that watches the store (`watch`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    /// The owner is at the screen, and nobody knows what is stored.
    Entry,
    /// A call to the store has ended.
    Ended,
    /// The engine ends.
    Stop,
}

/// Every call to the store, each on a thread that nobody has to wait for: a store that hangs holds
/// an entry up for a while, and neither the sign-in nor the end of the app for good.
pub struct Calls {
    store: Arc<dyn SecretStore>,
    /// Held during a call, so there is one at a time and at most one question on the screen.
    turn: Arc<Mutex<()>>,
    told: Sender<Word>,
    /// The reads without an answer yet, by the name of the item. The next one for the item waits
    /// for the same answer, so the system does not ask the person twice.
    under_way: BTreeMap<String, Receiver<Read>>,
}

impl Calls {
    pub fn new(store: Arc<dyn SecretStore>, told: Sender<Word>) -> Self {
        Self {
            store,
            turn: Arc::default(),
            told,
            under_way: BTreeMap::new(),
        }
    }

    pub fn read(&mut self, name: &str) -> Read {
        self.read_within(name, self.store.patience())
    }

    pub fn read_within(&mut self, name: &str, patience: Duration) -> Read {
        let answer = match self.under_way.remove(name) {
            Some(answer) => answer,
            None => {
                let name = name.to_owned();
                self.begin(move |store| find(store, &name))?
            }
        };
        match answer.recv_timeout(patience) {
            Ok(read) => read,
            Err(RecvTimeoutError::Timeout) => {
                self.under_way.insert(name.to_owned(), answer);
                Err(StoreError::NoAnswer)
            }
            // The thread has ended without an answer, so the next read begins again.
            Err(RecvTimeoutError::Disconnected) => Err(StoreError::Refused),
        }
    }

    /// Asks what the item is now. Unlike a first read it unlocks no store that says "there is none".
    pub fn ask(&self, name: String) -> Result<Receiver<Read>, StoreError> {
        self.begin(move |store| store.read(&name))
    }

    /// After an error that does not say what became of the item, the store is asked what it has:
    /// Linux waits 2 seconds for its wallet, which can have done it by then.
    pub fn write(&self, name: String, item: Secret) -> Result<Receiver<Written>, StoreError> {
        self.begin(move |store| match store.write(&name, &item) {
            Ok(()) => Written::Stored,
            Err(error) => after(error, store, &name, &item),
        })
    }

    /// Writes, reads and deletes the test item of Doctor (25 §9). It is deleted also when it did not
    /// come back.
    pub fn check(&self) -> Result<Receiver<Result<(), StoreError>>, StoreError> {
        self.begin(|store| {
            let item = Secret::new("A test of Doctor".to_owned());
            store.write(TEST_ITEM, &item)?;
            let found = store.read(TEST_ITEM);
            store.delete(TEST_ITEM)?;
            match (found?, store.read(TEST_ITEM)?) {
                (Some(found), None) if found.text() == item.text() => Ok(()),
                _ => Err(StoreError::Refused),
            }
        })
    }

    fn begin<A: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn SecretStore) -> A + Send + 'static,
    ) -> Result<Receiver<A>, StoreError> {
        let (reply, answer) = sync_channel(1);
        let (store, turn) = (Arc::clone(&self.store), Arc::clone(&self.turn));
        let told = self.told.clone();
        let thread = thread::Builder::new().name("secret-store".to_owned());
        let begun = thread.spawn(move || {
            let turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
            let done = work(&*store);
            drop(turn);
            // Nobody receives either once the engine has ended.
            let _ = reply.send(done);
            let _ = told.send(Word::Ended);
        });
        begun.map(|_| answer).map_err(|error| {
            tracing::error!("no thread for the secret store: {error}");
            StoreError::Refused
        })
    }
}

/// What became of a write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written {
    Stored,
    /// The store said so.
    Not(StoreError),
    /// The item can be stored all the same, now or a little later.
    Unknown(StoreError),
}

fn after(error: StoreError, store: &dyn SecretStore, name: &str, item: &Secret) -> Written {
    if error == StoreError::Locked {
        return Written::Not(error);
    }
    match store.read(name) {
        Ok(Some(found)) if found.text() == item.text() => Written::Stored,
        // The write has ended, and the store still has another item.
        Ok(Some(_)) if error != StoreError::NoAnswer => Written::Not(error),
        _ => Written::Unknown(error),
    }
}

/// An item that is missing beside its marker is missing. When the marker is missing too, the store
/// can be a locked one that hides both. It must unlock to take the marker, and then it shows what
/// it has.
fn find(store: &dyn SecretStore, name: &str) -> Read {
    let found = store.read(name)?;
    if found.is_some() || name == MARKER || !store.hides_items() || store.read(MARKER)?.is_some() {
        return Ok(found);
    }
    store.write(MARKER, &marker())?;
    store.read(name)
}

/// The text of the marker. It holds no secret.
pub fn marker() -> Secret {
    Secret::new("An owner was created on this computer".to_owned())
}

/// The name of the item that holds the owner's hashes. A data folder never touches that of another
/// one, because each has its own id.
pub fn owner_item(install_id: &InstallId) -> String {
    let install_id = canonical_text(install_id.as_bytes());
    format!("com.intellect.v2.{install_id}.owner")
}

/// Why the store did not do it. Each can be tried again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreError {
    Locked,
    /// The computer has no secret store.
    Missing,
    Refused,
    /// It hangs, or it waits for the person.
    NoAnswer,
    /// A write ended without an answer, and nobody knows whether the item is stored.
    NotKnown,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Locked => "it is locked",
            Self::Missing => "there is none",
            Self::Refused => "it refused",
            Self::NoAnswer => "it does not answer; it may be locked",
            Self::NotKnown => "it does not say whether it has stored the item",
        })
    }
}

impl std::error::Error for StoreError {}

impl From<StoreError> for Reason {
    fn from(error: StoreError) -> Self {
        let (problem, next_step) = match error {
            StoreError::Locked => (error.to_string(), "Unlock it"),
            StoreError::NoAnswer => (
                "it does not answer".to_owned(),
                "Answer the question of your computer if there is one, or wait a moment",
            ),
            StoreError::NotKnown => (
                "it did not answer, so nobody knows yet whether the change was stored".to_owned(),
                "Keep the old and the new sign-in at hand",
            ),
            StoreError::Missing => (
                error.to_string(),
                "Install or switch on the password store of your system",
            ),
            StoreError::Refused => (error.to_string(), "Allow Intellect to use it"),
        };
        let evidence = [
            ("problem", EvidenceValue::Text(problem)),
            ("next_step", EvidenceValue::Text(next_step.to_owned())),
        ];
        Self::new(ReasonCode::SecretStoreUnavailable, evidence)
    }
}

impl From<StoreError> for Refusal {
    fn from(error: StoreError) -> Self {
        Reason::from(error).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::mpsc::channel;

    fn calls(store: Arc<dyn SecretStore>) -> Calls {
        Calls::new(store, channel().0)
    }

    #[test]
    fn each_problem_of_the_store_has_the_two_texts_of_05() {
        let spec = include_str!("../../../../docs/spec/architecture/05-identities.md");
        for error in [
            StoreError::Locked,
            StoreError::Missing,
            StoreError::Refused,
            StoreError::NoAnswer,
            StoreError::NotKnown,
        ] {
            let reason = Reason::from(error);
            assert_eq!(reason.code, ReasonCode::SecretStoreUnavailable);
            assert!(reason.fits_schema());
            let text = |field: &str| match &reason.evidence[field] {
                EvidenceValue::Text(text) => text.clone(),
                other => panic!("{other:?}"),
            };
            let pair = format!("\"{}\", \"{}\"", text("problem"), text("next_step"));
            assert!(spec.contains(&pair), "{pair}");
        }
    }

    /// A wallet that shows nothing while it is locked. A write unlocks it, when the person agrees.
    struct Wallet {
        items: Mutex<BTreeMap<String, String>>,
        is_locked: AtomicBool,
        agrees: bool,
        hides: bool,
        writes: AtomicUsize,
    }

    impl Wallet {
        fn locked(items: &[&str], agrees: bool) -> Self {
            let items = items
                .iter()
                .map(|name| (name.to_string(), name.to_string()));
            Self {
                items: Mutex::new(items.collect()),
                is_locked: AtomicBool::new(true),
                agrees,
                hides: true,
                writes: AtomicUsize::new(0),
            }
        }
    }

    impl SecretStore for Wallet {
        fn read(&self, name: &str) -> Read {
            if self.is_locked.load(Ordering::SeqCst) {
                return Ok(None);
            }
            Ok(self
                .items
                .lock()
                .unwrap()
                .get(name)
                .cloned()
                .map(Secret::new))
        }

        fn write(&self, name: &str, item: &Secret) -> Result<(), StoreError> {
            self.writes.fetch_add(1, Ordering::SeqCst);
            if !self.agrees {
                return Err(StoreError::Locked);
            }
            self.is_locked.store(false, Ordering::SeqCst);
            let item = item.text().to_owned();
            self.items.lock().unwrap().insert(name.to_owned(), item);
            Ok(())
        }

        fn hides_items(&self) -> bool {
            self.hides
        }
    }

    /// Whether the item was found, or why not.
    fn look(wallet: Wallet, name: &str) -> (Result<bool, StoreError>, usize) {
        let wallet = Arc::new(wallet);
        let read = calls(wallet.clone()).read(name);
        (
            read.map(|item| item.is_some()),
            wallet.writes.load(Ordering::SeqCst),
        )
    }

    /// A store in which one of the calls does nothing, or gives back something else.
    struct Broken {
        items: Mutex<BTreeMap<String, String>>,
        keeps: Option<&'static str>,
        deletes: bool,
    }

    impl SecretStore for Broken {
        fn read(&self, name: &str) -> Read {
            let item = self.items.lock().unwrap().get(name).cloned();
            Ok(item.map(Secret::new))
        }

        fn write(&self, name: &str, item: &Secret) -> Result<(), StoreError> {
            let item = self.keeps.unwrap_or(item.text()).to_owned();
            self.items.lock().unwrap().insert(name.to_owned(), item);
            Ok(())
        }

        fn delete(&self, name: &str) -> Result<(), StoreError> {
            if self.deletes {
                self.items.lock().unwrap().remove(name);
            }
            Ok(())
        }
    }

    #[test]
    fn t_rel_009_the_check_of_the_store_passes_only_when_all_three_calls_work() {
        let check = |keeps, deletes| {
            let store = Arc::new(Broken {
                items: Mutex::default(),
                keeps,
                deletes,
            });
            let found = calls(store.clone()).check().unwrap().recv().unwrap();
            let left = store.items.lock().unwrap().len();
            (found, left)
        };
        assert_eq!(check(None, true), (Ok(()), 0));
        // It says that it did it, and it did not.
        assert_eq!(check(None, false), (Err(StoreError::Refused), 1));
        assert_eq!(check(Some("another"), true), (Err(StoreError::Refused), 0));
        // One that cannot write, and one that cannot delete.
        let refuses = calls(Arc::new(Wallet::locked(&[], false))).check();
        assert_eq!(refuses.unwrap().recv().unwrap(), Err(StoreError::Locked));
        let keeps = calls(Arc::new(Wallet::locked(&[], true))).check();
        assert_eq!(keeps.unwrap().recv().unwrap(), Err(StoreError::Refused));
    }

    #[test]
    fn a_locked_store_that_hides_its_items_is_not_taken_for_one_without_them() {
        let both = &["item", MARKER][..];
        assert_eq!(look(Wallet::locked(both, true), "item"), (Ok(true), 1));
        let refused = look(Wallet::locked(both, false), "item");
        assert_eq!(refused, (Err(StoreError::Locked), 1));
        assert_eq!(look(Wallet::locked(&[], true), "item"), (Ok(false), 1));
        // A question for the marker alone is that of a first run, which asks nobody anything.
        assert_eq!(look(Wallet::locked(both, true), MARKER), (Ok(false), 0));

        // The question what became of a change unlocks nothing, so it can be asked often.
        let wallet = Arc::new(Wallet::locked(both, true));
        let asked = calls(wallet.clone()).ask("item".to_owned()).unwrap();
        assert_eq!(asked.recv().unwrap().map(|item| item.is_some()), Ok(false));
        assert_eq!(wallet.writes.load(Ordering::SeqCst), 0);

        // An open store with the marker says itself that the item is missing.
        let open = |items| {
            let wallet = Wallet::locked(items, true);
            wallet.is_locked.store(false, Ordering::SeqCst);
            wallet
        };
        assert_eq!(look(open(&[MARKER]), "item"), (Ok(false), 0));
        assert_eq!(look(open(&["item"]), "item"), (Ok(true), 0));
        let other = Wallet {
            hides: false,
            ..Wallet::locked(both, true)
        };
        assert_eq!(look(other, "item"), (Ok(false), 0));
    }

    /// A store that says of an item that there is none, and nothing of the marker.
    struct Half;

    impl SecretStore for Half {
        fn read(&self, name: &str) -> Read {
            match name {
                MARKER => Err(StoreError::Refused),
                _ => Ok(None),
            }
        }

        fn write(&self, _: &str, _: &Secret) -> Result<(), StoreError> {
            Ok(())
        }

        fn hides_items(&self) -> bool {
            true
        }
    }

    #[test]
    fn a_marker_that_cannot_be_read_makes_no_item_a_missing_one() {
        let read = calls(Arc::new(Half)).read("item");
        assert_eq!(read.map(|item| item.is_some()), Err(StoreError::Refused));
        // What the report of the smoke test and the page count on.
        assert_eq!(Half.patience(), Duration::from_secs(20));
        // Long enough for a person who has to find the password of the computer first.
        assert_eq!(Half.patience_with_a_person(), Duration::from_secs(180));
    }

    /// A store that answers each read only when the test says what.
    struct Hanging {
        answers: Mutex<Receiver<Read>>,
        asked: AtomicUsize,
    }

    impl SecretStore for Hanging {
        fn read(&self, _: &str) -> Read {
            self.asked.fetch_add(1, Ordering::SeqCst);
            // It panics when the test has dropped its end.
            self.answers.lock().unwrap().recv().unwrap()
        }

        fn write(&self, _: &str, _: &Secret) -> Result<(), StoreError> {
            Err(StoreError::Refused)
        }

        fn patience(&self) -> Duration {
            Duration::from_millis(50)
        }
    }

    #[test]
    fn a_read_without_an_answer_ends_and_the_next_one_waits_for_the_same() {
        let (answer, answers) = sync_channel(1);
        let store = Arc::new(Hanging {
            answers: Mutex::new(answers),
            asked: AtomicUsize::new(0),
        });
        let mut reads = calls(store.clone());
        for _ in 0..3 {
            assert_eq!(reads.read("item").err(), Some(StoreError::NoAnswer));
        }
        answer.send(Ok(Some(marker()))).unwrap();
        // The answer may need a moment more than one read has.
        let late = (0..200).find_map(|_| reads.read("item").ok());
        assert_eq!(late.unwrap().unwrap().text(), marker().text());
        assert_eq!(store.asked.load(Ordering::SeqCst), 1);
        // A read that breaks off is no answer, and least of all "there is none".
        drop(answer);
        let broken = (0..200).map(|_| reads.read("item").err());
        let mut broken = broken.filter(|error| *error != Some(StoreError::NoAnswer));
        assert_eq!(broken.next(), Some(Some(StoreError::Refused)));
    }

    #[test]
    fn the_item_has_the_name_of_21_with_the_id_of_the_install() {
        let install_id = 0x019b_76da_a87b_7f5a_875c_a9ea_93f1_edc5_u128;
        let install_id = InstallId::from_bytes(install_id.to_be_bytes()).unwrap();
        let name = owner_item(&install_id);
        let id = "019b76da-a87b-7f5a-875c-a9ea93f1edc5";
        let spec = include_str!("../../../../docs/spec/quality/21-security.md");
        assert!(spec.contains(&format!("`{}`", name.replace(id, "<install_id>"))));
        assert!(name.contains(id));
        assert!(spec.contains(&format!("`{MARKER}`")));
    }
}

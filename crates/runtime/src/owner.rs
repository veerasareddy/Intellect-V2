//! The owner of this data directory and their sign-in (21 §5).
//!
//! An entry is checked on the thread of its caller. A hash is made to take long, and the secret
//! store can ask the person something, so the core thread, for which everything else waits, does
//! neither. It knows whether the session is open and what a locked app may show.

pub mod keychain;
pub(crate) mod recovery;
mod secret;
pub(crate) mod session;
pub mod store;
mod watch;

use crate::config_authority::Fault;
use crate::engine::{Core, EngineError, ToCore};
use api::envelope::{Accepted, CommandEnvelope, Refusal};
use api::ops::session::{
    OwnerConfirmRecoveryCode, OwnerCreate, OwnerNewRecoveryCode, OwnerRecover, OwnerSetPassword,
    Reauth, Secret, SessionLogin, SessionLogout, SignedIn,
};
use api::ops::system::OwnerState;
use intellect_core::event::OwnerProfileChanged;
use intellect_core::id::{CommandId, IdempotencyKey, InstallId};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::time::{Clock, MonoNs};
use recovery::When;
use secret::{Item, are_equal, counted, digest, new_code};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use storage::paths::DataDir;
use store::{Calls, MARKER, SecretStore, StoreError, Word, Written, marker, owner_item};

pub use secret::SecretError;

/// From this wrong entry in a row on, each one starts a wait.
const WAIT_FROM: i64 = 5;
const WAIT_NS: i64 = 30 * SECOND_NS;
const SECOND_NS: i64 = 1_000_000_000;
/// How many states of the sign-in count at most (21 §5).
const STATES: usize = 3;

pub(crate) struct Owner {
    core: ToCore,
    clock: Arc<dyn Clock>,
    store: Arc<dyn SecretStore>,
    /// As `OWNER_SECRET_MISSING` names it.
    data_folder: String,
    /// Not while a session is played: the command that confirms a code is refused then, because it
    /// changes the owner's own data (19 §4).
    offers_codes: bool,
    sign_in: Mutex<SignIn>,
    /// To the thread that watches the store.
    words: Sender<Word>,
    /// Told when a command has the lock back after its write.
    has_waited: Condvar,
    /// The first answer to every key since the start, without the code that it may have had. Never
    /// locked for long, so a sign-out waits for no store.
    answers: Mutex<Answers>,
}

type Answers = HashMap<IdempotencyKey, Result<CommandId, Refusal>>;

/// A change of the sign-in, and the command that asked for it.
#[derive(Clone, Copy)]
struct Change {
    command_id: CommandId,
    key: IdempotencyKey,
    what: OwnerProfileChanged,
}

impl Change {
    fn new(command_id: CommandId, key: IdempotencyKey, what: OwnerProfileChanged) -> Self {
        Self {
            command_id,
            key,
            what,
        }
    }
}

/// What the owner's item is, or can be.
struct State {
    item: Item,
    /// The change that made it of the state before, until that change has its record.
    change: Option<Change>,
}

impl State {
    fn known(item: Item) -> Self {
        Self { item, change: None }
    }
}

/// What `owner.create` stores and shows.
struct NewOwner {
    install_id: InstallId,
    item: Item,
    text: Secret,
    code: Secret,
}

enum New {
    Owner(NewOwner),
    /// The command was done in an earlier run.
    Earlier(CommandId),
}

/// What an entry is checked against. The lock is held for a whole command but for its write, so
/// entries that come at the same time are counted one after the other.
struct SignIn {
    calls: Calls,
    /// `None` on a first run.
    install_id: Option<InstallId>,
    /// What the owner's item can be, empty until the store has given it. It then stays until the
    /// engine ends, so a store that fails later blocks no sign-in. There are several while nobody
    /// knows whether a change is stored, the newest at the end, and each counts as a whole.
    states: Vec<State>,
    /// Whether the last sign-in was right for a state before the newest only.
    is_older: bool,
    /// The key of the command that waits for its write at this moment, without the lock.
    waits: Option<IdempotencyKey>,
    /// A write that nobody waits for any more. There is no other one until it ends, because it
    /// could undo that.
    under_way: Option<Receiver<Written>>,
    /// The digest of the recovery code that was offered last and is not confirmed.
    offered: Option<[u8; 32]>,
    wrong_in_a_row: i64,
    /// When the last wait began.
    waits_since: Option<MonoNs>,
}

impl Owner {
    /// `install_id` is that of `Reader::owner`, which alone says whether there is an owner. `dir`
    /// is theirs, also while a session is played. The words are for `watch`.
    pub fn new(
        core: ToCore,
        clock: Arc<dyn Clock>,
        store: Arc<dyn SecretStore>,
        dir: &DataDir,
        install_id: Option<InstallId>,
        offers_codes: bool,
    ) -> (Self, Receiver<Word>) {
        let (told, words) = channel();
        let sign_in = SignIn {
            calls: Calls::new(Arc::clone(&store), told.clone()),
            install_id,
            states: Vec::new(),
            is_older: false,
            waits: None,
            under_way: None,
            offered: None,
            wrong_in_a_row: 0,
            waits_since: None,
        };
        let owner = Self {
            core,
            clock,
            store,
            data_folder: dir.path().display().to_string(),
            offers_codes,
            sign_in: Mutex::new(sign_in),
            words: told,
            has_waited: Condvar::new(),
            answers: Mutex::default(),
        };
        (owner, words)
    }

    /// Whether the store takes, gives back and deletes an item (25 §9). It can wait for a person.
    pub fn check_store(&self) -> Result<(), StoreError> {
        let answer = self.sign_in().calls.check()?;
        let answer = answer.recv_timeout(self.store.patience());
        answer.unwrap_or(Err(StoreError::NoAnswer))
    }

    /// Ends the thread that watches the store. It waits for nothing.
    pub fn stop(&self) {
        self.tell(Word::Stop);
    }

    fn tell(&self, word: Word) {
        // Nobody receives it once the engine has ended.
        let _ = self.words.send(word);
    }

    /// 21 §5: at every entry of which nobody knows what is stored, the item is asked for again. The
    /// entry does not wait for the answer.
    fn ask_again(&self, sign_in: &SignIn) {
        if sign_in.has_several() {
            self.tell(Word::Entry);
        }
    }

    /// Reads the owner's item, or on a first run the marker. The engine calls it at its start on a
    /// thread of its own, so no start waits for the store.
    pub fn read_ahead(&self) {
        let mut sign_in = self.sign_in();
        let read = match sign_in.install_id {
            // The smoke test of the installed app waits for this line, or for the one of a failure.
            Some(install_id) => self
                .read(&mut sign_in, &install_id, self.store.patience())
                .map(|()| tracing::info!("the owner's sign-in was read from the secret store")),
            None => {
                // One that cannot be read changes nothing.
                let earlier = matches!(sign_in.calls.read(MARKER), Ok(Some(_)));
                self.core
                    .ask(move |core| core.owner.earlier_install = earlier)
            }
        };
        // Any other error says that the engine has stopped in the meantime.
        if let Err(EngineError::Refused(refusal)) = read {
            tracing::error!("the start could not read the owner's sign-in: {refusal}");
        }
    }

    /// `owner.create`. Only the record says that there is an owner. After a stop between the item
    /// and the record it is still a first run, and the item that is left opens nothing. The same
    /// holds when nobody knows whether the item is stored.
    pub fn create(&self, command: CommandEnvelope<OwnerCreate>) -> Result<SignedIn, EngineError> {
        let (command_id, key) = (command.command_id, command.idempotency_key);
        let sign_in = self.turn(key);
        self.answered(key, || {
            let new = match self.new_owner(&sign_in, command_id, key, &command.body) {
                Ok(New::Owner(new)) => new,
                Ok(New::Earlier(earlier)) => return (sign_in, Ok(signed_in(earlier, None))),
                Err(error) => return (sign_in, Err(error)),
            };
            let install_id = new.install_id;
            let (mut sign_in, written) = self.put(sign_in, key, owner_item(&install_id), new.text);
            if let Written::Not(error) | Written::Unknown(error) = written {
                tracing::error!("the secret store has not taken a new owner's item: {error}");
                return (sign_in, Err(Reason::from(error).into()));
            }
            let make = move |core: &mut Core| core.create_owner(command_id, key, install_id);
            match self.core.ask(make) {
                Ok(Ok(())) => {}
                Ok(Err(fault)) => return (sign_in, Err(halted(fault))),
                Err(error) => return (sign_in, Err(error)),
            }
            sign_in.install_id = Some(install_id);
            sign_in.states = vec![State::known(new.item)];
            sign_in.offered = Some(digest(&new.code));
            let (sign_in, written) = self.put(sign_in, key, MARKER.to_owned(), marker());
            if let Written::Not(error) | Written::Unknown(error) = written {
                tracing::warn!("the marker is not in the secret store: {error}");
            }
            (sign_in, Ok(signed_in(command_id, Some(new.code))))
        })
    }

    fn new_owner(
        &self,
        sign_in: &SignIn,
        command_id: CommandId,
        key: IdempotencyKey,
        body: &OwnerCreate,
    ) -> Result<New, EngineError> {
        let earlier = self
            .core
            .ask(move |core| core.command_of(&key, command_id))?;
        if let Some(earlier) = earlier.map_err(halted)? {
            return Ok(New::Earlier(earlier));
        }
        if sign_in.install_id.is_some() {
            let evidence = [("operation", text("owner.create"))];
            return Err(Reason::new(ReasonCode::OwnerExists, evidence).into());
        }
        sign_in.check_write()?;
        check_new(&body.password, &body.password_again)?;
        let code = new_code()?;
        let item = Item::new(&body.password)?;
        let text = item.written()?;
        let install_id = self.core.ask(Core::draw_install_id)?.map_err(halted)?;
        Ok(New::Owner(NewOwner {
            install_id,
            item,
            text,
            code,
        }))
    }

    /// `session.login`. While no recovery code is confirmed, each sign-in offers a new one.
    pub fn login(&self, command: CommandEnvelope<SessionLogin>) -> Result<SignedIn, EngineError> {
        self.once(command.idempotency_key, |sign_in| {
            sign_in.check_wait(self.clock.mono_ns())?;
            let (_, newest) =
                self.entered(sign_in, |item| item.is_password(&command.body.password))?;
            let code = match newest.has_code() || !self.offers_codes {
                true => None,
                false => Some(new_code()?),
            };
            let is_older = sign_in.has_several() && !newest.is_password(&command.body.password)?;
            self.core.ask(Core::open_session)?;
            sign_in.is_older = is_older;
            // A confirmation that nobody knows about can be sent once more.
            if code.is_some() || !sign_in.may_have_confirmed() {
                sign_in.offered = code.as_ref().map(digest);
            }
            Ok(signed_in(command.command_id, code))
        })
    }

    /// `session.logout`. It checks nothing, so it waits for no entry that is being checked.
    pub fn logout(&self, command: CommandEnvelope<SessionLogout>) -> Result<Accepted, EngineError> {
        let answer = self.answered(command.idempotency_key, || {
            let ended = self.core.ask(Core::end_session);
            ((), ended.map(|()| signed_in(command.command_id, None)))
        });
        Ok(answer?.accepted)
    }

    /// `owner.confirm_recovery_code`: only now the code counts.
    pub fn confirm_recovery_code(
        &self,
        command: CommandEnvelope<OwnerConfirmRecoveryCode>,
    ) -> Result<Accepted, EngineError> {
        let (command_id, key) = (command.command_id, command.idempotency_key);
        let code = counted(&command.body.recovery_code);
        let what = OwnerProfileChanged::RecoveryCodeConfirmed;
        self.change(Change::new(command_id, key, what), |sign_in| {
            let states = (sign_in.states.first(), sign_in.states.last());
            let (Some(install_id), (Some(oldest), Some(newest))) = (sign_in.install_id, states)
            else {
                return Err(not_offered());
            };
            let digest = digest(&code);
            if !sign_in
                .offered
                .is_some_and(|offered| are_equal(&offered, &digest))
            {
                return Err(not_offered());
            }
            if !oldest.item.has_code() {
                // With the new code the item would no longer show that the one before was used.
                self.find_recovery()?;
            }
            Ok((install_id, newest.item.with_code(&code)?))
        })
    }

    /// `owner.set_password`. The session goes on.
    pub fn set_password(
        &self,
        command: CommandEnvelope<OwnerSetPassword>,
    ) -> Result<Accepted, EngineError> {
        let (command_id, key) = (command.command_id, command.idempotency_key);
        let body = command.body;
        let what = OwnerProfileChanged::PasswordChanged;
        self.change(Change::new(command_id, key, what), |sign_in| {
            let old = asked_again("owner.set_password", body.reauth)?;
            sign_in.check_wait(self.clock.mono_ns())?;
            check_new(&body.password, &body.password_again)?;
            let (install_id, newest) = self.entered(sign_in, |item| item.is_password(&old))?;
            // The check of the old one takes its time, and the session may have ended in it.
            self.core
                .ask(|core| core.check_session("owner.set_password"))??;
            Ok((install_id, newest.with_password(&body.password)?))
        })
    }

    /// `owner.recover`. It opens no session and ends one that is open: whoever holds the code and
    /// not the password is not the one who opened it, as far as the engine can know. The new
    /// password and the end of the code are one write, so no stop leaves a used code that works.
    pub fn recover(&self, command: CommandEnvelope<OwnerRecover>) -> Result<Accepted, EngineError> {
        let (command_id, key) = (command.command_id, command.idempotency_key);
        let body = command.body;
        let what = OwnerProfileChanged::Recovered;
        self.change(Change::new(command_id, key, what), |sign_in| {
            sign_in.check_wait(self.clock.mono_ns())?;
            check_new(&body.password, &body.password_again)?;
            let code = counted(&body.recovery_code);
            let (install_id, newest) = self.entered(sign_in, |item| item.is_code(&code))?;
            Ok((install_id, newest.recovered(&body.password)?))
        })
    }

    /// `owner.new_recovery_code`. The new one is in memory only until it is confirmed, and the one
    /// before it works on until then.
    pub fn new_recovery_code(
        &self,
        command: CommandEnvelope<OwnerNewRecoveryCode>,
    ) -> Result<SignedIn, EngineError> {
        let reauth = command.body.reauth;
        self.once(command.idempotency_key, |sign_in| {
            let password = asked_again("owner.new_recovery_code", reauth)?;
            sign_in.check_wait(self.clock.mono_ns())?;
            self.entered(sign_in, |item| item.is_password(&password))?;
            self.core
                .ask(|core| core.check_session("owner.new_recovery_code"))??;
            let code = new_code()?;
            sign_in.offered = Some(digest(&code));
            Ok(signed_in(command.command_id, Some(code)))
        })
    }

    /// Asks for the password again before a command that needs it (19 §1), and hands the answer to
    /// `then`, which does the command. A wrong entry counts like one at the sign-in. `is_asked` says
    /// whether the command gets as far as the password: one that is refused before, or that has its
    /// answer already, costs no try. Such a one does not wait for the lock of the sign-in either,
    /// which an entry holds for as long as the first read of the item takes.
    pub fn confirmed<A>(
        &self,
        operation: &str,
        reauth: Option<Reauth>,
        is_asked: impl Fn() -> Result<bool, EngineError>,
        then: impl FnOnce(Result<(), Reason>) -> Result<A, EngineError>,
    ) -> Result<A, EngineError> {
        let at_first = is_asked()?;
        // Also when it was not asked: the command never goes on without it.
        let password = match asked_again(operation, reauth.filter(|_| at_first)) {
            Ok(password) => password,
            Err(missing) => return then(Err(missing)),
        };
        let mut sign_in = self.sign_in();
        self.ask_again(&sign_in);
        // The same key can have got its answer while this one waited.
        if !is_asked()? {
            return then(asked_again(operation, None).map(drop));
        }
        if let Err(waits) = sign_in.check_wait(self.clock.mono_ns()) {
            return then(Err(waits));
        }
        let found = self.find(&mut sign_in, |item| item.is_password(&password))?;
        let entry = sign_in.count(found, self.clock.mono_ns()).map(drop);
        if entry.is_ok() {
            // The check takes its time, and the session may have ended in it.
            let operation = operation.to_owned();
            self.core
                .ask(move |core| core.check_session(&operation))??;
        }
        then(entry)
    }

    /// Counts an entry and gives the newest item, which is what a change is made to. So nothing that
    /// the owner has changed comes back, whichever state the entry was right for.
    fn entered(
        &self,
        sign_in: &mut SignIn,
        is_right: impl Fn(&Item) -> Result<bool, SecretError>,
    ) -> Result<(InstallId, Item), EngineError> {
        let found = self.find(sign_in, is_right)?;
        Ok(sign_in.count(found, self.clock.mono_ns())?)
    }

    /// `None` when the entry is wrong. Without an owner every one is.
    fn find(
        &self,
        sign_in: &mut SignIn,
        is_right: impl Fn(&Item) -> Result<bool, SecretError>,
    ) -> Result<Option<(InstallId, Item)>, EngineError> {
        let Some(install_id) = sign_in.install_id else {
            return Ok(None);
        };
        self.read(sign_in, &install_id, self.store.patience_with_a_person())?;
        let mut is_found = false;
        for state in &sign_in.states {
            is_found = is_found || is_right(&state.item)?;
        }
        let newest = sign_in.states.last().filter(|_| is_found);
        Ok(newest.map(|state| (install_id, state.item.clone())))
    }

    /// Runs `first` only for a key that this engine has not answered yet (REQ-A-017). Any other one
    /// gets its first answer, whatever the command holds this time.
    fn once(
        &self,
        key: IdempotencyKey,
        first: impl FnOnce(&mut SignIn) -> Result<SignedIn, EngineError>,
    ) -> Result<SignedIn, EngineError> {
        let mut sign_in = self.turn(key);
        self.answered(key, || ((), first(&mut sign_in)))
    }

    /// The sign-in, once no other command with this key waits for the store any more.
    fn turn(&self, key: IdempotencyKey) -> MutexGuard<'_, SignIn> {
        let mut sign_in = self.sign_in();
        while sign_in.waits == Some(key) {
            let waited = self.has_waited.wait(sign_in);
            sign_in = waited.unwrap_or_else(PoisonError::into_inner);
        }
        self.ask_again(&sign_in);
        sign_in
    }

    /// The lock that `first` gives beside its answer is kept until the key has the answer.
    fn answered<L>(
        &self,
        key: IdempotencyKey,
        first: impl FnOnce() -> (L, Result<SignedIn, EngineError>),
    ) -> Result<SignedIn, EngineError> {
        let earlier = self.answers().get(&key).cloned();
        if let Some(answer) = earlier {
            let answer = answer.map_err(EngineError::Refused);
            return answer.map(|command_id| signed_in(command_id, None));
        }
        let (_lock, answer) = first();
        let kept = match &answer {
            Ok(answer) => Ok(answer.accepted.command_id),
            Err(EngineError::Refused(refusal)) => Err(refusal.clone()),
            // That is no answer, so the key can still get one.
            Err(_) => return answer,
        };
        self.answers().insert(key, kept);
        answer
    }

    fn answers(&self) -> MutexGuard<'_, Answers> {
        self.answers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the owner's item from the store while it is not in memory.
    fn read(
        &self,
        sign_in: &mut SignIn,
        install_id: &InstallId,
        patience: Duration,
    ) -> Result<(), EngineError> {
        if !sign_in.states.is_empty() {
            return Ok(());
        }
        let name = owner_item(install_id);
        let stored = sign_in.calls.read_within(&name, patience);
        let stored = stored.map_err(|error| {
            tracing::error!("the owner's item was not read from the secret store: {error}");
            Reason::from(error)
        })?;
        let item = stored.as_ref().and_then(Item::read);
        let state = match item {
            Some(_) => OwnerState::Present,
            None => OwnerState::SecretMissing,
        };
        self.core.ask(move |core| core.owner.state = state)?;
        let Some(item) = item else {
            let evidence = [("data_folder", text(&self.data_folder))];
            return Err(Reason::new(ReasonCode::OwnerSecretMissing, evidence).into());
        };
        let has_code = item.has_code();
        sign_in.states.push(State::known(item));
        match has_code {
            true => Ok(()),
            false => self.find_recovery(),
        }
    }

    /// Writes an item and gives the lock of the sign-in back meanwhile, so a store that hangs holds
    /// up no entry that is checked against what is in memory.
    fn put<'a>(
        &'a self,
        mut sign_in: MutexGuard<'a, SignIn>,
        key: IdempotencyKey,
        name: String,
        item: Secret,
    ) -> (MutexGuard<'a, SignIn>, Written) {
        let answer = match sign_in.calls.write(name, item) {
            Ok(answer) => answer,
            Err(error) => return (sign_in, Written::Not(error)),
        };
        sign_in.waits = Some(key);
        drop(sign_in);
        let written = answer.recv_timeout(self.store.patience());
        let mut sign_in = self.sign_in();
        sign_in.waits = None;
        self.has_waited.notify_all();
        let written = written.unwrap_or_else(|why| {
            if why == RecvTimeoutError::Timeout {
                sign_in.under_way = Some(answer);
            }
            Written::Unknown(StoreError::NoAnswer)
        });
        // The watch asks nothing during a write, so it is told to look again.
        self.tell(Word::Ended);
        (sign_in, written)
    }

    /// Does a change of the sign-in for a key that has no answer yet, not from an earlier run
    /// either. `prepare` judges the entry and gives what the item becomes.
    ///
    /// A change is one write of the whole item. A stop before it leaves the old one and a stop after
    /// it the new one, and what is in memory follows the store. While nobody knows which of them is
    /// stored, both count: a way in that was closed too early can be the only one (21 §5).
    fn change(
        &self,
        change: Change,
        prepare: impl FnOnce(&mut SignIn) -> Result<(InstallId, Item), EngineError>,
    ) -> Result<Accepted, EngineError> {
        let (command_id, key) = (change.command_id, change.key);
        let mut sign_in = self.turn(key);
        let answer = self.answered(key, || {
            match self.core.ask(move |core| core.command_of(&key, command_id)) {
                Ok(Ok(Some(earlier))) => return (sign_in, Ok(signed_in(earlier, None))),
                // A journal that cannot be read holds up no change of the sign-in.
                Ok(Ok(None) | Err(_)) => {}
                Err(error) => return (sign_in, Err(error)),
            }
            let prepared = sign_in.check_write().map_err(EngineError::from);
            let prepared = prepared.and_then(|()| {
                let (install_id, item) = prepare(&mut sign_in)?;
                let text = item.written()?;
                Ok((owner_item(&install_id), item, text))
            });
            let (name, item, text) = match prepared {
                Ok(prepared) => prepared,
                Err(error) => return (sign_in, Err(error)),
            };
            let offered = sign_in.offered;
            let (mut sign_in, written) = self.put(sign_in, key, name, text);
            let what = change.what;
            let state = State {
                item,
                change: Some(change),
            };
            let done = match written {
                Written::Stored => {
                    sign_in.states.push(state);
                    // Not a code that was offered in the meantime.
                    if sign_in.offered == offered {
                        sign_in.end_offer(what);
                    }
                    self.newest_is_stored(&mut sign_in, Some(key))
                }
                Written::Not(error) => {
                    tracing::error!("a change of the owner's sign-in was not stored: {error}");
                    Err(Reason::from(error).into())
                }
                Written::Unknown(error) => {
                    tracing::error!(
                        "nobody knows whether a change of the owner's sign-in is stored: {error}"
                    );
                    sign_in.states.push(state);
                    self.is_unknown(&mut sign_in, what)
                }
            };
            (sign_in, done.map(|()| signed_in(command_id, None)))
        });
        Ok(answer?.accepted)
    }

    /// The refusal of a change that may be stored. A recovery ends the open session all the same:
    /// whoever opened it may not be the one with the code. The live environment is in its start-safe
    /// state already, because in this build nothing leads out of it (16 §4a).
    fn is_unknown(
        &self,
        sign_in: &mut SignIn,
        what: OwnerProfileChanged,
    ) -> Result<(), EngineError> {
        if what == OwnerProfileChanged::Recovered {
            sign_in.end_offer(what);
            self.core.ask(Core::end_session)?;
        }
        Err(Reason::from(StoreError::NotKnown).into())
    }

    fn newest_is_stored(
        &self,
        sign_in: &mut SignIn,
        now: Option<IdempotencyKey>,
    ) -> Result<(), EngineError> {
        let newest = sign_in.states.len().saturating_sub(1);
        self.is_stored(sign_in, newest, now)
    }

    /// The store has the state at this place, so those before it are over. Each was made to the one
    /// before it, so all of these changes are in force and get their records. `now` is the key of
    /// the command that is being done.
    fn is_stored(
        &self,
        sign_in: &mut SignIn,
        at: usize,
        now: Option<IdempotencyKey>,
    ) -> Result<(), EngineError> {
        let states = sign_in.states.iter_mut().take(at.saturating_add(1));
        let changes: Vec<Change> = states.filter_map(|state| state.change.take()).collect();
        sign_in.states.drain(..at);
        for Change {
            command_id,
            key,
            what,
        } in changes
        {
            self.answers().insert(key, Ok(command_id));
            let is_now = now == Some(key);
            let when = match is_now {
                true => When::Now(command_id),
                false => When::Seen(command_id),
            };
            // A session that the password from before has opened in the meantime ends. The one in
            // which the owner has changed it goes on.
            let ends = match what {
                OwnerProfileChanged::Recovered => is_now || sign_in.is_older,
                OwnerProfileChanged::PasswordChanged => !is_now && sign_in.is_older,
                _ => false,
            };
            self.record(move |core| {
                if ends {
                    core.end_session();
                }
                match what {
                    OwnerProfileChanged::Recovered => core.record_recovery(when, key),
                    what => core.record_owner(command_id, key, what),
                }
            })?;
        }
        Ok(())
    }

    /// Makes the record of a change that is in force. The item is what counts, so a record that is
    /// not durable is missing from the history and from nothing else.
    fn record(
        &self,
        make: impl FnOnce(&mut Core) -> Result<(), Fault> + Send + 'static,
    ) -> Result<(), EngineError> {
        if let Err(fault) = self.core.ask(make)? {
            tracing::error!("a change of the owner's sign-in has no record: {fault}");
        }
        Ok(())
    }

    /// For an item without a code: whether a recovery took it whose record was lost.
    fn find_recovery(&self) -> Result<(), EngineError> {
        self.record(Core::find_recovery)
    }

    fn sign_in(&self) -> MutexGuard<'_, SignIn> {
        self.sign_in.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether an entry waits for another command at this moment.
    #[cfg(test)]
    pub fn is_busy(&self) -> bool {
        self.sign_in.try_lock().is_err()
    }
}

impl SignIn {
    /// Whether nobody knows which of several states is stored.
    fn has_several(&self) -> bool {
        self.states.len() > 1
    }

    /// Refuses a change before anything is written: while another write is under way, and when as
    /// many states count as may.
    fn check_write(&self) -> Result<(), Reason> {
        let is_free = self.waits.is_none() && self.under_way.is_none();
        match is_free && self.states.len() < STATES {
            true => Ok(()),
            false => Err(StoreError::NoAnswer.into()),
        }
    }

    /// Whether the code that was offered last may count already, and nobody knows it.
    fn may_have_confirmed(&self) -> bool {
        let changes = self.states.iter().filter_map(|state| state.change);
        let mut whats = changes.map(|change| change.what);
        self.waits.is_some() || whats.any(|it| it == OwnerProfileChanged::RecoveryCodeConfirmed)
    }

    /// A code that is confirmed is offered no more, and a recovery ends every offer from before it.
    fn end_offer(&mut self, by: OwnerProfileChanged) {
        if by != OwnerProfileChanged::PasswordChanged {
            self.offered = None;
        }
    }

    /// Refuses an entry unread while a wait runs.
    fn check_wait(&self, now: MonoNs) -> Result<(), Reason> {
        let left = self.waits_since.map_or(0, |since| {
            // Of the monotonic clock, which nobody can set.
            WAIT_NS - now.0.saturating_sub(since.0)
        });
        if left <= 0 {
            return Ok(());
        }
        // Rounded up: it never says 0 while the next entry would still be refused.
        let seconds_left = (left + SECOND_NS - 1) / SECOND_NS;
        let evidence = [("seconds_left", EvidenceValue::Integer(seconds_left))];
        Err(Reason::new(ReasonCode::SignInWait, evidence))
    }

    /// Counts an entry that was compared. A wrong one, which has found nothing, is refused.
    fn count<T>(&mut self, found: Option<T>, now: MonoNs) -> Result<T, Reason> {
        if let Some(found) = found {
            self.wrong_in_a_row = 0;
            return Ok(found);
        }
        self.wrong_in_a_row += 1;
        if self.wrong_in_a_row >= WAIT_FROM {
            self.waits_since = Some(now);
        }
        let evidence = [(
            "wrong_in_a_row",
            EvidenceValue::Integer(self.wrong_in_a_row),
        )];
        Err(Reason::new(ReasonCode::SignInRefused, evidence))
    }
}

/// The password in the body of a command that asks for it again.
fn asked_again(operation: &str, reauth: Option<Reauth>) -> Result<Secret, Reason> {
    let evidence = [("operation", text(operation))];
    let missing = || Reason::new(ReasonCode::ReauthRequired, evidence);
    reauth.map(|reauth| reauth.password).ok_or_else(missing)
}

/// The only rule for a new password. A character is one of Unicode, not a byte.
fn check_new(password: &Secret, again: &Secret) -> Result<(), Reason> {
    let characters = password.text().chars().count();
    let problem = if characters < 12 {
        "it has fewer than 12 characters"
    } else if characters > 128 {
        "it has more than 128 characters"
    } else if !are_equal(&digest(password), &digest(again)) {
        "the two entries differ"
    } else {
        return Ok(());
    };
    let evidence = [("problem", text(problem))];
    Err(Reason::new(ReasonCode::PasswordNotAccepted, evidence))
}

/// The refusal while the journal cannot take the record. It names the invariant of 20 that failed.
fn halted(fault: Fault) -> EngineError {
    tracing::error!("no owner was created: {fault}");
    let evidence = [("halt_reason", text(&fault.invariant().to_string()))];
    Reason::new(ReasonCode::HaltedResumeRequired, evidence).into()
}

fn not_offered() -> EngineError {
    let problem = "not the code that was offered last";
    Refusal::invalid_shape("recovery_code", problem).into()
}

fn signed_in(command_id: CommandId, recovery_code: Option<Secret>) -> SignedIn {
    SignedIn {
        accepted: Accepted { command_id },
        recovery_code,
    }
}

fn text(value: &str) -> EvidenceValue {
    EvidenceValue::Text(value.to_owned())
}

#[cfg(test)]
mod tests {
    mod changes;
    mod played;
    mod slow;
    mod unknown;
    mod watch;

    use crate::engine::Engine;
    use crate::engine::tests::{
        NOW, Temp, break_reader, call, clock, command, id, open_session, send, stop_journal,
        take_the_id_of_the_owner,
    };
    use crate::owner::store::{MARKER, SecretStore, StoreError, owner_item};
    use api::ops::OPERATIONS;
    use api::ops::session::Secret;
    use intellect_core::event::{Event, OwnerProfileChanged, Stream};
    use intellect_core::id::{InstallId, SeededIds};
    use intellect_core::reason::ReasonCode;
    use intellect_core::time::{Clock, MonoNs, TsNs, VirtualClock};
    use serde_json::{Value, json};
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Duration;
    use storage::read::Reader;

    const PASSWORD: &str = "correct horse battery";
    const SECOND: i64 = 1_000_000_000;
    const HOUR: i64 = 3_600 * SECOND;

    /// A secret store that can fail and that shows its items.
    #[derive(Default)]
    struct Store {
        items: Mutex<BTreeMap<String, String>>,
        /// The answer for every item whose name ends with the text.
        fault: Mutex<Option<(&'static str, StoreError)>>,
        was_read: AtomicBool,
        /// How many writes have begun.
        writes: AtomicUsize,
        /// Whoever has it holds up every call from its beginning on, as long as they like.
        turn: Mutex<()>,
        /// Whether an entry waits for a moment only.
        is_impatient: AtomicBool,
        /// Whether an entry waits for the first read all the same.
        has_a_person: AtomicBool,
        /// How a write ends.
        ends: Mutex<Ends>,
        /// What the store has taken and does not show yet.
        taken: Mutex<Vec<(String, String)>>,
        /// Whether each read can be a question on the screen.
        asks_each_time: AtomicBool,
        /// How many reads have begun.
        reads: AtomicUsize,
        /// How many calls there are at this moment, and how many there were at most.
        open: AtomicUsize,
        most: AtomicUsize,
    }

    #[derive(Clone, Copy, Default)]
    enum Ends {
        #[default]
        Well,
        /// Nothing is stored.
        Fails(StoreError),
        /// The item is stored all the same.
        StoresAndFails(StoreError),
        /// It is stored when the test says so.
        StoresLater,
    }

    impl Store {
        fn fail(&self, fault: Option<(&'static str, StoreError)>) {
            *self.fault.lock().unwrap() = fault;
        }

        fn writes_end(&self, ends: Ends) {
            *self.ends.lock().unwrap() = ends;
        }

        /// The first of what was taken arrives.
        fn arrives(&self) {
            let item = self.taken.lock().unwrap().remove(0);
            self.items.lock().unwrap().extend([item]);
        }

        fn check(&self, name: &str) -> Result<(), StoreError> {
            match *self.fault.lock().unwrap() {
                Some((end, error)) if name.ends_with(end) => Err(error),
                _ => Ok(()),
            }
        }

        fn items(&self) -> BTreeMap<String, String> {
            self.items.lock().unwrap().clone()
        }

        /// One call to the store.
        fn in_turn<A>(&self, count: &AtomicUsize, call: impl FnOnce() -> A) -> A {
            let open = self.open.fetch_add(1, Ordering::SeqCst) + 1;
            count.fetch_add(1, Ordering::SeqCst);
            self.most.fetch_max(open, Ordering::SeqCst);
            let turn = self.turn.lock();
            let done = call();
            drop(turn);
            self.open.fetch_sub(1, Ordering::SeqCst);
            done
        }

        fn put(&self, name: &str, item: &Secret) -> Result<(), StoreError> {
            let item = (name.to_owned(), item.text().to_owned());
            let ends = *self.ends.lock().unwrap();
            let done = match ends {
                Ends::Well => self.check(name),
                Ends::Fails(error) => return Err(error),
                Ends::StoresAndFails(error) => Err(error),
                Ends::StoresLater => {
                    self.taken.lock().unwrap().push(item);
                    return Err(StoreError::NoAnswer);
                }
            };
            if done.is_ok() || matches!(ends, Ends::StoresAndFails(_)) {
                self.items.lock().unwrap().extend([item]);
            }
            done
        }
    }

    impl SecretStore for Store {
        fn read(&self, name: &str) -> Result<Option<Secret>, StoreError> {
            self.was_read.store(true, Ordering::Release);
            self.in_turn(&self.reads, || {
                self.check(name)?;
                Ok(self.items().remove(name).map(Secret::new))
            })
        }

        fn write(&self, name: &str, item: &Secret) -> Result<(), StoreError> {
            self.in_turn(&self.writes, || self.put(name, item))
        }

        fn asks_each_time(&self) -> bool {
            self.asks_each_time.load(Ordering::SeqCst)
        }

        fn patience(&self) -> Duration {
            match self.is_impatient.load(Ordering::SeqCst) {
                true => Duration::from_millis(100),
                false => Duration::from_secs(60),
            }
        }

        fn patience_with_a_person(&self) -> Duration {
            match self.has_a_person.load(Ordering::SeqCst) {
                true => Duration::from_secs(60),
                false => self.patience(),
            }
        }
    }

    /// An engine on a data directory of its own, with a store and a clock that outlive it.
    struct Install {
        /// Before the folder, so that its files are closed when they are removed.
        engine: Engine,
        temp: Temp,
        store: Arc<Store>,
        clock: Arc<VirtualClock>,
        /// The number of the last command.
        last: u32,
    }

    fn start(temp: &Temp, store: &Arc<Store>, clock: &Arc<VirtualClock>) -> Engine {
        let ids = Box::new(SeededIds::new(7));
        let (clock, store) = (Arc::clone(clock), Arc::clone(store));
        Engine::start_as(None, &temp.0, clock, ids, store).unwrap()
    }

    impl Install {
        /// A first run.
        fn new(test: &str) -> Self {
            Self::on(test, Arc::default())
        }

        /// A first run on the computer with this store.
        fn on(test: &str, store: Arc<Store>) -> Self {
            let (temp, clock) = (Temp::new(test), clock());
            Self {
                engine: start(&temp, &store, &clock),
                temp,
                store,
                clock,
                last: 0,
            }
        }

        /// One with an owner whose session is open, and the code that was offered.
        fn with_owner(test: &str) -> (Self, String) {
            let mut install = Self::new(test);
            let code = offered(&install.create(PASSWORD));
            (install, code)
        }

        fn restart(&mut self) {
            // The error is that of a journal which the test has stopped.
            let _ = self.engine.shutdown();
            self.engine = start(&self.temp, &self.store, &self.clock);
        }

        /// The answer to the next command.
        fn send(&mut self, op: &str, body: Value) -> Value {
            self.last += 1;
            self.resend(op, body)
        }

        /// The answer to the last command, sent once more.
        fn resend(&self, op: &str, body: Value) -> Value {
            send(&self.engine, &command(self.last, op, body))
        }

        fn create(&mut self, password: &str) -> Value {
            self.send("owner.create", twice(password))
        }

        fn login(&mut self, password: &str) -> Value {
            self.send("session.login", json!({"password": password}))
        }

        fn logout(&mut self) -> Value {
            self.send("session.logout", json!({}))
        }

        fn confirm(&mut self, code: &str) -> Value {
            let body = json!({"recovery_code": code});
            self.send("owner.confirm_recovery_code", body)
        }

        /// The answer to the last command when it was accepted and offers no code.
        fn accepted(&self) -> Value {
            json!({"command_id": id(self.last)})
        }

        fn owner(&self) -> Value {
            let mut status = send(&self.engine, &call("system.status", json!({})));
            assert_eq!(status["data_state"], "READY");
            status["owner"].take()
        }

        /// What the start reads from the store is known soon after it.
        fn owner_becomes(&self, expected: &Value) {
            for _ in 0..5_000 {
                if self.owner() == *expected {
                    return;
                }
                thread::sleep(Duration::from_millis(1));
            }
            assert_eq!(self.owner(), *expected);
        }

        fn is_open(&self) -> bool {
            let section = json!({"section": "Updates & Backups"});
            let answer = send(&self.engine, &call("config.section", section));
            if answer["reason_code"] == "NOT_LOGGED_IN" {
                assert_eq!(answer["evidence"], json!({"operation": "config.section"}));
                return false;
            }
            assert_eq!(answer["version"], 1);
            true
        }

        /// Moves both clocks on.
        fn wait(&self, ns: i64) {
            let (ts, mono) = (self.clock.ts_ns().0, self.clock.mono_ns().0);
            self.clock.set(TsNs(ts + ns), MonoNs(mono + ns));
        }

        /// Those that the commands have journaled. No test sends a hundred.
        fn changes(&self) -> Vec<OwnerProfileChanged> {
            let reader = Reader::open(&self.temp.0).unwrap();
            let change = |command| {
                let key = format!("{command:064x}").parse().unwrap();
                match reader.record_by_key(&key).unwrap()?.1.event {
                    Event::OwnerProfileChanged(change) => Some(change),
                    _ => None,
                }
            };
            (1..100).filter_map(change).collect()
        }

        fn install_id(&self) -> InstallId {
            let reader = Reader::open(&self.temp.0).unwrap();
            reader.owner().unwrap().unwrap()
        }

        fn item(&self) -> Value {
            let item = &self.store.items()[&owner_item(&self.install_id())];
            serde_json::from_str(item).unwrap()
        }
    }

    fn twice(password: &str) -> Value {
        json!({"password": password, "password_again": password})
    }

    /// The recovery code of an answer that must have one.
    fn offered(answer: &Value) -> String {
        let code = answer["recovery_code"].as_str();
        code.unwrap_or_else(|| panic!("no code: {answer}"))
            .to_owned()
    }

    /// Outside a played session. No test that uses it leaves the set-up list.
    fn state(state: &str) -> Value {
        let due = state == "PRESENT";
        json!({"state": state, "earlier_install": false, "setup_due": due})
    }

    fn assert_refused(answer: &Value, code: &str, evidence: Value) {
        assert_eq!(answer["reason_code"], code, "{answer}");
        assert_eq!(answer["evidence"], evidence);
        let schema = code.parse::<ReasonCode>().unwrap().entry().evidence_schema;
        assert_eq!(evidence.as_object().unwrap().len(), schema.len());
    }

    fn assert_wrong(answer: &Value, in_a_row: i64) {
        let evidence = json!({"wrong_in_a_row": in_a_row});
        assert_refused(answer, "SIGN_IN_REFUSED", evidence);
    }

    #[test]
    fn the_first_run_creates_the_owner_with_an_item_a_record_a_marker_and_an_open_session() {
        let mut install = Install::new("owner-create");
        assert_eq!(install.owner(), state("NONE"));
        assert!(!install.is_open());
        let answer = install.create(PASSWORD);
        let code = offered(&answer);
        assert_eq!(answer, json!({"command_id": id(1), "recovery_code": code}));
        assert_eq!(code.len(), 24);
        assert!(install.is_open());
        assert_eq!(install.owner(), state("PRESENT"));

        let install_id = install.install_id();
        assert_eq!(install.changes().len(), 1);
        let names: Vec<String> = install.store.items().into_keys().collect();
        assert_eq!(names, [owner_item(&install_id), MARKER.to_owned()]);
        assert_eq!(install.item()["recovery_code"], Value::Null);
        // The record names the command and carries its key.
        let key = format!("{:064x}", 1).parse().unwrap();
        let reader = Reader::open(&install.temp.0).unwrap();
        let (seq, record) = reader.record_by_key(&key).unwrap().unwrap();
        assert_eq!((seq, record.stream), (2, Stream::System));
        let created = OwnerProfileChanged::Created { install_id };
        assert_eq!(record.event, Event::OwnerProfileChanged(created));
        assert_eq!(record.causation_id.unwrap().as_bytes()[15], 1);
        assert_eq!(record.ts_ns, TsNs(NOW));
        // The code of the first run can be confirmed at once.
        assert_eq!(install.confirm(&code), install.accepted());
        assert!(install.item()["recovery_code"].is_object());
    }

    #[test]
    fn a_second_owner_is_refused_also_while_the_app_is_locked() {
        let (mut install, _) = Install::with_owner("owner-second");
        let items = install.store.items();
        // Whether the password would do is not said to somebody who may not set one.
        for password in ["another good password", "short"] {
            let refused = install.create(password);
            let evidence = json!({"operation": "owner.create"});
            assert_refused(&refused, "OWNER_EXISTS", evidence);
            install.restart();
            assert!(!install.is_open());
        }
        assert_eq!(install.store.items(), items);
        assert_eq!(install.changes().len(), 1);
    }

    #[test]
    fn a_new_password_has_12_to_128_characters_and_is_typed_twice() {
        let mut install = Install::new("owner-password");
        let (short, long) = ("ü".repeat(11), "ü".repeat(129));
        for (password, again, problem) in [
            ("", "", "it has fewer than 12 characters"),
            (&short, &short, "it has fewer than 12 characters"),
            (&long, &long, "it has more than 128 characters"),
            (PASSWORD, "correct horse Battery", "the two entries differ"),
            (PASSWORD, "", "the two entries differ"),
        ] {
            let body = json!({"password": password, "password_again": again});
            let refused = install.send("owner.create", body);
            let evidence = json!({"problem": problem});
            assert_refused(&refused, "PASSWORD_NOT_ACCEPTED", evidence);
        }
        assert_eq!(install.owner(), state("NONE"));
        assert_eq!(install.store.items(), BTreeMap::new());
        assert_eq!(install.changes(), []);
        offered(&install.create(&"ü".repeat(12)));
        offered(&Install::new("owner-password-long").create(&"ü".repeat(128)));
    }

    #[test]
    fn a_password_counts_as_it_was_typed_with_the_blanks_at_its_ends() {
        let mut install = Install::new("owner-blanks");
        let typed = format!(" {PASSWORD} ");
        offered(&install.create(&typed));
        assert_wrong(&install.login(PASSWORD), 1);
        assert!(install.login(&typed)["reason_code"].is_null());
    }

    #[test]
    fn a_store_that_fails_creates_no_owner_and_the_next_try_does() {
        let mut install = Install::new("owner-store");
        let install_it = "Install or switch on the password store of your system";
        for (error, problem, next_step) in [
            (StoreError::Locked, "it is locked", "Unlock it"),
            (StoreError::Missing, "there is none", install_it),
            (
                StoreError::Refused,
                "it refused",
                "Allow Intellect to use it",
            ),
        ] {
            install.store.fail(Some((".owner", error)));
            let refused = install.create(PASSWORD);
            let evidence = json!({"problem": problem, "next_step": next_step});
            assert_refused(&refused, "SECRET_STORE_UNAVAILABLE", evidence);
            assert_eq!(install.owner(), state("NONE"));
            assert!(!install.is_open());
        }
        assert_eq!(install.store.items(), BTreeMap::new());
        assert_eq!(install.changes(), []);
        // A marker that cannot be written changes nothing.
        install.store.fail(Some((MARKER, StoreError::Refused)));
        offered(&install.create(PASSWORD));
        assert!(install.is_open());
        assert_eq!(install.store.items().len(), 1);
    }

    /// Whether the journal takes no more records, or takes this one and fails at its commit.
    #[test]
    fn a_stop_between_the_store_and_the_journal_is_still_a_first_run() {
        for (test, stop) in [
            ("owner-stop", stop_journal as fn(&Engine)),
            ("owner-commit", take_the_id_of_the_owner),
        ] {
            let mut install = Install::new(test);
            stop(&install.engine);
            let refused = install.create("the first password");
            let evidence = json!({"halt_reason": "journal_append_failures"});
            assert_refused(&refused, "HALTED_RESUME_REQUIRED", evidence);
            assert_eq!(install.owner(), state("NONE"));
            assert!(!install.is_open());
            let left: Vec<String> = install.store.items().into_keys().collect();
            assert_eq!(left.len(), 1);
            // The item that is left opens nothing, neither now nor after a restart.
            assert_wrong(&install.login("the first password"), 1);

            install.restart();
            assert_eq!(install.owner(), state("NONE"));
            assert_wrong(&install.login("the first password"), 1);
            install.wait(SECOND);
            offered(&install.create("the second password"));
            assert_eq!(install.changes().len(), 1);
            let name = owner_item(&install.install_id());
            assert!(!left.contains(&name));
            // A new owner is no right entry, so the count goes on.
            assert_wrong(&install.login("the first password"), 2);
            offered(&install.login("the second password"));
        }
    }

    #[test]
    fn without_an_id_or_a_journal_to_read_nothing_is_written_and_the_cause_is_named() {
        let mut no_id = Install::new("owner-no-id");
        // An id cannot hold a time before 1970.
        no_id.clock.set(TsNs(-1), MonoNs(5));
        let mut not_read = Install::new("owner-not-read");
        let _other = break_reader(&not_read.engine, "owner-not-read-other");
        for (install, invariant) in [
            (&mut no_id, "journal_append_failures"),
            (&mut not_read, "database_integrity"),
        ] {
            let refused = install.create(PASSWORD);
            let evidence = json!({"halt_reason": invariant});
            assert_refused(&refused, "HALTED_RESUME_REQUIRED", evidence);
            assert_eq!(install.owner(), state("NONE"));
            assert_eq!(install.store.items(), BTreeMap::new());
        }
    }

    #[test]
    fn a_key_that_comes_again_gets_its_first_answer_without_the_code_and_does_nothing() {
        let (mut install, _) = Install::with_owner("owner-again");
        let items = install.store.items();
        // From memory, and after a restart from the record. Only the key counts, and nothing else
        // that the command holds.
        let again = command(1, "owner.create", twice("another good password"));
        let again = again.replace(&id(1), &id(99));
        for _ in 0..2 {
            assert_eq!(send(&install.engine, &again), install.accepted());
            assert_eq!(install.store.items(), items);
            assert_eq!(install.changes().len(), 1);
            install.restart();
        }
        assert!(!install.is_open(), "only the first one opens the session");

        assert_wrong(&install.login("wrong"), 1);
        let right = json!({"password": PASSWORD});
        for _ in 0..3 {
            let again = install.resend("session.login", right.clone());
            assert_wrong(&again, 1);
        }
        assert!(!install.is_open());
        assert_wrong(&install.login("wrong"), 2);
        offered(&install.login(PASSWORD));
        let login = install.last;
        assert_eq!(install.logout(), install.accepted());
        install.last = login;
        assert_eq!(install.resend("session.login", right), install.accepted());
        assert!(!install.is_open(), "the sign-out came after this key");
    }

    /// The engine makes such a record itself, that of version 1 for one.
    #[test]
    fn the_key_of_a_record_that_names_no_command_creates_no_owner() {
        let install = Install::new("owner-no-command");
        take_the_id_of_the_owner(&install.engine);
        let create = command(1, "owner.create", twice(PASSWORD));
        let create = create.replace(&format!("{:064x}", 1), &"fa".repeat(32));
        let accepted = json!({"command_id": id(1)});
        assert_eq!(send(&install.engine, &create), accepted);
        assert_eq!(install.owner(), state("NONE"));
        assert_eq!(install.store.items(), BTreeMap::new());
    }

    #[test]
    fn from_the_fifth_wrong_entry_in_a_row_each_one_starts_a_wait_of_30_seconds() {
        let (mut install, _) = Install::with_owner("owner-wait");
        for in_a_row in 1..=4 {
            assert_wrong(&install.login("wrong"), in_a_row);
        }
        // The wait does not grow, and it never locks anybody out.
        for in_a_row in 5..=7 {
            assert_wrong(&install.login("wrong"), in_a_row);
            for (ns, seconds_left) in [(0, 30), (1, 30), (SECOND - 1, 29), (28 * SECOND, 1)] {
                install.wait(ns);
                // The right password is not read either, and nothing is counted.
                let refused = install.login(PASSWORD);
                let evidence = json!({"seconds_left": seconds_left});
                assert_refused(&refused, "SIGN_IN_WAIT", evidence);
            }
            assert!(install.is_open(), "an open session goes on");
            install.wait(SECOND);
        }
        offered(&install.login(PASSWORD));
        // The right entry has cleared the count. A restart does so too.
        for in_a_row in 1..=5 {
            assert_wrong(&install.login("wrong"), in_a_row);
        }
        install.restart();
        assert_wrong(&install.login("wrong"), 1);
        offered(&install.login(PASSWORD));
    }

    #[test]
    fn the_item_is_read_again_at_each_sign_in_until_it_is_read_and_then_never() {
        let (mut install, _) = Install::with_owner("owner-read");
        // Once it is written, it is in memory.
        install.store.fail(Some(("", StoreError::Locked)));
        offered(&install.login(PASSWORD));
        install.restart();
        for entry in [PASSWORD, "wrong"] {
            let refused = install.login(entry);
            let evidence = json!({"problem": "it is locked", "next_step": "Unlock it"});
            assert_refused(&refused, "SECRET_STORE_UNAVAILABLE", evidence);
        }
        // The journal knows the owner, so a store that refuses never looks like a first run.
        assert_eq!(install.owner(), state("PRESENT"));
        let refused = install.create(PASSWORD);
        let evidence = json!({"operation": "owner.create"});
        assert_refused(&refused, "OWNER_EXISTS", evidence);
        install.store.fail(None);
        // An entry that was compared with nothing is not counted.
        assert_wrong(&install.login("wrong"), 1);
        install.store.fail(Some(("", StoreError::Locked)));
        offered(&install.login(PASSWORD));
    }

    #[test]
    fn an_item_that_is_gone_or_not_one_of_ours_is_said_at_the_start_and_at_each_sign_in() {
        let (mut install, _) = Install::with_owner("owner-missing");
        let items = install.store.items();
        let name = owner_item(&install.install_id());
        let folder = install.temp.0.path().display().to_string();
        for other in [None, Some("{}")] {
            let mut left = items.clone();
            left.remove(&name);
            left.extend(other.map(|text| (name.clone(), text.to_owned())));
            *install.store.items.lock().unwrap() = left;
            install.restart();
            install.owner_becomes(&state("SECRET_MISSING"));
            for entry in [PASSWORD, "wrong"] {
                let refused = install.login(entry);
                let evidence = json!({"data_folder": folder});
                assert_refused(&refused, "OWNER_SECRET_MISSING", evidence);
            }
            install.store.items.lock().unwrap().clone_from(&items);
            offered(&install.login(PASSWORD));
            assert_eq!(install.owner(), state("PRESENT"));
        }
    }

    #[test]
    fn a_code_counts_once_it_is_confirmed_and_until_then_each_sign_in_offers_a_new_one() {
        let (mut install, first) = Install::with_owner("owner-code");
        let problem = "not the code that was offered last";
        let not_offered = json!({"field": "recovery_code", "problem": problem});
        let second = offered(&install.login(PASSWORD));
        assert_ne!(first, second);
        for other in ["", "wrong", &first] {
            let refused = install.confirm(other);
            assert_refused(&refused, "INVALID_SHAPE", not_offered.clone());
        }
        // A store that fails changes nothing: a sign-in still offers a code, and that one can be
        // confirmed later.
        install.store.fail(Some(("", StoreError::Locked)));
        let refused = install.confirm(&second);
        assert_eq!(refused["reason_code"], "SECRET_STORE_UNAVAILABLE");
        let second = offered(&install.login(PASSWORD));
        let refused = install.confirm(&second);
        assert_eq!(refused["reason_code"], "SECRET_STORE_UNAVAILABLE");
        install.store.fail(None);
        let before = install.item();
        assert_eq!(before["recovery_code"], Value::Null);
        assert_eq!(install.changes().len(), 1);

        let written = format!(" {}-{} ", second[..9].to_lowercase(), &second[9..]);
        assert_eq!(install.confirm(&written), install.accepted());
        let after = install.item();
        assert!(after["recovery_code"].is_object());
        assert_eq!(after["password"], before["password"]);
        let confirmed = OwnerProfileChanged::RecoveryCodeConfirmed;
        assert_eq!(install.changes()[1..], [confirmed]);
        let confirm = install.last;
        // Nothing is offered any more: not by a sign-in, and not to be confirmed a second time.
        let refused = install.confirm(&second);
        assert_refused(&refused, "INVALID_SHAPE", not_offered);
        assert_eq!(install.login(PASSWORD), install.accepted());
        install.restart();
        assert_eq!(install.login(PASSWORD), install.accepted());
        // The key of the confirmation still has its answer, from the record.
        install.last = confirm;
        let body = json!({"recovery_code": second});
        let again = install.resend("owner.confirm_recovery_code", body);
        assert_eq!(again, install.accepted());
        assert_eq!(install.changes().len(), 2);
    }

    #[test]
    fn signing_in_and_confirming_a_code_work_while_the_journal_is_neither_read_nor_written() {
        let (mut install, _) = Install::with_owner("owner-halted");
        stop_journal(&install.engine);
        let _other = break_reader(&install.engine, "owner-halted-other");
        let code = offered(&install.login(PASSWORD));
        assert_eq!(install.confirm(&code), install.accepted());
        assert_eq!(install.logout(), install.accepted());
        // The item is what counts, so the code is in force without its record.
        assert_eq!(install.login(PASSWORD), install.accepted());
        install.restart();
        assert_eq!(install.changes().len(), 1);
        assert_eq!(install.login(PASSWORD), install.accepted());
    }

    #[test]
    fn a_first_run_says_whether_this_computer_had_an_owner_before() {
        let (install, _) = Install::with_owner("owner-marker-old");
        // The same computer with another data folder.
        let mut other = Install::on("owner-marker-new", Arc::clone(&install.store));
        let earlier = json!({"state": "NONE", "earlier_install": true, "setup_due": false});
        other.owner_becomes(&earlier);
        other.wait(SECOND);
        offered(&other.create("another good password"));
        assert_eq!(other.owner(), state("PRESENT"));
        // Each folder has an item of its own, and only its own password opens it.
        assert_eq!(install.store.items().len(), 3);
        other.restart();
        assert_wrong(&other.login(PASSWORD), 1);
        offered(&other.login("another good password"));
    }

    #[test]
    fn the_set_up_list_is_due_at_every_start_until_it_is_not_shown_again() {
        let (mut install, _) = Install::with_owner("owner-setup-due");
        let finish = |install: &mut Install, show_again: bool| {
            let answer = install.send("owner.finish_setup", json!({"show_again": show_again}));
            assert_eq!(answer, install.accepted());
        };
        assert_eq!(install.owner()["setup_due"], true);
        // A first run that was closed half way through shows it again.
        install.restart();
        assert_eq!(install.owner()["setup_due"], true);
        offered(&install.login(PASSWORD));
        finish(&mut install, true);
        assert_eq!(install.owner()["setup_due"], false);
        install.restart();
        assert_eq!(install.owner()["setup_due"], true);
        offered(&install.login(PASSWORD));
        finish(&mut install, false);
        assert_eq!(install.owner()["setup_due"], false);
        install.restart();
        assert_eq!(install.owner()["setup_due"], false);
    }
    #[test]
    fn a_marker_that_cannot_be_read_is_no_marker() {
        let store = Arc::new(Store::default());
        store.fail(Some((MARKER, StoreError::Locked)));
        let mut install = Install::on("owner-marker-locked", store);
        for _ in 0..5_000 {
            if install.store.was_read.load(Ordering::Acquire) {
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
        assert!(install.store.was_read.load(Ordering::Acquire));
        // The start reads under the lock of the sign-in, so this entry comes after it.
        assert_wrong(&install.login("wrong"), 1);
        assert_eq!(install.owner(), state("NONE"));
        offered(&install.create(PASSWORD));
    }

    #[test]
    fn a_session_ends_12_hours_after_its_last_use_or_with_the_sign_out() {
        let (mut install, _) = Install::with_owner("owner-session");
        for _ in 0..3 {
            install.wait(12 * HOUR - 1);
            assert!(install.is_open(), "each use moves the end");
        }
        // What a locked app may do too is no use of the session.
        install.wait(12 * HOUR - 1);
        install.owner();
        assert_wrong(&install.login("wrong"), 1);
        install.wait(1);
        assert!(!install.is_open());
        offered(&install.login(PASSWORD));
        assert!(install.is_open());
        assert_eq!(install.logout(), install.accepted());
        assert!(!install.is_open());
    }

    /// A page that stays open asks again and again, and nobody has to sit there.
    #[test]
    fn a_question_about_the_market_does_not_move_the_end_of_a_session() {
        let markets = OPERATIONS
            .iter()
            .filter(|one| one.name.starts_with("market.") || one.owner == "MarketHub");
        let markets: Vec<_> = markets.map(|one| one.name).collect();
        for name in ["market.intelligence", "tracking.market_context"] {
            assert!(markets.contains(&name), "{markets:?}");
        }
        for name in markets {
            let (install, _) = Install::with_owner("owner-market");
            install.wait(12 * HOUR - 1);
            let answer = send(&install.engine, &call(name, json!({})));
            assert_ne!(answer["reason_code"], "NOT_LOGGED_IN", "{name}");
            install.wait(1);
            let answer = send(&install.engine, &call(name, json!({})));
            assert_eq!(answer["reason_code"], "NOT_LOGGED_IN", "{name}");
            assert!(!install.is_open(), "{name}");
        }
    }

    #[test]
    fn a_session_that_is_over_stays_over_when_the_clock_is_set_back() {
        let (install, _) = Install::with_owner("owner-set-back");
        let mono = install.clock.mono_ns().0;
        // The computer slept for 12 hours: only the clock of the day has moved.
        install.clock.set(TsNs(NOW + 12 * HOUR), MonoNs(mono + 1));
        assert!(!install.is_open());
        install.clock.set(TsNs(NOW + 1), MonoNs(mono + 2));
        assert!(!install.is_open());
    }

    #[test]
    fn a_clock_that_is_set_forward_ends_no_wait() {
        let (mut install, _) = Install::with_owner("owner-set-forward");
        for in_a_row in 1..=5 {
            assert_wrong(&install.login("wrong"), in_a_row);
        }
        let (ts, mono) = (install.clock.ts_ns().0, install.clock.mono_ns().0);
        install.clock.set(TsNs(ts + HOUR), MonoNs(mono + 1));
        assert_eq!(install.login(PASSWORD)["reason_code"], "SIGN_IN_WAIT");
    }

    impl Install {
        /// One with an owner, and a definition of theirs that is archived.
        fn with_an_archived_one(test: &str) -> (Self, String) {
            let (mut install, _) = Self::with_owner(test);
            let blank = json!({"kind": "SCANNER", "name": "Mine"});
            let made = install.send("studio.create", blank);
            let one = made["id"].as_str().unwrap().to_owned();
            install.send("studio.archive", json!({"id": one}));
            assert_eq!(install.stands(&one), "ARCHIVED");
            (install, one)
        }

        fn stands(&self, one: &str) -> Value {
            let asked = call("studio.definition", json!({"id": one}));
            send(&self.engine, &asked)["state"].take()
        }

        fn restore(&mut self, one: &str, password: &str) -> Value {
            self.send("studio.restore", again(one, password))
        }
    }

    fn again(one: &str, password: &str) -> Value {
        json!({"id": one, "reauth": {"password": password}})
    }

    /// 21 §5. The page asks for the password, and an open session is not enough.
    #[test]
    fn a_restore_asks_for_the_password_first() {
        let (mut install, one) = Install::with_an_archived_one("reauth");
        let without = install.send("studio.restore", json!({"id": one, "reauth": null}));
        let evidence = json!({"operation": "studio.restore"});
        assert_refused(&without, "REAUTH_REQUIRED", evidence);
        assert_wrong(&install.restore(&one, "wrong"), 1);
        assert_eq!(install.stands(&one), "ARCHIVED");
        // It is no sign-in, so it offers no recovery code.
        assert_eq!(install.restore(&one, PASSWORD), install.accepted());
        assert_eq!(install.stands(&one), "DRAFT");
    }

    /// Nobody gets more tries by changing the door.
    #[test]
    fn a_sign_in_and_a_command_with_a_password_count_wrong_entries_together() {
        let (mut install, one) = Install::with_an_archived_one("reauth-count");
        assert_wrong(&install.login("wrong"), 1);
        assert_wrong(&install.restore(&one, "wrong"), 2);
        assert_wrong(&install.login("wrong"), 3);
        // A right entry ends the count, here as there.
        assert_eq!(install.restore(&one, PASSWORD), install.accepted());
        install.send("studio.archive", json!({"id": one}));
        for in_a_row in [1, 3] {
            assert_wrong(&install.restore(&one, "wrong"), in_a_row);
            assert_wrong(&install.login("wrong"), in_a_row + 1);
        }
        assert_wrong(&install.restore(&one, "wrong"), 5);
        let evidence = json!({"seconds_left": 30});
        let waits = install.restore(&one, PASSWORD);
        assert_refused(&waits, "SIGN_IN_WAIT", evidence.clone());
        assert_refused(&install.login(PASSWORD), "SIGN_IN_WAIT", evidence);
        assert_eq!(install.stands(&one), "ARCHIVED");
        install.wait(30 * SECOND);
        assert_eq!(install.restore(&one, PASSWORD), install.accepted());
    }

    #[test]
    fn a_request_that_is_refused_or_answered_already_costs_no_try() {
        let (mut install, one) = Install::with_an_archived_one("reauth-no-try");
        let other = install.send("studio.create", json!({"template": "spy_move_put_5m"}));
        let other = other["id"].as_str().unwrap().to_owned();
        for id in ["none", &other] {
            let refused = install.restore(id, "wrong");
            let kind = "archived scanner or strategy";
            assert_eq!(refused["reason_code"], "UNKNOWN_ID");
            if id == other {
                assert_eq!(refused["evidence"], json!({"kind": kind, "id": id}));
            }
        }
        assert_wrong(&install.restore(&one, "wrong"), 1);
        // The key has its answer. Neither the right password nor another wrong one changes it.
        for password in [PASSWORD, "wrong"] {
            assert_wrong(&install.resend("studio.restore", again(&one, password)), 1);
        }
        assert_eq!(install.stands(&one), "ARCHIVED");
        // The next one is the second in a row, also after a restart that forgot no record.
        assert_wrong(&install.login("wrong"), 2);
        assert_eq!(install.restore(&one, PASSWORD), install.accepted());
        let right = install.last;
        install.restart();
        offered(&install.login(PASSWORD));
        install.last = right;
        let again = install.resend("studio.restore", again(&one, "wrong"));
        assert_eq!(again, install.accepted());
        install.last = 50;
        assert_wrong(&install.login("wrong"), 1);
    }

    /// The password was not compared, so nothing is counted and the key can still get its answer.
    #[test]
    fn a_password_that_cannot_be_compared_is_no_wrong_one() {
        let (mut install, one) = Install::with_an_archived_one("reauth-store");
        // The start reads the item ahead, so the fault comes before it.
        install.store.fail(Some((".owner", StoreError::Locked)));
        install.restart();
        open_session(&install.engine);
        let refused = install.restore(&one, PASSWORD);
        let evidence = json!({"problem": "it is locked", "next_step": "Unlock it"});
        assert_refused(&refused, "SECRET_STORE_UNAVAILABLE", evidence);
        install.store.fail(None);
        let answer = install.resend("studio.restore", again(&one, PASSWORD));
        assert_eq!(answer, install.accepted());
        assert_eq!(install.stands(&one), "DRAFT");
    }

    #[test]
    fn entries_that_come_together_are_judged_one_after_the_other() {
        let (install, _) = Install::with_owner("owner-together");
        let engine = &install.engine;
        let compared = thread::scope(|scope| {
            let enter = |n| {
                scope.spawn(move || {
                    let body = json!({"password": "wrong"});
                    send(engine, &command(n, "session.login", body))
                })
            };
            let entries: Vec<_> = (100..112).map(enter).collect();
            let answers = entries.into_iter().map(|entry| entry.join().unwrap());
            answers
                .filter(|answer| answer["reason_code"] == "SIGN_IN_REFUSED")
                .count()
        });
        // The wait begins with the fifth, and the others are compared with nothing.
        assert_eq!(compared, 5);
    }
}

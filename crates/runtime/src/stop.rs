//! The planned stop (08 §Platform mode, 19 §4): the one way in which this process ends by itself.
//! Shutdown, Quit, the first half of a Restart, and the LOAD and the LEAVE of a session go through
//! it.
//!
//! A command only begins it or answers it. A thread of its own looks at the trading core and at the
//! journal, asks the owner when something does not finish, writes the mark and closes the journal
//! behind it. That thread waits for nobody without a limit, so "Quit anyway" ends the process also
//! when the journal or the trading core hangs.
//!
//! The order at the end: the mark is durable, the journal is closed behind it, and the trading core
//! ends after that. Until the journal is closed decisions go on, and each one makes a record behind
//! the mark. Then the journal does not close, and another mark is written later. After it is closed
//! nothing gets a record any more, so nothing can leave.
//!
//! `crate::boot` looks for the mark at the next start.

mod seen;
#[cfg(test)]
mod tests;

pub(crate) use seen::{Asked, Seen};

use crate::engine::EngineError;
use crate::mode_controller::{Mark, ModeController};
use crate::player::Load;
use crate::sessions::is_in_window;
use crate::trading_core::{OpenAtStop, ToCore};
use api::envelope::Refusal;
use api::types::system::AnswerStop;
use intellect_core::id::{CommandId, IdempotencyKey};
use intellect_core::time::{Clock, MonoNs, TsNs};
use intellect_core::trading_types::{HaltCause, PlatformMode};
use market::registry::Registry;
use std::collections::HashMap;
use std::io;
use std::mem;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use trading::account::AtStop;

/// After so long the owner is asked about what has not finished (T-FSM-319).
const LIMIT: Duration = Duration::from_secs(30);

/// The critical limit of `engine_heartbeat_age` (20). A stop calls a commit or a trading core hung
/// that has not answered for so long, in its own list alone. It latches nothing, and it is not the
/// hang limit of the journal, which is a setting (M1-89).
pub(crate) const NO_ANSWER: Duration = Duration::from_secs(5);

/// How long the first list waits for the trading core.
const FIRST_LOOK: Duration = Duration::from_secs(1);
/// How long every later one does. One that takes longer is read in a later round.
const GLANCE: Duration = Duration::from_millis(20);
/// The pause between two rounds of a stop that runs.
const PAUSE: Duration = Duration::from_millis(100);
/// How often the sessions of the day are looked at while no stop runs.
const IDLE: Duration = Duration::from_secs(1);

/// How many marks are written behind which something else was handed over. Then it is not tried any
/// more, and the owner is asked.
const MARKS: u32 = 5;

/// The parts of the engine that a stop looks at.
pub(crate) struct Around {
    pub modes: ModeController,
    pub registry: Arc<Registry>,
    /// The time of the engine. While a session is played it is the virtual clock (19 §4).
    pub time: Arc<dyn Clock>,
    /// The clock of the computer, for the limits: the other one can stand still.
    pub clock: Arc<dyn Clock>,
    /// `None` when no venue is linked. Then nothing can be open.
    pub core: Option<ToCore>,
    pub is_played: bool,
    /// What the last thing before the mark is, for a LOAD.
    pub leaves_for: Box<dyn Fn(&Request) + Send + Sync>,
    /// The owner keeps the app running, so no other process follows this one.
    pub stays: Box<dyn Fn() + Send + Sync>,
}

/// A command that ends this process.
#[derive(Clone, Debug)]
pub(crate) struct Request {
    pub id: CommandId,
    pub key: IdempotencyKey,
    pub ending: Ending,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Ending {
    Quit,
    Restart,
    /// Of `player.control`, as `Leave`.
    Load(Load),
    Leave,
}

pub(crate) struct PlannedStop {
    around: Around,
    state: Mutex<State>,
    /// The thread has something to look at, or the stop is over.
    changed: Condvar,
    /// Beside the state, so that no request waits for a round.
    is_over: AtomicBool,
}

#[derive(Default)]
struct State {
    /// The list that a second call confirms, or the one that a running stop asks about.
    asked: Option<Asked>,
    tokens: u64,
    running: Option<Running>,
    /// The thread does not wait for its next round.
    has_news: bool,
    /// The engine ends, and the thread with it.
    is_to_end: bool,
    /// The first answer to every key since the start (REQ-A-017).
    answers: HashMap<IdempotencyKey, Result<CommandId, Refusal>>,
    core: CoreWord,
    commit: Option<Since>,
}

/// The last word of the trading core.
#[derive(Default)]
struct CoreWord {
    last: OpenAtStop,
    question: Option<(Receiver<OpenAtStop>, Moment)>,
    /// It has answered since the last mark was handed over.
    is_new: bool,
    has_ended: bool,
}

/// The journal has a record that is not durable, and `durable_seq` has not moved since then.
#[derive(Clone, Copy)]
struct Since {
    durable: u64,
    at: Moment,
}

/// One moment on both clocks: a limit is judged by the first, and a page shows the second.
#[derive(Clone, Copy)]
struct Moment {
    mono: MonoNs,
    ts: TsNs,
}

struct Running {
    request: Request,
    began: MonoNs,
    /// The list with which it was accepted.
    confirmed: Seen,
    step: Step,
    marks: u32,
    /// What the last mark says.
    marked: AtStop,
    /// One did not become durable, and that is said until the end (08 §Platform mode).
    lost_a_mark: Option<Moment>,
    /// It waits for nothing of what is open: a session is played, or there is no owner.
    waits_for_nothing: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Judging,
    /// Only the owner's answer ends it from here on.
    Asking,
    /// Since then a mark is on its way.
    Marking(MonoNs),
    /// The owner has said "Quit anyway" at this moment.
    Leaving(MonoNs),
}

impl PlannedStop {
    pub fn new(around: Around) -> Self {
        around.modes.sees_the_sessions();
        Self {
            around,
            state: Mutex::default(),
            changed: Condvar::new(),
            is_over: AtomicBool::new(false),
        }
    }

    pub fn start(self: &Arc<Self>) -> io::Result<JoinHandle<()>> {
        let stop = Arc::clone(self);
        thread::Builder::new()
            .name("planned-stop".to_owned())
            .spawn(move || stop.work())
    }

    /// Ends the thread, and with it whatever a stop still waits for.
    pub fn end(&self) {
        let mut state = self.locked();
        state.is_to_end = true;
        self.wake(&mut state);
    }

    fn wake(&self, state: &mut State) {
        state.has_news = true;
        self.changed.notify_all();
    }

    /// `system.shutdown`, `system.restart`, and the LOAD and the LEAVE of a session. The refusal
    /// carries the list that the owner has to confirm.
    pub fn request(
        &self,
        request: Request,
        token: Option<&str>,
        has_owner: impl FnOnce() -> bool,
    ) -> Result<CommandId, EngineError> {
        let mut state = self.locked();
        if self.is_over() || state.is_to_end {
            return Err(EngineError::Stopped);
        }
        if let Some(answer) = state.answers.get(&request.key) {
            return Ok(answer.clone()?);
        }
        let (id, key) = (request.id, request.key);
        // It ends as the first command asked, so a session that comes second is not played.
        let answer = match (&request.ending, self.around.modes.stopping()) {
            (Ending::Load(_), Some(stopping)) => Err(stopping.into()),
            (_, Some(_)) => Ok(id),
            (_, None) => self.begin(&mut state, request, token, has_owner),
        };
        state.answers.insert(key, answer.clone());
        Ok(answer?)
    }

    fn begin(
        &self,
        state: &mut State,
        request: Request,
        token: Option<&str>,
        has_owner: impl FnOnce() -> bool,
    ) -> Result<CommandId, Refusal> {
        let has_owner = has_owner();
        // What an earlier look still waits for can be old by now.
        state.core.question = None;
        let mut seen = self.look(state, FIRST_LOOK);
        // A LOAD or a Leave replaces the session, so nothing of an unfinished start is lost by it.
        if !matches!(request.ending, Ending::Quit | Ending::Restart) {
            seen.is_start_unfinished = false;
        }
        let mut confirmed = seen.clone();
        // Without an owner nothing can be open.
        if has_owner && seen.needs_confirmation() {
            // A token is good for one try, whatever comes of it.
            let asked = state.asked.take().filter(|it| Some(&*it.token) == token);
            let Some(asked) = asked.filter(|it| !seen.outgrows(&it.seen)) else {
                let asked = self.asked(state, seen);
                let refusal = asked.refusal();
                state.asked = Some(asked);
                return Err(refusal.into());
            };
            confirmed = asked.seen;
        }
        state.asked = None;
        let restarts = request.ending != Ending::Quit;
        tracing::info!(
            "the planned stop begins, and it ends in a {:?}",
            request.ending
        );
        self.around.modes.begin_stop(restarts);
        let id = request.id;
        state.running = Some(Running {
            request,
            began: self.around.clock.mono_ns(),
            confirmed,
            step: Step::Judging,
            marks: 0,
            marked: AtStop::default(),
            lost_a_mark: None,
            waits_for_nothing: self.around.is_played || !has_owner,
        });
        self.wake(state);
        Ok(id)
    }

    /// `system.answer_stop`. It looks nothing up in the journal, which can hang: an answer of an
    /// earlier run is about no stop of this one.
    pub fn answer(
        &self,
        id: CommandId,
        key: IdempotencyKey,
        answer: &AnswerStop,
    ) -> Result<CommandId, EngineError> {
        let mut state = self.locked();
        if let Some(answer) = state.answers.get(&key) {
            return Ok(answer.clone()?);
        }
        let given = self.answered(&mut state, answer).map(|()| id);
        state.answers.insert(key, given.clone());
        Ok(given?)
    }

    fn answered(&self, state: &mut State, answer: &AnswerStop) -> Result<(), Refusal> {
        let step = state.running.as_ref().map(|running| running.step);
        if step != Some(Step::Asking) {
            // Without a stop the modes have none either.
            let stopping = self.around.modes.stopping().map(Into::into);
            return Err(
                stopping.unwrap_or_else(|| Refusal::unknown_id("stop", "PLANNED_STOP".to_owned()))
            );
        }
        match answer {
            AnswerStop::KeepRunning(_) => {
                tracing::info!("the owner keeps Intellect running");
                state.running = None;
                state.asked = None;
                // The state is loaded. An engine whose start failed is halted, and stays so.
                self.around.modes.keep_running(true);
                (self.around.stays)();
            }
            AnswerStop::QuitAnyway(quit) => {
                let seen = self.look(state, FIRST_LOOK);
                self.ask(state, &seen);
                let asked = state.asked.as_ref();
                if let Some(asked) = asked.filter(|it| it.token != quit.token) {
                    return Err(asked.refusal().into());
                }
                tracing::warn!("the owner quits, whatever has not finished");
                self.around.modes.asks(None);
                // Nothing more is decided. What is under way at a broker stays there.
                if let Some(core) = &self.around.core {
                    core.stop();
                }
                // The thread writes another mark, so this answer waits for nobody.
                self.around.modes.takes_the_mark_back();
                self.step(state, Step::Leaving(self.around.clock.mono_ns()));
            }
        }
        self.wake(state);
        Ok(())
    }

    /// Whether the process can end now: the journal is closed behind the mark, or the owner quits
    /// without one.
    pub fn is_over(&self) -> bool {
        self.is_over.load(Ordering::SeqCst)
    }

    /// How a stop that was accepted ends.
    pub fn ending(&self) -> Option<Ending> {
        let state = self.locked();
        let running = state.running.as_ref();
        running.map(|running| running.request.ending.clone())
    }

    /// Waits as long as a stop goes on by itself: until it is over, or until it asks the owner.
    pub fn wait(&self) {
        let goes_on = |state: &mut State| {
            let step = state.running.as_ref().map(|running| running.step);
            step.is_some_and(|step| step != Step::Asking) && !self.is_over() && !state.is_to_end
        };
        drop(self.changed.wait_while(self.locked(), goes_on));
    }

    fn locked(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    // What only the thread does.

    fn work(&self) {
        loop {
            self.round();
            let state = self.locked();
            if state.is_to_end || self.is_over() {
                return;
            }
            let pause = match state.running {
                Some(_) => PAUSE,
                None => IDLE,
            };
            let has_none = |state: &mut State| !mem::take(&mut state.has_news);
            // Whoever asks or answers has the lock meanwhile.
            drop(self.changed.wait_timeout_while(state, pause, has_none));
        }
    }

    /// One look, and what follows from it. It waits for nobody but the core, for a glance.
    pub fn round(&self) {
        let state = &mut *self.locked();
        let Some(running) = &state.running else {
            self.around.modes.sees_the_sessions();
            return;
        };
        let step = running.step;
        let seen = self.look(state, GLANCE);
        match step {
            Step::Judging => self.judge(state, &seen),
            Step::Asking => self.ask(state, &seen),
            Step::Marking(since) => self.marks(state, &seen, since),
            Step::Leaving(since) => self.leaves(state, &seen, since),
        }
    }

    fn judge(&self, state: &mut State, seen: &Seen) {
        let Some(running) = &state.running else {
            return;
        };
        let unfinished = seen.unfinished(&running.confirmed);
        let Some(unfinished) = unfinished.filter(|_| !running.waits_for_nothing) else {
            self.mark(state, seen);
            return self.step(state, Step::Marking(self.around.clock.mono_ns()));
        };
        if unfinished.is_only_news || self.has_passed(running.began, LIMIT) {
            self.step(state, Step::Asking);
            self.ask(state, seen);
            self.changed.notify_all();
        }
    }

    /// Shows what is unfinished now. The token stays as long as nothing is new in the list.
    fn ask(&self, state: &mut State, seen: &Seen) {
        let Some(running) = &state.running else {
            return;
        };
        let left = seen.unfinished(&running.confirmed);
        let left = left.map_or_else(|| seen.with_nothing_left(), |it| it.left);
        let asked = match state.asked.take() {
            Some(old) if old.seen == left => {
                state.asked = Some(old);
                return;
            }
            Some(old) if !left.outgrows(&old.seen) => Asked { seen: left, ..old },
            _ => self.asked(state, left),
        };
        self.around.modes.asks(Some(asked.clone()));
        state.asked = Some(asked);
    }

    /// Writes the mark: what is open now, the last record of this run (10 §2).
    fn mark(&self, state: &mut State, seen: &Seen) {
        let Some(running) = &mut state.running else {
            return;
        };
        let Request { id, key, ending } = &running.request;
        let is_first = running.marks == 0;
        // Once more when the owner has let it wait: the word for the next process is good for a
        // short time only.
        if is_first || matches!(running.step, Step::Leaving(_)) {
            (self.around.leaves_for)(&running.request);
        }
        // A command that comes again in the next run finds its record by the key. That of
        // `player.control` belongs to the records of the run.
        let is_of_the_command = is_first && matches!(ending, Ending::Quit | Ending::Restart);
        let (id, key) = (*id, *key);
        let key = match is_of_the_command {
            true => key,
            false => IdempotencyKey::of(format!("PLANNED_STOP {key} {}", running.marks).as_bytes()),
        };
        running.marks += 1;
        running.marked = seen.at.open.clone();
        // What it answers from here on is newer than the mark.
        state.core.question = None;
        state.core.is_new = false;
        let open = &seen.at.open;
        let positions = open.positions.iter().map(|it| it.shown.clone());
        let orders = open.orders.iter().map(|it| it.shown.clone());
        let modes = &self.around.modes;
        modes.mark((id, key), positions.collect(), orders.collect());
    }

    /// The mark is on its way to the disk. Until it is there decisions go on.
    fn marks(&self, state: &mut State, seen: &Seen, since: MonoNs) {
        let Some(running) = &mut state.running else {
            return;
        };
        let mut open = seen.clone();
        // The mark itself is what waits.
        open.has_uncommitted = false;
        open.hangs = None;
        if !running.waits_for_nothing && open.unfinished(&running.confirmed).is_some() {
            running.step = Step::Judging;
            return;
        }
        let mark = self.around.modes.mark_is();
        let is_late = self.has_passed(since, NO_ANSWER);
        // The core can have decided something before the mark that it had not said by then.
        let has_said_all = running.waits_for_nothing || state.core.is_new || self.has_no_core();
        if mark == Mark::Durable && has_said_all {
            let marked = &running.marked;
            let is_right =
                seen.at.open.positions == marked.positions && seen.at.open.orders == marked.orders;
            if (is_right || running.waits_for_nothing) && self.around.modes.seal() {
                return self.is_now_over();
            }
            if running.marks < MARKS {
                return self.mark(state, seen);
            }
        } else if mark != Mark::Lost && !is_late {
            return;
        }
        if running.waits_for_nothing {
            return self.is_now_over();
        }
        running.step = Step::Judging;
        // A trading core that says nothing is no fault of the journal, and the list names it.
        if mark != Mark::Durable || running.marks >= MARKS {
            tracing::error!("the mark of the planned stop is not the last record of the journal");
            running.lost_a_mark = Some(self.now());
        }
    }

    fn has_no_core(&self) -> bool {
        self.around.core.is_none()
    }

    /// The owner quits: with a mark when the journal takes one in time, and without one otherwise.
    /// Then the next start finds a stop that nobody planned.
    fn leaves(&self, state: &mut State, seen: &Seen, since: MonoNs) {
        let mark = self.around.modes.mark_is();
        if mark == Mark::Durable && self.around.modes.seal() {
            return self.is_now_over();
        }
        if mark == Mark::Lost || self.has_passed(since, NO_ANSWER) {
            tracing::error!("Intellect ends without the mark of a planned stop");
            return self.is_now_over();
        }
        if mark == Mark::Durable {
            self.mark(state, seen);
        }
    }

    fn is_now_over(&self) {
        if let Some(core) = &self.around.core {
            core.stop();
        }
        tracing::info!("the planned stop is over");
        self.is_over.store(true, Ordering::SeqCst);
        self.changed.notify_all();
    }

    fn step(&self, state: &mut State, step: Step) {
        if let Some(running) = &mut state.running {
            running.step = step;
        }
    }

    fn has_passed(&self, since: MonoNs, limit: Duration) -> bool {
        let passed = self.around.clock.mono_ns().0.saturating_sub(since.0);
        u128::from(passed.max(0).unsigned_abs()) >= limit.as_nanos()
    }

    fn now(&self) -> Moment {
        Moment {
            mono: self.around.clock.mono_ns(),
            ts: self.around.time.ts_ns(),
        }
    }

    fn asked(&self, state: &mut State, seen: Seen) -> Asked {
        state.tokens += 1;
        // No other run has the same one: it would confirm a list that nobody has seen.
        let (ts, mono) = (self.around.clock.ts_ns(), self.around.clock.mono_ns());
        let token = format!("STOP {} {} {}", ts.0, mono.0, state.tokens);
        Asked {
            token: format!("st_{}", IdempotencyKey::of(token.as_bytes())),
            seen,
        }
    }

    /// `wait`: how long the trading core may take for its answer.
    fn look(&self, state: &mut State, wait: Duration) -> Seen {
        let modes = &self.around.modes;
        let is_silent = self.hears_the_core(&mut state.core, wait);
        state.commit = modes.waits_behind().map(|durable| match state.commit {
            Some(since) if since.durable == durable => since,
            _ => Since {
                durable,
                at: self.now(),
            },
        });
        let has_none = |since: &Moment| self.has_passed(since.mono, NO_ANSWER);
        let lost = state.running.as_ref().and_then(|it| it.lost_a_mark);
        let commit = lost.or(state.commit.map(|it| it.at).filter(has_none));
        let core = state.core.question.as_ref().map(|(_, asked)| *asked);
        let commit = commit.map(|since| (HaltCause::JournalAppendFailures, since.ts));
        let core = core.filter(has_none);
        let core = core.map(|since| (HaltCause::EngineHeartbeatAge, since.ts));
        Seen {
            in_window: is_in_window(&self.around.registry, self.around.time.ts_ns()),
            is_silent,
            is_start_unfinished: matches!(
                modes.platform_mode(),
                PlatformMode::Booting | PlatformMode::Replaying | PlatformMode::Reconciling
            ),
            at: state.core.last.clone(),
            halts: modes.latched(),
            hangs: commit.or(core),
            has_uncommitted: state.commit.is_some(),
            is_only_unwritten: false,
        }
    }

    /// Takes the answer of the trading core and asks for the next one. `true`: it has not said what
    /// is open now.
    fn hears_the_core(&self, word: &mut CoreWord, wait: Duration) -> bool {
        let Some(core) = &self.around.core else {
            return false;
        };
        if word.has_ended {
            return true;
        }
        let question = word.question.take();
        let (question, asked) = question.unwrap_or_else(|| (core.at_stop(), self.now()));
        match question.recv_timeout(wait) {
            Ok(open) => {
                word.last = open;
                word.is_new = true;
                false
            }
            // A lap can take longer than a glance. Until then its last word stands.
            Err(RecvTimeoutError::Timeout) => {
                word.question = Some((question, asked));
                wait >= FIRST_LOOK || self.has_passed(asked.mono, FIRST_LOOK)
            }
            Err(RecvTimeoutError::Disconnected) => {
                word.has_ended = true;
                true
            }
        }
    }
}

//! What the other threads hand to the trading core. Each kind has its own place with its own bound,
//! so none can push another one out, and the core takes them in its order (04 §4).

pub(super) mod watch;

use super::entry::Offer;
use super::manual::{Consent, Order, Placed};
use super::owner::{LeftOut, NotCancelled, Word};
use super::trace::OrderTrace;
use crate::config_authority::SeenVenue;
use crate::failure::Resumed;
use crate::trades::Newest;
use api::read::trades::AccountView;
use api::types::trading::Preflight;
use intellect_core::event::Record;
use intellect_core::id::OrderId;
use intellect_core::market_types::{MarketSnapshot, OptionState};
use intellect_core::num::{Money, Px};
use intellect_core::reason::Reason;
use intellect_core::scope::{AccountRef, VenueId};
use intellect_core::signal_types::Decision;
use intellect_core::time::{MonoNs, TsNs};
use intellect_core::trading_types::CancelCause;
use std::collections::VecDeque;
use std::error::Error;
use std::fmt;
use std::mem;
use std::num::NonZeroU32;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use storage::emergency::{EmergencyWriter, Told};
use storage::journal::{Answer, Replayed};
use trading::account::{AtStop, OpenExit, OpenGap, OwnerCommand, Refusal};
use trading::alert_policy::can_be_critical;
use trading::risk::Now;
use trading::signal::plan::Plan;
use watch::Beats;

/// How many commands of the owner can wait, and how many plans and proposals together.
pub(super) const WAITING: usize = 64;

/// How many traces can wait for whoever measures.
const TRACES: usize = 1_024;

/// How many records that the journal did not take can wait for their alerts.
const UNRECORDED: usize = 1_024;

/// The way to the trading core, for every other thread. Once the core has ended, everybody who asks
/// or waits gets [`Stopped`].
#[derive(Clone, Default)]
pub struct ToCore(pub(super) Arc<Inbox>);

/// The trading core has ended. What was asked of it did not happen, or nobody knows any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped;

/// A proposal that the core did not take. Its sender has it back.
#[derive(Debug)]
pub enum NotTaken {
    /// So many wait already that this one would be late.
    Full(Box<Offer>),
    Stopped(Box<Offer>),
    /// Its configuration is not the one that the proposal names. The trade would exit by values
    /// that no record names.
    OtherConfig(Box<Offer>),
}

/// A Decision that the core did not take, so it has no record.
#[derive(Debug)]
pub enum NotRecorded {
    /// So many wait already. Its sender has it back.
    Full(Box<Decision>),
    Stopped,
}

/// What the owner asks, with the way back. The core never waits for the one who asked.
pub(super) enum Request {
    Cancel {
        command: OwnerCommand,
        order_id: OrderId,
        cause: CancelCause,
        answer: SyncSender<Result<(), Refusal>>,
    },
    Owner {
        command: OwnerCommand,
        word: Word,
        answer: SyncSender<Result<LeftOut, Refusal>>,
    },
    LeftOut {
        at: TsNs,
        answer: SyncSender<(LeftOut, NotCancelled)>,
    },
    Check {
        order: Order,
        answer: SyncSender<Result<Box<Preflight>, Reason>>,
    },
    Place {
        command: OwnerCommand,
        order: Order,
        consent: Consent,
        answer: SyncSender<Result<Placed, Reason>>,
    },
    Modify {
        command: OwnerCommand,
        order_id: OrderId,
        terms: (Option<Px>, Option<NonZeroU32>),
        answer: SyncSender<Result<(), Refusal>>,
    },
    CancelAll {
        command: OwnerCommand,
        answer: SyncSender<Result<NotCancelled, Refusal>>,
    },
    /// What is open at every venue.
    Open(SyncSender<Vec<SeenVenue>>),
    /// The owner's Resume after a failed commit. The record is its own, and it is the last one that
    /// the journal gets.
    Resume(Box<Record>, SyncSender<Resumed>),
}

/// What the threads of the two logs say about a failure, beside the word of the journal.
pub(super) enum OfTheFile {
    Told(Told),
    /// The journal has committed what a Resume has brought it.
    Replayed(Replayed),
    /// The emergency log has not answered in time.
    Silent,
}

/// What a planned stop has to know of the core (08 §Platform mode).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct OpenAtStop {
    pub open: AtStop,
    /// Nobody knows what is open there.
    pub venues_not_ready: Vec<VenueId>,
    /// One of them is connected, and only its comparison shows whether an exit must run.
    pub is_comparing: bool,
    /// Something that was decided has no durable record yet, or has not left.
    pub has_unwritten: bool,
}

/// In one queue, because a proposal is judged by the plan that is in force when its turn comes
/// (12 §9.5).
pub(super) enum Planned {
    Plan(Arc<Plan>, SyncSender<()>),
    /// With what the core waited for when it last passed the proposal by.
    Offer(Box<Offer>, Option<&'static str>, SyncSender<Box<Decision>>),
    /// A Decision that ended before it became a proposal. It only needs its record.
    Ended(Box<Decision>),
}

#[derive(Default)]
pub(super) struct Inbox {
    places: Mutex<Places>,
    /// Something has come in for the core.
    came: Condvar,
    /// There is room again.
    went: Condvar,
    /// What the pages show of the accounts, with a lock of its own. Nobody waits for a new one.
    pub(super) view: Newest<AccountView>,
}

/// What makes the core go on.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Pace {
    /// Whatever comes in, and the time. So it is in every normal start.
    #[default]
    Free,
    /// A day is played, and the core works at its turn.
    Works,
    /// The same, and it has done all that the moment gives.
    Rests,
    /// It rested and has taken a request or a plan, or made a command itself, since. What that makes
    /// is stored and sent before the next turn, so the day stands meanwhile (33 §5). A proposal still
    /// waits for its turn.
    Owes,
}

#[derive(Default)]
struct Places {
    /// The last word of the journal writer. Each `Durable` says everything that the one before it
    /// said, and nothing comes after `Failed`.
    answer: Option<Answer>,
    /// The emergency log, until the core takes it.
    emergency: Option<Arc<EmergencyWriter>>,
    /// In the order in which it was said. The core has asked for each, so there are few.
    of_the_file: VecDeque<OfTheFile>,
    requests: VecDeque<Request>,
    planned: VecDeque<Planned>,
    /// Who asks what is open. Their own place, so that they find room whatever the core does.
    at_stop: Vec<SyncSender<OpenAtStop>>,
    market: Option<Arc<MarketSnapshot>>,
    /// The newest of each contract since that snapshot. A list, because their order decides what
    /// fills first at the simulator, and it has to be the same in every run (REQ-A-012).
    quotes: Vec<Arc<OptionState>>,
    has_news: bool,
    pace: Pace,
    /// The moment of a turn that the core has not begun yet.
    turn: Option<Now>,
    /// Somebody wants the core to end.
    is_to_end: bool,
    has_ended: bool,
    /// What goes the other way: nobody has taken these yet.
    traces: VecDeque<OrderTrace>,
    lost_traces: u64,
    named: Option<Named>,
    unrecorded: Vec<Record>,
    observed: Option<Observed>,
    beats: Beats,
}
impl Places {
    /// The core of a played day rests no more: something of the moment before is still to be stored
    /// and sent (33 §5). In a normal start nothing changes.
    fn owes(&mut self) {
        if self.pace == Pace::Rests {
            self.pace = Pace::Owes;
        }
    }
}

/// What only the core knows of the invariants of 20. It says so once a second and does nothing
/// about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Observed {
    /// On the clock of the core. An old word says nothing about now.
    pub at: MonoNs,
    /// Orders that were settled with the broker and can still bring a late fill.
    pub late_fills: u64,
    /// By how much the open risk is above the risk capital. `None` when nobody can say it.
    pub over_capital: Option<Money>,
    /// For how long a position has had no full cover, the longest of them.
    pub without_cover: Duration,
}

/// What the owner has to be told of now and no record says (17 §1).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Named {
    pub exits: Vec<OpenExit>,
    /// Positions without cover of which no record tells the owner (13 §6, 17 §3).
    pub gaps: Vec<OpenGap>,
    /// Accounts that a report named and the core does not have, since its start.
    pub strangers: Vec<AccountRef>,
}

impl ToCore {
    /// The accounts as they were after the last lap that did something. Empty before the first one.
    pub(crate) fn view(&self) -> Newest<AccountView> {
        self.0.view.clone()
    }

    /// For `JournalWriter::start_telling`. It returns at once.
    pub fn answered(&self, answer: Answer) {
        self.0.put(|places| {
            if !matches!(places.answer, Some(Answer::Failed { .. })) {
                places.answer = Some(answer);
            }
        });
    }

    /// The core that starts next records its failures here (10 §2).
    pub(crate) fn writes_to(&self, emergency: Arc<EmergencyWriter>) {
        self.0.put(|places| places.emergency = Some(emergency));
    }

    /// For `EmergencyWriter::start`. It returns at once.
    pub(crate) fn told(&self, told: Told) {
        self.0
            .put(|places| places.of_the_file.push_back(OfTheFile::Told(told)));
    }

    pub(super) fn replayed(&self, replayed: Replayed) {
        let replayed = OfTheFile::Replayed(replayed);
        self.0.put(|places| places.of_the_file.push_back(replayed));
    }

    /// The modes have a record for the emergency log.
    pub(crate) fn wake(&self) {
        self.0.put(|_| {});
    }

    /// The owner's Resume after a failed commit. It returns when the journal has everything.
    pub(crate) fn resume(&self, record: Record) -> Result<Resumed, Stopped> {
        self.ask(|answer| Request::Resume(Box::new(record), answer))
    }

    /// Hands a proposal over and never waits. The Decision comes back when the core has made it,
    /// and an error in its place says that there will be none. A proposal that is older than an
    /// approval holds when its turn comes is not approved any more.
    pub fn propose(&self, offer: Box<Offer>) -> Result<Receiver<Box<Decision>>, NotTaken> {
        if offer.config.version() != offer.proposed.proposal().config {
            return Err(NotTaken::OtherConfig(offer));
        }
        let (answer, decided) = sync_channel(1);
        let mut places = self.0.lock();
        if places.has_ended {
            return Err(NotTaken::Stopped(offer));
        }
        if places.planned.len() >= WAITING {
            return Err(NotTaken::Full(offer));
        }
        let offer = Planned::Offer(offer, None, answer);
        places.planned.push_back(offer);
        self.0.wake(places);
        Ok(decided)
    }

    /// Hands over a Decision that ended before it became a proposal, for its record. It keeps its
    /// place among the proposals, and it never waits.
    pub fn record(&self, ended: Box<Decision>) -> Result<(), NotRecorded> {
        let mut places = self.0.lock();
        if places.has_ended {
            return Err(NotRecorded::Stopped);
        }
        if places.planned.len() >= WAITING {
            return Err(NotRecorded::Full(ended));
        }
        places.planned.push_back(Planned::Ended(ended));
        self.0.wake(places);
        Ok(())
    }

    /// Puts a plan in the place of the one in force. After it returns no proposal is judged by the
    /// old one, and no entry that only the old one allowed can leave any more.
    pub fn activate(&self, plan: Arc<Plan>) -> Result<(), Stopped> {
        let (answer, taken) = sync_channel(1);
        self.wait_for_room(|places| &mut places.planned, Planned::Plan(plan, answer))?;
        taken.recv().map_err(|_| Stopped)
    }

    /// The owner wants an order dead (13 §5c).
    pub fn cancel(
        &self,
        command: OwnerCommand,
        order_id: OrderId,
        cause: CancelCause,
    ) -> Result<Result<(), Refusal>, Stopped> {
        self.ask(|answer| Request::Cancel {
            command,
            order_id,
            cause,
            answer,
        })
    }

    /// What is open at every venue, for `ConfigAuthority::activate`. A core that has ended sees no
    /// venue, so nothing counts as flat.
    pub fn open(&self) -> Vec<SeenVenue> {
        self.ask(Request::Open).unwrap_or_default()
    }

    /// What is open now, for the planned stop. It never waits: a core that hangs does not answer,
    /// and one that has ended closes the way back.
    pub(crate) fn at_stop(&self) -> Receiver<OpenAtStop> {
        let (answer, answered) = sync_channel(1);
        self.0.put(|places| places.at_stop.push(answer));
        answered
    }

    /// The newest snapshot. It is newer than every quote that came before it.
    pub fn market(&self, market: Arc<MarketSnapshot>) {
        self.0.put(|places| {
            places.market = Some(market);
            places.quotes.clear();
        });
    }

    /// A contract has changed since the last snapshot. A side that the feed has lost is missing.
    pub fn quote(&self, state: Arc<OptionState>) {
        self.0.put(|places| {
            let mut quotes = places.quotes.iter_mut();
            match quotes.find(|it| it.contract == state.contract) {
                Some(older) => *older = state,
                None => places.quotes.push(state),
            }
        });
    }

    /// Every trace that is complete and that nobody has taken yet, also after the end, and how many
    /// there were no room for since the start.
    pub fn traces(&self) -> (Vec<OrderTrace>, u64) {
        let mut places = self.0.lock();
        (places.traces.drain(..).collect(), places.lost_traces)
    }

    /// For Notify: what the core names, `None` when that is what it has named before, and the
    /// records that it could not write.
    pub(crate) fn left_for_notify(&self) -> (Option<Named>, Vec<Record>) {
        let mut places = self.0.lock();
        (places.named.take(), mem::take(&mut places.unrecorded))
    }

    /// What the core would leave here.
    #[cfg(test)]
    pub(crate) fn says(&self, observed: Observed) {
        self.0.observes(observed);
    }

    #[cfg(test)]
    pub(crate) fn leaves(&self, trace: OrderTrace) {
        self.0.lock().traces.push_back(trace);
    }

    #[cfg(test)]
    pub(crate) fn is_gone(&self) {
        self.0.lock().has_ended = true;
    }

    /// For the invariants: what the core has said last, `None` before its first word.
    pub(crate) fn observed(&self) -> Result<Option<Observed>, Stopped> {
        let places = self.0.lock();
        match places.has_ended {
            true => Err(Stopped),
            false => Ok(places.observed),
        }
    }

    /// Lets the core end after the lap that it is in.
    pub fn stop(&self) {
        self.0.put(|places| places.is_to_end = true);
    }

    pub(super) fn ask<A>(
        &self,
        request: impl FnOnce(SyncSender<A>) -> Request,
    ) -> Result<A, Stopped> {
        let (answer, answered) = sync_channel(1);
        self.wait_for_room(|places| &mut places.requests, request(answer))?;
        answered.recv().map_err(|_| Stopped)
    }

    fn wait_for_room<T>(
        &self,
        queue: impl Fn(&mut Places) -> &mut VecDeque<T>,
        item: T,
    ) -> Result<(), Stopped> {
        // The end empties every queue, so nobody waits longer than that.
        let is_full = |places: &mut Places| queue(places).len() >= WAITING;
        let places = self.0.went.wait_while(self.0.lock(), is_full);
        let mut places = places.unwrap_or_else(PoisonError::into_inner);
        if places.has_ended {
            return Err(Stopped);
        }
        queue(&mut places).push_back(item);
        self.0.wake(places);
        Ok(())
    }
}

impl Inbox {
    fn lock(&self) -> MutexGuard<'_, Places> {
        self.places.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// After the end nobody reads it any more.
    fn put(&self, change: impl FnOnce(&mut Places)) {
        let mut places = self.lock();
        if !places.has_ended {
            change(&mut places);
            self.wake(places);
        }
    }

    fn wake(&self, mut places: MutexGuard<'_, Places>) {
        places.has_news = true;
        drop(places);
        self.came.notify_one();
    }

    // What only the core calls.

    /// Returns when something has come in, or after this time. Nothing is decided by it: a lap
    /// reads the clock itself.
    pub fn wait(&self, at_most: Duration) {
        let has_none = |places: &mut Places| !places.has_news;
        let waited = self.came.wait_timeout_while(self.lock(), at_most, has_none);
        let (mut places, _) = waited.unwrap_or_else(PoisonError::into_inner);
        places.has_news = false;
    }

    pub fn is_to_end(&self) -> bool {
        self.lock().is_to_end
    }

    /// The word of the journal. In a played day [`Self::answer_from`] gives it.
    pub fn answer(&self) -> Option<Answer> {
        let mut places = self.lock();
        let is_free = places.pace == Pace::Free;
        places.answer.take_if(|_| is_free)
    }

    pub fn emergency(&self) -> Option<Arc<EmergencyWriter>> {
        self.lock().emergency.take()
    }

    pub fn of_the_file(&self) -> Option<OfTheFile> {
        self.lock().of_the_file.pop_front()
    }

    pub fn request(&self) -> Option<Request> {
        self.make_room(|places| {
            let request = places.requests.pop_front()?;
            places.owes();
            Some(request)
        })
    }

    /// The next plan or proposal. `kept_by` names what no proposal may be judged before. Then the
    /// first plan goes past those in front of it: the owner's pause must not wait for them.
    pub fn planned(&self, kept_by: Option<&'static str>) -> Option<Planned> {
        self.make_room(|places| {
            for one in &mut places.planned {
                if let Planned::Offer(_, waits_for, _) = one {
                    *waits_for = kept_by.or(*waits_for);
                }
            }
            // A proposal of a played day is judged in a turn, at the time of that turn.
            let is_at_rest = matches!(places.pace, Pace::Rests | Pace::Owes);
            let has_turn = !is_at_rest && places.turn.is_none();
            let is_free = kept_by.is_none() && has_turn;
            let is_next = |one: &Planned| is_free || matches!(one, Planned::Plan(..));
            let next = places.planned.iter().position(is_next)?;
            // At rest only a plan goes, and the entries that it ends leave before the next turn.
            places.owes();
            places.planned.remove(next)
        })
    }

    pub fn stop_asks(&self) -> Vec<SyncSender<OpenAtStop>> {
        mem::take(&mut self.lock().at_stop)
    }

    pub fn news(&self) -> (Option<Arc<MarketSnapshot>>, Vec<Arc<OptionState>>) {
        let mut places = self.lock();
        // The market of a turn is not seen before its time is set.
        if places.turn.is_some() {
            return (None, Vec::new());
        }
        let quotes = mem::take(&mut places.quotes);
        (places.market.take(), quotes)
    }

    /// Keeps a trace for whoever measures. Without room it is lost, and counted: no order waits for
    /// that.
    pub fn traced(&self, trace: OrderTrace) {
        let mut places = self.lock();
        if places.traces.len() < TRACES {
            places.traces.push_back(trace);
        } else {
            places.lost_traces += 1;
        }
    }

    /// The newest list is the whole truth, so it takes the place of the one before.
    pub fn names(&self, named: Named) {
        self.lock().named = Some(named);
    }

    pub fn observes(&self, observed: Observed) {
        self.lock().observed = Some(observed);
    }

    /// Without room the oldest ones that ask nothing of the owner are lost for the alerts. One that
    /// can raise a CRITICAL alert always stays, also above the limit: only a few follow a halt.
    pub fn not_recorded(&self, records: Vec<Record>) {
        let unrecorded = &mut self.lock().unrecorded;
        unrecorded.extend(records);
        // The newest one stays whatever it is.
        let newest = unrecorded.len().saturating_sub(1);
        let mut too_many = unrecorded.len().saturating_sub(UNRECORDED);
        let mut at = 0;
        unrecorded.retain(|record| {
            let stays = too_many == 0 || at == newest || can_be_critical(&record.event);
            too_many -= usize::from(!stays);
            at += 1;
            stays
        });
    }

    /// Whoever waits for room or for an answer hears that there will be none.
    pub fn end(&self) {
        let mut places = self.lock();
        let traces = mem::take(&mut places.traces);
        *places = Places {
            has_ended: true,
            is_to_end: places.is_to_end,
            traces,
            lost_traces: places.lost_traces,
            named: places.named.take(),
            unrecorded: mem::take(&mut places.unrecorded),
            ..Places::default()
        };
        drop(places);
        self.went.notify_all();
    }

    // The turns of a played day.

    /// From here on the core works by its turns. Its start is the first one.
    pub fn is_played(&self) {
        self.lock().pace = Pace::Works;
    }

    /// Gives the core a moment, and returns when it rests again. The core never waits for this.
    pub fn turn(&self, at: Now, market: Option<Arc<MarketSnapshot>>) -> Result<(), Stopped> {
        self.begins(at, market)?;
        self.rested().map(drop)
    }

    /// Gives it when the core rests, and waits for nothing after that.
    pub fn begins(&self, at: Now, market: Option<Arc<MarketSnapshot>>) -> Result<(), Stopped> {
        let mut places = self.rested()?;
        places.turn = Some(at);
        places.pace = Pace::Works;
        if market.is_some() {
            places.market = market;
            places.quotes.clear();
        }
        self.wake(places);
        Ok(())
    }

    /// Whether the core of a played day has still something to do at its moment.
    pub fn works(&self) -> bool {
        self.lock().pace == Pace::Works
    }
    /// The core has made a command while it rested: as after a request, the day stands until the
    /// command is stored and sent.
    pub fn owes(&self) {
        self.lock().owes();
    }

    fn rested(&self) -> Result<MutexGuard<'_, Places>, Stopped> {
        let works = |places: &mut Places| matches!(places.pace, Pace::Works | Pace::Owes);
        let places = self.went.wait_while(self.lock(), works);
        let places = places.unwrap_or_else(PoisonError::into_inner);
        if places.has_ended {
            return Err(Stopped);
        }
        Ok(places)
    }

    pub fn begin_turn(&self) -> Option<Now> {
        self.lock().turn.take()
    }

    /// The word of the journal when it is about each record up to `needed`, or says that nothing
    /// more will be stored. `None`: one of them has not been handed over yet.
    pub fn answer_from(&self, needed: Option<u64>) -> Option<Answer> {
        self.lock().answer.take_if(|answer| match answer {
            Answer::Durable(seq) => needed.is_some_and(|needed| needed <= *seq),
            Answer::Failed { .. } => true,
        })
    }

    /// The core has done all that its moment gives. What came in meanwhile is seen before that.
    pub fn rests(&self) {
        let mut places = self.lock();
        if !places.has_news && places.turn.is_none() {
            places.pace = Pace::Rests;
            self.went.notify_all();
        }
    }

    fn make_room<T>(&self, take: impl FnOnce(&mut Places) -> Option<T>) -> Option<T> {
        let taken = take(&mut self.lock());
        if taken.is_some() {
            self.went.notify_all();
        }
        taken
    }
}

impl fmt::Display for Stopped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the trading core has ended")
    }
}

impl Error for Stopped {}

//! From a failed commit to the owner's Resume, or to a start in its place (10 §2, ADR-0057). Journal,
//! emergency log and simulated broker are the real ones. A commit fails by a record that contradicts
//! the tables, and an append by the word of the test in the place of its "yes".

mod by_hand;
mod inbox;
mod matrix;
mod runs;
mod watched;

use super::alerts::{GAP, Told as ToldToTheOwner};
use super::exits::restored;
use super::planned_stop::Planned;
use super::*;
use crate::engine::EngineError;
use crate::failure;
use crate::mode_controller::blocks::{Disk, disk_space_low};
use bench::{command, owner_command, venue_of};
use intellect_core::event::{
    AllocationChanged, ModeChanged, OrderCancelRequested, OrderCreated, OrderNotAccepted,
    OrderNotSent, ProtectionChanged, TradePlanned,
};
use intellect_core::id::TradeId;
use intellect_core::num::Pct;
use intellect_core::time::VirtualClock;
use intellect_core::trading_types::{
    DurableCommand, LadderState, Management, NativeOrderIdentity, OrderPurpose, OrderTerms,
    ProtectionState, ReplaceMode, VenueCommand, VenueOrder,
};
use serde_json::json;
use std::collections::BTreeSet;
use std::fs;
use std::mem;
use std::num::NonZeroU32;
use std::sync::Mutex;
use storage::emergency::{AppendError, EmergencyWriter, Told};
use storage::paths::DataDir;
use storage::sql_for_tests::{emergency_records, hold};
use trading::account::{NotFlat, Policy, Why};

/// How the emergency log answers.
#[derive(Default)]
struct Answers {
    fails: bool,
    /// No append has an answer.
    hangs: bool,
    /// What it would have said while it hung.
    held: Vec<Told>,
}

/// A core with both logs, whose laps the test makes.
struct Both {
    bench: Bench,
    answers: Arc<Mutex<Answers>>,
    writer: Arc<EmergencyWriter>,
    /// Every command is written down with the records that were durable when it left.
    sent: Arc<Mutex<Vec<Vec<Record>>>>,
    /// Commands of the owner and records of the test so far.
    count: u32,
}

/// Everything that a run leaves: its folder, its clock and its broker.
type Left = (bench::Temp, Arc<VirtualClock>, bench::Probe);

/// The records of the emergency log. A second writer would lay the file out in the middle of a reset.
fn in_the_file(dir: &DataDir) -> Vec<Record> {
    emergency_records(dir).unwrap()
}

fn in_the_journal(dir: &DataDir) -> Vec<Record> {
    let records = Reader::open(dir).unwrap().records_after(0).unwrap();
    records.into_iter().map(|(_, record)| record).collect()
}

type Started = (Setup, Arc<EmergencyWriter>, Arc<Mutex<Answers>>);

/// Starts on this folder, and what was in the emergency log is in the journal by then.
fn starts(left: Left, seed: u64) -> Result<Started, String> {
    let to_core = ToCore::default();
    let told = to_core.clone();
    let answers = Arc::new(Mutex::new(Answers::default()));
    let own = Arc::clone(&answers);
    let mut writer = Err(String::new());
    let is_open = |dir: &DataDir, journal: &JournalWriter, to_core: &ToCore| {
        let told = to_core.clone();
        let opened = failure::open(dir, journal, move |it| {
            let mut answers = own.lock().unwrap();
            let it = match it {
                Told::Appended(number, Ok(())) if answers.fails => {
                    Told::Appended(number, Err(AppendError::Full))
                }
                other => other,
            };
            match (answers.hangs, &it) {
                (true, Told::Appended(..)) => answers.held.push(it),
                _ => told.told(it),
            }
        });
        writer = opened.map(Arc::new).map_err(|error| error.to_string());
    };
    let journal = (move |answer| told.answered(answer), is_open);
    let setup = Setup::on(left, seed, to_core, journal);
    let writer = writer?;
    setup.to_core.writes_to(Arc::clone(&writer));
    Ok((setup, writer, answers))
}

/// A wait of some seconds, and quick when it is over soon.
const TRIES: u32 = 11_000;

fn pause(tries: u32) {
    match tries {
        0..1_000 => thread::yield_now(),
        _ => thread::sleep(Duration::from_millis(1)),
    }
}

impl Both {
    /// The core with its account and its market known.
    fn new() -> Self {
        Self::with(|_| ()).0
    }

    /// And what this makes before the core is there.
    fn with<T>(before: impl FnOnce(&Setup) -> T) -> (Self, T) {
        let clock = Setup::clock();
        let left = (bench::Temp::new(), Arc::clone(&clock), venue_of(&clock));
        let (setup, writer, answers) = starts(left, 7).unwrap();
        setup.parts.modes.ready();
        let made = before(&setup);
        let mut both = Self::of(setup.build(), writer, answers);
        both.settles();
        both.bench.show(&MARKET);
        both.settles();
        (both, made)
    }

    fn of(bench: Bench, writer: Arc<EmergencyWriter>, answers: Arc<Mutex<Answers>>) -> Self {
        let both = Self {
            bench,
            answers,
            writer,
            sent: Arc::default(),
            count: 1_000,
        };
        let path = both.bench.temp.0.path().to_owned();
        let (sent, dir) = (Arc::clone(&both.sent), DataDir::open(Some(&path)).unwrap());
        both.bench.venue.lock().at_send = Some(Box::new(move || {
            let mut known = in_the_journal(&dir);
            known.extend(in_the_file(&dir));
            sent.lock().unwrap().push(known);
        }));
        both
    }

    /// With a position whose sell rests.
    fn with_a_position() -> (Self, OrderCreated) {
        let mut both = Self::new();
        let sell = both.buys();
        (both, sell)
    }

    /// Gives the sell of the new position.
    fn buys(&mut self) -> OrderCreated {
        self.bench.approved(CALL);
        self.settles();
        self.bench.quote((CALL, "3.60", "3.70"));
        self.settles();
        let sell = self.last_sell();
        assert_eq!(self.bench.state(sell.order_id), Some(OrderState::Acked));
        self.bench.show(&MARKET);
        self.settles();
        sell
    }

    fn records_of_the_core(&self) -> Vec<Record> {
        in_the_journal(&self.bench.temp.0)
    }

    /// The newest sell that any of the logs has.
    fn last_sell(&self) -> OrderCreated {
        let mut all = self.records_of_the_core();
        all.extend(in_the_file(&self.bench.temp.0));
        let mut sells = all.into_iter().filter_map(|it| match it.event {
            Event::OrderCreated(created) if created.terms.side == Side::Sell => Some(created),
            _ => None,
        });
        sells.next_back().unwrap()
    }

    /// Laps until neither of the two logs has anything more to say and nothing comes of a lap.
    fn settles(&mut self) {
        let mut quiet = 0;
        for tries in 0..TRIES {
            let has_worked = self.bench.lap();
            let core = &self.bench.core;
            let is_hung = self.answers.lock().unwrap().hangs;
            let waits = core.failure.waits() && !is_hung;
            let is_written = core.has_failed
                || self.bench.journal.durable_seq() == core.durable_seq
                    && core.unwritten.is_empty();
            let last = self.bench.journal.hand_over(Vec::new());
            let is_heard = last.is_ok_and(|last| last.end - 1 == core.durable_seq);
            let is_done = is_written && (is_heard || core.has_failed) && !waits;
            quiet = if is_done && !has_worked { quiet + 1 } else { 0 };
            if quiet > 2 {
                return;
            }
            pause(tries);
        }
        let core = &self.bench.core;
        panic!(
            "it never comes to rest: {} waits for {:?}",
            core.failure.waits(),
            core.waiting.iter().map(|it| it.place).collect::<Vec<_>>()
        );
    }

    /// So many tenths of a second go by.
    fn goes_on(&mut self, tenths: u32) {
        for _ in 0..tenths {
            self.bench.advance(TICK);
            self.settles();
        }
    }

    fn next(&mut self) -> u32 {
        self.count += 1;
        self.count
    }

    /// A record about an order that no table has: the whole commit fails.
    fn poison(&mut self) -> Record {
        let at = self.bench.clock.ts_ns();
        let ids = &mut self.bench.offers;
        let event_id = EventId::draw(ids, at).unwrap();
        let order_id = OrderId::draw(ids, at).unwrap();
        Record {
            event_id,
            stream: Stream::Account(simulated("RUN1")),
            ts_ns: at,
            mono_ns: self.bench.clock.mono_ns(),
            causation_id: None,
            correlation_id: None,
            idempotency_key: IdempotencyKey::of(event_id.as_bytes()),
            event: Event::OrderNotAccepted(OrderNotAccepted { order_id }),
        }
    }

    /// The next commit fails. The core has not heard of it.
    fn journal_fails(&mut self) {
        let poison = self.poison();
        let _ = self.bench.journal.hand_over(vec![poison]);
        let journal = &self.bench.journal;
        for tries in 0..TRIES {
            if journal.hand_over(Vec::new()).is_err() {
                return;
            }
            pause(tries);
        }
        panic!("the commit does not fail");
    }

    /// The journal has taken what this makes, and then its commit fails.
    fn fails_behind(&mut self, act: impl FnOnce(&mut Self)) {
        let held = hold(&self.bench.temp.0).unwrap();
        let poison = self.poison();
        self.bench.journal.hand_over(vec![poison]).unwrap();
        act(self);
        assert!(!self.bench.core.has_failed);
        drop(held);
        self.journal_fails();
        self.settles();
        assert!(self.bench.core.has_failed);
    }

    /// The same as `journal_fails`, and the core has done what follows from it.
    fn fails(&mut self) {
        self.journal_fails();
        self.settles();
        assert!(self.bench.core.has_failed);
        assert_eq!(self.bench.modes.platform_mode(), PlatformMode::Halted);
    }

    /// `Err` is the code of the refusal.
    fn resumes(&mut self) -> Result<(), String> {
        let own = owner_command(self.next());
        self.resumes_as(own)
    }

    fn resumes_as(&mut self, own: OwnerCommand) -> Result<(), String> {
        let modes = self.bench.modes.clone();
        let halts = modes.halts();
        let answer = self
            .bench
            .answer(|_| modes.resume(own.id, own.key, Ok(()), halts));
        self.settles();
        match answer {
            Ok(accepted) => {
                assert_eq!(accepted.command_id, own.id);
                Ok(())
            }
            Err(EngineError::Refused(reason)) => {
                Err(json!(reason)["reason_code"].as_str().unwrap().to_owned())
            }
            Err(other) => panic!("{other:?}"),
        }
    }

    /// Does this while the journal still commits what a Resume has brought it, and gives the state of
    /// the platform at that time.
    fn in_the_middle_of_a_resume<T>(
        &mut self,
        act: impl FnOnce(&mut Self) -> T,
    ) -> (PlatformMode, T) {
        let modes = self.bench.modes.clone();
        let own = owner_command(self.next());
        let halts = modes.halts();
        let lock = hold(&self.bench.temp.0).unwrap();
        // Judged after the scope: it would wait for the Resume without an end.
        thread::scope(|scope| {
            let resumed = scope.spawn(|| modes.resume(own.id, own.key, Ok(()), halts));
            while !self.bench.core.failure.commits() {
                self.bench.lap();
                thread::yield_now();
            }
            let done = act(self);
            let meanwhile = (modes.platform_mode(), done);
            drop(lock);
            while !resumed.is_finished() {
                self.bench.lap();
                thread::yield_now();
            }
            resumed.join().unwrap().unwrap();
            meanwhile
        })
    }

    fn does(&mut self, what: What) {
        self.decides(what);
        self.settles();
    }

    /// The same without the laps after it.
    fn decides(&mut self, what: What) {
        let account = simulated("RUN1");
        let step = self.bench.core.step(&account, what, None).unwrap();
        self.bench.core.keep(step, None);
    }

    fn presses(&mut self, engaged: bool) -> Result<(), EngineError> {
        let body = json!({"engaged": engaged, "confirm": true});
        let press = command(self.next(), body);
        let modes = self.bench.modes.clone();
        let pressed = self.bench.answer(|_| modes.set_kill_switch(press));
        self.settles();
        pressed.map(drop)
    }

    /// What the emergency log holds once it has written everything.
    fn file(&self) -> Vec<Record> {
        while self.writer.is_outstanding() {
            thread::yield_now();
        }
        in_the_file(&self.bench.temp.0)
    }

    /// Every command that left had its record in one of the two logs by then.
    #[track_caller]
    fn nothing_left_without_a_record(&self) {
        let seen = self.sent.lock().unwrap();
        let sent = &self.bench.venue.lock().sent;
        assert_eq!(seen.len(), sent.len());
        for (at, (known, command)) in seen.iter().zip(sent).enumerate() {
            // An order can be cancelled or changed more than once, each time by a record.
            let before = &sent[..at];
            let same = |it: &&bench::Sent| (it.kind, it.order) == (command.kind, command.order);
            let times = before.iter().filter(same).count() + 1;
            let of = |record: &&Record| match &record.event {
                Event::OrderCreated(it) => (command.kind, it.order_id) == ("place", command.order),
                Event::OrderCancelRequested(it) if !it.is_wish => {
                    (command.kind, it.order_id) == ("cancel", command.order)
                }
                Event::OrderReplaceRequested(it) => {
                    (command.kind, it.order_id) == ("replace", command.order)
                }
                _ => false,
            };
            let ids: BTreeSet<_> = known.iter().filter(of).map(|it| it.event_id).collect();
            assert!(ids.len() >= times, "{command:?} left without a record");
        }
    }

    /// Ends the run as a crash does, once the thread of the emergency log is idle.
    fn crashes(self) -> Left {
        let Self { bench, writer, .. } = self;
        while writer.is_outstanding() {
            thread::yield_now();
        }
        let Bench {
            core,
            venue,
            clock,
            modes,
            journal,
            temp,
            to_core,
            ..
        } = bench;
        drop((core, modes, to_core));
        // After a failed commit it says so once more.
        let _ = journal.shutdown();
        drop((journal, writer));
        venue.lock().broker.act(Act::ConnectionLost).unwrap();
        venue.lock().at_send = None;
        while venue.clone().next_event().is_some() {}
        (temp, clock, venue)
    }

    /// Another run takes over.
    fn restarts(self) -> Self {
        let count = self.count;
        let sent = Arc::clone(&self.sent);
        let left = self.crashes();
        let seed = u64::from(count) * 10;
        let (mut setup, writer, answers) = starts(left, seed).unwrap();
        let records = in_the_journal(&setup.temp.0);
        let last = records.iter().filter_map(|it| match &it.event {
            Event::OrderCreated(created) => created.identity.native_order_id.clone(),
            _ => None,
        });
        setup.parts.last_recorded = last.max_by_key(|id| id.to_string().parse::<u64>().unwrap());
        setup.parts.seats.clear();
        setup.parts.returning.push(Returning {
            restored: restored(records, Some(Duration::from_mins(5))),
            capital: None,
        });
        let mut both = Self::of(setup.build(), writer, answers);
        {
            // It counts on in the list of the run before.
            let own = mem::replace(&mut both.sent, Arc::clone(&sent));
            let mut inner = both.bench.venue.lock();
            let mut writes = inner.at_send.take().unwrap();
            inner.at_send = Some(Box::new(move || {
                writes();
                sent.lock().unwrap().append(&mut own.lock().unwrap());
            }));
        }
        both.count = count + 1;
        both.bench.offers = SeededIds::new(seed + 5);
        both.settles();
        both.bench.show(&MARKET);
        both.settles();
        both.bench.modes.ready();
        both
    }

    /// The live account and the one that the journal tells are the same.
    #[track_caller]
    fn is_what_the_journal_says(&self) {
        let records = self.records_of_the_core();
        let orders: Vec<_> = records.iter().filter_map(created).collect();
        let read = restored(records.clone(), Some(Duration::from_mins(5)));
        assert_eq!(read.differences(), []);
        let live = self.bench.core.seats[0].account();
        let read = read.account();
        for made in orders {
            let of = |account: &Account| {
                let order = account.order(made.order_id).unwrap();
                (order.state(), order.filled_qty(), order.open_qty())
            };
            assert_eq!(of(live), of(read), "{made:?}");
        }
        // No record says that the broker holds nothing any more, so what is read back cannot know it.
        let is_known = |it: &NotFlat| match &it.why {
            Why::Open(share) => {
                last_share(&records, share.trade_id).is_none_or(|last| last.open_qty.get() != 0)
            }
            _ => true,
        };
        let read: Vec<_> = read.not_flat().into_iter().filter(is_known).collect();
        assert_eq!(format!("{:?}", live.not_flat()), format!("{read:?}"));
    }
}

/// What the records say last about the share of this trade.
fn last_share(records: &[Record], trade_id: TradeId) -> Option<&AllocationChanged> {
    records.iter().rev().find_map(|it| match &it.event {
        Event::AllocationChanged(it) if it.allocation.trade_id == trade_id => Some(it),
        _ => None,
    })
}

fn created(record: &Record) -> Option<OrderCreated> {
    match &record.event {
        Event::OrderCreated(created) => Some(created.clone()),
        _ => None,
    }
}

fn is_latch(record: &Record) -> bool {
    matches!(record.event, Event::ModeChanged(ModeChanged::Halted(_)))
}

/// How often the journal has each record of these.
fn times(records: &[Record], of: &[Record]) -> Vec<usize> {
    let count = |id| records.iter().filter(|it| it.event_id == id).count();
    of.iter().map(|it| count(it.event_id)).collect()
}

fn takeover(sell: &OrderCreated) -> What {
    What::Policy {
        trade_id: sell.trade_id,
        policy: Policy::UserManaged { with_target: false },
    }
}

fn flatten(trade_id: TradeId) -> What {
    What::Flatten {
        trade_id,
        is_confirmed: false,
    }
}

/// The last word about the protection of a trade that one of the two logs has.
fn protection(both: &Both, trade_id: TradeId) -> ProtectionState {
    let mut all = both.records_of_the_core();
    all.extend(both.file());
    let mut said = all.into_iter().filter_map(|it| match it.event {
        Event::ProtectionChanged(said) if said.allocation.trade_id == trade_id => Some(said.state),
        _ => None,
    });
    said.next_back().unwrap()
}

/// The row of M1-49: with a write error during an open trade the hard stop still sells, and after
/// the Resume every record is in the journal once and in its order.
#[test]
fn t_fsm_299_t_fsm_300_the_hard_stop_sells_and_a_resume_brings_everything_into_the_journal() {
    let (mut both, target) = Both::with_a_position();
    both.fails();
    let before = both.bench.sent().len();
    both.does(What::StopExit {
        trade_id: target.trade_id,
        stop: StopExit::HardStop,
        record: None,
    });
    both.goes_on(3);
    let sent = both.bench.sent().split_off(before);
    assert_eq!(sent, ["cancel", "place"], "the target ends first");
    let exit = both.last_sell();
    assert_ne!(exit.order_id, target.order_id);
    assert_eq!(exit.purpose, OrderPurpose::Exit(OrderMark::HardStop));
    both.nothing_left_without_a_record();

    // The broker fills it, and only memory knows.
    let qty = Qty::new(exit.terms.qty.get().into());
    let px = px("3.50");
    both.bench.at_the_venue(Act::OrderFilled {
        order: exit.order_id,
        fill: Fill { qty, px },
    });
    both.settles();
    assert_eq!(both.bench.state(exit.order_id), Some(OrderState::Filled));
    let file = both.file();
    assert!(is_latch(&file[0]), "the first record is the latch");
    let journal = both.records_of_the_core();
    assert_eq!(times(&journal, &file), vec![0; file.len()]);

    assert_eq!(both.resumes(), Ok(()));
    let journal = both.records_of_the_core();
    assert_eq!(times(&journal, &file), vec![1; file.len()]);
    let places: Vec<_> = file
        .iter()
        .map(|it| journal.iter().position(|own| own.event_id == it.event_id))
        .collect();
    let mut sorted = places.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(places, sorted, "in the order of the file");
    let resume = journal
        .iter()
        .position(|it| it.event == Event::ModeChanged(ModeChanged::Resume));
    let is_in_front = |of: &dyn Fn(&Event) -> bool| {
        let last = journal.iter().rposition(|it| of(&it.event));
        last < resume
    };
    assert!(is_in_front(&|event| matches!(
        event,
        Event::ExecutionConfirmed(_)
    )));
    assert!(is_in_front(&|event| matches!(
        event,
        Event::ModeChanged(ModeChanged::Halted(_))
    )));
    both.is_what_the_journal_says();
    // The broker was compared since, and so entries are allowed again.
    both.goes_on(3);
    assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Ready);
    assert_eq!(both.bench.may_enter(), Ok(()));
    assert_eq!(both.file(), [], "the file is laid out anew");
    both.nothing_left_without_a_record();
}

/// T-REL-009, 10 §2, ADR-0058: after a failed journal the condition is healthy again only when the
/// check of the disk passes. So the Resume is refused before the first answer and at FAIL, and taken
/// once the disk has room.
#[test]
fn t_rel_009_a_resume_after_a_failed_journal_waits_for_a_disk_that_has_room() {
    let (mut both, _) = Both::with_a_position();
    both.fails();
    let modes = both.bench.modes.clone();
    let full = disk_space_low(None, Some(400), "only 400 MB are free");
    for disk in [Disk::default(), Disk::Blocks(full)] {
        modes.disk(disk);
        let refused = Err("HALT_CONDITION_UNHEALTHY".to_owned());
        assert_eq!(both.resumes(), refused);
        assert_eq!(modes.platform_mode(), PlatformMode::Halted);
    }
    modes.disk(Disk::Passes);
    assert_eq!(both.resumes(), Ok(()));
}
/// T-FSM-300: between the Resume and READY the broker is asked for everything once more.
#[test]
fn t_fsm_300_after_the_resume_no_entry_is_taken_before_the_broker_was_compared() {
    let mut both = Both::new();
    both.fails();
    let known = both.records_of_the_core().len();
    assert_eq!(both.resumes(), Ok(()));
    let states = |both: &Both| {
        let new = both.records_of_the_core().split_off(known);
        let states = new.into_iter().filter_map(|it| match it.event {
            Event::VenueStateChanged(it) => Some(it.state),
            _ => None,
        });
        states.collect::<Vec<_>>()
    };
    assert_eq!(states(&both), [VenueState::Degraded, VenueState::Ready]);
    assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Ready);

    // Without the broker it lasts until it is there again.
    both.fails();
    both.bench.loses_the_venue();
    assert_eq!(both.resumes(), Ok(()));
    both.goes_on(3);
    let state = both.bench.modes.platform_mode();
    assert_eq!(state, PlatformMode::Reconciling);
    let refused = both.bench.may_enter().unwrap_err();
    assert_eq!(refused.code, ReasonCode::PlatformNotReady);
    both.bench.finds_the_venue();
    both.goes_on(3);
    assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Ready);
}

/// 10 §2: the create is withdrawn, the latch comes first and the refusal stands in the same append.
#[test]
fn t_fsm_233_a_create_without_a_durable_record_is_withdrawn_and_the_file_says_so_behind_the_latch()
{
    let mut both = Both::new();
    let mut waits = None;
    both.fails_behind(|both| {
        assert_eq!(both.bench.propose(CALL).outcome, Outcome::Approved);
        let held = &both.bench.core.waiting[0];
        waits = Some((held.creates.unwrap(), held.record));
    });
    let (order_id, record) = waits.unwrap();
    assert_eq!(both.bench.state(order_id), Some(OrderState::NotSent));
    assert_eq!(both.bench.sent(), [""; 0]);
    let file = both.file();
    let [latch, refusal] = &file[..] else {
        panic!("{file:#?}");
    };
    assert!(is_latch(latch));
    let Event::OrderNotSent(OrderNotSent { reason, .. }) = &refusal.event else {
        panic!("{refusal:?}");
    };
    assert_eq!(reason.code, ReasonCode::HaltedResumeRequired);

    // The record of the withdrawn command is nowhere, and what came of it does no harm.
    assert_eq!(both.resumes(), Ok(()));
    let journal = both.records_of_the_core();
    assert!(journal.iter().all(|it| it.event_id != record));
    assert_eq!(times(&journal, &file), [1, 1]);
    let read = restored(journal, None);
    assert_eq!(read.differences(), []);
}

/// T-FSM-258, while the emergency log works: the sell goes with its record there, at once.
#[test]
fn t_fsm_258_a_sell_without_a_durable_record_is_placed_again_through_the_emergency_log() {
    let mut both = Both::new();
    let entry = both.bench.approved(CALL);
    both.settles();
    let mut first = None;
    both.fails_behind(|both| {
        both.bench.quote((CALL, "3.60", "3.70"));
        both.bench.lap();
        assert_eq!(both.bench.state(entry), Some(OrderState::Filled));
        first = both.bench.core.waiting[0].creates;
    });
    let first = first.unwrap();
    assert_eq!(both.bench.state(first), Some(OrderState::NotSent));
    let again = both.last_sell();
    assert_ne!(again.order_id, first);
    assert_eq!(both.bench.state(again.order_id), Some(OrderState::Acked));
    both.nothing_left_without_a_record();
    let not_sent = both.file().into_iter().find_map(|it| match it.event {
        Event::OrderNotSent(it) if it.order_id == first => Some(it.reason),
        _ => None,
    });
    let not_sent = not_sent.unwrap();
    assert!(not_sent.fits_schema());
    assert_eq!(not_sent.code, ReasonCode::NoDurableRecord);
    let named = EvidenceValue::Text(CALL.to_owned());
    assert_eq!(not_sent.evidence.get("contract"), Some(&named));
    assert_eq!(both.resumes(), Ok(()));
    assert_eq!(protection(&both, again.trade_id), ProtectionState::Covered);
    both.is_what_the_journal_says();
}

/// T-FSM-258, with neither log: it goes when the Resume has brought the journal back.
#[test]
fn t_fsm_258_a_sell_that_no_log_takes_is_placed_after_the_resume() {
    let mut both = Both::new();
    both.bench.approved(CALL);
    both.settles();
    both.answers.lock().unwrap().fails = true;
    both.fails();
    both.bench.quote((CALL, "3.60", "3.70"));
    both.goes_on(25);
    assert_eq!(both.bench.sent(), ["place"], "only the entry has left");
    assert_eq!(both.resumes(), Ok(()));
    let why = both
        .records_of_the_core()
        .into_iter()
        .find_map(|it| match it.event {
            Event::ProtectionChanged(ProtectionChanged {
                state: ProtectionState::Obligated { waits_for },
                ..
            }) => waits_for,
            _ => None,
        });
    let why = why.unwrap();
    assert_eq!(why.code, ReasonCode::NoDurableRecord);
    let named = EvidenceValue::Text(CALL.to_owned());
    assert_eq!(why.evidence.get("contract"), Some(&named));
    both.goes_on(1);
    assert_eq!(both.bench.sent(), ["place", "place"]);
    let trade_id = both.last_sell().trade_id;
    assert_eq!(protection(&both, trade_id), ProtectionState::Covered);
    both.nothing_left_without_a_record();
    both.is_what_the_journal_says();
}

/// 10 §2: each append begins with the latch until one of them has its "yes". Then none does.
#[test]
fn every_append_begins_with_the_latch_until_it_was_answered() {
    let (mut both, target) = Both::with_a_position();
    both.answers.lock().unwrap().fails = true;
    both.fails();
    let latches = |both: &Both| both.file().iter().filter(|it| is_latch(it)).count();
    assert_eq!(latches(&both), 1);
    both.goes_on(9);
    assert_eq!(latches(&both), 1, "nothing is tried in the pause");
    both.goes_on(2);
    assert_eq!(latches(&both), 2);
    both.answers.lock().unwrap().fails = false;
    both.goes_on(11);
    assert_eq!(latches(&both), 3);
    both.does(flatten(target.trade_id));
    both.goes_on(3);
    let file = both.file();
    assert_eq!(latches(&both), 3, "it was answered");
    assert!(file.len() > 3);
    // The journal has it once all the same.
    assert_eq!(both.resumes(), Ok(()));
    let journal = both.records_of_the_core();
    assert_eq!(journal.iter().filter(|it| is_latch(it)).count(), 1);
}

/// An append without an answer: nothing of it leaves, and no Resume begins (T-FSM-299).
#[test]
fn t_fsm_299_no_resume_begins_while_an_append_has_no_answer() {
    let (mut both, target) = Both::with_a_position();
    both.fails();
    both.answers.lock().unwrap().hangs = true;
    both.does(flatten(target.trade_id));
    both.goes_on(20);
    // The next append brings again what has no answer, but no command a second time.
    both.presses(true).unwrap();
    let cancels = both.file().into_iter().filter(|it| match &it.event {
        Event::OrderCancelRequested(asked) => !asked.is_wish,
        _ => false,
    });
    assert_eq!(cancels.count(), 1);
    let before = both.bench.sent().len();
    let refused = both.resumes().unwrap_err();
    assert_eq!(refused, "HALT_CONDITION_UNHEALTHY");
    assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Halted);
    let held = {
        let mut answers = both.answers.lock().unwrap();
        answers.hangs = false;
        mem::take(&mut answers.held)
    };
    held.into_iter().for_each(|it| both.bench.to_core.told(it));
    both.settles();
    assert!(both.bench.sent().len() > before, "the cancel has left");
    both.nothing_left_without_a_record();
    assert_eq!(both.resumes(), Ok(()));
}

/// The kill switch, the takeover and the flatten are in the file at once, in the order in which they
/// came, and a start finds each of them.
#[test]
fn a_restart_finds_the_kill_switch_the_takeover_and_the_flatten_of_the_emergency_log() {
    let (mut both, target) = Both::with_a_position();
    both.fails();
    both.presses(true).unwrap();
    // One that allows more waits for no file. It is refused.
    assert!(both.presses(false).is_err());
    both.does(takeover(&target));
    // Nothing of the flatten leaves before the run ends.
    both.answers.lock().unwrap().hangs = true;
    let before = both.bench.sent().len();
    both.does(flatten(target.trade_id));
    assert_eq!(both.bench.sent().len(), before);
    let file = both.file();
    let at = |of: &dyn Fn(&Event) -> bool| file.iter().position(|it| of(&it.event)).unwrap();
    let pressed = Event::ModeChanged(ModeChanged::KillSwitch { engaged: true });
    let pressed = at(&|event| *event == pressed);
    let taken = at(&|event| {
        matches!(event, Event::AllocationChanged(AllocationChanged { execution: None, management, .. })
            if matches!(management, Management::UserManaged { .. }))
    });
    let flat = at(
        &|event| matches!(event, Event::ProtectionChanged(ProtectionChanged { exits, .. }) if exits.flatten),
    );
    assert!(pressed < taken && taken < flat, "{pressed} {taken} {flat}");

    let mut both = both.restarts();
    let journal = both.records_of_the_core();
    assert_eq!(times(&journal, &file), vec![1; file.len()]);
    assert!(both.bench.modes.mode().kill_switch);
    assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Halted);
    // The broker does not know the create of the file, and then the exit is decided again.
    both.goes_on(1_000);
    let exit = both.last_sell();
    assert_eq!(exit.purpose, OrderPurpose::Exit(OrderMark::OwnerFlatten));
    let account = both.bench.core.seats[0].account();
    assert_eq!(account.not_flat(), []);
    both.nothing_left_without_a_record();
}

/// A start tells the owner of the takeover that it finds in the file. A hand-back after it is lost
/// with the run (ADR-0057, point 30), so the alert names the sell that came of it and can still
/// fill. That holds too when the takeover was told before.
#[test]
fn a_start_tells_of_a_takeover_and_of_the_sell_behind_a_lost_hand_back() {
    for (is_told_before, hands_back) in [(false, false), (false, true), (true, true)] {
        let (mut both, target) = Both::with_a_position();
        if is_told_before {
            let told = ToldToTheOwner::start(&both.bench);
            both.does(takeover(&target));
            assert_eq!(told.of(GAP).len(), 1);
            told.end();
        }
        both.fails();
        if !is_told_before {
            both.does(takeover(&target));
        }
        both.goes_on(20);
        if hands_back {
            both.does(What::Policy {
                trade_id: target.trade_id,
                policy: Policy::SystemManaged,
            });
            both.goes_on(20);
        }
        let sell = both.last_sell();
        assert_eq!(sell.order_id != target.order_id, hands_back);

        let mut both = both.restarts();
        let told = ToldToTheOwner::start(&both.bench);
        let open = told.of(GAP);
        let [alert] = &open[..] else {
            panic!("{open:?}");
        };
        let text = alert["text"].as_str().unwrap();
        assert!(text.contains("You manage the position in"), "{text}");
        assert_eq!(alert["waits_for_owner"], true);
        let names_the_sell = text.contains("Its own order to sell 27 of it can still work");
        assert_eq!(names_the_sell, hands_back, "{text}");
        // Only the takeover of the file is new to this run, and it ends the sells before it.
        both.goes_on(50);
        let works_on = both.bench.state(sell.order_id) == Some(OrderState::Acked);
        assert_eq!(works_on, is_told_before);
        told.end();
    }
}

/// The hard stop has left by the emergency log, and then the run ends. The next one knows the order,
/// asks the broker for it and is halted.
#[test]
fn t_fsm_145_a_restart_in_the_place_of_the_resume_knows_the_exit_that_left() {
    let (mut both, target) = Both::with_a_position();
    both.fails();
    both.does(What::StopExit {
        trade_id: target.trade_id,
        stop: StopExit::HardStop,
        record: None,
    });
    both.goes_on(3);
    let exit = both.last_sell();
    assert_eq!(both.bench.state(exit.order_id), Some(OrderState::Filled));
    let file = both.file();
    let mut both = both.restarts();
    assert_eq!(
        times(&both.records_of_the_core(), &file),
        vec![1; file.len()]
    );
    both.goes_on(30);
    assert_eq!(both.bench.state(exit.order_id), Some(OrderState::Filled));
    assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Halted);
    assert_eq!(both.file(), []);
    // This Resume is one like every other.
    assert_eq!(both.resumes(), Ok(()));
    both.is_what_the_journal_says();
}

/// A create in the file whose run ended before it left. Nobody knows whether it did, so the broker
/// is asked, and then it was not sent.
#[test]
fn a_create_of_the_emergency_log_without_an_answer_is_settled_by_the_broker() {
    let mut both = Both::new();
    both.bench.approved(CALL);
    both.settles();
    both.fails();
    both.answers.lock().unwrap().hangs = true;
    both.bench.quote((CALL, "3.60", "3.70"));
    both.settles();
    let sell = both.last_sell();
    assert_eq!(both.bench.state(sell.order_id), Some(OrderState::Created));
    let mut both = both.restarts();
    both.goes_on(1_000);
    let state = both.bench.state(sell.order_id).unwrap();
    assert!(!matches!(state, OrderState::Unknown(_)), "{state:?}");
    assert_eq!(both.bench.order(sell.order_id).unwrap().open_qty(), 0);
    let again = both.last_sell();
    assert_ne!(again.order_id, sell.order_id);
    assert_eq!(protection(&both, again.trade_id), ProtectionState::Covered);
    both.nothing_left_without_a_record();
}

/// 10 §2: "A higher price, and every other new target price, waits for the journal". The time stop at
/// a profit would put the target higher here, and until the Resume the old sell works on.
#[test]
fn a_higher_target_waits_for_the_resume() {
    let (mut both, target) = with_a_far_target();
    both.fails();
    let before = both.bench.sent().len();
    for _ in 0..14 {
        both.bench.quote((CALL, "4.40", "4.50"));
        both.bench.advance(Duration::from_secs(30));
        both.settles();
    }
    assert_eq!(both.bench.sent().len(), before);
    assert_eq!(both.bench.state(target.order_id), Some(OrderState::Acked));
    let is_about_it = |it: &Record| match &it.event {
        Event::OrderCancelRequested(asked) => asked.order_id == target.order_id,
        Event::OrderReplaceRequested(asked) => asked.order_id == target.order_id,
        _ => false,
    };
    assert!(!both.file().iter().any(is_about_it));

    assert_eq!(both.resumes(), Ok(()));
    both.bench.quote((CALL, "4.40", "4.50"));
    both.goes_on(20);
    let (old, new) = (target.terms.price, both.last_sell().terms.price);
    assert!(matches!((old, new), (OrderPrice::Limit(old), OrderPrice::Limit(new)) if new > old));
}

#[test]
fn the_cancel_of_an_entry_goes_by_the_emergency_log() {
    let mut both = Both::new();
    let entry = both.bench.approved(OTHER);
    both.settles();
    both.fails();
    let own = owner_command(both.next());
    let done = both
        .bench
        .answer(|core| core.cancel(own, entry, CancelCause::Owner));
    assert_eq!(done, Ok(Ok(())));
    both.settles();
    assert_eq!(both.bench.state(entry), Some(OrderState::Cancelled));
    let file = both.file();
    let is_cancel = |it: &Record| {
        matches!(&it.event, Event::OrderCancelRequested(OrderCancelRequested { order_id, is_wish: false, .. })
            if *order_id == entry)
    };
    assert!(file.iter().any(is_cancel));
    both.nothing_left_without_a_record();
}

/// The cancel waits for the answer of the broker to the create, and its wish is in the file.
#[test]
fn the_wish_to_end_an_entry_goes_into_the_emergency_log() {
    let mut both = Both::new();
    both.bench
        .venue
        .lock()
        .broker
        .fault(Call::Place, Broken::Unanswered);
    let entry = both.bench.approved(CALL);
    both.settles();
    assert_eq!(both.bench.state(entry), Some(OrderState::Submitting));
    both.fails();
    both.presses(true).unwrap();
    both.goes_on(1);
    // Every append brings it again until one was answered.
    let wishes = both.file().into_iter().filter(|it| {
        matches!(&it.event, Event::OrderCancelRequested(OrderCancelRequested { order_id, is_wish: true, .. })
            if *order_id == entry)
    });
    let wishes: BTreeSet<_> = wishes.map(|it| *it.event_id.as_bytes()).collect();
    assert_eq!(wishes.len(), 1);
}

/// 10 §2, "A cancel that can only be wished" (ADR-0060): the change of the target has not settled,
/// so the owner's cancel of it is a wish alone. It goes into the emergency log, and a start after
/// that has it in the journal, so the sell does not work on unwanted.
#[test]
fn the_wish_to_end_a_sell_goes_into_the_emergency_log_and_outlives_a_start() {
    let (mut both, target) = Both::with_a_position();
    both.bench.core.world.capabilities.replace_mode = ReplaceMode::AtomicAmend;
    both.bench
        .venue
        .lock()
        .broker
        .fault(Call::Replace, Broken::Unanswered);
    let own = owner_command(both.next());
    let terms = (Some(px("4.90")), None);
    let moved = both
        .bench
        .answer(|core| core.modify(own, target.order_id, terms));
    assert_eq!(moved, Ok(Ok(())));
    both.goes_on(3);
    both.fails();
    let own = owner_command(both.next());
    let ends = both
        .bench
        .answer(|core| core.cancel(own, target.order_id, CancelCause::Owner));
    assert_eq!(ends, Ok(Ok(())));
    both.settles();
    let is_wish = |it: &Record| {
        matches!(&it.event, Event::OrderCancelRequested(OrderCancelRequested { order_id, is_wish: true, .. })
            if *order_id == target.order_id)
    };
    assert!(both.file().iter().any(is_wish), "{:?}", both.file());
    let both = both.restarts();
    assert!(both.records_of_the_core().iter().any(is_wish));
}
/// 10 §2 step 4: the Resume fails, nothing of it is in the journal, and the platform is halted as
/// before. What reduces risk still goes by the emergency log.
#[test]
fn a_record_that_contradicts_the_books_fails_the_resume_and_nothing_is_left_out() {
    let (mut both, target) = Both::with_a_position();
    both.fails();
    let poison = both.poison();
    both.bench.core.failure.keep(poison, None, false);
    let before = both.records_of_the_core().len();
    let refused = both.resumes().unwrap_err();
    assert_eq!(refused, "HALT_CONDITION_UNHEALTHY");
    assert_eq!(both.records_of_the_core().len(), before);
    assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Halted);
    assert!(both.file().iter().any(is_latch));
    both.does(What::StopExit {
        trade_id: target.trade_id,
        stop: StopExit::HardStop,
        record: None,
    });
    both.goes_on(3);
    let exit = both.last_sell();
    assert_eq!(both.bench.state(exit.order_id), Some(OrderState::Filled));
    both.nothing_left_without_a_record();
    assert!(both.resumes().is_err(), "it stands in the way as before");
}

/// The same at a start. It names the journal, and the file stays as it is.
#[test]
fn a_record_that_contradicts_the_books_ends_the_start_and_the_file_stays() {
    let (mut both, target) = Both::with_a_position();
    both.fails();
    both.does(flatten(target.trade_id));
    both.goes_on(3);
    let left = both.crashes();
    let file = fs::read(left.0.0.emergency_log()).unwrap();
    // The books lose the trade of the exit, which the file does not name.
    let folder = bench::Temp::new();
    fs::write(folder.0.emergency_log(), &file).unwrap();
    let clock = left.1.clone();
    let started = starts((folder, clock.clone(), venue_of(&clock)), 9_000);
    let error = started.err().unwrap();
    assert!(error.contains("commit"), "{error}");
}

/// A crash in the middle of a write: what is whole is in the journal, and the file is put aside.
#[test]
fn a_file_that_was_cut_is_put_aside_and_what_is_whole_counts() {
    let (mut both, target) = Both::with_a_position();
    both.fails();
    both.does(flatten(target.trade_id));
    let file = both.file();
    let left = both.crashes();
    let path = left.0.0.emergency_log();
    let mut bytes = fs::read(&path).unwrap();
    let end = bytes.iter().rposition(|byte| *byte != 0).unwrap();
    bytes[end] ^= 0x55;
    fs::write(&path, bytes).unwrap();
    let (setup, writer, _answers) = starts(left, 9_000).unwrap();
    let journal = in_the_journal(&setup.temp.0);
    let mut expected = vec![1; file.len()];
    *expected.last_mut().unwrap() = 0;
    assert_eq!(times(&journal, &file), expected);
    writer.read().unwrap();
    while !in_the_file(&setup.temp.0).is_empty() {
        thread::yield_now();
    }
    let names = fs::read_dir(setup.temp.0.path()).unwrap();
    let names = names.map(|it| it.unwrap().file_name().into_string().unwrap());
    assert_eq!(names.filter(|it| it.contains("unread")).count(), 1);
}

/// Only memory knows the trade that goes on when a sell is taken back. Its record comes in the append
/// that needs it, right before that one.
#[test]
fn a_trade_that_only_memory_knows_is_named_before_the_record_that_needs_it() {
    let (mut both, target) = Both::with_a_position();
    // Everything is sold, and the trade is over.
    let qty = i64::from(target.terms.qty.get());
    let fill = Fill {
        qty: Qty::new(qty),
        px: px("5.00"),
    };
    both.bench.at_the_venue(Act::OrderFilled {
        order: target.order_id,
        fill,
    });
    both.settles();
    both.goes_on(3);
    let key = both.bench.venue.lock().executions.last().cloned().unwrap();
    both.fails();
    both.bench.at_the_venue(Act::ExecutionCorrected {
        key,
        fill: Fill {
            qty: Qty::new(0),
            px: px("5.00"),
        },
    });
    both.settles();
    both.goes_on(3);
    let file = both.file();
    let planned = file.iter().position(|it| {
        matches!(&it.event, Event::TradePlanned(TradePlanned { continuation_of: Some(of), .. })
            if *of == target.trade_id)
    });
    let sells = file.iter().position(|it| created(it).is_some());
    let (Some(planned), Some(sells)) = (planned, sells) else {
        panic!("{file:#?}");
    };
    assert!(planned < sells);
    both.nothing_left_without_a_record();
    let journal_before = both.records_of_the_core();
    assert_eq!(times(&journal_before, &file), vec![0; file.len()]);
    let mut both = both.restarts();
    assert_eq!(
        times(&both.records_of_the_core(), &file),
        vec![1; file.len()]
    );
    both.goes_on(30);
    both.nothing_left_without_a_record();
}

/// T-FSM-100, 10 §2: the mark of a planned stop goes into the emergency log, and the next start has it
/// at the end of its journal.
#[test]
fn t_fsm_100_a_planned_stop_ends_with_its_mark_in_the_emergency_log() {
    let mut both = Both::new();
    both.fails();
    let stop = Planned::of(&both.bench);
    stop.begins(&mut both.bench);
    for _ in 0..50 {
        if stop.is_over() {
            break;
        }
        both.goes_on(1);
    }
    assert!(stop.is_over());
    drop(stop);
    let is_mark = |it: &Record| {
        matches!(
            it.event,
            Event::ModeChanged(ModeChanged::PlannedStop { .. })
        )
    };
    assert!(is_mark(both.file().last().unwrap()));
    let left = both.crashes();
    let (setup, _writer, _answers) = starts(left, 9_000).unwrap();
    assert!(is_mark(in_the_journal(&setup.temp.0).last().unwrap()));
}

/// Scenario 99 (26 §2), its last clause: a stop that is asked in BOOTING, RECONCILING, REPLAYING or
/// HALTED shows a list that says what is not known (19 §4), and the owner's word begins it from there.
/// That the latch of HALTED holds after the next start is
/// `t_fsm_100_a_stop_refuses_new_exposure_and_nothing_that_lowers_it` (`mode_controller/tests/stopping.rs`).
#[test]
fn scenario_99_a_stop_asked_before_the_start_has_finished_says_what_is_not_known() {
    let asks = |both: &mut Both, mode: PlatformMode| {
        assert_eq!(both.bench.modes.platform_mode(), mode);
        let list = Planned::of(&both.bench).begins(&mut both.bench);
        assert_eq!(list["state_known"], false, "{mode:?}: {list}");
        list
    };
    for (is_loaded, mode) in [
        (false, PlatformMode::Booting),
        (true, PlatformMode::Reconciling),
    ] {
        let mut both = Both::new();
        both.bench.modes.begin_stop(false);
        both.bench.modes.keep_running(is_loaded);
        let list = asks(&mut both, mode);
        assert_eq!(list["venues_not_ready"], json!([]), "{mode:?}: {list}");
    }
    // The latch is named in both, until the Resume has committed its records and released it.
    let mut both = Both::new();
    both.fails();
    let (_, list) = both.in_the_middle_of_a_resume(|both| asks(both, PlatformMode::Replaying));
    assert_eq!(list["halt"], "journal_append_failures", "{list}");
    // What 19 §4 calls not known is the start or a venue, so in HALTED the venue is the one that is lost.
    let mut both = Both::new();
    both.fails();
    both.bench.loses_the_venue();
    let list = asks(&mut both, PlatformMode::Halted);
    assert_eq!(list["venues_not_ready"], json!(["sim"]), "{list}");
    assert_eq!(list["halt"], "journal_append_failures", "{list}");
}
/// A second call of the same Resume gets the same answer, and a second failure is one like the first.
#[test]
fn a_resume_counts_once_and_the_journal_can_fail_again_after_it() {
    let mut both = Both::new();
    for _ in 0..2 {
        both.fails();
        let own = owner_command(both.next());
        assert_eq!(both.resumes_as(own), Ok(()));
        assert_eq!(both.resumes_as(own), Ok(()));
        both.goes_on(3);
        assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Ready);
    }
    let journal = both.records_of_the_core();
    let resumes = journal
        .iter()
        .filter(|it| it.event == Event::ModeChanged(ModeChanged::Resume));
    assert_eq!(resumes.count(), 2);
    assert_eq!(journal.iter().filter(|it| is_latch(it)).count(), 2);
}

/// The cancel has its record and waits for room at the broker, which is there in the middle of the
/// Resume.
#[test]
fn t_fsm_299_no_command_is_sent_before_the_journal_has_what_the_resume_brings() {
    let (mut both, target) = Both::with_a_position();
    both.fails();
    both.bench.venue.lock().no_room_for.set(u32::MAX);
    both.does(flatten(target.trade_id));
    both.settles();
    let before = both.bench.sent().len();
    let places: Vec<_> = both.bench.core.waiting.iter().map(|it| it.place).collect();
    assert_eq!(places, [Place::Stored]);

    let meanwhile = both.in_the_middle_of_a_resume(|both| {
        both.bench.venue.lock().no_room_for.set(0);
        for _ in 0..20 {
            both.bench.lap();
        }
        both.bench.sent().len()
    });
    assert_eq!(meanwhile, (PlatformMode::Replaying, before));
    both.goes_on(20);
    assert!(both.bench.sent().len() > before);
    both.nothing_left_without_a_record();
    both.is_what_the_journal_says();
}

/// 13 §6: the time that a position is without cover stands still during a Resume. The command of
/// its sell is lost.
#[test]
fn req_prt_013_the_net_does_not_count_the_time_of_a_resume() {
    let mut both = Both::new();
    let entry = both.bench.working(CALL);
    // This journal tells the core by itself. Held, it cannot say that the sell is durable before
    // the sell's record is cleared.
    let held = hold(&both.bench.temp.0).unwrap();
    both.bench.quote((CALL, "3.60", "3.70"));
    both.bench.lap();
    assert_eq!(both.bench.state(entry), Some(OrderState::Filled));
    assert!(!both.bench.core.waiting.is_empty());
    both.bench.core.waiting.clear();
    drop(held);
    both.fails();
    let without_cover = |both: &Both| {
        let account = both.bench.core.seats[0].account();
        account.longest_without_cover()
    };
    // The sell in CREATED is believed for `journal.hang_limit_ms`, 1 s.
    both.goes_on(10);
    let bare = without_cover(&both);
    both.goes_on(1);
    assert_eq!(without_cover(&both), bare + TICK);

    let (_, counted) = both.in_the_middle_of_a_resume(|both| {
        let bare = without_cover(both);
        for _ in 0..20 {
            both.bench.advance(TICK);
            both.bench.lap();
        }
        (bare, without_cover(both))
    });
    assert!(counted.0 > Duration::ZERO);
    assert_eq!(counted.0, counted.1);
}

/// The mark of an order that no record has.
const FOUND: &str = "I2B0P7XPCYX9";
/// That of one more, with another number at the broker.
const ALSO_FOUND: &str = "I2B0P7XPCYXA";

/// The broker has an order of the engine that no record names. `like` gives its contract.
fn places_without_a_record(
    both: &Both,
    like: &OrderCreated,
    (side, qty): (Side, u32),
    price: &str,
) {
    places_as(both, like, (side, qty), price, (FOUND, "77"));
}

fn places_as(
    both: &Both,
    like: &OrderCreated,
    (side, qty): (Side, u32),
    price: &str,
    (mark, number): (&str, &str),
) {
    // The simulator takes each of its ids once.
    let mut id = *like.trade_id.as_bytes();
    id[15] ^= mark.as_bytes()[11];
    let order = VenueOrder {
        order_id: OrderId::from_bytes(id).unwrap(),
        account: like.account.clone(),
        identity: NativeOrderIdentity {
            native_order_id: Some(number.parse().unwrap()),
            client_ref: Some(mark.parse().unwrap()),
            ..like.identity.clone()
        },
        host_ids: vec![],
    };
    let place = VenueCommand::Place {
        order,
        contract: like.contract.clone(),
        terms: OrderTerms {
            side,
            qty: NonZeroU32::new(qty).unwrap(),
            price: OrderPrice::Limit(px(price)),
            ..like.terms
        },
    };
    let place = DurableCommand::after_durable_record(place);
    both.bench.venue.lock().broker.send(place);
}

/// It is found while the journal takes nothing, so only memory has it.
fn finds_a_sell(both: &mut Both, target: &OrderCreated, qty: u32) -> OrderId {
    places_without_a_record(both, target, (Side::Sell, qty), "4.70");
    both.settles();
    found_one(both)
}

/// The order that was found.
fn found_one(both: &Both) -> OrderId {
    let account = both.bench.core.seats[0].account();
    let is_it = |it: &NotFlat| match &it.why {
        Why::Working(id) | Why::Unknown(id) => {
            let created = account.order(*id)?.created();
            (created.purpose == OrderPurpose::Unknown).then_some(*id)
        }
        _ => None,
    };
    let open = account.not_flat().iter().find_map(is_it);
    // It can have been ended at once.
    let file = both.file();
    let mut ended = file.iter().filter_map(created);
    let ended = ended.find(|it| it.purpose == OrderPurpose::Unknown);
    open.or(ended.map(|it| it.order_id)).unwrap()
}

fn is_about(it: &Record, order: OrderId) -> bool {
    match &it.event {
        Event::OrderCreated(created) => created.order_id == order,
        Event::OrderCancelRequested(asked) => asked.order_id == order,
        _ => false,
    }
}

/// The file names the trade and the order before the cancel, the cancel is sent, and the journal has
/// each of them once, after the Resume and after a start in its place.
fn is_ended_with_its_records(both: Both, found: OrderId, restarts: bool) {
    let file = both.file();
    let trade_id = both.bench.order(found).unwrap().created().trade_id;
    let at = |of: &dyn Fn(&Record) -> bool| file.iter().position(of).unwrap();
    let planned = at(&|it| matches!(&it.event, Event::TradePlanned(it) if it.trade_id == trade_id));
    let made = at(&|it| created(it).is_some_and(|it| it.order_id == found));
    let cancel = at(&|it| is_about(it, found) && created(it).is_none());
    assert!(planned < made && made < cancel, "{planned} {made} {cancel}");
    is_cancelled_once(&both, found);
    both.nothing_left_without_a_record();
    let mut both = both;
    if restarts {
        both = both.restarts();
    } else {
        assert_eq!(both.resumes(), Ok(()));
    }
    both.goes_on(20);
    is_cancelled_once(&both, found);
    let journal = both.records_of_the_core();
    assert_eq!(times(&journal, &file), vec![1; file.len()]);
    assert_eq!(restored(journal, None).differences(), []);
}

fn is_cancelled_once(both: &Both, found: OrderId) {
    let inner = both.bench.venue.lock();
    let all = inner.sent.iter();
    let cancels = all.filter(|it| (it.kind, it.order) == ("cancel", found));
    assert_eq!(cancels.count(), 1);
    drop(inner);
    assert_eq!(both.bench.state(found), Some(OrderState::Cancelled));
}

fn owner_cancels(both: &mut Both, order: OrderId) {
    let own = owner_command(both.next());
    let answer = both
        .bench
        .answer(|core| core.cancel(own, order, CancelCause::Owner));
    assert_eq!(answer.unwrap(), Ok(()));
}

/// The target sells all that is held, so the found one can leave the owner short (13 §1, 10 §2,
/// ADR-0058). Its cancel does not wait for the Resume, and no exit is decided.
#[test]
fn scenario_85_a_found_sell_above_the_long_is_ended_through_the_emergency_log() {
    for restarts in [false, true] {
        let (mut both, target) = Both::with_a_position();
        both.fails();
        let found = finds_a_sell(&mut both, &target, 5);
        both.goes_on(12);
        let account = both.bench.core.seats[0].account();
        assert!(account.exit(target.trade_id).is_none());
        assert_eq!(both.bench.state(found), Some(OrderState::Cancelled));
        assert_eq!(both.bench.state(target.order_id), Some(OrderState::Acked));
        is_ended_with_its_records(both, found, restarts);
    }
}

/// The same when nothing is held at all.
#[test]
fn scenario_85_a_found_sell_without_a_position_is_ended_through_the_emergency_log() {
    for restarts in [false, true] {
        let (mut both, target) = Both::with_a_position();
        both.does(flatten(target.trade_id));
        both.goes_on(20);
        assert!(both.bench.core.seats[0].account().not_flat().is_empty());
        both.fails();
        let found = finds_a_sell(&mut both, &target, 5);
        both.goes_on(12);
        is_ended_with_its_records(both, found, restarts);
    }
}

/// The owner has taken the position over, so a small sell is within the long.
fn without_a_target() -> (Both, OrderCreated) {
    let (mut both, target) = Both::with_a_position();
    both.does(takeover(&target));
    both.goes_on(5);
    let state = both.bench.state(target.order_id);
    assert_eq!(state, Some(OrderState::Cancelled));
    (both, target)
}

/// Something else has an append of its own, and the order that was found has no part in it.
fn works_on_without_a_record(both: &mut Both, found: OrderId) {
    both.presses(true).unwrap();
    both.goes_on(12);
    let file = both.file();
    let pressed = Event::ModeChanged(ModeChanged::KillSwitch { engaged: true });
    assert!(file.iter().any(|it| it.event == pressed));
    assert!(!file.iter().any(|it| is_about(it, found)));
    assert_eq!(both.bench.state(found), Some(OrderState::Acked));
}

/// Within the long the engine ends it only for an exit (10 §2, ADR-0058).
#[test]
fn scenario_85_a_found_sell_within_the_long_works_on_until_an_exit() {
    for restarts in [false, true] {
        let (mut both, target) = without_a_target();
        both.fails();
        let found = finds_a_sell(&mut both, &target, 5);
        works_on_without_a_record(&mut both, found);
        both.does(flatten(target.trade_id));
        both.goes_on(12);
        is_ended_with_its_records(both, found, restarts);
    }
}

/// The owner's cancel of a found order goes at once, of a sell within the long and of a buy, and the
/// engine ends neither by itself (16 §7, 10 §2, ADR-0058).
#[test]
fn scenario_85_the_owner_cancels_a_found_order_through_the_emergency_log() {
    for (side, price) in [(Side::Sell, "4.70"), (Side::Buy, "3.00")] {
        for restarts in [false, true] {
            let (mut both, target) = without_a_target();
            both.fails();
            places_without_a_record(&both, &target, (side, 5), price);
            both.settles();
            let found = found_one(&both);
            works_on_without_a_record(&mut both, found);
            assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Halted);
            owner_cancels(&mut both, found);
            both.goes_on(12);
            is_ended_with_its_records(both, found, restarts);
        }
    }
}

/// The order is found and the owner cancels it, both in the commit that fails. The cancel is never in
/// the file without its order, or no start could replay the file.
#[test]
fn scenario_85_a_found_order_cancelled_in_the_failed_commit_has_its_record_before_the_cancel() {
    for (side, price) in [(Side::Sell, "4.70"), (Side::Buy, "3.00")] {
        for restarts in [false, true] {
            let (mut both, target) = without_a_target();
            both.fails_behind(|both| {
                places_without_a_record(both, &target, (side, 5), price);
                both.bench.lap();
                both.bench.lap();
                let found = found_one(both);
                owner_cancels(both, found);
                both.bench.lap();
            });
            let found = found_one(&both);
            both.goes_on(12);
            is_ended_with_its_records(both, found, restarts);
        }
    }
}

/// The core whose time stop puts the target 60 % above the entry, and a position in it.
fn with_a_far_target() -> (Both, OrderCreated) {
    let mut both = Both::new();
    trails_far(&mut both);
    let target = both.buys();
    (both, target)
}

fn trails_far(both: &mut Both) {
    let trail = SettingValue::Pct(Pct::from_micros(600_000));
    let changes = [("shield.rapid.time_stop_trail_pct".to_owned(), trail)];
    let config = InForce::shipped_but(changes.into()).unwrap().now();
    let values = Values::new([(1, config.settings().clone())].into());
    both.bench.core.world.values = values.unwrap();
}

/// The cancel of the target, for a higher one, is in the commit that fails. Then something else
/// wants the same sell dead: each of these is an exit or a word of the owner, and none waits for the
/// Resume (T-FSM-258, T-FSM-278).
#[test]
fn t_fsm_278_whatever_ends_the_target_after_a_withdrawn_raise_leaves_before_the_resume() {
    let stop = |stop| {
        move |trade_id| What::StopExit {
            trade_id,
            stop,
            record: None,
        }
    };
    let policy = |policy| move |trade_id| What::Policy { trade_id, policy };
    let limit = |trade_id| What::LimitExit {
        trade_id,
        at: trading::account::LimitAt::Price(px("4.60")),
    };
    let taken_over = Policy::UserManaged { with_target: false };
    let ends: [(&str, &dyn Fn(TradeId) -> What); 7] = [
        ("hard stop", &stop(StopExit::HardStop)),
        ("max hold", &stop(StopExit::MaxHold)),
        ("stale sell", &stop(StopExit::StaleSellRescue)),
        ("window", &stop(StopExit::LiquidationWindow)),
        ("flatten", &flatten),
        ("limit exit", &limit),
        ("takeover", &policy(taken_over)),
    ];
    for (name, ends) in ends {
        let (mut both, target) = with_a_far_target();
        both.fails_behind(|both| {
            for _ in 0..14 {
                both.bench.quote((CALL, "4.40", "4.50"));
                both.bench.advance(Duration::from_secs(30));
                for _ in 0..5 {
                    both.bench.lap();
                }
                if !both.bench.core.waiting.is_empty() {
                    return;
                }
            }
            panic!("no higher target");
        });
        both.bench.quote((CALL, "4.40", "4.50"));
        both.goes_on(5);
        assert_eq!(both.bench.state(target.order_id), Some(OrderState::Acked));
        both.does(ends(target.trade_id));
        for _ in 0..30 {
            both.bench.quote((CALL, "4.40", "4.50"));
            both.goes_on(1);
        }
        let state = both.bench.state(target.order_id);
        assert_eq!(state, Some(OrderState::Cancelled), "{name}");
        if name != "takeover" {
            let sell = both.last_sell();
            assert_ne!(sell.order_id, target.order_id, "{name}");
            let expected = match name {
                "limit exit" => OrderState::Acked,
                _ => OrderState::Filled,
            };
            assert_eq!(both.bench.state(sell.order_id), Some(expected), "{name}");
        }
        both.nothing_left_without_a_record();
        assert_eq!(both.resumes(), Ok(()));
        both.is_what_the_journal_says();
    }
}

/// While no log takes the cancel of an exit, the exit says so (T-FSM-278).
#[test]
fn t_fsm_278_an_exit_whose_cancel_no_log_takes_is_held_and_names_the_reason() {
    let (mut both, target) = Both::with_a_position();
    both.answers.lock().unwrap().fails = true;
    both.fails();
    both.does(flatten(target.trade_id));
    let account = |both: &Both| {
        let exit = both.bench.core.seats[0].account().exit(target.trade_id);
        exit.unwrap().state()
    };
    for _ in 0..30 {
        both.goes_on(1);
        // Its cancel is on its way into the file, or no log took it.
        match account(&both) {
            LadderState::Held { cause, .. } => assert_eq!(cause.code, ReasonCode::NoDurableRecord),
            other => panic!("{other:?}"),
        }
    }
    both.answers.lock().unwrap().fails = false;
    both.goes_on(25);
    assert_eq!(
        both.bench.state(target.order_id),
        Some(OrderState::Cancelled)
    );
}

/// The owner takes the position over and hands it back, or changes what it means, around the commit
/// that fails. The journal has the owner's words in their order, and a restart finds the newest one.
#[test]
fn t_fsm_270_a_hand_back_stands_whatever_becomes_of_the_cancel_before_it() {
    let taken = Policy::UserManaged { with_target: false };
    let with_target = Policy::UserManaged { with_target: true };
    let ways: [&[Policy]; 5] = [
        &[taken, Policy::SystemManaged],
        &[taken, with_target],
        &[taken, Policy::ProtectionOnly],
        &[taken, Policy::SystemManaged, taken],
        &[taken, with_target, Policy::SystemManaged],
    ];
    for (way, all_in_the_commit) in ways.into_iter().flat_map(|way| [(way, true), (way, false)]) {
        let (mut both, target) = Both::with_a_position();
        let trade_id = target.trade_id;
        let says = |both: &mut Both, policy| both.decides(What::Policy { trade_id, policy });
        let (first, rest) = way.split_first().unwrap();
        both.fails_behind(|both| {
            says(both, *first);
            both.bench.lap();
            for policy in rest.iter().filter(|_| all_in_the_commit) {
                says(both, *policy);
                both.bench.lap();
            }
        });
        for policy in rest.iter().filter(|_| !all_in_the_commit) {
            says(&mut both, *policy);
        }
        both.goes_on(30);
        assert_eq!(both.resumes(), Ok(()));
        both.bench.show(&MARKET);
        both.goes_on(50);
        both.is_what_the_journal_says();
        let mut both = both.restarts();
        both.goes_on(50);
        let is_the_owners_alone =
            matches!(way.last(), Some(Policy::UserManaged { with_target: false }));
        let expected = match is_the_owners_alone {
            true => ProtectionState::None,
            false => ProtectionState::Covered,
        };
        assert_eq!(protection(&both, trade_id), expected, "{way:?}");
    }
}

/// `LowersStop`: the time stop at a profit puts the target down to a little above the entry. That
/// needs no exit, and it leaves by the emergency log.
#[test]
fn t_fsm_258_a_lower_target_leaves_by_the_emergency_log() {
    let (mut both, target) = Both::with_a_position();
    both.fails();
    for _ in 0..14 {
        both.bench.quote((CALL, "4.40", "4.50"));
        both.bench.advance(Duration::from_secs(30));
        both.settles();
    }
    let lower = both.last_sell();
    let (old, new) = (target.terms.price, lower.terms.price);
    assert!(matches!((old, new), (OrderPrice::Limit(old), OrderPrice::Limit(new)) if new < old));
    assert_eq!(both.bench.state(lower.order_id), Some(OrderState::Filled));
    both.nothing_left_without_a_record();
    let replaced = |it: &Record| {
        matches!(&it.event, Event::OrderCancelRequested(asked)
            if (asked.order_id, asked.cause) == (target.order_id, CancelCause::Replacement))
    };
    assert!(both.file().iter().any(replaced));
}

/// The end of a flatten goes into the file. A restart in the place of the Resume would take it up
/// again and sell.
#[test]
fn t_fsm_298_the_end_of_a_flatten_is_in_the_emergency_log() {
    let (mut both, target) = Both::with_a_position();
    // Nothing leaves, so the flatten stands.
    both.bench.venue.lock().no_room_for.set(u32::MAX);
    both.does(flatten(target.trade_id));
    both.fails();
    both.does(takeover(&target));
    both.goes_on(2);
    assert!(
        both.file()
            .iter()
            .any(|it| ends_a_flatten(it, target.trade_id))
    );
}

fn ends_a_flatten(it: &Record, trade_id: TradeId) -> bool {
    matches!(&it.event, Event::ProtectionChanged(said)
        if said.allocation.trade_id == trade_id && !said.exits.flatten)
}

/// The same with a flatten that stood before a start. The entry has not filled, so nothing says after
/// the start that it still stands.
#[test]
fn t_fsm_298_the_end_of_a_flatten_from_before_a_start_is_in_the_emergency_log() {
    let mut both = Both::new();
    both.bench.approved(CALL);
    both.settles();
    let entry = both.records_of_the_core().iter().find_map(created).unwrap();
    let trade_id = entry.trade_id;
    both.does(flatten(trade_id));
    let stands = |it: &Record| {
        matches!(&it.event, Event::ProtectionChanged(said)
            if said.allocation.trade_id == trade_id && said.exits.flatten)
    };
    let before = both.records_of_the_core();
    assert!(before.iter().any(stands));
    let mut both = both.restarts();
    let since = both.records_of_the_core().split_off(before.len());
    assert!(!since.iter().any(stands));
    both.fails();
    both.does(takeover(&entry));
    both.goes_on(2);
    assert!(both.file().iter().any(|it| ends_a_flatten(it, trade_id)));
}

/// A halt that comes while the records are committed is one that the owner has not seen.
#[test]
fn t_fsm_097_a_halt_during_the_replay_holds_after_it() {
    let mut both = Both::new();
    both.fails();
    let modes = both.bench.modes.clone();
    let own = owner_command(both.next());
    let halts = modes.halts();
    let resumed = thread::scope(|scope| {
        let modes = &modes;
        let resumed = scope.spawn(move || modes.resume(own.id, own.key, Ok(()), halts));
        while modes.platform_mode() != PlatformMode::Replaying {
            thread::yield_now();
        }
        modes.halt(HaltCause::LedgerUnbalancedEntries);
        while !resumed.is_finished() {
            both.bench.lap();
            thread::yield_now();
        }
        resumed.join().unwrap()
    });
    resumed.unwrap();
    both.settles();
    assert_eq!(modes.platform_mode(), PlatformMode::Halted);
    let latched: Vec<_> = modes
        .latched()
        .into_iter()
        .map(|(cause, _)| cause)
        .collect();
    assert_eq!(latched, [HaltCause::LedgerUnbalancedEntries]);
}

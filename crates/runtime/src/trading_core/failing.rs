//! The core from a failed commit to the owner's Resume (10 §2). HALTED holds, so nothing adds
//! exposure. What reduces risk leaves with its record in the emergency log, and everything that is
//! made is kept in memory until the journal can have it.

use super::entry::Terms;
use super::inbox::OfTheFile;
use super::release::{Held, Place};
use super::{Core, Fault, ToCore};
use crate::failure::Resumed;
use crate::mode_controller::does_not_commit;
use intellect_core::enums::Side;
use intellect_core::event::{
    AllocationChanged, Event, OrderCancelRequested, OrderReplaceRequested, Record,
};
use intellect_core::id::{EventId, OrderId};
use intellect_core::trading_types::{
    CancelCause, ConnectionChange, HaltCause, Management, OrderPurpose, TradeSource, VenueEvent,
    VenueReport,
};
use std::sync::Arc;
use std::sync::mpsc::SyncSender;
use storage::emergency::{Found, Ground, Told};
use storage::journal::{JournalError, Replayed};
use trading::account::{Account, LessRisk};
use trading::risk::Now;
use trading::risk::approve::Seat;

impl Core {
    /// The platform halts, and nothing more goes to the journal before the owner's Resume. The
    /// release comes next in this lap: it withdraws every entry and every command whose record is
    /// not durable, and lets an exit go whose record is. What the venue says is still booked.
    pub(super) fn journal_failed(&mut self, error: &JournalError) {
        if self.has_failed && !self.failure.commits() {
            return;
        }
        tracing::error!("the journal has failed: {error}");
        let has_a_file = self.failure.has_a_file();
        if !self.has_failed {
            self.has_failed = true;
            self.world.modes.halt(HaltCause::JournalAppendFailures);
            if has_a_file {
                let to_core = ToCore(Arc::clone(&self.inbox));
                self.world.modes.goes_on_in_the_file(to_core);
            } else {
                tracing::error!(
                    "There is no emergency log. An exit whose record the journal has still leaves, \
                     and no other one, protection included. What rests at the broker stays there"
                );
            }
        }
        let mut kept = self.failure.take_handed();
        kept.extend(self.unwritten.drain(..).flatten());
        self.inbox.not_recorded(kept.clone());
        // A Resume that did not get through leaves everything as it was.
        if self.failure.commits() {
            self.world.modes.halts_behind_the_resume();
        }
        self.failure.goes_on(does_not_commit());
        if !has_a_file {
            return;
        }
        for record in kept {
            // The next release withdraws each command among them.
            let is_command = Held::of(&record, &mut None).is_some();
            let ground = self.ground(&record).filter(|_| !is_command);
            self.failure.keep(record, ground, false);
        }
    }

    /// In the place of the journal: every record stays in memory, and what may goes to the emergency
    /// log with the next append. A command that it does not take is withdrawn by the next release.
    pub(super) fn keep_without_the_journal(
        &mut self,
        records: Vec<Record>,
        terms: &mut Option<Box<Terms>>,
    ) {
        self.inbox.not_recorded(records.clone());
        let can_record = self.can_record();
        for record in records {
            let mut held = Held::of(&record, terms);
            let is_command = held.is_some();
            if self.failure.has_a_file() {
                let ground = self.ground(&record).filter(|_| can_record || !is_command);
                let is_queued = self.failure.keep(record, ground, is_command);
                if let Some(held) = held.as_mut().filter(|_| is_queued) {
                    held.place = Place::Queued;
                }
            }
            self.waiting.extend(held);
        }
    }

    /// Why the emergency log takes this record: the table of 10 §2. `None`: it waits for the journal.
    fn ground(&self, record: &Record) -> Option<Ground> {
        match &record.event {
            Event::OrderNotSent(_) => Some(Ground::RefusesCreate),
            Event::TradePlanned(planned) => {
                let is_held =
                    planned.continuation_of.is_some() || planned.source == TradeSource::External;
                is_held.then_some(Ground::NamesHeldTrade)
            }
            Event::AllocationChanged(AllocationChanged {
                execution: None,
                management: Management::UserManaged { .. },
                ..
            }) => Some(Ground::OwnerTakesOver),
            Event::ProtectionChanged(_) => {
                let is_one = self.failure.is_of_a_flatten(record.event_id);
                is_one.then_some(Ground::MarksFlatten)
            }
            Event::OrderCreated(created) => match (created.purpose, created.terms.side) {
                (OrderPurpose::Unknown, _) => Some(Ground::NamesFoundOrder),
                (OrderPurpose::Entry, _) => None,
                (_, Side::Sell) => Some(Ground::SellsWithinLong),
                (_, Side::Buy) => Some(Ground::BuysShortBack),
            },
            Event::OrderCancelRequested(asked) => self.ground_of_a_cancel(asked),
            Event::OrderReplaceRequested(asked) => self.ground_of_a_change(asked),
            _ => None,
        }
    }

    fn account_of(&self, order_id: OrderId) -> Option<&Account> {
        let mut accounts = self.seats.iter().map(Seat::account);
        accounts.find(|account| account.order(order_id).is_some())
    }

    /// The order can be one that only memory knows. Its own record is in the same append then, and
    /// stands before the cancel (ADR-0058).
    fn ground_of_a_cancel(&self, asked: &OrderCancelRequested) -> Option<Ground> {
        let account = self.account_of(asked.order_id)?;
        let created = account.order(asked.order_id)?.created();
        let is_a_buy = created.terms.side == Side::Buy;
        match (created.purpose, asked.cause) {
            (OrderPurpose::Entry, _) => Some(Ground::CancelsEntry),
            // Only the owner ends a buy that was found (13 §1).
            (OrderPurpose::Unknown, _) if is_a_buy => Some(Ground::CancelsEntry),
            _ if is_a_buy => Some(Ground::CancelsOwnersBuy),
            (_, CancelCause::ExcessRule | CancelCause::CameBack) => Some(Ground::EndsExcess),
            (_, CancelCause::Owner | CancelCause::OwnerTakesOver { .. }) => {
                Some(Ground::OwnerCancelsSell)
            }
            (_, CancelCause::StopLadder) => Some(Ground::ServesExit),
            (_, CancelCause::Replacement) => less_risk(account, asked.order_id),
            _ => None,
        }
    }

    fn ground_of_a_change(&self, asked: &OrderReplaceRequested) -> Option<Ground> {
        let account = self.account_of(asked.order_id)?;
        if asked.terms.side == Side::Buy || asked.mark.is_none() {
            return None;
        }
        match account.order(asked.order_id)?.created().purpose {
            OrderPurpose::Exit(_) => Some(Ground::ServesExit),
            OrderPurpose::Protect(_) => less_risk(account, asked.order_id),
            _ => None,
        }
    }

    /// Hands to the emergency log what it does not have. It waits for nothing.
    pub(super) fn append(&mut self) {
        if !self.has_failed || !self.failure.has_a_file() {
            return;
        }
        let now = self.clock.mono_ns();
        let of_the_modes = self.world.modes.for_the_file();
        for (records, number) in self.failure.append(of_the_modes, now) {
            let place = number.map_or(Place::Nowhere, Place::File);
            self.are_at(&records, place);
        }
    }

    fn are_at(&mut self, records: &[EventId], place: Place) {
        for held in &mut self.waiting {
            if records.contains(&held.record) {
                held.place = place;
            }
        }
    }

    /// `false`: neither of the two logs has said anything about the failure.
    pub(super) fn hear_of_the_file(&mut self) -> Result<bool, Fault> {
        let mut has_worked = false;
        while let Some(said) = self.inbox.of_the_file() {
            has_worked = true;
            match said {
                OfTheFile::Told(Told::Appended(number, result)) => {
                    let now = self.clock.mono_ns();
                    let records = self.failure.answered(number, &result, now);
                    let is_stored = result.is_ok();
                    self.world.modes.were_appended(&records, is_stored);
                    let place = if is_stored {
                        Place::Stored
                    } else {
                        Place::Nowhere
                    };
                    self.are_at(&records, place);
                }
                OfTheFile::Told(Told::Found(found)) => self.replays(found),
                // The log names a file that could not be laid out, and the first append tries again.
                OfTheFile::Told(Told::LaidOut(_)) => {}
                OfTheFile::Replayed(replayed) => self.has_the_journal_back(replayed)?,
                OfTheFile::Silent => {
                    let records = self.failure.gives_up(does_not_commit());
                    self.world.modes.were_appended(&records, false);
                    self.are_at(&records, Place::Nowhere);
                }
            }
        }
        if self.failure.makes_ready && self.world.link.is_ready() {
            self.failure.makes_ready = false;
            self.world.modes.ready();
        }
        Ok(has_worked)
    }

    /// The owner's Resume. While a commit hangs it is refused (scenario 85).
    pub(super) fn resumes(&mut self, record: Box<Record>, answer: SyncSender<Resumed>) {
        if self.journal.is_outstanding() {
            // Whoever has asked can have gone.
            let _ = answer.send(Err(does_not_commit()));
        } else {
            self.failure.resumes(record, answer, does_not_commit());
        }
    }

    /// Brings the file and the memory into the journal (T-FSM-299).
    fn replays(&mut self, found: Found) {
        let Some(records) = self.failure.found(found, self.world.modes.unrecorded()) else {
            return;
        };
        let to_core = ToCore(Arc::clone(&self.inbox));
        let handed = self
            .journal
            .replay(records, move |replayed| to_core.replayed(replayed));
        if let Err(error) = handed {
            self.journal_failed(&error);
        }
    }

    /// The journal has everything (T-FSM-300). The latch is released, and the broker is asked for
    /// what it has. Entries wait until that was compared, and a sell that was withdrawn is decided
    /// again by the first step from here on (T-FSM-258).
    fn has_the_journal_back(&mut self, replayed: Replayed) -> Result<(), Fault> {
        let Some((records, answer)) = self.failure.is_over() else {
            return Ok(());
        };
        self.has_failed = false;
        self.durable_seq = self.durable_seq.max(self.journal.durable_seq());
        // The numbers that the journal had given out before count no more, and the pages would wait
        // for one that is higher than all of now.
        self.taken_seq = self.durable_seq;
        for held in &mut self.waiting {
            if records.contains(&held.record) {
                held.place = Place::Stored;
            }
        }
        self.failure.resets(replayed);
        self.failure.makes_ready |= self.world.modes.journal_is_back();
        // Whoever has asked can have gone.
        let _ = answer.send(Ok(()));
        self.hand_over();
        if !self.world.link.is_connected() {
            // The comparison follows with the connection.
            return Ok(());
        }
        for change in [ConnectionChange::LinkLost, ConnectionChange::LinkRestored] {
            let Now { ts_ns, mono_ns } = self.now();
            let venue = self.world.venue;
            self.heard(VenueEvent {
                ts_ns,
                mono_ns,
                report: VenueReport::Connection { venue, change },
            })?;
        }
        Ok(())
    }
}

/// While only the emergency log takes records, a target moves only when it no longer fits or for a
/// rule that lowers it.
fn less_risk(account: &Account, order_id: OrderId) -> Option<Ground> {
    Some(match account.why_replaced(order_id)? {
        LessRisk::Fits => Ground::FitsProtection,
        LessRisk::Lowers => Ground::LowersStop,
    })
}

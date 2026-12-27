//! The one place where a command leaves (04 §5, 06 L15). A record that holds a command waits here until
//! the core has seen it durable. Then the command is released or withdrawn, once.

use super::entry::Terms;
use super::{Core, Fault, World, halted};
use crate::mode_controller::Action;
use intellect_core::event::{Event, Record, Stream};
use intellect_core::id::{EventId, OrderId};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::AccountRef;
use intellect_core::signal_types::Stage;
use intellect_core::trading_types::{DurableCommand, OrderPurpose};
use trading::account::{Refusal, Step, What, not_ready};
use trading::risk::Now;

/// A record whose command has not left.
pub(super) struct Held {
    pub record: EventId,
    account: AccountRef,
    order_id: OrderId,
    /// `None`: the journal had no room for it yet.
    pub seq: Option<u64>,
    /// The order, when the command is to place a new one.
    pub creates: Option<OrderId>,
    leaves: Leaves,
}

enum Leaves {
    /// It reduces risk, so no state of the platform keeps it. Only a venue that is away does.
    Exit,
    /// It adds exposure. `None`: the account has made it by itself.
    Entry(Option<Box<Terms>>),
}

/// The record of a command is durable. Only the comparison with the word of the journal makes one,
/// and without one nothing here reaches the venue.
struct Durable(EventId);

impl Held {
    /// `None`: this record holds no command. The first entry gets the terms.
    pub fn of(record: &Record, terms: &mut Option<Box<Terms>>) -> Option<Self> {
        let Stream::Account(account) = &record.stream else {
            return None;
        };
        let (order_id, leaves) = match &record.event {
            Event::OrderCreated(created) => match created.purpose {
                OrderPurpose::Entry => (created.order_id, Leaves::Entry(terms.take())),
                _ => (created.order_id, Leaves::Exit),
            },
            // A record that does not say whether it adds exposure counts as one that does. Only a
            // sell of the engine has a mark.
            Event::OrderReplaceRequested(asked) => match (asked.mark, asked.adds_exposure) {
                (None, None | Some(true)) => (asked.order_id, Leaves::Entry(terms.take())),
                (Some(_), _) | (None, Some(false)) => (asked.order_id, Leaves::Exit),
            },
            Event::OrderCancelRequested(asked) if !asked.is_wish => (asked.order_id, Leaves::Exit),
            _ => return None,
        };
        let creates = match &record.event {
            Event::OrderCreated(created) => Some(created.order_id),
            _ => None,
        };
        Some(Self {
            record: record.event_id,
            account: account.clone(),
            order_id,
            seq: None,
            creates,
            leaves,
        })
    }

    /// The row of 16 §7 that an entry stands in.
    fn action(&self, terms: Option<&Terms>) -> Action {
        match (self.creates, terms) {
            (None, _) => Action::AddToEntry,
            (Some(_), Some(terms)) if terms.is_the_owners() => Action::ManualEntry,
            (Some(_), _) => Action::AutomatedEntry,
        }
    }

    pub fn is_durable(&self, durable_seq: u64) -> bool {
        self.seq.is_some_and(|seq| seq <= durable_seq)
    }

    fn seen(&self, durable_seq: u64) -> Option<Durable> {
        self.is_durable(durable_seq).then_some(Durable(self.record))
    }

    /// Whether it still leaves after the journal has failed behind this record.
    pub fn is_a_durable_exit(&self, durable_seq: u64) -> bool {
        matches!(self.leaves, Leaves::Exit) && self.seen(durable_seq).is_some()
    }
}

impl World {
    /// What has changed since the command was decided and speaks against it now. The account asks
    /// what it knows itself, and the modes are asked last, in the moment of the hand-over
    /// (REQ-API-009).
    fn reason_against(&self, held: &Held, now: Now) -> Option<Reason> {
        // It would wait at the venue for the reconnect, and go to a market that nobody has judged.
        // Taken back, it is decided again as soon as the venue is there (T-FSM-233, T-FSM-252).
        if !self.link.is_connected() {
            return Some(not_ready(self.venue, self.link.in_words()));
        }
        let Leaves::Entry(terms) = &held.leaves else {
            return None;
        };
        let capital = terms.as_ref().map(|terms| &terms.capital);
        let mut accounts = [Some(&held.account), capital].into_iter().flatten();
        if let Some(account) = accounts.find(|account| !self.is_ready(account)) {
            let is_own = account.venue() == self.venue;
            let not_compared = "what the account holds does not agree with the broker yet";
            let state = if is_own {
                self.link.in_words()
            } else {
                not_compared
            };
            return Some(not_ready(account.venue(), state));
        }
        self.has_changed(terms.as_ref()?, now)
    }
}

impl Core {
    /// Judges every command whose record is durable, the oldest first. `is_read`: the venue has
    /// nothing more to say. While it has, a fill can be among it, and no entry leaves before that
    /// is booked.
    pub(super) fn release(&mut self, is_read: bool) -> Result<bool, Fault> {
        let mut has_worked = self.has_failed && self.withdraw_without_a_record()?;
        let mut at = 0;
        while let Some(held) = self.waiting.get(at) {
            let Some(durable) = held.seen(self.durable_seq) else {
                break;
            };
            // Without room it stays as it is: created, and not sent. Nothing behind it is asked, or
            // it would overtake when there is room a moment later. What is taken back needs none.
            if self.world.link.is_connected() && !self.venue.has_room() {
                break;
            }
            let may_leave = is_read || matches!(held.leaves, Leaves::Exit);
            if may_leave && self.decide(durable, at)? {
                has_worked = true;
            } else {
                at += 1;
            }
        }
        Ok(has_worked)
    }

    /// Withdraws what waits for a record that never comes, because the journal has failed (10 §2).
    /// No entry leaves in HALTED, so each goes. What is no entry is decided again as soon as a
    /// record is taken, and its reason says so (T-FSM-258, T-FSM-278). Here `emergency.log` gets
    /// its chance first (M1-49). `false`: there was none.
    fn withdraw_without_a_record(&mut self) -> Result<bool, Fault> {
        let mut has_worked = false;
        for held in std::mem::take(&mut self.waiting) {
            if held.is_a_durable_exit(self.durable_seq) {
                self.waiting.push_back(held);
                continue;
            }
            has_worked = true;
            let reason = match held.leaves {
                Leaves::Entry(_) => halted(),
                Leaves::Exit => {
                    let mut seats = self.seats.iter();
                    let order = seats.find_map(|seat| seat.account().order(held.order_id));
                    let contract = order.map(|order| order.contract().to_string());
                    let contract = contract.map_or(EvidenceValue::Absent, EvidenceValue::Text);
                    Reason::new(ReasonCode::NoDurableRecord, [("contract", contract)])
                }
            };
            self.withdraw(&held, reason)?;
        }
        Ok(has_worked)
    }

    /// Lets the command go or takes it back. `false`: it goes on waiting.
    fn decide(&mut self, durable: Durable, at: usize) -> Result<bool, Fault> {
        let Some(held) = self.waiting.remove(at) else {
            return Ok(false);
        };
        let let_go = match self.world.reason_against(&held, self.now()) {
            Some(reason) => Err(reason),
            None => self.let_go(durable, &held)?,
        };
        match let_go {
            Ok(step) if matches!(step.refused, Some(Refusal::NotNow(_))) => {
                self.waiting.insert(at, held);
                return Ok(false);
            }
            Ok(step) => self.keep(step, None),
            Err(reason) => self.withdraw(&held, reason)?,
        }
        Ok(true)
    }

    /// The step of the account and the hand-over to the venue. For an entry the modes stand still
    /// from the check to the end of it. So a press of the kill switch comes before, and the entry
    /// stays here, or after, and then it had left before the press was answered.
    fn let_go(
        &mut self,
        Durable(record): Durable,
        held: &Held,
    ) -> Result<Result<Step, Reason>, Fault> {
        let modes = self.world.modes.clone();
        let gate = match &held.leaves {
            Leaves::Exit => None,
            Leaves::Entry(terms) => {
                let gate = match modes.gate(held.action(terms.as_deref())) {
                    Ok(gate) => gate,
                    Err(reason) => return Ok(Err(reason)),
                };
                let changed = terms.as_ref().and_then(|terms| {
                    let (book, cause) = if terms.is_the_owners() {
                        (gate.manual_book(), "MANUAL_ROUTE")
                    } else {
                        (gate.automated_book(), "DRY_RUN")
                    };
                    (terms.book != book).then_some(cause)
                });
                if let Some(cause) = changed {
                    let cause = EvidenceValue::Text(cause.to_owned());
                    let code = ReasonCode::CancelledBeforeSend;
                    return Ok(Err(Reason::new(code, [("cause", cause)])));
                }
                Some(gate)
            }
        };
        let mut step = self.step(&held.account, What::Release(record), None)?;
        let has_left = !step.commands.is_empty();
        for command in step.commands.drain(..) {
            let command = DurableCommand::after_durable_record(command);
            self.venue.send(command);
        }
        drop(gate);
        if let Some(order_id) = held.creates.filter(|_| has_left) {
            let now = self.clock.mono_ns();
            self.traces.passes(order_id, Stage::SocketWritten, now);
        }
        Ok(Ok(step))
    }

    /// After it the command can never leave, also when its record becomes durable later.
    pub(super) fn withdraw(&mut self, held: &Held, reason: Reason) -> Result<(), Fault> {
        let record = held.record;
        let what = What::Withdraw { record, reason };
        let step = self.step(&held.account, what, None)?;
        self.keep(step, None);
        Ok(())
    }
}

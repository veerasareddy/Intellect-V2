//! The commands of the owner on positions and on orders that nobody knows (19 §4): the way from the
//! page to the trading core and back. Nothing about a trade is decided here. The answer says whether
//! the core has taken the command over, and what comes of it is on the topics.
//!
//! A key gets its first answer again (REQ-A-017). The answers of this run are kept here. Of an
//! earlier one the journal has the keys, on the records that followed from the command.

use crate::engine::EngineError;
use crate::mode_controller::{KeyInJournal, ModeController, halted_by};
use crate::owner::Owner;
use crate::trading_core::manual::{Consent, Order, Placed};
use crate::trading_core::owner::{Settlement, Word};
use crate::trading_core::{Stopped, ToCore};
use api::envelope::{Accepted, CommandEnvelope, Refusal};
use api::types::cancel_all::{AllCancelled, LeftOutOrder};
use api::types::identity::Id;
use api::types::text::NoFields;
use api::types::trading::{
    AllFlattened, AssignExecution, ExitPrice, Flatten, FlattenAll, LeftOut, LimitExit, ModifyOrder,
    OrderPlaced, OrderRequest, OrderTicket, OwnerResolution, OwnerText, PlaceOrder, Preflight,
    SetPolicy, TicketTarget,
};
use intellect_core::enums::{OrderType, Side};
use intellect_core::event::Event;
use intellect_core::id::{CommandId, IdempotencyKey, OrderId, TradeId, canonical_text};
use intellect_core::num::{Money, Pct};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::signal_types::{OrderPrice, Outcome};
use intellect_core::trading_types::{CancelCause, HaltCause, OrderPurpose};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use trading::account::{self, LimitAt, OwnerCommand, Policy};

const RESOLUTION: &str = "orders.owner_resolution";
/// What a flatten of all and what a cancel of all have left out.
type LeftOutBy = (Vec<(TradeId, Refusal)>, Vec<(OrderId, Refusal)>);

pub(crate) struct OwnerCommands {
    /// `None` in a normal start before the brokers. Then there is no trade.
    core: Option<ToCore>,
    modes: ModeController,
    /// The first answer of each key since the start.
    answers: Mutex<HashMap<IdempotencyKey, Result<Taken, Refusal>>>,
}

/// A command that the core has taken over.
#[derive(Clone)]
struct Taken {
    command_id: CommandId,
    done: Done,
}

#[derive(Clone)]
enum Done {
    /// Nothing more is to be said, or it is in the journal.
    Recorded,
    /// The positions that a flatten of all has left out.
    LeftOut(Vec<(TradeId, Refusal)>),
    /// The orders that a cancel of all has left out.
    NotCancelled(Vec<(OrderId, Refusal)>),
    Placed(Placed),
}

impl OwnerCommands {
    pub(crate) fn new(core: Option<ToCore>, modes: ModeController) -> Self {
        Self {
            core,
            modes,
            answers: Mutex::default(),
        }
    }

    /// `positions.limit_exit`, `positions.flatten`, `positions.set_policy` and
    /// `positions.assign_execution`.
    pub(crate) fn order<B: Into<Word>>(
        &self,
        command: CommandEnvelope<B>,
    ) -> Result<Accepted, EngineError> {
        let (id, key) = (command.command_id, command.idempotency_key);
        let Taken { command_id, .. } = self.take(id, key, command.body.into(), Ok(()))?;
        Ok(Accepted { command_id })
    }

    /// `positions.flatten_all`.
    pub(crate) fn flatten_all(
        &self,
        command: CommandEnvelope<FlattenAll>,
    ) -> Result<AllFlattened, EngineError> {
        let (id, key) = (command.command_id, command.idempotency_key);
        let confirmed = command.body.position_unconfirmed.iter();
        let confirmed = confirmed.map(|id| id.0).collect();
        let taken = self.take(id, key, Word::FlattenAll { confirmed }, Ok(()))?;
        let left_out = match taken.done {
            Done::LeftOut(left_out) => left_out,
            Done::Recorded | Done::Placed(_) | Done::NotCancelled(_) => self.left_out_by(&key)?.0,
        };
        let left_out = left_out.into_iter().map(|(trade_id, refusal)| LeftOut {
            trade_id: Id(trade_id),
            reason: refusal.into(),
        });
        Ok(AllFlattened {
            accepted: Accepted {
                command_id: taken.command_id,
            },
            left_out: left_out.collect(),
        })
    }

    /// What a flatten of all or a cancel of all in an earlier run has left out. A refusal has no
    /// record, so it is worked out from what the core held at the first record of the key.
    fn left_out_by(&self, key: &IdempotencyKey) -> Result<LeftOutBy, EngineError> {
        let records = self.modes.records_with(key)?;
        let records =
            records.ok_or_else(|| Refusal::from(halted_by(HaltCause::DatabaseIntegrity)))?;
        let (Some(core), Some(first)) = (&self.core, records.first()) else {
            return Ok(LeftOutBy::default());
        };
        let left_out = core.left_out_at(first.ts_ns);
        let (positions, orders) = left_out.map_err(|_| EngineError::Stopped)?;
        let positions = positions.into_iter().map(|(id, it)| (id, shown(it)));
        let orders = orders.into_iter().map(|(id, it)| (id, shown(it)));
        Ok((positions.collect(), orders.collect()))
    }

    /// `orders.owner_resolution`. It asks for the password anew (21 §5).
    pub(crate) fn resolve(
        &self,
        owner: &Owner,
        command: CommandEnvelope<OwnerResolution>,
    ) -> Result<Accepted, EngineError> {
        let (id, key) = (command.command_id, command.idempotency_key);
        let (order_id, reauth, shown, how) = match command.body {
            OwnerResolution::AcknowledgeRisk(it) => (
                it.order_id.0,
                it.reauth,
                it.ack_text,
                Settlement::TakesTheRisk,
            ),
            OwnerResolution::OffPlatformResolved(it) => (
                it.order_id.0,
                it.reauth,
                it.ack_text,
                Settlement::OffPlatform {
                    broker_reference: it.broker_reference.0,
                    note: it.note.0,
                },
            ),
        };
        let shown = amount_in(&shown)?;
        let word = Word::Settle {
            order_id,
            shown,
            how,
        };
        let is_asked = || {
            let is_new = matches!(self.modes.look_up(&key)?, KeyInJournal::New);
            Ok(is_new && !self.answers().contains_key(&key))
        };
        let taken = owner.confirmed(RESOLUTION, reauth, is_asked, |password| {
            self.take(id, key, word, password)
        })?;
        Ok(Accepted {
            command_id: taken.command_id,
        })
    }

    fn take(
        &self,
        id: CommandId,
        key: IdempotencyKey,
        word: Word,
        permitted: Result<(), Reason>,
    ) -> Result<Taken, EngineError> {
        self.once((id, key), word.only_exits(), || match permitted {
            Err(reason) => Ok(Err(reason.into())),
            Ok(()) => self.say(OwnerCommand { id, key }, word),
        })
    }

    /// Does what a key asks for once. `runs_unread`: also when nobody can look the key up.
    fn once(
        &self,
        (id, key): (CommandId, IdempotencyKey),
        runs_unread: bool,
        act: impl FnOnce() -> Result<Result<Done, Refusal>, EngineError>,
    ) -> Result<Taken, EngineError> {
        if let Some(answer) = self.answers().get(&key) {
            return Ok(answer.clone()?);
        }
        // Not under the lock: a slow disk must not hold up another command.
        match self.modes.look_up(&key)? {
            KeyInJournal::New => {}
            KeyInJournal::Recorded(command_id) => {
                return Ok(Taken {
                    command_id: command_id.unwrap_or(id),
                    done: Done::Recorded,
                });
            }
            // More than is held is never sold, so an exit runs, although it can be the second time
            // (10 §8a).
            KeyInJournal::Unknown if runs_unread => {}
            // It ran before, or nobody knows it. The answer is "not confirmed".
            KeyInJournal::Damaged | KeyInJournal::Unknown => {
                return Err(halted_by(HaltCause::DatabaseIntegrity).into());
            }
        }
        // Over the whole command, so that the same key never runs beside itself.
        let mut answers = self.answers();
        if let Some(answer) = answers.get(&key) {
            return Ok(answer.clone()?);
        }
        let answer = act()?.map(|done| Taken {
            command_id: id,
            done,
        });
        answers.insert(key, answer.clone());
        Ok(answer?)
    }

    fn say(&self, command: OwnerCommand, word: Word) -> Result<Result<Done, Refusal>, EngineError> {
        let Some(core) = &self.core else {
            return Ok(without_a_trade(&word).map(Done::LeftOut));
        };
        let said = core.owner_says(command, word);
        let said = said.map_err(|_| EngineError::Stopped)?;
        let shown = |(trade_id, refusal)| (trade_id, shown(refusal));
        Ok(said
            .map(|left_out| Done::LeftOut(left_out.into_iter().map(shown).collect()))
            .map_err(self::shown))
    }

    /// `orders.preflight`. It has no second effect, so its key is not remembered: a resend gets a
    /// token that is not used up.
    pub(crate) fn preflight(
        &self,
        command: CommandEnvelope<OrderTicket>,
    ) -> Result<Box<Preflight>, EngineError> {
        let order = ordered_by(command.body)?;
        let Some(core) = &self.core else {
            return Err(Refusal::from(without_a_capital(&order)).into());
        };
        let checked = core.check(order).map_err(|_| EngineError::Stopped)?;
        Ok(checked.map_err(Refusal::from)?)
    }

    /// `orders.place`.
    pub(crate) fn place(
        &self,
        command: CommandEnvelope<PlaceOrder>,
    ) -> Result<OrderPlaced, EngineError> {
        let (id, key) = (command.command_id, command.idempotency_key);
        let (ticket, consent) = confirmed_in(command.body)?;
        let order = ordered_by(ticket)?;
        // A second order would add exposure, so none is sent under a key that nobody can look up.
        let taken = self.once((id, key), false, || {
            let Some(core) = &self.core else {
                return Ok(Err(without_a_capital(&order).into()));
            };
            let placed = core.place(OwnerCommand { id, key }, order, consent);
            let placed = placed.map_err(|_| EngineError::Stopped)?;
            Ok(placed.map(Done::Placed).map_err(Into::into))
        })?;
        let placed = match taken.done {
            Done::Placed(placed) => placed,
            Done::Recorded | Done::LeftOut(_) | Done::NotCancelled(_) => self.placed_by(&key)?,
        };
        Ok(OrderPlaced {
            accepted: Accepted {
                command_id: taken.command_id,
            },
            trade_id: Id(placed.trade_id),
            order_id: Id(placed.order_id),
        })
    }

    /// What an order command of an earlier run has come to, from its records.
    fn placed_by(&self, key: &IdempotencyKey) -> Result<Placed, EngineError> {
        let records = self.modes.records_with(key)?;
        let records =
            records.ok_or_else(|| Refusal::from(halted_by(HaltCause::DatabaseIntegrity)))?;
        for record in records {
            match record.event {
                Event::OrderCreated(it) if it.purpose == OrderPurpose::Entry => {
                    return Ok(Placed {
                        trade_id: it.trade_id,
                        order_id: it.order_id,
                    });
                }
                Event::DecisionRecorded(it) => {
                    if let Outcome::Suppressed(reason) = it.outcome {
                        return Err(Refusal::from(reason).into());
                    }
                }
                _ => {}
            }
        }
        let problem = "another command has it";
        Err(Refusal::invalid_shape("idempotency_key", problem).into())
    }

    /// `orders.modify`.
    pub(crate) fn modify(
        &self,
        command: CommandEnvelope<ModifyOrder>,
    ) -> Result<Accepted, EngineError> {
        let (id, key) = (command.command_id, command.idempotency_key);
        let ModifyOrder {
            order_id,
            limit_px,
            qty,
        } = command.body;
        if limit_px.is_none() && qty.is_none() {
            let problem = "a new price or a new quantity is needed";
            return Err(Refusal::invalid_shape("limit_px", problem).into());
        }
        let terms = (limit_px.map(|it| it.0), qty.map(|it| it.0));
        self.on_an_order((id, key), false, order_id.0, |core, command, order_id| {
            core.modify(command, order_id, terms)
        })
    }

    /// `orders.cancel`. The same order is cancelled again at most, so it runs also when nobody can
    /// look up its key.
    pub(crate) fn cancel(
        &self,
        command: CommandEnvelope<OrderRequest>,
    ) -> Result<Accepted, EngineError> {
        let (id, key) = (command.command_id, command.idempotency_key);
        let order_id = command.body.order_id.0;
        self.on_an_order((id, key), true, order_id, |core, command, order_id| {
            core.cancel(command, order_id, CancelCause::Owner)
        })
    }

    fn on_an_order(
        &self,
        (id, key): (CommandId, IdempotencyKey),
        runs_unread: bool,
        order_id: OrderId,
        ask: impl FnOnce(
            &ToCore,
            OwnerCommand,
            OrderId,
        ) -> Result<Result<(), account::Refusal>, Stopped>,
    ) -> Result<Accepted, EngineError> {
        let taken = self.once((id, key), runs_unread, || {
            let Some(core) = &self.core else {
                return Ok(Err(no_order("order", order_id)));
            };
            let done = ask(core, OwnerCommand { id, key }, order_id);
            let done = done.map_err(|_| EngineError::Stopped)?;
            Ok(done.map(|()| Done::Recorded).map_err(shown))
        })?;
        Ok(Accepted {
            command_id: taken.command_id,
        })
    }

    /// `orders.cancel_all`. Like the cancel of one order it runs also when nobody can look up its
    /// key: an owner who wants every order gone must not be kept by a database that has failed. It
    /// names each order that it left out (19 §4, ADR-0060), also to a key of an earlier run.
    pub(crate) fn cancel_all(
        &self,
        command: CommandEnvelope<NoFields>,
    ) -> Result<AllCancelled, EngineError> {
        let (id, key) = (command.command_id, command.idempotency_key);
        let taken = self.once((id, key), true, || {
            let Some(core) = &self.core else {
                return Ok(Ok(Done::NotCancelled(Vec::new())));
            };
            let done = core.cancel_all(OwnerCommand { id, key });
            let done = done.map_err(|_| EngineError::Stopped)?;
            let shown_all = |left_out: Vec<_>| left_out.into_iter().map(|(id, it)| (id, shown(it)));
            Ok(done
                .map(|it| Done::NotCancelled(shown_all(it).collect()))
                .map_err(shown))
        })?;
        let left_out = match taken.done {
            Done::NotCancelled(left_out) => left_out,
            Done::Recorded | Done::Placed(_) | Done::LeftOut(_) => self.left_out_by(&key)?.1,
        };
        let left_out = left_out
            .into_iter()
            .map(|(order_id, refusal)| LeftOutOrder {
                order_id: Id(order_id),
                reason: refusal.into(),
            });
        Ok(AllCancelled {
            accepted: Accepted {
                command_id: taken.command_id,
            },
            left_out: left_out.collect(),
        })
    }

    fn answers(&self) -> MutexGuard<'_, HashMap<IdempotencyKey, Result<Taken, Refusal>>> {
        self.answers.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Without a trading core there is nothing that could be named, and nothing to sell.
fn without_a_trade(word: &Word) -> Result<Vec<(TradeId, Refusal)>, Refusal> {
    match word {
        Word::FlattenAll { .. } => Ok(Vec::new()),
        Word::LimitExit { trade_id, .. }
        | Word::Flatten { trade_id, .. }
        | Word::Policy { trade_id, .. } => Err(no_position(*trade_id)),
        Word::AssignSale { exec_key, .. } => {
            let id = exec_key.native_exec_id().to_owned();
            Err(Refusal::unknown_id("sale", id))
        }
        Word::Settle { order_id, .. } => Err(no_order("order", *order_id)),
    }
}

fn no_position(id: TradeId) -> Refusal {
    Refusal::unknown_id("position", canonical_text(id.as_bytes()))
}

fn no_order(kind: &str, id: OrderId) -> Refusal {
    Refusal::unknown_id(kind, canonical_text(id.as_bytes()))
}

/// Why the account has not done it, in the words of the contract (19 §3).
fn shown(refusal: account::Refusal) -> Refusal {
    use account::Refusal as Why;
    match refusal {
        Why::Because(reason) => reason.into(),
        Why::NoTrade(id) => no_position(id),
        Why::NoOpenOrder(id) => no_order("order", id),
        // It is known what became of it.
        Why::NotUnknown(id) => no_order("unclear order", id),
        Why::NotRepeated(amount) => {
            let (amount, currency) = (amount.amount_text(), amount.currency());
            let problem = format!("it has to repeat {amount} {currency}");
            Refusal::invalid_shape("ack_text", &problem)
        }
        Why::NoReference(_) => Refusal::invalid_shape("broker_reference", "it is empty"),
        // The platform halts by it.
        Why::Unbalanced(_) => halted_by(HaltCause::LedgerUnbalancedEntries).into(),
        Why::NotNow(_) => {
            let problem = "an earlier step of this order has no answer yet, or it is being ended. \
                           Try it again in a moment";
            Refusal::invalid_shape("order_id", problem)
        }
        Why::NothingToChange(_) => {
            Refusal::invalid_shape("order_id", "the order has these terms already")
        }
        Why::NotInPlace(_) => {
            let problem =
                "its venue cannot change it while it works. Cancel it and place a new one";
            Refusal::invalid_shape("order_id", problem)
        }
        // No command of this file asks for what this refuses.
        Why::NothingHeld(_) => Refusal::invalid_shape("body", "nothing can be done with it now"),
    }
}

/// While no session is played no account has a capital (30 §3).
fn without_a_capital(order: &Order) -> Reason {
    let evidence = [
        ("instrument", order.contract.underlying().to_string()),
        ("environment", order.account.environment().to_string()),
    ];
    let evidence = evidence.map(|(name, text)| (name, EvidenceValue::Text(text)));
    Reason::new(ReasonCode::NoEquity, evidence)
}

fn ordered_by(ticket: OrderTicket) -> Result<Order, Refusal> {
    if ticket.side.0 != Side::Buy {
        let problem = "a sale is ordered on its position, not with a ticket";
        return Err(Refusal::invalid_shape("side", problem));
    }
    let price = match (ticket.order_type.0, ticket.limit_px) {
        (OrderType::Lmt, Some(limit)) => OrderPrice::Limit(limit.0),
        (OrderType::Mkt, None) => OrderPrice::Market,
        (OrderType::Lmt, None) => {
            let problem = "a limit order needs its price";
            return Err(Refusal::invalid_shape("limit_px", problem));
        }
        (OrderType::Mkt, Some(_)) => {
            let problem = "a market order has no price";
            return Err(Refusal::invalid_shape("limit_px", problem));
        }
    };
    let TicketTarget { enabled, pct } = ticket.target;
    if enabled && pct.0 <= Pct::from_micros(0) {
        let problem = "a target is above the price of the entry";
        return Err(Refusal::invalid_shape("target.pct", problem));
    }
    Ok(Order {
        account: ticket.account.0,
        contract: ticket.contract.0,
        qty: ticket.qty.0,
        price,
        target: enabled.then_some(pct.0),
    })
}

/// The ticket of a command and by which right it is sent.
fn confirmed_in(body: PlaceOrder) -> Result<(OrderTicket, Consent), Refusal> {
    let consent = match (body.preflight_token, body.quick) {
        (Some(token), false) => Consent::Token(token),
        (None, true) => Consent::Quick,
        _ => {
            let problem = "either the token of the check or a quick order is needed";
            return Err(Refusal::invalid_shape("preflight_token", problem));
        }
    };
    let ticket = OrderTicket {
        account: body.account,
        contract: body.contract,
        side: body.side,
        qty: body.qty,
        order_type: body.order_type,
        limit_px: body.limit_px,
        target: body.target,
    };
    Ok((ticket, consent))
}

/// The amount that the owner repeats, with its currency or without.
fn amount_in(OwnerText(text): &OwnerText) -> Result<Money, Refusal> {
    let mut words = text.split_whitespace();
    let (amount, currency) = (words.next().unwrap_or_default(), words.next());
    let money = Money::parse(amount, currency.unwrap_or("USD")).ok();
    let money = money.filter(|_| words.next().is_none());
    money.ok_or_else(|| Refusal::invalid_shape("ack_text", "it is no amount"))
}

impl From<LimitExit> for Word {
    fn from(LimitExit { trade_id, price }: LimitExit) -> Self {
        Self::LimitExit {
            trade_id: trade_id.0,
            at: match price {
                ExitPrice::LimitPx(price) => LimitAt::Price(price.0),
                ExitPrice::OverCostPct(pct) => LimitAt::Percent(pct.0),
            },
        }
    }
}

impl From<Flatten> for Word {
    fn from(body: Flatten) -> Self {
        Self::Flatten {
            trade_id: body.trade_id.0,
            is_confirmed: body.position_unconfirmed,
        }
    }
}

impl From<SetPolicy> for Word {
    fn from(body: SetPolicy) -> Self {
        let (trade_id, policy) = match body {
            SetPolicy::SystemManaged(trade) => (trade.trade_id, Policy::SystemManaged),
            SetPolicy::ProtectionOnly(trade) => (trade.trade_id, Policy::ProtectionOnly),
            SetPolicy::UserManaged(trade) => {
                let with_target = trade.target_on;
                (trade.trade_id, Policy::UserManaged { with_target })
            }
        };
        Self::Policy {
            trade_id: trade_id.0,
            policy,
        }
    }
}

impl From<AssignExecution> for Word {
    fn from(body: AssignExecution) -> Self {
        Self::AssignSale {
            exec_key: body.exec_key.0,
            trade_id: body.trade_id.0,
        }
    }
}

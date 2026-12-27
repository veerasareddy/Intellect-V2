//! The stop ladder (08 §Stop ladder, 13 §5 to §5b): how an exit that is decided gets out.
//!
//! Before each of its orders every sell of the trade that can still fill is ended. Then a limit
//! below the bid goes out, it is lowered step by step, and in the end the market order follows. So
//! no two sells of an exit stand beside each other. Like the protection it is judged after every
//! input. It asks `Orders` for each order, each change and each cancel, and sends nothing itself.
//!
//! The owner's own limit exit is a step here too, so that the same clearing comes before it (13
//! §5c).
//!
//! It lives in memory only: after a restart the exit is decided anew (07 §6), but for what the
//! owner has ordered.

use super::ledger::Allocation;
use super::orders::{NewOrder, Order, Orders};
use super::protection::{self, stage_of};
use super::sell_bound::{Bound, executable_sell_qty, in_full};
use super::shield::is_of_this_session;
use super::trade::{StandingExit, Trades};
use super::{Refusal, Turn, Why};
use intellect_core::contract::{ContractId, Holding, TickGrid, TickTier};
use intellect_core::enums::{Side, WealthPlan};
use intellect_core::event::{Event, OrderCancelRequested, Record};
use intellect_core::id::{EventId, IdError, OrderId, TradeId};
use intellect_core::market_types::{Quote, QuoteSide, Timed};
use intellect_core::num::{Money, Px};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::signal_types::OrderPrice;
use intellect_core::time::{MonoNs, TsNs};
use intellect_core::trading_types::{
    AckOutcome, CancelCause, LadderState, LadderStep, Management, OrderContract, OrderMark,
    OrderPurpose, OrderState, OrderTerms, RejectClass, StandingExits, StopExit, TimeInForce,
};
use std::collections::{BTreeMap, HashMap};
use std::mem;
use std::num::NonZeroU32;
use std::time::Duration;

/// The values that an exit goes by, in one version of the configuration.
#[derive(Clone, Copy, Debug)]
pub struct LadderSettings {
    /// `shield.fresh_bid_max_age_s`.
    pub fresh_bid_max_age: Duration,
    /// `ladder.ticks_below_bid`.
    pub ticks_below_bid: u32,
    /// `ladder.rung_interval_ms`.
    pub rung_interval: Duration,
    /// `ladder.reprices`.
    pub reprices: u32,
}

/// What the owner has to know of an exit that has not closed its position (17 §3,
/// `position.exit_not_closed`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotClosed {
    Held(Reason),
    /// This sell works, and the cancel that the exit needs did not end it. It is decided again.
    NotCancelled(OrderId),
    /// The market order has ended too, and the next round has not begun.
    RoundEnded,
    /// The venue rejects the exit for good.
    Rejected,
    /// The session of the contract has closed over it.
    SessionClosed,
    /// The owner's own order works, and this stop had been decided before it (T-FSM-291).
    OverAStop(StopExit),
    /// This stop has replaced the owner's own order (T-FSM-294).
    ReplacedTheOwners(StopExit),
    /// Nobody knows what became of the owner's own order (T-FSM-295).
    OwnersUnknown(OrderId),
    /// So much is held above the owner's own order, and the policy keeps no stop (T-FSM-317).
    Uncovered(u32),
    /// The owner's own order has ended, and the policy asks for no protection (T-FSM-293).
    OwnersEnded,
    /// The owner manages the position now, so no stop protects it (T-FSM-296, T-FSM-302).
    /// `can_end`: the owner's own order goes on, and its cancel had left already.
    TakenOver {
        can_end: bool,
    },
    /// A limit exit of the owner's that still waited at the last stop is not taken up again.
    LimitExitDropped,
    /// A flatten of an earlier session is not taken up again.
    FlattenDropped,
}

#[derive(Debug, Default)]
#[cfg_attr(test, derive(Clone))]
pub(super) struct Ladder {
    exits: BTreeMap<TradeId, Exit>,
    /// The last bid of each contract that a trade is in.
    bids: HashMap<ContractId, Timed<QuoteSide>>,
    /// What stood by the records, until the first step after a restart takes it up.
    before: BTreeMap<TradeId, Before>,
}

/// The exits of a trade in its last record.
#[derive(Clone, Copy, Debug)]
struct Before {
    exits: StandingExits,
    at: TsNs,
    /// The order of the owner's limit exit that is named there. An older one is not it.
    own: Option<OrderId>,
    /// That order has ended since, and nothing came after it.
    is_after_the_owners: bool,
}

/// The exit of one trade.
#[derive(Clone, Debug)]
pub struct Exit {
    /// The newest stop that stands.
    stop: Option<StopExit>,
    decided_by: Option<EventId>,
    /// The stops that were decided so far. Judged again, one of them is the same decision, until it
    /// was seen not breached under an order of the owner's (13 §5c, point 4).
    known: Vec<StopExit>,
    /// The stop is from before a restart, and nobody has judged yet whether it is still breached.
    is_unconfirmed: bool,
    /// The owner's flatten stands.
    flatten: bool,
    /// The owner has confirmed it knowing that it may sell what is not held any more (13 §5c, point
    /// 9). Only a restart forgets that.
    is_confirmed: bool,
    /// Whose rounds these are.
    mark: OrderMark,
    /// The owner's own limit exit, while the step is the owner's.
    own: Option<Own>,
    /// What stays to be said while the exit runs.
    note: Option<NotClosed>,
    /// It has had something to sell. A flatten waits for the first fill (13 §5c, point 9).
    has_held: bool,
    /// As its entry names it.
    contract: OrderContract,
    wealth_plan: Option<WealthPlan>,
    /// Of the version that the trade was made under (13 §4).
    settings: LadderSettings,
    stage: Stage,
    /// The present step, or the next one while the ladder clears or is held.
    step: Step,
    /// When the time of the present rung is over.
    due: MonoNs,
    /// Which round this is, or the last one before the owner's own order, which is of none.
    round: NonZeroU32,
    /// An order of this round went out before the owner's own one came, so the next is another.
    was_a_round: bool,
    /// The last order of the round.
    order: Option<OrderId>,
    /// The lowest limit that it has asked for in the round. No later one is above it, also when a
    /// change to it came too late, was refused or never left (T-FSM-068). A hold before the first
    /// rung ends that.
    lowest: Option<Px>,
    /// An order of it was rejected for good.
    is_last_round: bool,
    /// An order of the rounds was refused for a sell bound, and none has left since (08 "The one
    /// try"). A new round alone does not end that.
    was_too_much: bool,
    skipped: Option<Reason>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// Counts from 0.
    Rung(u32),
    Market,
    /// The end of the round.
    Pause,
    /// The owner's own limit exit. It is of no round.
    Owner,
}

#[derive(Clone, Copy, Debug)]
struct Own {
    price: Px,
    /// The venue has had the order.
    is_accepted: bool,
    is_lost: bool,
    /// What is held above it.
    uncovered: u32,
}

#[derive(Clone, Debug)]
enum Stage {
    /// What can still fill is being ended. It names the sell whose cancel did not work.
    Clearing(Option<OrderId>),
    At,
    /// Until no cause is left.
    Held(Reason),
    /// The re-check has refused the order for a reason that no event takes back. The time after
    /// which it is tried again comes with M1-90.
    Refused(Reason),
    Ended,
    /// Done after the owner's own order, with nothing held for now.
    SoldOut,
    /// With what the owner has to know when the position is still there.
    Done(Option<NotClosed>),
}

/// How the present step ends.
enum Way {
    /// The order is low enough already, and only the step goes on.
    Keeps(Step),
    Lowers {
        next: Step,
        /// The whole one, what has filled included.
        qty: NonZeroU32,
        price: Px,
    },
    Clears(Step),
    /// The same, and nothing new is decided before the next input.
    ClearsLater(Step),
    /// The same step once more, because its order was too much when it should leave.
    TriesOnce,
    Stops(Stage),
}

/// What comes when nothing waits any more that has not left.
enum Next {
    Stands(Stage),
    /// These sells have to end first.
    Ends(Vec<OrderId>),
    Sends {
        step: Step,
        new: NewOrder,
        skipped: Option<Reason>,
    },
}

impl Step {
    /// After the third rung the name stays (08).
    const fn name(self) -> LadderStep {
        match self {
            Self::Rung(0) => LadderStep::Rung0,
            Self::Rung(1) => LadderStep::Rung1,
            Self::Rung(2) => LadderStep::Rung2,
            Self::Rung(_) => LadderStep::Rung3,
            Self::Market => LadderStep::Market,
            Self::Pause => LadderStep::RoundPause,
            Self::Owner => LadderStep::OwnerOrder,
        }
    }
}

impl Ladder {
    pub(super) fn exit(&self, trade_id: TradeId) -> Option<&Exit> {
        self.exits.get(&trade_id)
    }

    /// Whether an exit of the trade stands, and its step is not the owner's own order.
    pub(super) fn has_rounds(&self, trade_id: TradeId) -> bool {
        let exit = self.exit(trade_id);
        exit.is_some_and(|exit| !exit.is_done() && !exit.is_the_owners())
    }

    /// The exit of a trade that is not done.
    pub(super) fn running(&mut self, trade_id: TradeId) -> Option<&mut Exit> {
        let exit = self.exits.get_mut(&trade_id);
        exit.filter(|exit| !exit.is_done())
    }

    /// A stop exit is decided. One that runs goes on as it is, and so does one that the venue has
    /// rejected for good (08, "Events that change no step"), unless the window opens. It replaces
    /// an order of the owner's own that is older (13 §5c).
    pub(super) fn starts(
        &mut self,
        trade_id: TradeId,
        stop: StopExit,
        decided_by: Option<EventId>,
        orders: &Orders,
        trades: &mut Trades,
        turn: &mut Turn,
    ) {
        let Some(new) = Exit::new(trade_id, orders, trades, turn) else {
            turn.step.refused = Some(Refusal::NoTrade(trade_id));
            return;
        };
        let share = trades.ledger.get(trade_id);
        if share.is_none_or(|share| share.held() <= 0 || is_closed(share, turn)) {
            return;
        }
        let exit = self.running_or(trade_id, new);
        // The owner's own order can have left in this very step, and a new round forgets it.
        exit.sees_what_has_left(orders);
        exit.takes(stop, decided_by);
        exit.tells(trade_id, trades);
    }

    /// The owner orders an exit through the ladder. One that runs goes on, and the flatten stands
    /// beside what has started it.
    pub(super) fn flattens(
        &mut self,
        trade_id: TradeId,
        new: Exit,
        is_confirmed: bool,
        trades: &mut Trades,
    ) {
        let is_new = self.running(trade_id).is_none();
        let exit = self.running_or(trade_id, new);
        let pauses = matches!(exit.stage, Stage::At) && exit.step == Step::Pause;
        if is_new || pauses || exit.is_the_owners() || matches!(exit.stage, Stage::Ended) {
            exit.begins(Step::Rung(0));
            exit.mark = OrderMark::OwnerFlatten;
            exit.note = None;
        }
        // The confirmation of an earlier flatten that still stands holds on.
        exit.is_confirmed = is_confirmed || exit.flatten && exit.is_confirmed;
        exit.flatten = true;
        exit.tells(trade_id, trades);
    }

    /// The owner's own limit exit takes the place of the rounds.
    pub(super) fn takes_the_limit(
        &mut self,
        trade_id: TradeId,
        new: Exit,
        price: Px,
        trades: &mut Trades,
    ) {
        let exit = self.running_or(trade_id, new);
        exit.waits_with(price);
        exit.tells(trade_id, trades);
    }

    fn running_or(&mut self, trade_id: TradeId, new: Exit) -> &mut Exit {
        let exit = self.exits.entry(trade_id).or_insert_with(|| new.clone());
        if exit.is_done() {
            *exit = new;
        }
        exit
    }

    /// The owner manages the position from now on, so no stop and no flatten stands any more. Only
    /// `own` goes on, the owner's own order that can still fill (T-FSM-296, T-FSM-302).
    pub(super) fn is_taken_over(
        &mut self,
        trade_id: TradeId,
        own: Option<(OrderId, Px, bool)>,
        trades: &mut Trades,
    ) {
        let Some(exit) = self.running(trade_id) else {
            return;
        };
        exit.stop = None;
        exit.known.clear();
        exit.is_unconfirmed = false;
        exit.flatten = false;
        let can_end = own.is_some_and(|(_, _, can_end)| can_end);
        let told = Some(NotClosed::TakenOver { can_end });
        if let Some((order_id, price, _)) = own {
            exit.stands_at_the_owners(order_id, price);
            exit.note = told;
        } else {
            exit.stage = Stage::Done(told);
        }
        exit.tells(trade_id, trades);
    }

    /// The owner cancels their own order while the next one waits for its end. The next one goes
    /// with it, and what follows is what follows every end of it (13 §5c, point 3).
    pub(super) fn withdraws_the_next(
        &mut self,
        trade_id: TradeId,
        (order_id, price): (OrderId, Px),
        trades: &mut Trades,
    ) {
        let Some(exit) = self.running(trade_id) else {
            return;
        };
        if !exit.waits_for_the_owners() {
            return;
        }
        if exit.flatten {
            // It was ordered after the order that ends, so that one does not replace it.
            exit.goes_back_to_the_rounds();
        } else {
            exit.stands_at_the_owners(order_id, price);
        }
        exit.tells(trade_id, trades);
    }

    /// Takes over a record of the journal, in the order of the journal. Of an exit only what the
    /// owner has ordered is taken up again; the rules are judged anew (T-FSM-298).
    pub(super) fn replay(&mut self, record: &Record, orders: &Orders) {
        match &record.event {
            // A takeover ends a flatten before it, also when `emergency.log` has no other record of
            // that end (10 §2, "The later word wins").
            Event::AllocationChanged(changed)
                if changed.execution.is_none()
                    && matches!(changed.management, Management::UserManaged { .. }) =>
            {
                self.took_over(changed.allocation.trade_id);
            }
            Event::OrderCancelRequested(OrderCancelRequested {
                order_id,
                cause: CancelCause::OwnerTakesOver { .. },
                ..
            }) => {
                if let Some(order) = orders.get(*order_id) {
                    self.took_over(order.created().trade_id);
                }
            }
            Event::ProtectionChanged(said) => {
                let before = self.before.get(&said.allocation.trade_id);
                // An order from before the last flatten or stop is not the one that is named.
                let own = before.and_then(|it| it.own);
                let ends_it = |it: &Before| it.own.is_some() || it.is_after_the_owners;
                let is_over = said.exits == StandingExits::default();
                let now = Before {
                    exits: said.exits,
                    at: record.ts_ns,
                    own: own.filter(|_| said.exits.limit_exit.is_some()),
                    is_after_the_owners: is_over && before.is_some_and(ends_it),
                };
                self.before.insert(said.allocation.trade_id, now);
            }
            // The owner's buy of a short is no step of it (13 §5c).
            Event::OrderCreated(created)
                if is_the_owners(created.purpose) && created.terms.side == Side::Sell =>
            {
                let before = self.before.entry(created.trade_id).or_insert(Before {
                    exits: StandingExits::default(),
                    at: record.ts_ns,
                    own: None,
                    is_after_the_owners: false,
                });
                before.own = Some(created.order_id);
            }
            _ => {}
        }
    }

    fn took_over(&mut self, trade_id: TradeId) {
        if let Some(before) = self.before.get_mut(&trade_id) {
            before.exits.flatten = false;
        }
    }

    /// Takes up what the owner had ordered, before any rule is judged.
    pub(super) fn takes_up(&mut self, orders: &Orders, trades: &mut Trades, turn: &Turn) {
        for (trade_id, before) in mem::take(&mut self.before) {
            let new = Exit::new(trade_id, orders, trades, turn);
            let share = trades.ledger.get(trade_id);
            let Some((mut exit, share)) = new.zip(share).filter(|(_, it)| !it.is_over()) else {
                continue;
            };
            let sells = Bound { orders, trades }.sells_of(share);
            let own = sells.filter(|it| is_the_owners(it.created().purpose));
            let own = own.last().and_then(|it| Some((id_of(it), limit_of(it)?)));
            let is_named = own.is_some_and(|(order_id, _)| before.own == Some(order_id));
            let StandingExits {
                stop,
                flatten,
                limit_exit,
            } = before.exits;
            let has_its_price = |price| is_named && own.is_some_and(|(_, own)| own == price);
            let is_dropped = limit_exit.is_some_and(|price| !has_its_price(price));
            exit.note = is_dropped.then_some(NotClosed::LimitExitDropped);
            exit.flatten = flatten && is_of_this_session(before.at, share, turn);
            exit.mark = OrderMark::OwnerFlatten;
            match own {
                Some((order_id, price)) if is_named || !exit.flatten => {
                    let note = exit.note.take();
                    exit.waits_with(price);
                    exit.stage = Stage::At;
                    exit.order = Some(order_id);
                    exit.note = note;
                    if let Some(stop) = stop.filter(|_| is_named) {
                        exit.stop = Some(stop);
                        exit.known.push(stop);
                        exit.is_unconfirmed = true;
                    }
                }
                _ if exit.flatten => {}
                _ if flatten => exit.stage = Stage::Done(Some(NotClosed::FlattenDropped)),
                _ if is_dropped => exit.stage = Stage::Done(exit.note.take()),
                _ if before.is_after_the_owners => exit.stage = Stage::SoldOut,
                _ => continue,
            }
            exit.tells(trade_id, trades);
            self.exits.insert(trade_id, exit);
        }
    }

    /// Keeps the bid of a contract that a trade is in or was in. One for no contracts is none (11
    /// §3a). Gives whether anything of it is held: otherwise nothing follows from the quote.
    pub(super) fn hears(&mut self, contract: ContractId, quote: &Quote, trades: &Trades) -> bool {
        let is_in = |share: &&Allocation| match &share.id.exposure.holding {
            Holding::Contract(own) => *own == contract,
            Holding::DeliveredStock(_) => false,
        };
        let mut shares = trades.ledger.all().filter(is_in).peekable();
        let is_bid = |bid: &Timed<QuoteSide>| bid.value.size.is_none_or(|size| size.get() > 0);
        let bid = quote.bid.filter(is_bid).filter(|_| shares.peek().is_some());
        let is_held = shares.any(|share| share.held() > 0);
        match bid {
            Some(bid) => self.bids.insert(contract, bid),
            None => self.bids.remove(&contract),
        };
        is_held
    }

    /// The last bid of a contract that a trade is in, however old it is.
    pub(super) fn bid(&self, contract: &ContractId) -> Option<&Timed<QuoteSide>> {
        self.bids.get(contract)
    }

    /// Lets every exit go as far as it can now. One that is done and has been told is forgotten
    /// when nothing is held any more, and one that has sold out when its trade has ended.
    pub(super) fn follow(
        &mut self,
        orders: &mut Orders,
        trades: &mut Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let Self { exits, bids, .. } = self;
        exits.retain(|trade_id, exit| {
            let share = trades.ledger.get(*trade_id);
            match exit.stage {
                Stage::SoldOut => share.is_some_and(|share| !share.is_over()),
                Stage::Done(_) => share.is_some_and(|share| share.held() > 0),
                _ => true,
            }
        });
        exits.iter_mut().try_for_each(|(trade_id, exit)| {
            let bid = bids.get(&exit.contract.contract_id);
            exit.follow(*trade_id, bid, orders, trades, turn)?;
            exit.tells(*trade_id, trades);
            Ok(())
        })
    }
}

/// What decides an exit, and what takes its place.
impl Exit {
    /// One that nobody has decided yet. `None` when there is no such trade, or none that an order
    /// of the engine has entered.
    pub(super) fn new(
        trade_id: TradeId,
        orders: &Orders,
        trades: &Trades,
        turn: &Turn,
    ) -> Option<Self> {
        let entry = orders.entry_of(trades.chain(trade_id))?;
        Some(Self {
            stop: None,
            decided_by: None,
            known: Vec::new(),
            is_unconfirmed: false,
            flatten: false,
            is_confirmed: false,
            mark: OrderMark::OwnerFlatten,
            own: None,
            note: None,
            has_held: false,
            contract: entry.contract.clone(),
            wealth_plan: entry.wealth_plan,
            settings: trades.ladder(trade_id, turn)?,
            stage: Stage::Clearing(None),
            step: Step::Rung(0),
            due: turn.mono_ns,
            round: NonZeroU32::MIN,
            was_a_round: false,
            order: None,
            lowest: None,
            is_last_round: false,
            was_too_much: false,
            skipped: None,
        })
    }

    /// An order that has left gives the exit a new try.
    fn sees_what_has_left(&mut self, orders: &Orders) {
        let order = self.order.and_then(|order_id| orders.get(order_id));
        let has_left =
            |it: &Order| !matches!(it.state(), OrderState::Created | OrderState::NotSent);
        self.was_too_much &= !order.is_some_and(has_left);
    }

    /// A stop is decided, or judged again.
    fn takes(&mut self, stop: StopExit, decided_by: Option<EventId>) {
        if self.known.contains(&stop) {
            self.stands_on(stop, true, decided_by);
            return;
        }
        self.known.push(stop);
        let is_the_owners = self.is_the_owners();
        let was_over = matches!(self.stage, Stage::Ended) && stop == StopExit::LiquidationWindow;
        if is_the_owners || was_over {
            self.begins(Step::Rung(0));
            self.note = is_the_owners.then_some(NotClosed::ReplacedTheOwners(stop));
        } else if self.stop.is_some() {
            return;
        }
        self.stop = Some(stop);
        self.decided_by = decided_by;
        self.is_unconfirmed = false;
        if is_the_owners || !self.flatten {
            self.mark = mark_of(stop);
        }
    }

    /// Whether a stop that was decided before is still breached. One that is not can be breached
    /// anew. It stands all the same until the exit ends, but for one from before a restart, which
    /// nobody but this judgement has confirmed (T-FSM-298).
    pub(super) fn stands_on(
        &mut self,
        stop: StopExit,
        is_breached: bool,
        decided_by: Option<EventId>,
    ) {
        let is_in_doubt = self.is_unconfirmed && self.stop == Some(stop);
        if is_breached {
            if is_in_doubt {
                self.is_unconfirmed = false;
                self.decided_by = decided_by;
            }
            return;
        }
        self.known.retain(|known| *known != stop);
        if is_in_doubt {
            self.is_unconfirmed = false;
            self.stop = None;
        }
    }

    /// The owner's own order comes next, at this price.
    pub(super) fn waits_with(&mut self, price: Px) {
        self.begins(Step::Owner);
        self.note = None;
        self.own = Some(Own {
            price,
            is_accepted: false,
            is_lost: false,
            uncovered: 0,
        });
    }

    /// The owner's own order is this one, and none waits for its end.
    fn stands_at_the_owners(&mut self, order_id: OrderId, price: Px) {
        self.waits_with(price);
        self.stage = Stage::At;
        self.order = Some(order_id);
    }

    /// The owner's own order is over, and a stop or a flatten stands.
    fn goes_back_to_the_rounds(&mut self) {
        self.begins(Step::Rung(0));
        self.note = None;
        if let Some(stop) = self.stop.filter(|_| !self.flatten) {
            self.mark = mark_of(stop);
        }
    }

    /// Clears for this step, with nothing left of the round before it.
    fn begins(&mut self, step: Step) {
        self.was_a_round |= self.order.is_some() && self.step != Step::Owner;
        if step != Step::Owner && mem::take(&mut self.was_a_round) {
            self.round = self.round.saturating_add(1);
        }
        self.stage = Stage::Clearing(None);
        self.step = step;
        self.own = None;
        self.order = None;
        self.lowest = None;
        self.is_last_round = false;
        self.skipped = None;
    }

    /// Whether the owner's own order is the present step or the next one.
    pub(super) fn is_the_owners(&self) -> bool {
        self.step == Step::Owner && !self.is_done()
    }

    /// The same, and that order does not exist yet.
    pub(super) fn waits_for_the_owners(&self) -> bool {
        self.is_the_owners() && !matches!(self.stage, Stage::At)
    }

    /// The price of the owner's own order.
    pub(super) fn own_price(&self) -> Option<Px> {
        self.own.map(|own| own.price)
    }

    /// The stops that are no news.
    pub(super) fn known(&self) -> &[StopExit] {
        &self.known
    }

    /// The owner's own order has ended, and nothing follows it. When something is held, at that end
    /// or after a further fill of the entry, the owner hears that nothing protects it.
    fn hears_of_more(&mut self, share: &Allocation) {
        if matches!(self.stage, Stage::SoldOut) && share.held() > 0 {
            let is_bare = !protection::is_protected(&share.management);
            self.stage = Stage::Done(is_bare.then_some(NotClosed::OwnersEnded));
        }
    }

    /// Goes on from the owner's own order, which is created. Gives whether something follows.
    fn follows_the_owners(&mut self, order: &Order, view: &View) -> bool {
        let is_accepted = matches!(
            order.state(),
            OrderState::Acked
                | OrderState::Partial
                | OrderState::CancelPending
                | OrderState::ReplacePending
                | OrderState::Filled
                | OrderState::Cancelled
                | OrderState::Expired
        );
        if is_accepted {
            // It was ordered after the flatten, so it has replaced it (T-FSM-291).
            self.flatten = false;
        }
        let can_fill = order.can_fill();
        let above = view.share.held() - i64::from(order.open_qty());
        let uncovered = u32::try_from(above).unwrap_or(0);
        if let Some(own) = self.own.as_mut() {
            own.is_accepted |= is_accepted;
            own.is_lost = can_fill && view.lost(order).is_some();
            own.uncovered = if view.keeps_stops() { 0 } else { uncovered };
        }
        if can_fill {
            return false;
        }
        if self.stop.is_none() && !self.flatten {
            self.stage = Stage::SoldOut;
            self.hears_of_more(view.share);
            return false;
        }
        self.goes_back_to_the_rounds();
        true
    }
}

impl Exit {
    pub fn state(&self) -> LadderState {
        let step = self.step.name();
        match &self.stage {
            Stage::Clearing(_) => LadderState::Clearing { next: step },
            Stage::At => LadderState::At(step),
            Stage::Held(cause) | Stage::Refused(cause) => LadderState::Held {
                next: step,
                cause: cause.clone(),
            },
            Stage::Ended => LadderState::Ended,
            Stage::SoldOut | Stage::Done(_) => LadderState::Done,
        }
    }

    /// The newest rule that has decided it. `None` when only the owner has.
    pub const fn stop(&self) -> Option<StopExit> {
        self.stop
    }

    /// The record of that decision, whose place in the journal says what is newer (13 §5c). An exit
    /// without one counts as newer than every order of the owner.
    pub const fn decided_by(&self) -> Option<EventId> {
        self.decided_by
    }

    /// Why the step that stands was decided.
    pub const fn mark(&self) -> OrderMark {
        match self.step {
            Step::Owner => OrderMark::OwnerLimitExit,
            _ => self.mark,
        }
    }

    /// Counts from 1. The owner's own order is of no round.
    pub const fn round(&self) -> NonZeroU32 {
        self.round
    }

    /// Why it went to the market order without a limit (13 §5).
    pub const fn skipped(&self) -> Option<&Reason> {
        self.skipped.as_ref()
    }

    /// `None` while the exit runs as it should, and when it has closed the position.
    pub fn not_closed(&self) -> Option<NotClosed> {
        let own = self.own.filter(|_| matches!(self.stage, Stage::At));
        let of_now = match &self.stage {
            Stage::Held(cause) | Stage::Refused(cause) => Some(NotClosed::Held(cause.clone())),
            Stage::Clearing(refused) => refused.map(NotClosed::NotCancelled),
            Stage::At if self.step == Step::Pause => Some(NotClosed::RoundEnded),
            Stage::Ended => Some(NotClosed::Rejected),
            Stage::Done(left) => return left.clone(),
            Stage::SoldOut => return None,
            Stage::At => None,
        };
        let of_the_owners = own.and_then(|own| match self.stop {
            _ if own.is_lost => self.order.map(NotClosed::OwnersUnknown),
            Some(stop) => own.is_accepted.then_some(NotClosed::OverAStop(stop)),
            None => (own.uncovered > 0).then_some(NotClosed::Uncovered(own.uncovered)),
        });
        of_now.or(of_the_owners).or_else(|| self.note.clone())
    }

    const fn is_done(&self) -> bool {
        matches!(self.stage, Stage::SoldOut | Stage::Done(_))
    }

    /// Lets the others know whether it stands.
    fn tells(&self, trade_id: TradeId, trades: &mut Trades) {
        if self.is_done() {
            trades.exits.remove(&trade_id);
            return;
        }
        let exits = StandingExits {
            stop: self.stop,
            flatten: self.flatten,
            limit_exit: self.own_price(),
        };
        let sells_on = !matches!(self.stage, Stage::Ended);
        let standing = StandingExit {
            exits,
            sells_on,
            is_confirmed: self.flatten && self.is_confirmed,
        };
        trades.exits.insert(trade_id, standing);
    }

    fn follow(
        &mut self,
        trade_id: TradeId,
        bid: Option<&Timed<QuoteSide>>,
        orders: &mut Orders,
        trades: &Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let Some(share) = trades.ledger.get(trade_id) else {
            return Ok(());
        };
        if self.is_done() {
            self.hears_of_more(share);
            return Ok(());
        }
        if is_closed(share, turn) {
            return self.closes(share, orders, trades, turn);
        }
        let view = View {
            share,
            orders,
            trades,
            turn,
            bid,
        };
        self.has_held |= share.held() > 0;
        self.sees_what_has_left(orders);
        let order = self.order.and_then(|order_id| orders.get(order_id));
        let was_rejected = |it: &Order| it.state() == OrderState::Rejected(RejectClass::Permanent);
        self.is_last_round |= !self.is_the_owners() && order.is_some_and(was_rejected);
        let goes_on = match self.stage {
            Stage::Clearing(_) | Stage::Held(_) => true,
            Stage::At if self.step == Step::Owner => {
                order.is_some_and(|order| self.follows_the_owners(order, &view))
            }
            Stage::At if self.step != Step::Pause => {
                let way = order.and_then(|order| self.way(order, &view));
                match way {
                    Some(way) => self.goes(way, orders, turn)?,
                    None => false,
                }
            }
            // Only the end of the position leads on from here.
            _ => share.held() <= 0 && view.sells().next().is_none(),
        };
        if !goes_on {
            return Ok(());
        }
        if matches!(self.stage, Stage::Held(_)) && self.step == Step::Rung(0) {
            // A hold can last for hours, and no rung comes before the first one (T-FSM-281).
            self.lowest = None;
        }
        end_what_has_not_left(share, orders, trades, turn)?;
        let view = View {
            share,
            orders,
            trades,
            turn,
            bid,
        };
        match self.next(&view) {
            Next::Stands(stage) => {
                self.stage = stage;
                take_cancels_back(share, orders, trades, turn);
            }
            Next::Ends(sells) => {
                for order_id in &sells {
                    orders.cancel(*order_id, CancelCause::StopLadder, turn)?;
                }
                self.stage = Stage::Clearing(self.not_cancelled(&sells, orders, turn));
            }
            Next::Sends { step, new, skipped } => {
                self.sends(trade_id, step, new, orders, turn)?;
                self.skipped = skipped.or(self.skipped.take());
            }
        }
        Ok(())
    }

    /// Nothing more is sent after the close (T-FSM-297). A day order ends with its session, so no
    /// cancel is needed either.
    fn closes(
        &mut self,
        share: &Allocation,
        orders: &mut Orders,
        trades: &Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        end_what_has_not_left(share, orders, trades, turn)?;
        take_cancels_back(share, orders, trades, turn);
        let is_left = share.held() > 0;
        self.stage = Stage::Done(is_left.then_some(NotClosed::SessionClosed));
        Ok(())
    }

    /// The first of these sells that works on although its cancel had left. It stays named until it
    /// can fill no more.
    fn not_cancelled(&self, sells: &[OrderId], orders: &Orders, turn: &Turn) -> Option<OrderId> {
        let was = match self.stage {
            Stage::Clearing(was) => was,
            _ => None,
        };
        let is_it = |order_id: &&OrderId| {
            let order = orders.get(**order_id);
            was == Some(**order_id) || order.is_some_and(|it| it.has_outlived_a_cancel(turn))
        };
        sells.iter().find(is_it).copied()
    }

    /// Whether the present step ends now, and how: the rows of 08 from RUNG0 to MKT. It reads and
    /// changes nothing.
    fn way(&self, order: &Order, view: &View) -> Option<Way> {
        let is_rung = matches!(self.step, Step::Rung(_));
        // What has left can lead to nothing but the market order now, and after that one the round
        // is over (T-FSM-280).
        let after = match self.step {
            step if order.state() == OrderState::Created => step,
            Step::Rung(_) => Step::Market,
            Step::Market | Step::Pause | Step::Owner => Step::Pause,
        };
        // The market order needs nothing more, so a lost connection takes nothing from it.
        if view.lost(order).is_some() || is_rung && view.trades.is_cut_off() {
            return Some(Way::Clears(after));
        }
        if order.wanted_dead_by().is_some() {
            let has_room = view.room(self.purpose()) > 0;
            return Some(Way::Clears(if has_room { self.step } else { after }));
        }
        if order.has_ended() {
            return Some(self.after_the_end(order, view));
        }
        if !is_rung {
            return None;
        }
        if was_refused_a_change(order, view.turn) {
            return Some(Way::Clears(Step::Market));
        }
        let is_due = self.due.0 <= view.turn.mono_ns.0;
        is_due.then(|| self.lower(order, view))
    }

    /// The same when the order of the step has ended with quantity left.
    fn after_the_end(&self, order: &Order, view: &View) -> Way {
        if let Some(reason) = order.why_not_sent() {
            if let Some(reason) = view.too_much(reason) {
                // Without room it is held like any other order, and that is still the one try.
                return if self.was_too_much {
                    Way::Stops(Stage::Refused(reason))
                } else {
                    Way::TriesOnce
                };
            }
            return match reason.code {
                ReasonCode::NoDurableRecord if view.turn.wiring.can_record => {
                    Way::ClearsLater(self.step)
                }
                ReasonCode::NoDurableRecord | ReasonCode::CancelledBeforeSend => {
                    Way::Clears(self.step)
                }
                ReasonCode::VenueNotReady | ReasonCode::AccountSubmitHold => {
                    Way::Stops(Stage::Held(reason.clone()))
                }
                _ => Way::Stops(Stage::Refused(reason.clone())),
            };
        }
        Way::Clears(match self.step {
            step if order.state() == OrderState::Filled => step,
            Step::Rung(_) => Step::Market,
            Step::Market | Step::Pause | Step::Owner => Step::Pause,
        })
    }

    /// The same when the time of a rung is over.
    fn lower(&self, order: &Order, view: &View) -> Way {
        let next = match self.step {
            Step::Rung(number) if number < self.settings.reprices => Step::Rung(number + 1),
            _ => return Way::Clears(Step::Market),
        };
        // One that has come back after its end is cleared by the next step (T-FSM-312).
        if view.sells().any(|it| id_of(it) != id_of(order)) {
            return Way::Clears(next);
        }
        let Ok(price) = self.limit(view) else {
            return Way::Clears(next);
        };
        if limit_of(order).is_some_and(|before| price >= before) {
            return Way::Keeps(next);
        }
        let left = view.quantity(self.purpose());
        let qty = left.and_then(|left| left.checked_add(order.filled_qty()));
        match qty.filter(|_| view.cannot_send().is_none()) {
            Some(qty) => Way::Lowers { next, qty, price },
            None => Way::Clears(next),
        }
    }

    /// The limit of the next rung by the bid of now, and never above one of the round before it.
    fn limit(&self, view: &View) -> Result<Px, Reason> {
        let price = view.price(&self.settings)?;
        Ok(self.lowest.map_or(price, |lowest| price.min(lowest)))
    }

    /// Goes that way. Gives whether something follows it in this turn.
    fn goes(&mut self, way: Way, orders: &mut Orders, turn: &mut Turn) -> Result<bool, IdError> {
        let (next, goes_on) = match way {
            Way::Keeps(next) => {
                self.stands_at(next, turn);
                return Ok(false);
            }
            Way::Lowers { next, qty, price } => {
                if self.is_lowered(qty, price, orders, turn)? {
                    self.lowest = Some(price);
                    self.stands_at(next, turn);
                    return Ok(false);
                }
                (next, true)
            }
            Way::Stops(stage) => {
                self.stage = stage;
                return Ok(false);
            }
            Way::TriesOnce => {
                self.was_too_much = true;
                (self.step, true)
            }
            Way::Clears(next) => (next, true),
            Way::ClearsLater(next) => (next, false),
        };
        self.stage = Stage::Clearing(None);
        self.step = next;
        Ok(goes_on)
    }

    fn stands_at(&mut self, step: Step, turn: &Turn) {
        self.stage = Stage::At;
        self.step = step;
        self.due = turn.after(self.settings.rung_interval);
    }

    fn is_lowered(
        &self,
        qty: NonZeroU32,
        price: Px,
        orders: &mut Orders,
        turn: &mut Turn,
    ) -> Result<bool, IdError> {
        let Some(order_id) = self.order else {
            return Ok(false);
        };
        let price = OrderPrice::Limit(price);
        // It only takes exposure away, so it needs no approval.
        let refused = ask(turn, |turn| {
            orders.change(order_id, (qty, price), None, turn)
        })?;
        Ok(refused.is_none())
    }

    /// What comes next: the one place that decides about an order of the exit. It reads and changes
    /// nothing. What holds the ladder is asked first, so nothing is ended for an order that cannot
    /// go.
    fn next(&self, view: &View) -> Next {
        let sells: Vec<_> = view.sells().collect();
        let is_flat = view.share.held() <= 0;
        let is_over = self.step == Step::Pause;
        if is_flat && sells.is_empty() {
            let waits = !self.has_held && view.entries().next().is_some();
            return Next::Stands(if waits {
                Stage::Clearing(None)
            } else {
                Stage::Done(None)
            });
        }
        if let Some(lost) = sells.iter().find_map(|order| view.lost(order)) {
            return Next::Stands(Stage::Held(lost));
        }
        if is_over && sells.is_empty() {
            let is_last = self.is_last_round;
            return Next::Stands(if is_last { Stage::Ended } else { Stage::At });
        }
        if let Some(reason) = view.cannot_send() {
            return Next::Stands(Stage::Held(reason));
        }
        let ends = Next::Ends(sells.iter().map(|order| id_of(order)).collect());
        if is_flat || is_over {
            return ends;
        }
        let exposure = &view.share.id.exposure;
        let overlap = match self.next_order(view) {
            Err(reason) => return Next::Stands(Stage::Held(reason)),
            // What sets the contract apart because of too many sells ends with them. An order
            // without a record does not.
            Ok(_) if !sells.is_empty() => view.bound().without_a_record(exposure),
            Ok(next) => match view.bound().overlap(exposure) {
                None => return next,
                overlap => overlap,
            },
        };
        overlap.map_or(ends, |reason| Next::Stands(Stage::Held(reason)))
    }

    /// The order of the next step as it would go out now, or what holds it.
    fn next_order(&self, view: &View) -> Result<Next, Reason> {
        let purpose = self.purpose();
        let qty = view.quantity(purpose);
        let qty = qty.ok_or_else(|| view.no_room(purpose))?;
        let limit = match self.step {
            Step::Rung(_) => Some(self.limit(view)),
            Step::Owner => self.own_price().map(Ok),
            Step::Market | Step::Pause => None,
        };
        let (step, price, skipped) = match limit {
            None => (self.step, OrderPrice::Market, None),
            Some(Err(reason)) => (Step::Market, OrderPrice::Market, Some(reason)),
            Some(Ok(price)) => (self.step, OrderPrice::Limit(price), None),
        };
        let new = NewOrder {
            contract: self.contract.clone(),
            purpose,
            terms: OrderTerms {
                side: Side::Sell,
                qty,
                price,
                time_in_force: TimeInForce::Day,
            },
            wealth_plan: self.wealth_plan,
            reservation: Money::from_micros(0, view.share.series.currency),
            without_list: view.trades.lacks_the_list(),
            expires_at: None,
        };
        match view.orders.would_refuse(&new, view.turn) {
            Some(reason) => Err(reason),
            None => Ok(Next::Sends { step, new, skipped }),
        }
    }

    fn sends(
        &mut self,
        trade_id: TradeId,
        step: Step,
        new: NewOrder,
        orders: &mut Orders,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let mut created = None;
        let price = new.terms.price;
        let refused = ask(turn, |turn| {
            created = orders.create(trade_id, None, new, turn)?;
            Ok(())
        })?;
        if let Some(Refusal::Because(reason)) = refused {
            self.stage = Stage::Held(reason);
        } else {
            self.order = created;
            if let OrderPrice::Limit(limit) = price {
                self.lowest = Some(limit);
            }
            self.stands_at(step, turn);
        }
        Ok(())
    }

    const fn purpose(&self) -> OrderPurpose {
        OrderPurpose::Exit(match self.step {
            Step::Owner => OrderMark::OwnerLimitExit,
            _ => self.mark,
        })
    }
}

pub(super) const fn mark_of(stop: StopExit) -> OrderMark {
    match stop {
        StopExit::HardStop => OrderMark::HardStop,
        StopExit::MaxHold => OrderMark::MaxHold,
        StopExit::StaleSellRescue => OrderMark::StaleSellRescue,
        StopExit::LiquidationWindow => OrderMark::LiquidationWindow,
    }
}

pub(super) fn is_the_owners(purpose: OrderPurpose) -> bool {
    purpose == OrderPurpose::Exit(OrderMark::OwnerLimitExit)
}

/// Ends each sell of the trade that has not left. Its command never leaves then, and there is
/// nothing to confirm.
fn end_what_has_not_left(
    share: &Allocation,
    orders: &mut Orders,
    trades: &Trades,
    turn: &mut Turn,
) -> Result<(), IdError> {
    let sells = Bound { orders, trades }.sells_of(share);
    let waiting = sells.filter(|order| order.state() == OrderState::Created);
    let waiting: Vec<_> = waiting.map(id_of).collect();
    let mut waiting = waiting.into_iter();
    waiting.try_for_each(|order_id| orders.cancel(order_id, CancelCause::StopLadder, turn))
}

/// An exit that waits sends nothing, so its cancels do not leave either, nor does the one that the
/// protection had asked for before it. It asks for them again when it goes on. A sell with nothing
/// left to fill counts too: an old message can show it working once more (T-FSM-255).
fn take_cancels_back(share: &Allocation, orders: &mut Orders, trades: &Trades, turn: &mut Turn) {
    let sells: Vec<_> = Bound { orders, trades }
        .every_sell_of(share)
        .map(id_of)
        .collect();
    for order_id in sells {
        for cause in [CancelCause::StopLadder, CancelCause::Replacement] {
            orders.no_longer_wanted(order_id, cause, turn);
        }
    }
}

/// What the judgement of one exit reads.
struct View<'a, 'b, 'w> {
    share: &'a Allocation,
    orders: &'a Orders,
    trades: &'a Trades,
    turn: &'a Turn<'b, 'w>,
    bid: Option<&'a Timed<QuoteSide>>,
}

impl<'a> View<'a, '_, '_> {
    const fn bound(&self) -> Bound<'a> {
        Bound {
            orders: self.orders,
            trades: self.trades,
        }
    }

    /// Every sell of the trade that can still fill.
    fn sells(&self) -> impl Iterator<Item = &'a Order> + use<'a> {
        self.bound().sells_of(self.share)
    }

    /// Every entry of the trade that can still fill.
    fn entries(&self) -> impl Iterator<Item = &'a Order> + use<'a> {
        self.bound().entries_of(self.share)
    }

    /// Whether a stop of the policy covers what an order of the owner's does not (13 §6).
    const fn keeps_stops(&self) -> bool {
        closes_by_itself(&self.share.management)
    }

    /// The room for an order that comes when all of these have ended.
    fn room(&self, purpose: OrderPurpose) -> i64 {
        self.bound().room(self.share, purpose, None) + executable_sell_qty(self.sells())
    }

    /// What such an order is for: all that is held, or the room when that is smaller. The room is
    /// never more than what is held. While new sells wait, it is no more than what it takes the
    /// place of.
    fn quantity(&self, purpose: OrderPurpose) -> Option<NonZeroU32> {
        let mut room = self.room(purpose);
        if self.waits() {
            room = room.min(self.freed() + executable_sell_qty(self.sells()));
        }
        NonZeroU32::new(u32::try_from(room).ok()?)
    }

    /// Whether a new sell has to wait for what the venue says after a start or a return.
    fn waits(&self) -> bool {
        self.trades.exit_waits(&self.share.id, self.turn).is_some()
    }

    fn freed(&self) -> i64 {
        self.trades.freed(self.share.id.trade_id).into()
    }

    fn no_room(&self, purpose: OrderPurpose) -> Reason {
        let asked = u32::try_from(self.share.held()).unwrap_or(u32::MAX);
        self.bound().no_room(self.share, purpose, asked, None)
    }

    /// The reason of an order that did not leave because it was too much for a sell bound. The
    /// excess rule withdraws one for a contract that is set apart.
    fn too_much(&self, reason: &Reason) -> Option<Reason> {
        let excess = text(&CancelCause::ExcessRule.to_string());
        match reason.code {
            ReasonCode::SellWouldExceedLong | ReasonCode::SellOverlap => Some(reason.clone()),
            ReasonCode::CancelledBeforeSend if reason.evidence.get("cause") == Some(&excess) => {
                Some(self.bound().sell_overlap(&self.share.id.exposure))
            }
            _ => None,
        }
    }

    /// The reason when nobody knows what became of this sell, or when it can still bring a late
    /// fill. One that is shown working is ended like any other, also while its watch stands
    /// (T-FSM-255).
    fn lost(&self, order: &Order) -> Option<Reason> {
        let works = matches!(stage_of(&order.state()), protection::Stage::Works);
        let state = match order.keeps_open()? {
            Why::Unknown(_) => "UNKNOWN",
            Why::LateFill(_) if !works => "LATE_FILL_WATCH",
            _ => return None,
        };
        let evidence = [
            ("contract", self.contract()),
            ("order_id", EvidenceValue::Text(in_full(id_of(order)))),
            ("state", text(state)),
        ];
        Some(Reason::new(ReasonCode::MarketSellRefusedLiveSell, evidence))
    }

    /// Why no command at all can go now.
    fn cannot_send(&self) -> Option<Reason> {
        if self.trades.is_cut_off() {
            return Some(self.turn.not_ready("not connected"));
        }
        let waits = self.trades.exit_waits(&self.share.id, self.turn);
        if let Some(waits) = waits.filter(|_| self.freed() == 0) {
            return Some(self.turn.not_ready(waits));
        }
        let reason = || Reason::new(ReasonCode::NoDurableRecord, [("contract", self.contract())]);
        (!self.turn.wiring.can_record).then(reason)
    }

    /// The limit of a rung by the bid of now, or why there is none (13 §5).
    fn price(&self, settings: &LadderSettings) -> Result<Px, Reason> {
        let now = self.turn.ts_ns;
        let fresh = self
            .bid
            .filter(|bid| age(bid, now) <= settings.fresh_bid_max_age);
        let Some(bid) = fresh else {
            return Err(self.skips("NO_FRESH_BID", "it has no bid that is new enough"));
        };
        let grid = &self.share.series.tick_grid;
        let price = below(grid, bid.value.price, settings.ticks_below_bid);
        price.ok_or_else(|| {
            let cause = "a limit below its bid would not be above zero";
            self.skips("NO_VALID_RUNG_PRICE", cause)
        })
    }

    fn skips(&self, missing: &str, cause: &str) -> Reason {
        let evidence = [
            ("contract", self.contract()),
            ("missing", text(missing)),
            ("cause", text(cause)),
        ];
        Reason::new(ReasonCode::LadderSkipped, evidence)
    }

    fn contract(&self) -> EvidenceValue {
        EvidenceValue::Text(self.share.id.exposure.holding.to_string())
    }
}

fn text(text: &str) -> EvidenceValue {
    EvidenceValue::Text(text.to_owned())
}

fn id_of(order: &Order) -> OrderId {
    order.created().order_id
}

/// The limit of an order. A change that the venue has not settled can hold, so its limit counts.
fn limit_of(order: &Order) -> Option<Px> {
    match order.asked_terms().price {
        OrderPrice::Limit(limit) => Some(limit),
        OrderPrice::Market => None,
    }
}

/// Whether the session of the contract is over, on its last day by its own close (11 §1).
pub(super) fn is_closed(share: &Allocation, turn: &Turn) -> bool {
    let now = turn.ts_ns;
    now.0 >= share.series.times.last_trade().0
        || (turn.wiring.session)(share.series.underlying, now).is_err()
}

/// Whether a position under this policy has stops, and is sold before its contract expires (13 §6).
pub(super) const fn closes_by_itself(management: &Management) -> bool {
    matches!(
        management,
        Management::SystemManaged { .. } | Management::ProtectionOnly { .. }
    )
}

fn was_refused_a_change(order: &Order, turn: &Turn) -> bool {
    turn.step.records.iter().any(|record| match &record.event {
        Event::OrderAcked(it) => {
            let is_refused = matches!(it.outcome, AckOutcome::ChangeRefused { .. });
            is_refused && it.order_id == id_of(order)
        }
        _ => false,
    })
}

/// How old a bid is, by the time of the provider or by its receipt when that was earlier or there
/// is no other (11 §3a).
pub(super) fn age(bid: &Timed<QuoteSide>, now: TsNs) -> Duration {
    let received = bid.recv_ts.0;
    let since = bid.source_ts.map_or(received, |it| it.0.min(received));
    Duration::from_nanos(now.0.abs_diff(since))
}

/// The price so many steps below another one, by the step that is in force there, and down to one
/// that the contract has. Nobody sells for nothing.
fn below(grid: &TickGrid, price: Px, ticks: u32) -> Option<Px> {
    let is_in = |tier: &&TickTier| tier.below.is_none_or(|end| price < end);
    let tick = grid.tiers().iter().find(is_in)?.tick;
    let distance = tick.micros().checked_mul(ticks.into())?;
    let lower = price.micros().checked_sub(distance)?;
    let limit = grid.down(Px::from_micros(lower))?;
    (limit.micros() > 0).then_some(limit)
}

/// Asks `Orders` for something, and gives why it did not come. What the input itself asked for
/// keeps its own answer.
fn ask(
    turn: &mut Turn,
    what: impl FnOnce(&mut Turn) -> Result<(), IdError>,
) -> Result<Option<Refusal>, IdError> {
    let answer = turn.step.refused.take();
    what(turn)?;
    Ok(mem::replace(&mut turn.step.refused, answer))
}

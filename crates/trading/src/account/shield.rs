//! The two shields (08 §Shield, 13 §4): which rule ends a trade, and when its target moves.
//!
//! A shield decides and does nothing else. An exit goes to the stop ladder with the record that
//! says so, and a moved target to the protection. No order is made here (06 L11).

use super::Turn;
use super::ladder::{Exit, Ladder, age, is_closed, mark_of};
use super::ledger::Allocation;
use super::orders::{Order, Orders};
use super::protection::{own_target, target_at, target_in};
use super::sell_bound::Bound;
use super::trade::{MovedTarget, Trades};
use super::window::Window;
use intellect_core::config::SettingValue;
use intellect_core::contract::{ContractId, Holding};
use intellect_core::enums::Shield as Kind;
use intellect_core::event::{Event, Record, ShieldStateChanged};
use intellect_core::id::{EventId, IdError, TradeId};
use intellect_core::market_types::Timed;
use intellect_core::num::{Pct, Px};
use intellect_core::reason::ReasonCode;
use intellect_core::signal_types::{Adjustment, OrderPrice};
use intellect_core::time::TsNs;
use intellect_core::trading_types::{
    Excursion, Management, OrderMark, OrderPurpose, OrderState, ShieldState, StopExit, StopPrice,
    StopPriceSource,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Duration;

/// One whole, in the parts that a percentage counts.
const ONE: i128 = 1_000_000;

/// The target after the longest hold with `breakeven_plus`: 1 % above the entry (13 §4).
const BREAKEVEN_PLUS: Pct = Pct::from_micros(10_000);

/// How often the rules are asked at most when a position comes back. They need a few.
const HAND_BACK_ROUNDS: usize = 64;

/// The values of one shield in one version of the configuration (18 §Shields).
#[derive(Clone, Copy, Debug)]
pub struct ShieldSettings {
    /// `hard_stop_pct`, as it is stored.
    pub hard_stop: Pct,
    /// The last valid one of the versions before, for when the stored one is not valid.
    pub last_valid_hard_stop: Option<Pct>,
    /// `time_stop_minutes`.
    pub time_stop: Duration,
    /// `time_stop_trail_pct`.
    pub time_stop_trail: Pct,
    /// `time_stop_negative_trail_pct`.
    pub time_stop_negative_trail: Pct,
    /// `time_stop_extension_minutes`.
    pub extension: Duration,
    /// `extension_loss_pct`, when it is enabled.
    pub extension_loss: Option<Pct>,
    /// `None` when `soft_stop_enabled` is off.
    pub soft_stop: Option<SoftStop>,
    /// `max_hold_minutes`.
    pub max_hold: Duration,
    /// `max_hold_action`, with `max_hold_custom_pct`.
    pub max_hold_action: MaxHoldAction,
    /// `stale_sell_gap_pct`, when it is enabled.
    pub stale_sell_gap: Option<Pct>,
}

#[derive(Clone, Copy, Debug)]
pub struct SoftStop {
    /// `soft_stop_pct`.
    pub loss: Pct,
    /// `soft_stop_modify_pct`: how far below the entry the target goes.
    pub modify: Pct,
}

#[derive(Clone, Copy, Debug)]
pub enum MaxHoldAction {
    MarketSell,
    BreakevenPlus,
    CustomPct(Pct),
}

/// What the rules lacked when they were judged last. A rule that lacks something decides nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Missing {
    /// There is no bid and no mark, or no price of the entry.
    pub price: bool,
    /// Nobody knows how long the session was open since the entry.
    pub market_time: bool,
}

#[derive(Debug, Default)]
#[cfg_attr(test, derive(Clone))]
pub(super) struct Shields {
    shields: BTreeMap<TradeId, Shield>,
    /// The last mark of the broker for each contract that is held.
    marks: HashMap<ContractId, Timed<Px>>,
    /// Of the positions that the engine does not manage, as they were judged last.
    hand_backs: BTreeMap<TradeId, HandBack>,
}

/// What follows at once when the owner gives a position back to the engine (13 §5c, point 12).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandBack {
    /// The rule that would sell it, or the target when the price has reached that. `None`: nothing.
    pub due: Option<OrderMark>,
}

/// The shield of one trade.
#[derive(Clone, Debug)]
pub struct Shield {
    /// Where the rules stand. An exit does not change it, so a profit lock outlives an exit that is
    /// no longer breached after a restart.
    rules: ShieldState,
    /// The longest hold is over.
    has_timed_out: bool,
    /// The state in the last record.
    said: Option<ShieldState>,
    /// The exit of the last record before a restart, until the rules are judged at a price.
    stood: Option<Stood>,
    excursion: Option<Excursion>,
    said_excursion: Option<Excursion>,
    excursion_is_whole: bool,
    /// The adjustments that the records of the trade have.
    adjusted: Vec<Adjustment>,
    missing: Missing,
    /// The price at which the hard stop sells, and the rule that comes next, as they were judged
    /// last.
    stop_px: Option<Px>,
    next: Option<NextRule>,
}

/// The rule of a shield that comes next by the order of 13 §4. The hard stop comes at any time, so
/// it is never named here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NextRule {
    pub mark: OrderMark,
    /// `None` for one that waits for a price. The session is open until then.
    pub due: Option<TsNs>,
}

#[derive(Clone, Copy, Debug)]
struct Stood {
    record: EventId,
    at: TsNs,
    stop: Option<StopExit>,
}

/// What the rules of one trade read.
struct View<'a> {
    share: &'a Allocation,
    settings: ShieldSettings,
    kind: Kind,
    entry: Option<Px>,
    price: Option<StopPrice>,
    /// In market time, from the first fill of the entry.
    age: Option<Duration>,
    /// The lowest limit of a protective sell that the venue has. An old one that came back does not
    /// put the target out of reach.
    resting: Option<Px>,
    /// No rule is judged while the rounds of an exit run, and none while the contract does not
    /// trade. Under an order of the owner's own the rules go on.
    is_judged: bool,
    /// The stops that were decided before the owner gave that order. They decide nothing again.
    known: Vec<StopExit>,
    /// One of them stands.
    stands: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Stands,
    Goes(ShieldState),
    /// The longest hold is over, and its action moves the target.
    TimesOut,
    Exits(StopExit),
}

impl Shields {
    /// Takes over a record of the journal, in the order of the journal (T-FSM-067). Gives the trade
    /// whose target it says to be moved.
    pub(super) fn replay(&mut self, record: &Record) -> Option<TradeId> {
        match &record.event {
            Event::ShieldStateChanged(said) => {
                let shield = self.shields.entry(said.trade_id);
                let shield = shield.or_insert_with(Shield::new);
                let before = shield.moves();
                shield.replay(said, record);
                return (shield.moves() != before).then_some(said.trade_id);
            }
            Event::ProtectionChanged(said) => {
                let shield = self.shields.get_mut(&said.allocation.trade_id);
                if let Some(stood) = shield.and_then(|it| it.stood.as_mut()) {
                    // After a restart no exit stands until it is judged, so one that is not named
                    // is not over.
                    stood.stop = said.exits.stop.or(stood.stop);
                }
            }
            _ => {}
        }
        None
    }

    pub(super) fn shield(&self, trade_id: TradeId) -> Option<&Shield> {
        self.shields.get(&trade_id)
    }

    pub(super) fn hand_back(&self, trade_id: TradeId) -> Option<HandBack> {
        self.hand_backs.get(&trade_id).copied()
    }

    /// Works out what the owner reads before a hand-back. It judges as `follow` would after it, and
    /// decides nothing.
    pub(super) fn foresees(
        &mut self,
        window: &Window,
        ladder: &Ladder,
        orders: &Orders,
        trades: &Trades,
        turn: &Turn,
    ) {
        let held = trades.ledger.all().filter(|share| share.held() > 0);
        let of_the_owner = held.filter(|share| kind_in(&share.management).is_none());
        let known = of_the_owner.filter_map(|share| {
            let trade_id = share.id.trade_id;
            let planned = &trades.first_plan(trade_id)?.management;
            let kind = kind_in(planned).unwrap_or(Kind::Day);
            let view = View::of(trade_id, kind, &self.marks, ladder, orders, trades, turn)?;
            let mut shield = self.shield(trade_id).cloned().unwrap_or_else(Shield::new);
            let due = shield.after_a_hand_back(view, target_in(planned));
            let by_the_window = || window.would_sell(share, &trades.held(trade_id)?, ladder, turn);
            Some((trade_id, due.or_else(by_the_window)?))
        });
        self.hand_backs = known.collect();
    }

    /// Keeps the mark of a contract that is held. Gives whether it is: otherwise nothing follows.
    pub(super) fn hears(
        &mut self,
        contract: ContractId,
        mark: Option<Timed<Px>>,
        trades: &Trades,
    ) -> bool {
        let is_in = |share: &Allocation| contract_of(share) == Some(&contract);
        let is_held = (trades.ledger.all()).any(|share| share.held() > 0 && is_in(share));
        match mark.filter(|_| is_held) {
            Some(mark) => self.marks.insert(contract, mark),
            None => self.marks.remove(&contract),
        };
        is_held
    }

    /// Judges every trade that a shield protects. Gives whether an exit was decided.
    pub(super) fn follow(
        &mut self,
        ladder: &mut Ladder,
        orders: &Orders,
        trades: &mut Trades,
        turn: &mut Turn,
    ) -> Result<bool, IdError> {
        let live = || trades.ledger.all().filter(|share| !share.is_over());
        let guarded =
            live().filter_map(|share| Some((share.id.trade_id, kind_in(&share.management)?)));
        let guarded: Vec<_> = guarded.collect();
        // Nobody knows yet which rules a trade without a policy has.
        let unresolved = live().filter(|share| share.management == Management::Unresolved);
        let mut unjudged: BTreeSet<_> = unresolved.map(|share| share.id.trade_id).collect();
        let mut decides = false;
        for (trade_id, kind) in guarded {
            let Some(view) = View::of(trade_id, kind, &self.marks, ladder, orders, trades, turn)
            else {
                unjudged.insert(trade_id);
                continue;
            };
            if !view.is_all_known() {
                unjudged.insert(trade_id);
            }
            let is_new = !self.shields.contains_key(&trade_id);
            if is_new && view.share.held() <= 0 {
                continue;
            }
            let shield = self.shields.entry(trade_id).or_insert_with(Shield::new);
            if let Some(stood) = shield.stood.as_mut()
                && !is_of_this_session(stood.at, view.share, turn)
            {
                // An exit ends with its session, also when nobody was there to see it (T-FSM-297).
                stood.stop = None;
            }
            let mut view = View {
                resting: view.resting.or_else(|| shield.rescued_from(&view)),
                ..view
            };
            if let Some(exit) = ladder.running(trade_id).filter(|_| view.is_judged) {
                shield.judges_again(&view, exit);
                view.known = exit.known().to_vec();
                view.stands = exit.stop().is_some();
            }
            let before = shield.moves();
            let exit = shield.follow(&view, turn)?;
            let is_timed_out = exit.is_some_and(|(stop, _)| stop == StopExit::MaxHold);
            let moved = shield.target(&view.settings);
            if shield.moves() != before || is_timed_out {
                // The newer decision wins (13 §5c).
                trades.owner_targets.ends(trade_id);
            }
            if let Some(moved) = moved {
                trades.moved.insert(trade_id, moved);
            }
            if let Some((stop, record)) = exit {
                ladder.starts(trade_id, stop, Some(record), orders, trades, turn);
                decides = true;
            }
        }
        trades.unjudged = unjudged;
        Ok(decides)
    }
}

#[cfg(test)]
impl Shields {
    /// Only what the records say: where the rules of each trade stand, and its last word.
    pub(super) fn by_the_records(&self) -> Vec<(TradeId, ShieldState, Option<ShieldState>)> {
        let shields = self.shields.iter();
        shields.map(|(id, it)| (*id, it.rules, it.said)).collect()
    }
}

impl Shield {
    const fn new() -> Self {
        Self {
            rules: ShieldState::Armed,
            has_timed_out: false,
            said: None,
            stood: None,
            excursion: None,
            said_excursion: None,
            excursion_is_whole: true,
            adjusted: Vec::new(),
            missing: Missing {
                price: false,
                market_time: false,
            },
            stop_px: None,
            next: None,
        }
    }

    /// What would sell the position at once under the policy of its trade. `None` while its contract
    /// does not trade, while an exit runs, and when nobody can rule a sale out.
    fn after_a_hand_back(&mut self, mut view: View, planned: Option<Pct>) -> Option<HandBack> {
        if !view.is_judged {
            return None;
        }
        let (level, _) = level(view.kind, &view.settings);
        let sells = |due| Some(HandBack { due: Some(due) });
        // A rule that only moves the target lets the next one be judged, and none comes twice. The
        // limit is far above what the rules can need: a round that never ended would hold the core.
        for _ in 0..HAND_BACK_ROUNDS {
            let of_the_trade = planned.map(|pct| MovedTarget {
                pct,
                mark: OrderMark::FillProtection,
            });
            let target = self.target(&view.settings).or(of_the_trade);
            let target =
                target.and_then(|it| Some((target_at(view.share, it.pct)?.price, it.mark)));
            let rests = target.map(|(price, _)| price);
            match view.judge(self.rules, self.has_moved(&view.settings), level) {
                Verdict::Exits(stop) => return sells(mark_of(stop)),
                Verdict::Goes(state) => self.rules = state,
                Verdict::TimesOut => self.has_timed_out = true,
                Verdict::Stands if view.resting == rests => {
                    return match target.zip(view.price) {
                        Some(((target, mark), now)) if target <= now.price => sells(mark),
                        _ => view.is_all_known().then_some(HandBack { due: None }),
                    };
                }
                // It rests as soon as the engine has the position, but only the one that no rule
                // moves any more. The rescue is judged by it then.
                Verdict::Stands => view.resting = rests,
            }
        }
        None
    }

    /// The state in its last record.
    pub fn state(&self) -> ShieldState {
        self.said.unwrap_or(self.rules)
    }

    /// The highest price at which the hard stop sells. `None` without a price of the entry.
    pub const fn hard_stop_px(&self) -> Option<Px> {
        self.stop_px
    }

    /// `None` when no rule is left, while an exit runs, and when nobody knows how long the session
    /// was open since the entry.
    pub const fn next_rule(&self) -> Option<NextRule> {
        self.next
    }

    pub const fn missing(&self) -> Missing {
        self.missing
    }

    fn replay(&mut self, said: &ShieldStateChanged, record: &Record) {
        let was_exiting = self.said == Some(ShieldState::Exiting);
        if said.state != ShieldState::Exiting {
            self.rules = said.state;
            self.stood = None;
        } else {
            // Only the end of the longest hold names no price. The last word on a trade names none
            // either, but it repeats the state.
            self.has_timed_out |= !was_exiting && said.judged_at.is_none();
            self.stood = Some(Stood {
                record: record.event_id,
                at: record.ts_ns,
                stop: None,
            });
        }
        self.said = Some(said.state);
        self.excursion = said.excursion;
        self.said_excursion = said.excursion;
        self.excursion_is_whole = false;
        self.adjusted.extend(said.adjustments.iter().cloned());
    }

    /// Tells an exit whose step is the owner's order whether its own stops are still breached.
    fn judges_again(&self, view: &View, exit: &mut Exit) {
        let moved = self.has_moved(&view.settings);
        let (level, _) = level(view.kind, &view.settings);
        for stop in exit.known().to_vec() {
            let record = self.stood.map(|stood| stood.record);
            let is_breached = view.is_breached(stop, self.rules, moved, level);
            if is_breached || view.can_tell(stop) {
                exit.stands_on(stop, is_breached, record);
            }
        }
    }

    /// Gives the exit that is decided now, with the record that says so.
    fn follow(
        &mut self,
        view: &View,
        turn: &mut Turn,
    ) -> Result<Option<(StopExit, EventId)>, IdError> {
        if view.share.held() <= 0 {
            if self.excursion != self.said_excursion {
                self.says(self.state(), None, Vec::new(), turn, view)?;
            }
            return Ok(None);
        }
        self.missing = Missing {
            price: view.price.is_none() || view.entry.is_none(),
            market_time: view.age.is_none(),
        };
        self.sees(view.price);
        let (level, replaced) = level(view.kind, &view.settings);
        self.stop_px = view.entry.and_then(|entry| stop_price(entry, level));
        self.next = None;
        let mut adjustments: Vec<_> = replaced.into_iter().collect();
        if self.said.is_none() {
            let adjustments = adjustments.clone();
            self.says(self.rules, None, adjustments, turn, view)?;
        }
        if !view.is_judged {
            return Ok(None);
        }
        let moves = self.has_moved(&view.settings);
        adjustments.extend(self.keeps_the_lock(view));
        let verdict = match view.judge(self.rules, moves, level) {
            // The end of the longest hold has moved the target, and no rule after it does so again.
            // Or a restart or the end of a session has ended the exit of the last record. First a
            // record says so. Then the rule is judged again and has a record of its own.
            Verdict::Goes(_) | Verdict::TimesOut if self.said == Some(ShieldState::Exiting) => {
                Verdict::Stands
            }
            verdict => verdict,
        };
        if view.stands && !matches!(verdict, Verdict::Exits(_)) {
            // The trade is exiting by the rule that stands, and its last record says so. The stop
            // from before a restart has been judged by now, so a new breach has a new record.
            let is_judged = |it: &Stood| it.stop.is_some_and(|stop| view.can_tell(stop));
            self.stood = self.stood.filter(|it| !is_judged(it));
            return Ok(None);
        }
        let judged_at = match verdict {
            Verdict::Exits(StopExit::MaxHold) | Verdict::TimesOut => None,
            _ => view.price,
        };
        match verdict {
            Verdict::Stands => {}
            Verdict::Goes(state) => self.rules = state,
            Verdict::TimesOut => self.has_timed_out = true,
            Verdict::Exits(stop) => {
                // It was decided before the restart and is still breached.
                let stood = self.stood.take().filter(|it| it.stop == Some(stop));
                let record = match stood {
                    Some(stood) => stood.record,
                    None => {
                        let state = ShieldState::Exiting;
                        self.says(state, judged_at, adjustments, turn, view)?
                    }
                };
                return Ok(Some((stop, record)));
            }
        }
        self.next = view.next_rule(self.rules, self.has_timed_out, turn.ts_ns);
        if self.stood.is_some() && view.price.is_none() {
            // No price is no breach, and it is no proof that there is none either.
            return Ok(None);
        }
        self.stood = None;
        let state = if self.has_moved(&view.settings) {
            ShieldState::Exiting
        } else {
            self.rules
        };
        let is_known = |it: &Adjustment| self.adjusted.contains(it);
        if self.said != Some(state) || !adjustments.iter().all(is_known) {
            self.says(state, judged_at, adjustments, turn, view)?;
        }
        Ok(None)
    }

    fn sees(&mut self, price: Option<StopPrice>) {
        let Some(StopPrice { price, .. }) = price else {
            return;
        };
        let seen = self.excursion.unwrap_or(Excursion {
            max: price,
            min: price,
        });
        self.excursion = Some(Excursion {
            max: seen.max.max(price),
            min: seen.min.min(price),
        });
    }

    fn says(
        &mut self,
        state: ShieldState,
        judged_at: Option<StopPrice>,
        mut adjustments: Vec<Adjustment>,
        turn: &mut Turn,
        view: &View,
    ) -> Result<EventId, IdError> {
        adjustments.retain(|it| !self.adjusted.contains(it));
        self.adjusted.extend(adjustments.iter().cloned());
        self.said = Some(state);
        self.said_excursion = self.excursion;
        let trade_id = view.share.id.trade_id;
        let changed = ShieldStateChanged {
            trade_id,
            state,
            judged_at,
            excursion: self.excursion,
            adjustments,
            excursion_is_whole: self.excursion_is_whole,
        };
        turn.record(Some(trade_id), Event::ShieldStateChanged(changed))
    }

    /// Whether the end of the longest hold has moved the target and sold nothing.
    const fn has_moved(&self, settings: &ShieldSettings) -> bool {
        self.has_timed_out && !matches!(settings.max_hold_action, MaxHoldAction::MarketSell)
    }

    /// The rule that says last where the target is. It needs no settings, so a restart finds the same
    /// moment at which it became another one.
    const fn moves(&self) -> Option<OrderMark> {
        if self.has_timed_out {
            return Some(OrderMark::MaxHold);
        }
        match self.rules {
            ShieldState::TimeStopGreen | ShieldState::Extended => {
                Some(OrderMark::TimeStopProfitLock)
            }
            ShieldState::TimeStopRed => Some(OrderMark::ShieldReprice),
            ShieldState::SoftStopDone => Some(OrderMark::SoftStop),
            ShieldState::ExtensionLossDone => Some(OrderMark::ExtensionLoss),
            ShieldState::Armed | ShieldState::Exiting => None,
        }
    }

    /// Where the target is now, once a rule has moved it.
    fn target(&self, settings: &ShieldSettings) -> Option<MovedTarget> {
        let action = settings.max_hold_action;
        let (pct, mark) = match (self.rules, action) {
            (_, MaxHoldAction::BreakevenPlus) if self.has_timed_out => {
                (BREAKEVEN_PLUS, OrderMark::MaxHold)
            }
            (_, MaxHoldAction::CustomPct(pct)) if self.has_timed_out => (pct, OrderMark::MaxHold),
            (ShieldState::TimeStopGreen | ShieldState::Extended, _) => {
                (settings.time_stop_trail, OrderMark::TimeStopProfitLock)
            }
            (ShieldState::TimeStopRed, _) => {
                (settings.time_stop_negative_trail, OrderMark::ShieldReprice)
            }
            (ShieldState::SoftStopDone, _) => {
                (minus(settings.soft_stop?.modify), OrderMark::SoftStop)
            }
            (ShieldState::ExtensionLossDone, _) => {
                (minus(settings.extension_loss?), OrderMark::ExtensionLoss)
            }
            (ShieldState::Armed | ShieldState::Exiting, _) => return None,
        };
        Some(MovedTarget { pct, mark })
    }

    /// The target that would rest if a rescue from before a restart had not ended it. The rescue is
    /// judged by it, as long as nobody knows whether it still stands.
    fn rescued_from(&self, view: &View) -> Option<Px> {
        let stop = self.stood?.stop;
        let moved = self.target(&view.settings).map(|moved| moved.pct);
        let pct = moved.or(own_target(view.share))?;
        let target = target_at(view.share, pct)?;
        (stop == Some(StopExit::StaleSellRescue)).then_some(target.price)
    }

    /// What the soft stop asks for while the profit is locked: its price, and the one that stays
    /// (T-FSM-066). The trade says it once.
    fn keeps_the_lock(&self, view: &View) -> Option<Adjustment> {
        let is_refused = is_locked(self.rules)
            && !self.has_moved(&view.settings)
            && view.is_after_the_time_stop()
            && view.is_soft_stopped();
        let has_said = |it: &Adjustment| it.reason_code == ReasonCode::ProfitLocked;
        if !is_refused || self.adjusted.iter().any(has_said) {
            return None;
        }
        let at = |pct| target_at(view.share, pct);
        Some(Adjustment {
            field: "target_px".to_owned(),
            configured: SettingValue::Px(at(minus(view.settings.soft_stop?.modify))?.exact),
            applied: SettingValue::Px(at(self.target(&view.settings)?.pct)?.price),
            reason_code: ReasonCode::ProfitLocked,
        })
    }
}

impl<'a> View<'a> {
    fn of(
        trade_id: TradeId,
        kind: Kind,
        marks: &HashMap<ContractId, Timed<Px>>,
        ladder: &Ladder,
        orders: &Orders,
        trades: &'a Trades,
        turn: &Turn,
    ) -> Option<Self> {
        let share = trades.ledger.get(trade_id)?;
        // A trade begins with a purchase.
        let since = share.fills().next().map(|(_, _, ts)| ts);
        let contract = contract_of(share)?;
        let fresh_for = trades.ladder(trade_id, turn)?.fresh_bid_max_age;
        let bid = ladder.bid(contract);
        let at = |price, source| StopPrice { price, source };
        let price_of = |source| bid.map(|bid| at(bid.value.price, source));
        let fresh = price_of(StopPriceSource::FreshBid)
            .filter(|_| bid.is_some_and(|bid| age(bid, turn.ts_ns) <= fresh_for));
        let mark = marks.get(contract);
        let mark = mark.filter(|mark| counts(mark, since, share, turn));
        let mark = mark.map(|mark| at(mark.value, StopPriceSource::Mark));
        let price = fresh.or(mark);
        let bound = Bound { orders, trades };
        let is_open = |since: TsNs| {
            let since = TsNs(since.0.min(turn.ts_ns.0));
            (turn.wiring.market_time)(share.series.underlying, since, turn.ts_ns)
        };
        Some(Self {
            share,
            settings: trades.shield(trade_id, kind, turn)?,
            kind,
            entry: share.entry_vwap(),
            price: price.or_else(|| price_of(StopPriceSource::StaleBid)),
            age: since.and_then(is_open),
            resting: bound.sells_of(share).filter_map(resting_limit).min(),
            is_judged: !ladder.has_rounds(trade_id) && !is_closed(share, turn),
            known: Vec::new(),
            stands: false,
        })
    }

    /// Whether each rule has what it reads, and a price of now. Only then it is certain that none
    /// of them asks for an exit: a stale bid can show a breach and never rule one out.
    fn is_all_known(&self) -> bool {
        self.age.is_some() && self.has_a_price_of_now()
    }

    /// Whether what this stop reads is known, so that it is breached or is not.
    fn can_tell(&self, stop: StopExit) -> bool {
        match stop {
            StopExit::HardStop => self.has_a_price_of_now(),
            StopExit::MaxHold | StopExit::StaleSellRescue => self.is_all_known(),
            // It is no rule of a shield.
            StopExit::LiquidationWindow => false,
        }
    }

    fn has_a_price_of_now(&self) -> bool {
        let is_of_now = |price: &StopPrice| price.source != StopPriceSource::StaleBid;
        self.entry.is_some() && self.price.as_ref().is_some_and(is_of_now)
    }

    /// The rules in the order of 13 §4. One of them decides in a step, and the next one is judged
    /// in the step after it. `moved`: the end of the longest hold has moved the target.
    fn judge(&self, rules: ShieldState, moved: bool, level: Pct) -> Verdict {
        let mut stops = [
            StopExit::HardStop,
            StopExit::MaxHold,
            StopExit::StaleSellRescue,
        ]
        .into_iter()
        .filter(|stop| !self.known.contains(stop));
        if let Some(stop) = stops.find(|stop| self.is_breached(*stop, rules, moved, level)) {
            return Verdict::Exits(stop);
        }
        let Some(age) = self.age else {
            return Verdict::Stands;
        };
        let settings = &self.settings;
        let moves = !matches!(settings.max_hold_action, MaxHoldAction::MarketSell);
        if moves && !moved && self.has_timed_out(rules) {
            return Verdict::TimesOut;
        }
        if !self.is_after_the_time_stop() {
            return Verdict::Stands;
        }
        let extended = self.extended();
        match rules {
            ShieldState::Armed | ShieldState::TimeStopRed if self.is_soft_stopped() => {
                Verdict::Goes(ShieldState::SoftStopDone)
            }
            ShieldState::Armed => match self.is_at_a_loss() {
                Some(true) => Verdict::Goes(ShieldState::TimeStopRed),
                Some(false) => Verdict::Goes(ShieldState::TimeStopGreen),
                None => Verdict::Stands,
            },
            ShieldState::TimeStopGreen if age < extended => Verdict::Goes(ShieldState::Extended),
            ShieldState::Extended
                if age < extended
                    && settings.extension_loss.is_some()
                    && self.is_at_a_loss() == Some(true) =>
            {
                Verdict::Goes(ShieldState::ExtensionLossDone)
            }
            _ => Verdict::Stands,
        }
    }

    fn next_rule(&self, rules: ShieldState, is_over: bool, now: TsNs) -> Option<NextRule> {
        let (age, settings) = (self.age?, &self.settings);
        let timed = |mark, at: Duration| {
            let left = i64::try_from(at.checked_sub(age)?.as_nanos()).ok()?;
            let due = Some(TsNs(now.0.checked_add(left)?));
            Some(NextRule { mark, due })
        };
        let priced = |mark| Some(NextRule { mark, due: None });
        let longest = self.longest(rules);
        match rules {
            _ if is_over => None,
            ShieldState::Armed if age < settings.time_stop && settings.time_stop < longest => {
                let mark = match self.is_at_a_loss() {
                    _ if self.is_soft_stopped() => OrderMark::SoftStop,
                    Some(true) => OrderMark::ShieldReprice,
                    _ => OrderMark::TimeStopProfitLock,
                };
                timed(mark, settings.time_stop)
            }
            ShieldState::TimeStopRed if settings.soft_stop.is_some() => priced(OrderMark::SoftStop),
            ShieldState::TimeStopGreen | ShieldState::Extended
                if age < self.extended() && settings.extension_loss.is_some() =>
            {
                priced(OrderMark::ExtensionLoss)
            }
            _ => timed(OrderMark::MaxHold, longest),
        }
    }

    /// Whether this rule asks for an exit now, whatever the rules before it say.
    fn is_breached(&self, stop: StopExit, rules: ShieldState, moved: bool, level: Pct) -> bool {
        let sells = matches!(self.settings.max_hold_action, MaxHoldAction::MarketSell);
        match stop {
            StopExit::HardStop => self.has_lost(level),
            StopExit::MaxHold => sells && !moved && self.has_timed_out(rules),
            StopExit::StaleSellRescue => self.is_after_the_time_stop() && self.is_out_of_reach(),
            StopExit::LiquidationWindow => false,
        }
    }

    fn has_timed_out(&self, rules: ShieldState) -> bool {
        self.age.is_some_and(|age| age >= self.longest(rules))
    }

    /// How long the trade may be held.
    fn longest(&self, rules: ShieldState) -> Duration {
        let max_hold = self.settings.max_hold;
        if is_locked(rules) {
            max_hold.max(self.extended())
        } else {
            max_hold
        }
    }

    /// When the extension of the time stop ends.
    fn extended(&self) -> Duration {
        let settings = &self.settings;
        settings.time_stop.saturating_add(settings.extension)
    }

    fn is_after_the_time_stop(&self) -> bool {
        self.age.is_some_and(|age| age >= self.settings.time_stop)
    }

    fn is_soft_stopped(&self) -> bool {
        let soft_stop = self.settings.soft_stop;
        soft_stop.is_some_and(|soft_stop| self.has_lost(soft_stop.loss))
    }

    /// Whether the loss is this part of the entry price or more.
    fn has_lost(&self, part: Pct) -> bool {
        let Some((entry, price)) = self.prices() else {
            return false;
        };
        (entry - price) * ONE >= entry * i128::from(part.micros())
    }

    /// `None` without a price.
    fn is_at_a_loss(&self) -> Option<bool> {
        self.prices().map(|(entry, price)| price < entry)
    }

    /// Whether the protective sell waits too far above the price (T-FSM-065).
    fn is_out_of_reach(&self) -> bool {
        let known = self.settings.stale_sell_gap.zip(self.resting);
        let Some(((gap, limit), (_, price))) = known.zip(self.prices()) else {
            return false;
        };
        i128::from(limit.micros()) * ONE > price * (ONE + i128::from(gap.micros()))
    }

    /// The entry price and the present one.
    fn prices(&self) -> Option<(i128, i128)> {
        let (entry, now) = self.entry.zip(self.price)?;
        Some((entry.micros().into(), now.price.micros().into()))
    }
}

/// The highest price that has lost this part of the entry price.
fn stop_price(entry: Px, level: Pct) -> Option<Px> {
    let left = ONE - i128::from(level.micros());
    let price = (i128::from(entry.micros()) * left).div_euclid(ONE);
    i64::try_from(price).ok().map(Px::from_micros)
}

/// The level of the hard stop, and what is said when the stored one is not valid (REQ-PRT-008).
fn level(kind: Kind, settings: &ShieldSettings) -> (Pct, Option<Adjustment>) {
    let is_valid = |level: &Pct| (1..1_000_000).contains(&level.micros());
    let stored = settings.hard_stop;
    if is_valid(&stored) {
        return (stored, None);
    }
    let last_valid = settings.last_valid_hard_stop.filter(is_valid);
    let (level, which) = match last_valid {
        Some(level) => (level, "the last valid level"),
        None => (shipped_hard_stop(kind), "the shipped level"),
    };
    let shield = kind.to_string().to_lowercase();
    let replaced = Adjustment {
        field: format!("shield.{shield}.hard_stop_pct ({which})"),
        configured: SettingValue::Pct(stored),
        applied: SettingValue::Pct(level),
        reason_code: ReasonCode::ShieldHardStopLevelInvalid,
    };
    (level, Some(replaced))
}

/// The default of 18, for when no stored level is valid.
pub(super) const fn shipped_hard_stop(kind: Kind) -> Pct {
    match kind {
        Kind::Rapid => Pct::from_micros(200_000),
        Kind::Day => Pct::from_micros(600_000),
    }
}

/// The time stop has fired without a loss, so the soft stop lowers nothing any more.
const fn is_locked(rules: ShieldState) -> bool {
    matches!(
        rules,
        ShieldState::TimeStopGreen | ShieldState::Extended | ShieldState::ExtensionLossDone
    )
}

const fn minus(pct: Pct) -> Pct {
    Pct::from_micros(-pct.micros())
}

pub(super) const fn kind_in(management: &Management) -> Option<Kind> {
    match management {
        Management::SystemManaged { shield, .. } | Management::ProtectionOnly { shield, .. } => {
            Some(*shield)
        }
        Management::UserManaged { .. } | Management::Unresolved => None,
    }
}

fn contract_of(share: &Allocation) -> Option<&ContractId> {
    match &share.id.exposure.holding {
        Holding::Contract(contract) => Some(contract),
        Holding::DeliveredStock(_) => None,
    }
}

/// A mark counts only from this session, and only from after the entry.
fn counts(mark: &Timed<Px>, since: Option<TsNs>, share: &Allocation, turn: &Turn) -> bool {
    is_of_this_session(mark.recv_ts, share, turn)
        && since.is_some_and(|since| mark.recv_ts.0 >= since.0)
}

pub(super) fn is_of_this_session(at: TsNs, share: &Allocation, turn: &Turn) -> bool {
    let session = |at| (turn.wiring.session)(share.series.underlying, at).ok();
    session(turn.ts_ns).is_some_and(|now| session(at) == Some(now))
}

/// The limit of a protective sell while the venue has it.
fn resting_limit(order: &Order) -> Option<Px> {
    let rests = matches!(
        order.state(),
        OrderState::Acked
            | OrderState::Partial
            | OrderState::CancelPending
            | OrderState::ReplacePending
    );
    let is_protective = matches!(order.created().purpose, OrderPurpose::Protect(_));
    match order.asked_terms().price {
        OrderPrice::Limit(limit) if rests && is_protective => Some(limit),
        _ => None,
    }
}

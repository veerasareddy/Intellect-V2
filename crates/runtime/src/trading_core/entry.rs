//! What a proposal has to pass, and what is asked once more before its order leaves (30 §2).

use super::trace::{self, stamp};
use super::{Core, Fault, World, wired};
use crate::config_authority::EffectiveConfig;
use crate::mode_controller::Action;
use crate::mode_controller::blocks::TRADED;
use intellect_core::contract::{ContractId, TickGrid, VenueContractRef};
use intellect_core::enums::{Book, WealthPlan};
use intellect_core::event::{Event, Record, Stream};
use intellect_core::id::{EventId, IdempotencyKey};
use intellect_core::market_types::{MarketSnapshot, Quote, Unqualified};
use intellect_core::num::{Pct, Px};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::{AccountRef, InstrumentId};
use intellect_core::signal_types::{
    Decision, EntryBasis, Gate, GateRecord, Outcome, PipelineTrace, ScannerRef, Stage, StrategyRef,
    TradeProposal, Verdict,
};
use intellect_core::time::MonoNs;
use market::intelligence;
use market::quotes::mid;
use std::mem;
use std::sync::Arc;
use std::time::Duration;
use trading::account::{Refusal, Step, not_ready};
use trading::risk::approve::{Asked, Automated, RiskAuthority, void};
use trading::risk::intent::PlanStep;
use trading::risk::{Now, too_far};
use trading::signal::decision::{Proposed, Strategy};
use trading::signal::scan::Gated;
use trading::signal::select::{live, not_qualified};

/// What a strategy wants, with what the same configuration says about it.
#[derive(Debug)]
pub struct Offer {
    pub proposed: Proposed,
    /// When it was decided, by the clock that nobody sets back. Set once: a proposal that was sent
    /// back does not get younger by it.
    pub decided: MonoNs,
    /// The configuration that the proposal names. A trade that comes of it exits by its values. Take
    /// it from `InForce` once, for the proposal and for this: a second look can find a later one.
    pub config: Arc<EffectiveConfig>,
    /// The account of the environment in force. Its capital judges the entry, also in Dry Run.
    pub account: AccountRef,
    /// `lane.{lane}.per_trade_risk_pct`, in percent.
    pub risk_pct: Option<Pct>,
    /// `lane.{lane}.max_concurrent` in the version that is in force now.
    pub max_concurrent: u32,
    /// `lane.{lane}.hold_to_cash_settlement` in the version of the proposal.
    pub holds_to_settlement: bool,
    /// The hard stop of its shield, as a share of the premium.
    pub hard_stop: Pct,
    pub plan_step: PlanStep,
    pub wealth_plan: WealthPlan,
}

impl Offer {
    /// The limits of its own come from the version of the strategy that has proposed it, and the
    /// hard stop from the configuration that both name.
    pub fn new(
        proposed: Proposed,
        strategy: &Strategy,
        config: Arc<EffectiveConfig>,
        (account, plan_step): (AccountRef, PlanStep),
        decided: MonoNs,
    ) -> Self {
        let shield = proposed.proposal().exit.shield;
        Self {
            decided,
            account,
            risk_pct: strategy.risk_pct,
            max_concurrent: strategy.max_concurrent,
            holds_to_settlement: strategy.holds_to_settlement,
            hard_stop: *config.settings().shield_hard_stop_pct.of(shield),
            plan_step,
            wealth_plan: strategy.wealth_plan,
            proposed,
            config,
        }
    }
}

/// What an entry was approved by, as far as it is asked again at its release.
pub(super) struct Terms {
    pub approved: Now,
    pub contract: ContractId,
    /// The account whose capital has judged it. In Dry Run it is not the one of the order.
    pub capital: AccountRef,
    pub book: Book,
    pub by: By,
}

/// Who wants the entry, with what is asked again for that one alone.
pub(super) enum By {
    Strategy(Box<OfStrategy>),
    /// The limit of the owner's ticket. It is not made from a quote, so no move of a tick voids it:
    /// how far it is from the market is asked again (19 §4).
    Owner {
        limit: Px,
    },
}

pub(super) struct OfStrategy {
    strategy: StrategyRef,
    scanner: ScannerRef,
    basis: EntryBasis,
    /// What its price was made from: the bid, the middle or the ask at the proposal.
    quoted: Option<Px>,
    ticks: TickGrid,
}

/// Why a proposal goes no further.
enum Ended {
    Decision(Box<Decision>),
    Fault(Fault),
}

impl From<Box<Decision>> for Ended {
    fn from(decision: Box<Decision>) -> Self {
        Self::Decision(decision)
    }
}

impl From<Fault> for Ended {
    fn from(fault: Fault) -> Self {
        Self::Fault(fault)
    }
}

impl Core {
    /// Judges a proposal to its end, in one step: no other work of the core comes in between. The
    /// Decision stands in the journal before the trade that it made, and in the same item.
    /// `kept_by` names what it had to wait for.
    pub(super) fn judge(
        &mut self,
        offer: Offer,
        kept_by: Option<&'static str>,
    ) -> Result<Box<Decision>, Fault> {
        let now = self.now();
        // The signal was heard under the switch of its own moment. The order goes by this one.
        let book = self.world.modes.automated_book();
        let mut passed = Vec::new();
        // An account that refuses the entry can have decided a cancel or an exit in the same step.
        // So the step is kept whatever becomes of the proposal.
        let mut step = Step::default();
        let proposed = offer.decided;
        let judged = self.pass_the_gates(offer, kept_by, book, now, &mut passed, &mut step);
        let (mut decision, terms) = match judged {
            Err(Ended::Fault(fault)) => return Err(fault),
            Err(Ended::Decision(decision)) => (decision, None),
            Ok((decision, terms)) => (decision, Some(terms)),
        };
        decision.book = book;
        if let Some(first) = passed.first_mut() {
            first.queued_ns = trace::waited(proposed, now.mono_ns);
        }
        decision.trace.append(&mut passed);
        step.records.insert(0, self.record_of(&decision, now)?);
        self.keep(step, terms);
        Ok(decision)
    }

    pub(super) fn record_of(&mut self, decision: &Decision, now: Now) -> Result<Record, Fault> {
        Ok(Record {
            event_id: EventId::draw(&mut *self.ids, now.ts_ns)?,
            stream: Stream::System,
            ts_ns: now.ts_ns,
            mono_ns: now.mono_ns,
            causation_id: None,
            correlation_id: None,
            idempotency_key: IdempotencyKey::of(decision.decision_id.as_bytes()),
            event: Event::DecisionRecorded(decision.clone()),
        })
    }

    fn pass_the_gates(
        &mut self,
        offer: Offer,
        kept_by: Option<&'static str>,
        book: Book,
        now: Now,
        passed: &mut PipelineTrace,
        step: &mut Step,
    ) -> Result<(Box<Decision>, Box<Terms>), Ended> {
        let market = Arc::clone(&self.world.market);
        let proposal = offer.proposed.proposal().clone();
        let mut proposed = offer.proposed;
        let since = Now {
            ts_ns: proposal.market.at,
            mono_ns: offer.decided,
        };
        if let Some(late) = self.world.is_too_late(since, kept_by, now) {
            proposed = proposed.pass(late, &market)?;
        }
        let plan = self.world.plan_version(&proposal);
        let proposed = proposed.pass(plan, &market)?;
        let mut proposed = proposed.pass(live_approval(book), &market)?;

        let asked = Asked::Strategy(Automated {
            proposal: proposal.clone(),
            account: offer.account.clone(),
            plan_epoch: self.world.plan_epoch(),
            risk_pct: offer.risk_pct,
            max_concurrent: offer.max_concurrent,
            hard_stop: offer.hard_stop,
            plan_step: offer.plan_step,
            wealth_plan: offer.wealth_plan,
        });
        // The step in which the account takes the entry already asks for its ladder and its shield,
        // and whether the window would sell it.
        let version = proposal.config.number;
        (self.world.values).keep(version, offer.config.settings());
        if offer.holds_to_settlement {
            self.world.values.hold(proposal.strategy.clone());
        }
        let records = self.records();
        let (world, seats) = (&self.world, &mut self.seats);
        let mut judged = world.lend(Action::AutomatedEntry, |sources| {
            RiskAuthority.judge(asked, book, now, seats, sources)
        });
        let clock = &self.clock;
        let mut passes = |stage| passed.push(stamp(stage, clock.mono_ns()));
        passes(Stage::Sized);
        if judged.approval.is_some() {
            // The RiskAuthority sizes and approves in one piece.
            passes(Stage::Approved);
        }
        for gated in mem::take(&mut judged.gates) {
            proposed = proposed.pass(gated, &market)?;
        }
        proposed.receipt.resolved.append(&mut judged.resolved);
        (proposed.receipt.adjustments).append(&mut judged.adjustments);

        let terms = Terms::of(&proposal, offer.account, book, now, world);
        for gated in world.operational(&proposal, &terms, now) {
            proposed = proposed.pass(gated, &market)?;
        }
        let terms = terms.map_err(|_| Fault::NotKnown)?;
        let venue = world.venue;
        let refused = |state| Step {
            refused: Some(Refusal::Because(not_ready(venue, state))),
            ..Step::default()
        };
        let name = proposal.contract.to_string();
        let reference = VenueContractRef::new(venue, &name, proposal.series_version);
        *step = match (judged.approval, reference) {
            _ if !world.link.is_ready() => refused(world.link.in_words()),
            (Some(approval), Ok(reference)) => {
                let (ids, venue) = (&mut *self.ids, &mut *self.venue);
                let step = wired(world, ids, venue, records, |wiring| {
                    approval.hand_over(reference, None, wiring)
                });
                step.map_err(Fault::from)?
            }
            _ => refused("it cannot take this entry"),
        };
        for gated in taken_by_the_account(step, world) {
            proposed = proposed.pass(gated, &market)?;
        }
        passes(Stage::OrderBuilt);
        Ok((proposed.approve(&market), Box::new(terms)))
    }
}

impl World {
    /// The gate that ends a proposal whose market is older than an approval holds. That market is
    /// gone, and nobody approves it. One that was sent back and is offered again is as old as its
    /// market and its decision, and not as its last call.
    fn is_too_late(&self, since: Now, kept_by: Option<&str>, now: Now) -> Option<Gated> {
        let (age, state) = match age(since, now) {
            Ok(age) if age <= self.approval_holds() => return None,
            Ok(age) => {
                let kept_by = kept_by.unwrap_or("its turn");
                let state = format!("this trade had waited too long for {kept_by}");
                (age, state)
            }
            Err(SetBack { awake }) => (awake, format!("{SET_BACK} old this trade is")),
        };
        let values = [
            ("venue", EvidenceValue::Text(self.venue.to_string())),
            ("waited_ms", EvidenceValue::Integer(age / 1_000_000)),
        ];
        let reason = not_ready(self.venue, &state);
        Some(gated(Gate::VenueReady, values, Some(reason)))
    }

    fn approval_holds(&self) -> i64 {
        let config = self.in_force.now();
        ns(config.settings().risk_intent_ttl_ms)
    }

    /// The account ends an approval by the clock of the day alone. This is for the clock that was
    /// set back since.
    fn end_of_approval(&self, approved: Now, now: Now) -> Option<Reason> {
        match age(approved, now) {
            Ok(age) => {
                let late = age - self.approval_holds();
                let late_ms = [("late_ms", EvidenceValue::Integer(late / 1_000_000))];
                (late >= 0).then(|| Reason::new(ReasonCode::IntentExpired, late_ms))
            }
            Err(SetBack { .. }) => {
                let state = format!("{SET_BACK} long ago this trade was approved");
                Some(not_ready(self.venue, &state))
            }
        }
    }

    fn plan_version(&self, proposal: &TradeProposal) -> Gated {
        let refusal = self.plan.allows(&proposal.strategy, &proposal.scanner);
        let epoch = i64::try_from(self.plan_epoch()).unwrap_or(i64::MAX);
        let values = [("plan_epoch", EvidenceValue::Integer(epoch))];
        gated(Gate::PlanVersion, values, refusal.err())
    }

    /// The gates of the account that need the modes and the market. Its other ones are its own.
    fn operational(
        &self,
        proposal: &TradeProposal,
        terms: &Result<Terms, Reason>,
        now: Now,
    ) -> [Gated; 3] {
        let on = &proposal.contract;
        let mode = self.modes.permits_on(Action::AutomatedEntry, on);
        let quote = self.quote(&proposal.contract, now);
        let quoted = quote.as_ref().ok();
        let quoted = quoted.and_then(|quote| price(proposal.entry.basis, quote));
        let moved = match terms {
            Ok(Terms { by, contract, .. }) => match by {
                By::Strategy(own) => own.has_moved(contract, quoted),
                By::Owner { .. } => None,
            },
            Err(reason) => Some(reason.clone()),
        };
        let at = |price: Option<Px>| price.map_or(EvidenceValue::Absent, EvidenceValue::Price);
        let prices = [
            ("price", at(quoted)),
            ("limit", at(Some(proposal.entry.limit))),
        ];
        [
            gated(Gate::Mode, [], mode.err()),
            gated(Gate::QuoteQualified, [("price", at(quoted))], quote.err()),
            gated(Gate::PriceBand, prices, moved),
        ]
    }

    /// Why an entry that was approved by these terms must not leave any more.
    pub(super) fn has_changed(&self, terms: &Terms, now: Now) -> Option<Reason> {
        if let Some(reason) = self.end_of_approval(terms.approved, now) {
            return Some(reason);
        }
        if let By::Strategy(own) = &terms.by {
            // The entry of a strategy that was only edited goes on under its own version. A pause or
            // an archive ends it (12 §9.5).
            match self.plan.allows(&own.strategy, &own.scanner) {
                Err(reason) if !self.runs(&own.strategy.id) => return Some(reason),
                _ => {}
            }
        }
        let quote = match self.quote(&terms.contract, now) {
            Err(reason) => return Some(reason),
            Ok(quote) => quote,
        };
        match &terms.by {
            By::Strategy(own) => own.has_moved(&terms.contract, price(own.basis, &quote)),
            By::Owner { limit } => {
                let config = self.in_force.now();
                let allowed = config.settings().risk_fat_finger_pct;
                let nbbo = quote.bid.zip(quote.ask);
                let nbbo = nbbo.map(|(bid, ask)| (bid.value.price, ask.value.price));
                too_far(&terms.contract, Some(*limit), nbbo, allowed)
            }
        }
    }

    /// The newest snapshot of the market. The modes take from it what it says of each feed and of
    /// the option history of each traded instrument (16 §7).
    pub(super) fn sees(&mut self, market: Arc<MarketSnapshot>) {
        let feeds = market.instruments.iter();
        self.modes.feeds(feeds.map(|it| (it.instrument, it.feed)));
        let percent = self
            .in_force
            .now()
            .settings()
            .md_history_entry_gate_coverage_pct;
        let gate = intelligence::entry_gate(percent);
        let below = TRADED.into_iter().filter_map(|of| {
            let mut states = market.instruments.iter();
            let chain = states.find(|it| it.instrument == of).map(|it| &it.chain);
            let contracts = chain.into_iter().flatten().flat_map(|it| &it.contracts);
            let gated = intelligence::gated(contracts.map(|it| it.history), gate);
            let share = gated
                .share
                .map_or(EvidenceValue::Absent, EvidenceValue::Percent);
            let evidence = [
                ("instrument", EvidenceValue::Text(of.to_string())),
                ("ready_pct", share),
                ("gate_pct", EvidenceValue::Percent(gate)),
            ];
            let reason = Reason::new(ReasonCode::HistoryNotReady, evidence);
            (!gated.entries_open).then_some((of, reason))
        });
        self.modes.histories(below.collect());
        self.market = market;
    }
    /// The newest quote of a contract, when an entry may be sent on it. One from before a gap is
    /// kept for the exits of what is held, and no entry is decided on it: the newest snapshot has to
    /// show the contract, on a feed that is live.
    pub(super) fn quote(&self, contract: &ContractId, now: Now) -> Result<Quote, Reason> {
        let refused = |why| not_qualified(contract, why);
        let underlying = InstrumentId::from(contract.underlying());
        let mut states = self.market.instruments.iter();
        let state = states.find(|it| it.instrument == underlying);
        let state = state.ok_or(Unqualified::Warming).map_err(refused)?;
        live(state)?;
        let mut listed = state.chain.iter().flat_map(|chain| &chain.contracts);
        if !listed.any(|it| it.contract == *contract) {
            return Err(refused(Unqualified::Unconfirmed));
        }
        let shown = self.shown.get(contract).ok_or(Unqualified::Warming);
        let (state, taken) = shown.map_err(refused)?;
        state.qualified.map_err(refused)?;
        // Its verdict is of the moment in which the market thread made it. When that thread has
        // stood still since, or the computer has slept, no price is good until it makes a new one.
        let config = self.in_force.now();
        let most = ns(config.settings().md_exec_quote_max_age_ms);
        match age(*taken, now) {
            Ok(age) if age <= most => Ok(state.quote),
            _ => Err(refused(Unqualified::Unconfirmed)),
        }
    }
    /// The bid of a contract when it may price a rung of the stop ladder now (REQ-MD-015, 13 §5,
    /// ADR-0060): the market thread found it qualified by itself, and has said so within
    /// `md.exec_quote_max_age_ms`, as for an entry.
    pub(super) fn qualified_bid(&self, contract: &ContractId, now: Now) -> Option<Px> {
        let (state, taken) = self.shown.get(contract)?;
        state.bid_qualified.ok()?;
        let most = ns(self.in_force.now().settings().md_exec_quote_max_age_ms);
        let is_recent = age(*taken, now).is_ok_and(|age| age <= most);
        let bid = state.quote.bid.filter(|_| is_recent)?;
        Some(bid.value.price)
    }
}

/// The start of a sentence that goes on with "old" or "long ago".
const SET_BACK: &str = "the clock of this computer was set back, so nobody knows how";

/// The clock of the day is behind the moment that is asked about, so nobody knows how long ago that
/// was.
pub(super) struct SetBack {
    /// What the other clock says. It may stand still while the computer sleeps.
    awake: i64,
}

/// How long ago that was, in nanoseconds: by the clock that says more. One of them may stand still
/// during a sleep, and the other one can be set back.
pub(super) fn age(then: Now, now: Now) -> Result<i64, SetBack> {
    let awake = now.mono_ns.0.saturating_sub(then.mono_ns.0);
    let by_the_day = now.ts_ns.0.saturating_sub(then.ts_ns.0);
    if by_the_day < 0 {
        return Err(SetBack { awake });
    }
    Ok(by_the_day.max(awake))
}

fn ns(time: Duration) -> i64 {
    i64::try_from(time.as_nanos()).unwrap_or(i64::MAX)
}

impl Terms {
    fn of(
        proposal: &TradeProposal,
        capital: AccountRef,
        book: Book,
        approved: Now,
        world: &World,
    ) -> Result<Self, Reason> {
        let series = world.series(&proposal.contract, proposal.series_version)?;
        let basis = proposal.entry.basis;
        Ok(Self {
            approved,
            contract: proposal.contract.clone(),
            capital,
            book,
            by: By::Strategy(Box::new(OfStrategy {
                strategy: proposal.strategy.clone(),
                scanner: proposal.scanner.clone(),
                basis,
                quoted: price(basis, &proposal.market.quote),
                ticks: series.tick_grid,
            })),
        })
    }

    pub const fn is_the_owners(&self) -> bool {
        matches!(self.by, By::Owner { .. })
    }
}

impl OfStrategy {
    /// The reason when what the price was made from has moved by more than one tick (30 §3).
    fn has_moved(&self, contract: &ContractId, now: Option<Px>) -> Option<Reason> {
        match self.quoted.zip(now) {
            Some((then, now)) => void(then, now, &self.ticks),
            None => Some(not_qualified(contract, Unqualified::SideMissing)),
        }
    }
}

fn price(basis: EntryBasis, quote: &Quote) -> Option<Px> {
    match basis {
        EntryBasis::Bid => quote.bid.map(|side| side.value.price),
        EntryBasis::Ask => quote.ask.map(|side| side.value.price),
        EntryBasis::Mid => mid(quote),
    }
}

/// A version without an approval goes to the simulator and is not refused (DRY-11).
fn live_approval(book: Book) -> Gated {
    let values = [
        ("live_approved", EvidenceValue::Text("no".to_owned())),
        ("book", EvidenceValue::Text(book.to_string())),
    ];
    gated(Gate::LiveApproval, values, None)
}

/// The venue and the intent, by the answer of the account.
fn taken_by_the_account(step: &Step, world: &World) -> [Gated; 2] {
    let refusal = step.refused.as_ref().map(|refused| match refused {
        Refusal::Because(reason) => reason.clone(),
        _ => not_ready(world.venue, "its account did not take the entry"),
    });
    let venue = [("venue", EvidenceValue::Text(world.venue.to_string()))];
    [
        gated(Gate::VenueReady, venue, refusal),
        // It is handed over in the moment of its approval, so it has not run out. The release asks
        // that again.
        gated(Gate::IntentValid, [], None),
    ]
}

pub(super) fn gated<const N: usize>(
    gate: Gate,
    values: [(&str, EvidenceValue); N],
    refusal: Option<Reason>,
) -> Gated {
    let verdict = match refusal {
        None => Verdict::Pass,
        Some(_) => Verdict::Fail,
    };
    let values = values.map(|(name, value)| (name.to_owned(), value));
    Gated {
        record: GateRecord {
            gate,
            verdict,
            values: values.into(),
            conditions: Vec::new(),
        },
        ended: refusal.map(Outcome::Suppressed),
    }
}

//! The one step of an entry (30 §2): it is judged, its risk is reserved and it goes to its account.
//! Nothing else is judged in between, so the next entry finds what this one has reserved.

#[cfg(test)]
mod tests;

use super::Now;
use super::budget::{LOST_UNKNOWN, Over, committed};
use super::equity::Summaries;
use super::intent::{ApprovedChange, ApprovedIntent, Change, Entry, Intent, PlanStep};
use super::rails::{self, Rails};
use super::size::{self, Size};
use crate::account::{Account, AtRisk, Input, OwnerCommand, Step, What, Wiring, not_ready};
use crate::signal::decision::without_a_plan;
use crate::signal::scan::Gated;
use intellect_core::calendar::SessionDate;
use intellect_core::config::{SettingValue, Settings};
use intellect_core::contract::{ContractId, Holding, OptionSeries, TickGrid, VenueContractRef};
use intellect_core::definition::StrategyId;
use intellect_core::enums::{Book, Environment, WealthPlan};
use intellect_core::event::{BrokerFact, Event, ExecutionCorrected, Record};
use intellect_core::fees::FeeSchedule;
use intellect_core::id::{ConfigVersion, DecisionId, IdError, OrderId, TradeId};
use intellect_core::num::{CurrencyCode, Money, Multiplier, Pct, Px};
use intellect_core::reason::{Evidence, EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::{AccountRef, UnderlyingId, VenueId};
use intellect_core::signal_types::{
    Adjustment, Gate, GateRecord, OrderPrice, Outcome, Resolved, Ticket, TradeProposal, Verdict,
};
use intellect_core::time::TsNs;
use intellect_core::trading_types::AccountSummary;
use std::collections::BTreeMap;
use std::num::NonZeroU32;

/// An account, with the book that it keeps and the account whose capital its entries are judged by.
#[derive(Debug)]
pub struct Seat {
    pub(super) account: Account,
    pub(super) book: Book,
    pub(super) capital: AccountRef,
    /// What the broker says of its own money.
    pub(super) summaries: Summaries,
}

/// An account with what it has at risk at the moment of a judgement.
pub(super) struct Held<'a> {
    pub(super) seat: &'a Seat,
    pub(super) at_risk: AtRisk,
}

impl Seat {
    /// It is judged by its own capital. `since` is when the engine took the account up: at its
    /// start, or when the account was linked.
    pub fn new(account: Account, since: TsNs) -> Self {
        let capital = account.named().clone();
        let book = match capital.environment() {
            Environment::Paper => Book::Paper,
            Environment::Live => Book::Live,
        };
        Self {
            account,
            book,
            capital,
            summaries: Summaries::since(since),
        }
    }

    /// The simulator that Dry Run uses in the place of this account (30 §3).
    pub const fn dry(account: Account, capital: AccountRef, since: TsNs) -> Self {
        Self {
            account,
            book: Book::Dry,
            capital,
            summaries: Summaries::since(since),
        }
    }

    pub const fn account(&self) -> &Account {
        &self.account
    }

    pub const fn book(&self) -> Book {
        self.book
    }

    /// The account whose capital judges its entries.
    pub const fn capital(&self) -> &AccountRef {
        &self.capital
    }

    /// As for the account: on an error it is gone. Every step goes through here, so none passes by
    /// the lowest equity since the last summary.
    pub fn step(self, input: Input, wiring: &mut Wiring) -> Result<(Self, Step), IdError> {
        let received = input.ts_ns;
        let (account, step) = self.account.step(input, wiring)?;
        let mut seat = Self { account, ..self };
        if step.records.iter().any(is_correction) {
            seat.summaries.is_corrected(received);
        }
        // Whatever changes what it has lost is in a record.
        if !step.records.is_empty() && !seat.summaries.is_empty() {
            let at_risk = seat.account.at_risk(wiring.fees);
            seat.summaries.follows(&at_risk);
        }
        Ok((seat, step))
    }

    /// Whether it carries the entries of this account in this book.
    pub(super) fn is_for(&self, account: &AccountRef, book: Book) -> bool {
        self.book == book && self.capital == *account
    }

    fn at_risk(&self, sources: &Sources) -> AtRisk {
        let account = self.account.named();
        self.account.at_risk(&|of| (sources.fees)(account, of))
    }
}

/// What the wiring lends to a judgement.
pub struct Sources<'a> {
    /// `InForce::for_entry`. `None`: a value is about to take effect there.
    pub in_force: &'a dyn Fn(VenueId, UnderlyingId) -> Option<Settings>,
    /// As in `Wiring`.
    pub series: &'a dyn Fn(&ContractId, NonZeroU32) -> Result<OptionSeries, Reason>,
    /// As in the `Wiring` of this account.
    pub fees: &'a dyn Fn(&AccountRef, UnderlyingId) -> Option<FeeSchedule>,
    /// What one of these would bring now, by the price sources of the hard stop (13 §4), and the
    /// last price of the underlying for delivered shares. `None` when no source has one.
    pub price: &'a dyn Fn(&AccountRef, &Holding) -> Option<Px>,
    /// The date in New York.
    pub day: &'a dyn Fn(TsNs) -> Option<SessionDate>,
    /// The best bid and the best ask of the whole market.
    pub nbbo: &'a dyn Fn(&ContractId) -> Option<(Px, Px)>,
    /// What keeps every entry in this contract from this account now: the kill switch or the
    /// safety state (16 §7).
    pub blocked: &'a dyn Fn(&AccountRef, &ContractId) -> Option<Reason>,
    /// Whether what the account holds is not known to agree with its broker. While nobody has
    /// compared the two, it is not.
    pub is_reconciling: &'a dyn Fn(&AccountRef) -> bool,
}

/// An entry that somebody wants.
#[derive(Debug)]
pub enum Asked {
    Strategy(Automated),
    /// The owner's ticket (30 §6).
    Manual {
        decision_id: DecisionId,
        config: ConfigVersion,
        ticket: Ticket,
    },
}

/// A proposal, with what is said about its strategy and its trade in the same configuration.
#[derive(Debug)]
pub struct Automated {
    pub proposal: TradeProposal,
    pub account: AccountRef,
    pub plan_epoch: u64,
    /// `lane.{lane}.per_trade_risk_pct`, in percent.
    pub risk_pct: Option<Pct>,
    /// `lane.{lane}.max_concurrent` in the version that is in force now.
    pub max_concurrent: u32,
    /// The hard stop of its shield for this trade (13 §4), as a share of the premium.
    pub hard_stop: Pct,
    pub plan_step: PlanStep,
    pub wealth_plan: WealthPlan,
}

/// One row of 30 §4.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub name: &'static str,
    /// What it compared. What nobody knows is absent, and then the row is not kept.
    pub values: Evidence,
    pub refusal: Option<Reason>,
}

/// What came out. Without an approval nothing is reserved and nothing goes out.
#[derive(Debug)]
#[must_use]
pub struct Judgement<'a, T> {
    /// Every row, whatever the ones before it gave.
    pub checks: Vec<Check>,
    /// For the Decision, in the order of 30 §2. Only the last one can have ended it.
    pub gates: Vec<Gated>,
    /// What an automated entry was sized by, for its receipt (REQ-CFG-009).
    pub resolved: BTreeMap<String, Resolved>,
    /// What of its size was not a whole contract, for the same receipt (REQ-CFG-010).
    pub adjustments: Vec<Adjustment>,
    pub approval: Option<Approval<'a, T>>,
}

/// It holds the accounts until it is handed over or dropped, so no other entry is judged while it
/// is there:
///
/// ```compile_fail,E0499
/// use trading::risk::Now;
/// use trading::risk::approve::{Asked, RiskAuthority, Seat, Sources};
/// use intellect_core::enums::Book;
///
/// fn two(
///     risk: &RiskAuthority,
///     [one, other]: [Asked; 2],
///     now: Now,
///     seats: &mut Vec<Seat>,
///     sources: &Sources,
/// ) {
///     let first = risk.judge(one, Book::Paper, now, seats, sources);
///     let second = risk.judge(other, Book::Paper, now, seats, sources);
///     drop(first);
/// }
/// ```
///
/// One after the other they are:
///
/// ```
/// use trading::risk::Now;
/// use trading::risk::approve::{Asked, RiskAuthority, Seat, Sources};
/// use intellect_core::enums::Book;
///
/// fn two(
///     risk: &RiskAuthority,
///     [one, other]: [Asked; 2],
///     now: Now,
///     seats: &mut Vec<Seat>,
///     sources: &Sources,
/// ) {
///     let first = risk.judge(one, Book::Paper, now, seats, sources);
///     drop(first);
///     let second = risk.judge(other, Book::Paper, now, seats, sources);
/// }
/// ```
#[derive(Debug)]
pub struct Approval<'a, T> {
    seats: &'a mut Vec<Seat>,
    /// The place of its account.
    at: usize,
    now: Now,
    approved: T,
}

impl<T> Approval<'_, T> {
    pub const fn approved(&self) -> &T {
        &self.approved
    }

    /// The account takes its place again. On an error it is gone.
    fn step(
        self,
        what: impl FnOnce(T) -> What,
        command: Option<OwnerCommand>,
        wiring: &mut Wiring,
    ) -> Result<Step, IdError> {
        let input = Input {
            ts_ns: self.now.ts_ns,
            mono_ns: self.now.mono_ns,
            command,
            what: what(self.approved),
        };
        let (seat, step) = self.seats.remove(self.at).step(input, wiring)?;
        self.seats.insert(self.at, seat);
        Ok(step)
    }
}

impl Approval<'_, ApprovedChange> {
    /// Gives it to its account, which holds the higher amount from the record of the change on. The
    /// account can still refuse it.
    pub fn hand_over(
        self,
        command: Option<OwnerCommand>,
        wiring: &mut Wiring,
    ) -> Result<Step, IdError> {
        self.step(What::Raise, command, wiring)
    }
}

impl Approval<'_, ApprovedIntent> {
    /// Why its account would not take it now. Nothing is reserved by the question.
    pub fn would_refuse(&self, reference: VenueContractRef, wiring: &mut Wiring) -> Option<Reason> {
        let (now, intent) = (self.now, self.approved.intent());
        let seat = self.seats.get(self.at)?;
        (seat.account).would_refuse(intent, reference, (now.ts_ns, now.mono_ns), wiring)
    }

    /// Gives it to its account, which reserves for it in the record of the order. The account can
    /// still refuse it.
    pub fn hand_over(
        self,
        reference: VenueContractRef,
        command: Option<OwnerCommand>,
        wiring: &mut Wiring,
    ) -> Result<Step, IdError> {
        let entry = |approved| What::Entry {
            approved: Box::new(approved),
            reference,
        };
        self.step(entry, command, wiring)
    }
}

/// The only one who sizes, reserves for and approves an entry. It keeps nothing itself: it asks the
/// accounts at each entry.
#[derive(Debug)]
pub struct RiskAuthority;

/// What an entry is judged by, as far as it is known.
#[derive(Default)]
struct Ground {
    /// The first thing that is missing.
    missing: Option<Reason>,
    /// The place of the account that the entry goes to.
    at: Option<usize>,
    multiplier: Option<Multiplier>,
    settings: Option<Settings>,
    equity: Option<Money>,
    risk_capital: Option<Money>,
    buying_power: Option<Money>,
    /// What of the buying power is taken already.
    taken: Option<Money>,
    /// The committed risk of the account and the book, without an order that is changed.
    committed: Option<Money>,
    /// Whether every account keeps to its risk capital.
    all_accounts: Option<Result<(), Over>>,
}

/// Which entry it is, whoever wants it.
pub(super) struct Subject {
    pub(super) account: AccountRef,
    pub(super) book: Book,
    pub(super) contract: ContractId,
    series_version: NonZeroU32,
    /// The trade of the order that is changed.
    pub(super) of: Option<TradeId>,
    /// The strategy that wants it, and how many trades that may have open at once.
    pub(super) strategy: Option<(StrategyId, u32)>,
}

impl RiskAuthority {
    /// The broker reports the money of an account. `received` is when that came in, and not when it
    /// is told here.
    pub fn hears(
        &self,
        summary: AccountSummary,
        received: Now,
        seats: &mut [Seat],
        sources: &Sources,
    ) {
        let mut seats = seats.iter_mut();
        if let Some(seat) = seats.find(|it| *it.account.named() == summary.account) {
            let at_risk = seat.at_risk(sources);
            seat.summaries.hears(summary, &at_risk, received);
        }
    }

    /// Judges an entry for this book.
    pub fn judge<'a>(
        &self,
        asked: Asked,
        book: Book,
        now: Now,
        seats: &'a mut Vec<Seat>,
        sources: &Sources,
    ) -> Judgement<'a, ApprovedIntent> {
        let (subject, limit) = asked.subject(book);
        let held = held(seats, sources);
        let ground = self.ground(&subject, now, &held, sources);
        let mut judgement = Judgement::new();
        let (entry, sized) = match asked {
            Asked::Strategy(own) => {
                let Some(sized) = ground.size(&own, limit, &mut judgement) else {
                    return judgement;
                };
                (own.sized(sized), Some(sized))
            }
            Asked::Manual {
                decision_id,
                config,
                ticket,
            } => {
                let entry = Entry::Manual {
                    decision_id,
                    config,
                    ticket,
                };
                (entry, None)
            }
        };
        let cost = ground.cost(limit, entry.qty());
        let rails = ground.rails(&subject, (entry.qty(), limit), now, &held, sources);
        let (bounds, rails) = judgement.pass_checks(ground.bounds(cost, sized), rails);
        if let Entry::Strategy {
            wealth_plan,
            plan_step,
            ..
        } = &entry
        {
            judgement.pass(|| without_a_plan(*wealth_plan, book, *plan_step));
        }
        let parts = (ground.at, ground.settings, ground.risk_capital, cost);
        if let (Some(at), Some(settings), Some(risk_capital), Some(cost)) = parts
            && !judgement.is_refused()
        {
            let reservation = [("reservation", money(Some(cost)))];
            judgement.pass(|| gated(Gate::Reservation, evidence(reservation), None));
            let intent = Intent {
                entry,
                book,
                risk_capital,
                bounds,
                rails,
                reservation: cost,
                expires_at: expires_at(now, &settings),
            };
            judgement.approval = Some(Approval {
                seats,
                at,
                now,
                approved: ApprovedIntent::passed(intent),
            });
        }
        judgement
    }

    /// Judges a change of the owner's entry that adds exposure, for the new total (30 §5). `None`
    /// for every other change: there is nothing to approve then, and the account says what becomes
    /// of it. It refuses each that would raise an automated entry.
    pub fn judge_change<'a>(
        &self,
        order_id: OrderId,
        qty: NonZeroU32,
        price: OrderPrice,
        now: Now,
        seats: &'a mut Vec<Seat>,
        sources: &Sources,
    ) -> Option<Judgement<'a, ApprovedChange>> {
        let mut entries = seats.iter();
        let (seat, entry) =
            entries.find_map(|seat| Some((seat, seat.account.manual_entry(order_id)?)))?;
        if !entry.is_raised_by(qty, price) {
            return None;
        }
        // While another change is open, either of the two can come into force. How far a limit is
        // from the market is asked of the new one alone.
        let (most, dearest) = entry.at_most(qty, price);
        let subject = Subject {
            account: seat.capital.clone(),
            book: seat.book,
            contract: entry.contract,
            series_version: entry.series_version,
            of: Some(entry.trade_id),
            strategy: None,
        };
        let (dearest, asked) = (limit_of(dearest), limit_of(price));
        let held = held(seats, sources);
        let ground = self.ground(&subject, now, &held, sources);
        let mut judgement = Judgement::new();
        let cost = ground.cost(dearest, most);
        let rails = ground.rails(&subject, (most, asked), now, &held, sources);
        judgement.pass_checks(ground.bounds(cost, None), rails);
        let parts = (ground.at, ground.settings, cost, asked);
        if let (Some(at), Some(settings), Some(cost), Some(limit)) = parts
            && !judgement.is_refused()
        {
            let change = Change {
                order_id,
                qty,
                limit,
                reservation: cost,
                expires_at: expires_at(now, &settings),
            };
            judgement.approval = Some(Approval {
                seats,
                at,
                now,
                approved: ApprovedChange::passed(change),
            });
        }
        Some(judgement)
    }

    fn ground(&self, subject: &Subject, now: Now, held: &[Held], sources: &Sources) -> Ground {
        let mut ground = Ground::default();
        let missing = self.find_out(&mut ground, subject, now, held, sources);
        ground.missing = missing.err();
        ground
    }

    /// Fills in what is known, and stops where something is missing.
    fn find_out(
        &self,
        ground: &mut Ground,
        subject: &Subject,
        now: Now,
        held: &[Held],
        sources: &Sources,
    ) -> Result<(), Reason> {
        let account = &subject.account;
        let series = (sources.series)(&subject.contract, subject.series_version)?;
        ground.multiplier = Some(series.multiplier);

        let capital = held.iter().find(|it| it.seat.account.named() == account);
        let capital = capital.ok_or_else(|| no_equity(subject))?;
        let mut all = held.iter().enumerate();
        let own = all.find(|(_, it)| it.seat.is_for(account, subject.book));
        let (at, own) = own.ok_or_else(|| {
            let is_dry = subject.book == Book::Dry;
            let venue = if is_dry {
                VenueId::Sim
            } else {
                account.venue()
            };
            not_ready(venue, "it has no account for such a trade")
        })?;
        ground.at = Some(at);
        // Asked in the step that reserves, so that no value takes effect between them.
        for venue in [own.seat.account.named().venue(), account.venue()] {
            let settings = (sources.in_force)(venue, series.underlying);
            let settings = settings
                .ok_or_else(|| not_ready(venue, "a changed setting is taking effect there"))?;
            ground.settings = Some(settings);
        }
        let settings = ground.settings.as_ref();
        let cap = settings.and_then(|it| it.risk_capital_cap);
        let others = own.at_risk.without(subject.of);
        let price = |of: &Holding| (sources.price)(own.seat.account.named(), of);
        ground.committed = committed(&others, &price);
        ground.all_accounts = Some(self.over(cap, held, sources).map_or(Ok(()), Err));

        for account in [own.seat.account.named(), account] {
            if (sources.is_reconciling)(account) {
                let state = "what the account holds does not agree with the broker yet";
                return Err(not_ready(account.venue(), state));
            }
        }
        let max_age = settings.and_then(|it| {
            let mut ages = it.venue_account_summary_max_age_s.iter();
            ages.find(|(venue, _)| *venue == account.venue())
        });
        let max_age = max_age.map(|(_, age)| *age);
        let heard = capital.seat.summaries.of(account, now, max_age)?;

        // Of what the simulator holds, the summary of the broker knows nothing.
        let untold = others.open.iter();
        let untold = untold.filter(|lot| heard.is_bought_since(lot));
        // What is short has cost nothing yet, and nobody can say what it will.
        let cost = untold.map(|lot| lot.paid.filter(|_| lot.qty.get() > 0));
        ground.taken = cost.fold(others.reserved(), plus);

        ground.equity = heard.equity(&capital.at_risk);
        let equity = ground.equity;
        let equity = equity.ok_or_else(|| not_ready(account.venue(), LOST_UNKNOWN))?;
        ground.buying_power = heard.buying_power(equity);
        ground.risk_capital = Some(size::risk_capital(equity, cap));
        Ok(())
    }
}

/// Whether the venue has changed or taken back something with it. The first report of an execution
/// can say that too, when the one before it never came.
fn is_correction(record: &Record) -> bool {
    let (Event::ExecutionConfirmed(now)
    | Event::ExecutionCorrected(ExecutionCorrected { now, .. })) = &record.event
    else {
        return false;
    };
    let key = match &now.fact {
        BrokerFact::Fill { execution, .. } | BrokerFact::Unmatched(execution) => &execution.key,
        BrokerFact::Expiry { report, .. } => &report.key,
    };
    key.correction_seq().get() > 1
}

pub(super) fn held<'a>(seats: &'a [Seat], sources: &Sources) -> Vec<Held<'a>> {
    let held = seats.iter().map(|seat| Held {
        seat,
        at_risk: seat.at_risk(sources),
    });
    held.collect()
}

impl Ground {
    fn cost(&self, limit: Option<Px>, qty: NonZeroU32) -> Option<Money> {
        size::cost(limit?, qty.get(), self.multiplier?)
    }

    /// `None`: the Decision has ended (30 §3).
    fn size<T>(
        &self,
        own: &Automated,
        limit: Option<Px>,
        judgement: &mut Judgement<T>,
    ) -> Option<(Size, NonZeroU32)> {
        let settings = self.settings.as_ref();
        let full = settings.map(|it| it.risk_size_on_full_premium);
        let fraction =
            settings.map(|it| size::risk_fraction(it.risk_per_trade_risk_pct, own.risk_pct));
        let cost = self.cost(limit, NonZeroU32::MIN);
        let loss_per_unit = match full {
            Some(true) => cost,
            Some(false) => cost.and_then(|cost| size::loss_per_unit(cost, own.hard_stop)),
            None => None,
        };
        let share = self.risk_capital.zip(fraction);
        let budget = share.and_then(|(capital, fraction)| size::budget(capital, fraction));
        let size = share.zip(loss_per_unit);
        let size = size.and_then(|((capital, share), loss)| Size::of(capital, share, loss));

        let ended = match (&self.missing, size) {
            (Some(missing), _) => Some(Outcome::Suppressed(missing.clone())),
            (None, None) => {
                let reason = over_budget("in one trade", loss_per_unit, budget);
                Some(Outcome::Suppressed(reason))
            }
            (None, Some(size)) if size.qty == 0 => {
                let reason = self.below_one(size, cost, own.plan_step);
                Some(Outcome::NoTrade(reason))
            }
            (None, Some(_)) => None,
        };
        let fraction = fraction.map(EvidenceValue::Percent);
        let qty = size.map(|size| EvidenceValue::Integer(size.qty.into()));
        let values = [
            ("equity", money(self.equity)),
            ("risk_capital", money(self.risk_capital)),
            ("risk_fraction", fraction.unwrap_or(EvidenceValue::Absent)),
            ("risk_budget", money(budget)),
            ("loss_per_unit", money(loss_per_unit)),
            ("qty_risk", qty.unwrap_or(EvidenceValue::Absent)),
        ];
        judgement.pass(|| gated(Gate::Sizing, evidence(values), ended));
        if judgement.is_refused() {
            return None;
        }
        let size = size?;
        judgement.resolved = self.resolved(own, size, full == Some(true));
        let rounded = size.before_rounding().map(|before| Adjustment {
            field: "qty".to_owned(),
            configured: SettingValue::Text(before),
            applied: SettingValue::Int(size.qty.into()),
            reason_code: ReasonCode::QtyRoundedDown,
        });
        judgement.adjustments.extend(rounded);
        Some((size, NonZeroU32::new(size.qty)?))
    }

    fn below_one(&self, size: Size, cost: Option<Money>, plan_step: PlanStep) -> Reason {
        // Only a played session says it (30 §3), and a backtest and a preview, which read no plan
        // either.
        let is_played = plan_step == PlanStep::NoPlanRead;
        let smallest = self.settings.as_ref().zip(cost).filter(|_| is_played);
        let smallest = smallest.and_then(|(settings, cost)| {
            size::smallest_capital(
                (cost, size.loss_per_unit),
                size.risk_fraction,
                settings.risk_max_position_cost_pct,
                settings.risk_capital_cap,
            )
        });
        let text = |text: &str| EvidenceValue::Text(text.to_owned());
        let evidence = [
            ("budget", money(Some(size.budget))),
            ("loss_per_unit", money(Some(size.loss_per_unit))),
            ("qty_risk", EvidenceValue::Integer(size.qty.into())),
            ("qty_plan", text("not judged")),
            ("decided_by", text("the risk settings")),
            ("smallest_capital", money(smallest)),
        ];
        Reason::new(ReasonCode::SizeBelowOneContract, evidence)
    }

    fn resolved(&self, own: &Automated, size: Size, full: bool) -> BTreeMap<String, Resolved> {
        let settings = self.settings.as_ref();
        let is_capped = self.risk_capital != self.equity && self.risk_capital.is_some();
        let is_lowered = settings
            .zip(own.risk_pct)
            .is_some_and(|(all, own)| own < all.risk_per_trade_risk_pct);
        let lane = &own.proposal.strategy.id;
        let of_the_lane = format!("lane.{lane}.per_trade_risk_pct");
        let or = |is: bool, one: &str, other: &str| (if is { one } else { other }).to_owned();
        let capital = self
            .risk_capital
            .map_or(SettingValue::Unset, SettingValue::Money);
        [
            (
                "risk_capital",
                capital,
                or(is_capped, "risk.capital_cap", "account equity"),
            ),
            (
                "risk_fraction",
                SettingValue::Pct(size.risk_fraction),
                or(is_lowered, &of_the_lane, "risk.per_trade_risk_pct"),
            ),
            (
                "loss_per_unit",
                SettingValue::Money(size.loss_per_unit),
                or(full, "risk.size_on_full_premium", "hard stop"),
            ),
        ]
        .map(|(name, value, source)| (name.to_owned(), Resolved { value, source }))
        .into()
    }

    /// The bounds of 30 §4. An owner's order has none on the risk of one trade. What stands first
    /// for it is its capital, which an automated entry has shown when it was sized.
    fn bounds(&self, cost: Option<Money>, size: Option<(Size, NonZeroU32)>) -> Vec<Check> {
        let first = size.map_or_else(
            || Check {
                name: "risk_capital",
                values: evidence([
                    ("equity", money(self.equity)),
                    ("risk_capital", money(self.risk_capital)),
                ]),
                refusal: self.missing.clone(),
            },
            |(size, qty)| {
                let needed = size.loss_per_unit.micros().checked_mul(qty.get().into());
                let needed = needed.map(|it| Money::from_micros(it, CurrencyCode::Usd));
                at_most(
                    "risk_budget",
                    ("risk_needed", needed),
                    ("risk_budget", Some(size.budget)),
                    |needed, room| over_budget("in one trade", needed, room),
                )
            },
        );
        let settings = self.settings.as_ref();
        let allowed = settings
            .zip(self.risk_capital)
            .and_then(|(settings, capital)| {
                size::cost_bound(capital, settings.risk_max_position_cost_pct)
            });
        let position_cost = at_most(
            "position_cost",
            ("position_cost", cost),
            ("position_cost_allowed", allowed),
            |cost, allowed| {
                let evidence = [("cost", money(cost)), ("allowed", money(allowed))];
                Reason::new(ReasonCode::PositionCostExceeded, evidence)
            },
        );
        let buying_power = at_most(
            "buying_power",
            ("buying_power_needed", plus(self.taken, cost)),
            ("buying_power", self.buying_power),
            |needed, buying_power| {
                let evidence = [
                    ("needed", money(needed)),
                    ("buying_power", money(buying_power)),
                ];
                Reason::new(ReasonCode::InsufficientBuyingPower, evidence)
            },
        );
        let room = self.risk_capital.zip(self.committed);
        let room = room.and_then(|(capital, committed)| capital.checked_sub(committed).ok());
        let mut committed_risk = at_most(
            "committed_risk",
            ("committed_risk_needed", cost),
            ("committed_risk_room", room),
            |needed, room| {
                let scope = "on this account beside what is open and ordered";
                over_budget(scope, needed, room)
            },
        );
        let committed = ("committed_risk".to_owned(), money(self.committed));
        committed_risk.values.extend([committed]);
        let all_accounts = self.all_accounts();
        vec![
            first,
            position_cost,
            buying_power,
            all_accounts,
            committed_risk,
        ]
    }

    /// An account that has more at risk than its capital keeps every entry from all of them
    /// (30 §5).
    fn all_accounts(&self) -> Check {
        let (by, refusal) = match &self.all_accounts {
            Some(Ok(())) => (Some(Money::from_micros(0, CurrencyCode::Usd)), None),
            Some(Err(over)) => (over.by, Some(over.reason.clone())),
            None => (None, self.missing.clone()),
        };
        Check {
            name: "committed_over_capital",
            values: evidence([("committed_over_capital", money(by))]),
            refusal,
        }
    }

    /// The rails of 30 §4. Without the settings nobody knows a limit, so none is kept.
    fn rails(
        &self,
        entry: &Subject,
        (qty, limit): (NonZeroU32, Option<Px>),
        now: Now,
        held: &[Held],
        sources: &Sources,
    ) -> Vec<Check> {
        let Some(settings) = &self.settings else {
            return self
                .missing
                .as_ref()
                .map(rails::unknown)
                .unwrap_or_default();
        };
        let rails = Rails {
            entry,
            qty,
            limit,
            settings,
            now,
            held,
            sources,
        };
        rails.judge()
    }
}

impl<T> Judgement<'_, T> {
    const fn new() -> Self {
        Self {
            checks: Vec::new(),
            gates: Vec::new(),
            resolved: BTreeMap::new(),
            adjustments: Vec::new(),
            approval: None,
        }
    }

    fn is_refused(&self) -> bool {
        self.gates.last().is_some_and(|gate| gate.ended.is_some())
    }

    /// The next gate, when none before it has ended the Decision.
    fn pass(&mut self, gate: impl FnOnce() -> Gated) {
        if !self.is_refused() {
            self.gates.push(gate());
        }
    }

    /// Gives what the bounds compared, and what the rails did. The first row that is not kept gives
    /// the reason, and every row its values.
    fn pass_checks(&mut self, bounds: Vec<Check>, rails: Vec<Check>) -> (Evidence, Evidence) {
        let values = |checks: &[Check]| -> Evidence {
            let values = checks.iter().flat_map(|check| check.values.clone());
            values.collect()
        };
        let ended = |checks: &[Check]| {
            let refusal = checks.iter().find_map(|check| check.refusal.clone());
            refusal.map(Outcome::Suppressed)
        };
        let of_the_bounds = values(&bounds);
        let of_the_rails = values(&rails);
        let mut recorded = of_the_bounds.clone();
        let is_over = ended(&bounds);
        if is_over.is_some() {
            // The rails have no gate of their own then.
            recorded.extend(of_the_rails.clone());
        }
        self.pass(|| gated(Gate::Bounds, recorded, is_over));
        self.pass(|| gated(Gate::RiskRails, of_the_rails.clone(), ended(&rails)));
        self.checks = bounds;
        self.checks.extend(rails);
        (of_the_bounds, of_the_rails)
    }
}

impl Asked {
    fn subject(&self, book: Book) -> (Subject, Option<Px>) {
        let (account, contract, series_version, limit) = match self {
            Self::Strategy(own) => (
                &own.account,
                &own.proposal.contract,
                own.proposal.series_version,
                Some(own.proposal.entry.limit),
            ),
            Self::Manual { ticket, .. } => (
                &ticket.account,
                &ticket.contract,
                ticket.series_version,
                limit_of(ticket.price),
            ),
        };
        let strategy = match self {
            Self::Strategy(own) => Some((own.proposal.strategy.id.clone(), own.max_concurrent)),
            Self::Manual { .. } => None,
        };
        let subject = Subject {
            account: account.clone(),
            book,
            contract: contract.clone(),
            series_version,
            of: None,
            strategy,
        };
        (subject, limit)
    }
}

impl Automated {
    /// The same, unchanged, with its size.
    fn sized(self, (size, qty): (Size, NonZeroU32)) -> Entry {
        Entry::Strategy {
            proposal: self.proposal,
            account: self.account,
            plan_epoch: self.plan_epoch,
            qty,
            risk_fraction: size.risk_fraction,
            loss_per_unit: size.loss_per_unit,
            plan_step: self.plan_step,
            wealth_plan: self.wealth_plan,
        }
    }
}

/// The reason when the price of an order is more than one tick away from the one that it was sized
/// with. The approval is void then, and the proposal is sized again (30 §3).
pub fn void(sized_at: Px, now: Px, ticks: &TickGrid) -> Option<Reason> {
    let cause = EvidenceValue::Text("PRICE_MOVED".to_owned());
    let has_moved = size::has_moved(sized_at, now, ticks);
    has_moved.then(|| Reason::new(ReasonCode::IntentVoid, [("cause", cause)]))
}

fn expires_at(now: Now, settings: &Settings) -> TsNs {
    let good_for = i64::try_from(settings.risk_intent_ttl_ms.as_nanos()).unwrap_or(0);
    TsNs(now.ts_ns.0.saturating_add(good_for))
}

const fn limit_of(price: OrderPrice) -> Option<Px> {
    match price {
        OrderPrice::Limit(limit) => Some(limit),
        OrderPrice::Market => None,
    }
}

/// A row that is kept when both amounts are known and the first is not above the second.
fn at_most(
    name: &'static str,
    (needed_name, needed): (&str, Option<Money>),
    (room_name, room): (&str, Option<Money>),
    refuse: impl FnOnce(Option<Money>, Option<Money>) -> Reason,
) -> Check {
    let both = needed.zip(room);
    let is_kept = both.is_some_and(|(needed, room)| needed.micros() <= room.micros());
    Check {
        name,
        values: evidence([(needed_name, money(needed)), (room_name, money(room))]),
        refusal: (!is_kept).then(|| refuse(needed, room)),
    }
}

pub(super) fn plus(sum: Option<Money>, part: Option<Money>) -> Option<Money> {
    sum?.checked_add(part?).ok()
}

fn over_budget(scope: &str, needed: Option<Money>, room: Option<Money>) -> Reason {
    let evidence = [
        ("scope", EvidenceValue::Text(scope.to_owned())),
        ("needed", money(needed)),
        ("room", money(room)),
    ];
    Reason::new(ReasonCode::RiskBudgetExceeded, evidence)
}

fn no_equity(subject: &Subject) -> Reason {
    let environment = subject.account.environment().to_string();
    let instrument = subject.contract.underlying().to_string();
    let evidence = [
        ("instrument", EvidenceValue::Text(instrument)),
        ("environment", EvidenceValue::Text(environment)),
    ];
    Reason::new(ReasonCode::NoEquity, evidence)
}

pub(super) fn money(amount: Option<Money>) -> EvidenceValue {
    amount.map_or(EvidenceValue::Absent, EvidenceValue::Money)
}

pub(super) fn evidence<const N: usize>(values: [(&str, EvidenceValue); N]) -> Evidence {
    values.map(|(name, value)| (name.to_owned(), value)).into()
}

fn gated(gate: Gate, values: Evidence, ended: Option<Outcome>) -> Gated {
    let verdict = if ended.is_none() {
        Verdict::Pass
    } else {
        Verdict::Fail
    };
    Gated {
        record: GateRecord {
            gate,
            verdict,
            values,
            conditions: Vec::new(),
        },
        ended,
    }
}

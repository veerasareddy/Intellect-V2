//! The orders that the owner enters (30 §6): the check of a ticket, its order, and what the owner
//! does with an order that is there. The RiskAuthority and the account judge a ticket as they judge a
//! proposal. The check and the order go the same way, so what the owner was shown is what is asked
//! again.

use super::entry::{By, Terms, age, gated};
use super::inbox::Request;
use super::trace::stamp;
use super::{Core, Fault, Stopped, ToCore, World, halted, wired};
use crate::config_authority::EffectiveConfig;
use crate::mode_controller::Action;
use crate::trades::shown_quote;
use api::types::text::Text;
use api::types::trading::{
    CheckName, CheckResult, OrderRoute, Preflight, PreflightCheck, TicketSummary,
};
use intellect_core::contract::{ContractId, OptionSeries, VenueContractRef};
use intellect_core::enums::{Book, Environment};
use intellect_core::event::{Event, Record};
use intellect_core::id::{DecisionId, EventId, OrderId, TradeId, canonical_text};
use intellect_core::market_types::{Quote, Unqualified};
use intellect_core::num::{Money, Pct, Px};
use intellect_core::reason::{Evidence, EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::{AccountRef, InstrumentId, VenueId};
use intellect_core::signal_types::{
    ConfigReceipt, Decision, Gate, Judged, OrderPrice, Outcome, Stage, Target, TargetSource, Ticket,
};
use intellect_core::time::TsNs;
use intellect_core::trading_types::{CancelCause, OrderPurpose};
use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;
use trading::account::{OwnerCommand, Refusal, Step, What, above, not_ready};
use trading::risk::approve::{Asked, Check, RiskAuthority, Seat};
use trading::risk::{Now, budget_of_one_trade, cost};
use trading::signal::scan::Gated;
use trading::signal::select::{entry_market, not_qualified};

/// 05 §5, for an entry of the owner.
const WHEN_IT_OPENS: &str = "Place the order again when it opens, if you still want it";

/// What a ticket orders. It always buys: a sale is ordered on its position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Order {
    pub account: AccountRef,
    pub contract: ContractId,
    pub qty: NonZeroU32,
    pub price: OrderPrice,
    /// `None`: the owner turned the target off.
    pub target: Option<Pct>,
}

/// By which right a ticket is sent (19 §4).
#[derive(Clone, Debug)]
pub(crate) enum Consent {
    /// The owner was shown the checks and has confirmed them.
    Token(String),
    /// The owner wants to be asked nothing. It skips no check.
    Quick,
}

impl Consent {
    /// As the Decision has it. `orders.trace` reads there whether a page has shown the quote.
    const fn name(&self) -> &'static str {
        match self {
            Self::Token(_) => "TOKEN",
            Self::Quick => "QUICK",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placed {
    pub trade_id: TradeId,
    pub order_id: OrderId,
}

/// The checks that the owner was shown and has not used. They are in memory alone, so none is left
/// after a restart.
#[derive(Default)]
pub(super) struct Tokens(BTreeMap<String, Shown>);

/// What a token stands for (REQ-API-006).
struct Shown {
    order: Order,
    prices: [Option<Px>; 2],
    /// Each version of the settings and each value that takes effect makes another one.
    config: Arc<EffectiveConfig>,
    modes: u64,
    at: Now,
    good_for: Duration,
}

impl Shown {
    /// The field that is not as it was shown, and what that is in words.
    fn against(
        &self,
        order: &Order,
        prices: [Option<Px>; 2],
        world: &World,
        now: Now,
    ) -> Option<Reason> {
        let good_for = i64::try_from(self.good_for.as_nanos()).unwrap_or(0);
        // A clock that was set back says nothing about the age.
        let is_good = age(self.at, now).is_ok_and(|age| age < good_for);
        let own = &self.order;
        let rows = [
            (
                is_good,
                "expires_ts_ns",
                "too much time has passed since the check",
            ),
            (
                own.account == order.account,
                "account",
                "it names another account than the check",
            ),
            (
                own.contract == order.contract,
                "contract",
                "it names another contract than the check",
            ),
            (
                own.qty == order.qty,
                "qty",
                "its quantity is not the one that was checked",
            ),
            (
                own.price == order.price,
                "limit_px",
                "its price is not the one that was checked",
            ),
            (
                own.target == order.target,
                "target",
                "its target is not the one that was checked",
            ),
            (
                self.modes == world.modes.version(),
                "mode",
                "a mode or the route of your orders has changed since the check",
            ),
            (
                Arc::ptr_eq(&self.config, &world.in_force.now()),
                "config",
                "the settings have changed since the check",
            ),
            (
                self.prices == prices,
                "quote",
                "the quote has changed since the check",
            ),
        ];
        let changed = rows.into_iter().find(|(is_same, ..)| !is_same);
        changed.map(|(_, field, cause)| not_as_shown(field, cause))
    }
}

fn not_as_shown(field: &str, cause: &str) -> Reason {
    let evidence = [("field", field), ("cause", cause)];
    let evidence = evidence.map(|(name, text)| (name, EvidenceValue::Text(text.to_owned())));
    Reason::new(ReasonCode::PreflightTokenInvalid, evidence)
}

fn invalid(field: &str, problem: String) -> Reason {
    let evidence = [
        ("field", EvidenceValue::Text(field.to_owned())),
        ("problem", EvidenceValue::Text(problem)),
    ];
    Reason::new(ReasonCode::InvalidShape, evidence)
}

fn busy(operation: &str) -> Reason {
    let operation = EvidenceValue::Text(operation.to_owned());
    Reason::new(ReasonCode::JournalBusy, [("operation", operation)])
}

/// A market order names no price, so nobody can say what it costs at most (30 §6).
fn no_limit() -> Reason {
    let unknown = [
        ("cost", EvidenceValue::Absent),
        ("allowed", EvidenceValue::Absent),
    ];
    Reason::new(ReasonCode::PositionCostExceeded, unknown)
}

const fn limit_of(price: OrderPrice) -> Option<Px> {
    match price {
        OrderPrice::Limit(limit) => Some(limit),
        OrderPrice::Market => None,
    }
}

/// The reason when nothing can be ordered at this price.
fn off_the_grid(price: Px, series: &OptionSeries) -> Option<Reason> {
    let ticks = &series.tick_grid;
    let is_there = price.micros() > 0 && ticks.down(price) == Some(price);
    (!is_there).then(|| {
        let beside = [ticks.down(price), ticks.up(price)].into_iter().flatten();
        let beside: Vec<_> = beside
            .filter(|it| it.micros() > 0)
            .map(|it| it.to_string())
            .collect();
        let beside = beside.join(" and ");
        invalid(
            "limit_px",
            format!("no order can have this price. The nearest that can be ordered: {beside}"),
        )
    })
}

fn prices_of(quote: &Quote) -> [Option<Px>; 2] {
    [quote.bid, quote.ask].map(|side| side.map(|side| side.value.price))
}

/// One check of a ticket, before it has its place among those of the page.
struct Row {
    name: CheckName,
    values: Evidence,
    refusal: Option<Reason>,
}

/// What came of a ticket.
struct Tried {
    decision_id: DecisionId,
    rows: Vec<Row>,
    gates: Vec<Gated>,
    /// What the account made of it. Empty when it was only asked.
    step: Step,
    terms: Option<Box<Terms>>,
    ticket: Ticket,
    book: Book,
    receipt: ConfigReceipt,
    series: OptionSeries,
    risk_capital: Option<Money>,
}

impl Tried {
    fn refusal(&self) -> Option<&Reason> {
        self.gates
            .iter()
            .find_map(|gate| match gate.ended.as_ref()? {
                Outcome::Suppressed(reason) => Some(reason),
                _ => None,
            })
    }

    /// The gates up to the one that has ended it (12 §5).
    fn decision(&mut self, now: Now) -> Decision {
        let refusal = self.refusal().cloned();
        let stages = [Stage::Approved, Stage::OrderBuilt].into_iter();
        let is_approved = refusal.is_none();
        let stages = stages.filter(|_| is_approved);
        let last = self.gates.iter().position(|gate| gate.ended.is_some());
        let judged = last.map_or(self.gates.len(), |last| last.saturating_add(1));
        let gates = self.gates.drain(..).take(judged);
        Decision {
            decision_id: self.decision_id,
            plan_epoch: None,
            book: self.book,
            judged: Judged::Manual(Box::new(self.ticket.clone())),
            gates: gates.map(|gate| gate.record).collect(),
            vog: None,
            receipt: is_approved.then(|| self.receipt.clone()),
            outcome: refusal.map_or(Outcome::Approved, Outcome::Suppressed),
            trace: stages.map(|stage| stamp(stage, now.mono_ns)).collect(),
            strike: None,
        }
    }
}

impl ToCore {
    /// `orders.preflight`. It changes nothing but the token.
    pub(crate) fn check(&self, order: Order) -> Result<Result<Box<Preflight>, Reason>, Stopped> {
        self.ask(|answer| Request::Check { order, answer })
    }

    /// `orders.place`.
    pub(crate) fn place(
        &self,
        command: OwnerCommand,
        order: Order,
        consent: Consent,
    ) -> Result<Result<Placed, Reason>, Stopped> {
        self.ask(|answer| Request::Place {
            command,
            order,
            consent,
            answer,
        })
    }

    /// `orders.modify`. What is `None` stays as it is.
    pub(crate) fn modify(
        &self,
        command: OwnerCommand,
        order_id: OrderId,
        (price, qty): (Option<Px>, Option<NonZeroU32>),
    ) -> Result<Result<(), Refusal>, Stopped> {
        self.ask(|answer| Request::Modify {
            command,
            order_id,
            terms: (price, qty),
            answer,
        })
    }

    /// `orders.cancel_all`.
    pub(crate) fn cancel_all(&self, command: OwnerCommand) -> Result<Result<(), Refusal>, Stopped> {
        self.ask(|answer| Request::CancelAll { command, answer })
    }
}

impl Core {
    /// `is_read`: the venue has nothing more to say. While it has, a fill can be among it, and no
    /// entry is judged before that is booked.
    pub(super) fn check(
        &mut self,
        order: &Order,
        is_read: bool,
    ) -> Result<Result<Box<Preflight>, Reason>, Fault> {
        let OrderPrice::Limit(limit) = order.price else {
            return Ok(Err(no_limit()));
        };
        let tried = match self.judge_ticket(order, None, is_read)? {
            Ok(tried) => tried,
            Err(reason) => return Ok(Err(reason)),
        };
        let now = self.now();
        let one = cost(limit, 1, tried.series.multiplier);
        let all = cost(limit, order.qty.get(), tried.series.multiplier);
        let (Some(one), Some(all), Some(tick)) = (one, all, tried.series.tick_grid.tick(limit))
        else {
            let problem = "it has to be more than zero, and nothing can cost that much".to_owned();
            return Ok(Err(invalid("limit_px", problem)));
        };
        let world = &self.world;
        let config = world.in_force.now();
        let good_for = config.settings().manual_preflight_token_ttl_s;
        let target = order.target.and_then(|pct| above(limit, pct));
        let target = target.and_then(|exact| tried.series.tick_grid.up(exact));
        let gain = target.and_then(|target| {
            let sold = cost(target, order.qty.get(), tried.series.multiplier)?;
            sold.checked_sub(all).ok()
        });
        let per_trade = config.settings().risk_per_trade_risk_pct;
        let budget = tried.risk_capital;
        let budget = budget.and_then(|capital| budget_of_one_trade(capital, per_trade));
        let quote = tried.ticket.market.quote;

        let token = EventId::draw(&mut *self.ids, now.ts_ns)?;
        let token = format!("pf_{}", canonical_text(token.as_bytes()));
        let shown = Shown {
            order: order.clone(),
            prices: prices_of(&quote),
            config,
            modes: world.modes.version(),
            at: now,
            good_for,
        };
        let tokens = &mut self.tokens.0;
        let is_young = |shown: &Shown| {
            let age = age(shown.at, now).ok();
            age.and_then(|age| u128::try_from(age).ok())
                .is_some_and(|age| age < shown.good_for.as_nanos())
        };
        tokens.retain(|_, shown| is_young(shown));
        tokens.insert(token.clone(), shown);
        let ns = i64::try_from(good_for.as_nanos()).unwrap_or(0);
        Ok(Ok(Box::new(Preflight {
            token,
            expires_ts_ns: TsNs(now.ts_ns.0.saturating_add(ns)),
            can_submit: tried.refusal().is_none(),
            checks: in_their_order(tried.rows),
            route: route_of(tried.book, &order.account),
            warnings: Vec::new(),
            summary: TicketSummary {
                cost: all.into(),
                one_contract: one.into(),
                max_loss: all.into(),
                target_px: target.map(Text),
                target_gain: gain.map(Into::into),
                risk_budget: budget.map(Into::into),
            },
            quote: shown_quote(quote, now.ts_ns),
            tick: Text(tick),
        })))
    }

    /// The token is good for one try, whatever comes of it. A ticket that was judged has a Decision,
    /// also when it was refused.
    pub(super) fn place(
        &mut self,
        command: OwnerCommand,
        order: &Order,
        consent: Consent,
        is_read: bool,
    ) -> Result<Result<Placed, Reason>, Fault> {
        let changed = match &consent {
            Consent::Token(token) => match self.tokens.0.remove(token) {
                None => Some(not_as_shown(
                    "token",
                    "no check is waiting for it, or it was sent before",
                )),
                Some(shown) => {
                    let prices = prices_of(&self.world.last_quote(&order.contract));
                    shown.against(order, prices, &self.world, self.now())
                }
            },
            // Every live order is confirmed (REQ-UI-019), whatever the page has asked for.
            Consent::Quick => (order.account.environment() == Environment::Live).then(|| {
                let cause = "an order on a live account needs its check first";
                not_as_shown("token", cause)
            }),
        };
        if let Some(reason) = changed {
            return Ok(Err(reason));
        }
        if let Some(reason) = self.cannot_record() {
            return Ok(Err(reason));
        }
        let asked = Some((command, consent.name()));
        let mut tried = match self.judge_ticket(order, asked, is_read)? {
            Ok(tried) => tried,
            Err(reason) => return Ok(Err(reason)),
        };
        let now = self.now();
        let refusal = tried.refusal().cloned();
        let mut step = std::mem::take(&mut tried.step);
        let placed = step.records.iter().find_map(|record| match &record.event {
            Event::OrderCreated(it) if it.purpose == OrderPurpose::Entry => Some(Placed {
                trade_id: it.trade_id,
                order_id: it.order_id,
            }),
            _ => None,
        });
        let terms = tried.terms.take();
        let decision = tried.decision(now);
        let mut record = self.record_of(&decision, now)?;
        if refusal.is_some() {
            // Nothing else is in the journal that has the key of the command.
            record = Record {
                causation_id: Some(command.id.into()),
                idempotency_key: command.key,
                ..record
            };
        }
        step.records.insert(0, record);
        self.keep(step, terms);
        Ok(match (refusal, placed) {
            (Some(reason), _) => Err(reason),
            (None, Some(placed)) => Ok(placed),
            (None, None) => return Err(Fault::NotKnown),
        })
    }

    /// Why nothing new can be written now.
    fn cannot_record(&self) -> Option<Reason> {
        if self.has_failed {
            return Some(halted());
        }
        (!self.can_record()).then(|| busy("orders.place"))
    }

    /// `Err`: there is not enough to judge it by. With a command and the name of its consent the
    /// account gets it, and without them it only says whether it would take it.
    fn judge_ticket(
        &mut self,
        order: &Order,
        asked_by: Option<(OwnerCommand, &str)>,
        is_read: bool,
    ) -> Result<Result<Tried, Reason>, Fault> {
        let now = self.now();
        let cannot_record = self.cannot_record();
        let (book, environment) = self.world.modes.manual_book();
        let contract = &order.contract;
        let series = match self.world.registry.for_order(contract) {
            Ok(series) => series,
            Err(refusal) => return Ok(Err(refusal.reason())),
        };
        let market = Arc::clone(&self.world.market);
        let instrument = InstrumentId::from(contract.underlying());
        let mut states = market.instruments.iter();
        let Some(state) = states.find(|it| it.instrument == instrument) else {
            return Ok(Err(not_qualified(contract, Unqualified::Warming)));
        };
        let shown = self.world.shown.get(contract);
        let ticket = Ticket {
            account: order.account.clone(),
            contract: contract.clone(),
            series_version: series.series_version,
            qty: order.qty,
            price: order.price,
            target: order.target.map(|pct| Target {
                pct,
                source: TargetSource::Ticket,
            }),
            // The plans come with M6.
            wealth_plan: None,
            market: entry_market(&market, state, shown.map(|(state, _)| &**state)),
        };
        let config = self.world.in_force.now();
        // The step in which the account takes the entry already asks for its ladder and its shield.
        let version = config.version();
        (self.world.values).keep(version.number, config.settings());

        let decision_id = DecisionId::draw(&mut *self.ids, now.ts_ns)?;
        let asked = Asked::Manual {
            decision_id,
            config: version,
            ticket: ticket.clone(),
        };
        let records = (self.can_record(), self.has_failed);
        let (world, seats) = (&self.world, &mut self.seats);
        let judged = world.lend(Action::ManualEntry, |sources| {
            RiskAuthority.judge(asked, book, now, seats, sources)
        });

        let closed = world.session(contract.underlying(), now.ts_ns).err();
        let closed = closed.map(|it| it.reason(contract.underlying(), WHEN_IT_OPENS));
        let limit = limit_of(order.price);
        let off_the_grid = limit.and_then(|limit| off_the_grid(limit, &series));
        let quote = world.quote(contract, now).err();
        let mode = world.modes.permits(Action::ManualEntry).err();
        let away = if order.account.environment() == environment {
            world.is_away(is_read)
        } else {
            let state = format!("the app is in the {environment} environment now");
            Some(not_ready(order.account.venue(), &state))
        };
        let mut away = cannot_record.or(away);

        let mut rows = rows_of(judged.checks);
        let price = |it: Option<Px>| it.map_or(EvidenceValue::Absent, EvidenceValue::Price);
        let [bid, ask] = prices_of(&ticket.market.quote);
        let quoted = [("bid", price(bid)), ("ask", price(ask))];
        let step_of = [
            ("limit", price(limit)),
            (
                "tick",
                price(limit.and_then(|it| series.tick_grid.tick(it))),
            ),
        ];
        let mut gates = vec![gated(Gate::SessionWindow, [], closed.clone())];
        gates.extend(judged.gates);
        gates.extend([
            gated(Gate::Mode, [], mode),
            gated(Gate::QuoteQualified, quoted.clone(), quote.clone()),
            gated(Gate::PriceBand, step_of.clone(), off_the_grid.clone()),
        ]);
        let row = |name, values: &[(&str, EvidenceValue)], refusal| Row {
            name,
            values: values
                .iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone()))
                .collect(),
            refusal,
        };
        rows.extend([
            row(CheckName::SessionOpen, &[], closed),
            row(CheckName::FeedFresh, &quoted, quote),
            row(CheckName::TickGrid, &step_of, off_the_grid),
        ]);

        let mut step = Step::default();
        let mut terms = None;
        let is_refused = gates.iter().any(|gate| gate.ended.is_some());
        if let Some(approval) = judged.approval.filter(|_| !is_refused && away.is_none()) {
            let venue_id = world.venue;
            let named = contract.to_string();
            let reference = VenueContractRef::new(venue_id, &named, series.series_version);
            let (ids, venue) = (&mut *self.ids, &mut *self.venue);
            away = match (reference, asked_by) {
                (Err(_), _) => Some(not_ready(venue_id, "it cannot take this entry")),
                (Ok(reference), None) => wired(world, ids, venue, records, |wiring| {
                    approval.would_refuse(reference, wiring)
                }),
                (Ok(reference), Some((command, _))) => {
                    step = wired(world, ids, venue, records, |wiring| {
                        approval.hand_over(reference, Some(command), wiring)
                    })?;
                    step.refused.take().map(|refused| match refused {
                        Refusal::Because(reason) => reason,
                        _ => not_ready(venue_id, "its account did not take the entry"),
                    })
                }
            };
            terms = limit.map(|limit| {
                Box::new(Terms {
                    approved: now,
                    contract: contract.clone(),
                    capital: order.account.clone(),
                    book,
                    by: By::Owner { limit },
                })
            });
        }
        rows.push(session_or_venue(away.clone()));
        let venue = EvidenceValue::Text(world.venue.to_string());
        let consent = asked_by.map_or(EvidenceValue::Absent, |(_, consent)| {
            EvidenceValue::Text(consent.to_owned())
        });
        gates.extend([
            gated(Gate::VenueReady, [("venue", venue)], away),
            // It is handed over in the moment of its approval. The release asks that again.
            gated(Gate::IntentValid, [("consent", consent)], None),
        ]);
        let risk_capital = rows.iter().find_map(|row| match row.values.get(CAPITAL) {
            Some(EvidenceValue::Money(capital)) => Some(*capital),
            _ => None,
        });
        Ok(Ok(Tried {
            decision_id,
            rows,
            gates,
            step,
            terms,
            ticket,
            book,
            receipt: ConfigReceipt {
                config: version,
                resolved: judged.resolved,
                waiting: config.waiting().to_vec(),
                adjustments: judged.adjustments,
            },
            series,
            risk_capital,
        }))
    }

    /// Only a change of an entry that adds exposure is judged. What becomes of every other one, the
    /// account says (30 §5, 13 §5c point 8).
    ///
    /// The emergency log takes no change of an entry and no new target of the owner (10 §2). So
    /// without a journal the first is refused. The second counts in memory, and a restart before the
    /// Resume forgets it: "not confirmed".
    pub(super) fn modify(
        &mut self,
        command: OwnerCommand,
        order_id: OrderId,
        (price, qty): (Option<Px>, Option<NonZeroU32>),
        is_read: bool,
    ) -> Result<Result<(), Refusal>, Fault> {
        if self.has_failed && !self.can_record() {
            return Ok(Err(Refusal::Because(halted())));
        }
        let mut seats = self.seats.iter();
        let found = seats.find_map(|seat| Some((seat.account(), seat.account().order(order_id)?)));
        let Some((account, order)) = found else {
            return Ok(Err(Refusal::NoOpenOrder(order_id)));
        };
        let (named, created) = (account.named().clone(), order.created().clone());
        if created.purpose != OrderPurpose::Entry {
            if qty.is_some() {
                // It is always for all that is open (13 §5c).
                let problem = "only the price of a sell can be changed".to_owned();
                return Ok(Err(Refusal::Because(invalid("qty", problem))));
            }
            let what = What::Change {
                order_id,
                qty: order.terms().qty,
                price: price.map_or(order.terms().price, OrderPrice::Limit),
            };
            let refused = self.does(&named, what, command)?;
            let is_target = matches!(created.purpose, OrderPurpose::Protect(_));
            let is_unconfirmed = self.has_failed && is_target;
            let refused = refused.or(is_unconfirmed.then(|| Refusal::Because(halted())));
            return Ok(refused.map_or(Ok(()), Err));
        }
        if self.has_failed {
            return Ok(Err(Refusal::Because(halted())));
        }
        let qty = qty.unwrap_or(order.terms().qty);
        let price = price.map_or(order.terms().price, OrderPrice::Limit);
        let contract = &created.contract;
        let series = (self.world).series(&contract.contract_id, contract.series_version);
        let series = match series {
            Ok(series) => series,
            Err(reason) => return Ok(Err(Refusal::Because(reason))),
        };
        if let Some(reason) = limit_of(price).and_then(|limit| off_the_grid(limit, &series)) {
            return Ok(Err(Refusal::Because(reason)));
        }
        let what = What::Change {
            order_id,
            qty,
            price,
        };
        match self.raise(
            command,
            (order_id, qty, price),
            &contract.contract_id,
            is_read,
        )? {
            Some(done) => Ok(done),
            None => Ok(self.does(&named, what, command)?.map_or(Ok(()), Err)),
        }
    }

    /// `None`: the change adds no exposure, so there is nothing to approve.
    fn raise(
        &mut self,
        command: OwnerCommand,
        (order_id, qty, price): (OrderId, NonZeroU32, OrderPrice),
        contract: &ContractId,
        is_read: bool,
    ) -> Result<Option<Result<(), Refusal>>, Fault> {
        let refused = |reason| Ok(Some(Err(Refusal::Because(reason))));
        let now = self.now();
        let records = (self.can_record(), self.has_failed);
        let cannot_record = self.cannot_record();
        let (world, seats) = (&self.world, &mut self.seats);
        let seat = seats
            .iter()
            .find(|it| it.account().order(order_id).is_some());
        let book = seat.map(|seat| (seat.capital().clone(), seat.book()));
        let judged = world.lend(Action::AddToEntry, |sources| {
            RiskAuthority.judge_change(order_id, qty, price, now, seats, sources)
        });
        let Some((judged, (capital, book))) = judged.zip(book) else {
            return Ok(None);
        };
        let mut gates = judged.gates.into_iter();
        let refusal = gates.find_map(|gate| match gate.ended? {
            Outcome::Suppressed(reason) => Some(reason),
            _ => None,
        });
        // The release asks it again. An order goes on only on the route that it was approved for.
        let is_elsewhere = world.modes.manual_book().0 != book;
        let elsewhere = is_elsewhere.then(|| {
            let state = "the route of your orders is another one since this order was placed";
            not_ready(capital.venue(), state)
        });
        let refusal = refusal
            .or(elsewhere)
            .or_else(|| world.modes.permits(Action::AddToEntry).err())
            .or_else(|| world.quote(contract, now).err())
            .or(cannot_record)
            .or_else(|| world.is_away(is_read));
        let (approval, limit) = match (refusal, judged.approval, limit_of(price)) {
            (Some(reason), ..) => return refused(reason),
            (None, Some(approval), Some(limit)) => (approval, limit),
            (None, ..) => return refused(no_limit()),
        };
        let (ids, venue) = (&mut *self.ids, &mut *self.venue);
        let mut step = wired(world, ids, venue, records, |wiring| {
            approval.hand_over(Some(command), wiring)
        })?;
        let terms = Terms {
            approved: now,
            contract: contract.clone(),
            capital,
            book,
            by: By::Owner { limit },
        };
        let refused = step.refused.take();
        self.keep(step, Some(Box::new(terms)));
        Ok(Some(refused.map_or(Ok(()), Err)))
    }

    /// Each order by itself, as `orders.cancel` does it (13 §5c, point 7). One that ends by the
    /// cancel of another, or that waits for an answer of its venue, holds no other up.
    pub(super) fn cancel_all(
        &mut self,
        command: OwnerCommand,
    ) -> Result<Result<(), Refusal>, Fault> {
        if self.has_failed && !self.can_record() {
            return Ok(Err(Refusal::Because(halted())));
        }
        let accounts = self.seats.iter().map(Seat::account);
        let orders = accounts.flat_map(|account| account.can_be_cancelled());
        let orders: Vec<_> = orders.collect();
        for order_id in orders {
            if let Err(refusal) = self.cancel(command, order_id, CancelCause::Owner)? {
                tracing::info!("the order {order_id:?} is not cancelled: {refusal:?}");
            }
        }
        Ok(Ok(()))
    }
}

impl World {
    /// Why no entry can go to the venue now, whatever its account says.
    fn is_away(&self, is_read: bool) -> Option<Reason> {
        if !self.link.is_ready() {
            return Some(not_ready(self.venue, self.link.in_words()));
        }
        let state = "it has told more than Intellect has read yet";
        (!is_read).then(|| not_ready(self.venue, state))
    }

    /// The last quote of a contract, good or not.
    fn last_quote(&self, contract: &ContractId) -> Quote {
        let shown = self.shown.get(contract);
        shown.map_or_else(Quote::default, |(state, _)| state.quote)
    }
}

/// The simulator has no money of the owner, whatever account it stands for.
fn route_of(book: Book, account: &AccountRef) -> OrderRoute {
    if book == Book::Dry || account.venue() == VenueId::Sim {
        OrderRoute::Sim
    } else {
        account.clone().into()
    }
}

const CAPITAL: &str = "risk_capital";

/// The rows of 30 §4 under the names of the page (28 §3). One that stands for several is not kept
/// when one of them is not.
fn rows_of(checks: Vec<Check>) -> Vec<Row> {
    let mut rows = Vec::new();
    for Check {
        name,
        values,
        refusal,
    } in checks
    {
        let names: &[CheckName] = match name {
            // Without a capital none of the three can be judged.
            CAPITAL => &[
                CheckName::PositionCost,
                CheckName::BuyingPower,
                CheckName::CommittedRisk,
            ],
            "position_cost" => &[CheckName::PositionCost],
            "buying_power" => &[CheckName::BuyingPower],
            "committed_risk" | "committed_over_capital" => &[CheckName::CommittedRisk],
            "daily_loss_owner" | "daily_loss_account" => &[CheckName::DailyLoss],
            "open_positions" => &[CheckName::MaxPositions],
            "contract_qty" => &[CheckName::MaxQty],
            "orders_per_second" => &[CheckName::OrderRate],
            "entry_limit" => &[CheckName::FatFinger],
            // `entries`, and whatever row comes later: it refuses, so it has to be seen.
            _ => &[CheckName::KillSwitch, CheckName::SafetyState],
        };
        for name in names {
            let is_the_switch = |reason: &Reason| reason.code == ReasonCode::KillSwitch;
            let refusal = refusal.clone().filter(|reason| match name {
                CheckName::KillSwitch => is_the_switch(reason),
                CheckName::SafetyState => !is_the_switch(reason),
                _ => true,
            });
            rows.push(Row {
                name: *name,
                values: values.clone(),
                refusal,
            });
        }
    }
    rows
}

/// The account can still say that the session or its window is over.
fn session_or_venue(refusal: Option<Reason>) -> Row {
    let is_over = |reason: &Reason| {
        matches!(
            reason.code,
            ReasonCode::SessionClosed | ReasonCode::TradeWindowClosed
        )
    };
    let name = if refusal.as_ref().is_some_and(is_over) {
        CheckName::SessionOpen
    } else {
        CheckName::VenueReady
    };
    Row {
        name,
        values: Evidence::new(),
        refusal,
    }
}

/// Every check of 28 §3 once, with the first reason of those that it stands for.
fn in_their_order(rows: Vec<Row>) -> Vec<PreflightCheck> {
    const ALL: [CheckName; 14] = [
        CheckName::VenueReady,
        CheckName::KillSwitch,
        CheckName::SafetyState,
        CheckName::SessionOpen,
        CheckName::FeedFresh,
        CheckName::TickGrid,
        CheckName::FatFinger,
        CheckName::MaxQty,
        CheckName::MaxPositions,
        CheckName::OrderRate,
        CheckName::PositionCost,
        CheckName::BuyingPower,
        CheckName::CommittedRisk,
        CheckName::DailyLoss,
    ];
    let mut checks = Vec::new();
    for name in ALL {
        let mut values = BTreeMap::new();
        let mut refusal = None;
        for row in rows.iter().filter(|row| row.name == name) {
            let shown = row.values.iter();
            values.extend(shown.filter_map(|(name, value)| Some((name.clone(), text(value)?))));
            refusal = refusal.or_else(|| row.refusal.clone());
        }
        checks.push(PreflightCheck {
            name,
            result: refusal.map_or(CheckResult::Pass, |reason| CheckResult::Fail(reason.into())),
            values,
        });
    }
    checks
}

/// What nobody knows is left out.
fn text(value: &EvidenceValue) -> Option<String> {
    match value {
        EvidenceValue::Text(text) => Some(text.clone()),
        EvidenceValue::Integer(number) => Some(number.to_string()),
        EvidenceValue::Money(money) => Some(money.amount_text()),
        EvidenceValue::Price(price) => Some(price.to_string()),
        EvidenceValue::Percent(percent) => Some(percent.to_string()),
        _ => None,
    }
}

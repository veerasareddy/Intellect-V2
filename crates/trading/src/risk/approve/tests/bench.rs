//! Accounts with their RiskAuthority, and what the wiring lends to both.

use super::*;
use crate::account::{Closed, LadderSettings, Lent, MaxHoldAction, Refusal, ShieldSettings, Waits};
use intellect_core::config::{Defined, MANIFEST, fields};
use intellect_core::contract::{
    Deliverable, ExerciseStyle, Holding, SeriesTimes, Settlement, TickTier,
};
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::{Shield, Side};
use intellect_core::event::Record;
use intellect_core::fees::{Band, Charge, Rate};
use intellect_core::id::{EventId, SeededIds};
use intellect_core::market_types::{OptionFigures, Quote};
use intellect_core::num::Qty;
use intellect_core::scope::ExecKey;
use intellect_core::signal_types::{
    EntryBasis, EntryMarket, EntryTerms, ExitTerms, ScannerRef, StrategyRef, Target, TargetSource,
};
use intellect_core::time::MonoNs;
use intellect_core::trading_types::{
    ConnectionChange, Delivery, ExecutionReport, ExpiryOutcome, ExpiryReport, FeeReport,
    NativeOrderIdentity, OrderClass, OrderLookup, OrderReport, PositionReport, ReplaceMode,
    ReportedContract, ReportedIds, ReportedStatus, ReportedTerms, VenueCapabilities, VenueQuery,
    VenueReport,
};
use std::ops::{Deref, DerefMut};
pub(super) use std::time::Duration;

/// The start on the clock of the wall. The other clock starts at zero.
const START: i64 = 1_800_000_000_000_000_000;
/// The contracts stop trading so long after the start.
const CLOSE: Duration = Duration::from_secs(4 * 3_600);

pub(super) const PAPER: &str = "ibkr:paper:DU1234567";
pub(super) const OTHER: &str = "ibkr:paper:DU7654321";
pub(super) const DRY: &str = "sim:paper:DRY1";
pub(super) const SPY: &str = "SPY:SPY:20261112:590:C";
pub(super) const SPX: &str = "SPXW:SPX:20261112:5900:C";

pub(super) fn usd(text: &str) -> Money {
    Money::parse(text, "USD").unwrap()
}

pub(super) fn px(text: &str) -> Px {
    text.parse().unwrap()
}

pub(super) fn pct(text: &str) -> Pct {
    text.parse().unwrap()
}

pub(super) fn limit(text: &str) -> OrderPrice {
    OrderPrice::Limit(px(text))
}

pub(super) fn count(qty: u32) -> NonZeroU32 {
    NonZeroU32::new(qty).unwrap()
}

/// Everything as it is shipped.
fn shipped() -> Settings {
    let all = fields(MANIFEST, &Defined::default()).into_iter();
    let all = all.map(|field| (field.id, field.default)).collect();
    Settings::of(&all).unwrap()
}

/// The values by name, as a person reads them.
pub(super) fn words(evidence: &Evidence) -> String {
    let short = |text: String| {
        let text = text.trim_end_matches('0');
        text.trim_end_matches('.').to_owned()
    };
    let word = |value: &EvidenceValue| match value {
        EvidenceValue::Text(text) => text.clone(),
        EvidenceValue::Integer(number) => number.to_string(),
        EvidenceValue::Money(money) => short(money.amount_text()),
        EvidenceValue::Percent(percent) => percent.to_string(),
        EvidenceValue::Price(price) => price.to_string(),
        EvidenceValue::Absent => "—".to_owned(),
        _ => format!("{value:?}"),
    };
    let words = evidence
        .iter()
        .map(|(name, value)| format!("{name} {}", word(value)));
    words.collect::<Vec<_>>().join(", ")
}

/// Why it ended the Decision. The reason has to have all that its text names (T-A-018).
pub(super) fn refusal<T>(judged: &Judgement<T>) -> Reason {
    assert!(judged.approval.is_none());
    let last = judged.gates.last().unwrap();
    assert_eq!(last.record.verdict, Verdict::Fail);
    let before = judged.gates.iter().rev().skip(1);
    assert!(before.clone().all(|gate| gate.ended.is_none()));
    let (reason, is_no_trade) = match &last.ended {
        Some(Outcome::NoTrade(reason)) => (reason, true),
        Some(Outcome::Suppressed(reason)) => (reason, false),
        _ => panic!("{last:?}"),
    };
    // Those that a size of none ends, and no other (08 T-FSM-224, T-FSM-225).
    let sizes = [
        ReasonCode::SizeBelowOneContract,
        ReasonCode::PlanCapitalUnknown,
    ];
    assert_eq!(is_no_trade, sizes.contains(&reason.code), "{reason:?}");
    assert!(reason.fits_schema(), "{reason:?}");
    reason.clone()
}

pub(super) fn series(contract: &str, multiplier: i64) -> OptionSeries {
    let contract: ContractId = contract.parse().unwrap();
    let close = TsNs(START + i64::try_from(CLOSE.as_nanos()).unwrap());
    let tier = TickTier {
        below: None,
        tick: px("0.01"),
    };
    OptionSeries {
        class: contract.class().clone(),
        expiry: contract.expiry(),
        series_version: NonZeroU32::MIN,
        underlying: contract.underlying(),
        currency: CurrencyCode::Usd,
        multiplier: Multiplier::new(multiplier),
        settlement: Settlement::Pm,
        exercise_style: ExerciseStyle::European,
        times: SeriesTimes::new(close, close).unwrap(),
        deliverable: match contract.underlying() {
            UnderlyingId::Spy => Deliverable::Shares(count(100)),
            _ => Deliverable::Cash,
        },
        tick_grid: TickGrid::new(vec![tier]).unwrap(),
        symbology: vec![],
    }
}

/// The fees of an order that takes so much for each contract.
pub(super) fn costs(dollars: &str) -> FeeSchedule {
    let rate = Rate::PerContract(usd(dollars));
    FeeSchedule {
        commission: Charge::new(None, vec![Band { below: None, rate }]).unwrap(),
        least_per_order: None,
        most_per_order: None,
        closing_is_free: false,
        exchange: vec![],
        exercise: usd("0"),
    }
}

fn decision_id() -> DecisionId {
    let bytes = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
    DecisionId::from_bytes(bytes).unwrap()
}

fn market() -> EntryMarket {
    EntryMarket {
        at: TsNs(START),
        underlying: None,
        atm_strike: None,
        quote: Quote::default(),
        greeks: None,
        vix: None,
        figures: OptionFigures::default(),
    }
}

/// On the paper account.
pub(super) fn of_a_strategy(contract: &str, price: &str) -> Automated {
    let proposal = TradeProposal {
        decision_id: decision_id(),
        strategy: StrategyRef {
            id: "spy_oss_2m".parse().unwrap(),
            version: DefinitionVersion::FIRST,
        },
        scanner: ScannerRef {
            id: "spy_oss_call_2m".parse().unwrap(),
            version: DefinitionVersion::FIRST,
        },
        config: ConfigVersion::of(43, b"{}"),
        contract: contract.parse().unwrap(),
        series_version: NonZeroU32::MIN,
        entry: EntryTerms {
            basis: EntryBasis::Bid,
            limit: px(price),
            timeout_s: 300,
        },
        exit: ExitTerms {
            shield: Shield::Rapid,
            target: Target {
                pct: pct("0.25"),
                source: TargetSource::Lane,
            },
        },
        market: market(),
    };
    Automated {
        proposal,
        account: PAPER.parse().unwrap(),
        plan_epoch: 7,
        risk_pct: None,
        // The limit has tests of its own.
        max_concurrent: u32::MAX,
        hard_stop: pct("0.20"),
        plan_step: PlanStep::NotConnected,
        wealth_plan: WealthPlan::Wm235k,
    }
}

pub(super) fn automated(contract: &str, price: &str) -> Asked {
    Asked::Strategy(of_a_strategy(contract, price))
}

pub(super) fn with_price(price: OrderPrice, qty: u32) -> Asked {
    Asked::Manual {
        decision_id: decision_id(),
        config: ConfigVersion::of(43, b"{}"),
        ticket: Ticket {
            account: PAPER.parse().unwrap(),
            contract: SPY.parse().unwrap(),
            series_version: NonZeroU32::MIN,
            qty: count(qty),
            price,
            target: None,
            wealth_plan: None,
            market: market(),
        },
    }
}

/// The owner's ticket for SPY on the paper account.
pub(super) fn manual(price: &str, qty: u32) -> Asked {
    with_price(limit(price), qty)
}

/// The same on this account.
pub(super) fn on(account: &str, mut asked: Asked) -> Asked {
    let place = match &mut asked {
        Asked::Strategy(own) => &mut own.account,
        Asked::Manual { ticket, .. } => &mut ticket.account,
    };
    *place = account.parse().unwrap();
    asked
}

fn ticket_of(asked: &mut Asked) -> &mut Ticket {
    match asked {
        Asked::Manual { ticket, .. } => ticket,
        Asked::Strategy(own) => panic!("{own:?}"),
    }
}

/// The owner's ticket for this contract.
pub(super) fn of(contract: &str, mut asked: Asked) -> Asked {
    ticket_of(&mut asked).contract = contract.parse().unwrap();
    asked
}

/// What it buys is sold again at a quarter more.
pub(super) fn with_target(mut asked: Asked) -> Asked {
    ticket_of(&mut asked).target = Some(Target {
        pct: pct("0.25"),
        source: TargetSource::Manual,
    });
    asked
}

/// All that is outside of the accounts and of the RiskAuthority.
pub(super) struct World {
    pub(super) settings: Settings,
    /// Where a value is about to take effect.
    pub(super) held: Option<VenueId>,
    pub(super) multiplier: i64,
    pub(super) fees: Option<FeeSchedule>,
    /// What one of a contract, or a share of an underlying, brings now.
    pub(super) prices: BTreeMap<String, Px>,
    /// The bid and the ask of the market. It shows the limit of each entry on both sides when a
    /// test sets nothing.
    pub(super) quote: Option<Option<(Px, Px)>>,
    /// What keeps every entry from an account.
    pub(super) blocked: BTreeMap<String, Reason>,
    /// An account that does not agree with its broker.
    pub(super) reconciling: Option<&'static str>,
    /// How long an order waits for its first answer before nobody knows what became of it.
    pub(super) ack_timeout: Duration,
    /// The limit of the entry that is judged.
    limit: Option<Px>,
}

impl World {
    /// With all that a judgement borrows.
    fn lend<T>(&self, act: impl FnOnce(&Sources) -> T) -> T {
        act(&Sources {
            in_force: &|venue, _| (self.held != Some(venue)).then(|| self.settings.clone()),
            series: &|contract, _| Ok(series(&contract.to_string(), self.multiplier)),
            fees: &|_, _| self.fees.clone(),
            price: &|_, holding| {
                let name = match holding {
                    Holding::Contract(contract) => contract.to_string(),
                    Holding::DeliveredStock(underlying) => underlying.to_string(),
                };
                self.prices.get(&name).copied()
            },
            day: &day,
            nbbo: &|_| {
                self.quote
                    .unwrap_or_else(|| Some((self.limit?, self.limit?)))
            },
            blocked: &|account, _| self.blocked.get(&account.full_text()).cloned(),
            is_reconciling: &|account| self.reconciling == Some(account.full_text().as_str()),
        })
    }
}

/// The contracts expire on the day of the start, which goes on for 16 hours.
fn day(ts: TsNs) -> Option<SessionDate> {
    let hour = 3_600_000_000_000;
    let day = match (ts.0 - START + 8 * hour).div_euclid(24 * hour) {
        -1 => "20261111",
        0 => "20261112",
        1 => "20261113",
        _ => return None,
    };
    day.parse().ok()
}

pub(super) struct Bench {
    pub(super) risk: RiskAuthority,
    pub(super) seats: Vec<Seat>,
    world: World,
    /// The records of each account.
    journals: BTreeMap<String, Vec<Record>>,
    /// Whether a summary says when it was made.
    pub(super) has_own_time: bool,
    /// When the next execution has happened, if that was not now.
    pub(super) happened: Option<TsNs>,
    /// What the owner did to ask for the next entry.
    pub(super) command: Option<OwnerCommand>,
    ids: SeededIds,
    since: Duration,
    orders: Vec<OrderCreated>,
    executions: u32,
}

impl Deref for Bench {
    type Target = World;

    fn deref(&self) -> &World {
        &self.world
    }
}

impl DerefMut for Bench {
    fn deref_mut(&mut self) -> &mut World {
        &mut self.world
    }
}

impl Bench {
    /// A paper account with 5,000 dollars, which has just said so.
    pub(super) fn new() -> Self {
        let mut bench = Self {
            risk: RiskAuthority,
            seats: vec![],
            world: World {
                settings: shipped(),
                held: None,
                multiplier: 100,
                fees: Some(costs("0")),
                prices: BTreeMap::new(),
                quote: None,
                blocked: BTreeMap::new(),
                reconciling: None,
                ack_timeout: Duration::from_secs(3_600),
                limit: None,
            },
            journals: BTreeMap::new(),
            has_own_time: false,
            happened: None,
            command: None,
            ids: SeededIds::new(1),
            since: Duration::ZERO,
            orders: vec![],
            executions: 0,
        };
        bench.seats.push(bench.seat(PAPER));
        bench.hears(PAPER, "5000", "5000");
        bench
    }

    /// An account that the engine takes up now.
    pub(super) fn seat(&self, account: &str) -> Seat {
        Seat::new(Account::new(account.parse().unwrap()), self.now().ts_ns)
    }

    /// With the simulator beside it, which has no money of its own.
    pub(super) fn with_dry_run() -> Self {
        let mut bench = Self::new();
        bench.with_the_simulator();
        bench
    }

    pub(super) fn with_the_simulator(&mut self) {
        let sim = Account::new(DRY.parse().unwrap());
        let capital = PAPER.parse().unwrap();
        self.seats.push(Seat::dry(sim, capital, self.now().ts_ns));
    }

    pub(super) fn now(&self) -> Now {
        let since = i64::try_from(self.since.as_nanos()).unwrap();
        Now {
            ts_ns: TsNs(START + since),
            mono_ns: MonoNs(since),
        }
    }

    pub(super) fn waits(&mut self, wait: Duration) {
        self.since += wait;
    }

    /// A judgement of an entry with this limit.
    pub(super) fn with_sources<'a, T>(
        &'a mut self,
        limit: Option<Px>,
        act: impl FnOnce(&'a mut RiskAuthority, &'a mut Vec<Seat>, &Sources) -> T,
    ) -> T {
        self.world.limit = limit;
        let (risk, seats) = (&mut self.risk, &mut self.seats);
        self.world.lend(|sources| act(risk, seats, sources))
    }

    /// The broker reports the money of an account, now.
    pub(super) fn hears(&mut self, account: &str, equity: &str, buying_power: &str) {
        let now = self.now();
        let own = self.has_own_time.then_some(now.ts_ns);
        self.told(account, (equity, buying_power), own, now);
    }

    /// The same of the paper account, with the time that the summary names.
    pub(super) fn hears_from(&mut self, money: (&str, &str), venue_ts: Option<TsNs>) {
        self.told(PAPER, money, venue_ts, self.now());
    }

    /// A summary of the paper account that names no time and came in at this moment.
    pub(super) fn delivers(&mut self, money: (&str, &str), received: TsNs) {
        let at = Now {
            ts_ns: received,
            ..self.now()
        };
        self.told(PAPER, money, None, at);
    }

    fn told(
        &mut self,
        account: &str,
        (equity, buying_power): (&str, &str),
        venue_ts: Option<TsNs>,
        at: Now,
    ) {
        let summary = AccountSummary {
            account: account.parse().unwrap(),
            equity: usd(equity),
            buying_power: usd(buying_power),
            cash: None,
            day_trades_left: None,
            venue_ts,
        };
        self.with_sources(None, |risk, seats, sources| {
            risk.hears(summary, at, seats, sources);
        });
    }

    pub(super) fn judge(&mut self, asked: Asked, book: Book) -> Judgement<'_, ApprovedIntent> {
        let (now, limit) = (self.now(), asked.subject(book).1);
        self.with_sources(limit, |risk, seats, sources| {
            risk.judge(asked, book, now, seats, sources)
        })
    }

    /// `None`: there is nothing to judge.
    pub(super) fn judge_change(
        &mut self,
        order_id: OrderId,
        qty: u32,
        price: OrderPrice,
    ) -> Option<Judgement<'_, ApprovedChange>> {
        let now = self.now();
        self.with_sources(limit_of(price), |risk, seats, sources| {
            risk.judge_change(order_id, count(qty), price, now, seats, sources)
        })
    }

    pub(super) fn refuses(&mut self, asked: Asked, book: Book) -> Reason {
        refusal(&self.judge(asked, book))
    }

    pub(super) fn hands_over(&mut self, asked: Asked, book: Book) -> Step {
        self.tries(asked, book).unwrap()
    }

    /// The step of the account when the entry is approved.
    pub(super) fn tries(&mut self, asked: Asked, book: Book) -> Result<Step, Reason> {
        let venue = if book == Book::Dry {
            VenueId::Sim
        } else {
            VenueId::Ibkr
        };
        let reference = VenueContractRef::new(venue, "756733", NonZeroU32::MIN).unwrap();
        let (now, orders) = (self.now(), self.orders.len());
        let (subject, limit) = asked.subject(book);
        self.world.limit = limit;
        let is_its = |seat: &Seat| seat.capital == subject.account && seat.book == book;
        let at = self.seats.iter().position(is_its);
        let command = self.command.take();
        let (world, seats) = (&self.world, &mut self.seats);
        let judged = world.lend(|sources| self.risk.judge(asked, book, now, seats, sources));
        let Some(approval) = judged.approval else {
            return Err(refusal(&judged));
        };
        let step = with_wiring((world, &mut self.ids, orders), |wiring| {
            approval.hand_over(reference, command, wiring).unwrap()
        });
        // Also what the account does in a step that refuses the entry.
        self.keeps(at.unwrap(), &step);
        // The account has reasons of its own, for example a sell that can still fill.
        if let Some(Refusal::Because(reason)) = step.refused {
            return Err(reason);
        }
        Ok(step)
    }

    /// The step of the account when the change is approved.
    pub(super) fn raises(
        &mut self,
        order_id: OrderId,
        qty: u32,
        price: OrderPrice,
    ) -> Result<Step, Reason> {
        let (now, orders) = (self.now(), self.orders.len());
        self.world.limit = limit_of(price);
        let (world, seats) = (&self.world, &mut self.seats);
        let judged = world.lend(|sources| {
            let qty = count(qty);
            (self.risk).judge_change(order_id, qty, price, now, seats, sources)
        });
        let judged = judged.unwrap();
        let Some(approval) = judged.approval else {
            return Err(refusal(&judged));
        };
        let step = with_wiring((world, &mut self.ids, orders), |wiring| {
            approval.hand_over(None, wiring).unwrap()
        });
        self.keeps(self.seat_of(order_id), &step);
        Ok(step)
    }

    /// The order is created, and waits for its release by this record.
    pub(super) fn creates(&mut self, asked: Asked, book: Book) -> (OrderId, EventId) {
        created_in(&self.hands_over(asked, book)).unwrap()
    }

    fn keeps(&mut self, at: usize, step: &Step) {
        let created = step.records.iter().filter_map(|it| match &it.event {
            Event::OrderCreated(created) => Some(created.clone()),
            _ => None,
        });
        self.orders.extend(created);
        let account = self.seats[at].account.named().full_text();
        let journal = self.journals.entry(account).or_default();
        journal.extend(step.records.iter().cloned());
    }

    /// The engine stops and starts again. The accounts come back from their records, and nobody has
    /// said yet what money they have.
    pub(super) fn restarts(&mut self) {
        for at in 0..self.seats.len() {
            let account = self.seats[at].account.named().clone();
            let records = self.journals.get(&account.full_text());
            let records = records.cloned().unwrap_or_default();
            let multiplier = self.multiplier;
            let lent = Lent {
                series: &|contract, _| Ok(series(&contract.to_string(), multiplier)),
                entry_timeout: &|_| Some(Duration::from_secs(300)),
            };
            let restored = Account::restored(account, records, &lent).unwrap();
            assert_eq!(restored.differences(), []);
            let (now, orders) = (self.now(), self.orders.len());
            let (account, step) = with_wiring((&self.world, &mut self.ids, orders), |wiring| {
                restored.resume(now.ts_ns, now.mono_ns, wiring).unwrap()
            });
            let old = &self.seats[at];
            self.seats[at] = match old.book {
                Book::Dry => Seat::dry(account, old.capital.clone(), now.ts_ns),
                _ => Seat::new(account, now.ts_ns),
            };
            self.keeps(at, &step);
        }
    }

    /// The venue of the first account signs in and answers what it is asked: every sell that has
    /// not ended works there, it holds so much for each of these orders, and nothing else filled.
    pub(super) fn signs_in(&mut self, held: &[(OrderId, i64)]) {
        let account = self.seats[0].account.named().clone();
        let change = ConnectionChange::SignedIn;
        let venue = account.venue();
        let said = |report| What::Report(Box::new(report));
        let asked = self.step(0, said(VenueReport::Connection { venue, change }));
        let sells = self.orders.iter().filter(|it| {
            let order = self.seats[0].account.order(it.order_id);
            it.terms.side == Side::Sell && order.is_some_and(|order| order.open_qty() > 0)
        });
        let works = |it: &OrderCreated| {
            let order = self.seats[0].account.order(it.order_id).unwrap();
            self.report(
                it.order_id,
                ReportedStatus::Working,
                order.filled_qty().into(),
            )
        };
        let orders: Vec<_> = sells.map(works).collect();
        let positions = held.iter().map(|(order_id, qty)| PositionReport {
            contract: reported(&self.order(*order_id)),
            qty: Qty::new(*qty),
            avg_cost: None,
        });
        let positions: Vec<_> = positions.collect();
        for query in asked.queries {
            let answer = match query {
                VenueQuery::Orders { no, account } => VenueReport::Orders {
                    answer_to: no,
                    account,
                    orders: orders.clone(),
                },
                VenueQuery::Positions { no, account } => VenueReport::Positions {
                    answer_to: Some(no),
                    account,
                    positions: positions.clone(),
                },
                VenueQuery::Executions { no, account, since } => VenueReport::Executions {
                    answer_to: no,
                    account,
                    since,
                    executions: vec![],
                },
                VenueQuery::Order { .. } | VenueQuery::AccountSummary(_) => continue,
            };
            self.step(0, said(answer));
        }
    }

    /// The order works at its venue.
    pub(super) fn enters(&mut self, asked: Asked, book: Book) -> OrderCreated {
        let (order_id, record) = self.creates(asked, book);
        self.sends(order_id, record)
    }

    pub(super) fn sends(&mut self, order_id: OrderId, record: EventId) -> OrderCreated {
        let at = self.seat_of(order_id);
        assert_eq!(self.step(at, What::Release(record)).commands.len(), 1);
        let created = self.order(order_id);
        let report = self.works_with(order_id, created.terms.qty.get(), created.terms.price);
        self.step(at, report);
        assert_eq!(self.state(order_id), OrderState::Acked);
        created
    }

    /// Buys the whole quantity at its limit. Gives the sell that works then at the target, when
    /// the ticket has one.
    pub(super) fn buys(&mut self, asked: Asked, book: Book) -> Option<OrderId> {
        let created = self.enters(asked, book);
        let price = limit_of(created.terms.price).unwrap().to_string();
        let qty = created.terms.qty.get().into();
        let step = self.fills(created.order_id, qty, &price);
        let (sell, record) = created_in(&step)?;
        self.sends(sell, record);
        Some(sell)
    }

    /// Buys one contract on this account and sells it again. `dollars` are lost.
    pub(super) fn has_lost(&mut self, account: &str, book: Book, dollars: u32) {
        let bought = px("3.00").micros();
        let sold = bought - i64::from(dollars) * 1_000_000 / self.multiplier;
        let asked = on(account, with_target(manual("3.00", 1)));
        let sell = self.buys(asked, book).unwrap();
        self.fills(sell, 1, &Px::from_micros(sold).to_string());
        assert_eq!(self.state(sell), OrderState::Filled);
    }

    /// The venue shows the order working on these terms, with nothing filled.
    pub(super) fn works_with(&self, order_id: OrderId, qty: u32, price: OrderPrice) -> What {
        self.shows(order_id, (qty, price), 0)
    }

    /// The same with so many filled.
    pub(super) fn shows(
        &self,
        order_id: OrderId,
        (qty, price): (u32, OrderPrice),
        filled: i64,
    ) -> What {
        let created = self.order(order_id);
        let terms = ReportedTerms {
            contract: reported(&created),
            side: created.terms.side,
            qty: Qty::new(qty.into()),
            price: Some(price),
            placed_ts: None,
        };
        What::Report(Box::new(VenueReport::Order(OrderReport {
            terms: Some(terms),
            ..self.report(order_id, ReportedStatus::Working, filled)
        })))
    }

    fn report(&self, order_id: OrderId, status: ReportedStatus, filled: i64) -> OrderReport {
        let created = self.order(order_id);
        OrderReport {
            account: created.account.clone(),
            order_id: Some(order_id),
            ids: ids_of(&created),
            answer_to: None,
            terms: None,
            filled: Some(Qty::new(filled)),
            status,
            venue_ts: None,
            venue_code: None,
            venue_text: None,
        }
    }

    /// The venue says this of the order, with its own count of what has filled.
    pub(super) fn is_said(
        &mut self,
        order_id: OrderId,
        status: ReportedStatus,
        filled: i64,
    ) -> Step {
        let report = self.report(order_id, status, filled);
        let what = What::Report(Box::new(VenueReport::Order(report)));
        self.step(self.seat_of(order_id), what)
    }

    pub(super) fn order(&self, order_id: OrderId) -> OrderCreated {
        let mut orders = self.orders.iter();
        orders.find(|it| it.order_id == order_id).unwrap().clone()
    }

    /// The entry of the trade of this order.
    pub(super) fn entry_of(&self, order_id: OrderId) -> OrderId {
        let trade_id = self.order(order_id).trade_id;
        let mut orders = self.orders.iter();
        orders.find(|it| it.trade_id == trade_id).unwrap().order_id
    }

    pub(super) fn seat_of(&self, order_id: OrderId) -> usize {
        let has_it = |seat: &Seat| seat.account.order(order_id).is_some();
        self.seats.iter().position(has_it).unwrap()
    }

    /// Fills of an order, now.
    pub(super) fn fills(&mut self, order_id: OrderId, qty: i64, price: &str) -> Step {
        self.executions += 1;
        let id = self.last_execution();
        self.executes(order_id, (&id, 1), qty, price)
    }

    pub(super) fn last_execution(&self) -> String {
        format!("E{}", self.executions)
    }

    /// The execution with this id, in this correction of it.
    pub(super) fn executes(
        &mut self,
        order_id: OrderId,
        (id, number): (&str, u32),
        qty: i64,
        price: &str,
    ) -> Step {
        let created = self.order(order_id);
        let report = ExecutionReport {
            key: ExecKey::new(created.account.clone(), id, count(number)).unwrap(),
            ids: ids_of(&created),
            contract: reported(&created),
            side: created.terms.side,
            qty: Qty::new(qty),
            px: px(price),
            venue_ts: Some(self.happened.take().unwrap_or(self.now().ts_ns)),
        };
        let at = self.seat_of(order_id);
        self.step(at, What::Report(Box::new(VenueReport::Execution(report))))
    }

    /// The broker names what it took for this execution of an order.
    pub(super) fn charges(&mut self, order_id: OrderId, id: &str, dollars: &str) {
        let account = self.order(order_id).account;
        let report = FeeReport {
            key: ExecKey::new(account, id, count(1)).unwrap(),
            commission: usd(dollars),
            exchange: Some(usd("0")),
        };
        let at = self.seat_of(order_id);
        self.step(at, What::Report(Box::new(VenueReport::Fees(report))));
    }

    /// One contract for this many dollars is held until its expiry, and is worth nothing then. The
    /// last report of 5,000 dollars is from the minute before.
    pub(super) fn loses(&mut self, account: &str, dollars: &str) {
        let price = usd(dollars).micros() / i128::from(self.multiplier);
        let price = Px::from_micros(i64::try_from(price).unwrap()).to_string();
        let entry = self.holds_until_the_end(account, on(account, manual(&price, 1)));
        self.ends(entry, 1, ExpiryOutcome::Worthless);
    }

    /// The same with a put on SPY for 100 dollars. The account has sold 100 shares then.
    pub(super) fn sells_shares(&mut self) {
        let asked = of("SPY:SPY:20261112:590:P", manual("1.00", 1));
        let entry = self.holds_until_the_end(PAPER, asked);
        let received = Delivery {
            cash: usd("59000"),
            settlement_px: Some(px("580")),
        };
        self.ends(entry, 1, ExpiryOutcome::Exercised(received));
    }

    /// The contracts have stopped trading, and nobody has said yet how they ended.
    pub(super) fn holds_until_the_end(&mut self, account: &str, asked: Asked) -> OrderId {
        let created = self.enters(asked, Book::Paper);
        let (order_id, qty) = (created.order_id, created.terms.qty.get());
        let price = limit_of(created.terms.price).unwrap();
        self.fills(order_id, qty.into(), &price.to_string());
        self.since = CLOSE - Duration::from_secs(60);
        self.hears(account, "5000", "5000");
        self.since = CLOSE;
        self.step(self.seat_of(order_id), What::Tick);
        order_id
    }

    /// The broker says now how contracts that this entry has bought have ended.
    pub(super) fn ends(&mut self, entry: OrderId, qty: i64, outcome: ExpiryOutcome) {
        let at = self.seat_of(entry);
        self.executions += 1;
        let before = self.at_risk(at).realized.len();
        self.ends_as(entry, 1, qty, outcome);
        assert!(self.at_risk(at).realized.len() > before);
    }

    /// The last end, in this correction of it.
    pub(super) fn ends_as(
        &mut self,
        entry: OrderId,
        number: u32,
        qty: i64,
        outcome: ExpiryOutcome,
    ) {
        let (at, created) = (self.seat_of(entry), self.order(entry));
        let id = format!("X{}", self.executions);
        let report = ExpiryReport {
            key: ExecKey::new(created.account.clone(), &id, count(number)).unwrap(),
            contract: reported(&created),
            qty: Qty::new(qty),
            outcome,
            venue_ts: Some(self.now().ts_ns),
        };
        self.step(at, What::Report(Box::new(VenueReport::Expiry(report))));
    }

    pub(super) fn step(&mut self, at: usize, what: What) -> Step {
        let input = Input {
            ts_ns: self.now().ts_ns,
            mono_ns: self.now().mono_ns,
            command: None,
            what,
        };
        let seat = self.seats.remove(at);
        let (world, orders) = (&self.world, self.orders.len());
        let (seat, step) = with_wiring((world, &mut self.ids, orders), |wiring| {
            seat.step(input, wiring).unwrap()
        });
        self.seats.insert(at, seat);
        self.keeps(at, &step);
        step
    }

    pub(super) fn at_risk(&self, at: usize) -> AtRisk {
        self.seats[at].account.at_risk(&|_| self.fees.clone())
    }

    pub(super) fn reserved(&self, at: usize) -> Money {
        self.at_risk(at).reserved().unwrap()
    }

    pub(super) fn state(&self, order_id: OrderId) -> OrderState {
        let seat = &self.seats[self.seat_of(order_id)];
        seat.account.order(order_id).unwrap().state()
    }
}

/// The first order that a step has created, with its record.
pub(super) fn created_in(step: &Step) -> Option<(OrderId, EventId)> {
    step.records.iter().find_map(|record| match &record.event {
        Event::OrderCreated(created) => Some((created.order_id, record.event_id)),
        _ => None,
    })
}

fn reported(created: &OrderCreated) -> ReportedContract {
    ReportedContract {
        native: "756733".to_owned(),
        holding: Some(Holding::Contract(created.contract.contract_id.clone())),
    }
}

fn ids_of(created: &OrderCreated) -> ReportedIds {
    ReportedIds {
        connection: Some(created.identity.connection.clone()),
        native_order_id: created.identity.native_order_id.clone(),
        ..ReportedIds::default()
    }
}

fn with_wiring<T>(
    (world, ids, orders): (&World, &mut SeededIds, usize),
    act: impl FnOnce(&mut Wiring) -> T,
) -> T {
    let multiplier = world.multiplier;
    // No entry of a test has this number: what the account creates by itself is no entry.
    let mut number = 1_000 * (orders + 1);
    let mut identify = |_| {
        number += 1;
        Some(NativeOrderIdentity {
            connection: "7".parse().unwrap(),
            native_order_id: Some(number.to_string().parse().unwrap()),
            client_ref: Some(format!("I2{number:010}").parse().unwrap()),
        })
    };
    let hour = Duration::from_secs(3_600);
    let closed = || Closed {
        ended: Some("20261112".parse().unwrap()),
        next_open: None,
    };
    let mut wiring = Wiring {
        ids,
        identify: &mut identify,
        series: &|contract, _| Ok(series(&contract.to_string(), multiplier)),
        fees: &|_| world.fees.clone(),
        official_close: &|_, _| None,
        session: &|_, at| {
            let is_open = at.0 < series(SPY, multiplier).times.last_trade().0;
            let today = "20261112".parse().unwrap();
            if is_open { Ok(today) } else { Err(closed()) }
        },
        capabilities: &VenueCapabilities {
            replace_mode: ReplaceMode::AtomicAmend,
            lookup: OrderLookup::ByNativeId,
            knows_ended_orders: true,
            day_orders: vec![
                OrderClass::Entry,
                OrderClass::Target,
                OrderClass::StopLadder,
                OrderClass::OwnerExit,
            ],
        },
        cancels_remainder: &|_| false,
        ladder: &|_| LadderSettings {
            fresh_bid_max_age: Duration::from_secs(15),
            ticks_below_bid: 2,
            rung_interval: Duration::from_secs(1),
            reprices: 3,
        },
        qualified_bid: &|_, _, _| None,
        shield: &|_, _| ShieldSettings {
            hard_stop: Pct::from_micros(600_000),
            last_valid_hard_stop: None,
            time_stop: hour,
            time_stop_trail: Pct::from_micros(50_000),
            time_stop_negative_trail: Pct::from_micros(20_000),
            extension: hour,
            extension_loss: None,
            soft_stop: None,
            max_hold: hour,
            max_hold_action: MaxHoldAction::MarketSell,
            stale_sell_gap: None,
        },
        // So only the hard stop is ever judged here.
        market_time: &|_, _, _| None,
        liquidation_offset: &|_| Duration::ZERO,
        holds_to_settlement: &|_| false,
        can_record: true,
        only_less_risk: false,
        is_replaying: false,
        hang_limit: Duration::ZERO,
        waits: Waits {
            ack_timeout: world.ack_timeout,
            replace_gap: hour,
            fee_report: hour,
            unknown_min_settle: hour,
            settlement_report: hour,
            reconcile: hour,
        },
    };
    act(&mut wiring)
}

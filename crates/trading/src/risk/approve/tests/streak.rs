//! A losing streak on two accounts and in Dry Run (30 §8): entries, partial and late fills, orders
//! without an answer, raises, sells, corrections, restarts and expiries in any order. Beside them
//! stands a second account of it all that knows no order state and no ledger, and after every step
//! both have to say the same.

use super::*;
use intellect_core::trading_types::{ExpiryOutcome, ReportedStatus, UnknownCause};
use proptest::prelude::*;
use proptest::sample::Index;

const PLACES: [(&str, Book); 3] = [
    (PAPER, Book::Paper),
    (OTHER, Book::Paper),
    (PAPER, Book::Dry),
];
const CONTRACTS: [&str; 2] = [SPY, "SPY:SPY:20261112:591:C"];
const CLOSE: Duration = Duration::from_secs(4 * 3_600);
const NIGHT: Duration = Duration::from_secs(16 * 3_600);

/// Prices are in cents. A contract is for 100 shares, so its cost has the same number in dollars.
#[derive(Clone, Debug)]
enum Act {
    Enters {
        place: usize,
        contract: usize,
        qty: u32,
        cents: i64,
        is_automated: bool,
        is_answered: bool,
    },
    Fills(Index, u32, i64),
    Raises(Index, u32, i64),
    /// The venue has taken the raise, or refused it.
    Settles(Index, bool),
    Cancelled(Index),
    Sells(Index, u32, i64),
    /// An execution was for one less, or for another price.
    Corrects(Index, Index, bool, i64),
    /// The broker reports the money of an account. What it holds has lost this share of its cost.
    Hears(usize, i64),
    Restarts,
    Waits(u64),
    Trades(usize, Option<i64>),
    /// The contracts stop trading, and after that the next day comes.
    LaterThatDay,
    Expires(Index),
}

fn act() -> impl Strategy<Value = Act> {
    let trade = any::<Index>;
    let entry = (0..3_usize, 0..2_usize, 1..=20_u32, 20..=250_i64);
    let how = (prop::bool::weighted(0.1), prop::bool::weighted(0.8));
    let entry = (entry, how).prop_map(|((place, contract, qty, cents), how)| Act::Enters {
        place,
        contract,
        qty,
        cents,
        is_automated: how.0,
        is_answered: how.1,
    });
    prop_oneof![
        9 => entry,
        10 => (trade(), 1..=12_u32, 0..=30_i64).prop_map(|(it, qty, less)| Act::Fills(it, qty, less)),
        3 => (trade(), 0..=5_u32, 0..=30_i64).prop_map(|(it, qty, more)| Act::Raises(it, qty, more)),
        3 => (trade(), any::<bool>()).prop_map(|(it, takes)| Act::Settles(it, takes)),
        3 => trade().prop_map(Act::Cancelled),
        8 => (trade(), 1..=12_u32, 1..=150_i64).prop_map(|(it, qty, at)| Act::Sells(it, qty, at)),
        3 => (trade(), trade(), any::<bool>(), 1..=250_i64)
            .prop_map(|(it, which, fewer, at)| Act::Corrects(it, which, fewer, at)),
        4 => (0..2_usize, 0..=100_i64).prop_map(|(account, share)| Act::Hears(account, share)),
        1 => Just(Act::Restarts),
        3 => (0..=90_u64).prop_map(Act::Waits),
        2 => (0..2_usize, proptest::option::of(0..=250_i64)).prop_map(|(of, at)| Act::Trades(of, at)),
        1 => Just(Act::LaterThatDay),
        3 => trade().prop_map(Act::Expires),
    ]
}

/// What this account of it all keeps of an entry and of what it has bought.
#[derive(Debug)]
struct Trade {
    place: usize,
    contract: usize,
    entry: OrderId,
    is_automated: bool,
    /// The terms in force, and those of a raise that nobody has settled.
    terms: (u32, i64),
    raise: Option<(u32, i64)>,
    /// A raise that only the end of the order has settled (T-FSM-306). It counts again when a
    /// correction takes that end back.
    unanswered: Option<(u32, i64)>,
    /// How much had filled when the venue said that the order has ended.
    ended_with: Option<u32>,
    /// More has filled than it had ended with.
    came_back: bool,
    bought: Vec<Bought>,
    sell: Option<OrderId>,
    sold: Vec<(u32, i64)>,
    has_expired: bool,
}

#[derive(Debug)]
struct Bought {
    id: String,
    seq: u32,
    qty: u32,
    cents: i64,
}

impl Trade {
    fn filled(&self) -> u32 {
        self.bought.iter().map(|it| it.qty).sum()
    }

    fn sold(&self) -> u32 {
        self.sold.iter().map(|it| it.0).sum()
    }

    /// Bought and neither sold nor expired.
    fn held(&self) -> u32 {
        if self.has_expired {
            0
        } else {
            self.filled() - self.sold()
        }
    }

    /// The cost of so many of the first contracts that were bought.
    fn cost_of_first(&self, qty: u32) -> i64 {
        let mut left = qty;
        let costs = self.bought.iter().map(|it| {
            let some = it.qty.min(left);
            left -= some;
            i64::from(some) * it.cents
        });
        costs.sum()
    }

    fn cost_of_held(&self) -> i64 {
        if self.has_expired {
            return 0;
        }
        self.cost_of_first(self.filled()) - self.cost_of_first(self.sold())
    }

    /// What can still fill, at one of the two terms.
    fn open(&self, (qty, _): (u32, i64)) -> u32 {
        self.ended_with.unwrap_or(qty).saturating_sub(self.filled())
    }

    fn can_fill(&self) -> u32 {
        let raised = self.raise.map_or(0, |raise| self.open(raise));
        self.open(self.terms).max(raised)
    }

    /// The most that this can cost.
    fn reserved(&self) -> i64 {
        let cost = |terms: (u32, i64)| i64::from(self.open(terms)) * terms.1;
        cost(self.terms).max(self.raise.map_or(0, cost))
    }

    fn committed(&self) -> i64 {
        self.reserved() + self.cost_of_held()
    }

    /// Each contract costs a dollar when it is bought and one when it is sold.
    fn realized(&self) -> i64 {
        let sold = self.sold();
        let brought: i64 = self.sold.iter().map(|it| i64::from(it.0) * it.1).sum();
        let closed = brought - self.cost_of_first(sold) - 2 * i64::from(sold);
        let left = self.filled() - sold;
        let worthless = self.cost_of_first(self.filled()) - self.cost_of_first(sold);
        let expired = worthless + i64::from(left);
        closed - if self.has_expired { expired } else { 0 }
    }
}

struct Streak {
    bench: Bench,
    trades: Vec<Trade>,
    /// The last word of the broker about the money of each account, and what its trades had brought
    /// by then.
    reported: [Option<(i64, i64)>; 2],
    /// What each contract trades at.
    prices: [Option<i64>; 2],
    /// Before the last trade, after it, and the day after.
    phase: u8,
    /// How often each end was reached.
    reached: BTreeMap<String, u32>,
}

impl Streak {
    fn new() -> Self {
        let mut bench = Bench::with_dry_run();
        bench.seats.push(bench.seat(OTHER));
        // In the order of `PLACES`.
        bench.seats.swap(1, 2);
        bench.fees = Some(costs("1"));
        bench.ack_timeout = Duration::from_secs(3);
        bench.settings.risk_max_position_cost_pct = pct("60");
        bench.settings.risk_max_daily_loss_owner = usd("2500");
        bench.settings.risk_max_qty_per_contract = 25;
        bench.settings.risk_max_open_positions = 6;
        let mut streak = Self {
            bench,
            trades: vec![],
            reported: [None; 2],
            prices: [None; 2],
            phase: 0,
            reached: BTreeMap::new(),
        };
        streak.hears(0, 0);
        streak.hears(1, 0);
        streak
    }

    fn at(&self, place: usize) -> impl Iterator<Item = &Trade> {
        self.trades.iter().filter(move |it| it.place == place)
    }

    fn realized(&self, place: usize) -> i64 {
        self.at(place).map(Trade::realized).sum()
    }

    fn committed(&self, place: usize) -> i64 {
        self.at(place).map(Trade::committed).sum()
    }

    /// The account that a place is judged by.
    fn capital_of(place: usize) -> usize {
        place % 2
    }

    /// What the account has at the most: what it has lost and gained since the last report is in it.
    fn capital(&self, place: usize) -> Option<i64> {
        let account = Self::capital_of(place);
        let (equity, brought) = self.reported[account]?;
        Some(equity + self.realized(account) - brought)
    }

    fn hears(&mut self, account: usize, share: i64) {
        let cost: i64 = self.at(account).map(Trade::cost_of_held).sum();
        let brought = self.realized(account);
        let equity = (5_000 + brought - cost * share / 100).max(0);
        // The first account can buy for more than it has, so its capital is what ends there first.
        let credit = if account == 0 { equity } else { 0 };
        let buying_power = (equity + credit - cost).max(0);
        let (name, _) = PLACES[account];
        let (text, power) = (equity.to_string(), buying_power.to_string());
        self.bench.hears(name, &text, &power);
        self.reported[account] = Some((equity, brought));
        self.bench.waits(Duration::from_nanos(1));
    }

    /// The loss counted today over these places (30 §4).
    fn lost_today(&self, places: &[usize]) -> i64 {
        if self.phase == 2 {
            return 0;
        }
        let trades = || self.trades.iter().filter(|it| places.contains(&it.place));
        let open = trades().map(|it| {
            let price = self.prices[it.contract].filter(|_| self.phase == 0);
            let worth = i64::from(it.held()) * price.unwrap_or(0);
            (it.cost_of_held() + i64::from(it.held()) - worth).max(0)
        });
        let realized: i64 = trades().map(Trade::realized).sum();
        (open.sum::<i64>() - realized).max(0)
    }

    fn does(&mut self, act: &Act) {
        // Nothing happens at the same moment as something else.
        self.bench.waits(Duration::from_nanos(1));
        match act {
            Act::Enters { .. } => self.enters(act),
            Act::Hears(account, share) => self.hears(*account, *share),
            Act::Restarts => {
                self.bench.restarts();
                self.reported = [None; 2];
            }
            Act::Waits(seconds) => self.passes(Duration::from_secs(*seconds)),
            Act::Trades(contract, price) => {
                self.prices[*contract] = *price;
                let name = CONTRACTS[*contract].to_owned();
                self.bench.prices.remove(&name);
                let price = price.map(|cents| (name, px(&in_dollars(cents))));
                self.bench.prices.extend(price);
            }
            Act::LaterThatDay if self.phase == 0 => {
                self.phase = 1;
                let since = Duration::from_nanos(self.bench.now().mono_ns.0.unsigned_abs());
                self.passes(CLOSE - since);
            }
            Act::LaterThatDay => {
                if self.phase == 1 {
                    self.phase = 2;
                    self.passes(NIGHT);
                }
            }
            Act::Fills(trade, ..)
            | Act::Raises(trade, ..)
            | Act::Settles(trade, _)
            | Act::Cancelled(trade)
            | Act::Sells(trade, ..)
            | Act::Corrects(trade, ..)
            | Act::Expires(trade) => {
                if !self.trades.is_empty() {
                    self.happens(trade.index(self.trades.len()), act);
                }
            }
        }
    }

    fn passes(&mut self, time: Duration) {
        self.bench.waits(time);
        for at in 0..self.bench.seats.len() {
            self.bench.step(at, What::Tick);
        }
    }

    fn enters(&mut self, act: &Act) {
        let Act::Enters {
            place,
            contract,
            qty,
            cents,
            is_automated,
            is_answered,
        } = *act
        else {
            panic!("{act:?}");
        };
        let (account, book) = PLACES[place];
        let price = in_dollars(cents);
        let asked = if is_automated {
            automated(CONTRACTS[contract], &price)
        } else {
            of(CONTRACTS[contract], with_target(manual(&price, qty)))
        };
        if self.phase > 0 {
            // The contracts trade no more. What stands in the rows is compared all the same.
            return;
        }
        let step = match self.bench.tries(on(account, asked), book) {
            Ok(step) => step,
            Err(reason) => return self.reaches(&reason.code.to_string()),
        };
        self.reaches("approved");
        let (entry, record) = created_in(&step).unwrap();
        let at = self.bench.seat_of(entry);
        assert_eq!(at, place);
        let sent = self.bench.step(at, What::Release(record));
        let created = self.bench.order(entry);
        let qty = created.terms.qty.get();
        if is_answered && !sent.commands.is_empty() {
            let report = self.bench.works_with(entry, qty, created.terms.price);
            self.bench.step(at, report);
        }
        self.trades.push(Trade {
            place,
            contract,
            entry,
            is_automated,
            terms: (qty, cents),
            raise: None,
            unanswered: None,
            ended_with: None,
            came_back: false,
            bought: vec![],
            sell: None,
            sold: vec![],
            has_expired: false,
        });
        self.keeps_to_the_capital();
    }

    /// 30 §5: "risk_capital − committed_risk ≥ 0 at every approval", in every account and book.
    fn keeps_to_the_capital(&self) {
        for (place, name) in PLACES.iter().enumerate() {
            let committed = self.committed(place);
            let capital = self.capital(place);
            let is_kept = committed == 0 || capital.is_some_and(|it| committed <= it);
            assert!(is_kept, "{committed} of {capital:?} in {name:?}");
        }
    }

    fn happens(&mut self, number: usize, act: &Act) {
        let trade = &self.trades[number];
        let (entry, filled) = (trade.entry, trade.filled());
        let is_over = trade.ended_with.is_some();
        let state = self.bench.state(entry);
        match *act {
            Act::Fills(_, qty, less) if self.phase == 0 => {
                // One that has ended for the venue's word can have filled before.
                let most = trade
                    .raise
                    .map_or(trade.terms.0, |it| it.0.max(trade.terms.0));
                let qty = qty.min(most.saturating_sub(filled));
                let cents = (trade.terms.1 - less).max(1);
                if qty > 0 {
                    self.fills(number, qty, cents);
                }
            }
            Act::Raises(_, more, dearer) if more > 0 || dearer > 0 => {
                let (qty, cents) = (trade.terms.0 + more, trade.terms.1 + dearer);
                let can_be = trade.raise.is_none() && !is_over && filled < qty;
                if self.phase == 0 && can_be && !trade.is_automated {
                    self.raises(number, qty, cents);
                }
            }
            Act::Settles(_, is_taken) => self.settles(number, is_taken, state),
            Act::Cancelled(_) if trade.raise.is_none() && !is_over => {
                self.bench
                    .is_said(entry, ReportedStatus::Cancelled, filled.into());
                if self.bench.state(entry) == OrderState::Cancelled {
                    self.trades[number].ended_with = Some(filled);
                }
            }
            Act::Sells(_, qty, cents) if self.phase == 0 => {
                let qty = qty.min(trade.held());
                if let Some(sell) = trade.sell.filter(|_| qty > 0) {
                    self.bench.fills(sell, qty.into(), &in_dollars(cents));
                    self.trades[number].sold.push((qty, cents));
                }
            }
            Act::Corrects(_, which, is_fewer, cents)
                if self.phase == 0 && trade.raise.is_none() && filled > 0 =>
            {
                let which = which.index(trade.bought.len());
                self.corrects(number, which, is_fewer, cents);
            }
            Act::Expires(_) if self.phase > 0 && trade.held() > 0 => {
                // The broker names all that the account holds in the contract.
                let one = (trade.place, trade.contract);
                let all = self.trades.iter_mut();
                let all = all.filter(|it| (it.place, it.contract) == one && it.held() > 0);
                let mut held = 0;
                for trade in all {
                    held += i64::from(trade.held());
                    trade.has_expired = true;
                }
                self.bench.ends(entry, held, ExpiryOutcome::Worthless);
            }
            _ => {}
        }
    }

    fn fills(&mut self, number: usize, qty: u32, cents: i64) {
        let entry = self.trades[number].entry;
        let step = self.bench.fills(entry, qty.into(), &in_dollars(cents));
        let id = self.bench.last_execution();
        let at = self.trades[number].place;
        // The step can make a sell for another trade too.
        let filled_in = step.records.iter().find_map(|record| match &record.event {
            Event::ExecutionConfirmed(confirmed) => confirmed.trade_id,
            _ => None,
        });
        let sell = step.records.iter().find_map(|record| match &record.event {
            Event::OrderCreated(created) if Some(created.trade_id) == filled_in => {
                Some((created.order_id, record.event_id))
            }
            _ => None,
        });
        // One that the account withdraws never gets to the venue, so nothing of it can fill.
        let sell = sell.filter(|(_, record)| {
            let sent = self.bench.step(at, What::Release(*record));
            !sent.commands.is_empty()
        });
        let trade = &mut self.trades[number];
        trade.sell = sell.map(|it| it.0).or(trade.sell);
        trade.bought.push(Bought {
            id,
            seq: 1,
            qty,
            cents,
        });
        let filled = trade.filled();
        if trade.ended_with.is_some_and(|ended| filled > ended) {
            // Its end was wrong, and the rest of it can fill too.
            trade.ended_with = None;
            trade.came_back = true;
            self.reaches("a late fill");
        }
        let trade = &mut self.trades[number];
        if trade.raise.is_none() && filled == trade.terms.0 {
            trade.ended_with = Some(filled);
        }
    }

    fn raises(&mut self, number: usize, qty: u32, cents: i64) {
        let entry = self.trades[number].entry;
        let step = match self.bench.raises(entry, qty, limit(&in_dollars(cents))) {
            Ok(step) => step,
            Err(reason) => return self.reaches(&format!("no raise: {}", reason.code)),
        };
        // The order is in no state for it.
        if step.refused.is_some() {
            return;
        }
        self.reaches("raised");
        let at = self.trades[number].place;
        let sent = self.bench.step(at, What::Release(step.records[0].event_id));
        assert_eq!(sent.commands.len(), 1);
        self.trades[number].raise = Some((qty, cents));
        self.keeps_to_the_capital();
    }

    fn settles(&mut self, number: usize, is_taken: bool, state: OrderState) {
        let trade = &self.trades[number];
        let (entry, filled) = (trade.entry, trade.filled());
        let Some((qty, cents)) = trade.raise.filter(|raise| filled < raise.0) else {
            return;
        };
        if is_taken {
            let terms = (qty, limit(&in_dollars(cents)));
            let report = self.bench.shows(entry, terms, filled.into());
            self.bench.step(trade.place, report);
            let trade = &mut self.trades[number];
            (trade.terms, trade.raise) = ((qty, cents), None);
            return;
        }
        // Nobody can tell what a refusal is about when nobody knows whether the change arrived.
        let unanswered = OrderState::Unknown(UnknownCause::ChangeUnanswered);
        let is_known = !matches!(state, OrderState::Unknown(_)) || state == unanswered;
        if is_known && filled <= trade.terms.0 {
            self.bench
                .is_said(entry, ReportedStatus::ChangeRefused, filled.into());
            // When all of the old quantity has filled, only the end of the order settles it.
            if filled == trade.terms.0 {
                self.bench
                    .is_said(entry, ReportedStatus::Filled, filled.into());
            }
            let trade = &mut self.trades[number];
            let raise = trade.raise.take();
            if filled == trade.terms.0 {
                (trade.unanswered, trade.ended_with) = (raise, Some(filled));
            }
        }
    }

    fn corrects(&mut self, number: usize, which: usize, is_fewer: bool, cents: i64) {
        let trade = &self.trades[number];
        let bought = &trade.bought[which];
        let (entry, id, seq) = (trade.entry, bought.id.clone(), bought.seq + 1);
        let can_be_fewer = trade.held() > 0 && bought.qty > 1;
        let (qty, cents) = match is_fewer {
            true if can_be_fewer => (bought.qty - 1, bought.cents),
            true => return,
            false => (bought.qty, cents),
        };
        self.bench
            .executes(entry, (&id, seq), qty.into(), &in_dollars(cents));
        let trade = &mut self.trades[number];
        trade.bought[which] = Bought {
            id,
            seq,
            qty,
            cents,
        };
        if let Some(raise) = trade.unanswered.take_if(|_| is_fewer) {
            (trade.terms, trade.ended_with) = (raise, Some(raise.0));
        }
        self.reaches("corrected");
    }

    fn reaches(&mut self, end: &str) {
        *self.reached.entry(end.to_owned()).or_default() += 1;
    }

    /// The rows say what this account of it all says, for one contract more on every account.
    fn is_alike(&mut self) {
        for (place, (account, book)) in PLACES.into_iter().enumerate() {
            let asked = on(account, manual("0.10", 1));
            let judged = self.bench.judge(asked, book);
            let mut values = Evidence::new();
            for check in &judged.checks {
                values.extend(check.values.clone());
            }
            let approved = judged.approval.is_some();
            drop(judged);
            let number = |name: &str| match &values[name] {
                EvidenceValue::Money(money) => {
                    assert_eq!(money.micros() % 1_000_000, 0, "{name}");
                    i64::try_from(money.micros() / 1_000_000).unwrap()
                }
                EvidenceValue::Integer(number) => *number,
                other => panic!("{name}: {other:?}"),
            };
            let all: &[usize] = if book == Book::Dry { &[2] } else { &[0, 1] };
            let trades = || self.trades.iter().filter(|it| all.contains(&it.place));
            let open = trades().filter(|it| it.held() + it.can_fill() > 0).count();
            let in_spy = trades().filter(|it| it.contract == 0);
            let in_spy: u32 = in_spy.map(|it| it.held() + it.can_fill()).sum();
            assert_eq!(number("committed_risk"), self.committed(place), "{place}");
            let lost = (self.lost_today(all), self.lost_today(&[place]));
            let counted = (number("daily_loss_owner"), number("daily_loss_account"));
            assert_eq!(counted, lost, "{place}");
            // What fills after the end of a trade is a new trade (T-FSM-139). As long as the rest
            // of its order can fill too, both count.
            let twice = trades().filter(|it| it.came_back && it.held() > 0 && it.can_fill() > 0);
            let most = open + twice.count();
            let positions = usize::try_from(number("open_positions") - 1).unwrap();
            assert!((open..=most).contains(&positions), "{positions} of {open}");
            assert_eq!(number("contract_qty"), 1 + i64::from(in_spy));
            // The account can count a gain as nothing, and never as more than it was.
            if let EvidenceValue::Money(capital) = &values["risk_capital"] {
                let most = self.capital(place).unwrap().max(0);
                assert!(capital.micros() <= i128::from(most) * 1_000_000);
            }
            if approved {
                self.keeps_to_the_capital();
                assert!(self.committed(place) + 10 <= self.capital(place).unwrap());
            }
        }
    }
}

/// The limits that the rails compare with, and the share of the capital that one trade may lose.
fn limits(bench: &mut Bench) -> BTreeMap<String, EvidenceValue> {
    let by_hand = bench.judge(manual("0.45", 1), Book::Paper);
    let mut limits: BTreeMap<_, _> = by_hand
        .checks
        .iter()
        .flat_map(|check| check.values.clone())
        .filter(|(name, _)| name.ends_with("_limit") && name != "entry_limit")
        .collect();
    drop(by_hand);
    let sized = bench.judge(automated(SPY, "0.45"), Book::Paper);
    let share = &sized.gates[0].record.values["risk_fraction"];
    limits.insert("risk_fraction".to_owned(), share.clone());
    limits
}

fn in_dollars(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

/// Gives how often each end was reached.
fn runs(acts: &[Act]) -> BTreeMap<String, u32> {
    let mut streak = Streak::new();
    for act in acts {
        streak.does(act);
        streak.is_alike();
    }
    streak.reached
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn t_rsk_005_committed_risk_never_exceeds_the_capital_in_a_losing_streak(
        acts in proptest::collection::vec(act(), 1..60)
    ) {
        // So that the shortest run that breaks is found.
        prop_assert!(std::panic::catch_unwind(|| runs(&acts)).is_ok());
    }

    /// 30 §8: neither wins nor losses move a limit or the share of the capital for one trade.
    #[test]
    fn t_rsk_008_no_streak_changes_a_limit(
        acts in proptest::collection::vec(act(), 1..60)
    ) {
        let mut streak = Streak::new();
        let before = limits(&mut streak.bench);
        prop_assert_eq!(before.len(), 6);
        for act in &acts {
            streak.does(act);
        }
        prop_assert_eq!(limits(&mut streak.bench), before);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(40_000))]

    #[test]
    #[ignore = "it takes minutes in a debug build"]
    fn t_rsk_005_deep_many_more_losing_streaks(
        acts in proptest::collection::vec(act(), 1..90)
    ) {
        prop_assert!(std::panic::catch_unwind(|| runs(&acts)).is_ok());
    }
}

/// A refusal that no run reaches is not tested.
#[test]
fn the_streaks_reach_an_approval_and_every_refusal() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;

    let mut runner = TestRunner::deterministic();
    let mut reached: BTreeMap<String, u32> = BTreeMap::new();
    for _ in 0..400 {
        let acts = proptest::collection::vec(act(), 1..60);
        let acts = acts.new_tree(&mut runner).unwrap().current();
        for (end, times) in runs(&acts) {
            *reached.entry(end).or_default() += times;
        }
    }
    for end in [
        "approved",
        "raised",
        "a late fill",
        "corrected",
        "SIZE_BELOW_ONE_CONTRACT",
        "RISK_BUDGET_EXCEEDED",
        "POSITION_COST_EXCEEDED",
        "INSUFFICIENT_BUYING_POWER",
        "BROKER_SUMMARY_STALE",
        "VENUE_NOT_READY",
        "RISK_COMMITTED_OVER_CAPITAL",
        "RISK_DAILY_LOSS",
        "RISK_MAX_POSITIONS",
        "RISK_MAX_QTY",
        "RISK_ORDER_RATE",
    ] {
        assert!(reached.contains_key(end), "{end}: {reached:?}");
    }
}

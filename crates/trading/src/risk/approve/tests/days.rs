//! Random days between summaries (30 §3): buys, partial sales, late reports, corrections, sales
//! that are taken back, summaries of every age and restarts. What an entry is judged by is worked
//! out a second time. A broker that has counted everything stands beside it, and never has less.

use super::between::{capital, power_row};
use super::*;
use proptest::prelude::*;
use proptest::sample::Index;

const SECOND: i64 = 1_000_000_000;
/// In cents, for each contract on each side.
const FEE: i64 = 65;

#[derive(Clone, Debug)]
enum Act {
    /// So many for so many cents. It is reported so many seconds late.
    Buys(i64, i64, i64),
    /// A part or all of what a trade has bought, in the same way.
    Sells(Index, i64, i64, i64),
    CorrectsTheBuy(Index, i64),
    /// With no contracts it is taken back.
    CorrectsTheSale(Index, i64, i64),
    Hears(i64, i64, OwnTime),
    Restarts,
}

#[derive(Clone, Copy, Debug)]
enum OwnTime {
    None,
    /// So many seconds after its receipt.
    After(i64),
    /// So many seconds after the last one was made.
    AfterTheLast(i64),
}

fn act() -> impl Strategy<Value = Act> {
    let trade = any::<Index>;
    let cents = || 5..200_i64;
    let late = || prop_oneof![2 => Just(0_i64), 1 => 1..8_i64];
    let own = prop_oneof![
        2 => Just(OwnTime::None),
        3 => Just(OwnTime::After(0)),
        1 => Just(OwnTime::After(3)),
        1 => Just(OwnTime::After(-3)),
        1 => (-1..=0_i64).prop_map(OwnTime::AfterTheLast),
    ];
    let money = (9_000_000..9_100_000_i64, 8_900_000..9_000_000_i64);
    prop_oneof![
        6 => (1..5_i64, cents(), late()).prop_map(|(qty, px, late)| Act::Buys(qty, px, late)),
        6 => (trade(), 1..5_i64, cents(), late())
            .prop_map(|(it, qty, px, late)| Act::Sells(it, qty, px, late)),
        2 => (trade(), cents()).prop_map(|(it, px)| Act::CorrectsTheBuy(it, px)),
        5 => (trade(), 0..5_i64, cents()).prop_map(|(it, qty, px)| Act::CorrectsTheSale(it, qty, px)),
        5 => (money, own).prop_map(|((equity, power), own)| Act::Hears(equity, power, own)),
        1 => Just(Act::Restarts),
    ]
}

/// An execution as it was reported last. The price is in cents for a share.
#[derive(Clone, Debug)]
struct Part {
    order_id: OrderId,
    id: String,
    seq: u32,
    at: i64,
    qty: i64,
    px: i64,
}

impl Part {
    fn amount(&self) -> i64 {
        self.px * 100 * self.qty
    }
}

/// Each trade has a contract of its own.
struct Trade {
    buy: Part,
    sell: OrderId,
    sale: Option<Part>,
}

impl Trade {
    fn open(&self) -> i64 {
        self.buy.qty - self.sale.as_ref().map_or(0, |it| it.qty)
    }

    /// In cents. `None` when nothing is sold.
    fn result(&self) -> Option<i64> {
        let sale = self.sale.as_ref().filter(|it| it.qty > 0)?;
        Some((sale.px - self.buy.px) * 100 * sale.qty - 2 * FEE * sale.qty)
    }
}

/// What a summary has counted of one trade.
#[derive(Clone, Default)]
struct Counted {
    result: Option<i64>,
    /// Whether something of the buy was open.
    is_open: bool,
    /// What the buy and the sale had moved for the broker: each amount that it can have been.
    moved: [Option<Vec<i64>>; 2],
}

impl Counted {
    /// What has moved since, when the broker had what is worst for us. It had no sale without its
    /// buy.
    fn least_moved(&self, now: [Option<(i64, i64)>; 2]) -> i64 {
        let now: i64 = now.iter().flatten().map(|it| it.1).sum();
        let [buys, sales] = self
            .moved
            .each_ref()
            .map(|it| it.clone().unwrap_or(vec![0]));
        let both = buys
            .iter()
            .flat_map(|buy| sales.iter().map(move |sale| (buy, sale)));
        let can_be = both.filter(|(buy, sale)| **buy != 0 || **sale == 0);
        can_be.map(|(buy, sale)| now - buy - sale).min().unwrap()
    }
}

struct Told {
    equity: i64,
    power: i64,
    made: i64,
    has_its_own_time: bool,
    counted: Vec<Counted>,
    lowest: i64,
    least: i64,
    /// Whether this is the true money of the moment in which it came in.
    is_exact: bool,
}

/// The equity, the buying power, what an entry finds taken of it, and the least that a broker has.
type Money4 = (i64, i64, i64, Option<i64>);

impl Told {
    fn at_receipt(trades: &[Trade], made: i64) -> Vec<Counted> {
        let of = |it: &Trade| Counted {
            result: it.result(),
            is_open: it.open() > 0,
            moved: it.moves().map(|part| {
                let (at, amount) = part?;
                (at < made).then_some(vec![amount])
            }),
        };
        trades.iter().map(of).collect()
    }

    fn follows(&mut self, trades: &[Trade]) -> Money4 {
        self.counted.resize(trades.len(), Counted::default());
        let (mut lost, mut taken, mut gone) = (0, 0, 0);
        let (made, is_own) = (self.made, self.has_its_own_time);
        for (trade, counted) in trades.iter().zip(&mut self.counted) {
            let buy = &trade.buy;
            let brought = trade.result().unwrap_or(0);
            if trade.sale.as_ref().is_some_and(|it| it.at > made) {
                lost += (-brought).max(0);
            } else if let Some(sale) = &trade.sale {
                let is_own = is_own && sale.at < made;
                if sale.at == made {
                    counted.result = counted.result.map(|it| it.max(0));
                }
                if counted.result.is_none() && trade.result().is_some() {
                    counted.result = Some(if is_own { brought } else { brought.max(0) });
                }
                lost += (counted.result.unwrap_or(0) - brought).max(0);
            }
            if buy.at >= made || !is_own && !counted.is_open {
                taken += buy.px * 100 * trade.open();
            }
            for (part, moved) in trade.moves().into_iter().zip(&mut counted.moved) {
                let Some((at, amount)) = part else { continue };
                moved.get_or_insert(if at > made {
                    vec![0]
                } else if is_own && at < made {
                    vec![amount]
                } else {
                    vec![0, amount]
                });
            }
            gone += counted.least_moved(trade.moves());
        }
        self.lowest = self.lowest.min(self.equity - lost);
        let left = self.power - (self.equity - self.lowest);
        self.least = self.least.min(left);
        // The bound of 30 §4 has no fees in it. They are less than the cheapest contract costs.
        let fees: i64 = trades.iter().map(|it| 2 * FEE * it.buy.qty).sum();
        let broker = self.is_exact.then_some(self.power + gone + fees);
        (self.lowest, self.least, taken, broker)
    }
}

impl Trade {
    /// When the money of the buy and of the sale moved, and how much.
    fn moves(&self) -> [Option<(i64, i64)>; 2] {
        let sale = self.sale.as_ref().map(|it| (it.at, it.amount()));
        [Some((self.buy.at, -self.buy.amount())), sale]
    }
}

struct Day {
    bench: Bench,
    trades: Vec<Trade>,
    /// A summary from before this counts no more.
    since: i64,
    told: Option<Told>,
    /// When something was corrected that no later summary has followed yet.
    corrected: Option<i64>,
}

impl Day {
    fn new() -> Self {
        let mut bench = Bench::new();
        bench.fees = Some(costs("0.65"));
        let settings = &mut bench.settings;
        settings.risk_max_position_cost_pct = pct("100");
        settings.risk_max_open_positions = u32::MAX;
        settings.risk_max_daily_loss_owner = usd("1000000");
        settings.risk_max_daily_loss_account = usd("1000000");
        let since = bench.now().ts_ns.0;
        bench.seats = vec![bench.seat(PAPER)];
        Self {
            bench,
            trades: vec![],
            since,
            told: None,
            corrected: None,
        }
    }

    fn now(&self) -> i64 {
        self.bench.now().ts_ns.0
    }

    fn does(&mut self, act: &Act) {
        self.bench.waits(Duration::from_secs(1));
        let now = self.now();
        match *act {
            Act::Buys(qty, px, late) => self.buys(qty, px, now - late * SECOND),
            Act::Sells(at, qty, px, late) if !self.trades.is_empty() => {
                let trade = at.get_mut(&mut self.trades);
                if trade.sale.is_none() {
                    let sale = Part {
                        order_id: trade.sell,
                        id: String::new(),
                        seq: 1,
                        at: (now - late * SECOND).max(trade.buy.at + SECOND).min(now),
                        qty: qty.min(trade.buy.qty),
                        px,
                    };
                    self.bench.happened = Some(TsNs(sale.at));
                    self.bench.fills(sale.order_id, sale.qty, &in_dollars(px));
                    let id = self.bench.last_execution();
                    trade.sale = Some(Part { id, ..sale });
                }
            }
            Act::CorrectsTheBuy(at, px) if !self.trades.is_empty() => {
                let buy = &mut at.get_mut(&mut self.trades).buy;
                let qty = buy.qty;
                corrects(&mut self.bench, buy, qty, px);
                self.corrected = Some(now);
            }
            Act::CorrectsTheSale(at, qty, px) if !self.trades.is_empty() => {
                let trade = at.get_mut(&mut self.trades);
                let qty = qty.min(trade.buy.qty);
                if let Some(sale) = &mut trade.sale {
                    corrects(&mut self.bench, sale, qty, px);
                    self.corrected = Some(now);
                }
            }
            Act::Hears(equity, power, own) => self.hears((equity, power), own, now),
            Act::Restarts => {
                self.bench.restarts();
                let held = self.trades.iter().map(|it| (it.buy.order_id, it.open()));
                self.bench.signs_in(&held.collect::<Vec<_>>());
                (self.told, self.corrected, self.since) = (None, None, now);
            }
            _ => {}
        }
    }

    fn buys(&mut self, qty: i64, px: i64, at: i64) {
        let contract = format!("SPY:SPY:20261112:{}:C", 600 + self.trades.len());
        let count = u32::try_from(qty).unwrap();
        let asked = || of(&contract, with_target(manual(&in_dollars(px), count)));
        if self.bench.judge(asked(), Book::Paper).approval.is_none() {
            return;
        }
        let order_id = self.bench.enters(asked(), Book::Paper).order_id;
        self.bench.happened = Some(TsNs(at));
        let step = self.bench.fills(order_id, qty, &in_dollars(px));
        let id = self.bench.last_execution();
        let (sell, record) = created_in(&step).unwrap();
        self.bench.sends(sell, record);
        let seq = 1;
        self.trades.push(Trade {
            buy: Part {
                order_id,
                id,
                seq,
                at,
                qty,
                px,
            },
            sell,
            sale: None,
        });
    }

    fn hears(&mut self, (equity, power): (i64, i64), own: OwnTime, now: i64) {
        let last = self.told.as_ref().map_or(self.since, |it| it.made);
        let own = match own {
            OwnTime::None => None,
            OwnTime::After(seconds) => Some(now + seconds * SECOND),
            OwnTime::AfterTheLast(seconds) => Some(last + seconds * SECOND),
        };
        let money = (in_dollars(equity), in_dollars(power));
        self.bench.hears_from((&money.0, &money.1), own.map(TsNs));
        let made = own.unwrap_or(now).min(now);
        if made < last {
            return;
        }
        match &mut self.told {
            Some(told) if made == told.made && own.is_some() => {
                told.equity = told.equity.min(equity);
                told.power = told.power.min(power);
                told.is_exact = false;
            }
            told => {
                self.corrected = self.corrected.filter(|at| made <= *at);
                *told = Some(Told {
                    equity,
                    power,
                    made,
                    has_its_own_time: own.is_some(),
                    counted: Told::at_receipt(&self.trades, made),
                    lowest: equity,
                    least: power,
                    is_exact: made == now,
                });
            }
        }
    }

    fn is_as_expected(&mut self) {
        let expected = self.told.as_mut().map(|it| it.follows(&self.trades));
        let Some((equity, power, taken, broker)) = expected else {
            assert_eq!(capital(&mut self.bench), "VENUE_NOT_READY");
            return;
        };
        if self.corrected.is_some() {
            assert_eq!(capital(&mut self.bench), "BROKER_SUMMARY_STALE");
            return;
        }
        assert_eq!(capital(&mut self.bench), in_dollars(equity));
        let money = |cents: i64| EvidenceValue::Money(usd(&in_dollars(cents)));
        // The entry itself costs one dollar.
        let expected = (money(power), money(taken + 100));
        assert_eq!(power_row(&mut self.bench, "0.01", 1), expected);
        if let Some(broker) = broker {
            assert!(power - taken <= broker, "{power} - {taken} for {broker}");
        }
    }
}

fn corrects(bench: &mut Bench, part: &mut Part, qty: i64, px: i64) {
    (part.seq, part.qty, part.px) = (part.seq + 1, qty, px);
    bench.happened = Some(TsNs(part.at));
    bench.executes(part.order_id, (&part.id, part.seq), qty, &in_dollars(px));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(600))]

    #[test]
    fn t_rsk_001_a_random_day_never_counts_on_more_than_the_broker_has(
        acts in proptest::collection::vec(act(), 1..40),
    ) {
        // So that the shortest one is shown.
        prop_assert!(std::panic::catch_unwind(|| runs(&acts)).is_ok());
    }
}

fn runs(acts: &[Act]) {
    let mut day = Day::new();
    day.does(&Act::Hears(9_050_000, 9_000_000, OwnTime::After(0)));
    for act in acts {
        day.does(act);
        day.is_as_expected();
    }
}

fn in_dollars(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

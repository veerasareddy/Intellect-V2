//! The account with the registry that ships and with the simulated broker, wired as the trading
//! core will wire them: what the broker did with the money and the contracts, the ledger has too.

#![cfg(test)]
#![forbid(unsafe_code)]

use adapters::sim::{SimBroker, SimSettings};
use adapters::venue::ExecutionVenue;
use intellect_core::contract::{ContractId, Holding, OptionSeries, VenueContractRef};
use intellect_core::enums::{Book, Environment};
use intellect_core::event::{Event, ReceiptIssued, Record};
use intellect_core::id::{ConfigVersion, DecisionId, OrderId, SeededIds};
use intellect_core::market_types::{
    FeedEpoch, HistoryState, OptionFigures, OptionState, Quote, QuoteSide, Timed,
};
use intellect_core::num::{CurrencyCode, Money, Pct, Px, Qty};
use intellect_core::reason::{Evidence, EvidenceValue, Reason};
use intellect_core::scope::{AccountRef, VenueId};
use intellect_core::signal_types::{EntryMarket, OrderPrice, Ticket};
use intellect_core::time::{MonoNs, TsNs, VirtualClock};
use intellect_core::trading_types::{
    AccountSummary, CancelCause, DurableCommand, LedgerAccount, NativeId, OrderClass, OrderLookup,
    Posting, QuestionNo, ReplaceMode, VenueCapabilities, VenueQuery, VenueReport,
};
use market::registry::Registry;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;
use trading::account::{
    Account, Input, LadderSettings, MaxHoldAction, Refusal, ShieldSettings, Step, Waits, What,
    Wiring,
};
use trading::risk::intent::{ApprovedIntent, Entry, Intent};

const CALL: &str = "SPXW:SPX:20261228:5900:C";
const FUND_CALL: &str = "SPY:SPY:20261228:590:C";
/// The simulated broker charges what this one would.
const STANDS_FOR: VenueId = VenueId::Ibkr;
/// It expires before the first record of its class begins.
const NO_RECORD: &str = "SPXW:SPX:20261112:5900:C";
const SECOND: i64 = 1_000_000_000;

fn px(text: &str) -> Px {
    text.parse().unwrap()
}

fn usd(dollars: i128) -> Money {
    Money::from_micros(dollars * 1_000_000, CurrencyCode::Usd)
}

fn contract(text: &str) -> ContractId {
    text.parse().unwrap()
}

fn simulated() -> AccountRef {
    AccountRef::new(VenueId::Sim, Environment::Paper, "RUN1").unwrap()
}

fn series(
    registry: &Registry,
    id: &ContractId,
    version: NonZeroU32,
) -> Result<OptionSeries, Reason> {
    let series = registry.series_version(id.underlying(), id.class(), id.expiry(), version);
    series.map_err(|refusal| refusal.reason())
}

fn a_shield() -> ShieldSettings {
    let percent = |of: &str| of.parse::<Pct>().unwrap();
    ShieldSettings {
        hard_stop: percent("0.60"),
        last_valid_hard_stop: None,
        time_stop: Duration::from_secs(900),
        time_stop_trail: percent("0.05"),
        time_stop_negative_trail: percent("0.02"),
        extension: Duration::from_secs(300),
        extension_loss: None,
        soft_stop: None,
        max_hold: Duration::from_secs(3_600),
        max_hold_action: MaxHoldAction::MarketSell,
        stale_sell_gap: None,
    }
}

struct Station {
    registry: Registry,
    capabilities: VenueCapabilities,
    clock: Arc<VirtualClock>,
    /// Four hours before the contracts of the tests trade for the last time.
    start: i64,
    now: i64,
    ids: SeededIds,
    broker: SimBroker,
    account: Option<Account>,
    records: Vec<Record>,
    /// Of each step, its records in short.
    kinds: Vec<Vec<String>>,
    summary: Option<AccountSummary>,
}

/// The type of a record, and of a trade the state that it goes to.
fn in_short(event: &Event) -> String {
    match event {
        Event::TradeStateChanged(changed) => changed.state.to_string(),
        event => format!("{:?}", event.event_type()),
    }
}

impl Station {
    fn new() -> Self {
        let registry = Registry::shipped().unwrap();
        let first = series(&registry, &contract(CALL), NonZeroU32::MIN).unwrap();
        let start = first.times.last_trade().0 - 4 * 3_600 * SECOND;
        let clock = Arc::new(VirtualClock::new(TsNs(start), MonoNs(0)));
        let capabilities = VenueCapabilities {
            replace_mode: ReplaceMode::AtomicAmend,
            lookup: OrderLookup::ByNativeId,
            knows_ended_orders: true,
            day_orders: vec![
                OrderClass::Entry,
                OrderClass::Target,
                OrderClass::StopLadder,
                OrderClass::OwnerExit,
            ],
        };
        let broker = broker(&registry, &capabilities, &clock, usd(100_000));
        let mut station = Self {
            registry,
            capabilities,
            clock,
            start,
            now: 0,
            ids: SeededIds::new(1),
            broker,
            account: Some(Account::new(simulated())),
            records: Vec::new(),
            kinds: Vec::new(),
            summary: None,
        };
        station.broker.connect(None);
        station
    }

    fn wait(&mut self, ns: i64) {
        self.now += ns;
        self.clock
            .set(TsNs(self.start + self.now), MonoNs(self.now));
        self.listen();
    }

    /// Every report of the broker goes to the account. Its commands go back only when their records
    /// are kept.
    fn listen(&mut self) {
        while let Some(event) = self.broker.next_event() {
            if let VenueReport::AccountSummary(summary) = &event.report {
                self.summary = Some(summary.clone());
            }
            self.step(What::Report(Box::new(event.report)));
        }
    }

    fn step(&mut self, what: What) -> Step {
        let input = Input {
            ts_ns: TsNs(self.start + self.now),
            mono_ns: MonoNs(self.now),
            command: None,
            what,
        };
        let mut wiring = Wiring {
            ids: &mut self.ids,
            identify: &mut |order_id| self.broker.identify(order_id),
            series: &|id, version| series(&self.registry, id, version),
            fees: &|underlying| self.registry.fees(underlying, STANDS_FOR).cloned(),
            // The simulated broker names the price of a settlement itself.
            official_close: &|_, _| None,
            session: &|_, _| Ok("20260105".parse().unwrap()),
            capabilities: &self.capabilities,
            cancels_remainder: &|_| false,
            ladder: &|_| LadderSettings {
                fresh_bid_max_age: Duration::from_secs(15),
                ticks_below_bid: 2,
                rung_interval: Duration::from_secs(1),
                reprices: 3,
            },
            qualified_bid: &|_, _, _| None,
            // The owner watches over these trades. They are asked for all the same, because the
            // owner reads what a hand-back would do.
            shield: &|_, _| a_shield(),
            market_time: &|_, _, _| None,
            liquidation_offset: &|_| Duration::ZERO,
            holds_to_settlement: &|_| false,
            can_record: true,
            only_less_risk: false,
            is_replaying: false,
            hang_limit: Duration::ZERO,
            waits: Waits {
                ack_timeout: Duration::from_secs(3),
                replace_gap: Duration::from_secs(2),
                fee_report: Duration::from_secs(30 * 60),
                unknown_min_settle: Duration::from_secs(60),
                settlement_report: Duration::from_secs(24 * 3_600),
                reconcile: Duration::from_secs(5),
            },
        };
        let account = self.account.take().unwrap();
        let (account, mut step) = account.step(input, &mut wiring).unwrap();
        self.account = Some(account);
        self.records.extend(step.records.iter().cloned());
        self.kinds
            .push(step.records.iter().map(|it| in_short(&it.event)).collect());
        for command in step.commands.drain(..) {
            self.broker
                .send(DurableCommand::after_durable_record(command));
        }
        for query in step.queries.drain(..) {
            self.broker.ask(query);
        }
        step
    }

    /// The market shows this ask, for enough contracts, and a bid below it.
    fn show(&mut self, of: &str, bid: &str, ask: &str) {
        let side = |price| {
            Some(Timed {
                value: QuoteSide {
                    price: px(price),
                    size: Some(Qty::new(100)),
                },
                source_ts: None,
                recv_ts: TsNs(self.start + self.now),
                epoch: FeedEpoch(1),
                seq: None,
            })
        };
        self.broker.quote(&OptionState {
            contract: contract(of),
            quote: Quote {
                bid: side(bid),
                ask: side(ask),
            },
            qualified: Ok(()),
            bid_qualified: Ok(()),
            last: None,
            greeks: None,
            open_interest: None,
            history: HistoryState::Complete,
            charts: Vec::new(),
        });
    }

    fn enter(&mut self, of: &str, qty: u32) -> Step {
        let intent = intent(of, qty, self.start + self.now);
        self.step(What::Entry {
            approved: Box::new(ApprovedIntent::for_tests(intent)),
            reference: VenueContractRef::new(VenueId::Sim, of, NonZeroU32::MIN).unwrap(),
        })
    }

    /// Buys at the market and waits until all is reported.
    fn buy(&mut self, of: &str, qty: u32) -> OrderId {
        let step = self.enter(of, qty);
        assert_eq!(step.refused, None);
        let created = |record: &Record| match &record.event {
            Event::OrderCreated(created) => Some((created.order_id, record.event_id)),
            _ => None,
        };
        let (order_id, record) = step.records.iter().find_map(created).unwrap();
        self.step(What::Release(record));
        self.wait(SECOND);
        order_id
    }

    /// The steps since then that made a record.
    fn kinds_since(&self, known: usize) -> Vec<Vec<String>> {
        let steps = self.kinds.iter().skip(known);
        steps.filter(|kinds| !kinds.is_empty()).cloned().collect()
    }

    /// What the entries of the ledger add up to on the accounts that `is_it` names.
    fn balance(&self, is_it: impl Fn(&LedgerAccount) -> bool) -> i128 {
        let entries = self
            .records
            .iter()
            .filter_map(|record| match &record.event {
                Event::LedgerEntryPosted(entry) => Some(&entry.lines),
                _ => None,
            });
        let lines = entries.flatten().filter(|line| is_it(&line.account));
        lines
            .map(|line| match line.amount {
                Posting::Debit(amount) => amount.micros(),
                Posting::Credit(amount) => -amount.micros(),
            })
            .sum()
    }

    /// The open contracts of all trades by their allocations.
    fn open(&self, of: &str) -> i64 {
        let holding = Holding::Contract(contract(of));
        let mut open = std::collections::BTreeMap::new();
        for record in &self.records {
            if let Event::AllocationChanged(changed) = &record.event
                && changed.allocation.exposure.holding == holding
            {
                open.insert(changed.allocation.trade_id, changed.open_qty.get());
            }
        }
        open.values().sum()
    }

    fn receipts(&self) -> Vec<ReceiptIssued> {
        let receipts = self.records.iter();
        let receipts = receipts.filter_map(|record| match &record.event {
            Event::ReceiptIssued(receipt) => Some(receipt.clone()),
            _ => None,
        });
        receipts.collect()
    }

    /// Every number of the order that the engine gave to the broker.
    fn native_ids(&self) -> Vec<u64> {
        let ids = self
            .records
            .iter()
            .filter_map(|record| match &record.event {
                Event::OrderCreated(created) => created.identity.native_order_id.as_ref(),
                _ => None,
            });
        ids.map(|id| id.to_string().parse().unwrap()).collect()
    }
}

fn broker(
    registry: &Registry,
    capabilities: &VenueCapabilities,
    clock: &Arc<VirtualClock>,
    starting_capital: Money,
) -> SimBroker {
    let settings = SimSettings {
        account: simulated(),
        starting_capital,
        slippage_ticks: 1,
        latency_ms: 250,
        capabilities: capabilities.clone(),
    };
    let mut broker = SimBroker::new(settings, clock.clone()).unwrap();
    for text in [CALL, FUND_CALL] {
        let id = contract(text);
        let fees = registry.fees(id.underlying(), STANDS_FOR).unwrap();
        let series = series(registry, &id, NonZeroU32::MIN).unwrap();
        broker.list(series, fees.clone());
    }
    broker
}

fn intent(of: &str, qty: u32, now: i64) -> Intent {
    let bytes = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
    Intent {
        entry: Entry::Manual {
            decision_id: DecisionId::from_bytes(bytes).unwrap(),
            config: ConfigVersion::of(1, b"{}"),
            ticket: Ticket {
                account: simulated(),
                contract: contract(of),
                series_version: NonZeroU32::MIN,
                qty: NonZeroU32::new(qty).unwrap(),
                price: OrderPrice::Market,
                target: None,
                wealth_plan: None,
                market: EntryMarket {
                    at: TsNs(now),
                    underlying: None,
                    atm_strike: None,
                    quote: Quote::default(),
                    greeks: None,
                    vix: None,
                    figures: OptionFigures::default(),
                },
            },
        },
        book: Book::Paper,
        risk_capital: usd(100_000),
        bounds: Evidence::new(),
        rails: Evidence::from([("open_positions".to_owned(), EvidenceValue::Integer(1))]),
        reservation: usd(5_000),
        expires_at: TsNs(now + 2 * SECOND),
    }
}

#[test]
fn the_ledger_has_the_money_and_the_contracts_that_the_broker_has() {
    let mut station = Station::new();
    station.show(CALL, "3.90", "4.00");
    station.show(FUND_CALL, "1.98", "2.00");
    station.buy(CALL, 3);
    station.buy(FUND_CALL, 2);
    station.buy(CALL, 1);
    assert_eq!((station.open(CALL), station.open(FUND_CALL)), (4, 2));

    // The fees are in it, and they are not in the cost of the position.
    let fees = |account: &LedgerAccount| {
        matches!(
            account,
            LedgerAccount::Commission | LedgerAccount::ExchangeFees
        )
    };
    assert!(station.balance(fees) > 0);
    let is_cash = |account: &LedgerAccount| *account == LedgerAccount::Cash;
    let cash = station.summary.as_ref().unwrap().cash.unwrap();
    assert_eq!(
        cash.micros(),
        usd(100_000).micros() + station.balance(is_cash)
    );
    // One tick above the ask: 4.10 for SPXW and 2.01 for SPY.
    let is_position = |account: &LedgerAccount| matches!(account, LedgerAccount::Position(_));
    assert_eq!(
        station.balance(is_position),
        usd(4 * 410 + 2 * 201).micros()
    );
    assert_eq!(station.balance(|_| true), 0);

    // The broker says all of it again.
    let known = station.records.len();
    let start = TsNs(station.start);
    for query in [
        VenueQuery::Executions {
            no: QuestionNo(1),
            account: simulated(),
            since: start,
        },
        VenueQuery::Orders {
            no: QuestionNo(2),
            account: simulated(),
        },
    ] {
        station.broker.ask(query);
    }
    station.wait(SECOND);
    assert_eq!(station.records.len(), known);
}

/// The trade stands before its order, and it follows the order and the ledger in their own step. No
/// reader ever sees one without the other.
#[test]
fn a_trade_follows_the_broker_in_the_step_of_each_report() {
    let mut station = Station::new();
    station.show(CALL, "3.90", "4.00");
    station.buy(CALL, 1);
    let leaves = [
        &["TradePlanned", "OrderCreated"][..],
        &["OrderSubmitted", "ENTRY_WORKING"],
        &["OrderAcked"],
    ];
    let fills = [
        &[
            "ExecutionConfirmed",
            "LedgerEntryPosted",
            "AllocationChanged",
            "RiskReservationReleased",
            "OPEN",
        ][..],
        &["CommissionReported", "LedgerEntryPosted"],
    ];
    assert_eq!(station.kinds_since(0), [&leaves[..], &fills].concat());

    // Nobody sells this one, so the order rests until the owner ends it.
    let known = station.kinds.len();
    let order_id = station.buy(FUND_CALL, 1);
    let cause = CancelCause::Owner;
    let step = station.step(What::Cancel { order_id, cause });
    station.step(What::Release(step.records[0].event_id));
    station.wait(SECOND);
    let ends = [
        &["OrderCancelRequested"][..],
        &["OrderCancelled", "RiskReservationReleased", "ABANDONED"],
    ];
    let expected = [&leaves[..], &ends].concat();
    assert_eq!(station.kinds_since(known), expected);
}

/// Scenario 37, and the same for an option that delivers shares: the close comes from the calendar
/// of the registry, and the value from the settlement report of the broker.
#[test]
fn a_long_option_held_to_its_settlement_has_one_final_receipt() {
    let shares = &["TradePlanned", "OPEN", "AllocationChanged"][..];
    for (of, underlying, delivered, gross) in [
        // Two bought at 4.10 are worth 12.34.
        (CALL, "5912.34", &[][..], 2 * 824),
        // Two bought at 2.01 are worth 1.50, and their shares are a trade from elsewhere.
        (FUND_CALL, "591.50", shares, -2 * 51),
    ] {
        let mut station = Station::new();
        station.show(CALL, "3.90", "4.00");
        station.show(FUND_CALL, "1.98", "2.00");
        station.buy(of, 2);
        let id = contract(of);
        let series = series(&station.registry, &id, NonZeroU32::MIN).unwrap();
        let until = |station: &Station, at: TsNs| at.0 - station.start - station.now;

        // The calendar says that it trades no more. Nothing says yet what it is worth.
        let known = station.kinds.len();
        let left = until(&station, series.times.last_trade());
        station.wait(left - 1);
        station.step(What::Tick);
        assert_eq!(station.kinds_since(known), [[""; 0]; 0]);
        station.wait(1);
        station.step(What::Tick);
        assert_eq!(station.kinds_since(known), [["EXPIRY_PENDING_SETTLEMENT"]]);
        let left = until(&station, series.times.settlement());
        station.wait(left.max(0) + SECOND);
        station.step(What::Tick);
        assert!(station.receipts().is_empty());

        let settled = station
            .broker
            .settle(id.class(), id.expiry(), px(underlying));
        assert_eq!(settled, Ok(()));
        station.wait(SECOND);
        // The broker is asked what it holds now.
        station.wait(SECOND);
        let booked = [
            "ExecutionConfirmed",
            "LedgerEntryPosted",
            "AllocationChanged",
        ];
        let expected = [
            vec!["EXPIRY_PENDING_SETTLEMENT"],
            [&booked, delivered].concat(),
            vec!["CommissionReported"],
            vec![
                "FLAT_PENDING_FINAL",
                "ReceiptIssued",
                "ReceiptIssued",
                "CLOSED_FINAL",
            ],
        ];
        assert_eq!(station.kinds_since(known), expected);
        let receipts = station.receipts();
        let statuses = receipts.iter().map(|it| it.status.to_string());
        assert_eq!(statuses.collect::<Vec<_>>(), ["PROVISIONAL", "FINAL"]);
        assert_eq!(receipts[1].figures.gross, usd(gross));
        assert_eq!(station.open(of), 0);
        let is_cash = |account: &LedgerAccount| *account == LedgerAccount::Cash;
        let cash = station.summary.as_ref().unwrap().cash.unwrap();
        assert_eq!(
            cash.micros(),
            usd(100_000).micros() + station.balance(is_cash)
        );
        assert_eq!(station.balance(|_| true), 0);
    }
}

#[test]
fn an_entry_without_a_record_in_the_registry_is_refused_by_name() {
    let mut station = Station::new();
    let step = station.enter(NO_RECORD, 1);
    let version = NonZeroU32::MIN;
    let reason = series(&station.registry, &contract(NO_RECORD), version).unwrap_err();
    assert_eq!(step.refused, Some(Refusal::Because(reason)));
    assert_eq!(station.records, []);
}

/// The broker of a DRY book is made anew at a restart. It gets back what the journal has: the
/// series, then the position, and the last native order id.
#[test]
fn a_broker_that_is_made_anew_goes_on_with_the_position_and_the_numbers() {
    let mut station = Station::new();
    station.show(CALL, "3.90", "4.00");
    station.buy(CALL, 3);
    let last: NativeId = station.native_ids()[0].to_string().parse().unwrap();

    let cash = station.summary.as_ref().unwrap().cash.unwrap();
    let held = Money::from_micros(cash.micros() + usd(3 * 410).micros(), CurrencyCode::Usd);
    let mut anew = broker(
        &station.registry,
        &station.capabilities,
        &station.clock,
        held,
    );
    let holding = Holding::Contract(contract(CALL));
    anew.hold(holding, Qty::new(3), px("4.10")).unwrap();
    anew.connect(Some(&last));
    station.broker = anew;
    station.wait(SECOND);

    station.show(CALL, "3.90", "4.00");
    station.buy(CALL, 1);
    let [first, second] = station.native_ids()[..] else {
        panic!("two orders were sent");
    };
    assert!(first < second);
    assert_eq!(station.open(CALL), 4);
    let is_cash = |account: &LedgerAccount| *account == LedgerAccount::Cash;
    let cash = station.summary.as_ref().unwrap().cash.unwrap();
    assert_eq!(
        cash.micros(),
        usd(100_000).micros() + station.balance(is_cash)
    );
}

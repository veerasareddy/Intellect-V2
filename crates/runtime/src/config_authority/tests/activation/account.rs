//! A value that waits until its scope is flat, over a real account: what is open is what the
//! account says of itself.

use super::*;
use intellect_core::contract::{ContractId, VenueContractRef};
use intellect_core::enums::{Book, Environment};
use intellect_core::id::{ConfigVersion, DecisionId, SeededIds};
use intellect_core::market_types::{OptionFigures, Quote};
use intellect_core::reason::{Evidence, EvidenceValue, Reason};
use intellect_core::scope::AccountRef;
use intellect_core::signal_types::{EntryMarket, OrderPrice, Ticket};
use intellect_core::trading_types::{
    NativeOrderIdentity, OrderClass, OrderLookup, ReplaceMode, VenueCapabilities,
};
use market::registry::Registry;
use std::num::NonZeroU32;
use std::time::Duration;
use trading::account::{Account, Input, LadderSettings, Step, Waits, What, Wiring};
use trading::risk::intent::{ApprovedIntent, Entry as Ordered, Intent};

const CALL: &str = "SPXW:SPX:20261228:5900:C";
const ONE: NonZeroU32 = NonZeroU32::MIN;

/// The account of the simulator, and what it needs for a step.
struct Desk {
    registry: Registry,
    ids: SeededIds,
    account: Option<Account>,
    /// Four hours before the contract trades for the last time.
    now: TsNs,
}

impl Desk {
    fn new() -> Self {
        let registry = Registry::shipped().unwrap();
        let id: ContractId = CALL.parse().unwrap();
        let series = registry.series_version(id.underlying(), id.class(), id.expiry(), ONE);
        let end = series.unwrap().times.last_trade();
        Self {
            registry,
            ids: SeededIds::new(1),
            account: Some(Account::new(simulated())),
            now: TsNs(end.0 - 4 * 3_600 * 1_000_000_000),
        }
    }

    fn step(&mut self, what: What) -> Step {
        let input = Input {
            ts_ns: self.now,
            mono_ns: MonoNs(0),
            command: None,
            what,
        };
        let registry = &self.registry;
        let wait = Duration::from_secs(60);
        let mut wiring = Wiring {
            ids: &mut self.ids,
            identify: &mut |_| {
                Some(NativeOrderIdentity {
                    connection: "RUN".parse().unwrap(),
                    native_order_id: Some("1".parse().unwrap()),
                    client_ref: None,
                })
            },
            series: &|id, version| {
                let series =
                    registry.series_version(id.underlying(), id.class(), id.expiry(), version);
                series.map_err(|refusal| refusal.reason())
            },
            fees: &|underlying| registry.fees(underlying, VenueId::Ibkr).cloned(),
            official_close: &|_, _| None,
            session: &|_, _| Ok("20261228".parse().unwrap()),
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
                fresh_bid_max_age: wait,
                ticks_below_bid: 2,
                rung_interval: wait,
                reprices: 3,
            },
            qualified_bid: &|_, _, _| None,
            shield: &|_, _| panic!("the owner watches over these trades"),
            market_time: &|_, _, _| None,
            liquidation_offset: &|_| Duration::ZERO,
            holds_to_settlement: &|_| false,
            can_record: true,
            only_less_risk: false,
            is_replaying: false,
            hang_limit: Duration::ZERO,
            waits: Waits {
                ack_timeout: wait,
                replace_gap: wait,
                fee_report: wait,
                unknown_min_settle: wait,
                settlement_report: wait,
                reconcile: wait,
            },
        };
        let account = self.account.take().unwrap();
        let (account, step) = account.step(input, &mut wiring).unwrap();
        self.account = Some(account);
        assert_eq!(step.refused, None);
        step
    }

    /// The engine as it sees this account. The other venues have nothing open.
    fn seen(&self) -> Vec<SeenVenue> {
        let open = self.account.as_ref().unwrap().not_flat().into_iter();
        let open: Vec<_> = open.map(|it| it.underlying).collect();
        let mut venues = seen(&[]);
        for venue in &mut venues {
            if venue.venue == VenueId::Sim {
                venue.accounts = vec![Some(open.clone())];
            }
        }
        venues
    }
}

fn simulated() -> AccountRef {
    AccountRef::new(VenueId::Sim, Environment::Paper, "RUN1").unwrap()
}

/// One contract at the market.
fn intent(now: TsNs) -> Intent {
    let dollars = |dollars: i128| Money::from_micros(dollars * 1_000_000, CurrencyCode::Usd);
    let id = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
    Intent {
        entry: Ordered::Manual {
            decision_id: DecisionId::from_bytes(id).unwrap(),
            config: ConfigVersion::of(1, b"{}"),
            ticket: Ticket {
                account: simulated(),
                contract: CALL.parse().unwrap(),
                series_version: ONE,
                qty: ONE,
                price: OrderPrice::Market,
                target: None,
                wealth_plan: None,
                market: EntryMarket {
                    at: now,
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
        risk_capital: dollars(100_000),
        bounds: Evidence::new(),
        rails: Evidence::from([("open_positions".to_owned(), EvidenceValue::Integer(1))]),
        reservation: dollars(5_000),
        expires_at: TsNs(now.0 + 2_000_000_000),
    }
}

/// From the first record of an order until nothing of it can fill any more.
#[test]
fn t_fsm_235_a_value_waits_while_an_order_of_a_real_account_can_still_fill() {
    let temp = Temp::new("account");
    let mut authority = start(&temp);
    let mut desk = Desk::new();
    let entered = desk.step(What::Entry {
        approved: Box::new(ApprovedIntent::for_tests(intent(desk.now))),
        reference: VenueContractRef::new(VenueId::Sim, CALL, ONE).unwrap(),
    });
    let outcome = change_seeing(&mut authority, 1, [(STALE, 20)], &mut || desk.seen());
    let waits = [item(STALE, [15, 20], 2, "NEXT_FLAT")];
    assert_eq!(outcome, waiting(2, &waits));
    let nothing = activate_seeing(&mut authority, &mut || desk.seen());
    assert_eq!(nothing, NOTHING_DUE);

    // The order never leaves, so nothing of it can fill.
    let created = entered.records.iter();
    let mut created = created.filter(|record| matches!(record.event, Event::OrderCreated(_)));
    desk.step(What::Withdraw {
        record: created.next().unwrap().event_id,
        reason: Reason::new(ReasonCode::HaltedResumeRequired, []),
    });
    let outcome = activate_seeing(&mut authority, &mut || desk.seen());
    assert_eq!(outcome, took_effect(STALE, 20, 2));
}

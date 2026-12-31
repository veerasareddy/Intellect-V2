//! What the owner orders about a position and about an order that nobody knows, from the command to
//! the venue. What the account does with each is tested in `trading/src/account/tests`.

use super::alerts::Told;
use super::*;
use crate::engine::EngineError;
use crate::owner::session::SharedSession;
use crate::owner_commands::OwnerCommands;
use crate::trading_core::manual::{Consent, Order as Ticket};
use crate::trading_core::owner::{LeftOut, Settlement, Word};
use adapters::sim::{Call, Fault as SimFault};
use api::envelope::{CommandEnvelope, Refusal as Shown};
use api::types::identity::Id;
use api::types::trading::{
    AllFlattened, ExitPrice, Flatten, FlattenAll, LimitExit, SetPolicy, TradeRequest, UserManaged,
};
use intellect_core::trading_types::{Management, ProtectionState};
use storage::sql_for_tests;
use trading::account::{Exit, LimitAt, Policy, Refusal};

const TAKEN: Policy = Policy::UserManaged { with_target: false };

fn says(bench: &mut Bench, n: u32, word: Word) -> Result<LeftOut, Refusal> {
    let command = bench::owner_command(n);
    bench.answer(|core| core.owner_says(command, word)).unwrap()
}

fn flatten(trade_id: TradeId) -> Word {
    Word::Flatten {
        trade_id,
        is_confirmed: false,
    }
}

fn limit(trade_id: TradeId, at: &str) -> Word {
    Word::LimitExit {
        trade_id,
        at: LimitAt::Price(px(at)),
    }
}

/// A position with its target at the venue.
fn held(bench: &mut Bench, contract: &str) -> TradeId {
    bench.filled(contract);
    let trade_id = bench.last_created().trade_id;
    bench.goes_on(3);
    trade_id
}

/// The limits and marks of the sells that work at the venue.
fn sells(bench: &Bench, trade_id: TradeId) -> Vec<(OrderMark, OrderPrice)> {
    let account = bench.core.seats[0].account();
    let created = bench.records().into_iter();
    let created = created.filter_map(|record| match record.event {
        Event::OrderCreated(it) if it.trade_id == trade_id && it.terms.side == Side::Sell => {
            Some(it)
        }
        _ => None,
    });
    let working = created.filter(|it| {
        let state = account.order(it.order_id).unwrap().state();
        matches!(state, OrderState::Acked | OrderState::Partial)
    });
    let shown = working.map(|it| match it.purpose {
        OrderPurpose::Protect(mark) | OrderPurpose::Exit(mark) => (mark, it.terms.price),
        other => panic!("{other:?}"),
    });
    shown.collect()
}

/// It is flat or its flatten runs.
#[track_caller]
fn is_flattened(bench: &Bench, trade_id: TradeId) {
    let account = bench.core.seats[0].account();
    let runs = account.exit(trade_id).map(Exit::mark) == Some(OrderMark::OwnerFlatten);
    let is_held = account.holding().any(|it| it == trade_id);
    assert!(runs || !is_held, "{:?}", account.exit(trade_id));
}

fn shown_code(refusal: &Shown) -> serde_json::Value {
    serde_json::to_value(refusal).unwrap()["reason_code"].take()
}

fn code_of(refusal: &Refusal) -> ReasonCode {
    let Refusal::Because(reason) = refusal else {
        panic!("{refusal:?}");
    };
    assert!(reason.fits_schema(), "{reason:?}");
    reason.code
}

#[test]
fn t_api_038_a_limit_exit_takes_the_place_of_the_target_with_the_key_of_its_command() {
    let mut bench = Bench::new();
    let trade_id = held(&mut bench, CALL);
    let [(target, _)] = sells(&bench, trade_id)[..] else {
        panic!("no target");
    };
    assert_eq!(target, OrderMark::FillProtection);
    assert_eq!(says(&mut bench, 1, limit(trade_id, "3.90")), Ok(vec![]));
    let (_, first) = bench.record(&1_u32.to_be_bytes()).unwrap();
    assert_eq!(first.idempotency_key, bench::owner_command(1).key);
    bench.goes_on(20);
    let own = (OrderMark::OwnerLimitExit, OrderPrice::Limit(px("3.90")));
    assert_eq!(sells(&bench, trade_id), [own]);
}

#[test]
fn t_api_039_a_flatten_sells_and_is_accepted_again_while_it_runs() {
    let mut bench = Bench::new();
    let trade_id = held(&mut bench, CALL);
    assert_eq!(says(&mut bench, 1, flatten(trade_id)), Ok(vec![]));
    assert_eq!(says(&mut bench, 2, flatten(trade_id)), Ok(vec![]));
    bench.goes_on(30);
    // The simulator fills the first rung, which stands at the bid less a tick.
    let account = bench.core.seats[0].account();
    assert_eq!(account.holding().count(), 0, "{:?}", account.exit(trade_id));
    let created = bench.records().into_iter().filter(|record| {
        matches!(&record.event, Event::OrderCreated(it)
            if it.purpose == OrderPurpose::Exit(OrderMark::OwnerFlatten))
    });
    assert_eq!(created.count(), 1);
}

/// The kill switch, Dry Run and HALTED stop what opens a position, and nothing of this.
#[test]
fn t_api_040_every_position_is_flattened_in_every_state() {
    for halts in [false, true] {
        let mut bench = Bench::new();
        let all = [held(&mut bench, CALL), held(&mut bench, OTHER)];
        bench.press(true);
        if halts {
            bench.modes.halt(HaltCause::EngineHeartbeatAge);
            assert_eq!(bench.modes.platform_mode(), PlatformMode::Halted);
        }
        let word = Word::FlattenAll {
            confirmed: Vec::new(),
        };
        assert_eq!(says(&mut bench, 1, word), Ok(vec![]));
        bench.goes_on(5);
        for trade_id in all {
            is_flattened(&bench, trade_id);
        }
        let buys = bench.records().into_iter().filter(
            |record| matches!(&record.event, Event::OrderCreated(it) if it.terms.side == Side::Buy),
        );
        assert_eq!(buys.count(), 2);
    }
}

/// T-SAF-004: a sell within the long that is held and the cancel of an entry go whatever blocks new
/// entries, and with Dry Run off and on (16 §7). A buy that closes a short spread leg comes with the
/// spreads (M4).
#[test]
fn t_saf_004_risk_reduction_goes_in_every_safety_state_and_every_dry_run_setting() {
    type Into = fn(&mut Bench);
    let states: [(Option<ReasonCode>, Into); 4] = [
        (None, |_| {}),
        (Some(ReasonCode::FeedStale), |bench| {
            show_changed(bench, |state| state.feed = FeedQuality::Stale);
        }),
        (Some(ReasonCode::KillSwitch), |bench| bench.press(true)),
        (Some(ReasonCode::HaltedResumeRequired), |bench| {
            bench.modes.halt(HaltCause::EngineHeartbeatAge);
        }),
    ];
    let on: ContractId = CALL.parse().unwrap();
    for (blocked, into) in states {
        for dry_run in [false, true] {
            let mut bench = Bench::new();
            let trade_id = held(&mut bench, CALL);
            let entry = bench.working(OTHER);
            if dry_run {
                bench.dry_run(true);
            }
            into(&mut bench);
            let case = format!("{blocked:?} {dry_run}");
            let entries = bench.modes.permits_on(Action::AutomatedEntry, &on);
            assert_eq!(entries.err().map(|why| why.code), blocked, "{case}");
            assert_eq!(bench.cancel(1, entry), Ok(()), "{case}");
            let flattened = says(&mut bench, 2, flatten(trade_id));
            assert_eq!(flattened, Ok(vec![]), "{case}");
            bench.goes_on(5);
            is_flattened(&bench, trade_id);
            let cancelled = bench.state(entry);
            assert_eq!(cancelled, Some(OrderState::Cancelled), "{case}");
        }
    }
}

/// ADR-0056: before the broker has said what is held, a flatten goes only for the position that the
/// owner has confirmed by its name.
#[test]
fn t_api_040_only_the_position_that_was_confirmed_goes_before_the_broker_has_named_it() {
    for is_of_all in [true, false] {
        let mut bench = Bench::new();
        let [first, second] = [held(&mut bench, CALL), held(&mut bench, OTHER)];
        bench.loses_the_venue();
        bench.venue.lock().names_no_position = true;
        bench.finds_the_venue();
        bench.goes_on(5);
        let flat = |bench: &Bench, trade_id| {
            let created = bench.records().into_iter().filter(|record| {
                matches!(&record.event, Event::OrderCreated(it) if it.trade_id == trade_id
                    && it.purpose == OrderPurpose::Exit(OrderMark::OwnerFlatten))
            });
            created.count()
        };
        let all = |confirmed| Word::FlattenAll { confirmed };
        assert_eq!(says(&mut bench, 1, all(vec![])), Ok(vec![]));
        bench.goes_on(5);
        assert_eq!([first, second].map(|it| flat(&bench, it)), [0, 0]);
        let word = match is_of_all {
            true => all(vec![second]),
            false => Word::Flatten {
                trade_id: second,
                is_confirmed: true,
            },
        };
        assert_eq!(says(&mut bench, 2, word), Ok(vec![]));
        bench.goes_on(5);
        assert_eq!([first, second].map(|it| flat(&bench, it)), [0, 1]);
    }
}

/// The broker had named the positions when the owner confirmed them, so nothing asked for that. After
/// a link that was lost since then it says nothing about what is held.
#[test]
fn t_api_040_a_confirmation_from_before_the_link_was_lost_sells_nothing_after_it() {
    for is_of_all in [true, false] {
        let mut bench = Bench::new();
        let trade_id = held(&mut bench, CALL);
        let word = match is_of_all {
            true => Word::FlattenAll {
                confirmed: vec![trade_id],
            },
            false => Word::Flatten {
                trade_id,
                is_confirmed: true,
            },
        };
        let before = sells(&bench, trade_id);
        bench.venue.lock().names_no_position = true;
        assert_eq!(says(&mut bench, 1, word), Ok(vec![]));
        bench.loses_the_venue();
        bench.finds_the_venue();
        bench.goes_on(30);
        let created = bench.records().into_iter().filter(|record| {
            matches!(&record.event, Event::OrderCreated(it)
                if it.purpose == OrderPurpose::Exit(OrderMark::OwnerFlatten))
        });
        assert_eq!(created.count(), 0, "{is_of_all} {before:?}");
        let account = bench.core.seats[0].account();
        assert!(account.waits_for_its_position(trade_id));
    }
}

#[test]
fn t_api_041_nothing_works_after_a_takeover_and_a_hand_back_places_the_target() {
    let mut bench = Bench::new();
    let trade_id = held(&mut bench, CALL);
    let target = sells(&bench, trade_id);
    let policy = |policy| Word::Policy { trade_id, policy };
    assert_eq!(says(&mut bench, 1, policy(TAKEN)), Ok(vec![]));
    bench.goes_on(10);
    assert_eq!(sells(&bench, trade_id), []);
    let view = bench.to_core.view().get().unwrap();
    assert_eq!(view.positions[&trade_id].hand_back, Some(None));

    let back = policy(Policy::SystemManaged);
    assert_eq!(says(&mut bench, 2, back), Ok(vec![]));
    bench.goes_on(10);
    assert_eq!(sells(&bench, trade_id), target);
    let view = bench.to_core.view().get().unwrap();
    assert_eq!(view.positions[&trade_id].hand_back, None);
}

#[test]
fn a_trade_and_an_order_that_nobody_has_are_named() {
    let mut bench = Bench::new();
    let mut ids = SeededIds::new(3);
    let nobody = TradeId::draw(&mut ids, TsNs(1)).unwrap();
    let words = [
        flatten(nobody),
        limit(nobody, "3.90"),
        Word::Policy {
            trade_id: nobody,
            policy: TAKEN,
        },
        Word::AssignSale {
            exec_key: ExecKey::new(simulated("RUN1"), "E1", NonZeroU32::MIN).unwrap(),
            trade_id: nobody,
        },
    ];
    for (n, word) in (1..).zip(words) {
        assert_eq!(says(&mut bench, n, word), Err(Refusal::NoTrade(nobody)));
    }
    let order_id = OrderId::draw(&mut ids, TsNs(1)).unwrap();
    let word = settles(order_id, "1", Settlement::TakesTheRisk);
    let refused = Err(Refusal::NoOpenOrder(order_id));
    assert_eq!(says(&mut bench, 9, word), refused);
}

fn settles(order_id: OrderId, shown: &str, how: Settlement) -> Word {
    Word::Settle {
        order_id,
        shown: Money::parse(shown, "USD").unwrap(),
        how,
    }
}

/// An entry of which the venue has said nothing before the connection was lost.
fn unclear(bench: &mut Bench) -> OrderId {
    bench
        .venue
        .lock()
        .broker
        .fault(Call::Place, SimFault::Unanswered);
    let order_id = bench.approved(CALL);
    bench.durable();
    bench.loses_the_venue();
    for _ in 0..2_000 {
        if matches!(bench.state(order_id), Some(OrderState::Unknown(_))) {
            return order_id;
        }
        bench.goes_on(1);
    }
    panic!("{:?}", bench.state(order_id));
}

/// 08 §Order: neither way frees what the order can still cost, and a fill after it is booked.
#[test]
fn t_api_094_the_owner_settles_an_unclear_order_only_with_its_worst_case_and_frees_nothing() {
    let off_platform = |reference: &str| Settlement::OffPlatform {
        broker_reference: reference.to_owned(),
        note: String::new(),
    };
    for is_off_platform in [false, true] {
        let mut bench = Bench::new();
        let order_id = unclear(&mut bench);
        let worst = bench.order(order_id).unwrap().reservation();
        assert!(worst.micros() > 0);
        let how = || match is_off_platform {
            true => off_platform("T-1"),
            false => Settlement::TakesTheRisk,
        };
        let known = bench.written();
        let wrong = settles(order_id, "1.00", how());
        assert_eq!(says(&mut bench, 1, wrong), Err(Refusal::NotRepeated(worst)));
        let shown = worst.amount_text().to_string();
        if is_off_platform {
            let word = settles(order_id, &shown, off_platform(" "));
            let refused = Err(Refusal::NoReference(order_id));
            assert_eq!(says(&mut bench, 2, word), refused);
        }
        assert_eq!(bench.written(), known);
        let right = settles(order_id, &shown, how());
        assert_eq!(says(&mut bench, 3, right), Ok(vec![]));
        bench.goes_on(3);
        assert_eq!(bench.order(order_id).unwrap().reservation(), worst);
        assert!(bench.record(&3_u32.to_be_bytes()).is_some());
        if !is_off_platform {
            // Also the second word on it has to name what it can still cost.
            let wrong = settles(order_id, "1.00", how());
            assert_eq!(says(&mut bench, 4, wrong), Err(Refusal::NotRepeated(worst)));
        }

        // It works there after all, and fills. What it bought has its target.
        bench.finds_the_venue();
        let qty = bench.order(order_id).unwrap().open_qty();
        bench.at_the_venue(Act::OrderFilled {
            order: order_id,
            fill: Fill {
                qty: Qty::new(qty.into()),
                px: px("3.70"),
            },
        });
        bench.goes_on(20);
        assert_eq!(bench.state(order_id), Some(OrderState::Filled));
        let trade_id = bench.core.seats[0].account().holding().next().unwrap();
        assert_eq!(sells(&bench, trade_id).len(), 1);
    }
}

/// The owner had settled the order before a restart. That it works after all is told then too, and
/// once.
#[test]
fn t_fsm_255_a_settled_order_that_works_after_a_restart_is_told() {
    let mut bench = Bench::new();
    let order_id = unclear(&mut bench);
    let told = Told::start(&bench);
    let worst = bench.order(order_id).unwrap().reservation();
    let how = Settlement::OffPlatform {
        broker_reference: "T-1".to_owned(),
        note: String::new(),
    };
    let word = settles(order_id, &worst.amount_text().to_string(), how);
    assert_eq!(says(&mut bench, 1, word), Ok(vec![]));
    bench.goes_on(3);
    bench.durable();
    let late = "order.late_fill_after_resolution.v1";
    assert_eq!(told.of(late).len(), 0);
    told.end();

    // The start reads that record too, and not as one that was told.
    bench.finds_the_venue();
    bench.goes_on(20);
    bench.durable();
    assert_eq!(bench.state(order_id), Some(OrderState::Acked));
    for _ in 0..2 {
        let told = Told::start(&bench);
        assert_eq!(told.of(late).len(), 1);
        told.end();
    }
}

#[test]
fn an_order_whose_end_is_known_is_not_settled() {
    let mut bench = Bench::new();
    let order_id = bench.working(CALL);
    let word = settles(order_id, "1", Settlement::TakesTheRisk);
    let refused = Err(Refusal::NotUnknown(order_id));
    assert_eq!(says(&mut bench, 1, word), refused);
}

/// Anything is pressed at any moment, between an approval, its record, its release, its answer and its
/// fills. No contract is sold twice, a halt lets nothing be bought, and the journal gives the same
/// account back.
#[test]
fn whatever_is_pressed_no_contract_is_sold_twice_and_a_halt_buys_nothing() {
    // Something has to be sold, or the runs say nothing.
    let sold: usize = (1..=SEEDS).map(presses_anything).sum();
    assert!(sold > 2 * SEEDS as usize, "{sold}");
}

const SEEDS: u64 = 6;

/// Gives how many of its sells filled.
fn presses_anything(seed: u64) -> usize {
    let mut any = 88_172_645_463_325_252 ^ (seed << 32);
    let mut one_of = |count: u64| {
        any ^= any << 13;
        any ^= any >> 7;
        any ^= any << 17;
        any % count
    };
    let halts_at = 120 + one_of(40);
    let mut bench = Bench::new();
    bench.is_modest();
    let mut bought = None;
    let mut contract = CALL;
    for n in 0..160 {
        if n == halts_at {
            bench.modes.halt(HaltCause::EngineHeartbeatAge);
            // What is under way in this lap has left before the halt.
            bench.lap();
            bought = Some(buys(&bench));
        }
        if one_of(6) == 0 {
            contract = [CALL, OTHER][usize::try_from(one_of(2)).unwrap()];
        }
        let account = bench.core.seats[0].account();
        let held: Vec<_> = account.holding().collect();
        let at = usize::try_from(one_of(4)).unwrap();
        let price = ["3.50", "3.60", "3.70", "3.90"][at];
        let trade_id = match one_of(2) {
            0 => held.first().copied(),
            _ => held.last().copied(),
        };
        let is_confirmed = one_of(2) == 0;
        let word = match (one_of(30), trade_id) {
            (0..=3, _) => {
                bench.quote((contract, "3.70", "3.80"));
                let offer = bench.offer(contract);
                drop(bench.hands_over(offer));
                None
            }
            (4 | 5, _) => {
                let above = Px::from_micros(px(price).micros() + 100_000).to_string();
                bench.quote((contract, price, &above));
                None
            }
            (6, _) => {
                bench.quote((contract, "3.60", "3.70"));
                None
            }
            (7, _) => {
                let call = [Call::Place, Call::Cancel][at % 2];
                let fault = [SimFault::NeverArrives, SimFault::Unanswered][at / 2];
                bench.venue.lock().broker.fault(call, fault);
                None
            }
            (8, _) if one_of(2) == 0 => {
                bench.loses_the_venue();
                None
            }
            (8..=10, _) => {
                bench.finds_the_venue();
                None
            }
            (11, Some(trade_id)) => Some(limit(trade_id, price)),
            (12 | 13, Some(trade_id)) => Some(Word::Flatten {
                trade_id,
                is_confirmed,
            }),
            (14, _) => Some(Word::FlattenAll {
                confirmed: held.into_iter().take(at).collect(),
            }),
            (15..=17, Some(trade_id)) => {
                let all = [
                    TAKEN,
                    Policy::UserManaged { with_target: true },
                    Policy::ProtectionOnly,
                    Policy::SystemManaged,
                ];
                let policy = all[at];
                Some(Word::Policy { trade_id, policy })
            }
            (24..=29, _) => {
                let command = bench::owner_command(1_000 + n as u32);
                let orders = bench.records().into_iter().rev();
                let orders = orders.filter_map(|it| match it.event {
                    Event::OrderCreated(it) => Some(it.order_id),
                    _ => None,
                });
                let last: Vec<_> = orders.take(at + 1).collect();
                orders_by_hand(
                    &mut bench,
                    command,
                    one_of(6),
                    (contract, price),
                    last.last(),
                );
                None
            }
            _ => {
                bench.goes_on(u32::try_from(one_of(30)).unwrap());
                None
            }
        };
        if let Some(word) = word {
            // A refusal is as good: nothing of it may change what is checked below.
            drop(says(&mut bench, 1_000 + n as u32, word));
        }
        if one_of(3) > 0 {
            bench.durable();
        }
    }
    assert_eq!(bought, Some(buys(&bench)), "{seed}");

    bench.finds_the_venue();
    bench.goes_on(600);
    let records = bench.records();
    let (mut held, mut sold) = (BTreeMap::new(), 0);
    for record in &records {
        let Event::ExecutionConfirmed(confirmed) = &record.event else {
            continue;
        };
        let BrokerFact::Fill { execution, .. } = &confirmed.fact else {
            continue;
        };
        let count = held.entry(execution.contract.native.clone()).or_insert(0);
        match execution.side {
            Side::Buy => *count += execution.qty.get(),
            Side::Sell => {
                *count -= execution.qty.get();
                sold += 1;
            }
        }
        assert!(*count >= 0, "{seed}: {held:?}");
    }
    let account = bench.core.seats[0].account();
    for trade_id in account.holding() {
        assert!(
            is_left_to_the_owner(&records, trade_id) || has_an_exit_or_says_why(&records, trade_id),
            "{seed}: {trade_id:?}"
        );
    }
    let mut setup = Setup::new();
    setup.parts.journal.hand_over(records.clone()).unwrap();
    setup.parts.ids = Box::new(SeededIds::new(10));
    setup.parts.seats.clear();
    let restored = exits::restored(records.clone(), Some(Duration::from_secs(300)));
    assert_eq!(restored.differences(), [], "{seed}");
    let capital = None;
    setup.parts.returning.push(Returning { restored, capital });
    let again = setup.build();
    let (live, again) = (bench.core.seats[0].account(), again.core.seats[0].account());
    assert!(live.holding().eq(again.holding()), "{seed}");
    for record in &records {
        if let Event::OrderCreated(created) = &record.event {
            let of = |account: &Account| {
                let order = account.order(created.order_id).unwrap();
                (order.filled_qty(), order.reservation())
            };
            assert_eq!(of(live), of(again), "{seed}: {created:?}");
        }
    }
    sold
}

/// The owner has taken it over and wants no target, so nothing of the engine covers it.
fn is_left_to_the_owner(records: &[Record], trade_id: TradeId) -> bool {
    let mut newest_first = records.iter().rev();
    let last = newest_first.find_map(|record| match &record.event {
        Event::AllocationChanged(it) if it.allocation.trade_id == trade_id => Some(it.management),
        _ => None,
    });
    last == Some(Management::UserManaged { target_pct: None })
}

/// By the last word about what protects it.
fn has_an_exit_or_says_why(records: &[Record], trade_id: TradeId) -> bool {
    let mut newest_first = records.iter().rev();
    let last = newest_first.find_map(|record| match &record.event {
        Event::ProtectionChanged(it) if it.allocation.trade_id == trade_id => Some(&it.state),
        _ => None,
    });
    last.is_some_and(|state| {
        !matches!(
            state,
            ProtectionState::None
                | ProtectionState::Obligated { waits_for: None }
                | ProtectionState::Gap { waits_for: None }
        )
    })
}

/// An order of the owner, or something that the owner does with one of the last orders. Whether it is
/// taken says nothing here.
fn orders_by_hand(
    bench: &mut Bench,
    command: OwnerCommand,
    what: u64,
    (contract, price): (&str, &str),
    order_id: Option<&OrderId>,
) {
    let ticket = Ticket {
        account: simulated("RUN1"),
        contract: contract.parse().unwrap(),
        qty: 2.try_into().unwrap(),
        price: OrderPrice::Limit(px(price)),
        target: Some("0.10".parse().unwrap()),
    };
    match (what, order_id) {
        (0, _) => drop(bench.answer(|core| core.place(command, ticket, Consent::Quick))),
        (1 | 2, _) => {
            let checked = ticket.clone();
            let shown = bench.answer(|core| core.check(checked)).unwrap();
            if let Ok(shown) = shown {
                let consent = Consent::Token(shown.token);
                drop(bench.answer(|core| core.place(command, ticket, consent)));
            }
        }
        (3, Some(&order_id)) => {
            drop(bench.answer(|core| core.cancel(command, order_id, CancelCause::Owner)));
        }
        (4, Some(&order_id)) => {
            let terms = (Some(px(price)), None);
            drop(bench.answer(|core| core.modify(command, order_id, terms)));
        }
        _ => drop(bench.answer(|core| core.cancel_all(command))),
    }
}

/// How many entries have gone to the venue.
fn buys(bench: &Bench) -> usize {
    let created = bench.records().into_iter();
    let entries: HashSet<_> = created
        .filter_map(|it| match it.event {
            Event::OrderCreated(it) if it.terms.side == Side::Buy => Some(it.order_id),
            _ => None,
        })
        .collect();
    let inner = bench.venue.lock();
    let placed = inner.sent.iter().filter(|it| it.kind == "place");
    placed.filter(|it| entries.contains(&it.order)).count()
}

/// Without a journal nothing that follows from a command could leave.
#[test]
fn after_the_journal_has_failed_a_command_is_not_accepted() {
    let mut bench = Bench::new();
    let trade_id = held(&mut bench, CALL);
    let last = bench.written();
    bench.journal.shutdown().unwrap();
    bench.to_core.answered(Answer::Failed {
        durable_seq: last,
        error: JournalError::Stopped,
    });
    bench.lap();
    let sent = bench.sent();
    let all = Word::FlattenAll {
        confirmed: vec![trade_id],
    };
    for (n, word) in (1..).zip([flatten(trade_id), limit(trade_id, "3.90"), all]) {
        let refused = says(&mut bench, n, word).unwrap_err();
        assert_eq!(code_of(&refused), ReasonCode::HaltedResumeRequired);
    }
    bench.lap();
    assert_eq!(bench.sent(), sent);
}

/// The way from the page. `n` is the command, `key` the number of its key.
fn command<B>(n: u32, key: u32, body: B) -> CommandEnvelope<B> {
    CommandEnvelope {
        command_id: bench::owner_command(n).id,
        idempotency_key: bench::owner_command(key).key,
        body,
    }
}

fn commands(bench: &Bench) -> OwnerCommands {
    OwnerCommands::new(Some(bench.to_core.clone()), bench.modes.clone())
}

fn refused<A: std::fmt::Debug>(answer: Result<A, EngineError>) -> Shown {
    match answer.unwrap_err() {
        EngineError::Refused(refusal) => refusal,
        other => panic!("{other:?}"),
    }
}

/// REQ-A-017: the first answer comes again, whatever has happened since, and nothing runs twice.
#[test]
fn t_a_017_a_key_gets_its_first_answer_again() {
    let mut bench = Bench::new();
    let trade_id = held(&mut bench, CALL);
    let commands = commands(&bench);
    let sells_at = |price: &str| LimitExit {
        trade_id: Id(trade_id),
        price: ExitPrice::LimitPx(api::types::text::Text(px(price))),
    };
    let first = bench.answer(|_| commands.order(command(1, 1, sells_at("3.90"))));
    assert_eq!(first.unwrap().command_id, bench::owner_command(1).id);
    bench.goes_on(20);
    let known = bench.written();
    // Another command with the key of the first one, and another price.
    let again = bench.answer(|_| commands.order(command(2, 1, sells_at("4.10"))));
    assert_eq!(again.unwrap().command_id, bench::owner_command(1).id);
    bench.goes_on(5);
    assert_eq!(bench.written(), known);

    // A refusal stands as well, also when the same would be accepted now.
    let nobody = TradeId::draw(&mut SeededIds::new(3), TsNs(1)).unwrap();
    let of = |trade_id| Flatten {
        trade_id: Id(trade_id),
        position_unconfirmed: false,
    };
    let no = refused(bench.answer(|_| commands.order(command(3, 3, of(nobody)))));
    assert_eq!(shown_code(&no), "UNKNOWN_ID");
    let same = refused(bench.answer(|_| commands.order(command(4, 3, of(trade_id)))));
    assert_eq!(same, no);
    bench.goes_on(5);
    assert_eq!(bench.written(), known);
}

/// After a restart the journal has the keys.
#[test]
fn t_a_017_a_key_of_an_earlier_run_is_known_by_its_record() {
    let mut bench = Bench::new();
    let trade_id = held(&mut bench, CALL);
    let takes = || {
        SetPolicy::UserManaged(UserManaged {
            trade_id: Id(trade_id),
            target_on: false,
        })
    };
    let first = commands(&bench);
    let done = bench.answer(|_| first.order(command(1, 1, takes())));
    done.unwrap();
    bench.goes_on(5);
    let back = || {
        SetPolicy::SystemManaged(TradeRequest {
            trade_id: Id(trade_id),
        })
    };
    bench
        .answer(|_| first.order(command(2, 2, back())))
        .unwrap();
    bench.goes_on(5);
    let target = sells(&bench, trade_id);
    assert_eq!(target.len(), 1);

    let later = commands(&bench);
    let again = bench.answer(|_| later.order(command(3, 1, takes())));
    assert_eq!(again.unwrap().command_id, bench::owner_command(1).id);
    bench.goes_on(5);
    assert_eq!(
        sells(&bench, trade_id),
        target,
        "it is not taken over again"
    );
}

/// 10 §8a: a record with this key that is damaged says that the command ran, and no more. When no
/// key can be looked up, only what sells goes on.
#[test]
fn t_a_017_a_key_that_cannot_be_read_stops_everything_but_the_exits() {
    let taken = |trade_id| {
        SetPolicy::UserManaged(UserManaged {
            trade_id: Id(trade_id),
            target_on: false,
        })
    };
    let flat = |trade_id| Flatten {
        trade_id: Id(trade_id),
        position_unconfirmed: false,
    };
    let mut bench = Bench::new();
    let trade_id = held(&mut bench, CALL);
    let first = commands(&bench);
    let done = bench.answer(|_| first.order(command(1, 1, taken(trade_id))));
    done.unwrap();
    bench.goes_on(3);
    bench.written();
    let held_back = sql_for_tests::hold(&bench.temp.0).unwrap();
    let damages = "DROP TRIGGER journal_no_update; UPDATE journal SET crc32c = 0";
    held_back.write(damages).unwrap();
    // It has the key of the takeover, so also a flatten does not run.
    let later = commands(&bench);
    let no = refused(bench.answer(|_| later.order(command(2, 1, flat(trade_id)))));
    assert_eq!(shown_code(&no), "HALTED_RESUME_REQUIRED");
    assert_eq!(bench.modes.platform_mode(), PlatformMode::Halted);

    let held_back = sql_for_tests::hold(&bench.temp.0).unwrap();
    held_back
        .write("ALTER TABLE journal RENAME TO gone")
        .unwrap();
    let no = refused(bench.answer(|_| later.order(command(3, 3, taken(trade_id)))));
    assert_eq!(shown_code(&no), "HALTED_RESUME_REQUIRED");
    let sold = bench.answer(|_| later.order(command(4, 4, flat(trade_id))));
    assert_eq!(sold.unwrap().command_id, bench::owner_command(4).id);
    let exit = bench.core.seats[0].account().exit(trade_id);
    assert_eq!(exit.map(Exit::mark), Some(OrderMark::OwnerFlatten));
}

/// The commands of a page whose modes cannot look any key up, as after a start: their database has
/// no table of records. The core, the account and the venue are those of the bench. The commands
/// come first, so they end before their folder.
fn unread(bench: &Bench) -> (OwnerCommands, bench::Temp) {
    let elsewhere = bench::Temp::new();
    let journal = JournalWriter::start(&elsewhere.0, storage::journal::CHECKPOINT_THRESHOLD);
    let session = SharedSession::new(bench.clock.clone(), InForce::shipped());
    let modes = ModeController::start(
        Reader::open(&elsewhere.0).unwrap(),
        Arc::new(journal.unwrap()),
        bench.clock.clone(),
        Box::new(SeededIds::new(9)),
        session,
        Registry::shipped().unwrap(),
        false,
    );
    let held_back = sql_for_tests::hold(&elsewhere.0).unwrap();
    held_back
        .write("ALTER TABLE journal RENAME TO gone")
        .unwrap();
    let commands = OwnerCommands::new(Some(bench.to_core.clone()), modes.unwrap());
    (commands, elsewhere)
}
/// 10 §4: when the lookup of its key fails, a flatten is judged as new. Sent again while it runs and
/// after its position is flat, it never sells more than is held.
#[test]
fn t_a_017_a_flatten_sent_twice_when_the_lookup_fails_never_sells_more_than_is_held() {
    let flat = |trade_id| Flatten {
        trade_id: Id(trade_id),
        position_unconfirmed: false,
    };
    let mut bench = Bench::new();
    let trade_id = held(&mut bench, CALL);
    // What the failed lookup does to the platform.
    bench.modes.halt(HaltCause::DatabaseIntegrity);
    let (first, _of_first) = unread(&bench);
    let sold = bench.answer(|_| first.order(command(1, 1, flat(trade_id))));
    assert_eq!(sold.unwrap().command_id, bench::owner_command(1).id);
    let (again, _of_again) = unread(&bench);
    let sold = bench.answer(|_| again.order(command(2, 1, flat(trade_id))));
    assert_eq!(sold.unwrap().command_id, bench::owner_command(2).id);
    bench.goes_on(30);
    let account = bench.core.seats[0].account();
    assert_eq!(account.holding().count(), 0, "{:?}", account.exit(trade_id));
    let (late, _of_late) = unread(&bench);
    let no = refused(bench.answer(|_| late.order(command(3, 1, flat(trade_id)))));
    assert_eq!(shown_code(&no), "UNKNOWN_ID");
    bench.goes_on(30);
    let records = bench.records();
    let bought = records.iter().find_map(|record| match &record.event {
        Event::OrderCreated(it) if it.trade_id == trade_id && it.terms.side == Side::Buy => {
            Some(it.terms.qty)
        }
        _ => None,
    });
    let flattens: Vec<_> = records
        .iter()
        .filter_map(|record| match &record.event {
            Event::OrderCreated(it)
                if it.purpose == OrderPurpose::Exit(OrderMark::OwnerFlatten) =>
            {
                Some(it.terms.qty)
            }
            _ => None,
        })
        .collect();
    assert_eq!(flattens, [bought.unwrap()]);
    let short = records.iter().any(|record| {
        matches!(&record.event, Event::TradePlanned(it) if it.continuation_of == Some(trade_id))
    });
    assert!(!short, "nothing is sold short");
    assert_eq!(bench.core.seats[0].account().holding().count(), 0);
}
/// 10 §4: a damaged row stands only for its own key. A new exit with a new key beside it is judged as
/// usual: it halts nothing and sells.
#[test]
fn t_a_017_a_new_exit_with_a_new_key_beside_a_damaged_row_is_judged_as_usual() {
    let mut bench = Bench::new();
    let trade_id = held(&mut bench, CALL);
    let first = commands(&bench);
    let taken = SetPolicy::UserManaged(UserManaged {
        trade_id: Id(trade_id),
        target_on: false,
    });
    bench.answer(|_| first.order(command(1, 1, taken))).unwrap();
    bench.goes_on(3);
    bench.written();
    let held_back = sql_for_tests::hold(&bench.temp.0).unwrap();
    let damages = "DROP TRIGGER journal_no_update; UPDATE journal SET crc32c = 0";
    held_back.write(damages).unwrap();
    let sent = bench.sent().len();
    let flat = Flatten {
        trade_id: Id(trade_id),
        position_unconfirmed: false,
    };
    let later = commands(&bench);
    let sold = bench.answer(|_| later.order(command(2, 2, flat)));
    assert_eq!(sold.unwrap().command_id, bench::owner_command(2).id);
    assert_eq!(bench.modes.halt_causes(), []);
    bench.goes_on(30);
    assert!(bench.sent().len() > sent, "{:?}", bench.sent());
    let account = bench.core.seats[0].account();
    assert_eq!(account.holding().count(), 0, "{:?}", account.exit(trade_id));
}
/// Of a day without a core nothing is held.
#[test]
fn without_a_core_there_is_nothing_to_flatten_and_no_trade_to_name() {
    let bench = Bench::new();
    let commands = OwnerCommands::new(None, bench.modes.clone());
    let all = FlattenAll {
        position_unconfirmed: Vec::new(),
    };
    let AllFlattened { accepted, left_out } = commands.flatten_all(command(1, 1, all)).unwrap();
    assert_eq!(accepted.command_id, bench::owner_command(1).id);
    assert!(left_out.is_empty());
    let nobody = TradeId::draw(&mut SeededIds::new(3), TsNs(1)).unwrap();
    let body = Flatten {
        trade_id: Id(nobody),
        position_unconfirmed: true,
    };
    let refusal = refused(commands.order(command(2, 2, body)));
    assert_eq!(shown_code(&refusal), "UNKNOWN_ID");
}

/// A sell after everything was sold leaves the account short. A flatten of all does the rest and
/// says of which position it does not.
#[test]
fn t_api_040_a_position_that_cannot_be_sold_is_left_out_by_its_name_and_holds_no_other_up() {
    let mut bench = Bench::new();
    let [first, long] = [held(&mut bench, CALL), held(&mut bench, OTHER)];
    let short = is_sold_short(&mut bench, first);
    let word = |confirmed| Word::FlattenAll { confirmed };
    let left_out = says(&mut bench, 1, word(vec![])).unwrap();
    let [(trade_id, refusal)] = left_out.as_slice() else {
        panic!("{left_out:?}");
    };
    assert_eq!(*trade_id, short);
    assert_eq!(code_of(refusal), ReasonCode::SellWouldExceedLong);
    bench.goes_on(3);
    is_flattened(&bench, long);

    // The first one that is left out does not end it: each has its name.
    let mut bench = Bench::new();
    let held = [held(&mut bench, CALL), held(&mut bench, OTHER)];
    let short = held.map(|trade_id| is_sold_short(&mut bench, trade_id));
    let left_out = says(&mut bench, 1, word(vec![])).unwrap();
    let named: Vec<_> = left_out.iter().map(|(trade_id, _)| *trade_id).collect();
    assert_eq!(named, short);
}

/// REQ-A-017: also after a restart the first answer comes again, with every position that it named.
#[test]
fn t_a_017_a_flatten_of_all_names_after_a_restart_what_it_left_out() {
    let all = || FlattenAll {
        position_unconfirmed: Vec::new(),
    };
    let named = |answer: &AllFlattened| -> Vec<_> {
        let left_out = answer.left_out.iter();
        let all = left_out.map(|it| (it.trade_id.0, serde_json::to_value(&it.reason).unwrap()));
        all.map(|(trade_id, mut reason)| (trade_id, reason["reason_code"].take()))
            .collect()
    };
    for shorts in [1, 2] {
        let mut bench = Bench::new();
        let both = [CALL, OTHER].map(|contract| held(&mut bench, contract));
        let short = both.iter().take(shorts);
        let short: Vec<_> = short.map(|it| is_sold_short(&mut bench, *it)).collect();
        let expected = short.iter();
        let expected: Vec<_> = expected
            .map(|trade_id| (*trade_id, "SELL_WOULD_EXCEED_LONG".into()))
            .collect();
        let first = commands(&bench);
        let before = bench.answer(|_| first.flatten_all(command(1, 1, all())));
        assert_eq!(named(&before.unwrap()), expected);
        bench.goes_on(5);

        let known = bench.written();
        let later = commands(&bench);
        let again = bench.answer(|_| later.flatten_all(command(2, 1, all())));
        let again = again.unwrap();
        assert_eq!(named(&again), expected);
        assert_eq!(bench.written(), known);
        // With nothing sold it has left no record, so nobody knows its name any more.
        let first_id = bench::owner_command(1).id;
        assert_eq!(again.accepted.command_id == first_id, shorts == 1);
    }
}

/// The venue sells one more than there is of a trade. The answer is the trade that has the late
/// sell.
fn is_sold_short(bench: &mut Bench, trade_id: TradeId) -> TradeId {
    let created = bench.records().into_iter().rev();
    let sell = created.into_iter().find_map(|it| match it.event {
        Event::OrderCreated(it) if it.trade_id == trade_id && it.terms.side == Side::Sell => {
            Some(it)
        }
        _ => None,
    });
    let sell = sell.unwrap();
    for qty in [Qty::new(sell.terms.qty.get().into()), Qty::new(1)] {
        bench.at_the_venue(Act::OrderFilled {
            order: sell.order_id,
            fill: Fill {
                qty,
                px: px("5.00"),
            },
        });
        bench.goes_on(3);
    }
    let goes_on = bench.records().into_iter().find_map(|it| match it.event {
        Event::TradePlanned(it) if it.continuation_of == Some(trade_id) => Some(it.trade_id),
        _ => None,
    });
    goes_on.unwrap()
}

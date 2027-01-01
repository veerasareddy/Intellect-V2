//! The owner's own orders (30 §6), from the ticket to the venue. What the RiskAuthority and the
//! account make of one is tested in `trading/src/risk` and `trading/src/account/tests`.

use super::exits::restored;
use super::*;
use crate::engine::EngineError;
use crate::owner_commands::OwnerCommands;
use crate::trading_core::manual::{Consent, Order as Ticket, Placed};
use crate::trading_core::owner::{Settlement, Word};
use api::envelope::{CommandEnvelope, ShownReason};
use api::types::identity::Id;
use api::types::text::NoFields;
use api::types::trading::{CheckResult, PlaceOrder, Preflight};
use intellect_core::event::OwnerProfileChanged;
use intellect_core::id::InstallId;
use intellect_core::num::Pct;
use intellect_core::reason::Reason;
use intellect_core::signal_types::Judged;
use intellect_core::trading_types::{CancelCause, HaltCause, PositionReport, ReplaceMode};
use serde_json::{from_value, json};
use std::num::NonZeroU32;
use trading::account::Refusal;

mod told;

fn count(qty: u32) -> NonZeroU32 {
    NonZeroU32::new(qty).unwrap()
}

/// Two contracts at the ask, with a target of 25 %.
fn ticket() -> Ticket {
    Ticket {
        account: simulated("RUN1"),
        contract: CALL.parse().unwrap(),
        qty: count(2),
        price: OrderPrice::Limit(px("3.80")),
        target: Some("0.25".parse::<Pct>().unwrap()),
    }
}

fn check(bench: &mut Bench, order: &Ticket) -> Result<Box<Preflight>, Reason> {
    bench.answer(|core| core.check(order.clone())).unwrap()
}

fn token(bench: &mut Bench, order: &Ticket) -> Consent {
    Consent::Token(check(bench, order).unwrap().token)
}

fn place(bench: &mut Bench, n: u32, order: &Ticket, consent: Consent) -> Result<Placed, Reason> {
    let command = bench::owner_command(n);
    bench
        .answer(|core| core.place(command, order.clone(), consent))
        .unwrap()
}

/// The first check that has failed, in the order of the page.
fn failed(shown: &Preflight) -> Option<&ShownReason> {
    shown.checks.iter().find_map(|check| match &check.result {
        CheckResult::Fail(reason) => Some(reason),
        CheckResult::Pass => None,
    })
}

fn field(reason: &Reason) -> &str {
    match reason.evidence.get("field") {
        Some(EvidenceValue::Text(field)) => field,
        other => panic!("{other:?}"),
    }
}

/// An entry of the owner that works at the venue: its limit is under the ask.
fn works(bench: &mut Bench, n: u32) -> Placed {
    let order = Ticket {
        price: OrderPrice::Limit(px("3.70")),
        ..ticket()
    };
    let placed = place(bench, n, &order, Consent::Quick).unwrap();
    bench.goes_on(3);
    assert_eq!(bench.state(placed.order_id), Some(OrderState::Acked));
    placed
}

#[test]
fn t_api_029_a_check_shows_every_figure_and_changes_nothing() {
    let mut bench = Bench::new();
    let before = bench.written();
    let shown = check(&mut bench, &ticket()).unwrap();
    assert!(shown.can_submit, "{:?}", failed(&shown));
    let names: HashSet<_> = shown
        .checks
        .iter()
        .map(|it| format!("{:?}", it.name))
        .collect();
    assert_eq!((shown.checks.len(), names.len()), (14, 14));
    let shown = serde_json::to_value(&*shown).unwrap();
    let summary = &shown["summary"];
    for (name, amount) in [
        ("cost", "760.00"),
        ("one_contract", "380.00"),
        ("max_loss", "760.00"),
    ] {
        assert_eq!(summary[name]["amount"], amount, "{summary}");
    }
    // 4.75 is no price of this option: from 3.00 on a step is 0.10.
    assert_eq!(summary["target_px"], "4.80");
    assert_eq!(summary["target_gain"]["amount"], "200.00");
    assert_eq!(shown["route"], json!({"manual_route": "SIM"}));
    assert_eq!(
        [&shown["quote"]["bid"], &shown["quote"]["ask"]],
        ["3.70", "3.80"]
    );
    assert_eq!(bench.written(), before);
    assert!(bench.core.waiting.is_empty());

    let now = bench.clock.ts_ns().0;
    assert_eq!(shown["expires_ts_ns"], now + 10_000_000_000);
    let in_force = &bench.core.world.in_force;
    in_force.set("manual.preflight_token_ttl_s", SettingValue::Int(15));
    let shown = check(&mut bench, &ticket()).unwrap();
    assert_eq!(shown.expires_ts_ns.0, now + 15_000_000_000);
}

/// The order carries what was ticked and no other quantity (REQ-RSK-007).
#[test]
fn t_api_030_a_checked_order_goes_to_the_venue_once() {
    let mut bench = Bench::new();
    let order = ticket();
    let token = token(&mut bench, &order);
    let placed = place(&mut bench, 1, &order, token.clone()).unwrap();
    // It is durable before it leaves (ADR-0011).
    assert!(bench.sent().is_empty());
    bench.goes_on(3);
    assert_eq!(bench.sent()[0], "place");
    let created = bench.order(placed.order_id).unwrap().created().clone();
    assert_eq!(
        (created.terms.qty, created.terms.price),
        (count(2), order.price)
    );
    assert_eq!(created.trade_id, placed.trade_id);
    let decisions = |bench: &Bench| {
        let records = bench.records().into_iter();
        let decisions = records.filter_map(|record| match record.event {
            Event::DecisionRecorded(it) => Some(it),
            _ => None,
        });
        decisions.collect::<Vec<_>>()
    };
    let decided = decisions(&bench);
    assert_eq!(decided.len(), 1);
    assert_eq!(decided[0].outcome, Outcome::Approved);
    assert!(matches!(&decided[0].judged, Judged::Manual(it) if it.qty == count(2)));

    let again = place(&mut bench, 2, &order, token).unwrap_err();
    assert_eq!(
        (again.code, field(&again)),
        (ReasonCode::PreflightTokenInvalid, "token")
    );
    bench.goes_on(3);
    // Nothing was judged, so nothing was decided.
    assert_eq!(decisions(&bench).len(), 1);
}

/// REQ-API-006: the token stands for these values, this quote, these settings and these modes.
#[test]
fn scenario_36_t_api_030_what_has_changed_since_the_check_voids_the_token() {
    type Change = fn(&mut Bench, &mut Ticket);
    let changes: [(&str, Change); 13] = [
        ("qty", |_, order| order.qty = count(1)),
        ("limit_px", |_, order| {
            order.price = OrderPrice::Limit(px("3.75"))
        }),
        ("target", |_, order| order.target = None),
        ("contract", |_, order| {
            order.contract = OTHER.parse().unwrap()
        }),
        ("account", |_, order| order.account = simulated("RUN2")),
        ("quote", |bench, _| bench.quote((CALL, "3.70", "3.75"))),
        ("quote", |bench, _| bench.quote((CALL, "3.65", "3.80"))),
        ("quote", |bench, _| bench.quote((CALL, "", "3.80"))),
        ("mode", |bench, _| {
            bench.press(true);
            bench.press(false);
        }),
        ("mode", |bench, _| bench.dry_run(true)),
        ("mode", |bench, _| changes_the_route(bench)),
        ("config", |bench, _| {
            let in_force = &bench.core.world.in_force;
            in_force.set("risk.max_qty_per_contract", SettingValue::Int(200));
        }),
        ("expires_ts_ns", |bench, _| {
            bench.advance(Duration::from_secs(10));
        }),
    ];
    for (n, (name, change)) in changes.into_iter().enumerate() {
        let mut bench = Bench::new();
        let mut order = ticket();
        let token = token(&mut bench, &order);
        change(&mut bench, &mut order);
        let refused = place(&mut bench, 1, &order, token.clone()).unwrap_err();
        assert_eq!(
            refused.code,
            ReasonCode::PreflightTokenInvalid,
            "{n} {name}"
        );
        assert_eq!(field(&refused), name, "{n}");
        // It was tried, so it is gone also for the ticket that was checked.
        let again = place(&mut bench, 2, &ticket(), token).unwrap_err();
        assert_eq!(field(&again), "token", "{n} {name}");
        assert!(bench.core.waiting.is_empty(), "{n} {name}");
    }
}

/// What does not touch the ticket leaves the token as it is.
#[test]
fn t_api_030_another_contract_and_a_little_time_void_nothing() {
    let mut bench = Bench::new();
    let order = ticket();
    let token = token(&mut bench, &order);
    bench.quote((OTHER, "3.60", "3.70"));
    bench.advance(Duration::from_millis(900));
    place(&mut bench, 1, &order, token).unwrap();
}

/// What stops an order stops its check, with the same words. Quick skips no check (REQ-API-009).
#[test]
fn t_api_030_a_check_can_be_sent_exactly_when_its_order_is_taken() {
    type Change = fn(&mut Bench, &mut Ticket);
    let changes: [(Option<&str>, Change); 16] = [
        (None, |_, _| {}),
        (None, |_, order| order.target = None),
        (None, |bench, _| bench.quote((OTHER, "", "3.80"))),
        (Some("KILL_SWITCH"), |bench, _| bench.press(true)),
        (Some("HALTED_RESUME_REQUIRED"), |bench, _| {
            bench.modes.halt(HaltCause::EngineHeartbeatAge);
        }),
        (Some("INVALID_SHAPE"), |_, order| {
            order.price = OrderPrice::Limit(px("3.72"));
        }),
        (Some("RISK_FAT_FINGER"), |_, order| {
            order.price = OrderPrice::Limit(px("9.00"));
        }),
        (Some("RISK_MAX_QTY"), |bench, _| {
            let in_force = &bench.core.world.in_force;
            in_force.set("risk.max_qty_per_contract", SettingValue::Int(1));
        }),
        (Some("VENUE_NOT_READY"), |bench, _| bench.loses_the_venue()),
        // Only the account itself knows that somebody else has bought in this contract (09 §6).
        (Some("EXPOSURE_RECONCILING"), |bench, _| {
            // Which of the first questions was about the positions is no matter of this test.
            for no in 1..10 {
                let held = PositionReport {
                    contract: bought(&simulated("RUN1")).contract,
                    qty: Qty::new(1),
                    avg_cost: None,
                };
                let held = bench.event(VenueReport::Positions {
                    answer_to: Some(QuestionNo(no)),
                    account: simulated("RUN1"),
                    positions: vec![held],
                });
                bench.core.heard(held).unwrap();
            }
        }),
        (Some("QUOTE_NOT_QUALIFIED"), |bench, _| {
            bench.advance(Duration::from_secs(120));
        }),
        // Without a bid there is no middle that the limit could be compared with.
        (Some("RISK_FAT_FINGER"), |bench, _| {
            bench.quote((CALL, "", "3.80"));
        }),
        (Some("SESSION_CLOSED"), |bench, _| {
            bench.advance(Duration::from_secs(8 * 3_600));
        }),
        (Some("POSITION_COST_EXCEEDED"), |bench, order| {
            let money = bench.money_of(&simulated("RUN1"), 50_000);
            bench.core.heard(money).unwrap();
            order.qty = count(30);
        }),
        (Some("NO_EQUITY"), |_, order| {
            order.account = simulated("RUN2")
        }),
        // No quote of it has ever come.
        (Some("RISK_FAT_FINGER"), |_, order| {
            order.contract = "SPXW:SPX:20270310:5920:C".parse().unwrap();
        }),
    ];
    for (n, (expected, change)) in changes.into_iter().enumerate() {
        let mut bench = Bench::new();
        let mut order = ticket();
        change(&mut bench, &mut order);
        let shown = check(&mut bench, &order);
        let of_the_check = match &shown {
            Ok(shown) => {
                assert_eq!(shown.can_submit, failed(shown).is_none(), "{n}");
                failed(shown).map(|it| serde_json::to_value(it).unwrap()["reason_code"].take())
            }
            Err(reason) => Some(json!(reason.code.to_string())),
        };
        let placed = place(&mut bench, 1, &order, Consent::Quick);
        let of_the_order = placed.as_ref().err().map(|it| json!(it.code.to_string()));
        assert_eq!(
            of_the_check.is_some(),
            of_the_order.is_some(),
            "{n}: {shown:?} {placed:?}"
        );
        assert_eq!(
            of_the_order,
            expected.map(|it| json!(it)),
            "{n}: {placed:?}"
        );
        bench.goes_on(3);
        assert_eq!(bench.sent().is_empty(), expected.is_some(), "{n}");
    }
}

/// REQ-UI-019: every live order is confirmed. The page offers no quick order there, and the engine
/// takes none, before it looks at anything else.
#[test]
fn t_api_030_no_quick_order_goes_to_a_live_account() {
    let live: AccountRef = "ibkr:live:U1234567".parse().unwrap();
    let mut setup = Setup::new();
    let since = setup.clock.ts_ns();
    // Its orders go to the simulator, and its own money judges them.
    let dry = Account::new(simulated("RUN1"));
    setup.parts.seats = vec![
        Seat::new(Account::new(live.clone()), since),
        Seat::dry(dry, live.clone(), since),
    ];
    setup.parts.agrees = [live.clone()].into();
    let mut bench = setup.begin();
    changes_the_route(&mut bench);
    let money = bench.money_of(&live, 50_000);
    bench.core.heard(money).unwrap();
    let order = Ticket {
        account: live,
        ..ticket()
    };
    let before = bench.written();
    let refused = place(&mut bench, 1, &order, Consent::Quick).unwrap_err();
    assert!(refused.fits_schema(), "{refused:?}");
    assert_eq!(
        (refused.code, field(&refused)),
        (ReasonCode::PreflightTokenInvalid, "token")
    );
    assert_eq!(bench.written(), before);
    // With its check it is judged. The app is in the paper environment, so it goes nowhere either.
    let token = token(&mut bench, &order);
    let refused = place(&mut bench, 2, &order, token).unwrap_err();
    assert_eq!(refused.code, ReasonCode::VenueNotReady);
    let state = EvidenceValue::Text("the app is in the paper environment now".to_owned());
    assert_eq!(refused.evidence.get("state"), Some(&state));
    bench.goes_on(3);
    assert!(bench.sent().is_empty());
}

/// The end of a first run without a broker: the owner's orders go to the simulator from then on. No
/// other command of this build changes the route.
fn changes_the_route(bench: &mut Bench) {
    // The record of the owner comes before the end of the first run.
    let created = OwnerProfileChanged::Created {
        install_id: InstallId::from_bytes(*bench::owner_command(99).id.as_bytes()).unwrap(),
    };
    let record = Record {
        event_id: EventId::from_bytes(*bench::owner_command(98).id.as_bytes()).unwrap(),
        stream: Stream::System,
        ts_ns: bench.clock.ts_ns(),
        mono_ns: bench.clock.mono_ns(),
        causation_id: None,
        correlation_id: None,
        idempotency_key: bench::owner_command(98).key,
        event: Event::OwnerProfileChanged(created),
    };
    bench.journal.append(record).unwrap();
    let command = CommandEnvelope {
        command_id: bench::owner_command(79).id,
        idempotency_key: bench::owner_command(79).key,
        body: from_value(json!({"show_again": false})).unwrap(),
    };
    bench.modes.finish_setup(command).unwrap();
}

/// 16 §4: Dry Run is about the automated entries. The owner's own order takes its own route, and a
/// position that is there gets its exit.
#[test]
fn scenario_15_and_16_dry_run_changes_neither_the_owners_route_nor_a_protection() {
    let mut bench = Bench::new();
    bench.dry_run(true);
    let placed = place(&mut bench, 1, &ticket(), Consent::Quick).unwrap();
    let order = bench.order(placed.order_id).unwrap();
    assert_eq!(order.state(), OrderState::Created);
    let books = bench.records().into_iter().filter_map(|it| match it.event {
        Event::TradePlanned(it) => Some(it.book),
        _ => None,
    });
    assert_eq!(books.collect::<Vec<_>>(), [Book::Paper]);
    bench.goes_on(5);
    assert_eq!(bench.state(placed.order_id), Some(OrderState::Filled));
    let sells = bench.records().into_iter().filter_map(|it| match it.event {
        Event::OrderCreated(it) if it.terms.side == Side::Sell => Some(it.order_id),
        _ => None,
    });
    let sells: Vec<_> = sells.collect();
    assert_eq!(sells.len(), 1);
    assert_eq!(bench.state(sells[0]), Some(OrderState::Acked));
}

/// Between the approval and the send the order is asked again. `R2-LIVE-DRY-MANUAL`, the part of the
/// simulator: an order that was confirmed for one route never leaves on another.
#[test]
fn scenario_36_and_32_an_approved_order_is_asked_again_before_it_leaves() {
    type Change = fn(&mut Bench);
    let changes: [(ReasonCode, Change); 5] = [
        (ReasonCode::KillSwitch, |bench| bench.press(true)),
        (ReasonCode::HaltedResumeRequired, |bench| {
            bench.modes.halt(HaltCause::EngineHeartbeatAge);
        }),
        (ReasonCode::CancelledBeforeSend, changes_the_route),
        (ReasonCode::RiskFatFinger, |bench| {
            bench.quote((CALL, "1.00", "1.10"));
        }),
        (ReasonCode::QuoteNotQualified, |bench| {
            bench.quote((CALL, "", "3.80"));
        }),
    ];
    for (code, change) in changes {
        let mut bench = Bench::new();
        let placed = place(&mut bench, 1, &ticket(), Consent::Quick).unwrap();
        change(&mut bench);
        bench.goes_on(3);
        assert_eq!(
            bench.state(placed.order_id),
            Some(OrderState::NotSent),
            "{code}"
        );
        assert!(bench.sent().is_empty(), "{code}");
        let reasons = bench.records().into_iter().filter_map(|it| match it.event {
            Event::OrderNotSent(it) => Some(it.reason.code),
            _ => None,
        });
        assert_eq!(reasons.collect::<Vec<_>>(), [code]);
    }
}

/// Nobody can say what a market order costs at most (30 §6).
#[test]
fn t_api_030_no_market_order_opens_a_position() {
    let mut bench = Bench::new();
    let order = Ticket {
        price: OrderPrice::Market,
        ..ticket()
    };
    let refused = [
        check(&mut bench, &order).map(|_| ()).unwrap_err(),
        place(&mut bench, 1, &order, Consent::Quick).unwrap_err(),
    ];
    assert_eq!(
        refused.map(|it| it.code),
        [ReasonCode::PositionCostExceeded; 2]
    );
    bench.goes_on(3);
    assert!(bench.sent().is_empty());
}
/// T-SAF-003: the block of a feed that is STALE or DOWN refuses the owner's entry on its instrument
/// with its reason (16 §7), and nothing leaves.
#[test]
fn t_saf_003_no_entry_of_the_owner_is_placed_on_an_instrument_whose_feed_is_not_live() {
    for feed in [FeedQuality::Stale, FeedQuality::Down] {
        let mut bench = Bench::new();
        show_changed(&mut bench, |state| state.feed = feed);
        let refused = place(&mut bench, 1, &ticket(), Consent::Quick).unwrap_err();
        assert_eq!(refused.code, ReasonCode::FeedStale, "{feed}");
        bench.goes_on(3);
        assert!(bench.sent().is_empty(), "{feed}");
    }
}

#[test]
fn t_api_032_the_owner_cancels_an_entry_that_works() {
    let mut bench = Bench::new();
    let placed = works(&mut bench, 1);
    bench.cancel(2, placed.order_id).unwrap();
    bench.goes_on(3);
    assert_eq!(bench.state(placed.order_id), Some(OrderState::Cancelled));
    // It has ended, so no order of this name can be cancelled.
    assert_eq!(
        bench.cancel(3, placed.order_id),
        Err(Refusal::NoOpenOrder(placed.order_id))
    );
}

/// It goes also while the platform halts: it cancels what the owner names (16 §7). A target is among
/// it, and that hands the position to the owner (13 §5c, point 7), so nothing is placed again.
#[test]
fn t_api_033_every_working_order_is_cancelled_and_none_comes_back() {
    let mut bench = Bench::new();
    let bought = place(&mut bench, 1, &ticket(), Consent::Quick).unwrap();
    bench.goes_on(5);
    assert_eq!(bench.state(bought.order_id), Some(OrderState::Filled));
    works(&mut bench, 2);
    works(&mut bench, 3);
    bench.modes.halt(HaltCause::EngineHeartbeatAge);
    let command = bench::owner_command(4);
    bench
        .answer(|core| core.cancel_all(command))
        .unwrap()
        .unwrap();
    bench.goes_on(30);
    let created = bench.records().into_iter().filter_map(|it| match it.event {
        Event::OrderCreated(it) => Some(it.order_id),
        _ => None,
    });
    let states: Vec<_> = created.map(|id| bench.state(id).unwrap()).collect();
    let ended = OrderState::Cancelled;
    assert_eq!(states, [OrderState::Filled, ended, ended, ended]);
    let taken_over = bench.records().into_iter().filter(|it| {
        let Event::OrderCancelRequested(it) = &it.event else {
            return false;
        };
        it.cause == CancelCause::OwnerTakesOver { target_pct: None }
    });
    assert_eq!(taken_over.count(), 1);
}

/// The engine starts again with everything that the journal has. The simulator does not remember.
fn starts_again(before: &Bench) -> Bench {
    let records = before.records();
    let mut setup = Setup::new();
    setup.parts.journal.hand_over(records.clone()).unwrap();
    setup.parts.ids = Box::new(SeededIds::new(10));
    setup.parts.seats.clear();
    setup.parts.returning.push(Returning {
        restored: restored(records, None),
        capital: None,
    });
    setup.begin()
}

fn cancels_all(bench: &mut Bench, n: u32) {
    let command = bench::owner_command(n);
    let done = bench.answer(|core| core.cancel_all(command));
    assert_eq!(done.unwrap(), Ok(Vec::new()));
}

/// The new price of a target is a cancel and then another order. That one never comes when the owner
/// cancels everything in between, also not when the engine starts again.
#[test]
fn t_api_033_no_target_follows_one_that_gave_way_when_all_was_cancelled() {
    let mut bench = Bench::new();
    let bought = place(&mut bench, 1, &ticket(), Consent::Quick).unwrap();
    bench.goes_on(5);
    let open = |account: &Account| account.can_be_cancelled().collect::<Vec<_>>();
    let [target] = open(bench.core.seats[0].account())[..] else {
        panic!("one target works");
    };
    let (command, terms) = (bench::owner_command(2), (Some(px("5.20")), None));
    let moved = bench.answer(|core| core.modify(command, target, terms));
    assert_eq!(moved.unwrap(), Ok(()));
    assert_ne!(bench.state(target), Some(OrderState::Cancelled));
    cancels_all(&mut bench, 3);
    bench.goes_on(30);
    assert_eq!(bench.state(target), Some(OrderState::Cancelled));
    let account = bench.core.seats[0].account();
    assert_eq!(open(account), []);
    assert!(account.holding().any(|it| it == bought.trade_id));
    assert_eq!(bench.sent(), ["place", "place", "cancel"]);
    let mut after = starts_again(&bench);
    after.goes_on(30);
    assert_eq!(open(after.core.seats[0].account()), []);
    assert!(after.sent().is_empty());
}

#[test]
fn t_api_033_the_orders_of_every_account_are_cancelled() {
    let (mut bench, run, _) = in_dry_run();
    let money = bench.money_of(&run, 50_000);
    bench.core.heard(money).unwrap();
    let mut offer = bench.offer(OTHER);
    offer.account = run.clone();
    let decided = bench.hands_over(offer).unwrap();
    bench.lap();
    assert_eq!(decided.try_recv().unwrap().outcome, Outcome::Approved);
    let order = Ticket {
        account: run,
        qty: count(1),
        ..ticket()
    };
    place(&mut bench, 1, &order, Consent::Quick).unwrap();
    let open = |bench: &Bench| {
        let seats = bench.core.seats.iter();
        let open = seats.map(|seat| seat.account().can_be_cancelled().count());
        open.collect::<Vec<_>>()
    };
    assert_eq!(open(&bench), [1, 1]);
    cancels_all(&mut bench, 2);
    assert_eq!(open(&bench), [0, 0]);
    bench.goes_on(3);
    assert!(bench.sent().is_empty());
}

/// Two orders in two contracts. The first has ended beside its watch, so it can still bring a fill
/// and takes no cancel. The venue is away.
fn one_takes_no_cancel(bench: &mut Bench) -> (Placed, Placed) {
    let at = |contract: &str, limit: &str| Ticket {
        contract: contract.parse().unwrap(),
        price: OrderPrice::Limit(px(limit)),
        ..ticket()
    };
    let unanswered = |bench: &Bench| {
        let broker = &mut bench.venue.lock().broker;
        broker.fault(Call::Place, Broken::Unanswered);
    };
    unanswered(bench);
    let order = at(CALL, "3.70");
    let first = place(bench, 1, &order, Consent::Quick).unwrap();
    bench.goes_on(3);
    let order = at(OTHER, "3.70");
    let next = place(bench, 2, &order, Consent::Quick).unwrap();
    bench.goes_on(3);
    bench.loses_the_venue();
    let is_unknown = |bench: &Bench| {
        let state = bench.state(first.order_id);
        matches!(state, Some(OrderState::Unknown(_)))
    };
    for _ in 0..2_000 {
        if is_unknown(bench) {
            break;
        }
        bench.goes_on(1);
    }
    let word = Word::Settle {
        order_id: first.order_id,
        shown: bench.order(first.order_id).unwrap().reservation(),
        how: Settlement::OffPlatform {
            broker_reference: "T-1".into(),
            note: String::new(),
        },
    };
    let command = bench::owner_command(3);
    let settled = bench.answer(|core| core.owner_says(command, word));
    settled.unwrap().unwrap();
    // Nobody has asked for its end, so the watch for a late fill stays beside it (T-FSM-255).
    for status in [ReportedStatus::Working, ReportedStatus::Cancelled] {
        let told = bench.event(VenueReport::Order(OrderReport {
            account: simulated("RUN1"),
            order_id: Some(first.order_id),
            ids: ReportedIds::default(),
            answer_to: None,
            terms: None,
            filled: Some(Qty::new(0)),
            status,
            venue_ts: None,
            venue_code: None,
            venue_text: None,
        }));
        bench.core.heard(told).unwrap();
    }
    (first, next)
}
/// An order that has ended beside its watch can still bring a fill, and it takes no cancel. The one
/// after it is cancelled all the same, and the answer names the first with the refusal that
/// `orders.cancel` gives for it (19 §4, ADR-0060).
#[test]
fn t_api_033_an_order_that_takes_no_cancel_holds_no_other_up() {
    let mut bench = Bench::new();
    let (first, next) = one_takes_no_cancel(&mut bench);
    let open = bench.core.seats[0].account().can_be_cancelled();
    let open: Vec<_> = open.collect();
    assert_eq!(open, [first.order_id, next.order_id]);
    let refused = bench.cancel(4, first.order_id).unwrap_err();
    let command = bench::owner_command(5);
    let left_out = bench.answer(|core| core.cancel_all(command)).unwrap();
    assert_eq!(left_out, Ok(vec![(first.order_id, refused)]));
    bench.finds_the_venue();
    bench.goes_on(20);
    let state = bench.state(next.order_id);
    assert_eq!(state, Some(OrderState::Cancelled));
}

/// REQ-A-017: a resend of Cancel all after a restart gets its first answer again, with the order
/// that it left out and the refusal of it (19 §4, ADR-0060), and it has no second effect.
#[test]
fn t_a_017_a_cancel_of_all_names_after_a_restart_what_it_left_out() {
    let all = |n| CommandEnvelope {
        command_id: bench::owner_command(n).id,
        idempotency_key: bench::owner_command(5).key,
        body: NoFields {},
    };
    let mut before = Bench::new();
    let (first, _) = one_takes_no_cancel(&mut before);
    let commands = OwnerCommands::new(Some(before.to_core.clone()), before.modes.clone());
    let answer = before.answer(|_| commands.cancel_all(all(5))).unwrap();
    let expected = serde_json::to_value(answer).unwrap();
    let left_out = expected["left_out"].as_array().unwrap();
    let named: Vec<_> = left_out.iter().map(|it| &it["order_id"]).collect();
    assert_eq!(named, [&serde_json::to_value(Id(first.order_id)).unwrap()]);
    before.goes_on(3);
    let mut bench = starts_again(&before);
    let known = bench.written();
    let later = OwnerCommands::new(Some(bench.to_core.clone()), bench.modes.clone());
    let again = bench.answer(|_| later.cancel_all(all(6))).unwrap();
    assert_eq!(serde_json::to_value(again).unwrap(), expected);
    assert_eq!(bench.written(), known);
}
/// A venue that has told more than the core has read can have filled or ended anything meanwhile.
#[test]
fn t_api_030_no_order_is_taken_while_the_venue_has_told_more_than_was_read() {
    let mut bench = Bench::new();
    let (order, command) = (ticket(), bench::owner_command(1));
    let mut placed = |is_read| {
        let placed = bench.core.place(command, &order, Consent::Quick, is_read);
        placed.unwrap().map_err(|reason| reason.code)
    };
    assert_eq!(placed(false).err(), Some(ReasonCode::VenueNotReady));
    assert!(placed(true).is_ok());
}

/// Durable before effect: an order that nobody can write down is not even judged.
#[test]
fn t_api_030_no_order_is_taken_while_the_journal_has_no_room() {
    let mut bench = Bench::new();
    let (order, command) = (ticket(), bench::owner_command(1));
    bench.core.unwritten.push_back(Vec::new());
    let checked = bench.core.check(&order, true).unwrap().unwrap();
    assert!(!checked.can_submit);
    let placed = bench.core.place(command, &order, Consent::Quick, true);
    let refused = placed.unwrap().unwrap_err();
    assert!(refused.fits_schema(), "{refused:?}");
    assert_eq!(refused.code, ReasonCode::JournalBusy);
    assert_eq!(bench.core.unwritten.len(), 1);
    assert_eq!(bench.core.seats[0].account().holding().count(), 0);
    bench.core.unwritten.clear();
    let placed = bench.core.place(command, &order, Consent::Quick, true);
    assert!(placed.unwrap().is_ok());
}

/// The simulator changes no order in its place. The owner is told so, and nothing is sent.
#[test]
fn t_api_031_a_change_is_refused_by_a_venue_that_cannot_make_it() {
    let mut bench = Bench::new();
    // An order of the moment in which the venue came back has to be shown by it first.
    bench.goes_on(1);
    let placed = works(&mut bench, 1);
    let in_force = &bench.core.world.in_force;
    in_force.set("risk.max_qty_per_contract", SettingValue::Int(3));
    let sent = bench.sent();
    let mut modify = |n, price: Option<&str>, qty| {
        let (command, id) = (bench::owner_command(n), placed.order_id);
        let terms = (price.map(px), qty);
        let done = bench
            .answer(|core| core.modify(command, id, terms))
            .unwrap();
        done.unwrap_err()
    };
    assert_eq!(
        modify(2, Some("3.60"), None),
        Refusal::NotInPlace(placed.order_id)
    );
    let off_the_grid = modify(3, Some("3.72"), None);
    assert!(
        matches!(&off_the_grid, Refusal::Because(it) if it.code == ReasonCode::InvalidShape),
        "{off_the_grid:?}"
    );
    // More of it is an entry like another one.
    let too_many = modify(4, None, Some(count(4)));
    assert!(
        matches!(&too_many, Refusal::Because(it) if it.code == ReasonCode::RiskMaxQty),
        "{too_many:?}"
    );
    bench.goes_on(3);
    assert_eq!(bench.sent(), sent);
}

/// An entry of the owner that works at 3.70, at a venue that changes an order in its place.
fn can_be_raised() -> (Bench, OrderId) {
    let mut bench = Bench::new();
    bench.core.world.capabilities.replace_mode = ReplaceMode::AtomicAmend;
    // An order of the moment in which the venue came back has to be shown by it first.
    bench.goes_on(1);
    let placed = works(&mut bench, 1);
    (bench, placed.order_id)
}

fn modify(bench: &mut Bench, n: u32, order_id: OrderId, price: &str) -> Result<(), Refusal> {
    let (command, terms) = (bench::owner_command(n), (Some(px(price)), None));
    let done = bench.answer(|core| core.modify(command, order_id, terms));
    done.unwrap()
}

fn is_not_ready(refused: Result<(), Refusal>) {
    let Err(Refusal::Because(reason)) = refused else {
        panic!("{refused:?}");
    };
    assert!(reason.fits_schema(), "{reason:?}");
    assert_eq!(reason.code, ReasonCode::VenueNotReady);
}

/// What was approved for one route gets no more on another. To make it smaller is free.
#[test]
fn scenario_32_t_api_031_no_order_is_raised_after_the_route_has_changed() {
    let (mut bench, order_id) = can_be_raised();
    let terms = bench.order(order_id).unwrap().terms();
    changes_the_route(&mut bench);
    let (before, sent) = (bench.written(), bench.sent());
    is_not_ready(modify(&mut bench, 2, order_id, "3.80"));
    bench.goes_on(3);
    assert_eq!((bench.written(), bench.sent()), (before, sent));
    assert_eq!(bench.order(order_id).unwrap().terms(), terms);
    assert_eq!(modify(&mut bench, 3, order_id, "3.60"), Ok(()));
    bench.goes_on(3);
    assert_eq!(bench.sent().last(), Some(&"replace"));
}

#[test]
fn t_api_031_no_order_is_raised_while_the_venue_has_told_more_than_was_read() {
    let (mut bench, order_id) = can_be_raised();
    let command = bench::owner_command(2);
    let mut raised = |is_read| {
        let terms = (Some(px("3.80")), None);
        let raised = bench.core.modify(command, order_id, terms, is_read);
        raised.unwrap()
    };
    is_not_ready(raised(false));
    assert_eq!(raised(true), Ok(()));
}

/// 13 §5c point 8: the owner's own price of a target, from the page to the venue.
#[test]
fn t_api_031_the_owner_moves_a_target() {
    let mut bench = Bench::new();
    let bought = place(&mut bench, 1, &ticket(), Consent::Quick).unwrap();
    bench.goes_on(5);
    let target = |bench: &Bench| {
        let working = bench.records().into_iter().filter_map(|it| match it.event {
            Event::OrderCreated(it) if it.terms.side == Side::Sell => Some(it),
            _ => None,
        });
        let mut working = working.filter(|it| bench.state(it.order_id) == Some(OrderState::Acked));
        let target = working.next_back().unwrap();
        assert_eq!(working.next_back(), None);
        assert_eq!(target.trade_id, bought.trade_id);
        (target.order_id, target.purpose, target.terms.price)
    };
    let (order_id, ..) = target(&bench);
    let mut modify = |n, price: Option<&str>, qty| {
        let (command, terms) = (bench::owner_command(n), (price.map(px), qty));
        let done = bench.answer(|core| core.modify(command, order_id, terms));
        bench.goes_on(5);
        done.unwrap()
    };
    let qty = modify(2, None, Some(count(1))).unwrap_err();
    assert!(
        matches!(&qty, Refusal::Because(it) if field(it) == "qty"),
        "{qty:?}"
    );
    assert_eq!(modify(3, Some("5.20"), None), Ok(()));
    let (_, purpose, price) = target(&bench);
    assert_eq!(price, OrderPrice::Limit(px("5.20")));
    assert_eq!(purpose, OrderPurpose::Protect(OrderMark::OwnerModify));
}

// The way from the page.

fn body(consent: serde_json::Value) -> PlaceOrder {
    let mut body = json!({
        "account": "sim:paper:RUN1", "contract": CALL, "side": "BUY", "qty": "2", "type": "LMT",
        "limit_px": "3.80", "target": {"enabled": true, "pct": "0.25"},
    });
    let fields = body.as_object_mut().unwrap();
    fields.extend(consent.as_object().unwrap().clone());
    from_value(body).unwrap()
}

fn command(n: u32, key: u32, body: PlaceOrder) -> CommandEnvelope<PlaceOrder> {
    CommandEnvelope {
        command_id: bench::owner_command(n).id,
        idempotency_key: bench::owner_command(key).key,
        body,
    }
}

fn refused<A: std::fmt::Debug>(answer: Result<A, EngineError>) -> serde_json::Value {
    match answer.unwrap_err() {
        EngineError::Refused(refusal) => serde_json::to_value(refusal).unwrap(),
        other => panic!("{other:?}"),
    }
}

/// REQ-A-017: a page that sends twice buys once, in this run and after a restart.
#[test]
fn t_a_017_an_order_that_is_sent_again_is_placed_once() {
    let mut bench = Bench::new();
    let commands =
        |bench: &Bench| OwnerCommands::new(Some(bench.to_core.clone()), bench.modes.clone());
    let first = commands(&bench);
    let quick = || body(json!({"quick": true}));
    let ids = |placed: api::types::trading::OrderPlaced| {
        assert_eq!(placed.accepted.command_id, bench::owner_command(1).id);
        (placed.trade_id.0, placed.order_id.0)
    };
    let placed = ids(bench
        .answer(|_| first.place(command(1, 1, quick())))
        .unwrap());
    let again = ids(bench
        .answer(|_| first.place(command(2, 1, quick())))
        .unwrap());
    assert_eq!(again, placed);
    bench.goes_on(5);
    let later = commands(&bench);
    let again = ids(bench
        .answer(|_| later.place(command(3, 1, quick())))
        .unwrap());
    assert_eq!(again, placed);
    let buys = |bench: &Bench| {
        let created = bench.records().into_iter().filter(
            |it| matches!(&it.event, Event::OrderCreated(it) if it.terms.side == Side::Buy),
        );
        created.count()
    };
    assert_eq!(buys(&bench), 1);

    // A refusal comes again as well, also when the order would be taken now.
    bench.press(true);
    let no = refused(bench.answer(|_| later.place(command(4, 4, quick()))));
    assert_eq!(no["reason_code"], "KILL_SWITCH");
    bench.goes_on(5);
    bench.press(false);
    for commands in [&later, &commands(&bench)] {
        assert_eq!(
            refused(bench.answer(|_| commands.place(command(5, 4, quick())))),
            no
        );
    }
    assert_eq!(buys(&bench), 1);
    bench
        .answer(|_| later.place(command(6, 6, quick())))
        .unwrap();
    assert_eq!(buys(&bench), 2);
}

/// ADR-0011: the engine stops between the record of the order and its send. The record is there, so
/// the order counts as one that may have left. It is never sent, and its key buys nothing more.
#[test]
fn t_a_017_an_order_that_was_recorded_and_not_sent_is_never_sent_after_a_restart() {
    let quick = || body(json!({"quick": true}));
    let mut before = Bench::new();
    let commands = OwnerCommands::new(Some(before.to_core.clone()), before.modes.clone());
    let placed = before.answer(|_| commands.place(command(1, 1, quick())));
    let placed = placed.unwrap();
    assert!(before.sent().is_empty());
    assert_eq!(before.state(placed.order_id.0), Some(OrderState::Created));

    let mut bench = starts_again(&before);
    let later = OwnerCommands::new(Some(bench.to_core.clone()), bench.modes.clone());
    for n in 2..4 {
        let again = bench.answer(|_| later.place(command(n, 1, quick())));
        let again = again.unwrap();
        assert_eq!(again.order_id.0, placed.order_id.0);
        assert_eq!(again.trade_id.0, placed.trade_id.0);
        bench.goes_on(100);
    }
    assert!(bench.sent().is_empty());
    let created = bench.records().into_iter();
    let created = created.filter(|it| matches!(it.event, Event::OrderCreated(_)));
    assert_eq!(created.count(), 1);
    let state = bench.state(placed.order_id.0);
    assert!(matches!(state, Some(OrderState::Unknown(_))), "{state:?}");
}
/// 12 §5 (ADR-0060): the gate `intent_valid` of a manual order holds `consent`, `TOKEN` or `QUICK`
/// and no other value. That of an automated entry holds none.
#[test]
fn the_consent_of_a_manual_order_is_token_or_quick_and_an_automated_entry_has_none() {
    // Each approved Decision in its order, with the value of its gate `intent_valid`.
    let consents = |bench: &Bench| {
        let records = bench.records().into_iter();
        let decided = records.filter_map(|record| match record.event {
            Event::DecisionRecorded(it) if it.outcome == Outcome::Approved => Some(it),
            _ => None,
        });
        let intent = decided.map(|it| {
            let mut gates = it
                .gates
                .into_iter()
                .filter(|it| it.gate == Gate::IntentValid);
            let gate = gates.next().unwrap();
            assert!(gates.next().is_none());
            gate.values.get("consent").cloned()
        });
        intent.collect::<Vec<_>>()
    };
    let mut bench = Bench::new();
    let token = token(&mut bench, &ticket());
    place(&mut bench, 1, &ticket(), token).unwrap();
    bench.goes_on(3);
    place(&mut bench, 2, &ticket(), Consent::Quick).unwrap();
    bench.goes_on(3);
    bench.approved(OTHER);
    let text = |it: &str| Some(EvidenceValue::Text(it.to_owned()));
    assert_eq!(consents(&bench), [text("TOKEN"), text("QUICK"), None]);
}

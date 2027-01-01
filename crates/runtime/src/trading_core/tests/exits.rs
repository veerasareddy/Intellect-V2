//! What protects a position in the running core, and the time that each stage of it takes.

use super::bench::strategy_of;
use super::*;
use intellect_core::config::{Activation, Entry, MANIFEST, SettingValue};
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::Shield;
use intellect_core::event::OrderResolvedOffPlatform;
use intellect_core::id::TradeId;
use intellect_core::num::Pct;
use intellect_core::signal_types::OrderPrice;
use intellect_core::trading_types::{OrderPurpose, PositionReport};
use std::mem;
use trading::account::{BoundSource, Lent, MaxHoldAction, ShieldSettings, SoftStop};
use trading::signal::decision::Strategy;

const MILLI: Duration = Duration::from_millis(1);

/// Each stage with the milliseconds since `from` at which it was passed.
fn stages(trace: &OrderTrace, from: MonoNs) -> Vec<(Stage, i64)> {
    let since = |at: MonoNs| (at.0 - from.0) / 1_000_000;
    let stamps = trace.stamps.iter();
    stamps.map(|it| (it.stage, since(it.at))).collect()
}

/// The traces that are complete, none of them lost.
#[track_caller]
fn traces<const N: usize>(bench: &Bench) -> [OrderTrace; N] {
    let (traces, lost) = bench.to_core.traces();
    assert_eq!(lost, 0);
    traces.try_into().unwrap()
}

/// The whole entry fills at the venue now, at its limit.
fn fills(bench: &Bench, order_id: OrderId) {
    let qty = bench.order(order_id).unwrap().open_qty();
    bench.at_the_venue(Act::OrderFilled {
        order: order_id,
        fill: Fill {
            qty: Qty::new(qty.into()),
            px: px("3.70"),
        },
    });
}

#[test]
fn t_perf_005_every_stage_of_an_entry_has_its_time_up_to_the_first_fill() {
    let mut bench = Bench::new();
    let offer = bench.offer(CALL);
    let proposed = bench.clock.mono_ns();
    let decided = bench.hands_over(offer).unwrap();
    bench.advance(3 * MILLI);
    bench.lap();
    let decision = decided.try_recv().unwrap();
    let queued: Vec<_> = decision.trace.iter().map(|it| it.queued_ns).collect();
    let wait = Some(3_000_000);
    assert_eq!(queued, [None, wait, None, None], "apart from the work");

    let order_id = bench.last_order();
    bench.advance(MILLI);
    bench.written();
    bench.venue.lock().is_full = true;
    bench.durable();
    bench.advance(MILLI);
    bench.venue.lock().is_full = false;
    bench.lap();
    bench.lap();
    assert_eq!(bench.state(order_id), Some(OrderState::Acked));
    let [] = traces(&bench);
    bench.advance(MILLI);
    let again = bench.clock.mono_ns();
    bench.core.traces.passes(order_id, Stage::VenueAck, again);
    fills(&bench, order_id);
    bench.lap();

    let [trace] = traces(&bench);
    assert_eq!(trace.order_id, order_id);
    assert_eq!(trace.purpose, OrderPurpose::Entry);
    assert_eq!(trace.venue, VenueId::Sim);
    assert_eq!(trace.bound, None, "a buy has none");
    assert_eq!(trace.stamps[..4], decision.trace);
    let expected = [
        (Stage::Proposed, 0),
        (Stage::Sized, 3),
        (Stage::Approved, 3),
        (Stage::OrderBuilt, 3),
        (Stage::JournalCommitted, 4),
        (Stage::SocketWritten, 5),
        (Stage::VenueAck, 5),
        (Stage::FirstFill, 6),
    ];
    assert_eq!(stages(&trace, proposed), expected);
}

#[test]
fn t_perf_005_a_refused_proposal_was_sized_and_not_approved() {
    let mut bench = Bench::new();
    let mut offer = bench.offer(CALL);
    offer.risk_pct = Some("0.0001".parse().unwrap());
    let decided = bench.hands_over(offer).unwrap();
    bench.lap();
    let decision = decided.try_recv().unwrap();
    assert_ne!(decision.outcome, Outcome::Approved);
    let stages: Vec<_> = decision.trace.iter().map(|it| it.stage).collect();
    assert_eq!(stages, [Stage::Proposed, Stage::Sized]);
}

/// An order that never leaves has no stage after that, and nobody goes on waiting for one.
#[test]
fn t_perf_005_the_way_of_an_order_that_does_not_leave_ends_there() {
    let mut bench = Bench::new();
    let order_id = bench.approved(CALL);
    bench.press(true);
    bench.durable();
    assert_eq!(bench.state(order_id), Some(OrderState::NotSent));
    let [trace] = traces(&bench);
    let last = trace.stamps.last().unwrap();
    assert_eq!(last.stage, Stage::JournalCommitted);
}

/// The broker has said before the fill that nothing is held, and nothing newer yet.
#[test]
fn r2_first_fill_snapshot_lag_200_bought_are_protected_at_once_while_the_broker_shows_zero() {
    let mut bench = Bench::new();
    let in_force = &bench.core.world.in_force;
    in_force.set("risk.max_qty_per_contract", SettingValue::Int(200));
    // 1 % of it pays for 200 contracts at 3.70.
    let money = bench.money_of(&simulated("RUN1"), 7_400_000);
    bench.core.heard(money).unwrap();
    let order_id = bench.working(CALL);
    let nothing = PositionReport {
        contract: ReportedContract {
            native: CALL.to_owned(),
            holding: Some(Holding::Contract(CALL.parse().unwrap())),
        },
        qty: Qty::new(0),
        avg_cost: None,
    };
    let nothing = bench.event(VenueReport::Positions {
        answer_to: None,
        account: simulated("RUN1"),
        positions: vec![nothing],
    });
    bench.core.heard(nothing).unwrap();

    bench.advance(MILLI);
    let filled = bench.clock.mono_ns();
    fills(&bench, order_id);
    bench.advance(MILLI);
    bench.lap();
    assert_eq!(bench.state(order_id), Some(OrderState::Filled));
    bench.advance(MILLI);
    bench.durable();
    bench.lap();

    let placed = |sent: &bench::Sent| (sent.kind, sent.qty);
    let sent: Vec<_> = bench.venue.lock().sent.iter().map(placed).collect();
    let once = ("place", Some(200));
    assert_eq!(sent, [once, once], "all of it, and never more");
    let [_, protection] = traces(&bench);
    assert!(matches!(protection.purpose, OrderPurpose::Protect(_)));
    let the_ledger = BoundSource {
        is_broker: false,
        is_snapshot_stale: true,
    };
    assert_eq!(protection.bound, Some(the_ledger));
    assert_eq!(protection.caused_at, filled);
    assert_eq!(protection.stamps[0].queued_ns, Some(1_000_000));
    let expected = [
        (Stage::FirstFill, 0),
        (Stage::OrderBuilt, 1),
        (Stage::JournalCommitted, 2),
        (Stage::ProtectWritten, 2),
        (Stage::ProtectAck, 2),
    ];
    assert_eq!(stages(&protection, filled), expected);
}

/// Nobody waits for whoever measures.
#[test]
fn t_perf_005_a_trace_without_room_is_lost_and_counted() {
    let mut bench = Bench::new();
    let order_id = bench.working(CALL);
    fills(&bench, order_id);
    bench.lap();
    let [one] = traces(&bench);
    let inbox = &bench.to_core.0;
    for _ in 0..1_026 {
        inbox.traced(one.clone());
    }
    let (traces, lost) = bench.to_core.traces();
    assert_eq!((traces.len(), lost), (1_024, 2));
    inbox.traced(one);
    inbox.end();
    let (traces, lost) = bench.to_core.traces();
    assert_eq!((traces.len(), lost), (1, 2), "the end keeps them");
}

// The prices and the values that a trade exits by.

/// The sells that went to the venue, each with its price.
fn sells(bench: &Bench) -> Vec<OrderPrice> {
    let inner = bench.venue.lock();
    let prices = inner.sent.iter().filter_map(|command| command.price);
    prices.skip(1).collect()
}

/// The entry has filled, and a stop runs that nobody has shown a price since.
fn stopped(bench: &mut Bench, order_id: OrderId, trade_id: TradeId) {
    fills(bench, order_id);
    bench.lap();
    bench.durable();
    bench.lap();
    let account = simulated("RUN1");
    let exit = What::StopExit {
        trade_id,
        stop: StopExit::HardStop,
        record: None,
    };
    let step = bench.core.step(&account, exit, None).unwrap();
    bench.core.keep(step, None);
    for _ in 0..4 {
        bench.durable();
        bench.lap();
    }
}

/// The last price came before the fill, when the account held nothing and kept no price. Without it
/// the stop would go to the market at once.
#[test]
fn a_stop_right_after_the_first_fill_knows_the_newest_price() {
    let mut bench = Bench::new();
    let order_id = bench.approved(CALL);
    let trade_id = bench.last_created().trade_id;
    bench.durable();
    bench.lap();
    stopped(&mut bench, order_id, trade_id);
    let under_the_bid = OrderPrice::Limit(px("3.50"));
    assert_eq!(sells(&bench).last(), Some(&under_the_bid));
}

/// REQ-MD-015, 13 §5 (ADR-0060): the market thread has not said for longer than
/// `md.exec_quote_max_age_ms` that the bid qualifies, so the stop sets no limit by it and sells at
/// the market price at once. At the limit itself the bid prices the rung.
#[test]
fn t_fsm_069_a_stop_sells_at_the_market_without_a_bid_qualified_within_the_limit() {
    for (waits, expected) in [
        (2_000, OrderPrice::Limit(px("3.50"))),
        (2_001, OrderPrice::Market),
    ] {
        let mut bench = Bench::new();
        let order_id = bench.approved(CALL);
        let trade_id = bench.last_created().trade_id;
        bench.durable();
        bench.lap();
        bench.advance(Duration::from_millis(waits));
        stopped(&mut bench, order_id, trade_id);
        assert_eq!(sells(&bench).last(), Some(&expected), "{waits}");
    }
}
/// The position was bought for the account itself. Dry Run comes on while its entry still works, and
/// the target, the stop and the owner's own cancel leave as without it (REQ-DRY-005).
#[test]
fn t_l_011_dry_run_never_refuses_what_protects_a_real_position() {
    let mut bench = Bench::new();
    let order_id = bench.approved(CALL);
    let trade_id = bench.last_created().trade_id;
    bench.durable();
    bench.lap();
    let other = bench.working(OTHER);
    bench.dry_run(true);
    assert_eq!(bench.modes.automated_book(), Book::Dry);
    bench.cancel(5, other).unwrap();
    stopped(&mut bench, order_id, trade_id);
    // Both entries and the owner's cancel, then the target, its cancel and the stop.
    let expected = ["place", "place", "cancel", "place", "cancel", "place"];
    assert_eq!(bench.sent(), expected);
    let under_the_bid = OrderPrice::Limit(px("3.50"));
    assert_eq!(sells(&bench).last(), Some(&under_the_bid));
}

/// What the owner sets later is for the next entry.
#[test]
fn a_trade_keeps_the_values_of_the_version_it_was_proposed_under() {
    let mut bench = Bench::new();
    let changed = InForce::shipped();
    let shipped = changed.now().settings().ladder_reprices;
    changed.set("ladder.reprices", SettingValue::Int(1));
    assert_ne!(shipped, 1);
    let version = changed.now().version().number;
    let offer = bench.offer_under(changed.now());
    let decided = bench.hands_over(offer).unwrap();
    bench.lap();
    assert_eq!(decided.try_recv().unwrap().outcome, Outcome::Approved);

    let values = &bench.core.world.values;
    // Not even the step that took the entry had to do without them.
    assert_eq!(values.missed(), [0; 0]);
    assert_eq!(values.ladder(version).reprices, 1);
    assert_eq!(values.ladder(version + 1).reprices, shipped);
    assert_eq!(values.missed(), [version + 1]);
}

/// The number is the same, and the content is another one.
#[test]
fn a_proposal_with_another_configuration_than_its_own_goes_back_to_its_sender() {
    let mut bench = Bench::new();
    let mut offer = bench.offer(CALL);
    let changed = InForce::shipped();
    changed.set("ladder.reprices", SettingValue::Int(1));
    let own = mem::replace(&mut offer.config, changed.now());
    assert_eq!(own.version().number, offer.config.version().number);
    let Err(NotTaken::OtherConfig(mut offer)) = bench.hands_over(offer) else {
        panic!("it was taken");
    };
    assert!(!bench.lap());
    assert_eq!(bench.modes.platform_mode(), PlatformMode::Ready);

    offer.config = own;
    let decided = bench.hands_over(offer).unwrap();
    bench.lap();
    assert_eq!(decided.try_recv().unwrap().outcome, Outcome::Approved);
}

/// So the first values under the number of a version are its values for good.
#[test]
fn no_value_that_a_trade_exits_by_waits_after_its_version_is_in_force() {
    let exits = |entry: &&Entry| {
        entry.id.starts_with("shield.")
            || entry.id.starts_with("ladder.")
            || entry.id == "expiry.liquidation_offset_min"
    };
    let all: Vec<_> = MANIFEST.iter().filter(exits).collect();
    assert!(!all.is_empty());
    for entry in all {
        assert_eq!(entry.activation, Activation::NextTrade, "{}", entry.id);
    }
}

/// The owner has changed the setting since. The new value is for the next entry.
#[test]
fn an_open_trade_exits_by_the_values_it_was_entered_with() {
    let mut bench = Bench::new();
    let order_id = bench.approved(CALL);
    let trade_id = bench.last_created().trade_id;
    bench.durable();
    bench.lap();
    let in_force = &bench.core.world.in_force;
    in_force.set("ladder.ticks_below_bid", SettingValue::Int(4));
    stopped(&mut bench, order_id, trade_id);
    let by_the_old_value = OrderPrice::Limit(px("3.50"));
    assert_eq!(sells(&bench).last(), Some(&by_the_old_value));
}

/// 21 % under the entry is more than the Rapid Shield lets go. That the owner has given it more room
/// since is for the next entry.
#[test]
fn the_shield_of_a_trade_sees_each_price_and_has_the_values_it_was_entered_with() {
    let mut bench = Bench::new();
    let order_id = bench.approved(CALL);
    bench.durable();
    bench.lap();
    fills(&bench, order_id);
    bench.goes_on(3);
    assert_eq!(sells(&bench).len(), 1, "the target");
    let in_force = &bench.core.world.in_force;
    let half = SettingValue::Pct(Pct::from_micros(500_000));
    in_force.set("shield.rapid.hard_stop_pct", half);

    bench.quote((CALL, "3.00", "3.10"));
    bench.goes_on(3);
    assert_eq!(sells(&bench).len(), 1);
    bench.quote((CALL, "2.90", "3.00"));
    bench.goes_on(3);
    let under_the_bid = OrderPrice::Limit(px("2.80"));
    assert_eq!(sells(&bench).last(), Some(&under_the_bid));
}

#[test]
fn a_shield_has_each_of_its_settings_and_none_of_the_other_one() {
    let percent = |percent: i64| Pct::from_micros(percent * 10_000);
    let share = |of: i64| SettingValue::Pct(percent(of));
    let minutes = |minutes: u64| Duration::from_secs(minutes * 60);
    let action = |name: &str| SettingValue::Text(name.to_owned());
    let on = SettingValue::Flag(true);
    let changes = |name: &str| {
        let own = [
            ("hard_stop_pct", share(11)),
            ("time_stop_minutes", SettingValue::Int(7)),
            ("time_stop_trail_pct", share(12)),
            ("time_stop_negative_trail_pct", share(13)),
            ("time_stop_extension_minutes", SettingValue::Int(8)),
            ("extension_loss_enabled", on.clone()),
            ("extension_loss_pct", share(14)),
            ("soft_stop_enabled", on.clone()),
            ("soft_stop_pct", share(15)),
            ("soft_stop_modify_pct", share(16)),
            ("max_hold_minutes", SettingValue::Int(90)),
            ("max_hold_action", action("custom_pct")),
            ("max_hold_custom_pct", share(17)),
            ("stale_sell_enabled", on.clone()),
            ("stale_sell_gap_pct", share(18)),
        ];
        own.map(|(id, value)| (format!("shield.{name}.{id}"), value))
    };
    let changed = ShieldSettings {
        hard_stop: percent(11),
        last_valid_hard_stop: None,
        time_stop: minutes(7),
        time_stop_trail: percent(12),
        time_stop_negative_trail: percent(13),
        extension: minutes(8),
        extension_loss: Some(percent(14)),
        soft_stop: Some(SoftStop {
            loss: percent(15),
            modify: percent(16),
        }),
        max_hold: minutes(90),
        max_hold_action: MaxHoldAction::CustomPct(percent(17)),
        stale_sell_gap: Some(percent(18)),
    };
    let of = |changes: BTreeMap<String, SettingValue>| {
        let config = InForce::shipped_but(changes).unwrap().now();
        Values::new([(1, config.settings().clone())].into()).unwrap()
    };
    let shipped = of(BTreeMap::new());
    let in_words = |values: &Values, shield| format!("{:?}", values.shield(1, shield));

    for (name, own, other) in [
        ("rapid", Shield::Rapid, Shield::Day),
        ("day", Shield::Day, Shield::Rapid),
    ] {
        let mut all = BTreeMap::from(changes(name));
        let values = of(all.clone());
        assert_eq!(in_words(&values, own), format!("{changed:?}"));
        assert_eq!(in_words(&values, other), in_words(&shipped, other));

        for switch in ["extension_loss", "soft_stop", "stale_sell"] {
            let id = format!("shield.{name}.{switch}_enabled");
            all.insert(id, SettingValue::Flag(false));
        }
        for (choice, means) in [
            ("market_sell", MaxHoldAction::MarketSell),
            ("breakeven_plus", MaxHoldAction::BreakevenPlus),
        ] {
            all.insert(format!("shield.{name}.max_hold_action"), action(choice));
            let less = ShieldSettings {
                extension_loss: None,
                soft_stop: None,
                max_hold_action: means,
                stale_sell_gap: None,
                ..changed
            };
            assert_eq!(in_words(&of(all.clone()), own), format!("{less:?}"));
        }
    }
}

/// The simulator account of the test as this journal has it. `timeout`: the one of every strategy.
pub(super) fn restored(records: Vec<Record>, timeout: Option<Duration>) -> Restored {
    let registry = Registry::shipped().unwrap();
    let lent = Lent {
        series: &|id, version| {
            let (class, expiry) = (id.class(), id.expiry());
            let series = registry.series_version(id.underlying(), class, expiry, version);
            series.map_err(|refusal| refusal.reason())
        },
        entry_timeout: &|_| timeout,
    };
    Account::restored(simulated("RUN1"), records, &lent).unwrap()
}

/// The venue would answer the connection, and an order must not count by what it was before.
#[test]
fn t_fsm_145_an_order_of_before_is_asked_for_before_the_venue_is_connected() {
    // An entry whose strategy cannot be read any more has no time that it may wait.
    for timeout in [Some(Duration::from_secs(300)), None] {
        let mut before = Bench::new();
        let working = before.working(CALL);
        let records = before.records();
        let mut setup = Setup::new();
        setup.parts.journal.hand_over(records.clone()).unwrap();
        setup.parts.ids = Box::new(SeededIds::new(10));
        setup.parts.seats.clear();
        setup.parts.returning.push(Returning {
            restored: restored(records, timeout),
            capital: None,
        });
        let bench = setup.build();
        assert!(bench.venue.lock().asked_before > 0);
        let state = bench.state(working);
        assert!(matches!(state, Some(OrderState::Unknown(_))), "{state:?}");
        let records = bench.records();
        let has = |of: &dyn Fn(&Event) -> bool| records.iter().any(|it| of(&it.event));
        let is_unknown =
            |event: &Event| matches!(event, Event::OrderUnknown(it) if it.order_id == working);
        let is_too_late = |event: &Event| {
            matches!(event, Event::OrderCancelRequested(it)
                if it.order_id == working && it.cause == CancelCause::EntryTimeout)
        };
        assert!(has(&is_unknown));
        assert_eq!(has(&is_too_late), timeout.is_none());
    }
}

/// The simulator never says that it has denied an order for good, so the owner has settled it.
#[test]
fn req_a_022_the_core_counts_the_orders_that_can_still_fill_late() {
    let mut before = Bench::new();
    before.working(CALL);
    let mut records = before.records();
    let is_of_order = |it: &&Record| matches!(it.event, Event::OrderCreated(_));
    let mut settled = records.iter().find(is_of_order).unwrap().clone();
    let Event::OrderCreated(created) = &settled.event else {
        unreachable!()
    };
    let order_id = created.order_id;
    settled.event = Event::OrderResolvedOffPlatform(OrderResolvedOffPlatform {
        order_id,
        broker_reference: "T-1".to_owned(),
        note: String::new(),
    });
    settled.event_id = EventId::draw(&mut SeededIds::new(99), settled.ts_ns).unwrap();
    settled.idempotency_key = IdempotencyKey::of(b"settled");
    records.push(settled);
    let mut setup = Setup::new();
    setup.parts.journal.hand_over(records.clone()).unwrap();
    setup.parts.ids = Box::new(SeededIds::new(10));
    setup.parts.seats.clear();
    setup.parts.returning.push(Returning {
        restored: restored(records, None),
        capital: None,
    });
    let mut bench = setup.build();
    bench.lap();
    assert_eq!(bench.to_core.observed().unwrap().unwrap().late_fills, 1);
}

/// The million of the simulator would buy many more.
#[test]
fn an_account_that_comes_back_for_dry_run_is_judged_by_the_same_capital_as_before() {
    let mut setup = Setup::new();
    let run: AccountRef = "ibkr:paper:DU1234567".parse().unwrap();
    let since = setup.clock.ts_ns();
    setup.parts.seats = vec![Seat::new(Account::new(run.clone()), since)];
    setup.parts.returning.push(Returning {
        restored: restored(Vec::new(), None),
        capital: Some(run.clone()),
    });
    setup.parts.agrees.insert(run.clone());
    let mut bench = setup.begin();
    bench.dry_run(true);
    let money = bench.money_of(&run, 50_000);
    bench.core.heard(money).unwrap();
    let mut offer = bench.offer(CALL);
    offer.account = run;
    let decided = bench.hands_over(offer).unwrap();
    bench.lap();
    assert_eq!(decided.try_recv().unwrap().outcome, Outcome::Approved);
    bench.durable();
    let inner = bench.venue.lock();
    let sent: Vec<_> = inner.sent.iter().map(|it| (&it.account, it.qty)).collect();
    assert_eq!(sent, [(&simulated("RUN1"), Some(1))]);
}

/// A night, and a time that the calendar does not reach.
#[test]
fn market_time_is_only_the_time_in_which_the_options_trade() {
    let bench = Bench::new();
    let world = &bench.core.world;
    let id = InstrumentId::from(UnderlyingId::Spy);
    let mut sessions = world.registry.sessions(id).map(|session| session.regular);
    let (first, second) = (sessions.next().unwrap(), sessions.next().unwrap());
    let last = sessions.next_back().unwrap();
    let hour = 3_600_000_000_000;
    let time = |from: i64, to: i64| world.market_time(UnderlyingId::Spy, TsNs(from), TsNs(to));

    let two = Some(Duration::from_secs(2 * 3_600));
    assert_eq!(time(first.close.0 - hour, second.open.0 + hour), two);
    assert_eq!(time(first.open.0 + hour, first.open.0 + 3 * hour), two);
    assert_eq!(time(first.close.0, second.open.0), Some(Duration::ZERO));
    assert_eq!(time(last.open.0, last.close.0), None);
    assert_eq!(time(first.open.0 - 100 * 24 * hour, first.close.0), None);
}

/// Ten minutes before the close the window is open, and no entry comes that it would sell at once
/// (13 §5d). The proposal says whether its strategy holds, and after a restart the start does.
#[test]
fn the_window_leaves_what_a_strategy_holds_to_settlement() {
    let own = StrategyRef {
        id: OWN.parse().unwrap(),
        version: DefinitionVersion::FIRST,
    };
    let later = StrategyRef {
        id: OWN.parse().unwrap(),
        version: DefinitionVersion::new(2).unwrap(),
    };
    for (by_the_start, by_the_proposal, holds) in [
        (vec![], false, false),
        (vec![], true, true),
        (vec![own], false, true),
        (vec![later], false, false),
    ] {
        let mut setup = Setup::new();
        setup.parts.holding = by_the_start;
        let mut bench = setup.begin();
        let registry = &bench.core.world.registry;
        let session = registry.session(InstrumentId::Spx, bench.clock.ts_ns());
        let left = session.unwrap().regular.close.0 - bench.clock.ts_ns().0;
        let left = Duration::from_nanos(left.unsigned_abs());
        bench.advance(left - Duration::from_secs(10 * 60));
        let money = bench.money_of(&simulated("RUN1"), 1_000_000);
        bench.core.heard(money).unwrap();
        bench.show(&MARKET);
        let mut offer = bench.offer(CALL);
        offer.holds_to_settlement = by_the_proposal;
        let decided = bench.hands_over(offer).unwrap();
        bench.lap();
        match decided.try_recv().unwrap().outcome {
            Outcome::Approved => assert!(holds),
            Outcome::Suppressed(reason) => {
                assert!(!holds);
                assert_eq!(reason.code, ReasonCode::TradeWindowClosed);
                continue;
            }
            other => panic!("{other:?}"),
        }
        let order_id = bench.last_order();
        bench.durable();
        bench.lap();
        fills(&bench, order_id);
        bench.goes_on(20);
        assert_eq!(sells(&bench).len(), 1, "only the target");
    }
}

/// One contract of 5900C, bought ten minutes before the close and held over it, with the settlement
/// time of its series. The day goes on, and nothing has settled.
fn held_over_the_close() -> (Bench, TsNs) {
    let mut bench = Bench::new();
    let registry = &bench.core.world.registry;
    let session = registry.session(InstrumentId::Spx, bench.clock.ts_ns());
    let settlement = session.unwrap().regular.close;
    let left = settlement.0 - bench.clock.ts_ns().0;
    let left = Duration::from_nanos(left.unsigned_abs());
    bench.advance(left - Duration::from_secs(10 * 60));
    let money = bench.money_of(&simulated("RUN1"), 1_000_000);
    bench.core.heard(money).unwrap();
    bench.show(&MARKET);
    let mut offer = bench.offer(CALL);
    offer.holds_to_settlement = true;
    let decided = bench.hands_over(offer).unwrap();
    bench.lap();
    assert_eq!(decided.try_recv().unwrap().outcome, Outcome::Approved);
    let order_id = bench.last_order();
    bench.durable();
    bench.lap();
    fills(&bench, order_id);
    bench.goes_on(20);
    bench.advance(Duration::from_secs(10 * 60));
    bench.goes_on(20);
    assert_eq!(states(&bench).last().unwrap(), "EXPIRY_PENDING_SETTLEMENT");
    (bench, settlement)
}

fn states(bench: &Bench) -> Vec<String> {
    let records = bench.records().into_iter();
    let states = records.filter_map(|record| match record.event {
        Event::TradeStateChanged(it) => Some(it.state.to_string()),
        _ => None,
    });
    states.collect()
}

/// The market shows this last value of the index, with this time of the provider.
fn shows(bench: &mut Bench, last: &str, at: Option<TsNs>, is_day_over: bool) {
    let mut market = snapshot(&*bench.clock, &[]);
    let mut spx = (*market.instruments[0]).clone();
    let value = spx.last.as_mut().unwrap();
    value.value.price = px(last);
    value.source_ts = at;
    market.instruments = vec![Arc::new(spx)];
    market.is_day_over = is_day_over;
    bench.to_core.market(Arc::new(market));
    bench.goes_on(20);
}

/// 09 §5a, 33 §2: the simulator settles by the last value of the index of a day that is over. The
/// index moves on after the close, so its first value there gives nothing yet.
#[test]
fn a_played_day_settles_by_its_last_value_after_the_close() {
    for (first, last, gross) in [
        ("5890", "5912.34", (1_234 - 370) * 1_000_000),
        ("5912.34", "5890", -370 * 1_000_000),
    ] {
        let (mut bench, close) = held_over_the_close();
        let qty = i128::from(bench.core.at_stop().open.positions[0].shown.qty.get());
        shows(&mut bench, first, Some(close), false);
        assert_eq!(states(&bench).last().unwrap(), "EXPIRY_PENDING_SETTLEMENT");
        shows(&mut bench, last, Some(TsNs(close.0 + 1)), true);
        let states = states(&bench);
        assert_eq!(
            states[states.len() - 2..],
            ["FLAT_PENDING_FINAL", "CLOSED_FINAL"]
        );
        let records = bench.records();
        let receipts = records.iter().filter_map(|record| match &record.event {
            Event::ReceiptIssued(it) => Some((it.status.to_string(), it.figures.gross.micros())),
            _ => None,
        });
        let expected = ["PROVISIONAL", "FINAL"].map(|it| (it.to_owned(), qty * gross));
        assert_eq!(receipts.collect::<Vec<_>>(), expected);
        // The day is over once: nothing is settled a second time.
        let count = records.len();
        shows(&mut bench, "5950", Some(TsNs(close.0 + 2)), true);
        assert_eq!(bench.records().len(), count);
    }
}

/// The settlement time itself counts, and without a time of the provider that of the receipt. A
/// value from before it is no close, and none is made up.
#[test]
fn a_day_without_a_value_after_the_close_leaves_the_trade_waiting() {
    for (since, waits) in [(Some(-1), true), (Some(0), false), (None, true)] {
        let (mut bench, close) = held_over_the_close();
        // Received at the time of the bench, long before the close.
        let at = since.map(|since| TsNs(close.0 + since));
        shows(&mut bench, "5912.34", at, true);
        let end = if waits {
            "EXPIRY_PENDING_SETTLEMENT"
        } else {
            "CLOSED_FINAL"
        };
        assert_eq!(states(&bench).last().unwrap(), end, "{since:?}");
        let has_a_receipt = |it: &Record| matches!(it.event, Event::ReceiptIssued(_));
        assert_eq!(bench.records().iter().any(has_a_receipt), !waits);
        // The end of the day is judged once, and nothing that is shown later changes it.
        shows(&mut bench, "5912.34", Some(close), true);
        assert_eq!(states(&bench).last().unwrap(), end, "{since:?}");
    }
}

/// The last trade of SPY after the close is not its official close, and what settles in the morning
/// has another value. The reason says which of them it is.
#[test]
fn only_an_index_option_that_settles_at_the_close_has_a_value_in_a_played_day() {
    let bench = Bench::new();
    let market = snapshot(&*bench.clock, &[]);
    let of_spx = &market.instruments[0].chain.as_ref().unwrap().series;
    let mut series = (**of_spx).clone();
    let mut market = market.clone();
    let mut spx = (*market.instruments[0]).clone();
    spx.last.as_mut().unwrap().source_ts = Some(series.times.settlement());
    market.instruments = vec![Arc::new(spx.clone())];
    assert_eq!(closing_value(&series, &market), Ok(px("5900")));

    let why = |series: &_, market: &_| closing_value(series, market).unwrap_err();
    series.settlement = Settlement::Am;
    assert!(why(&series, &market).contains("the opening prices"));
    series.settlement = Settlement::Pm;
    series.deliverable = Deliverable::Shares(NonZeroU32::new(100).unwrap());
    assert!(why(&series, &market).contains("in shares at the official close"));
    series.deliverable = Deliverable::Cash;
    spx.instrument = InstrumentId::Vix;
    market.instruments = vec![Arc::new(spx)];
    assert!(why(&series, &market).contains("no value of its index"));
}

/// 18, `lane.{lane}.hold_to_cash_settlement`: from the version of the strategy into what the core
/// is asked with.
#[test]
fn an_offer_says_whether_its_strategy_holds_to_settlement() {
    for holds in [false, true] {
        let mut bench = Bench::new();
        let Offer {
            proposed,
            config,
            account,
            plan_step,
            decided,
            ..
        } = *bench.offer(CALL);
        let strategy = Strategy {
            holds_to_settlement: holds,
            ..strategy_of(OWN)
        };
        let offer = Offer::new(proposed, &strategy, config, (account, plan_step), decided);
        assert_eq!(offer.holds_to_settlement, holds);
    }
}

/// Protection never stops for that.
#[test]
fn a_trade_whose_version_is_missing_is_protected_by_the_shipped_values() {
    let changed = InForce::shipped();
    changed.set("ladder.reprices", SettingValue::Int(1));
    let own = changed.now().settings().clone();
    let shipped = InForce::shipped().now().settings().ladder_reprices;
    let values = Values::new([(4, own)].into()).unwrap();
    assert_eq!(values.ladder(4).reprices, 1);
    assert_ne!(shipped, 1);
    assert_eq!(values.ladder(5).reprices, shipped);
}

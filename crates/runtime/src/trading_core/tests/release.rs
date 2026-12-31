//! What can have changed between a decision and the moment in which its command could leave, and what a
//! refusal must not take with it.

use super::bench::*;
use super::*;
use crate::trading_core::manual::{Consent, Order as Ticket};
use adapters::sim::{Call, Fault as Broken};
use intellect_core::config::SettingValue;
use intellect_core::definition::DefinitionVersion;
use intellect_core::event::DefinitionId;
use intellect_core::num::CurrencyCode;
use intellect_core::signal_types::OrderPrice;
use intellect_core::trading_types::{RejectClass, ReplaceMode, TradeSource};

fn fails(bench: &Bench, call: Call, how: Broken) {
    bench.venue.lock().broker.fault(call, how);
}

/// The reason in the journal for an order that never left.
fn why_not_sent(bench: &Bench, order_id: OrderId) -> ReasonCode {
    assert_eq!(bench.state(order_id), Some(OrderState::NotSent));
    let ends = events(bench).into_iter().filter_map(|event| match event {
        Event::OrderNotSent(it) if it.order_id == order_id => Some(it.reason),
        _ => None,
    });
    let reasons: Vec<_> = ends.collect();
    let [reason] = &reasons[..] else {
        panic!("{reasons:?}");
    };
    assert!(reason.fits_schema(), "{reason:?}");
    reason.code
}

fn events(bench: &Bench) -> Vec<Event> {
    let records = bench.records().into_iter();
    records.map(|record| record.event).collect()
}

// What a step holds beside its refusal.

/// The broker refuses the cancel of this order once. When this returns the time for the next try
/// has come, and the account has made no step since.
fn has_a_cancel_that_is_due(bench: &mut Bench, working: OrderId) {
    let refused = Broken::Refused {
        class: RejectClass::Temporary,
        code: "BUSY",
    };
    fails(bench, Call::Cancel, refused);
    bench.cancel(1, working).unwrap();
    bench.durable();
    bench.lap();
    assert_eq!(bench.state(working), Some(OrderState::Acked));
    assert_eq!(bench.sent().last(), Some(&"cancel"));
    bench.show(&MARKET);
    bench.advance(Duration::from_millis(1_050));
}

/// The account refuses the entry in the same step in which it decides the cancel.
#[test]
fn what_an_account_decides_beside_a_refused_entry_leaves() {
    let mut bench = Bench::new();
    bench.is_modest();
    let working = bench.working(OTHER);
    fails(&bench, Call::Place, Broken::NeverArrives);
    bench.approved(CALL);
    bench.durable();
    bench.advance(Duration::from_millis(3_100));
    bench.lap();
    has_a_cancel_that_is_due(&mut bench, working);

    let decision = bench.propose(CALL);
    assert_eq!(
        ended_at(&decision),
        (Gate::VenueReady, ReasonCode::OrderUnknown)
    );
    let [.., decided, cancelled] = &events(&bench)[..] else {
        panic!("the journal has them");
    };
    assert_eq!(*decided, Event::DecisionRecorded(decision));
    assert!(matches!(cancelled, Event::OrderCancelRequested(_)));
    bench.goes_on(3);
    assert_eq!(bench.sent(), ["place", "place", "cancel", "cancel"]);
    assert_eq!(bench.state(working), Some(OrderState::Cancelled));
}

#[test]
fn what_an_account_decides_beside_a_refused_cancel_leaves() {
    let mut bench = Bench::new();
    let working = bench.working(OTHER);
    // This one never leaves, so there is nothing to cancel afterwards.
    let gone = bench.approved(CALL);
    bench.cancel(2, gone).unwrap();
    has_a_cancel_that_is_due(&mut bench, working);
    // Asked from its own thread it could come a lap late, and the timer would do the other one first.
    let refused = bench
        .core
        .cancel(owner_command(3), gone, CancelCause::Owner);
    refused.unwrap().unwrap_err();
    bench.goes_on(3);
    assert_eq!(bench.sent(), ["place", "cancel", "cancel"]);
}

// The venue is away.

/// It is decided again after the reconnect, and not after the time for an order of unknown fate.
#[test]
fn t_fsm_233_an_exit_never_leaves_to_a_venue_that_is_away() {
    for is_full in [false, true] {
        let mut bench = Bench::new();
        let sell = bench.filled(CALL);
        assert_eq!(bench.state(sell), Some(OrderState::Created));
        bench.loses_the_venue();
        // To take a command back needs no room.
        bench.venue.lock().is_full = is_full;
        bench.durable();
        assert_eq!(bench.sent(), ["place"]);
        assert_eq!(why_not_sent(&bench, sell), ReasonCode::VenueNotReady);

        let before = bench.written();
        bench.goes_on(100);
        assert_eq!(bench.written(), before, "nothing is decided meanwhile");
        bench.venue.lock().is_full = false;
        bench.finds_the_venue();
        bench.goes_on(20);
        assert_eq!(bench.sent(), ["place", "place"]);
    }
}

#[test]
fn t_fsm_252_a_cancel_never_leaves_to_a_venue_that_is_away() {
    let mut bench = Bench::new();
    let working = bench.working(CALL);
    bench.cancel(1, working).unwrap();
    bench.loses_the_venue();
    bench.durable();
    assert_eq!(bench.sent(), ["place"]);
    assert_eq!(bench.state(working), Some(OrderState::Acked));
    bench.finds_the_venue();
    bench.goes_on(20);
    assert_eq!(bench.sent(), ["place", "cancel"]);
    assert_eq!(bench.state(working), Some(OrderState::Cancelled));
}

/// What happened there meanwhile nobody knows until it is compared.
#[test]
fn t_api_009_no_entry_leaves_after_a_reconnect_that_nobody_has_compared() {
    for in_one_lap in [false, true] {
        let mut bench = Bench::new();
        let order_id = bench.approved(CALL);
        bench.at_the_venue(Act::ConnectionLost);
        if !in_one_lap {
            bench.lap();
        }
        // The answer with the list is lost.
        fails(&bench, Call::Question, Broken::NeverArrives);
        bench.finds_the_venue();
        bench.durable();
        assert_eq!(bench.sent(), [""; 0]);
        assert_eq!(why_not_sent(&bench, order_id), ReasonCode::VenueNotReady);
    }
}

/// The simulator can be in order while the account whose capital has judged the entry is not, and the
/// other way round.
#[test]
fn t_api_009_no_dry_run_entry_leaves_while_one_of_its_two_accounts_is_in_doubt() {
    for in_doubt in [None, Some(false), Some(true)] {
        let (mut bench, run, _) = in_dry_run();
        let money = bench.money_of(&run, 50_000);
        bench.core.heard(money).unwrap();
        let mut offer = bench.offer(CALL);
        offer.account = run.clone();
        let decided = bench.hands_over(offer).unwrap();
        bench.lap();
        assert_eq!(decided.try_recv().unwrap().outcome, Outcome::Approved);
        let order_id = bench.last_order();
        match in_doubt {
            Some(true) => {
                bench.core.world.link.hears(&ConnectionChange::LinkLost);
            }
            Some(false) => assert!(bench.core.world.agrees.remove(&run)),
            None => {}
        }
        bench.durable();
        let sent: &[&str] = if in_doubt.is_some() { &[] } else { &["place"] };
        assert_eq!(bench.sent(), sent);
        if in_doubt.is_some() {
            assert_eq!(why_not_sent(&bench, order_id), ReasonCode::VenueNotReady);
        }
    }
}

// What the invariants of 20 see.

#[test]
fn req_a_022_the_core_leaves_what_its_accounts_hold_against_a_limit() {
    let mut bench = Bench::new();
    let observed = |bench: &mut Bench| {
        bench.goes_on(10);
        bench.to_core.observed().unwrap().unwrap()
    };
    let nothing = Money::from_micros(0, CurrencyCode::Usd);
    bench.filled(CALL);
    assert_eq!(observed(&mut bench).over_capital, Some(nothing));
    // The account has lost what the position can lose.
    let money = bench.money_of(&simulated("RUN1"), 100);
    bench.core.heard(money).unwrap();
    let over = observed(&mut bench).over_capital.unwrap();
    assert!(over.micros() > 0, "{over:?}");
    let last = observed(&mut bench);
    assert_eq!(last.late_fills, 0);
    // It says when it has said so.
    assert_eq!(last.at, bench.clock.mono_ns());
}

/// An amount that nobody knows is not one of zero.
#[test]
fn req_a_022_the_core_says_so_when_the_money_behind_a_trade_is_unknown() {
    let (mut bench, run, _) = in_dry_run();
    let money = bench.money_of(&run, 50_000);
    bench.core.heard(money).unwrap();
    let mut offer = bench.offer(CALL);
    offer.account = run.clone();
    let decided = bench.hands_over(offer).unwrap();
    bench.lap();
    assert_eq!(decided.try_recv().unwrap().outcome, Outcome::Approved);
    let observed = |bench: &mut Bench| {
        bench.core.observes_at = MonoNs(0);
        bench.core.observe(bench.clock.mono_ns());
        bench.to_core.observed().unwrap().unwrap().over_capital
    };
    let nothing = Money::from_micros(0, CurrencyCode::Usd);
    assert_eq!(observed(&mut bench), Some(nothing));
    // The simulator holds the order, and the account with the capital is gone.
    let seats = &mut bench.core.seats;
    seats.retain(|seat| *seat.account().named() != run);
    assert_eq!(observed(&mut bench), None);
}

// Other orders, the plan and the session.

#[test]
fn t_fsm_233_an_entry_stays_when_another_on_its_contract_becomes_unknown() {
    let mut bench = Bench::new();
    bench.is_modest();
    fails(&bench, Call::Place, Broken::NeverArrives);
    let lost = bench.approved(CALL);
    bench.durable();
    bench.advance(Duration::from_millis(2_900));
    bench.show(&MARKET);
    let next = bench.approved(CALL);
    bench.advance(Duration::from_millis(200));
    bench.lap();
    assert!(matches!(bench.state(lost), Some(OrderState::Unknown(_))));
    bench.durable();
    assert_eq!(bench.sent(), ["place"]);
    assert_eq!(why_not_sent(&bench, next), ReasonCode::OrderUnknown);
    let (traces, _) = bench.to_core.traces();
    let trace = traces.iter().find(|it| it.order_id == next).unwrap();
    let last = trace.stamps.last().unwrap();
    assert_eq!(last.stage, Stage::JournalCommitted, "it was never written");
}

/// 12 §9.5: it works under the version that it was made by. Only a pause and an archive end it,
/// also when an edit has come with them.
#[test]
fn an_entry_of_a_strategy_that_was_only_edited_leaves() {
    for (is_there, paused, leaves) in [
        (true, false, true),
        (true, true, false),
        (false, false, false),
    ] {
        let mut bench = Bench::new();
        let order_id = bench.approved(CALL);
        let strategies: &[_] = if is_there { &[(OWN, paused)] } else { &[] };
        let mut activated = plan(2, strategies).activated().unwrap().clone();
        for member in &mut activated.members {
            if matches!(member.id, DefinitionId::Strategy(_)) {
                member.version = DefinitionVersion::new(2).unwrap();
            }
        }
        let edited = Arc::new(Plan::new(Some(activated), Vec::new(), Vec::new()));
        bench.answer(|core| core.activate(edited)).unwrap();
        bench.durable();
        let sent: &[&str] = if leaves { &["place"] } else { &[] };
        assert_eq!(bench.sent(), sent, "{is_there} {paused}");
        if !leaves {
            let why = why_not_sent(&bench, order_id);
            assert_eq!(why, ReasonCode::StrategyNotActive);
        }
        // A new proposal of the old version is refused in every case.
        bench.show(&MARKET);
        assert_eq!(code(&bench.propose(OTHER)), ReasonCode::StrategyNotActive);
    }
}

/// The options of the day have their last second, and the quote is still good after it.
#[test]
fn t_fsm_233_an_entry_does_not_leave_after_the_close() {
    let mut bench = Bench::new();
    // No setting allows this. It leaves the close itself as the only thing that is in the way.
    let none = (
        "expiry.liquidation_offset_min".to_owned(),
        SettingValue::Int(0),
    );
    let config = InForce::shipped_but([none].into()).unwrap().now();
    let values = Values::new([(1, config.settings().clone())].into());
    bench.core.world.values = values.unwrap();
    let session = bench
        .core
        .world
        .registry
        .session(InstrumentId::Spx, bench.clock.ts_ns());
    let left = session.unwrap().regular.close.0 - bench.clock.ts_ns().0;
    bench.advance(Duration::from_nanos(left.unsigned_abs()) - SECOND);
    let money = bench.money_of(&simulated("RUN1"), 1_000_000);
    bench.core.heard(money).unwrap();
    bench.show(&MARKET);
    let order_id = bench.approved(CALL);
    bench.advance(SECOND);
    bench.durable();
    assert_eq!(bench.sent(), [""; 0]);
    assert_eq!(why_not_sent(&bench, order_id), ReasonCode::SessionClosed);
}

// How long a proposal waits.

/// What the core does with a proposal that has waited so long. `kept_by` had its turn before it.
fn after_a_wait(kept_by: &str, ttl_ms: Option<i64>, waited: Duration) -> (Bench, Decision) {
    let mut bench = Bench::new();
    if let Some(ttl_ms) = ttl_ms {
        let in_force = &bench.core.world.in_force;
        in_force.set("risk.intent_ttl_ms", SettingValue::Int(ttl_ms));
    }
    let offer = bench.offer(CALL);
    let decided = bench.hands_over(offer).unwrap();
    match kept_by {
        "the venue" => {
            bench.venue.lock().is_endless = true;
            bench.lap();
            bench.venue.lock().is_endless = false;
        }
        "the journal" => {
            bench.core.unwritten.push_back(Vec::new());
            bench.lap();
        }
        _ => {}
    }
    assert!(decided.try_recv().is_err());
    bench.advance(waited);
    let market = Arc::new(snapshot(&*bench.clock, &MARKET));
    bench.to_core.market(market);
    bench.core.see_the_market().unwrap();
    bench.lap();
    let decision = *decided.try_recv().unwrap();
    (bench, decision)
}

/// 30 §3: an approval holds for `risk.intent_ttl_ms`. A proposal waits for no longer than that for
/// its judgement, and the Decision names what it had waited for.
#[test]
fn a_proposal_that_has_waited_too_long_is_not_judged_any_more() {
    let millis = Duration::from_millis;
    for kept_by in ["the venue", "the journal", "its turn"] {
        let (_, in_time) = after_a_wait(kept_by, None, millis(2_000));
        assert_eq!(in_time.outcome, Outcome::Approved, "{kept_by}");

        let (bench, late) = after_a_wait(kept_by, None, millis(2_001));
        let ended = ended_at(&late);
        assert_eq!(ended, (Gate::VenueReady, ReasonCode::VenueNotReady));
        let Outcome::Suppressed(reason) = &late.outcome else {
            panic!("{late:?}");
        };
        let state = format!("this trade had waited too long for {kept_by}");
        assert_eq!(reason.evidence["state"], EvidenceValue::Text(state));
        let waited = &late.gates.last().unwrap().values["waited_ms"];
        assert_eq!(waited, &EvidenceValue::Integer(2_001));
        let asked = |gate| late.gates.iter().any(|it| it.gate == gate);
        assert!(!asked(Gate::PlanVersion) && !asked(Gate::RiskRails));
        assert!(bench.core.waiting.is_empty());
        let stored = bench.record(late.decision_id.as_bytes()).unwrap().1.event;
        assert_eq!(stored, Event::DecisionRecorded(late));
    }
    let (_, longer) = after_a_wait("its turn", Some(3_000), millis(2_001));
    assert_eq!(longer.outcome, Outcome::Approved);
}

const HOUR: i64 = 3_600_000;

/// The clock of the day and the other one go on by so many milliseconds.
fn clocks_go(bench: &Bench, day: i64, awake: i64) {
    let (ts, mono) = (bench.clock.ts_ns(), bench.clock.mono_ns());
    let ts = TsNs(ts.0 + day * 1_000_000);
    bench.clock.set(ts, MonoNs(mono.0 + awake * 1_000_000));
}

/// The market thread makes a snapshot now, and the core takes it before anything else.
fn new_market(bench: &mut Bench) {
    let market = Arc::new(snapshot(&*bench.clock, &MARKET));
    bench.to_core.market(market);
    bench.core.see_the_market().unwrap();
}

/// The state that a gate names, and how long the proposal had waited.
fn too_late(decision: &Decision) -> (EvidenceValue, EvidenceValue) {
    let ended = ended_at(decision);
    assert_eq!(ended, (Gate::VenueReady, ReasonCode::VenueNotReady));
    let Outcome::Suppressed(reason) = &decision.outcome else {
        panic!("{decision:?}");
    };
    let waited = &decision.gates.last().unwrap().values["waited_ms"];
    (reason.evidence["state"].clone(), waited.clone())
}

/// One clock may stand still while the computer sleeps, and the other one can be set back. Either
/// one alone ends a proposal, and the quote is new in each case.
#[test]
fn a_proposal_is_as_old_as_the_clock_says_that_says_more() {
    let long = "this trade had waited too long for its turn";
    let set_back = "the clock of this computer was set back, so nobody knows how old this trade is";
    for (day, awake, expected) in [
        (2_000, 10, None),
        (2_000, 2_000, None),
        (0, 2_000, None),
        (600_000, 10, Some((long, 600_000))),
        (2_001, 10, Some((long, 2_001))),
        (2_000, 3_000, Some((long, 3_000))),
        (10 - HOUR, 10, Some((set_back, 10))),
        (-1, 0, Some((set_back, 0))),
    ] {
        let mut bench = Bench::new();
        let offer = bench.offer(CALL);
        let decided = bench.hands_over(offer).unwrap();
        clocks_go(&bench, day, awake);
        new_market(&mut bench);
        bench.lap();
        let decision = *decided.try_recv().unwrap();
        let Some((state, waited_ms)) = expected else {
            assert_eq!(decision.outcome, Outcome::Approved, "{day} {awake}");
            continue;
        };
        let state = EvidenceValue::Text(state.to_owned());
        let named = (state, EvidenceValue::Integer(waited_ms));
        assert_eq!(too_late(&decision), named, "{day} {awake}");
    }
}

/// Its last call is new and its decision is a minute old, also when one of the clocks says less.
#[test]
fn a_proposal_that_was_sent_back_and_is_offered_again_goes_on_getting_older() {
    for (day, awake) in [(60_000, 60_000), (60_000, 10), (1_000, 60_000)] {
        let mut bench = Bench::new();
        let offer = bench.offer(CALL);
        for _ in 0..WAITING {
            let other = bench.offer(CALL);
            bench.hands_over(other).unwrap();
        }
        let Err(NotTaken::Full(offer)) = bench.hands_over(offer) else {
            panic!("there was room");
        };
        clocks_go(&bench, day, awake);
        for _ in 0..WAITING {
            bench.lap();
        }
        new_market(&mut bench);
        let decided = bench.hands_over(offer).unwrap();
        bench.lap();
        let (_, waited) = too_late(&decided.try_recv().unwrap());
        assert_eq!(waited, EvidenceValue::Integer(60_000), "{day} {awake}");
    }
}

/// The proposal is of now, and the market thread has made nothing since. After a new snapshot the same
/// trade is approved.
#[test]
fn a_quote_is_as_old_as_the_clock_says_that_says_more() {
    for (day, awake, is_good) in [
        (2_000, 10, true),
        (2_000, 2_000, true),
        (600_000, 10, false),
        (2_001, 10, false),
        (2_000, 3_000, false),
        // An hour would be before the trade window of the strategy.
        (-HOUR / 2, 10, false),
        (-1, 0, false),
    ] {
        let mut bench = Bench::new();
        clocks_go(&bench, day, awake);
        // The report of the money would be too old after the sleep.
        let money = bench.money_of(&simulated("RUN1"), 1_000_000);
        bench.core.heard(money).unwrap();
        let decision = bench.propose(CALL);
        if is_good {
            assert_eq!(decision.outcome, Outcome::Approved, "{day} {awake}");
            continue;
        }
        let ended = (Gate::QuoteQualified, ReasonCode::QuoteNotQualified);
        assert_eq!(ended_at(&decision), ended, "{day} {awake}");
        new_market(&mut bench);
        let decision = bench.propose(CALL);
        assert_eq!(decision.outcome, Outcome::Approved, "{day} {awake}");
    }
}

/// The journal takes its time, and the clocks do what they want meanwhile. The quote is new.
#[test]
fn t_fsm_233_an_approval_ends_by_the_clock_that_says_more() {
    for (day, awake, ends_by) in [
        (1_999, 1_999, None),
        (600_000, 10, Some(ReasonCode::IntentExpired)),
        (1_000, 2_000, Some(ReasonCode::IntentExpired)),
        (10 - HOUR, 10, Some(ReasonCode::VenueNotReady)),
        (-1, 0, Some(ReasonCode::VenueNotReady)),
    ] {
        let mut bench = Bench::new();
        let order_id = bench.approved(CALL);
        clocks_go(&bench, day, awake);
        new_market(&mut bench);
        bench.durable();
        match ends_by {
            None => assert_eq!(bench.sent(), ["place"]),
            Some(code) => {
                assert_eq!(bench.sent(), [""; 0], "{day} {awake}");
                assert_eq!(why_not_sent(&bench, order_id), code, "{day} {awake}");
            }
        }
    }
}

// Which commands count as exposure.

/// The kill switch stops a change that makes an entry cost more, and lets a cheaper one and that of a
/// sell go. It is pressed after the change was taken and before it leaves.
#[test]
fn t_api_009_only_a_change_of_what_reduces_risk_passes_the_kill_switch() {
    let of_an_entry = [("3.50", true), ("3.70", false)].map(|(px, leaves)| (true, px, leaves));
    for (is_entry, price, leaves) in of_an_entry.into_iter().chain([(false, "3.90", true)]) {
        let mut bench = Bench::new();
        bench.core.world.capabilities.replace_mode = ReplaceMode::AtomicAmend;
        // An order of the moment in which the venue came back has to be shown by it first.
        bench.advance(TICK);
        let ticket = Ticket {
            account: simulated("RUN1"),
            contract: OTHER.parse().unwrap(),
            qty: NonZeroU32::MIN,
            price: OrderPrice::Limit(px("3.60")),
            target: None,
        };
        let place = |core: &ToCore| core.place(owner_command(2), ticket, Consent::Quick);
        let entry = bench.answer(place).unwrap().unwrap().order_id;
        let sell = bench.filled(CALL);
        bench.durable();
        bench.lap();
        for order_id in [entry, sell] {
            assert_eq!(bench.state(order_id), Some(OrderState::Acked));
        }
        let order_id = if is_entry { entry } else { sell };
        let terms = (Some(px(price)), None);
        let taken = bench.answer(|core| core.modify(owner_command(1), order_id, terms));
        assert_eq!(taken.unwrap(), Ok(()), "{price}");
        bench.press(true);
        bench.durable();
        let inner = bench.venue.lock();
        let mut of_it = inner.sent.iter().filter(|sent| sent.order == order_id);
        let has_left = of_it.any(|sent| sent.kind == "replace");
        assert_eq!(has_left, leaves, "{price}");
    }
}

/// More is only approved on a quote that an entry could be approved on. Less needs none.
#[test]
fn a_raise_on_an_old_quote_is_refused_and_a_cheaper_change_is_not() {
    let mut bench = Bench::new();
    bench.core.world.capabilities.replace_mode = ReplaceMode::AtomicAmend;
    bench.advance(TICK);
    let ticket = Ticket {
        account: simulated("RUN1"),
        contract: OTHER.parse().unwrap(),
        qty: NonZeroU32::MIN,
        price: OrderPrice::Limit(px("3.60")),
        target: None,
    };
    let place = |core: &ToCore| core.place(owner_command(2), ticket, Consent::Quick);
    let entry = bench.answer(place).unwrap().unwrap().order_id;
    bench.goes_on(3);
    bench.advance(Duration::from_secs(120));
    let mut changes = |n, price| {
        let terms = (Some(px(price)), None);
        let done = bench.answer(|core| core.modify(owner_command(n), entry, terms));
        done.unwrap()
    };
    match changes(3, "3.70") {
        Err(Refusal::Because(reason)) => assert_eq!(reason.code, ReasonCode::QuoteNotQualified),
        other => panic!("{other:?}"),
    }
    assert_eq!(changes(4, "3.50"), Ok(()));
}

// The room at the venue.

/// The queue of the venue gets room while the core goes through what waits.
#[test]
fn nothing_overtakes_a_command_that_finds_no_room() {
    let mut bench = Bench::new();
    let orders = [CALL, OTHER].map(|contract| bench.approved(contract));
    bench.venue.lock().no_room_for.set(1);
    bench.durable();
    let states = orders.map(|order_id| bench.state(order_id));
    assert_eq!(states, [Some(OrderState::Created); 2]);
    bench.lap();
    assert_eq!(bench.sent(), ["place", "place"]);
}

// The journal has failed.

/// 10 §2 takes back only what has no durable record, and every entry.
#[test]
fn t_a_013_a_durable_exit_leaves_after_the_journal_has_failed() {
    for is_full in [false, true] {
        let mut bench = Bench::new();
        bench.is_modest();
        let working = bench.working(OTHER);
        let sell = bench.filled(CALL);
        let entry = {
            bench.show(&MARKET);
            bench.approved(OTHER)
        };
        let last = bench.written();
        // This one comes after the last durable record.
        bench.cancel(1, working).unwrap();
        bench.venue.lock().is_full = is_full;
        // The word of the failure takes the place of the one that would have freed them.
        bench.to_core.answered(Answer::Durable(last));
        bench.to_core.answered(Answer::Failed {
            durable_seq: last,
            error: JournalError::Panicked,
        });
        bench.lap();
        if is_full {
            assert_eq!(bench.state(sell), Some(OrderState::Created));
            bench.venue.lock().is_full = false;
            bench.lap();
        }
        assert_eq!(bench.sent(), ["place", "place", "place"]);
        assert_eq!(bench.venue.lock().sent[2].order, sell);
        assert_eq!(bench.state(entry), Some(OrderState::NotSent));
        assert_eq!(bench.state(working), Some(OrderState::Acked));
        bench.lap();
        assert_eq!(bench.state(sell), Some(OrderState::Acked));
        assert!(bench.core.waiting.is_empty());
    }
}

/// The sells that this step decides.
fn decided(step: &Step) -> Vec<OrderId> {
    let made = step
        .records
        .iter()
        .filter_map(|record| match &record.event {
            Event::OrderCreated(created) => Some(created.order_id),
            _ => None,
        });
    made.collect()
}

/// The sell was decided before the journal failed, and has no durable record. Nobody has refused it,
/// so it goes with a new identifier as soon as a record is taken again.
#[test]
fn t_fsm_258_a_sell_whose_record_is_lost_goes_as_soon_as_one_is_taken() {
    let mut bench = Bench::new();
    let sell = bench.filled(CALL);
    let account = simulated("RUN1");
    let durable_seq = bench.core.durable_seq;
    let error = JournalError::Panicked;
    bench
        .to_core
        .answered(Answer::Failed { durable_seq, error });
    bench.lap();
    assert_eq!(bench.state(sell), Some(OrderState::NotSent));
    assert_eq!(bench.sent(), ["place"]);
    bench.advance(Duration::from_mins(1));
    let step = bench.core.step(&account, What::Tick, None).unwrap();
    assert_eq!(decided(&step), []);
    assert!(bench.core.waiting.is_empty());

    bench.core.has_failed = false;
    let step = bench.core.step(&account, What::Tick, None).unwrap();
    let [again] = decided(&step)[..] else {
        panic!("{step:?}");
    };
    assert_ne!(again, sell);
}

/// The connection is away too. What waits for a record is taken back all the same, so that it does
/// not leave when the venue is there again.
#[test]
fn t_fsm_258_without_the_venue_a_sell_without_its_record_is_taken_back_too() {
    let mut bench = Bench::new();
    let sell = bench.filled(CALL);
    bench.loses_the_venue();
    let durable_seq = bench.core.durable_seq;
    let error = JournalError::Panicked;
    bench
        .to_core
        .answered(Answer::Failed { durable_seq, error });
    bench.lap();
    assert_eq!(bench.state(sell), Some(OrderState::NotSent));
    assert!(bench.core.waiting.is_empty());
    bench.finds_the_venue();
    assert_eq!(bench.sent(), ["place"]);
}

/// The journal fails after a step has decided the exit and before the core has kept that step. Its
/// order is no refusal of the exit: that waits for a record, and says so.
#[test]
fn t_fsm_278_an_exit_that_the_failure_overtakes_waits_for_a_record() {
    let mut bench = Bench::new();
    // Its protective sell has not left, so the exit takes its place in one step.
    bench.filled(CALL);
    let trade_id = bench.last_created().trade_id;
    let account = simulated("RUN1");
    let exit = What::StopExit {
        trade_id,
        stop: StopExit::HardStop,
        record: None,
    };
    let step = bench.core.step(&account, exit, None).unwrap();
    let [order_id] = decided(&step)[..] else {
        panic!("{step:?}");
    };
    bench.core.journal_failed(&JournalError::Panicked);
    bench.core.keep(step, None);
    bench.lap();
    assert_eq!(bench.state(order_id), Some(OrderState::NotSent));
    assert_eq!(bench.sent(), ["place"]);
    let held = |bench: &Bench| {
        let exit = bench.core.seats[0].account().exit(trade_id).unwrap();
        match exit.not_closed() {
            Some(NotClosed::Held(reason)) => reason.code,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(held(&bench), ReasonCode::NoDurableRecord);

    bench.core.has_failed = false;
    let step = bench.core.step(&account, What::Tick, None).unwrap();
    assert_eq!(decided(&step).len(), 1, "{step:?}");
}

// What the core lends to a judgement.

#[test]
fn a_trade_names_the_plan_that_it_was_approved_under() {
    let mut bench = Bench::new();
    bench.plan(4, &[(OWN, false)]);
    bench.approved(CALL);
    let sources = events(&bench).into_iter().filter_map(|event| match event {
        Event::TradePlanned(planned) => Some(planned.source),
        _ => None,
    });
    let sources: Vec<_> = sources.collect();
    assert!(
        matches!(sources[..], [TradeSource::Strategy { plan_epoch: 4, .. }]),
        "{sources:?}"
    );
}

#[test]
fn t_api_009_no_entry_is_approved_while_a_value_is_about_to_change() {
    let mut bench = Bench::new();
    bench.core.world.in_force.hold_everywhere();
    let decision = bench.propose(CALL);
    code(&decision);
    assert!(bench.core.waiting.is_empty());
}

/// 13 §4: a position is worth what a buyer pays. The stock of an exercise is worth its last price.
#[test]
fn the_core_lends_the_prices_of_the_market() {
    let bench = Bench::new();
    let contract: ContractId = CALL.parse().unwrap();
    let account = simulated("RUN1");
    bench.core.world.lend(Action::AutomatedEntry, |sources| {
        let nbbo = (sources.nbbo)(&contract);
        assert_eq!(nbbo, Some((px("3.70"), px("3.80"))));
        let price = |holding| (sources.price)(&account, &holding);
        assert_eq!(price(Holding::Contract(contract.clone())), Some(px("3.70")));
        let stock = |underlying| price(Holding::DeliveredStock(underlying));
        assert_eq!(stock(UnderlyingId::Spx), Some(px("5900")));
        assert_eq!(stock(UnderlyingId::Spy), None);
    });
}

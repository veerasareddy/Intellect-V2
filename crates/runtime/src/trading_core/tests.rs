//! The laps of the core one by one, on a real journal and the simulated broker. No test waits for a
//! clock.

mod alerts;
pub(crate) mod bench;
mod blocks;
mod exits;
mod failing;
mod link;
mod manual;
mod owner;
mod planned_stop;
mod played;
mod release;
mod starts;
mod view;

use super::*;
use crate::market_loop::tests::logged;
use adapters::sim::{Act, Call, Fault as Broken};
use bench::{
    Bench, CALL, LIMIT, MARKET, OTHER, OWN, Setup, offer_of, option, plan, press, px, simulated,
    snapshot,
};
use intellect_core::config::SettingValue;
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::{Book, FeedQuality, Side};
use intellect_core::event::{Event, OrderCancelRequested, PlanMember, Stream};
use intellect_core::fees::Fill;
use intellect_core::id::{DecisionId, EventId, IdempotencyKey, SeededIds, TradeId};
use intellect_core::market_types::{InstrumentState, NoChain, Unqualified};
use intellect_core::num::Qty;
use intellect_core::scope::ExecKey;
use intellect_core::signal_types::{Decision, Gate, OrderPrice, Outcome, Verdict};
use intellect_core::trading_types::{
    ConnectionChange, EntryKind, ExecutionReport, ExpiryOutcome, ExpiryReport, OrderLookup,
    OrderMark, OrderPurpose, OrderReport, OrderState, PlatformMode, QuestionNo, RejectClass,
    ReportedContract, ReportedIds, ReportedStatus, StopExit,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, TryRecvError, channel};
use storage::journal::JournalError;
use storage::read::Reader;
use trading::account::{Account, NotClosed};

/// How long nothing must happen.
const QUIET: Duration = Duration::from_millis(200);

const SECOND: Duration = Duration::from_secs(1);

/// Why a Decision ended without a trade.
#[track_caller]
fn code(decision: &Decision) -> ReasonCode {
    match &decision.outcome {
        Outcome::Suppressed(reason) | Outcome::NoTrade(reason) => {
            assert!(reason.fits_schema(), "{reason:?}");
            reason.code
        }
        Outcome::Approved => panic!("approved: {decision:#?}"),
    }
}

/// The gate that ended it, with its reason.
fn ended_at(decision: &Decision) -> (Gate, ReasonCode) {
    let last = decision.gates.last().unwrap();
    assert_eq!(last.verdict, Verdict::Fail);
    (last.gate, code(decision))
}

/// A record that the journal takes and nobody else is about.
fn filler(ids: &mut SeededIds, decision: &Decision, at: TsNs) -> Record {
    let event_id = EventId::draw(ids, at).unwrap();
    Record {
        event_id,
        stream: Stream::System,
        ts_ns: at,
        mono_ns: MonoNs(0),
        causation_id: None,
        correlation_id: None,
        idempotency_key: IdempotencyKey::of(event_id.as_bytes()),
        event: Event::DecisionRecorded(Decision {
            decision_id: DecisionId::draw(ids, at).unwrap(),
            ..decision.clone()
        }),
    }
}

// The way of an entry.

#[test]
fn t_a_013_an_entry_leaves_only_after_the_core_has_seen_its_record_durable() {
    let mut bench = Bench::new();
    let order_id = bench.approved(CALL);
    bench.written();
    for _ in 0..3 {
        bench.lap();
    }
    assert_eq!(
        bench.sent(),
        [""; 0],
        "it is in the file, and nobody has said so"
    );
    assert_eq!(bench.state(order_id), Some(OrderState::Created));

    bench.durable();
    assert_eq!(bench.sent(), ["place"]);
    bench.lap();
    assert_eq!(bench.state(order_id), Some(OrderState::Acked));

    bench.quote((CALL, "3.60", "3.70"));
    bench.lap();
    assert_eq!(bench.state(order_id), Some(OrderState::Filled));
    assert_eq!(bench.sent(), ["place"], "each command leaves once");
}

#[test]
fn t_a_013_whatever_the_venue_gets_is_in_the_file_by_then() {
    let mut bench = Bench::new();
    let reader = Reader::open(&bench.temp.0).unwrap();
    bench.approved(CALL);
    let record = *bench.core.waiting[0].record.as_bytes();
    let was_there = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&was_there);
    bench.venue.lock().at_send = Some(Box::new(move || {
        let found = reader.record_by_key(&IdempotencyKey::of(&record)).unwrap();
        seen.store(found.is_some(), Ordering::SeqCst);
    }));
    bench.durable();
    assert_eq!(bench.sent(), ["place"]);
    assert!(was_there.load(Ordering::SeqCst));
}

#[test]
fn a_word_about_older_records_frees_nothing() {
    let mut bench = Bench::new();
    let before = bench.written();
    bench.approved(CALL);
    bench.to_core.answered(Answer::Durable(before));
    bench.lap();
    assert_eq!(bench.sent(), [""; 0]);

    // And it takes nothing back.
    bench.venue.lock().is_full = true;
    bench.durable();
    bench.venue.lock().is_full = false;
    bench.to_core.answered(Answer::Durable(before));
    bench.lap();
    assert_eq!(bench.sent(), ["place"]);
}

#[test]
fn t_fsm_223_a_decision_stands_before_the_trade_that_it_made_and_in_one_item() {
    let mut bench = Bench::new();
    bench.show(&[(CALL, "3.70", "3.80")]);
    let decision = bench.propose(CALL);
    let order = bench.core.waiting[0].record;
    let (decided, record) = bench.record(decision.decision_id.as_bytes()).unwrap();
    let (created, _) = bench.record(order.as_bytes()).unwrap();
    let Event::DecisionRecorded(stored) = record.event else {
        panic!("{:?}", record.event);
    };
    assert_eq!(stored, decision);
    assert!(decided < created, "{decided} {created}");
    assert_eq!(stored.book, Book::Paper);
}

/// Scenario 60 with T-STU-014, T-STU-038 and T-FSM-222: the proposal is under way when the owner
/// pauses, archives or edits its strategy or its scanner. It leaves its Decision and nothing else.
#[test]
fn scenario_60_t_stu_014_t_stu_038_t_fsm_222_a_proposal_of_what_is_not_active_is_refused() {
    type Change = fn(&mut Vec<PlanMember>, usize);
    let changes: [Change; 3] = [
        |members, at| members[at].paused = true,
        |members, at| drop(members.remove(at)),
        |members, at| members[at].version = DefinitionVersion::new(2).unwrap(),
    ];
    let whose = [ReasonCode::StrategyNotActive, ReasonCode::ScannerNotActive];
    for (at, expected) in whose.into_iter().enumerate() {
        for (number, change) in changes.iter().enumerate() {
            let mut bench = Bench::new();
            let offer = bench.offer(CALL);
            let mut activated = plan(2, &[(OWN, false)]).activated().unwrap().clone();
            change(&mut activated.members, at);
            let plan = Arc::new(Plan::new(Some(activated), Vec::new(), Vec::new()));
            bench.answer(|core| core.activate(plan)).unwrap();
            let before = bench.written();
            let decided = bench.hands_over(offer).unwrap();
            bench.lap();
            let decision = decided.try_recv().unwrap();
            assert_eq!(
                ended_at(&decision),
                (Gate::PlanVersion, expected),
                "{number}"
            );
            let Outcome::Suppressed(why) = &decision.outcome else {
                panic!("{decision:?}");
            };
            assert_eq!(why.evidence["scanner_version"], EvidenceValue::Integer(1));
            assert!(why.evidence.contains_key("scanner"));
            let (seq, _) = bench.record(decision.decision_id.as_bytes()).unwrap();
            assert_eq!((seq, bench.written()), (before + 1, before + 1));
            bench.durable();
            assert!(bench.core.waiting.is_empty() && bench.sent().is_empty());
        }
    }
}

/// Scenario 98 before there is a plan: the risk settings alone size the entry, and the Decision says
/// so.
#[test]
fn scenario_98_without_a_plan_the_risk_settings_size_the_entry() {
    let mut bench = Bench::new();
    let decision = bench.propose(CALL);
    assert_eq!(decision.outcome, Outcome::Approved);
    let mut gates = decision.gates.iter();
    let step = gates.find(|it| it.gate == Gate::PlanStep).unwrap();
    let words = EvidenceValue::Text("plan not connected".to_owned());
    assert_eq!(step.values["stage"], words);
}

/// Scenario 47: the receipt of the decision says what the RiskAuthority has cut off from the size.
#[test]
fn scenario_47_what_was_cut_off_from_the_size_stands_in_the_receipt() {
    let mut bench = Bench::new();
    let decision = bench.propose(CALL);
    let order_id = bench.last_order();
    let account = bench.core.seats[0].account();
    let bought = account.order(order_id).unwrap().open_qty();
    let adjustments = decision.receipt.unwrap().adjustments;
    let [adjusted] = &adjustments[..] else {
        panic!("{adjustments:?}");
    };
    assert_eq!(adjusted.reason_code, ReasonCode::QtyRoundedDown);
    assert_eq!(adjusted.applied, SettingValue::Int(bought.into()));
}

/// The number of an offer is the one that its entry is judged by.
#[test]
fn t_fsm_225_an_offer_is_judged_by_its_own_number_of_trades() {
    for (limit, expected) in [(1, Some(ReasonCode::StrategyTradesFull)), (2, None)] {
        let mut bench = Bench::new();
        bench.working(CALL);
        let mut offer = bench.offer(OTHER);
        offer.max_concurrent = limit;
        let decided = bench.hands_over(offer).unwrap();
        bench.lap();
        let decision = decided.try_recv().unwrap();
        let ended = (decision.outcome != Outcome::Approved).then(|| code(&decision));
        assert_eq!(ended, expected, "{limit}");
    }
}

// Nothing leaves that the owner or the plan has stopped.

/// What can stop an entry, each by its name.
const STOPS: [&str; 5] = ["kill switch", "dry run", "halted", "paused", "removed"];

fn stop(bench: &mut Bench, how: &str) {
    match how {
        "kill switch" => bench.press(true),
        "dry run" => bench.dry_run(true),
        "halted" => bench.modes.halt(HaltCause::LedgerUnbalancedEntries),
        "paused" => bench.plan(2, &[(OWN, true)]),
        "removed" => bench.plan(2, &[]),
        other => panic!("{other}"),
    }
}

#[test]
fn t_api_009_what_is_stopped_before_the_approval_is_not_approved() {
    for how in STOPS {
        let mut bench = Bench::new();
        stop(&mut bench, how);
        let decision = bench.propose(CALL);
        code(&decision);
        bench.durable();
        assert_eq!(bench.sent(), [""; 0], "{how}");
        assert!(bench.core.waiting.is_empty(), "{how}");
    }
    // The RiskAuthority hears of the switches itself, and refuses before it reserves.
    let mut bench = Bench::new();
    bench.press(true);
    let refused = (Gate::RiskRails, ReasonCode::KillSwitch);
    assert_eq!(ended_at(&bench.propose(CALL)), refused);
}

#[test]
fn t_api_009_what_is_stopped_after_the_approval_never_leaves() {
    for how in STOPS {
        let mut bench = Bench::new();
        let order_id = bench.approved(CALL);
        stop(&mut bench, how);
        bench.durable();
        bench.durable();
        assert_eq!(bench.sent(), [""; 0], "{how}");
        assert_eq!(bench.state(order_id), Some(OrderState::NotSent), "{how}");
        assert!(bench.core.waiting.is_empty(), "{how}");
    }
}

#[test]
fn t_api_009_what_is_stopped_between_durable_and_the_release_never_leaves() {
    for how in STOPS {
        let mut bench = Bench::new();
        let order_id = bench.approved(CALL);
        bench.venue.lock().is_full = true;
        bench.durable();
        assert_eq!(bench.state(order_id), Some(OrderState::Created), "{how}");
        stop(&mut bench, how);
        bench.venue.lock().is_full = false;
        bench.lap();
        bench.durable();
        assert_eq!(bench.sent(), [""; 0], "{how}");
        assert_eq!(bench.state(order_id), Some(OrderState::NotSent), "{how}");
    }
}

/// 16 §4 and 12 §9.5: the kill switch, a pause and an archive cancel what works. The other two only
/// keep new entries from leaving. The record of the cancel is durable before it leaves.
#[test]
fn t_api_009_of_what_has_left_before_the_kill_switch_a_pause_and_an_archive_cancel_it() {
    let causes = [
        Some(CancelCause::KillSwitch),
        None,
        None,
        Some(CancelCause::StrategyNotActive),
        Some(CancelCause::StrategyNotActive),
    ];
    for (how, cause) in STOPS.into_iter().zip(causes) {
        let mut bench = Bench::new();
        let order_id = bench.working(CALL);
        stop(&mut bench, how);
        bench.lap();
        assert_eq!(bench.sent(), ["place"], "{how}: nothing is durable");
        // Two causes, or one that lasts, never make two cancels.
        if cause.is_some() {
            bench.press(true);
        }
        bench.durable();
        bench.durable();
        let sent: &[&str] = if cause.is_some() {
            &["place", "cancel"]
        } else {
            &["place"]
        };
        assert_eq!(bench.sent(), sent, "{how}");
        let ended = cause.map_or(OrderState::Acked, |_| OrderState::Cancelled);
        assert_eq!(bench.state(order_id), Some(ended), "{how}");
        let records = bench.records().into_iter();
        let wished = records.filter_map(|record| match record.event {
            Event::OrderCancelRequested(it) => Some(it.cause),
            _ => None,
        });
        assert_eq!(wished.collect::<Vec<_>>(), Vec::from_iter(cause), "{how}");
    }
}

/// 12 §9.5: only edited, it goes on working. The pause of another strategy is nothing to it, and a
/// fill that comes after the pause is booked and protected under its own receipt.
#[test]
fn t_fsm_209_a_fill_after_the_pause_is_booked_and_protected() {
    let mut bench = Bench::new();
    let order_id = bench.working(CALL);
    bench.plan(2, &[(OWN, false), ("st_other", true)]);
    bench.durable();
    assert_eq!(bench.sent(), ["place"]);

    bench
        .venue
        .lock()
        .broker
        .fault(Call::Cancel, Broken::NeverArrives);
    bench.plan(3, &[(OWN, true)]);
    bench.durable();
    assert_eq!(bench.sent(), ["place", "cancel"]);
    bench.quote((CALL, "3.60", "3.70"));
    bench.lap();
    assert_eq!(bench.state(order_id), Some(OrderState::Filled));
    let sell = bench.last_created();
    let protects = OrderPurpose::Protect(OrderMark::FillProtection);
    assert_eq!(sell.purpose, protects);
    bench.durable();
    bench.durable();
    assert_eq!(bench.sent(), ["place", "cancel", "place"]);
    assert_eq!(bench.state(sell.order_id), Some(OrderState::Acked));
}

/// 08, "A wanted cancel": one that the venue refused goes again after `ladder.rung_interval_ms`,
/// and not before, until the entry is dead.
#[test]
fn a_cancel_that_is_refused_goes_again_after_its_interval() {
    let mut bench = Bench::new();
    let order_id = bench.working(CALL);
    let refused = Broken::Refused {
        class: RejectClass::Temporary,
        code: "BUSY",
    };
    bench.venue.lock().broker.fault(Call::Cancel, refused);
    bench.press(true);
    let config = InForce::shipped().now();
    let tenths = config.settings().ladder_rung_interval_ms / 100;
    bench.durable();
    bench.goes_on(tenths - 1);
    assert_eq!(bench.sent(), ["place", "cancel"]);
    assert_eq!(bench.state(order_id), Some(OrderState::Acked));
    bench.goes_on(3);
    assert_eq!(bench.sent(), ["place", "cancel", "cancel"]);
    assert_eq!(bench.state(order_id), Some(OrderState::Cancelled));
}

// An entry is decided on live data only. What is held goes on being judged by the last quote.

/// The same market with another quality of the feed, or without this contract.
fn show_changed(bench: &mut Bench, change: impl Fn(&mut InstrumentState)) {
    let mut market = snapshot(&*bench.clock, &MARKET);
    for state in &mut market.instruments {
        change(Arc::make_mut(state));
    }
    bench.to_core.market(Arc::new(market));
    bench.lap();
}

fn drops_the_call(state: &mut InstrumentState) {
    if let Ok(chain) = &mut state.chain {
        chain.contracts.retain(|it| it.contract.to_string() != CALL);
    }
}

#[test]
fn an_entry_needs_a_live_feed_and_its_contract_in_the_chain_of_this_moment() {
    let mut bench = Bench::new();
    // The quote of a moment ago is still young enough.
    bench.show(&MARKET);
    for feed in [FeedQuality::Stale, FeedQuality::Down] {
        let offer = bench.offer(CALL);
        show_changed(&mut bench, |state| state.feed = feed);
        let decided = bench.hands_over(offer).unwrap();
        bench.lap();
        let decision = decided.try_recv().unwrap();
        // The block of the feed (16 §7) ends it before its quote is looked at.
        let expected = (Gate::Mode, ReasonCode::FeedStale);
        assert_eq!(ended_at(&decision), expected, "{feed:?}");
    }
    let offer = bench.offer(CALL);
    show_changed(&mut bench, drops_the_call);
    let decided = bench.hands_over(offer).unwrap();
    bench.lap();
    let expected = (Gate::QuoteQualified, ReasonCode::QuoteNotQualified);
    assert_eq!(ended_at(&decided.try_recv().unwrap()), expected);
    bench.show(&MARKET);
    bench.approved(CALL);
}

/// 11 §3a: that rule is for entries. An exit goes by the last quote with its own age, and the shield
/// still hears a price that comes for the contract alone.
#[test]
fn what_is_held_keeps_its_last_quote_when_the_feed_goes_and_its_contract_leaves_the_chain() {
    for goes_down in [false, true] {
        let change = |state: &mut InstrumentState| {
            drops_the_call(state);
            if goes_down {
                state.feed = FeedQuality::Down;
            }
        };
        let mut bench = Bench::new();
        let target = bench.filled(CALL);
        bench.durable();
        bench.goes_on(3);
        assert_eq!(bench.state(target), Some(OrderState::Acked));
        let contract: ContractId = CALL.parse().unwrap();
        let last = Arc::clone(&bench.core.world.shown[&contract].0);
        show_changed(&mut bench, change);
        assert_eq!(bench.core.world.shown[&contract].0.quote, last.quote);
        bench.goes_on(3);
        assert_eq!(bench.state(target), Some(OrderState::Acked));
        bench.quote((CALL, "2.70", "2.80"));
        bench.goes_on(3);
        assert_eq!(bench.state(target), Some(OrderState::Cancelled));
        let inner = bench.venue.lock();
        let stop = inner.sent.last().unwrap();
        assert_eq!(
            (stop.kind, stop.price),
            ("place", Some(OrderPrice::Limit(px("2.60"))))
        );
    }
}

/// 33 §2: nobody confirms a quote whose contract is not in the chain any more. The sell leaves, and it
/// fills when the contract is shown again.
#[test]
fn t_rsh_001_nothing_fills_on_the_old_quote_of_a_contract_that_has_left_the_chain() {
    let gone = |state: &mut InstrumentState| state.chain = Err(NoChain::AnalyticsOnly);
    for leaves in [drops_the_call as fn(&mut InstrumentState), gone] {
        let mut bench = Bench::new();
        bench.filled(CALL);
        let (account, trade_id) = (simulated("RUN1"), bench.last_created().trade_id);
        bench.goes_on(3);
        assert_eq!(bench.venue.lock().executions.len(), 1);
        show_changed(&mut bench, leaves);
        let step = bench.core.step(&account, flatten(trade_id), None);
        bench.core.keep(step.unwrap(), None);
        // Every step of the ladder, up to the sell at market.
        bench.goes_on(300);
        assert_eq!(bench.venue.lock().executions.len(), 1);
        let sold = bench.venue.lock().sent.last().map(|it| it.price);
        assert_eq!(sold, Some(Some(OrderPrice::Market)));
        bench.show(&MARKET);
        bench.goes_on(3);
        assert_eq!(bench.venue.lock().executions.len(), 2);
    }
}

const fn flatten(trade_id: TradeId) -> What {
    What::Flatten {
        trade_id,
        is_confirmed: false,
    }
}

/// The very state of before counts as a confirmation of what is shown, but not after its contract
/// was away: the simulator has to hear that it is qualified again.
#[test]
fn t_rsh_001_a_contract_that_comes_back_with_the_quote_of_before_fills_again() {
    let mut bench = Bench::new();
    bench.filled(CALL);
    let (account, trade_id) = (simulated("RUN1"), bench.last_created().trade_id);
    bench.goes_on(3);
    let market = Arc::new(snapshot(&*bench.clock, &MARKET));
    bench.to_core.market(Arc::clone(&market));
    bench.lap();
    show_changed(&mut bench, drops_the_call);
    let step = bench.core.step(&account, flatten(trade_id), None);
    bench.core.keep(step.unwrap(), None);
    bench.goes_on(300);
    assert_eq!(bench.venue.lock().executions.len(), 1);
    bench.to_core.market(market);
    bench.lap();
    bench.goes_on(3);
    assert_eq!(bench.venue.lock().executions.len(), 2);
}

#[test]
fn nothing_is_approved_before_the_boot_gate_has_passed() {
    let mut bench = Setup::not_ready().begin();
    assert!(bench.may_enter().is_err());
    code(&bench.propose(CALL));
    bench.modes.ready();
    bench.approved(OTHER);
}

#[test]
fn after_the_modes_are_closed_no_entry_leaves() {
    let mut bench = Bench::new();
    let order_id = bench.approved(CALL);
    bench.modes.close();
    bench.durable();
    assert_eq!(bench.sent(), [""; 0]);
    assert_eq!(bench.state(order_id), Some(OrderState::NotSent));
}

/// Whoever presses waits for the entry that is just leaving, and for nothing else.
#[test]
fn t_api_009_a_press_is_answered_after_the_entry_that_is_leaving_has_left() {
    let mut bench = Bench::new();
    bench.approved(CALL);
    let (say, said) = channel();
    let modes = bench.modes.clone();
    let (tell, told) = channel();
    bench.venue.lock().at_send = Some(Box::new(move || {
        let (modes, say) = (modes.clone(), say.clone());
        let pressing = thread::spawn(move || {
            press(&modes, true);
            let _ = say.send(());
        });
        let answered = said.recv_timeout(QUIET);
        tell.send((pressing, answered)).unwrap();
    }));
    bench.durable();
    let (pressing, answered) = told.recv_timeout(LIMIT).unwrap();
    assert_eq!(answered, Err(RecvTimeoutError::Timeout));
    pressing.join().unwrap();
    assert_eq!(bench.sent(), ["place"]);
    bench.approved_none(OTHER);
}

// The market between the approval and the release.

#[test]
fn t_fsm_226_an_entry_leaves_only_at_the_price_it_was_sized_at() {
    for (bid, leaves) in [
        ("3.70", true),
        ("3.80", true),
        ("3.60", true),
        ("3.90", false),
        ("3.50", false),
        // The feed has lost its bid.
        ("", false),
    ] {
        let mut bench = Bench::new();
        let order_id = bench.approved(CALL);
        bench.quote((CALL, bid, "4.00"));
        bench.durable();
        let sent: &[&str] = if leaves { &["place"] } else { &[] };
        assert_eq!(bench.sent(), sent, "{bid}");
        let is_withdrawn = bench.state(order_id) == Some(OrderState::NotSent);
        assert_eq!(is_withdrawn, !leaves, "{bid}");
    }

    // A quote that is called good without the side the price was made from is no price either.
    let mut bench = Bench::new();
    bench.approved(CALL);
    let mut state = option((CALL, "", "4.00"));
    state.qualified = Ok(());
    bench.to_core.quote(Arc::new(state));
    bench.lap();
    let before = bench.written();
    bench.durable();
    assert_eq!(bench.sent(), [""; 0]);
    assert!(bench.written() > before, "the journal has the end too");
}

#[test]
fn a_quote_that_nobody_has_confirmed_for_too_long_is_none() {
    // The intent itself is good for two seconds from its approval on.
    for (after_ms, leaves) in [(1_000, true), (1_001, false)] {
        let mut bench = Bench::new();
        bench.advance(SECOND);
        bench.approved(CALL);
        bench.advance(Duration::from_millis(after_ms));
        bench.durable();
        let sent: &[&str] = if leaves { &["place"] } else { &[] };
        assert_eq!(bench.sent(), sent, "{after_ms}");
    }
    let mut bench = Bench::new();
    bench.advance(Duration::from_millis(2_001));
    assert_eq!(code(&bench.propose(CALL)), ReasonCode::QuoteNotQualified);
}

/// The same states come again while the feed lives and nothing changes. That confirms each quote, and
/// the simulator does not get its size a second time (33 §2).
#[test]
fn a_quote_that_comes_again_is_confirmed_and_its_size_is_not_offered_twice() {
    let mut bench = Bench::new();
    let market = Arc::new(snapshot(&*bench.clock, &MARKET));
    let mut shown = Vec::new();
    for _ in 0..2 {
        bench.to_core.market(Arc::clone(&market));
        bench.lap();
        shown.push(bench.venue.lock().shown);
        bench.advance(Duration::from_millis(1_500));
    }
    assert_eq!(shown[0], shown[1]);
    assert_eq!(bench.propose(CALL).outcome, Outcome::Approved);
}

#[test]
fn an_intent_that_has_run_out_does_not_leave_at_a_good_price_either() {
    let mut bench = Bench::new();
    let order_id = bench.approved(CALL);
    bench.advance(Duration::from_secs(2));
    bench.quote((CALL, "3.70", "3.80"));
    bench.durable();
    assert_eq!(bench.sent(), [""; 0]);
    assert_eq!(bench.state(order_id), Some(OrderState::NotSent));
}

#[test]
fn an_entry_does_not_leave_while_the_venue_is_away() {
    let mut bench = Bench::new();
    let order_id = bench.approved(CALL);
    bench.at_the_venue(Act::ConnectionLost);
    bench.durable();
    assert_eq!(bench.sent(), [""; 0]);
    assert_eq!(bench.state(order_id), Some(OrderState::NotSent));
    code(&bench.propose(OTHER));
}

/// Each has a gate of its own, and the receipt shows which one it was.
#[test]
fn t_fsm_227_what_the_market_does_before_the_judgement_ends_the_proposal_too() {
    type Change = fn(&mut OptionState);
    let changes: [(Change, Gate, ReasonCode); 3] = [
        // Nobody looks at the price of a quote that is not qualified.
        (
            |it| it.qualified = Err(Unqualified::Warming),
            Gate::QuoteQualified,
            ReasonCode::QuoteNotQualified,
        ),
        (
            |it| it.quote = option((CALL, "3.90", "4.00")).quote,
            Gate::PriceBand,
            ReasonCode::IntentVoid,
        ),
        (|_| {}, Gate::VenueReady, ReasonCode::VenueNotReady),
    ];
    for (change, gate, reason) in changes {
        let mut bench = Bench::new();
        if gate == Gate::VenueReady {
            bench
                .core
                .world
                .link
                .hears(&ConnectionChange::HeartbeatLate);
        }
        let offer = bench.offer(CALL);
        let mut state = option((CALL, "3.70", "3.80"));
        change(&mut state);
        bench.to_core.quote(Arc::new(state));
        bench.lap();
        let decided = bench.hands_over(offer).unwrap();
        bench.lap();
        assert_eq!(ended_at(&decided.try_recv().unwrap()), (gate, reason));
        assert!(bench.core.waiting.is_empty());
    }
}

#[test]
fn the_core_lends_the_fees_of_the_broker_that_the_simulator_stands_for() {
    let bench = Bench::new();
    let world = &bench.core.world;
    let of_the_broker = world.registry.fees(UnderlyingId::Spx, VenueId::Ibkr);
    let lent = world.fees(VenueId::Sim, UnderlyingId::Spx);
    assert_eq!(lent.as_ref(), of_the_broker);
    assert!(lent.is_some());
}

#[test]
fn before_the_open_there_is_no_session_yet() {
    let bench = Bench::new();
    let world = &bench.core.world;
    let running = world
        .registry
        .session(InstrumentId::Spx, bench.clock.ts_ns());
    let (date, opens) = running.map(|it| (it.date, it.regular.open)).unwrap();
    let session = |at| world.session(UnderlyingId::Spx, at);
    assert_eq!(session(opens).ok(), Some(date));
    let closed = session(TsNs(opens.0 - 1)).err().unwrap();
    assert!(closed.ended.unwrap() < date);
    assert!(closed.next_open.unwrap().starts_with(&date.to_string()));
}

// What reduces risk, and what waits for its turn.

/// The account places the target of the new position by itself.
#[test]
fn an_exit_leaves_whatever_stops_the_entries() {
    for how in ["kill switch", "dry run", "halted"] {
        let mut bench = Bench::new();
        let order_id = bench.working(CALL);
        stop(&mut bench, how);
        bench.quote((CALL, "3.60", "3.70"));
        bench.lap();
        assert_eq!(bench.state(order_id), Some(OrderState::Filled), "{how}");
        bench.durable();
        assert_eq!(bench.sent(), ["place", "place"], "{how}");
    }
}

/// A venue that names an order only in its answer gets one after the other (05 §1a).
#[test]
fn an_entry_that_the_account_does_not_send_yet_goes_on_waiting() {
    let mut bench = Bench::new();
    bench.core.world.capabilities.lookup = OrderLookup::HistoryOnly;
    let orders = [CALL, OTHER].map(|contract| bench.approved(contract));
    bench.durable();
    assert_eq!(bench.sent(), ["place"]);
    assert_eq!(bench.state(orders[1]), Some(OrderState::Created));
    bench.lap();
    assert_eq!(bench.sent(), ["place", "place"]);
}

/// Its cancel is decided when the order takes one, with a record of its own.
#[test]
fn a_wish_holds_no_command() {
    let mut bench = Bench::new();
    let order_id = bench.approved(CALL);
    let held = bench.core.waiting.back().unwrap();
    let (_, mut record) = bench.record(held.record.as_bytes()).unwrap();
    for is_wish in [true, false] {
        record.event = Event::OrderCancelRequested(OrderCancelRequested {
            order_id,
            cause: CancelCause::Owner,
            is_wish,
        });
        assert_eq!(Held::of(&record, &mut None).is_none(), is_wish);
    }
}

// A venue that takes nothing, and one that never ends.

#[test]
fn t_a_013_without_room_at_the_venue_the_order_stays_created() {
    let mut bench = Bench::new();
    let order_id = bench.approved(CALL);
    bench.venue.lock().is_full = true;
    bench.durable();
    bench.lap();
    assert_eq!(bench.sent(), [""; 0]);
    assert_eq!(bench.state(order_id), Some(OrderState::Created));
    bench.venue.lock().is_full = false;
    bench.lap();
    assert_eq!(bench.sent(), ["place"]);
}

#[test]
fn an_endless_venue_holds_up_what_adds_exposure_and_nothing_else() {
    let mut bench = Bench::new();
    let working = bench.working(CALL);
    let waiting = bench.approved(OTHER);
    bench.venue.lock().is_endless = true;

    let offer = bench.offer(CALL);
    let decided = bench.hands_over(offer).unwrap();
    bench.durable();
    assert_eq!(bench.state(waiting), Some(OrderState::Created));

    bench.cancel(1, working).unwrap();
    bench.durable();
    assert_eq!(bench.sent(), ["place", "cancel"]);
    bench.plan(2, &[]);
    let tick = bench.core.next_tick;
    bench.advance(TICK);
    bench.lap();
    assert!(bench.core.next_tick.0 > tick.0);
    assert!(decided.try_recv().is_err());

    bench.venue.lock().is_endless = false;
    bench.durable();
    assert_eq!(
        code(&decided.try_recv().unwrap()),
        ReasonCode::StrategyNotActive
    );
    assert_eq!(bench.state(waiting), Some(OrderState::NotSent));
    assert_eq!(bench.sent(), ["place", "cancel"]);
}

#[test]
fn a_fill_is_booked_before_what_depends_on_it() {
    let mut bench = Bench::new();
    let order_id = bench.working(CALL);
    let qty = bench.order(order_id).unwrap().open_qty();
    // The cancel waits already, and the lap has heard the venue once when it fills.
    bench.to_core.0.wait(Duration::ZERO);
    let to_core = bench.to_core.clone();
    let asked = thread::spawn(move || {
        to_core.cancel(bench::owner_command(1), order_id, CancelCause::Owner)
    });
    bench.to_core.0.wait(LIMIT);
    bench.venue.lock().then = Some(Act::OrderFilled {
        order: order_id,
        fill: Fill {
            qty: Qty::new(qty.into()),
            px: px("3.70"),
        },
    });
    bench.lap();
    assert!(asked.join().unwrap().unwrap().is_err());
    bench.durable();
    assert!(!bench.sent().contains(&"cancel"));
    assert_eq!(bench.state(order_id), Some(OrderState::Filled));
}

// What waits, and in which order.

#[test]
fn a_plan_goes_past_the_proposals_and_they_keep_their_order() {
    const SECOND_ONE: &str = "second_strategy";
    let mut bench = Bench::new();
    bench.plan(2, &[(OWN, false), (SECOND_ONE, false)]);
    bench.venue.lock().is_endless = true;
    let offers = [(OWN, CALL), (SECOND_ONE, CALL), (SECOND_ONE, OTHER)];
    let decided = offers.map(|(strategy, contract)| {
        let offer = bench.offer_of(strategy, contract);
        bench.hands_over(offer).unwrap()
    });
    bench.plan(3, &[(OWN, true), (SECOND_ONE, false)]);
    assert!(decided.iter().all(|it| it.try_recv().is_err()));

    bench.venue.lock().is_endless = false;
    let mut order = Vec::new();
    for _ in 0..3 {
        bench.lap();
        let new = decided.iter().enumerate();
        order.extend(new.filter_map(|(at, it)| Some((at, it.try_recv().ok()?))));
    }
    let places: Vec<_> = order.iter().map(|(at, _)| *at).collect();
    assert_eq!(places, [0, 1, 2]);
    assert_eq!(code(&order[0].1), ReasonCode::StrategyNotActive);
    assert_eq!(order[1].1.outcome, Outcome::Approved);
}

#[test]
fn a_proposal_without_room_goes_back_to_its_sender() {
    let bench = &mut Setup::new().build();
    let wait: Vec<_> = (0..WAITING)
        .map(|_| {
            let offer = bench.offer(CALL);
            bench.hands_over(offer).unwrap()
        })
        .collect();
    let offer = bench.offer(CALL);
    let back = bench.hands_over(offer);
    assert!(matches!(back, Err(NotTaken::Full(_))), "{back:?}");

    // A plan waits for room, and hears of the end.
    let to_core = bench.to_core.clone();
    let (tell, told) = channel();
    let asked = thread::spawn(move || {
        tell.send(()).unwrap();
        to_core.activate(Arc::new(plan(2, &[])))
    });
    told.recv_timeout(LIMIT).unwrap();
    let waits = told.recv_timeout(QUIET);
    assert_eq!(waits, Err(RecvTimeoutError::Timeout));
    bench.to_core.0.end();
    assert_eq!(asked.join().unwrap(), Err(Stopped));
    assert!(wait.iter().all(|it| it.recv().is_err()));
    let offer = bench.offer(CALL);
    let back = bench.hands_over(offer);
    assert!(matches!(back, Err(NotTaken::Stopped(_))), "{back:?}");
}

// The journal.

#[test]
fn a_full_journal_keeps_the_order_and_nothing_is_approved_meanwhile() {
    let mut bench = Bench::new();
    let refused = {
        bench.plan(2, &[(OWN, true)]);
        let refused = bench.propose(CALL);
        bench.plan(3, &[(OWN, false)]);
        refused
    };
    let at = bench.clock.ts_ns();
    let held = storage::sql_for_tests::hold(&bench.temp.0).unwrap();
    let mut ids = SeededIds::new(11);
    while bench
        .journal
        .hand_over(vec![filler(&mut ids, &refused, at)])
        .is_ok()
    {}

    let decision = bench.propose(CALL);
    assert_eq!(decision.outcome, Outcome::Approved);
    let kinds: Vec<_> = bench.core.unwritten[0]
        .iter()
        .map(|record| match &record.event {
            Event::DecisionRecorded(_) => "decision",
            Event::TradePlanned(_) => "trade",
            Event::OrderCreated(_) => "order",
            _ => "other",
        })
        .collect();
    let place = |kind| kinds.iter().position(|it| *it == kind);
    assert_eq!(place("decision"), Some(0), "{kinds:?}");
    assert!(
        place("trade") < place("order") && place("trade").is_some(),
        "{kinds:?}"
    );
    let order = bench.core.waiting[0].record;
    assert_eq!(bench.core.waiting[0].place, Place::Nowhere);

    let offer = bench.offer(OTHER);
    let second = bench.hands_over(offer).unwrap();
    bench.to_core.answered(Answer::Durable(u64::MAX));
    bench.lap();
    assert!(second.try_recv().is_err());
    assert_eq!(bench.sent(), [""; 0], "it has no place in the journal yet");

    drop(held);
    bench.core.durable_seq = 0;
    bench.durable();
    bench.durable();
    bench.durable();
    assert_eq!(second.try_recv().unwrap().outcome, Outcome::Approved);
    assert!(bench.core.unwritten.is_empty());
    let (first, _) = bench.record(decision.decision_id.as_bytes()).unwrap();
    let (created, _) = bench.record(order.as_bytes()).unwrap();
    assert!(first < created);
    assert_eq!(bench.sent()[0], "place");
}

/// An exit that was decided then would have no record.
#[test]
fn t_fsm_278_an_exit_waits_while_an_item_waits_for_room_and_after_the_journal_has_failed() {
    for has_failed in [false, true] {
        let mut bench = Bench::new();
        let order_id = bench.approved(CALL);
        let trade_id = bench.last_created().trade_id;
        bench.durable();
        bench.quote((CALL, "3.60", "3.70"));
        bench.lap();
        assert_eq!(bench.state(order_id), Some(OrderState::Filled));
        let account = bench.core.seats[0].account().named().clone();
        let sells = |step: &Step| {
            let mut records = step.records.iter();
            records.any(|record| matches!(record.event, Event::OrderCreated(_)))
        };

        match has_failed {
            true => bench.core.has_failed = true,
            false => bench.core.unwritten.push_back(Vec::new()),
        }
        let exit = What::StopExit {
            trade_id,
            stop: StopExit::HardStop,
            record: None,
        };
        let step = bench.core.step(&account, exit, None).unwrap();
        assert!(!sells(&step), "{step:?}");
        let exit = bench.core.seats[0].account().exit(trade_id).unwrap();
        let Some(NotClosed::Held(reason)) = exit.not_closed() else {
            panic!("{exit:?}");
        };
        assert_eq!(reason.code, ReasonCode::NoDurableRecord);

        bench.core.has_failed = false;
        bench.core.unwritten.clear();
        let step = bench.core.step(&account, What::Tick, None).unwrap();
        assert!(sells(&step), "{step:?}");
    }
}

/// The modes hear of it from the journal too. The core does not rely on that.
#[test]
fn the_core_halts_by_itself_when_it_hears_that_the_journal_has_failed() {
    let mut bench = Bench::new();
    bench.to_core.answered(Answer::Failed {
        durable_seq: 0,
        error: JournalError::Stopped,
    });
    bench.lap();
    assert_eq!(bench.modes.platform_mode(), PlatformMode::Halted);
}

#[test]
fn t_a_013_after_the_journal_has_failed_nothing_without_a_durable_record_leaves() {
    let mut bench = Bench::new();
    let working = bench.working(CALL);
    let waiting = bench.approved(OTHER);
    let last = bench.written();
    bench.journal.shutdown().unwrap();
    // It is taken, and its record gets no place in the journal any more.
    bench.cancel(2, working).unwrap();
    assert!(!bench.core.unwritten.is_empty());
    bench.to_core.answered(Answer::Failed {
        durable_seq: last,
        error: JournalError::Stopped,
    });
    // Nothing takes the place of that word.
    bench.to_core.answered(Answer::Durable(u64::MAX));
    bench.lap();
    bench.lap();
    assert_eq!(bench.sent(), ["place"]);
    assert_eq!(bench.state(waiting), Some(OrderState::NotSent));
    assert_eq!(bench.modes.platform_mode(), PlatformMode::Halted);

    let refused = bench.cancel(1, working).unwrap_err();
    let Refusal::Because(reason) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(reason.code, ReasonCode::HaltedResumeRequired);
    assert!(reason.fits_schema(), "{reason:?}");
    let offer = bench.offer(OTHER);
    let decided = bench.hands_over(offer).unwrap();
    bench.lap();
    // There will be no Decision, and nothing piles up.
    assert_eq!(decided.try_recv(), Err(TryRecvError::Disconnected));
    assert!(bench.core.unwritten.is_empty());

    // What the venue says is still booked.
    bench.quote((CALL, "3.60", "3.70"));
    bench.lap();
    assert_eq!(bench.state(working), Some(OrderState::Filled));
}

// The thread, and its end.

/// It ends also when a step asks the modes something while an entry leaves. The core would wait for
/// itself then.
#[test]
fn the_thread_takes_a_proposal_to_the_venue_by_itself() {
    let setup = Setup::wired();
    let (to_core, clock) = (setup.to_core.clone(), setup.clock.clone());
    let (tell, told) = channel();
    setup.venue.lock().at_send = Some(Box::new(move || tell.send(()).unwrap()));
    to_core.market(Arc::new(snapshot(&*clock, &MARKET)));
    let core = start(&to_core, setup.parts).unwrap();
    // The second answer comes from the lap after the one that took the market.
    to_core.open();
    to_core.open();
    let offer = offer_of(&*clock, &mut SeededIds::new(9), OWN, CALL);
    let decided = to_core.propose(offer).unwrap();
    let decision = decided.recv_timeout(LIMIT).unwrap();
    assert_eq!(decision.outcome, Outcome::Approved);
    told.recv_timeout(LIMIT).unwrap();
    to_core.stop();
    core.join().unwrap();
}

#[test]
fn a_core_that_is_stopped_answers_nobody_and_halts_nothing() {
    let setup = Setup::new();
    let (to_core, modes) = (setup.to_core.clone(), setup.parts.modes.clone());
    let core = start(&to_core, setup.parts).unwrap();
    assert_eq!(to_core.activate(Arc::new(plan(2, &[]))), Ok(()));
    to_core.stop();
    core.join().unwrap();
    assert_eq!(to_core.activate(Arc::new(plan(3, &[]))), Err(Stopped));
    assert_eq!(to_core.open().len(), 0);
    assert_eq!(modes.platform_mode(), PlatformMode::Ready);
}

/// The system then drops what the thread would have done.
#[test]
fn a_thread_that_cannot_be_created_halts_and_lets_nobody_wait() {
    let setup = Setup::new();
    let (to_core, modes) = (setup.to_core.clone(), setup.parts.modes.clone());
    let offer = offer_of(&*setup.clock, &mut SeededIds::new(9), OWN, CALL);
    let decided = to_core.propose(offer).unwrap();
    drop(life(&to_core, setup.parts));
    let none = Err(RecvTimeoutError::Disconnected);
    assert_eq!(decided.recv_timeout(LIMIT).map(|_| ()), none);
    assert_eq!(modes.platform_mode(), PlatformMode::Halted);
    assert_eq!(to_core.activate(Arc::new(plan(2, &[]))), Err(Stopped));
}

#[test]
fn a_core_that_breaks_halts_and_lets_nobody_wait() {
    let setup = Setup::new();
    let (to_core, modes) = (setup.to_core.clone(), setup.parts.modes.clone());
    let venue = setup.venue.clone();
    let core = start(&to_core, setup.parts).unwrap();
    assert_eq!(to_core.activate(Arc::new(plan(2, &[]))), Ok(()));
    venue.lock().panics = true;
    let command = bench::owner_command(1);
    let order_id = OrderId::draw(&mut SeededIds::new(3), TsNs(1)).unwrap();
    // The first one can still get its answer in the lap that is under way.
    while to_core
        .cancel(command, order_id, CancelCause::Owner)
        .is_ok()
    {}
    // Whoever hears of the end finds the platform halted.
    assert_eq!(modes.platform_mode(), PlatformMode::Halted);
    assert!(core.join().is_err());
}

/// The same in a day that is played: a turn comes back with the end, and says that nobody wanted it.
#[test]
fn the_turn_of_a_core_that_breaks_or_is_stopped_comes_back() {
    for is_wanted in [false, true] {
        let setup = Setup::wired();
        let (to_core, modes) = (setup.to_core.clone(), setup.parts.modes.clone());
        let (venue, clock) = (setup.venue.clone(), setup.clock.clone());
        let at = Now {
            ts_ns: clock.ts_ns(),
            mono_ns: clock.mono_ns(),
        };
        let (core, mut turns) = start_played(&to_core, setup.parts, clock).unwrap();
        assert_eq!(turns.turn(at, None), Ok(()));
        if is_wanted {
            to_core.stop();
        } else {
            venue.lock().panics = true;
        }
        assert_eq!(turns.turn(at, None), Err(Stopped));
        assert_eq!(turns.is_wanted_to_end(), is_wanted);
        assert_eq!(core.join().is_ok(), is_wanted);
        let is_halted = modes.platform_mode() == PlatformMode::Halted;
        assert_eq!(is_halted, !is_wanted);
    }
}

/// Whatever the threads do, the core sees nothing of a turn before it has the time of that turn, and
/// hears of a commit only when it is about each record that a command waits for.
#[test]
fn a_played_day_gives_the_core_its_time_before_a_market_a_proposal_or_a_commit() {
    let setup = Setup::new();
    let inbox = Arc::clone(&setup.to_core.0);
    let at = Now {
        ts_ns: setup.clock.ts_ns(),
        mono_ns: setup.clock.mono_ns(),
    };
    inbox.is_played();
    setup.to_core.answered(Answer::Durable(3));
    assert!(inbox.answer().is_none());
    assert!(inbox.answer_from(None).is_none());
    assert!(inbox.answer_from(Some(4)).is_none());
    assert!(inbox.answer_from(Some(3)).is_some());
    inbox.wait(LIMIT);
    inbox.rests();

    let offer = offer_of(&*setup.clock, &mut SeededIds::new(9), OWN, CALL);
    let _decided = setup.to_core.propose(offer).unwrap();
    inbox.wait(LIMIT);
    assert!(inbox.planned(None).is_none());
    let market = Some(Arc::new(snapshot(&*setup.clock, &MARKET)));
    let turns = Arc::clone(&inbox);
    let turn = thread::spawn(move || turns.turn(at, market));
    inbox.wait(LIMIT);
    assert!(inbox.news().0.is_none());
    assert!(inbox.planned(None).is_none());
    assert!(inbox.begin_turn().is_some_and(|now| now.ts_ns == at.ts_ns));
    assert!(inbox.news().0.is_some());
    assert!(inbox.planned(None).is_some());
    inbox.rests();
    assert_eq!(turn.join().unwrap(), Ok(()));
}

/// Nothing more is stored then, so nobody may wait for a record. The platform is halted and the day
/// is still shown.
#[test]
fn a_turn_comes_back_when_the_journal_has_failed() {
    let setup = Setup::wired();
    let (to_core, modes, clock) = (
        setup.to_core.clone(),
        setup.parts.modes.clone(),
        setup.clock.clone(),
    );
    let at = Now {
        ts_ns: clock.ts_ns(),
        mono_ns: clock.mono_ns(),
    };
    let market = Some(Arc::new(snapshot(&*clock, &MARKET)));
    let offer = offer_of(&*clock, &mut SeededIds::new(9), OWN, CALL);
    let (core, mut turns) = start_played(&to_core, setup.parts, clock).unwrap();
    assert_eq!(turns.turn(at, market), Ok(()));
    to_core.answered(Answer::Failed {
        durable_seq: 0,
        error: JournalError::Stopped,
    });
    assert_eq!(turns.turn(at, None), Ok(()));
    assert_eq!(modes.platform_mode(), PlatformMode::Halted);
    let decided = to_core.propose(offer).unwrap();
    assert_eq!(turns.turn(at, None), Ok(()));
    let none = Err(RecvTimeoutError::Disconnected);
    assert_eq!(decided.recv_timeout(LIMIT).map(|_| ()), none);
    to_core.stop();
    core.join().unwrap();
}

/// The switch of the modes is held, so the halt has to wait, and with it the word of the end.
#[test]
fn nobody_hears_of_the_end_before_the_platform_is_halted() {
    let setup = Setup::new();
    let (to_core, modes) = (setup.to_core.clone(), setup.parts.modes.clone());
    let gate = modes.gate(Action::AutomatedEntry, None).unwrap();
    let end = End {
        inbox: Arc::clone(&to_core.0),
        modes: modes.clone(),
        is_wanted: false,
    };
    let (tell, told) = channel();
    let asked = thread::spawn(move || tell.send(to_core.activate(Arc::new(plan(2, &[])))));
    let ending = thread::spawn(move || drop(end));
    assert_eq!(told.recv_timeout(QUIET), Err(RecvTimeoutError::Timeout));
    drop(gate);
    assert_eq!(told.recv_timeout(LIMIT), Ok(Err(Stopped)));
    ending.join().unwrap();
    asked.join().unwrap().unwrap();
    assert_eq!(modes.platform_mode(), PlatformMode::Halted);
}

/// No id can be made of a time before 1970.
#[test]
fn a_core_without_ids_ends_and_halts() {
    let mut bench = Bench::new();
    let offer = bench.offer(CALL);
    let decided = bench.hands_over(offer).unwrap();
    bench.clock.set(TsNs(-1), MonoNs(6));
    let end = End {
        inbox: Arc::clone(&bench.to_core.0),
        modes: bench.modes.clone(),
        is_wanted: false,
    };
    bench.core.work(end);
    assert!(decided.recv().is_err());
    assert_eq!(bench.modes.platform_mode(), PlatformMode::Halted);
    assert!(bench.venue.lock().sent.is_empty());
}

// What the core says of the venues, and what it tells them.

#[test]
fn what_is_open_counts_from_the_first_record_of_its_order_on() {
    let mut bench = Bench::new();
    let open = |bench: &mut Bench| {
        let venues = bench.answer(ToCore::open);
        let sim = venues.into_iter().find(|it| it.venue == VenueId::Sim);
        let sim = sim.unwrap();
        (sim.is_used, sim.agrees, format!("{:?}", sim.accounts))
    };
    let (is_used, agrees, nothing) = open(&mut bench);
    assert_eq!((is_used, agrees), (true, true));
    bench.approved(CALL);
    let (_, agrees, one) = open(&mut bench);
    assert!(agrees);
    assert_ne!(one, nothing);
    assert!(one.contains("Spx"), "{one}");

    // A connection that comes back says nothing about what happened meanwhile.
    bench.at_the_venue(Act::ConnectionLost);
    bench.lap();
    assert!(!open(&mut bench).1);
    bench.venue.lock().broker.connect(None);
    bench.lap();
    // The simulator has answered everything in that lap.
    assert!(open(&mut bench).1);
}

#[test]
fn the_core_knows_only_the_connection_of_its_own_venue() {
    let mut bench = Setup::new().build();
    assert!(!bench.sim().agrees, "it is not connected yet");
    bench.lap();
    assert!(bench.sim().agrees);
    let lost = bench.event(VenueReport::Connection {
        venue: VenueId::Ibkr,
        change: ConnectionChange::Lost,
    });
    bench.core.heard(lost).unwrap();
    assert!(bench.sim().agrees);
}

/// What an account wants besides its records.
#[test]
fn the_questions_of_a_step_are_asked_and_a_ledger_that_does_not_balance_halts() {
    let mut bench = Bench::new();
    let before = bench.venue.lock().asked;
    let key = ExecKey::new(simulated("RUN1"), "E1", NonZeroU32::MIN).unwrap();
    let step = Step {
        queries: vec![VenueQuery::AccountSummary(simulated("RUN1"))],
        refused: Some(Refusal::Unbalanced(EntryKind::Fill(key))),
        ..Step::default()
    };
    bench.core.keep(step, None);
    assert_eq!(bench.venue.lock().asked, before + 1);
    assert_eq!(bench.modes.platform_mode(), PlatformMode::Halted);
}

/// A paper account in Dry Run, and the account of the simulator that stands for it.
fn in_dry_run() -> (Bench, AccountRef, AccountRef) {
    let mut setup = Setup::new();
    let run: AccountRef = "ibkr:paper:DU1234567".parse().unwrap();
    let dry = simulated("RUN1");
    let since = setup.clock.ts_ns();
    setup.parts.seats = vec![
        Seat::new(Account::new(run.clone()), since),
        Seat::dry(Account::new(dry.clone()), run.clone(), since),
    ];
    setup.parts.agrees = [run.clone()].into();
    let bench = setup.begin();
    bench.dry_run(true);
    (bench, run, dry)
}

#[test]
fn a_dry_run_entry_goes_to_the_simulator_by_the_capital_of_its_account() {
    let (mut bench, run, dry) = in_dry_run();
    let propose = |bench: &mut Bench, contract| {
        bench.show(&MARKET);
        let mut offer = bench.offer(contract);
        offer.account = run.clone();
        let decided = bench.hands_over(offer).unwrap();
        bench.lap();
        *decided.try_recv().unwrap()
    };
    // The core comes to the report 150 seconds after it came in.
    let report = bench.money_of(&run, 50_000);
    bench.advance(150 * SECOND);
    bench.core.heard(report).unwrap();
    let decision = propose(&mut bench, CALL);
    assert_eq!(decision.outcome, Outcome::Approved);
    assert_eq!(decision.book, Book::Dry);
    let order_id = bench.last_order();
    bench.durable();
    bench.lap();
    assert_eq!(bench.state(order_id), Some(OrderState::Acked));
    // It is good for 200 seconds from its receipt on.
    bench.advance(51 * SECOND);
    let late = propose(&mut bench, OTHER);
    assert_eq!(code(&late), ReasonCode::BrokerSummaryStale);
    let inner = bench.venue.lock();
    let [sent] = &inner.sent[..] else {
        panic!("{:?}", inner.sent);
    };
    assert_eq!(sent.account, dry);
    // The million of the simulator would buy many more.
    assert_eq!(sent.qty, Some(1));
}

/// An execution in this account whose order nobody knows.
fn bought(account: &AccountRef) -> ExecutionReport {
    ExecutionReport {
        key: ExecKey::new(account.clone(), "E1", NonZeroU32::new(1).unwrap()).unwrap(),
        ids: ReportedIds::default(),
        contract: ReportedContract {
            native: CALL.to_owned(),
            holding: Some(Holding::Contract(CALL.parse().unwrap())),
        },
        side: Side::Buy,
        qty: Qty::new(1),
        px: px("1.00"),
        venue_ts: None,
    }
}

/// Each row of a history names its account itself. Only what is of the account that was asked for is
/// booked, also when this core has the other one too.
#[test]
fn a_history_books_no_execution_that_names_another_account() {
    for other in ["ibkr:paper:DU1234567", "sim:paper:RUN2"] {
        let (mut bench, _, dry) = in_dry_run();
        let other: AccountRef = other.parse().unwrap();
        let history = bench.event(VenueReport::Executions {
            answer_to: QuestionNo::default(),
            account: dry.clone(),
            since: TsNs(0),
            executions: vec![bought(&other), bought(&dry)],
        });
        let lines = logged(|| bench.core.heard(history).unwrap());
        bench.written();
        let booked = bench.records().into_iter().filter_map(|record| {
            let Event::ExecutionConfirmed(confirmed) = record.event else {
                return None;
            };
            let BrokerFact::Unmatched(execution) = confirmed.fact else {
                panic!("{:?}", confirmed.fact);
            };
            Some((record.stream, execution.key.account().clone()))
        });
        let booked: Vec<_> = booked.collect();
        assert_eq!(booked, [(Stream::Account(dry.clone()), dry)]);
        let [line] = &lines[..] else {
            panic!("{lines:?}");
        };
        assert!(line.starts_with("ERROR"), "{line}");
        assert!(line.contains(&other.to_string()), "{line}");
    }
}

/// An execution of an account that this core does not have changes nothing in one that it has.
#[test]
fn what_the_venue_says_of_one_account_is_in_no_record_of_another() {
    let (mut bench, run, dry) = in_dry_run();
    let report = bench.money_of(&run, 50_000);
    bench.core.heard(report).unwrap();
    bench.show(&MARKET);
    let mut offer = bench.offer(CALL);
    offer.account = run.clone();
    let decided = bench.hands_over(offer).unwrap();
    bench.lap();
    assert_eq!(decided.try_recv().unwrap().outcome, Outcome::Approved);
    bench.durable();
    bench.lap();
    bench.quote((CALL, "3.60", "3.70"));
    bench.lap();
    let target = bench.last_order();
    bench.durable();
    bench.lap();
    let account = |record: &Record| match &record.stream {
        Stream::Account(account) => Some(account.clone()),
        _ => None,
    };
    let of_the_accounts = |bench: &Bench| {
        bench.written();
        let records = bench.records();
        records.iter().filter_map(account).collect::<Vec<_>>()
    };
    let before = of_the_accounts(&bench);
    assert!(before.len() > 5, "the entry has filled: {before:?}");
    assert!(before.iter().all(|account| *account == dry), "{before:?}");

    // Each would change something in the account that has traded: its position or its target.
    let foreign = simulated("RUN2");
    let execution = bought(&foreign);
    let (key, contract) = (execution.key.clone(), execution.contract.clone());
    let reports = [
        VenueReport::Execution(execution.clone()),
        VenueReport::Executions {
            answer_to: QuestionNo::default(),
            account: foreign.clone(),
            since: TsNs(0),
            executions: vec![execution],
        },
        VenueReport::Expiry(ExpiryReport {
            key,
            contract,
            qty: Qty::new(1),
            outcome: ExpiryOutcome::Worthless,
            venue_ts: None,
        }),
        VenueReport::Order(OrderReport {
            account: foreign,
            order_id: Some(target),
            ids: ReportedIds::default(),
            answer_to: None,
            terms: None,
            filled: None,
            status: ReportedStatus::Cancelled,
            venue_ts: None,
            venue_code: None,
            venue_text: None,
        }),
    ];
    for report in reports {
        let what = format!("{report:?}");
        let event = bench.event(report);
        bench.core.heard(event).unwrap();
        assert_eq!(of_the_accounts(&bench).len(), before.len(), "{what}");
    }
}

#[test]
fn t_areq_028_the_venue_hears_the_highest_order_number_of_the_journal() {
    let mut setup = Setup::new();
    let highest: NativeId = "SIM-41".parse().unwrap();
    setup.parts.last_recorded = Some(highest.clone());
    let bench = setup.build();
    assert_eq!(bench.venue.lock().last_recorded, Some(highest));
}

/// The report of the money came in after the correction, and the core comes to both later.
#[test]
fn t_rsk_001_a_report_counts_by_its_receipt_and_not_by_the_turn_of_the_core() {
    let mut bench = Bench::new();
    let order_id = bench.working(CALL);
    bench.quote((CALL, "3.60", "3.70"));
    bench.lap();
    assert_eq!(bench.state(order_id), Some(OrderState::Filled));
    let key = bench.venue.lock().executions.pop().unwrap();
    bench.at_the_venue(Act::ExecutionCorrected {
        key,
        fill: Fill {
            qty: Qty::new(1),
            px: px("3.60"),
        },
    });
    bench.advance(SECOND);
    bench.show(&MARKET);
    bench.approved(OTHER);

    // The broker of a paper account corrects something, and a second later it tells the money.
    let (mut bench, run, _) = in_dry_run();
    let corrected = bench.event(VenueReport::Execution(ExecutionReport {
        key: ExecKey::new(run.clone(), "E1", NonZeroU32::new(2).unwrap()).unwrap(),
        ids: ReportedIds::default(),
        contract: ReportedContract {
            native: "nobody knows it".to_owned(),
            holding: None,
        },
        side: Side::Buy,
        qty: Qty::new(1),
        px: px("1.00"),
        venue_ts: None,
    }));
    bench.advance(SECOND);
    let money = bench.money_of(&run, 50_000);
    bench.advance(SECOND);
    bench.show(&MARKET);
    bench.core.heard(corrected).unwrap();
    bench.core.heard(money).unwrap();
    let mut offer = bench.offer(CALL);
    offer.account = run;
    let decided = bench.hands_over(offer).unwrap();
    bench.lap();
    assert_eq!(decided.try_recv().unwrap().outcome, Outcome::Approved);
}

#[test]
fn of_the_quotes_that_wait_only_the_newest_of_each_contract_is_taken() {
    let bench = Bench::new();
    for quote in [
        (CALL, "3.10", "3.20"),
        (OTHER, "3.30", "3.40"),
        (CALL, "3.50", "3.60"),
    ] {
        bench.to_core.quote(Arc::new(option(quote)));
    }
    let (_, waiting) = bench.to_core.0.news();
    let shown: Vec<_> = waiting
        .iter()
        .map(|it| (it.contract.to_string(), it.quote.bid.unwrap().value.price))
        .collect();
    let expected = [(CALL, "3.50"), (OTHER, "3.30")];
    assert_eq!(shown, expected.map(|(of, bid)| (of.to_owned(), px(bid))));

    // A snapshot is newer than every quote that came before it.
    bench
        .to_core
        .quote(Arc::new(option((CALL, "3.10", "3.20"))));
    let newer = snapshot(&*bench.clock, &MARKET);
    bench.to_core.market(Arc::new(newer));
    let (market, waiting) = bench.to_core.0.news();
    assert!(market.is_some() && waiting.is_empty());
}

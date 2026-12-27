//! Every way in which a signal can end, and what its record says (12 §5, §9.3; 08, Decision).

use super::*;
use crate::signal::eval::tests::{SHIPPED, bars, chart, group, px};
use crate::signal::eval::{GateRules, Preset, RuleGate};
use crate::signal::scan::tests::{
    REGISTRY, above, at, decided, evidence, market, nothing, on_index, quote, remembered,
    signal_at, spx, strategy, strike, text,
};
use crate::signal::select::Targets;
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::{FeedQuality, Shield};
use intellect_core::id::ConfigVersion;
use intellect_core::market_types::{Chart, Line};
use intellect_core::scope::InstrumentId;
use intellect_core::signal_types::{EntryBasis, Stage, Stamp, Verdict};
use intellect_core::time::{MonoNs, TsNs};
use market::registry::clock_time;
use serde_json::{Value, json};
use std::sync::Arc;

const ID: &str = "spx_oss_2m";
const PASSED: &str = "session_window signal_cooling strategy_rules strike_selection vog";

fn pct(text: &str) -> Pct {
    text.parse().unwrap()
}

pub(in crate::signal) fn custom(member: Value) -> GateRules {
    let tree = json!({ "group": "ALL", "members": [member] });
    let gate = RuleGate {
        preset: Preset::Custom,
        condition: Some(group(tree)),
    };
    GateRules::compile(&SHIPPED, &gate).unwrap()
}

fn off() -> GateRules {
    let gate = RuleGate {
        preset: Preset::Off,
        condition: None,
    };
    GateRules::compile(&SHIPPED, &gate).unwrap()
}

/// It hears the scanner of these tests, and the signal of 10:00 passes every gate. The 2m bar of the
/// strike closed at 10.
pub(in crate::signal) fn own(id: &str) -> Strategy {
    let windows = ["09:35-15:30".to_owned()];
    Strategy {
        strategy: strategy(id),
        instrument: UnderlyingId::Spx,
        scanners: vec!["own_spx".parse().unwrap()],
        direction: None,
        windows: TradeWindows::read(&windows, Some("ET"), clock_time).unwrap(),
        cooldown_minutes: 15,
        only_if: OnlyIfRules {
            call: off(),
            put: off(),
        },
        strike: StrikeRules {
            from_signal: true,
            target_delta: pct("0.30"),
        },
        entry: EntryRules {
            basis: EntryBasis::Bid,
            discount: pct("0"),
            timeout_s: 300,
        },
        confirm: ConfirmRules {
            gate: custom(above("OPTION_STRIKE", "2m", "9")),
            bypass: false,
            min_bars: 200,
            max_last_bar_age_min: 10,
            fresh_bars: 8,
            no_go_cooldown_s: 300,
        },
        exit: ExitRules {
            shield: Shield::Rapid,
            targets: Targets::new([None; 4], None, Some(pct("0.25")), None).unwrap(),
        },
        wealth_plan: WealthPlan::Wm235k,
        risk_pct: None,
        max_concurrent: 1,
        holds_to_settlement: false,
        receipt: ConfigReceipt {
            config: ConfigVersion::of(42, b"abc"),
            resolved: [(
                "lane.spx_oss_2m.shield".to_owned(),
                Resolved {
                    value: SettingValue::Text("RAPID".to_owned()),
                    source: "lane.spx_oss_2m.shield".to_owned(),
                },
            )]
            .into(),
            waiting: vec!["lane.spx_oss_2m.target_delta".to_owned()],
            adjustments: vec![],
        },
    }
}

/// SPX at 10:00 with one call and one put that can be bought.
fn ready() -> MarketSnapshot {
    market(spx(vec![
        strike("5910:C", "3.70"),
        strike("5890:P", "3.70"),
    ]))
}

/// From the end of this session on the snapshot has the next one.
fn after_the_end() -> MarketSnapshot {
    let mut market = ready();
    market.at = at("2027-03-10T16:00");
    let state = Arc::make_mut(&mut market.instruments[0]);
    state.ended = Some("20270310".parse().unwrap());
    let next = REGISTRY.session(InstrumentId::Spx, at("2027-03-11T10:00"));
    state.session = Some(next.unwrap().clone());
    market
}

fn arrival() -> Arrival {
    let bytes = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
    Arrival {
        decision_id: DecisionId::from_bytes(bytes).unwrap(),
        plan_epoch: Some(7),
        book: Book::Paper,
        trace: vec![Stamp {
            stage: Stage::Rules,
            at: MonoNs(40),
            queued_ns: Some(3),
        }],
    }
}

fn call_at(time: &str) -> Signal {
    signal_at(time, on_index(Right::Call))
}

/// What the strategy makes of a signal.
fn judge(
    own: &Strategy,
    signal: &Signal,
    market: &MarketSnapshot,
    memory: &mut Memory,
) -> Result<Proposed, Box<Decision>> {
    let mut all = heard(signal, [own]);
    all.next().unwrap().judge(arrival(), market, memory)
}

fn proposed(own: &Strategy, signal: &Signal, market: &MarketSnapshot) -> Proposed {
    judge(own, signal, market, &mut nothing()).unwrap()
}

/// The gates that have a record, in their order. Only the last one can have refused.
fn gates(decision: &Decision) -> String {
    let (last, before) = decision.gates.split_last().unwrap();
    assert!(before.iter().all(|it| it.verdict == Verdict::Pass));
    let refused = decision.outcome != Outcome::Approved;
    assert_eq!(last.verdict != Verdict::Pass, refused);
    let names = decision.gates.iter().map(|it| it.gate.to_string());
    names.collect::<Vec<_>>().join(" ")
}

/// What stands beside the outcome: the strike and the proposal.
fn of_the_signal(decision: &Decision) -> (Option<String>, Option<&TradeProposal>) {
    let Judged::Signal {
        strategy: own,
        contract,
        proposal,
        ..
    } = &decision.judged
    else {
        panic!("{:?}", decision.judged);
    };
    assert_eq!(*own, strategy(ID));
    let contract = contract.as_ref().map(ToString::to_string);
    (contract, proposal.as_deref())
}

fn suppressed(decision: &Decision) -> &Reason {
    let Outcome::Suppressed(reason) = &decision.outcome else {
        panic!("{:?}", decision.outcome);
    };
    assert!(reason.fits_schema(), "{reason:?}");
    reason
}

#[test]
fn t_fsm_002_each_strategy_that_lists_the_scanner_hears_the_signal() {
    let with = |id, scanners: &[&str], direction| Strategy {
        scanners: scanners.iter().map(|id| id.parse().unwrap()).collect(),
        direction,
        ..own(id)
    };
    let all = [
        with("both_sides", &["own_spx"], None),
        with("only_calls", &["other_one", "own_spx"], Some(Right::Call)),
        with("only_puts", &["own_spx"], Some(Right::Put)),
        with("other_scanner", &["own_spx_2"], None),
        with("no_scanner", &[], None),
        // Its targets are those of SPY.
        Strategy {
            instrument: UnderlyingId::Spy,
            ..own("other_instrument")
        },
    ];
    let hears = |signal: &Signal| {
        let heard = heard(signal, &all).map(|it| it.strategy.strategy.id.to_string());
        heard.collect::<Vec<_>>()
    };
    assert_eq!(hears(&call_at("10:00")), ["both_sides", "only_calls"]);
    let put = signal_at("10:00", on_index(Right::Put));
    assert_eq!(hears(&put), ["both_sides", "only_puts"]);
    let on = SignalOn::Contract(strike("5890:P", "1").contract);
    assert_eq!(hears(&signal_at("10:00", on)), ["both_sides", "only_puts"]);
}

/// Two strategies on one scanner make two Decisions, and neither changes that of the other.
#[test]
fn t_fsm_002_two_strategies_make_two_decisions_of_one_signal() {
    let refuses = Strategy {
        only_if: OnlyIfRules {
            call: custom(above("SPX", "2m", "5901")),
            put: off(),
        },
        ..own("refuses_calls")
    };
    let (signal, market, mut memory) = (call_at("10:00"), ready(), nothing());
    let all = [refuses, own("takes_calls")];
    let judged = heard(&signal, &all).map(|it| {
        let id = it.strategy.strategy.id.to_string();
        (id, it.judge(arrival(), &market, &mut memory))
    });
    let judged: Vec<_> = judged.collect();
    let [(first, Err(refused)), (second, Ok(taken))] = &judged[..] else {
        panic!("{judged:?}");
    };
    assert_eq!([&first[..], second], ["refuses_calls", "takes_calls"]);
    assert_eq!(suppressed(refused).code, ReasonCode::StrategyRuleFailed);
    assert_eq!(taken.proposal().strategy, strategy("takes_calls"));
}

#[test]
fn t_fsm_003_a_signal_that_passes_every_gate_is_a_proposal_and_then_approved() {
    let (own, signal, market) = (own(ID), call_at("10:00"), ready());
    let proposal = proposed(&own, &signal, &market);
    let contract = strike("5910:C", "1").contract;
    let terms = proposal.proposal().clone();
    assert_eq!(terms.contract, contract);
    assert_eq!(terms.decision_id, arrival().decision_id);
    assert_eq!(terms.strategy, strategy(ID));
    assert_eq!(terms.config, own.receipt.config);
    assert_eq!(terms.exit.shield, Shield::Rapid);
    // The gates of the other judges stand behind it in the same record.
    let sized = Gated::of_values(Gate::Sizing, [("qty", EvidenceValue::Integer(2))], None);
    let step = without_a_plan(WealthPlan::Wm235k, Book::Paper, "plan not connected");
    let proposal = proposal.pass(sized.clone(), &market).unwrap();
    let proposal = proposal.pass(step.clone(), &market).unwrap();
    let receipt = proposal.receipt.clone();
    let decision = *proposal.approve(&market);
    assert_eq!(gates(&decision), format!("{PASSED} sizing plan_step"));
    assert_eq!(decision.gates[5..], [sized.record, step.record]);
    let expected = Decision {
        decision_id: arrival().decision_id,
        plan_epoch: Some(7),
        book: Book::Paper,
        judged: Judged::Signal {
            strategy: strategy(ID),
            signal: Box::new(signal),
            contract: Some(contract),
            proposal: Some(Box::new(terms)),
        },
        gates: decision.gates.clone(),
        vog: Some(VogOutcome::Go),
        receipt: Some(receipt),
        outcome: Outcome::Approved,
        trace: arrival().trace,
        strike: decision.strike,
    };
    assert_eq!(decision, expected);
    assert_eq!(decision.strike.unwrap().bars, Some(1_000));
}

/// 08, T-FSM-004: any gate that fails or cannot judge ends the Decision, and none is judged after it.
#[test]
fn t_fsm_004_each_gate_ends_the_decision_with_its_reason() {
    type Change = fn(&mut Strategy, &mut MarketSnapshot);
    /// The time, what is remembered, what is changed, and then: how many gates have a record, what
    /// Confirm said, and the reason.
    type Case = (
        &'static str,
        Memory,
        Change,
        usize,
        Option<VogOutcome>,
        ReasonCode,
    );
    let traded = || decided(ID, call_at("09:50"), Outcome::Approved);
    let no_change: Change = |_, _| {};
    let cases: [Case; 8] = [
        (
            "16:00",
            nothing(),
            no_change,
            1,
            None,
            ReasonCode::SessionClosed,
        ),
        (
            "15:30",
            nothing(),
            no_change,
            1,
            None,
            ReasonCode::TradeWindowClosed,
        ),
        (
            "10:00",
            remembered(&[traded()]),
            no_change,
            2,
            None,
            ReasonCode::SignalCooling,
        ),
        (
            "10:00",
            nothing(),
            // There is no chart of 15 minutes, so it is a SKIP.
            |own, _| own.only_if.call = custom(above("SPX", "15m", "1")),
            3,
            None,
            ReasonCode::StrategyRuleFailed,
        ),
        (
            "10:00",
            nothing(),
            |own, _| own.strike.target_delta = pct("0.50"),
            4,
            None,
            ReasonCode::NoStrikeInTolerance,
        ),
        (
            "10:00",
            nothing(),
            |_, market| Arc::make_mut(&mut market.instruments[0]).session = None,
            1,
            None,
            ReasonCode::SessionClosed,
        ),
        (
            "10:00",
            nothing(),
            |own, _| own.confirm.gate = custom(above("OPTION_STRIKE", "2m", "11")),
            5,
            Some(VogOutcome::NoGo),
            ReasonCode::VogNoGo,
        ),
        (
            "10:00",
            nothing(),
            |own, _| own.confirm.min_bars = 1_001,
            5,
            Some(VogOutcome::InsufficientData),
            ReasonCode::VogInsufficientData,
        ),
    ];
    let names: Vec<_> = PASSED.split(' ').collect();
    for (time, mut memory, change, judged, vog, code) in cases {
        let (mut own, mut market) = (own(ID), ready());
        change(&mut own, &mut market);
        let decision = judge(&own, &call_at(time), &market, &mut memory).unwrap_err();
        assert_eq!(gates(&decision), names[..judged].join(" "), "{code}");
        assert_eq!(suppressed(&decision).code, code);
        assert_eq!(decision.vog, vog, "{code}");
        // The strike has a record as soon as there is one. Without a trade there is no receipt.
        let contract = (judged == 5).then(|| "SPXW:SPX:20270310:5910:C".to_owned());
        assert_eq!(of_the_signal(&decision), (contract, None), "{code}");
        assert_eq!(decision.strike.is_some(), judged == 5, "{code}");
        assert_eq!(decision.receipt, None, "{code}");
    }
}

/// A strike that was found and cannot be bought is in the record with its state.
#[test]
fn t_fsm_004_a_strike_that_the_gate_refused_is_named() {
    let mut own_strike = strike("5910:C", "3.75");
    own_strike.quote = quote("0", "0");
    let market = market(spx(vec![own_strike]));
    let decision = judge(&own(ID), &call_at("10:00"), &market, &mut nothing()).unwrap_err();
    assert_eq!(gates(&decision), PASSED.strip_suffix(" vog").unwrap());
    assert_eq!(suppressed(&decision).code, ReasonCode::QuoteNotQualified);
    let contract = "SPXW:SPX:20270310:5910:C".to_owned();
    assert_eq!(of_the_signal(&decision), (Some(contract), None));
    assert_eq!(decision.strike.unwrap().bars, Some(1_000));
}

/// "Confirm" that is off, and one that is bypassed, let the signal pass. The record says which.
#[test]
fn t_fsm_003_a_gate_that_is_off_or_bypassed_lets_the_signal_pass() {
    type Change = fn(&mut Strategy);
    let cases: [(Change, Option<VogOutcome>); 2] = [
        (|own| own.confirm.gate = off(), None),
        (
            |own| {
                own.confirm.min_bars = 1_001;
                own.confirm.bypass = true;
            },
            Some(VogOutcome::Bypassed),
        ),
    ];
    for (change, vog) in cases {
        let mut own = own(ID);
        change(&mut own);
        let proposal = proposed(&own, &call_at("10:00"), &ready());
        let decision = proposal.approve(&ready());
        assert_eq!((gates(&decision), decision.vog), (PASSED.to_owned(), vog));
    }
}

/// 08, T-FSM-240: it is no fault, so it is no suppression, and no other series is tried.
#[test]
fn t_fsm_240_without_a_series_of_today_there_is_no_trade() {
    let mut market = ready();
    let state = Arc::make_mut(&mut market.instruments[0]);
    let chain = state.chain.as_mut().unwrap();
    Arc::make_mut(&mut chain.series).expiry = "20270311".parse().unwrap();
    let decision = judge(&own(ID), &call_at("10:00"), &market, &mut nothing()).unwrap_err();
    assert_eq!(gates(&decision), PASSED.strip_suffix(" vog").unwrap());
    let Outcome::NoTrade(reason) = &decision.outcome else {
        panic!("{:?}", decision.outcome);
    };
    assert_eq!(reason.code, ReasonCode::NoSeriesToday);
    assert_eq!(of_the_signal(&decision), (None, None));
    assert_eq!((&decision.strike, &decision.receipt), (&None, &None));
}

/// 08, T-FSM-005, REQ-SIG-010: the second one has a record, and no gate judges it.
#[test]
fn t_fsm_005_the_same_signal_is_never_judged_twice() {
    let (own_id, market) = (own(ID), ready());
    let on = strike("5910:C", "1").contract;
    for (signal, contract) in [
        (call_at("10:00"), EvidenceValue::Absent),
        (
            signal_at("10:00", SignalOn::Contract(on)),
            text("SPXW:SPX:20270310:5910:C"),
        ),
    ] {
        let mut memory = nothing();
        let first = judge(&own_id, &signal, &market, &mut memory).unwrap();
        let again = judge(&own_id, &signal, &market, &mut memory).unwrap_err();
        assert_eq!((again.gates.len(), again.vog), (0, None));
        // The strategy chose no strike, also when the scanner found one.
        assert_eq!(of_the_signal(&again), (None, None));
        assert_eq!((&again.strike, &again.receipt), (&None, &None));
        let expected = Reason::new(
            ReasonCode::DuplicateSignal,
            [
                ("strategy", text(ID)),
                ("scanner", text("own_spx")),
                ("instrument", text("SPX")),
                ("direction", text("CALL")),
                ("contract", contract),
                ("bar_close", EvidenceValue::At(signal.bar_close)),
            ],
        );
        assert_eq!(*suppressed(&again), expected);
        // Also when the session is over: it is no second signal that the session refused.
        let again = judge(&own_id, &signal, &after_the_end(), &mut memory).unwrap_err();
        assert_eq!(*suppressed(&again), expected);
        assert_eq!(again.gates.len(), 0);
        // A start remembers it from the records of the day, however they ended.
        let first = *first.approve(&market);
        let refused = decided(ID, signal.clone(), again.outcome.clone());
        for record in [first, refused] {
            let mut memory = remembered(&[record]);
            let again = judge(&own_id, &signal, &market, &mut memory).unwrap_err();
            assert_eq!(suppressed(&again).code, ReasonCode::DuplicateSignal);
        }
    }
}

/// An arrival with this number.
fn arrival_as(number: u8) -> Arrival {
    let mut arrival = arrival();
    let mut bytes = *arrival.decision_id.as_bytes();
    bytes[15] = number;
    arrival.decision_id = DecisionId::from_bytes(bytes).unwrap();
    arrival
}

/// The signal of this time as the Decision with this number, on the market of 10:00.
fn judge_as(number: u8, signal: &Signal, memory: &mut Memory) -> Result<Proposed, Box<Decision>> {
    let own = own(ID);
    let mut all = heard(signal, [&own]);
    let one = all.next().unwrap();
    one.judge(arrival_as(number), &ready(), memory)
}

/// Whether a call of this time is refused, because the strategy cools. Nothing is remembered of it.
fn cools(time: &str, memory: &Memory) -> bool {
    let given = judge_as(99, &call_at(time), &mut memory.clone());
    let code = given.err().map(|ended| suppressed(&ended).code);
    assert!(code.is_none_or(|code| code == ReasonCode::SignalCooling));
    code.is_some()
}

/// The end of a proposal, with an order or without one.
fn end(proposed: Proposed, approved: bool) -> Box<Decision> {
    if approved {
        return proposed.approve(&ready());
    }
    let step = without_a_plan(WealthPlan::Wm235k, Book::Live, "plan not connected");
    proposed.pass(step, &ready()).unwrap_err()
}

/// Else two signals two minutes apart could both become a trade (12 §4).
#[test]
fn t_sig_013_a_proposal_that_is_still_being_decided_counts_as_the_trade_of_its_bar() {
    for approved in [false, true] {
        let mut memory = nothing();
        let first = judge_as(1, &call_at("10:00"), &mut memory).unwrap();
        let refused = judge_as(2, &call_at("10:02"), &mut memory).unwrap_err();
        assert_eq!(gates(&refused), "session_window signal_cooling");
        let reason = suppressed(&refused);
        assert_eq!(reason.code, ReasonCode::SignalCooling);
        let its_bar = EvidenceValue::At(at("2027-03-10T10:00"));
        assert_eq!(reason.evidence["last_trade"], its_bar);
        // The same signal again is a Decision of its own. It takes nothing from the first one.
        judge_as(3, &call_at("10:00"), &mut memory).unwrap_err();
        // Its pause runs from its bar, and the other side does not cool.
        assert!(cools("10:14", &memory));
        assert!(!cools("10:15", &memory));
        let put = signal_at("10:02", on_index(Right::Put));
        assert!(judge_as(4, &put, &mut memory.clone()).is_ok());

        let ended = end(first, approved);
        memory.learn(&ended);
        assert_eq!(cools("10:14", &memory), approved);
        assert!(!cools("10:15", &memory));
        // To learn it again changes nothing, and a start remembers the same. No proposal is open then.
        let mut again = memory.clone();
        again.learn(&ended);
        assert_eq!(again, memory);
        assert_eq!(remembered(&[*refused, *ended]), memory);
    }
}

/// The same arrival twice, and one id for two strategies: neither may take the pause away.
#[test]
fn t_sig_013_a_repeated_id_takes_no_open_proposal_away() {
    let call = call_at("10:00");
    let mut memory = nothing();
    let first = judge_as(1, &call, &mut memory).unwrap();
    let again = judge_as(1, &call, &mut memory).unwrap_err();
    assert_eq!(suppressed(&again).code, ReasonCode::DuplicateSignal);
    assert!(cools("10:02", &memory));

    let other = own("another_one");
    let second = heard(&call, [&other]).next().unwrap();
    let second = second.judge(arrival_as(1), &ready(), &mut memory).unwrap();
    memory.learn(&end(second, false));
    assert!(cools("10:02", &memory));
    memory.learn(&end(first, false));
    assert!(!cools("10:02", &memory));
}

/// The second one is proposed when the pause of the first is over. Each counts as long as it can
/// become a trade, and the record names the newest that counts.
#[test]
fn t_sig_013_two_proposals_end_each_for_itself_in_any_order() {
    let calls = ["10:00", "10:16"].map(call_at);
    let named = |memory: &Memory| {
        let gated = cooling(&strategy(ID).id, 15, &call_at("10:31"), memory);
        assert_eq!(gated.ended, None);
        gated.record.values["last_trade"].clone()
    };
    for order in [[0, 1], [1, 0]] {
        for approved in [[false, true], [true, false]] {
            let mut memory = nothing();
            let first = judge_as(1, &calls[0], &mut memory).unwrap();
            let second = judge_as(2, &calls[1], &mut memory).unwrap();
            let ended = [end(first, approved[0]), end(second, approved[1])];
            let mut counts = [true; 2];
            for one in order {
                memory.learn(&ended[one]);
                counts[one] = approved[one];
                let newest = &calls[usize::from(counts[1])];
                assert_eq!(named(&memory), EvidenceValue::At(newest.bar_close));
                assert_eq!(cools("10:30", &memory), counts[1]);
            }
        }
    }
}

/// `judge` remembers its own refusal. Nobody has to hand it back before the next signal comes.
#[test]
fn t_sig_009_a_refused_strike_waits_from_the_moment_it_is_judged() {
    let mut refuses = own(ID);
    refuses.confirm.gate = custom(above("OPTION_STRIKE", "2m", "11"));
    let mut memory = nothing();
    let first = judge(&refuses, &call_at("10:00"), &ready(), &mut memory).unwrap_err();
    assert_eq!(first.vog, Some(VogOutcome::NoGo));
    // The conditions hold now, and the strike waits for five minutes all the same.
    for (time, waits) in [("10:04", true), ("10:05", false)] {
        let next = judge_as(2, &call_at(time), &mut memory.clone());
        assert_eq!(next.is_err(), waits, "{time}");
    }
    let mut again = memory.clone();
    again.learn(&first);
    assert_eq!(again, memory);
}

/// The key is the strategy, the scanner, what the signal is about, and the bar.
#[test]
fn t_fsm_005_another_strategy_scanner_side_strike_or_bar_is_another_signal() {
    let market = ready();
    let on = |name: &str| SignalOn::Contract(strike(name, "1").contract);
    let is_duplicate = |own: &Strategy, first: &Signal, second: &Signal| {
        let mut memory = nothing();
        let _ = judge(&self::own(ID), first, &market, &mut memory);
        let second = judge(own, second, &market, &mut memory);
        let ended = second.err().map(|it| suppressed(&it).code);
        ended == Some(ReasonCode::DuplicateSignal)
    };
    let own_id = own(ID);
    let first = signal_at("10:00", on("5910:C"));
    let mut same = first.clone();
    // Neither a version nor what was measured makes it another signal.
    same.scanner.version = DefinitionVersion::new(2).unwrap();
    same.price = Some(px("3.75"));
    let mut newer = own(ID);
    newer.strategy.version = DefinitionVersion::new(9).unwrap();
    assert!(is_duplicate(&own_id, &first, &same));
    assert!(is_duplicate(&newer, &first, &first));

    assert!(!is_duplicate(&own("spx_other"), &first, &first));
    let mut hears_two = own(ID);
    hears_two.scanners.push("own_spy".parse().unwrap());
    let mut of_another = first.clone();
    of_another.scanner.id = "own_spy".parse().unwrap();
    for other in [
        of_another,
        signal_at("10:02", on("5910:C")),
        signal_at("10:00", on("5890:P")),
        signal_at("10:00", on("5915:C")),
        call_at("10:00"),
    ] {
        assert!(!is_duplicate(&hears_two, &first, &other), "{other:?}");
    }
    let [call, put] = [Right::Call, Right::Put].map(|right| signal_at("10:00", on_index(right)));
    assert!(!is_duplicate(&own_id, &call, &put));
    assert!(is_duplicate(&own_id, &put, &put));
}

/// 08, T-FSM-340: no gate of the other judges, and no approval, comes after the end of the session.
#[test]
fn t_fsm_340_a_proposal_ends_with_the_session_of_its_signal() {
    let (own, signal, over) = (own(ID), call_at("15:28"), after_the_end());
    let sized = || Gated::of_values(Gate::Sizing, [("qty", EvidenceValue::Integer(2))], None);
    let waits = || proposed(&own, &signal, &ready());
    let was_sized = waits().pass(sized(), &ready()).unwrap();
    for (decision, before) in [
        (waits().approve(&over), PASSED.to_owned()),
        (waits().pass(sized(), &over).unwrap_err(), PASSED.to_owned()),
        (was_sized.approve(&over), format!("{PASSED} sizing")),
    ] {
        assert_eq!(gates(&decision), format!("{before} session_window"));
        let last = decision.gates.last().unwrap();
        let values = evidence([
            ("bar_close", EvidenceValue::At(signal.bar_close)),
            ("at", EvidenceValue::At(over.at)),
        ]);
        assert_eq!(last.values, values);
        let reason = suppressed(&decision);
        assert_eq!(reason.code, ReasonCode::SessionClosed);
        assert_eq!(reason.evidence["session_date"], text("20270310"));
        assert_eq!(
            reason.evidence["next_open"],
            text("20270311 08:30 America/Chicago")
        );
        // What was proposed is in the record. Nothing was approved, so there is no receipt.
        let (contract, proposal) = of_the_signal(&decision);
        assert_eq!(contract.unwrap(), "SPXW:SPX:20270310:5910:C");
        assert_eq!(proposal, Some(waits().proposal()));
        assert_eq!(decision.receipt, None);
    }
    // It is over by the clock, also when the snapshot still has it. An early close counts as well.
    for close in ["2027-03-10T16:00", "2027-03-10T15:30"].map(at) {
        let approve = |late_ns: i64| {
            let mut market = ready();
            market.at = TsNs(close.0 + late_ns);
            let state = Arc::make_mut(&mut market.instruments[0]);
            state.session.as_mut().unwrap().regular.close = close;
            waits().approve(&market)
        };
        assert_eq!(approve(-1).outcome, Outcome::Approved);
        let decision = approve(0);
        assert_eq!(suppressed(&approve(1)), suppressed(&decision));
        let reason = suppressed(&decision);
        assert_eq!(reason.code, ReasonCode::SessionClosed);
        assert!(reason.fits_schema());
        assert_eq!(reason.evidence["session_date"], text("20270310"));
        let next = text("a time that is not known yet");
        assert_eq!(reason.evidence["next_open"], next);
        assert_eq!(decision.receipt, None);
    }
    // The calendar can be lost. Then nothing says that the session still runs.
    let mut unknown = ready();
    Arc::make_mut(&mut unknown.instruments[0]).session = None;
    let decision = waits().approve(&unknown);
    assert_eq!(suppressed(&decision).code, ReasonCode::SessionClosed);
}

/// A gate of another judge ends the Decision in the way that this judge says.
#[test]
fn t_fsm_340_a_later_gate_that_refuses_ends_the_decision() {
    let waits = || proposed(&own(ID), &call_at("10:00"), &ready());
    let step = without_a_plan(WealthPlan::Wm235k, Book::Live, "plan not connected");
    let ended = step.ended.clone().unwrap();
    let decision = waits().pass(step, &ready()).unwrap_err();
    assert_eq!(gates(&decision), format!("{PASSED} plan_step"));
    assert_eq!(decision.outcome, ended);
    let (_, proposal) = of_the_signal(&decision);
    assert_eq!(proposal, Some(waits().proposal()));
    assert_eq!(decision.receipt, None);
}

/// 30 §3a: the RiskAuthority says why, and with real money nothing is entered without a stage.
#[test]
fn an_entry_without_a_plan_says_so_and_never_uses_real_money() {
    for said in ["plan not connected", "no plan read"] {
        for book in [Book::Dry, Book::Paper, Book::Live] {
            let gated = without_a_plan(WealthPlan::Wm235k, book, said);
            assert_eq!(gated.record.gate, Gate::PlanStep);
            let values = evidence([("plan", text("WM235K")), ("stage", text(said))]);
            assert_eq!(gated.record.values, values);
            let refused = (book == Book::Live).then(|| {
                let reason = Reason::new(
                    ReasonCode::PlanCapitalUnknown,
                    [
                        ("plan", text("WM235K")),
                        ("environment", text("live")),
                        ("cause", text("NOT_CONNECTED")),
                    ],
                );
                assert!(reason.fits_schema());
                Outcome::NoTrade(reason)
            });
            assert_eq!(gated.record.verdict == Verdict::Pass, refused.is_none());
            assert_eq!(gated.ended, refused);
        }
    }
}

/// L-03, REQ-CFG-009: the target that won stands in the receipt with the field that gave it.
#[test]
fn t_l_003_the_receipt_names_the_field_that_gave_the_target() {
    let some = |value| Some(pct(value));
    let by_vix = [some("0.11"), some("0.12"), some("0.13"), some("0.14")];
    let (by_instrument, lane, instrument) = (some("0.21"), some("0.31"), some("0.41"));
    let lane_field = |rest: &str| format!("lane.spx_oss_2m.target_pct{rest}");
    let none = [None; 4];
    let vix = |price: &str| {
        let mut market = ready();
        let mut state = spx(vec![]);
        state.instrument = InstrumentId::Vix;
        state.feed = FeedQuality::Live;
        state.last.as_mut().unwrap().value.price = px(price);
        market.instruments.push(Arc::new(state));
        market
    };
    for (targets, market, value, source) in [
        (
            Targets::new(by_vix, by_instrument, lane, instrument),
            vix("14.99"),
            "0.11",
            lane_field("_by_vix.under_15"),
        ),
        (
            Targets::new(by_vix, by_instrument, lane, instrument),
            vix("15"),
            "0.12",
            lane_field("_by_vix.15_to_20"),
        ),
        (
            Targets::new(by_vix, by_instrument, lane, instrument),
            vix("20"),
            "0.13",
            lane_field("_by_vix.20_to_25"),
        ),
        (
            Targets::new(by_vix, by_instrument, lane, instrument),
            vix("25"),
            "0.14",
            lane_field("_by_vix.from_25"),
        ),
        (
            Targets::new(by_vix, by_instrument, lane, instrument),
            ready(),
            "0.21",
            lane_field("_by_instrument.SPX"),
        ),
        (
            Targets::new(none, None, lane, instrument),
            ready(),
            "0.31",
            lane_field(""),
        ),
        (
            Targets::new(none, None, None, instrument),
            ready(),
            "0.41",
            "instrument.SPX.default_target_pct".to_owned(),
        ),
    ] {
        let mut own = own(ID);
        own.exit.targets = targets.unwrap();
        let mut expected = own.receipt.clone();
        let proposal = proposed(&own, &call_at("10:00"), &market);
        assert_eq!(proposal.proposal().exit.target.pct, pct(value));
        let tolerance = "the table of the tolerances of a delta, for SPX".to_owned();
        for (name, value, source) in [
            ("target_pct", value, source),
            ("delta_tolerance", "0.06", tolerance),
        ] {
            let value = SettingValue::Pct(pct(value));
            let resolved = Resolved { value, source };
            expected.resolved.insert(name.to_owned(), resolved);
        }
        // The rest is what the configuration said: its version, its values and what waits.
        assert_eq!(proposal.receipt, expected);
        let decision = proposal.approve(&market);
        assert_eq!(decision.receipt, Some(expected));
    }
}

/// Nothing says that a value mattered which did not. The strike of the signal needs no tolerance.
#[test]
fn t_cfg_009_the_receipt_names_a_tolerance_only_when_a_delta_was_compared() {
    let on = SignalOn::Contract(strike("5910:C", "1").contract);
    let of = |from_signal| {
        let mut own = own(ID);
        own.strike.from_signal = from_signal;
        let signal = signal_at("10:00", on.clone());
        proposed(&own, &signal, &ready()).receipt.resolved
    };
    assert!(!of(true).contains_key("delta_tolerance"));
    assert!(of(false).contains_key("delta_tolerance"));
}

/// REQ-CFG-010: a price that was put onto the grid is an adjustment, with both prices.
#[test]
fn a_price_that_was_put_onto_the_grid_is_in_the_receipt_before_and_after() {
    let of = |basis, bid: &str, ask: &str| {
        let mut own = own(ID);
        own.entry.basis = basis;
        let mut chosen = strike("5910:C", "3.75");
        chosen.quote = quote(bid, ask);
        let proposal = proposed(&own, &call_at("10:00"), &market(spx(vec![chosen])));
        (
            proposal.proposal().entry.limit,
            proposal.receipt.adjustments,
        )
    };
    assert_eq!(of(EntryBasis::Bid, "3.70", "3.80"), (px("3.70"), vec![]));
    let (limit, adjustments) = of(EntryBasis::Mid, "3.70", "3.80");
    let expected = Adjustment {
        field: "entry_limit".to_owned(),
        configured: SettingValue::Px(px("3.75")),
        applied: SettingValue::Px(px("3.70")),
        reason_code: ReasonCode::AdjustedToTick,
    };
    assert_eq!((limit, adjustments), (px("3.70"), vec![expected]));
}

/// The indicators that the record names, each with the newest value first.
fn lines(values: &[(Indicator, [Option<&str>; 3])]) -> Vec<Line> {
    let read = |value: &str| value.parse().unwrap();
    let line = |(indicator, values): &(Indicator, [Option<&str>; 3])| Line {
        indicator: *indicator,
        values: values.iter().map(|value| value.map(read)).collect(),
    };
    values.iter().map(line).collect()
}

const EMA_8: Indicator = Indicator::Ema { length: 8 };
const EMA_21: Indicator = Indicator::Ema { length: 21 };
const EMA_50: Indicator = Indicator::Ema { length: 50 };
const SMA_18: Indicator = Indicator::Sma { length: 18 };

/// The market in which the strike has these lines on its chart of 2 minutes.
fn with_lines(values: &[(Indicator, [Option<&str>; 3])]) -> MarketSnapshot {
    let mut own = strike("5910:C", "3.75");
    let bars = bars(&[["10", "10"], ["10", "10"], ["10", "10"]]);
    let chart = chart(LookAt::OptionStrike, TimeFrame::Min2, bars, lines(values));
    own.charts = vec![Arc::new(Chart {
        stored_bars: 412,
        ..chart
    })];
    market(spx(vec![own]))
}

fn stood(market: &MarketSnapshot) -> StrikeState {
    let chain = market.instruments[0].chain.as_ref().unwrap();
    stands(&chain.contracts[0], market)
}

const NOTHING_READ: StrikeState = StrikeState {
    ema_8: None,
    ema_21: None,
    ema_50: None,
    sma_18: None,
    moxy_bullish: None,
    moxy_up: None,
    moxy_above_zero: None,
    candles: None,
    bars: Some(412),
};

/// ADR-0050, point 3. Every value is that of its own line, on the newest bar.
#[test]
fn t_ui_035_the_record_says_how_the_strike_stood() {
    use Indicator::{HeikinAshiClose, HeikinAshiOpen, MoxyHistogram, MoxyMomentum, MoxySignal};
    let state = stood(&with_lines(&[
        (Indicator::Ema { length: 9 }, [Some("1"); 3]),
        (EMA_8, [Some("8.1"), Some("2"), None]),
        (EMA_21, [Some("8.2"), Some("2"), None]),
        (EMA_50, [Some("8.3"), Some("2"), None]),
        (SMA_18, [Some("8.4"), Some("2"), None]),
        (MoxyMomentum, [Some("0.2"), Some("-1"), None]),
        (MoxySignal, [Some("0.3"), Some("-2"), None]),
        (MoxyHistogram, [Some("-0.1"), Some("-0.2"), None]),
        (HeikinAshiOpen, [Some("9"), Some("9"), Some("9")]),
        (HeikinAshiClose, [Some("9.1"), Some("9"), Some("9.5")]),
    ]));
    let value = |text: &str| Some(text.parse().unwrap());
    let expected = StrikeState {
        ema_8: value("8.1"),
        ema_21: value("8.2"),
        ema_50: value("8.3"),
        sma_18: value("8.4"),
        moxy_bullish: Some(false),
        moxy_up: Some(true),
        moxy_above_zero: Some(true),
        // A candle that closed where it opened is not green.
        candles: Some(Candles { green: 2, of: 3 }),
        bars: Some(412),
    };
    assert_eq!(state, expected);
    // The states the other way round, and each one at its border (11 §5).
    for (momentum, signal, histogram, expected) in [
        ("-0.2", "-0.3", ["0.1", "0.2"], [true, false, false]),
        ("0", "0", ["0.1", "0.1"], [false, false, false]),
        ("0.000001", "0", ["0.1", "0.099999"], [true, true, true]),
    ] {
        let [now, before] = histogram.map(Some);
        let state = stood(&with_lines(&[
            (MoxyMomentum, [Some(momentum); 3]),
            (MoxySignal, [Some(signal); 3]),
            (MoxyHistogram, [now, before, None]),
        ]));
        let states = [state.moxy_bullish, state.moxy_up, state.moxy_above_zero];
        assert_eq!(states, expected.map(Some), "{momentum}");
    }
}

/// What the snapshot does not hold is missing, and never a zero or a "no".
#[test]
fn t_ui_035_what_was_not_read_is_missing() {
    use Indicator::{HeikinAshiClose, HeikinAshiOpen, MoxyHistogram, MoxyMomentum, MoxySignal};
    assert_eq!(stood(&with_lines(&[])), NOTHING_READ);
    let none = [None, Some("1"), Some("1")];
    let all = [
        EMA_8,
        EMA_21,
        EMA_50,
        SMA_18,
        MoxyMomentum,
        MoxySignal,
        MoxyHistogram,
        HeikinAshiOpen,
        HeikinAshiClose,
    ];
    let state = stood(&with_lines(&all.map(|indicator| (indicator, none))));
    assert_eq!(state, NOTHING_READ);
    // Without the bar before, nothing says whether the histogram rises. Zero is a value of its own.
    let one = [Some("1"), None, None];
    let state = stood(&with_lines(&all.map(|indicator| (indicator, one))));
    let value = Some("1".parse().unwrap());
    let expected = StrikeState {
        ema_8: value,
        ema_21: value,
        ema_50: value,
        sma_18: value,
        moxy_bullish: Some(false),
        moxy_up: None,
        moxy_above_zero: Some(true),
        candles: Some(Candles { green: 0, of: 1 }),
        bars: Some(412),
    };
    assert_eq!(state, expected);
    // A chart that no rule may read says nothing of this moment. Its bars are counted all the same.
    let mut old = with_lines(&all.map(|indicator| (indicator, one)));
    let state = Arc::make_mut(&mut old.instruments[0]);
    state.feed = FeedQuality::Stale;
    assert_eq!(stood(&old), NOTHING_READ);
    // Without a chart nothing is known, not even how many bars there are.
    let mut bare = strike("5910:C", "3.75");
    bare.charts = vec![];
    let state = stood(&market(spx(vec![bare])));
    assert_eq!(state, StrikeState::default());
}

//! T-SAF-003 in the core: the blocks of 16 §7 that it judges from the market and from its accounts,
//! each told to the ModeController, which ends an entry at its gate.
use super::bench::*;
use super::*;
use intellect_core::contract::Holding;
use intellect_core::market_types::HistoryState;
use serde_json::{Value, to_value};

/// Each block of the safety state as `scope key code`. The key of the platform is `-`.
fn blocks(bench: &Bench) -> Vec<String> {
    let safety = to_value(bench.modes.safety()).unwrap();
    let blocks = safety["blocks"].as_array().unwrap().iter();
    let named = |it: &Value| {
        let (scope, code) = (&it["scope"], &it["reason_code"]);
        let key = it["key"].as_str().unwrap_or("-");
        format!(
            "{} {key} {}",
            scope.as_str().unwrap(),
            code.as_str().unwrap()
        )
    };
    blocks.map(named).collect()
}

/// The core judges again, as it does once a second.
fn observes(bench: &mut Bench) {
    bench.core.observes_at = MonoNs(0);
    bench.core.observe(bench.clock.mono_ns());
}

/// REQ-MD-022: an option history of SPX below the gate ends an entry on SPX at the gate of the mode
/// with `HISTORY_NOT_READY`, and a complete one lets it through again.
#[test]
fn t_saf_003_an_option_history_below_the_gate_ends_an_entry_on_its_instrument() {
    let mut bench = Bench::new();
    bench.show(&MARKET);
    let spx = "INSTRUMENT SPX HISTORY_NOT_READY".to_owned();
    assert!(!blocks(&bench).contains(&spx), "{:?}", blocks(&bench));
    let offer = bench.offer(CALL);
    show_changed(&mut bench, |state| {
        for contract in state.chain.iter_mut().flat_map(|it| &mut it.contracts) {
            Arc::make_mut(contract).history = HistoryState::Filling;
        }
    });
    assert!(blocks(&bench).contains(&spx), "{:?}", blocks(&bench));
    let decided = bench.hands_over(offer).unwrap();
    bench.lap();
    let decision = decided.try_recv().unwrap();
    assert_eq!(
        ended_at(&decision),
        (Gate::Mode, ReasonCode::HistoryNotReady)
    );
    let Outcome::Suppressed(reason) = &decision.outcome else {
        panic!("{:?}", decision.outcome);
    };
    assert!(reason.fits_schema(), "{reason:?}");
    bench.show(&MARKET);
    assert!(!blocks(&bench).contains(&spx));
    bench.approved(CALL);
}

/// ADR-0044: the quote of a held contract that is not good enough makes the platform DEGRADED for
/// that contract. The same of a contract that holds nothing and has no order makes nothing
/// DEGRADED.
#[test]
fn t_saf_003_a_quote_that_is_not_qualified_degrades_only_a_contract_at_stake() {
    let mut bench = Bench::new();
    bench.filled(CALL);
    observes(&mut bench);
    let before = blocks(&bench);
    let is_quote =
        |it: &String| it.starts_with("EXPOSURE ") && it.ends_with(" QUOTE_NOT_QUALIFIED");
    assert!(!before.iter().any(is_quote), "{before:?}");
    bench.show(&[(CALL, "", "1.20"), (OTHER, "1.00", "1.10")]);
    observes(&mut bench);
    let at_stake = bench.modes.unqualified_quotes();
    let contracts: Vec<_> = at_stake
        .iter()
        .map(|(key, _)| key.holding.clone())
        .collect();
    assert_eq!(contracts, [Holding::Contract(CALL.parse().unwrap())]);
    assert_eq!(blocks(&bench).iter().filter(|it| is_quote(it)).count(), 1);
    bench.show(&[(CALL, "1.00", "1.10"), (OTHER, "", "1.10")]);
    observes(&mut bench);
    assert_eq!(bench.modes.unqualified_quotes(), []);
    assert_eq!(blocks(&bench), before);
}

/// 30 §4: committed risk above the risk capital of an account blocks every entry on the platform,
/// and the block ends when the risk is under the capital again.
#[test]
fn t_saf_003_committed_risk_above_the_capital_blocks_every_entry() {
    let mut bench = Bench::new();
    bench.filled(CALL);
    observes(&mut bench);
    assert_eq!(bench.may_enter(), Ok(()));
    // The account has lost what the position can lose.
    let money = bench.money_of(&simulated("RUN1"), 100);
    bench.core.heard(money).unwrap();
    observes(&mut bench);
    let refused = bench.may_enter().unwrap_err();
    assert_eq!(refused.code, ReasonCode::RiskCommittedOverCapital);
    assert!(refused.fits_schema(), "{refused:?}");
    let platform = "PLATFORM - RISK_COMMITTED_OVER_CAPITAL".to_owned();
    assert!(blocks(&bench).contains(&platform), "{:?}", blocks(&bench));
    let money = bench.money_of(&simulated("RUN1"), 100_000);
    bench.core.heard(money).unwrap();
    observes(&mut bench);
    assert_eq!(bench.may_enter(), Ok(()));
}
/// ADR-0060 point 11: a long without full cover above the critical limit of
/// `unprotected_exposure_seconds_over_budget` makes the platform DEGRADED in its exposure, with
/// `PROTECTION_STATE_UNKNOWN`, and the block ends with the cover. The refusal of the entry on that
/// contract is scenario 92's.
#[test]
fn t_saf_003_a_long_without_full_cover_too_long_degrades_its_exposure() {
    let mut bench = Bench::new();
    bench.is_modest();
    bench.filled(CALL);
    // The command of the sell that protects the fill is lost.
    let record = bench.core.waiting.pop_back().unwrap().record;
    bench.core.waiting.clear();
    let is_net =
        |it: &String| it.starts_with("EXPOSURE ") && it.ends_with(" PROTECTION_STATE_UNKNOWN");
    // The lost sell stays in CREATED and covers for `journal.hang_limit_ms` (1 s) from its record
    // (13 §6), so the 2 s of the critical limit begin then.
    bench.goes_on(30);
    observes(&mut bench);
    assert!(!blocks(&bench).iter().any(is_net), "{:?}", blocks(&bench));
    bench.goes_on(10);
    observes(&mut bench);
    assert_eq!(
        blocks(&bench).iter().filter(|it| is_net(it)).count(),
        1,
        "{:?}",
        blocks(&bench)
    );
    let safety = to_value(bench.modes.safety()).unwrap();
    assert_eq!(safety["state"], "DEGRADED");
    let step = bench
        .core
        .step(&simulated("RUN1"), What::Release(record), None)
        .unwrap();
    assert_eq!(step.refused, None);
    bench.core.keep(step, None);
    bench.goes_on(5);
    observes(&mut bench);
    assert!(!blocks(&bench).iter().any(is_net), "{:?}", blocks(&bench));
}

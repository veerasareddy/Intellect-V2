//! T-SAF-003: each cause of the block table of 16 §7 that this build has blocks new exposure in its
//! scope and no wider, with its reason code, and the safety topic names that scope.
use super::*;
use api::envelope::ShownReason;
use intellect_core::contract::{ContractId, ExposureKey, Holding};
use intellect_core::num::{CurrencyCode, Money, Pct};

const SPX: &str = "SPXW:SPX:20270310:5900:C";
const SPX_OTHER: &str = "SPXW:SPX:20270310:5950:C";
const SPY: &str = "SPY:SPY:20270310:590:C";

fn on(contract: &str) -> ContractId {
    contract.parse().unwrap()
}

const ENTRIES: [Action; 3] = [
    Action::AutomatedEntry,
    Action::ManualEntry,
    Action::AddToEntry,
];

/// What reduces risk, which no block holds up.
const REDUCING: [Action; 7] = [
    Action::ReduceEntry,
    Action::CancelEntry,
    Action::RiskReducingExit,
    Action::Protection,
    Action::ProtectiveExit,
    Action::Flatten,
    Action::EngageKillSwitch,
];

/// The block as the safety topic shows it.
fn shown(scope: Value, reason: &Reason) -> Value {
    let message = to_value(ShownReason::from(reason.clone())).unwrap()["message"].clone();
    let mut block = scope;
    block["reason_code"] = json!(reason.code.to_string());
    block["message"] = message;
    block
}

fn history(instrument: &str, ready: Option<Pct>) -> Reason {
    let ready = ready.map_or(EvidenceValue::Absent, EvidenceValue::Percent);
    let evidence = [
        ("instrument", text(instrument)),
        ("ready_pct", ready),
        (
            "gate_pct",
            EvidenceValue::Percent(Pct::from_micros(1_000_000)),
        ),
    ];
    Reason::new(ReasonCode::HistoryNotReady, evidence)
}

/// An option history below its gate blocks the entries on its instrument with
/// `HISTORY_NOT_READY` (REQ-MD-022), and nothing on the others.
#[test]
fn t_saf_003_an_option_history_below_the_gate_blocks_the_entries_on_its_instrument() {
    let temp = Temp::new("history");
    let run = temp.start();
    run.modes.ready();
    let reason = history("SPX", Some(Pct::from_micros(950_000)));
    assert!(reason.fits_schema());
    assert!(history("SPX", None).fits_schema());
    run.modes
        .histories(vec![(InstrumentId::Spx, reason.clone())]);
    let block = shown(json!({"scope": "INSTRUMENT", "key": "SPX"}), &reason);
    let blocked = json!({"state": "DEGRADED", "blocks": [block], "halt": null});
    assert_eq!(run.safety(), blocked);
    for action in ENTRIES {
        assert_eq!(run.modes.permits_on(action, &on(SPX)), Err(reason.clone()));
        assert_eq!(run.modes.permits_on(action, &on(SPY)), Ok(()), "{action:?}");
    }
    for action in REDUCING {
        assert_eq!(run.modes.permits_on(action, &on(SPX)), Ok(()), "{action:?}");
    }
    assert_eq!(run.modes.permits(Action::GoLive), Err(reason));
    run.modes.histories(Vec::new());
    assert_eq!(run.state(), "NORMAL");
}

pub(super) fn over_capital() -> Reason {
    let dollars = |amount| EvidenceValue::Money(Money::from_micros(amount, CurrencyCode::Usd));
    let evidence = [
        ("account", text("sim:paper:SIM1")),
        ("committed", dollars(5_200_000_000)),
        ("capital", dollars(5_000_000_000)),
    ];
    Reason::new(ReasonCode::RiskCommittedOverCapital, evidence)
}

/// Committed risk above the risk capital of an account blocks every entry on the whole platform
/// (30 §4): the row `RISK_COMMITTED_OVER_CAPITAL` of the block table.
#[test]
fn t_saf_003_committed_risk_above_the_capital_blocks_every_entry() {
    let temp = Temp::new("over-capital");
    let run = temp.start();
    run.modes.ready();
    let reason = over_capital();
    assert!(reason.fits_schema());
    run.modes.over_capital(Some(reason.clone()));
    let block = shown(json!({"scope": "PLATFORM"}), &reason);
    let blocked = json!({"state": "DEGRADED", "blocks": [block], "halt": null});
    assert_eq!(run.safety(), blocked);
    for action in ENTRIES {
        assert_eq!(run.modes.permits(action), Err(reason.clone()), "{action:?}");
        assert_eq!(run.modes.permits_on(action, &on(SPY)), Err(reason.clone()));
    }
    for action in REDUCING {
        assert_eq!(run.modes.permits_on(action, &on(SPX)), Ok(()), "{action:?}");
    }
    assert_eq!(run.modes.permits(Action::GoLive), Err(reason));
    run.modes.over_capital(None);
    assert_eq!(run.state(), "NORMAL");
}

fn not_qualified(contract: &str) -> Reason {
    let evidence = [
        ("contract", text(contract)),
        ("state", text("STALE_QUOTE")),
        ("cause", text("its bid is too old")),
    ];
    Reason::new(ReasonCode::QuoteNotQualified, evidence)
}

/// ADR-0044: a quote that is not execution-qualified makes the platform DEGRADED for a contract at
/// stake. Its scope is the exposure, masked. The entry on it is the quote gate's to refuse, by the
/// quote of its own moment, so here only Go Live and an update meet it.
#[test]
fn t_saf_003_a_quote_that_is_not_qualified_blocks_only_its_contract_at_stake() {
    let temp = Temp::new("quote");
    let run = temp.start();
    run.modes.ready();
    let key = ExposureKey {
        account: "sim:paper:SIM1".parse().unwrap(),
        holding: Holding::Contract(on(SPX)),
    };
    let reason = not_qualified(SPX);
    assert!(reason.fits_schema());
    run.modes.unqualified(vec![(key.clone(), reason.clone())]);
    assert_eq!(run.state(), "DEGRADED");
    let blocks = run.safety()["blocks"].clone();
    assert_eq!(blocks[0]["scope"], "EXPOSURE");
    assert_eq!(blocks[0]["reason_code"], "QUOTE_NOT_QUALIFIED");
    assert_eq!(blocks.as_array().unwrap().len(), 1);
    assert_eq!(run.modes.unqualified_quotes(), [(key, reason.clone())]);
    for action in ENTRIES {
        for contract in [SPX, SPX_OTHER, SPY] {
            assert_eq!(
                run.modes.permits_on(action, &on(contract)),
                Ok(()),
                "{contract}"
            );
        }
    }
    for action in REDUCING {
        assert_eq!(run.modes.permits_on(action, &on(SPX)), Ok(()), "{action:?}");
    }
    assert_eq!(run.modes.permits(Action::GoLive), Err(reason));
    run.modes.unqualified(Vec::new());
    assert_eq!(run.state(), "NORMAL");
}

/// 21 §3: once the lock file is not the one that this process holds, every entry waits for the next
/// start, and nothing but a start ends it.
#[test]
fn t_saf_003_a_lock_file_that_was_taken_away_blocks_every_entry_until_the_next_start() {
    let temp = Temp::new("lock-lost");
    let run = temp.start();
    run.modes.ready();
    run.modes.lock_is_lost(temp.0.path());
    let folder = text(&temp.0.path().display().to_string());
    let reason = Reason::new(ReasonCode::InstanceLockLost, [("folder", folder)]);
    assert!(reason.fits_schema());
    let block = shown(json!({"scope": "PLATFORM"}), &reason);
    let blocked = json!({"state": "DEGRADED", "blocks": [block], "halt": null});
    assert_eq!(run.safety(), blocked);
    for action in ENTRIES {
        assert_eq!(run.modes.permits_on(action, &on(SPY)), Err(reason.clone()));
    }
    for action in REDUCING {
        assert_eq!(run.modes.permits_on(action, &on(SPY)), Ok(()), "{action:?}");
    }
    let hour = 3_600;
    run.move_clock(hour);
    assert_eq!(run.safety(), blocked);
    drop(run);
    let again = temp.start();
    again.modes.ready();
    assert_eq!(again.state(), "NORMAL");
}

/// ADR-0044: a broker that is not linked raises no block. This build can link none, and nothing is
/// open at one, so the platform stays NORMAL, while an order that would go there is refused with
/// `VENUE_NOT_READY` and goes nowhere else.
#[test]
fn t_saf_003_a_broker_that_is_not_linked_raises_no_block() {
    let temp = Temp::new("not-linked");
    let run = temp.start();
    run.modes.ready();
    assert_eq!(run.state(), "NORMAL");
    let refusal = refused(run.dry_run(1, PAPER, false, false));
    assert_eq!(refusal["reason_code"], "VENUE_NOT_READY");
    assert_eq!(run.state(), "NORMAL");
    assert_eq!(run.modes.permits_on(Action::ManualEntry, &on(SPX)), Ok(()));
}

/// Scenario 102, `SAFETY_CONTROLS`, its kill switch: it is engaged in every platform mode without a
/// question, and its reason says that positions stay open. Its release is refused with
/// `CONFIRMATION_REQUIRED`, which names the environment, the Auto chip and the active strategies,
/// and the confirmed one is taken without a password. Each page reaches it through the top bar
/// (M1-70). The half about the disk stands in `health/tests/disk.rs`, beside its measurement.
#[test]
fn scenario_102_the_kill_switch_acts_at_once_in_every_mode_and_its_release_asks() {
    let temps = ["102-starting", "102-ready", "102-halted", "102-stopping"].map(Temp::new);
    let [starting, ready, halted, stopping] = temps.each_ref().map(Temp::start);
    for run in [&ready, &halted, &stopping] {
        run.modes.ready();
    }
    halted.modes.halt(HaltCause::LedgerUnbalancedEntries);
    stopping.modes.begin_stop(false);
    let modes = [&starting, &ready, &halted, &stopping].map(|run| run.modes.platform_mode());
    use PlatformMode::{Halted, Ready, Reconciling, ShuttingDown};
    assert_eq!(modes, [Reconciling, Ready, Halted, ShuttingDown]);
    for run in [&starting, &ready, &halted, &stopping] {
        accepted(run.engage(1), 1);
        assert!(run.is_engaged());
    }
    let refused_by = ready.modes.permits(Action::ManualEntry).unwrap_err();
    assert_eq!(refused_by.code, ReasonCode::KillSwitch);
    let said = to_value(ShownReason::from(refused_by)).unwrap()["message"].clone();
    assert!(
        said.as_str().unwrap().contains("Positions stay open"),
        "{said}"
    );
    let asked = refused(ready.kill_switch(2, json!({"engaged": false})));
    let expected = json!({"reason_code": "CONFIRMATION_REQUIRED", "evidence": {
        "action": "Releasing the kill switch",
        "environment": "PAPER",
        "auto_orders": "AUTO: PAPER ORDERS",
        "active_strategies": 0,
    }});
    assert_eq!(asked, expected);
    accepted(ready.release(3), 3);
    assert!(!ready.is_engaged());
    assert_eq!(ready.state(), "NORMAL");
}

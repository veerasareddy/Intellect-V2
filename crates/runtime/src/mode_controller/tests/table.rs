//! The table "Permitted actions" of 16 §7 against `permits`, every cell of it.

use super::*;

const SPEC: &str = include_str!("../../../../../docs/spec/trading/16-modes-and-safety-states.md");

/// How each row begins, in the order of the table, and what stands for it in the code.
pub(super) const ROWS: &[(&str, Action)] = &[
    ("Automated entry", Action::AutomatedEntry),
    ("Manual entry", Action::ManualEntry),
    (
        "Modify of a working entry that adds exposure",
        Action::AddToEntry,
    ),
    (
        "Modify of a working entry that reduces exposure",
        Action::ReduceEntry,
    ),
    ("Cancel of an entry order", Action::CancelEntry),
    ("Risk-reducing exit", Action::RiskReducingExit),
    ("Protection placement and repair", Action::Protection),
    (
        "Shield, liquidation-window and stop-ladder exits",
        Action::ProtectiveExit,
    ),
    (
        "The owner's cancel of a sell the engine sent",
        Action::CancelEngineSell,
    ),
    (
        "Cancel of a sell the engine sent that is above the long",
        Action::CancelSellAboveLong,
    ),
    ("The owner's flatten and limit exit", Action::Flatten),
    (
        "The cancel of the owner's buy that closes a short",
        Action::CancelClosingBuy,
    ),
    ("Config apply", Action::ConfigApply),
    ("Studio: apply and resume", Action::StudioStart),
    (
        "Every other Studio command but the live approval",
        Action::StudioOther,
    ),
    ("Engaging the kill switch", Action::EngageKillSwitch),
    ("Releasing the kill switch", Action::ReleaseKillSwitch),
    ("The planned stop", Action::PlannedStop),
    ("Sign-in, sign-out", Action::SignIn),
    ("Acknowledging an alert", Action::AcknowledgeAlert),
    ("Loading a session", Action::LoadSession),
    ("Strategy live approval", Action::ApproveStrategy),
    ("Wealth command", Action::WealthCommand),
    ("Go Live", Action::GoLive),
    ("Update install", Action::InstallUpdate),
    ("Resume from HALTED", Action::Resume),
];

/// The first cell of every row with the cells for NORMAL, DEGRADED and HALTED.
fn table() -> Vec<[&'static str; 4]> {
    let (_, after) = SPEC
        .split_once("| Action | NORMAL | DEGRADED, in scope | HALTED |\n|---|---|---|---|\n")
        .unwrap();
    let rows = after.split("\n\n").next().unwrap().lines();
    rows.map(|row| {
        let row = row.strip_prefix("| ").unwrap().strip_suffix(" |").unwrap();
        row.split(" | ").collect::<Vec<_>>().try_into().unwrap()
    })
    .collect()
}

/// What a cell says of the state alone. "The same" repeats the cell before it.
fn is_allowed(cell: &str, before: Option<bool>) -> bool {
    if cell.starts_with("The same") {
        return before.unwrap();
    }
    let is_allowed = cell.starts_with("Allowed") || cell.starts_with("Owner, re-authenticated");
    assert!(
        is_allowed || cell.starts_with("Refused") || cell == "—",
        "{cell}"
    );
    is_allowed
}

#[test]
fn t_a_005_each_cell_of_the_table_of_16_7_is_what_the_controller_permits() {
    let temp = Temp::new("table");
    let normal = temp.start();
    normal.modes.ready();
    let temps = ["kill-switch", "not-ready", "halted", "halted-and-more"].map(Temp::new);
    let [engaged, not_ready, halted, more] = temps.each_ref().map(Temp::start);
    engaged.modes.ready();
    accepted(engaged.engage(1), 1);
    halted.modes.ready();
    accepted(more.engage(1), 1);
    for run in [&halted, &more] {
        run.modes.halt(HaltCause::LedgerUnbalancedEntries);
        run.modes.healthy(HaltCause::LedgerUnbalancedEntries);
    }

    let table = table();
    assert_eq!(table.len(), ROWS.len());
    for ([name, in_normal, in_degraded, in_halted], (begins, action)) in table.iter().zip(ROWS) {
        assert!(name.starts_with(begins), "{name}: {begins}");
        let expected = is_allowed(in_normal, None);
        let found = normal.modes.permits(*action);
        assert_eq!(found.is_ok(), expected, "{name} in NORMAL");

        let expected = is_allowed(in_degraded, Some(expected));
        for (run, code) in [
            (&engaged, ReasonCode::KillSwitch),
            (&not_ready, ReasonCode::PlatformNotReady),
        ] {
            assert_eq!(run.state(), "DEGRADED");
            let found = run.modes.permits(*action).map_err(|why| why.code);
            let refusal = match action {
                // It has nothing to end.
                Action::Resume => ReasonCode::UnknownId,
                _ => code,
            };
            let expected = if expected { Ok(()) } else { Err(refusal) };
            assert_eq!(found, expected, "{name} in DEGRADED");
        }

        let expected = is_allowed(in_halted, Some(expected));
        for run in [&halted, &more] {
            assert_eq!(run.state(), "HALTED");
            let found = run.modes.permits(*action);
            assert_eq!(
                found,
                match expected {
                    true => Ok(()),
                    false => Err(run.modes.lock().halted()),
                },
                "{name} in HALTED"
            );
        }
    }
    // The row "Config apply" names its one exception.
    let config = table.iter().find(|row| row[0] == "Config apply").unwrap();
    assert_eq!(config[3], "Refused, except turning Dry Run ON");
    for run in [&normal, &engaged, &not_ready, &halted, &more] {
        assert_eq!(run.modes.permits(Action::TurnDryRunOn), Ok(()));
        accepted(run.dry_run(7, LIVE, true, false), 7);
    }
    // While a cause is there not even the owner's Resume ends it.
    more.modes.halt(HaltCause::DatabaseIntegrity);
    let found = more.modes.permits(Action::Resume).unwrap_err();
    assert_eq!(found.code, ReasonCode::HaltConditionUnhealthy);
}

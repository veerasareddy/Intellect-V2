//! The table "Permitted actions" of 16 §7 against `permits`, every cell of it.

use super::blocks::over_capital;
use super::*;
use api::envelope::ShownReason;
use intellect_core::contract::ContractId;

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
    (
        "The owner takes a position over, USER_MANAGED",
        Action::TakeOver,
    ),
    (
        "Every other policy of a position, a hand-back included",
        Action::OtherPolicy,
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

const SPX: &str = "SPXW:SPX:20270310:5900:C";
const SPY: &str = "SPY:SPY:20270310:590:C";
const QQQ: &str = "QQQ:QQQ:20270310:500:C";

fn on(contract: &str) -> ContractId {
    contract.parse().unwrap()
}

/// SPX with this feed, SPY and QQQ live.
fn spx_is(feed: FeedQuality) -> [(InstrumentId, FeedQuality); 3] {
    let mut fed = feeds(FeedQuality::Live);
    fed[0].1 = feed;
    fed
}

#[derive(Clone, Copy, Debug)]
enum Column {
    Normal,
    Degraded,
    Halted,
}

/// T-SAF-001: the cell of this row and column against `permits_on`, for the action on SPX. DEGRADED
/// is tried in each scope that can hold it: its instrument, by a feed of SPX that is STALE, and the
/// platform, by committed risk above the risk capital (`RISK_COMMITTED_OVER_CAPITAL`) and by the
/// kill switch. The block of SPX leaves an action on SPY as it is in NORMAL, except
/// in the rows that every block refuses.
fn cell(action: Action, column: Column) {
    let table = table();
    let row = ROWS.iter().position(|(_, it)| *it == action).unwrap();
    let ([name, in_normal, in_degraded, in_halted], (begins, _)) = (table[row], ROWS[row]);
    assert!(name.starts_with(begins), "{name}: {begins}");
    let normal = is_allowed(in_normal, None);
    let degraded = is_allowed(in_degraded, Some(normal));
    let halted = is_allowed(in_halted, Some(degraded));
    let temp = Temp::new(&format!("cell-{action:?}-{column:?}"));
    let run = temp.start();
    run.modes.ready();
    // Outside HALTED a Resume has nothing to end.
    let expect = |is_allowed: bool, code| match action {
        _ if is_allowed => Ok(()),
        Action::Resume => Err(ReasonCode::UnknownId),
        _ => Err(code),
    };
    let found = |contract| run.modes.permits_on(action, &on(contract));
    let found = |contract| found(contract).map_err(|why| why.code);
    match column {
        Column::Normal => {
            assert_eq!(run.state(), "NORMAL");
            let expected = expect(normal, ReasonCode::UnknownId);
            assert_eq!(found(SPX), expected, "{name} in NORMAL");
        }
        Column::Degraded => {
            run.modes.feeds(spx_is(FeedQuality::Stale));
            assert_eq!(run.state(), "DEGRADED");
            let expected = expect(degraded, ReasonCode::FeedStale);
            assert_eq!(found(SPX), expected, "{name} on SPX, its feed STALE");
            let everywhere = [Action::GoLive, Action::InstallUpdate, Action::Resume];
            let is_everywhere = everywhere.contains(&action);
            let outside = expect(degraded || !is_everywhere, ReasonCode::FeedStale);
            assert_eq!(found(SPY), outside, "{name} on SPY");
            run.modes.feeds(feeds(FeedQuality::Live));
            run.modes.over_capital(Some(over_capital()));
            assert_eq!(run.state(), "DEGRADED");
            let expected = expect(degraded, ReasonCode::RiskCommittedOverCapital);
            assert_eq!(
                found(SPY),
                expected,
                "{name} while committed risk is over capital"
            );
            run.modes.over_capital(None);
            accepted(run.engage(1), 1);
            let expected = expect(degraded, ReasonCode::KillSwitch);
            assert_eq!(found(SPY), expected, "{name} while the kill switch is on");
        }
        Column::Halted => {
            run.modes.halt(HaltCause::LedgerUnbalancedEntries);
            run.modes.healthy(HaltCause::LedgerUnbalancedEntries);
            assert_eq!(run.state(), "HALTED");
            let halted_by = run.modes.lock().halted();
            let expected = if halted { Ok(()) } else { Err(halted_by) };
            let judged = run.modes.permits_on(action, &on(SPX));
            assert_eq!(judged, expected, "{name} in HALTED");
        }
    }
}

/// One test for each cell of the table, by the action of its row (T-SAF-001).
macro_rules! cells {
    ($($action:ident $row:ident,)+) => {
        /// The rows in the order of the table.
        const CELLS: &[Action] = &[$(Action::$action),+];
        $(mod $row {
            use super::*;
            #[test]
            fn t_saf_001_in_normal() {
                cell(Action::$action, Column::Normal);
            }
            #[test]
            fn t_saf_001_in_degraded_in_scope() {
                cell(Action::$action, Column::Degraded);
            }
            #[test]
            fn t_saf_001_in_halted() {
                cell(Action::$action, Column::Halted);
            }
        })+
    };
}

cells! {
    AutomatedEntry automated_entry,
    ManualEntry manual_entry,
    AddToEntry modify_that_adds_exposure,
    ReduceEntry modify_that_reduces_exposure,
    CancelEntry cancel_of_an_entry_order,
    RiskReducingExit risk_reducing_exit,
    Protection protection_placement_and_repair,
    ProtectiveExit shield_window_and_ladder_exits,
    CancelEngineSell owners_cancel_of_a_sell_the_engine_sent,
    CancelSellAboveLong cancel_of_a_sell_above_the_long,
    Flatten flatten_and_limit_exit,
    CancelClosingBuy cancel_of_the_owners_buy_that_closes_a_short,
    TakeOver the_owner_takes_a_position_over,
    OtherPolicy every_other_policy_assignment_and_owners_word,
    ConfigApply config_apply,
    StudioStart studio_apply_and_resume,
    StudioOther every_other_studio_command,
    EngageKillSwitch engaging_the_kill_switch,
    ReleaseKillSwitch releasing_the_kill_switch,
    PlannedStop planned_stop,
    SignIn sign_in_and_sign_out,
    AcknowledgeAlert acknowledging_an_alert,
    LoadSession loading_a_session,
    ApproveStrategy strategy_live_approval,
    WealthCommand wealth_command,
    GoLive go_live,
    InstallUpdate update_install,
    Resume resume_from_halted,
}

#[test]
fn t_saf_001_each_row_of_the_table_has_a_test_for_each_cell() {
    let rows: Vec<Action> = ROWS.iter().map(|(_, action)| *action).collect();
    assert_eq!(CELLS, rows.as_slice());
    assert_eq!(table().len(), CELLS.len());
}

/// T-SAF-003, the block of a feed (16 §7, 19 §4): a feed of SPX that is STALE or DOWN blocks the
/// entries on SPX with `FEED_STALE` and none on SPY or QQQ, and the safety topic names its scope.
/// What reduces risk on SPX goes on. Only a live feed ends the block, never the time.
#[test]
fn t_saf_003_a_feed_that_is_not_live_blocks_the_entries_on_its_instrument_and_no_others() {
    let temp = Temp::new("feed");
    let run = temp.start();
    run.modes.ready();
    let normal = json!({"state": "NORMAL", "blocks": [], "halt": null});
    assert_eq!(run.safety(), normal);
    let entries = [
        Action::AutomatedEntry,
        Action::ManualEntry,
        Action::AddToEntry,
    ];
    let reducing = [
        Action::ReduceEntry,
        Action::CancelEntry,
        Action::RiskReducingExit,
        Action::Protection,
        Action::ProtectiveExit,
        Action::Flatten,
    ];
    for feed in [FeedQuality::Stale, FeedQuality::Down] {
        run.modes.feeds(spx_is(feed));
        let evidence = [
            ("instrument", text("SPX")),
            ("feed", text(&feed.to_string())),
        ];
        let reason = Reason::new(ReasonCode::FeedStale, evidence);
        assert!(reason.fits_schema());
        let shown = to_value(ShownReason::from(reason.clone())).unwrap();
        let mut block = json!({"scope": "INSTRUMENT", "key": "SPX", "reason_code": "FEED_STALE"});
        block["message"] = shown["message"].clone();
        let blocked = json!({"state": "DEGRADED", "blocks": [block], "halt": null});
        assert_eq!(run.safety(), blocked, "{feed}");
        for action in entries {
            let refused = run.modes.permits_on(action, &on(SPX));
            assert_eq!(refused, Err(reason.clone()), "{action:?} {feed}");
            for other in [SPY, QQQ] {
                assert_eq!(run.modes.permits_on(action, &on(other)), Ok(()), "{other}");
            }
            // Without a contract only the blocks of the platform count.
            assert_eq!(run.modes.permits(action), Ok(()), "{action:?} {feed}");
        }
        for action in reducing {
            assert_eq!(run.modes.permits_on(action, &on(SPX)), Ok(()), "{action:?}");
        }
        let hour = 3_600_000_000_000;
        run.clock.set(TsNs(NOW + hour), MonoNs(5 + hour));
        assert_eq!(run.safety(), blocked, "{feed}");
    }
    run.modes.feeds(feeds(FeedQuality::Live));
    assert_eq!(run.safety(), normal);
    // A snapshot that does not name an instrument has no feed of it.
    run.modes.feeds([(InstrumentId::Spx, FeedQuality::Live)]);
    let safety = run.safety();
    let blocks = safety["blocks"].as_array().unwrap();
    let keys = blocks.iter().map(|it| &it["key"]);
    assert_eq!(keys.collect::<Vec<_>>(), [&json!("SPY"), &json!("QQQ")]);
    // VIX is only read, so its feed blocks nothing.
    let vix = (InstrumentId::Vix, FeedQuality::Down);
    let fed = feeds(FeedQuality::Live).into_iter().chain([vix]);
    run.modes.feeds(fed);
    assert_eq!(run.safety(), normal);
}
/// A snapshot that changes no feed publishes nothing, on no topic of the modes. One that changes a
/// feed tells the safety topic once, and the mode topic not at all.
#[test]
fn t_saf_003_only_a_change_of_a_feed_is_published() {
    let temp = Temp::new("feed-published");
    let run = temp.start();
    run.modes.ready();
    let mode = run.modes.subscribe(&Topic::Mode).unwrap();
    let safety = run.modes.subscribe(&Topic::Safety).unwrap();
    message(&mode.messages);
    let first = message(&safety.messages);
    let seq = first["seq"].as_u64().unwrap();
    for _ in 0..3 {
        run.modes.feeds(feeds(FeedQuality::Live));
    }
    assert!(mode.messages.try_recv().is_err());
    assert!(safety.messages.try_recv().is_err());
    for _ in 0..3 {
        run.modes.feeds(spx_is(FeedQuality::Stale));
    }
    let told = message(&safety.messages);
    assert_eq!(
        (&told["kind"], &told["seq"]),
        (&json!("delta"), &json!(seq + 1))
    );
    assert_eq!(told["data"], run.safety());
    assert!(safety.messages.try_recv().is_err());
    assert!(mode.messages.try_recv().is_err());
}

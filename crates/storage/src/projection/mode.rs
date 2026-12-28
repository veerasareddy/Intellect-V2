//! The table `mode_state`: what the ModeController holds, in one row (10 §3a, 16 §1).

use intellect_core::event::ModeChanged;
use intellect_core::time::TsNs;
use intellect_core::trading_types::HaltCause;
use rusqlite::{Params, Transaction, params};

pub(super) fn change(tx: &Transaction, ts_ns: TsNs, change: &ModeChanged) -> rusqlite::Result<()> {
    match change {
        ModeChanged::StartSafe => set(tx, "live_dry_run = 1, live_manual_route = 'SIM'", []),
        ModeChanged::GoLive { manual_route } => {
            let values = [manual_route.to_string()];
            set(tx, "live_dry_run = 0, live_manual_route = ?1", values)
        }
        ModeChanged::NoPaperAccount => set(tx, "paper_dry_run = 1, paper_manual_route = 'SIM'", []),
        ModeChanged::DryRun { environment, on } => {
            set(tx, &format!("{environment}_dry_run = ?1"), [on])
        }
        ModeChanged::ManualRoute { environment, route } => {
            let column = format!("{environment}_manual_route = ?1");
            set(tx, &column, [route.to_string()])
        }
        ModeChanged::Environment(environment) => {
            set(tx, "environment = ?1", [environment.to_string()])
        }
        ModeChanged::KillSwitch { engaged } => set(tx, "kill_switch = ?1", [engaged]),
        // Behind what halted the platform before it.
        ModeChanged::Halted(cause) => halted(tx, ts_ns, *cause),
        // A log that SQLite cannot read whole sets the latch (10 §4, ADR-0056).
        ModeChanged::LogSetAside { .. } => halted(tx, ts_ns, HaltCause::DatabaseIntegrity),
        ModeChanged::Resume => set(tx, "halt_causes_json = NULL", []),
        // How a run ended changes no mode.
        ModeChanged::PlannedStop { .. } | ModeChanged::UnplannedStopFound { .. } => Ok(()),
    }
}

fn halted(tx: &Transaction, ts_ns: TsNs, cause: HaltCause) -> rusqlite::Result<()> {
    let added = "halt_causes_json = json_insert(coalesce(halt_causes_json, '[]'), '$[#]', \
                 json_object('cause', ?1, 'ts_ns', ?2))";
    set(tx, added, params![cause.to_string(), ts_ns.0])
}
fn set(tx: &Transaction, columns: &str, values: impl Params) -> rusqlite::Result<()> {
    tx.execute("INSERT OR IGNORE INTO mode_state (id) VALUES (1)", [])?;
    tx.execute(&format!("UPDATE mode_state SET {columns}"), values)?;
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::projection::testing::Db;
    use intellect_core::enums::Environment;
    use intellect_core::event::Event;
    use intellect_core::trading_types::ManualRoute;

    pub fn examples() -> Vec<Event> {
        let halted = ModeChanged::Halted(HaltCause::DatabaseIntegrity);
        [ModeChanged::StartSafe, halted]
            .map(Event::ModeChanged)
            .into()
    }

    #[test]
    fn t_a_007_each_change_of_a_mode_sets_its_own_columns_and_no_other() {
        let mut db = Db::new();
        let dry_run = |environment, on| ModeChanged::DryRun { environment, on };
        let route = |environment, route| ModeChanged::ManualRoute { environment, route };
        let stopped = ModeChanged::PlannedStop {
            positions: vec![],
            orders: vec![],
        };
        let not_stopped = ModeChanged::UnplannedStopFound {
            last_record: TsNs(5),
        };
        // The end of a run is no mode, so there is still no row.
        for change in [&stopped, &not_stopped] {
            db.apply(Event::ModeChanged(change.clone())).unwrap();
            assert_eq!(db.rows("mode_state"), [""; 0]);
        }
        let (paper, live) = (Environment::Paper, Environment::Live);
        let (account, sim) = (ManualRoute::Account, ManualRoute::Sim);
        for (change, row) in [
            // The columns: the id; the environment; Dry Run of paper and live; the route of paper
            // and live; the kill switch; the causes of the halt.
            (
                ModeChanged::Environment(live),
                "1 'live' NULL NULL NULL NULL NULL NULL",
            ),
            (
                ModeChanged::StartSafe,
                "1 'live' NULL 1 NULL 'SIM' NULL NULL",
            ),
            (
                ModeChanged::GoLive {
                    manual_route: account,
                },
                "1 'live' NULL 0 NULL 'ACCOUNT' NULL NULL",
            ),
            (
                ModeChanged::NoPaperAccount,
                "1 'live' 1 0 'SIM' 'ACCOUNT' NULL NULL",
            ),
            (
                dry_run(paper, false),
                "1 'live' 0 0 'SIM' 'ACCOUNT' NULL NULL",
            ),
            (
                dry_run(live, true),
                "1 'live' 0 1 'SIM' 'ACCOUNT' NULL NULL",
            ),
            (
                route(paper, account),
                "1 'live' 0 1 'ACCOUNT' 'ACCOUNT' NULL NULL",
            ),
            (route(live, sim), "1 'live' 0 1 'ACCOUNT' 'SIM' NULL NULL"),
            (
                ModeChanged::KillSwitch { engaged: true },
                "1 'live' 0 1 'ACCOUNT' 'SIM' 1 NULL",
            ),
            (
                ModeChanged::Halted(HaltCause::DatabaseIntegrity),
                r#"1 'live' 0 1 'ACCOUNT' 'SIM' 1 '[{"cause":"database_integrity","ts_ns":120}]'"#,
            ),
            (
                ModeChanged::KillSwitch { engaged: false },
                r#"1 'live' 0 1 'ACCOUNT' 'SIM' 0 '[{"cause":"database_integrity","ts_ns":120}]'"#,
            ),
            (
                stopped,
                r#"1 'live' 0 1 'ACCOUNT' 'SIM' 0 '[{"cause":"database_integrity","ts_ns":120}]'"#,
            ),
            (
                not_stopped,
                r#"1 'live' 0 1 'ACCOUNT' 'SIM' 0 '[{"cause":"database_integrity","ts_ns":120}]'"#,
            ),
            (
                ModeChanged::Environment(paper),
                r#"1 'paper' 0 1 'ACCOUNT' 'SIM' 0 '[{"cause":"database_integrity","ts_ns":120}]'"#,
            ),
            // The record of a log that was put aside is the latch too (10 §4, ADR-0056).
            (
                ModeChanged::LogSetAside { file: None },
                r#"1 'paper' 0 1 'ACCOUNT' 'SIM' 0 '[{"cause":"database_integrity","ts_ns":120},{"cause":"database_integrity","ts_ns":170}]'"#,
            ),
            (ModeChanged::Resume, "1 'paper' 0 1 'ACCOUNT' 'SIM' 0 NULL"),
            (
                ModeChanged::LogSetAside {
                    file: Some("intellect-log_set-aside_x".to_owned()),
                },
                r#"1 'paper' 0 1 'ACCOUNT' 'SIM' 0 '[{"cause":"database_integrity","ts_ns":190}]'"#,
            ),
        ] {
            db.apply(Event::ModeChanged(change.clone())).unwrap();
            assert_eq!(db.rows("mode_state"), [row], "{change:?}");
        }
    }

    /// 08 §Platform mode: a further cause is added to the latch. The owner sees all of them before
    /// the Resume that ends them.
    #[test]
    fn t_a_007_every_cause_of_a_halt_stays_in_its_order_with_its_time_until_the_resume() {
        let mut db = Db::new();
        let causes = |db: &Db| -> Option<String> {
            let sql = "SELECT halt_causes_json FROM mode_state";
            db.db.query_row(sql, [], |row| row.get(0)).unwrap()
        };
        let mut halt = |cause| {
            db.apply(Event::ModeChanged(ModeChanged::Halted(cause)))
                .unwrap();
            causes(&db).unwrap()
        };
        let first = r#"{"cause":"journal_append_failures","ts_ns":10}"#;
        let second = r#"{"cause":"database_integrity","ts_ns":20}"#;
        // The same invariant again is one more entry: the record says that it fired.
        let third = r#"{"cause":"journal_append_failures","ts_ns":30}"#;
        assert_eq!(halt(HaltCause::JournalAppendFailures), format!("[{first}]"));
        assert_eq!(
            halt(HaltCause::DatabaseIntegrity),
            format!("[{first},{second}]")
        );
        assert_eq!(
            halt(HaltCause::JournalAppendFailures),
            format!("[{first},{second},{third}]")
        );
        db.apply(Event::ModeChanged(ModeChanged::Resume)).unwrap();
        assert_eq!(causes(&db), None);
        let again = ModeChanged::Halted(HaltCause::EngineHeartbeatAge);
        db.apply(Event::ModeChanged(again)).unwrap();
        let again = r#"[{"cause":"engine_heartbeat_age","ts_ns":50}]"#;
        assert_eq!(causes(&db).as_deref(), Some(again));
    }

    /// The assertions of the table on what the engine writes itself.
    #[test]
    fn there_is_one_row_with_known_values_and_a_halt_has_a_cause() {
        let db = Db::new().db;
        db.execute("INSERT INTO mode_state (id) VALUES (1)", [])
            .unwrap();
        for columns in [
            "id = 2",
            "environment = 'sim'",
            "paper_dry_run = 2",
            "live_dry_run = 2",
            "paper_manual_route = 'NONE'",
            "live_manual_route = 'NONE'",
            "kill_switch = 2",
            "halt_causes_json = '[]'",
        ] {
            let sql = format!("UPDATE mode_state SET {columns}");
            let error = db.execute(&sql, []).unwrap_err().to_string();
            assert!(error.starts_with("CHECK constraint failed"), "{error}");
        }
    }
}

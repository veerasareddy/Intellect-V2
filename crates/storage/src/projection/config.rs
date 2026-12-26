//! The configuration tables: `config_versions`, `config_audit` and `config_effective` (10 §3a).

use intellect_core::event::{ConfigChange, ConfigFieldsActivated, ConfigVersionApplied, WaitsFor};
use intellect_core::time::TsNs;
use rusqlite::{Error, Transaction, ffi, params};

/// `ts_ns` is the time of the version's record.
pub(super) fn apply_version(
    tx: &Transaction,
    ts_ns: TsNs,
    applied: &ConfigVersionApplied,
) -> rusqlite::Result<()> {
    let number = applied.number;
    let sql = "SELECT coalesce(max(version), 0) FROM config_versions";
    let latest: u64 = tx.query_row(sql, [], |row| row.get(0))?;
    // The highest number is the latest version, so a lower one would never be in force.
    if number != latest + 1 {
        let message = format!("configuration version {number} does not follow {latest}");
        return Err(contradiction(message));
    }
    let hash = applied.version().hash;
    let cause = applied.cause.to_string();
    tx.execute(
        "INSERT INTO config_versions VALUES (?1, lower(hex(?2)), ?3, ?4, ?5)",
        params![number, hash, applied.body, cause, ts_ns.0],
    )?;
    for change in &applied.changes {
        audit(tx, number, ts_ns, change)?;
        apply_change(tx, number, change)?;
    }
    Ok(())
}

fn audit(
    tx: &Transaction,
    number: u64,
    ts_ns: TsNs,
    change: &ConfigChange,
) -> rusqlite::Result<()> {
    let values = params![
        number,
        change.field,
        change.old,
        change.new,
        ts_ns.0,
        change.reason,
        condition(change.waits_for),
        change.old_was_waiting,
    ];
    let sql = "INSERT INTO config_audit VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)";
    tx.execute(sql, values)?;
    Ok(())
}

/// Rule 1 of 10 §3a.
fn apply_change(tx: &Transaction, number: u64, change: &ConfigChange) -> rusqlite::Result<()> {
    let field = &change.field;
    let sql = "SELECT EXISTS (SELECT 1 FROM config_effective WHERE field = ?1)";
    let waited: bool = tx.query_row(sql, [field], |row| row.get(0))?;
    // Otherwise the engine and the table do not have the same value in force.
    if waited != change.old_was_waiting {
        return Err(contradiction(format!(
            "configuration version {number} and config_effective disagree on whether the old \
             value of {field} was waiting"
        )));
    }
    if let Some(waits_for) = condition(change.waits_for) {
        // A row that is there keeps its value in force.
        let sql = "INSERT INTO config_effective VALUES (?1, ?2, ?3, ?4, ?5) \
                   ON CONFLICT (field) DO UPDATE SET waiting = excluded.waiting, \
                   version = excluded.version, waits_for = excluded.waits_for";
        tx.execute(
            sql,
            params![field, change.old, change.new, number, waits_for],
        )?;
    } else {
        tx.execute("DELETE FROM config_effective WHERE field = ?1", [field])?;
    }
    Ok(())
}

/// The text of the tables, `None` when nothing waits.
fn condition(waits_for: WaitsFor) -> Option<&'static str> {
    match waits_for {
        WaitsFor::Nothing => None,
        WaitsFor::NextFlat => Some("NEXT_FLAT"),
        WaitsFor::Restart => Some("RESTART"),
    }
}

/// Rule 2 of 10 §3a: what waited is in force, so its row goes.
pub(super) fn activate(
    tx: &Transaction,
    activated: &ConfigFieldsActivated,
) -> rusqlite::Result<()> {
    for (field, version) in &activated.fields {
        let sql = "DELETE FROM config_effective WHERE field = ?1 AND version = ?2";
        if tx.execute(sql, params![field, version])? == 0 {
            return Err(contradiction(format!(
                "{field} has no value of configuration version {version} that waits"
            )));
        }
    }
    Ok(())
}

/// The record contradicts the tables, so the engine built it wrongly. It fails the commit like a
/// constraint of a table (10 §3).
fn contradiction(message: String) -> Error {
    Error::SqliteFailure(ffi::Error::new(ffi::SQLITE_CONSTRAINT), Some(message))
}

#[cfg(test)]
mod tests {
    use crate::projection::project;
    use intellect_core::event::{
        ConfigCause, ConfigChange, ConfigFieldsActivated, ConfigVersionApplied, Event, Record,
        Stream, WaitsFor,
    };
    use intellect_core::id::{EventId, IdempotencyKey};
    use intellect_core::time::{MonoNs, TsNs};
    use rusqlite::types::Value;
    use rusqlite::{Connection, ErrorCode};

    fn database() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        let schema = include_str!("../../migrations/main/0001_journal_and_config.sql");
        db.execute_batch(schema).unwrap();
        db
    }

    /// The record of version `number`. Its time is ten times the number.
    fn record(number: u64, changes: Vec<ConfigChange>) -> Record {
        let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000 + u128::from(number);
        Record {
            event_id: EventId::from_bytes(id.to_be_bytes()).unwrap(),
            stream: Stream::Config,
            ts_ns: TsNs(i64::try_from(number).unwrap() * 10),
            mono_ns: MonoNs(-5),
            causation_id: None,
            correlation_id: None,
            idempotency_key: IdempotencyKey::from_bytes([9; 32]),
            event: Event::ConfigVersionApplied(ConfigVersionApplied {
                number,
                body: format!(r#"{{"backups.keep":{}}}"#, 13 + number),
                cause: match number {
                    1 => ConfigCause::Defaults,
                    _ => ConfigCause::OwnerEdit,
                },
                changes,
            }),
        }
    }

    fn line(field: &str, [old, new]: [&str; 2], waits_for: WaitsFor) -> ConfigChange {
        ConfigChange {
            field: field.to_owned(),
            old: old.to_owned(),
            new: new.to_owned(),
            reason: None,
            waits_for,
            old_was_waiting: false,
        }
    }

    /// The same line, whose old value was still waiting.
    fn after_waiting(line: ConfigChange) -> ConfigChange {
        ConfigChange {
            old_was_waiting: true,
            ..line
        }
    }

    /// Applies the record in a transaction of its own. An error rolls it back, as in the writer.
    /// Every refusal is that of a constraint, whether SQLite or the projection finds it.
    fn apply(db: &mut Connection, record: &Record) -> Result<(), String> {
        let tx = db.transaction().unwrap();
        if let Err(error) = project(&tx, record) {
            let constraint = Some(ErrorCode::ConstraintViolation);
            assert_eq!(error.sqlite_error_code(), constraint);
            return Err(error.to_string());
        }
        tx.commit().unwrap();
        Ok(())
    }

    /// Every row in the order of its key, a text in quotes.
    fn rows(db: &Connection, table: &str) -> Vec<String> {
        let sql = format!("SELECT * FROM {table} ORDER BY 1, 2");
        let mut query = db.prepare(&sql).unwrap();
        let columns = query.column_count();
        let rows = query.query_map([], |row| {
            let text = |column| {
                Ok(match row.get(column)? {
                    Value::Null => "NULL".to_owned(),
                    Value::Integer(value) => value.to_string(),
                    Value::Text(value) => format!("'{value}'"),
                    other => format!("{other:?}"),
                })
            };
            let fields: rusqlite::Result<Vec<String>> = (0..columns).map(text).collect();
            Ok(fields?.join(" "))
        });
        rows.unwrap().map(Result::unwrap).collect()
    }

    fn tables(db: &Connection) -> [Vec<String>; 3] {
        ["config_versions", "config_audit", "config_effective"].map(|table| rows(db, table))
    }

    const NONE: [&str; 0] = [];

    #[test]
    fn a_version_is_one_row_and_each_of_its_change_lines_is_one_audit_row() {
        let mut db = database();
        apply(&mut db, &record(1, Vec::new())).unwrap();
        let keep = ConfigChange {
            reason: Some("why".to_owned()),
            ..line("backups.keep", ["14", "15"], WaitsFor::Nothing)
        };
        let window = line("window", ["20", "30"], WaitsFor::NextFlat);
        let port = line("port", ["1", "2"], WaitsFor::Restart);
        apply(&mut db, &record(2, vec![window, port, keep])).unwrap();
        let window = line("window", ["30", "40"], WaitsFor::Restart);
        apply(&mut db, &record(3, vec![after_waiting(window)])).unwrap();

        // Computed outside this program.
        let hashes = [
            "e54282c7a313e017ee84b6fe4bc702f0fac6fc8775a8ea26a37bf06d9718924c",
            "6547b9d35408c9df916aa2c3d86f1605550eea469d902c89b065e4ce1050a273",
            "940ed993f13f7da5d60e614306e582272ea7fc30686fd2c50e1ab3651e9db091",
        ];
        let versions = [
            format!(r#"1 '{}' '{{"backups.keep":14}}' 'DEFAULTS' 10"#, hashes[0]),
            format!(
                r#"2 '{}' '{{"backups.keep":15}}' 'OWNER_EDIT' 20"#,
                hashes[1]
            ),
            format!(
                r#"3 '{}' '{{"backups.keep":16}}' 'OWNER_EDIT' 30"#,
                hashes[2]
            ),
        ];
        assert_eq!(rows(&db, "config_versions"), versions);
        let audit = [
            "2 'backups.keep' '14' '15' 20 'why' NULL 0",
            "2 'port' '1' '2' 20 NULL 'RESTART' 0",
            "2 'window' '20' '30' 20 NULL 'NEXT_FLAT' 0",
            "3 'window' '30' '40' 30 NULL 'RESTART' 1",
        ];
        assert_eq!(rows(&db, "config_audit"), audit);
    }

    #[test]
    fn a_waiting_value_has_a_row_until_a_line_that_does_not_wait() {
        let mut db = database();
        apply(&mut db, &record(1, Vec::new())).unwrap();
        // `port` waits beside it all the time and is never touched.
        let port = "'port' '1' '2' 2 'RESTART'";
        let lines = vec![
            line("port", ["1", "2"], WaitsFor::Restart),
            line("window", ["20", "30"], WaitsFor::NextFlat),
        ];
        apply(&mut db, &record(2, lines)).unwrap();
        let first = "'window' '20' '30' 2 'NEXT_FLAT'";
        assert_eq!(rows(&db, "config_effective"), [port, first]);

        // The value in force stays, everything else is the later line's.
        let later = after_waiting(line("window", ["30", "40"], WaitsFor::Restart));
        apply(&mut db, &record(3, vec![later])).unwrap();
        let replaced = "'window' '20' '40' 3 'RESTART'";
        assert_eq!(rows(&db, "config_effective"), [port, replaced]);

        let back = after_waiting(line("window", ["40", "20"], WaitsFor::Nothing));
        apply(&mut db, &record(4, vec![back])).unwrap();
        assert_eq!(rows(&db, "config_effective"), [port]);
    }

    #[test]
    fn a_change_of_backups_keep_leaves_nothing_waiting() {
        let mut db = database();
        apply(&mut db, &record(1, Vec::new())).unwrap();
        let keep = line("backups.keep", ["14", "15"], WaitsFor::Nothing);
        apply(&mut db, &record(2, vec![keep])).unwrap();
        assert_eq!(rows(&db, "config_audit").len(), 1);
        assert_eq!(rows(&db, "config_effective"), NONE);
    }

    /// 10 §3a, rule 2. The row goes, and the version that holds the value stays the current one.
    #[test]
    fn a_waiting_value_that_took_effect_has_no_row_and_the_same_record_twice_is_an_error() {
        let mut db = database();
        apply(&mut db, &record(1, Vec::new())).unwrap();
        let lines = ["port", "window", "zone"];
        let lines = lines.map(|field| line(field, ["1", "2"], WaitsFor::NextFlat));
        apply(&mut db, &record(2, lines.to_vec())).unwrap();
        let later = after_waiting(line("window", ["2", "3"], WaitsFor::Restart));
        apply(&mut db, &record(3, vec![later])).unwrap();
        let activated = |fields: &[(&str, u64)]| {
            let fields = fields.iter();
            let fields = fields.map(|(field, version)| ((*field).to_owned(), *version));
            Record {
                event: Event::ConfigFieldsActivated(ConfigFieldsActivated {
                    fields: fields.collect(),
                }),
                ..record(4, Vec::new())
            }
        };
        let [versions, audit, waiting] = tables(&db);
        // The value of version 2 was replaced while it waited, and `other` never waited.
        for (field, version) in [("window", 2), ("other", 3)] {
            let wrong = activated(&[("port", 2), (field, version)]);
            let message =
                format!("{field} has no value of configuration version {version} that waits");
            assert_eq!(apply(&mut db, &wrong), Err(message));
            let before = [versions.clone(), audit.clone(), waiting.clone()];
            assert_eq!(tables(&db), before);
        }
        let took_effect = activated(&[("port", 2), ("window", 3)]);
        apply(&mut db, &took_effect).unwrap();
        let rest = vec!["'zone' '1' '2' 2 'NEXT_FLAT'".to_owned()];
        assert_eq!(tables(&db), [versions, audit, rest]);
        let message = "port has no value of configuration version 2 that waits";
        assert_eq!(apply(&mut db, &took_effect).unwrap_err(), message);
    }

    #[test]
    fn version_numbers_rise_by_one_and_the_same_record_twice_leaves_one_row() {
        let mut db = database();
        let refused = |db: &mut Connection, number, latest| {
            let before = tables(db);
            let error = apply(db, &record(number, Vec::new())).unwrap_err();
            let message = format!("configuration version {number} does not follow {latest}");
            assert_eq!(error, message);
            assert_eq!(tables(db), before);
        };
        for number in [0, 2] {
            refused(&mut db, number, 0);
        }
        for latest in 1..=3 {
            apply(&mut db, &record(latest, Vec::new())).unwrap();
            for number in [latest - 1, latest, latest + 2] {
                refused(&mut db, number, latest);
            }
        }
        assert_eq!(rows(&db, "config_versions").len(), 3);
    }

    #[test]
    fn a_line_that_disagrees_with_the_table_on_what_waited_is_an_error() {
        let mut db = database();
        apply(&mut db, &record(1, Vec::new())).unwrap();
        let waits = line("waits", ["1", "2"], WaitsFor::NextFlat);
        apply(&mut db, &record(2, vec![waits])).unwrap();
        let before = tables(&db);
        for waits_for in [WaitsFor::Nothing, WaitsFor::NextFlat, WaitsFor::Restart] {
            for wrong in [
                line("waits", ["2", "3"], waits_for),
                after_waiting(line("in-force", ["2", "3"], waits_for)),
            ] {
                let message = format!(
                    "configuration version 3 and config_effective disagree on whether the old \
                     value of {} was waiting",
                    wrong.field
                );
                // The good line before it is rolled back too.
                let good = line("good", ["1", "2"], WaitsFor::NextFlat);
                let result = apply(&mut db, &record(3, vec![good, wrong]));
                assert_eq!(result, Err(message));
                assert_eq!(tables(&db), before);
            }
        }
    }

    #[test]
    fn a_version_with_two_lines_for_one_field_is_an_error() {
        let mut db = database();
        let keep = || line("backups.keep", ["14", "15"], WaitsFor::Nothing);
        let error = apply(&mut db, &record(1, vec![keep(), keep()])).unwrap_err();
        let message = "UNIQUE constraint failed: config_audit.version, config_audit.field";
        assert_eq!(error, message);
        assert_eq!(tables(&db), [const { Vec::<String>::new() }; 3]);
    }
}

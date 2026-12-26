//! The table `owner_profile`: the owner of this install, in one row (10 §3a, 21 §5). No hash and no
//! secret is in a record, so none can come into the table.

use super::contradiction;
use intellect_core::event::OwnerProfileChanged;
use intellect_core::id::canonical_text;
use intellect_core::time::TsNs;
use rusqlite::{Transaction, params};

/// Migration 0003 does the same for the records that earlier builds wrote.
pub(super) fn change(
    tx: &Transaction,
    ts_ns: TsNs,
    change: &OwnerProfileChanged,
) -> rusqlite::Result<()> {
    let at = ts_ns.0;
    let changed = match change {
        OwnerProfileChanged::Created { install_id } => {
            let install_id = canonical_text(install_id.as_bytes());
            let sql = "INSERT INTO owner_profile VALUES (1, ?1, ?2, ?2, NULL, 0, 1)";
            tx.execute(sql, params![install_id, at])?
        }
        OwnerProfileChanged::PasswordChanged => {
            tx.execute("UPDATE owner_profile SET password_ts_ns = ?1", [at])?
        }
        // The code is used up, and none is in force until the owner confirms a new one.
        OwnerProfileChanged::Recovered => tx.execute(
            "UPDATE owner_profile SET password_ts_ns = ?1, recovery_code_ts_ns = NULL",
            [at],
        )?,
        OwnerProfileChanged::RecoveryCodeConfirmed => {
            tx.execute("UPDATE owner_profile SET recovery_code_ts_ns = ?1", [at])?
        }
        OwnerProfileChanged::SetupLeft { show_again } => tx.execute(
            "UPDATE owner_profile SET first_run_ended = 1, setup_list_shown = ?1",
            [show_again],
        )?,
        OwnerProfileChanged::FirstRunEnded => {
            tx.execute("UPDATE owner_profile SET first_run_ended = 1", [])?
        }
    };
    if changed == 0 {
        let message = "the sign-in of an owner changed who was never created";
        return Err(contradiction(message.to_owned()));
    }
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use crate::projection::testing::{Db, id, rows};
    use intellect_core::event::{Event, OwnerProfileChanged, Stream};
    use intellect_core::id::InstallId;
    use rusqlite::{Connection, params};

    fn created(number: u64) -> OwnerProfileChanged {
        let install_id = InstallId::from_bytes(id(number)).unwrap();
        OwnerProfileChanged::Created { install_id }
    }

    pub fn examples() -> Vec<Event> {
        [created(99), OwnerProfileChanged::RecoveryCodeConfirmed]
            .map(Event::OwnerProfileChanged)
            .into()
    }

    const NAME: &str = "1 '019b76da-a87b-7f5a-875c-000000000063' 10";

    #[test]
    fn each_change_of_the_sign_in_sets_its_own_columns_and_no_other() {
        let mut db = Db::new();
        for (change, more) in [
            // The columns: when the password and the recovery code were set, whether the first run
            // has ended and whether the list is shown.
            (created(99), "10 NULL 0 1"),
            (OwnerProfileChanged::RecoveryCodeConfirmed, "10 20 0 1"),
            (OwnerProfileChanged::PasswordChanged, "30 20 0 1"),
            (OwnerProfileChanged::FirstRunEnded, "30 20 1 1"),
            (OwnerProfileChanged::Recovered, "50 NULL 1 1"),
            (
                OwnerProfileChanged::SetupLeft { show_again: false },
                "50 NULL 1 0",
            ),
            (OwnerProfileChanged::FirstRunEnded, "50 NULL 1 0"),
            (
                OwnerProfileChanged::SetupLeft { show_again: true },
                "50 NULL 1 1",
            ),
            (OwnerProfileChanged::RecoveryCodeConfirmed, "50 90 1 1"),
        ] {
            db.apply(Event::OwnerProfileChanged(change)).unwrap();
            let expected = format!("{NAME} {more}");
            assert_eq!(db.rows("owner_profile"), [expected], "{change:?}");
        }
    }

    #[test]
    fn leaving_the_list_ends_the_first_run_by_itself() {
        let mut db = Db::new();
        db.apply(Event::OwnerProfileChanged(created(99))).unwrap();
        let left = OwnerProfileChanged::SetupLeft { show_again: false };
        db.apply(Event::OwnerProfileChanged(left)).unwrap();
        assert_eq!(db.rows("owner_profile"), [format!("{NAME} 10 NULL 1 0")]);
    }

    #[test]
    fn there_is_one_owner_and_nothing_changes_before_they_are_created() {
        let mut db = Db::new();
        for change in [
            OwnerProfileChanged::PasswordChanged,
            OwnerProfileChanged::Recovered,
            OwnerProfileChanged::RecoveryCodeConfirmed,
            OwnerProfileChanged::SetupLeft { show_again: true },
            OwnerProfileChanged::FirstRunEnded,
        ] {
            let message = db.refused(Event::OwnerProfileChanged(change), &["owner_profile"]);
            let expected = "the sign-in of an owner changed who was never created";
            assert_eq!(message, expected);
        }
        db.apply(Event::OwnerProfileChanged(created(99))).unwrap();
        let second = Event::OwnerProfileChanged(created(98));
        let message = db.refused(second, &["owner_profile"]);
        assert_eq!(message, "UNIQUE constraint failed: owner_profile.id");
    }

    /// The statement of migration 0003 that fills the table from the records of earlier builds.
    fn fill(db: &Connection) {
        let sql = include_str!("../../migrations/main/0003_decisions_definitions_and_state.sql");
        let (_, statement) = sql.split_once("INSERT INTO owner_profile").unwrap();
        db.execute_batch(&format!(
            "DELETE FROM owner_profile; INSERT INTO owner_profile {statement}"
        ))
        .unwrap();
    }

    /// The assertions of the table on what the engine writes itself.
    #[test]
    fn there_is_one_row_of_one_owner_with_known_values() {
        let db = Db::new().db;
        let row = |id, created_at: Option<i64>, ended, shown| {
            let sql = "INSERT INTO owner_profile VALUES (?1, 'x', ?2, 5, NULL, ?3, ?4)";
            db.execute(sql, params![id, created_at, ended, shown])
                .map_err(|error| error.to_string())
        };
        for (refused, message) in [
            (row(2, Some(5), 0, 1), "CHECK"),
            (row(1, None, 0, 1), "NOT NULL"),
            (row(1, Some(5), 2, 1), "CHECK"),
            (row(1, Some(5), 0, 2), "CHECK"),
        ] {
            let message = format!("{message} constraint failed: ");
            let refused = refused.unwrap_err();
            assert!(refused.starts_with(&message), "{refused}");
        }
        assert_eq!(row(1, Some(5), 0, 1), Ok(1));
    }

    /// After each of all short rows of changes, while the clock of the computer falls back with each
    /// record. So the check that follows an update, which rebuilds the tables, finds what the
    /// migration wrote.
    #[test]
    fn t_rel_012_the_migration_fills_the_table_as_the_projection_does() {
        let empty = Db::new();
        fill(&empty.db);
        assert_eq!(empty.rows("owner_profile"), [""; 0]);

        let changes = [
            OwnerProfileChanged::PasswordChanged,
            OwnerProfileChanged::Recovered,
            OwnerProfileChanged::RecoveryCodeConfirmed,
            OwnerProfileChanged::SetupLeft { show_again: false },
            OwnerProfileChanged::SetupLeft { show_again: true },
            OwnerProfileChanged::FirstRunEnded,
        ];
        let apply = |db: &mut Db, change| {
            let mut record = db.next(Event::OwnerProfileChanged(change));
            record.ts_ns.0 = 1_000 - record.ts_ns.0;
            // A record counts by its type alone.
            if db.seq == 2 {
                record.stream = Stream::Config;
            }
            db.apply_record(record).unwrap();
        };
        for number in 0..6_usize.pow(3) {
            let mut db = Db::new();
            apply(&mut db, created(99));
            for place in 0..=3 {
                let projected = rows(&db.db, "owner_profile");
                fill(&db.db);
                assert_eq!(rows(&db.db, "owner_profile"), projected, "{number} {place}");
                apply(&mut db, changes[number / 6_usize.pow(place) % 6]);
            }
        }
    }
}

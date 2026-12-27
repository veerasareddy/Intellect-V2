//! What the tests of the projections share: an empty database of this build in memory. A record goes
//! into it as in the journal writer.

pub mod trading;

use super::project;
use crate::journal::insert;
use crate::open::MAIN;
use intellect_core::event::{Event, Record, Stream};
use intellect_core::id::{CommandId, EventId, IdempotencyKey};
use intellect_core::time::{MonoNs, TsNs};
use rusqlite::types::Value;
use rusqlite::{Connection, ErrorCode};
use rusqlite_migration::Migrations;

const FIRST_ID: u128 = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000;

/// The id that ends in this number.
pub fn id(number: u64) -> [u8; 16] {
    (FIRST_ID + u128::from(number)).to_be_bytes()
}

/// Its time is ten times its `seq`, its command has the id 1000 and its `seq`, and it names the one
/// trade of the tests.
pub fn record(seq: u64, event: Event) -> Record {
    Record {
        event_id: EventId::from_bytes(id(seq)).unwrap(),
        stream: Stream::System,
        ts_ns: TsNs(i64::try_from(seq).unwrap() * 10),
        mono_ns: MonoNs(-5),
        causation_id: Some(CommandId::from_bytes(id(1_000 + seq)).unwrap().into()),
        correlation_id: Some(trading::trade_id().into()),
        idempotency_key: IdempotencyKey::from_bytes([9; 32]),
        event,
    }
}

/// Events that leave a row in every table but those of the settings and of the installed build.
pub fn examples() -> Vec<Event> {
    [
        super::alerts::tests::examples(),
        super::decisions::tests::examples(),
        super::definitions::tests::examples(),
        super::mode::tests::examples(),
        super::owner::tests::examples(),
        trading::examples(),
    ]
    .concat()
}

/// Of an approved signal, of one that came to no strike, and of an order of the owner.
pub fn decisions() -> Vec<Event> {
    super::decisions::tests::examples()
}

pub fn steps_of_a_scanner() -> Vec<Event> {
    super::definitions::tests::steps_of_a_scanner()
}

pub struct Db {
    pub db: Connection,
    /// The `seq` of the last record.
    pub seq: u64,
}

impl Db {
    pub fn new() -> Self {
        let mut db = Connection::open_in_memory().unwrap();
        let migrations = Migrations::from_slice(&MAIN);
        migrations.to_latest(&mut db).unwrap();
        db.pragma_update(None, "foreign_keys", 1).unwrap();
        db.pragma_update(None, "recursive_triggers", 1).unwrap();
        Self { db, seq: 0 }
    }

    /// With the decision 3 as its first record.
    pub fn with_decision() -> Self {
        let mut db = Self::new();
        let decision = super::decisions::tests::examples().swap_remove(0);
        db.apply(decision).unwrap();
        db
    }

    /// The event as the next record.
    pub fn next(&self, event: Event) -> Record {
        record(self.seq + 1, event)
    }

    pub fn apply(&mut self, event: Event) -> Result<(), String> {
        self.apply_record(self.next(event))
    }

    /// Stores the next record. An error rolls back everything, as in the writer. Every refusal is
    /// that of a constraint, whether SQLite or the projection finds it.
    pub fn apply_record(&mut self, record: Record) -> Result<(), String> {
        let seq = self.seq + 1;
        let tx = self.db.transaction().unwrap();
        insert(&tx, seq, &record).unwrap();
        if let Err(error) = project(&tx, &record) {
            let constraint = Some(ErrorCode::ConstraintViolation);
            assert_eq!(error.sqlite_error_code(), constraint, "{error}");
            return Err(error.to_string());
        }
        tx.commit().unwrap();
        self.seq = seq;
        Ok(())
    }

    /// Applies a record that contradicts the tables, and checks that nothing changed.
    pub fn refused(&mut self, event: Event, tables: &[&str]) -> String {
        let all = |db: &Self| {
            tables
                .iter()
                .map(|table| db.rows(table))
                .collect::<Vec<_>>()
        };
        let before = all(self);
        let message = self.apply(event).unwrap_err();
        assert_eq!(all(self), before);
        message
    }

    /// Every row in the order of its key, a text in quotes. Without the columns of migration 0006,
    /// which are the last ones: the tests of `facts` read those.
    pub fn rows(&self, table: &str) -> Vec<String> {
        let facts = include_str!("../../migrations/main/0006_facts_of_orders_and_trades.sql");
        let of_facts = facts
            .matches(&format!("ALTER TABLE {table} ADD COLUMN"))
            .count();
        let sql = "SELECT group_concat(name, ', ') FROM (SELECT name FROM pragma_table_info(?1) \
                   LIMIT (SELECT count(*) - ?2 FROM pragma_table_info(?1)))";
        let of_facts = i64::try_from(of_facts).unwrap();
        let columns = self.db.query_row(sql, (table, of_facts), |row| row.get(0));
        let columns: String = columns.unwrap();
        texts(
            &self.db,
            &format!("SELECT {columns} FROM {table} ORDER BY 1, 2"),
        )
    }

    /// The rows, where an id of `id` is `#` and its last two digits.
    pub fn short(&self, table: &str) -> Vec<String> {
        let prefix = "019b76da-a87b-7f5a-875c-0000000000";
        let rows = self.rows(table).into_iter();
        rows.map(|row| row.replace(prefix, "#")).collect()
    }
}

pub fn rows(db: &Connection, table: &str) -> Vec<String> {
    texts(db, &format!("SELECT * FROM {table} ORDER BY 1, 2"))
}

fn texts(db: &Connection, sql: &str) -> Vec<String> {
    let mut query = db.prepare(sql).unwrap();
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

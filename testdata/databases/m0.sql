-- The `intellect.db` that the app of M0 leaves, commit 220931e, as SQL statements. A test builds the
-- file from them (`storage::sql_for_tests`), because no database is committed. It stands for the data
-- folders that exist, so it is never changed: every later build must open it and keep its settings
-- (REQ-REL-012).
--
-- It has schema version 1 and four versions of the settings: "Backups kept" 14, then 9, 21 and 30.
--
-- How it was made, on 2026-12-25: the engine of commit 027be84, whose `crates/`, `desktop/` and
-- `Cargo.lock` are those of 220931e, started on an empty folder and got three pairs of
-- `config.save_draft` and `config.apply`. All values are invented: the ids come from
-- `SeededIds::new(1)`, the ids and keys of the commands are counted up, and the clock stands at
-- 2026-12-24 15:00:00 UTC. The statements are the `.dump` of `sqlite3`. The three `PRAGMA` lines
-- before them are what a dump leaves out.

PRAGMA journal_mode = wal;
PRAGMA user_version = 1;
PRAGMA application_id = 0;

BEGIN TRANSACTION;
CREATE TABLE journal (
  seq INTEGER PRIMARY KEY,                  -- assigned by the engine; each row is the last seq + 1
  event_id BLOB NOT NULL UNIQUE,
  stream TEXT NOT NULL, stream_seq INTEGER NOT NULL,
  type INTEGER NOT NULL, schema_version INTEGER NOT NULL,
  ts_ns INTEGER NOT NULL, mono_ns INTEGER NOT NULL,
  causation_id BLOB, correlation_id BLOB, idempotency_key BLOB NOT NULL,
  payload BLOB NOT NULL, crc32c INTEGER NOT NULL,
  UNIQUE (stream, stream_seq));
INSERT INTO journal VALUES(1,x'01a2a890ed8079b3a6434fed64a3272e','config',1,1,1,1798124400000000000,0,NULL,NULL,x'81281c46f0d5ea0b1926bef69bec1fb7300eba954a93b99abbff79444df245dc',x'01137b226261636b7570732e6b656570223a31347d0000',1964019237);
INSERT INTO journal VALUES(2,x'01a2a890ed807559b78d0005eb63ed64','config',2,1,1,1798124400000000000,0,x'019b76daa87b7f5a875c000000000002',NULL,x'0000000000000000000000000000000000000000000000000000000000000002',x'02127b226261636b7570732e6b656570223a397d01010c6261636b7570732e6b6565700231340139000000',3458957181);
INSERT INTO journal VALUES(3,x'01a2a890ed8078c8b3f4943851e905ec','config',3,1,1,1798124400000000000,0,x'019b76daa87b7f5a875c000000000004',NULL,x'0000000000000000000000000000000000000000000000000000000000000004',x'03137b226261636b7570732e6b656570223a32317d01010c6261636b7570732e6b6565700139023231000000',2179670199);
INSERT INTO journal VALUES(4,x'01a2a890ed8074c2b203304ced856760','config',4,1,1,1798124400000000000,0,x'019b76daa87b7f5a875c000000000006',NULL,x'0000000000000000000000000000000000000000000000000000000000000006',x'04137b226261636b7570732e6b656570223a33307d01010c6261636b7570732e6b656570023231023330000000',976422289);
CREATE TABLE config_versions (
  version INTEGER PRIMARY KEY,
  hash TEXT NOT NULL,               -- the SHA-256 of body, in lower-case hexadecimal
  body TEXT NOT NULL,               -- the whole configuration, exactly the text that is hashed
  cause TEXT NOT NULL,              -- DEFAULTS, OWNER_EDIT; later causes are added when built
  ts_ns INTEGER NOT NULL);
INSERT INTO config_versions VALUES(1,'e54282c7a313e017ee84b6fe4bc702f0fac6fc8775a8ea26a37bf06d9718924c','{"backups.keep":14}','DEFAULTS',1798124400000000000);
INSERT INTO config_versions VALUES(2,'f5f7100ddcef82867fc936b8580c62e96346bbfbf1804d37a68c4e2d118d261e','{"backups.keep":9}','OWNER_EDIT',1798124400000000000);
INSERT INTO config_versions VALUES(3,'d24037a47822eecbcaf72cb4b1806e8d98f004ae2f50c0172e41f563fb742c93','{"backups.keep":21}','OWNER_EDIT',1798124400000000000);
INSERT INTO config_versions VALUES(4,'22319cfe4bbd1323c04d604673ae3fd461185b332b5da9c165e7f9f8b69be430','{"backups.keep":30}','OWNER_EDIT',1798124400000000000);
CREATE TABLE config_effective (
  field TEXT PRIMARY KEY,           -- the field id of the manifest, its items filled in (instrument.SPX.strike_window)
  in_force TEXT NOT NULL,           -- the value the engine uses, written as in a change line
  waiting TEXT NOT NULL,            -- the value that waits: the field's value in the latest version
  version INTEGER NOT NULL,         -- the version that set the waiting value (config_versions)
  waits_for TEXT NOT NULL CHECK (waits_for IN ('NEXT_FLAT','RESTART')));
CREATE TABLE config_audit (
  version INTEGER NOT NULL REFERENCES config_versions,
  field TEXT NOT NULL,
  old_value TEXT NOT NULL, new_value TEXT NOT NULL,
  ts_ns INTEGER NOT NULL,           -- the time of the version's record
  reason TEXT,
  waits_for TEXT CHECK (waits_for IN ('NEXT_FLAT','RESTART')),  -- NULL: nothing waits
  old_waiting INTEGER NOT NULL CHECK (old_waiting IN (0,1)),    -- 1: the old value was waiting
  PRIMARY KEY (version, field));
INSERT INTO config_audit VALUES(2,'backups.keep','14','9',1798124400000000000,NULL,NULL,0);
INSERT INTO config_audit VALUES(3,'backups.keep','9','21',1798124400000000000,NULL,NULL,0);
INSERT INTO config_audit VALUES(4,'backups.keep','21','30',1798124400000000000,NULL,NULL,0);
CREATE TRIGGER journal_no_update BEFORE UPDATE ON journal
  BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
CREATE TRIGGER journal_no_delete BEFORE DELETE ON journal
  BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
CREATE INDEX journal_correlation ON journal (correlation_id, seq);
CREATE INDEX journal_idempotency ON journal (idempotency_key);
COMMIT;

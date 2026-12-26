-- The `intellect.db` that a build of M1 with schema version 2 leaves, commit dd85967, as SQL
-- statements. A test builds the file from them (`storage::sql_for_tests`), because no database is
-- committed. It stands for the data folders that exist, so it is never changed: every later build
-- must open it, keep its settings and find its owner (REQ-REL-012).
--
-- Such a build wrote four kinds of records: that it is installed, the versions of the settings
-- ("Backups kept" 14, then 9 and 30), that the owner was created, and that the recovery code was
-- confirmed. For the last two it had no table.
--
-- How it was made, on 2026-12-25: a test started the engine of that commit on an empty folder, with
-- the name of its build and a secret store in memory. It sent `owner.create`, two pairs of
-- `config.save_draft` and `config.apply`, and `owner.confirm_recovery_code`, one minute after the
-- other. All values are invented: the ids come from `SeededIds::new(1)`, the ids and keys of the
-- commands are counted up, and the clock began at 2026-12-25 15:00:00 UTC. The statements are the
-- `.dump` of `sqlite3`. The three `PRAGMA` lines before them are what a dump leaves out.

PRAGMA journal_mode = wal;
PRAGMA user_version = 2;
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
INSERT INTO journal VALUES(1,x'01a2adb749807828898ceefc0a04e592','system',1,41,1,1798210800000000000,0,NULL,NULL,x'5188cbe9d9597d61f4a55de8a8229b3d76e69bc4314719b99eb60df658bd6d2e',x'000d322e302e302064643835393637',3849012551);
INSERT INTO journal VALUES(2,x'01a2adb7498071bcaf08c1da82491fca','config',1,1,1,1798210800000000000,0,NULL,NULL,x'81281c46f0d5ea0b1926bef69bec1fb7300eba954a93b99abbff79444df245dc',x'01137b226261636b7570732e6b656570223a31347d0000',3185970980);
INSERT INTO journal VALUES(3,x'01a2adb833e07305927d155b6f607771','system',2,2,1,1798210860000000000,60000000000,x'019b76daa87b7f5a875c000000000001',NULL,x'0000000000000000000000000000000000000000000000000000000000000001',x'0001a2adb833e07b278246d25e750a80c3',383331680);
INSERT INTO journal VALUES(4,x'01a2adba08a07981860891d815f72a9a','config',2,1,1,1798210980000000000,180000000000,x'019b76daa87b7f5a875c000000000003',NULL,x'0000000000000000000000000000000000000000000000000000000000000003',x'02127b226261636b7570732e6b656570223a397d01010c6261636b7570732e6b6565700231340139000000',626176648);
INSERT INTO journal VALUES(5,x'01a2adbbdd60734e88a7902906aac2b0','config',3,1,1,1798211100000000000,300000000000,x'019b76daa87b7f5a875c000000000005',NULL,x'0000000000000000000000000000000000000000000000000000000000000005',x'03137b226261636b7570732e6b656570223a33307d01010c6261636b7570732e6b6565700139023330000000',2026350709);
INSERT INTO journal VALUES(6,x'01a2adbcc7c07f769df242d291e8bfd4','system',3,2,1,1798211160000000000,360000000000,x'019b76daa87b7f5a875c000000000006',NULL,x'0000000000000000000000000000000000000000000000000000000000000006',x'03',888247750);
CREATE TABLE config_versions (
  version INTEGER PRIMARY KEY,
  hash TEXT NOT NULL,               -- the SHA-256 of body, in lower-case hexadecimal
  body TEXT NOT NULL,               -- the whole configuration, exactly the text that is hashed
  cause TEXT NOT NULL,              -- DEFAULTS, OWNER_EDIT; later causes are added when built
  ts_ns INTEGER NOT NULL);
INSERT INTO config_versions VALUES(1,'e54282c7a313e017ee84b6fe4bc702f0fac6fc8775a8ea26a37bf06d9718924c','{"backups.keep":14}','DEFAULTS',1798210800000000000);
INSERT INTO config_versions VALUES(2,'f5f7100ddcef82867fc936b8580c62e96346bbfbf1804d37a68c4e2d118d261e','{"backups.keep":9}','OWNER_EDIT',1798210980000000000);
INSERT INTO config_versions VALUES(3,'22319cfe4bbd1323c04d604673ae3fd461185b332b5da9c165e7f9f8b69be430','{"backups.keep":30}','OWNER_EDIT',1798211100000000000);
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
INSERT INTO config_audit VALUES(2,'backups.keep','14','9',1798210980000000000,NULL,NULL,0);
INSERT INTO config_audit VALUES(3,'backups.keep','9','30',1798211100000000000,NULL,NULL,0);
CREATE TABLE update_state (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  installed_build TEXT NOT NULL);
INSERT INTO update_state VALUES(1,'2.0.0 dd85967');
CREATE TRIGGER journal_no_update BEFORE UPDATE ON journal
  BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
CREATE TRIGGER journal_no_delete BEFORE DELETE ON journal
  BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
CREATE INDEX journal_correlation ON journal (correlation_id, seq);
CREATE INDEX journal_idempotency ON journal (idempotency_key);
COMMIT;

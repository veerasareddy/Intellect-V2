-- intellect.db, schema version 1: the journal (10 §2) and the configuration tables (10 §3a).
-- A released migration is never changed; a new one gets the next number (10 §10).

-- One row per domain event, in order. A row is never changed.
CREATE TABLE journal (
  seq INTEGER PRIMARY KEY,                  -- assigned by the engine; each row is the last seq + 1
  event_id BLOB NOT NULL UNIQUE,
  stream TEXT NOT NULL, stream_seq INTEGER NOT NULL,
  type INTEGER NOT NULL, schema_version INTEGER NOT NULL,
  ts_ns INTEGER NOT NULL, mono_ns INTEGER NOT NULL,
  causation_id BLOB, correlation_id BLOB, idempotency_key BLOB NOT NULL,
  payload BLOB NOT NULL, crc32c INTEGER NOT NULL,
  UNIQUE (stream, stream_seq));
CREATE INDEX journal_correlation ON journal (correlation_id, seq);
CREATE INDEX journal_idempotency ON journal (idempotency_key);
CREATE TRIGGER journal_no_update BEFORE UPDATE ON journal
  BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
CREATE TRIGGER journal_no_delete BEFORE DELETE ON journal
  BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;

-- One row per applied configuration version. A row is never updated (REQ-CFG-003).
CREATE TABLE config_versions (
  version INTEGER PRIMARY KEY,
  hash TEXT NOT NULL,               -- the SHA-256 of body, in lower-case hexadecimal
  body TEXT NOT NULL,               -- the whole configuration, exactly the text that is hashed
  cause TEXT NOT NULL,              -- DEFAULTS, OWNER_EDIT; later causes are added when built
  ts_ns INTEGER NOT NULL);          -- the time of the version's record

-- One row per field whose applied value is not yet in force. Empty when nothing waits.
CREATE TABLE config_effective (
  field TEXT PRIMARY KEY,           -- the field id of the manifest, its items filled in (instrument.SPX.strike_window)
  in_force TEXT NOT NULL,           -- the value the engine uses, written as in a change line
  waiting TEXT NOT NULL,            -- the value that waits: the field's value in the latest version
  version INTEGER NOT NULL,         -- the version that set the waiting value (config_versions)
  waits_for TEXT NOT NULL CHECK (waits_for IN ('NEXT_FLAT','RESTART')));

-- One row per change line of a version.
CREATE TABLE config_audit (
  version INTEGER NOT NULL REFERENCES config_versions,
  field TEXT NOT NULL,
  old_value TEXT NOT NULL, new_value TEXT NOT NULL,
  ts_ns INTEGER NOT NULL,           -- the time of the version's record
  reason TEXT,
  waits_for TEXT CHECK (waits_for IN ('NEXT_FLAT','RESTART')),  -- NULL: nothing waits
  old_waiting INTEGER NOT NULL CHECK (old_waiting IN (0,1)),    -- 1: the old value was waiting
  PRIMARY KEY (version, field));

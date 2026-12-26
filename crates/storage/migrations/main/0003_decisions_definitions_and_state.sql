-- intellect.db, schema version 3: the decisions, the definitions, the modes, the owner, the alerts
-- and the bars of a trade study (10 §3 to §3c).
-- A released migration is never changed; a new one gets the next number (10 §10).

-- gates_json holds the plan step too (30 §3a): plan, environment, week in use, milestone, stage capital,
-- what of it was in use, both quantities and which one decided, or the cause of an unknown stage, or
-- "plan not connected" or "no plan read".
CREATE TABLE decisions (
  decision_id TEXT PRIMARY KEY, ts_ns INTEGER NOT NULL, source TEXT NOT NULL,
  strategy_id TEXT, strategy_version INTEGER, scanner_id TEXT, scanner_version INTEGER, plan_epoch INTEGER,
  instrument TEXT NOT NULL,                -- also when no contract was chosen: decisions.list filters by it (19 §4, ADR-0053)
  contract_id TEXT, outcome TEXT NOT NULL, reason_code TEXT,
  gates_json TEXT NOT NULL, trace_json TEXT NOT NULL, book TEXT NOT NULL,
  strike_json TEXT);                       -- how the chosen strike stood at the signal (§2); NULL: no strike was chosen

-- The raw bars a trade study needs, kept so the study opens after market.db has dropped the bars (REQ-UI-054, §3c).
CREATE TABLE trade_windows (
  trade_id TEXT PRIMARY KEY REFERENCES trades, taken_ns INTEGER NOT NULL,
  instrument_bars BLOB NOT NULL,    -- 15 m raw bars of the instrument, in the form of §3c
  option_bars BLOB NOT NULL);       -- 2 m raw bars of the option contract, in the form of §3c

-- The alerts in the app, one row per alert and not per repeat (17 §1a). Built in M1. Never deleted.
CREATE TABLE alert_inbox (
  alert_id TEXT PRIMARY KEY,
  key TEXT NOT NULL,                -- the canonical key of 17 §8
  cause TEXT NOT NULL, scope TEXT NOT NULL,  -- with `key` they say when an alert is raised again and when it is another one
  severity TEXT NOT NULL, text TEXT NOT NULL,
  first_ts INTEGER NOT NULL, last_ts INTEGER NOT NULL, times INTEGER NOT NULL,
  last_event_id TEXT NOT NULL,      -- the event that raised it last
  closed_ts INTEGER, acknowledged_ts INTEGER);

-- One row per id, for ever. A row is never deleted; an id is never reused (REQ-STU-001).
CREATE TABLE definitions (
  id TEXT PRIMARY KEY, kind TEXT NOT NULL CHECK (kind IN ('SCANNER','STRATEGY')),
  origin TEXT NOT NULL CHECK (origin IN ('USER','TEMPLATE','IMPORT')),
  name TEXT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('DRAFT','ACTIVE','PAUSED','ARCHIVED')),
  pause_reason TEXT,
  current_version INTEGER NOT NULL, applied_version INTEGER,   -- applied_version stays set once ever applied
  created_ts INTEGER NOT NULL, state_ts INTEGER NOT NULL, state_seq INTEGER NOT NULL,
  archived_ts INTEGER);
-- Immutable definition bodies, one per version. Never updated, never deleted (REQ-STU-011).
CREATE TABLE definition_versions (
  id TEXT NOT NULL REFERENCES definitions, version INTEGER NOT NULL,
  body_json TEXT NOT NULL, body_hash TEXT NOT NULL, catalogue_version INTEGER NOT NULL,
  cause TEXT NOT NULL CHECK (cause IN ('OWNER_EDIT','ROLLBACK','RESTORE','IMPORT','TEMPLATE')),
  derived_from INTEGER, caused_by_command TEXT,    -- set on every system-made version
  config_version INTEGER, plan_epoch INTEGER, author TEXT NOT NULL, ts_ns INTEGER NOT NULL,
  PRIMARY KEY (id, version));
-- What each version points at. Rows are immutable and are kept for every version ever written,
-- including versions whose target has since been archived.
CREATE TABLE definition_refs (
  referrer_id TEXT NOT NULL, referrer_version INTEGER NOT NULL,
  target_kind TEXT NOT NULL CHECK (target_kind IN ('SCANNER','ALERT_ROUTE','INSTRUMENT')),
  target_id TEXT NOT NULL,
  PRIMARY KEY (referrer_id, referrer_version, target_kind, target_id));
CREATE INDEX definition_refs_target ON definition_refs (target_kind, target_id);
-- Applied plans, so a restart rebuilds exactly the plan that was effective. Every epoch is kept.
CREATE TABLE evaluation_plans (
  plan_epoch INTEGER PRIMARY KEY, config_version INTEGER NOT NULL,
  plan_hash TEXT NOT NULL, caused_by_command TEXT, ts_ns INTEGER NOT NULL);
CREATE TABLE plan_members (
  plan_epoch INTEGER NOT NULL REFERENCES evaluation_plans,
  id TEXT NOT NULL REFERENCES definitions, version INTEGER NOT NULL, paused INTEGER NOT NULL,
  PRIMARY KEY (plan_epoch, id));

CREATE TRIGGER definitions_no_delete BEFORE DELETE ON definitions
  BEGIN SELECT RAISE(ABORT, 'a definition is never deleted'); END;
CREATE TRIGGER definition_versions_no_update BEFORE UPDATE ON definition_versions
  BEGIN SELECT RAISE(ABORT, 'a definition version is never changed'); END;
CREATE TRIGGER definition_versions_no_delete BEFORE DELETE ON definition_versions
  BEGIN SELECT RAISE(ABORT, 'a definition version is never deleted'); END;
CREATE TRIGGER definition_refs_no_update BEFORE UPDATE ON definition_refs
  BEGIN SELECT RAISE(ABORT, 'a reference of a version is never changed'); END;
CREATE TRIGGER definition_refs_no_delete BEFORE DELETE ON definition_refs
  BEGIN SELECT RAISE(ABORT, 'a reference of a version is never deleted'); END;
CREATE TRIGGER evaluation_plans_no_update BEFORE UPDATE ON evaluation_plans
  BEGIN SELECT RAISE(ABORT, 'a plan is never changed'); END;
CREATE TRIGGER evaluation_plans_no_delete BEFORE DELETE ON evaluation_plans
  BEGIN SELECT RAISE(ABORT, 'a plan is never deleted'); END;
CREATE TRIGGER plan_members_no_update BEFORE UPDATE ON plan_members
  BEGIN SELECT RAISE(ABORT, 'a plan is never changed'); END;
CREATE TRIGGER plan_members_no_delete BEFORE DELETE ON plan_members
  BEGIN SELECT RAISE(ABORT, 'a plan is never deleted'); END;

-- The state that the ModeController holds (16 §1). One row, or none before the first record of it.
-- NULL: no record has said it. The mode of the platform itself is worked out and never stored.
CREATE TABLE mode_state (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  environment TEXT CHECK (environment IN ('paper','live')),
  paper_dry_run INTEGER CHECK (paper_dry_run IN (0,1)),
  live_dry_run INTEGER CHECK (live_dry_run IN (0,1)),
  paper_manual_route TEXT CHECK (paper_manual_route IN ('ACCOUNT','SIM')),
  live_manual_route TEXT CHECK (live_manual_route IN ('ACCOUNT','SIM')),
  kill_switch INTEGER CHECK (kill_switch IN (0,1)),   -- 1: engaged
  -- [{cause, ts_ns}] since the last Resume, in their order: the first one halted the platform, and
  -- each further one was added to it (08 §Platform mode). NULL: not HALTED.
  halt_causes_json TEXT CHECK (json_array_length(halt_causes_json) > 0));

-- The owner of this install (21 §5). One row, or none before the owner is created. It has no hash
-- and no secret, and does not say whether TOTP is on: only the OS keychain knows that.
CREATE TABLE owner_profile (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  install_id TEXT NOT NULL,
  created_ts_ns INTEGER NOT NULL,
  password_ts_ns INTEGER NOT NULL,  -- when it was last set
  recovery_code_ts_ns INTEGER,      -- when the code in force was confirmed; NULL: none is, or it was used
  first_run_ended INTEGER NOT NULL CHECK (first_run_ended IN (0,1)),
  setup_list_shown INTEGER NOT NULL CHECK (setup_list_shown IN (0,1)));

-- Earlier builds wrote records of the owner (type 2) and had no table for them. The first byte of a
-- payload is the change: 0 the owner was created, with the 16 bytes of the install id after it; 1 a
-- new password; 2 a new password with the recovery code; 3 the code was confirmed; 4 the set-up list
-- was left, with 1 after it when it is shown again; 5 the first run ended.
INSERT INTO owner_profile
WITH changes AS (
  SELECT seq, ts_ns, hex(payload) AS bytes, substr(hex(payload), 1, 2) AS change
  FROM journal WHERE type = 2)
SELECT 1,
  lower(concat_ws('-', substr(bytes, 3, 8), substr(bytes, 11, 4), substr(bytes, 15, 4),
    substr(bytes, 19, 4), substr(bytes, 23, 12))),
  ts_ns,
  (SELECT ts_ns FROM changes WHERE change IN ('00','01','02') ORDER BY seq DESC LIMIT 1),
  (SELECT iif(change = '03', ts_ns, NULL) FROM changes WHERE change IN ('02','03')
    ORDER BY seq DESC LIMIT 1),
  EXISTS (SELECT 1 FROM changes WHERE change IN ('04','05')),
  coalesce((SELECT bytes = '0401' FROM changes WHERE change = '04' ORDER BY seq DESC LIMIT 1), 1)
FROM changes WHERE change = '00';

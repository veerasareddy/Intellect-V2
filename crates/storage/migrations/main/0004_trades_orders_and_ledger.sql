-- intellect.db, schema version 4: the trades, the orders, what they hold, the ledger and the
-- receipts (10 §3). No build has written a record of them yet, so nothing is filled in here.
-- A released migration is never changed; a new one gets the next number (10 §10).

CREATE TABLE trades (
  trade_id TEXT PRIMARY KEY, book TEXT NOT NULL CHECK (book IN ('LIVE','PAPER','DRY')),
  venue TEXT NOT NULL, environment TEXT NOT NULL CHECK (environment IN ('paper','live')),
  account TEXT NOT NULL, continuation_of TEXT REFERENCES trades, origin TEXT NOT NULL, policy TEXT NOT NULL,
  strategy_id TEXT, strategy_version INTEGER, scanner_id TEXT, scanner_version INTEGER, plan_epoch INTEGER,
  decision_id TEXT, instrument TEXT NOT NULL, structure TEXT NOT NULL,
  state TEXT NOT NULL, shield TEXT, target_pct TEXT, config_version INTEGER NOT NULL,
  vix_at_entry TEXT,                       -- the VIX index at the entry decision, an exact decimal, copied from TradePlanned; NULL when the VIX had no live value then, or when the engine decided no entry (EXTERNAL)
  wealth_plan TEXT,                        -- the plan id fixed at entry (15 §4), copied from TradePlanned and never changed; NULL when the ticket chose none, or on a trade the engine did not open
  opened_ts INTEGER, closed_ts INTEGER, receipt_id TEXT, last_seq INTEGER NOT NULL);

CREATE TABLE orders (
  order_id TEXT PRIMARY KEY, trade_id TEXT NOT NULL REFERENCES trades,
  exposure_key TEXT, allocation_id TEXT REFERENCES allocations,   -- both NULL on a native combo order: it acts on every leg of its spread (spread_legs)
  role TEXT NOT NULL CHECK (role IN ('ENTRY','PROTECT','EXIT','LEG')),
  side TEXT NOT NULL, type TEXT NOT NULL, qty INTEGER NOT NULL, limit_px TEXT,
  state TEXT NOT NULL, filled_qty INTEGER NOT NULL DEFAULT 0,
  avg_px TEXT, created_ts INTEGER NOT NULL, updated_ts INTEGER NOT NULL,
  reject_reason TEXT,                      -- the engine's reason code for the rejection (05 §5); NULL on an order the venue did not reject
  reject_evidence_json TEXT,               -- the evidence of that reason code (05 §5), from which its text is built; NULL when reject_reason is NULL
  reject_venue_text TEXT,                  -- the venue's own words, as they arrived in OrderRejected; NULL when the venue sent none. A broker fact: no check
  wealth_plan TEXT,                        -- the trade's wealth plan, copied from OrderCreated: the plan this order's reservation counts for (30 §5); NULL when the trade has none
  CHECK ((exposure_key IS NULL) = (allocation_id IS NULL)));

-- The venue contract reference each order was sent with (VenueContractRef, 05 §1), copied from its
-- OrderCreated record: one row for a single-leg order, one per leg for a combo. This is the proof
-- of what was sent. contract_refs in market.db (§8) is only a cache of the current mapping.
CREATE TABLE order_contract_refs (
  order_id TEXT NOT NULL REFERENCES orders, contract_id TEXT NOT NULL,
  native_id TEXT NOT NULL, mapping_version INTEGER NOT NULL,
  PRIMARY KEY (order_id, contract_id));

-- NativeOrderIdentity (05 §1a), the part the engine allocates before submit. Journaled inside the
-- order's durable record; never derived by truncating order_id. Its constraints assert the
-- engine's own allocation.
CREATE TABLE native_order_ids (
  order_id TEXT PRIMARY KEY REFERENCES orders,
  venue TEXT NOT NULL, environment TEXT NOT NULL, account TEXT NOT NULL,
  connection TEXT NOT NULL,                 -- IBKR clientId; tastytrade: the API session
  native_order_id TEXT,                     -- IBKR int orderId from the journaled pool; NULL where the venue needs none (tastytrade)
  client_ref TEXT,                          -- IBKR orderRef token, unique per (venue, environment, account)
  UNIQUE (venue, environment, account, connection, native_order_id),
  UNIQUE (venue, environment, account, client_ref));

-- NativeOrderIdentity, the part the venue reports: its stable ids for the order, oldest first
-- (05 §1a native_host_ids). IBKR: one permId. tastytrade: its order id, then one more for every
-- replace. A broker fact: no foreign key, and no UNIQUE on the id.
CREATE TABLE native_host_ids (
  order_id TEXT NOT NULL, seq INTEGER NOT NULL,     -- seq 1 is the first id reported; the newest that can still work is the primary lookup key (05 §1a)
  venue TEXT NOT NULL, environment TEXT NOT NULL, account TEXT NOT NULL,
  native_host_id TEXT NOT NULL, reported_ts_ns INTEGER NOT NULL,
  PRIMARY KEY (order_id, seq));                     -- seq is assigned by the engine, in journal order
CREATE INDEX native_host_ids_lookup ON native_host_ids (venue, environment, account, native_host_id);

-- ExecKey (05 §1): native execution IDs are unique only within one broker account (R02).
-- A broker fact: no foreign key. The primary key is the key the engine deduplicates on before it
-- writes the record (REQ-ACC-001), so a repeated report never reaches this table. One exception
-- (ADR-0054): an execution that was recorded without an order comes a second time with its order (08
-- T-FSM-243). That record completes the row, whose two times stay those of the first one. A row that has
-- its order takes no second record.
CREATE TABLE executions (
  venue TEXT NOT NULL, environment TEXT NOT NULL, account TEXT NOT NULL,
  native_exec_id TEXT NOT NULL, correction_seq INTEGER NOT NULL DEFAULT 1,
  corrects_seq INTEGER,                     -- correction lineage: the correction_seq it replaces
  order_id TEXT,                            -- NULL: the execution matched no order the engine knows
  trade_id TEXT,                            -- the owning trade, or the EXTERNAL trade opened for it (REQ-A-023)
  native_contract TEXT NOT NULL,            -- the venue's own contract reference, as reported
  contract_id TEXT,                         -- NULL: the reference maps to no ContractId (delivered stock, 09 §5a)
  side TEXT NOT NULL, qty INTEGER NOT NULL,
  px TEXT,                                  -- NULL only for an outcome at expiry whose settlement price is not known yet (09 §5a)
  ts_ns INTEGER NOT NULL, venue_ts_ns INTEGER,
  PRIMARY KEY (venue, environment, account, native_exec_id, correction_seq));

CREATE TABLE lots (
  lot_id TEXT PRIMARY KEY, allocation_id TEXT NOT NULL REFERENCES allocations,
  trade_id TEXT NOT NULL,
  contract_id TEXT,                        -- NULL for a delivered stock lot (09 §5a); its key is the allocation's exposure_key
  open_exec_key TEXT NOT NULL,             -- ExecKey serialized; checked when the record is applied
  qty_open INTEGER NOT NULL,
  qty_remaining INTEGER NOT NULL,
  cost_px TEXT,                            -- NULL while the money of its execution cannot be booked (09 §3)
  opened_ts INTEGER NOT NULL);

-- Level 1: what the broker holds, per account and contract (aggregate, broker truth). A broker
-- fact: no foreign key. A position no trade owns is stored like any other.
CREATE TABLE broker_positions (
  exposure_key TEXT PRIMARY KEY,           -- venue:environment:account:ContractId (05 §1)
  venue TEXT NOT NULL, environment TEXT NOT NULL, account TEXT NOT NULL,
  native_contract TEXT NOT NULL,           -- the venue's own contract reference, as reported
  contract_id TEXT,                        -- NULL: the reference maps to no ContractId (delivered stock, 09 §5a)
  broker_qty INTEGER NOT NULL, broker_avg_cost TEXT,
  after_exec_seq INTEGER,                   -- journal seq of the last execution on the key when observed (REQ-PRT-017); NULL: no execution yet (ADR-0053)
  observed_ts INTEGER NOT NULL,
  source TEXT NOT NULL CHECK (source IN ('QUERY','STREAM')),   -- the adapter's own label, not a venue value
  reconciling INTEGER NOT NULL DEFAULT 0);

-- Level 2: each trade's (or spread leg's) share of an ExposureKey (Intellect truth).
CREATE TABLE allocations (
  allocation_id TEXT PRIMARY KEY, exposure_key TEXT NOT NULL, trade_id TEXT NOT NULL REFERENCES trades,
  leg_id TEXT, structure TEXT NOT NULL, policy TEXT NOT NULL,
  open_qty INTEGER NOT NULL,             -- Σ lots.qty_remaining, signed; already net of exits
  avg_cost TEXT, protection_state TEXT NOT NULL,
  required_qty INTEGER NOT NULL,         -- = open_qty for a protected long allocation, else 0
  working_qty INTEGER NOT NULL,          -- Σ remaining qty of this allocation's live protective orders
  executable_sell_qty INTEGER NOT NULL,  -- Σ remaining over DISTINCT native sells that can still fill (ADR-0012 §1)
  UNIQUE (exposure_key, trade_id, leg_id));

-- Quantity and risk held by live orders, so capacity and risk cannot be double-spent.
-- risk_amount is the order's risk reservation (REQ-RSK-005, 30 §5).
CREATE TABLE exposure_reservations (
  reservation_id TEXT PRIMARY KEY, allocation_id TEXT NOT NULL REFERENCES allocations,
  order_id TEXT NOT NULL REFERENCES orders, kind TEXT NOT NULL
    CHECK (kind IN ('ENTRY_BUY','PROTECT_SELL','EXIT_SELL','LEG')),
  qty INTEGER NOT NULL, risk_amount INTEGER NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('HELD','RELEASED')));

CREATE TABLE ledger_entries (
  entry_id TEXT PRIMARY KEY, event_id TEXT NOT NULL UNIQUE, book TEXT NOT NULL,
  venue TEXT NOT NULL, environment TEXT NOT NULL, account TEXT NOT NULL,
  currency TEXT NOT NULL DEFAULT 'USD' CHECK (currency = 'USD'),
  ts_ns INTEGER NOT NULL, kind TEXT NOT NULL, trade_id TEXT,
  exec_key TEXT);                          -- ExecKey serialized (05 §1). Set on every fill, fee, fee-estimate, correction and
                                           -- settlement entry (09 §2a); NULL only on a deposit or a withdrawal

CREATE TABLE ledger_lines (
  entry_id TEXT NOT NULL REFERENCES ledger_entries, line_no INTEGER NOT NULL,
  account_code TEXT NOT NULL, debit INTEGER NOT NULL DEFAULT 0, credit INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (entry_id, line_no), CHECK (debit >= 0 AND credit >= 0 AND (debit = 0 OR credit = 0)));

-- One row per revision; a row is never updated (REQ-ACC-005, 09 §4). Revision 0 is PROVISIONAL,
-- 1 is FINAL (or VOID), 2 and above are REVISED. A trade's current receipt is its highest revision.
CREATE TABLE receipts (
  receipt_id TEXT NOT NULL, revision INTEGER NOT NULL, trade_id TEXT NOT NULL,
  status TEXT NOT NULL, gross TEXT NOT NULL, fees TEXT NOT NULL,
  fees_estimated TEXT NOT NULL,            -- the part of fees that is an estimate after the fee timeout (09 §5); '0' when none
  net TEXT NOT NULL,
  currency TEXT NOT NULL DEFAULT 'USD' CHECK (currency = 'USD'),
  return_metric TEXT NOT NULL CHECK (return_metric IN ('RETURN_ON_PREMIUM','RETURN_ON_RISK')),
  return_pct TEXT, return_denominator TEXT NOT NULL, credit_captured_pct TEXT, hold_s INTEGER, payload BLOB NOT NULL,
  PRIMARY KEY (receipt_id, revision),
  CHECK ((revision = 0 AND status = 'PROVISIONAL') OR (revision = 1 AND status IN ('FINAL','VOID'))
      OR (revision >= 2 AND status = 'REVISED')));

CREATE TABLE shield_state (
  trade_id TEXT PRIMARY KEY, shield TEXT NOT NULL, time_stop_done_ts INTEGER, branch TEXT,
  profit_locked_ts INTEGER, soft_stop_done_ts INTEGER, extension_done_ts INTEGER,
  excursion_max TEXT, excursion_min TEXT);

-- Truth of what the config said when the trade was decided (REQ-CFG-009, REQ-CFG-010).
CREATE TABLE config_receipts (
  trade_id TEXT PRIMARY KEY REFERENCES trades, decision_id TEXT NOT NULL,
  config_version INTEGER NOT NULL, config_hash TEXT NOT NULL,
  resolved_json TEXT NOT NULL,      -- every setting that mattered, with the value in force at the entry decision and its source
  waiting_json TEXT NOT NULL,       -- [field id]: the fields whose value in config_version was still waiting then (18 §Activation)
  observed_json TEXT NOT NULL,      -- what each gate compared against it
  adjustments_json TEXT NOT NULL);  -- [{field, configured, applied, reason_code}]

-- The few records that say that the broker and the trades differ (31) or agree again (32). When the
-- broker names a contract for the first time, the last of them says if its position is reconciling.
CREATE INDEX journal_differences ON journal (seq) WHERE type IN (31, 32);

CREATE TRIGGER ledger_entries_no_update BEFORE UPDATE ON ledger_entries
  BEGIN SELECT RAISE(ABORT, 'a ledger entry is never changed'); END;
CREATE TRIGGER ledger_entries_no_delete BEFORE DELETE ON ledger_entries
  BEGIN SELECT RAISE(ABORT, 'a ledger entry is never deleted'); END;
CREATE TRIGGER ledger_lines_no_update BEFORE UPDATE ON ledger_lines
  BEGIN SELECT RAISE(ABORT, 'a ledger line is never changed'); END;
CREATE TRIGGER ledger_lines_no_delete BEFORE DELETE ON ledger_lines
  BEGIN SELECT RAISE(ABORT, 'a ledger line is never deleted'); END;
CREATE TRIGGER receipts_no_update BEFORE UPDATE ON receipts
  BEGIN SELECT RAISE(ABORT, 'a revision of a receipt is never changed'); END;
CREATE TRIGGER receipts_no_delete BEFORE DELETE ON receipts
  BEGIN SELECT RAISE(ABORT, 'a revision of a receipt is never deleted'); END;

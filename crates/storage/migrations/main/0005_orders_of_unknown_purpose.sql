-- intellect.db, schema version 5: an order whose purpose nobody knows (ADR-0057, 10 §3).
-- SQLite cannot change a CHECK, so both tables are built again with their rows. The tables that
-- refer to `orders` are left as they are: their rows are checked when this migration commits.
-- A released migration is never changed; a new one gets the next number (10 §10).

PRAGMA defer_foreign_keys = ON;

-- Not in temporary tables: after one, the same connection could not empty the write-ahead log.
CREATE TABLE orders_before AS SELECT * FROM orders;
CREATE TABLE reservations_before AS SELECT * FROM exposure_reservations;
DROP TABLE exposure_reservations;
DROP TABLE orders;

CREATE TABLE orders (
  order_id TEXT PRIMARY KEY, trade_id TEXT NOT NULL REFERENCES trades,
  exposure_key TEXT, allocation_id TEXT REFERENCES allocations,   -- both NULL on a native combo order: it acts on every leg of its spread (spread_legs)
  role TEXT NOT NULL CHECK (role IN ('ENTRY','PROTECT','EXIT','LEG','UNKNOWN')),   -- UNKNOWN: an imported order whose purpose nobody knows (ADR-0057)
  side TEXT NOT NULL, type TEXT NOT NULL, qty INTEGER NOT NULL, limit_px TEXT,
  state TEXT NOT NULL, filled_qty INTEGER NOT NULL DEFAULT 0,
  avg_px TEXT, created_ts INTEGER NOT NULL, updated_ts INTEGER NOT NULL,
  reject_reason TEXT,                      -- the engine's reason code for the rejection (05 §5); NULL on an order the venue did not reject
  reject_evidence_json TEXT,               -- the evidence of that reason code (05 §5), from which its text is built; NULL when reject_reason is NULL
  reject_venue_text TEXT,                  -- the venue's own words, as they arrived in OrderRejected; NULL when the venue sent none. A broker fact: no check
  wealth_plan TEXT,                        -- the trade's wealth plan, copied from OrderCreated: the plan this order's reservation counts for (30 §5); NULL when the trade has none
  CHECK ((exposure_key IS NULL) = (allocation_id IS NULL)));

-- Quantity and risk held by live orders, so capacity and risk cannot be double-spent.
-- risk_amount is the order's risk reservation (REQ-RSK-005, 30 §5).
CREATE TABLE exposure_reservations (
  reservation_id TEXT PRIMARY KEY, allocation_id TEXT NOT NULL REFERENCES allocations,
  order_id TEXT NOT NULL REFERENCES orders, kind TEXT NOT NULL
    CHECK (kind IN ('ENTRY_BUY','PROTECT_SELL','EXIT_SELL','LEG','UNKNOWN')),
  qty INTEGER NOT NULL, risk_amount INTEGER NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('HELD','RELEASED')));

INSERT INTO orders SELECT * FROM orders_before;
INSERT INTO exposure_reservations SELECT * FROM reservations_before;
DROP TABLE orders_before;
DROP TABLE reservations_before;

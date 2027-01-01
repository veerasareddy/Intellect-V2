-- intellect.db, schema version 7: an exit whose side is buy reserves as EXIT_BUY (ADR-0060, 10 §3).
-- SQLite cannot change a CHECK, so the table is built again with its rows. An exit that buys had the
-- word EXIT_SELL until now; it gets the one that a rebuild from the journal gives it (10 §10).
-- A released migration is never changed; a new one gets the next number (10 §10).
-- Not in a temporary table: after one, the same connection could not empty the write-ahead log.
CREATE TABLE reservations_before AS SELECT * FROM exposure_reservations;
DROP TABLE exposure_reservations;
-- Quantity and risk held by live orders, so capacity and risk cannot be double-spent.
-- risk_amount is the order's risk reservation (REQ-RSK-005, 30 §5).
CREATE TABLE exposure_reservations (
  reservation_id TEXT PRIMARY KEY, allocation_id TEXT NOT NULL REFERENCES allocations,
  order_id TEXT NOT NULL REFERENCES orders, kind TEXT NOT NULL
    CHECK (kind IN ('ENTRY_BUY','PROTECT_SELL','EXIT_SELL','EXIT_BUY','LEG','UNKNOWN')),   -- EXIT_BUY: an exit whose side is buy, such as the owner's buy that closes a short (13 §5c, ADR-0060)
  qty INTEGER NOT NULL, risk_amount INTEGER NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('HELD','RELEASED')));
INSERT INTO exposure_reservations
  SELECT r.reservation_id, r.allocation_id, r.order_id,
    CASE WHEN r.kind = 'EXIT_SELL' AND o.side = 'BUY' THEN 'EXIT_BUY' ELSE r.kind END,
    r.qty, r.risk_amount, r.state
  FROM reservations_before AS r JOIN orders AS o ON o.order_id = r.order_id ORDER BY r.rowid;
DROP TABLE reservations_before;

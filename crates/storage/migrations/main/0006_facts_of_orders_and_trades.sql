-- intellect.db, schema version 6: what the records of an order, a trade, an execution and a share say
-- and no column held (ADR-0054, ADR-0057, 10 §3). Each column is explained there.
-- A payload cannot be read in SQL, so the code of this migration fills the columns from the journal.
-- A released migration is never changed; a new one gets the next number (10 §10).

ALTER TABLE trades ADD COLUMN abandon_reason TEXT;
ALTER TABLE trades ADD COLUMN abandon_evidence_json TEXT;
ALTER TABLE trades ADD COLUMN adjustments_json TEXT;

ALTER TABLE orders ADD COLUMN mark TEXT;
ALTER TABLE orders ADD COLUMN not_sent_reason TEXT;
ALTER TABLE orders ADD COLUMN not_sent_evidence_json TEXT;
ALTER TABLE orders ADD COLUMN unknown_cause TEXT;
ALTER TABLE orders ADD COLUMN reject_class TEXT;
ALTER TABLE orders ADD COLUMN cancel_code TEXT;
ALTER TABLE orders ADD COLUMN cancel_text TEXT;
ALTER TABLE orders ADD COLUMN owner_reference TEXT;
ALTER TABLE orders ADD COLUMN owner_note TEXT;
ALTER TABLE orders ADD COLUMN acked_ts INTEGER;

ALTER TABLE order_contract_refs ADD COLUMN series_version INTEGER;

ALTER TABLE executions ADD COLUMN expiry_outcome TEXT;
ALTER TABLE executions ADD COLUMN settlement_px TEXT;
ALTER TABLE executions ADD COLUMN settlement_source TEXT;

ALTER TABLE allocations ADD COLUMN target_px TEXT;
ALTER TABLE allocations ADD COLUMN target_mark TEXT;
ALTER TABLE allocations ADD COLUMN stop_exit TEXT;
ALTER TABLE allocations ADD COLUMN flatten_stands INTEGER NOT NULL DEFAULT 0;
ALTER TABLE allocations ADD COLUMN limit_exit_px TEXT;
ALTER TABLE allocations ADD COLUMN wait_reason TEXT;
ALTER TABLE allocations ADD COLUMN wait_evidence_json TEXT;
ALTER TABLE allocations ADD COLUMN failed_order_id TEXT;
ALTER TABLE allocations ADD COLUMN next_try_ts INTEGER;

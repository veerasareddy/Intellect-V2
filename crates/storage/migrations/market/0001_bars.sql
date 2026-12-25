-- market.db, the bar cache (10 §8). Nothing in this file is truth: it is refilled from the provider.

-- One row per bar. A series is one contract (or underlying), one timeframe, one price basis and
-- one provider; bars of two bases or two providers are never merged (REQ-MD-004, REQ-MD-006, 11 §4).
CREATE TABLE bars (
  series_key TEXT NOT NULL,          -- ContractId for an option, InstrumentId for an underlying
  timeframe_s INTEGER NOT NULL,      -- 60, 120, 300, 600, 900, 1800, 3600, 86400
  price_basis TEXT NOT NULL CHECK (price_basis IN ('MID','TRADE','MARK')),
  provider TEXT NOT NULL CHECK (provider IN ('tastytrade','ibkr','synthetic')),
                                     -- synthetic: only in the scratch file of a run (33 §5)
  bar_ts_ns INTEGER NOT NULL,        -- the bar's open time
  open INTEGER NOT NULL, high INTEGER NOT NULL, low INTEGER NOT NULL, close INTEGER NOT NULL,
  volume INTEGER,
  origin INTEGER NOT NULL CHECK (origin IN (1,2,3)),   -- 1 snapshot, 2 vendor_hist, 3 live
  partial INTEGER NOT NULL DEFAULT 0 CHECK (partial IN (0,1)),
  PRIMARY KEY (series_key, timeframe_s, price_basis, provider, bar_ts_ns)) WITHOUT ROWID;

-- When each history run completed (REQ-MD-020). If the file is lost, the next start sees no run
-- and fills at once (REQ-MD-019).
CREATE TABLE history_runs (
  run_id INTEGER PRIMARY KEY, instrument TEXT NOT NULL, cause TEXT NOT NULL,
  provider TEXT NOT NULL, started_ts_ns INTEGER NOT NULL, completed_ts_ns INTEGER,
  contracts_planned INTEGER NOT NULL, contracts_complete INTEGER NOT NULL);

-- Cache of each venue's current native reference for a contract (05 §1). It is never the proof of
-- what was sent: the reference an order used is journaled in that order's OrderCreated record and
-- kept in order_contract_refs in intellect.db (§3). Deleting this table loses nothing.
CREATE TABLE contract_refs (
  venue TEXT NOT NULL, contract_id TEXT NOT NULL, native_id TEXT NOT NULL,
  mapping_version INTEGER NOT NULL, first_seen_ts_ns INTEGER NOT NULL, last_seen_ts_ns INTEGER NOT NULL,
  PRIMARY KEY (venue, contract_id, mapping_version));

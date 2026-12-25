-- recordings/<YYYYMMDD>/<INSTRUMENT>.db, schema version 1: what the feed sent on one session date (10 §9).
-- A released migration is never changed; a new one gets the next number (10 §10). A closed recording is
-- never migrated: every released version stays readable.

CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
  -- schema version, session date, instrument, provider (`synthetic` for an invented day), the 31 entry
  -- that allows the recording (none for an invented day), what the feed declared that it can supply,
  -- sampling rule, app version, samples lost
CREATE TABLE series (series_id INTEGER PRIMARY KEY, series_key TEXT NOT NULL UNIQUE);
  -- ContractId, or InstrumentId for the underlying and the VIX
CREATE TABLE feed_events (                                 -- the connection of the feed
  msg_no INTEGER PRIMARY KEY, recv_ts_ns INTEGER NOT NULL, feed_epoch INTEGER NOT NULL,
  event TEXT NOT NULL CHECK (event IN ('CONNECTED','DISCONNECTED','ALIVE','GAP')));    -- GAP: see below
CREATE TABLE chains (                                      -- what the provider lists for the session date
  msg_no INTEGER PRIMARY KEY, recv_ts_ns INTEGER NOT NULL, feed_epoch INTEGER NOT NULL, feed_seq INTEGER);
CREATE TABLE chain_contracts (
  msg_no INTEGER NOT NULL REFERENCES chains, series_id INTEGER NOT NULL REFERENCES series,
  PRIMARY KEY (msg_no, series_id)) WITHOUT ROWID;
CREATE TABLE quotes (                                      -- one row for each side that the message changed
  msg_no INTEGER NOT NULL, side TEXT NOT NULL CHECK (side IN ('BID','ASK')),
  series_id INTEGER NOT NULL REFERENCES series, recv_ts_ns INTEGER NOT NULL,
  price INTEGER, size INTEGER,                             -- in micro-dollars; no price: nobody quotes the side
  source_ts_ns INTEGER, feed_epoch INTEGER NOT NULL, feed_seq INTEGER,    -- the provider's time (REQ-MD-014)
  PRIMARY KEY (msg_no, side)) WITHOUT ROWID;
CREATE TABLE last_prices (                                 -- the last trade, or the value of an index
  msg_no INTEGER PRIMARY KEY, series_id INTEGER NOT NULL REFERENCES series, recv_ts_ns INTEGER NOT NULL,
  price INTEGER NOT NULL, size INTEGER, day_volume INTEGER,         -- an index has neither size nor volume
  source_ts_ns INTEGER, feed_epoch INTEGER NOT NULL, feed_seq INTEGER);
CREATE TABLE greeks (                                      -- option contracts only
  msg_no INTEGER PRIMARY KEY, series_id INTEGER NOT NULL REFERENCES series, recv_ts_ns INTEGER NOT NULL,
  delta INTEGER, gamma INTEGER, theta INTEGER, vega INTEGER, iv INTEGER,   -- provider values × 1,000,000
  source_ts_ns INTEGER, feed_epoch INTEGER NOT NULL, feed_seq INTEGER);
CREATE TABLE open_interest (                               -- by itself: it never renews the age of the Greeks
  msg_no INTEGER PRIMARY KEY, series_id INTEGER NOT NULL REFERENCES series, recv_ts_ns INTEGER NOT NULL,
  open_interest INTEGER NOT NULL, source_ts_ns INTEGER, feed_epoch INTEGER NOT NULL, feed_seq INTEGER);
CREATE TABLE bar_sets (                                    -- earlier bars, and bars that the provider sends
  msg_no INTEGER PRIMARY KEY, series_id INTEGER NOT NULL REFERENCES series, recv_ts_ns INTEGER NOT NULL,
  timeframe_s INTEGER NOT NULL, price_basis TEXT NOT NULL CHECK (price_basis IN ('MID','TRADE','MARK')),
  provider TEXT NOT NULL CHECK (provider IN ('tastytrade','ibkr','synthetic')),
  from_ts_ns INTEGER NOT NULL, to_ts_ns INTEGER NOT NULL,           -- the span that the set is for
  complete INTEGER NOT NULL CHECK (complete IN (0,1)),              -- 1: all of the span is answered
  problem TEXT CHECK (problem IS NULL OR complete = 0),    -- the request failed, in the provider's words
  feed_epoch INTEGER NOT NULL, feed_seq INTEGER);
CREATE TABLE bars (
  msg_no INTEGER NOT NULL REFERENCES bar_sets, bar_ts_ns INTEGER NOT NULL,       -- the bar's open time
  open INTEGER NOT NULL, high INTEGER NOT NULL, low INTEGER NOT NULL, close INTEGER NOT NULL,
  volume INTEGER, origin INTEGER NOT NULL CHECK (origin IN (1,2,3)),             -- as in §8
  partial INTEGER NOT NULL DEFAULT 0 CHECK (partial IN (0,1)),
  PRIMARY KEY (msg_no, bar_ts_ns)) WITHOUT ROWID;

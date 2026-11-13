# 10 — Database and Journal

## 1. Stores

| Store | Contents | Single writer | Retention |
|---|---|---|---|
| `journal/` segments | Every domain event, in order, CRC-checked | Journal writer (fed by AccountAuthorities, ConfigAuthority, ModeController) | Forever; segments older than 90 days compacted into compressed archives |
| `state.db` | Projections: trades, orders, executions, lots, positions, protection, shield state, receipts, ledger, decisions, wealth, alert outbox | Projector thread | Rebuildable from journal |
| `config.db` | Config versions, effective pointer, audit log, instrument registry | ConfigAuthority | Forever |
| `market.db` | Option and underlying bars, contract mappings, session calendar | MarketHub storage writer | Option bars: 5 sessions; underlying bars: 30 days |
| `app.db` | Owner profile (Argon2id hash, TOTP secret reference), linked venue metadata, update state, content packs, backup index | Engine app writer | Forever |
| OS keychain | Broker tokens and keys, Telegram bot token, SMTP password, TOTP secret | `keyring` | Until unlinked |

Each SQLite file runs in WAL mode with `foreign_keys = ON`, `synchronous = NORMAL` for
projections (they are rebuildable) and `FULL` for `config.db` and `app.db`. Exactly one thread
holds the writer handle for each file (REQ-A-008); readers use a separate read pool.

Data directory: `~/Library/Application Support/IntellectV2` (macOS),
`%APPDATA%\IntellectV2` (Windows), `~/.local/share/intellect-v2` (Linux).

## 2. Journal format (ADR-0004)

Segment files `journal/000000000001.seg`, 64 MB each, preallocated. Each record:

| Field | Type | Notes |
|---|---|---|
| `len` | u32 | Length of the rest of the record |
| `seq` | u64 | Global, gap-free |
| `event_id` | UUIDv7 | Record identity |
| `stream` | string | `acct:<venue>:<account>:<env>`, `config`, `mode`, `market`, `system` |
| `stream_seq` | u64 | Gap-free per stream |
| `type` | u16 | Event type from the registry |
| `schema_version` | u16 | Payload version; old versions remain readable forever |
| `ts_ns` | i64 | UTC wall clock |
| `mono_ns` | i64 | Monotonic clock |
| `causation_id` | UUIDv7 | Event or command that caused this one |
| `correlation_id` | UUIDv7 | Trade or decision correlation |
| `idempotency_key` | [u8; 32] | Duplicate suppression |
| `payload` | bytes | `postcard` binary encoding |
| `crc32c` | u32 | Over every preceding field |

Durability: appended records are visible in memory immediately; the group-commit thread
fsyncs every 1 ms or 64 KB. A torn tail (bad CRC) is truncated at boot and the truncation is
logged and alerted. Records are never rewritten.

Event families (types): `TradePlanned`, `OrderCreated`, `OrderSubmitted`, `OrderAcked`,
`OrderRejected`, `OrderUnknown`, `OrderCancelRequested`, `OrderCancelled`,
`OrderReplaceRequested`, `OrderReplaced`, `OrderExpired`, `ExecutionConfirmed`,
`CommissionReported`, `ExecutionCorrected`, `LedgerEntryPosted`, `ProtectionChanged`,
`ShieldStateChanged`, `TradeStateChanged`, `ReceiptIssued`, `WealthPosted`, `DecisionRecorded`,
`ReconcileMismatch`, `ReconcileResolved`, `ConfigVersionApplied`, `ModeChanged`,
`VenueStateChanged`, `FeedQualityChanged`, `AlertIntentCreated`, `AlertDelivery`.

## 3. state.db schema

```sql
CREATE TABLE trades (
  trade_id TEXT PRIMARY KEY, book TEXT NOT NULL CHECK (book IN ('LIVE','PAPER','DRY')),
  venue TEXT NOT NULL, account TEXT NOT NULL, origin TEXT NOT NULL, policy TEXT NOT NULL,
  strategy_id TEXT, decision_id TEXT, instrument TEXT NOT NULL, structure TEXT NOT NULL,
  state TEXT NOT NULL, shield TEXT, target_pct TEXT, config_version INTEGER NOT NULL,
  opened_ts INTEGER, closed_ts INTEGER, receipt_id TEXT, last_seq INTEGER NOT NULL);

CREATE TABLE orders (
  order_id TEXT PRIMARY KEY, trade_id TEXT NOT NULL REFERENCES trades,
  exposure_key TEXT NOT NULL, role TEXT NOT NULL CHECK (role IN ('ENTRY','PROTECT','EXIT','LEG')),
  side TEXT NOT NULL, type TEXT NOT NULL, qty INTEGER NOT NULL, limit_px TEXT,
  state TEXT NOT NULL, venue_order_id TEXT, filled_qty INTEGER NOT NULL DEFAULT 0,
  avg_px TEXT, created_ts INTEGER NOT NULL, updated_ts INTEGER NOT NULL);

CREATE TABLE executions (
  exec_id TEXT PRIMARY KEY, order_id TEXT NOT NULL REFERENCES orders,
  trade_id TEXT NOT NULL, contract_id TEXT NOT NULL, side TEXT NOT NULL,
  qty INTEGER NOT NULL, px TEXT NOT NULL, ts_ns INTEGER NOT NULL, venue_ts_ns INTEGER);

CREATE TABLE lots (
  lot_id TEXT PRIMARY KEY, trade_id TEXT NOT NULL, contract_id TEXT NOT NULL,
  open_exec_id TEXT NOT NULL REFERENCES executions, qty_open INTEGER NOT NULL,
  qty_remaining INTEGER NOT NULL, cost_px TEXT NOT NULL, opened_ts INTEGER NOT NULL);

CREATE TABLE positions (
  exposure_key TEXT PRIMARY KEY, trade_id TEXT, qty INTEGER NOT NULL, avg_cost TEXT,
  policy TEXT NOT NULL, protection_state TEXT NOT NULL,
  required_qty INTEGER NOT NULL, working_qty INTEGER NOT NULL, reconciling INTEGER NOT NULL DEFAULT 0);

CREATE TABLE ledger_entries (
  entry_id TEXT PRIMARY KEY, event_id TEXT NOT NULL UNIQUE, book TEXT NOT NULL,
  account TEXT NOT NULL, ts_ns INTEGER NOT NULL, kind TEXT NOT NULL, trade_id TEXT);

CREATE TABLE ledger_lines (
  entry_id TEXT NOT NULL REFERENCES ledger_entries, line_no INTEGER NOT NULL,
  account_code TEXT NOT NULL, debit INTEGER NOT NULL DEFAULT 0, credit INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (entry_id, line_no), CHECK (debit >= 0 AND credit >= 0 AND (debit = 0 OR credit = 0)));

CREATE TABLE receipts (
  receipt_id TEXT NOT NULL, revision INTEGER NOT NULL, trade_id TEXT NOT NULL,
  status TEXT NOT NULL, gross TEXT NOT NULL, fees TEXT NOT NULL, net TEXT NOT NULL,
  return_pct TEXT, hold_s INTEGER, payload BLOB NOT NULL, PRIMARY KEY (receipt_id, revision));

CREATE TABLE shield_state (
  trade_id TEXT PRIMARY KEY, shield TEXT NOT NULL, time_stop_done_ts INTEGER, branch TEXT,
  profit_locked_ts INTEGER, soft_stop_done_ts INTEGER, extension_done_ts INTEGER,
  excursion_max TEXT, excursion_min TEXT);

CREATE TABLE decisions (
  decision_id TEXT PRIMARY KEY, ts_ns INTEGER NOT NULL, source TEXT NOT NULL,
  strategy_id TEXT, contract_id TEXT, outcome TEXT NOT NULL, reason_code TEXT,
  gates_json TEXT NOT NULL, trace_json TEXT NOT NULL, book TEXT NOT NULL);

CREATE TABLE wealth_postings (
  posting_id TEXT PRIMARY KEY, event_id TEXT NOT NULL UNIQUE, plan_id TEXT NOT NULL,
  kind TEXT NOT NULL, amount INTEGER NOT NULL, ref_trade_id TEXT, ts_ns INTEGER NOT NULL);

CREATE TABLE alert_outbox (
  alert_id TEXT PRIMARY KEY, event_id TEXT NOT NULL, severity TEXT NOT NULL, lane TEXT NOT NULL,
  channel TEXT NOT NULL, template_id TEXT NOT NULL, template_version INTEGER NOT NULL,
  status TEXT NOT NULL, attempts INTEGER NOT NULL DEFAULT 0, last_error TEXT,
  provider_ref TEXT, created_ts INTEGER NOT NULL, updated_ts INTEGER NOT NULL);

CREATE TABLE projector_checkpoint (id INTEGER PRIMARY KEY CHECK (id = 1), last_seq INTEGER NOT NULL);
```

## 4. Integrity rules

| Rule | Mechanism | Requirement |
|---|---|---|
| Ledger is append-only | `BEFORE UPDATE` and `BEFORE DELETE` triggers on `ledger_entries`, `ledger_lines`, `wealth_postings`, `receipts` raise `ABORT` | REQ-ACC-010 |
| Entry balances | Projector computes Σ debit and Σ credit before commit; mismatch aborts the transaction and raises HALT `ledger_unbalanced_entries` | REQ-ACC-002 |
| One wealth posting per event | `UNIQUE(event_id)` on `wealth_postings` | REQ-WM-006 |
| Exactly-once projection | Projector writes rows and `projector_checkpoint.last_seq` in one transaction | REQ-A-007 |
| Boot integrity | `PRAGMA integrity_check` on every file and CRC scan of the open journal segment | T-FSM-092 |
| Rebuildability | `xtask rebuild-projections` drops `state.db`, replays the journal, compares a hash of every table to the live copy | T-A-007 |

## 5. Backups

- Encrypted daily backup of the journal, `config.db` and `app.db` (the projections are rebuilt
  on restore), keeping the last 14 (REQ-REL-008).
- An extra backup before every update and every migration (REQ-REL-012).
- Encryption key held in the OS keychain.
- Restore is one action (`POST /v1/backups/{id}/restore`): stop entries, restore files,
  rebuild projections, reconcile venues, return to READY.

## 6. Single-writer map

| File | Writer thread | Writers forbidden |
|---|---|---|
| `journal/` | journal writer | everything else |
| `state.db` | projector | API, authorities, notify |
| `config.db` | ConfigAuthority | everything else |
| `market.db` | MarketHub storage writer | everything else |
| `app.db` | engine app writer | everything else |

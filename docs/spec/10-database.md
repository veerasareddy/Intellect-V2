# 10 — Database and Journal

## 1. Stores

| Store | Contents | Single writer | Retention |
|---|---|---|---|
| `journal/` segments | Every domain event, in order, CRC-checked | Journal writer (fed by AccountAuthorities, ConfigAuthority, ModeController) | Forever; segments older than 90 days compacted into compressed archives |
| `state.db` | Projections: trades, orders, executions, lots, positions, protection, shield state, receipts, ledger, decisions, wealth, alert outbox | Projector thread | Rebuildable from journal |
| `config.db` | Config versions, effective pointer, audit log, instrument registry, scanner and strategy definitions with their lifecycle and references (§3b) | ConfigAuthority | Forever |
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

Durability (ADR-0011): appended records are visible in memory immediately, but no venue
mutation leaves the engine until its record is inside `durable_seq`. The writer starts a flush
as soon as a mutation record is pending (`fdatasync`, `F_FULLFSYNC`, `FlushFileBuffers`);
records arriving during a flush join the next one. Projections and other records ride the same
flushes. A torn tail (bad CRC) is truncated at boot and the truncation is logged and alerted.
Records are never rewritten. `journal/emergency.seg` (16 MB, preallocated, on a second path)
receives risk-reducing commands synchronously when the main segment cannot be written.

Event families (types): `TradePlanned`, `OrderCreated`, `OrderSubmitted`, `OrderAcked`,
`OrderRejected`, `OrderUnknown`, `OrderNotAccepted`, `OrderOwnerAcknowledged`, `OrderResolvedOffPlatform`,
`LateFillWatchReleased`, `OrderCancelRequested`, `OrderCancelled`,
`OrderReplaceRequested`, `OrderReplaced`, `OrderExpired`, `ExecutionConfirmed`,
`CommissionReported`, `ExecutionCorrected`, `LedgerEntryPosted`, `ProtectionChanged`,
`ShieldStateChanged`, `TradeStateChanged`, `AllocationChanged`, `BrokerPositionObserved`,
`BudgetLeaseGranted`, `BudgetLeaseReturned`, `BudgetLeaseExpired`, `BudgetReservationReleased`,
`ReceiptIssued`, `WealthPosted`, `ConfigReceiptRecorded`, `PlanDeviationRecorded`, `DecisionRecorded`,
`ReconcileMismatch`, `ReconcileResolved`, `ConfigVersionApplied`, `ModeChanged`,
`VenueStateChanged`, `FeedQualityChanged`, `AlertIntentCreated`, `AlertDelivery`.

## 3. state.db schema

```sql
CREATE TABLE trades (
  trade_id TEXT PRIMARY KEY, book TEXT NOT NULL CHECK (book IN ('LIVE','PAPER','DRY')),
  venue TEXT NOT NULL, environment TEXT NOT NULL CHECK (environment IN ('paper','live')),
  account TEXT NOT NULL, continuation_of TEXT REFERENCES trades, origin TEXT NOT NULL, policy TEXT NOT NULL,
  strategy_id TEXT, strategy_version INTEGER, scanner_id TEXT, scanner_version INTEGER, plan_epoch INTEGER,
  decision_id TEXT, instrument TEXT NOT NULL, structure TEXT NOT NULL,
  state TEXT NOT NULL, shield TEXT, target_pct TEXT, config_version INTEGER NOT NULL,
  opened_ts INTEGER, closed_ts INTEGER, receipt_id TEXT, last_seq INTEGER NOT NULL);

CREATE TABLE orders (
  order_id TEXT PRIMARY KEY, trade_id TEXT NOT NULL REFERENCES trades,
  exposure_key TEXT NOT NULL, allocation_id TEXT NOT NULL REFERENCES allocations, role TEXT NOT NULL CHECK (role IN ('ENTRY','PROTECT','EXIT','LEG')),
  side TEXT NOT NULL, type TEXT NOT NULL, qty INTEGER NOT NULL, limit_px TEXT,
  state TEXT NOT NULL, filled_qty INTEGER NOT NULL DEFAULT 0,
  avg_px TEXT, created_ts INTEGER NOT NULL, updated_ts INTEGER NOT NULL);

-- NativeOrderIdentity (05 §1a): the venue's identities for one Intellect order. Allocated and
-- journaled inside the order's durable record; never derived by truncating order_id.
CREATE TABLE native_order_ids (
  order_id TEXT PRIMARY KEY REFERENCES orders,
  venue TEXT NOT NULL, environment TEXT NOT NULL, account TEXT NOT NULL,
  connection TEXT NOT NULL,                 -- IBKR clientId, REST key fingerprint
  native_order_id TEXT,                     -- IBKR int orderId; NULL until a REST venue assigns one
  native_host_id TEXT,                      -- IBKR permId; REST order id
  client_ref TEXT,                          -- IBKR orderRef token, unique per (venue, environment, account)
  UNIQUE (venue, environment, account, connection, native_order_id),
  UNIQUE (venue, environment, account, native_host_id),
  UNIQUE (venue, environment, account, client_ref));

-- ExecKey (05 §1): native execution IDs are unique only within one broker account (R02).
CREATE TABLE executions (
  venue TEXT NOT NULL, environment TEXT NOT NULL, account TEXT NOT NULL,
  native_exec_id TEXT NOT NULL, correction_seq INTEGER NOT NULL DEFAULT 1,
  corrects_seq INTEGER,                     -- correction lineage: the correction_seq it replaces
  order_id TEXT NOT NULL REFERENCES orders, trade_id TEXT NOT NULL, contract_id TEXT NOT NULL,
  side TEXT NOT NULL, qty INTEGER NOT NULL, px TEXT NOT NULL, ts_ns INTEGER NOT NULL, venue_ts_ns INTEGER,
  PRIMARY KEY (venue, environment, account, native_exec_id, correction_seq));

CREATE TABLE lots (
  lot_id TEXT PRIMARY KEY, allocation_id TEXT NOT NULL REFERENCES allocations,
  trade_id TEXT NOT NULL, contract_id TEXT NOT NULL,
  open_exec_key TEXT NOT NULL,             -- ExecKey serialized; FK checked by the projector
  qty_open INTEGER NOT NULL,
  qty_remaining INTEGER NOT NULL, cost_px TEXT NOT NULL, opened_ts INTEGER NOT NULL);

-- Level 1: what the broker holds, per account and contract (aggregate, broker truth).
CREATE TABLE broker_positions (
  exposure_key TEXT PRIMARY KEY,           -- venue:environment:account:ContractId
  venue TEXT NOT NULL, environment TEXT NOT NULL, account TEXT NOT NULL,
  contract_id TEXT NOT NULL, broker_qty INTEGER NOT NULL, broker_avg_cost TEXT,
  after_exec_seq INTEGER NOT NULL,          -- journal seq of the last execution on the key when observed (REQ-PRT-017)
  observed_ts INTEGER NOT NULL, source TEXT NOT NULL CHECK (source IN ('QUERY','STREAM')),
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

-- Quantity held by live orders, so capacity and risk cannot be double-spent.
CREATE TABLE exposure_reservations (
  reservation_id TEXT PRIMARY KEY, allocation_id TEXT NOT NULL REFERENCES allocations,
  order_id TEXT NOT NULL REFERENCES orders, kind TEXT NOT NULL
    CHECK (kind IN ('ENTRY_BUY','PROTECT_SELL','EXIT_SELL','LEG')),
  qty INTEGER NOT NULL, risk_amount INTEGER NOT NULL, lease_id TEXT,
  state TEXT NOT NULL CHECK (state IN ('HELD','RELEASED')));

CREATE TABLE ledger_entries (
  entry_id TEXT PRIMARY KEY, event_id TEXT NOT NULL UNIQUE, book TEXT NOT NULL,
  venue TEXT NOT NULL, environment TEXT NOT NULL, account TEXT NOT NULL, ts_ns INTEGER NOT NULL, kind TEXT NOT NULL, trade_id TEXT);

CREATE TABLE ledger_lines (
  entry_id TEXT NOT NULL REFERENCES ledger_entries, line_no INTEGER NOT NULL,
  account_code TEXT NOT NULL, debit INTEGER NOT NULL DEFAULT 0, credit INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (entry_id, line_no), CHECK (debit >= 0 AND credit >= 0 AND (debit = 0 OR credit = 0)));

CREATE TABLE receipts (
  receipt_id TEXT NOT NULL, revision INTEGER NOT NULL, trade_id TEXT NOT NULL,
  status TEXT NOT NULL, gross TEXT NOT NULL, fees TEXT NOT NULL, net TEXT NOT NULL,
  return_metric TEXT NOT NULL CHECK (return_metric IN ('RETURN_ON_PREMIUM','RETURN_ON_RISK')),
  return_pct TEXT, return_denominator TEXT NOT NULL, credit_captured_pct TEXT, hold_s INTEGER, payload BLOB NOT NULL, PRIMARY KEY (receipt_id, revision));

CREATE TABLE shield_state (
  trade_id TEXT PRIMARY KEY, shield TEXT NOT NULL, time_stop_done_ts INTEGER, branch TEXT,
  profit_locked_ts INTEGER, soft_stop_done_ts INTEGER, extension_done_ts INTEGER,
  excursion_max TEXT, excursion_min TEXT);

CREATE TABLE decisions (
  decision_id TEXT PRIMARY KEY, ts_ns INTEGER NOT NULL, source TEXT NOT NULL,
  strategy_id TEXT, strategy_version INTEGER, scanner_id TEXT, scanner_version INTEGER, plan_epoch INTEGER,
  contract_id TEXT, outcome TEXT NOT NULL, reason_code TEXT,
  gates_json TEXT NOT NULL, trace_json TEXT NOT NULL, book TEXT NOT NULL);

CREATE TABLE wealth_postings (
  posting_id TEXT PRIMARY KEY, event_id TEXT NOT NULL UNIQUE, plan_id TEXT NOT NULL,
  kind TEXT NOT NULL, amount INTEGER NOT NULL, ref_trade_id TEXT, ts_ns INTEGER NOT NULL);

-- Truth of what the config said when the trade was decided (REQ-CFG-009, REQ-CFG-010).
CREATE TABLE config_receipts (
  trade_id TEXT PRIMARY KEY REFERENCES trades, decision_id TEXT NOT NULL,
  config_version INTEGER NOT NULL, config_hash TEXT NOT NULL,
  resolved_json TEXT NOT NULL,      -- every setting that mattered, with value and source
  observed_json TEXT NOT NULL,      -- what each gate compared against it
  adjustments_json TEXT NOT NULL);  -- [{field, configured, applied, reason_code}]

-- Every difference between plan or strategy and execution (REQ-WM-012).
CREATE TABLE plan_deviations (
  deviation_id TEXT PRIMARY KEY, event_id TEXT NOT NULL UNIQUE, plan_id TEXT NOT NULL,
  trade_id TEXT, decision_id TEXT, kind TEXT NOT NULL, reason_code TEXT NOT NULL,
  planned_qty INTEGER, executed_qty INTEGER, planned_amount INTEGER, executed_amount INTEGER,
  ts_ns INTEGER NOT NULL);

-- The raw bars a trade study needs, copied once at CLOSED_FINAL so the study opens after market.db has dropped the bars (REQ-UI-054, §3c).
CREATE TABLE trade_windows (
  trade_id TEXT PRIMARY KEY REFERENCES trades, taken_ns INTEGER NOT NULL,
  instrument_bars BLOB NOT NULL,    -- 15 m raw bars of the instrument, delta-coded, compressed
  option_bars BLOB NOT NULL);       -- 2 m raw bars of the option contract, delta-coded, compressed
CREATE TABLE alert_outbox (
  alert_id TEXT PRIMARY KEY, event_id TEXT NOT NULL, severity TEXT NOT NULL, lane TEXT NOT NULL,
  channel TEXT NOT NULL, template_id TEXT NOT NULL, template_version INTEGER NOT NULL,
  status TEXT NOT NULL, attempts INTEGER NOT NULL DEFAULT 0, last_error TEXT,
  provider_ref TEXT, created_ts INTEGER NOT NULL, updated_ts INTEGER NOT NULL);

CREATE TABLE projector_checkpoint (id INTEGER PRIMARY KEY CHECK (id = 1), last_seq INTEGER NOT NULL);
```

## 3b. config.db: scanner and strategy definitions (REQ-STU-001 … 022, ADR-0020)
ConfigAuthority is the only writer. Every lifecycle change is **journaled first** (stream `config`,
events `DefinitionCreated`, `DefinitionDraftSaved` (id, draft version and body hash only; the body
stays in config.db), `DefinitionRenamed`, `DefinitionApplied` (carries the body), `SuccessorVersionWritten`,
`DefinitionPaused`, `DefinitionResumed`, `DefinitionRetiring`, `DefinitionArchived`, `DefinitionPurged`,
`DefinitionRestored`, `DefinitionRefused`, `PlanActivated`, `CleanupProgress`) and then written to these
tables in one transaction. At boot the tables are compared with the journal's lifecycle events; **the
journal wins** and a difference raises `studio_resurrected_definition` or repairs the row (CI-12).
```sql
-- One row per id, for ever. A row is never deleted: PURGED keeps the id reserved (CI-11).
CREATE TABLE definitions (
  id TEXT PRIMARY KEY, kind TEXT NOT NULL CHECK (kind IN ('UNDERLYING','OSS','STRATEGY')),
  origin TEXT NOT NULL CHECK (origin IN ('USER','TEMPLATE','IMPORT')),
  name TEXT NOT NULL, owner_principal TEXT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('DRAFT','ACTIVE','PAUSED','RETIRING','ARCHIVED','PURGED')),
  pause_reason TEXT,                          -- e.g. NO_SCANNER
  current_version INTEGER NOT NULL, applied_version INTEGER,   -- applied_version stays set once ever applied
  ever_applied INTEGER NOT NULL DEFAULT 0 CHECK (ever_applied IN (0,1)),
  created_ts INTEGER NOT NULL, state_ts INTEGER NOT NULL, state_seq INTEGER NOT NULL,
  archived_ts INTEGER, purged_ts INTEGER);
-- Immutable definition bodies, one per version. Never updated. Deleted only by a purge (below).
CREATE TABLE definition_versions (
  id TEXT NOT NULL REFERENCES definitions, version INTEGER NOT NULL,
  body_json TEXT NOT NULL, body_hash TEXT NOT NULL, catalogue_version INTEGER NOT NULL,
  cause TEXT NOT NULL CHECK (cause IN ('OWNER_EDIT','SCANNER_RETIRED','ROLLBACK','RESTORE','IMPORT','TEMPLATE')),
  derived_from INTEGER, caused_by_command TEXT,    -- set on every system-made version
  config_version INTEGER, plan_epoch INTEGER, author TEXT NOT NULL, ts_ns INTEGER NOT NULL,
  PRIMARY KEY (id, version));
-- What each version points at. Rows are immutable and are kept for every version ever written,
-- including versions whose target has since been retired.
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
-- One row per delete or pause command: its acknowledgements and its cleanup progress (audit only).
CREATE TABLE retirements (
  retirement_id TEXT PRIMARY KEY, definition_id TEXT NOT NULL REFERENCES definitions,
  command_id TEXT NOT NULL UNIQUE, plan_epoch INTEGER NOT NULL REFERENCES evaluation_plans,
  phase TEXT NOT NULL CHECK (phase IN ('ACCEPTED','ENTRIES_STOPPED','CLEANUP_RETRYING','CLEANUP_STUCK','CLEANUP_COMPLETE')),
  accepted_ts INTEGER NOT NULL, entries_stopped_ts INTEGER, cleanup_complete_ts INTEGER,
  attempts INTEGER NOT NULL DEFAULT 0, last_error TEXT);
```
`state.db` (written by the projector from each account's journal stream) gets one more table:
```sql
-- Each account's own record of the plan it has adopted: the ordering evidence for L18 (12 §9.5).
CREATE TABLE plan_barriers (
  account TEXT NOT NULL, environment TEXT NOT NULL, plan_epoch INTEGER NOT NULL,
  applied_seq INTEGER NOT NULL, revoked_entries INTEGER NOT NULL, ts_ns INTEGER NOT NULL,
  PRIMARY KEY (account, environment, plan_epoch));
```
**Rules.**
- **Versions are immutable.** An `UPDATE` of `definition_versions`, `definition_refs`, `evaluation_plans`
  or `plan_members` raises `ABORT`. A scanner's retirement writes *new* strategy versions (`cause =
  SCANNER_RETIRED`) and new refs; it never touches an old row (REQ-STU-019, T-STU-035).
- **One canonical purge predicate.** `can_purge(id)` is true only if **all** of the following hold,
  evaluated by ConfigAuthority inside its serialized step:
  1. `definitions.ever_applied = 0`: the definition was never effective in any plan;
  2. no `plan_members` row exists for the id in any epoch;
  3. no `definition_refs` row with `target_id = id` exists for **any** version of **any** definition,
     including versions of archived strategies;
  4. no `state.db` row refers to it: `trades.strategy_id` or `scanner_id`, `decisions.strategy_id` or
     `scanner_id`, `config_receipts` (through its trade);
  5. no journal event other than its own draft and lifecycle events names it (boot check).
  If any condition fails, or the definition was ever applied, the body is **kept as a read-only
  tombstone**. A purge deletes only `definition_versions` rows of a definition whose `state` is `PURGED`.
  Nothing can add a reference to an ARCHIVED definition between the check and the delete: it cannot
  trade, and Restore is serialized by the same ConfigAuthority step.
- `definitions.id` is never reused: creation checks the table and the journal.
- Dependency inspection reads `definition_refs` and `state.db` only.
- **Runtime state is not stored** (jobs, claims, caches, cooldowns, queued signals): it is rebuilt from
  the effective plan and the open obligations at start, and cleanup reconciles to that desired state
  (12 §9.8). The `retirements` row records progress for audit; no correctness depends on it.

## 3c. Trade study windows (REQ-UI-054)
A study is **computed when it is opened** and stores nothing of its own: the Hull and moving averages, Heikin-Ashi
candles and every drawn shape are calculated from raw bars in milliseconds each time. Raw bars come from
`market.db` while it still holds them (option bars 5 sessions, underlying bars 30 days). At CLOSED_FINAL the
projector copies **only the raw bars of the study window** (30 option bars and 14 instrument bars before the
first fill, 20 and 8 after the last, with volume) into `trade_windows`: one write, never updated, deleted only
with the trade. Prices are stored as integer ticks with the first bar in full and the rest as deltas, then
compressed. Expected size, to be measured in S4 and reported rather than assumed: about 1 to 3 KB a trade, so
a thousand trades are a few MB, far below the journal. A trade older than `market.db`'s retention reads its
window from `trade_windows`; a trade with neither shows "the bars are no longer kept" and nothing is invented.

## 4. Integrity rules

| Rule | Mechanism | Requirement |
|---|---|---|
| Ledger is append-only | `BEFORE UPDATE` and `BEFORE DELETE` triggers on `ledger_entries`, `ledger_lines`, `wealth_postings`, `receipts` raise `ABORT` | REQ-ACC-010 |
| Entry balances | Projector computes Σ debit and Σ credit before commit; mismatch aborts the transaction and raises HALT `ledger_unbalanced_entries` | REQ-ACC-002 |
| One wealth posting per event | `UNIQUE(event_id)` on `wealth_postings` | REQ-WM-006 |
| Exactly-once projection | Projector writes rows and `projector_checkpoint.last_seq` in one transaction | REQ-A-007 |
| Boot integrity | `PRAGMA integrity_check` on every file and CRC scan of the open journal segment | T-FSM-092 |
| Definition lifecycle matches the journal | At boot every `definitions.state` is compared with the last lifecycle event in the journal; the journal wins; no id appears twice; a PURGED id still has its row | REQ-STU-010, T-STU-027 |
| Historical versions never change | Triggers abort an `UPDATE` of versions, refs and plans; the boot check recomputes every `body_hash` | REQ-STU-019, T-STU-035 |
| Plan barrier before entries | After a restart each account applies the latest `PlanActivated` epoch before it accepts any EntryIntent | REQ-STU-020, T-STU-043 |
| Rebuildability | `xtask rebuild-projections` drops `state.db`, replays the journal, compares a hash of every table to the live copy | T-A-007 |
| Allocations sum to the ledger | Per ExposureKey, Σ `allocations.open_qty` = ledger quantity; checked by the projector on every commit | REQ-A-024 |
| Broker vs allocations | Reconciliation compares `broker_positions.broker_qty` with Σ `allocations.open_qty` (including the EXTERNAL allocation); a difference sets `reconciling` | REQ-ACC-007 |
| Environment isolation | Every financial key (AccountRef, ExposureKey, ExecKey, native identities, reservations) contains venue, environment and account; a row of one environment can never join, match or deduplicate a row of the other | REQ-A-029 |
| No opposing allocations | Opposite-sign allocations on one ExposureKey are refused before the order exists (`OPPOSING_ALLOCATION_ON_CONTRACT`) | REQ-A-025 |
| No oversell | `executable_sell_qty` ≤ `open_qty` per allocation, and Σ over an ExposureKey ≤ broker long qty | REQ-PRT-015 |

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

## 7. Position model (REQ-A-024, review B06)

Changed 2026-11-13. A broker reports one aggregate position per account and contract;
Intellect manages trades. The earlier single `positions` row per ExposureKey could not hold two
trades on the same contract, or a single-leg trade and a spread leg, without losing which trade
owned what.

| Case | Broker positions | Allocations | Behaviour |
|---|---|---|---|
| Two automated trades, same contract, different targets | 1 row, qty 7 | T1 open 5, T2 open 2 | Two protective sells (5 and 2), each at its own trade's target; each closes on its own lots |
| Manual average while an automated sell works | 1 row, qty 8 | T1 (SYSTEM) 5, T2 (USER_MANAGED) 3 | T1's sell covers 5 only; T2 gets nothing automatic (REQ-PRT-013) |
| Spread short leg on a contract held long by a single-leg trade | — | — | Refused before sending (`OPPOSING_ALLOCATION_ON_CONTRACT`); the broker would net the two |
| Spread long leg and single-leg long, same contract | 1 row, qty 6 | S1 leg 1, T1 open 5 | Single-leg protection covers 5; the spread desk owns its 1 (REQ-SPR-008) |
| External fill found after reconnect | 1 row, qty 6 | T1 open 5 | Execution history explains it → posted to the owning trade; otherwise an EXTERNAL/UNRESOLVED allocation of 1, alerted, not managed (REQ-A-023) |

Required tests: T-A-042 … T-A-046 (one per row).


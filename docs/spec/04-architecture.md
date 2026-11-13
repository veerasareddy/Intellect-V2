# 04 — Architecture

## 1. Process model

One engine process (`intellect-engine`) runs as an OS service. The UI runs in a Tauri shell
or a browser at `http://127.0.0.1:8710`. Closing the UI never stops the engine
(REQ-REL-004).

```mermaid
flowchart TB
  subgraph Machine["Customer machine"]
    UI["Tauri shell + React UI<br/>(or browser at 127.0.0.1:8710)"]
    subgraph ENG["intellect-engine (OS service)"]
      direction TB
      EDGE["Edge I/O — Tokio<br/>API · WebSocket · venue sockets · alerts · storage writers"]
      HOT["Hot core — pinned threads<br/>Feed threads → MarketHub · SignalEngine · AccountAuthority × N"]
      J[("journal/ segments")]
      PROJ["Projector"]
      DB[("state.db · config.db · market.db · app.db")]
    end
  end
  UI <-->|"REST commands + WS /v1/live"| EDGE
  EDGE <-->|"SPSC rings"| HOT
  HOT -->|"append"| J
  J --> PROJ --> DB
  EDGE <-->|"TLS / TWS socket"| BRK["IBKR · Tastytrade · Schwab · Tradier"]
  EDGE <-->|"DXLink WebSocket"| DX["DXFeed"]
  EDGE -->|"HTTPS"| MSG["Telegram · SMTP"]
```

## 2. Components and their single authority

| Component | Owns (only writer of) | Reads | Never does |
|---|---|---|---|
| MarketHub | Quotes, chains, Greeks, bars, feed quality (REQ-A-003) | Feed messages | Trading decisions |
| SignalEngine | Nothing; returns Decisions and EntryIntents (REQ-A-006) | MarketHub snapshots, effective config | I/O, state mutation |
| AccountAuthority (one per venue+account+env) | Orders, executions, positions, lots, protection, shield state, trade lifecycle, closure, receipts, ledger and wealth postings (REQ-A-001) | Its input ring, quotes of held contracts | Calls another account's state |
| Venue adapters | Broker sessions and native API calls (REQ-A-002) | Commands from their AccountAuthority dispatcher | Business decisions |
| ConfigAuthority | Effective config versions (REQ-A-004) | Drafts from the API | Trading |
| ModeController | Environment, Dry Run, kill switch, global entry gates (REQ-A-005) | Commands, invariant engine | Placing orders |
| PortfolioGuard | Cross-account risk budget grants (REQ-A-010) | Account exposure summaries | Order placement |
| Journal writer | Append and group commit (REQ-A-007) | Records from authorities | Interpreting events |
| Projector | state.db tables (REQ-A-008) | Committed journal records | Writing the journal |
| Notify | Alert outbox and delivery audit (REQ-ALR-001) | Committed events | Blocking anything |
| Doctor | Health report | Clock, disk, venues, tokens | Changing state |

## 3. Crates

Nine crates plus `xtask`. Dependencies point downward only, enforced by a CI test that parses
`cargo metadata` (REQ-A-014, T-A-014).

| Crate | Responsibility | May depend on |
|---|---|---|
| `core` | IDs, fixed-point types, time, instrument and contract identity, reason registry, errors, config schema types. No I/O. | — |
| `market` | MarketHub: quote book, chains, bar builder, indicator library, options intelligence | core |
| `signal` | Scanners, OSS, strategy lanes, VOG, sizer — pure functions | core, market (snapshot types only) |
| `account` | AccountAuthority: OMS, ledger, protection, shields, ladder, closure, receipts, wealth postings, risk rails | core |
| `venue` | `ExecutionVenue` and `MarketFeed` traits; adapters `ibkr`, `tastytrade`, `schwab`, `tradier`, `sim` (later `fix`, `native`) | core |
| `store` | Journal segments, projector, SQLite writers, migrations, backups | core |
| `notify` | Alert policy, templates, dispatcher, Telegram, SMTP | core |
| `api` | Axum routes, WebSocket fan-out, owner session | core |
| `engine` | Binary: wiring, supervisor, ModeController, ConfigAuthority, PortfolioGuard, Doctor, updater bridge | all |

The `account` crate does not depend on `venue`: it emits typed `VenueCommand` values and
consumes typed `VenueEvent` values. Only `engine` wires the two together, so business logic
cannot call a broker SDK.

## 4. Thread model

| Thread | Count | Pinned | Loop |
|---|---|---|---|
| Feed | 1 per market feed | Yes | Read socket → parse → publish to quote book → push tick to signal ring and to rings of accounts holding that contract |
| Signal | 1 | Yes | On tick: incremental indicators, live triggers. On bar close: precompute VOG and bar rules, re-arm order templates. Emit EntryIntent to the target account ring |
| AccountAuthority | 1 per (venue, account, environment) | Yes | Drain in strict order: (1) venue events, (2) owner commands, (3) entry intents, (4) quotes for held contracts, (5) timers (100 ms). Every state change for the account happens here |
| Journal group commit | 1 | No | fsync every 1 ms or 64 KB, whichever first |
| Edge runtime | Tokio worker pool | No | Venue sockets, API, WebSocket, projector, notify, storage writers, Doctor |

Venue events come first in the drain order so that a fill is always applied before a new
command that depends on it is evaluated.

**Determinism (REQ-A-012).** An AccountAuthority is a pure function of its ordered input:
`(state, input) → (state', [journal records], [venue commands])`. Time comes from the input
(timer events carry a timestamp), never from reading the clock inside the logic. The same
input log therefore reproduces the same state, which enables replay tests, shadow mode and
crash recovery.

## 5. Durable intent without slowing the send (REQ-A-013, ADR-0004)

1. The AccountAuthority appends `OrderCreated` to the memory-mapped journal (a page-cache
   write, about 1 µs).
2. It writes the order to the venue socket with client order ID = OrderId (base32, trimmed to
   the venue's length limit).
3. The group-commit thread fsyncs within 1 ms or 64 KB.
4. After a crash, startup replays the journal and asks each venue for every non-terminal
   order by client order ID. An order the venue does not know stays `UNKNOWN`; new entries on
   that ExposureKey stay blocked until it is reconciled.

Crash windows and outcomes:

| Crash point | Journal has | Venue has | Recovery |
|---|---|---|---|
| Before append | Nothing | Nothing | Nothing to do |
| After append, before socket write | OrderCreated | Nothing | Query by client ID → not found → mark ABANDONED with reason `CRASH_BEFORE_SEND` |
| After socket write, before fsync | Possibly nothing (page lost) | Order | Startup reconciliation finds a venue order with an Intellect client ID and no journal record → import as `ORPHAN_INTELLECT_ORDER`, alert, reconcile |
| After fsync | OrderCreated | Order | Query by client ID → adopt true state |

## 6. Startup sequence

`BOOTING → REPLAYING → RECONCILING → READY` (platform mode FSM in 08):

1. Verify database integrity (`PRAGMA integrity_check`) and journal CRCs. Failure → HALTED.
2. Replay the journal into memory state; rebuild projections if their checkpoint is behind.
3. Restore shield state for open trades before the first evaluation (REQ-PRT-010).
4. Connect venues. Each venue goes `CONNECTING → AUTHENTICATED → SYNCING`; protection
   starts during SYNCING (REQ-PRT-014).
5. Reconcile orders, executions and positions per ExposureKey; import unknown positions as
   EXTERNAL/UNRESOLVED (REQ-A-023).
6. Run a protection sweep; then the venue becomes READY.
7. Entries open only when the boot readiness gate passes: fresh underlying (< 5 s) and chain
   loading started (REQ-MD-011).

## 7. Failure behaviour

| Failure | Response |
|---|---|
| Journal append fails | HALTED: no new entries anywhere; protection keeps running from memory; alert critical |
| Database integrity fails | HALTED at boot |
| One venue disconnects | That venue → DOWN; its ExposureKeys keep last known protection at the broker; entries on that venue blocked; others unaffected |
| One order UNKNOWN | Only that ExposureKey is quarantined (SCOPE), not the platform |
| Feed stale | That instrument's entries blocked; exits and protection continue on the last fresh bid and then mark price, named |
| Alert provider down | Alerts retry with backoff; nothing else waits |
| Disk full | Doctor FAIL, entries blocked, journal reserves 256 MB headroom for protection records |
| UI closed | No effect on the engine |

**No fallback authority.** When the canonical path is unavailable the system fails closed for
entries; it never routes through another venue, another component or a legacy path.

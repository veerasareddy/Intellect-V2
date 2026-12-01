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
| MarketHub | Quotes, chains, Greeks, bars, feed quality, option-history completeness (REQ-A-003, REQ-MD-018) | Feed messages, vendor history | Trading decisions |
| SignalEngine | Nothing; returns Decisions and EntryIntents (REQ-A-006) | MarketHub snapshots, effective config | I/O, state mutation |
| AccountAuthority (one per venue+account+env) | Orders, executions, positions, lots, protection, shield state, trade lifecycle, closure, receipts, ledger and wealth postings (REQ-A-001) | Its input ring, quotes of held contracts | Calls another account's state |
| Venue adapters | Broker sessions and native API calls (REQ-A-002) | Commands from their AccountAuthority dispatcher | Business decisions |
| ConfigAuthority | Effective config versions (REQ-A-004); the lifecycle, versions and compiled EvaluationPlan of every scanner and strategy (REQ-STU-001, L18) | Drafts from the API, the rule catalogue | Trading, evaluating a rule |
| ModeController | Environment, Dry Run, kill switch, global entry gates (REQ-A-005) | Commands, invariant engine | Placing orders |
| PortfolioGuard | Cross-account risk budget grants (REQ-A-010) | Account exposure summaries | Order placement |
| Journal writer | Append and group commit (REQ-A-007) | Records from authorities | Interpreting events |
| Projector | state.db tables (REQ-A-008) | Committed journal records | Writing the journal |
| Notify | Alert outbox and delivery audit (REQ-ALR-001) | Committed events | Blocking anything |
| Doctor | Health report | Clock, disk, venues, tokens | Changing state |

## 3. Crates

Eight crates plus `xtask`, exactly the baseline set (A1 Master v3.1 §3, ADR-0014). Dependencies
point downward only, enforced by a CI test that parses `cargo metadata` (REQ-A-014, T-A-014).

| Crate | Responsibility (modules) | May depend on |
|---|---|---|
| `core` | IDs, fixed-point types, time, ContractId and option-series registry types, exchange calendars, reason registry, errors, config schema types. No I/O. | — |
| `market` | MarketHub: quote book, chains, bars with price basis, indicator library, options intelligence | core |
| `trading` | `signal` (scanners, OSS, lanes, VOG, sizer, target resolution — pure); `account` (AccountAuthority: OMS, protection, shields, ladder, ledger, closure, receipts, wealth postings, risk rails, Spread Desk); `portfolio_guard`; `alert_policy` (pure) | core, market (snapshot types only) |
| `adapters` | `ExecutionVenue` and `MarketFeed` traits; `ibkr`, `tastytrade`, `schwab`, `tradier`, `dxfeed`, `sim` (later `fix`, `native`); `messaging` (Telegram, SMTP, SMS mock) | core |
| `storage` | Journal segments with `durable_seq`, projector, SQLite writers, migrations, backups, Parquet bar history | core |
| `research` | Backtest, replay, simulation, reporting, execution-quality analytics (read-only over storage) | core, market, storage |
| `api` | Axum routes, WebSocket fan-out, owner session, read models | core, storage (read side) |
| `runtime` | Binary: wiring, supervisor, ModeController, ConfigAuthority, Doctor, updater, recovery, `alert_dispatch` workers | all |

`trading` does not depend on `adapters`: the account module emits typed `VenueCommand` values
and consumes typed `VenueEvent` values. Only `runtime` wires the two together, so business logic
cannot call a broker SDK. Purity of `trading::signal` and `trading::alert_policy` is enforced by
a CI test on their `use` paths (ADR-0014).

### 3a. Market and broker seams (REQ-GLB-001 … 010, ADR-0019)
Design boundaries so a market, currency or broker can be added as data and an adapter, with no
change to the OMS, shields, ledger or strategy code. V2.0 ships the US markets only; no other
region is built, licensed or certified. No crate, thread or service is added.
| Seam | Where it lives | What a new market or broker supplies |
|---|---|---|
| Market, currency, principal types; instrument and series registry; calendars; fee schedules | `core` (types, pure) and the signed content pack (data) | Instrument definitions, an exchange calendar, a fee schedule |
| `VenueCapabilities`: supported order types and spreads, permissions, authentication, pacing limits, cancel semantics, restrictions | Declared by each adapter in `adapters` through `ExecutionVenue::capabilities()`; types in `core` | A capability declaration, certified per cell in 26 §2 |
| `MarketPolicy`: pre-order rules for a jurisdiction or broker, failing closed when an authorization is missing | Trait and pure rule types in `core`; evaluated by `trading::account` before an order is created; authorization facts arrive as typed `VenueEvent` values | A policy implementation and its required-authorization list |
| Market-data provider | `MarketFeed` implementations in `adapters`; chosen by precedence series override → instrument → market default, then checked against certification and entitlements (11 §1), and wired by `runtime` | A provider adapter that passes certification |
| History supervisor | `market::history` plans against the market's calendar and the selected provider | Nothing: it reads the calendar and provider capability |
| Principal | `PrincipalId` on accounts, config versions and commands; V2.0 has one | Nothing in V2.0 |
`trading` still never depends on `adapters`: capability and policy checks use `core` types, and
the account module still emits only typed `VenueCommand` values. The UI test provider
(`IntellectClient` implementation `mock`, MockEngineProvider) and the simulated venue
(`ExecutionVenue` implementation `sim`, SimBroker) are different components: the first feeds
screens in `ui/`, the second is an adapter in `adapters`, and neither imports the other
(REQ-GLB-009).
## 4. Thread model

| Thread | Count | Pinned | Loop |
|---|---|---|---|
| Feed | 1 per market feed | Yes | Read socket → parse → publish to quote book → push tick to signal ring and to rings of accounts holding that contract |
| Signal | 1 | Yes | On tick: incremental indicators, live triggers. On bar close: precompute VOG and bar rules, re-arm order templates. Emit EntryIntent to the target account ring |
| AccountAuthority | 1 per (venue, account, environment) | Yes | Drain in strict order: (1) venue events, (2) owner commands, (3) entry intents, (4) quotes for held contracts, (5) timers (100 ms). Every state change for the account happens here |
| Journal writer | 1 | No | Append records; start a durable flush as soon as a venue-mutation record is pending; publish `durable_seq` (ADR-0011) |
| Edge runtime | Tokio worker pool | No | Venue sockets, API, WebSocket, projector, notify, storage writers, Doctor |

Venue events come first in the drain order so that a fill is always applied before a new
command that depends on it is evaluated.

**Determinism (REQ-A-012).** An AccountAuthority is a pure function of its ordered input:
`(state, input) → (state', [journal records], [venue commands])`. Time comes from the input
(timer events carry a timestamp), never from reading the clock inside the logic. The same
input log therefore reproduces the same state, which enables replay tests, shadow mode and
crash recovery.

## 5. Durable intent before every broker side effect (REQ-A-013, ADR-0011)

Changed 2026-11-13 (review B01). The earlier design sent the order before its journal record
was flushed; that window is now closed.

1. The AccountAuthority appends the mutation record (`OrderCreated`, `OrderCancelRequested` or
   `OrderReplaceRequested`) to the journal and queues the matching `VenueCommand` with the
   record's `seq`.
2. The journal writer flushes on demand (`fdatasync` / `F_FULLFSYNC` / `FlushFileBuffers`) and
   publishes `durable_seq` when the flush completes.
3. The dispatcher writes a command to the venue only when `seq ≤ durable_seq`. The command
   carries the order's NativeOrderIdentity (05 §1a), allocated by the adapter and written into
   the same durable record; the Intellect UUID is never truncated into a native ID.
4. After a crash nothing is re-sent. Every non-terminal order is resolved by the UNKNOWN
   protocol (08 §Order); entries on its ExposureKey stay blocked until it is resolved.

| Crash point | Journal after reboot | Venue | Recovery |
|---|---|---|---|
| Before append | No record | Nothing | Nothing to do |
| Appended, flush not complete | Record may or may not exist | Nothing (send is gated on `durable_seq`) | Absent → nothing. Present → UNKNOWN(`POSSIBLY_SENT`), UNKNOWN protocol, never re-sent |
| Durable, bytes not written | Record | Nothing | UNKNOWN(`POSSIBLY_SENT`) → UNKNOWN protocol |
| Bytes written, no ack | Record (with native identity) | Order may exist | UNKNOWN protocol: strongest certified lookup (host ID, client ref, native ID), execution history, position |
| Acked | Record | Order | Lookup by host ID → adopt the true state |

A venue order carrying an Intellect `client_ref` or a journaled native ID but no journal record (`ORPHAN_INTELLECT_ORDER`)
cannot occur by construction; finding one is a CRITICAL defect (ADR-0011 §6).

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
7. Entries open only when the boot readiness gate passes (REQ-MD-011): the underlying is
   fresh, the chain snapshot for each enabled lane's delta band is complete, and the exact
   contract an entry would use has an execution-qualified quote (REQ-MD-015). "Chain loading
   started" is no longer enough.

## 7. Failure behaviour

| Failure | Response |
|---|---|
| Journal append fails | HALTED: no new entries anywhere. Risk-reducing commands go through the emergency segment first (ADR-0011 §7); if that fails too, nothing is sent and resting broker orders stay in place; alert critical |
| Database integrity fails | HALTED at boot |
| One venue disconnects | That venue → DOWN; its ExposureKeys keep last known protection at the broker; entries on that venue blocked; others unaffected |
| One order UNKNOWN | Only that ExposureKey is quarantined (SCOPE), not the platform |
| Feed stale | That instrument's entries blocked; exits and protection continue on the last fresh bid and then mark price, named |
| Alert provider down | Alerts retry with backoff; nothing else waits |
| Disk full | Doctor FAIL, entries blocked, journal reserves 256 MB headroom for protection records |
| UI closed | No effect on the engine |

**No fallback authority.** When the canonical path is unavailable the system fails closed for
entries; it never routes through another venue, another component or a legacy path.

## 8. Cross-account risk budget (REQ-A-010, REQ-A-027)

Added 2026-11-13 (review H03). PortfolioGuard runs on its own thread and is the only writer of
budget leases. Every step is a journal record, so a crash restores the exact state.

| Step | Record | Rule |
|---|---|---|
| Grant | `BudgetLeaseGranted{lease_id, account, amount, expires_ts, summary_ts}` | Requests are served one at a time; Σ live leases ≤ owner budget at every instant. No grant when the account's broker summary is older than `risk.budget_summary_max_age_s` (5 s) |
| Reserve | Inside `OrderCreated`: `reservation{lease_id, amount}` | Amount = worst-case loss of the order: premium × qty × multiplier for a long option, `max_loss` for a spread. Refused locally with `RISK_BUDGET_EXCEEDED` when the lease cannot cover it |
| Release | `BudgetReservationReleased` | Only when the order is terminal with evidence (never on timeout; UNKNOWN keeps its reservation) |
| Return / expiry | `BudgetLeaseReturned`, `BudgetLeaseExpired` | Only the lease's **unspent** amount returns to the owner pool; amounts already turned into committed risk stay committed (below). A lease expires after `risk.budget_lease_ttl_s` (60 s) unless renewed |
| Boot | — | Committed risk is rebuilt from allocations, reservations and watches (never from leases); leases past expiry are expired on replay; no new grants until every venue is past SYNCING and its summary is fresh |

**Conservation (corrected 2026-11-14, second review R05).** A lease is permission to commit
risk; spending it moves the amount from the lease into committed risk, and expiry can never
move it back. PortfolioGuard keeps one balance:

```
committed_risk(account) = Σ worst-case loss of open allocations
                          (long option: cost of open lots; spread: max_loss of open units)
                        + Σ HELD reservations of working entry orders
                        + Σ worst-case risk of UNKNOWN and UNKNOWN_OWNER_ACKNOWLEDGED orders
                        + Σ risk held by LATE_FILL_WATCHes
available_owner_budget  = owner_budget − Σ_accounts committed_risk − Σ active leases' unspent amount
invariant               : available_owner_budget ≥ 0 at every instant
```

Committed risk falls only when its cause ends with evidence (an allocation closes, an order is
terminal, a watch is released). Example: owner budget 1,000; account A commits 800 in an open
trade; A's lease expires → only A's unspent 200 returns; account B asking for 800 is refused
because 800 is still committed (`R2-LEASE-EXPIRE-OPEN`).

Daily-loss and open-risk rails read these records, not a cached account summary.

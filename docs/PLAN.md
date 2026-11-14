# INTELLECT V2 — APPROVED EXECUTION PLAN (Phase 1: Spec + Wireframes + UI Prototype)

> **Historical planning document (2026-11-12).** The specification in `docs/spec/` is binding
> and supersedes this file wherever they differ. Sections on durability (send before fsync),
> latency (100 µs as binding), protection replacement (place-then-cancel), UNKNOWN orders,
> ContractId, positions and pages were corrected in the spec on 2026-11-13 after the
> independent review; see `docs/review/GATE0-2026-11-13.md`.

> Saved verbatim from the approved plan (2026-11-12). The normative specification lives in
> `docs/spec/`; this file is the record of what was approved.

## A. Context and approvals
- Operator approved writing everything into **/Users/veera/Intellect-V2** (new root folder, its own git repo). Create it.
- V1 lives at **/Users/veera/Intellect-FinLab-Dev** and is a PRODUCTION system. It is **READ-ONLY reference**. Never write, move, delete, or run git commands inside it. Never copy its databases (`databases/*`), `.encryption_key`, `intellect.env`, or any secret. Never bind V1 ports (5173, 8000) or touch its launchd plists.
- Phase 1 = written spec (for an external reviewer) + UI wireframes + a React UI prototype on mock data (first rich static, then interactive mock). No Rust engine, no broker/network calls in Phase 1. Phase 1 ends at a hard STOP until the operator types `UI_PROTOTYPE_APPROVED`.
- Save this entire plan verbatim as `/Users/veera/Intellect-V2/docs/PLAN.md` in Task 1.
- **Instrument test order (operator):** SPX first, then SPY, ES, NQ, QQQ, then IWM. Use this as: default instrument in the UI = SPX; instrument tab display order = SPX, SPY, ES, NQ, QQQ, IWM (VIX is regime-only, not a tab); fixtures and scenarios are built SPX-first; Phase 2 certification order follows the same sequence.
- Work test-first where code exists (TDD): write the failing test, then the code. For docs, the `check-spec` script is the test.
- Communication rule for docs: plain, specific language; every claim names its mechanism, number, and venue class; no placeholder words; open questions go to the decision register.

## B. V1 reference files (read for behavior/DNA; reimplement, never import)
- UI shell/DNA: `frontend/src/app/App.tsx`, `frontend/src/app/navigation.tsx`, `frontend/src/components/layout/AppPageHeader.tsx`, `frontend/src/components/layout/SystemControlBar.tsx`, `frontend/src/theme/globals.css` (tokens at `:root`), `frontend/src/pages/LoginPage.tsx`.
- Manual: `frontend/src/pages/ManualOrdersPage.tsx`, `frontend/src/components/manual-orders/*` (ScalpPanel.tsx, SpreadPanel.tsx, ActiveOrdersPanel.tsx, DeltaStrikeGrid.tsx, QuickChart.tsx, DirectionCard.tsx, SafetyBar.tsx, BrokerBar.tsx, InstrumentSelector.tsx, ConfirmDialog.tsx, OptionChartModal.tsx, TrendDecisionBadge.tsx, VixBadge.tsx).
- Positions: `frontend/src/pages/PositionsPage.tsx`. Portfolio: `frontend/src/pages/PortfolioRiskPage.tsx`, `components/common/AccountGrowthChart.tsx`. Wealth: `frontend/src/pages/WealthPage.tsx`. Spreads: `frontend/src/pages/SpreadManagerPage.tsx`. Analytics: `frontend/src/pages/ReviewPage.tsx`. Options: `frontend/src/pages/OptionsIntelligencePage.tsx`. Health: `frontend/src/pages/HealthPage.tsx`. Config: `frontend/src/components/config/ConfigPage.tsx` + `components/config/sections/*`.
- Domain behavior: `modules/scanners/option_strike_scanner.py` (OSS), `backend/app/services/strike_chart_gate.py` (VOG GateConfig/GateDecision), `backend/app/services/option_chain_bar_cache.py` (bars, origins), `backend/app/services/v2_position_watchdog.py` + `modules/config/config_service.py` lines ~1790-1830 (shield rules/defaults), `backend/app/services/stop_exit_ladder.py`, `modules/wealth_model/wealth_manager.py` + `modules/wealth_model/*.csv` (plans), `modules/wealth_model/wealth_ledger.py`, `backend/app/core/instrument_migration.py` (instrument seed), `modules/strategy/veera_rule_contract.py` (Veera rules), `modules/scanners/custom_scanner_engine.py` (rule types), `modules/options/delta_strike_picker.py` (delta tolerances), `modules/spread_engine/config.py`, `modules/execution/multi_broker_protection.py`, `backend/app/services/outbox_protocol.py` (Error 201 rules), `backend/app/services/canonical_alerts.py`, `backend/app/services/notification_service.py`, `backend/app/api/routes/system.py` (dry-run), `modules/execution/order_executor.py` (dry-run asymmetry), `.kiro/steering/*.md` (laws, invariants, lessons).
- V1 release (anti-pattern to avoid): `scripts/release.sh` ships a seed DB with users' passwords and the bot token. V2 must never ship a database.

## C. THE SPECIFICATION (write into docs/spec/ across Tasks 1–4; this is the normative content)

### 0. Goal
Intellect V2 is a **local, installable (macOS, Windows, Linux) options trading workstation with its own autonomous execution engine**. **One customer per install, on their own machine** (single owner; no sharing, no roles). The owner connects any of four brokers (IBKR, Tastytrade, Schwab, Tradier), all optional. Instruments: SPX/SPXW, SPY, ES, NQ, QQQ, IWM (VIX regime only); more via config. **Intellect owns every decision; brokers (and later exchanges) are replaceable adapters.**

Goals in priority order (higher wins):
1. **Safety** — never naked, never oversell, never invent a fill, never act on unknown state.
2. **Truthful accounting** — one append-only ledger is the only money truth; zero drift by construction.
3. **Speed** — Intellect's own code never the bottleneck: internal p99 ≤ 100 µs signal→wire and fill→protection.
4. **Clean and maintainable** — one owner per concept, one endpoint per job, rules enforced by compiler and CI.
5. **Operator experience** — V1 "Intellect DNA" look, faster and clearer.
6. **Easy distribution** — one git tag → signed installers for 3 OSes; safe, staged, reversible updates.

Non-goals V2.0: cloud, multi-user per install, Python, backtest lab, AI postmortem, multiple UI themes, SMS. V2.1: session time machine, mobile companion.

Success criteria: S1 zero unprotected-exposure seconds over budget (invariant + replay); S2 ledger drift 0 after every replay (property test); S3 internal signal→wire p99 ≤ 100 µs and fill→protective order p99 ≤ 100 µs (criterion + HDR in CI); S4 every refusal has a reason code + evidence (registry test); S5 every config field consumed (schema-coverage test); S6 one tag → signed installers for 3 OSes (CI); S7 shadow-mode diff vs V1 within tolerance before live.

"Why V2" section for 00-index (honest, no puffery): single writer per account by construction; ledger-first accounting with revisable receipts and broker-zero closure; protection as desired state with single-sell invariant across 4 brokers; option-chart-native signals (OSS+VOG on each strike's own bars); determinism → replay, shadow mode, incidents as permanent tests; honest latency (µs internal budgets, per-venue measurement, FIX/exchange-ready); local-first broker-independent with safe signed updates; schema-driven config; full-pipeline Dry Run in a separate DRY book. Caveat: claims become true only when their tests pass; largest risks are IBKR-in-Rust and broker quirks; shadow mode is the proof.

### 1. Technology stack
| Layer | Choice | Rule |
|---|---|---|
| Engine | Rust stable pinned (`rust-toolchain.toml`), edition 2024 | No `unsafe` outside approved list; `clippy -D warnings` |
| Hot core | Plain OS threads pinned to cores; lock-free SPSC rings (`rtrb`); preallocated state | No async, no allocation, no locks, no syscalls on hot path except the socket write |
| Edge I/O | Tokio | Bounded channels only; no blocking in async |
| API | Axum REST + one WebSocket `/v1/live` | Thin handlers: auth → validate → one typed command to one owner → return |
| Contract | serde; `ts-rs` generates TS types | CI fails on drift |
| Numbers | Fixed-point: `Px` i64 micro-dollars (1e-6), `Qty` i64, `Money` i128 micro-dollars | No floats in price/qty/money; JSON decimal strings |
| Journal | Custom append-only segment log: length-prefixed records + CRC32C, mmap, group-commit fsync | The only truth |
| Databases | SQLite (rusqlite bundled), WAL, one writer thread per file | Projections, config, market history; no ORM |
| Migrations | rusqlite_migration, forward-only, auto backup before | |
| IBKR | `ibapi` crate (TWS API); spike first; fallback own TWS client | Distinct clientId range from V1 |
| Tastytrade/DXFeed | reqwest+rustls, tokio-tungstenite (DXLink) | Single-use refresh token serialized |
| Schwab/Tradier | REST + streamers | Same venue traits |
| Future venues | FIX adapter; native CME iLink 3/Cboe BOE; OPRA/MDP | Interfaces now, build later |
| Alerts | Telegram Bot API (reqwest), SMTP (lettre) | Off the trading path |
| Time | chrono + chrono-tz, exchange calendar, monotonic clock | i64 ns timestamps |
| Observability | tracing, Prometheus `/metrics`, hdrhistogram | Every stage measured |
| Secrets | OS keychain (`keyring`) | Never in files/logs/DB |
| Desktop | Tauri 2 shell; engine as OS service (launchd/systemd/Windows Service) | Closing window never stops protection |
| Updates | Tauri updater, ed25519-signed manifest; stable/beta/nightly | Apply only when flat or market closed; rollback on failed health check |
| UI | React 19, TypeScript 5 strict, Vite, Node 22 LTS | |
| UI state | Zustand (live projections), TanStack Query (req/resp) | One WS client |
| Charts | uPlot | |
| Forms | react-hook-form + zod (generated from config manifest) | |
| Tests | cargo test, proptest, insta, criterion, replay harness; Vitest, RTL, fast-check, Playwright + axe | No skips |
| Build | `cargo xtask` | One entry point |
| CI/CD | GitHub Actions matrix (macOS arm64/x64, Windows x64, Linux x64/arm64), signing + notarization | One tag → one release |
Not used: Python, Docker for customers, Redis, Kafka, microservices, ORM, floats for money.

### 2. Latency
Internal budget (feed packet in → bytes on venue socket):
| Stage | p50 | p99 | p99.9 |
|---|---|---|---|
| Parse + normalize feed msg | 5 µs | 20 µs | 40 µs |
| Quote book publish (seqlock) | 0.5 | 2 | 5 |
| Incremental indicator update | 1 | 5 | 10 |
| Rules + VOG lookup (precomputed at bar close) + risk rails | 3 | 15 | 30 |
| Sizing on live price | 0.5 | 2 | 5 |
| Build order from pre-armed template | 0.5 | 2 | 5 |
| Journal append (mmap, no fsync) | 1 | 5 | 15 |
| Venue encode + socket write | 5 | 30 | 80 |
| **Signal → wire total** | ≤20 µs | ≤100 µs | ≤250 µs |
| **Fill → protective order on wire** | ≤15 µs | ≤100 µs | ≤250 µs |
| Committed event → UI render (local) | ≤16 ms | ≤50 ms | ≤100 ms |
| Config HOT apply → effective | | ≤1 s | |
| UI cached page switch | | ≤100 ms | |
Venue classes: **A** Broker API from customer machine (IBKR TWS, Tastytrade, Schwab, Tradier) — measured and shown per broker (signal→ack, ack→fill); physics floor often >10 ms network to Chicago. **B** FIX/DMA (future) — signal→fill < 10 ms for marketable orders. **C** Native exchange co-located (future) — < 1 ms. Measurement: per-stage monotonic ns stamps in `PipelineTrace` per decision/order; HDR histograms per stage and venue on Health; CI benchmark fails on >10% p99 regression.

### 3. System design
Process: one `intellect-engine` OS service + Tauri shell/React UI (or browser at localhost). Mermaid diagram: UI ⇄ Edge I/O (Tokio: API, venue sockets, alerts, storage) ⇄ SPSC rings ⇄ Hot core (MarketHub, SignalEngine, AccountAuthority×N) → journal segments → projector → state.db/config.db/market.db/app.db; Edge ⇄ brokers, DXLink, Telegram/SMTP.
Crates (9 + xtask, dependencies point downward only, CI-enforced):
| Crate | Responsibility | Depends on |
|---|---|---|
| core | IDs, fixed-point, time, instrument/contract identity, reason codes, errors, config schema; no I/O | — |
| market | MarketHub: quote book, chains, bar builder, indicator library | core |
| signal | Scanners, OSS, strategy lanes, VOG, sizer — pure | core, market (read) |
| account | AccountAuthority: OMS, ledger, protection, shields, ladder, closure, receipts, wealth postings, risk rails | core |
| venue | ExecutionVenue + MarketFeed traits; adapters ibkr, tastytrade, schwab, tradier, sim (later fix, native) | core |
| store | Journal segments, projector, SQLite writers, migrations, backups | core |
| notify | Alert policy + dispatcher, Telegram, email | core |
| api | Axum routes, WS fan-out, owner login | core |
| engine | Binary: wiring, supervisor, ModeController, ConfigAuthority, PortfolioGuard, Doctor, updater bridge | all |
Threads: feed threads (pinned, parse → quote book); signal thread (pinned; evaluates on subscribed ticks/bar close; emits EntryIntent to account input ring); one AccountAuthority thread per (venue, account, env) — single loop draining in order: venue events, commands, intents, quotes for held contracts, timers; **all state changes for that account happen there**; edge Tokio for sockets/API/WS/alerts/projector/storage. Determinism: same ordered input → same output (replay, shadow, tests).
Durable intent without slowing send: (1) append intent to mmap journal; (2) send with deterministic client order ID = our order_id; (3) background group commit fsync ≤1 ms or 64 KB; (4) after crash, replay journal and query each venue by client order ID; not-found stays UNKNOWN and blocks entries on that exposure until reconciled.

### 4. Canonical identities and types
| Concept | Form | Rules |
|---|---|---|
| InstrumentId | SPX, SPY, ES, NQ, QQQ, IWM, VIX | From registry |
| ContractId | `CLASS:UNDERLYING:YYYYMMDD:STRIKE:RIGHT` e.g. `SPXW:SPX:20261112:5900:C` (changed 2026-11-13, review B05; see spec 05) | Only identity of an option; broker IDs are mappings |
| ExposureKey | `venue:account:ContractId` | Protection, quarantine, reconciliation scope |
| TradeId | UUIDv7 (short display `T-7F3K2Q`) | Created only when an order is about to be sent |
| OrderId | UUIDv7; sent as client order ID (base32, trimmed to broker limit) | Broker order id is a mapping |
| ExecId | Broker execution id | Dedupe key |
| CommandId / IdempotencyKey | UUIDv7 / deterministic hash | Same key twice → no second effect |
| EventId | UUIDv7 per journal record | Distinct from idempotency key and payload hash |
| DecisionId | UUIDv7 per signal evaluation | Rejected signals create no trade |
| ReceiptId + revision | UUIDv7 + int | Revisions never edit earlier ones |
| ConfigVersion | Monotonic int + SHA-256 | Each trade stores its entry version |
| Px/Qty/Money | i64 µ$ / i64 / i128 µ$ | Strings on wire |
| Time | ts_ns UTC + mono_ns; session date in exchange TZ | Hold time in market time |
Closed enums: TradeOrigin = STRATEGY|MANUAL|EXTERNAL; ManagementPolicy = SYSTEM_MANAGED|USER_MANAGED|PROTECTION_ONLY|UNRESOLVED; Book = LIVE|PAPER|DRY; Shield = RAPID|DAY; ReasonCode = one registry, each with text + evidence schema.

### 5. Single-Authority Laws V2
L1 One AccountAuthority per (venue, account, env) is sole writer of orders, fills, positions, lots, protection, shield state, lifecycle, closure, receipts, ledger postings (private state on own thread; second writer cannot compile).
L2 Only venue adapters call native broker/exchange APIs; only the AccountAuthority dispatcher calls adapters (venue crate sole SDK dependency; constructors visible to engine only).
L3 Only MarketHub writes quotes, chains, bars, feed quality (readers get immutable snapshots).
L4 Only ConfigAuthority writes effective config (draft→validate→apply→effective version).
L5 Only ModeController sets environment, Dry Run, kill switch, entry gates.
L6 Scanners, OSS, strategies, VOG, sizer, shield rules are pure functions (signal crate has no I/O/storage deps).
L7 P&L exists only as ledger postings by the AccountAuthority (lint for P&L arithmetic outside account::ledger).
L8 CLOSED_FINAL only with broker-zero evidence and final fees; absence alone never closes.
L9 Journal is the only truth; DBs are rebuildable projections (`xtask rebuild-projections` + byte-equality test).
L10 Each DB file has exactly one writer thread.
L11 Every automated exit goes through protection desired-state; shields/ladder return ProtectionChange values only.
L12 Only PortfolioGuard grants cross-account risk budget; accounts spend granted slices locally.
L13 Alerts read committed events only and never block (bounded queue → audited SUPPRESSED).
L14 One concept, one implementation (one indicator lib, tick grid, reason registry, terminal-state set).

### 6. Trade lifecycle and state machines
6.1 Automated trade sequence (write as Mermaid sequenceDiagram): MarketHub tick/bar → SignalEngine (scanner/OSS → strategy → VOG → size = Decision) → EntryIntent → AccountAuthority (risk rails + budget slice from PortfolioGuard) → journal TradePlanned+OrderCreated → venue PlaceOrder(client_id=order_id) → Ack → Fill(200 of 1000) → journal FillConfirmed+LedgerPosting → protection desired 200 @ target → PlaceProtectiveSell(200) → events to UI/alerts → shields evaluate each quote for held contracts → exit fills → position 0 → query broker (broker-zero evidence) → TradeFlat + Receipt PROVISIONAL → commission report → Receipt FINAL + WealthPosting.
6.2 Manual trade: same authority, origin MANUAL, policy USER_MANAGED; no shields/auto exits except target sell when operator enables TRG; operator may set PROTECTION_ONLY to enable shields.
6.3 Decision FSM: RECEIVED → EVALUATING → APPROVED | SUPPRESSED(reason). Gate order, each recording PASS/FAIL/SKIP + values: (1) session & trade window (2) signal cooling (3) strategy rules (4) strike selection (5) VOG (6) sizing (7) risk rails (8) mode (entries enabled, Dry book). Only APPROVED creates EntryIntent.
6.4 Trade-cycle FSM:
| From | Event/guard | To |
|---|---|---|
| — | EntryIntent accepted / manual order | PLANNED |
| PLANNED | Entry order sent | ENTRY_WORKING |
| ENTRY_WORKING | First confirmed fill | OPEN |
| ENTRY_WORKING | Cancel/reject/expire with 0 fills | ABANDONED (terminal) |
| OPEN | More entry fills | OPEN (protection grows) |
| OPEN | Exit decided (target fill start, shield, manual exit) | EXITING |
| EXITING | Position not 0 | EXITING |
| EXITING/OPEN | Ledger qty 0 AND broker position 0 | FLAT_PENDING_FINAL (receipt PROVISIONAL) |
| FLAT_PENDING_FINAL | Fees final or fee timeout | CLOSED_FINAL (terminal; receipt FINAL; wealth posting) |
| CLOSED_FINAL | Late correction | CLOSED_FINAL + receipt REVISED n+1 |
| any non-terminal | Broker vs ledger mismatch | overlay RECONCILING (entries blocked on that ExposureKey; alert) |
6.5 Order FSM:
| From | Event | To |
|---|---|---|
| — | Created | CREATED |
| CREATED | Written to socket | SUBMITTING |
| SUBMITTING | Ack | ACKED |
| SUBMITTING | Timeout no answer | UNKNOWN (no blind retry; query by client id) |
| SUBMITTING/ACKED | Reject | REJECTED (terminal) |
| ACKED | Partial fill | PARTIAL (still live coverage) |
| ACKED/PARTIAL | Full fill | FILLED (terminal) |
| ACKED/PARTIAL | Cancel sent | CANCEL_PENDING (can still fill) |
| CANCEL_PENDING | Cancel confirmed | CANCELLED (terminal) |
| ACKED/PARTIAL | Amend sent | REPLACE_PENDING → ACKED or REJECTED |
| UNKNOWN | Reconciled | true state |
| any | Venue expiry | EXPIRED (terminal) |
6.6 Protection FSM per ExposureKey: required = attributable_open_qty − confirmed_exit_qty; working = Σ remaining qty on live protective orders. States NONE (required 0), OBLIGATED (required>0, nothing placed, fill→wire timer running), PLACING, COVERED (working = required, exactly one live protective order), PARTIAL_COVER/GAP (alarm, repair now), OVER (critical, cancel excess), EXIT_MODE (stop ladder). Venue change strategy: IBKR amend in place; others place-new → ack → cancel-old; no amend within 1 tick; qty AND price change → cancel-replace. Unknown state → place nothing, report PROTECTION_STATE_UNKNOWN with missing evidence.
6.7 Shield FSM per trade (durable): ARMED → [TIME_STOP_FIRED(GREEN|RED)] → [EXTENDED] → [SOFT_STOP_DONE] → [EXTENSION_LOSS_DONE] → EXITING; hard stop and max hold can reach EXITING from any state. Evaluated on every quote + 100 ms timer, in order: (1) Hard stop always armed, any age; price = fresh bid (≤15 s), else marketPrice, else stale bid, each named; loss ≥ hard_stop_pct → stop ladder. (2) Max hold: effective max = time_stop + extension if trail set else max_hold_minutes; action market_sell | breakeven_plus (+1%) | custom_pct. (3) Before time_stop_minutes only target + hard stop. (4) At/after time_stop: a stale-sell rescue (resting limit > current×(1+gap) → market); b soft stop (loss ≥ soft_stop_pct → target to entry − modify_pct); c time stop once (GREEN → entry + trail_pct, profit lock, extend; RED → entry + negative_trail_pct); d extension loss once if enabled (still negative in window → entry − extension_loss_pct). (5) Profit lock blocks later loss reprice.
Stop ladder FSM: RUNG0 (bid − 2 ticks) → RUNG1 → RUNG2 → RUNG3, each re-priced from fresh bid every 1 s, never upward → MKT → DONE; missing evidence (no fresh bid, no valid rung price, position not seen) → MKT immediately, named.
Shield defaults (editable):
| Field | Rapid | Day (default) |
|---|---|---|
| hard_stop_pct | 0.20 | 0.60 |
| time_stop_minutes / trail_pct / negative_trail_pct | 6 / 0.03 / 0.01 | 15 / 0.05 / 0.02 |
| extension_minutes / extension_loss_enabled / pct | 2 / off / 0.06 | 5 / off / 0.08 |
| soft_stop_enabled / pct / modify_pct | on / 0.25 / 0.20 | on / 0.30 / 0.25 |
| max_hold_minutes / action / custom_pct | 10 / market_sell / 0 | 60 / market_sell / 0 |
| stale_sell_enabled / gap_pct | off / 0.2 | on / 0.2 |
6.8 Other FSMs:
- Venue connection: DISCONNECTED → CONNECTING → AUTHENTICATED → SYNCING (reconcile orders/positions/fills) → PROTECTION_SWEEP → READY; READY → DEGRADED | DOWN. Entries need READY; protection runs from SYNCING.
- Feed quality per instrument: WARMING → LIVE; >15 s no data → STALE (resubscribe); >60 s → DOWN (escalate); → RECOVERING → LIVE. Unchanged-but-live quote is not stale.
- Platform mode: BOOTING → REPLAYING → RECONCILING → READY; per-ExposureKey ENTRY_BLOCKED(reason); global EXIT_ONLY, HALTED (only DB integrity, journal failure, engine heartbeat), SHUTTING_DOWN. Boot readiness: fresh underlying (<5 s) + chain loading started.
- Config version: DRAFT → VALIDATED → APPLIED(effective) → SUPERSEDED; REJECTED(reason); ROLLED_BACK.
- Receipt: PROVISIONAL → FINAL → REVISED(n).
- Alert delivery: QUEUED → SENDING → SENT_TO_PROVIDER | RETRY_SCHEDULED | FAILED_PERMANENT | SUPPRESSED(reason).
- Update: AVAILABLE → DOWNLOADED → WAITING_SAFE_WINDOW (flat or market closed) → BACKUP → MIGRATE → HEALTH_CHECK → ACTIVE | ROLLED_BACK.
- Spread plan: PLANNED → COMBO_WORKING → OPEN → EXITING → FLAT_PENDING_FINAL → CLOSED_FINAL; unsupported combo or partial-leg mismatch → LEG_EXPOSURE_ALERT (critical, operator action).

### 7. Accounting and ledger
Accounts (per Book and venue account): Cash; Position:{ContractId} (at cost); Fees:Commission; Fees:Exchange; RealizedPnL; Deposits; Withdrawals; SizingCredit (non-money).
Postings (Σ debit = Σ credit):
| Event | Debit | Credit |
|---|---|---|
| BUY fill q@p | Position (q·p·mult) | Cash |
| SELL fill q@p, FIFO lot cost c | Cash (q·p·mult) | Position (q·c·mult) + RealizedPnL (difference) |
| Commission/fee f | Fees | Cash |
| Fee correction Δ | Fees/Cash by sign | Cash/Fees |
| Deposit / withdrawal | Cash / Withdrawals | Deposits / Cash |
| Plan-floor credit | SizingCredit | memo (non-money) |
FIFO lots per (account, contract, trade); partial entries and exits are independent signed executions. Net P&L = realized − allocated fees. Return % = net ÷ entry premium cost (DECISION_PENDING). Hold time per lot and per cycle (first entry → last exit), seconds, market time. Projections rebuilt from journal; two replays byte-identical. Reconciliation every 5 s and on reconnect per ExposureKey; mismatch → RECONCILING overlay + alert; missing fills recovered from broker execution history, never guessed.
Worked example (required fixture): BUY 1000 @ 4.00; 200 fill → protection 200 @ 4.12 (+3%); 200 sell @ 4.12 → realized 200×0.12×100 = $2,400 before fees; 300 more fill @ 4.00 → protection 300 @ 4.12, 500 entry still working; receipt has per-lot detail, VWAPs, fees, net, hold times.

### 8. Database
| Store | Contents | Writer | Retention |
|---|---|---|---|
| journal/ segments | All domain events, ordered, CRC-checked | AccountAuthority, ConfigAuthority, ModeController via journal writer | Forever (compacted archives) |
| state.db | Projections: trades, orders, executions, lots, positions, protection, shield state, receipts, ledger, decisions, wealth, alert outbox | Projector thread | Rebuildable |
| config.db | Config versions, effective pointer, audit log, instrument registry | ConfigAuthority | Forever |
| market.db | Option/underlying bars, contract cache, session calendar | MarketHub writer | 5 sessions option bars; 30 days underlying |
| app.db | Owner (Argon2 hash, TOTP), linked venues (metadata), update state, content packs, backup index | Engine app writer | Forever |
| OS keychain | Broker tokens/keys, Telegram bot token, SMTP password | keyring | |
Journal record: {seq u64, event_id, stream (acct:<venue>:<account>:<env> | config | mode), stream_seq, type, schema_version u16, ts_ns, mono_ns, causation_id, correlation_id, idempotency_key, payload (postcard), crc32c}.
state.db key DDL:
```sql
trades(trade_id PK, book, venue, account, origin, policy, strategy_id, decision_id, instrument, structure, state, shield, target_pct, config_version, opened_ts, closed_ts, receipt_id)
orders(order_id PK, trade_id, exposure_key, role /*ENTRY|PROTECT|EXIT|LEG*/, side, type, qty, limit_px, state, broker_order_id, filled_qty, avg_px, created_ts, updated_ts)
executions(exec_id PK, order_id, trade_id, contract_id, side, qty, px, ts_ns, venue_ts)
lots(lot_id PK, trade_id, contract_id, open_exec_id, qty_open, qty_remaining, cost_px, opened_ts)
positions(exposure_key PK, trade_id, qty, avg_cost, policy, protection_state, required_qty, working_qty)
ledger_entries(entry_id PK, event_id, book, ts_ns, kind)
ledger_lines(entry_id, account_code, debit, credit)  -- CHECK balanced per entry
receipts(receipt_id, revision, trade_id, status, gross, fees, net, return_pct, hold_s, payload, PRIMARY KEY(receipt_id, revision))
shield_state(trade_id PK, shield, time_stop_done, branch, profit_locked, soft_stop_done, extension_done, excursion_max, excursion_min)
decisions(decision_id PK, ts_ns, source, strategy_id, contract_id, outcome, reason_code, gates_json, trace_json)
wealth_postings(posting_id PK, plan_id, kind, amount, ref_trade_id, ts_ns)
alert_outbox(alert_id PK, event_id, severity, channel, template_id, status, attempts, last_error)
```
Integrity: FKs on; balanced-entry check; triggers reject UPDATE/DELETE on ledger tables; `PRAGMA integrity_check` at boot. Backups: encrypted daily (keep 14) + before every update; one-action restore.

### 9. Market data
Instrument registry fields: symbol, name, type (future/index/etf), exchange, currency, multiplier, strike_step, trading_class (SPXW), session hours (RTH/ETH/futures 24h), exchange TZ, settlement (cash/physical, AM/PM), expiry cut-off time, tick-grid tiers, per-venue tick overrides, data venue, execution venue, enabled, tradeable, scannable, display_order (SPX, SPY, ES, NQ, QQQ, IWM), color, icon. Seed values from V1 `instrument_migration.py` (ES 50/0.25/strike 5; SPX 100/SPXW/strike 5; NQ 20/strike 25; SPY/QQQ/IWM 100/strike 1; VIX not tradeable).
Tick grid (data, not code; on-tick price never changes — test):
| Instrument | Option tick |
|---|---|
| SPX/SPXW | 0.05 below $3.00, else 0.10 |
| ES | 0.05 <$5; 0.10 <$20; 0.25 <$100; 0.50 ≥$100 (Tastytrade override 0.25) |
| NQ | 0.05 <$100, else 0.25 (Tastytrade override 0.25) |
| SPY, QQQ, IWM | 0.01 |
Sources: DXFeed via Tastytrade owns option quotes/Greeks/history when linked (ES/NQ via futures-option streamer symbols); data venue per instrument; IBKR named fallback; every quote carries source time, receive time, age, quality. Bars: 2m, 5m, 15m each built separately from ticks or vendor candles (never 5m from 2m); origin precedence live > vendor history > snapshot; 5 sessions; burst reseed every 2 min 09:25–09:43 ET + 30-min top-up; fill complete only with ≥200 same-contract bars. Indicator library (one implementation): EMA (SMA-seeded, TOS-exact), SMA, Heikin-Ashi, Veera Moxy (ATR-normalized MACD 12/26/9, ATR 14 → MOM, ACCEL, ZERO), HMA, RSI, MACD, ADX/DI, Stochastic, VWAP, ATR; incremental; golden tests vs V1 values. Options intelligence: ATM IV, IV rank, HV20, expected move, put/call ratio, GEX profile + walls, strike zones, max pain (approx), Moxy aggregate Δ10–70.

### 10. Signals
- Underlying scanners + custom builder: declarative JSON rule sets (name, symbol, timeframe, direction, rules) from fixed catalogue: ema_cross, ema_cross_sustained, ema_relation, ema_slope, macd_cross, macd_relation, rsi_threshold, stoch_cross, stoch_relation, adx_threshold, vwap_relation, atr_expansion, consecutive_candles, price_vs_orb, price_vs_ema, vix_ema_relation, cross_market_sync, veera_*.
- OSS: Layer 2 option chart triggers ema_cross (live or bar close), ema50_pullback, ema_cross_then_sma18_retest, ema8_cross_then_ema21_pullback, moxy_aggregate_zero_cross; optional filters third EMA, SMA18, price vs EMA, Moxy, HA, fresh Moxy cross, EMA slope. Layer 1 underlying Veera rules via the same dispatch as strategies. Fields: instrument, direction, price band (default 2.50–5.00), timeframe (120 s), cooldown_seconds (consumed!), required history (one number drives fetch and gate). Best single strike per direction, nearest price-band middle.
- Veera rule keys (from V1 dispatch): spy_ema, vix_ema, macd, ema_slope, vix_21_200, adx_5m, daily_4_8_ema, stoch_10m, es_5_12_10m, nq_5_12_10m, qqq_5_12_10m, vix_12_5_10m, overextension_guard, spike_guard, trend_decision, volume, rvol, sma18 2m/5m/10m/30m, ha 2m/5m/10m/30m, moxy 2m/5m/10m/30m, ema 2m/5m, hma 2m/5m/15m/30m/1h.
- Strategy lane fields: scanner patterns, Veera rules + sub-options, direction, strike selection (delta target + tolerance table from V1 DeltaStrikePicker: base 0.03, ATM ≥0.45 → 0.02, ES/NQ near close 0.04, ES ETH OTM 0.12, ES RTH open OTM 0.04, SPX deep OTM 0.06, SPX border 0.30–0.34 → 0.06, ETF OTM 0.05), VOG config, shield, target %, wealth plan, trade windows, cooldown (per lane, scanner, symbol, direction; default 15 min), max concurrent, execution venue/instrument, after-hours ES-only routing.
- VOG: defaults min_bars 200, max_last_bar_age 10 min, fresh_bars 8; checks Moxy MOM/ACCEL/ZERO, EMA 8>21 and 21>50 (optional soft fan), HA lookback 2, optional SMA18 position/slope, overextension guard 20%, downtrend block, cross-retest set (fast 8, slow 21, window 15, line ema_or_sma, max_above 0, moxy_above_zero), timeframe 2m/5m. Outcomes GO; NO_GO(named failures); INSUFFICIENT_DATA → always REJECT; BYPASSED only with explicit bypass + badge. NO_GO cooldown per (strategy, strike, direction), default 300 s. Every decision logged with indicator values.
- Sizer: plan level (trade_start/T1/T2/T3 by milestone) × allocation % ÷ (live price × multiplier); rounding UP/DOWN/NEAREST; optional cap; seed floor; re-size if order price moves >1 tick after sizing.
- Risk rails (PortfolioGuard + AccountAuthority): max daily loss (owner and per account), max open positions, max per-contract qty, max orders/sec, fat-finger band vs NBBO, kill switch. Never block protection or exits.

### 11. Spreads
Structures: credit spread, iron condor (on), straddle, strangle (off), vertical debit. One plan, n signed legs (ratios, net credit/debit, width, multiplier, max loss). Native combos only (IBKR BAG, Tastytrade/Schwab/Tradier multi-leg); unsupported → COMBO_UNSUPPORTED, never legged. Exits: take-profit 50%, stop-loss 100%, EOD close 15:50, gamma shield 30 min, breach shield (warn at 3 strikes, auto-close). Close price 0 ≤ p ≤ width + tolerance else INVALID_SPREAD_CLOSE_PRICE and plan stays open. P&L only from per-leg executions. Automated spread lane (scanner/time-based entry, VIX pause > 35): DECISION_PENDING V2.0 vs V2.1.

### 12. Wealth models
Plans WM231K $1k, WM232K $2k, WM235K $5k, WM2310K $10k, WM2320K $20k, weekly ladder columns Week, Start, TradeStart, T1, T2, T3, Held%, HeldAmt, Profit, EndWeek, W%, Withdraw, Roll, CumWithdraw, Total, Phase, Notes (seed from V1 CSVs as fixtures). Capital changes only via wealth postings OPENING_BALANCE, TRADE_PNL, WITHDRAWAL, PLAN_FLOOR_CREDIT, RESET, MANUAL_ADJUST, REPAIR in the same journal transaction as CLOSED_FINAL. Book capital = opening + Σ money postings; sizing capital = book + sizing credit. Seed floor: working capital never below week-1 seed; full loss recorded, shortfall as PLAN_FLOOR_CREDIT. V1 sizing ceiling: DECISION_PENDING. DRY/sim never post to wealth.

### 13. Dry Run and modes
DRY-1 one switch per environment (paper, live), persisted, survives restart; live defaults ON at first install. DRY-2 `PUT /v1/mode/dry-run {environment, enabled}` with required `enabled` (no default); turning off in live needs UI confirm. DRY-3 when ON, automated entries run full pipeline; intent goes to SimBroker; instant fill at intent limit; close at same price. DRY-4 dry trades journaled in DRY book: Analytics with 🧪, never Portfolio/wealth/reconciliation. DRY-5 never blocks manual orders, user cancels/modifies, protection or exit of real broker exposure. DRY-6 operational alerts carry 🧪 DRY RUN badge in paper and live. DRY-7 spreads simulated too. DRY-8 optional auto_dry_run_after_live_trade, default off. UI: env pill `PAPER · DRY RUN` / `LIVE · DRY RUN` / `PAPER` / `LIVE`; `🛡 DRY RUN ACTIVE` + `🔴 Go Live`, or `🔴 LIVE — REAL ORDERS` + `🛡 Enable Dry Run`; confirm dialog states manual orders always go to the broker.

### 14. Alerts
Event catalogue (versioned keys; INFO/WARNING/CRITICAL): strategy.approved/suppressed, vog.go/no_go/insufficient, order.entry.submitted/partial/filled/rejected, protection.working, shield.action, order.exit.filled, trade.provisional/final/revised; critical: protection.gap/over, order.unknown, venue.disconnected/recovered, reconcile.mismatch, latency.breach, journal.fsync_lag; operational: mode.dry_run_changed, config.applied/rejected, wealth.milestone, update.applied/rolled_back, doctor.warning. Lanes critical/trade/info with separate queues and quotas. Telegram paired with one-time token for this install's owner; email verified; typed templates with per-channel escaping; rate limit + dedupe per (event, channel); every attempt audited; provider failure never delays fills, protection, or journal.

### 15. Config (one schema)
Sections: Brokers & Routing, Instruments, Scanners (+custom builder), Option Strike Scanners, Strategies (VOG, shield, target, wealth plan per lane), Shields, Spreads, Wealth Models, Risk Rails, Alerts, Mode (paper/live, Dry Run), Updates & Backups, Owner Profile. Dropped from V1: Feature Toggles, System Tuning, Gates, Signal Pool/Cooling (folded into Strategies), Release Center, UI Themes, DB Hygiene. Manifest entry: {id, section, label, type, unit, min, max, default, help, scope (global|instrument|strategy|venue), activation (HOT|NEXT_TRADE|NEXT_FLAT|RESTART), affects_open_trades:false, ui_widget}. Generates Rust struct, zod schema, UI form, reference docs. Every field consumed (CI). Trades store entry config version.

### 16. API — one endpoint, one responsibility
Conventions: commands POST/PUT/PATCH/DELETE carry command_id + idempotency_key; answer 202 {command_id} or 4xx {reason_code, message, evidence}; outcomes on WS. Queries GET read projections. Handlers thin; each has a contract test.
| Group (owner) | Endpoint | Responsibility |
|---|---|---|
| Session (api) | POST /v1/owner | Create owner on first run |
| | POST /v1/session ; DELETE /v1/session | Log in ; log out |
| | PUT /v1/owner/totp | Enable/disable TOTP |
| System (engine) | GET /v1/system/status | Engine/mode/readiness summary |
| | GET /v1/system/version | Build + contract version |
| | POST /v1/system/restart | Restart (blocked in RTH unless confirmed) |
| | POST /v1/system/shutdown | Clean shutdown |
| Mode (ModeController) | GET /v1/mode | Environment, Dry Run, kill switch |
| | PUT /v1/mode/environment | Paper/live |
| | PUT /v1/mode/dry-run | Dry Run per environment |
| | PUT /v1/mode/kill-switch | Engage/release |
| Venues | GET /v1/venues | Brokers + state |
| | POST /v1/venues/{venue}/link ; DELETE …/link | Store/remove credentials (keychain) |
| | POST /v1/venues/{venue}/connect ; …/disconnect | Open/close session |
| | GET /v1/venues/{venue}/accounts | Accounts + balances |
| Routing (ConfigAuthority) | PUT /v1/routing/{instrument} | Data + execution venue per instrument |
| Market (MarketHub) | GET /v1/market/quotes?symbols= | Underlying quotes |
| | GET /v1/market/expiries/{symbol} | Expiries |
| | GET /v1/market/chain/{symbol}?expiry= | Chain + Greeks |
| | GET /v1/market/bars/{contract_id}?tf=&sessions= | Bars any contract |
| | GET /v1/market/feed-health | Feed quality |
| | PUT /v1/market/focus | Switch trading instrument (conflicts → 409 + list) |
| Options intel | GET /v1/options/{symbol}/intelligence | IV regime, EM, PCR, GEX, zones |
| | GET /v1/options/{symbol}/moxy-aggregate | Call/put Moxy aggregate |
| | GET /v1/options/{symbol}/readiness | VOG-ready, Moxy-warm, history counts |
| Orders (AccountAuthority) | POST /v1/orders/preflight | Risk check → one-time preflight token |
| | POST /v1/orders | Place single-leg (token or Quick mode) |
| | PATCH /v1/orders/{order_id} | Modify price/qty |
| | DELETE /v1/orders/{order_id} | Cancel one |
| | POST /v1/orders/cancel-all | Cancel all working |
| Spreads | POST /v1/spreads/preflight | Combo risk check + token |
| | POST /v1/spreads | Place spread |
| | POST /v1/spreads/{trade_id}/close | Close spread |
| Positions | GET /v1/positions | Positions + protection state |
| | POST /v1/positions/{exposure_key}/limit-exit | Limit exit |
| | POST /v1/positions/{exposure_key}/flatten | Market exit |
| | POST /v1/positions/flatten-all | Exit all |
| | PUT /v1/positions/{exposure_key}/policy | Set management policy |
| Trades | GET /v1/trades ; GET /v1/trades/{id} ; GET /v1/trades/{id}/timeline ; GET /v1/receipts/{id} | List ; detail ; timeline ; receipt + revisions |
| Portfolio | GET /v1/portfolio/summary ; GET /v1/portfolio/growth | Per-broker balances/today P&L ; growth series |
| Wealth | GET /v1/wealth/plans ; GET …/plans/{plan}/ladder ; GET …/plans/{plan}/journal ; PUT /v1/wealth/active-plan ; POST /v1/wealth/withdrawals ; POST /v1/wealth/adjustments | Plans ; ladder ; postings ; select ; withdrawal ; audited adjustment/reset |
| Signals | GET /v1/scanners ; GET /v1/decisions ; GET /v1/decisions/{id} | Scanners+OSS status ; decision log ; gate detail |
| Analytics | GET /v1/analytics/strategy-performance ; /funnel ; /blockers ; /attribution ; /timing ; /excursions ; /daily-report | One view each |
| Config (ConfigAuthority) | GET /v1/config/schema ; GET /v1/config/{section} ; PUT …/{section}/draft ; POST …/{section}/validate ; POST …/{section}/apply ; POST …/{section}/rollback ; GET …/{section}/versions ; GET /v1/config/export ; POST /v1/config/import | One step each |
| Alerts (notify) | GET /v1/alerts/inbox ; POST /v1/alerts/{id}/ack ; POST /v1/alerts/telegram/pair ; POST /v1/alerts/email/verify ; POST /v1/alerts/test ; GET /v1/alerts/deliveries | One each |
| Health | GET /v1/health ; GET /v1/health/invariants ; GET /v1/health/latency ; POST /v1/doctor/run ; GET /v1/doctor | One each |
| Maintenance | POST /v1/backups ; GET /v1/backups ; POST /v1/backups/{id}/restore ; POST /v1/support-bundle ; GET /v1/updates ; PUT /v1/updates/channel ; POST /v1/updates/apply ; GET /v1/content-packs ; POST /v1/content-packs/{id}/import | One each |
WebSocket /v1/live: client `{op:"subscribe", topics:[…]}`; server per topic `snapshot` then `delta` with envelope `{v, topic, seq, ts_ns, data}`; seq gap → resync topic. Topics: system, mode, venues, quotes:{symbol}, chain:{symbol}:{expiry}, bars:{contract}:{tf}, orders, positions, protection, trades, receipts, decisions, scanners, wealth, alerts, health, latency, config. P&L coalesced ≤10/s.

### 17. Invariants (tiers HALT / SCOPE / REPORT / HEAL)
journal_append_failures 0 HALT; database_integrity ok HALT; engine_heartbeat_age <2 s HALT; unprotected_exposure_seconds_over_budget 0 SCOPE; protection_over_coverage 0 SCOPE; unknown_orders 0 SCOPE; oversell_events 0 SCOPE; reconcile_mismatches 0 SCOPE; ledger_unbalanced_entries 0 HALT; wealth_drift 0 REPORT; fill_to_protection_p99 ≤100 µs REPORT; feed_stale_instruments 0 HEAL; alert_critical_backlog <10 REPORT.
PR template = 12 questions: second writer? fail-open? memory-only state? single-sell affected? P&L outside ledger? close without broker-zero? replay duplicates? restart loses safety state? touches USER_MANAGED without user command? test double exposes capability production lacks? one concept twice? new config field unconsumed?

### 18. Security
Owner login Argon2id + optional TOTP; HttpOnly session cookie; API bound to 127.0.0.1; CSRF protection. Secrets only in OS keychain; logs auto-redacted; account numbers masked in alerts. No database ever ships; templates via signed content packs. Installers, updates, content packs signed (ed25519, Apple notarization, Windows Authenticode). One active engine per broker account (fencing).

### 19. Install, update, release
Installers .dmg (notarized), .msi, .AppImage/.deb. First-run wizard: owner → paper default → link brokers (optional) → pair Telegram/email (optional) → import starter pack. Engine service labels `com.intellect.v2.*`. Data dir: `~/Library/Application Support/IntellectV2`, `%APPDATA%\IntellectV2`, `~/.local/share/intellect-v2`. Release: `git tag v2.x.y` → CI matrix build/test/sign/publish/manifest; staged rollout 10%→50%→100%, pausable; apply only in safe window (update FSM) with auto rollback. Content packs signed/versioned (instrument registry, strategy/OSS/VOG templates), no app release needed, never overwrite owner edits. Support bundle: redacted logs + config + journal extract + Doctor report. Release notes from commits shown as in-app "What's new". Crash reports/telemetry opt-in, anonymous, never account numbers or prices. Licensing behind one interface, OFF for now.

### 20. Testing
(1) unit tests per FSM transition, shield rule, ladder step, tick rounding, posting rule; (2) property tests: balanced ledger, no oversell, ≤1 protective order per ExposureKey, duplicate fill no effect, ≤1 trade per signal, spread leg conservation, deterministic replay; (3) golden tests: indicators, VOG, sizer vs V1-captured values; (4) replay suite: recorded sessions + every V1 lessons-register incident fixture; (5) venue conformance per order type (place, amend, cancel, combo, partial, reject, disconnect, unknown) with CERTIFIED/LIMITED/UNSUPPORTED/NOT_TESTED; (6) fault injection: crash before/after journal append, crash during unacked send, disk full, venue disconnect, feed stall, alert provider down; (7) performance: criterion + HDR gates; (8) UI: Vitest, Playwright every control and scenario, visual baselines 1440/1280 px, axe, render budget, network guard; (9) shadow mode vs V1 with decision diff report before live. Certification order SPX → SPY → ES → NQ → QQQ → IWM.

### 21. UI (Intellect DNA, 7 pages)
DNA: navy gradients `#111d33 → #0c1525 → #0a1220`; one gold `#c9a84c`; green `#4ade80`, red `#f87171`, amber `#fbbf24`, cyan `#7dd3fc`, purple `#a78bfa`; text `#e5edf7`, muted `#8ea0b8`; monospace tabular numbers ('SF Mono','Fira Code',Consolas fallback; bundle fonts locally incl. the Veera stamp script — no Google Fonts); 8–9 px uppercase micro-labels; SectionCard with gold top hairline; HeroCard; PageHeaderChip tones neutral/live/warn/offline; StatusBadge; DataTable (virtualized); Modal; Toast. Shell: 80 px sidebar (brand mark green/red candles + INTELLECT; nav Manual · Positions · Portfolio · Options · Analytics · Config · Health; gold active state; version chip; Veera stamp); AppPageHeader (brand, title, env badge, chips); SystemControlBar (env pill, Online, Dry Run status + toggle, Restart, Shutdown, Sign out); connection-lost banner; toasts; mock mode permanent banner `SIMULATED DATA — NO LIVE TRADING / NO MESSAGES SENT`; keep-alive pages; default landing Health.
Pages:
- **Manual** (grid rows auto auto 1fr auto): header chips Broker, Kill, DRY RUN, underlying (⚠ parity-implied), VIX gauge, Trend badge, P&L summary; row 2 instrument tabs (SPX, SPY, ES, NQ, QQQ, IWM), SafetyBar, ATM IV card, BrokerBar (4 brokers with DATA/EXEC roles), ⚡ Quick toggle; three columns 300px | 1fr | 340px: underlying QuickChart (2m/5m/10m/15m, EMA21/100, VWAP, HA, Moxy panel with MOM/ACCEL/ZERO badges) | option chain (CALLS Δ Bid Ask | STRIKE | PUTS Bid Ask Δ; ATM; Moxy badge; 👁 chart for |Δ| 0.10–0.70; T/M/W spread pill; position/order markers; health pill LIVE/DELAYED/STALE/FROZEN; re-center) | SINGLE/MULTI: DirectionCard + ScalpPanel (CALL/PUT, ⇄ flip, strike card with tick-age badge (green <5 s, amber <60 s, red), Δ/✎ toggle, Δ presets 0.10–0.50, BID → ENTRY → TARGET, DISC 0/5/10/15/custom, CAPITAL with cost bar, QTY AUTO/MAN ±, PROFIT TARGET 5/10/15/25/40/50 in % or $ with tick-snap drift note, TRG, LMT/MKT, BUY {qty} @ ${limit}) or SpreadPanel (credit_spread, iron_condor, straddle, strangle; direction; delta presets; CHAIN/MID → CREDIT/DEBIT → TARGET; WIDTH; capital; qty; target; LMT/MKT; submit); bottom strip Working Orders (Trade#, Contract, Action+Type, Qty partial (filled/total), Entry, Limit inline edit, Bid, Ask, Status, Brk, Modify/Cancel; Cancel All) and Positions (Trade#, Contract, Qty, Entry, Limit, Δ Tgt, Bid, Ask, P/L%, P/L$, limit exit, market exit, 👁; Flatten All). Dialogs: ConfirmDialog (preflight checks, blocked reasons, summary, live-bid drift, Esc/Enter), Modify Limit (snap to live bid), instrument-switch conflict + switching banner, OptionChartModal (2m HA, EMA 8/21/50, SMA18, Moxy, B/A/Mid, OHLC, bar count). Hotkeys ?, Esc, Shift+X, Shift+F (legend). Tick grids from registry.
- **Positions**: hero strip (Net P/L, Positions, Working Orders, Capital start → now, If Targets Fill, Time Left, Cancel All, Flatten All); working orders table; open positions with badges CLOSING, 🔒 profit-locked, 🛡 covered, partial coverage, ⚠ no sell, 👤 manual, buy filling, shield + next rule + ETA, P/L progress bar; spread positions section (legs, net credit, P&L ring, exits, leg drawer); session intelligence cards (Scoreboard, Target Distance, Time & Urgency); Modify/limit-exit/confirm dialogs.
- **Portfolio** (+Wealth tab): overview for 4 brokers (Net Liq, Buying Power, Today P/L, Positions, Cash, Day Trades); account growth chart; trade history receipts (#, Contract, Strategy, Dir, Qty, Entry VWAP, Exit VWAP, Gross, Fees, Net, %, Entered, Held, Brk, status PROVISIONAL/FINAL/REVISED) + receipt/timeline drawer; trade stats (Win Rate, Profit Factor, W/L, Avg Winner/Loser, Total P/L); Wealth tab: plan selector (5), hero with week grade S–F, stage bar Start → T1 → T2 → T3, growth plan table, wealth journal, withdrawal preview, book vs sizing capital.
- **Options**: header chips (feed, Greeks LIVE/STALE, expiry); master signal strip; cards IV Regime, Expected Move, P/C Ratio, GEX, Strike Zones; Veera Moxy aggregate calls/puts + interpretation grid; OSS panel (per scanner: enabled, instrument, direction, trigger mode, timeframe, price band, cooldown remaining, last signal, signals today) + signal tape; VOG decision log (GO/NO_GO/INSUFFICIENT with named reasons + indicator values); strike chart workspace (any strike, 2m/5m/15m, HA, EMA 8/21/50, SMA18, Moxy, bar-origin shading, warming state); data quality panel (VOG-ready ≥200 bars, Moxy-warm, 5-session history, backfill).
- **Analytics**: operator summary; today's strategy P/L; strategy performance; date presets Today/7D/30D/All; timing heatmap; conversion funnel Signals → VOG → Submitted → Filled → Profitable; blocker analysis; attribution by VIX/hour/regime; trade learning table with filters (instrument, exit type, direction, environment, broker, **book LIVE/PAPER/DRY**); daily report; MFE/MAE; timeline drawer.
- **Config**: all §15 sections; save/validate/apply bar, version badge (draft/effective/pending), diff, rollback, audit log, export/import; alert previews per channel + Test Send ("MOCK — not sent" in mock); Updates (channel, What's new) and Backups; Doctor link.
- **Health**: control cluster (env, Dry Run, Restart with readiness steps, Shutdown); engine status; broker cards with connection FSM; feeds per instrument with age; market data slots; prices table + sparklines; chain/bar cache status; invariants panel; latency histograms per stage and per venue class; alert delivery health; storage health; Doctor report.

### 22. V1 Gold Register (keep; each mapped to a requirement and test)
1 single-sell invariant, fill → protection obligation, partial sell = live coverage, required_exit formula; 2 IBKR amend vs place-then-cancel, no amend within 1 tick, qty+price → cancel-replace (Error 201); 3 two shields with durable state, hard stop always armed on fresh bid, stop ladder, market-time hold; 4 Dry Run asymmetry (entries only; never protection/manual/cancels; badged alerts; auto-dry-run option); 5 VOG, OSS two layers, Veera Moxy, TOS-exact EMA, trend decision gate, VIX regime, signal cooling key, delta tolerance table; 6 DXFeed owns option history, 5-session seed + burst reseed, bar-origin precedence, fresh/last-bar-age checks, canonical contract index; 7 feed liveness 15 s/60 s, boot readiness gate, RTH restart blackout; 8 broker-zero closure, absent ≠ closed, orphans → UNRESOLVED, per-key quarantine, split protection vs entry readiness; 9 execution broker persisted per trade, fail-closed no fallback; target % resolved at entry, fail-closed if missing; 10 capital only with ledger row, seed floor + PLAN_FLOOR_CREDIT, sim never in wealth, live-price sizing with re-ask; 11 serialized Tastytrade token; spread close-price bounds; no improvised legging; 12 named refusals, invariant tiers, 12-question review; 13 UI: Quick Buy, preflight confirm with drift, T/M/W pill, parity-implied underlying, instrument switch conflict + pinned protection, after-hours ES badge, keep-alive pages, hotkeys; 14 per-stage PipelineTrace in ns.
Also write `17b-v1-lessons.md`: each V1 incident (27 stacked sells/Error 201; SPG oversell S42246; target 6%→2% drift; UNKNOWN blocking all protection; orphan unprotected; stale portfolio oversell; duplicate wealth; conId=0 on 92% of trades → VOG 0/200; OSS cooldown_seconds inert; OSS vs engine Moxy default mismatch; dry-run refusing protection M08338A8F −$1,240; 0.35 floor overriding 65% stop; marketPrice-first stop pricing S33FD5B67; round_to_tick 2.40→2.35; local import shadowing broke on_order_filled; WM232K sim trades in wealth; seed shipping passwords + bot token) → V2 rule → V2 test ID.

### 23. V1 isolation
V2 only in `/Users/veera/Intellect-V2`; nothing written to `Intellect-FinLab-Dev`; no git there; V1 read-only. Own ports (UI dev 5273, engine 8710), data dir, service labels. No V1 DBs/keys/env copied. Phase 2: distinct IBKR clientId range; refuse a broker account V1 is trading unless explicitly enabled.

### 24. Decision register (DECISION_PENDING)
1 return % denominator; 2 V1 wealth sizing ceiling; 3 confirm for Shift+X/Shift+F in live; 4 fee timeout before FINAL; 5 automated spread lane V2.0 vs V2.1; 6 IBKR `ibapi` crate vs own client; 7 ES option expiry cut-off time; 8 licensing (interface built, off).

### 25. Mock scenario catalogue (Phase 1; SPX-first)
NORMAL_SESSION; BUY_PARTIAL_FILL_PROTECT (SPX 1000 → 200 filled, protection grows, 300 more); TARGET_HIT; SHIELD_HARD_STOP_LADDER_TO_MKT; TIME_STOP_PROFIT_LOCK; SOFT_STOP_REPRICE; MAX_HOLD_EXIT; CANCEL_REPLACE_FILL_RACE; SPREAD_CREDIT_ENTRY_EXIT; SPREAD_PARTIAL_LEG_REFUSED; OSS_SIGNAL_VOG_GO; OSS_SIGNAL_VOG_NO_GO; VOG_INSUFFICIENT_DATA_REJECT; DRY_RUN_PIPELINE; DRY_RUN_MANUAL_BYPASS; DRY_RUN_PROTECTS_REAL_EXPOSURE; STALE_FEED_BLOCKS_ENTRY; BROKER_DISCONNECT_WITH_OPEN_ORDER; INSTRUMENT_SWITCH_PINNED_PROTECTION; CONFIG_APPLY_REJECT_ROLLBACK; WEALTH_5_PLAN_PROGRESSION; LATE_FEE_CORRECTION_REVISED; ALERT_TELEGRAM_FAIL_RETRY; RESTART_RECONCILE. Then repeat core trading scenarios for SPY, ES, NQ, QQQ, IWM in that order.

## D. Repository layout
```
Intellect-V2/
  README.md                (purpose, V1 isolation rules, how to run the UI)
  docs/PLAN.md             (this plan verbatim)
  docs/spec/               00-index … 27-phase-2-slices (see tasks)
  docs/adr/                0001-rust-engine … 0010-licensing-interface
  docs/ui/dna.md, docs/ui/wireframes/{shell,manual,positions,portfolio,options,analytics,config,health}.md
  scripts/check-spec.mjs
  ui/                      Vite React app (port 5273)
    src/app/ src/dna/ src/pages/{manual,positions,portfolio,options,analytics,config,health}/
    src/contract/ src/client/{IntellectClient.ts,mock/,live/} src/mock/{fixtures,engine,market,scenarios}/
    tests/{unit,e2e,visual}/
    UI_FEEDBACK.md
  engine/                  (Phase 2 only — do NOT create in Phase 1)
```
ADRs 0001–0010: 0001 Rust engine (no Python); 0002 AccountAuthority actor per account; 0003 fixed-point money; 0004 mmap journal + group commit + deterministic client order IDs; 0005 ts-rs contract; 0006 venue classes A/B/C; 0007 Tauri shell + OS service; 0008 mock engine in Web Worker behind IntellectClient; 0009 single-owner install + content packs (no shipped DB); 0010 licensing interface (off).

## E. TASK BREAKDOWN (Phase 1)

**Task 1: Repo, goal, requirements, architecture, laws**
- Objective: create `/Users/veera/Intellect-V2` (git init, .gitignore, README with isolation rules); save `docs/PLAN.md`; write `docs/spec/00-index.md` (how to review + "Why V2"), `01-goal-and-requirements.md` (EARS WHEN/SHALL with IDs grouped G, A, ACC, MD, SIG, PRT, SPR, WM, DRY, ALR, CFG, API, SEC, REL, UI, MOCK, PERF, TEST), `02-tech-stack.md`, `03-latency.md`, `04-architecture.md` (Mermaid process diagram, crates, threads, durability), `05-canonical-identities.md`, `06-single-authority-laws.md`, `22-gold-register.md`, `17b-v1-lessons.md`, `23-isolation.md`, `24-decisions.md`, ADRs 0001–0010.
- Tests: `scripts/check-spec.mjs` (Node, no deps) — unique requirement IDs; no placeholder words; every gold and lesson item references a requirement ID and a planned test ID; every latency claim names a venue class; exits non-zero on failure. Add `npm`-free run instructions in README.
- Demo: `node scripts/check-spec.mjs` passes; reviewer reads core spec.

**Task 2: Lifecycle, state machines, accounting, database spec**
- Objective: `07-trade-lifecycle.md` (Mermaid sequences for automated, manual, spread, dry-run, restart), `08-state-machines.md` (every FSM table from §6 with Mermaid stateDiagram and a test ID per transition), `09-accounting-ledger.md` (chart, posting table, worked example with full numbers incl. fees), `10-database.md` (journal format, DDL, integrity, retention, backups, single-writer map).
- Tests: extend check-spec — every FSM has a transition table; every transition row has a test ID.
- Demo: reviewer traces a trade signal → wealth posting.

**Task 3: Domain feature specs**
- Objective: `11-market-data.md` (registry fields + seed table, tick grid, sources, bars, indicators with formulas), `12-signals-oss-vog.md` (scanner catalogue, OSS fields/triggers, Veera rule keys, lane fields, delta tolerances, VOG fields/outcomes, sizer, risk rails, decision record), `13-protection-shields.md`, `14-spreads.md`, `15-wealth.md` (ladder columns, postings, sizer formula, seed floor), `16-dry-run-modes.md`, `17-alerts.md` (catalogue + sample templates per channel), `18-config-manifest.md` (manifest format + full field list per section with defaults from V1).
- Tests: check-spec — every config field in 18 is referenced by at least one requirement or domain doc.
- Demo: complete domain spec.

**Task 4: API, invariants, security, release, testing, phase-2 spec**
- Objective: `19-api.md` (every endpoint from §16 with request/response JSON examples, reason codes, owner, contract-test ID; WS topics with snapshot/delta examples), `20-invariants.md`, `21-security.md`, `25-install-update-release.md`, `26-testing.md`, `27-phase-2-slices.md` (S0–S11 with entry/exit criteria; SPX-first certification order).
- Tests: check-spec — each endpoint lists exactly one owner, one responsibility, one contract-test ID.
- Demo: full spec package ready for external review.

**Task 5: UI wireframes + DNA doc**
- Objective: `docs/ui/dna.md` (tokens, components, states, status copy) and `docs/ui/wireframes/*.md` (ASCII layout per page, region list, every control with behavior, every state: loading/empty/stale/error/dry/live, keyboard).
- Tests: check-spec — every control has a UI requirement ID.
- Demo: reviewer marks up wireframes.

**Task 6: UI scaffold, DNA components, shell**
- Objective: `ui/` with Vite + React 19 + TS strict + ESLint/Prettier + Vitest + Playwright (pinned versions, Node 22); dev server port 5273 (`strictPort`); locally bundled fonts; `src/dna/` tokens + SectionCard, HeroCard, PageHeaderChip, StatusBadge, DataTable, Modal, Toast, Btn; shell (sidebar 7 items, AppPageHeader, SystemControlBar with Dry Run toggle visuals, first-run wizard + owner login (mock), SIMULATED banner, keep-alive pages, connection banner); network guard (fetch/WebSocket wrappers + Playwright route block) allowing only localhost.
- Tests: Vitest render tests per DNA component; Playwright: login → visit all 7 pages; banner present; zero non-local requests.
- Demo: `cd ui && npm ci && npm run demo` opens the shell.

**Task 7: Rich static fixtures + Manual + Positions**
- Objective: `src/contract/` TS types per spec §4/§16 (decimal-string helpers, ContractId parse/format); `src/mock/fixtures/` rich SPX-first data (SPX chain with Greeks on real tick grid, quotes with ages, working orders incl. partial fills, positions with shields mid-rule, spreads, DRY items); `IntellectClient` interface with a `FixtureClient`; full Manual page (SINGLE + MULTI, all dialogs, hotkeys) and Positions page with local-only interactions (selection, toggles, dialogs, mock-confirmed toasts).
- Tests: Vitest for contract helpers and tick snapping; Playwright every control and dialog on Manual/Positions; visual baselines 1440/1280.
- Demo: operator clicks through Manual and Positions.

**Task 8: Static Portfolio (+Wealth) and Analytics**
- Objective: receipts in all states with drawer/timeline; 5 wealth plans from V1 CSV-shaped fixtures; wealth journal; all Analytics sections incl. book filter.
- Tests: Playwright + visual baselines.
- Demo: browse accounting and analytics.

**Task 9: Static Options, Health, Config**
- Objective: Options (OSS panel, VOG log, strike chart workspace, data quality); Health (all panels incl. invariants and latency histograms per venue class); Config (all sections rendered from a mock manifest JSON, save/validate/apply visuals, versions, Updates, Backups, Doctor).
- Tests: Playwright + visual baselines.
- Demo: FIRST FULL PLAYABLE STATIC UI — operator runs `npm run demo`.

**Task 10: Interactive mock market engine**
- Objective: Web Worker engine implementing the `/v1/live` protocol (snapshot + deltas + seq) behind `MockClient` (selected by `VITE_DATA_SOURCE=fixture|mock|live`); seeded RNG + simulated clock (1×/10×/60×/pause/step); instruments SPX, SPY, ES, NQ, QQQ, IWM + VIX; Black-Scholes chains on registry tick grids; separately built 2m/5m/15m bars with 5 sessions; incremental indicator library; scenario player drawer.
- Tests: determinism (same seed → identical stream); all quotes on tick grid; 5m not built from 2m; indicator golden values; ContractId round-trip.
- Demo: Health/Manual prices and charts move; scenarios switch.

**Task 11: Mock AccountAuthority**
- Objective: in the worker, the sole mutator of mock financial state: order/trade/protection/shield/ladder FSMs; SimBroker with partial fills; double-entry FIFO ledger; receipts; Dry Run DRY-1..8; reconciliation overlay; risk rails; idempotent commands; Decision records.
- Tests: fast-check properties (balanced ledger, no oversell, ≤1 protective order per ExposureKey, duplicate fill no effect, deterministic replay, ≤1 trade per signal); unit test per FSM transition and shield rule; Dry Run bypass rules.
- Demo: Events drawer during BUY_PARTIAL_FILL_PROTECT; Health invariants green.

**Task 12: Interactive Manual, Positions, Spreads**
- Objective: wire all order/position/spread commands to the mock authority (preflight token, place, modify, cancel, cancel-all, limit-exit, flatten, flatten-all, policy); combo fills; partial-leg refusal; Dry Run spreads.
- Tests: Playwright E2E for SPX call round trip, iron condor round trip, partial fills, cancel/replace race; leg conservation property.
- Demo: SPX call and iron condor round trips.

**Task 13: Interactive automated pipeline + Options**
- Objective: scanners + OSS → strategy lane → VOG → sizer → EntryIntent → authority; Options page live (OSS panel, signal tape, VOG log, strike charts).
- Tests: VOG outcome per named reason; INSUFFICIENT_DATA rejects; NO_GO cooldown; one trade per signal; Playwright OSS_SIGNAL_VOG_GO/NO_GO/INSUFFICIENT.
- Demo: signal → trade (🧪 under Dry Run).

**Task 14: Interactive Config, alerts, Portfolio, Analytics, Health**
- Objective: mock ConfigAuthority (draft/validate/apply/rollback/versions; applied values change engine behavior for new trades only); mock alert dispatcher (lanes, rate limit, dedupe, audit, Telegram/email previews, Test Send "MOCK — not sent"); live projections for Portfolio/Wealth/Analytics/Health.
- Tests: schema coverage (every manifest field consumed by mock engine); CONFIG_APPLY_REJECT_ROLLBACK; LATE_FEE_CORRECTION_REVISED with no double count; DRY never in wealth; ALERT_TELEGRAM_FAIL_RETRY never delays protection.
- Demo: change Rapid hard stop, next trade obeys; full session at 60×.

**Task 15: Full scenario pass + acceptance**
- Objective: implement every scenario in §25 (SPX first, then SPY, ES, NQ, QQQ, IWM); Playwright E2E per scenario; visual baselines; axe accessibility; render budget (event → render <100 ms in mock); `docs/u0-acceptance-report.md` with screenshots and evidence paths; `ui/UI_FEEDBACK.md`; one-command run steps in README.
- Tests: full suite green, no skips; `node scripts/check-spec.mjs` green.
- Demo: operator play session. **HARD STOP — do not start Phase 2 until the operator types `UI_PROTOTYPE_APPROVED`.** Feedback is fixed with a regression test each.

## F. Phase 2 (NOT in this execution; planned slice by slice after approval)
S0 Cargo workspace, ts-rs codegen + CI diff, journal, config, CI release pipeline for 3 OSes; S1 MarketHub (DXLink, IBKR data, bars, indicator golden values); S2 AccountAuthority + SimBroker + Dry Run; S3 protection + shields + ladder; S4 Manual on live paper (UI switches to LiveClient); S5 scanners/OSS/strategies/VOG; S6 spreads; S7 wealth; S8 alerts; S9 broker certification IBKR, Tastytrade, Schwab, Tradier (SPX → SPY → ES → NQ → QQQ → IWM); S10 shadow run next to V1, then controlled live per broker; S11 FIX/direct-exchange venue + latency certification.

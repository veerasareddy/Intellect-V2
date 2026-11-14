# INTELLECTFINLAB V2 — A1 FINAL MASTER ARCHITECTURE & ACCEPTANCE CONTRACT

**Version:** 3.1 — final pre-implementation review handoff · 2026-11-12  
**Status:** APPROVED TO BEGIN **U0 STATIC INTERACTIVE UI PROTOTYPE** and **G0 READ-ONLY DESIGN / EVIDENCE REVIEW**. **NOT** authorization to execute production trades or to implement the full Rust engine. `ARCHITECTURE_FROZEN` requires G0 evidence and user approval.  
**Companions (the only other two handoff documents):** `IntellectFinLab_V2_FINAL_Kiro_Review_Playbook_v3_1.md`; `IntellectFinLab_V2_FINAL_Feature_Parity_Acceptance_v3_1.xlsx`.  
**Supersedes:** A1 v2.0–v2.5, v3.0, the earlier Kiro packets and earlier feature-register revisions. This is the **single normative plan**. Historical documents may provide background but cannot override this master.  
**Evidence classification:** The supplied V1 ZIP was inspected statically; V1 execution, entitlement, live broker conformance and historical-data quality have **not** been independently verified at runtime. A source-file match is not production certification.

---

## 0. Executive decision and the operator's non-negotiable promise

IntellectFinLab V2 is a **proprietary, broker-independent, instrument-independent, customer-configurable low-latency 0DTE trading workstation and execution engine**. All production business logic is **Rust**, without Python services, Python strategy plugins or Python requirements. The operator interface is **React + TypeScript**. Broker execution providers (IBKR, tastytrade, Tradier, Schwab) and market-data sources (dxFeed, IBKR and future vendors) are **replaceable, independently certified adapters**, never owners of the platform's strategy rules, execution decisions, risk limits, positions, Wealth Model progression or trade-cycle accounting.

The product must preserve V1 business functionality after verification: manual scalper desk, futures/options and 0DTE operation, multi-leg spreads, strike selection and option chain, independent **true 2-minute, 5-minute and 15-minute, plus Heikin-Ashi** any-strike charts with **up to five exchange sessions** of option-history retention, option-strike scanner, technical scanners, declarative configurable strategies, deep hot-reload settings, Shields/watchdogs/exit supervision, partial-fill target selling, averaging/modification, backtests/replay, five wealth plans, alerts for enrolled users, health, admin, Trade Story and detailed trade-cycle accounting. New functionality must not be purchased at the cost of silent regression.

The user wants to approve the **interactive UI first**. U0 uses only local deterministic mock data and never loads vendor credentials, calls broker/network APIs or places orders. The operator must be comfortable with the workstation before implementation begins. G0 proves all V1 functions, policy meanings and state contracts. Every later feature is delivered as **one independently tested, user-approved vertical slice**.

### 0.1 Engineering truths—not marketing promises

- **35 ms** is a proposed p99.9 **validated signal → completed broker transport handoff** internal SLO, on specified hardware/workload. It is not broker acceptance, an exchange fill, or profit confirmation. Establish a measured baseline before declaring success.
- Submillisecond targets apply to bounded **local** hot-path parsing/normalization or rule evaluation; not to network feeds or complete option chains delivered from exchanges.
- No platform can ensure zero stale upstream quotes, zero future software defects, zero market slippage, or successful liquidation at every instant. Instead, stale/unknown states block unsafe entry, protections are supervised and reconciliation is provable.
- Alerts cannot guarantee delivery to a sleeping handset or unreachable provider. Preserve evidence and escalation while **never** blocking orders or risk protection.
- User configurable means **all supported user-adjustable business policies exposed in the UI**; non-configurable safety invariants and external entitlements remain enforced.
- No undocumented safety-critical behavior, inferred broker capability, new state owner, new Rust crate, new microservice or silent architecture change may be introduced by AI coding agents.

## 1. Scope, sources, contracts and provenance

**Source-of-record inputs:** uploaded `Intellect-FinLab-Dev-master.zip`; product homepage `https://intellectfinlab.com/`; technical guide `https://docs.intellectfinlab.com/technical.html`; other V1 docs when reachable; operator requirements; prior A1 reviews; and source-linked rows in companion workbook. **Public marketing examples are claims/examples to validate**, not measured V2 SLO evidence. In case of conflict: operator-approved policy decision → canonical signed contract → this master → source-linked V1 observed behavior → marketing text. Known V1 defects are explicitly corrected, not preserved.

**Strong V1 evidence to preserve:** `modules/alerts/alert_manager.py`, `modules/alerts/{telegram_templates,email_templates}.py`, `backend/app/services/{notification_service,canonical_alerts,alerts_service,lifecycle_alerts_service}.py`, `backend/app/api/routes/notifications.py`, `frontend/src/components/TelegramConnect.tsx`, `unit-tests/test_telegram_user_isolation.py`, `unit-tests/test_alert_manager_dual_lane.py`, `unit-tests/test_alert_delivery_contract.py`, `unit-tests/test_fill_path_never_waits_on_alerts.py`. Additional identified V1 domains include broker adapters, `modules/spread_engine`, manual orders, 2m/5m option-chart services, `modules/scanners`, wealth model/wealth ledger, trade authority, outbox, and Config pages. **All are static evidence only.** The spreadsheet is the feature-level traceability authority.

**Migration classifications:** `ACTIVE_VERIFIED`, `SOURCE_FOUND_RUNTIME_UNKNOWN`, `OBSOLETE`, `NOT_PRESENT`, `V1_DEFECT_CORRECTED`; implementation stages `NOT_STARTED`, `DESIGNED`, `MOCKED_U0`, `IMPLEMENTED`, `TESTED`, `PAPER_CERTIFIED`, `LIVE_APPROVED`. Never mark `LIVE_APPROVED` from unit tests or simulated fills.

## 2. Signature Intellect product, operator workflows, and pages

Intellect's brand is **workflow consistency**, not tying the product to a broker UI: Command Deck/Trade Center, high-density scalper Manual Desk, Spread Builder, StrikeView/Chain Explorer, Scanner Matrix, Rule Studio/Strategy Console, Shields/Risk Center, Deep Config, Wealth Command Center, Trade Story/Accounting, Alerts & Enrollment Center, Broker/Feed Manager, Health/Recovery, Backtesting/Research, Reports, Profiles, Releases. Names are working names and must not be portrayed as trademarks or require rebranding without approval.


### 2.0 Final UI decision — FIVE operator workspaces, brand-new React frontend

**This v3.1 decision supersedes every earlier instruction that Kiro must copy V1 pages or preserve V1's eight-tab navigation.** Build a clean **new React + TypeScript frontend**. The existing V1 frontend and the supplied standalone V2 UI starter are optional visual/behavioral references, not mandatory source or navigation templates. Do **not** import or reuse V1 backend state, connectors, or live services.

The V2 primary navigation has **exactly five top-level workspaces**. Keep every approved V1 capability as a subview, panel, contextual workflow, or drawer—never silently delete functionality merely to meet the five-tab requirement:

| Primary workspace | Mandatory capabilities |
|---|---|
| **1. Manual Trading** | Flagship scalper desk: broker/account and instrument selection; exact-expiry options chain, bid/ask/size/Greeks/quote age, selectable CALL/PUT/strike; **any-strike** streaming 2m/5m/15m and Heikin-Ashi charts; rapid BUY/SELL limit ticket, quantity/target/Shields presets, keyboard safety, modify/cancel/flatten, native multi-leg spread builder; live order/partial-fill/protective-exit monitor. |
| **2. Positions** | Working/unknown/pending orders; partial fills, positions by broker/account and strategy; exposure reservations, protective coverage, exit supervision and emergency controls. |
| **3. Portfolio & Accounting** | Reconciled ledger, exact complete trade-cycle receipts, P&L after fees, holding durations, Trade Story, reports, **five Wealth Models** with stage and capital tracking. |
| **4. Analytics** | Options intelligence, option-strike and underlying scanners, strategy-monitoring results, chart analytics, backtesting, replay and research. |
| **5. Configuration** | Deep typed Save/Validate/Apply with effective version; rules-based scanner/strategy builder; Shields/risk settings; broker/feed management; instrument routing; wealth model configuration; enrolled-user Telegram/email/SMS/in-app alert templates and audit, health/admin/profile/release settings. |

**Always-visible global status**: environment (SIMULATED/PAPER/LIVE), exact trading context, broker/account, feed age and readiness, Shields, unknown orders, engine health, and access to emergency cancel/flatten controls (with authorization). The UI is only an authenticated command surface and read-only projection consumer; Rust is the sole trading authority.

**U0 acceptance**: Kiro delivers two/three *Manual Trading* layout alternatives first, then an interactive, synthetic-data prototype covering all five workspaces, user-testing feedback, and Playwright/keyboard/accessibility tests. No Rust order execution or broker/network calls during U0. The operator must explicitly issue `UI_PROTOTYPE_APPROVED` after hands-on review. Separately, complete the read-only Gate 0 technical design and produce a `NOT_READY/READY` report for independent ChatGPT review. No implementation of production Rust until both `UI_PROTOTYPE_APPROVED` and `ARCHITECTURE_FROZEN`.

### 2.1 Manual scalper-grade trading

- Exact context strip always visible: environment (`SIMULATED`/`PAPER`/`LIVE`), user, account, execution broker, feed, instrument class, **full contract ID including expiration/strike/right**, open-order counts, source quote age and readiness.
- Limit-price presets; safe bid/ask references; quantity controls; delta presets; bracket target preview; place, modify, cancel, trim, flatten, and spread controls; explicit keyboard safety and two-step live-mode activation when policy requires it.
- `VIEW_SWITCH`, `TRADE_CONTEXT_SWITCH`, and `STRATEGY_CONTEXT_SWITCH` are distinct commands. A chart/instrument navigation change **never** retargets an existing trade, open order or protection.
- Manual, strategy, spread and protective orders use the **same** OMS and financial authority. `USER_MANAGED` manual positions may have different automation permissions; UI and engine must display and enforce the selected policy.
- All controls have deterministic U0 mock behaviors. No inert decorative controls passed off as functional.

### 2.2 Desktop installation and lifecycle

Signed native desktop app (Tauri 2 when appropriate) and independently supervised Rust execution process; local data dir; encrypted or OS-managed secrets; first-run wizard; paper-first onboarding; explicit account/data entitlements; restart reconciliation; safe updates with rollback; single-active-engine fencing; sleep/unreachable broker warnings; manual and automatic policies clearly distinguished. No ordinary-customer Docker requirement. Broker SDK/Gateway may still require separate vendor authentication or companion processes. Optional always-on Linux execution server for unattended risk supervision.

## 3. Final stack and compact repository discipline

| Responsibility | Decision | Constraints |
|---|---|---|
| Trading + analytical backend | **Rust stable toolchain**, cargo workspace | No Python runtime; pinned toolchain and lockfiles |
| Async I/O | Tokio | No unbounded queues or blocking on execution threads |
| Client/API/streaming | React + TypeScript + Zustand UI-only + Axum REST/WS | Versioned commands/projections; UI is not trade authority |
| Native desktop | Tauri 2 | Engine is separately supervised, not tied to window lifecycle |
| Live state | Private Rust structs / single-writer state domains | Immutable typed published events and read models |
| Trade safety | Durable append-only order-intent/event journal | Defined fsync/commit semantics; recovery before sending new orders |
| Operational storage | SQLite WAL, dedicated writer | Not a synchronous write per market tick; test fsync tails |
| Five-session market history | Indexed Parquet / Rust Arrow/DataFusion as warranted | Partition by exact canonical contract, session, bar granularity; quality metadata |
| Metrics + logs | tracing/OpenTelemetry/Prometheus-style outputs | Never a synchronous remote call on hot path |
| CI | cargo fmt/clippy/test, property tests, deterministic replay, sanitizer/security review, Playwright | No silent test removal, waived coverage or stale fixture bless |

**Precisely eight Rust workspace crates:** `core` (canonical types, config, policy contracts); `market` (feeds after ingress, authoritative quotes, chains, indicators, bars); `trading` (single account commit authorities; OMS/risk/Shield/spread/ledger/wealth/scanner/strategy); `adapters` (broker and feed connectors and optional message-provider clients); `storage` (journal, SQLite, Parquet and projections); `research` (Rust backtesting, simulation, reporting, AI-output validation contracts); `api` (Axum, WS, auth, read models); `runtime` (startup, supervision, recovery, worker orchestration and noncritical notification dispatcher). The **Alert Center is one bounded domain module**, not another crate/service.

Repository root: `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `crates/{core,market,trading,adapters,storage,research,api,runtime}`, `ui/`, `ui-prototype/` until approved, `architecture/`, `tests/{fixtures,replay,conformance,fault,performance}`, `docs/`, `scripts/`. Do not split business logic into one crate/file per strategy, indicator, broker callback, event type or alert template. File count is a maintainability indicator, not a hard cap; small focused modules and meaningful tests are expected. Architecture tests enforce dependency direction and forbid hidden alternate OMS/ledger/broker pathways.

## 4. Authoritative mutation and event architecture

### 4.1 Financial single-writer law

Each **broker account and environment partition** has exactly one serialized **Account Commit Authority**. It owns the authoritative financial state and atomically approves mutations affecting positions, cash/capital reservations, live order quantities, pending exits, account risk, spread exposure and reconciliation epochs. OMS, risk, Shields, spread logic and accounting are **policy/functional modules used by the authority**, not peer writers of financial facts. Cross-account/cross-broker user-level portfolio limits are coordinated by a **Global Budget Arbiter** whose reservations cannot be bypassed by either account authority.

Market-data quote authorities may have per-instrument sharding and concurrent independent producers; publication is atomic per instrument snapshot with monotonic revision and quality metadata. ConfigAuthority is the only effective-policy writer; Alert Center is the only notification-intent and delivery-audit owner. Wealth is **execution-ledger-derived** and never mutates broker position facts.

No client, analytics worker, alert sender or broker adapter can directly edit these authorities' private memory or tables. An immutable event log is an *observation* of prior transactions, not a loophole for multiple writers.

### 4.2 Transaction vs external side effect

`Command → canonical validation → account/global reservation → durable intent → broker transport attempt → broker event normalization → account commit → immutable projection / alert fact`. The exact commit/dispatch order, crash windows, and reconciliation must be formally specified per order type in G0. **Never assume that an acknowledgment timeout means rejection.** The `SUBMISSION_UNKNOWN` state blocks unsafe retry until provider reconciliation or manual escalation. At-least-once provider callbacks with internal idempotent application, not impossible end-to-end exactly-once network delivery.

Commands carry `command_id`, `idempotency_key`, `user/account/env`, `instrument_id`, `trade_cycle_id`, `strategy_id`, `wealth_model_id`, `config_version`, `risk_reservation_id`, `causation_id`, `correlation_id`, and clock metadata. Broker order and execution identifiers are attached via a scoped mapping. Reject missing/ambiguous contract identity.

### 4.3 No duplicate/proxy authorities

No alternate direct broker calls from UI, backtest, scanner, manual module, alert module, watchdog or Wealth Model. Trade closure must be **certified** by the same account-owned transaction system: no open entry or exit intents, no unreconciled fills/fees/exercise exposure, and broker/ledger quantities agreed, with `PROVISIONAL` versus `FINAL` receipts clearly labeled. Corrections emit new immutable revisions.

## 5. Market-data, options, 0DTE and chart contracts

- Canonical instrument registry: venue, product, underlying, expiration, strike, right, multiplier, option class/trading class, settlement style, currency and broker/data vendor IDs. ES/NQ futures include correct expiry/roll; SPX standard and SPXW distinguish session/settlement; ETFs and futures have different assignment/settlement risks.
- dxFeed and IBKR feed adapters deliver typed events with source timestamp (if available), receive timestamp, local dispatch timestamp, source epoch, sequence/ordering when provided and quality (`LIVE`, `STALE`, `GAP`, `DISCONNECTED`, `RECOVERING`, `UNKNOWN`). Quote age must use documented clock semantics, not an uncalibrated comparison of clocks.
- Hot path: ingest → parse → normalize → private quote book → strategy trigger. **No 10ms batch, SQLite fsync, network logging or UI rendering dependency** on critical updates. Producers and consumers are bounded; under overload shed analytics/UI/optional scan work before protections and recovery.
- Subscription planner: priority 1 confirmed exposure/working orders, 2 shields/strategies, 3 manual selected contracts, 4 visible charts, 5 broader scanner universe. Explicit vendor entitlement/capacity/pacing; cold subscriptions show `WARMING`, not fictitious LIVE.
- Any-strike chart must be keyed by full `instrument_id` and expiry, with native or correctly time-bucketed 120s and 300s bars **calculated separately** from sufficient granularity; never 3×120s for a 300s bar. Preserve exchange-session boundaries, late tick corrections, no future lookahead and provenance. Five **trading sessions** configurable maximum retention; historical backfill separate from live readiness; checksum/quality manifest.
- Chain snapshot contains bid/ask, sizes, last, IV/Greeks, timestamp, `quality`, `coverage`, and exact-contract mappings. Avoid making a blanket submillisecond full-chain freshness guarantee; benchmark **bounded hot subsets**. Quotes that are unchanged but genuinely live must not be mislabeled stale solely from missing trades.
- Indicator contracts include EMA/SMA/Veera Moxy as supported, RSI, MACD, VWAP, ADX, Fibonacci, Greeks/gamma and V1 scanner catalog after Gate0 verification. Backtests share deterministic Rust rule/indicator math but must model spreads, slippage, partial fills, fees, session trading rules and provider history limitations.

## 6. Scanner, strategy and configuration-driven rule architecture

Declarative, versioned, typed strategy DSL compiled to an approved Rust operator registry. User may add a new composition through UI using existing operators, instrument/timeframe binding, long/short polarity, multi-filter windows, chart/chain data gates, targets T1/T2/T3, stops, timed exits, cooldown, scale-in and multi-leg definitions. Adding a genuinely new indicator implementation requires code/review; promise **no-code configuration of supported primitives**, not arbitrary user code executing in the broker process.

Signal lifecycle `CANDIDATE → INPUTS_VALID → RULES_TRUE → COOLDOWN_CLEAR → RISK_PREFLIGHT → PLAN_ISSUED / SUPPRESSED(reason)`. Every decision records quote revision/age, config version, signal ID, gating reasons, selected contract, market session and policy version. Duplicate scanner fire must not create a duplicate trade. All strategy changes have simulation/replay evidence before live promotion. Allow config-driven scanner dedupe, confidence thresholds, routing and notification preferences. Backtester avoids lookahead and publishes reproducible run manifests.

## 7. OMS, risk, multi-leg spreads and partial-fill safety

### 7.1 Canonical order state machine

`DRAFT → VALIDATED → RISK_APPROVED → INTENT_DURABLE → SUBMISSION_PENDING → SUBMISSION_UNKNOWN | ACKNOWLEDGED | REJECTED → PARTIALLY_FILLED | FILLED | CANCEL_PENDING | REPLACE_PENDING | CANCELLED | EXPIRED`, plus corrections/reconciliation transitions. States are *not* a single linear enum: order lifecycle, broker transport outcome, protection coverage and trade-cycle status are separately modeled and versioned. Provider callbacks are normalized with idempotent execution IDs; late and out-of-order records cannot invent execution.

### 7.2 First confirmed fill → target/Shield obligation

The first confirmed BUY fill creates an eligible owned quantity, target-price policy and **protection obligation** immediately; it does not wait for parent BUY 100% fill, for Telegram/email notification, or for UI update. Account Authority serializes subsequent fills, target orders, stops, cancel/replace and manual additions. The policy may keep the remainder of the entry working if broker supports it and risk permits. A 1,000-unit BUY, 200 fill, +3% target, 200 SELL fill, then 300 additional BUY fill must reconcile as independent signed executions under the same optional trade cycle. **No promise of guaranteed fill/profit**.

`available_to_sell = confirmed_owned - confirmed_exits - irrevocably_reserved_exit_exposure` within the correct account/instrument/lot group. Reserve conservatively for unknown cancels/amends, broker-native OCO only after adapter certification, and account for possible late fills. No stop and target combination can exceed owned quantity; explicit remediation on unavoidable broker overfill/flip.

### 7.3 Spread authority

One trade plan holds n legs; preserve signed quantities, ratios, net debit/credit, multiplier, quote stamps, risk reservations, expected max loss when bounded, broker-supported atomic combo vs non-atomic alternative, leg-level execution, partial fills, cancel/replace and closing plan. The system must **refuse unsupported unsafe decomposition** rather than silently legging into a high-risk position. Spread-target, Shield and P&L derive from broker-reconciled leg executions, not synthetic filled status.

### 7.4 Risk and protection contracts

Entry risk: account/global budgets, maximum daily loss, instrument exposure, margin/buying power, gamma, max positions, freshness, market session, orders per second, duplicate signals, wealth sizing and environment. Exit/protection authority always runs even when new entries are gated. Shield action creates a durable, idempotent exit obligation subject to broker limits; watchdog detects gaps, unprotected positions and disabled engine. Emergency manual flatten, cancellation and kill switch have defined escalation; market halts and broker disconnection may prevent actual exit. Venue-specific assignment/exercise/settlement policy for 0DTE is compulsory.

## 8. Single-source-of-truth trade-cycle accounting

Execution/fee/settlement facts are append-only. Reconstruct owned quantity, VWAP/cost basis, realized/unrealized P&L, broker fees, transaction slippage, capital used, percent denominator and holding duration from **confirmed executions**. A traceable ledger groups `TradePlan → TradeCycle → Orders → Executions → Lots / Allocations → Cash / Fee / Corrections`, including spread legs. Distinguish elapsed hold per lot, first-entry-to-last-exit cycle duration, wall clock vs session clock. `TRADING`, `CLOSING`, `RECONCILING`, `CLOSED_PROVISIONAL`, `CLOSED_FINAL`, `REVISED` never share ambiguous semantics.

Broker positions are authoritative for actual external holdings, but internal signed executions are the accounting source, continuously reconciled to the broker. A late commission/execution correction must produce a revised receipt and wealth event, not silently rewrite history. Display entry/exit timestamps to seconds and underlying nanosecond timestamps/clock provenance where available; accuracy must not be overstated beyond vendor reports. Account, user, strategy, manual/simulated, wealth-plan attribution and broker remain immutable per execution link unless corrected through an auditable transfer command.

**Gate0 business signoffs:** gross vs net percent-profit denominator, premium vs risk-capital return, FIFO vs average-cost/lot specific, spread cash allocation, model capital reuse while buy remainder pending, cash settlement and exercise accounting. Kiro may propose safe defaults but cannot silently decide these for production.

## 9. Wealth Model Authority — five plans

Mandatory plan IDs and starting capital: **WM231K $1,000; WM232K $2,000; WM235K $5,000; WM2310K $10,000; WM2320K $20,000.** Confirm exact V1 ID and user-visible naming in G0. Each plan has user-configurable risk, allocation, progression/stage, profit target, allowed instruments/strategies, withdrawal rules, max concurrent positions and manual-inclusion policies within hard safety bounds.

Wealth projection is **derived solely from canonical signed execution/fee/settlement events and explicit deposits/withdrawals**, never from scanner estimates, midprice fill assumptions or dashboard values. Each trade has immutable wealth-plan attribution at approval. Realized P&L credits exactly once under replay; late correction re-adjusts append-only projection. Available capital respects open orders, pending reserved exits, unsettled funds and global account budgets; stage changes and withdrawal events are ledgered. Model switching cannot rewrite attribution or transfer orders. Paper/live/user/account separation is absolute.

U0 Wealth Center must allow playing through all five mock plans, wins/losses, averaging, partial exits, fee corrections, weekly milestone changes, withdrawal preview, wealth audit journal and discrepancy views. G0 exact financial equations and semantics are required before Rust implementation.

## 10. Deep ConfigAuthority, instant apply, and mutation safety

Every exposed business setting has a stable `config_id`, schema/type/units, defaults, bounds, scope (user/account/broker/instrument/strategy/scanner/wealth/alerts), dependency rules, required permissions, activation class, open-order effect, recovery rollback, UI location and version hash. **Do not hard-code adjustable trading policy in Rust.** Core invariants, broker permissions and exchange rules are not user-disableable.

Activation sequence: `DRAFT → VALIDATE (schema + cross-field + account capability) → STAGE → COMMIT VERSION → APPLY AT ATOMIC BOUNDARY → ACK EFFECTIVE(version, owners)`, with failure returning `REJECTED` or `ROLLBACK_PENDING`. Show difference between **saved**, **effective in engine**, **effective for open trades** and **pending new session**. No mixed-field reads mid-fill.

Classes: `HOT_VIEW` (UI only), `HOT_ATOMIC` (safe live configuration at command/event boundary), `NEXT_TRADE` (new orders only), `NEXT_FLAT` (when exposure is zero), `RECONNECT` (provider-dependent), `RESTART` (rare). Emergency risk tightening has an explicit higher-priority rule, but cannot bypass reconciliation. Target p99 ≤1s for **eligible local HOT_ATOMIC**, excludes external login/reconnect. Alert routing/template changes also versioned, atomic, audit-logged; obligations already committed must retain their policy/template version unless explicitly re-rendered with an audit event.

U0 Deep Config must simulate save/validate/apply status, dependency errors, effective version, broker readiness, wealth plan changes, alert routing, scanner-rule creation, rollbacks and export/import. `100% UI-driven` covers **all supported policies**, not unsafe modifications of compiled code or arbitrary execution of user code.

## 11. Instrument, broker and execution-context switching

`VIEW_SWITCH`: immediate cached render; never touches an order. `TRADE_CONTEXT_SWITCH`: effective only after precise contract, market-data age, route capability, risk/budget, account mode, open orders and app protection readiness checks; epoch-stamped. `STRATEGY_CONTEXT_SWITCH`: policy-versioned, next-boundary activation; no implicit closure/mutation of positions.

`BROKER_VIEW_SWITCH` may change page view without trading impact. `BROKER_EXECUTION_ROUTE_SWITCH` affects future intents only after account/route certified ready; working orders, fills and Shields stay pinned to original broker/account. Feed switch is independent. If broker is down, show `DISCONNECTED/RECOVERING/UNKNOWN` and preserve working-order uncertainty; do not claim ready or transfer positions. PAPER/LIVE boundary is explicit and isolated. Simulate rapid double clicks and overlapping broker/instrument/config changes under concurrency. Targets: warm view p99 ≤100ms, *eligible prewarmed* trade-context and preconnected broker route p99 ≤1s; cold vendor readiness is excluded.

## 12. ALERTS & MESSAGING CENTER — one Intellect module, enrolled users, stage templates

**Normative addition for v3.0. This section is mandatory, not a low-priority integration.** The Alerts Center is a single first-class Intellect-owned module, `trading::alert_policy` for pure event-to-obligation decisions, `runtime::alert_dispatch` for supervised workers and `adapters::messaging` for Telegram, email, SMS provider and in-app/WebSocket delivery. These are internal modules within existing crates, **not separate state owners for trading, nor new crates or microservices**. Core protection **must never call message providers**.

### 12.1 The separation of fact, notification intent, and delivery

1. **Fact:** account/market/config authority commits a canonical, typed, journaled event such as `order.fill.confirmed.v1`, `trade.cycle.finalized.v1`, `risk.coverage_gap.v1`, `scanner.signal.accepted.v1`, `wealth.milestone.achieved.v1`. Trade facts are the same source used for UI and accounting.
2. **Policy:** Alerts Center consumes the committed event, looks up the **effective versioned** routing/template rules, determines classification/priority, eligible users, opt-in, consent, account scope, throttling, quiet hours and escalation. It produces one immutable **NotificationIntent** per recipient/channel/template version with idempotency key; a deliberate suppressed outcome must be recorded, not silently dropped.
3. **Durability:** Insert notification intents in a **transactional outbox** or recoverable journal projection; enqueue workers asynchronously on separate bounded queues. Notification creation should never create backpressure on the financial state commit; source event can be replayed into notification intents after crash.
4. **Delivery:** provider adapter transmits with bounded timeout, redaction, retry classification, rate limits and provider request ID. `ACCEPTED_BY_PROVIDER` is not `DELIVERED_TO_HANDSET`; only record delivery confirmation if provider actually exposes it. In-app alerts are persisted and streamed independently.
5. **Audit:** record intent, resolved audience, template id/version, routing config version, attempt count, `PENDING/QUEUED/SENDING/ACCEPTED_BY_PROVIDER/DELIVERED/RETRY_SCHEDULED/FAILED_PERMANENT/SUPPRESSED/EXPIRED/ACKNOWLEDGED`, timestamps and reason codes. An execution error must not be reclassified as an alert failure.

**Absolute invariant:** a slow Telegram/email/SMS provider or a malformed template cannot delay first-fill protection, Shields, order submission, account reconciliation, or event journal durability. Dedicated critical/normal lanes and capacity quotas prevent scanner chatter from starving execution/risk alerts. Notification publisher observes committed domain events via a nonblocking boundary; if notification storage is unavailable, durable source events are replayable after recovery.

### 12.2 Source-to-stage canonical event catalog

Event IDs are stable, versioned. Template variants are channel-specific and strongly typed. All stages can be represented in-app; outbound defaults require user/role-specific policy and consent.

| Stage | Event key | Default severity | Trigger and must-not-lie rule |
|---|---|---|---|
| Scan | `scanner.signal.fired.v1` | INFO | Rule signal accepted, not a placed order |
| Strategy | `strategy.signal.suppressed.v1` | INFO | Suppressed with exact reason and config version |
| Strategy | `strategy.trade.plan_approved.v1` | INFO | Risk plan approved, no fill claimed |
| Preflight | `risk.preflight.rejected.v1` | WARNING | Explicit risk denial and gate name |
| Order | `order.entry.submitted.v1` | INFO | Transport attempt; never label filled |
| Order | `order.entry.accepted.v1` | INFO | Broker acceptance confirmed |
| Order | `order.entry.partial_fill.v1` | INFO | Executed delta, cumulative fill, remaining, broker ID |
| Order | `order.entry.filled.v1` | INFO | Entire requested quantity fills according to executions |
| Exit | `order.protection.obligation_created.v1` | INFO | Protective obligation created, not broker accepted |
| Exit | `order.protection.accepted.v1` | INFO | Broker confirms working protection |
| Exit | `order.target.triggered.v1` | INFO | Target rule triggered; no guarantee of profit locked |
| Exit | `order.exit.partial_fill.v1` | INFO | Executed sell quantity and remaining coverage |
| Exit | `order.exit.filled.v1` | INFO | Execution-derived exit quantities |
| Order | `order.cancel_replace.pending.v1` | INFO | Replace requested; old order may still fill |
| Order | `order.cancelled.v1` | INFO | Broker confirmed cancellation |
| Order | `order.rejected.v1` | WARNING | Actual rejection or validation denial with origin |
| Order | `order.submission_unknown.v1` | CRITICAL | Outcome unknown; no blind retry |
| Spread | `spread.partial_leg_exposure.v1` | CRITICAL | Leg mismatch / exposure with exact quantity |
| Risk | `risk.shield.triggered.v1` | CRITICAL | Shield activated; do not claim exit filled |
| Risk | `risk.protection.coverage_gap.v1` | CRITICAL | Exposed quantity not covered; escalation required |
| Risk | `risk.daily_limit_reached.v1` | WARNING | Config-versioned risk gate activated |
| Risk | `risk.emergency_flatten.requested.v1` | CRITICAL | User/emergency command requested, outcome separate |
| System | `broker.disconnected.v1` | CRITICAL | Selected connected account disconnected |
| System | `broker.recovered.v1` | INFO | Reconnection+reconciliation complete, not merely socket open |
| Data | `marketdata.stale.v1` | WARNING | Source quality degraded; include scope and age |
| Data | `marketdata.recovered.v1` | INFO | Fully validated freshness/source epoch |
| Trade | `trade.cycle.provisional_close.v1` | INFO | Provisional with reconciliation pending |
| Trade | `trade.cycle.finalized.v1` | INFO | True final close receipt with net P&L/hold time |
| Trade | `trade.cycle.corrected.v1` | WARNING | Ledger revision, diff and reason, never rewrite original |
| Wealth | `wealth.plan.milestone.v1` | INFO | Ledger-confirmed plan milestone/phase change |
| Wealth | `wealth.capital.discrepancy.v1` | CRITICAL | Capital ledger drift; no invented P&L |
| Config | `config.version.activated.v1` | INFO | All required effective owners acknowledged |
| Config | `config.version.rejected.v1` | WARNING | Validation/apply reason and unchanged effective version |
| Security | `security.broker_credential.revoked.v1` | CRITICAL | Connection unusable; never disclose secret |
| Operations | `engine.reconciliation.incomplete.v1` | CRITICAL | New entries blocked; state `UNKNOWN` |
| Operations | `engine.update.failed.v1` | WARNING | Update rollback/health state |
| Reports | `report.session.summary.v1` | INFO | Ledger-derived, as-of timestamp, paper/live label |

**G0 must reconcile every alert template or alert-triggering V1 method to these canonical keys; add versioned keys when necessary rather than force-fitting mismatched semantics.** No notifications using free-text parsing of log lines as the financial source of truth.

### 12.3 Typed notification contract (illustrative, not an arbitrary payload bag)

```rust
struct NotificationIntent {
    notification_id: NotificationId,
    source_event_id: EventId,
    source_event_version: u16,
    account_id: AccountId,
    environment: TradingEnvironment,
    trade_cycle_id: Option<TradeCycleId>,
    event_key: EventKey,
    category: AlertCategory,
    severity: Severity,
    recipient_user_id: UserId,
    channel: Channel,
    destination_id: VerifiedDestinationId,
    template_id: TemplateId,
    template_version: u32,
    routing_config_version: ConfigVersion,
    model_payload: TypedTemplateFields,
    created_at_utc_ns: i128,
    expires_at_utc_ns: Option<i128>,
    dedupe_key: DedupeKey,
    correlation_id: CorrelationId,
}
```

`TypedTemplateFields` is a bounded versioned schema, not arbitrary HTML; allow only approved field types (`money`, `percent`, `quantity`, `contract`, `timestamp`, `duration`, `status`, `string_sanitized`). The serializer escapes Telegram HTML, email HTML and SMS text separately. Do not put passwords, API keys, raw account identifiers, personal phone numbers, or full customer financial data into logs. Full identifiers available only in authenticated UI according to RBAC; external messages default to masked account and restricted P&L based on privacy preference.

### 12.4 Enrollment, recipients and privacy (critical V1 migration)

- Explicit tenant/user `Enrollment` with `user_id`, `tenant_id`, `role`, allowed account(s), `destination_id`, `channel`, verified status, consent source/version/time, event/category subscription, severity floor, quiet hours/time zone, locale, daily digest settings, revocation and audit. Multi-user per instance must be supported; **never infer recipient from most-recent login**.
- Telegram: per-user **one-time pairing token** (short-lived, single-use), bot `/start` challenge, association to exact authenticated user and tenant; chat IDs encrypted/hidden. No accidental broadcast to operator or a previous user's chat. Optional scanner channel is a separately permissioned recipient group, never a default mirror of private trade alerts.
- Email: address verification where required, bounce/suppression state, unsubscribed preferences, approved sender identity, provider webhooks and authentication. Never send trade details to a recipient based solely on a typed unverified address.
- SMS/text: adapter chosen and certified in G0; explicit verified E.164 phone, affirmative consent and local legal/telecom requirements (including opt-out/STOP and carrier restrictions where applicable). SMS is **new/conditional provider work**: V1 source snapshot clearly demonstrates Telegram/email, not a certified SMS gateway. Keep provider abstraction and mock in U0 until selected/approved.
- In-app: durable inbox tied to user, account, permissions and environment, read/ack states, no external consent dependency; WebSocket push is a projection, not the only record.
- Critical system alerts route only to designated on-call/authorized users and subscribed account owners. No broadcast to every enrolled user for another customer's trades; roles, account membership, privacy and revocation are checked at **intent creation and again before sending**, including revoked credentials.
- Paper/live separation, per-user rate budgets, opt-out, escalation contacts and channel verifications must be explicit and testable. Destructive account recovery or channel reset requires authenticated confirmation.

### 12.5 Central template registry + policy, configured entirely in UI

`TemplateRegistry` has exactly one active version per `template_id`/locale/channel, with preview/test-send, required fields, escaping and safe formatting. Admin may edit copy, subject, severities within bounded policy, per-event channel enablement, audiences permitted by RBAC, digest schedule, quiet-hours behavior, dynamic per-strategy/scanner filters, priority, cooldown, rate quota, grouping, retention, delivery retries/escalation and fallback route. **Cannot** configure `FILL` on a `SUBMITTED` fact, override account permission, suppress the in-app critical safety audit or enable nonconsensual SMS. Template changes use ConfigAuthority version commits; already-issued intents retain their template-version/content hash or are superseded through an explicit audited policy.

Template examples (data is illustrative, never a fabricated live message):

```text
TPL-ORDER-PARTIAL / Telegram
🟡 PARTIAL BUY [PAPER] · {contract_short}
Filled now {fill_delta} · Total {cum_filled}/{order_quantity} @ {fill_price}
Unfilled {remaining} · Target coverage {covered_qty}/{owned_qty}
Trade {trade_ref} · Broker {broker_label} · {event_time_et}

TPL-RISK-COVERAGE / Telegram + Email + In-app
🚨 ACTION REQUIRED · PROTECTION GAP [{environment}]
{contract_short} · Owned {confirmed_qty} · Confirmed covered {covered_qty}
Unprotected {exposed_qty} · Broker {broker_label} · Status {reconcile_status}
The exit is NOT confirmed. Inspect the trading console immediately.

TPL-TRADE-FINAL / Email
Subject: [Intellect {environment}] Trade finalized · {contract_short} · {signed_net_pnl}
Entry {first_fill_time}; last exit {last_fill_time}; hold {hold_duration}
Bought {buy_qty} at VWAP {entry_vwap}; sold {sell_qty} at VWAP {exit_vwap}
Gross {gross_pnl}; fees {fees}; NET {net_pnl}; premium return {return_pct}
Model {wealth_model_label}; ledger receipt {receipt_id}; version {revision}

TPL-WEALTH-MILESTONE / Email + In-app
Wealth plan {plan_name} · Milestone {stage_name} reached
Starting capital {start_capital}; current verified balance {verified_balance}
Realized P&L {realized_pnl}; contributions {net_deposits}; withdrawal {withdrawals}
As of {ledger_timestamp} · Stage/config version {config_version}
```

**Staged template catalog in workbook** is normative for G0. Each template has event key, channel variants, severity, audience/scope, minimum required fields, default opt-in, rate/dedup behavior, retention, acceptance test IDs. Versioned channel renderers must keep the same *facts* but may format subject/body differently.

### 12.6 Routing, prioritization, rate limiting, dedup and escalation

- `SAFETY_CRITICAL`: coverage gap, broker disconnected with exposure, unknown order, wealth/account drift, engine failure → persistent in-app + verified authorized urgent channels if opted-in; isolated bounded critical worker pool, capped per-user/provider burst, exponential backoff with jitter, escalation to alternate **consented/authorized** channel after a configured delay. Never allow a scanner backlog to block these.
- `TRADE_TRANSACTIONAL`: entry/exit/fills/close/correction → by recipient preference; coalesce repeated partial fills only if complete detail retained in in-app audit; no loss of final quantity/price history.
- `SIGNAL_NORMAL`: scanner/hunter/strategy informational → debounced/throttled per scanner/account/user; optional digest; no default unlimited SMS spam.
- `OPERATIONS_DIGEST`: session summary, wealth milestones, deployments → schedule by user time zone; idempotent per report revision and scheduled period.
- Dedup key **source event ID × recipient × channel × template version × policy version** for exact retries. Logical supersession key groups flapping status and successive revisions but **must not drop distinct fills or corrections**. Provider may still deliver duplicates after ambiguous timeout; record provider correlation and keep safe human-readable event IDs.
- Queue design: bounded per priority with persistent outbox, retry scheduler, provider-level circuit breaker, rate-limit/token bucket and dead-letter audit; on crash resume pending intents without re-running financial logic. No infinite retries; `FAILED_PERMANENT` with reason and operator visibility. Delivery `SENT` must not mean handset received.
- Quiet hours suppress/digest normal alerts as configured; safety-critical on-call routing uses explicit user-authorized override policy and applicable consent rules. No hidden bypass of opt-out or tenant isolation.

### 12.7 API, UI, health and operational controls

Versioned Rust API commands: `GET /v1/alerts/catalog`, `/templates`, `/policies`, `/subscriptions`, `/destinations`, `/inbox`, `/history`, `/health`; administrative POST/PUT for draft template, validate/preview, staged activation, enrollment challenge/verify/revoke, test send (explicitly `TEST`), acknowledgment, subscription changes and replay of one failed intent (idempotent, with audited authorization). Never offer arbitrary cross-tenant delivery endpoint.

U0 Alerts Center pages: **Inbox**, **Templates**, **Event Stages & Routing**, **Telegram Pairing**, **Email Verification**, **SMS Enrollment (simulated)**, **Subscription Matrix**, **Delivery Timeline**, **Critical Escalation**, **Test Send**, **Quiet Hours & Digests**, **Audit/Dead Letter**, **Provider Health**. A user can select a simulated fill, see preview of all channel templates, change routing preferences, connect mock destinations, then observe `QUEUED → ACCEPTED_BY_PROVIDER` or explicit failure. Every mock label says **SIMULATED / NO MESSAGES SENT**.

Health includes outbox lag/age by priority, critical-intent backlog, per-provider timeout/429/5xx/bounce, retry volume, policy suppression, enrollment verification, destination revocations, retention and reconciliation drift. Prometheus/tracing events are async and scrubbed. Notification send is a financial *observation* service, not an execution safeguard.

### 12.8 Mandatory Alerts regression/certification

At minimum: source event vs provider status truth; partial fill before target order; target protection not delayed by 30s provider stall; priority lane fairness; Kafka not required; duplicate domain-event replay; duplicate provider callback; crash after intent commit before send; crash after send before provider ack; per-user Telegram chat isolation; no most-recent-login fallback; no cross-tenant/cross-account access; revoked destination before retry; consent/STOP; scanner flood; per-recipient quota; critical escalation permission; privacy masks; stale event expiration; template variable missing; HTML injection escaping; malformed UTF-8; quiet hours DST; live/paper segregation; corrections after final close; config update mid-notification; invalid webhook signature; transport timeout/429; provider down for one hour; restored outbox catch-up; no webhook-triggered broker command. Detailed IDs in companion workbook. All prior V1 tests cited above become reviewed golden cases—not blindly imported Python code.

**Proposed SLOs (reference workload; not guarantees):** post-commit alert policy evaluation p99 ≤10ms *off the hot path*; local in-app update p99 ≤250ms under bounded load; critical delivery attempt starts p99 ≤2s with available local resources; provider/handset delivery separately measured, never represented as local latency. Alerts may lag while orders remain correct. Protect the financial path over any notification objective.

## 13. Reliable delivery, desktop operations and security

- Each customer tenant/account gets isolated data, risk, credential and notification identity; role- and attribute-based authorization, authenticated WebSocket channels, CSRF/session protection for UI commands, replay-safe signed webhook handlers and signed release/update pipeline.
- Desktop engine independent of UI; local SQLite WAL with backups/integrity checks and single-writer fencing. No running multiple active engines on one financial account without leader/fencing design; sleeping PC means no claim of continuous local protection. Optional supervised always-on remote engine is a separate certified deployment, not the default assumption.
- Import V1 configuration carefully; preserve user choices with schema migrations, dry-run conversion report, staging/rollback and verified backfill. No real broker/account secrets or signing keys in mock fixtures or QA recordings. Rotate any active secrets discovered in distributed V1 snapshots.
- User enrollment and SMS/email provider credentials managed with OS keychain/secret manager, rotation and secure deletion; public docs and legal/user-facing claims reviewed before publication. Broker permissions, exchange data licensing, investment/automation/communications compliance are business release gates and cannot be inferred from successful tests.

## 14. Comprehensive test strategy and zero-regression discipline

**Not a mathematically possible guarantee of no future defects.** It is a contractual, CI-enforced commitment: no known regression proceeds without a reproducible fixture, fix, green evidence and explicit approval. Each confirmed defect becomes a permanent test. Never remove/skip or re-bless a failing golden fixture merely to make CI pass.

1. Rust unit, type and boundary tests: `cargo fmt`, `cargo clippy -D warnings`, audited unsafe policy, arithmetic overflow/precision; mandatory security dependency scan.
2. Property/model-based: exposure conservation, cash/position/lot identities, account/global limits, duplicate-fill idempotency, spread leg conservation, partial-fill exits, wealth-model credit, config atomicity, notification intent dedup and isolation.
3. Deterministic replay: frozen clock, vendor event recordings with redacted account data, typed versioned fixtures, payload hashes, reproducible outcomes. Include duplicate/out-of-order/corrected fills, late fee, crash and restart, broken quotes, time-zone/expiry boundaries.
4. Broker adapter conformance: capabilities by account/instrument/type, reject unsupported workflows, query/reconcile ambiguous submit, combo support, native bracket/OCO semantics, callback gaps, disconnect, pacing, order amendments.
5. Frontend Playwright: every page, control, keyboard mode, layout, loading/error/stale state, U0 snapshots, config apply, wealth progression, subscribed alert templates and user onboarding.
6. Crash/fault injection: journal fsync-before/after send, disk full, slow SQLite, quote burst, time change, power loss, provider outage, network split, notification retry backlog and unclean shutdown.
7. Security/privacy: credentials not in traces, account isolation, role and destination authorization, WebSocket scope, SMS/Telegram opt-out, PII masking, signed updates, no unsafe import.
8. Performance: wall-clock + monotonic timestamp mapping; p50/p95/p99/p99.9/histograms under specified quote load, scanner count, order load, disk hardware and broker adapter; overload graceful degradation. No success claim from average only.
9. Operator UAT: owner approves one bounded slice after reviewing UI, fixtures, evidence and changed-files list. Gate and acceptance status are recorded in workbook; no concurrent unstable slices.

### 14.1 Nonnegotiable adversarial acceptance stories

- Partial BUY 1,000 → first 200 filled → immediate valid coverage obligation and target dispatch → 800 entry still working → 200 exit → 300 later BUY → correct reservations and realized+unrealized P&L.
- Target+stop race cannot over-reserve; UNKNOWN cancellation conservatively reserves until reconciled.
- Spread leg report correction after temporary close reopens/revises accounting without P&L duplication.
- Config, broker and instrument switch concurrently with BUY partial fill does not reassign existing contract/account/model.
- Market-data stale during fast-market burst blocks unsafe entry but does not stop recovery/exit supervision.
- Engine crash before vs after durable order intent, during broker timeout, and notification provider hang cannot invent external status.
- Wealth five plans identical replay results, each trading account isolated, late fees create one correction.
- Critical Telegram down, email slow, SMS opt-out and in-app disconnect: source executions/protections remain correct, alerts show failed/retry status without leakage.
- Broker switched while old broker still holds 0DTE positions: old broker/account protections remain supervised/pinned.
- Native desktop closed/updated while engine runs; if machine sleeps, UI reports degraded and requires reconcile-before-entry.

## 15. Performance envelope and release gating

**Baseline candidate SLOs; all measured on G0-defined hardware and workloads.** Hot normalized quote publication p99 <1ms on bounded subscribed hot subset; hot deterministic rule evaluation p99 <2ms where feasible; validated signal-to-completed transport handoff p99.9 ≤35ms, including approved risk, durable intent and adapter queue; eligible config HOT_ATOMIC effective acknowledgment p99 ≤1s; cached view switch p99 ≤100ms; prewarmed trade-context and preconnected route switch p99 ≤1s; critical notification intent evaluation separately measured as above. Maintain separate broker acknowledgment/fill histograms and market-quote source age distributions.

All SLOs require zero financial invariant violations and no hidden loss of queued order/market events. Overload strategy must prioritize fills, order reconciliation and Shields; optional scanner, backfill, research, chart repaint and normal messaging degrade first. A failed safety test overrides passing latency numbers. Validate supported broker account sizes and market burst classes and report exclusions; no unqualified 'institutional HFT' claim.

## 16. Release and development gates — UI first, one slice at a time

| Gate | Objective | Evidence and STOP condition |
|---|---|---|
| **U0** | Interactive, fully navigable **static-data UI prototype** | Offline React mock, V1 page/control inventory, alerts/wealth/spread/scalper simulation, Playwright visual/accessibility, user loves/approves UX via `UI_PROTOTYPE_APPROVED` |
| **G0** | Runtime V1 parity and **architecture/behavioral signoff** | Complete workbook; every config field mapped; event schemas/FSM/ledger/broker matrix/templates/tests; unresolved policy decisions approved; `ARCHITECTURE_FROZEN` |
| S0 | Clean Rust workspace, typed canonical events, journal, config replay, simulated broker and UI contract | Unit/property/journal crash tests; no live path |
| S1 | Canonical market feed, full-contract registry, SPXW/ES quote book, subscription quality | Staleness, age, gap, reconnection, 120s/300s bars replay |
| S2 | Account authority, risk/global budget, OMS and order journal | Ambiguous send, duplicated fills, cancel+fill, exposure invariants |
| S3 | First-fill protections, averaging, stop/target races, Shields/watchdog | 1000/200/+3% adversarial scenario and replay |
| S4 | Manual scalper desk, user-managed policy and exact context/switches | Live-looking simulation → restricted paper only; UI/latency tests |
| S5 | Multi-leg spread execution and accounting | Combo capabilities and leg partial/unknown tests |
| S6 | Scanner/strategy rule studio, config hot apply, 0DTE policies | Config-only rules, replay same logic, no mixed policies |
| **S7** | **Alerts Center**: enrollment, templates, Telegram/email/in-app and certified SMS adapter | No alert blocking fill path, per-user privacy, consent, routing, attempts, crash recovery, UI regression |
| S8 | Five Wealth Models, backtesting, research, data/history, complete reporting | Exactly-once ledger-derived wealth updates, model progression, history/run manifests |
| S9 | Remaining broker adapters, desktop installer, accounts and advanced analytics | Capability-certified IBKR/tastytrade/Tradier/Schwab by supported order type; signed update rollback |
| S10 | Production qualification | Paper/shadow, load, fault injection, security, entitlement, controlled live rollout per broker/instrument/account |

U0 and G0 may overlap in read-only requirements work, **but production Rust development S0 cannot begin until both U0 and G0 are explicitly approved**. One implementation slice active at a time. A slice completes only when requirements, config fields, tests, performance, manual approval and traceability statuses are complete; a UI mock alone is not completion.

### 16.1 Freeze and change control

Freeze invariants, ownership topology, canonical identities/events, contract boundaries and acceptance criteria; do not freeze code internals. Any change to account ownership, order semantics, event payload versions, capabilities, risk model, persistence durability, alert recipient isolation or extra crates requires an ADR with backwards compatibility, benchmark and regression evidence. Kiro cannot silently redesign architecture because one implementation task is inconvenient.

## 17. Exact Gate0 deliverables and unresolved decisions

G0 outputs in `architecture/gate0/` must include:

1. Source-linked **complete feature + UI-control inventory**, with active/runtime status and tests (companion workbook).
2. **Field-level config manifest** for every control, including alerts templates, destinations and wealth progression; migration rules and activation classes.
3. Canonical Rust instrument/order/position/trade/spread/wealth/notification event schema and version evolution policy.
4. Account Authority state machine, financial reservation consistency, cross-broker Global Budget Arbiter and durable side-effect protocol.
5. Fill-driven exit, averaging, target-stop race, reconciliation and 0DTE expiration/exercise decision tables.
6. Precision accounting and trade-cycle receipt financial policy and corrected receipt revision.
7. Real broker/data capability matrix **by broker × account × instrument × order/spread type** (certify only after supported vendor/test evidence).
8. Market-data quality, five-session historical retention, exact two/five-minute bar and Greeks/source quality protocol.
9. Deep Config flow, instrument/broker switch state machines, environment safety and UX contract.
10. **Alerts event/template catalog, enrollments/consent, recipient routing, delivery state machine, privacy, critical escalation, provider adapters and test matrix.**
11. Desktop installation, on-prem/remote modes, security, entitlement/licensing, recovery and process fencing.
12. Named hardware and event-burst benchmark fixtures, pytest V1-to-Rust golden behavioral migration plan (fixtures only; V2 runtime remains Rust).
13. Risk-scored open policy decisions (owner, candidate safe default, alternatives, deadline and signoff).
14. Freeze readiness report that distinguishes `PASS` with executed evidence, `UNKNOWN`, `FAIL`; exact `ARCHITECTURE_FROZEN` or `NOT_READY` recommendation.

**Still needs human policy approval before production coding:** percent-return denominator (gross/net and spread), partial-fill target lot aggregation/VWAP, native stop/target OCO policy per broker, 0DTE liquidation timetable by class, wealth available capital during unsettled trades, manual vs automated protection policy, SMS provider and consent jurisdiction, which notification classes can override quiet hours with explicit enrollment, privacy scope for external messages, and broker capability fallback. Mark each `DECISION_PENDING`; do not invent.

## 18. Final signoff criterion

**Ready for U0 + G0 now.** This document is a sufficiently deep, consolidated planning baseline to instruct a high-capability agent to build the UI mock and perform required proofs. It is **not** evidence that all active V1 features or all multi-broker conditions are proven. Production-code permission follows the operator's `UI_PROTOTYPE_APPROVED` and `ARCHITECTURE_FROZEN`; each vertical slice then requires own test/proof gate. **Only after S10 certification** may a production-quality label be used for certified environments. Preserve V1 unchanged throughout.

---

### Appendix A. Canonical IDs and default statuses (illustrative)

`TenantId`, `UserId`, `AccountId`, `BrokerRouteId`, `FeedSourceId`, `CanonicalInstrumentId`, `StrategyId`, `ConfigVersion`, `WealthPlanId`, `TradePlanId`, `TradeCycleId`, `OrderIntentId`, `BrokerOrderId`, `ExecutionId`, `LotId`, `ReservationId`, `EventId`, `NotificationId`, `EnrollmentId`, `DestinationId`, `TemplateId`, `CorrelationId`. All must be opaque, validated and scoped; do not use ticker alone as a key. Explicit statuses: `LIVE`, `STALE`, `WARMING`, `GAP`, `RECOVERING`, `UNKNOWN`, `SUBMISSION_UNKNOWN`, `CLOSED_PROVISIONAL`, `CLOSED_FINAL`, `DELIVERY_RETRY`, `DELIVERY_FAILED`, `CONFIG_STAGED`, `CONFIG_EFFECTIVE`.

### Appendix B. Non-copy security reminder

V1 upload may contain seed databases or credential/key artifacts. Do not include source credentials, customer contact data, email lists, Telegram chat IDs, broker tokens or historical account IDs in U0 fixture bundles, logs, bug reports, public screenshots, sample messages or generated documents. If any key in a distributed snapshot remains active, rotate and remove it under the owner's secure process.

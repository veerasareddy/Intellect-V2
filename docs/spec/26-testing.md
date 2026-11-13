# 26 — Testing

Regression safety is designed in: every rule in this spec has a planned test ID, every V1
incident is a replay fixture, and the engine is deterministic so any recorded session can be
replayed bit-for-bit.

## 1. Layers

| # | Layer | What it proves | Tooling | Requirement |
|---|---|---|---|---|
| 1 | Unit | Every FSM transition (T-FSM-001…133), shield rule, ladder step, tick rounding, posting rule | `cargo test` | REQ-TEST-001 |
| 2 | Property | Balanced ledger; no oversell; ≤ 1 protective order per ExposureKey; duplicate fill has no effect; ≤ 1 trade per signal; spread leg conservation; deterministic replay | `proptest` (engine), fast-check (mock) | REQ-TEST-002 |
| 3 | Golden | Indicators, VOG decisions and sizer results equal values captured from V1 on recorded SPX and ES bars | `insta` | REQ-TEST-003 |
| 4 | Replay | Recorded sessions and every 17b lesson fixture produce the expected journal | replay harness | REQ-TEST-004 |
| 5 | Venue conformance | Place, amend, cancel, combo, partial fill, reject, disconnect, unknown order — per venue, per order type | adapter suites against paper accounts and recorded sessions | REQ-TEST-005 |
| 6 | Fault injection | Crash before/after journal append, crash during unacked send, disk full, venue disconnect, feed stall, alert provider down | fault harness | REQ-TEST-006 |
| 7 | Performance | Internal budgets in 03-latency; no hot-path allocation | `criterion`, allocation-counting allocator, HDR | REQ-PERF-006, REQ-PERF-008 |
| 8 | UI | Components, every control, every scenario, visual baselines 1440/1280 px, axe, render budget, network guard | Vitest, RTL, Playwright | REQ-TEST-010 |
| 9 | Shadow | V2 beside V1 on the same market data; decision diff within tolerance | shadow runner | REQ-TEST-008 |

Rules: no skipped or quarantined tests (REQ-TEST-007); a confirmed defect adds a permanent
test before its fix merges; a failing golden value is investigated, never re-blessed to make
CI green.

## 2. Venue conformance matrix

Status per cell: CERTIFIED, LIMITED (with stated policy), UNSUPPORTED, NOT_TESTED.

| Capability | IBKR | Tastytrade | Schwab | Tradier |
|---|---|---|---|---|
| LMT buy / sell | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| MKT sell | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Amend in place | NOT_TESTED | UNSUPPORTED (place-then-cancel) | UNSUPPORTED (place-then-cancel) | UNSUPPORTED (place-then-cancel) |
| Cancel | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Native combo (vertical, IC) | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Partial fill events | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Client order ID query | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Execution history recovery | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Commission reports | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Reconnect + resync | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |

Certification order per venue: **SPX → SPY → ES → NQ → QQQ → IWM** (REQ-TEST-009).

## 3. Scenario catalogue (Phase 1 mock and Phase 2 replay)

Built SPX first, then repeated for SPY, ES, NQ, QQQ and IWM (REQ-MOCK-005).

| # | Scenario | What must happen | Key requirements |
|---|---|---|---|
| 1 | `NORMAL_SESSION` | Quotes stream, scanners evaluate, a few decisions, one trade round trip | REQ-SIG-006 |
| 2 | `BUY_PARTIAL_FILL_PROTECT` | SPX BUY 1000: 200 fill → protection 200; 200 sell; 300 more fill → protection 300; remainder working | REQ-PRT-001, REQ-ACC-003 |
| 3 | `TARGET_HIT` | Protective target fills; broker-zero; receipt PROVISIONAL → FINAL | REQ-ACC-006 |
| 4 | `SHIELD_HARD_STOP_LADDER_TO_MKT` | Loss passes hard stop; RUNG0…RUNG3 never upward; MKT | REQ-PRT-011 |
| 5 | `TIME_STOP_PROFIT_LOCK` | Green at time stop → target to entry + trail, profit lock; later dip cannot reprice lower | REQ-PRT-009 |
| 6 | `SOFT_STOP_REPRICE` | Loss ≥ soft stop after time stop → target to entry − modify % | REQ-PRT-009 |
| 7 | `MAX_HOLD_EXIT` | Max hold reached → market sell via ladder | REQ-PRT-009 |
| 8 | `CANCEL_REPLACE_FILL_RACE` | Fill arrives while a cancel-replace is pending; no oversell; coverage correct | REQ-PRT-004 |
| 9 | `SPREAD_CREDIT_ENTRY_EXIT` | SPX put credit spread as native combo; take-profit at 50% | REQ-SPR-003, REQ-SPR-004 |
| 10 | `SPREAD_PARTIAL_LEG_REFUSED` | Venue without combo support → `COMBO_UNSUPPORTED`; no legging | REQ-SPR-003 |
| 11 | `OSS_SIGNAL_VOG_GO` | OSS ema_cross on SPX 5900C → VOG GO with values → trade | REQ-SIG-002, REQ-SIG-007 |
| 12 | `OSS_SIGNAL_VOG_NO_GO` | VOG NO_GO with named failures; cooldown suppresses repeats | REQ-SIG-009 |
| 13 | `VOG_INSUFFICIENT_DATA_REJECT` | Strike with 142/200 bars → reject with evidence | REQ-SIG-008 |
| 14 | `DRY_RUN_PIPELINE` | Dry Run on: full pipeline, SimBroker fill, 🧪 DRY book, no wealth posting | REQ-DRY-003, REQ-DRY-004 |
| 15 | `DRY_RUN_MANUAL_BYPASS` | Dry Run on: manual order still goes to the (mock) broker | REQ-DRY-005 |
| 16 | `DRY_RUN_PROTECTS_REAL_EXPOSURE` | Dry Run on with a real position: protection still placed | REQ-DRY-005 |
| 17 | `STALE_FEED_BLOCKS_ENTRY` | Feed stale 15 s → entries blocked on that instrument, exits continue | REQ-MD-002 |
| 18 | `BROKER_DISCONNECT_WITH_OPEN_ORDER` | Venue DOWN with working order; reconnect → SYNCING → sweep → READY | REQ-PRT-014 |
| 19 | `INSTRUMENT_SWITCH_PINNED_PROTECTION` | Switch SPX → SPY with open SPX position: 409, confirm, SPX protection unchanged | REQ-MD-012 |
| 20 | `CONFIG_APPLY_REJECT_ROLLBACK` | Invalid hard stop rejected; valid one applied; rollback restores; open trade keeps its version | REQ-CFG-003, REQ-CFG-005 |
| 21 | `WEALTH_5_PLAN_PROGRESSION` | Each plan advances weeks only through postings | REQ-WM-002 |
| 22 | `LATE_FEE_CORRECTION_REVISED` | Fee correction → receipt REVISED v2; wealth corrected once | REQ-ACC-005, REQ-WM-006 |
| 23 | `ALERT_TELEGRAM_FAIL_RETRY` | Telegram down: retries, FAILED_PERMANENT; protection timing unaffected | REQ-ALR-003 |
| 24 | `RESTART_RECONCILE` | Restart mid-trade: replay, shield state restored, reconcile, READY | REQ-PRT-010, REQ-ACC-007 |

## 4. Test ID areas

`T-A` architecture · `T-ACC` accounting · `T-MD` market data · `T-SIG` signals ·
`T-PRT` protection · `T-SPR` spreads · `T-WM` wealth · `T-DRY` dry run · `T-ALR` alerts ·
`T-CFG` config · `T-API` endpoint contracts · `T-SEC` security · `T-REL` release ·
`T-UI` interface · `T-PERF` performance · `T-FSM` state transitions · `T-L` V1 lessons ·
`T-TEST` meta (shadow, certification).

# 08 — State Machines

Every state machine in V2 is listed here with its full transition table. Each transition row
carries exactly one test ID (`T-FSM-NNN`); Phase 2 creates one unit test per row
(REQ-TEST-001). A transition not in a table is illegal and is rejected with reason
`ILLEGAL_TRANSITION`.

Order lifecycle, protection coverage and trade cycle are **separate** machines. V1 used one
30-stage enum for all three; separating them removes the "bridge race" repair edges V1
needed.

Owner of every machine below is the component named in its heading.

### Decision (SignalEngine, per signal)

```mermaid
stateDiagram-v2
  [*] --> RECEIVED
  RECEIVED --> EVALUATING
  EVALUATING --> APPROVED
  EVALUATING --> SUPPRESSED
  APPROVED --> [*]
  SUPPRESSED --> [*]
```

| From | Event / guard | To | Test |
|---|---|---|---|
| — | Signal arrives from scanner, OSS or schedule | RECEIVED | T-FSM-001 |
| RECEIVED | Lane resolved for the signal | EVALUATING | T-FSM-002 |
| EVALUATING | All 8 gates PASS or SKIP | APPROVED (EntryIntent emitted) | T-FSM-003 |
| EVALUATING | Any gate FAIL | SUPPRESSED(reason, evidence) | T-FSM-004 |
| RECEIVED | Duplicate idempotency key | SUPPRESSED(`DUPLICATE_SIGNAL`) | T-FSM-005 |

### Trade cycle (AccountAuthority, per trade)

```mermaid
stateDiagram-v2
  [*] --> PLANNED
  PLANNED --> ENTRY_WORKING
  ENTRY_WORKING --> OPEN
  ENTRY_WORKING --> ABANDONED
  OPEN --> EXITING
  EXITING --> FLAT_PENDING_FINAL
  OPEN --> FLAT_PENDING_FINAL
  FLAT_PENDING_FINAL --> CLOSED_FINAL
  CLOSED_FINAL --> CLOSED_FINAL : correction → receipt REVISED
```

| From | Event / guard | To | Test |
|---|---|---|---|
| — | EntryIntent accepted or manual order accepted | PLANNED | T-FSM-006 |
| PLANNED | Entry order written to socket | ENTRY_WORKING | T-FSM-007 |
| PLANNED | Risk rail or venue refusal before send | ABANDONED(reason) | T-FSM-008 |
| ENTRY_WORKING | First confirmed entry fill | OPEN (protection obligated) | T-FSM-010 |
| ENTRY_WORKING | Entry cancelled, rejected or expired with 0 fills | ABANDONED | T-FSM-011 |
| OPEN | Further entry fill | OPEN (protection required qty grows) | T-FSM-012 |
| OPEN | Exit decided: protective sell starts filling, shield exit, or owner exit | EXITING | T-FSM-013 |
| EXITING | Exit fill, ledger qty still > 0 | EXITING | T-FSM-014 |
| EXITING | Ledger qty 0 AND broker position 0 for ExposureKey | FLAT_PENDING_FINAL (receipt PROVISIONAL) | T-FSM-009 |
| OPEN | Ledger qty 0 AND broker position 0 (exit filled in one fill) | FLAT_PENDING_FINAL | T-FSM-015 |
| EXITING | Ledger qty 0 but broker position ≠ 0 | EXITING + RECONCILING overlay | T-FSM-016 |
| FLAT_PENDING_FINAL | All commission reports received, or fee timeout (D-04) | CLOSED_FINAL (receipt FINAL, wealth posting) | T-FSM-017 |
| CLOSED_FINAL | Late fee or execution correction | CLOSED_FINAL (receipt REVISED n+1, wealth correction posting) | T-FSM-018 |
| any non-terminal | Broker and ledger quantities differ | same state + RECONCILING overlay; entries blocked on ExposureKey | T-FSM-019 |
| RECONCILING overlay | Quantities agree again | overlay cleared | T-FSM-020 |
| OPEN or EXITING | Attempt to mark FAILED | refused `FILL_EVIDENCE_PRESENT` | T-FSM-021 |

ABANDONED and CLOSED_FINAL are terminal. A trade with fill evidence can only end through
CLOSED_FINAL (REQ-ACC-006).

### Order (AccountAuthority, per order)

```mermaid
stateDiagram-v2
  [*] --> CREATED
  CREATED --> SUBMITTING
  SUBMITTING --> ACKED
  SUBMITTING --> UNKNOWN
  SUBMITTING --> REJECTED
  ACKED --> PARTIAL
  ACKED --> FILLED
  PARTIAL --> FILLED
  ACKED --> CANCEL_PENDING
  PARTIAL --> CANCEL_PENDING
  CANCEL_PENDING --> CANCELLED
  CANCEL_PENDING --> FILLED
  ACKED --> REPLACE_PENDING
  REPLACE_PENDING --> ACKED
  UNKNOWN --> ACKED
```

| From | Event | To | Test |
|---|---|---|---|
| — | Authority creates order, intent journaled | CREATED | T-FSM-022 |
| CREATED | Bytes written to venue socket | SUBMITTING | T-FSM-023 |
| SUBMITTING | Venue ack | ACKED | T-FSM-024 |
| SUBMITTING | No answer within venue ack timeout (IBKR 3 s, REST venues 5 s) | UNKNOWN (no retry; query by client ID) | T-FSM-025 |
| SUBMITTING | Venue reject | REJECTED (terminal) | T-FSM-026 |
| ACKED | Venue reject after ack | REJECTED (terminal) | T-FSM-027 |
| ACKED | Partial fill | PARTIAL (remaining qty is live coverage) | T-FSM-028 |
| ACKED | Full fill | FILLED (terminal) | T-FSM-029 |
| PARTIAL | Further partial fill | PARTIAL | T-FSM-030 |
| PARTIAL | Final fill | FILLED (terminal) | T-FSM-031 |
| ACKED | Cancel sent | CANCEL_PENDING (can still fill) | T-FSM-032 |
| PARTIAL | Cancel sent | CANCEL_PENDING | T-FSM-033 |
| CANCEL_PENDING | Venue confirms cancel | CANCELLED (terminal) | T-FSM-034 |
| CANCEL_PENDING | Fill arrives before cancel confirm | CANCEL_PENDING with filled qty, or FILLED if complete | T-FSM-035 |
| ACKED | Amend sent | REPLACE_PENDING | T-FSM-036 |
| REPLACE_PENDING | Venue confirms amend | ACKED (new price/qty) | T-FSM-037 |
| REPLACE_PENDING | Venue rejects amend (e.g. IBKR Error 201) | ACKED (old price/qty) + reason | T-FSM-038 |
| UNKNOWN | Query finds order working | ACKED | T-FSM-039 |
| UNKNOWN | Query finds order filled | FILLED (executions recovered from history) | T-FSM-040 |
| UNKNOWN | Query finds nothing after 3 queries over 10 s | ABANDONED_UNKNOWN + alert `order.unknown` | T-FSM-041 |
| ACKED or PARTIAL | Venue expiry (end of day, 0DTE) | EXPIRED (terminal) | T-FSM-042 |

### Protection (AccountAuthority, per ExposureKey)

`required = attributable_open_qty − confirmed_exit_qty` and
`working = Σ remaining qty of live protective orders (ACKED, PARTIAL, REPLACE_PENDING, CANCEL_PENDING)`.

```mermaid
stateDiagram-v2
  [*] --> NONE
  NONE --> OBLIGATED
  OBLIGATED --> PLACING
  PLACING --> COVERED
  COVERED --> GAP
  GAP --> PLACING
  COVERED --> OVER
  OVER --> COVERED
  COVERED --> EXIT_MODE
  EXIT_MODE --> NONE
  COVERED --> NONE
```

| From | Event / guard | To | Test |
|---|---|---|---|
| NONE | Entry fill makes required > 0 | OBLIGATED (fill → wire timer starts) | T-FSM-043 |
| OBLIGATED | Protective order written to socket | PLACING | T-FSM-044 |
| OBLIGATED | Protection state unknown (no target, no contract mapping, venue down) | OBLIGATED + `PROTECTION_STATE_UNKNOWN` named; nothing placed | T-FSM-045 |
| PLACING | Ack and working = required | COVERED | T-FSM-046 |
| PLACING | Reject | OBLIGATED (retry with backoff 100 ms, 400 ms, 1.6 s, then alert) | T-FSM-047 |
| COVERED | Further entry fill (required > working) | GAP → resize | T-FSM-048 |
| GAP | Resize order written | PLACING | T-FSM-049 |
| COVERED | Working > required (e.g. external exit) | OVER → cancel excess, CRITICAL alert | T-FSM-050 |
| OVER | Excess cancelled | COVERED | T-FSM-051 |
| COVERED | Protective order partially fills | COVERED (required and working both shrink) | T-FSM-052 |
| COVERED | Shield or owner exit decided | EXIT_MODE (stop ladder owns the exit order) | T-FSM-053 |
| EXIT_MODE | Position flat | NONE | T-FSM-054 |
| COVERED | Protective sell fully fills, position flat | NONE | T-FSM-055 |
| COVERED | Protective order cancelled by venue | GAP (repair immediately) | T-FSM-056 |

Venue change method (REQ-PRT-004): IBKR amends in place; Tastytrade, Schwab and Tradier place
the new order, wait for its ack, then cancel the old one; a price change within one tick is
not sent; a change to quantity and price together is a cancel-replace.

### Shield (AccountAuthority, per system-managed trade; durable)

```mermaid
stateDiagram-v2
  [*] --> ARMED
  ARMED --> TIME_STOP_GREEN
  ARMED --> TIME_STOP_RED
  TIME_STOP_GREEN --> EXTENDED
  ARMED --> SOFT_STOP_DONE
  EXTENDED --> EXTENSION_LOSS_DONE
  ARMED --> EXITING
  TIME_STOP_GREEN --> EXITING
  TIME_STOP_RED --> EXITING
  EXTENDED --> EXITING
  SOFT_STOP_DONE --> EXITING
  EXTENSION_LOSS_DONE --> EXITING
```

| From | Event / guard | To | Test |
|---|---|---|---|
| — | Trade OPEN, policy SYSTEM_MANAGED or PROTECTION_ONLY | ARMED (shield resolved once, persisted) | T-FSM-057 |
| any | Loss ≥ hard_stop_pct on stop price (fresh bid ≤ 15 s → mark → stale bid, named) | EXITING (stop ladder) | T-FSM-058 |
| any | Market-time age ≥ effective max hold | EXITING with max_hold_action | T-FSM-059 |
| ARMED | Age ≥ time_stop_minutes and P&L ≥ 0 | TIME_STOP_GREEN (target → entry + trail_pct; profit lock; max hold extended) | T-FSM-060 |
| ARMED | Age ≥ time_stop_minutes and P&L < 0 | TIME_STOP_RED (target → entry + negative_trail_pct) | T-FSM-061 |
| ARMED or TIME_STOP_RED | Age ≥ time_stop and loss ≥ soft_stop_pct | SOFT_STOP_DONE (target → entry − soft_stop_modify_pct) | T-FSM-062 |
| TIME_STOP_GREEN | Extension window starts | EXTENDED | T-FSM-063 |
| EXTENDED | Extension loss enabled and P&L < 0 in window | EXTENSION_LOSS_DONE (target → entry − extension_loss_pct) | T-FSM-064 |
| any after time stop | Stale sell: resting limit > current × (1 + stale_sell_gap_pct) | EXITING (market) | T-FSM-065 |
| TIME_STOP_GREEN (profit locked) | Soft-stop reprice proposed | refused `PROFIT_LOCKED` (extension loss is the named exception) | T-FSM-066 |
| any | Engine restart | same state restored from journal before first evaluation | T-FSM-067 |

### Stop ladder (AccountAuthority, per exit; in memory by design)

| From | Event / guard | To | Test |
|---|---|---|---|
| — | Stop exit decided, fresh bid available | RUNG0: LMT at bid − 2 ticks | T-FSM-068 |
| — | No fresh bid, no valid rung price, or position not seen | MKT immediately, reason named (`LADDER_SKIPPED:*`) | T-FSM-069 |
| RUNG0 | 1 s elapsed, unfilled | RUNG1: reprice from fresh bid − 2 ticks, never upward | T-FSM-070 |
| RUNG1 | 1 s elapsed, unfilled | RUNG2 | T-FSM-071 |
| RUNG2 | 1 s elapsed, unfilled | RUNG3 | T-FSM-072 |
| RUNG3 | 1 s elapsed, unfilled | MKT | T-FSM-073 |
| any rung | Rung order not accepted by venue | MKT now | T-FSM-074 |
| any | Position flat | DONE | T-FSM-075 |

### Venue connection (venue adapter, per venue)

| From | Event | To | Test |
|---|---|---|---|
| DISCONNECTED | Connect command or auto-reconnect | CONNECTING | T-FSM-076 |
| CONNECTING | Session established and authenticated | AUTHENTICATED | T-FSM-077 |
| CONNECTING | Auth failure | DISCONNECTED + `venue.auth_failed` | T-FSM-078 |
| AUTHENTICATED | Begin order, position and execution sync | SYNCING (protection allowed) | T-FSM-079 |
| SYNCING | Reconciliation complete | PROTECTION_SWEEP | T-FSM-080 |
| PROTECTION_SWEEP | Every ExposureKey COVERED or reported | READY (entries allowed) | T-FSM-081 |
| READY | Heartbeat late or partial outage | DEGRADED (entries blocked) | T-FSM-082 |
| READY or DEGRADED | Socket lost | DOWN → reconnect backoff 1 s, 2 s, 4 s … 30 s | T-FSM-083 |
| DEGRADED | Heartbeat restored | READY | T-FSM-084 |

### Feed quality (MarketHub, per instrument)

| From | Event | To | Test |
|---|---|---|---|
| — | Subscription started | WARMING | T-FSM-085 |
| WARMING | First valid quote and chain snapshot | LIVE | T-FSM-086 |
| LIVE | No data > 15 s (unchanged-but-live keepalive counts as data) | STALE + re-subscribe | T-FSM-087 |
| STALE | No data > 60 s | DOWN + alert `marketdata.stale` | T-FSM-088 |
| STALE or DOWN | Data resumes | RECOVERING | T-FSM-089 |
| RECOVERING | 3 consecutive valid updates | LIVE + alert `marketdata.recovered` | T-FSM-090 |

### Platform mode (ModeController)

| From | Event | To | Test |
|---|---|---|---|
| — | Process start | BOOTING | T-FSM-091 |
| BOOTING | DB and journal integrity pass | REPLAYING | T-FSM-092 |
| BOOTING | Integrity fails | HALTED | T-FSM-093 |
| REPLAYING | Journal replayed, shield state restored | RECONCILING | T-FSM-094 |
| RECONCILING | All linked venues past SYNCING and boot readiness gate passes | READY | T-FSM-095 |
| READY | HALT-tier invariant fires | HALTED (entries off; protection continues) | T-FSM-096 |
| HALTED | HALT invariant clears | READY | T-FSM-097 |
| READY | Owner engages kill switch | EXIT_ONLY | T-FSM-098 |
| EXIT_ONLY | Owner releases kill switch | READY | T-FSM-099 |
| any | Shutdown command | SHUTTING_DOWN | T-FSM-100 |

Per-ExposureKey `ENTRY_BLOCKED(reason)` is a SCOPE overlay, not a platform mode.

### Config version (ConfigAuthority, per section)

| From | Event | To | Test |
|---|---|---|---|
| — | Draft saved | DRAFT | T-FSM-101 |
| DRAFT | Validation passes (schema, bounds, cross-field, venue capability) | VALIDATED | T-FSM-102 |
| DRAFT | Validation fails | REJECTED(reason) | T-FSM-103 |
| VALIDATED | Apply at atomic boundary | APPLIED (effective, new version) | T-FSM-104 |
| APPLIED | Newer version applied | SUPERSEDED | T-FSM-105 |
| SUPERSEDED | Owner rolls back to it | APPLIED (as a new version number) | T-FSM-106 |

### Receipt (AccountAuthority, per trade)

| From | Event | To | Test |
|---|---|---|---|
| — | Trade reaches FLAT_PENDING_FINAL | PROVISIONAL v1 | T-FSM-107 |
| PROVISIONAL | Fees final or timeout | FINAL v1 | T-FSM-108 |
| FINAL | Correction | REVISED v(n+1); earlier versions unchanged | T-FSM-109 |

### Alert delivery (Notify, per alert × channel)

| From | Event | To | Test |
|---|---|---|---|
| — | Alert intent created from committed event | QUEUED | T-FSM-110 |
| QUEUED | Lane full, rate-limited or duplicate | SUPPRESSED(reason) | T-FSM-111 |
| QUEUED | Worker picks it | SENDING | T-FSM-112 |
| SENDING | Provider accepts | SENT_TO_PROVIDER | T-FSM-113 |
| SENDING | Transient error (timeout, 429, 5xx) | RETRY_SCHEDULED (backoff with jitter, max 5) | T-FSM-114 |
| RETRY_SCHEDULED | Backoff elapsed | SENDING | T-FSM-115 |
| SENDING | Permanent error or 5 retries exhausted | FAILED_PERMANENT | T-FSM-116 |

### Update (engine updater)

| From | Event | To | Test |
|---|---|---|---|
| — | Signed manifest lists newer version on channel | AVAILABLE | T-FSM-117 |
| AVAILABLE | Download and signature verified | DOWNLOADED | T-FSM-118 |
| DOWNLOADED | Not flat and market open | WAITING_SAFE_WINDOW | T-FSM-119 |
| WAITING_SAFE_WINDOW | All accounts flat or market closed | BACKUP | T-FSM-120 |
| BACKUP | Backup verified | MIGRATE | T-FSM-121 |
| MIGRATE | Migrations done | HEALTH_CHECK | T-FSM-122 |
| HEALTH_CHECK | Pass | ACTIVE | T-FSM-123 |
| HEALTH_CHECK or MIGRATE | Fail | ROLLED_BACK (previous binary + backup restored) | T-FSM-124 |

### Spread plan (AccountAuthority, per spread)

| From | Event / guard | To | Test |
|---|---|---|---|
| — | Spread accepted, venue supports combo | PLANNED | T-FSM-125 |
| — | Venue does not support combo | refused `COMBO_UNSUPPORTED` | T-FSM-126 |
| PLANNED | Combo order written | COMBO_WORKING | T-FSM-127 |
| COMBO_WORKING | All legs filled in ratio | OPEN | T-FSM-128 |
| COMBO_WORKING or OPEN | Leg quantities diverge | LEG_EXPOSURE_ALERT (CRITICAL, owner action) | T-FSM-129 |
| OPEN | Take-profit, stop-loss, EOD, gamma or breach shield | EXITING | T-FSM-130 |
| EXITING | Close price outside 0 … width + tolerance | EXITING + `INVALID_SPREAD_CLOSE_PRICE` | T-FSM-131 |
| EXITING | All legs flat at broker | FLAT_PENDING_FINAL | T-FSM-132 |
| FLAT_PENDING_FINAL | Fees final | CLOSED_FINAL | T-FSM-133 |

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
  OPEN --> FLAT_ENTRY_WORKING
  EXITING --> FLAT_ENTRY_WORKING
  FLAT_ENTRY_WORKING --> OPEN
  FLAT_ENTRY_WORKING --> FLAT_PENDING_FINAL
  FLAT_PENDING_FINAL --> OPEN : late execution
  OPEN --> EXPIRY_PENDING_SETTLEMENT
  EXPIRY_PENDING_SETTLEMENT --> FLAT_PENDING_FINAL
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
| EXITING | Ledger qty 0 AND broker position 0 for the allocation AND every order of the trade terminal with evidence (closure barrier) | FLAT_PENDING_FINAL (receipt PROVISIONAL) | T-FSM-009 |
| OPEN | Ledger qty 0 AND broker position 0 (exit filled in one fill) AND closure barrier holds | FLAT_PENDING_FINAL | T-FSM-015 |
| EXITING | Ledger qty 0 but broker position ≠ 0 | EXITING + RECONCILING overlay | T-FSM-016 |
| FLAT_PENDING_FINAL | All commission reports received, or fee timeout (D-04) | CLOSED_FINAL (receipt FINAL, wealth posting) | T-FSM-017 |
| CLOSED_FINAL | Late fee or execution correction | CLOSED_FINAL (receipt REVISED n+1, wealth correction posting) | T-FSM-018 |
| any non-terminal | Broker and ledger quantities differ | same state + RECONCILING overlay; entries blocked on ExposureKey | T-FSM-019 |
| RECONCILING overlay | Quantities agree again | overlay cleared | T-FSM-020 |
| OPEN or EXITING | Attempt to mark FAILED | refused `FILL_EVIDENCE_PRESENT` | T-FSM-021 |
| OPEN or EXITING | Ledger qty 0 and broker position 0, but an order of the trade that can add exposure (ENTRY, including UNKNOWN or CANCEL_PENDING) is not terminal | FLAT_ENTRY_WORKING (no receipt, protection NONE, entry reservation kept) | T-FSM-134 |
| FLAT_ENTRY_WORKING | Further entry fill | OPEN (new lot, protection obligated at once) | T-FSM-135 |
| FLAT_ENTRY_WORKING | Every order of the trade terminal with evidence, ledger 0, broker 0 | FLAT_PENDING_FINAL (receipt PROVISIONAL) | T-FSM-136 |
| FLAT_ENTRY_WORKING | Owner cancels the entry remainder, or `trade.cancel_entry_remainder_on_flat` is on | FLAT_ENTRY_WORKING (cancel pending; the remainder can still fill) | T-FSM-137 |
| FLAT_PENDING_FINAL | Execution arrives for an order of the trade (fill reported after its terminal status) | OPEN + RECONCILING overlay; PROVISIONAL receipt VOID; CRITICAL `trade.fill_after_terminal` | T-FSM-138 |
| OPEN | Expiry day reached and a lot is still open at the contract's calendar close | EXPIRY_PENDING_SETTLEMENT (no receipt FINAL; entries on the key blocked) | T-FSM-164 |
| EXPIRY_PENDING_SETTLEMENT | Broker reports expiry, exercise, assignment or cash settlement for every open lot | FLAT_PENDING_FINAL (receipt PROVISIONAL; settlement value recorded) | T-FSM-165 |
| EXPIRY_PENDING_SETTLEMENT | Exercise or assignment delivers stock or futures | FLAT_PENDING_FINAL for the option trade + EXTERNAL/UNRESOLVED allocation for the delivered position, CRITICAL `position.delivered_at_expiry` | T-FSM-166 |
| EXPIRY_PENDING_SETTLEMENT | No broker report by `expiry.settlement_report_timeout_h` | stays; RECONCILING overlay; CRITICAL `engine.reconciliation.incomplete` | T-FSM-167 |
| CLOSED_FINAL | Execution arrives that changes quantity (not a fee or price correction) | CLOSED_FINAL unchanged; a continuation trade (`continuation_of` = this trade, same policy) opens with protection obligated; CRITICAL `trade.fill_after_final` | T-FSM-139 |

ABANDONED and CLOSED_FINAL are terminal. A trade with fill evidence can only end through
CLOSED_FINAL (REQ-ACC-006).

**Closure barrier (REQ-ACC-011, review B03).** A trade cycle cannot become FINAL while any of
its orders can still produce a fill. "Flat for a moment" (FLAT_ENTRY_WORKING) is not "closed":
no receipt and no wealth posting exist until the barrier holds. A FINAL trade is never
reopened; a quantity-changing execution after FINAL opens a continuation trade (T-FSM-139).

Worked case (09 §7): BUY 1,000 → 200 fill → 200 target sell fills → FLAT_ENTRY_WORKING with
800 working → 300 more fill → OPEN → 300 sell → FLAT_ENTRY_WORKING → owner cancels 500 →
cancel confirmed → FLAT_PENDING_FINAL → fees → CLOSED_FINAL with one receipt and one wealth
posting.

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
  UNKNOWN --> FILLED
  UNKNOWN --> NOT_ACCEPTED
  UNKNOWN --> UNKNOWN_OWNER_ACKNOWLEDGED
  UNKNOWN --> OFF_PLATFORM_RESOLVED
  UNKNOWN_OWNER_ACKNOWLEDGED --> OFF_PLATFORM_RESOLVED
```

| From | Event | To | Test |
|---|---|---|---|
| — | Authority creates order; mutation record appended to the journal | CREATED | T-FSM-022 |
| CREATED | Record durable (`seq ≤ durable_seq`), then bytes written to the venue socket | SUBMITTING | T-FSM-023 |
| SUBMITTING | Venue ack | ACKED | T-FSM-024 |
| SUBMITTING | No answer within venue ack timeout (IBKR 3 s, REST venues 5 s) | UNKNOWN (no retry; query by the strongest certified native lookup) | T-FSM-025 |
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
| UNKNOWN | Query finds nothing (NOT_FOUND) | UNKNOWN(NOT_FOUND, attempt n): reservations, quarantine and executable-quantity counting kept; alert `order.unknown`, CRITICAL after `order.unknown_escalate_s` | T-FSM-041 |
| UNKNOWN | PROVEN_NOT_ACCEPTED: the venue's certified `lookup` (05 §1a) is authoritative for the session and says the native identity was never accepted, AND execution history since creation has no execution for it, AND broker position equals the ledger, AND `order.unknown_min_settle_s` has passed. The lookup answer is the evidence; the empty history and matching position are necessary but never sufficient on their own | NOT_ACCEPTED (terminal; reservations released) | T-FSM-140 |
| UNKNOWN | Query finds a terminal status (cancelled, rejected, expired) with the venue's evidence | that terminal state | T-FSM-141 |
| UNKNOWN | Owner acknowledges the risk: re-authenticated (password, and TOTP when enabled), typed acknowledgement that names the worst-case exposure in dollars | UNKNOWN_OWNER_ACKNOWLEDGED: nothing released; quarantine, reservation and executable counting kept; CRITICAL reminders every 15 min instead of every 60 s | T-FSM-143 |
| UNKNOWN or UNKNOWN_OWNER_ACKNOWLEDGED | Owner records an off-platform resolution: re-authenticated, broker reference (ticket, chat or confirmation number), statement that the broker's order and execution screens show no such order | OFF_PLATFORM_RESOLVED (order terminal, audited); its quarantine and worst-case risk move to a LATE_FILL_WATCH on the ExposureKey — **not released** | T-FSM-160 |
| LATE_FILL_WATCH | An execution arrives for the order's native identity | Applied to its trade (a continuation trade if that trade is FINAL), protection obligated at once, CRITICAL `order.late_fill_after_resolution` | T-FSM-161 |
| LATE_FILL_WATCH | The venue's certified lookup (05 §1a) returns **the order itself** in a terminal state — CANCELLED, REJECTED or EXPIRED — with its native identity and final filled quantity, and every execution up to that quantity is in the ledger | Watch released: risk reservation returned, entries on the ExposureKey allowed again | T-FSM-162 |
| LATE_FILL_WATCH | The contract has expired (calendar last-trade time passed, REQ-MD-017), a broker position observed after `expiry.settlement_report_timeout_h` equals the ledger, and the venue has reported the expiry outcome for every lot | Watch released (an expired contract can no longer trade, and late reports of earlier fills have had their window) | T-FSM-168 |
| LATE_FILL_WATCH | Execution history, an open-order query or a position snapshot shows nothing for the order, and neither condition above holds | Watch kept; nothing released (fourth review: absence of fills does not prove an order is dead) | T-FSM-169 |
| CREATED or SUBMITTING | Engine restart finds no ack and no terminal record | UNKNOWN(`POSSIBLY_SENT`); never re-sent | T-FSM-145 |
| REPLACE_PENDING | Fill on the original before the venue confirms the change | REPLACE_PENDING with filled qty; one native order under certified ATOMIC_AMEND counts max(old, new) remaining once | T-FSM-146 |
| ACKED or PARTIAL | Venue expiry (end of day, 0DTE) | EXPIRED (terminal) | T-FSM-042 |

**No timeout-based abandonment (REQ-A-026, review B04).** Absence from an open-order query
never proves an order was not accepted. NOT_FOUND and PROVEN_NOT_ACCEPTED are different
evidence; only the second, or the end of a LATE_FILL_WATCH, releases exposure and risk
reservations. A watch ends only on evidence about **the order** (a terminal status from the
venue) or the **contract** (expired, with a matching post-expiry position); an execution history
with no fills proves only that nothing has filled yet and never ends a watch (T-FSM-169). An
execution for the order's native identity is applied and protected whenever it arrives, even
after the watch has ended. An owner action never releases risk by itself (second review R04): it can only
acknowledge the risk or start a late-fill watch. While an
order is UNKNOWN it counts as able to fill: a SELL counts toward `executable_sell_qty`, a BUY
keeps its risk reservation and makes any later fill evidence create protection at once.

### Protection (AccountAuthority, per ExposureKey)

Per allocation (one trade's share of an ExposureKey, 10 §3): `required = open_qty` (sum of the
allocation's open lots, already net of exits) and `working = Σ remaining qty of its live
protective orders (ACKED, PARTIAL, REPLACE_PENDING, CANCEL_PENDING)`. Exits are not subtracted
a second time (review B06).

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
  COVERED --> REPLACING
  REPLACING --> PLACING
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
| COVERED | Desired price or quantity changes on a venue whose `replace_mode` is `CANCEL_THEN_PLACE` | REPLACING (cancel sent; the old order still counts as executable) | T-FSM-147 |
| REPLACING | Old order terminal (CANCELLED or FILLED) | PLACING for the remaining open qty, or NONE when flat | T-FSM-148 |
| REPLACING | No terminal confirmation within `protection.replace_gap_max_ms` | OBLIGATED; old order UNKNOWN; ExposureKey quarantined; CRITICAL `protection.replace_stuck`; nothing new placed | T-FSM-149 |
| COVERED | Desired change on a venue certified `ATOMIC_AMEND` or `BROKER_CANCEL_REPLACE` | COVERED with the order REPLACE_PENDING | T-FSM-150 |
| any | A new or larger sell would make `executable_sell_qty` (Σ over distinct native orders) exceed the allocation's open qty or the ExposureKey sell bound | refused `SELL_WOULD_EXCEED_LONG`; nothing sent | T-FSM-151 |
| any | `executable_sell_qty` is already above the long (two native sells live for one quantity, or an UNKNOWN sell surfaced) | OVERLAP_DETECTED: ExposureKey quarantined, every sell except the oldest acked one cancelled, nothing new sent, CRITICAL `protection.sell_overlap` | T-FSM-158 |
| OVERLAP_DETECTED | Terminal evidence brings `executable_sell_qty` within the long | COVERED, GAP or NONE by the formula; quarantine cleared | T-FSM-159 |

Venue change method (REQ-PRT-004, ADR-0012): by certified `replace_mode`. Until a venue is
certified, every venue uses CANCEL_THEN_PLACE. Two executable sells for the same quantity are
never allowed, so coverage may briefly be absent (REPLACING) but is never doubled. A price
change within one tick is not sent.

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

### Quote qualification (MarketHub, per contract)

A quote is execution-qualified only when each side carries its own fresh evidence
(REQ-MD-014, REQ-MD-015, review H01).

| From | Event / guard | To | Test |
|---|---|---|---|
| — | Contract subscribed | UNQUALIFIED(`WARMING`) | T-FSM-155 |
| UNQUALIFIED | Bid and ask present, bid ≤ ask, sizes > 0, each side's source age ≤ `md.exec_quote_max_age_ms` (or unchanged with feed liveness confirmed for this subscription), feed epoch current | QUALIFIED | T-FSM-156 |
| QUALIFIED | Any condition above fails | UNQUALIFIED(reason: `SIDE_MISSING`, `CROSSED`, `ZERO_SIZE`, `SIDE_STALE:bid|ask`, `EPOCH_CHANGED`) | T-FSM-157 |

### Option history (MarketHub, per contract; recomputed from stored bars)

| From | Event / guard | To | Test |
|---|---|---|---|
| — | Contract enters an enabled instrument's scan window | UNFILLED | T-FSM-181 |
| UNFILLED or GAPPED | Fill planner schedules the contract (priority class 1–4, vendor pacing) | FILLING | T-FSM-182 |
| FILLING | Bars meet COMPLETE (11 §4a): enough bars of the right basis, window covered, no unreported gap, feed current | COMPLETE | T-FSM-183 |
| FILLING | Vendor history ends at the contract's listing time with fewer than the minimum bars | LISTED_LATE (named; scanned only after live bars reach the minimum) | T-FSM-184 |
| FILLING | Request fails or returns nothing | FILLING (retry with backoff, attempt n) | T-FSM-185 |
| FILLING | Retries exhausted (`md.history.max_attempts`) on every available vendor | VENDOR_UNAVAILABLE (named; excluded from OSS and VOG; alert) | T-FSM-186 |
| COMPLETE | Verifier finds a hole while the live quote was changing, or the feed went stale or changed epoch | GAPPED | T-FSM-187 |
| LISTED_LATE | Live bars reach the minimum for the series' basis | COMPLETE | T-FSM-188 |
| VENDOR_UNAVAILABLE | Next scheduled run, instrument switch or vendor recovery | FILLING | T-FSM-189 |
| any | Engine start or restart | recomputed from stored bars and a gap check before the first scan | T-FSM-190 |
| any | Instrument switch makes the contract's instrument active | planner priority raised to class 1; gaps refilled now | T-FSM-191 |

### Platform mode (ModeController)

| From | Event | To | Test |
|---|---|---|---|
| — | Process start | BOOTING | T-FSM-091 |
| BOOTING | DB and journal integrity pass | REPLAYING | T-FSM-092 |
| BOOTING | Any live account is linked | live Auto Dry Run ON and live manual route SIM, journaled `ModeChanged(START_SAFE)`; transition continues | T-FSM-170 |
| READY (live, Dry Run ON) | Owner issues Go Live: re-authenticated, typed confirmation names each live account | live Auto Dry Run OFF for this session, journaled `ModeChanged(GO_LIVE)` | T-FSM-171 |
| READY (live, Go Live active) | Engine restart | back to START_SAFE (live Dry Run ON) at BOOTING | T-FSM-172 |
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

### Scanner or strategy definition (ConfigAuthority, per ScannerId or StrategyId; REQ-STU-001 … 022, ADR-0020)
`PAUSED` is the owner's on/off switch (`enabled = false` in the config; the UI word is "Disable").
`RETIRING`, `ARCHIVED` and `PURGED` are **never stored as config values**: they live in the
journaled lifecycle record, which a rollback, import or content-pack update cannot overwrite
(REQ-STU-010). A strategy has obligations (12 §9.7); a scanner has none. **A version is never edited**:
every change, including one the system makes on the owner's behalf, is a new version (REQ-STU-019).
```mermaid
stateDiagram-v2
  [*] --> DRAFT
  DRAFT --> ACTIVE
  ACTIVE --> PAUSED
  PAUSED --> ACTIVE
  ACTIVE --> RETIRING
  PAUSED --> RETIRING
  ACTIVE --> ARCHIVED
  PAUSED --> ARCHIVED
  DRAFT --> ARCHIVED
  RETIRING --> ARCHIVED
  ARCHIVED --> DRAFT: restore
  ARCHIVED --> PURGED: never applied
  DRAFT --> PURGED: never applied
  PURGED --> [*]
```
| From | Event | To | Test |
|---|---|---|---|
| — | Create: blank, duplicate or from a template; id reserved | DRAFT | T-FSM-192 |
| DRAFT | Edit saved (draft version + 1); rename never leaves DRAFT or changes the plan | DRAFT | T-FSM-193 |
| DRAFT | Apply of a validated definition with an acceptable preview succeeds; plan epoch advances | ACTIVE | T-FSM-194 |
| ACTIVE | Edit applied: new version (`OWNER_EDIT`), plan activated and barrier applied | ACTIVE (version + 1) | T-FSM-195 |
| ACTIVE | Owner pauses (Disable); the barrier stops evaluation and revokes unsent entries | PAUSED | T-FSM-196 |
| PAUSED | Owner resumes; the definition still validates against the current catalogue | ACTIVE | T-FSM-197 |
| ACTIVE, PAUSED | A strategy's last scanner is retired or removed | PAUSED(`NO_SCANNER`) | T-FSM-198 |
| ACTIVE, PAUSED | Owner deletes with a matching structural DependencyToken; **at the account barrier** the strategy has obligations | RETIRING | T-FSM-199 |
| ACTIVE, PAUSED | Owner deletes with a matching structural DependencyToken; at the barrier no obligation exists (always for a scanner) | ARCHIVED | T-FSM-200 |
| DRAFT | Owner deletes a draft that was ever applied or that anything refers to | ARCHIVED | T-FSM-201 |
| DRAFT | Owner deletes a draft that was never applied and nothing refers to (`can_purge`) | PURGED | T-FSM-202 |
| RETIRING | Every obligation is empty **on evidence**: no trade short of CLOSED_FINAL, no PLANNED trade, no entry order in CREATED, SUBMITTING, ACKED, PARTIAL, CANCEL_PENDING or UNKNOWN, no receipt short of FINAL | ARCHIVED | T-FSM-203 |
| ARCHIVED | Owner purges a definition that was **never applied** and for which `can_purge` (10 §3b) holds | PURGED (id stays reserved) | T-FSM-204 |
| ARCHIVED | Owner restores with an authenticated command | DRAFT (new version, `cause = RESTORE`; never ACTIVE directly) | T-FSM-205 |
| RETIRING, ARCHIVED, PURGED | A restart, replay, rollback, import or content-pack update names it as active | unchanged; refused `DEFINITION_ARCHIVED` or `DEFINITION_RETIRING` | T-FSM-206 |
| ACTIVE, PAUSED | A delete command carries a DependencyToken whose structural part no longer matches | unchanged; refused `DEPENDENCIES_CHANGED` | T-FSM-207 |
| DRAFT | Apply refused: invalid, unsupported primitive, quota, slot capacity, no preview, or a STUB preview outside the test profile | DRAFT; refused with the named reason | T-FSM-208 |
| RETIRING | An entry order is still unresolved or a late fill arrives; no timer releases it | RETIRING (the fill is booked and protected under its own ConfigReceipt) | T-FSM-209 |
| ACTIVE, PAUSED | A referenced scanner is retired: a successor version is written in the same plan epoch (`cause = SCANNER_RETIRED`); every earlier version is unchanged | same state, version + 1 | T-FSM-210 |
| ACTIVE, PAUSED | A rollback or import would restore a version that names a retired scanner: applied as a new version without it, exclusion shown | same state, version + 1 (`cause = ROLLBACK` or `IMPORT`) | T-FSM-211 |
| RETIRING | Owner tries to restore it | unchanged; refused `DEFINITION_RETIRING` | T-FSM-212 |
### Retirement acknowledgement and cleanup (ConfigAuthority, AccountAuthorities, SignalEngine, MarketHub; per delete or pause command and plan epoch)
Three separate acknowledgements, so the UI says only what is proved (REQ-STU-020, REQ-STU-021).
```mermaid
stateDiagram-v2
  [*] --> ACCEPTED
  ACCEPTED --> ENTRIES_STOPPED
  ENTRIES_STOPPED --> CLEANUP_COMPLETE
  ENTRIES_STOPPED --> CLEANUP_RETRYING
  CLEANUP_RETRYING --> CLEANUP_COMPLETE
  CLEANUP_RETRYING --> CLEANUP_STUCK
  CLEANUP_STUCK --> CLEANUP_COMPLETE
  CLEANUP_COMPLETE --> [*]
```
| From | Event | To | Test |
|---|---|---|---|
| — | `PlanActivated(epoch)` journaled: the linearization point of the command | ACCEPTED | T-FSM-213 |
| ACCEPTED | Every AccountAuthority has applied the barrier, revoked unsent entries and journaled `PlanBarrierApplied`; the SignalEngine has swapped its plan | ENTRIES_STOPPED | T-FSM-214 |
| ENTRIES_STOPPED | Reconcile finds the ledger empty for the id: no task, timer, cache, cooldown, queued signal or claim | CLEANUP_COMPLETE | T-FSM-215 |
| ENTRIES_STOPPED | A release step fails or exceeds its time limit | CLEANUP_RETRYING (backoff with jitter, attempt n) | T-FSM-216 |
| CLEANUP_RETRYING | Reconcile succeeds | CLEANUP_COMPLETE | T-FSM-217 |
| CLEANUP_RETRYING | Third failure | CLEANUP_STUCK (REPORT; retries continue at the longest backoff; entries stay stopped) | T-FSM-218 |
| CLEANUP_STUCK | Reconcile succeeds | CLEANUP_COMPLETE | T-FSM-219 |
| ACCEPTED, ENTRIES_STOPPED, CLEANUP_RETRYING, CLEANUP_STUCK | The process restarts | same state; each account applies the latest activated barrier **before any EntryIntent**, and cleanup is recomputed from the plan and the obligations, so nothing is released twice | T-FSM-220 |
| ACCEPTED | An account has not yet applied the barrier | ACCEPTED; that account accepts no entry (`studio_barrier_lag`, SCOPE) | T-FSM-221 |
### Receipt (AccountAuthority, per trade)

| From | Event | To | Test |
|---|---|---|---|
| — | Trade reaches FLAT_PENDING_FINAL | PROVISIONAL v1 | T-FSM-107 |
| PROVISIONAL | Fees final or timeout | FINAL v1 | T-FSM-108 |
| FINAL | Correction | REVISED v(n+1); earlier versions unchanged | T-FSM-109 |
| PROVISIONAL | Trade returns to OPEN after a late execution (trade cycle, fill after terminal) | VOID (kept for audit, never counted) | T-FSM-142 |

### Wealth plan journey (wealth projector, per plan; derived from postings only)

| From | Event / guard | To | Test |
|---|---|---|---|
| — | Plan selected; OPENING_BALANCE posted | ON_PLAN (week 1) | T-FSM-173 |
| ON_PLAN | Book capital outside the week's band by the plan's rule | AHEAD or BEHIND (gap in dollars) | T-FSM-174 |
| AHEAD or BEHIND | Book capital back inside the band | ON_PLAN | T-FSM-175 |
| any | PLAN_FLOOR_CREDIT posted (seed floor, REQ-WM-004) | FLOOR_ENGAGED (until sizing credit returns to 0) | T-FSM-176 |
| any | `wealth_drift` ≠ 0 on rebuild | RECONCILING: entries on the plan paused, CRITICAL `wealth.capital.discrepancy.v1` | T-FSM-177 |
| RECONCILING | Drift explained by a posted REPAIR and rebuild equals live | previous state | T-FSM-178 |
| any (not final week) | Week advance posted per the plan's rule | ON_PLAN (week n+1) | T-FSM-179 |
| any (final week) | Final week's roll posted | COMPLETE (completion report issued) | T-FSM-180 |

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
| COMBO_WORKING or OPEN | Leg quantities diverge | LEG_EXPOSURE_ALERT: combo remainder cancelled at once, spread entries blocked on the account, CRITICAL alert repeated every 60 s until acknowledged | T-FSM-129 |
| LEG_EXPOSURE_ALERT | Owner chooses close combo, close exposed leg or hold | EXITING, or HELD_BY_OWNER (audited) | T-FSM-152 |
| LEG_EXPOSURE_ALERT | No owner answer within `spread.leg_exposure_owner_window_s`, auto-buyback authorized for the venue and account (14 §7), a short leg is uncovered, and every pre-order check in 14 §7 passes | LEG_MITIGATING: buy back that leg through the stop ladder, re-checking before each rung (risk-reducing only; never opens or sells a leg) | T-FSM-153 |
| LEG_EXPOSURE_ALERT or LEG_MITIGATING | A fresh broker position shows the short leg already flat | Alert resolved, no order sent | T-FSM-163 |
| LEG_MITIGATING | Every uncovered short leg is flat at the broker | RESIDUAL_LONG (remaining long legs held, loss limited to premium paid; owner decides) | T-FSM-154 |
| OPEN | Take-profit, stop-loss, EOD, gamma or breach shield | EXITING | T-FSM-130 |
| EXITING | Close price outside 0 … width + tolerance | EXITING + `INVALID_SPREAD_CLOSE_PRICE` | T-FSM-131 |
| EXITING | All legs flat at broker | FLAT_PENDING_FINAL | T-FSM-132 |
| FLAT_PENDING_FINAL | Fees final | CLOSED_FINAL | T-FSM-133 |

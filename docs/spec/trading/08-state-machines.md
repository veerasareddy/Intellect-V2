# 08 — State Machines

Every state machine in V2 is listed here with its full transition table. Each transition row
carries exactly one test ID (`T-FSM-NNN`), and every row has one unit test
(REQ-TEST-001). A transition not in a table is illegal and is rejected with reason
`ILLEGAL_TRANSITION`.

Order lifecycle, protection coverage and trade cycle are **separate** machines. V1 used one
30-stage enum for all three; separating them removes the "bridge race" repair edges V1
needed.

Owner of every machine below is the component named in its heading. The RiskAuthority, every
AccountAuthority and the ModeController run on the one trading-core thread and take their events
from its one ordered queue: venue events first, then owner commands, proposals, quotes of held
contracts and timers (ADR-0031). Two transitions of these machines therefore never interleave.

A test ID belongs to one row for ever. The IDs of removed rows are listed under "Retired test
IDs" at the end and are never used again.

### Decision (SignalEngine, then RiskAuthority and AccountAuthority; per signal)

One Decision record per signal. Its gates run in the order of REQ-SIG-006, and each gate records
the component that judged it: the signal pipeline ends in a `TradeProposal`, the RiskAuthority in
an `ApprovedIntent`, the AccountAuthority in the order (REQ-RSK-001, 30 §2).

```mermaid
stateDiagram-v2
  [*] --> RECEIVED
  RECEIVED --> EVALUATING
  EVALUATING --> PROPOSED
  EVALUATING --> SUPPRESSED
  PROPOSED --> APPROVED
  PROPOSED --> NO_TRADE
  PROPOSED --> SUPPRESSED
  APPROVED --> PROPOSED : price moved, sized again
  APPROVED --> SUPPRESSED
  APPROVED --> [*]
  NO_TRADE --> [*]
  SUPPRESSED --> [*]
```

| From | Event / guard | To | Test |
|---|---|---|---|
| — | Signal arrives from scanner, OSS or schedule | RECEIVED | T-FSM-001 |
| RECEIVED | Lane resolved for the signal | EVALUATING | T-FSM-002 |
| EVALUATING | Every gate of the signal pipeline is PASS or SKIP: session and trade window, signal cooling, strategy conditions, strike selection, VOG | PROPOSED (`TradeProposal` emitted: no quantity, no risk claim) | T-FSM-003 |
| EVALUATING | Any gate FAIL | SUPPRESSED(reason, evidence) | T-FSM-004 |
| RECEIVED | Duplicate idempotency key | SUPPRESSED(`DUPLICATE_SIGNAL`) | T-FSM-005 |
| PROPOSED | The proposal's strategy or scanner version is not ACTIVE in the plan the trading core holds when the proposal arrives (REQ-STU-007) | SUPPRESSED(`STRATEGY_NOT_ACTIVE` or `SCANNER_NOT_ACTIVE`) | T-FSM-222 |
| PROPOSED | RiskAuthority: the size is at least one contract, every bound and rail is PASS, the risk is reserved | APPROVED (`ApprovedIntent` issued: the proposal's terms unchanged, plus quantity and reservation) | T-FSM-223 |
| PROPOSED | RiskAuthority: the size is below one contract | NO_TRADE(`SIZE_BELOW_ONE_CONTRACT`; budget and loss per unit recorded) | T-FSM-224 |
| PROPOSED | RiskAuthority: a bound or rail FAIL (30 §4) | SUPPRESSED(the rail's reason, for example `RISK_BUDGET_EXCEEDED`, `POSITION_COST_EXCEEDED`, `INSUFFICIENT_BUYING_POWER`) | T-FSM-225 |
| APPROVED | The order price moves more than one tick before the order is created (REQ-RSK-003) | PROPOSED (the intent is void; the proposal is sized again) | T-FSM-226 |
| APPROVED | AccountAuthority refuses the intent: an operational gate FAIL (mode, quote qualification, venue readiness), the intent has expired (`risk.intent_ttl_ms`), or its terms differ from the proposal (`INTENT_TERMS_CHANGED`) | SUPPRESSED(reason); no trade is created and the intent's reservation ends with it | T-FSM-227 |

SUPPRESSED and NO_TRADE are terminal and never create a trade (REQ-A-021). An APPROVED decision
is complete when the AccountAuthority accepts its intent; the trade cycle then starts at PLANNED.
The account may refuse an intent; it never changes the contract, side, quantity, price or exit
terms (REQ-RSK-006). A manual order makes the same three records (30 §1): the owner's command is
the proposal, and the RiskAuthority checks the owner's quantity against the rails and never
resizes it (REQ-RSK-007).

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
| — | AccountAuthority accepts an ApprovedIntent: an automated entry, or a manual order the RiskAuthority has checked | PLANNED | T-FSM-006 |
| PLANNED | Entry order sent to the venue, after its record is durable | ENTRY_WORKING | T-FSM-007 |
| PLANNED | Operational refusal at the re-check before dispatch (REQ-API-009), or venue refusal before send | ABANDONED(reason) | T-FSM-008 |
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
| EXPIRY_PENDING_SETTLEMENT | Broker reports expiry, exercise, assignment or cash settlement for every open lot, by the evidence certified for that venue (31 §5a) | FLAT_PENDING_FINAL (receipt PROVISIONAL; settlement value recorded) | T-FSM-165 |
| EXPIRY_PENDING_SETTLEMENT | Exercise or assignment delivers stock | FLAT_PENDING_FINAL for the option trade + EXTERNAL/UNRESOLVED allocation for the delivered position, CRITICAL `position.delivered_at_expiry` | T-FSM-166 |
| EXPIRY_PENDING_SETTLEMENT | No broker report by `expiry.settlement_report_timeout_h` | stays; RECONCILING overlay; CRITICAL `engine.reconciliation.incomplete` | T-FSM-167 |
| CLOSED_FINAL | Execution arrives that changes quantity (not a fee or price correction) | CLOSED_FINAL unchanged; a continuation trade (`continuation_of` = this trade, same policy) opens with protection obligated; CRITICAL `trade.fill_after_final` | T-FSM-139 |

ABANDONED and CLOSED_FINAL are terminal. A trade with fill evidence can only end through
CLOSED_FINAL (REQ-ACC-006). An order acknowledgement moves no trade: only an execution report
identified by ExecKey changes a position, a lot or a protection obligation (REQ-SAF-005).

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
  CREATED --> NOT_SENT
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
  REPLACE_PENDING --> UNKNOWN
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
| CREATED | Record committed (`seq ≤ durable_seq`), then the request written to the venue connection | SUBMITTING | T-FSM-023 |
| CREATED | Refused locally before anything is written to the venue: the re-check before dispatch fails on a rail, a safety state or the kill switch, or the intent is void or expired (REQ-API-009, 30 §4) | NOT_SENT (terminal). The refusal record names the reason and is the evidence that no venue command was released; the risk reservation is released (30 §5) | T-FSM-233 |
| SUBMITTING | Venue ack (changes no position, REQ-SAF-005) | ACKED | T-FSM-024 |
| SUBMITTING | No answer within the venue ack timeout (`venue.{venue}.ack_timeout_ms`) | UNKNOWN (no retry). A venue that took a native id or a client reference with the submit is queried by the strongest certified lookup. A venue that returns its order id only in the submit reply has given no id yet: no further submit is sent on that account until the comparison of 05 §1a (rule 3) has run | T-FSM-025 |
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
| REPLACE_PENDING | Venue confirms amend | ACKED (new price/qty). A new host id issued by the venue is appended to the order's list; the order stays one Intellect order (05 §1a) | T-FSM-037 |
| REPLACE_PENDING | Neither a confirmation nor a rejection of the change within the venue ack timeout (`venue.{venue}.ack_timeout_ms`) | REPLACE_PENDING, and the order is queried by the strongest certified lookup. The answer settles it: new terms working → ACKED (new price/qty); old terms working → ACKED (old price/qty) + reason; filled or terminal → that state. No answer, or an answer that does not name the order → UNKNOWN: no second change is sent, the order counts as executable at max(old, new) remaining and keeps its reservation | T-FSM-232 |
| REPLACE_PENDING | Venue rejects amend (e.g. IBKR Error 201) | ACKED (old price/qty) + reason | T-FSM-038 |
| UNKNOWN | Query finds order working | ACKED | T-FSM-039 |
| UNKNOWN | Query finds order filled | FILLED (executions recovered from history) | T-FSM-040 |
| UNKNOWN | Query finds nothing (NOT_FOUND) | UNKNOWN(NOT_FOUND, attempt n): reservations, quarantine and executable-quantity counting kept; alert `order.unknown`, CRITICAL after `order.unknown_escalate_s` | T-FSM-041 |
| UNKNOWN | PROVEN_NOT_ACCEPTED: the venue's certified `lookup` (05 §1a) is authoritative for the session and says the order was never accepted — by its native identity where the engine holds one, or, on a venue that gives no identity before it accepts, by the one-submit comparison of 05 §1a (rule 3) against a history certified to include closed and cancelled orders — AND execution history since creation has no execution for it, AND broker position equals the ledger, AND `order.unknown_min_settle_s` has passed. The lookup answer is the evidence; the empty history and matching position are necessary but never sufficient on their own | NOT_ACCEPTED (terminal; reservations released) | T-FSM-140 |
| UNKNOWN | Query finds a terminal status (cancelled, rejected, expired) with the venue's evidence | that terminal state | T-FSM-141 |
| UNKNOWN | Owner acknowledges the risk: re-authenticated (password, and TOTP when enabled), typed acknowledgement that names the worst-case exposure in dollars | UNKNOWN_OWNER_ACKNOWLEDGED: nothing released; quarantine, reservation and executable counting kept; CRITICAL reminders every 15 min instead of every 60 s | T-FSM-143 |
| UNKNOWN or UNKNOWN_OWNER_ACKNOWLEDGED | Owner records an off-platform resolution: re-authenticated, broker reference (ticket, chat or confirmation number), statement that the broker's order and execution screens show no such order | OFF_PLATFORM_RESOLVED (order terminal, audited); its quarantine and worst-case risk move to a LATE_FILL_WATCH on the ExposureKey — **not released** | T-FSM-160 |
| LATE_FILL_WATCH | An execution arrives for a native identity of the order (any host id of its list, 05 §1a) | Applied to its trade (a continuation trade if that trade is FINAL), protection obligated at once, CRITICAL `order.late_fill_after_resolution` | T-FSM-161 |
| LATE_FILL_WATCH | The venue's certified lookup (05 §1a) returns **the order itself** in a terminal state — CANCELLED, REJECTED or EXPIRED — with its native identity and final filled quantity, no host id of its list is still live, and every execution up to that quantity is in the ledger | Watch released: risk reservation returned, entries on the ExposureKey allowed again | T-FSM-162 |
| LATE_FILL_WATCH | The contract has expired (calendar last-trade time passed, REQ-MD-017), a broker position observed after `expiry.settlement_report_timeout_h` equals the ledger, and the venue has reported the expiry outcome for every lot | Watch released (an expired contract can no longer trade, and late reports of earlier fills have had their window) | T-FSM-168 |
| LATE_FILL_WATCH | Execution history, an open-order query or a position snapshot shows nothing for the order, and neither condition above holds | Watch kept; nothing released (fourth review: absence of fills does not prove an order is dead) | T-FSM-169 |
| CREATED or SUBMITTING | Engine restart finds no ack and no terminal record | UNKNOWN(`POSSIBLY_SENT`); never re-sent | T-FSM-145 |
| REPLACE_PENDING | Fill on the original before the venue confirms the change | REPLACE_PENDING with filled qty; one native order under certified ATOMIC_AMEND counts max(old, new) remaining once | T-FSM-146 |
| ACKED or PARTIAL | Venue expiry (end of day, 0DTE) | EXPIRED (terminal) | T-FSM-042 |

**Refused before send.** NOT_SENT is terminal and is reached only from CREATED, by the engine's
own refusal record. If the engine stops before that record is durable, the order is still CREATED
and the restart treats it as UNKNOWN(`POSSIBLY_SENT`) (T-FSM-145).

**Native identities.** An order may hold several host ids (05 §1a). A status or an execution that
carries any of them is applied to the order. Where a row says "native identity" it means the whole
list.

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
| OBLIGATED | Protective order sent to the venue, after its record is durable | PLACING | T-FSM-044 |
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
| COVERED | Desired change on a venue whose `replace_mode` is certified `ATOMIC_AMEND` | COVERED with the order REPLACE_PENDING (one native order throughout). `BROKER_CANCEL_REPLACE` is used by no venue for this change: its two orders count as two sells (13 §3) | T-FSM-150 |
| any | A new or larger sell would make `executable_sell_qty` (Σ over distinct native orders) exceed the allocation's open qty or the ExposureKey sell bound | refused `SELL_WOULD_EXCEED_LONG`; nothing sent | T-FSM-151 |
| any | `executable_sell_qty` is already above the long (two native sells live for one quantity, or an UNKNOWN sell surfaced) | OVERLAP_DETECTED: ExposureKey quarantined, every sell except the oldest acked one cancelled, nothing new sent, CRITICAL `protection.sell_overlap` | T-FSM-158 |
| OVERLAP_DETECTED | Terminal evidence brings `executable_sell_qty` within the long | COVERED, GAP or NONE by the formula; quarantine cleared | T-FSM-159 |

Venue change method (REQ-PRT-004, ADR-0012): by certified `replace_mode` (13 §3, 31). Until a
venue is certified, it uses CANCEL_THEN_PLACE. tastytrade uses CANCEL_THEN_PLACE; IBKR uses
ATOMIC_AMEND once it is certified (13 §3). Two executable sells for the same quantity are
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
| READY or DEGRADED | Connection lost (the IB Gateway socket; the tastytrade session or account streamer) | DOWN → reconnect backoff 1 s, 2 s, 4 s … 30 s | T-FSM-083 |
| DEGRADED | Heartbeat restored | READY | T-FSM-084 |

The venue state DEGRADED is not the platform safety state of the same name: a venue that is not
READY blocks entries on that venue only, which is the safety state DEGRADED with venue scope
(16 §7).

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
| BOOTING | Integrity fails, or a record of start-up step 1 cannot be committed (04 §6) | HALTED | T-FSM-093 |
| REPLAYING | Journal replayed, shield state restored | RECONCILING | T-FSM-094 |
| RECONCILING | All linked venues past SYNCING, the boot readiness gate passes and no HALTED latch is held | READY | T-FSM-095 |
| REPLAYING, RECONCILING, READY or EXIT_ONLY | HALT-tier invariant fires (REQ-A-022) | HALTED: latched and journaled; new exposure refused; protection and exits continue (16 §7) | T-FSM-096 |
| HALTED | Owner issues Resume: re-authenticated, and every HALT condition is healthy; journaled `ModeChanged(RESUME)` | READY, or EXIT_ONLY when the kill switch is engaged | T-FSM-097 |
| HALTED | Owner issues Resume while a HALT condition is unhealthy | HALTED; the command is refused and names the unhealthy condition | T-FSM-228 |
| HALTED | The HALT condition recovers and no Resume is given | HALTED (the latch holds, REQ-SAF-002) | T-FSM-229 |
| RECONCILING | The boot readiness gate passes while a HALTED latch from before the restart is held | HALTED (the latch survives a restart; new exposure waits for Resume) | T-FSM-230 |
| READY | Owner engages kill switch | EXIT_ONLY | T-FSM-098 |
| EXIT_ONLY | Owner releases kill switch | READY | T-FSM-099 |
| any | Shutdown command | SHUTTING_DOWN | T-FSM-100 |

Per-ExposureKey `ENTRY_BLOCKED(reason)` is a SCOPE overlay, not a platform mode.

The safety state (NORMAL, DEGRADED, HALTED) is derived from this machine, the scoped blocks and
the invariants. 16 §7 is the one place that says what each state permits (REQ-SAF-001). Leaving
HALTED has exactly one path, the owner's Resume (T-FSM-097); no timer and no recovery ends it.

### Config version (ConfigAuthority, one machine for the configuration; ADR-0038)

A draft is one set of edits across any sections, and a version is one version of the whole
configuration (19 §4). No section has a machine or a version number of its own.

| From | Event | To | Test |
|---|---|---|---|
| — | Draft saved | DRAFT | T-FSM-101 |
| DRAFT | Validation of the whole draft passes (schema, bounds, cross-field, venue capability) | VALIDATED | T-FSM-102 |
| DRAFT | Validation fails for any value of the draft, or the draft changes nothing. A draft that carries `mode.environment`, `mode.dry_run.paper` or `mode.dry_run.live` fails it: only the mode commands write these fields (REQ-A-005) | REJECTED(reason): no version is made and no value of the draft is applied | T-FSM-103 |
| VALIDATED | Apply: one `ConfigVersionApplied` record for the whole draft, journaled at once whatever the classes of its fields | APPLIED: a new version, the latest. Each field it changes takes effect by its class (the table below) | T-FSM-104 |
| APPLIED | Newer version applied | SUPERSEDED | T-FSM-105 |
| SUPERSEDED | Owner rolls back to it | APPLIED as a new version number. Its fields take effect by their class like those of any other version; `mode.environment` and the `mode.dry_run.*` fields stay as they are: the new version takes them from the latest version (19 §4). What a rollback does with a manual route is not written here (18). A rollback whose new version would differ from the latest version in no value makes no version and ends REJECTED, as a draft that changes nothing does | T-FSM-106 |

Applied is not yet in force. A field of the latest version is IN_FORCE or WAITING (18
§Activation):

| From | Event | To | Test |
|---|---|---|---|
| IN_FORCE | A version changes the field, and its class is `HOT` or `NEXT_TRADE`, or it is `NEXT_FLAT` and its condition holds | IN_FORCE with the new value, from the version's journal record on, that is, once the record is committed (18 §Activation) | T-FSM-235 |
| IN_FORCE | A version changes the field, and its class is `RESTART`, or it is `NEXT_FLAT` and its condition does not hold | WAITING: the old value stays in force and the new value waits; both are kept and published | T-FSM-236 |
| WAITING | The moment of the class comes: the condition of `NEXT_FLAT` holds, or the engine starts (`RESTART`) | IN_FORCE with the value that waited, once the journaled `ConfigFieldsActivated` is committed (18 §Activation) | T-FSM-237 |
| WAITING (`NEXT_FLAT`) | The engine restarts and the condition still does not hold | WAITING, with both values rebuilt from the journal | T-FSM-238 |
| WAITING | A later version changes the field again | The value that waited never takes effect, and the record of the later version says so. The later value is WAITING or IN_FORCE by the field's class; when it equals the value in force the field is IN_FORCE and nothing waits | T-FSM-239 |

### Scanner or strategy definition (ConfigAuthority, per ScannerId or StrategyId; REQ-STU-001, ADR-0033)
Four states. `PAUSED` is the owner's on/off switch. `ARCHIVED` is **never stored as a config
value**: it lives in the journaled lifecycle record, which a rollback or an import cannot
overwrite (REQ-STU-010). **A version is never edited**: every change is a new version. Nothing is
purged; every version of every definition stays readable (REQ-STU-011). Evaluation jobs,
subscriptions and cooldowns are derived from the active plan at every swap, so a paused or
archived definition leaves nothing running (REQ-STU-008).
```mermaid
stateDiagram-v2
  [*] --> DRAFT
  DRAFT --> ACTIVE
  ACTIVE --> PAUSED
  PAUSED --> ACTIVE
  ACTIVE --> ARCHIVED
  PAUSED --> ARCHIVED
  DRAFT --> ARCHIVED
  ARCHIVED --> DRAFT: restore
```
| From | Event | To | Test |
|---|---|---|---|
| — | Create: blank, duplicate or from a template; id reserved | DRAFT | T-FSM-192 |
| DRAFT | Edit saved (draft version + 1); rename never leaves DRAFT or changes the plan | DRAFT | T-FSM-193 |
| DRAFT | Apply of a validated definition with a preview of this exact draft succeeds; the active plan is replaced atomically (REQ-STU-007) | ACTIVE | T-FSM-194 |
| ACTIVE | Edit applied: a new immutable version; the active plan is replaced atomically | ACTIVE (version + 1) | T-FSM-195 |
| ACTIVE | Owner pauses: the active plan is replaced at once, so evaluation stops and a later proposal of that version is refused; open trades continue under the version of their entry (REQ-STU-009) | PAUSED | T-FSM-196 |
| PAUSED | Owner resumes; the definition still validates against the current catalogue | ACTIVE | T-FSM-197 |
| ACTIVE, PAUSED | Owner archives a strategy, or a scanner that no ACTIVE or PAUSED strategy references: new entries stop at once; open trades, working orders, shields and exits finish under the version and ConfigReceipt of their entry (REQ-STU-009) | ARCHIVED | T-FSM-200 |
| DRAFT | Owner archives a draft | ARCHIVED | T-FSM-201 |
| ACTIVE, PAUSED | Owner archives a scanner that an ACTIVE or PAUSED strategy references, judged on the state the engine holds when the command is applied (REQ-STU-008, REQ-STU-012) | unchanged; refused `DEFINITION_REFERENCED` with the list of strategies | T-FSM-231 |
| ARCHIVED | Owner restores with an authenticated command | DRAFT (new version, `cause = RESTORE`; never ACTIVE directly) | T-FSM-205 |
| ARCHIVED | A restart, replay, rollback or import names it as active | unchanged; refused `DEFINITION_ARCHIVED` | T-FSM-206 |
| DRAFT | Apply refused: invalid, unsupported primitive, subscription capacity (REQ-STU-014), no preview of this exact draft, or a referenced scanner that is ARCHIVED | DRAFT; refused with the named reason | T-FSM-208 |
| PAUSED, ARCHIVED | A fill arrives on an entry order of a trade that entered under one of its versions (working, cancel-pending, UNKNOWN or late) | unchanged; the fill is booked and protected under the trade's own ConfigReceipt | T-FSM-209 |

"Finishing n open trades" is read from the trades themselves; it is not a state (ADR-0033).

### Receipt (AccountAuthority, per trade)

| From | Event | To | Test |
|---|---|---|---|
| — | Trade reaches FLAT_PENDING_FINAL | PROVISIONAL, revision 0 | T-FSM-107 |
| PROVISIONAL | Fees final or timeout | FINAL, a new row at revision 1; after a timeout the missing fees are estimated and flagged (09 §5) | T-FSM-108 |
| FINAL | Correction | REVISED, the next revision (2 or higher); earlier revisions unchanged | T-FSM-109 |
| PROVISIONAL | Trade returns to OPEN after a late execution (trade cycle, fill after terminal) | VOID (kept for audit, never counted) | T-FSM-142 |

### Wealth plan journey (wealth projector, per plan; derived from postings only)

A display state only. It never sizes, approves, blocks, delays or forces a trade (REQ-WM-015).

| From | Event / guard | To | Test |
|---|---|---|---|
| — | Plan selected; OPENING_BALANCE posted | ON_PLAN (week 1) | T-FSM-173 |
| ON_PLAN | Book capital outside the week's band by the plan's rule | AHEAD or BEHIND (gap in dollars) | T-FSM-174 |
| AHEAD or BEHIND | Book capital back inside the band | ON_PLAN | T-FSM-175 |
| any | Book capital falls below the plan's week-1 seed (15 §8.4) | BELOW_SEED with the dollar gap (until book capital is back at or above the seed; the band rule then gives the state) | T-FSM-176 |
| any | `wealth_drift` ≠ 0 on rebuild | RECONCILING: shown until explained, CRITICAL `wealth.capital.discrepancy.v1`; no entry is paused | T-FSM-177 |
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
| SENDING | Transient error (timeout, rate limit, provider server error) | RETRY_SCHEDULED (backoff with jitter, max 5) | T-FSM-114 |
| RETRY_SCHEDULED | Backoff elapsed | SENDING | T-FSM-115 |
| SENDING | Permanent error or 5 retries exhausted | FAILED_PERMANENT | T-FSM-116 |

### Update (updater, per release)

| From | Event | To | Test |
|---|---|---|---|
| — | Signed manifest lists a newer version; the update is offered to the owner | AVAILABLE | T-FSM-117 |
| AVAILABLE | Owner starts the update (REQ-REL-002); download and signature verified | DOWNLOADED | T-FSM-118 |
| DOWNLOADED | Not flat and market open | WAITING_SAFE_WINDOW | T-FSM-119 |
| WAITING_SAFE_WINDOW | All accounts flat or market closed | BACKUP | T-FSM-120 |
| BACKUP | Backup verified | MIGRATE | T-FSM-121 |
| MIGRATE | Migrations done | HEALTH_CHECK | T-FSM-122 |
| HEALTH_CHECK | Pass | ACTIVE | T-FSM-123 |
| HEALTH_CHECK or MIGRATE | Fail | ROLLED_BACK (previous binary + backup restored) | T-FSM-124 |

### Spread plan (AccountAuthority, per spread)

| From | Event / guard | To | Test |
|---|---|---|---|
| — | Spread approved by the RiskAuthority (the owner's quantity is checked against the rails and never resized) and the venue is certified for the combo structure (31) | PLANNED | T-FSM-125 |
| — | Venue not certified for the combo structure | refused `COMBO_UNSUPPORTED` (no legging) | T-FSM-126 |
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

## Retired test IDs

These IDs belonged to rows that the accepted decisions removed. They are never used again.

| Retired ID | Row it tested | Removed by |
|---|---|---|
| T-FSM-198 | Strategy paused because its last scanner was removed | ADR-0033: archiving a referenced scanner is refused |
| T-FSM-199 | Delete with open obligations entered a retiring state | ADR-0033: archive is one step; open trades finish under their version |
| T-FSM-202 | Purge of a draft that was never applied | ADR-0033: nothing is purged |
| T-FSM-203 | Retiring state ended when obligations were empty | ADR-0033 |
| T-FSM-204 | Purge of an archived definition | ADR-0033: nothing is purged |
| T-FSM-207 | Delete refused on a changed dependency token | ADR-0033: the engine judges the state it holds |
| T-FSM-210 | Successor version written when a scanner was removed | ADR-0033: no successor versions |
| T-FSM-211 | Rollback or import applied without a removed scanner | ADR-0033: no successor versions |
| T-FSM-212 | Restore refused in the retiring state | ADR-0033 |
| T-FSM-213 … T-FSM-221 | The retirement acknowledgement and cleanup machine (nine rows) | ADR-0033, ADR-0031: one thread orders plan swaps and proposals; jobs are derived from the plan |

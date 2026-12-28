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
from its one ordered queue: venue events first, then the writers' answers, owner commands,
proposals, quotes of held contracts and timers (04 §4, ADR-0031). Two transitions of these machines therefore never interleave.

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
  EVALUATING --> NO_TRADE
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
| RECEIVED | Lane resolved for the signal; each ACTIVE strategy that lists the scanner has a signal of its own (12 §9.3) | EVALUATING | T-FSM-002 |
| EVALUATING | Every gate of the signal pipeline lets the signal pass: session and trade window, signal cooling, strategy conditions, strike selection, VOG. A gate that is OFF or ends BYPASSED does so too (12 §3, §6) | PROPOSED (`TradeProposal` emitted: no quantity, no risk claim) | T-FSM-003 |
| EVALUATING | Any gate FAIL or SKIP (12 §5), except the one of the next row | SUPPRESSED(reason, evidence) | T-FSM-004 |
| EVALUATING | Strike selection: no series of the instrument's trading class expires on the instrument's current session date (12 §4) | NO_TRADE(`NO_SERIES_TODAY`, evidence); no other series is tried | T-FSM-240 |
| RECEIVED | Duplicate idempotency key | SUPPRESSED(`DUPLICATE_SIGNAL`) | T-FSM-005 |
| PROPOSED | The proposal's strategy or scanner version is not ACTIVE in the plan the trading core holds when the proposal arrives (REQ-STU-007) | SUPPRESSED(`STRATEGY_NOT_ACTIVE` or `SCANNER_NOT_ACTIVE`) | T-FSM-222 |
| PROPOSED | RiskAuthority: the size is at least one contract, every bound and rail is PASS, the plan step leaves at least one contract, or no plan is connected and the entry is not a live one (30 §3a), the risk is reserved | APPROVED (`ApprovedIntent` issued: the proposal's terms unchanged, plus quantity and reservation) | T-FSM-223 |
| PROPOSED | RiskAuthority: the size is below one contract, by the risk settings or, after every bound and rail is PASS, by the free plan capital (30 §3a) | NO_TRADE(`SIZE_BELOW_ONE_CONTRACT`; budget, loss per unit, both quantities and which one decided recorded) | T-FSM-224 |
| PROPOSED | RiskAuthority: an automated entry, the size is at least one contract, every bound and rail is PASS, and the stage capital of its wealth plan is unknown in this environment, or the entry is a live one and no plan is connected (30 §3a) | NO_TRADE(`PLAN_CAPITAL_UNKNOWN`; plan, environment and cause recorded) | T-FSM-315 |
| PROPOSED | RiskAuthority: a bound or rail FAIL (30 §4) | SUPPRESSED(the rail's reason, for example `RISK_BUDGET_EXCEEDED`, `POSITION_COST_EXCEEDED`, `INSUFFICIENT_BUYING_POWER`) | T-FSM-225 |
| APPROVED | The order price moves more than one tick before the order is created (REQ-RSK-003) | PROPOSED (the intent is void; the proposal is sized again) | T-FSM-226 |
| APPROVED | AccountAuthority refuses the intent: an operational gate FAIL (mode, quote qualification, venue readiness), the intent has expired (`INTENT_EXPIRED`, `risk.intent_ttl_ms`), or its terms differ from the proposal (`INTENT_TERMS_CHANGED`) | SUPPRESSED(reason); no trade is created and the intent's reservation ends with it | T-FSM-227 |
| EVALUATING past its session gate, PROPOSED or APPROVED | The session that the signal's bar belongs to ends, and no order record exists yet (12 §5) | SUPPRESSED(`SESSION_CLOSED`); a reservation ends with it; the signal is never judged again in a later session | T-FSM-340 |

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
  EXITING --> EXPIRY_PENDING_SETTLEMENT : quantity left at the close
  EXPIRY_PENDING_SETTLEMENT --> FLAT_PENDING_FINAL
  FLAT_PENDING_FINAL --> CLOSED_FINAL
  CLOSED_FINAL --> CLOSED_FINAL : correction → receipt REVISED
  ABANDONED --> ABANDONED : late execution → continuation trade
```

| From | Event / guard | To | Test |
|---|---|---|---|
| — | AccountAuthority accepts an ApprovedIntent: an automated entry, or a manual order the RiskAuthority has checked | PLANNED | T-FSM-006 |
| PLANNED | Entry order sent to the venue, after its record is durable | ENTRY_WORKING | T-FSM-007 |
| PLANNED | Operational refusal at the re-check before dispatch (REQ-API-009), venue refusal before send, or the entry order is withdrawn because its record did not become durable in time (10 §2) | ABANDONED(reason) | T-FSM-008 |
| ENTRY_WORKING | First confirmed entry fill | OPEN (protection obligated) | T-FSM-010 |
| ENTRY_WORKING | The entry order has ended with 0 fills: CANCELLED, REJECTED, EXPIRED or NOT_ACCEPTED; or its late-fill watch has ended with 0 fills. While that watch lasts, the trade stays as it is | ABANDONED | T-FSM-011 |
| ABANDONED | An execution of its entry order arrives | ABANDONED unchanged; a continuation trade (`continuation_of` = this trade, same policy) opens with protection obligated, or the execution joins the one that is still open (09 §3), as after a FINAL trade; CRITICAL `trade.fill_after_final` | T-FSM-313 |
| OPEN | Further entry fill | OPEN (protection required qty grows) | T-FSM-012 |
| OPEN | Exit decided: protective sell starts filling, shield exit, liquidation window (13 §5d), or owner exit | EXITING | T-FSM-013 |
| EXITING | Exit fill, ledger qty still > 0 | EXITING | T-FSM-014 |
| EXITING | Further entry fill | EXITING: the new quantity belongs to the exit that runs, or to protection when none runs | T-FSM-241 |
| EXITING | Ledger qty 0 AND broker position 0 for the allocation AND every order of the trade terminal with evidence (closure barrier) | FLAT_PENDING_FINAL (receipt PROVISIONAL) | T-FSM-009 |
| OPEN | Ledger qty 0 AND broker position 0 (exit filled in one fill) AND closure barrier holds | FLAT_PENDING_FINAL | T-FSM-015 |
| EXITING | Ledger qty 0 but broker position ≠ 0 | EXITING + RECONCILING overlay | T-FSM-016 |
| FLAT_PENDING_FINAL | All commission reports received, or fee timeout (D-04), and the closure barrier still holds | CLOSED_FINAL (receipt FINAL, wealth posting) | T-FSM-017 |
| CLOSED_FINAL | Late fee or execution correction | CLOSED_FINAL (receipt REVISED n+1, wealth correction posting) | T-FSM-018 |
| any non-terminal | Broker and ledger quantities differ | same state + RECONCILING overlay; entries blocked on ExposureKey | T-FSM-019 |
| RECONCILING overlay | Quantities agree again | overlay cleared | T-FSM-020 |
| OPEN or EXITING | Something would end the trade as failed | same state: no command, no report and no function can ask for it, because a trade has no such state (ADR-0052) | T-FSM-021 |
| OPEN or EXITING | Ledger qty 0 and broker position 0, but an order of the trade that can add exposure (ENTRY, including UNKNOWN or CANCEL_PENDING) is not terminal | FLAT_ENTRY_WORKING (no receipt, protection NONE, entry reservation kept) | T-FSM-134 |
| FLAT_ENTRY_WORKING | Further entry fill | OPEN (new lot; an exit that still runs takes it; otherwise protection obligated at once when the policy asks for it, or CRITICAL `protection.gap` says that the entry filled again and nothing protects the position) | T-FSM-135 |
| FLAT_ENTRY_WORKING | Every order of the trade terminal with evidence, ledger 0, broker 0 | FLAT_PENDING_FINAL (receipt PROVISIONAL) | T-FSM-136 |
| FLAT_ENTRY_WORKING | Owner cancels the entry remainder, or `trade.cancel_entry_remainder_on_flat` is on | FLAT_ENTRY_WORKING (cancel pending; the remainder can still fill) | T-FSM-137 |
| ENTRY_WORKING, EXITING or FLAT_ENTRY_WORKING | An entry order of the trade can still fill while the liquidation window is open and would exit its position (13 §5d). An OPEN trade is EXITING by then, by its row for the window | Same state; the entry is cancelled with the reason `TRADE_WINDOW_CLOSED`, and again until it is dead. A fill before that moves the trade by its usual row | T-FSM-341 |
| FLAT_PENDING_FINAL | Execution arrives for an order of the trade (fill reported after its terminal status) | OPEN + RECONCILING overlay; PROVISIONAL receipt VOID; CRITICAL `trade.fill_after_terminal` | T-FSM-138 |
| OPEN or EXITING | Expiry day reached and a lot is still open at the contract's calendar close | EXPIRY_PENDING_SETTLEMENT (no receipt FINAL; entries on the key blocked). When the position was to be sold in the liquidation window, CRITICAL `position.exit_not_closed` | T-FSM-164 |
| EXPIRY_PENDING_SETTLEMENT | An execution from before the close is reported late | EXPIRY_PENDING_SETTLEMENT for the quantity left, or FLAT_PENDING_FINAL when none is left and the closure barrier holds | T-FSM-242 |
| EXPIRY_PENDING_SETTLEMENT | Broker reports expiry, exercise, assignment or cash settlement for every open lot, by the evidence certified for that venue (31 §5a) | FLAT_PENDING_FINAL (receipt PROVISIONAL; settlement value recorded) | T-FSM-165 |
| EXPIRY_PENDING_SETTLEMENT | Exercise or assignment delivers stock | FLAT_PENDING_FINAL for the option trade + EXTERNAL/UNRESOLVED allocation for the delivered position, CRITICAL `position.delivered_at_expiry` | T-FSM-166 |
| EXPIRY_PENDING_SETTLEMENT | No broker report by `expiry.settlement_report_timeout_h` | stays; RECONCILING overlay; CRITICAL `engine.reconciliation.incomplete` | T-FSM-167 |
| CLOSED_FINAL | Execution arrives that changes quantity (not a fee or price correction) | CLOSED_FINAL unchanged; a continuation trade (`continuation_of` = this trade, same policy) opens with protection obligated, or the execution joins the one that is still open (09 §3); CRITICAL `trade.fill_after_final` | T-FSM-139 |

ABANDONED and CLOSED_FINAL are terminal. A trade with fill evidence can only end through
CLOSED_FINAL (REQ-ACC-006); an execution that opened a continuation trade counts for that trade
alone. An order acknowledgement moves no trade: only an execution report
identified by ExecKey changes a position, a lot or a protection obligation (REQ-SAF-005).

Events of the exit path that change no trade state (ADR-0041):

| State | Event | Why nothing changes |
|---|---|---|
| EXITING | An exit is decided again, or an exit ends without closing the position | The trade is exiting already. The stop ladder and the protection machine say what goes on |
| EXPIRY_PENDING_SETTLEMENT | An exit is decided | The contract no longer trades; nothing can be sold |
| PLANNED or FLAT_PENDING_FINAL | The liquidation window opens | No lot is open. The re-check before dispatch refuses an entry that was not sent yet (13 §5d) |
| ENTRY_WORKING, OPEN, EXITING or FLAT_ENTRY_WORKING | The liquidation window opens while an entry of the trade can still fill, and it would not exit its position | The entry works on (13 §5d) |
| PLANNED, ENTRY_WORKING, FLAT_ENTRY_WORKING or FLAT_PENDING_FINAL | The calendar close is reached | No lot is open. A working entry is a day order, and its end is a row above |
| OPEN or EXITING | The ledger quantity reaches 0 while a sell of the trade is not terminal, and no entry order of it can still fill | The closure barrier does not hold yet. The excess rule ends that sell (§Protection), and the trade goes on when it is dead |
| any | An order is acknowledged, becomes UNKNOWN, ends without a fill or comes back after its end, and no row above names it | Only an execution moves a trade (REQ-SAF-005) |
| any | Engine restart | The state is restored from the journal |

**Closure barrier (REQ-ACC-011, review B03).** A trade cycle cannot become FINAL while any of
its orders can still produce a fill. "Flat for a moment" (FLAT_ENTRY_WORKING) is not "closed":
no receipt and no wealth posting exist until the barrier holds. A FINAL trade is never
reopened; a quantity-changing execution after FINAL opens a continuation trade (T-FSM-139), and so
does an execution after ABANDONED (T-FSM-313).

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
  SUBMITTING --> PARTIAL
  SUBMITTING --> UNKNOWN
  SUBMITTING --> REJECTED
  ACKED --> PARTIAL
  ACKED --> FILLED
  PARTIAL --> FILLED
  ACKED --> CANCEL_PENDING
  PARTIAL --> CANCEL_PENDING
  CANCEL_PENDING --> CANCELLED
  CANCEL_PENDING --> FILLED
  CANCEL_PENDING --> UNKNOWN : no answer
  ACKED --> REPLACE_PENDING
  PARTIAL --> REPLACE_PENDING
  REPLACE_PENDING --> ACKED
  REPLACE_PENDING --> PARTIAL
  REPLACE_PENDING --> UNKNOWN
  UNKNOWN --> ACKED
  UNKNOWN --> PARTIAL
  UNKNOWN --> FILLED
  UNKNOWN --> CANCELLED
  UNKNOWN --> NOT_ACCEPTED
  UNKNOWN --> UNKNOWN_OWNER_ACKNOWLEDGED
  UNKNOWN --> OFF_PLATFORM_RESOLVED
  UNKNOWN_OWNER_ACKNOWLEDGED --> OFF_PLATFORM_RESOLVED
  OFF_PLATFORM_RESOLVED --> ACKED : found working under its watch
  CANCELLED --> ACKED : found working after its end
```

The diagram shows the usual paths. The table is complete.

| From | Event | To | Test |
|---|---|---|---|
| — | Authority creates order; mutation record appended to the journal | CREATED | T-FSM-022 |
| CREATED | The trading core sees that the record is durable (`seq ≤ durable_seq`, or synced in `emergency.log`, 10 §2), the re-check before dispatch passes, and the core releases the command, once (04 §5) | SUBMITTING | T-FSM-023 |
| CREATED | Refused or withdrawn by the trading core before it is released: the re-check before dispatch fails on a rail, a safety state, the kill switch, the sell bound, the contract's session, the venue's state or the account's submit hold (05 §1a), the intent is void or expired (`INTENT_VOID`, `INTENT_EXPIRED`; REQ-API-009, 30 §4), nothing asks for the order any more (`CANCELLED_BEFORE_SEND`), or its record did not become durable in time (10 §2) | NOT_SENT (terminal). The refusal record names the reason and is the evidence that no venue command was released; the risk reservation is released (30 §5) | T-FSM-233 |
| SUBMITTING | Venue ack, or the order sync finds the order working (changes no position, REQ-SAF-005) | ACKED | T-FSM-024 |
| SUBMITTING | Part of the order fills before the ack arrives | PARTIAL (the execution proves that the order is live) | T-FSM-243 |
| SUBMITTING | The order fills completely before the ack arrives | FILLED (terminal) | T-FSM-244 |
| SUBMITTING | No answer within the venue ack timeout (`venue.{venue}.ack_timeout_ms`) | UNKNOWN(`SUBMIT_UNANSWERED`), no retry. A venue that took a native id or a client reference with the submit is queried by the strongest certified lookup. A venue that returns its order id only in the submit reply has given no id yet: no further submit is sent on that account until the comparison of 05 §1a (rule 3) has run | T-FSM-025 |
| SUBMITTING | Venue reject: a code of the venue's certified terminal list (31 §5a) | REJECTED (terminal), with the class of the code: temporary, permanent or unclassified (13 §3a) | T-FSM-026 |
| ACKED, PARTIAL, CANCEL_PENDING or REPLACE_PENDING | Venue reject of the order itself after the ack: a code of the certified terminal list | REJECTED (terminal), with the class of the code; a part that filled stands | T-FSM-027 |
| ACKED | Partial fill | PARTIAL (remaining qty is live coverage) | T-FSM-028 |
| ACKED | Full fill | FILLED (terminal) | T-FSM-029 |
| PARTIAL | Further partial fill | PARTIAL | T-FSM-030 |
| PARTIAL | Final fill | FILLED (terminal) | T-FSM-031 |
| ACKED | Cancel sent | CANCEL_PENDING (can still fill) | T-FSM-032 |
| PARTIAL | Cancel sent | CANCEL_PENDING | T-FSM-033 |
| CANCEL_PENDING | Venue confirms cancel | CANCELLED (terminal) | T-FSM-034 |
| CANCEL_PENDING | Fill arrives before cancel confirm | CANCEL_PENDING with filled qty, or FILLED if complete | T-FSM-035 |
| CANCEL_PENDING | The venue refuses the cancel | CANCEL_PENDING, and the order is queried at once by the strongest certified lookup. The answer settles it: working → ACKED, or PARTIAL when a part has filled, and the cancel is decided again ("A wanted cancel", below); filled or terminal → FILLED, CANCELLED, REJECTED or EXPIRED. The timeout of the next row runs on | T-FSM-249 |
| CANCEL_PENDING | Nothing settles the cancel within the venue ack timeout (`venue.{venue}.ack_timeout_ms`), counted from its release; for the old order of a replacement also at `protection.replace_gap_max_ms`, when that comes first (§Protection, REPLACING) | UNKNOWN(`CANCEL_UNANSWERED`), with CRITICAL `order.unknown` at once. The order is queried. It can still fill, it counts everywhere, and no second cancel is sent while it is UNKNOWN | T-FSM-248 |
| ACKED | Amend sent | REPLACE_PENDING | T-FSM-036 |
| PARTIAL | Amend sent | REPLACE_PENDING, with its filled qty | T-FSM-245 |
| REPLACE_PENDING | Venue confirms amend | ACKED, or PARTIAL when a part has filled (new price/qty). A new host id issued by the venue is appended to the order's list; the order stays one Intellect order (05 §1a). After an end that can be the end of the order, when still no id counts: REPLACE_PENDING, and the order is asked for ("Which end is the end of the order", below; ADR-0055) | T-FSM-037 |
| REPLACE_PENDING | Neither a confirmation nor a rejection of the change within the venue ack timeout (`venue.{venue}.ack_timeout_ms`), or only one that left the order in REPLACE_PENDING | REPLACE_PENDING, and the order is queried by the strongest certified lookup. New terms working → ACKED or PARTIAL (new price/qty). Old terms working → ACKED or PARTIAL (old price/qty) + reason, and the change is **unsettled**: it can still take effect (below). Filled or terminal → FILLED, CANCELLED, REJECTED or EXPIRED. No answer, or an answer that does not name the order → UNKNOWN(`CHANGE_UNANSWERED`): no second change is sent, the order counts as executable at max(old, new) remaining and keeps its reservation | T-FSM-232 |
| REPLACE_PENDING | Venue rejects the amend with a code of the certified amend list (31 §5a; for example IBKR Error 201) | ACKED, or PARTIAL when a part has filled (old price/qty) + `CHANGE_REFUSED`: the order goes on as it was. After an end that can be the end of the order, when still no id counts: REPLACE_PENDING without that reason, and the order is asked for ("Which end is the end of the order", below; ADR-0055) | T-FSM-038 |
| REPLACE_PENDING | The order fills completely before the venue answers the change | FILLED (terminal) | T-FSM-246 |
| ACKED or PARTIAL | A cancel or a change that was decided is withdrawn by the trading core before its release, because its record did not become durable in time (10 §2), the venue cannot be reached, or nothing asks for it any more (a new price, and an exit is decided) | ACKED or PARTIAL, as it was: the order still counts everywhere and keeps its reservation. The cancel or change is decided again, with a new identifier, while its reason stands. The order is looked up once, and the answer is journaled as its state (10 §2) | T-FSM-252 |
| SUBMITTING, ACKED, PARTIAL or REPLACE_PENDING | The venue cancels the order and the engine had not asked for it | CANCELLED (terminal) + the venue's reason | T-FSM-247 |
| ACKED or PARTIAL | The venue has reported an end that can be the end of the order, or a late answer to a change makes one of an earlier end ("Which end is the end of the order", below). From then on, for the venue ack timeout (`venue.{venue}.ack_timeout_ms`), no answer to a question that was asked after it says whether the order works or has ended (ADR-0055) | UNKNOWN(`CHANGE_UNANSWERED`), with CRITICAL `order.unknown` at once. The order is queried. It can still fill and counts everywhere, but it is no cover | T-FSM-366 |
| ACKED or PARTIAL | The order sync of a venue in SYNCING, or a reconciliation, does not find the order | UNKNOWN(NOT_FOUND) | T-FSM-250 |
| SUBMITTING, ACKED, PARTIAL, CANCEL_PENDING, REPLACE_PENDING, UNKNOWN or UNKNOWN_OWNER_ACKNOWLEDGED | The venue reports the order ended, and its final filled quantity is above the executions in the ledger. Or it reports FILLED with fewer contracts than the order has, while it does not name that number as the whole quantity and no change explains it (ADR-0053) | UNKNOWN(`EXECUTIONS_MISSING`), or UNKNOWN_OWNER_ACKNOWLEDGED when it was that: still counted. The execution history is asked at once | T-FSM-256 |
| SUBMITTING, ACKED, PARTIAL, CANCEL_PENDING, REPLACE_PENDING, UNKNOWN or UNKNOWN_OWNER_ACKNOWLEDGED | A code or a message for the order that is on none of the venue's certified lists | The same state. It is logged with the venue's text. It rejects nothing and starts no retry, and every timer runs on | T-FSM-253 |
| ACKED, PARTIAL, CANCEL_PENDING or REPLACE_PENDING | The venue reports the order filled completely, every execution up to its final filled quantity is in the ledger, and the engine still counted more, because an increase was pending or unsettled. The answer to a query that a refused cancel or an unanswered change has started is settled by the row of that query | FILLED (terminal): the increase never took effect | T-FSM-306 |
| ACKED, PARTIAL, CANCEL_PENDING or REPLACE_PENDING | The venue confirms the pending or unsettled change to a smaller total quantity, or a query or a status shows it in force (fills included); the executions in the ledger are that total or more, and the venue counts none that the ledger lacks | FILLED (terminal). This row goes before the rows of a confirmed and of an unanswered change, and before "A late answer to a change" below | T-FSM-361 |
| UNKNOWN or UNKNOWN_OWNER_ACKNOWLEDGED | A query or a late report of the venue shows the order working, and no execution above its quantity had made it unknown (ADR-0056) | ACKED, or PARTIAL when a part has filled. A change that was sent before and that the shown terms do not carry is unsettled (below). After an end that can be the end of the order, a report that answers no question changes nothing while no id counts ("Which end is the end of the order", below; ADR-0055) | T-FSM-039 |
| UNKNOWN or UNKNOWN_OWNER_ACKNOWLEDGED | A query or late reports show the order filled completely | FILLED (executions recovered from history) | T-FSM-040 |
| UNKNOWN or UNKNOWN_OWNER_ACKNOWLEDGED | An execution for the order arrives and does not complete it | The same state for the remaining quantity; the execution is applied | T-FSM-254 |
| UNKNOWN or UNKNOWN_OWNER_ACKNOWLEDGED | Query finds nothing (NOT_FOUND) | The same state (NOT_FOUND, attempt n): reservations, quarantine and executable-quantity counting kept; alert `order.unknown`, CRITICAL after `order.unknown_escalate_s` | T-FSM-041 |
| UNKNOWN or UNKNOWN_OWNER_ACKNOWLEDGED | PROVEN_NOT_ACCEPTED: the venue's certified `lookup` (05 §1a) is authoritative for the session and says the order was never accepted — by its native identity where the engine holds one, or, on a venue that gives no identity before it accepts, by the one-submit comparison of 05 §1a (rule 3) against a history certified to include closed and cancelled orders — AND execution history since creation has no execution for it, AND broker position equals the ledger, AND `order.unknown_min_settle_s` has passed. The lookup answer is the evidence; the empty history and matching position are necessary but never sufficient on their own | NOT_ACCEPTED (terminal; reservations released) | T-FSM-140 |
| UNKNOWN or UNKNOWN_OWNER_ACKNOWLEDGED | A query or a late report of the venue shows the order ended, with the venue's evidence, and every execution up to its final filled quantity is in the ledger | CANCELLED, REJECTED (with the class of its code) or EXPIRED, as the venue says | T-FSM-141 |
| UNKNOWN | Owner acknowledges the risk: re-authenticated (password, and TOTP when enabled), typed acknowledgement that names the worst-case exposure in dollars | UNKNOWN_OWNER_ACKNOWLEDGED: nothing released; quarantine, reservation and executable counting kept; CRITICAL reminders every 15 min instead of every 60 s | T-FSM-143 |
| UNKNOWN or UNKNOWN_OWNER_ACKNOWLEDGED | Owner records an off-platform resolution: re-authenticated, broker reference (ticket, chat or confirmation number), statement that the broker's order and execution screens show no such order | OFF_PLATFORM_RESOLVED (order terminal, audited); its quarantine and worst-case risk move to a LATE_FILL_WATCH on the ExposureKey — **not released** | T-FSM-160 |
| LATE_FILL_WATCH | An execution arrives for a native identity of the order (any host id of its list, 05 §1a) | Applied to its trade (a continuation trade if that trade is FINAL), protection obligated at once, CRITICAL `order.late_fill_after_resolution` | T-FSM-161 |
| LATE_FILL_WATCH | The venue's certified lookup (05 §1a) returns **the order itself** in a terminal state — FILLED, CANCELLED, REJECTED or EXPIRED — with its native identity and final filled quantity, no host id of its list is still live, and every execution up to that quantity is in the ledger | Watch released: the order takes the terminal state the venue names (FILLED, CANCELLED, REJECTED or EXPIRED); risk reservation returned, entries on the ExposureKey allowed again | T-FSM-162 |
| LATE_FILL_WATCH | The contract has expired (calendar last-trade time passed, REQ-MD-017), a broker position observed after `expiry.settlement_report_timeout_h` equals the ledger, and the venue has reported the expiry outcome for every lot | Watch released (an expired contract can no longer trade, and late reports of earlier fills have had their window) | T-FSM-168 |
| LATE_FILL_WATCH | Execution history, an open-order query or a position snapshot shows nothing for the order, and neither condition above holds | Watch kept; nothing released (fourth review: absence of fills does not prove an order is dead) | T-FSM-169 |
| OFF_PLATFORM_RESOLVED, while its LATE_FILL_WATCH lasts | The venue's lookup or a report shows the order itself still working | ACKED, or PARTIAL when a part has filled: the owner's resolution is void, and the order counts again as itself, once. The watch stands beside it: the quarantine of the ExposureKey and the reserved risk stay until the watch's own end (REQ-A-026). CRITICAL `order.late_fill_after_resolution` | T-FSM-255 |
| REJECTED, CANCELLED, EXPIRED, NOT_ACCEPTED or NOT_SENT; also FILLED, when a change to a smaller total quantity had ended the order, or when it had ended although an increase had no answer (ADR-0053) | The order **comes back**: the venue shows it working, or an execution for it arrives that does not complete it. From FILLED it comes back in two cases: the venue shows it working with something still open and at least as many contracts filled as the ledger has, and a message that names no filled quantity counts as this case; or an execution arrives that is above the quantity it ended with and does not complete the larger one | ACKED, or PARTIAL when a part has filled: its end was wrong. It counts again at once, from FILLED with the larger of the two quantities, and holds its reservation again, and the excess rule is judged (§Protection). The engine cancels it at once and follows it until it is dead. CRITICAL `order.late_fill_after_resolution` | T-FSM-312 |
| FILLED, in every other case than those of the row above; or UNKNOWN by the row below, acknowledged by the owner or not | The order was **made larger at the broker**: the venue shows it working for more contracts than the ledger has filled for it, and counts at least as many filled as the ledger has. A message that names no filled quantity counts as this case (ADR-0056) | PARTIAL: its end was wrong. It counts again at once, with the quantity that the venue shows less what has filled, in every sum and in the closure barrier of its trade, and it holds its reservation again. It is no cover, no second sell goes out beside it, and the excess rule is judged (§Protection). The engine cancels it at once and follows it until it is dead. CRITICAL `order.late_fill_after_resolution` | T-FSM-367 |
| FILLED | An execution arrives above the quantity that the order ended with, and no row above takes it. It shows that the order was made larger at the broker, but not by how much (ADR-0056) | UNKNOWN(`CHANGE_UNANSWERED`), with CRITICAL `order.unknown` at once: the trade cycle applies the execution, and the order is asked for as every UNKNOWN order is. From that moment no second sell of its trade goes out beside it and its trade does not close. It counts with all that its trade still holds. Against another trade on the same contract it counts nothing before the answer; that is a known limit. An answer that shows it working is taken by the row above; one that shows it ended completes it again | T-FSM-369 |
| FILLED, CANCELLED, REJECTED or EXPIRED | A correction (09 §2) leaves fewer contracts filled than the end rested on, while the contract still trades | UNKNOWN(`EXECUTIONS_MISSING`). What the correction took back counts again, at once, and holds its reservation. So does an increase that had no answer when the order ended. The order and its execution history are asked for at once ("An end that a correction takes back", below) | T-FSM-362 |
| CREATED or SUBMITTING | Engine restart finds no ack and no terminal record | UNKNOWN(`POSSIBLY_SENT`); never re-sent | T-FSM-145 |
| ACKED, PARTIAL, CANCEL_PENDING or REPLACE_PENDING | Engine restart | UNKNOWN(`RESTARTED`) until the order sync answers. A cancel or a change that was pending is not sent again; it is decided again when its reason still stands | T-FSM-251 |
| REPLACE_PENDING | Fill on the original before the venue confirms the change | REPLACE_PENDING with filled qty; one native order under certified ATOMIC_AMEND counts max(old, new) remaining once | T-FSM-146 |
| SUBMITTING, ACKED, PARTIAL, CANCEL_PENDING or REPLACE_PENDING | Venue expiry (end of day, 0DTE) | EXPIRED (terminal) | T-FSM-042 |
| SUBMITTING, ACKED, PARTIAL, CANCEL_PENDING, REPLACE_PENDING, UNKNOWN or UNKNOWN_OWNER_ACKNOWLEDGED | The order is an automated entry, and its time is over: the `order_timeout_s` of its strategy version has passed since `OrderSubmitted`, counted as "The time of an entry" says (below, ADR-0056) | The same state: from now on its cancel is wanted, with the cause EntryTimeout, until the order has ended ("A wanted cancel", below). It is sent as soon as the state takes a cancel and the account may send. What has filled stays and is protected | T-FSM-371 |

Events that change no order state (ADR-0041):

| State | Event | Why nothing changes |
|---|---|---|
| CREATED | The venue connection is lost, or any time passes | Nothing was released. The writers' answer or the hang limit leads on (10 §2). An order that waits behind an earlier submit of the account goes on with that submit's reply, or ends NOT_SENT when that submit becomes UNKNOWN (05 §1a) |
| SUBMITTING, REPLACE_PENDING, UNKNOWN, UNKNOWN_OWNER_ACKNOWLEDGED or LATE_FILL_WATCH | A cancel is decided | It waits: the state has its own timeout or query. The account keeps the wish and decides the cancel when the state takes one ("A wanted cancel", below) |
| SUBMITTING, CANCEL_PENDING, REPLACE_PENDING, UNKNOWN, UNKNOWN_OWNER_ACKNOWLEDGED or LATE_FILL_WATCH | A change is decided | It waits in the same way; the newest desired version is read then (13 §2) |
| ACKED, PARTIAL, CANCEL_PENDING or REPLACE_PENDING | A late or repeated ack | A fill, a query or the ack itself has shown already that the order is live |
| ACKED, PARTIAL, REPLACE_PENDING, UNKNOWN, UNKNOWN_OWNER_ACKNOWLEDGED or LATE_FILL_WATCH | A late refusal of a cancel | It says that one cancel failed, not what the order is. A query settled the order already, or still runs |
| ACKED, PARTIAL or CANCEL_PENDING | A late answer to a change | The state stands, unless T-FSM-361 ends the order. More contracts than the order counts are taken over at once. Fewer, or another price, are taken over only when they are the change that is unsettled: an older message could be meant |
| SUBMITTING, ACKED, PARTIAL, CANCEL_PENDING, REPLACE_PENDING, UNKNOWN, UNKNOWN_OWNER_ACKNOWLEDGED or LATE_FILL_WATCH | The venue connection is lost | A lost connection proves nothing about the order. It keeps its state, its count and its timers, and the order sync asks for it on return |
| LATE_FILL_WATCH | The venue reports the order ended, and an execution up to its final filled quantity is missing | The watch is kept, as T-FSM-162 asks for every execution. The execution history is asked at once |
| LATE_FILL_WATCH | A code or a message that is on none of the venue's certified lists | It rejects nothing (T-FSM-253); it is logged with the venue's text |
| ACKED or PARTIAL | The order sync finds the order working | It is what the engine holds. After a withdrawn cancel or change the answer is journaled (T-FSM-252) |
| ACKED or PARTIAL | A change that adds exposure is refused (30 §5) | Nothing was sent; the order and its reservation stay |
| SUBMITTING | The order sync does not find the order | It may not have arrived yet. The ack timeout runs on and asks again |
| CANCEL_PENDING or REPLACE_PENDING | The order sync finds the order working, or does not find it | Either can be true while the cancel or the change is on its way. The state's own timeout runs on, and what it asks settles the order |
| UNKNOWN, UNKNOWN_OWNER_ACKNOWLEDGED or LATE_FILL_WATCH | Engine restart | The state is restored from the journal and the query goes on |
| FILLED | Any status message but those that the rows above name | Every execution is in the ledger, and nothing is left that can fill. A message that shows fewer contracts filled than the ledger has is an old one |
| NOT_SENT, REJECTED, CANCELLED, EXPIRED or NOT_ACCEPTED | A status message that does not show the order working, one that the venue made before the end it reported, or an execution that completes the order | The state is terminal, and nothing is left that can fill. An execution is still a broker fact: the trade cycle applies it whenever it comes. When it cannot be told which of two messages is the newer, the order counts as working |

**Release (ADR-0041).** The trading core alone releases a command, and it does so once, after it has
seen the record durable. A released command can no longer be withdrawn, and a withdrawn one can no
longer be released, whatever becomes durable later (04 §5). A cancel or a change is "sent" when it
is released. Until then the order keeps its state, so a withdrawn cancel leaves a live order live.
Only a withdrawn **create** ends NOT_SENT.

**What can still fill (ADR-0041).** A sell can fill from its creation until it is terminal with
evidence. So CREATED counts, and so does an order resolved off-platform while its watch lasts. 13 §1
has the list.

**What the venue shows (ADR-0051).** An order counts the largest of three quantities, less what has filled: the
one in force, the one asked for and the one that the venue shows for it. A report with more contracts raises
the count and the reservation at once, in every state in which the order can still fill, UNKNOWN included. A
report with fewer frees nothing by itself.

As cover (13 §1, §6) the order counts the smallest of three quantities, less what has filled: the one in force, the
one of a change that has left and is not settled, and the one that the venue last showed (ADR-0055). Only what the venue
showed for an id that can still work is meant there ("Which end is the end of the order", below). When it has shown two
such ids working, the smaller quantity is the cover.

**What counts as more (ADR-0056).** A change asks for more when its quantity is above the smallest one that may be in
force at that moment: one of the same three quantities. A change of a buy asks for more also when its limit is
above the lowest limit that may be in force. So in doubt a change is an increase, and is judged and counted as one
(30 §5). A change that is wrongly taken for more costs a question; one that is wrongly taken for fewer hides
contracts that can still fill.

**Terminal with evidence (ADR-0041).** REJECTED, CANCELLED and EXPIRED need two things: the venue's own
status for the order, and in the ledger every execution up to the final filled quantity which that
status names. While an execution is missing the order can cover a quantity that is already sold, so
it stays counted (T-FSM-256). A status that names no filled quantity is completed from the execution
history before it counts.

**An order that comes back (ADR-0041).** That evidence can still be wrong. An order that works after
its end counts again at once, in every sum, and is cancelled (T-FSM-312; T-FSM-367 when it was made larger at
the broker, ADR-0056): everything since then was decided as if it were dead. Its cancel is followed as a cancel of the excess rule is (§Protection). It
is no coverage and no order of an exit any more: a row that speaks of a protective order, of the order of
a step or of the owner's own order does not mean it, also after a restart.

**An end that a correction takes back (ADR-0051).** After such a correction the contract may work again at the
venue, or the trade is simply void. The engine cannot know, so it asks once more (T-FSM-362). Shown ended after the
correction, the order has ended: what the correction took back is not missing, even if the venue's total still
names it. Shown working, it is an order that comes back (T-FSM-312). Until the answer comes it is no coverage and
no order of an exit, like that one. After the last trade of its contract nothing can fill any more, and a
correction changes the ledger alone. An order that T-FSM-306 had ended counts with the larger quantity again, after
a correction and when it comes back without one (T-FSM-312): the venue never answered its increase, so the
increase can still take effect (ADR-0053).

**An unsettled change (ADR-0041).** A query that shows the old terms proves that a change has not taken
effect yet. It does not prove that it never will. Until the venue confirms or refuses the change, or
the order is terminal:
- the order counts max(old, new) remaining, in every sum of what can still fill. As cover it counts the smaller one
  ("What the venue shows", above; ADR-0055);
- it is complete only when the venue says so, not when the old quantity has filled. When the executions
  reach the old quantity, the order is queried at once, and a cancel or a change that is refused then
  asks the same question (T-FSM-306);
- it is not changed in place again. What is wanted next is reached by cancel and place, on every
  venue (T-FSM-147), and a rung is left by CLEARING.

**Terms of the past (ADR-0051).** The messages about a change do not name the change. So an old message could be
taken for the answer to a new change. Therefore an order whose change was refused is not changed in place
again, and no order goes back in place to terms that it had before. Both are reached by cancel and place, like
the change of an order with an unsettled change.

**A wanted cancel (ADR-0051).** Whoever wants an order dead says so once, and the account keeps the wish with its
cause, also through a refusal, a withdrawal and UNKNOWN.
- **How long.** The wish to end an entry lasts until the order has ended; only that of the liquidation window
  ends when the policy becomes USER_MANAGED (13 §5d). Every wish of the owner (T-FSM-270 and T-FSM-296 too), the
  kill switch, the planned stop, the excess rule, T-FSM-312 or T-FSM-367 lasts as long. Any other wish to end a sell ends
  with its reason: when protection leaves REPLACING, for example, or when no exit asks for it any more
  (T-FSM-302).
- **After a refusal** the cancel is decided again after `ladder.rung_interval_ms`; for a replacement T-FSM-304 says when.
- **After a restart** a wish that lasts until the end stands again. For that it has a record when it is taken:
  `OrderCancelRequested`, marked as the wish alone. That record releases nothing and changes no state. A cancel
  that is decided at once needs no second record.
  Protection and the exit decide theirs anew (T-FSM-251).
- **One cancel is no lasting wish (ADR-0054):** the engine's cancel of the owner's buy that is larger than the short
  (13 §5c). After a refusal, a withdrawal and a restart it is judged anew, from the short and from what the buy
  can still fill. The owner's own cancel of that buy lasts like every wish of the owner.
- **When a second cause comes,** the one that stands longer is kept and recorded.
  An exit that is decided takes over a cancel that was wanted for a replacement, with the cause of the exit, although the two stand equally
  long (ADR-0058). Otherwise the wish would end with the replacement, and the exit would wait for a sell that nobody ends any more.
- **A takeover that is changed or taken back (ADR-0058)** before its cancel has a record no longer wants the order dead. When the wish is recorded
  already, or the newer policy ends the order too, the cancel is recorded with the cause `Owner`. That cause names no policy, so nothing reads a
  takeover from it.

**The time of an entry (ADR-0056).** An automated entry may work for the `order_timeout_s` of its strategy (12 §4), and not
longer. The value is that of the strategy version which `TradePlanned` names, also after a later change. When that version
cannot be read, the time counts as over.
- **From when.** From the record `OrderSubmitted`. An order that was still CREATED when the engine stopped was possibly sent,
  so its time runs from its creation. So a restart neither forgets the time nor starts it anew, and a fill does not start
  it anew either.
- **Which clock.** The time is over as soon as one of two says so: the wall clock, counted from the record, or, in the run
  that sent the order, the clock that is never set back (05 §3). After a start, a wall clock that stands before the record
  counts as over. A clock that jumps forward ends the time early, and that only cancels.
- **After a start** the cancel waits until the order sync has answered for the order and the account may send. Then it
  goes at once when the time has passed.
- **An order whose fate is unknown** is asked for first, like every other. The end of its time proves nothing about it and
  releases nothing.
- **A manual entry** has no such time. It is a day order (13 §5a).

**Two kinds of refusal while a change is pending.** A code can refuse the change or end the order. The
adapter tells them apart by the certified lists (31 §5a). When the lists do not settle it, the order
is queried as after a timeout (T-FSM-232).

**Time in force.** Every order is a day order (13 §5a), so an order that still works when its
session ends is ended by the venue (T-FSM-042).

**Refused before send.** NOT_SENT is terminal and is reached only from CREATED, by the engine's
own refusal record. If the engine stops before that record is durable, the order is still CREATED
and the restart treats it as UNKNOWN(`POSSIBLY_SENT`) (T-FSM-145).
An entry that ends so with `INTENT_VOID` is not proposed again: the next signal is judged for itself (ADR-0057).

**A change while the venue is away (ADR-0057)** is not decided. The answer says so, no record is made, and the order stays as it is. A
cancel is different: it is kept as a wish (above) and goes as soon as the account is signed in, for an UNKNOWN order once that is found.

**Native identities.** An order may hold several host ids (05 §1a). A status or an execution that
carries any of them is applied to the order. Where a row says "native identity" it means the whole
list.

**Which end is the end of the order (ADR-0053, ADR-0055).** Where a change gives the order a new id, the old id ends
while the order works on, and its end can arrive before the new id is known. So the engine keeps for each id whether
it can still work. An id can no longer work in three cases: the venue has reported its end; the venue has confirmed a
change and named the new id that takes its place; or the venue has refused a change, and it is the new id that this
change would have had. Every other id can still work, also when a restart cannot tell it from the records. Which id the
engine learnt last says nothing.
- **The end of an id ends the order** only when none of its ids can still work and none can be missing. One can be
  missing while a change that can bring a new id is pending or unsettled, and after a change that was confirmed
  without its new id, until the confirmation, or the answer to a question that was asked after it, names it. Where an order keeps its id through a change, none is ever missing,
  and the end of that id ends the order. That is so where `lookup` is `BY_NATIVE_ID` (05 §1a).
- **An end that names no id** ends the order only while the list has no more than one id and none can be missing.
- **Once a change of the order has left,** an end ends it only when it names the id that the venue last confirmed or
  showed working. An execution does not show that. An end without an id, or with an id that the engine hears of for the
  first time in it, ends nothing. This is one condition more; the others stay. Where the order keeps its id, nothing
  changes.
- **Every other end ends nothing,** and the order is asked for at once. The answer speaks of the whole order (05 §1a). It
  ends the order (T-FSM-232) when the id that it shows as ended was neither replaced by a new id that the venue has
  named nor that of a refused change.
- **An end that can be the end of the order** is one that ends nothing and after which no other id counts. Another id
  counts here only when it can still work and the venue has confirmed it or shown it working since the last start. Once a
  change was confirmed without its new id, no earlier id counts. After an end that names no id, none counts. After such an
  end a sell must not go on as cover for ever:
  - In ACKED and PARTIAL the order becomes UNKNOWN when no answer comes in time (T-FSM-366). In REPLACE_PENDING and
    CANCEL_PENDING the state's own time runs.
  - When a change is confirmed or refused, or a report that answers no question shows an id working, it is judged again
    whether an id counts; the one that a confirmation names is judged too. If none counts, the confirmation, the refusal
    or the report does not show that the order works, also not in UNKNOWN, and it does not end the order. Only the answer to a question that was asked after the end settles it.
- **What the owner reads.** While nobody knows it, never that the order still works as it was. So the texts of
  `CHANGE_REFUSED` and `CHANGE_UNANSWERED` (05 §5) are not shown after such an end, and one that stands beside the order
  goes; until the answer the order shows no reason. In UNKNOWN, also after T-FSM-232, `CHANGE_UNANSWERED` is only the name
  of the cause, and its text is not shown. The owner reads the alert `order.unknown` (17 §3) instead, and at what waits
  or is refused because of the order its own reason: `PROTECTION_STATE_UNKNOWN` for the protection,
  `MARKET_SELL_REFUSED_LIVE_SELL` for an exit, `ORDER_UNKNOWN` for an entry.
- **The terms that an end names raise no quantity:** nothing more fills under an id that has ended. A filled quantity
  above the ledger counts as always, and the execution history is asked for it.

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

### Protection (AccountAuthority, per allocation)

One machine per allocation (one trade's share of an ExposureKey, 10 §7). It places, changes and ends
only the sells of its own allocation. The sums over the ExposureKey stay the outer bound (13 §1).
`required = open_qty` (sum of the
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
  GAP --> COVERED : the quantity fell
  COVERED --> OVERLAP_DETECTED : sells above the long
  OVERLAP_DETECTED --> OBLIGATED
  OVERLAP_DETECTED --> NONE
  COVERED --> REPLACING
  REPLACING --> OBLIGATED : old order dead
  COVERED --> EXIT_MODE
  EXIT_MODE --> NONE
  EXIT_MODE --> OBLIGATED : the exit ended, no stop stands
  COVERED --> NONE
  PLACING --> OBLIGATED : rejected, quick try
  PLACING --> SLOW_RETRY : quick tries used
  SLOW_RETRY --> OBLIGATED
  PLACING --> CANNOT_PLACE : permanent
  CANNOT_PLACE --> OBLIGATED : newer version
  OBLIGATED --> EXIT_MODE
  PLACING --> EXIT_MODE
  GAP --> EXIT_MODE
  REPLACING --> EXIT_MODE
  SLOW_RETRY --> EXIT_MODE
  CANNOT_PLACE --> EXIT_MODE
```

The diagram shows the usual paths. The table is complete.

| From | Event / guard | To | Test |
|---|---|---|---|
| NONE | Entry fill makes required > 0 | OBLIGATED (fill → wire timer starts) | T-FSM-043 |
| NONE | The owner sets a policy that protects the open quantity (13 §6) | OBLIGATED. A sell of the engine that is still being ended counts until it is dead | T-FSM-257 |
| OBLIGATED | Protective order sent to the venue, after its record is durable | PLACING | T-FSM-044 |
| OBLIGATED or GAP | Protection cannot be placed, because evidence is missing or the state is unknown: no target, no contract mapping, venue down, the venue's first list of orders or its position after a start or a reconnect (§Venue connection, ADR-0056), an UNKNOWN sell, a sell in LATE_FILL_WATCH, another sell of the allocation that can still fill, no room under a sell bound (13 §1), the account's submit hold (05 §1a), or the contract's session is closed. The same when the re-check before dispatch refused the order for the venue's state, the submit hold or the closed session (ADR-0057) (NOT_SENT) | The same state + `PROTECTION_STATE_UNKNOWN`, `SELL_WOULD_EXCEED_LONG`, `ACCOUNT_SUBMIT_HOLD` or `SESSION_CLOSED` named; nothing placed. An older sell of the allocation that still works is cancelled first, but not when only that list or position is missing (ADR-0056). It is judged again at every change of that evidence and on the 100 ms timer. Inside the session the wait is not silent: past the critical limit of `unprotected_exposure_seconds_over_budget` (20) it raises CRITICAL `protection.gap`, which names what is missing | T-FSM-045 |
| OBLIGATED or GAP | The protective order ends NOT_SENT: withdrawn because its record did not become durable in time | The same state. The order is decided again at once with a new identifier. When `emergency.log` cannot take its record either, it is decided again every `protection.slow_retry_s`, with CRITICAL `protection.gap` | T-FSM-258 |
| OBLIGATED or GAP | The protective order ends NOT_SENT: refused at the re-check before dispatch, for any other reason than its record, the venue's state, the submit hold or the closed session (ADR-0057) | SLOW_RETRY; CRITICAL `protection.gap` with the reason and the time of the next try, "—" while that time is not set (13 §3a) | T-FSM-307 |
| PLACING | The order is live (its ack, or a fill before the ack) and working = required | COVERED | T-FSM-046 |
| PLACING | The order is live and working < required, because the entry filled further or the room was smaller (13 §1) | GAP → resize, as soon as there is room | T-FSM-259 |
| PLACING, COVERED or GAP | The protective order is rejected, by its reply or after its ack, with a temporary or unclassified code (13 §3a), or the venue cancels it a second time in this desired version; fewer than three quick tries are used in this version | OBLIGATED (quick try with backoff 100 ms, 400 ms, 1.6 s) | T-FSM-047 |
| PLACING, COVERED or GAP | The same rejection or cancel, and the three quick tries of this version are used | SLOW_RETRY; CRITICAL `protection.gap` with the reason and the time of the next try, "—" while that time is not set (13 §3a, ADR-0057) | T-FSM-260 |
| PLACING, COVERED or GAP | The protective order is rejected, by its reply or after its ack, with a permanent code (13 §3a) | CANNOT_PLACE: no retry; CRITICAL `protection.gap` that says so | T-FSM-261 |
| SLOW_RETRY | `protection.slow_retry_s` has passed | OBLIGATED (one try; a further rejection or refusal leads back) | T-FSM-262 |
| SLOW_RETRY or CANNOT_PLACE | A newer desired version whose quantity or price really differs from the rejected or refused one (13 §2) | OBLIGATED: an order on new terms, at most once per version after a permanent rejection | T-FSM-263 |
| COVERED | Further entry fill (required > working) | GAP → resize | T-FSM-048 |
| GAP | No other protective order can fill, and the order for the required quantity, or for the room when that is smaller (13 §1), is sent to the venue, after its record is durable | PLACING | T-FSM-049 |
| GAP | The open quantity has fallen, and the one protective order that works covers it exactly; no cancel or change of that order is on its way or unsettled | COVERED: nothing is left to repair | T-FSM-311 |
| COVERED | Protective order partially fills | COVERED (required and working both shrink) | T-FSM-052 |
| NONE, OBLIGATED, PLACING, COVERED, GAP, REPLACING, OVERLAP_DETECTED, SLOW_RETRY or CANNOT_PLACE | A shield exit, the liquidation window or an owner exit is decided for an open quantity, the policy allows it (13 §6; it allows every exit the owner commands), and the contract's session is open | EXIT_MODE (the stop ladder owns the exit order; it first clears every sell of the allocation that can still fill, 13 §5) | T-FSM-053 |
| EXIT_MODE | Position flat, and no sell can still fill | NONE | T-FSM-054 |
| EXIT_MODE | The exit has ended without closing the position, and nothing stands that asks for one: the owner's own order ended (13 §5c), or the session ended on a day before the expiry day | OBLIGATED, or NONE when the policy asks for no protection | T-FSM-268 |
| EXIT_MODE | The owner sets USER_MANAGED with TRG on, and no exit order of the owner's own can still fill | OBLIGATED: the ladder has ended and its order is cancelled first | T-FSM-269 |
| OBLIGATED, PLACING, COVERED, GAP, REPLACING, EXIT_MODE, OVERLAP_DETECTED, SLOW_RETRY or CANNOT_PLACE | The owner sets USER_MANAGED with TRG off, or cancels a sell the engine placed for itself, which is the same command (13 §5c); and no exit order of the owner's own can still fill | NONE: every sell the engine placed for itself is cancelled, again after `ladder.rung_interval_ms` when the cancel is refused or withdrawn, and counts until it is dead; CRITICAL `protection.gap`, or the alert of the ladder when an exit ran, tells the owner that nothing protects the position | T-FSM-270 |
| COVERED | Protective sell fully fills, position flat, and no sell can still fill | NONE | T-FSM-055 |
| PLACING, COVERED or GAP | The protective order is complete at the venue and quantity is left: the entry filled further, the order was for the room only (13 §1), or a pending or unsettled increase never took effect (§Order) | GAP (repair immediately) | T-FSM-305 |
| OBLIGATED, PLACING, GAP, SLOW_RETRY or CANNOT_PLACE | Position flat, and no sell can still fill | NONE | T-FSM-266 |
| PLACING, COVERED or GAP | Protective order cancelled by venue inside the contract's session, for the first time in this desired version | GAP (repair immediately) | T-FSM-056 |
| COVERED or GAP | Desired price or quantity changes on a venue whose `replace_mode` is `CANCEL_THEN_PLACE`, and the order works; or, on any venue, the order carries an unsettled change, had a change refused, or had the wanted terms before (§Order) | REPLACING (cancel sent; the old order still counts as executable) | T-FSM-147 |
| REPLACING | Old order terminal with evidence (CANCELLED, FILLED, REJECTED or EXPIRED) | OBLIGATED for the remaining open qty, and its order is decided at once; or NONE when flat | T-FSM-148 |
| REPLACING | No terminal confirmation within `protection.replace_gap_max_ms`, or the old order becomes UNKNOWN before that | OBLIGATED; old order UNKNOWN; ExposureKey quarantined; CRITICAL `protection.replace_stuck`; nothing new placed | T-FSM-149 |
| REPLACING | The venue refused the cancel, and the old order is found working | COVERED or GAP by the formula of 13 §1. The change is decided again as a quick try, and after three of them every `protection.slow_retry_s` with CRITICAL `protection.gap` | T-FSM-304 |
| COVERED or GAP | Desired change on a venue whose `replace_mode` is certified `ATOMIC_AMEND`, the order works, and none of the three reasons for REPLACING above holds (an unsettled change, a refused one, terms it had before) | The same state with the order REPLACE_PENDING (one native order throughout); once the change is settled, COVERED or GAP by the formula. `BROKER_CANCEL_REPLACE` is used by no venue for this change: its two orders count as two sells (13 §3) | T-FSM-150 |
| PLACING, COVERED or GAP | A protective order becomes UNKNOWN | OBLIGATED + `PROTECTION_STATE_UNKNOWN:order_unknown`; nothing placed; ExposureKey quarantined | T-FSM-264 |
| OBLIGATED | The UNKNOWN sell is settled with evidence, or its late-fill watch has ended | COVERED, GAP, OBLIGATED or NONE by the formula of 13 §1 | T-FSM-265 |
| any | A new or larger sell would make `executable_sell_qty` (Σ over distinct native orders) exceed the allocation's open qty or the ExposureKey sell bound | refused `SELL_WOULD_EXCEED_LONG`; nothing sent | T-FSM-151 |
| any | **The excess rule.** The sells that can still fill are above the long, zero included, while the contract still trades (13 §1) | OVERLAP_DETECTED, or EXIT_MODE when it was that: ExposureKey quarantined; every sell of the engine is cancelled at once and followed until it is dead: the sells of the allocation when they are above its own quantity, and every sell of the ExposureKey when together they are above its long. The oldest acked one stays only when no exit runs and it is within the long together with every sell the engine did not send; one that came back after its end (§Order) never stays. Nothing new sent; CRITICAL `protection.sell_overlap`, or `protection.over` when one sell alone is above the long | T-FSM-158 |
| OVERLAP_DETECTED, or EXIT_MODE while the contract is set apart | Every sell that the excess rule ended is dead, and what can still fill is within the long | COVERED, GAP, OBLIGATED or NONE by the formula; the quarantine of the overlap cleared, once this holds for every allocation on the ExposureKey. In EXIT_MODE the state stays; only that quarantine is cleared, and a held ladder goes on (§Stop ladder, ADR-0056) | T-FSM-159 |
| PLACING, COVERED or GAP | The contract's session ends on a day before its expiry day, and the day order ends with it | OBLIGATED + `SESSION_CLOSED` named; nothing placed and no alarm until the session opens | T-FSM-267 |
| OBLIGATED, PLACING, COVERED, GAP, REPLACING, EXIT_MODE, OVERLAP_DETECTED, SLOW_RETRY or CANNOT_PLACE | The contract's calendar close is reached | NONE: the contract no longer trades, so there is no GAP and no protection alarm. A quantity left waits for settlement | T-FSM-271 |
| any | Engine restart | EXIT_MODE when a limit exit of the owner's own (`OWNER_LIMIT_EXIT`, 13 §2) can still fill; otherwise NONE when nothing is required, and OBLIGATED when something is; the quick tries start again. The order sync settles which sells can still fill | T-FSM-272 |

**The excess rule comes last (ADR-0041).** It is judged after every event, when the row of that event has
been applied. It holds in every state, NONE and EXIT_MODE included, and it is the only rule for sells
above the long. A cancel of it that is withdrawn, or that the venue refuses, is decided again after
`ladder.rung_interval_ms`, with its CRITICAL, for as long as the order can fill. An UNKNOWN sell is
cancelled as soon as it is found working. A sell the engine did not send is never cancelled by it;
CRITICAL names that order, and the owner ends it at the broker. Only in REPLAYING after a Resume its
cancels wait, for at most `journal.hang_limit_ms` (§Platform mode).

**A change is begun only when it can be finished.** A working target is not cancelled for a new price
or quantity while the row on missing evidence would hold its replacement back.

Events that change no protection state (ADR-0041):

| State | Event | Why nothing changes |
|---|---|---|
| OBLIGATED, PLACING, GAP, REPLACING or OVERLAP_DETECTED | Further entry fill | The required quantity is read when the next order is written, and at the ack |
| NONE | Entry fill, and the policy asks for no protection | `required` stays 0 (13 §1) |
| NONE | The owner sets any policy while no quantity is open, or one that asks for no protection | Nothing is required. When the owner takes over with TRG off while an entry can still fill, CRITICAL `protection.gap` says that nothing will protect what it fills. The next entry fill reads the policy of that moment |
| NONE | Any event of an order | Nothing is required here: the policy asks for nothing, the position is flat, or the contract is closed. The order machine follows the order to its end, and it counts until then |
| OVERLAP_DETECTED | Any event of an order that leaves a sell to be ended | The row for the end of the overlap waits for the last one |
| OBLIGATED, PLACING, COVERED, GAP, REPLACING, SLOW_RETRY or CANNOT_PLACE | Any event of an older sell of the allocation that is being ended, one that came back after its end included (T-FSM-312, T-FSM-367) | It counts until it is dead (13 §1), and the row on missing evidence holds a new order back until then |
| any but EXIT_MODE | Any event of a sell the engine did not send that leaves the sells within the long | It only takes room (13 §1): the next protective order is written for the room of that moment, and the excess rule judges the sum |
| NONE, OBLIGATED, PLACING, COVERED, GAP, REPLACING or OVERLAP_DETECTED | An execution at the broker that the engine did not cause, quantity left | The ledger and the count follow it (13 §1), and the excess rule judges them. In SLOW_RETRY and CANNOT_PLACE it is a newer desired version, because the quantity has changed (T-FSM-263) |
| NONE | The contract's calendar close is reached | Nothing is required, and the day orders end with the session |
| EXIT_MODE | Entry fill, or any event of an order | The stop ladder takes it |
| OBLIGATED, PLACING, GAP, REPLACING or OVERLAP_DETECTED | A partial fill of a sell, quantity left | Required and executable shrink together; the event the state waits for still comes |
| OBLIGATED, PLACING, REPLACING, OVERLAP_DETECTED or EXIT_MODE | Desired price or quantity changes | The newest version is read when the next order is written or the present step ends |
| GAP | Desired price or quantity changes and no protective order works | The new order is written with the newest version |
| NONE, OBLIGATED, COVERED, GAP, REPLACING, OVERLAP_DETECTED, SLOW_RETRY or CANNOT_PLACE | A cancel or a change is withdrawn before release | The order works on as it was (§Order). Withdrawn for want of a durable record, a cancel or a change that 10 §2 admits is decided again through `emergency.log`, which is used only until the Resume. When that file cannot take one for the quantity either, it is decided again every `protection.slow_retry_s`, with CRITICAL `protection.gap`. One that 10 §2 does not admit is decided again when the journal commits. Withdrawn for another cause (T-FSM-252), it is decided again when that cause is gone and its reason still stands. Cancels of the excess rule, of T-FSM-270 and of T-FSM-296 keep `ladder.rung_interval_ms`, whatever the cause |
| EXIT_MODE | A shield exit, the liquidation window or an owner exit is decided | An exit runs already; the stop ladder has the rows |
| EXIT_MODE | The owner sets any policy while an exit order of the owner's own can still fill, or a policy that keeps the shields | The exit goes on, and the row for its end reads the policy of that moment |
| OBLIGATED or OVERLAP_DETECTED | The UNKNOWN sell is acknowledged or resolved off-platform by the owner | It still counts as able to fill until its evidence comes |
| OBLIGATED, REPLACING, OVERLAP_DETECTED, SLOW_RETRY or CANNOT_PLACE | The session ends on a day before the expiry day | No protective order rests that could be missed, or the row that waits for the old order takes its end |
| any | The venue connection is lost or returns | Resting orders stay at the venue. What waits for the venue is judged again by the row on missing evidence |
| OBLIGATED, PLACING, COVERED, GAP, REPLACING, OVERLAP_DETECTED, SLOW_RETRY or CANNOT_PLACE | The owner sets USER_MANAGED with TRG on, or any policy that protects | The target sell stays what the policy asks for; only the shields change (13 §6) |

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
| any | Market-time age ≥ effective max hold (13 §4 rule 2) | EXITING with max_hold_action | T-FSM-059 |
| ARMED | Age ≥ time_stop_minutes and P&L ≥ 0 | TIME_STOP_GREEN (target → entry + trail_pct; profit lock; max hold not before the end of the extension) | T-FSM-060 |
| ARMED | Age ≥ time_stop_minutes and P&L < 0 | TIME_STOP_RED (target → entry + negative_trail_pct) | T-FSM-061 |
| ARMED or TIME_STOP_RED | Age ≥ time_stop and loss ≥ soft_stop_pct | SOFT_STOP_DONE (target → entry − soft_stop_modify_pct) | T-FSM-062 |
| TIME_STOP_GREEN | Extension window starts | EXTENDED | T-FSM-063 |
| EXTENDED | Extension loss enabled and P&L < 0 in window | EXTENSION_LOSS_DONE (target → entry − extension_loss_pct) | T-FSM-064 |
| any after time stop | Stale sell: resting limit > current × (1 + stale_sell_gap_pct) | EXITING (market) | T-FSM-065 |
| TIME_STOP_GREEN (profit locked) | Soft-stop reprice proposed | refused `PROFIT_LOCKED` (extension loss is the named exception) | T-FSM-066 |
| any | Engine restart | same state restored from journal before first evaluation | T-FSM-067 |

### Stop ladder (AccountAuthority, per exit of one allocation; in memory by design)

The ladder is the one owner of an exit order (13 §5 to §5d). Its **steps** are the four rungs, the
market order, the pause between rounds and the owner's own order. One pass from RUNG0 to the market
order is a **round**. Before every step the ladder **clears**: each sell that can still fill is ended
first. CLEARING and HELD therefore carry the step that comes next. When nothing has to be cleared,
CLEARING is passed within the same decision.

In this table **"a sell" is a sell of the exit's own allocation that the engine sent**, the owner's
limit exit included, or one with the engine's own mark and no record (13 §1). A sell of another
allocation on the same contract, and a sell the engine did not send, are neither waited for nor
cancelled by the exit. They only take room: **every order of the exit is for the quantity left, or for
the room under the sell bounds when that is smaller** (13 §1). Every next step needs quantity left: a
flat position has only the rows that end what can still fill, and T-FSM-075.

**The newer decision wins (13 §5c).** An exit **stands** as a stop exit from the decision to its end. An
owner's flatten stands in the same way, but no longer than until the venue accepts a limit exit that
the owner ordered after it. A stop exit, the opening of the liquidation window or a flatten that comes
after the owner's limit exit replaces that order.

```mermaid
stateDiagram-v2
  [*] --> CLEARING : exit decided
  CLEARING --> RUNG0
  CLEARING --> RUNG1
  CLEARING --> RUNG2
  CLEARING --> RUNG3
  CLEARING --> MKT
  CLEARING --> ROUND_PAUSE
  CLEARING --> OWNER_ORDER
  CLEARING --> HELD : a sell cannot be ended
  HELD --> CLEARING
  RUNG0 --> CLEARING
  RUNG1 --> CLEARING
  RUNG2 --> CLEARING
  RUNG3 --> CLEARING
  MKT --> CLEARING : waiting time passed
  MKT --> ROUND_PAUSE : ended, quantity left
  ROUND_PAUSE --> CLEARING : next round
  MKT --> ENDED : permanent rejection
  ENDED --> CLEARING : the window, or the owner
  OWNER_ORDER --> CLEARING : a newer exit, or ended while one stands
  OWNER_ORDER --> DONE : ended, no exit stands
  MKT --> DONE
```

The diagram shows the usual paths. The table is complete.

| From | Event / guard | To | Test |
|---|---|---|---|
| — or DONE | A stop exit is decided: a shield exit or the liquidation window (13 §5d), and the contract's session is open | CLEARING, next step RUNG0, first round | T-FSM-273 |
| —, DONE, ROUND_PAUSE, OWNER_ORDER or ENDED; or CLEARING or HELD when their next step is OWNER_ORDER | The owner orders an exit through the ladder (`positions.flatten`, `positions.flatten_all`), under any policy; or such an exit is taken up again after a restart (13 §5c) | CLEARING, next step RUNG0, a new round; a HELD ladder stays HELD with that next step | T-FSM-290 |
| CLEARING | No sell can still fill, the next step is a rung, and a qualified bid (13 §5, ADR-0060) gives a valid rung price | RUNG0, RUNG1, RUNG2 or RUNG3, whichever is next: LMT at bid − 2 ticks for the quantity left or the room, never above the rung before it | T-FSM-068 |
| CLEARING | No sell can still fill, the next step is a rung, and there is no qualified bid or no valid rung price | MKT immediately, reason named (`LADDER_SKIPPED:*`) | T-FSM-069 |
| CLEARING | No sell can still fill, and the next step is the market order | MKT: a market order for the quantity left or the room | T-FSM-274 |
| CLEARING | No sell can still fill, quantity is left, the next step is the pause, and no order of this round was rejected with a permanent code | ROUND_PAUSE; CRITICAL `position.exit_not_closed` from the first round on | T-FSM-275 |
| CLEARING | No sell can still fill, and the next step is the owner's own order | OWNER_ORDER: the owner's order is created, for the quantity left or the room | T-FSM-276 |
| RUNG0 | 1 s elapsed, quantity left | RUNG1, from the qualified bid − 2 ticks, never upward. **A lower price:** in place where `replace_mode` is ATOMIC_AMEND and the order works without an unsettled change; otherwise CLEARING, next step RUNG1. **A price that is not lower:** a working order stays as it is, and only the step advances. **No qualified bid or no valid price:** CLEARING, next step RUNG1, which then goes to the market order at once | T-FSM-070 |
| RUNG1 | 1 s elapsed, quantity left | RUNG2 in the same way, or CLEARING, next step RUNG2 | T-FSM-071 |
| RUNG2 | 1 s elapsed, quantity left | RUNG3 in the same way, or CLEARING, next step RUNG3 | T-FSM-072 |
| RUNG3 | 1 s elapsed, quantity left | CLEARING, next step MKT | T-FSM-073 |
| RUNG0, RUNG1, RUNG2 or RUNG3 | Rung order not accepted by the venue: rejected with a code of any class, cancelled or expired by the venue inside the session, or its reprice refused | CLEARING, next step MKT: with no order left that can fill, the market order goes out now. A permanent code makes this round the last one | T-FSM-074 |
| RUNG0, RUNG1, RUNG2, RUNG3 or MKT | The step's order ends NOT_SENT: withdrawn because its record did not become durable in time, and the journal or `emergency.log` can take a record now | CLEARING, next step the same: the order is decided again with a new identifier and the quantity of that moment. One event leads to at most one new order; when that one is withdrawn too, the next is decided at a later event or at the 100 ms timer (ADR-0056) | T-FSM-277 |
| RUNG0, RUNG1, RUNG2, RUNG3 or MKT | The step's order ends NOT_SENT: refused at the re-check before dispatch for the sell bound alone, the bound still leaves room, and the one try (below, ADR-0056) is not used | CLEARING, next step the same: the order is decided again at once, with a new identifier and for the room of that moment | T-FSM-370 |
| RUNG0, RUNG1, RUNG2, RUNG3 or MKT | The step's order ends NOT_SENT: refused at the re-check before dispatch, for any other reason than its record, the venue's state or the submit hold; for the sell bound or `SELL_OVERLAP` only when the one try (below, ADR-0056) is used | HELD with that reason, next step the step that was refused; CRITICAL `position.exit_not_closed` | T-FSM-308 |
| RUNG0, RUNG1, RUNG2, RUNG3 or MKT | The step's order has filled completely and quantity is left, because the entry filled further or the order was for the room only | CLEARING, next step the same | T-FSM-283 |
| MKT | The market order still works `ladder.market_order_wait_ms` after its release | CLEARING, next step ROUND_PAUSE: the market order is cancelled | T-FSM-284 |
| MKT | The market order ends with quantity left: a temporary or unclassified code, or cancelled or expired by the venue inside the session; and no order of this round was rejected with a permanent code | ROUND_PAUSE; CRITICAL `position.exit_not_closed` from the first round on | T-FSM-285 |
| CLEARING, MKT or HELD | The market order is found rejected with a permanent code, by its reply or by a query, and quantity is left, at that end or after a further entry fill; or the round ends with quantity left after one of its rungs was; and the next step is not OWNER_ORDER | ENDED(`REJECTED`): no further round; CRITICAL `position.exit_not_closed` says that the owner must close the position at the broker or order the exit again | T-FSM-286 |
| ROUND_PAUSE | `ladder.round_pause_ms` has passed | CLEARING, next step RUNG0: a new round for the quantity left | T-FSM-287 |
| ENDED | The liquidation window opens for the position (13 §5d), and the ladder had ended before that | CLEARING, next step RUNG0: once more, and only once | T-FSM-288 |
| CLEARING, RUNG0, RUNG1, RUNG2, RUNG3 or MKT | The next order cannot go: a sell is or becomes UNKNOWN or is in LATE_FILL_WATCH; there is no room under the sell bounds (13 §1); the venue is DOWN, or an exit waits for the position or the first list after a start or a reconnect (§Venue connection, ADR-0056); the account's submit hold stands because an earlier submit has no reply (05 §1a); or the contract is set apart by the excess rule (13 §1, ADR-0056). For the venue and the hold also when the re-check before dispatch finds them (NOT_SENT); for want of room and a contract that is set apart then only while the one try (below) is not used | HELD, next step kept (after a refusal: the step that was refused; after a rung that was sent: MKT; after a market order that was sent: ROUND_PAUSE); nothing is sent; `MARKET_SELL_REFUSED_LIVE_SELL` names the order, `SELL_WOULD_EXCEED_LONG` the sells that take the room or the venue's position that limits it (13 §1, ADR-0056), `SELL_OVERLAP` the contract that is set apart and each sell that can still fill, with those that only the owner can end at the broker, or `VENUE_NOT_READY` or `ACCOUNT_SUBMIT_HOLD` the cause; CRITICAL `position.exit_not_closed` | T-FSM-280 |
| CLEARING, RUNG0, RUNG1, RUNG2, RUNG3 or MKT | Neither the journal nor `emergency.log` can take the record of the command that the step needs | HELD(`NO_DURABLE_RECORD`), next step kept; the command is withdrawn; CRITICAL by the ways that need no disk (17 §1) | T-FSM-278 |
| HELD | It was held for want of a record or after a refusal, and `ladder.round_pause_ms` has passed, or, for a record, a writer answers again | CLEARING, next step kept | T-FSM-279 |
| HELD | Every cause of the row that held it for evidence is gone: each sell of the engine is terminal with evidence or found working; there is room; the contract is no longer set apart (ADR-0056); the venue is at least SYNCING, and the wait after a start or a reconnect has ended: the venue has named the position in answer to a question asked since the last return, and its list is here or its time has passed; or by the owner's confirmed flatten (§Venue connection, ADR-0056); the account's submit hold has ended | CLEARING, next step kept. A sell of the engine found working is cancelled there | T-FSM-281 |
| CLEARING | The venue refused a cancel, and the sell is found working | CLEARING, next step kept; CRITICAL `position.exit_not_closed`; the cancel is decided again after `ladder.rung_interval_ms` | T-FSM-303 |
| HELD | The owner records an off-platform resolution for the order it waits for | HELD, with CRITICAL: the order can still fill until its late-fill watch ends, so no step starts | T-FSM-282 |
| RUNG0, RUNG1, RUNG2, RUNG3 or MKT | The excess rule (§Protection) ends the step's order after its release, and nothing holds the ladder | CLEARING, next step the same, for the quantity then left | T-FSM-301 |
| —, DONE, RUNG0, RUNG1, RUNG2, RUNG3, MKT, ROUND_PAUSE or ENDED; or CLEARING or HELD when their next step is not OWNER_ORDER | The owner sends an exit order of the owner's own for the whole open quantity (`positions.limit_exit`) | CLEARING, next step OWNER_ORDER; a HELD ladder stays HELD with that next step. A stop exit or a flatten that was decided still stands | T-FSM-289 |
| OWNER_ORDER | The venue accepts the owner's order, or an order that was UNKNOWN is found working | OWNER_ORDER: the rounds are over, and a flatten ordered before it no longer stands. While a stop exit stands that was decided before the owner gave the order, CRITICAL `position.exit_not_closed` at once, and every 60 s until the order ends or the owner acknowledges it | T-FSM-291 |
| OWNER_ORDER; or CLEARING or HELD when their next step is OWNER_ORDER | A stop exit is decided anew, after the owner gave the order (13 §5c): a new breach of the hard stop, another stop exit, or the opening of the liquidation window | CLEARING, next step RUNG0, a new round: the owner's order is cancelled and confirmed dead first, and one that still waits is not created; a HELD ladder stays HELD with that next step. CRITICAL `position.exit_not_closed` says that the exit has replaced the owner's order | T-FSM-294 |
| OWNER_ORDER | The owner changes the price of that order (`orders.modify`) | CLEARING, next step OWNER_ORDER with the new price: the resting order is cancelled and confirmed dead first. It counts as ordered now | T-FSM-314 |
| OWNER_ORDER | The owner's order becomes UNKNOWN, or the owner records an off-platform resolution for it | OWNER_ORDER: nothing is sent; CRITICAL `position.exit_not_closed` until its evidence comes | T-FSM-295 |
| OWNER_ORDER | **The owner's order is smaller than the position.** The open quantity is above the remaining quantity of the owner's order, and the policy keeps no stop (13 §6): USER_MANAGED with TRG on or off, or UNRESOLVED. It is judged after every event, when the row of that event has been applied. So it does not matter what led there: a further entry fill, an order that was for the room only, an execution at the broker, a restart or a change of the policy | OWNER_ORDER: nothing is sent; CRITICAL `position.exit_not_closed` names the uncovered quantity, until the order covers the position, a policy that keeps the stops is set, or the ladder leaves OWNER_ORDER. When the uncovered quantity grows, it is a new alert, also after the owner acknowledged the one before | T-FSM-317 |
| OWNER_ORDER | The owner's order has ended in any way (refused, rejected, cancelled by the owner or by the venue, expired, or filled) and can no longer fill; quantity is left, at that end or after a further entry fill; and a stop exit or a flatten stands | CLEARING, next step RUNG0: the next round | T-FSM-292 |
| OWNER_ORDER | The same end with quantity left, at that end or after a further entry fill, and neither a stop exit nor a flatten stands | DONE: protection takes the position back. When the policy asks for no protection, CRITICAL `position.exit_not_closed` says that the owner's order has ended and nothing protects the position | T-FSM-293 |
| CLEARING, RUNG0, RUNG1, RUNG2, RUNG3, MKT, ROUND_PAUSE, HELD, OWNER_ORDER or ENDED | The owner sets USER_MANAGED, or cancels a sell the engine placed for itself, which is the same command (13 §5c); and no exit order of the owner's own can still fill | DONE: the rounds end, the ladder's own order is cancelled, again after `ladder.rung_interval_ms` when the cancel is refused or withdrawn, and a limit exit of the owner's own that still waits is withdrawn. CRITICAL `position.exit_not_closed` tells the owner that no stop protects the position any more, and with TRG off nothing does | T-FSM-296 |
| CLEARING, HELD or OWNER_ORDER | The same command, and an exit order of the owner's own can still fill: the owner sets USER_MANAGED, or cancels a sell the engine placed for itself | OWNER_ORDER: the owner's order goes on, and neither a stop exit nor a flatten stands any more. CRITICAL `position.exit_not_closed` tells the owner that no stop protects the position any more, and with TRG off nothing does; when the cancel of the owner's order was already released, it also says that the order can end | T-FSM-302 |
| CLEARING, RUNG0, RUNG1, RUNG2, RUNG3, MKT, ROUND_PAUSE, HELD, OWNER_ORDER or ENDED | The contract's session closes; on the expiry day that is its calendar close (11 §1) | DONE: nothing more is sent, and neither a stop exit nor a flatten stands any more; with quantity left, CRITICAL `position.exit_not_closed`. After an earlier day than the expiry day the stop rules are judged anew when the next session opens, before a protective sell is placed | T-FSM-297 |
| CLEARING, RUNG0, RUNG1, RUNG2, RUNG3, MKT, ROUND_PAUSE, HELD, OWNER_ORDER or ENDED | Position flat, and no sell can still fill | DONE | T-FSM-075 |
| any | Engine restart | OWNER_ORDER when a limit exit of the owner's own (`OWNER_LIMIT_EXIT`, 13 §2) can still fill; a stop exit that was decided before that order stands on, as long as it is still breached. Otherwise —: nothing of the ladder is restored. As soon as the venue is SYNCING, and before a protective sell is placed, the stop rules and the liquidation window are judged again. A flatten of the owner that was accepted and is not finished is taken up again in the same session of the contract, once every order was looked up: also over a limit exit that was ordered before it, and not when one that was ordered after it is found working. In a later session it is dropped with CRITICAL `position.exit_not_closed`. A limit exit that still waited for its creation is dropped with the same alert (13 §5c) | T-FSM-298 |

**The one try (ADR-0056).** When the re-check refuses an order of the exit for the sell bound or for `SELL_OVERLAP`, the exit has one
try without a pause: at once when the bound leaves room (T-FSM-370), otherwise as soon as there is room and the contract is no longer
set apart (T-FSM-280, 281). Both reasons share it, and only a released order gives a new one; a wait in HELD does not. The next refusal
waits for `ladder.round_pause_ms` (T-FSM-308), also when its cause ends earlier. An order that the excess rule withdraws before its
release counts as refused for `SELL_OVERLAP`; T-FSM-301 is for a released order only. A new round alone gives no new try when nothing has
left since the refusals. The owner's own order has no try and uses none: a refused one is an end like any other (T-FSM-292, 293; ADR-0057).

Events that change no step (ADR-0041):

| State | Event | Why nothing changes |
|---|---|---|
| RUNG0, RUNG1, RUNG2, RUNG3, MKT or ROUND_PAUSE; or CLEARING or HELD when their next step is not OWNER_ORDER | A stop exit or the liquidation window is decided | An exit runs already |
| ENDED | A stop exit is decided | A permanent rejection ended the rounds. Only the liquidation window, once, or the owner starts it again |
| RUNG0, RUNG1, RUNG2, RUNG3 or MKT; or CLEARING or HELD when their next step is not OWNER_ORDER | The owner orders an exit through the ladder | It runs already; the command is answered as accepted |
| any | A partial fill, an execution at the broker that the engine did not cause, or a further entry fill, that leaves quantity, and no row above names it | The quantity is read when the next step's order is written. In OWNER_ORDER no next order follows, and T-FSM-317 judges the quantity |
| any | A sell the engine did not send appears or ends, and the sells stay within the long | It only takes room (13 §1). The next order is written for the room of that moment, and an exit HELD for want of room goes on when there is some |
| any | A sell of the allocation comes back after its end (T-FSM-312, T-FSM-367), or such a sell ends again | The engine cancels it at once (§Order) and it is no order of a step. The excess rule judges it together with the order of the step, and the next step clears it |
| OWNER_ORDER; or CLEARING or HELD when their next step is OWNER_ORDER | A stop exit that stood before the owner gave the order is judged again, and it is still breached | It is the same decision, and the owner's newer one has replaced its rounds (13 §5c) |
| any | A cancel or a reprice is withdrawn before release | The order works on (§Order). CLEARING decides its cancel again, through `emergency.log` only when a durable record was missing (10 §2); a rung goes on with its next second |
| ROUND_PAUSE, HELD, ENDED or OWNER_ORDER | The venue connection is lost | Nothing is being sent. The next step finds the venue DOWN and is HELD |
| CLEARING or HELD | A sell ends in any way, the market order included, and no row above names the end | It can no longer fill, which is what the state waits for |
| ROUND_PAUSE, HELD, ENDED or OWNER_ORDER | The excess rule ends a sell | No step's order of the ladder rests. The owner's own order ends through the row for its end |
| HELD | Any event of an order that does not end the cause it is held for | It waits for that cause, with its alert |
| HELD | A record that was waited for does not become durable | The command is withdrawn. Nothing is sent from HELD, and the next step asks for a record of its own |
| ROUND_PAUSE or ENDED | A late report about an order of the ladder that does not show it working | The order is terminal with evidence already |
| OWNER_ORDER; or CLEARING or HELD when their next step is OWNER_ORDER | The owner sends a second exit order of the owner's own | The command is refused with `SELL_WOULD_EXCEED_LONG`: the first one is for the whole quantity. The owner changes its price or cancels it. While it still waits there is no order to cancel; USER_MANAGED withdraws it |
| CLEARING or HELD when their next step is OWNER_ORDER | The owner changes the price (`orders.modify`) while the owner's order still waits | Once an order of the owner's own has existed, the newest price is the one that is sent. Before that there is no order to name, and the command is refused with `UNKNOWN_ID` |
| CLEARING, HELD or OWNER_ORDER | The owner acknowledges an UNKNOWN order | It can still fill (§Order), so the wait goes on with its alert |
| — or DONE | Any event that no row above names | No exit runs. The order, protection and trade machines take the event |

**A rung has a number (ADR-0056).** The rungs are RUNG0 and as many reprices after it as `ladder.reprices` says (18), from 0
to 10. A row that speaks of a step from one rung to the next holds for every such step, and where the tables of this
file say RUNG3 after which the market order comes, read "the last rung"; with a setting of 0 that is RUNG0. The name `RUNG3`
in `step` (19 §4) and in the records means only the third reprice or a later one.

**Held is not silent (ADR-0041).** Each HELD, each pause, ENDED and an owner's order over a stop that stood
before it raise CRITICAL at once. It is repeated every 60 s until it is acknowledged or its cause has
ended (17 §3), the pace of the other open CRITICAL alerts of this file (T-FSM-129).

### Venue connection (venue adapter, per venue)

| From | Event | To | Test |
|---|---|---|---|
| DISCONNECTED | Connect command or auto-reconnect | CONNECTING | T-FSM-076 |
| CONNECTING | Session established and authenticated | AUTHENTICATED | T-FSM-077 |
| CONNECTING | Auth failure | DISCONNECTED, and the record says that the sign-in was refused; the alert `venue.disconnected` says so too (17 §3, ADR-0058) | T-FSM-078 |
| AUTHENTICATED | Begin order, position and execution sync; the first questions are for the list of all working orders and for the positions | SYNCING (protection allowed, with the limit of "The first list after a start or a reconnect", below, ADR-0056) | T-FSM-079 |
| SYNCING | Reconciliation complete, the answer about the executions included (ADR-0057) | PROTECTION_SWEEP | T-FSM-080 |
| PROTECTION_SWEEP | Every ExposureKey COVERED or reported | READY (entries allowed) | T-FSM-081 |
| READY | Heartbeat late or partial outage | DEGRADED (entries blocked) | T-FSM-082 |
| READY or DEGRADED | Connection lost (the IB Gateway socket; the tastytrade session or account streamer) | DOWN → reconnect backoff 1 s, 2 s, 4 s … 30 s | T-FSM-083 |
| DEGRADED | Heartbeat restored, and no loss of the link was reported or seen since READY | READY. Nothing was missed on a link that stood, so no list is waited for (ADR-0056) | T-FSM-084 |
| DEGRADED | The venue reports or shows that its link is back after a loss | The list of all working orders, the positions and the executions are asked for at once; READY once all three are here (ADR-0057). Until then it stays DEGRADED, with the limit of "The first list after a start or a reconnect" (below, ADR-0056) | T-FSM-368 |

**The first list after a start or a reconnect (ADR-0056).** After a start, and after a lost link that comes
back, nobody knows what the owner has done at the broker in between. The list of all working orders says what still rests there, and
only the position says what was sold. A new sell without both could sell more than is held. So both are asked for at once, and again
every `venue.{venue}.ack_timeout_ms` while an answer is missing and the connection stands. An answer to a question from before the
return does not count, nor does one that ends early. Nor does a position that the venue sends unasked: here only the answer to a
question asked since the return names the position. An unasked one can still begin or lower the limit of 13 §1. A return is every return from a loss that was reported or seen, also when only
the venue's own link was gone (T-FSM-368). A heartbeat that was only late is no loss; when the adapter cannot tell, it is one.
- **Protection** places no new sell and asks for no more contracts until both are here (T-FSM-045). The engine's own working sells
  stay and still count as cover.
- **An exit** waits for the position in every case, and for the list at most `venue.{venue}.ack_timeout_ms` from the first question.
  So it goes as soon as both are here, or after that time with the position alone; the record of the order then says that the list was
  missing (`OrderCreated`, 10 §2, ADR-0057). A further return does not start this time anew, but the position must be named since the last one. While the exit waits, it
  is HELD with `VENUE_NOT_READY` (T-FSM-280, 281) and cancels no sell of the engine: this wait is judged before any cancel of CLEARING.
- **While the position is missing,** CRITICAL `position.exit_not_closed` says that the broker has not said what is held, and that the
  owner can flatten. A flatten that the owner has confirmed knowing this (13 §5c) waits for neither.
- **The room** is that of 13 §1 in every case. A list that comes later and shows a sell of the owner is judged by the excess rule.
- **What does not wait:** a sell of the engine that takes the place of one that has ended since the last return, for no more
  contracts than the venue has shown as still open, in that answer or in any later word about the order, whichever is fewer, less what
  has filled since, and never more than the engine counts; a cancel wanted for another reason; a change to fewer; a buy that closes a short.
- **Ended since the last return (ADR-0057)** means that the venue has shown the order still working in answer to a question asked since the
  last return, and that its end came after that. An end that is only heard after the return can be older: the owner may have cancelled the
  order in between and sold the contracts. That the engine has asked for the cancel again, or the venue's own time of the end, does not
  settle it. Then the new sell waits like every other: an exit as above, a protective sell for both. A position named since the last
  return is enough and is not asked for again for this.
- **The executions (ADR-0057)** are asked for at every return and every start, from the beginning of the earliest time that no complete
  answer has covered yet, after a start for at least a whole day back, and again every `venue.{venue}.ack_timeout_ms` until a complete
  answer is here. An answer to a narrower question, about one order, does not settle it. No sell waits for it; READY does. Where the venue
  keeps less (31, T-CONF-010), the answer is complete for what it keeps, and the log names the time that nobody can check. A difference
  in the position is found all the same.

The venue state DEGRADED is not the platform safety state of the same name: a venue that is not
READY blocks entries on that venue only, which is the safety state DEGRADED with venue scope
(16 §7).

### Feed quality (MarketHub, per instrument)

| From | Event | To | Test |
|---|---|---|---|
| — | Subscription started | WARMING | T-FSM-085 |
| WARMING | First valid quote and chain snapshot | LIVE | T-FSM-086 |
| WARMING, LIVE or RECOVERING | No data > 15 s (unchanged-but-live keepalive counts as data) | STALE + re-subscribe + alert `marketdata.stale` (ADR-0060) | T-FSM-087 |
| STALE | No data > 60 s | DOWN; the alert `marketdata.stale` stays open (ADR-0060) | T-FSM-088 |
| STALE or DOWN | Data resumes | RECOVERING | T-FSM-089 |
| RECOVERING | 3 consecutive valid updates; for a feed that was never LIVE also the first valid quote and the chain snapshot | LIVE + alert `marketdata.recovered` | T-FSM-090 |
| any | The market thread has ended, or its heartbeat is older than `market.feed_down_s` (04 §7a, ADR-0053) | DOWN, every instrument at once + alert `marketdata.stale` | T-FSM-363 |

When the market thread runs again, each feed starts from DOWN, and only fresh data makes it LIVE (ADR-0053).

### Quote qualification (MarketHub, per contract)

A quote is execution-qualified only when each side carries its own fresh evidence
(REQ-MD-014, REQ-MD-015, review H01).

| From | Event / guard | To | Test |
|---|---|---|---|
| — | Contract subscribed | UNQUALIFIED(`WARMING`) | T-FSM-155 |
| UNQUALIFIED | Bid and ask present, bid ≤ ask, sizes > 0, each side's source age ≤ `md.exec_quote_max_age_ms` (or unchanged with feed liveness confirmed for this subscription), feed epoch current | QUALIFIED | T-FSM-156 |
| QUALIFIED | Any condition above fails | UNQUALIFIED(reason: `SIDE_MISSING`, `CROSSED`, `ZERO_SIZE`, `SIDE_STALE:bid|ask`, `EPOCH_CHANGED`, `UNCONFIRMED`) | T-FSM-157 |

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
| — | Process start, and the instance lock is taken | BOOTING | T-FSM-091 |
| — | Process start by a Restart, and the instance lock is still held by the process that ends | Not started yet: the new process waits and tries again, for at most 30 s. It does not ask the old process to raise its window | T-FSM-325 |
| — | That wait has lasted 30 s, and the lock is still held | The new process says that Intellect did not start again, because another Intellect is open on this data. It cannot know whether that is the old one, which hangs, or one that the owner opened by hand (ADR-0056). So the text says what to do in both cases (25 §7). Then it ends and has touched nothing | T-FSM-326 |
| BOOTING | DB and journal integrity pass | REPLAYING | T-FSM-092 |
| BOOTING | Any live account is linked | live Auto Dry Run ON and live manual route SIM, journaled `ModeChanged(START_SAFE)`; transition continues | T-FSM-170 |
| READY (live, Dry Run ON) | Owner issues Go Live: re-authenticated, typed confirmation names each live account | live Auto Dry Run OFF for this session, journaled `ModeChanged(GO_LIVE)` | T-FSM-171 |
| READY (live, Go Live active) | Engine restart | back to START_SAFE (live Dry Run ON) at BOOTING | T-FSM-172 |
| BOOTING | Integrity fails, or a record of start-up step 1 cannot be committed (04 §6) | HALTED | T-FSM-093 |
| REPLAYING | After a start: journal replayed, shield state restored | RECONCILING | T-FSM-094 |
| RECONCILING | All linked venues past SYNCING, the boot readiness gate passes and no HALTED latch is held | READY, or EXIT_ONLY when the kill switch is engaged | T-FSM-095 |
| REPLAYING, RECONCILING, READY or EXIT_ONLY | HALT-tier invariant fires (REQ-A-022); a journal commit that hangs is one (20) | HALTED: latched and journaled, or written to `emergency.log` when the journal cannot commit; new exposure refused; protection and exits continue (16 §7) | T-FSM-096 |
| HALTED | Owner issues Resume: re-authenticated, every HALT condition is healthy, start-up has finished, and no journal commit has failed or hung since the engine started or since the last Resume and `emergency.log` holds no record; journaled `ModeChanged(RESUME)` | RECONCILING while the platform has not been READY or EXIT_ONLY since the start, so that the boot readiness gate is still judged there; otherwise READY, or EXIT_ONLY when the kill switch is engaged | T-FSM-097 |
| HALTED | Owner issues Resume in the same way after a finished start-up, and a journal commit has failed or hung since the engine started or since the last Resume, or `emergency.log` holds a record; the emergency writer has no answer outstanding | REPLAYING: the records that wait, those of `emergency.log` among them, are committed in the order in which they were made, `ModeChanged(RESUME)` last (10 §2). Until then no command is decided or sent, and the latch holds | T-FSM-299 |
| REPLAYING | After a Resume: those records are committed | RECONCILING: the latch is released; orders, executions and positions are compared with the broker. The reset of `emergency.log` follows and is not waited for | T-FSM-300 |
| HALTED | Owner issues Resume in the same way, and the engine was halted before start-up had finished (04 §6); the emergency writer has no answer outstanding | BOOTING: every step of 04 §6 runs from the first, and every machine of this file treats it as an engine restart. `ModeChanged(RESUME)` is committed as soon as step 1 passes, and only that releases the latch | T-FSM-309 |
| HALTED | Owner issues Resume while a HALT condition is unhealthy, or while the emergency writer has an answer outstanding | HALTED; the command is refused and names the condition | T-FSM-228 |
| HALTED | The HALT condition recovers and no Resume is given | HALTED (the latch holds, REQ-SAF-002) | T-FSM-229 |
| RECONCILING | The start has finished (04 §6) while a HALTED latch is held, from before the restart or because a damaged log was found in step 1 (10 §4, ADR-0056) | HALTED (the latch survives a restart; new exposure waits for Resume) | T-FSM-230 |
| READY | Owner engages kill switch | EXIT_ONLY | T-FSM-098 |
| EXIT_ONLY | Owner releases kill switch | READY | T-FSM-099 |
| BOOTING, REPLAYING, RECONCILING, READY, EXIT_ONLY or HALTED | The planned stop is accepted: Shutdown, Quit or Restart, confirmed where 19 §4 asks for it | SHUTTING_DOWN: the limit of 30 s starts. New exposure is refused with `PLATFORM_STOPPING`. Every entry order that can still fill is cancelled as soon as its state allows, and again after a refusal, after `ladder.rung_interval_ms`, until it is dead. Every other cancel, protection and every exit go on (16 §7). A HALTED latch stays | T-FSM-100 |
| SHUTTING_DOWN | Everything the stop waits for has finished, and the owner has not been asked | SHUTTING_DOWN while the alert for what stays open is tried (17 §3) and the mark of the planned stop is written (10 §2). The process ends once the mark is durable and still the last record; until then decisions go on. After a Restart the shell then starts the whole app again | T-FSM-318 |
| SHUTTING_DOWN | Something the stop waits for is unfinished; and 30 s have passed since the stop began, or only the owner's confirmation of a new position or a larger quantity is missing. The limit is not judged while the alert is tried and the mark is written | SHUTTING_DOWN: the window comes to the front, names what is unfinished, and asks "Quit anyway" or "Keep running" (19 §4). Every exit goes on, also one that is between two rounds or HELD. From now on only the owner's answer ends the stop, and the window says so when everything has finished | T-FSM-319 |
| SHUTTING_DOWN | The owner, once asked, answers "Quit anyway" with a token that still holds (19 §4) | The process ends (after a Restart it starts again). Nothing is cancelled for it: a working order of an exit stays at the broker, and the alert before the end names each position whose exit ran as unprotected (17 §3). The exits go on while that alert is tried. Then nothing more is decided, and nothing is journaled after the mark. The mark is written if the journal or `emergency.log` takes it; if neither does, the process ends without it, and the next start reports an unplanned stop | T-FSM-320 |
| SHUTTING_DOWN | The owner, once asked, answers "Keep running", and a HALTED latch is held | HALTED | T-FSM-321 |
| SHUTTING_DOWN | The owner, once asked, answers "Keep running", no latch is held, and the state and the shields are loaded (04 §6 step 3) | RECONCILING, without a new start: an exit that runs is not interrupted, and the steps of a start that the stop left out follow. A cancelled entry order stays cancelled and is not placed again. Dry Run, the manual route and the kill switch are as they were | T-FSM-322 |
| SHUTTING_DOWN | The owner, once asked, answers "Keep running", no latch is held, and the state or the shields are not loaded | BOOTING: every step of 04 §6 runs from the first | T-FSM-323 |
| SHUTTING_DOWN | HALT-tier invariant fires, a journal commit that fails or hangs among them | SHUTTING_DOWN: the latch is set and stored as in every other mode, and the safety state is HALTED. The stop goes on. A halt that is new counts as unfinished, and so does a mark that did not become durable | T-FSM-324 |

**What the planned stop waits for (ADR-0044).** Shutdown, Quit and the first half of a Restart are this one
sequence. The limit of 30 s decides only when the owner is asked, never what is given up. The stop has
finished when all of this holds, and it is judged again after every event:

- every entry order, a manual, a spread and a simulated one too, has ended with evidence;
- no order is CREATED, SUBMITTING, CANCEL_PENDING, REPLACE_PENDING, UNKNOWN,
  UNKNOWN_OWNER_ACKNOWLEDGED or in LATE_FILL_WATCH;
- every open position is COVERED, or an exit order of the owner's own rests for it (OWNER_ORDER), or it
  only waits for settlement, or its policy asks for no protection;
- the confirmed list held every open position, with at least the quantity it has now;
- no exit runs: no ladder is in CLEARING, RUNG0, RUNG1, RUNG2, RUNG3, MKT, ROUND_PAUSE or HELD, no
  spread exit that was decided is unfinished, and no leg exposure waits for the owner or for its buyback
  (14 §7);
- every venue in scope (18 §Activation, Flat) is READY or DEGRADED, because otherwise what is open there
  is not known;
- no record waits for its commit, those of the end itself aside, no HALTED latch was set since the stop
  began, and no mark has failed to become durable.

What the confirmed list has already named as unprotected, UNKNOWN, in its late-fill watch or not known is
not waited for: the owner has accepted it. **A position or a larger quantity that the confirmed list did not
hold is unfinished until the owner confirms it.** **Four things are always waited for,** named or not:

- an exit that runs;
- a leg exposure (14 §7);
- protection that is being placed, repaired or replaced, its quick tries included;
- a venue in SYNCING or PROTECTION_SWEEP, because only its comparison shows whether an exit must run.

What rests at the broker and covers a position stays there and works on. The stop of a played session waits
for nothing of the run once it is confirmed, because the clock of the run stands still (33 §5).

A stop that is accepted during a start or a Resume lets the commit at hand finish and begins no further
step of it. The commit of a Resume releases the latch as always, and a venue that is already connected goes
on up to READY.

**The end.** The mark is no part of "finished". Until it is durable, decisions go on: an exit that is decided
while the mark is being written runs, the stop is unfinished again, and a new mark is written at its end.
A run that has not finished step 1 of its start (04 §6) writes no mark and ends without one (10 §2).

**Quit** is the entry of the tray, the entry of the app's own menu and its keyboard shortcut (Cmd+Q). The
shell brings its own menu entry for it, so that no standard entry ends the process past the confirmation.
An end that the shell cannot hold back is an unplanned stop, and the next start reports it: logging out,
shutting the computer down, and Quit in the Dock where the shell cannot catch it. That is also the way out
when no confirmation can be given, because the password is forgotten or the window does not answer, and when
the old process of a Restart does not end: the owner ends the process by the system's own means.

Per-ExposureKey `ENTRY_BLOCKED(reason)` is a SCOPE overlay, not a platform mode.

The safety state (NORMAL, DEGRADED, HALTED) is derived from this machine, the scoped blocks and
the invariants. 16 §7 is the one place that says what each state permits (REQ-SAF-001). Leaving
HALTED has exactly one path, the owner's Resume (T-FSM-097; T-FSM-299 when `emergency.log` holds a
record; T-FSM-309 when the start had not finished); no timer and no recovery ends it.

Events that change no platform mode (ADR-0041, ADR-0044):

| State | Event | Why nothing changes |
|---|---|---|
| HALTED | A further HALT-tier invariant fires | The latch is set already. The cause is added to it with its time, behind the earlier ones, also when it is there already. Where one cause is named, it is the first. The Resume empties the list (ADR-0054) |
| BOOTING, REPLAYING, RECONCILING, HALTED or SHUTTING_DOWN | The kill switch is engaged; or, in any of these but HALTED, released | It is stored (16 §4), and the row that leaves for READY reads it. A release in HALTED is refused (16 §7) |
| any but HALTED and SHUTTING_DOWN | Owner issues Resume | Nothing is latched; the command is refused |
| SHUTTING_DOWN | Owner issues Resume | The command is refused with `PLATFORM_STOPPING`: "Keep running" comes first |
| SHUTTING_DOWN | A second Shutdown, Quit or Restart | It is answered as accepted. The stop that runs goes on with its limit, and it ends as the first command asked: in a quit or in a restart |
| any but SHUTTING_DOWN | Quit while the app is locked and an owner exists (19 §4) | It is no accepted stop yet. The window comes to the front, asks for the password and then for the confirmation; until then everything runs on |
| SHUTTING_DOWN | An event of an order, a position, its protection or its exit: an entry fills while its cancel is pending, a stop exit is decided, a round of the ladder ends | The machine of that order, protection or ladder takes it as in every other mode, so the fill is protected. Whether the stop has finished is then judged again |
| any | A stored latch is read again from `emergency.log`, although the Resume after it is in the journal | It is skipped by its `event_id` (10 §2) |
| REPLAYING after a Resume | A quote, a timer, an owner command for the exit path, or a cancel of the excess rule | It waits until the records are committed. The excess rule is judged at once, with its states and its CRITICAL (T-FSM-158, T-FSM-301), and only its cancels wait. The hang limit bounds the wait: a breach leads back to HALTED, and there the excess rule goes through `emergency.log` |

### Config version (ConfigAuthority, one machine for the configuration; ADR-0038)

A draft is one set of edits across any sections, and a version is one version of the whole
configuration (19 §4). No section has a machine or a version number of its own.

| From | Event | To | Test |
|---|---|---|---|
| — | Draft saved | DRAFT | T-FSM-101 |
| DRAFT | Validation of the whole draft passes (schema, bounds, the settings that depend on each other (18 §Manifest entry format), venue capability) | VALIDATED | T-FSM-102 |
| DRAFT | Validation fails for any value of the draft, or the draft changes nothing. A draft that carries `mode.environment`, `mode.dry_run.paper` or `mode.dry_run.live` fails it: only the mode commands write these fields (REQ-A-005) | REJECTED(reason): no version is made and no value of the draft is applied | T-FSM-103 |
| VALIDATED | Apply: one `ConfigVersionApplied` record for the whole draft, journaled at once whatever the classes of its fields | APPLIED: a new version, the latest. Each field it changes takes effect by its class (the table below). When the commit returns an error the outcome is REJECTED(`HALTED_RESUME_REQUIRED`), not confirmed: the version is not in force until a Resume or the next start finds its record stored (10 §2) | T-FSM-104 |
| APPLIED | Newer version applied | SUPERSEDED | T-FSM-105 |
| SUPERSEDED | Owner rolls back to it | APPLIED as a new version number. Its fields take effect by their class like those of any other version; `mode.environment` and the `mode.dry_run.*` fields stay as they are: the new version takes them from the latest version (19 §4). What a rollback does with a manual route is not written here (18). A rollback whose new version would differ from the latest version in no value, and that brings no scanner or strategy back (12 §9.7, ADR-0057), makes no version and ends REJECTED, as a draft that changes nothing does | T-FSM-106 |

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
| PAUSED | Edit applied, with the same checks and the same need of a preview as any apply: a new immutable version; the active plan is replaced atomically (ADR-0053) | PAUSED (version + 1); nothing starts until the owner resumes | T-FSM-365 |
| ACTIVE | Owner pauses: the active plan is replaced at once, so evaluation stops and a later proposal of that version is refused; open trades continue under the version of their entry (REQ-STU-009) | PAUSED | T-FSM-196 |
| PAUSED | Owner resumes; the definition still validates against the current catalogue | ACTIVE | T-FSM-197 |
| ACTIVE, PAUSED | Owner archives a strategy, or a scanner that no ACTIVE or PAUSED strategy references: new entries stop at once; open trades, working orders, shields and exits finish under the version and ConfigReceipt of their entry (REQ-STU-009) | ARCHIVED | T-FSM-200 |
| DRAFT | Owner archives a draft | ARCHIVED | T-FSM-201 |
| ACTIVE, PAUSED | Owner archives a scanner that an ACTIVE or PAUSED strategy references, judged on the state the engine holds when the command is applied (REQ-STU-008, REQ-STU-012) | unchanged; refused `DEFINITION_REFERENCED` with the list of strategies | T-FSM-231 |
| ARCHIVED | Owner restores with an authenticated command | DRAFT (new version, `cause = RESTORE`; never ACTIVE directly) | T-FSM-205 |
| ARCHIVED | A restart, replay, rollback or import names it as active | unchanged; refused `DEFINITION_ARCHIVED` | T-FSM-206 |
| DRAFT, ACTIVE or PAUSED | Apply refused: invalid, unsupported primitive, subscription capacity (REQ-STU-014), no preview of this exact draft, or a referenced scanner that is ARCHIVED | Unchanged, and the applied version too; refused with the named reason | T-FSM-208 |
| PAUSED, ARCHIVED | A fill arrives on an entry order of a trade that entered under one of its versions (working, cancel-pending, UNKNOWN or late) | unchanged; the fill is booked and protected under the trade's own ConfigReceipt | T-FSM-209 |

"Finishing n open trades" is read from the trades themselves; it is not a state (ADR-0033).

### Receipt (AccountAuthority, per trade)

| From | Event | To | Test |
|---|---|---|---|
| — | Trade reaches FLAT_PENDING_FINAL | PROVISIONAL, revision 0 | T-FSM-107 |
| PROVISIONAL | Fees final or timeout | FINAL, a new row at revision 1; after a timeout the missing fees are estimated and flagged (09 §5) | T-FSM-108 |
| FINAL | Correction | REVISED, the next revision (2 or higher); earlier revisions unchanged | T-FSM-109 |
| PROVISIONAL | Trade returns to OPEN after a late execution (trade cycle, fill after terminal) | VOID (kept for audit, never counted) | T-FSM-142 |

### Wealth plan journey (wealth projector, per plan and environment; derived from postings only)

A display state only. No state of it is an input to a trade: it never sizes, approves, forces or
hurries one (REQ-WM-015). The drift that brings RECONCILING has a block of its own (16 §7).

| From | Event / guard | To | Test |
|---|---|---|---|
| — | Plan selected; OPENING_BALANCE posted in this environment | ON_PLAN (week 1) | T-FSM-173 |
| any | RESET posted | ON_PLAN (week 1) | T-FSM-316 |
| ON_PLAN | Book capital outside the week's band by the plan's rule | AHEAD or BEHIND (gap in dollars) | T-FSM-174 |
| AHEAD or BEHIND | Book capital back inside the band | ON_PLAN | T-FSM-175 |
| any | Book capital falls below the plan's week-1 seed (15 §8.4) | BELOW_SEED with the dollar gap (until book capital is back at or above the seed; the band rule then gives the state) | T-FSM-176 |
| any | `wealth_drift` ≠ 0, on a rebuild or while running (15 §7, 20) | RECONCILING: shown until explained, CRITICAL `wealth.capital.discrepancy.v1`; automated entries on this plan in this environment are blocked with `PLAN_CAPITAL_UNKNOWN` while the drift stands (16 §7) | T-FSM-177 |
| RECONCILING | Drift explained by a posted REPAIR and rebuild equals live | previous state | T-FSM-178 |
| any (not final week) | A posting takes book capital to the EndWeek figure of the week in use, the opening and a RESET included (15 §2) | ON_PLAN (week n+1); the row applies again for each further week the same posting reaches | T-FSM-179 |
| any (final week) | A posting takes book capital to the EndWeek figure of the final week | COMPLETE (completion report issued); the row of the final week stays in use | T-FSM-180 |

No row moves the week in use back except a RESET: a loss, a withdrawal or a correction can change the
state and never the week. Nothing in this table happens on a date.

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
| HEALTH_CHECK or MIGRATE | Fail | ROLLED_BACK (previous binary + backup restored, the backup never over newer records: 10 §10, ADR-0054) | T-FSM-124 |

### Update by hand (start of the engine, ADR-0045)

A build that a person installed finds what an earlier one left (25 §5). Everything here comes after the
lock and the integrity check of 04 §6, and before `emergency.log` is replayed, any record is journaled or
any venue connects. All migrations of one start are one transaction, so `intellect.db` is always either the
file the earlier build left or the migrated one. While this build's version is not journaled, an integrity
check that fails in 04 §6 is a failure of this table: of COPYING when the schema is older, of CHECKING when
it is this build's. Three cases are read before that check (ADR-0053). A file of a newer schema is refused without it,
because this build cannot judge a file that it does not know. A file without any table counts as no file: a
first start that ended early leaves one. And a file that cannot be read at a start, so that not even its schema is known, is the
damaged database of 25 §7, also after an update.

| From | Event | To | Test |
|---|---|---|---|
| — | There is no `intellect.db`, or it is empty, with no copy or backup of one in `backups/` and no log of it that holds something; or it holds this build's schema and this build's version is journaled in it | Normal start (04 §6) | T-FSM-330 |
| — | There is no `intellect.db`, or it is empty, but something shows that there was one: a copy or a backup in `backups/` (ADR-0053), or a log of SQLite beside it that holds something ("A log without its database", below; ADR-0056) | REFUSED: nothing is written, no engine starts, the screen names the newest copy and the log (25 §7) | T-FSM-364 |
| — | It holds this build's schema, and this build's version is not journaled: the build needed no migration, or an earlier start ended half way. The version of a build is its version number and its commit; a build without a known commit is checked at every start (ADR-0052) | CHECKING | T-FSM-339 |
| — | The schema is older | COPYING | T-FSM-331 |
| — | The schema is newer | REFUSED: nothing is written, no engine starts, the screen names the build that is needed (10 §10) | T-FSM-332 |
| COPYING | The copy is written, synced and passes its check (10 §5) | MIGRATING | T-FSM-333 |
| COPYING or MIGRATING | The copy fails, or the transaction fails | NOT_UPDATED: `intellect.db` is as it was, no engine starts, and the screen says what 25 §5 says | T-FSM-334 |
| MIGRATING | The transaction of all migrations is committed | CHECKING | T-FSM-335 |
| CHECKING | The integrity check passes, the journal is read to its end, every projection equals its rebuild, and a trial shows that the stored settings can be brought over to this build (18, ADR-0047) | Normal start: the rest of 04 §6 step 1 follows in its order: `emergency.log`, the finding of an unplanned stop, this build's version, the configuration version with the cause `UPDATE`, the waiting values. A broker that is down is no failure | T-FSM-336 |
| CHECKING | The check fails | NOT_UPDATED once the copy is back in the place of `intellect.db` (10 §10), or at once when no migration ran since the last journaled version | T-FSM-337 |
| CHECKING | The check fails, and the copy cannot be put back, for example because the disk is full, or must not be, by the rule of 10 §10 (ADR-0053) | NOT_PUT_BACK: the copy stays where it is, no engine starts, and the screen says what 25 §5 says for it | T-FSM-360 |
| any | The process ends | The next start begins this table again. After a committed migration it finds this build's schema without its version, and so goes to CHECKING; the copy is still there (10 §5) | T-FSM-338 |

**A log without its database (ADR-0056).** SQLite keeps the newest records in `intellect.db-wal` until it moves them into
the database, and in `intellect.db-journal` what it needs to take a transaction back. When it opens a missing or an empty
database, it deletes both. So Intellect looks at them before SQLite opens anything:
- A log in which there is anything is a reason to refuse. So is one that cannot be looked at. Every file stays as it is.
- One case is no reason: a `-journal` which says that the database had no page before. A first start that ended early leaves
  it, and nothing is lost with it.
- The log of a database that is there and not empty is read together with it, as always (10 §4).
- A database file of no more than one byte is empty, because SQLite takes it for empty.
- A name that leads to a file elsewhere is followed, and the logs are looked for beside that file. A name that leads
  nowhere is a database that is missing, and never a first start.

**The rows of the definitions are corrected first (ADR-0056).** The check compares every projection with its rebuild. The
table `definitions` has a rule of its own: the journal wins, a wrong row is corrected, and the owner reads it (10 §3b). In
CHECKING this rule runs before the comparison. So a wrong row there does not keep a new build from starting, and any other
difference still does.

The screen of NOT_UPDATED names the cause. It says to free disk space and open the app again only when the disk was the
cause (ADR-0056); in every case it says how to install the earlier build.

### Spread plan (AccountAuthority, per spread)

| From | Event / guard | To | Test |
|---|---|---|---|
| — | Spread approved by the RiskAuthority (the owner's quantity is checked against the rails and never resized) and the venue is certified for the combo structure (31) | PLANNED | T-FSM-125 |
| — | Venue not certified for the combo structure | refused `COMBO_UNSUPPORTED` (no legging) | T-FSM-126 |
| PLANNED | Combo order written | COMBO_WORKING | T-FSM-127 |
| COMBO_WORKING | All legs filled in ratio | OPEN | T-FSM-128 |
| COMBO_WORKING or OPEN | Leg quantities diverge | LEG_EXPOSURE_ALERT: combo remainder cancelled at once, spread entries blocked on the account, CRITICAL alert repeated every 60 s until acknowledged | T-FSM-129 |
| LEG_EXPOSURE_ALERT | Owner chooses close combo, close exposed leg or hold | EXITING, or HELD_BY_OWNER (audited) | T-FSM-152 |
| LEG_EXPOSURE_ALERT | No owner answer within `spread.leg_exposure_owner_window_s`, auto-buyback authorized for the venue and account (14 §7), a short leg is uncovered, no buyback of that leg has ended without closing it in this session, and every pre-order check in 14 §7 passes | LEG_MITIGATING: buy back that leg through the stop ladder, re-checking before each rung (risk-reducing only; never opens or sells a leg) | T-FSM-153 |
| LEG_MITIGATING | The ladder of the buyback has ended with the short leg open: ENDED on a permanent rejection, or DONE because the contract's session closed; or the owner cancelled an order of it | LEG_EXPOSURE_ALERT: CRITICAL `spread.leg_exposure` as at its start, saying that no further buyback starts by itself; the owner decides | T-FSM-310 |
| LEG_EXPOSURE_ALERT or LEG_MITIGATING | A fresh broker position shows the short leg already flat | Alert resolved, no order sent | T-FSM-163 |
| LEG_MITIGATING | Every uncovered short leg is flat at the broker | RESIDUAL_LONG (remaining long legs held, loss limited to premium paid; owner decides) | T-FSM-154 |
| OPEN | Take-profit, stop-loss, EOD, gamma or breach shield | EXITING | T-FSM-130 |
| EXITING | Close price outside 0 … width + tolerance | EXITING + `INVALID_SPREAD_CLOSE_PRICE` | T-FSM-131 |
| EXITING | All legs flat at broker | FLAT_PENDING_FINAL | T-FSM-132 |
| FLAT_PENDING_FINAL | Fees final | CLOSED_FINAL | T-FSM-133 |

## Retired test IDs

These IDs belonged to rows that the accepted decisions removed. They are never used again. T-FSM-144
and T-FSM-234 name no row in any frozen text, and they stay unused.

| Retired ID | Row it tested | Removed by |
|---|---|---|
| T-FSM-050 | One protective order works for more than required | ADR-0041: the excess rule (T-FSM-158) covers every sell above the long; the state OVER is gone |
| T-FSM-051 | The excess of that order is gone | ADR-0041: T-FSM-159 |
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

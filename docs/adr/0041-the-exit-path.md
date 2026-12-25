# ADR-0041 — The exit path

> **Amended by ADR-0044 on 2026-12-24**: the mark of the planned stop joins the records that `emergency.log` admits; T-FSM-097 and T-FSM-230 change. The owner renewed the freeze with that record the same day (D-66). Where the two differ, the later record wins.
> **Amended by ADR-0046 on 2026-12-24**: two of the ladder settings it added take effect with the next trade. The owner renewed the freeze with that record the same day (D-66). Where the two differ, the later record wins.

**Status:** Accepted — owner decision D-50 (2026-12-24) for the rows CR-37, CR-38, CR-44 and CR-91
of `docs/proposals/2026-12-24-v1-comparison-register.md`, and owner decision D-46 (2026-12-23) for
the findings RV-09, RV-10, RV-11 and RV-17 of `docs/proposals/2026-12-23-m0-review-findings.md`.
**The owner renewed the freeze with this record on 2026-12-24** (decision D-61).
**Review:** three independent reviews on 2026-12-24. The first two said no. The first found four blockers, six
majors and sixteen minors; the second, on the corrected text, three blockers, nine majors and ten
minors. After the second these things were changed: the owner's cancel of a sell has a rule; a flatten
that is newer than a limit exit survives a restart; an order that works after its end counts again; the
newer decision wins between the owner's limit exit and a stop (P3 is turned round); a sell the engine did
not send makes an exit smaller and no longer holds it; the records of a failed commit wait for the
Resume; and the points left open for the build are settled. The third read the text joined with ADR-0040
and ADR-0042 and said yes after four corrections: the owner's own order that ends under "You manage"
(T-FSM-293, 302); the owner's commands on a failed commit (10 §2, P37); the owner's cancel in a buyback
(T-FSM-310, P38); and the state of an order whose watch has ended (T-FSM-162). They and its smaller points
are written in its words. After that the author's repeated search found one case more, with nothing that
protects a contract and no word to the owner, and the reader two further ways to it: an entry that fills
again under "You manage", after the position had been closed. T-FSM-302 and T-FSM-135 now
tell the owner; the words of the first are the architect's, those of the second the reader's. A further
repeat found two cases without a way on, both while the position is flat and its entry still works: the
owner changes the policy, and the ladder's or the owner's order has filled while an older sell can still fill.
T-FSM-292, 293 and 296 and one entry of the events that change nothing now name them, in the
architect's words. The reader read those too and gave the words for three more places: a takeover before the
entry has filled now alerts, T-FSM-286 asks for quantity left, and T-FSM-135 names a running exit. The next
repeat found two cases that need a failed commit or a restart: after a Resume only the cancels of the
excess rule wait, no longer the rule, and a flatten is finished only when no sell can still fill. Because
each repeat had found a rare case, 13 §6 now has a net that reads facts and no state (P39); the reader drew its limits.
A last independent reading found no way to sell twice and no alert that stays open for ever, but one more position
without cover and without word: under a policy without stops the owner's limit exit can be smaller than the position.
T-FSM-317 names it now, and four wordings were corrected with it. An earlier
draft of the four rows had failed its review with five blockers (ADR-0040); this record is a new design,
not a repair of that draft.
**Changes the wording of ten requirements:** REQ-A-013, REQ-A-026, REQ-ACC-013, REQ-PRT-002, REQ-PRT-004,
REQ-PRT-011, REQ-PRT-015, REQ-PRT-018, REQ-ALR-001 and REQ-TEST-002. None is added and none is retired.
**Amends:** ADR-0011, ADR-0012, ADR-0030, ADR-0031, ADR-0035, ADR-0037 (its section B, for the four
rows) and ADR-0040 (its section B, for the same rows).
**Keeps unchanged:** the levels of every shield, the four rungs and their second, the single-sell rule,
the four HALT invariants, every size and every risk figure.

## Context
The exit path is how a losing position is sold. In the frozen text it had holes, and they touch each
other:

- The stop ladder ended at a market order. Nothing said what follows when that order is rejected or
  stays unfilled (CR-37).
- A rejected protective sell was tried three times in about two seconds, then never again (CR-38).
- An exit could start only from COVERED (RV-10), and the order table had no row for several events
  that do happen (RV-09).
- No sentence said when an SPX long is sold on its last day (CR-44).
- A journal commit that hangs stopped every order without halting anything (CR-91). The check of the
  engine's heartbeat ran on the thread it watches (RV-17). A Resume after a journal failure went
  straight to READY while records still waited in `emergency.log` (RV-11).

They are written as one design, because each repair alone opens another hole. Six rules bind every
row of it:

1. The sells that can still fill are never more than the long.
2. A long always has a next step, or the owner has been told by CRITICAL what to do.
3. The record is durable before the effect.
4. The AccountAuthority on the trading core decides, and nobody else.
5. Nothing is sent outside the contract's session. Nothing is sold that the lane holds to settlement
   or that the owner manages.
6. The tables of 08 are complete for the machines this record touches.

## Decision

### A. Applied with this record

The text of this section binds once the owner renews the freeze.

#### The design in short

1. **A sell counts from its creation to its evidence.** Created, cancel pending, unknown, or resolved
   off-platform under watch: it can still fill, so it counts. It is dead only when the venue says so
   and every execution it names is in the ledger. That evidence can still be wrong: an order that works
   after its end counts again at once and is cancelled.
2. **Clear first.** Before every order of an exit, each sell the engine sent for its trade that can still
   fill is cancelled and confirmed dead. The one exception is a reprice in place of the ladder's own
   order. Protection and the ladder run per allocation; the ExposureKey is the outer bound. A sell the
   engine did not send takes its quantity out of the room: the exit goes out smaller, and waits only when
   no room is left.
3. **Held, not silent.** An exit that cannot go on is HELD with a named cause and CRITICAL. A refusal is
   tried again only after a pause. No state comes back to itself in silence.
   **One excess rule.** In every state, when the sells that can still fill are above the long, zero
   included, the engine cancels its own at once and follows them until they are dead. It never cancels a
   sell it did not send.
4. **Rounds.** A round that does not close the position is followed by a pause and another round, until
   the position is flat, the session closes, the venue refuses for good, or the owner takes over.
5. **A rejected protective sell** is retried quickly, then slowly, or not at all, by the class of its
   code.
6. **An exit starts from every protection state.**
7. **The newer decision wins.** The owner's own limit order replaces the rounds when the venue accepts it;
   if it fails, the engine goes on. A stop or a flatten that is decided after that order cancels it and
   runs the ladder. A flatten that is not finished is taken up again after a restart in the same session,
   unless a limit exit ordered after it works.
   **The owner's cancel of a sell the engine placed** is the command "You manage": nothing new is placed,
   and CRITICAL says that nothing protects the position.
8. **The liquidation window** is a reason to exit like a stop, for SPY, QQQ and SPXW. While it is open, an
   entry that it would sell at once is refused.
9. **The trading core releases or withdraws a command, once.** A withdrawn create is NOT_SENT. A
   withdrawn cancel or change leaves its order live.
10. **A hang is a failure.** A watchdog sees it, the platform halts, and exits go through
    `emergency.log`, written by a thread of its own.

#### The rows, with the authority and the record of each

| Row or finding | The rule, in short | Who decides | Journal record |
|---|---|---|---|
| CR-37 | Rounds after the market order, on terminal evidence only | AccountAuthority | The order events as frozen; the ladder's steps are not persisted (07 §6) |
| CR-38 | A rejection has a class; slow retry or none | AccountAuthority; the adapter reports the class | `OrderRejected` carries the class |
| CR-44 | The window sells SPY, QQQ and SPXW longs with automatic close; the owner's own positions get an alert | AccountAuthority | The exit decision with reason `LIQUIDATION_WINDOW` |
| CR-91, RV-17 | A hang halts; one watchdog on its own thread | The watchdog reports it; the core decides | `ModeChanged`, or the latch in `emergency.log`; `OrderNotSent` for each withdrawn create |
| RV-09 | The missing order rows | AccountAuthority | The order events |
| RV-10 | An exit from every protection state | AccountAuthority | As frozen |
| RV-11 | Resume through REPLAYING and RECONCILING; after a start that did not finish, through BOOTING and every step of 04 §6 | The owner commands it; the ModeController carries it out | `ModeChanged(RESUME)`, last; after an unfinished start as soon as the storage is open |
| The owner's cancel of an engine sell (second review) | It is USER_MANAGED with TRG off; an exit that runs ends | The owner commands it; the AccountAuthority carries it out | The record of the cancel carries the policy too, so one record says both (10 §2) |
| A sale at the broker, two trades open (second review) | `positions.assign_execution` names the execution and the trade | The owner | `AllocationChanged` |

#### The requirements whose words change

The owner confirms each by name when renewing the freeze.

**REQ-A-013 (CR-91).** Old words:

> WHEN the AccountAuthority places, cancels or replaces an order, it SHALL write no byte to the venue until the journal record of that mutation has completed a durable flush (`seq ≤ durable_seq`, ADR-0011), SHALL carry in that record every native identity the venue needs (REQ-A-028), and SHALL NOT re-send any order after a restart.

New words:

> WHEN the AccountAuthority places, cancels or replaces an order, it SHALL write no byte to the venue until the journal record of that mutation has completed a durable flush (`seq ≤ durable_seq`, ADR-0011) or, only while the journal cannot commit and only for the commands 10 §2 lists, until that record is synced in `emergency.log`; it SHALL carry in that record every native identity the venue needs (REQ-A-028), SHALL release each command at most once, SHALL never release a command it has withdrawn, whatever becomes durable later, and SHALL NOT re-send any order after a restart.

**REQ-A-026 (point P27).** Old words:

> An UNKNOWN order SHALL stay UNKNOWN, keep its risk reservation and count as able to fill until the venue returns working, filled or terminal evidence, or the venue's certified authoritative lookup and execution history prove it was never accepted; the system SHALL NOT abandon an order because queries found nothing within a time limit; an owner action SHALL only acknowledge the risk or record an off-platform resolution after re-authentication, and an off-platform resolution SHALL keep the ExposureKey quarantined and the worst-case risk reserved in a late-fill watch until the venue's certified lookup reports the order itself CANCELLED, REJECTED or EXPIRED with all its executions in the ledger, or the contract has expired with every lot's outcome reported and a matching position observed after the settlement-report window; an execution history without fills SHALL NOT end a watch, and an execution for the order SHALL be applied and protected whenever it arrives.

New words:

> An UNKNOWN order SHALL stay UNKNOWN, keep its risk reservation and count as able to fill until the venue returns working, filled or terminal evidence, or the venue's certified authoritative lookup and execution history prove it was never accepted; the system SHALL NOT abandon an order because queries found nothing within a time limit; an owner action SHALL only acknowledge the risk or record an off-platform resolution after re-authentication, and an off-platform resolution SHALL keep the ExposureKey quarantined and the worst-case risk reserved in a late-fill watch until the venue's certified lookup reports the order itself FILLED, CANCELLED, REJECTED or EXPIRED with all its executions in the ledger, or the contract has expired with every lot's outcome reported and a matching position observed after the settlement-report window; an execution history without fills SHALL NOT end a watch, and an execution for the order SHALL be applied and protected whenever it arrives.

**REQ-ACC-013 (CR-44).** Old words:

> Expiry, exercise, assignment and cash settlement SHALL be recorded only from broker-reported events with their own ledger postings; a trade holding a contract at its expiry SHALL stay in EXPIRY_PENDING_SETTLEMENT until every open lot's outcome is reported, a delivered stock position SHALL be imported as EXTERNAL/UNRESOLVED with a CRITICAL alert, and system-managed positions on physically settled classes SHALL be exited inside the configured liquidation window before the contract's calendar close.

New words:

> Expiry, exercise, assignment and cash settlement SHALL be recorded only from broker-reported events with their own ledger postings; a trade holding a contract at its expiry SHALL stay in EXPIRY_PENDING_SETTLEMENT until every open lot's outcome is reported, a delivered stock position SHALL be imported as EXTERNAL/UNRESOLVED with a CRITICAL alert; every single-leg long with automatic close (13 §6), on a physically settled or a cash-settled class, SHALL be exited inside the configured liquidation window before the contract's calendar close, whether it is held when the window opens or comes into it later, except a long on a cash-settled class whose lane holds to settlement, and except while a limit exit rests that the owner ordered after the window had opened, while the exit waits for a named cause, or after a permanent rejection inside the window, each with the CRITICAL alert `position.exit_not_closed` (13 §5 to §5d); and a position the owner manages SHALL NOT be sold by the window, and the owner SHALL be told so by a CRITICAL alert and on the screen.

**REQ-PRT-002 (RV-10; settled after the second review).** Old words:

> Each open long ExposureKey SHALL have exactly one live protective sell; a partially filled protective sell SHALL count as live coverage for its remaining quantity.

New words:

> Each open long allocation whose policy asks for protection (13 §6) SHALL have exactly one live protective sell, except while 13 §1, §3, §3a or §5 names why none can rest, and never more than one; a partially filled protective sell SHALL count as live coverage for its remaining quantity.

**REQ-PRT-004 (RV-09).** Old words:

> Changes to working protection SHALL use the venue's certified `replace_mode` (ATOMIC_AMEND, BROKER_CANCEL_REPLACE) and otherwise CANCEL_THEN_PLACE, placing the new sell only after the old one is confirmed CANCELLED or FILLED; a price change within one tick SHALL NOT be sent.

New words:

> Changes to working protection SHALL use the venue's certified `replace_mode` (ATOMIC_AMEND, BROKER_CANCEL_REPLACE) and otherwise CANCEL_THEN_PLACE, placing the new sell only after the old one is terminal with evidence (CANCELLED, FILLED, REJECTED or EXPIRED, 08 §Order); a price change within one tick SHALL NOT be sent.

**REQ-PRT-011 (CR-37).** Old words:

> Every stop exit SHALL use the stop ladder: limit at bid minus 2 ticks, repriced from the fresh bid every 1 s three times, never upward, then market; missing evidence SHALL go straight to market with its reason named.

New words:

> Every stop exit SHALL use the stop ladder: limit at bid minus 2 ticks, repriced from the fresh bid every 1 s three times, never upward, then market; missing evidence SHALL go straight to market with its reason named. No order of the ladder SHALL be sent while another sell that the system sent for its allocation can still fill, and none SHALL be larger than the quantity left or the room under the sell bounds; WHILE such a sell can still fill, WHILE there is no room, or while the venue, the account or the durable record does not allow an order, the ladder SHALL wait and raise the CRITICAL alert `position.exit_not_closed` with the cause. WHEN a market order ends without closing the position, the ladder SHALL start again after a pause, for the remaining quantity only and only on terminal evidence for every earlier sell, until the position is flat, the contract's session closes, the venue rejects an order with a permanent code (the liquidation window then starts it once more, 13 §5d), or the owner takes over with a limit exit of the owner's own, with USER_MANAGED or by cancelling an order of the ladder (13 §5b, §5c); a stop exit that is decided after the owner's limit exit SHALL replace it; each round that ends without closing the position SHALL raise the CRITICAL alert `position.exit_not_closed`.

**REQ-PRT-015 (CR-37, RV-09).** Old words:

> The system SHALL refuse any new or larger sell that would make the executable sell quantity exceed the allocation's open quantity or the ExposureKey sell bound, with `SELL_WOULD_EXCEED_LONG`; the executable sell quantity SHALL be the sum of the remaining quantity of every distinct native sell order in SUBMITTING, UNKNOWN, ACKED, PARTIAL, CANCEL_PENDING or REPLACE_PENDING, and only one native order under a pending certified in-place amend SHALL count as the larger of its old and new remaining quantity.

New words:

> The system SHALL refuse any new or larger sell that would make the executable sell quantity exceed the allocation's open quantity or the ExposureKey sell bound, with `SELL_WOULD_EXCEED_LONG`; the executable sell quantity SHALL be the sum of the remaining quantity of every distinct native sell order in CREATED, SUBMITTING, UNKNOWN, UNKNOWN_OWNER_ACKNOWLEDGED, ACKED, PARTIAL, CANCEL_PENDING or REPLACE_PENDING, or resolved off-platform while its late-fill watch lasts, and only one native order under a pending or unsettled certified in-place amend SHALL count as the larger of its old and new remaining quantity.

**REQ-PRT-018 (RV-10).** Old words:

> WHEN the executable sell quantity already exceeds the long, the system SHALL enter OVERLAP_DETECTED: quarantine the ExposureKey, send no further sell, cancel every sell except the oldest acknowledged one, and raise the CRITICAL alert `protection.sell_overlap`.

New words:

> WHEN the executable sell quantity already exceeds the long, for an allocation or for its ExposureKey, a long of zero included, the system SHALL in every state quarantine the ExposureKey, send no further sell, and cancel every sell it sent, on the allocation when only the allocation's own long is exceeded and on the whole ExposureKey when that one's is, except the oldest acknowledged one, which it SHALL cancel too when an exit runs or when it is not within the long together with every sell it did not send; it SHALL follow each cancel until the sell is dead and raise the CRITICAL alert `protection.sell_overlap`, or `protection.over` when one sell alone is above the long.

**REQ-ALR-001 (CR-91).** Old words:

> Alerts SHALL be created only from committed journal events.

New words:

> Alerts SHALL be created only from committed journal events, with one exception: while the journal cannot commit, a CRITICAL alert SHALL be raised at once from the event in memory, by every channel that needs no disk, and its record SHALL be written when the journal commits again.

**REQ-TEST-002 (follows REQ-PRT-002).** Old words:

> Property tests SHALL prove: balanced ledger, no oversell, at most one protective order per ExposureKey, duplicate fill has no effect, at most one trade per signal, spread leg conservation and deterministic replay.

New words:

> Property tests SHALL prove: balanced ledger, no oversell, at most one protective order per allocation, and the sells of an ExposureKey never above its long, duplicate fill has no effect, at most one trade per signal, spread leg conservation and deterministic replay.

#### Changed transitions of 08

Each row carries its own test id. "Wider" means that the row takes more states or events than before.

| Machine | Changed rows, old words → new words |
|---|---|
| Trade cycle | T-FSM-008: also a withdrawn entry. T-FSM-011: NOT_ACCEPTED named too, and not while a late-fill watch of the entry lasts. T-FSM-013: also the liquidation window. T-FSM-017: only while the closure barrier still holds. T-FSM-135: a running exit takes the lot; otherwise protection when the policy asks for it, or CRITICAL. T-FSM-164: "OPEN" → "OPEN or EXITING", with CRITICAL when the window should have sold it |
| Order | T-FSM-023: "Record committed, then the request written" → the core sees the record durable and releases once. T-FSM-233: "Refused locally" → "Refused or withdrawn by the trading core before it is released". T-FSM-024: also when the order sync finds the order. T-FSM-026: "Venue reject" → a code of the certified terminal list, with its class. T-FSM-027: "ACKED" → also PARTIAL, CANCEL_PENDING and REPLACE_PENDING. T-FSM-037, 038, 232: to ACKED, or PARTIAL when a part has filled; 232 leaves the change unsettled when the old terms work. T-FSM-039, 040, 041, 140, 141: "UNKNOWN" → also UNKNOWN_OWNER_ACKNOWLEDGED; 141 needs every execution in the ledger. T-FSM-042: from every live state. T-FSM-162: FILLED ends the watch too, and the order takes the terminal state the venue names. T-FSM-233 also takes a create that waited behind the account's submit hold |
| Protection | T-FSM-045: also GAP, more causes, among them no room under a sell bound and a re-check that finds the venue or the submit hold; judged again on every change, CRITICAL past the limit of 20. T-FSM-046: a fill proves the order live too. T-FSM-047: "Reject … then alert" → three quick tries for a temporary or unclassified code, also after the ack. T-FSM-049: only when no protective order can fill, for the required quantity or for the room when that is smaller, and to PLACING when the order is sent. **T-FSM-050 and 051 are retired with the state OVER**; the excess rule T-FSM-158 covers them. T-FSM-053: "COVERED" → every state; an exit the owner commands under every policy. T-FSM-054, 055: only when no sell can still fill. T-FSM-056: the first venue cancel per version, inside the session. T-FSM-147, 150: also from GAP; an unsettled change goes by cancel and place. T-FSM-148: "CANCELLED or FILLED" → terminal with evidence, to OBLIGATED. T-FSM-149: also when the old order becomes UNKNOWN earlier. T-FSM-158: "two or more" sells → any sells above the long, zero included, in every state; an excess of one allocation ends the sells of that allocation, an excess of the ExposureKey all of them; the oldest stays only within the long and when no exit runs, and never one that came back after its end. T-FSM-159: also to OBLIGATED and NONE |
| Stop ladder | T-FSM-068, 069: from "—" → from CLEARING, once no sell can fill. T-FSM-070 … 073: "unfilled" → "quantity left"; in place or through CLEARING. T-FSM-070 … 072: a price that is not lower leaves the order as it is and only the step advances; without a fresh bid or a valid price the ladder clears. T-FSM-074: "MKT now" → CLEARING, next step MKT. T-FSM-075: names its states, and no sell can still fill |
| Spread plan | T-FSM-153: no second buyback of a leg by itself after one ended without closing it |
| Platform mode | T-FSM-094: only after a start. T-FSM-095: also to EXIT_ONLY. T-FSM-096: a hang is a cause; the latch may go to `emergency.log`. T-FSM-097: only when the start had finished and `emergency.log` holds no record. T-FSM-228: also while the emergency writer owes an answer |

New rows, T-FSM-241 … T-FSM-314 and T-FSM-317, none left out:

| Machine | Ids | What they say |
|---|---|---|
| Trade cycle | 241, 242, 313 | An entry fill while EXITING; a late execution while settlement is awaited; a late execution of the entry of an ABANDONED trade opens a continuation trade |
| Order | 243, 244 | A fill before the ack, in part and in full |
| Order | 245, 246 | A change from PARTIAL; a full fill while a change is pending |
| Order | 247 | The venue cancels by itself |
| Order | 248, 249 | A cancel without an answer becomes UNKNOWN, at the ack timeout or at the end of the replace gap; a refused cancel is queried |
| Order | 312 | An order that works after its end, or that brings an execution which does not complete it, counts again and is cancelled |
| Order | 250, 251 | The order sync does not find an order; a restart |
| Order | 252 | A withdrawn cancel or change leaves the order as it was |
| Order | 253 | A code on no certified list changes nothing |
| Order | 254, 255, 256 | A part fill while UNKNOWN; a resolved order found working; an end with executions missing |
| Protection | 257, 258, 259 | A policy that protects; the order ended NOT_SENT; the order works for less than is required, because the entry filled further or the room was smaller |
| Protection | 260 … 263 | SLOW_RETRY, CANNOT_PLACE and the ways out |
| Protection | 264, 265 | A protective order becomes UNKNOWN, and is settled |
| Protection | 266 … 272 | Flat; the session ends; an exit ended; the two USER_MANAGED cases, the owner's cancel of an engine sell among them; the calendar close; a restart |
| Stop ladder | 273 … 276, 303 | Start and CLEARING |
| Stop ladder | 277, 283 … 288 | The steps that end; the pause; ENDED; the window's one new start |
| Stop ladder | 278 … 282 | HELD |
| Stop ladder | 289 … 296, 302, 314, 317 | The owner's own order and a new price for it, a stop decided after it (294), a flatten, USER_MANAGED and the owner's cancel of an engine sell; the owner's order smaller than a position that no stop covers (317) |
| Stop ladder | 297, 298, 301 | The session closes; a restart; the excess rule while an order of the ladder works |
| Platform mode | 299, 300, 309 | Resume through REPLAYING; Resume after a start that did not finish |
| Protection, stop ladder | 307, 308 | The engine's own re-check refused an order for another reason than its record, the venue or the submit hold: slow retry, or HELD |
| Spread plan | 310 | A buyback that ended with the leg still short |
| Protection | 311 | The quantity fell, so the target that works covers it again |
| Protection | 304, 305 | A refused cancel while replacing; a protective order that is complete at the venue while quantity is left |
| Order | 306 | The venue reports the order filled while the engine still counted a larger quantity |

Each of the five machines of the exit path has a new table of the events that change nothing, each with its reason.
Under the Order table stand five new rules: release, what can still fill, terminal with evidence, an
order that comes back, and the unsettled change. T-FSM-144 and T-FSM-234 were never given to a row; 08 now
says so.

#### Changed text of the other files

"New" in the column "Old words" means that text is added and no frozen words are removed. A long
new text is summed up here; the file holds its words.

| File, place | Old words | New words |
|---|---|---|
| 00, status | New | The line on this record |
| 04 §4, trading core | "(1) venue events, (2) owner commands, (3) proposals, (4) quotes …, (5) timers" | The writers' answers come second; the core never waits for a disk |
| 04 §4, threads | New | The emergency writer and the watchdog |
| 04 §5, step 3 | "The dispatcher writes a command to the venue only when `seq ≤ durable_seq`" | The core releases a command, once; release and withdrawal are one decision |
| 04 §5, crash table | New | A command that was withdrawn and becomes durable later |
| 04 §7 | "Journal commit fails" | "fails, or hangs beyond `journal.hang_limit_ms`"; a second row for a stalled core |
| 04 §7a | New | The watchdog, and the core's check on its own timer that the watchdog runs |
| 04 §6 | New | Halted before the state is loaded: what Intellect cannot do, what the owner is told, and a Resume that runs every step |
| 05 §1a | New | The account's submit hold ends a waiting create and is named; an exit goes first |
| 05 §5 | New | `MARKET_SELL_REFUSED_LIVE_SELL`, `NO_DURABLE_RECORD`, `ACCOUNT_SUBMIT_HOLD` and `ORDER_OF_RUNNING_EXIT` among the reserved names |
| 06, L16 | "an existing excess triggers OVERLAP_DETECTED" | The excess rule, over a long of zero too |
| 06, L13 | "Alerts read committed events only and never block." | The same, with the exception of REQ-ALR-001 |
| 06, L15 | "The dispatcher holds `VenueCommand`s keyed by `seq` and releases only `seq ≤ durable_seq`" | "The trading core alone releases a command, once, after it has seen the record durable" |
| 07 §6, ladder after a restart | "on restart the hard stop re-evaluates; if still triggered, the ladder restarts at RUNG0" | The stop rules and the window are judged before a protective sell is placed; the ladder clears first. New rows: the owner's own order, a limit exit that still waited, an unfinished flatten, a withdrawn create |
| 09 §5a, first policy | "Avoid physical delivery. For a system-managed long on a physically settled class …" | The window for SPY, QQQ and SPXW; a position the owner manages is not sold |
| 09 §6 | New | A sale at the broker with more than one trade on the contract: the owner says which, with `positions.assign_execution` |
| 10 §1, §6, `emergency.log` | Writer "Journal writer"; reset after replay | Writer: the emergency writer |
| 10 §2, durability | New | A hang counts as a failed append; the four steps when a commit fails or hangs. The core keeps every record until it has seen it durable; those of the failed commit that are not commands wait and are committed at the Resume under their own `event_id`, and one that is there already is found by it and skipped. The records of the owner's commands that can add exposure or that post to wealth do not wait (a config apply, rollback or import, a Studio apply or resume, a strategy approval, a Go Live, Dry Run off, a change of environment or manual route, a kill-switch release, a wealth command): they are dropped, and count only when the journal already holds them. When the storage counts as healthy again after an error |
| 10 §2, emergency log | Rule 1 with three kinds of record; rule 3 "At the next start" | Eleven kinds of record, among them the cancel of an engine sell above the long, a cancel the owner asks for, the cancel or change of a protective sell that no longer fits the open quantity, and of a buyback already decided; a reprice for four more reasons, only to a lower sell price; the latch and the refusal records in one append, the latch first; the latch of a stalled core; "at the next start, or at the owner's Resume"; the core never waits for the file; what the file does not cover |
| 10 §2, event families | New | `OrderNotSent` |
| 10 §7 | New | A sale at the broker while two trades are open on the contract, and the record of the owner's answer |
| 12 §5, AccountAuthority | New | The gate that refuses an entry the open liquidation window would sell at once, with the existing code `TRADE_WINDOW_CLOSED` |
| 13 §1 | The sum over SUBMITTING, UNKNOWN, ACKED, PARTIAL, CANCEL_PENDING, REPLACE_PENDING; "OVER: cancel the excess"; an overlap of two or more sells | The states of REQ-PRT-015, new words; a pending or unsettled change counts the larger quantity; the excess rule; per allocation; the room for a new sell; a sell that cannot be attributed |
| 13 §2 | New | The reasons `LIQUIDATION_WINDOW`, `OWNER_FLATTEN` and `OWNER_LIMIT_EXIT`; the reason is the mark of the order |
| 13 §3 | "wait for CANCELLED or FILLED" | "wait until the old order is terminal with evidence"; the session guard |
| 13 §3a, §5b, §5c, §5d | New | Rejected protective sells; rounds; the owner takes over, with the one rule that the newer decision wins, the owner's cancel and the owner's change of an order; the liquidation window, with the entry it refuses |
| 13 §4 | New | No price is no breach, and protection goes on |
| 13 §5 | New | An exit from every state; clear first; the quantity of an exit order; a rung whose price is not lower stays; held, with the table of its causes |
| 13 §6 | New | An exit the owner commands is allowed under every policy; the net under the rows |
| 14 §7 | New | The buyback of a short leg uses the same rounds, with the sides turned; a step that cannot go out is HELD; a buyback that ends goes back to the alert, also one that ends because the owner cancelled an order of it |
| 15 §6 (the text of ADR-0042) | New | An execution that opened a continuation trade counts for that trade alone |
| 16 §7 | HALTED causes; "copied into the journal at the next start" | A hang among the causes; "or at the Resume"; Resume after a journal failure; the window, the owner's cancel and an order that came back in the table of permitted actions |
| 17 §1, §3, §8 | New | Alerts while the journal cannot commit; the keys `position.exit_not_closed` and `position.owner_managed_at_expiry`; repeats; an alert is open while its cause stands, and when it closes |
| 18 | New | Four fields, each without a default (section C) |
| 19 §2, §3, §4 | "Exit one position with a limit order" | The whole open quantity, one order of the owner's own. New: the exit state of a position; a resolution that becomes void; the outcome of a command whose record could not be confirmed; what the owner's cancel and change of an order mean and what the confirmation says; the operation `positions.assign_execution` (T-API-168); the codes that belong to them |
| 20 | `journal_append_failures` "≥ 1", source "journal writer"; `engine_heartbeat_age`, source "invariant engine self-check" | A hang counts as one; both are measured by the watchdog, and the watchdog by the core. `risk_committed_over_capital`: also an order that came back. `unprotected_exposure_seconds_over_budget`: read from facts, no longer from "protection FSM timers" |
| 26 §1, §2, §3, §3b | New | Fault cases; what T-CONF-001, 002 and 005 record in addition; scenarios 82 … 85 and 88 … 93 |
| 28 §1, `docs/ui/PAGES.md` | New | What the Positions page shows. 28, Manual: with TRG off the ticket says that nothing will protect the position |
| 30 §5, refused before send | "refused locally before anything was written to the venue" | The same, "or withdrawn by the trading core because its record did not become durable in time". Only a create ends so |
| 30 §5 | New | An order that comes back after its end holds its reservation again |
| 31 §5a | New | The class of a terminal code, which is our own classification; the final filled quantity; a check of what each broker does with an expiring long |

The scenarios and the rule each one covers:

| Rule of the Context | Scenarios |
|---|---|
| 1, never two sells | 82, 83, 85, 88, 90, 92, 93 |
| 2, always a next step | 82, 83, 89, 90, 92, 93 |
| 3, durable before effect | 85 |
| 4, one owner of the decision | 85, 91 |
| 5, session, settlement, owner-managed | 82, 84 |
| 6, complete tables | 92 |

### B. Points beyond the accepted words

Each was needed to write the design down. The owner confirms them by renewing the freeze. **"Looser"
marks a reading that permits more than the other one.**

| No. | Point | Written here | Other reading | Stricter or looser? |
|---|---|---|---|---|
| P1 | A newer desired version after a permanent rejection (CR-38) | Sent at most once per version, only when quantity or price really differs | "Permanent: no retry", for good | **Looser.** A new price can cure the cause, and otherwise the position keeps no target. It never adds a second sell |
| P2 | A permanent rejection of a rung (CR-37) | The market order of that round still goes; then the rounds end | The rounds end at once | **Looser.** The frozen T-FSM-074 sends a refused rung to the market order. Ending there would leave the long unsold for a reason that may concern only the limit price |
| P3 | The owner's own limit order rests, and then a rule decides an exit: the hard stop, any other stop exit, or the opening of the liquidation window | **The newer decision wins.** The owner's order is cancelled and confirmed dead, and the ladder runs, as CR-88 does for spreads. An owner's order given while such an exit already stands replaces its rounds, as CR-37 says; the same standing stop does not cancel it again, a new breach or the opening of the window does. An owner who wants an order to rest whatever happens sets "You manage", where no stop exists | The owner's order rests on, with CRITICAL every 60 s. It keeps the owner's price. It also blocks the liquidation window, so SPY and QQQ options could be exercised, and the loss can grow for as long as it rests | Stricter toward the loss: a rule of the engine can end an order of the owner's. **This is a choice of its own for the owner** |
| P4 | The liquidation window after a permanent rejection | A ladder that ended before the window opened is started once more, once | It stays ended | **Looser** than "end on a permanent rejection". An exercise is worse than one more refused order |
| P5 | The owner's resolution of an unknown order (CR-37: the owner's "own exit command or resolution replaces the rounds") | A resolution replaces nothing. The exit stays held until the late-fill watch ends | The rounds go on after the resolution | Stricter: the resolved order can still fill |
| P6 | When the owner's order replaces the rounds | When the venue accepts it; when it fails, the next round starts if a stop stands | When the owner sends it | Stricter for the position: a failed order would leave nobody selling |
| P7 | When no stop stands and the owner's order fails | Protection takes the position back | The next round, although no stop asked for an exit | Neither. An exit nobody asked for is not sent |
| P8 | What is a round | One whole pass from RUNG0 | The market order alone, sent again | Neither. A fresh bid may exist again, and a limit protects the price |
| P9 | Which orders count (CR-37) | CREATED too, and terminal only with every execution in the ledger | From SUBMITTING on; the venue's status alone | Stricter |
| P10 | A change that a query shows as not in effect | Unsettled: the larger quantity counts, and the order is then replaced by cancel and place | It is taken as failed | Stricter. The model found an oversell in the other reading |
| P11 | The oldest sell of an overlap | Stays only when it is within the long | Always stays | Stricter |
| P12 | A second cancel by the venue in one version | Counts as a temporary rejection | Repaired at once each time | Stricter: no endless loop |
| P13 | A cancel the venue refuses while the order works | Decided again: by the ladder every `ladder.rung_interval_ms`, by protection as quick tries and then slowly | Held until the owner acts | **Looser:** more cancels are sent. A cancel only reduces risk |
| P14 | How long a cancel may stay unanswered | The ack timeout of the venue, `venue.{venue}.ack_timeout_ms` | A figure of its own | Neither. No new figure is needed |
| P15 | Which positions the window sells (CR-44: "system-managed") | Every single-leg long with automatic close, PROTECTION_ONLY included. A manual trade has no lane, so nothing holds it to settlement | SYSTEM_MANAGED only | **Looser:** it sells more. PROTECTION_ONLY has the same automatic close (13 §6), and without it such a long could be exercised |
| P16 | A journal that returns an error, not a hang | The same rule as a hang | As frozen: only the emergency path | Stricter for orders, and one rule instead of two. **Looser in one part:** nothing goes into the journal until the owner's Resume, also when it works again. A crash in that time loses the shield state of that time, which REQ-PRT-010 wants restored |
| P17 | Alerts while the journal cannot commit | A CRITICAL alert goes out from memory; REQ-ALR-001 names the exception | No alert until the journal commits | **Looser** than "only from committed events". Otherwise the owner would hear nothing in the worst case |
| P18 | How long REPLAYING may last after a Resume | `journal.hang_limit_ms`, then HALTED again | No limit | Stricter |
| P19 | The pace of repeated alerts | Every 60 s, as T-FSM-129 and 14 §7 | 17 stated no pace of its own | Neither |
| P20 | The buyback of a short spread leg (14 §7) | The same rounds, with the sides turned; never a market order without a quote | Left as frozen, ending at the last step | **Looser:** the rounds send more buys than the frozen text. Each is for the short quantity that is left, and it only closes. The two uses of one ladder would otherwise differ without a reason |
| P21 | After a restart | The quick tries and the ladder start from the beginning, after every order was looked up | The counters are stored | **Looser.** Forgotten are: the count of the quick tries, a permanent rejection, the limit of one try per version (P1), and the one start of the window (P4). Each can therefore happen once more after a restart. The ladder's state is in memory by the frozen design (13 §5) |
| P22 | The owner's limit exit when the owner also sells at the broker | The excess rule cancels it when it is above the long | It rests on | Stricter: it could sell more than is held |
| P23 | A sell the engine did not send, two trades open | It counts in full against both, so both exits and both protective sells are smaller by it | It is shared out by a rule | Stricter: no guess about whose it is |
| P24 | A sale at the broker, two trades open | No trade is reduced until the owner says which | The oldest trade is reduced | Stricter on facts. Until then the sum of the two trades is above the broker's position, and an exit can be HELD for want of room |
| P25 | A step of the ladder, or a protective sell, that the engine's own re-check refused | One pause (`ladder.round_pause_ms`, for a protective sell `protection.slow_retry_s`), for every cause but three: its record, the venue's state and the submit hold. After those three it goes again as soon as the cause is gone | Again as soon as any cause is gone | **Slower by at most one pause,** and only for the causes that are left, such as the sell bound of a position snapshot |
| P26 | A flatten that was not finished before a restart | Taken up again in the same session, also over a limit exit that was ordered before it | Forgotten, as the ladder's state is | **Looser:** the engine sells after a restart although no stop stands. The owner had commanded it, and it was the owner's newest word |
| P27 | An order under a late-fill watch that the venue shows as FILLED (T-FSM-162) | Ends the watch, with every execution in the ledger | Only CANCELLED, REJECTED and EXPIRED, as the frozen words of REQ-A-026 list them | Neither: nothing is left that could fill. REQ-A-026 now names FILLED too |
| P28 | A buyback that ended with the leg still short | The alert again, no second buyback by itself | A new buyback at once | Stricter: fewer automatic buys. The short leg stays open for the owner to close |
| P29 | The owner cancels a sell the engine placed for itself, a target or an order of the ladder, alone or by cancel all | The cancel is the command "You manage" with TRG off for that position: nothing new is placed, an exit that runs ends, and CRITICAL says that nothing protects the position. The confirmation says so before | The engine places the order again; or the cancel is refused while an exit runs | **Looser:** the owner can stop an exit that runs, and the position is then unprotected. The approved cancel dialog already says that the position moves to "You manage" |
| P30 | A sell the engine did not send rests on the contract | An exit and a protective sell go out for the room that is left, and wait only when there is none | They wait until that sell is gone | **Looser:** the engine sells beside an order it does not control. The two together are never above the long as the engine knows it, and otherwise one small order at the broker would hold a whole exit |
| P31 | What `emergency.log` admits in addition while the journal cannot commit | The cancel or change of a protective sell that no longer fits the open quantity; the cancel or change of a buy in a buyback already decided; a reprice for `SOFT_STOP`, `TIME_STOP_PROFIT_LOCK`, `EXTENSION_LOSS` or `MAX_HOLD` to a lower sell price | They wait for the owner's Resume | **Looser:** more commands leave while the platform is HALTED. None of them opens or enlarges a position. A higher target price waits |
| P32 | Clear first where the venue can change an order in place | The same rule for both venues: the target is cancelled and confirmed dead before the first rung | The target is changed into the first rung in place | **Slower by one answered cancel.** One rule instead of two. To be judged again with the times that M1b measures |
| P33 | An entry for a position that the open liquidation window would sell at once | Refused with `TRADE_WINDOW_CLOSED`, automated or manual | It is bought and sold at once | Stricter |
| P34 | An order that works after its end | It counts again at once and is cancelled | It counts again and works on | Stricter: everything since then was decided as if it were dead |
| P35 | An owner's limit exit that still waited for its creation at a restart | Dropped, with CRITICAL | Taken up again, as a flatten is | Stricter: no order of it exists, and its price may be old. A stop or a flatten that stands goes on without it |
| P36 | The owner changes the price of an order of the ladder | Refused with `ORDER_OF_RUNNING_EXIT` | Taken as the owner's own limit exit | Stricter: the owner has the limit exit for that, and one command keeps one meaning |
| P37 | An owner's command that can add exposure, or that posts to wealth, whose record met a failed commit: a config apply, rollback or import, a Studio apply or resume, a strategy approval, a Go Live, Dry Run off, a change of environment or manual route, a kill-switch release, a wealth command | It is dropped, and the owner was told "not confirmed". It counts only when the journal already held it, from the Resume or the next start on. A Go Live counts from the Resume only, because it never survives a restart (16 §4a) | It waits with the other records and is written at the Resume | Stricter: a higher risk would otherwise come into force after the owner was told that it is not confirmed. **Looser in one part** than ADR-0040, which waits for the next start: a stored record counts from the Resume on |
| P38 | The owner cancels an order of a running buyback of a short leg (off by default) | The buyback ends, the leg stays short, CRITICAL repeats, and no second buyback starts by itself | The next step buys again | **Looser**, as P29: the owner can stop it, and the leg is then unprotected |
| P39 | What the alarm on an unprotected position is read from | The quantity in the ledger and the engine's sells that cover it, every second, whatever state protection or the ladder is in; CRITICAL when no alert has told the owner. It sends no order. The wait for a cancel counts as before (ADR-0012) | The timers of protection, as the frozen text of 20 has it. A state that is stuck or wrong then hides itself | Stricter: more is seen, and nothing more is sent |

### C. Open figures

The rules are written; four figures are not. No task builds a rule before its figure stands (18, "Open
figures").

| Figure | What it decides | Who gives it |
|---|---|---|
| `journal.hang_limit_ms` | How long a commit may wait before the platform halts. No stop can leave in that time | The owner, from the commit histograms of M0 |
| `protection.slow_retry_s` | The pace of the slow retry | The owner, from the venues' order limits (T-CONF-020) |
| `ladder.market_order_wait_ms` | How long a market order may work before it is cancelled | The owner, from T-CONF-002 |
| `ladder.round_pause_ms` | The pause between two rounds | The owner, from T-CONF-002 and T-CONF-020. V1 used 30 s; that is information, not a proposal |

### D. Built work that must change

No code is changed by this record. The table is written from a search of `crates/`,
`ui/src/contract/` and `ui/src/data/`, and a reading of the texts of the cancel dialog.

| File | What must change | When |
|---|---|---|
| `crates/storage/src/paths.rs` | Nothing. `emergency_log()` keeps its path; its writer changes | — |
| `crates/core/src/event.rs` | The registry holds only `ConfigVersionApplied`. `OrderNotSent` and the class on `OrderRejected` are written when the order events are first built | M1 |
| `crates/core/src/reason.rs` | `MARKET_SELL_REFUSED_LIVE_SELL`, `NO_DURABLE_RECORD`, `ACCOUNT_SUBMIT_HOLD` and `ORDER_OF_RUNNING_EXIT` get their full entries in 05 §5 first | The milestone that builds the ladder |
| `crates/api` and the generated `ui/src/contract/` | Nothing yet: neither names an operation on a position. `positions.assign_execution` (T-API-168) and the fields of `exit` (19 §4) are written when the positions are first built | The milestone that builds them |
| `ui/src/features/positions/logic/dialogText.ts` | The cancel of an order speaks only of a protective target. For an order of a running exit it must say that the exit stops and that the position moves to "You manage"; the text for all orders must name the exits that go on (19 §4). The text for "You manage" says that the working protective order stays; that is so only with TRG on (08 T-FSM-270) | When the screen moves to the Rust engine |
| M0-22, the journal writer | It must hand its answers (durable, failed) to the core as events and must not release a command itself. M0 has no venue command, so its task stands; its author reads 10 §2 | M0, as a reading |
| The emergency writer and the watchdog | In no M0 task | M1 list |

No order, protection or ladder code is built. The mock in `ui/src/engine` and `ui/src/mock` is frozen
(ADR-0028).

### E. What the renewed freeze will cover

- This record, its section B included.
- The changed text of 00, 01, 04 … 10, 12 … 20, 26, 28, 30, 31 and `docs/ui/PAGES.md`.
- The ten reworded requirements. The question to the owner names all ten: REQ-A-013, REQ-A-026, REQ-ACC-013,
  REQ-PRT-002, REQ-PRT-004, REQ-PRT-011, REQ-PRT-015, REQ-PRT-018, REQ-ALR-001 and REQ-TEST-002.
- P3 as a choice of its own: which of the two, the owner's resting order or a stop decided after it.
- The dated notes on ADR-0011, 0012, 0030, 0031, 0035, 0037 and 0040, and the index rows.

Not covered: the four open figures.

## Consequences
- An exit is slower when a target rests: the cancel must be confirmed before the first rung leaves. Where
  the venue cannot change an order in place, that is the price of never having two sells. Where it can,
  it is the price of one rule for both venues, one answered cancel (P32).
- An exit can stand still. It does so only with CRITICAL raised: an UNKNOWN sell, no room because of
  sells at the broker, a venue that is down, a submit without a reply, or a disk that stands still. Often
  only the owner can act then, at the broker.
- **A limit exit of the owner's does not outlive a later stop** (P3). An owner who wants that sets "You
  manage", and then no stop exists.
- **A cancel can leave a position without protection** (P29). The owner decides it, the confirmation says it
  before, and CRITICAL says it after.
- **The owner can still end short.** When the owner sells at the broker while a sell of the engine works,
  the engine cancels its sell, but that sell can fill first. No rule here can exclude it; CRITICAL and the
  alert say it.
- A sell the owner rests at the broker makes the exits and the protective sells of every trade on that
  contract smaller by its quantity. Only when it takes all the room do they wait.
- `emergency.log` lies on the same disk as the journal. When the disk stands still, both stop.
- After a journal failure the owner's Resume takes longer, because it replays and reconciles.
- Four of the eight rows left by ADR-0040 leave section B: CR-36, CR-46, CR-81 and CR-84 stay.
- The M1 task list can plan the exit path once this record is reviewed and frozen, except the tasks
  that need an open figure.

## Alternatives rejected
- **Send the market order beside a sell that cannot be confirmed dead.** It closes the position
  faster, and it can sell twice.
- **Let the rounds run without a pause or an end.** A venue that refuses for good would get an endless
  stream of orders.
- **Let the dispatcher check `durable_seq` by itself.** Then release and withdrawal are two decisions
  on two threads, and a withdrawn order can still leave.
- **Put `emergency.log` on a second disk.** Most machines have none. The owner is told of the limit
  instead.
- **Guess the four figures.** They would be frozen as if someone had decided them.

## Found while writing this record
None of these is changed here.

- **An entry that already works when the liquidation window opens.** A new entry is refused (13 §5d), but no
  rule cancels one that rests. If it fills inside the window, the position is sold at once.
- **"Adopt the broker's quantity"** (09 §6) is a choice of the owner's that has no command in 19.
- **The cost of a sale that no trade owns.** Until the owner says which trade was sold, 09 does not say with
  which cost its ledger entry is written.
- **The HALTED latch can be lost** when neither the journal nor `emergency.log` could be written before a
  restart. 16 §7 says so in part.
- **RV-12**, the kill switch after a restart, is not part of this record.

## Verification
**A model of the exit path was searched.** It reads its rows from the text of 08 by id and tries every
order of the modelled events, breadth first. In each state it checks rules 1, 2, 3, 5 and 6 of the
Context; rule 4 cannot be checked in a model. It is scratch work and is not in the repository.
Scenario 92 asks for the same search on the built code.

The whole product is too large for one search, so it is split. The 73 numbered searches below ran with one model
on 08 with the SHA-1 `26a648accc13e283d65d1ef42dea4abe9de1c833` and on 13 with
`436c939495950a451c3b0f0c9656d855a236deea`, both joined with ADR-0040 and ADR-0042. No number of states in this
section comes from a text before that one.

**The present text is a later one.** The changes of the last reading gave 08 `dfddf00b29b548c87cc62b8c0de128992be17953` and
13 `8f91a67a5469eb563facf6243b6c33c64ba55e6d`. On that text ran three of the
73 again, Nos. 55, 62 and 69, and four other searches (**After the last reading**, below). The other 70 were not
run again. After them T-FSM-317 got one sentence more, in the reader's words: an uncovered quantity that grows is a new
alert. The model holds only whether something is uncovered, not how much, so no search shows that sentence.

**Complete searches: every state was reached, and none breaks a rule.**

| No. | Search | States |
|---|---|---|
| 1 | 1 contract, set S | 418,779 |
| 2 | The same with a policy change and the owner's acknowledgement | 538,935 |
| 3 | The same, the lane holds to settlement, with a policy change | 525,452 |
| 4 | The same with an unlisted code; without a resolution, a restart, a lost connection and the close | 104,911 |
| 5 | A journal that hangs or fails; set S without the limit exit, the window and the close | 670,599 |
| 6 | A journal that hangs or fails, with the limit exit and a policy change; without the owner's acknowledgement, an unlisted code, the window, the close, a resolution, a price change, a cancel by the venue, a refused cancel and a lost connection | 432,719 |
| 7 | A hang and a sale at the broker, set H | 188,023 |
| 8 | A hang and a sell the owner rests at the broker, set H | 488,691 |
| 9 | 2 contracts, set N without the window | 238,812 |
| 10 | 2 contracts, change in place, set N without the window and the limit exit | 264,399 |
| 11 | An entry that fills further, set N without the window | 357,270 |
| 12 | The same, change in place, without the limit exit too | 435,157 |
| 13 | A sale at the broker, seen first by a position snapshot, 1 contract, set N | 489,690 |
| 14 | A sell the owner rests at the broker, 1 contract, set N | 1,010,096 |
| 15 | The same, 2 contracts, so that an exit goes out smaller; the only exit is a stop, set N without the window and a price change | 192,683 |
| 16 | The same with a refused re-check, the submit hold, the flatten and the limit exit; without rejections, a cancel by the venue and a refused cancel | 1,002,378 |
| 17 | A refused re-check and the submit hold, 1 contract; set S without a resolution, a restart and the close | 689,593 |
| 18 | An order that works after its end, 1 contract, set B | 227,966 |
| 19 | The same with a restart, without the owner's cancel and new price | 1,203,409 |
| 20 | Two trades on one contract, 1 each, set T; the exits are a stop and the window | 945,924 |
| 21 | The same two trades, set T; the exits are a stop and the owner's cancel, without rejections | 78,961 |
| 22 | The same two trades and a sale at the broker; the only exit is a stop, without rejections | 234,568 |
| 23 | The same as 22, with a sell the owner rests at the broker in place of the sale | 469,290 |
| 24 | A hang with the window and the close; else set H without the owner's cancel | 72,699 |
| 25 | A hang and an entry that fills further, set H without the owner's cancel | 217,320 |
| 26 | A hang and an order that works after its end, set H without the owner's cancel, rejections and lost messages | 228,601 |
| 27 | A sale at the broker with a position snapshot, a refused re-check and the submit hold, set N without the window and a price change | 754,888 |
| 28 | 2 contracts, a sale at the broker and a sell that rests there; the only exit is a stop, set N without the window and a price change | 479,629 |
| 29 | A sale at the broker and an order that works after its end, set B without a new price for the limit exit | 646,298 |

Nos. 45 to 73 are new since the third review. They search what the readers and the earlier rounds had found:
a takeover, a manual trade, a trade before its first fill, and an entry that fills further while something
else goes wrong. All of them are complete too.

| No. | Search | States |
|---|---|---|
| 45 | An entry that fills further, set P with a restart, lost messages, a cancel by the venue and a refused cancel | 312,078 |
| 46 | A sale at the broker with a position snapshot, set P | 12,604 |
| 47 | A sell the owner rests at the broker, set P | 20,393 |
| 48 | 2 contracts, set P | 12,705 |
| 49 | A refused re-check and the submit hold, set P | 10,255 |
| 50 | An order that works after its end, set P | 284,724 |
| 51 | A sale at the broker and an entry that fills further, set P with a restart, without a new price | 183,615 |
| 52 | An order that works after its end and an entry that fills further, set P without the flatten and a new price | 1,275,925 |
| 53 | A manual trade, else as 45 | 312,080 |
| 54 | A manual trade from before its first fill, 2 contracts, and a sale at the broker, set P with a restart, without a new price | 183,621 |
| 55 | A manual trade whose entry fills further, and a sell the owner rests at the broker, set P | 138,203 |
| 56 | A manual trade whose entry fills further, a refused re-check and the submit hold, set P | 60,349 |
| 57 | A manual trade, else as 52 | 1,275,927 |
| 58 | An automated trade from before its first fill, 2 contracts, set P with a restart | 55,765 |
| 59 | The same for a manual trade | 55,765 |
| 60 | The same as 58, with an order that works after its end; without a restart, the flatten and a new price | 1,275,929 |
| 61 | From before the first fill, 2 contracts, set F | 27,712 |
| 62 | An entry that fills further and a sale at the broker, set F with a restart, the flatten and the owner's cancel | 451,637 |
| 63 | An entry that fills further and a sell the owner rests at the broker, set F | 73,517 |
| 64 | An entry that fills further, set F with a policy change, the flatten, the limit exit and the owner's cancel | 148,011 |
| 65 | A sale at the broker, else as 64, without a further fill | 68,967 |
| 66 | An entry that fills further and an order that works after its end, set F | 1,073,443 |
| 67 | An entry that fills further, set F with a restart, the flatten and the owner's cancel; `emergency.log` can hang too | 148,211 |
| 68 | The same without these three; change in place, a refused cancel and lost messages | 382,763 |
| 69 | An entry that fills further, set F with a lost connection; `emergency.log` can hang too | 22,797 |
| 70 | The same with a refused cancel in place of the lost connection | 21,015 |
| 71 | An entry that fills further and two sales at the broker; the exits are a stop, the flatten and the limit exit, with a restart and the owner's cancel | 296,332 |
| 72 | An entry that fills further, a sale at the broker and rejections; the exits are a stop and the flatten | 39,143 |
| 73 | An entry that fills further, an order that works after its end and rejections; the only exit is a stop | 668,386 |

In each of these 58 searches every state either goes on by itself or waits with CRITICAL raised, for the
owner or for evidence. No state comes back to itself by the engine's own answers alone without a pause or
CRITICAL.

**Fifteen searches were cut, Nos. 30 to 44. They are not complete.** Each stopped at the number of states in
the table. None found a violation as far as it went. They prove nothing about the states behind that, and
the way on was not checked in them. "Steps" is how far from the start the search had come.

| No. | Search | Cut at, states | Steps |
|---|---|---|---|
| 30 | 2 contracts, set S | 1,200,001 | 18 |
| 31 | 2 contracts, change in place, set S without a resolution, the window and the close | 1,200,001 | 18 |
| 32 | An entry that fills further, set S | 1,200,002 | 15 |
| 33 | An entry that fills further, change in place, set S without a resolution, a restart, the window and the close | 1,200,005 | 19 |
| 34 | A sale at the broker with a position snapshot, 1 contract, set S | 1,200,002 | 17 |
| 35 | 2 contracts sold one by one at the broker, with a position snapshot, set N without the window | 1,200,002 | 16 |
| 36 | A sell the owner rests at the broker, 1 contract, set S | 1,200,001 | 14 |
| 37 | The same, 2 contracts, set N without the window and a price change | 1,200,001 | 17 |
| 38 | The same with an entry that fills further in place of the 2 contracts | 1,200,003 | 15 |
| 39 | A refused re-check and the submit hold, set S | 1,200,003 | 21 |
| 40 | An order that works after its end, with a restart, lost messages and a refused cancel | 1,200,001 | 14 |
| 41 | An order that works after its end, with a restart and a policy change | 1,200,004 | 16 |
| 42 | An order that works after its end, 2 contracts | 1,200,001 | 17 |
| 43 | Two trades, set T without the window and rejections, with the flatten, the limit exit and the owner's cancel | 1,000,003 | 13 |
| 44 | Two trades and an order that works after its end; the only exit is a stop, without rejections | 1,000,001 | 17 |

- **The base set:** fills, rejections, cancels, expiries, lost requests and answers, queries, a price
  change, a stop, a stop that is breached again, a flatten, a limit exit, a new price for it, the owner's
  cancel, an off-platform resolution, a policy change, the window, the close, a lost connection, a restart,
  a journal that hangs or fails, and Resume.
- **Set S** is the base set without a hang, the owner's acknowledgement, a policy change and an unlisted
  code.
- **Set N** is set S also without a resolution, a restart, a lost connection and the close.
- **Set B** is set N also without the window, a price change, rejections, a cancel by the venue, a refused
  cancel and lost messages.
- **Set H** is the base set without the owner's acknowledgement, limit exit and policy change, an unlisted
  code, the window, the close, a resolution, a restart, a price change, a cancel by the venue, a refused
  cancel and a lost connection.
- **Set T** is set N also without a price change, a cancel by the venue, a refused cancel and lost
  messages.
- **Set P** has only fills, an end that the venue reports, a stop, a flatten, a limit exit, a new price for it,
  the owner's cancel and a policy change.
- **Set F** has only fills, an end that the venue reports, a stop, a journal that hangs or fails, and Resume.
  `emergency.log` always answers, unless the row says otherwise.

**Never searched together in the 73 searches:**
- a hang with a refused re-check, the submit hold, a position snapshot, a manual trade or two trades. A hang
  with a lost connection or with a price change is searched, in No. 5;
- an order that works after its end with a change in place, a price change, the window, the close, a lost
  connection, a resolution, a refused re-check, the submit hold, a position snapshot, a sell that rests at the
  broker or a cancel by the venue;
- a change in place with the window, the close, a resolution, a policy change, a manual trade, a refused
  re-check, the submit hold, a position snapshot, or a sale or a sell at the broker;
- a manual trade with a rejection, a price change, the window, the close, a lost connection, a resolution or
  a position snapshot;
- a position snapshot with an entry that fills further or a sell that rests at the broker;
- two trades with a restart, a lost connection, lost messages, a price change, the close, a resolution, a
  policy change, a cancel by the venue, a refused cancel, a refused re-check, the submit hold, a position
  snapshot, a manual trade, a change in place, an entry that fills further or more than 1 contract each;
- an unlisted code, the owner's acknowledgement and a hold to settlement with each other, or one of them with a
  hang, an order that works after its end, an entry that fills further, 2 contracts, a change in place, a
  sale or a sell at the broker, a position snapshot, a refused re-check, the submit hold, a manual trade or
  two trades. An unlisted code also with a policy change, a restart, a lost connection, the close or a
  resolution.

**Searched together only in searches that were cut:**
- 2 contracts or an entry that fills further, with the window, the close or a resolution; 2 contracts with a
  position snapshot;
- a sale or a sell at the broker with a lost connection, the close or a resolution;
- a restart with a refused re-check, the submit hold, a position snapshot, a change in place or a sell that
  rests at the broker;
- a refused re-check, the submit hold or a position snapshot with the close or a resolution;
- a change in place with a lost connection or the limit exit; a position snapshot with a lost connection;
- an order that works after its end with lost messages, a refused cancel or two trades;
- two trades with the flatten or the limit exit.

**Is the re-check of the sell bound at the release needed?** Yes, for one case. The second reviewer took it
out of a model and no search noticed. That is right as long as the ledger alone sets the bound: the excess
rule is judged after every event and refuses a created order before it is released. Three searches without
the re-check confirm it (358,759 and 234,568 states, complete; 1,000,003 states, cut). A position snapshot
below the ledger is different. It lowers the bound for new sells (13 §1), but it starts no cancel, so the
excess rule does not act. The trace is short: a protective sell is created; the owner sells one at the
broker; the position snapshot shows less than the ledger; the record becomes durable. Without the
re-check the sell is released above the bound that the engine knows.

**What it found in earlier versions of this text, and what was changed:**
- Two ways to sell twice after a change in place without a clear answer. The rule of the unsettled
  change was written.
- An order that is complete at the venue while the engine waits for a larger quantity: T-FSM-305 and
  306.
- A refused cancel of an order that works had no way on: T-FSM-303 and 304.
- An owner's own order that rests after a restart, or under USER_MANAGED, was followed by nobody:
  T-FSM-272, 296, 298 and 302.
- A silent wait behind a late-fill watch: T-FSM-045 raises CRITICAL.
- Events without a row, among them order events after the position is closed, late acknowledgements and
  late refusals.
- After the first review: a target that covers the position again after a sale at the broker stayed in GAP
  with its alarm for good, when the cancel of the resize had been lost: T-FSM-311.
- After the second review: two entries of the ladder's table claimed the same event, a stop decided while
  the owner's order still waits; and nothing said that an order which comes back is no protective order
  and no order of a step. Both are written now.

**After the third review the searches were repeated five times, each time on the changed text. What each round
found:**
- **The third review, by a reader:** four corrections. Two of them the model could not see, T-FSM-293 and
  T-FSM-162: it did not ask who tells the owner, and it took the state after a watch as given.
- **First repeat:** an owner's limit exit rests, the owner takes the position over, the order fills, and the
  entry fills once more. Nothing sold that contract and nobody was told: T-FSM-302. The two further ways to
  the same end, a manual trade and a takeover while the position is flat, were found by the reader and not
  by the model, because the model could not reach them: T-FSM-135. It reaches both now.
- **Second repeat:** a policy change while the position is flat had no row, and an order that ended while the
  position was flat was followed by nobody when the entry filled again: the entry for NONE, T-FSM-292, 293
  and 296. The reader then named three more places: that entry's alert, T-FSM-286 and the ladder's entry.
- **Third repeat:** after a Resume the excess rule waited and left a state without its order; and a restart
  forgot a flatten that still had to sell a further fill (13 §5c).
- **Fourth repeat:** the net of 13 §6 found a gap in the rows. A cancel for a larger target is withdrawn
  because its commit fails; an entry of 08 let it wait until the Resume, although 10 §2 admits it to
  `emergency.log`. A part of the position had no sell, and no alert of protection said so. The model had
  followed that wrong entry, so no earlier search could have shown it. Two clauses were corrected with it:
  when the net counts the owner as told (13 §6), and which alert a takeover leaves open (17 §3).
- **Fifth repeat, the 73 numbered searches:** no case in the rows. The whole list ran twice on that text. After
  the first run a fault of the model was corrected: it waited in a case where T-FSM-056 repairs at once. The
  second run counts.

In the last two repeats the model was made stricter too: an alert about too many sells no longer counts as
word that a position is not covered, and a slow wait without an alert is a violation.

**After the last reading.** The reader found by hand what the 73 searches had not shown: under "You manage" the
owner's limit exit rests, the entry fills once more, and that contract has no sell, no stop and no word to the
owner. The model could not see it for two reasons. It had no policy "You manage" with TRG on. With TRG off it
took any word since the position was last flat as enough, also one from before the limit exit; so No. 55 went
through this case and reported nothing. Both are corrected. The model now also lets a withdrawn cancel of the
excess rule wait for its interval, so No. 62 has more states than in the table above.

Ten runs were made with this model, one at a time. All ten are complete. In the seven new ones the owner changes
between the three policies, and the trade starts under "You manage" with TRG on.

| Run | Text | States | Result |
|---|---|---|---|
| An entry that fills further, set P without a new price | The earlier 08 and 13 | 23,749 | **Finds the sequence,** with TRG on and with TRG off |
| No. 55 | Present | 138,203 | No violation |
| No. 62 | Present | 461,182 | No violation |
| No. 69 | Present | 22,797 | No violation |
| An entry that fills further, set P without a new price, with a journal that hangs or fails, and Resume; `emergency.log` can hang too | Present | 218,685 | No violation |
| 2 contracts, a sale at the broker and a sell the owner rests there, set P: the owner's order can be for the room only | Present | 338,590 | No violation |
| An entry that fills further, set P with a restart, lost messages, a cancel by the venue and a refused cancel | Present | 396,178 | No violation |
| The net, in the first run of this table | The earlier 08 and 13 | 23,749 | Silent about the sequence |
| The net, the same | The earlier 08, the present 13 | 23,749 | Speaks for it, with TRG on and with TRG off |
| The net, an entry that fills further and a sell the owner rests at the broker, set P | Present | 173,787 | Speaks only in waits that a timer (a quick try) or an answer ends |

Short trial runs came before these ten. One of them was No. 55 on the earlier text with the stricter check: it finds
the sequence too (138,203 states, complete). Under "You manage" with TRG on nothing was searched with a rejection, a
price change, the window, the close, a lost connection, a resolution, an unlisted code, the owner's
acknowledgement, a position snapshot, a refused re-check, the submit hold, an order that works after its end, a
change in place or two trades.

**The net of 13 §6 was run in the model of the 73 searches too,** on the same earlier text, as a check that changes
nothing.
- **With the rows as they are,** 21 searches, all complete, the largest with 727,154 states. The net finds time
  without cover, and no word to the owner, only in waits that a timer or an answer ends: the quick tries, a
  cancel that is decided again, a flatten that is taken up again after a restart, an answer of the venue,
  and an answer of the emergency writer. Whether it speaks there depends on how long the wait lasts, and the
  model has no time. The figures say this much: a quick try waits at most 1.6 s (13 §3a), less than the 2 s of
  20. An answer of the venue counts as missing only after 3 s (IBKR) or 5 s (tastytrade), the defaults of
  `venue.{venue}.ack_timeout_ms` (18). So behind a cancel without an answer the net can speak before the row
  does. The position may be without cover then, so that is no false alert.
- **With an old text put back,** it speaks for nine of the thirteen new errors it was tried on: the withdrawn
  cancel, T-FSM-135, both errors of the entry for NONE, T-FSM-292, both errors of T-FSM-293, the excess rule
  after a Resume, and the flatten. It speaks for the five older errors it was tried on too.
- **It stays silent for four.** T-FSM-302: an exit order that can still fill counts as cover for the whole
  position, so the net does not see that the owner's order is too small. The present 13 §6 counts that order for
  its remaining quantity where no stop is kept, so this reason is gone; the old T-FSM-302 was not put back
  against it. T-FSM-286: the position is flat
  there. T-FSM-162: where the position is not covered, an alert is open or a timer runs. T-FSM-296: its search
  was cut at 1,200,002 states and showed no such state.

**Thirty-five errors were put back,** in the earlier text. The missing T-FSM-317 is one more; the first run after the
last reading catches it.
- Nine for the changes after the second review: an owner's order that a later stop does not replace; a newer
  flatten lost at a restart beside an older limit exit; an order that works after its end and does not
  count; an exit written for the full quantity beside a sell at the broker; an exit that stays HELD although
  there is room again; an owner's cancel after which the engine places the order again; a limit exit that
  still waits and is sent although the owner took over; a trade that ends while a sell of it can still
  fill; a release without the re-check when a snapshot has lowered the bound.
- Twelve from before: a withdrawn cancel that marks its order dead; an unlisted code read as a rejection; a
  resolved order taken as dead; an owner's failed exit that nobody follows; a withdrawn order released
  later; a held exit without an alert; a change taken as failed after a query; an engine sell above the long
  that nobody cancels; an exit that clears the sells of the other trade; a refused step that is tried again
  at once; an owner's order that is filled with quantity left and that nobody follows; a flatten
  forgotten by a restart.
- Fourteen for the changes after the third review: T-FSM-293, 302 and 135 without their alerts; no entry for a
  policy change while the position is flat, and that entry without its alert; T-FSM-292, 293 and 296 without
  the further entry fill; T-FSM-286 without "quantity is left"; a ladder's entry that claims the event of a
  row; T-FSM-162 with its earlier words; the excess rule that waits after a Resume; a flatten that is finished
  as soon as the position is flat; a withdrawn cancel for the quantity that waits for the Resume.

Each of the thirty-five was caught in at least one search. One of the two ways to the old T-FSM-135, the
takeover while the position is flat, no search can catch any more: the entry for NONE tells the owner at the
takeover already, so the position is never without word. With a manual trade the same error is caught. The
earlier words of T-FSM-283 are no error: T-FSM-301 leads on before that row is asked.

**What the model leaves out:** of the rows that this record changes or adds, T-FSM-008, 011, 017, 094, 153, 228,
267, 309, 310 and 313, and in the 73 searches 269 and the policy "You manage" with TRG on; of the other rows of the
tables Trade cycle, Order, Protection and Platform mode, 006, 007, 016, 018 to 022, 091 to 093, 098 to 100, 136 to 139, 151, 165 to 168, 170 to 172, 229 and 230; a
stalled trading core or watchdog; a start on broken storage; the records that wait for a Resume, and one that
is stored although its commit returned an error; more than one session, so a flatten dropped in a later
session; prices, except that a rung is lower or not, and so the lower target price that 10 §2 admits while
the journal cannot commit; quantities above 2; the buyback of a spread; the refused entry inside the window; a sell with the
engine's own mark and no record; the alerts for an imported position; the policy UNRESOLVED, which 13 §6 treats
like "You manage" with TRG off here; a fill that is found after a reconnect and posted to the trade; and when the
alert of the net closes (17 §3), because the net only watches in the model. Apart from one false end of an order
it takes the venue's answers as true. **The model has no time.** It cannot show how long a wait lasts, so
"for at most `journal.hang_limit_ms`" and the wait for an answer of the venue are out of its reach, and "goes
on by itself" assumes that timers fire and that venue and writers answer in the end. T-FSM-030 was never
reached, because it needs three contracts, and T-FSM-302 only by a policy change, never by the owner's
cancel. Some entries of the tables of events that change nothing were never used by the model. Rule 6 is
checked for the modelled events only; the rest was read by hand.

**Other checks (2026-12-24):**
- `node scripts/check-spec.mjs` passes on the changed text.
- The old and new words of the ten requirements were compared with the files by a script; none
  differs. The lists of changed and new rows were compared in the same way.
- `cargo xtask check`, run by the architect on `main` f39e733 with these documents laid over it: exit 0, 809
  tests passed, 0 failed. 08 then had the SHA-1 `02fb18407df12614faaf1a3015fb1d0afcb7347e`. After that run one
  entry of 08, one clause of 13 §6 and one of 17 §3 changed, and then the places of the last reading in 08, 13
  and 17; no later run is recorded here.
- No file outside `docs/` is changed, so the UI gates were not run.
- This record was written by Claude Opus 5.6. Three independent reviews read earlier texts of it: the first two
  said no, the third said yes after four corrections. The same reader has read every change made after the
  third review, in five short readings, and each of their corrections is written in their words. The
  architect's words, read by them, are the row T-FSM-302, the phrasing of T-FSM-292 and 293, and the net. The
  three changes of the fourth repeat are the author's words. A last independent reading followed them; the lines it
  names are those of the text of the 73 searches. What was changed after it, T-FSM-317 among it, is in the
  author's words, in part after proposals of that reading, and no independent reading of these words is recorded
  here.

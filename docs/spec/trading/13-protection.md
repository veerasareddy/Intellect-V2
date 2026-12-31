# 13 — Protection and Shields

Protection is the AccountAuthority's first job. Every rule here runs on the trading-core
thread, inside the account's own module (REQ-PRT-006, ADR-0031), and expresses exits as
**desired state**; the protection module alone turns desired state into venue commands
(REQ-A-009). Protection, exits and cancels of entry orders are authorized by their own rules:
they are never gated by the RiskAuthority and stay available in every safety state and every
Dry Run setting (REQ-SAF-004, 16 §7).

## 1. Coverage formula

Changed 2026-11-13 (review B02, B06). Coverage is computed per **allocation** (one trade's share
of an ExposureKey, 10 §7), and the oversell bound counts every sell that can still fill.

```
open_qty            = Σ qty_remaining of the allocation's open lots     (already net of exits)
required_qty        = open_qty  (protected policies; 0 for USER_MANAGED without TRG, UNRESOLVED)
working_qty         = Σ remaining qty of the allocation's live protective orders
                      (ACKED, PARTIAL, REPLACE_PENDING, CANCEL_PENDING)
uncovered           = required_qty − working_qty
executable_sell_qty = Σ remaining_qty over every DISTINCT native sell order of the allocation in
                      CREATED, SUBMITTING, UNKNOWN, UNKNOWN_OWNER_ACKNOWLEDGED, ACKED, PARTIAL,
                      CANCEL_PENDING, REPLACE_PENDING, or OFF_PLATFORM_RESOLVED while its
                      LATE_FILL_WATCH lasts;
                      one native order under a pending or unsettled certified ATOMIC_AMEND counts
                      max(remaining_old, remaining_new) once (ADR-0012 §1, R01; 08 §Order)
```

**A sell counts from its creation to its evidence (ADR-0041).** A created order counts although nothing
was sent yet, because the core may release it at any moment. A withdrawn cancel changes nothing: its
order counts as before. An order that the owner resolved off-platform counts until its watch ends,
because it can still fill. An order leaves the sum only when it is NOT_SENT, or terminal with every
execution in the ledger (08 §Order). An order that comes back after that, or that the owner has made larger at the
broker after it had filled, counts again at once, and the engine cancels it (08 T-FSM-312, T-FSM-367; ADR-0056).

- `uncovered > 0` → GAP: place or resize now (REQ-PRT-001), as far as there is room (below).
- `uncovered < 0` → the excess rule below (REQ-PRT-003).
- A new or larger sell is refused with `SELL_WOULD_EXCEED_LONG` when `executable_sell_qty`
  would exceed `open_qty`, or when the sum over the ExposureKey would exceed the sell bound
  (REQ-PRT-015, REQ-PRT-017). This is the anti-oversell rule; it does not depend on which
  orders Intellect chooses to count as coverage.
- **The excess rule (ADR-0041, REQ-PRT-018).** One rule for every state of protection and of the ladder,
  NONE, HELD, OWNER_ORDER and ENDED included. When the sells that can still fill are above the long,
  zero included, the ExposureKey is quarantined, nothing new is sent (but the owner's buy of §5c), and every sell of the engine is
  cancelled at once and followed until it is dead. An excess of one allocation ends only the sells of
  that allocation; an excess of the ExposureKey ends every sell of the engine on it. The oldest acked
  sell stays only when no exit runs and it is within the long together with every sell the engine did
  not send. CRITICAL `protection.sell_overlap`, or `protection.over` when one sell alone is above the
  long. The usual cause is a sale by the owner at the broker. The rule takes the ledger's long, which
  moves on executions; a position snapshot alone starts no cancel.
- **Sell bound (R09, REQ-PRT-017).** `sell_bound = ledger_long` (execution-confirmed), further
  limited by `broker_long` **only when** that broker position was asked for, or was sent by the venue unasked and came,
  after the report of the last execution on the ExposureKey (ADR-0056). A snapshot that came before that report never blocks protection:
  BUY 200 confirmed with the last snapshot still showing 0 → protective SELL 200 goes out at
  once, and the trace records `bound_source=ledger, snapshot_stale`. A fresh snapshot below the
  ledger caps new sells at the broker quantity and starts RECONCILING.
- **A position below the ledger goes on limiting (ADR-0056),** for every sell. Example: the ledger says 11, the venue names 10, and
  10 are sold → nothing more is sold until a newer position is here. In doubt a sale counts as not contained in the position, and a
  buy as contained.
  - **It begins** with a position below the ledger's long that was asked for after the report of the last execution on the key had
    come, or that the venue sent unasked and that came after that report. **It ends** only with a later answer that was asked for
    after the report of the last execution had come. An answer asked for earlier, or a position sent unasked, can lower the bound,
    but never raises it or ends the limit. Neither does one that does not name the contract (09 §5), a lost link or a new sign-in.
  - **The bound** is the smaller of two, and never below zero: the ledger's long; and that position, less every sale whose report
    came after the answer. A buy is never added (ADR-0057): only the venue's own time could say that the answer does not hold it yet, and
    a clock of ours that is slow would then count it twice. The next answer brings it. Until then the new contracts have no target, and
    the alert says so. A correction that lowers the long counts as a sale, and one that raises it is not added; but when it takes back something that was counted here, that count goes.
  - **The position is asked for** at once when the limit begins and after each execution while it lasts, and then every
    `venue.reconcile_interval_s`.
  - **When the limit alone takes the room,** CRITICAL `position.exit_not_closed` names no sell, but both figures, what the ledger
    holds and what the broker named, and since when no newer answer has come. For protection `protection.gap` says the same.
  - **Known limits.** A sale and a buy that are missing at once can cancel each other out; then the position is not below the ledger
    and no limit begins. After a restart the limit is gone, because no record holds the position; there every new sell waits for
    the position first (08 §Venue connection).
- A partially filled protective order is live coverage for its remaining quantity
  (REQ-PRT-002). V1 once recorded such an order as terminal, which let a second sell stack.
- Exits are not subtracted twice: `open_qty` already reflects confirmed exit fills.

**Per allocation, bounded by the ExposureKey (ADR-0041).** Two trades may hold one contract (10 §7).
Protection and the stop ladder run once per allocation. An exit of one trade ends only the sells of
its own allocation; the target of the other trade works on. The sums over the ExposureKey stay the outer
bound: a new sell is refused when it would pass it, and the excess rule is judged for the allocation
and for the ExposureKey. While an exit runs, a protective sell of another allocation takes only the room
that the open quantity of the exit leaves.

**The room (ADR-0041).** The room for a new sell is what the two bounds leave, whichever is smaller: the
allocation's `open_qty` less every sell that counts against it, and the sell bound of the ExposureKey
less every sell on it. The order that the new one replaces, or that is changed in place, is left out of
both sums. For the creation of the new order, the old one counts until it is dead. An order of an exit and a protective sell are written for the quantity that is
needed or for the room, whichever is smaller. When there is no room, the exit is HELD and protection
waits, each with CRITICAL that names the sells that take the room, or the position of the venue that limits it (§5, 08 T-FSM-045). A quantity that
a protective sell leaves uncovered for want of room stays a GAP, with the same alert.

**After a start or a reconnect (ADR-0056)** nobody knows the owner's own sells before the first list of orders and the position asked for since then
are here. So there is no room for a new protective sell until then; an exit waits for the position, and for the list a stated time only (08 §Venue connection).
The engine's own working sells stay and still count as cover. A position without a working sell has no target at the broker in
that time. Its stop is watched, and its sale can wait.

**A trade that sold more than it held (ADR-0057).** Two trades hold one contract, and a sell of the second one that the venue had
reported as cancelled fills after all, beside its exit. What the second trade has sold beyond what it held is a sale that no trade
owns: the owner is asked which trade was sold (19 §4 "Which trade was sold"). Until the answer the exit of the other trade is HELD with its
alert, and nothing more is sold.

**A sell that cannot be attributed (ADR-0041)** is one that no order record names. It counts in full
against **every** open allocation of its ExposureKey.

| What it is | What holds |
|---|---|
| A sell the engine did not send, and that can still fill | The engine never cancels it and does not wait for it. It takes its quantity out of the room, so an exit and a protective sell on the ExposureKey go out smaller by it. They wait only when no room is left. Its room comes back at its terminal evidence; that it works is no evidence that it is gone. Only the owner can end it, at the broker |
| A sell with the engine's own mark (05 §1a) and no record, for example after a restore | It is the engine's: every exit on the ExposureKey, and the excess rule, cancels it. First it is imported (below) |
| An execution of a sell the engine did not send, one allocation open | It is posted to that allocation (10 §7) |
| The same, more than one allocation open | The long of the ExposureKey falls at once; no allocation is reduced until the owner says which trade was sold (`positions.assign_execution`, 19 §4). RECONCILING, CRITICAL. When only one allocation is left open, or everything is sold, arithmetic answers it. Until then the ExposureKey bound alone may refuse an exit; that exit is HELD with CRITICAL (§5) |

**An order with the engine's own mark and no record (ADR-0057, ADR-0011 §6)** is imported when it is found: `TradePlanned` (EXTERNAL,
UNRESOLVED), `OrderCreated` and `OrderAcked`. CRITICAL `order.orphan_intellect` names it, and the contract is set apart. Its purpose is
stored as unknown (10 §3). A sell is then cancelled only as the table says, by an exit or by the excess rule, or
when the owner cancels it (ADR-0058). A buy blocks the contract, and only the owner cancels it.

An owner who sells at the broker while a sell of the engine works can still end short: the cancel needs
time, and the order can fill first. No rule of the engine can exclude that. The confirmation texts and
the alert say so.

## 2. Desired protection

| Field | Source |
|---|---|
| `qty` | `required_qty`, or the room when that is smaller (§1) |
| `type` | LMT for the target; LMT or MKT during the stop ladder |
| `price` | `entry_vwap × (1 + target_pct)` snapped **up** to the tick grid; `target_pct` read from the trade, never re-read from config (REQ-A-020) |
| `version` | Monotonic per trade; a newer desired state supersedes any older one |
| `reason` | `FILL_PROTECTION`, `SHIELD_REPRICE`, `SOFT_STOP`, `TIME_STOP_PROFIT_LOCK`, `EXTENSION_LOSS`, `HARD_STOP`, `MAX_HOLD`, `STALE_SELL_RESCUE`, `LIQUIDATION_WINDOW` (§5d), `OWNER_MODIFY`, `OWNER_FLATTEN`, `OWNER_LIMIT_EXIT` |

**The reason is the mark of an order (ADR-0041).** `OrderCreated` carries it. `OWNER_FLATTEN` marks every
order of the ladder that a flatten started; it is an order of the engine like any rung.
`OWNER_LIMIT_EXIT` marks the owner's own limit order, and only that mark leads to OWNER_ORDER (08 §Stop
ladder), also when the order is found after a restart.

## 3. Converging the venue to desired state (REQ-PRT-004, ADR-0012)

Each venue's `replace_mode` is a certified capability (31). Until a venue is certified,
it uses CANCEL_THEN_PLACE. There are two venues (REQ-G-003):

| Venue | How the venue changes a working order (documented, to be verified in M1b) | Mode the engine uses |
|---|---|---|
| IBKR | In place: the order is sent again under the same order ID | `ATOMIC_AMEND` once T-CONF-003 is certified; CANCEL_THEN_PLACE until then |
| tastytrade | A replace request; the broker cancels the original and issues a new order ID | CANCEL_THEN_PLACE: cancel, confirm, place |

**Why tastytrade does not use its replace request.** ADR-0012 counts a broker cancel-replace as
two native sells until the venue reports the original terminal. A protective order covers the
whole open quantity, so the original and its replacement together count twice the long, and the
sell bound refuses that (REQ-PRT-015). The rule stays strict: a broker cancel-replace is not used
for a full-size change.

**Open, to be revisited with M1b evidence.** If T-CONF-004 proves that the old order cannot fill
once the new one can, the owner may decide to count a certified broker replace as one sell. That
is a change to ADR-0012 and needs the owner's approval. Until then `BROKER_CANCEL_REPLACE` stays
defined and tested in the simulator, and no venue uses it.

The simulator implements all three modes so each can be tested.

| Mode | Steps | Coverage during the change |
|---|---|---|
| `ATOMIC_AMEND` | Amend the working order; on reject the old order stays (T-FSM-038). A change without a clear answer is unsettled, and the order is then replaced by cancel and place (08 §Order, ADR-0041) | Continuous; fills can never exceed the original quantity |
| `BROKER_CANCEL_REPLACE` | One venue request; the venue kills the original before the replacement is live and reduces it by raced fills. Not used by a venue today (above) | Continuous at the venue |
| `CANCEL_THEN_PLACE` | Cancel → wait until the old order is terminal with evidence (08 §Order) → place for the remaining open qty | Absent for the wait, bounded by `protection.replace_gap_max_ms` (2,000 ms); stuck → UNKNOWN, quarantine, `protection.replace_stuck` (REQ-PRT-016) |

Rules for every venue:
- A price change smaller than one tick is not sent (prevents IBKR Error 201 "invalid price"
  on a re-amend about 200 ms after placement).
- Two executable sells for the same quantity never exist at once; the earlier
  place-new → cancel-old method is withdrawn (review B02).
- A stop decided while a CANCEL_THEN_PLACE replacement is waiting starts its ladder only after
  the old order is confirmed dead (§5).

Unknown state places nothing and names the missing evidence (REQ-PRT-005):
`PROTECTION_STATE_UNKNOWN:{no_target | no_contract_mapping | venue_not_syncing | order_unknown |
late_fill_watch | no_order_list}`. `no_order_list` is the missing list or position after a start or a reconnect (§1, ADR-0056).

**Session guard (ADR-0041).** No protective sell, no quick or slow try and no ladder starts outside the
session of the contract (11 §1). Before the session opens the obligation stands, named
`SESSION_CLOSED`, and the order goes out at the open. On the expiry day the session ends at the
contract's calendar close. From then on nothing is required: the contract no longer trades, so there
is no GAP and no protection alarm, and the trade waits for its settlement (08 §Trade cycle).

## 3a. A protective sell the venue rejects (ADR-0041)

**What a rejection is.** Only a code on the venue's certified terminal list rejects an order (31 §5a).
Any other code or message changes no order state and starts no retry; it is logged with the venue's
text, and the order's own timeouts lead on.

**Two classes.** A code of the terminal list carries a second mark: temporary or permanent. The mark is
part of the certified list and is never guessed in the engine. A terminal code without the mark is
**unclassified** and is treated as temporary.

| Class | What follows |
|---|---|
| Temporary or unclassified | Three quick tries after 100 ms, 400 ms and 1.6 s. Then CRITICAL `protection.gap`, and one try every `protection.slow_retry_s` while the obligation stands (SLOW_RETRY) |
| Permanent | No retry. CRITICAL `protection.gap` that says so (CANNOT_PLACE) |

- The class decides in the same way when the rejection comes with the reply, after the ack, or by a
  query. So a venue that accepts an order and then rejects it does not start an endless immediate
  repair.
- The quick tries are counted per desired version (§2). A venue that cancels the protective order by
  itself gets one immediate repair per version; each further cancel counts as a temporary rejection.
- **A newer desired version after a permanent rejection** is sent at most once, and only when its
  quantity or its price really differs from the rejected one. It is an order on new terms.
- **What still protects the position.** SLOW_RETRY and CANNOT_PLACE are about the resting sell. A
  SYSTEM_MANAGED or PROTECTION_ONLY position keeps its hard stop and its shields, and they start the
  ladder from both states. A USER_MANAGED position with a target sell has neither (§6): there the
  alert is all it gets, and the alert says so.

**A protective sell the engine itself refuses (ADR-0041).** When the re-check before dispatch refuses the
order for any other reason than a missing durable record, the venue's state, the account's submit
hold or the closed session, it is not decided again at once: SLOW_RETRY with CRITICAL `protection.gap` and the reason, and one
try every `protection.slow_retry_s`. The venue and the hold are evidence that is awaited: the order is
decided again as soon as they allow it (08 T-FSM-045). A closed session is waited for in the same way, and the order goes at the
open (§3, ADR-0057). The hard stop and the shields work on.

**While `protection.slow_retry_s` has no value (18, ADR-0057)** there is no slow try. SLOW_RETRY stands with its alert, the time of
the next try is "—" in the alert and on the page, and neither says that a try will come. A newer desired version is still sent, as
in every state of protection.

**The end of a session (ADR-0057)** does not end SLOW_RETRY or CANNOT_PLACE. Both stand until the next session of the contract. On
the expiry day nothing is required after the close (§3), so both end there.

## 4. Shields (REQ-PRT-007 … REQ-PRT-012)

Two shields only. Each system-managed position is protected by exactly one, resolved at
entry from the lane and persisted on the trade (default Day Shield). When
`risk.size_on_full_premium` is off, the shield's `hard_stop_pct` is also the loss fraction the
RiskAuthority sizes an entry on, so a wider stop means a smaller position; when it is on, sizing
uses the full premium (REQ-RSK-002, 30 §3).

### Evaluation order

Every quote of a held contract and every 100 ms timer tick (REQ-PRT-009):

1. **Hard stop** — armed at every age. Stop price = fresh bid (age ≤ 15 s), else broker mark,
   else stale bid; the source is named in the decision. Loss ≥ `hard_stop_pct` → stop ladder
   (reason `<SHIELD>_HARD_STOP`). If the stored level is outside (0, 1), the last valid level
   is used, then the code default, named `SHIELD_HARD_STOP_LEVEL_INVALID` (REQ-PRT-008).
2. **Max hold** — effective max = `max_hold_minutes`. Once the time-stop trail was set (4c, GREEN)
   it is the longer of `max_hold_minutes` and `time_stop_minutes + time_stop_extension_minutes`
   (ADR-0046). So a maximum hold that would end inside the extension ends with the extension, and
   the action runs then, once. The extension never shortens a hold. Action: `market_sell` (stop
   ladder), `breakeven_plus` (target → entry + 1%), or `custom_pct` (target → entry ± custom).
3. Before `time_stop_minutes`: only the target and the hard stop act.
4. At or after `time_stop_minutes`:
   a. **Stale-sell rescue** (when enabled): resting limit > current × (1 + `stale_sell_gap_pct`)
      → market exit through the ladder.
   b. **Soft stop** (when enabled): loss ≥ `soft_stop_pct` → target → entry −
      `soft_stop_modify_pct`.
   c. **Time stop** (fires once): P&L ≥ 0 (GREEN) → target → entry + `time_stop_trail_pct`,
      profit lock set, max hold by rule 2; P&L < 0 (RED) → target → entry +
      `time_stop_negative_trail_pct`.
   d. **Extension loss** (fires once, when enabled): still negative inside the extension
      window → target → entry − `extension_loss_pct`.
5. **Profit lock** blocks any later soft-stop reprice (`PROFIT_LOCKED`). The extension-loss
   rule (4d) is the one named exception: it exists only on the GREEN branch, so a profit lock
   cannot block it.

**One entry price (ADR-0054).** The entry, the loss and the P&L of the rules above are counted from `entry_vwap`, as
the target is (§2): the mean price of everything the trade has bought, also of what it has sold since. `avg_cost`
of the position (10 §3) is the mean price of the lots that are still open. It is shown, and a limit exit that the
owner gives in percent counts from it (§5c). None of the rules above reads it. Which prices count is in 09 §3.

**No price is no breach (ADR-0041).** While there is neither a fresh bid nor a mark nor a stale bid, for
example just after a restart, a rule that reads a price decides nothing. Protection goes on: a target
sell that waited for the stop rules (08 T-FSM-298) is placed, and the rules are judged at the first
price.

**An open trade exits by its own values (ADR-0046).** The rules above and the stop ladder (§5) read every
`shield.*` and `ladder.*` value from the trade's ConfigReceipt, also after a restart. A setting that is
changed while a ladder runs changes nothing in it; the next entry decision takes the new value
(18 §Shields).

Ages are in market time (REQ-PRT-012). Rule state is journaled and restored before the first
evaluation after restart (REQ-PRT-010), so a restart never re-runs a time stop over a profit
lock.

**How the rules are read (ADR-0057).**
- **The age** counts from the first fill. While market time cannot be worked out, for example without a calendar, no rule that
  reads the age decides anything. The hard stop works on. No alert of its own says so yet; the Dashboard names the contract (11 §1).
- **The extension** begins with the time stop, and the state becomes EXTENDED at the next judgement. With 0 minutes there is none. The
  profit lock holds in it.
- **A longest hold that only sets a new target** (`breakeven_plus`, `custom_pct`) is no exit: EXITING is then only the word of the shield,
  and no ladder runs. From then on only the hard stop and the stale-sell rescue act.
- **After a restart** a shield that was EXITING has the state from before, and the rules are judged again. The rescue works on in the same
  session. While it is not certain whether an exit from before the restart still runs, no rule moves the target. The hard stop never waits
  for that.
- **A new target at zero or below** becomes one tick.
- **The excursion** (the highest and the lowest price since the first fill) stands in every record of the shield and in one more when the
  trade is flat. The record says when prices are missing, for example after a restart.

### Defaults (editable in Config → Shields)

| Field | Rapid | Day (default) |
|---|---|---|
| `hard_stop_pct` | 0.20 | 0.60 |
| `time_stop_minutes` | 6 | 15 |
| `time_stop_trail_pct` | 0.03 | 0.05 |
| `time_stop_negative_trail_pct` | 0.01 | 0.02 |
| `time_stop_extension_minutes` | 2 | 5 |
| `extension_loss_enabled` / `extension_loss_pct` | off / 0.06 | off / 0.08 |
| `soft_stop_enabled` / `soft_stop_pct` / `soft_stop_modify_pct` | off / 0.25 / 0.20 | on / 0.30 / 0.25 |
| `max_hold_minutes` / `max_hold_action` / `max_hold_custom_pct` | 10 / market_sell / 0 | 60 / market_sell / 0 |
| `stale_sell_enabled` / `stale_sell_gap_pct` | off / 0.20 | on / 0.20 |

## 5. Stop ladder (REQ-PRT-011)

| Step | Order | Timing |
|---|---|---|
| RUNG0 | LMT at the qualified bid − 2 ticks (rounded down on the grid) | immediately |
| RUNG1–3 | Reprice from the qualified bid − 2 ticks, never above the previous rung. A price that is not lower leaves the order as it is, and only the step advances | every 1 s |
| MKT | Market order | after RUNG3, or immediately when evidence is missing |

**The bid of a rung (REQ-MD-015, ADR-0060).** A rung is priced only from a qualified bid: the bid side of the contract's quote,
present with a size above zero, its source age within `md.exec_quote_max_age_ms` or unchanged while the feed confirms liveness for
that subscription (11 §3a), and of the current feed epoch. The ask is not needed, because a sell is priced from the bid. The 15 s of
`shield.fresh_bid_max_age_s` stay for the stop price that judges a breach (§4) and never price a rung.

Missing evidence → MKT now, named: `LADDER_SKIPPED:NO_FRESH_BID` (no qualified bid),
`LADDER_SKIPPED:NO_VALID_RUNG_PRICE`. What is held is what the ledger says (ADR-0056). The table shows three reprices, the
default of `ladder.reprices`; with another value the market order follows the last one (08 §Stop ladder). A rung the venue does
not accept goes to MKT immediately. Before a MKT flatten, every other working sell of the
allocation is cancelled and confirmed dead; if one cannot be confirmed dead, the market sell
is refused with `MARKET_SELL_REFUSED_LIVE_SELL` (prevents the V1 oversell S868B3C1E). Ladder
state is in memory by design; after a restart the hard stop re-evaluates.

**The ladder starts from every protection state (ADR-0041).** A hard stop does not wait for COVERED. It
also starts while a protective sell is being placed, repaired, replaced or retried, or cannot be
placed at all.

**Clear first (ADR-0041).** The rule for the market order holds for every order of the ladder. Before each
one, every sell of the allocation that can still fill (§1) is cancelled and confirmed dead: the
target, the rung before it, an order that is only on its way. A sell of another trade on the same
contract, and one the engine did not send, are left alone. Only when none rests is there nothing to
wait for, and then the order goes out in the same decision. Between two rungs the reprice is made in
place where `replace_mode` is ATOMIC_AMEND. The target itself is never changed into the first rung in
place, also where the venue could do it: both venues follow one rule, and that costs one answered
cancel. The owner judges it again with the times that M1b measures.

**The quantity (ADR-0041).** An order of the ladder is for the quantity left, or for the room when that is
smaller (§1). When it has filled and quantity is still left, the ladder clears and goes on at the same
step.

**An old rung after a restart (ADR-0057).** An order of a ladder that ran before the restart can still work. When its exit no longer stands,
it is cancelled, also for a trade without a target. That is decided only when the stop, the rules of time, the liquidation window and
an unfinished flatten were each judged with facts of now. Until then the order stays, and what waits names it (`SELL_WOULD_EXCEED_LONG`).
While the journal cannot commit, a sell that is left over like this and is not above the long is not ended by itself: no row of 10 §2 admits that cancel. It works
on, and an exit that is decided ends it. When it is above the long, the excess rule (§1) ends it at once, through `emergency.log` (ADR-0058).

**The lowest limit of a round (ADR-0057).** "Never above the previous rung" means the lowest limit that this round has asked for,
whether that order left or not. After a wait in HELD the step is kept, and this bound with it. When the kept step is RUNG0, no rung stands before
it, and there is no bound. Each new round begins without one (§5b). When the bid has risen while a later rung waited, the bound stays: a sell with a low
limit fills at the bid that is there, and a higher limit could miss it. A sell that is larger than the bid can fill down to its limit, as a market
order would. In a buyback (14 §7), which never goes to the market, a step that waited takes its limit from the fresh ask.

**Held (ADR-0041).** HELD is the one state in which an exit waits. It has a named cause, it raises CRITICAL
`position.exit_not_closed` with what the owner can do, and nothing is sent from it. The ladder goes on
at the step it held:

| Cause | It goes on when |
|---|---|
| A sell of the engine is UNKNOWN, or resolved off-platform under its late-fill watch | It is terminal with evidence, found working (then it is cancelled), or its watch has ended |
| There is no room under the sell bounds, because a sell the engine did not send or one of another trade can still fill, or because the venue named a position below the ledger (§1, ADR-0056) | There is room |
| The contract is set apart (`SELL_OVERLAP`, the excess rule of §1, ADR-0056). The usual cause is a sell of the owner's at the broker, and only the owner can end it | It is no longer set apart |
| The venue is DOWN | It is at least SYNCING |
| After a start or a reconnect the venue's position or its first list of orders is not here (`VENUE_NOT_READY`, 08 §Venue connection, ADR-0056) | The venue has named the position in answer to a question asked since the return, and the list is here or its time has passed; or the owner orders a flatten and confirms it (§5c) |
| The account's submit hold: an earlier submit on the account has no reply (05 §1a) | The comparison of 05 §1a has run |
| No durable record can be written (`NO_DURABLE_RECORD`) | A writer answers again, or `ladder.round_pause_ms` has passed |
| The re-check before dispatch refused the order for another reason than its record, the venue or the hold, for example a second time in a row for the sell bound of a position snapshot that came in between, or for `SELL_OVERLAP`. The first refusal for one of these two gives one try without a pause (08 §Stop ladder "The one try", ADR-0056) | `ladder.round_pause_ms` has passed |

- A cancel without an answer becomes UNKNOWN after `venue.{venue}.ack_timeout_ms` (08 §Order).
- A cancel that the venue refuses while the order still works is decided again every
  `ladder.rung_interval_ms`, with the same alert.
- An order the owner resolved off-platform can still fill. It never lets a step start before its watch
  has ended. Only the venue's word or the end of the contract ends that watch (08 T-FSM-162, 168, 169), so the exit can stay
  HELD until then: a second sell could sell twice. The same holds while a sale of the owner at the broker is assigned to no trade
  and keeps a lost sell of the engine unknown. A confirmed flatten does not end this wait either. The page and the alert say what
  frees the exit: the venue's word or, for such a sale, assigning it. For a lost sell they say: "Intellect cannot sell while this
  order may still fill. To close the position now, sell at the broker. If the lost order fills after that, you are short." (ADR-0056)

## 5b. Rounds (ADR-0041)

One pass from RUNG0 to the market order is a **round**. The market order is not the end when it does
not close the position:

| What happens to the market order | What follows |
|---|---|
| It still works `ladder.market_order_wait_ms` after its release | It is cancelled. The round ends when the cancel is confirmed |
| It is rejected with a temporary or unclassified code, or the venue ends it | The round ends |
| It becomes UNKNOWN | Held, as above. An UNKNOWN order never starts a round (REQ-A-026) |
| It is rejected with a **permanent** code, learned by the reply or by a query | The rounds end (ENDED) |

- **A further round** starts `ladder.round_pause_ms` after the end of the one before, and only for the
  quantity left. It starts at RUNG0 again, from the qualified bid of that moment.
- **The first round that ends without closing the position raises CRITICAL** `position.exit_not_closed`,
  and so does every later one.
- **A permanent code on a rung** still lets the market order of that round go out, because the rung is
  dead and the market order may be accepted. That round is the last one.
- **ENDED** is a named end. The alert says that Intellect will not sell this position by itself and that
  the owner must order the exit again or close it at the broker. The liquidation window starts the
  ladder once more (§5d).
- The rounds end at the close of the contract's session.
- Each HELD, each pause, ENDED and an owner's order over a stop that stood before it repeat their alert
  every 60 s until it is acknowledged or its cause has ended (17 §3).

## 5c. The owner takes over (ADR-0041)

The owner has two exits of the owner's own. `positions.flatten` runs the ladder. `positions.limit_exit`
sends one limit order for the whole open quantity.

Both are allowed under every policy (§6), and each order carries its own mark (§2).

**A limit exit covers only its own quantity.** The position can be larger, because the entry filled further or
the order was for the room only (§1). While the policy keeps the stops, a stop covers the rest. Under any
other policy no stop does, and CRITICAL `position.exit_not_closed` names the uncovered quantity for as long as
that lasts (08 T-FSM-317).

**One rule: the newer decision wins.** A limit exit of the owner's own and an exit that a rule or a flatten
starts can meet. The one that was decided later replaces the other. The order of the journal says which
is later. An exit decision that the journal does not show as older than the owner's order counts as newer.

1. **The engine clears first, for this order too.** The target or the ladder's own order is cancelled
   and confirmed dead before the owner's order is created.
2. **The rounds end when the venue accepts the owner's order,** and not before. A flatten stands until the
   position is flat and no sell can still fill (08 T-FSM-075), or until that moment: the accepted limit
   exit replaces a flatten that was ordered before it.
3. **If that order ends in any way with quantity left** (refused, rejected, cancelled by the owner or the
   venue, expired, or filled while more is held), the ladder goes on with its next round, when a stop
   exit, the liquidation window or a flatten that was not replaced stands. When none stands, protection
   takes the position back and places the target sell again. The same holds when that order closed the
   position and the entry then fills further, while an older sell can still fill (08 T-FSM-292, 293).
4. **A stop after the owner's order.** The hard stop, any other stop exit and the opening of the
   liquidation window replace an owner's order that was given before them, resting or still waiting. It is
   cancelled and confirmed dead, or never created, and the ladder runs from RUNG0. CRITICAL
   `position.exit_not_closed` says so.
   - **An owner's order over a stop that stood already.** It has replaced the rounds. The same standing
     stop does not cancel it again; CRITICAL is raised at once and every 60 s.
   - **A new breach** cancels it: the rule was seen not breached after the owner gave the order, and it is
     breached again; or another rule fires; or the window opens.
   - An owner who wants an order to rest whatever happens sets "You manage" (USER_MANAGED), where no stop
     exists. Only the excess rule (§1) cancels it then, because it could sell more than is held.
5. **A flatten over the owner's own order** cancels that order and runs the ladder.
6. **USER_MANAGED while an exit runs:** the rounds end, the ladder's working order is cancelled, a limit
   exit or a new price that still waits is withdrawn, and CRITICAL `position.exit_not_closed` says that no
   stop protects the position any more, and with TRG off nothing does. A limit exit that can still fill goes
   on, and the alert comes at the takeover then too: that order does not cover what the entry still fills.
   When it ends with quantity left and the policy asks for no protection, a second alert says so (08
   T-FSM-293, 296, 302).
7. **The owner cancels a sell** (`orders.cancel`, `orders.cancel_all`).
   - **A sell the engine placed for itself,** a target or an order of the ladder, also of a flatten. The
     cancel is the command USER_MANAGED with TRG off for that position. Nothing new is placed, an exit
     that runs ends, and CRITICAL says that nothing protects the position. Any other meaning would have the
     engine place the order again at once.
   - **A cancel that the venue refuses or that is withdrawn** is decided again after
     `ladder.rung_interval_ms`, here and in point 6, until the order is dead.
   - **The owner's own limit exit.** The cancel ends that order, point 3 holds, and the policy stays.
   - **Cancel all** does this for each order it cancels. It cancels orders, not exits: an exit without a
     working order, in a pause or HELD, goes on, and the confirmation names it.
8. **The owner changes an order** (`orders.modify`).
   - **A target:** a newer version of the desired protection, reason `OWNER_MODIFY` (§2).
   - **An order of the ladder:** refused with `ORDER_OF_RUNNING_EXIT`. The owner has the flatten, the limit
     exit and the cancel.
   - **The owner's own limit exit:** a cancel and a new limit exit at the new price (08 T-FSM-314). It
     counts as ordered at that moment. Its quantity is always the whole open quantity.
9. **A flatten and a restart.** A flatten that was accepted and is not finished is taken up again after a
   restart in the same session of the contract, under every policy. The engine reads it from the
   journaled command. It first looks up every order of the position, and only then decides the exit
   anew: a decision taken up again, never an order sent again. No protective sell is placed before that.
   When a limit exit of the owner's is found working, the order of the two commands decides. One ordered
   after the flatten has replaced it. One ordered before it is cancelled, as in point 5. In a later
   session the flatten is dropped, with CRITICAL `position.exit_not_closed`. It is finished when the
   position is flat and no sell can still fill, when an accepted limit exit ordered after it replaced it, when the owner set
   USER_MANAGED after it or cancelled an order of its ladder, or when the session closed. While nothing is open the flatten
   waits; the next entry fill goes to it, not to protection.
   - **A flatten while the broker has not said what is held (ADR-0056).** After a start or a reconnect an exit can be HELD
     because the venue has not named the position (08 §Venue connection). A flatten that the owner orders then
     goes at once, after this confirmation: "The broker has not confirmed what you hold. If you already sold there, this
     sale opens a short position." Without the confirmation it waits like every exit.
     Flatten all asks once, with the same words and with each position that waits for this reason by name. Without the confirmation
     these wait, and the others are sold.
     When a position begins to wait for this reason after the command was given, the page asks then, by itself, once for all that wait.
     The confirmation holds until the engine stops, also over a further return of the link. After a restart the flatten is taken up
     again without it.
10. **A limit exit that still waited when the engine stopped** is not taken up again. No order of it
    exists, and its price may be old. CRITICAL `position.exit_not_closed` says so.
11. **How this is read (ADR-0057).** A rule that was breached while another exit ran, and that never decided one, counts once as newer
    than the owner's order. A stop that stood before the owner's order and has recovered since still stands for the next round (08
    T-FSM-292), after a restart only while it is still breached. A limit of the owner that lies between two price steps goes up to the next one.
    A takeover and a flatten that the owner orders while the journal is dead outlive a restart too, and so does the end of a flatten. After a
    start a flatten is not finished because the ledger is empty: the fills and the position have to be there first (10 §2).
12. **Handing a position back can sell it at once (ADR-0057).** The rules of §4 count from the first fill, also for the time in which
    the owner managed the trade. A trade that is older than its longest hold is therefore sold at once. When one of these rules would sell
    at that moment, the page says so before the owner confirms. When the engine cannot tell, the page says "not known", never "nothing"
    (`hand_back`, 19 §4, ADR-0058).

**A short that a late sell left (ADR-0053).** A sell that fills after everything was sold leaves the account
short, and the open quantity of the trade is below zero (08 T-FSM-138, 139).

- **The engine never buys it back by itself,** and no target, stop or liquidation window acts on it. CRITICAL
  `trade.fill_after_terminal` or `trade.fill_after_final` tells the owner.
- **The owner closes it with `positions.limit_exit`.** On a short this command is one limit buy for the whole
  short quantity, at the owner's price and in every safety state (16 §7). It is sent only when the checks of 14 §7
  "Pre-order checks before every buyback rung" hold, all but the one on the price, and a check that
  fails refuses the command with its reason. For this buy, "the leg" in them is the short of the trade. No other
  buy that can still fill may stand on the key, one under a late-fill watch included.
- **It is never sent for more than the short.** So `OPPOSING_ALLOCATION_ON_CONTRACT` does not refuse it. When the
  short becomes smaller than what the buy can still fill, the buy is cancelled at once. The cancel needs time, and
  the buy can fill first. Then the account is long: CRITICAL `protection.gap` says so, and that quantity is
  protected at once under the trade's policy, as after an entry fill (08 T-FSM-043).
- **Its life.** This buy is no step of the stop ladder and no protection, so no row of 08 §Protection or §Stop
  ladder speaks of it. It waits for no sell, and the quarantine of the excess rule (§1) does not hold it back.
  While it can still fill, a second one is refused with `BUYBACK_COMPETING_ORDER`. The owner can cancel it; a new
  price is a cancel and then a new buy with the same checks. When it ends and a short is left, nothing more is sent,
  CRITICAL `position.exit_not_closed` says so, and the owner orders again. After a restart one that works goes on,
  and one that has no order yet is dropped.
- **A flatten only sells.** On a short it is refused with `SELL_WOULD_EXCEED_LONG`, and
  `positions.flatten_all` leaves the short out and names it.

## 5d. The liquidation window (ADR-0041, decision D-23)

The window opens `expiry.liquidation_offset_min` before the contract's calendar close (11 §1) on its
expiry day and lasts until that close.

| Position | In the window |
|---|---|
| A single-leg long with automatic close (SYSTEM_MANAGED or PROTECTION_ONLY, §6), SPY, QQQ or SPXW | Exited through the ladder, reason `LIQUIDATION_WINDOW` |
| The same on a cash-settled class whose lane holds to settlement (`lane.{lane}.hold_to_cash_settlement`) | Not sold by the window. Its target, hard stop and shields work on until the close |
| USER_MANAGED or UNRESOLVED | Not sold. CRITICAL `position.owner_managed_at_expiry` when the window opens or the position comes into it, and a line on the Positions page |
| A spread | Its own rules (14, 09 §5a) |

- **Held at the opening or later inside it.** The rule is a state, not a moment. A position that is
  opened, adopted or given back to the engine inside the window is exited too, and so is one that the
  engine finds when it starts inside the window. Such a position gets no target sell first.
- **No entry that the window would sell at once.** While the window is open, an entry for a position that
  the window would exit is refused with `TRADE_WINDOW_CLOSED`, automated or manual. Preflight shows it, and
  the re-check before dispatch judges it again (REQ-API-009). An entry that the window would not sell, held
  to settlement or USER_MANAGED, is judged by the usual gates only.
- **An entry that already rests (ADR-0046).** When the window opens, or the engine starts or resumes
  inside it, every entry order that can still fill, automated or manual, is cancelled if the window would
  exit its position; so is the rest of a partly filled one (08 T-FSM-341). The reason is
  `TRADE_WINDOW_CLOSED`, and for a manual entry `order.entry.cancelled` tells the owner. A cancel that is
  refused or withdrawn is decided again after `ladder.rung_interval_ms`, for as long as the order can fill,
  and an UNKNOWN entry is cancelled as soon as it is found working. A fill that comes before the cancel is
  confirmed is exited at once by the first point of this list. An entry that the window would not sell,
  and the entry of a spread, is left to work.
- **A policy that is changed inside the window (ADR-0046)** is judged by its new value at once. One with
  automatic close: the position is exited and an entry that rests is cancelled. USER_MANAGED: the entry
  works on, and a cancel that was already sent is not taken back.
- **The owner's limit exit.** The opening of the window replaces one that was ordered before it (§5c). One
  that the owner orders inside the window rests; when it ends with quantity left, the ladder runs.
- **The clock and the calendar (ADR-0057).** Once open for a contract, the window stays open until its session ends, also when the clock of the
  computer is set back while the app runs. While the calendar is not known the window does not open, and here too no alert of its own says so yet. When a stop is breached in the same
  moment, the exit has the reason of the stop.
- **One more start after a permanent rejection.** A ladder that had ended before the window opened is
  started once more when it opens, and only once. A ladder that ends inside the window is not started
  again by it.
- **Not closed at the calendar close.** The trade goes to EXPIRY_PENDING_SETTLEMENT, from OPEN and from
  EXITING, with CRITICAL `position.exit_not_closed`. For SPY and QQQ the alert says that an option in
  the money can be exercised. **To be checked with each broker in M1b:** whether it exercises such an
  option by itself, and whether it sells an expiring position by itself before the close (31 §5a).

## 5a. Time in force (ADR-0040)

Every order the engine sends is a **day order**: it works until the end of the session it was sent
in and no longer. An order sent while no session of its contract is open belongs to the next session
and ends with it. No order rests at a broker beyond that session.

| Order class | Time in force |
|---|---|
| Entry, automated or manual | Day. The lane's `order_timeout_s` cancels an automated entry earlier: what has filled by then stays and is protected, the rest is cancelled, and a restart does not start the time anew (08 "The time of an entry", ADR-0056) |
| Target, and every repriced target | Day |
| Stop ladder: limit rungs and the market order | Day |
| Owner's exit | Day |
| Spread combination, entry and close; the buy-back of one leg (14 §7) | Day |

The adapter declares how its venue names a day order and in which sessions it works
(REQ-A-031, T-CONF-033 in 31 §4). The time in force is part of the order's record. A venue gets
no entry whose position could need an order class that the venue cannot take as a day order
(REQ-A-031): a single-leg entry needs the rows entry, target, stop ladder and owner's exit, a spread
also the combination. So no position arises there that could not be left. The buy-back of one leg has
its own conditions (14 §7). An exit is never withheld because of its time in force. Outside a session
it waits for the open because of the session (§3, session guard).

## 6. Management policy (REQ-PRT-013)

| Policy | Target sell | Shields / ladder | Reprice | Auto close |
|---|---|---|---|---|
| SYSTEM_MANAGED | yes | yes | yes | yes |
| PROTECTION_ONLY | yes | yes | yes | yes |
| USER_MANAGED | only when owner enabled TRG | no | no | no |
| UNRESOLVED | no (alert only) | no | no | no |

**The table is about what the engine does by itself (ADR-0041).** An exit the owner commands, a flatten or a
limit exit, is allowed under every policy and runs as §5c says.

USER_MANAGED and UNRESOLVED positions are still displayed, reconciled and alerted when
unprotected; the system never treats missing protection as permission to act.

**The net under the rows (ADR-0041).** A state that is wrong cannot report itself. The invariant
`unprotected_exposure_seconds_over_budget` (20) is therefore judged from facts, and never from the state
of protection or of the stop ladder. It is judged every second, after the rows of that moment, for each
allocation of a single-leg long, while the contract's session is open, in HALTED too. In REPLAYING after a
Resume its time stands still. Only sells of the engine count:

| Sell | What it covers |
|---|---|
| A protective sell | Its remaining quantity, from its release until its end or the release of its cancel; again from the moment the venue has refused that cancel and the order is found working |
| An order of the ladder | The whole position, from its release until its end |
| The owner's own limit exit | The same while the policy keeps the stops; under any other policy its remaining quantity |
| One of these in CREATED | What it covers after its release, for at most `journal.hang_limit_ms` |
| One that is UNKNOWN or under a late-fill watch | Nothing |

Time without full cover counts in one stretch while the policy asks for protection, and under any other
policy while the owner has not been told. When it passes the critical limit and the owner has not been
told, CRITICAL `protection.gap` says that the position is not covered and that no alert has said why. The
owner has been told when
- `protection.gap`, `protection.replace_stuck` or `position.exit_not_closed` is open for that allocation (the
  alert of 08 T-FSM-363 does not count here: it says nothing about the cover, ADR-0053), or
- the policy asks for no protection, and an alert said so with or after the latest of these: the position last
  became flat, an exit of it was last decided, the policy last changed to one that asks for no protection. If
  none of them has happened, an alert since its entry was ordered counts. For the first opening of a manual
  trade the ticket says it (28), and for an imported position or a late fill their own alert.

**After an alert that said why (ADR-0060).** When an alert of the first point above closes while the position is still not fully
covered, the time in which the owner was not told counts from that close, so the net speaks only when the critical limit has passed
since then. This holds only after such an alert stood, and not after a cause that ended below the limit. Without it the sell that
follows such an alert would be called a fault in the moment before it leaves. The block of 16 §7 counts from the first moment without
full cover and does not wait.

The net sends and changes no order. Its alert closes by these facts too, and never by a state (17 §3).

## 7. Venue states and protection (REQ-PRT-014)

Protection actions are allowed from venue SYNCING onward; new entries need READY. While a
venue is DOWN, the last protective orders remain at the broker; on reconnect, the protection
sweep re-checks every ExposureKey before READY.

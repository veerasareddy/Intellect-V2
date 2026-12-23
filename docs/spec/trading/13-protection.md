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
                      SUBMITTING, UNKNOWN, ACKED, PARTIAL, CANCEL_PENDING, REPLACE_PENDING;
                      one native order under a pending certified ATOMIC_AMEND counts
                      max(remaining_old, remaining_new) once (ADR-0012 §1, R01)
```

- `uncovered > 0` → GAP: place or resize now (REQ-PRT-001).
- `uncovered < 0` → OVER: cancel the excess and raise `protection.over` (REQ-PRT-003).
- A new or larger sell is refused with `SELL_WOULD_EXCEED_LONG` when `executable_sell_qty`
  would exceed `open_qty`, or when the sum over the ExposureKey would exceed the sell bound
  (REQ-PRT-015, REQ-PRT-017). This is the anti-oversell rule; it does not depend on which
  orders Intellect chooses to count as coverage.
- If the sum is **already** above the long, protection enters OVERLAP_DETECTED (ADR-0012 §2):
  quarantine, cancel all but the oldest acked sell, send nothing new, CRITICAL
  `protection.sell_overlap` (REQ-PRT-018).
- **Sell bound (R09, REQ-PRT-017).** `sell_bound = ledger_long` (execution-confirmed), further
  limited by `broker_long` **only when** that broker position was observed after the last
  execution on the ExposureKey. A snapshot older than the newest fill never blocks protection:
  BUY 200 confirmed with the last snapshot still showing 0 → protective SELL 200 goes out at
  once, and the trace records `bound_source=ledger, snapshot_stale`. A fresh snapshot below the
  ledger caps new sells at the broker quantity and starts RECONCILING.
- A partially filled protective order is live coverage for its remaining quantity
  (REQ-PRT-002). V1 once recorded such an order as terminal, which let a second sell stack.
- Exits are not subtracted twice: `open_qty` already reflects confirmed exit fills.

## 2. Desired protection

| Field | Source |
|---|---|
| `qty` | `required_qty` |
| `type` | LMT for the target; LMT or MKT during the stop ladder |
| `price` | `entry_vwap × (1 + target_pct)` snapped **up** to the tick grid; `target_pct` read from the trade, never re-read from config (REQ-A-020) |
| `version` | Monotonic per trade; a newer desired state supersedes any older one |
| `reason` | `FILL_PROTECTION`, `SHIELD_REPRICE`, `SOFT_STOP`, `TIME_STOP_PROFIT_LOCK`, `EXTENSION_LOSS`, `HARD_STOP`, `MAX_HOLD`, `STALE_SELL_RESCUE`, `OWNER_MODIFY` |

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
| `ATOMIC_AMEND` | Amend the working order; on reject the old order stays (T-FSM-038) | Continuous; fills can never exceed the original quantity |
| `BROKER_CANCEL_REPLACE` | One venue request; the venue kills the original before the replacement is live and reduces it by raced fills. Not used by a venue today (above) | Continuous at the venue |
| `CANCEL_THEN_PLACE` | Cancel → wait for CANCELLED or FILLED → place for the remaining open qty | Absent for the wait, bounded by `protection.replace_gap_max_ms` (2,000 ms); stuck → UNKNOWN, quarantine, `protection.replace_stuck` (REQ-PRT-016) |

Rules for every venue:
- A price change smaller than one tick is not sent (prevents IBKR Error 201 "invalid price"
  on a re-amend about 200 ms after placement).
- Two executable sells for the same quantity never exist at once; the earlier
  place-new → cancel-old method is withdrawn (review B02).
- A stop decided while a CANCEL_THEN_PLACE replacement is waiting starts its ladder only after
  the old order is confirmed dead (§5).

Unknown state places nothing and names the missing evidence (REQ-PRT-005):
`PROTECTION_STATE_UNKNOWN:{no_target | no_contract_mapping | venue_not_syncing | order_unknown}`.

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
2. **Max hold** — effective max = `time_stop_minutes + extension_minutes` when the time-stop
   trail was set, else `max_hold_minutes`. Action: `market_sell` (stop ladder),
   `breakeven_plus` (target → entry + 1%), or `custom_pct` (target → entry ± custom).
3. Before `time_stop_minutes`: only the target and the hard stop act.
4. At or after `time_stop_minutes`:
   a. **Stale-sell rescue** (when enabled): resting limit > current × (1 + `stale_sell_gap_pct`)
      → market exit through the ladder.
   b. **Soft stop** (when enabled): loss ≥ `soft_stop_pct` → target → entry −
      `soft_stop_modify_pct`.
   c. **Time stop** (fires once): P&L ≥ 0 (GREEN) → target → entry + `time_stop_trail_pct`,
      profit lock set, max hold extended; P&L < 0 (RED) → target → entry +
      `time_stop_negative_trail_pct`.
   d. **Extension loss** (fires once, when enabled): still negative inside the extension
      window → target → entry − `extension_loss_pct`.
5. **Profit lock** blocks any later soft-stop reprice (`PROFIT_LOCKED`). The extension-loss
   rule (4d) is the one named exception: it exists only on the GREEN branch, so a profit lock
   cannot block it.

Ages are in market time (REQ-PRT-012). Rule state is journaled and restored before the first
evaluation after restart (REQ-PRT-010), so a restart never re-runs a time stop over a profit
lock.

### Defaults (editable in Config → Shields)

| Field | Rapid | Day (default) |
|---|---|---|
| `hard_stop_pct` | 0.20 | 0.60 |
| `time_stop_minutes` | 6 | 15 |
| `time_stop_trail_pct` | 0.03 | 0.05 |
| `time_stop_negative_trail_pct` | 0.01 | 0.02 |
| `time_stop_extension_minutes` | 2 | 5 |
| `extension_loss_enabled` / `extension_loss_pct` | off / 0.06 | off / 0.08 |
| `soft_stop_enabled` / `soft_stop_pct` / `soft_stop_modify_pct` | on / 0.25 / 0.20 | on / 0.30 / 0.25 |
| `max_hold_minutes` / `max_hold_action` / `max_hold_custom_pct` | 10 / market_sell / 0 | 60 / market_sell / 0 |
| `stale_sell_enabled` / `stale_sell_gap_pct` | off / 0.20 | on / 0.20 |

## 5. Stop ladder (REQ-PRT-011)

| Step | Order | Timing |
|---|---|---|
| RUNG0 | LMT at fresh bid − 2 ticks (rounded down on the grid) | immediately |
| RUNG1–3 | Reprice from the fresh bid − 2 ticks, never above the previous rung | every 1 s |
| MKT | Market order | after RUNG3, or immediately when evidence is missing |

Missing evidence → MKT now, named: `LADDER_SKIPPED:NO_FRESH_BID`,
`LADDER_SKIPPED:NO_VALID_RUNG_PRICE`, `LADDER_TO_MKT:POSITION_NOT_SEEN`. A rung the venue does
not accept goes to MKT immediately. Before a MKT flatten, every other working sell on the
ExposureKey is cancelled and confirmed dead; if one cannot be confirmed dead, the market sell
is refused with `MARKET_SELL_REFUSED_LIVE_SELL` (prevents the V1 oversell S868B3C1E). Ladder
state is in memory by design; after a restart the hard stop re-evaluates.

## 6. Management policy (REQ-PRT-013)

| Policy | Target sell | Shields / ladder | Reprice | Auto close |
|---|---|---|---|---|
| SYSTEM_MANAGED | yes | yes | yes | yes |
| PROTECTION_ONLY | yes | yes | yes | yes |
| USER_MANAGED | only when owner enabled TRG | no | no | no |
| UNRESOLVED | no (alert only) | no | no | no |

USER_MANAGED and UNRESOLVED positions are still displayed, reconciled and alerted when
unprotected; the system never treats missing protection as permission to act.

## 7. Venue states and protection (REQ-PRT-014)

Protection actions are allowed from venue SYNCING onward; new entries need READY. While a
venue is DOWN, the last protective orders remain at the broker; on reconnect, the protection
sweep re-checks every ExposureKey before READY.

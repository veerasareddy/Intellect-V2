# 13 — Protection and Shields

Protection is the AccountAuthority's first job. Every rule here runs on the account's own
thread (REQ-PRT-006) and expresses exits as **desired state**; the protection module alone
turns desired state into venue commands (REQ-A-009).

## 1. Coverage formula

```
required_qty = attributable_open_qty − confirmed_exit_qty           (per ExposureKey, per trade)
working_qty  = Σ remaining qty of live protective orders
               (states ACKED, PARTIAL, REPLACE_PENDING, CANCEL_PENDING)
uncovered    = required_qty − working_qty
```

- `uncovered > 0` → GAP: place or resize now (REQ-PRT-001).
- `uncovered < 0` → OVER: cancel the excess and raise `protection.over` (REQ-PRT-003).
- A partially filled protective order is live coverage for its remaining quantity
  (REQ-PRT-002). V1 once recorded such an order as terminal, which let a second sell stack.
- Attribution is per trade: two trades on the same contract keep separate obligations; the
  whole broker position is never assigned to one trade.

## 2. Desired protection

| Field | Source |
|---|---|
| `qty` | `required_qty` |
| `type` | LMT for the target; LMT or MKT during the stop ladder |
| `price` | `entry_vwap × (1 + target_pct)` snapped **up** to the tick grid; `target_pct` read from the trade, never re-read from config (REQ-A-020) |
| `version` | Monotonic per trade; a newer desired state supersedes any older one |
| `reason` | `FILL_PROTECTION`, `SHIELD_REPRICE`, `SOFT_STOP`, `TIME_STOP_PROFIT_LOCK`, `EXTENSION_LOSS`, `HARD_STOP`, `MAX_HOLD`, `STALE_SELL_RESCUE`, `OWNER_MODIFY` |

## 3. Converging the venue to desired state (REQ-PRT-004)

| Venue | Change method | Rationale |
|---|---|---|
| IBKR | Amend in place (same order ID) | No gap in coverage |
| Tastytrade, Schwab, Tradier | Place new → wait for ack → cancel old | Never a moment with zero live sells |

Rules for every venue:
- A price change smaller than one tick is not sent (prevents IBKR Error 201 "invalid price"
  on a re-amend about 200 ms after placement).
- A change to **both** quantity and price is a cancel-replace, never an amend.
- During place-then-cancel, `working_qty` counts only the old order until the new one is
  acked, so OVER is never raised by the overlap.
- An amend rejected by the venue leaves the old order working (T-FSM-038) and is retried on
  the next desired-state version.

Unknown state places nothing and names the missing evidence (REQ-PRT-005):
`PROTECTION_STATE_UNKNOWN:{no_target | no_contract_mapping | venue_not_syncing | order_unknown}`.

## 4. Shields (REQ-PRT-007 … REQ-PRT-012)

Two shields only. Each system-managed position is protected by exactly one, resolved at
entry from the lane and persisted on the trade (default Day Shield).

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

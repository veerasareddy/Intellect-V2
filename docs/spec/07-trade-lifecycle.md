# 07 — Trade Lifecycle

This document shows how a trade moves through the system end to end. The state machines
themselves (with transition tables and test IDs) are in 08-state-machines.

## 1. Automated single-leg trade (SPX example)

```mermaid
sequenceDiagram
  autonumber
  participant MH as MarketHub
  participant SG as SignalEngine (pure)
  participant PG as PortfolioGuard
  participant AA as AccountAuthority (ibkr:paper:DU…)
  participant J as Journal
  participant V as IBKR adapter
  participant N as Notify / UI
  MH->>SG: bar close SPXW:SPX:20261112:5900:C (2m)
  SG->>SG: OSS trigger → lane spx_oss_call_2m rules → strike Δ0.30 → VOG GO → size 10
  SG->>AA: EntryIntent(decision_id, contract, qty 10, limit 4.00, shield DAY, target 3%)
  AA->>PG: budget slice check (local lease)
  AA->>J: TradePlanned + OrderCreated(ENTRY, order_id, native identity: IBKR order_id from nextValidId, orderRef)
  J-->>AA: durable_seq covers OrderCreated (ADR-0011)
  AA->>V: PlaceOrder BUY 10 @ 4.00
  V-->>AA: Ack
  V-->>AA: Fill exec_id=E1 qty 4 @ 4.00
  AA->>J: ExecutionConfirmed + LedgerEntry(BUY) + ProtectionObligated(4) + OrderCreated(PROTECT)
  J-->>AA: durable_seq (one flush covers the fill and the protective order)
  AA->>V: PlaceOrder SELL 4 @ 4.20 (PROTECT; 4.00 × 1.03 = 4.12 snaps up to the 0.10 tick)
  AA->>N: positions / protection deltas, alert order.entry.partial
  V-->>AA: Fill exec_id=E2 qty 6 @ 4.00
  AA->>J: ExecutionConfirmed + LedgerEntry(BUY) + ProtectionResized(10) + OrderReplaceRequested
  J-->>AA: durable_seq
  AA->>V: Resize PROTECT → SELL 10 @ 4.20 by replace_mode (amend if certified, else cancel → confirm → place 10)
  Note over AA: shields evaluate on every quote of the held contract + 100 ms timer
  V-->>AA: Fill exec_id=E3 SELL 10 @ 4.20
  AA->>J: ExecutionConfirmed + LedgerEntry(SELL, FIFO) 
  AA->>V: QueryPosition(ExposureKey)
  V-->>AA: position 0 (broker-zero evidence)
  AA->>J: TradeFlat + Receipt v1 PROVISIONAL
  V-->>AA: CommissionReport E1,E2,E3
  AA->>J: LedgerEntry(FEES) + Receipt v1 FINAL + TradeClosedFinal + WealthPosting(TRADE_PNL)
  AA->>N: receipt.final, trade.final alert
```

Key rules shown:
- Protection starts at the **first** fill, not when the entry completes (REQ-PRT-001).
- No venue byte leaves before its journal record is durable (REQ-A-013).
- Protection grows with fills through the venue's certified `replace_mode`; two sells able to
  fill the same quantity never exist at once (REQ-PRT-004, REQ-PRT-015).
- Closure needs broker-zero evidence, every order terminal and final fees (REQ-ACC-006).
- The wealth posting is written in the same journal transaction as `TradeClosedFinal`
  (REQ-WM-002).

## 2. Decision pipeline (before any trade exists)

```mermaid
flowchart LR
  S[Signal] --> G1[Session & window] --> G2[Signal cooling] --> G3[Strategy rules]
  G3 --> G4[Strike selection] --> G5[VOG] --> G6[Sizing] --> G7[Risk rails] --> G8[Mode]
  G8 -->|all PASS| AP[APPROVED → EntryIntent]
  G1 & G2 & G3 & G4 & G5 & G6 & G7 & G8 -->|any FAIL| SU[SUPPRESSED reason + evidence]
```

Every gate records PASS, FAIL or SKIP with its values in the Decision record
(REQ-SIG-006). A SUPPRESSED decision never creates a trade (REQ-A-021).

## 3. Manual trade

1. Owner selects contract and parameters on the Manual page.
2. UI calls `POST /v1/orders/preflight` → engine returns checks and a single-use token.
3. Owner confirms (or Quick mode skips the dialog) → `POST /v1/orders` with the token.
4. AccountAuthority creates the trade with origin `MANUAL`, policy `USER_MANAGED`.
5. Fills follow the same path as an automated trade, except: no shield rules and no
   automatic exits. When the owner turned **TRG** on, a target sell is attached at
   `entry × (1 + target%)`, snapped up to the tick grid (REQ-PRT-013).
6. The owner can switch the position to `PROTECTION_ONLY` (`PUT /v1/positions/{key}/policy`);
   shields then apply from that moment.
7. Manual orders are never held back by Dry Run (REQ-DRY-005).

## 4. Spread trade

```mermaid
sequenceDiagram
  participant UI
  participant AA as AccountAuthority
  participant V as Venue adapter
  UI->>AA: place_spread (iron condor, 4 legs, net credit 1.20)
  AA->>AA: venue capability: native combo? 
  alt combo supported
    AA->>V: PlaceComboOrder (one order, 4 legs)
    V-->>AA: leg fills (per leg exec ids)
    AA->>AA: plan OPEN when all legs filled in ratio
  else not supported
    AA-->>UI: REJECTED COMBO_UNSUPPORTED (no legging)
  end
  Note over AA: take-profit 50%, stop-loss 100%, EOD (calendar close − 10 min), gamma and breach shields
  AA->>V: PlaceComboOrder (close)
  V-->>AA: leg fills, close price validated 0 ≤ p ≤ width + tolerance
  AA->>AA: FLAT_PENDING_FINAL → CLOSED_FINAL, P&L from per-leg executions
```

If leg quantities diverge at any point, the plan enters `LEG_EXPOSURE_ALERT`
(REQ-SPR-007); the owner decides the repair.

## 5. Dry Run trade

1. Same decision pipeline as §2. The Mode gate notes `book = DRY`.
2. AccountAuthority routes the EntryIntent to the **SimBroker** account for the DRY book.
3. SimBroker fills instantly at the intent limit; the trade closes at the same price
   (REQ-DRY-003).
4. Records are journaled in the DRY book; Analytics, Spreads and Trade Story show them with 🧪; Portfolio, wealth and
   reconciliation never see them (REQ-DRY-004).
5. Operational alerts carry the 🧪 DRY RUN badge (REQ-DRY-006).

## 6. Restart in the middle of a trade

| State at crash | After restart |
|---|---|
| Entry working, partial fill | Journal replay restores the trade as OPEN with filled qty; venue lookup by native identity returns the entry's true state; protection is checked against required qty and repaired if short |
| Protection placed but not acknowledged | Lookup by native identity: found → adopt. Not found → the sell stays UNKNOWN and counts as executable (no second sell, REQ-PRT-015); it is placed again only after PROVEN_NOT_ACCEPTED or venue terminal evidence. The gap is alerted CRITICAL (`order.unknown`) |
| Shield time stop already fired (profit lock) | Shield state restored from the journal before the first evaluation, so the time stop does not fire again (REQ-PRT-010) |
| Exit ladder mid-rung | Ladder state is intentionally not persisted; on restart the hard stop re-evaluates; if still triggered, the ladder restarts at RUNG0 from the fresh bid |
| Position flat but fees pending | Trade stays FLAT_PENDING_FINAL; fee timeout continues from the journaled flat time |

## 7. What the owner sees at each stage

| Stage | UI | Alert |
|---|---|---|
| Decision suppressed | Tracking → decision log and blocked-signal statistic | `strategy.suppressed` (info lane, throttled) |
| Entry submitted | Manual working orders row | `order.entry.submitted` |
| Partial fill | Qty shows `x6 (4/10)` | `order.entry.partial` |
| Protection working | 🛡 covered badge | `protection.working` |
| Shield action | Shield badge shows next rule and ETA | `shield.action` |
| Flat | Receipt PROVISIONAL in Portfolio | `trade.provisional` |
| Closed final | Receipt FINAL, wealth updated | `trade.final` |
| Late correction | Receipt REVISED v2 with diff | `trade.revised` |

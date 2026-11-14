# Wireframe — Positions (REQ-UI-026)

> **Status 2026-11-13:** layout superseded by the V1 UI in `ui-v1/` (ADR-0013, spec 28 §1). The
> control inventory below stays the checklist for behaviour; 29-parity-register maps each
> control to its V1 page.


Single-leg exposure only. Spreads live in the Spread Manager.

```
┌──────────────────────────────────────────────────────────────────────────────────────────────┐
│ Positions  [PAPER]                                          [✕ Cancel All]  [⚡ Flatten All] │
├────────────────┬───────────────┬───────────────┬────────────────────┬────────────────────────┤
│ NET P/L        │ POSITIONS     │ WORKING       │ IF TARGETS FILL    │ TIME TO CLOSE          │
│ +$1,240.00     │ 3             │ 2             │ +$2,180.00         │ 5h 18m                 │
├────────────────┴───────────────┴───────────────┴────────────────────┴────────────────────────┤
│ Trade#   Contract   Qty  Entry  Bid   Ask   P/L%    P/L$     Protection     Shield              Policy   │
│ T-91AC2D SPX 5900C  10   4.00  4.30  4.40  +7.5%  +$300  🛡 covered 5.00  DAY · time stop 6m12s  System ⋯ │
│   ▮▮▮▮▮▯▯▯▯▯ 30% to target         └ SELL 10 @ 5.00 ACKED   [Modify][✕]         [Limit][Market]│
│ T-3BB8E1 SPY 590P   20   1.10  1.02  1.04  −7.3%  −$160  🛡 12/20 partial RAPID · hard stop 0.88 System ⋯ │
│ T-77D0F4 ES 5925C    2   8.50  9.25  9.50  +8.8%  +$75   ⚠ no sell — user managed —          👤 User ⋯ │
└──────────────────────────────────────────────────────────────────────────────────────────────┘
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Hero strip | Net P/L, positions, working, if-targets-fill, time to 16:00 ET | values, absent | — | REQ-UI-026 |
| Cancel All / Flatten All | Confirm dialog with counts; cancelling a system-managed protective sell makes that position user managed | enabled, disabled | Enter | REQ-UI-026 |
| Position row | Trade# (opens Trade Story), contract (👁), qty, entry, bid, ask, P/L % and $, progress to target | rows, empty | Enter | REQ-UI-026 |
| Nested order rows | Working orders of that trade under it: role, qty, partial `(4/10)`, limit, state, Modify, Cancel | rows | Enter | REQ-UI-026 |
| Protection badge | `🛡 covered`, `🛡 n/m partial`, `⚠ no sell` with reason (placing / user managed / venue down) | 3 | — | REQ-UI-026 |
| Shield cell | DAY or RAPID + next rule + ETA + hard-stop level; `CLOSING · RUNG2` during the ladder; `🔒 locked` | armed, closing, locked, none | — | REQ-UI-026 |
| Policy menu | System managed / Protection only / User managed, each with one-line meaning | 3 | Enter | REQ-UI-026 |
| Limit exit | Dialog with Bid/Mid/Ask fill; modifies the existing sell (never a second one) | enabled, disabled with reason | Enter, Esc | REQ-UI-026 |
| Market exit | Confirm; exit ladder bid − 2 ticks → MKT | enabled, closing | Enter | REQ-UI-026 |

States: no positions ("No open positions — Manual or a strategy lane opens one"), venue down (row tagged `IBKR DOWN`, actions disabled with reason), reconciling (`⟳ RECONCILING engine 10 · broker 8`).

Removed from V1: session intelligence cards (they repeated Dashboard and Tracking), spread rows.

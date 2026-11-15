# Wireframe — Spread Manager (REQ-UI-027 … REQ-UI-031, REQ-SPR-008 … REQ-SPR-011)

> **Status 2026-11-13:** layout superseded by the V1 UI in `ui-v1/` (ADR-0013, spec 28 §1). The
> control inventory below stays the checklist for behaviour; 29-parity-register maps each
> control to its V1 page.


Everything multi-leg, and nothing else. Spreads follow the wealth plan of their lane.

```
┌──────────────────────────────────────────────────────────────────────────────────────────────┐
│ Spread Manager  [PAPER]   1 open · +$100.00 · plan WM235K        [Ticket][Open 1][Tracking][Logs] │
├──────────────────────────────────────────────────────────────────────────────────────────────┤
│ TICKET                                                                                        │
│ Structure [Put credit][Call credit][Iron condor][Debit spread]   (straddle/strangle off in config) │
│ Instrument [SPX ▾]  Expiry 11/12  Short Δ [.10][.15][.20][.25][.30]  Width [5][10][15][20][25] │
│ ┌ LEGS ─────────────────────────────┐  ┌ PAYOFF AT EXPIRY ───────────────────────────────┐   │
│ │ SELL 5850P  Δ .15  1.95 / 2.05    │  │      ____________                                │   │
│ │ BUY  5845P  Δ .12  0.75 / 0.85    │  │     /    max profit $1,560                       │   │
│ └───────────────────────────────────┘  │ ___/ breakeven 5,848.80   max loss −$4,940        │   │
│ CHAIN 1.10 / MID 1.20 → NET [−][1.20][+] CR → TARGET 0.60 (50%)                            │   │
│ Qty 13  ← WM235K sizing $5,000 ÷ max loss $380 per unit     Broker [IBKR ▾] native combo ✓  │   │
│ Exits: TP 50% · SL 100% · EOD 15:50 · gamma 30 min · breach warn 3 strikes                  │   │
│ [                 SELL PUT CREDIT 13 @ 1.20 CR                 ]                             │   │
├──────────────────────────────────────────────────────────────────────────────────────────────┤
│ OPEN                                                                                          │
│ Trade#   Structure   Legs              Qty  Entry  Now   P&L    %max  Short↔spot   Exits next     │
│ T-5C1E9A Iron condor −5850P/+5845P …   2   1.20CR 0.70 +$100  ◔42%  −62 pts·1.4 EM  TP @0.60 [Close][▸] │
├──────────────────────────────────────────────────────────────────────────────────────────────┤
│ TRACKING   lanes · signals · decisions · stats (per structure)                                │
│ LOGS       closed spreads · legs · fills · net · exit reason · receipt                       │
└──────────────────────────────────────────────────────────────────────────────────────────────┘
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Tabs | Ticket, Open (count), Tracking, Logs | selected | ←/→ | REQ-UI-027 |
| Structure buttons | Only structures enabled in config | selected, disabled | Enter | REQ-UI-028 |
| Instrument, short Δ, width | Select legs; legs preview updates; width too small for strike grid is named | — | Tab | REQ-UI-028 |
| Legs preview | Side, strike, Δ, bid/ask per leg | live, stale | — | REQ-UI-028 |
| Payoff panel | Max profit, max loss, breakevens at expiry | — | — | REQ-UI-028 |
| Net price | CHAIN / MID → NET (± one tick) → TARGET | valid, out of range | ↑/↓ | REQ-UI-028 |
| Quantity | From the lane's or chosen wealth plan (shows the sum) or entered for manual | auto, manual | ↑/↓ | REQ-UI-028, REQ-SPR-009, REQ-SPR-010 |
| Wealth plan | Plan that sizes and receives the P&L | selected | Enter | REQ-UI-028, REQ-SPR-010 |
| Broker + combo check | `COMBO_UNSUPPORTED` shown before submit | ok, unsupported | — | REQ-UI-028 |
| Submit | Two-press confirm; label `SELL IC 2 @ 1.20 CR` | ready, blocked, armed | B, Enter, Esc | REQ-UI-028 |
| Open table | Net entry, now, P&L, % max ring, max loss, short-strike distance in points and expected moves, next exit and its level | rows, empty | Enter | REQ-UI-029 |
| Close Combo | Confirm with price; refuses `INVALID_SPREAD_CLOSE_PRICE` with numbers | enabled, closing | Enter | REQ-UI-029 |
| Leg drawer | Per leg contract, side, qty, fill, bid/ask, P&L; strike diagram | open, closed | Esc | REQ-UI-029 |
| Leg exposure alert | `LEG_EXPOSURE_ALERT` banner with each leg's qty and the three owner choices | hidden, shown | Enter | REQ-UI-029 |
| Tracking tab | Spread lanes (on/off, last signal), decisions with reasons, spread stats table | rows, empty | Enter | REQ-UI-030 |
| Logs tab | Closed spreads: date, structure, legs, qty, net entry/exit, net P&L, exit reason, receipt status; row opens Trade Story | rows, empty | Enter | REQ-UI-031 |

States: no open spreads ("No open spreads — use the Ticket tab"), venue without combos (submit blocked, reason named), Dry Run with an automated spread lane (rows marked 🧪 DRY).

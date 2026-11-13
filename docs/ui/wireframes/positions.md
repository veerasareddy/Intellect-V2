# Wireframe — Positions (REQ-UI-019)

```
┌──────────────────────────────────────────────────────────────────────────────────────────┐
│ Positions Dashboard  [● live] [● Broker] [LIVE data] [DRY RUN]                             │
├──────────────────────────────────────────────────────────────────────────────────────────┤
│ NET P/L +$1,240 │ POSITIONS 3 │ WORKING 2 │ CAPITAL $5,000 → $6,240 │ IF TARGETS FILL +$2,180 │ TIME LEFT 3h 12m │ [✕ Cancel All] [⚡ Flatten All] │
├──────────────────────────────────────────────────────────────────────────────────────────┤
│ WORKING ORDERS                                                                            │
│ Trade# Contract Action Type Qty Entry Limit Target Bid Ask Status Brk  [Modify][Cancel]   │
├──────────────────────────────────────────────────────────────────────────────────────────┤
│ OPEN POSITIONS                                                                            │
│ Trade# Contract Side Qty Entry Limit ΔTgt Bid Ask P/L% P/L$ Brk  badges  [Limit][Market]  │
│ T-7F3K2Q SPX 5900C L 10 4.00 5.00 +25% 4.30 4.40 +7.5% +$300 IBKR 🛡 DAY · time stop 6m12s│
│   ▮▮▮▮▮▯▯▯▯▯ progress to target                                                          │
├──────────────────────────────────────────────────────────────────────────────────────────┤
│ SPREAD POSITIONS                                                                          │
│ T-… SPX IC 5850/5845P · 5960/5965C  x2  CR 1.20  now 0.70  P&L +$100 ◔ 42%  [Close] [▸ legs]│
├──────────────────────────────────────────────────────────────────────────────────────────┤
│ SESSION INTELLIGENCE  [Scoreboard] [Target Distance] [Time & Urgency]                     │
└──────────────────────────────────────────────────────────────────────────────────────────┘
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Hero metrics | Net P/L, Positions, Working, Capital start → now, If Targets Fill, Time Left | values, absent | — | REQ-UI-019 |
| Cancel All (hero) | Confirm dialog "Cancel all n working orders?" | enabled, disabled | Enter | REQ-UI-019 |
| Flatten All (hero) | Confirm dialog, exit every position | enabled, disabled | Enter | REQ-UI-019 |
| Working orders table | Grouped sells show `(n)`; partial fills `x6 (4/10)` | rows, empty | — | REQ-UI-019 |
| Modify (order) | Modify dialog with Bid/Mid/Ask fill, price ±, qty ±, target %, submit when changed | — | ↑/↓, Enter, Esc | REQ-UI-019 |
| Cancel (order) | Cancel one or grouped | — | Enter | REQ-UI-019 |
| Badge CLOSING | Exit in progress | — | — | REQ-UI-019 |
| Badge 🔒 locked | Profit lock active (time stop green) | — | — | REQ-UI-019 |
| Badge 🛡 covered | Protection COVERED | — | — | REQ-UI-019 |
| Badge partial cover | `🛡 6/10` when GAP | — | — | REQ-UI-019 |
| Badge ⚠ no sell | No protection; "system will place protection" or reason | — | — | REQ-UI-019 |
| Badge 👤 manual | USER_MANAGED | — | — | REQ-UI-019 |
| Badge buy filling | Entry still working | — | — | REQ-UI-019 |
| Badge shield | `DAY` / `RAPID` + next rule + ETA (e.g. `time stop in 6m12s`) | — | — | REQ-UI-019 |
| Badge reconciling | `⟳ RECONCILING` with both quantities | — | — | REQ-UI-019 |
| P/L progress bar | Progress from entry to target | — | — | REQ-UI-019 |
| Limit exit | Dialog with Bid/Mid/Ask quick fill, price, submit | disabled with reason | Enter / Esc | REQ-UI-019 |
| Market exit | Confirm, exit via ladder | — | Enter | REQ-UI-019 |
| Policy menu | Set USER_MANAGED / PROTECTION_ONLY / SYSTEM_MANAGED | — | Enter | REQ-UI-019 |
| Spread row | Structure, legs summary, credit, current, P&L ring, % of max profit | — | — | REQ-UI-019 |
| Spread leg drawer | Per leg: contract, side, qty, fill, bid/ask, P&L; strike range diagram | open, closed | Esc | REQ-UI-019 |
| Spread Close | Close combo (preflight + confirm) | — | Enter | REQ-UI-019 |
| Session cards | Scoreboard (W/L today), Target Distance (per position), Time & Urgency (to close, to max hold) | — | — | REQ-UI-019 |
| Trade# badge | Opens trade timeline drawer | — | Enter | REQ-UI-034 |

States: no positions ("No open positions — Manual or a strategy lane will open one"), venue down (rows marked `venue DOWN`, actions disabled with reason), stale quotes (amber age).

# Wireframe — Portfolio (REQ-UI-032, REQ-UI-033)

> **Status 2026-11-13:** layout superseded by the V1 UI in `ui-v1/` (ADR-0013, spec 28 §1). The
> control inventory below stays the checklist for behaviour; 29-parity-register maps each
> control to its V1 page.


Where the money is, and whether the plan is on track. DRY-book trades never count here.

```
┌──────────────────────────────────────────────────────────────────────────────────────────────┐
│ Portfolio  [PAPER]                                                                            │
├──────────────────────┬──────────────────────┬──────────────────────┬─────────────────────────┤
│ IBKR ····4567 READY  │ Tastytrade ····0481  │ Schwab               │ Tradier                 │
│ Net liq   $48,210.00 │ Net liq   $25,000.00 │ not linked           │ not linked              │
│ Cash      $41,900.00 │ Cash      $25,000.00 │ Config → Brokers     │ Config → Brokers        │
│ BP        $96,420.00 │ BP        $50,000.00 │                      │                         │
│ Today     +$1,240.00 │ Today     $0.00      │                      │                         │
│ Pos 3 · DT left 3    │ Pos 0                │                      │                         │
├──────────────────────┴──────────────────────┴──────────────────────┴─────────────────────────┤
│ WEALTH PLAN  [WM235K ▾] (active)   Week 4 of 52                                               │
│ THIS WEEK  actual $1,480 vs plan $1,200  ✓ +23%     BOOK $39,196   SIZING $39,196   CREDIT $0 │
│ ┌ COMPOUNDING CURVE  ── plan  ── actual  │ NOW ─────────────────────────────────────────────┐ │
│ └─────────────────────────────────────────────────────────────────────────────────────────┘ │
│ MILESTONES  W1 $35,800 ✓  W2 $36,900 ✓  W3 $38,100 ✓  W4 $39,800 ↗  W5 $41,600  W6 $43,800 │
├───────────────────────────────────────────────┬──────────────────────────────────────────────┤
│ WEALTH JOURNAL                                │ WITHDRAWAL                                   │
│ 10:41 TRADE_PNL  +$410.00  SINGLE spx_oss_2m  │ Amount [ 1,000 ]                             │
│ 10:22 TRADE_PNL  +$780.00  SPREAD manual      │ New book $38,196 · new sizing $38,196        │
│ 09:30 PLAN_FLOOR_CREDIT +$0 …                 │ [Record withdrawal]  (no money moves at the broker) │
│ Plan total this week: single +$700 · spread +$780                                            │
├───────────────────────────────────────────────┴──────────────────────────────────────────────┤
│ LADDER (collapsed)  ▸ Week Start TradeStart T1 T2 T3 Held% Profit EndWeek Withdraw Roll Phase  │
└──────────────────────────────────────────────────────────────────────────────────────────────┘
Book vs sizing: sizing = book + plan-floor credit. Credit is a sizing allowance, not money.
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Broker card ×4 | Net liq, cash, buying power, today P&L, positions, day trades left; masked account | linked, down, not linked | — | REQ-UI-032 |
| Plan selector | 5 plans; "Make active" for a non-active plan (applies next trade) | active, inactive | Enter | REQ-UI-033 |
| This-week line | Actual vs plan target with ahead/behind | ahead, behind | — | REQ-UI-033 |
| Book / sizing / credit | Three numbers and the one-line explanation | equal, differ | — | REQ-UI-033 |
| Compounding curve | Plan and actual by week; NOW marker; hover shows week values | data, empty | — | REQ-UI-033 |
| Milestones | Weekly targets with ✓ reached, ↗ current | — | — | REQ-UI-033 |
| Wealth journal | Postings with kind, amount, structure (SINGLE/SPREAD), lane; weekly split line | rows, empty | ↑/↓ | REQ-UI-033, REQ-WM-008 |
| Withdrawal | Amount → preview → Record (confirm) | valid, invalid | Enter | REQ-UI-033 |
| Ladder | Collapsed table; current week highlighted | collapsed, open | Enter | REQ-UI-033 |

Removed from V1/proto: receipts table (moved to Trade Logs), trade stats (Tracking), account growth line (the compounding curve covers it).

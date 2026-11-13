# Wireframe — Portfolio and Wealth (REQ-UI-020, REQ-UI-021)

```
┌──────────────────────────────────────────────────────────────────────────────────────────┐
│ Portfolio & Risk  [● stream] [● Broker] [DRY RUN]          [Overview | Wealth]             │
├──────────────────────────────────────────────────────────────────────────────────────────┤
│ MULTI-BROKER OVERVIEW                                                                     │
│ [IBKR primary  NetLiq $48,210 BP $96,400 Today +$1,240 Pos 3 Cash $41,900 DT 3]           │
│ [Tastytrade …] [Schwab not linked] [Tradier not linked]                                   │
├──────────────────────────────────────────┬───────────────────────────────────────────────┤
│ ACCOUNT GROWTH (line, 30 sessions)       │ TRADE STATS  Win 64% · PF 2.1 · W/L 16/9 · …   │
├──────────────────────────────────────────┴───────────────────────────────────────────────┤
│ TRADE HISTORY (receipts)                                                    ◀ 1/4 ▶       │
│ # Contract Strategy Dir Qty EntryVWAP ExitVWAP Gross Fees Net % Entered Held Brk Status   │
│ 12 SPX 5900C oss_call CALL 500 4.00 4.20 10,000 965 9,035 4.52 09:45:02 20m38s IBKR REVISED v2 │
└──────────────────────────────────────────────────────────────────────────────────────────┘
Wealth tab:
┌──────────────────────────────────────────────────────────────────────────────────────────┐
│ Plan [WM235K ▾]  WEEK 4 · GRADE A   BOOK $13,435  SIZING $13,435  CREDIT $0               │
│ Start ──● T1 ──● T2 ──○ T3                                                                 │
│ GROWTH PLAN TABLE (Week Start TradeStart T1 T2 T3 Held% Profit EndWeek Withdraw Roll Phase)│
│ WEALTH JOURNAL (ts kind amount trade receipt)       WITHDRAWAL PREVIEW [ $ ] → new capital │
└──────────────────────────────────────────────────────────────────────────────────────────┘
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Tab Overview / Wealth | Switch views | 2 | ←/→ | REQ-UI-020 |
| Broker card ×4 | Net Liq, Buying Power, Today P/L, Positions, Cash, Day Trades Left; "not linked" state | linked, not linked, down | — | REQ-UI-020 |
| Account growth chart | Equity curve from ledger; hover tooltip | data, empty | — | REQ-UI-020 |
| Trade stats | Win rate, profit factor, W/L, avg winner, avg loser, total, W/L split bar | — | — | REQ-UI-020 |
| Receipts table | Paged; status pill PROVISIONAL / FINAL / REVISED vN | rows, empty | ↑/↓ | REQ-UI-020 |
| Receipt row click | Opens receipt drawer: lots, VWAPs, fees, net, hold times, revisions with diff, timeline | open, closed | Enter / Esc | REQ-UI-020, REQ-UI-034 |
| Pagination | Prev / next | — | Enter | REQ-UI-020 |
| Plan selector | WM231K, WM232K, WM235K, WM2310K, WM2320K | selected | Enter | REQ-UI-021 |
| Week grade hero | Week, grade S–F, book, sizing, credit | — | — | REQ-UI-021 |
| Stage bar | Start → T1 → T2 → T3 with current position | — | — | REQ-UI-021 |
| Growth plan table | Ladder rows; current week highlighted gold | — | — | REQ-UI-021 |
| Wealth journal | Postings: OPENING_BALANCE, TRADE_PNL, WITHDRAWAL, PLAN_FLOOR_CREDIT, RESET, MANUAL_ADJUST, REPAIR | rows | — | REQ-UI-021 |
| Withdrawal preview | Amount input → new book and sizing capital; "Record withdrawal" | — | Enter | REQ-UI-021 |
| Book vs sizing | Explains credit when they differ | — | — | REQ-UI-021 |

DRY-book trades never appear here (REQ-DRY-004).

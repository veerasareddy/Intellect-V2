# Wireframe — Tracking (REQ-UI-034 … REQ-UI-037)

> **Status 2026-11-13:** layout superseded by the V1 UI in `ui-v1/` (ADR-0013, spec 28 §1). The
> control inventory below stays the checklist for behaviour; 29-parity-register maps each
> control to its V1 page.


Why trades happen or not, and what to change. Single-leg only; spread tracking is in the Spread Manager.

```
┌──────────────────────────────────────────────────────────────────────────────────────────────┐
│ Tracking  [PAPER]   [SPX][SPY][ES][NQ][QQQ][IWM]     Range [Today][7D][30D]   Book [PAPER][LIVE][DRY 🧪] │
├──────────────────────────────────────────────────────────────────────────────────────────────┤
│ MARKET CONTEXT  VIX 14.8 CALM · EM ±32.4 (5,880–5,945) · Moxy calls MOM↑ ACCEL↑ · puts MOM↓ · options ready 76/82 │
├───────────────────────────────────────────────┬──────────────────────────────────────────────┤
│ SCANNER BOARD                                 │ SIGNAL TAPE                                  │
│ scanner          SPX  SPY  ES  NQ  QQQ  IWM   │ 10:41:12 spx_oss_call_2m 5900C ema_cross ✓   │
│ spx_oss_call_2m  ●2   ·    ·   ·   ·    ·     │ 10:38:40 spx_oss_put_2m  5880P  ✗ VOG_NO_GO   │
│ spx_oss_put_2m   ●1   ·    ·   ·   ·    ·     │ 10:31:02 es_5pt_move_call 5925C ✗ COOLING 4m │
│ es_5pt_move_call ·    ·    ◔cd ·   ·    ·     │                                              │
├───────────────────────────────────────────────┴──────────────────────────────────────────────┤
│ DECISIONS   [All][Approved][Blocked]                                                          │
│ 10:38:40 spx_oss_2m 5880P PUT  ✗ VOG NO_GO  moxy_mom_not_bull, ema_8_vs_21_failed  bars 214 ▸ │
│ 10:31:10 spx_oss_2m 5905C CALL ✗ VOG INSUFFICIENT_DATA  bars:142/200_required               ▸ │
├──────────────────────────────────────────────────────────────────────────────────────────────┤
│ STATS (actionable)                                                                            │
│ ┌ STRATEGY / SCANNER ───────────────────────────────────────────────────────────────────────┐ │
│ │ lane/scanner     trades win%  avg win  avg loss  expectancy  last-20   → decision          │ │
│ │ spx_oss_call_2m  18     72%  +$310    −$190     +$170       +$95 ↘    keep · watch trend   │ │
│ └──────────────────────────────────────────────────────────────────────────────────────────┘ │
│ ┌ TIME WINDOW (30 min) ────┐ ┌ EXIT MIX ───────────────┐ ┌ BLOCKED SIGNALS ─────────────────┐ │
│ │ 09:30 4 75% +$210        │ │ target   11  +$305      │ │ VOG_NO_GO        14  48%          │ │
│ │ 12:00 5 20% −$140 ⚠      │ │ hard stop 4  −$260      │ │ SIGNAL_COOLING    8  28%          │ │
│ └──────────────────────────┘ │ time stop 3  −$40       │ │ VOG_INSUFFICIENT  5  17%          │ │
│ ┌ VIX AT ENTRY ────────────┐ └─────────────────────────┘ └──────────────────────────────────┘ │
│ │ <15 9 78% · 15–20 7 57%  │ ┌ EXECUTION ─────────────────────────────────────────────────┐ │
│ └──────────────────────────┘ │ IBKR slippage 0.4 ticks · fill→protection p50 15 µs p99 90 µs│ │
│                              └────────────────────────────────────────────────────────────┘ │
├──────────────────────────────────────────────────────────────────────────────────────────────┤
│ STRIKE CHART  [5900 ▾][C|P] [2m|5m|15m] HA EMA SMA18 Moxy   214 bars · live 61 · vendor 153     │
└──────────────────────────────────────────────────────────────────────────────────────────────┘
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Instrument tabs | Filter board, tape, decisions and chart | selected | ←/→ | REQ-UI-034 |
| Range + book filter | Today, 7D, 30D; PAPER, LIVE, DRY 🧪 multi-select (stats only) | selected | Enter | REQ-UI-037 |
| Market context strip | VIX regime, expected move and range, Moxy aggregate state, option-data readiness | live, warming | — | REQ-UI-036 |
| Scanner board | Scanner × instrument: ● fires today, ◔ cooling, · idle, ✗ disabled; click → Config entry | 4 | Enter | REQ-UI-034 |
| Signal tape | Newest first; outcome with reason code; click opens decision | rows, empty | ↑/↓, Enter | REQ-UI-035 |
| Decision log | Approved/blocked filter; failing gate and named reasons; bar count | rows, empty | Enter | REQ-UI-035 |
| Decision drawer | Every gate PASS/FAIL/SKIP with values; VOG reasons; indicator values | open, closed | Esc | REQ-UI-035 |
| Strategy / scanner table | Trades, win %, avg win, avg loss, expectancy, last-20 trend, suggested action text derived from the numbers | rows, empty | — | REQ-UI-037 |
| Time window table | 30-min buckets; ⚠ where expectancy < 0 | rows | — | REQ-UI-037 |
| Exit mix | Count and avg net per exit reason | rows | — | REQ-UI-037 |
| Blocked signals | Reason code, count, share; click filters the decision log | rows | Enter | REQ-UI-037 |
| VIX at entry | Buckets < 15, 15–20, 20–25, ≥ 25 | rows | — | REQ-UI-037 |
| Execution | Slippage in ticks per broker; fill→protection p50/p99 | values, absent | — | REQ-UI-037 |
| Strike chart | Strike, right, timeframe, overlays; bar-origin shading; WARMING overlay below 60 bars | warming, ready | Tab | REQ-UI-036 |

Every stat names its sample size; fewer than 10 trades shows "small sample" instead of a suggestion.

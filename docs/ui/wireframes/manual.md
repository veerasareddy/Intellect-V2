# Wireframe — Manual (REQ-UI-008)

Grid rows `auto auto 1fr auto`; three columns `300px | 1fr | 340px`. Default instrument SPX.

```
┌───────────────────────────────────────────────────────────────────────────────────────────────┐
│ SystemControlBar                                                                              │
│ Manual Orders  [● Broker] [✓ Kill OFF] [DRY RUN] [SPX 5,912.40] (VIX 14.8 ◔ CALM) (↗ LEAN_UP) P&L +$1,240 │
├───────────────────────────────────────────────────────────────────────────────────────────────┤
│ [SPX][SPY][ES][NQ][QQQ][IWM]  KILL OFF · CONNECTED · DRY RUN · READY  ATM IV C 14.2 P 15.1   │
│ [IBKR ●DATA EXEC $48.2k][Tastytrade ●DATA][Schwab ○][Tradier ○]                    [⚡ Quick]  │
├──────────────────────┬────────────────────────────────────────────────┬───────────────────────┤
│ UNDERLYING  ● live   │ OPTION CHAIN · 0DTE 11/12 · [LIVE] [⌖ ATM]     │ [SINGLE][MULTI] Dir ▲ │
│ ~~~~~ 1m spark ~~~~~ │  CALLS  Δ    Bid   Ask │ STRIKE │ Bid   Ask   Δ  PUTS │ CALL│PUT ⇄ 5900 LIVE│
│ [2m][5m][10m][15m]   │  ▲ .52  9.80 10.00  T  │ 5910 ATM│ 9.90 10.10 −.48   │ Δ .10 .20 .30 .40 .50│
│ candles + EMA21/100  │  ▲ .41  6.10  6.20  T 👁│ 5915   │ …                  │ BID → ENTRY → TARGET │
│ VWAP · HA            │  …                     │        │ ● position ◆ order │ 4.00   4.00    5.00  │
│ ── Moxy ──           │                        │        │                    │ DISC None 5 10 15 [%]│
│ MOM BULL ACCEL UP    │                        │        │                    │ CAPITAL $5,000 ▮▮▮▯ │
│ ZERO ABOVE           │                        │        │                    │ QTY AUTO 12 ×100     │
│                      │                        │        │                    │ TARGET 5 10 15 25 40 50│
│                      │                        │        │                    │ [● TRG] [LMT|MKT]    │
│                      │                        │        │                    │ [ BUY 12 @ $4.00 ]   │
├──────────────────────┴────────────────────────────────────────────────┴───────────────────────┤
│ WORKING ORDERS (2)                  [✕ Cancel All] │ POSITIONS (1)                [⚡ Flatten All]│
│ Trade# Contract Action Qty Entry Limit Bid Ask St Brk [Modify][Cancel] │ Trade# Contract Qty …  │
└───────────────────────────────────────────────────────────────────────────────────────────────┘
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Header chip Broker | `● Broker` / `✗ Broker` / `⟳ Engine` | live, offline, unreachable | — | REQ-UI-032 |
| Header chip Kill | `✓ Kill OFF` / `⚠ Kill ON` | 2 | — | REQ-UI-032 |
| Header chip DRY RUN | Shown when Dry Run on | on, hidden | — | REQ-UI-032 |
| Underlying chip | Price; ⚠ when parity-implied with tooltip | live, implied, stale | — | REQ-UI-032 |
| VIX gauge | Arc gauge, value, delta arrow, regime EXTREME/HIGH/ELEV/CALM | 4 regimes | — | REQ-UI-032 |
| Trend badge | STRONG_UP, LEAN_UP, CHOP, LEAN_DOWN, STRONG_DOWN | 5 | — | REQ-UI-032 |
| P&L summary | Today realized + unrealized, positions, working orders | +/− | — | REQ-UI-032 |
| Instrument tabs | SPX, SPY, ES, NQ, QQQ, IWM; switching shows banner; conflict → dialog | active, switching | ←/→ | REQ-UI-033 |
| After-hours badge | `⏰ ENGINE → ES (RTH)` when lane routes to ES | shown, hidden | — | REQ-UI-033 |
| SafetyBar | KILL, CONNECTED, LIVE/DRY RUN, READY badges; `⚠ TRADING DISABLED` | ok, disabled | — | REQ-UI-033 |
| ATM IV card | Δ50 call and put IV | live, stale | — | REQ-UI-033 |
| BrokerBar pill ×4 | Status dot, DATA/EXEC roles, buying power; click selects execution broker or connects | connected, disconnected, selected | Enter | REQ-UI-033 |
| Quick toggle | Quick on: BUY submits without confirm; toast with result | on, off | Enter | REQ-UI-018 |
| Chart timeframe | 2m, 5m, 10m, 15m | selected | Enter | REQ-UI-031 |
| Chart overlays | EMA21, EMA100, VWAP, HA toggles; MOXY panel toggle | on/off each | Enter | REQ-UI-031 |
| Moxy badges | MOM BULL/BEAR, ACCEL UP/DOWN, ZERO ABOVE/BELOW | 2 each | — | REQ-UI-031 |
| Chain health pill | LIVE, DELAYED, STALE, FROZEN | 4 | — | REQ-UI-009 |
| Re-center button | Scroll chain to ATM | — | Enter | REQ-UI-009 |
| Chain row click | Select strike and right into the ticket | selected | Enter | REQ-UI-009 |
| Moxy badge per strike | ▲/▼ momentum on calls and puts | bull, bear, warming | — | REQ-UI-009 |
| Chart eye 👁 | Opens option chart modal for abs(Δ) 0.10–0.70 | — | Enter | REQ-UI-009 |
| Spread width pill | T (tight), M (medium), W (wide) by spread % of mid | 3 | — | REQ-UI-009 |
| Position / order markers | ● on strike with position, ◆ with working order | — | — | REQ-UI-009 |
| SINGLE/MULTI toggle | Switch order panel | single, multi | Enter | REQ-UI-008 |
| DirectionCard | Net score, threshold gauge, frame dots, abstain hint | CALL, PUT, NEUTRAL | — | REQ-UI-008 |
| CALL/PUT pills | Choose right | 2 | Enter | REQ-UI-010 |
| Flip ⇄ | Switch right at the same delta | — | Enter | REQ-UI-010 |
| Strike card | Strike, tick-age badge (green < 5 s, amber < 60 s, red), Δ target → actual | live, stale | — | REQ-UI-010 |
| Δ / ✎ toggle | Delta mode or manual strike input | 2 | Enter | REQ-UI-010 |
| Delta presets | 0.10, 0.20, 0.30, 0.40, 0.50; "same" hint when two presets map to one strike | selected | Enter | REQ-UI-010 |
| BID → ENTRY → TARGET strip | Live bid with spread warning; entry clickable → Modify Limit; target = entry × (1 + %) snapped up | — | Enter on entry | REQ-UI-010, REQ-UI-030 |
| Discount presets | None, 5%, 10%, 15%, custom % | selected | Enter | REQ-UI-010 |
| Capital input + cost bar | Capital; cost bar turns red above capital | ok, over | Tab | REQ-UI-010 |
| Quantity AUTO/MAN | AUTO from capital; MAN with − / + and capped warning | auto, manual | ↑/↓ | REQ-UI-010 |
| Profit target presets | 5, 10, 15, 25, 40, 50 %; % and $ inputs; tick-snap drift note | selected | Enter | REQ-UI-010 |
| TRG toggle | Attach target sell on fill | on, off | Enter | REQ-UI-010 |
| LMT / MKT toggle | Order type | 2 | Enter | REQ-UI-010 |
| BUY button | `BUY {qty} @ ${limit}`; shows block reason when disabled; "sending…" while pending | enabled, disabled, sending | Enter | REQ-UI-010 |
| SpreadPanel structure tabs | Credit spread, Iron condor, Straddle, Strangle | selected | Enter | REQ-UI-011 |
| SpreadPanel direction + delta | Direction (put/call side) and delta presets | — | Enter | REQ-UI-011 |
| SpreadPanel price strip | CHAIN/MID → CREDIT/DEBIT (editable ±0.05) → TARGET | — | ↑/↓ | REQ-UI-011 |
| SpreadPanel width presets | 5, 10, 15, 20, 25 | selected | Enter | REQ-UI-011 |
| SpreadPanel submit | `SELL IC 2 @ 1.20 CR`; max loss shown | enabled, disabled | Enter | REQ-UI-011 |
| Working orders table | Trade#, Contract (👁), Action+Type, Qty with partial `x6 (4/10)`, Entry, Limit (inline edit), Bid, Ask, Status, Brk | rows, empty | Enter/Esc in edit | REQ-UI-012 |
| Modify button | Opens Modify dialog | — | Enter | REQ-UI-012 |
| Cancel button | Cancels one (grouped sells: `✕ Cancel (n)`) | — | Enter | REQ-UI-012 |
| Cancel All | Confirm, cancel all working | — | Enter | REQ-UI-012 |
| Positions table | Trade#, Contract, Qty, Entry, Limit, Δ Tgt, Bid, Ask, P/L %, P/L $ | rows, empty | — | REQ-UI-012 |
| Limit exit button | Opens limit-exit dialog (Bid/Mid/Ask fill) or modifies existing sell | — | Enter | REQ-UI-012 |
| Market exit button | Market exit via ladder | — | Enter | REQ-UI-012 |
| Flatten All | Exit all positions | — | Enter | REQ-UI-012 |
| Confirm dialog | Preflight checks, blocked reasons, summary, live-bid drift, "Manual orders always go to the broker, even with Dry Run on", Confirm/Cancel | loading, ok, blocked, failed | Enter / Esc | REQ-UI-013 |
| Modify Limit dialog | Snap to live bid, new price, qty, live target preview | — | Enter / Esc | REQ-UI-014 |
| Switch conflict dialog | Lists positions and orders on current instrument; Confirm keeps protection pinned | — | Enter / Esc | REQ-UI-015 |
| Switching banner | Spinner, target, progress, ETA; chain dimmed | shown | — | REQ-UI-015 |
| Option chart modal | 2m HA candles, EMA 8/21/50, SMA18, Moxy, B/A/Mid, OHLC, bar count, toggles | warming, ready | Esc | REQ-UI-016 |
| Hotkey legend | `?` toggles; lists `Shift+X`, `Shift+F`, `Esc`, `?` | shown, hidden | ? / Esc | REQ-UI-017 |
| Shift+X | Cancel all working orders | — | Shift+X | REQ-UI-017 |
| Shift+F | Flatten all positions | — | Shift+F | REQ-UI-017 |

States: loading (skeleton rows), empty ("No working orders"), chain warming ("Chain warming — 42 of 82 strikes loaded"), feed stale (chain dimmed amber, BUY disabled with reason), engine unreachable (banner, controls disabled).

# Wireframe — Manual · Scalper Grade (REQ-UI-015 … REQ-UI-025)

> **Status 2026-11-13:** layout superseded by the V1 UI in `ui-v1/` (ADR-0013, spec 28 §1). The
> control inventory below stays the checklist for behaviour; 29-parity-register maps each
> control to its V1 page.


Single-leg only. Targets in 28-product-and-pages §3: two presses from page open to order sent.

```
┌──────────────────────────────────────────────────────────────────────────────────────────────┐
│ Manual  [PAPER]  SPX 5,912.40 +0.42%   VIX 14.8 CALM   ↗ LEAN_UP   ATM IV C 14.2 / P 15.1     │
│ [SPX][SPY][ES][NQ][QQQ][IWM]       Broker [● IBKR ····4567 BP $96.4k ▾]        [⚡ Quick OFF] │
├─────────────────────────┬──────────────────────────────────────────┬─────────────────────────┤
│ UNDERLYING   ● LIVE     │ CHAIN 0DTE 11/12  [LIVE]  [⌖ ATM]        │ TICKET                  │
│ [2m][5m][10m][15m]      │  M  Δ   Bid   Ask  │ STRIKE │ Bid  Ask  Δ  M│ [CALL][PUT] ⇄           │
│ EMA21 EMA100 VWAP HA    │  ▲ .52 9.80 10.00 T│ 5910 ATM│9.90 10.10.48▼│ Δ [.10][.20][.30][.40][.50]
│  ┌ candles ───────────┐ │  ▲ .41 6.10  6.20 T│ 5915   │ …            │ 5915C  ● 0.4s  Δ .30→.31│
│  │                    │ │  ● = position  ◆ = working order          │                         │
│  └────────────────────┘ │  👁 chart (|Δ| .10–.70)                    │  BID 6.10 → ENTRY 6.10 → TARGET 7.70
│  MOXY  MOM↑ ACCEL↑ ZERO+│                                           │  disc [0][5%][10%][15%] │
│                         │                                           │  capital [5,000] ▮▮▮▮▯ │
│                         │                                           │  qty AUTO 8  ×100       │
│                         │                                           │  target [10][25][40][50]│
│                         │                                           │  [● TRG] [LMT|MKT]      │
│                         │                                           │  ✓venue ✓kill ✓feed ✓tick ✓band ✓qty
│                         │                                           │ ┌─────────────────────┐ │
│                         │                                           │ │  BUY 8 @ 6.10        │ │
│                         │                                           │ └─────────────────────┘ │
│                         │                                           │ press again: CONFIRM BUY 8 SPX 5915C @ 6.10 · $4,880 · goes to broker even with Dry Run (5s)
├─────────────────────────┴──────────────────────────────────────────┴─────────────────────────┤
│ SPX ONLY · WORKING (1)  T-7F3K2Q BUY 8 5915C @6.10 ACKED [Modify][✕]                 [✕ All] │
│           POSITIONS (1) T-91AC2D 5900C ×10 4.00 → 4.30 +$300 🛡 covered  [Limit][Market (X)] │
└──────────────────────────────────────────────────────────────────────────────────────────────┘
  last order: press → ack 41 ms · filled 6.10 · target 7.70 live            [? keys]
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Instrument tabs | SPX, SPY, ES, NQ, QQQ, IWM; conflict dialog when exposure is open; switching banner | active, switching | ←/→ | REQ-UI-015, REQ-UI-022 |
| Header facts | Underlying price (⚠ when parity-implied), VIX + regime, trend, ATM IV | live, stale | — | REQ-UI-015 |
| Broker selector | Execution broker for this ticket with buying power; not linked / down named | ready, down, not linked | Enter | REQ-UI-015 |
| Quick toggle | ON: first BUY press sends | on, off | — | REQ-UI-019 |
| Underlying chart | 2m/5m/10m/15m; EMA21, EMA100, VWAP, HA, Moxy pane + badges | warming, live | — | REQ-UI-023 |
| Chain table | Calls Δ/bid/ask, strike, puts bid/ask/Δ; ATM marker; T/M/W width; Moxy ▲▼; ●/◆ markers; health pill; re-center | live, delayed, stale, frozen | ↑/↓ moves strike | REQ-UI-016 |
| Chain row click | Loads that strike and right into the ticket | selected | Enter | REQ-UI-016 |
| Chart eye 👁 | Option chart modal (HA 2m, EMA 8/21/50, SMA18, Moxy, OHLC, bars, VOG badge) | warming, ready | Esc | REQ-UI-024 |
| CALL/PUT + flip ⇄ | Right; flip keeps the delta | 2 | C / P | REQ-UI-017 |
| Delta presets | .10–.50; configured default preselected; "same strike as" hint | selected | 1–5 | REQ-UI-017 |
| Strike card | Strike + right, tick age (green < 5 s, amber < 60 s, red), Δ target → actual | live, stale | — | REQ-UI-017 |
| BID → ENTRY → TARGET | Entry = bid − discount on the tick grid; target = entry × (1 + %) rounded up; tick-snap note | — | Enter on entry edits | REQ-UI-017, REQ-UI-045 |
| Discount, capital, qty, target | Presets and inputs; cost bar red above capital; qty AUTO from capital or MAN ± | ok, over | ↑/↓ on qty | REQ-UI-017 |
| TRG, LMT/MKT | Attach target sell on fill; order type | on/off, 2 | — | REQ-UI-017 |
| Inline checks | venue, kill, feed, tick, band, qty, positions, capital — each ✓ or ✗ | pass, fail | — | REQ-UI-018 |
| BUY button | `BUY 8 @ 6.10`; blocked label names first failed check | ready, blocked, armed, sending, sent | B arms, Enter sends, Esc disarms | REQ-UI-018, REQ-UI-019 |
| Armed state | Shows full summary + "goes to broker even with Dry Run"; 5 s countdown; disarms on any change or bid move > 1 tick | armed, expired | Enter, Esc | REQ-UI-019 |
| Result line | press→ack ms, then fill price, then protection state | pending, acked, filled, rejected | — | REQ-UI-020 |
| Working strip | This instrument's orders: partial `x6 (4/10)`, Modify, Cancel, Cancel All | rows, empty | Shift+X = all | REQ-UI-015, REQ-UI-025 |
| Positions strip | This instrument's positions: P&L, protection badge, Limit, Market | rows, empty | X = market exit (confirm), Shift+F = flatten all | REQ-UI-015, REQ-UI-021 |
| Modify dialog | Bid/Mid/Ask fill, tick steps, qty, live target preview; submit only when changed | — | ↑/↓, Enter, Esc | REQ-UI-025 |
| Key legend | Lists every key | shown, hidden | ? | REQ-UI-021 |

States: chain warming ("42 of 82 strikes loaded"), feed stale (chain dimmed, BUY label "Feed stale 18 s"), broker down (BUY label "IBKR DOWN"), engine unreachable (banner, ticket read-only).

What changed from V1: no confirm modal (inline two-press), live preflight instead of preflight-on-click, keyboard-complete, spreads moved to Spread Manager, strip shows only the selected instrument.

# Wireframe — Options Intelligence (REQ-UI-022)

```
┌──────────────────────────────────────────────────────────────────────────────────────────┐
│ Options Intelligence  SPX · LIVE   [LIVE] [Greeks LIVE] [Exp 11/12]                        │
│ TODAY'S SIGNAL  SPX · Nov 12   ▲ BULL  "Low vol + balanced expected move"   DATA 92% ▮▮▮▮▯ │
├───────────────┬───────────────┬──────────┬──────────┬──────────────────────────────────────┤
│ IV REGIME     │ EXPECTED MOVE │ P/C RATIO│ GEX      │ STRIKE ZONES                         │
├───────────────┴───────────────┴──────────┴──────────┴──────────────────────────────────────┤
│ VEERA MOXY AGGREGATE   [CALLS chart MOM ACCEL ZERO]   [PUTS chart MOM ACCEL ZERO]          │
├──────────────────────────────────────────┬───────────────────────────────────────────────┤
│ OPTION STRIKE SCANNERS                   │ SIGNAL TAPE                                    │
│ name inst dir trigger tf band cd last n  │ 10:41:12 spx_oss_call 5900C ema_cross 4.10 ✓  │
├──────────────────────────────────────────┴───────────────────────────────────────────────┤
│ VOG DECISION LOG                                                                          │
│ time lane strike dir outcome reasons bars ema8/21/50 moxy ha                              │
├──────────────────────────────────────────┬───────────────────────────────────────────────┤
│ STRIKE CHART WORKSPACE  [SPX ▾][11/12][5900][C] [2m|5m|15m] HA EMA SMA18 Moxy             │
│  candles with bar-origin shading (live / vendor / snapshot), WARMING overlay               │
├──────────────────────────────────────────┴───────────────────────────────────────────────┤
│ OPTION DATA QUALITY   ◔ 92% VOG-ready (76/82)   Moxy-warm 80/82   5-session 70/82  SYSTEM CAN TRADE │
└──────────────────────────────────────────────────────────────────────────────────────────┘
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Header chips | Feed health, Greeks LIVE/STALE, expiry | live, stale, offline | — | REQ-UI-022 |
| Master signal strip | Combined level STRONG_BULL … EXTREME with explanation, data % | 7 levels | — | REQ-UI-022 |
| IV regime card | ATM IV, IV rank, HV20, IV/HV, Greeks | — | — | REQ-UI-022 |
| Expected move card | ± move, range low/high, percent | — | — | REQ-UI-022 |
| Put/call card | Ratio, premiums, signal | warming, live | — | REQ-UI-022 |
| GEX card | Net GEX, walls, profile sparkline | warming, live | — | REQ-UI-022 |
| Strike zones card | Resistance and support strikes, max pain | — | — | REQ-UI-022 |
| Moxy aggregate | Calls and puts panels with MOM/ACCEL/ZERO badges, interpretation grid | warming, live | — | REQ-UI-022 |
| OSS table | Per scanner: enabled, instrument, direction, trigger mode, timeframe, price band, cooldown remaining, last signal, signals today | rows | — | REQ-UI-022 |
| OSS enable toggle | Opens Config → Option Strike Scanners at that scanner | — | Enter | REQ-UI-022 |
| Signal tape | Newest first; click opens the decision | rows, empty | ↑/↓ | REQ-UI-022 |
| VOG decision log | Outcome pill GO / NO_GO / INSUFFICIENT / BYPASSED, named reasons, bar count, indicator values | rows, empty | — | REQ-UI-022 |
| VOG row click | Decision drawer with every gate PASS/FAIL/SKIP | open, closed | Enter / Esc | REQ-UI-022 |
| Strike chart selectors | Instrument, expiry, strike, right | — | Tab | REQ-UI-022 |
| Strike chart timeframe | 2m, 5m, 15m | selected | Enter | REQ-UI-022 |
| Strike chart overlays | HA, EMA 8/21/50, SMA18, Moxy | on/off | Enter | REQ-UI-022 |
| Bar-origin shading | Live, vendor history, snapshot shaded differently | — | — | REQ-UI-022 |
| Data quality gauge | VOG-ready %, Moxy-warm, 5-session history, backfill status, verdict | ready, partial, warming | — | REQ-UI-022 |

# Wireframe — Trade Logs (REQ-UI-038, REQ-UI-039)

> **Status 2026-11-13:** layout superseded by the V1 UI in `ui-v1/` (ADR-0013, spec 28 §1). The
> control inventory below stays the checklist for behaviour; 29-parity-register maps each
> control to its V1 page.


The record of every closed single-leg trade. Spread logs are in the Spread Manager.

```
┌──────────────────────────────────────────────────────────────────────────────────────────────┐
│ Trade Logs  [PAPER]                                                        [⇩ Export CSV]    │
│ [search…] Date [Today ▾] Instrument [All ▾] Strategy [All ▾] Book [PAPER][LIVE][DRY 🧪]       │
│ Result [All][Win][Loss]  Exit [All ▾]                       18 trades · net +$1,240 · 67% win │
├──────────────────────────────────────────────────────────────────────────────────────────────┤
│ Time   Trade#   Contract   Strategy        Dir  Qty Entry Exit  Net      %      Held   Exit     Brk  Status │
│ 10:41  T-7F3K2Q SPX 5900C  spx_oss_call_2m CALL 12 4.00  5.00  +$1,180  +24.6% 20m38s target  IBKR FINAL  │
│ 10:05  T-91AC2D SPX 5880P  spx_oss_put_2m  PUT  10 3.20  2.40  −$812    −25.4% 6m02s  soft stop IBKR REVISED v2 │
│ 09:52  T-0D44AB SPX 5905C  spx_oss_call_2m CALL 8  2.10  2.10  $0.00 🧪 DRY …                       │
└──────────────────────────────────────────────────────────────────────────────────────────────┘

Trade Story drawer:
┌ T-7F3K2Q · SPX 5900C · FINAL ───────────────────────────────────────────── ✕ ┐
│ Net +$1,180.00 · gross +$1,200.00 · fees $20.00 · held 20m38s · config v42    │
│ 10:41:12.004 DECISION  spx_oss_call_2m · 8 gates PASS · VOG GO (bars 214)      │
│ 10:41:12.004 ENTRY     BUY 12 LMT 4.00 · Δ .31 · IV 14.2 · θ −4.1 · γ .04        │
│ 10:41:12.042 FILL      12 @ 4.00 · IBKR · 38 ms                                │
│ 10:41:12.042 PROTECT   SELL 12 LMT 5.00 · sent 41 µs after fill                    │
│ 10:47:30     SHIELD    DAY · time stop passed green → profit lock              │
│ 11:01:50     EXIT      12 @ 5.00 target · broker position 0 confirmed          │
│ 11:02:10     RECEIPT   FINAL v1 · commissions received                         │
│ 11:02:10     WEALTH    +$1,180.00 → WM235K (SINGLE)                            │
└──────────────────────────────────────────────────────────────────────────────┘
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Filters | Search, date, instrument, strategy or scanner, book, result, exit type; clear | — | Tab | REQ-UI-038 |
| Summary line | Count, net, win % for the current filter | — | — | REQ-UI-038 |
| Table | One row per closed single-leg trade; sortable by time, net, held | rows, empty | ↑/↓, Enter | REQ-UI-038 |
| Status pill | PROVISIONAL (fees pending), FINAL, REVISED vN | 3 | — | REQ-UI-038 |
| DRY rows | 🧪 badge; never in Portfolio | shown, filtered | — | REQ-UI-038 |
| Export CSV | Exports the filtered rows | — | Enter | REQ-UI-038 |
| Trade Story drawer | Every event in order with ET ms: decision, greeks at entry, orders, fills, fees, protection, shield, exit, broker-zero, receipt revisions with diff, wealth posting, config version | open, closed | Esc | REQ-UI-039 |

States: no trades ("No closed trades for this filter"), receipt pending ("PROVISIONAL — waiting for broker commissions").

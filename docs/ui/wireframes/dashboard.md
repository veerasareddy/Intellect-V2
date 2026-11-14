# Wireframe — Dashboard (REQ-UI-011 … REQ-UI-014)

> **Status 2026-11-13:** layout superseded by the V1 UI in `ui-v1/` (ADR-0013, spec 28 §1). The
> control inventory below stays the checklist for behaviour; 29-parity-register maps each
> control to its V1 page.


Answers in 5 seconds: is it safe to trade, and how is today going? Landing page after login.

```
┌──────────────────────────────────────────────────────────────────────────────────────────────┐
│ Dashboard   [PAPER]                                                     [Engage kill switch] │
├──────────────────────────────────────────────────────────────────────────────────────────────┤
│ READINESS  ✓ Engine READY │ ✓ IBKR ····4567 │ ✓ Tastytrade data │ ✓ Feeds 6/6 │ ◔ Option history 76/82 │ 🛡 Dry Run ON │ ✓ Kill OFF │
│ ⚠ Automated entries blocked for NQ: feed stale 18 s — exits and protection continue          │
├───────────────┬───────────────┬───────────────┬───────────────┬──────────────────────────────┤
│ TODAY NET     │ DAILY LOSS    │ POSITIONS     │ SPREADS       │ PLAN  WM235K · Week 4         │
│ +$1,240.00    │ $210 / $1,000 │ 3 open  →     │ 1 open  →     │ $39,196 vs plan $38,800  ✓    │
│ 6 trades 67%  │ ▮▮▯▯▯▯▯▯ 21%  │ 2 working     │ +$100 · 42%   │ ▮▮▮▮▮▮▮▯ 101%  →              │
├───────────────┴───────────────┴───────────────┴───────────────┴──────────────────────────────┤
│ LIVE EVENT FEED   [All][Fills][Exits][Signals][Risk][System]                     ⏸ pause      │
│ 10:41:12 SIGNAL  spx_oss_call_2m 5900C ema_cross · VOG GO → BUY 12 @ 4.00            T-7F3K2Q │
│ 10:41:12 FILL    BUY 12 SPX 5900C @ 4.00 · IBKR · 38 ms                              T-7F3K2Q │
│ 10:41:12 PROTECT target SELL 12 @ 5.00 sent 41 µs after fill · ACKED                       T-7F3K2Q │
│ 10:38:40 BLOCKED spx_oss_put_2m 5880P · VOG NO_GO: moxy_mom_not_bull                 D00041   │
├──────────────────────────────────────────────┬───────────────────────────────────────────────┤
│ LAST CLOSED TRADES                    all →  │ NEEDS ATTENTION                               │
│ 10:22 SPX 5895C  +$410  target   FINAL       │ ⚠ CRITICAL  NQ feed stale 18 s        [Ack]   │
│ 10:05 SPX 5880P  −$120  hard stop FINAL      │ ⓘ Tastytrade token refresh in 36 h    [Ack]   │
│ …5 rows                                      │                                               │
└──────────────────────────────────────────────┴───────────────────────────────────────────────┘
                                                                         [Diagnostics ▸]
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Readiness strip | One item per component; green ✓, amber ◔, red ✗ with text; click opens Diagnostics at that item | ok, warming, degraded, down | Enter | REQ-UI-011 |
| Blocked-entries line | Names reason and scope ("NQ", "IBKR account", "all"); hidden when entries are allowed | shown, hidden | — | REQ-UI-011 |
| Kill switch | Engage: confirm, EXIT ONLY; Release: confirm | off, on | Enter | REQ-UI-011 |
| Today net card | Realized + open, trade count, win % | +, −, absent | — | REQ-UI-012 |
| Daily loss card | Used vs `risk.max_daily_loss_owner`; amber ≥ 70%, red ≥ 100% | ok, warn, hit | — | REQ-UI-012 |
| Positions card | Count, working orders; click → Positions | 0, n | Enter | REQ-UI-012 |
| Spreads card | Count, net P&L, % of max; click → Spread Manager | 0, n | Enter | REQ-UI-012 |
| Plan card | Active plan, week, actual vs plan; click → Portfolio | ahead, behind | Enter | REQ-UI-012 |
| Event feed | Newest first; type filters; pause; Trade# opens Trade Story | live, paused | ↑/↓, Enter | REQ-UI-013 |
| Last closed trades | 5 rows, single-leg and spread marked; "all →" Trade Logs | rows, empty | Enter | REQ-UI-013 |
| Needs attention | Unacknowledged alerts by severity; Ack | rows, empty | Enter | REQ-UI-013 |
| Diagnostics drawer | Invariants (tier, value, target), latency per stage p50/p99, alert delivery per lane, storage, Doctor (Run) | closed, open | Esc | REQ-UI-014 |

States: engine starting ("Engine starting — replaying journal 41%"), engine unreachable (banner, cards keep last values with age), no trades yet ("No trades today").

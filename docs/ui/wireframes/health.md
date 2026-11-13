# Wireframe — Health (REQ-UI-025)

```
┌──────────────────────────────────────────────────────────────────────────────────────────┐
│ Health  [Runtime READY] [● PAPER · DRY RUN] [🛡 Enable/🔴 Go Live] [↻ Restart] [⏻]          │
├──────────────────────────────────────────────────────────────────────────────────────────┤
│ ENGINE  mode READY · uptime 3h12m · journal seq 184,233 · fsync lag 0.4 ms · version 2.0.0 │
├──────────────────────────────────────────────────────────────────────────────────────────┤
│ BROKERS  [IBKR READY] [Tastytrade READY data] [Schwab not linked] [Tradier not linked]     │
├────────────────────────────┬─────────────────────────────────────────────────────────────┤
│ FEEDS  SPX LIVE 0.2s …     │ PRICES  SPX 5,912.40 0.2s ▁▂▃▅  SPY … VIX                    │
├────────────────────────────┼─────────────────────────────────────────────────────────────┤
│ INVARIANTS (13) all green  │ LATENCY  stage p50 p99 p99.9  · venue class A IBKR ack/fill   │
├────────────────────────────┼─────────────────────────────────────────────────────────────┤
│ CHAIN & BARS  strikes 82   │ ALERTS  lanes backlog · delivery ok/failed                   │
├────────────────────────────┼─────────────────────────────────────────────────────────────┤
│ STORAGE  disk 212 GB free  │ DOCTOR  clock ✓ disk ✓ brokers ✓ tokens ⚠ 36h power ✓  [Run] │
└────────────────────────────┴─────────────────────────────────────────────────────────────┘
```

| Control | Behaviour | States | Keyboard | Req |
|---|---|---|---|---|
| Runtime chip | Platform mode | BOOTING … READY, EXIT_ONLY, HALTED | — | REQ-UI-025 |
| Dry Run control | Same as SystemControlBar | dry on, off | Enter | REQ-UI-025 |
| Restart | Confirm; RTH blackout message; readiness steps | idle, pending, blocked | Enter | REQ-UI-025 |
| Engine panel | Mode, uptime, journal seq, fsync lag, version | — | — | REQ-UI-025 |
| Broker cards | Connection FSM state, accounts, last heartbeat | 8 states | — | REQ-UI-025 |
| Feeds panel | Quality and age per instrument | LIVE, STALE, DOWN, WARMING | — | REQ-UI-025 |
| Prices table | Price, age, sparkline per instrument | — | — | REQ-UI-025 |
| Invariants panel | Value, target, tier, status per invariant | ok, warn, critical | — | REQ-UI-025 |
| Latency panel | Per stage p50/p99/p99.9 histogram bars; per venue with class label | — | — | REQ-UI-025 |
| Chain & bars panel | Subscribed strikes, VOG-ready, bar cache size, backfill | — | — | REQ-UI-025 |
| Alerts panel | Lane backlog, sent, failed, suppressed | — | — | REQ-UI-025 |
| Storage panel | Disk, journal size, DB sizes, last backup | — | — | REQ-UI-025 |
| Doctor panel | Each check PASS/WARN/FAIL; Run button | — | Enter | REQ-UI-025 |
| Scenario player (mock) | Choose scenario, speed 1×/10×/60×, pause, step | — | Enter | REQ-UI-035 |
| Events drawer (mock) | Live event stream with topic and seq | open, closed | Esc | REQ-UI-035 |

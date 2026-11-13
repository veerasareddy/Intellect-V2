# 20 — Runtime Invariants

The invariant engine evaluates every 1 s and on every committed event that can change a
value. Each invariant has exactly one tier (REQ-A-022). Thresholds live in the config
manifest and are displayed in the Dashboard Diagnostics drawer.

## Tiers

| Tier | Response | Clears |
|---|---|---|
| HALT | New entries blocked platform-wide; protection and exits continue | Automatically when the condition recovers |
| SCOPE | New entries blocked on the affected ExposureKey, instrument or venue only | Automatically |
| REPORT | Operator alert and Health entry; no trading effect. The alert text never says trading paused | Value returns to target |
| HEAL | Automatic repair with backoff, then REPORT if repair fails 3 times | Repair succeeds |

Only these four may be HALT: `journal_append_failures`, `database_integrity`,
`engine_heartbeat_age`, `ledger_unbalanced_entries`.

## Invariants

| Invariant | Target | Warning | Critical | Tier | Evaluated from |
|---|---|---|---|---|---|
| `journal_append_failures` | 0 | — | ≥ 1 | HALT | journal writer |
| `database_integrity` | ok | — | fail | HALT | boot and hourly `integrity_check` |
| `engine_heartbeat_age` | < 2 s | 2 s | 5 s | HALT | invariant engine self-check |
| `ledger_unbalanced_entries` | 0 | — | ≥ 1 | HALT | projector |
| `unprotected_exposure_seconds_over_budget` | 0 | > 0 | > 2 s on any key | SCOPE | protection FSM timers |
| `protection_over_coverage` | 0 | — | ≥ 1 key | SCOPE | protection FSM |
| `unknown_orders` | 0 | 1 | ≥ 3 | SCOPE | order FSM |
| `oversell_events` | 0 | — | ≥ 1 | SCOPE | ledger (short where long expected) |
| `reconcile_mismatches` | 0 | 1 | ≥ 3 | SCOPE | reconciliation |
| `wealth_drift` | 0 | > $0 | > $5 | REPORT | wealth projector |
| `fill_to_protection_p99` | ≤ 100 µs | 100 µs | 2 ms | REPORT | PipelineTrace histograms |
| `signal_to_wire_p99` | ≤ 100 µs | 100 µs | 2 ms | REPORT | PipelineTrace histograms |
| `feed_stale_instruments` | 0 | 1 | ≥ 2 | HEAL | MarketHub feed FSM |
| `alert_critical_backlog` | < 10 | 10 | 50 | REPORT | notify lanes |
| `journal_fsync_lag_ms` | < 5 | 5 | 50 | REPORT | group commit |
| `disk_free_mb` | > 2,048 | 2,048 | 512 | REPORT (SCOPE all entries below 512) | Doctor |
| `clock_drift_ms` | < 100 | 100 | 1,000 | REPORT | Doctor (NTP) |

A collector that cannot measure **raises**; it never returns a healthy default. A failed
collector for a HALT invariant is itself HALT.

## Review checklist (pull-request template, REQ-TEST-011)

Any "yes" means changes are required.

1. Does this introduce a second writer for any state in 06-single-authority-laws?
2. Does any error path proceed with an order or close (fail open)?
3. Can safety state exist only in memory (not journaled)?
4. Can this change the number of live protective sells on an ExposureKey?
5. Is P&L computed anywhere other than the ledger?
6. Can a trade close without broker-zero evidence?
7. Does replaying any event produce a second effect?
8. Does a restart lose any shield, protection or order state?
9. Does this act on a USER_MANAGED or UNRESOLVED position without an owner command?
10. Does a test double offer a capability the production component lacks?
11. Is one concept now implemented in two places?
12. Is any new config field not read by the engine?

# 20 — Runtime Invariants

The invariant engine evaluates every 1 s and on every committed event that can change a
value. Each invariant has exactly one tier (REQ-A-022). Thresholds live in the config
manifest and are displayed in the Health page Diagnostics drawer.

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
| `unknown_orders` | 0 | 1 | ≥ 3 | SCOPE | order FSM (UNKNOWN and UNKNOWN_OWNER_ACKNOWLEDGED both count) |
| `late_fill_watches` | 0 | 1 | ≥ 3 | REPORT | order FSM (each keeps its ExposureKey quarantined) |
| `oversell_events` | 0 | — | ≥ 1 | SCOPE | ledger (short where long expected) |
| `reconcile_mismatches` | 0 | 1 | ≥ 3 | SCOPE | reconciliation |
| `wealth_drift` | 0 | > $0 | > $5 | REPORT | wealth projector |
| `fill_to_protection_p999` | ≤ 35 ms | 20 ms | 35 ms | REPORT | PipelineTrace histograms (durable flush included) |
| `signal_to_handoff_p999` | ≤ 35 ms | 20 ms | 35 ms | REPORT | PipelineTrace histograms (durable flush included) |
| `executable_sell_over_long` | 0 | — | ≥ 1 allocation | SCOPE | protection (REQ-PRT-015, REQ-PRT-018): Σ over distinct native sells; any value is a defect and triggers OVERLAP_DETECTED |
| `orphan_intellect_orders` | 0 | — | ≥ 1 | SCOPE | reconciliation (ADR-0011 §6) |
| `replace_gap_ms_max` | < 2,000 | 1,000 | 2,000 | REPORT | protection REPLACING timers (REQ-PRT-016) |
| `allocation_ledger_mismatch` | 0 | — | ≥ 1 key | SCOPE | projector (REQ-A-024) |
| `budget_leases_over_owner` | 0 | — | > $0 | SCOPE (all entries) | PortfolioGuard (REQ-A-027): owner budget − committed risk − unspent leases below 0 |
| `unqualified_quote_entry_attempts` | 0 | 1 | ≥ 3 | REPORT | dispatch-time gate (REQ-API-009) |
| `marketable_buy_unfilled` | 0 | 1 | ≥ 3 per session | REPORT | OrderTrace watchdog (17b L-26) |
| `feed_stale_instruments` | 0 | 1 | ≥ 2 | HEAL | MarketHub feed FSM |
| `option_history_coverage_pct` | 100 | < 100 | < 95 | SCOPE (entries on the instrument) | history keeper (REQ-MD-022), per instrument |
| `history_vendor_unavailable` | 0 | 1 | ≥ 5 contracts | REPORT | history keeper |
| `history_topup_overdue` | 0 | 1 run late | 2 runs late | REPORT | history scheduler (REQ-MD-020) |
| `instrument_switch_unready_s` | < 60 | 60 | `md.history.switch_alert_s` | REPORT | history keeper (REQ-MD-021) |
| `studio_orphan_resources` | 0 | — | ≥ 1 | HEAL | resource ledger: a task, timer, cache, cooldown, claim or queued signal held for a definition that is not ACTIVE or PAUSED, **evaluated only after its retirement reached `CLEANUP_COMPLETE` or `studio.cleanup_deadline_s` has passed**, so cleanup in progress is not reported as an orphan (12 §9.8, CI-1, CI-6) |
| `studio_barrier_lag` | 0 | — | ≥ 1 for 1 s | SCOPE (entries on that account) | an AccountAuthority has not applied the latest activated plan epoch; it accepts no entry until it has (CI-14) |
| `studio_stale_evaluation` | 0 | — | ≥ 1 | SCOPE (entries of that strategy) | plan check: the effective plan holds a definition whose lifecycle state is not ACTIVE or PAUSED, or a strategy references a scanner outside the plan (CI-3, CI-4) |
| `studio_resurrected_definition` | 0 | — | ≥ 1 | SCOPE (entries of that strategy) | boot and apply: a definition is ACTIVE in the plan while its journaled state is RETIRING, ARCHIVED or PURGED (CI-7, REQ-STU-010) |
| `studio_retiring_stuck` | 0 | 1 for 60 s | 1 for 300 s | HEAL | a RETIRING strategy with zero obligations that has not become ARCHIVED (CI-8) |
| `alert_critical_backlog` | < 10 | 10 | 50 | REPORT | notify lanes |
| `journal_flush_p999_ms` | < 10 | 10 | 25 | REPORT | journal writer, per OS |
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
13. Can any venue mutation leave the engine before its journal record is durable?
14. Can two sells that are both able to fill cover the same quantity at any moment?
15. Can a trade become FINAL, or an order be released, while something can still fill?

# 20 — Runtime Invariants

The invariant engine evaluates every 1 s and on every committed event that can change a
value. Each invariant has exactly one tier (REQ-A-022). Thresholds live in the config
manifest and are displayed in the Dashboard's Diagnostics drawer (REQ-UI-014).

## Tiers

| Tier | Response | Clears |
|---|---|---|
| HALT | The HALTED safety state latches (16 §7): new entries are refused platform-wide; protection and risk-reducing exits continue | Only by the owner's re-authenticated Resume command, accepted once every HALT condition is healthy. The latch outlives the condition and a restart (REQ-SAF-002, ADR-0030) |
| SCOPE | New entries blocked on the affected ExposureKey, instrument or venue only; for `wealth_drift` only the automated entries on that plan in that environment (16 §7, ADR-0042) | Automatically |
| REPORT | Operator alert and Diagnostics entry; no trading effect. The alert text never says trading paused | Value returns to target |
| HEAL | Automatic repair with backoff, then REPORT if repair fails 3 times | Repair succeeds |

Only these four may be HALT: `journal_append_failures`, `database_integrity`,
`engine_heartbeat_age`, `ledger_unbalanced_entries`.

The safety state of 16 §7 follows the tiers: a HALT breach latches HALTED; an active SCOPE block
makes the platform DEGRADED in that scope, with its reason; REPORT and HEAL do not by themselves
change the safety state.

## Invariants

| Invariant | Target | Warning | Critical | Tier | Evaluated from |
|---|---|---|---|---|---|
| `journal_append_failures` | 0 | — | ≥ 1; a commit that hangs beyond `journal.hang_limit_ms` counts as one (10 §2) | HALT | the journal writer's answer, and the watchdog for a hang (04 §7a) |
| `database_integrity` | ok | — | fail | HALT | `integrity_check` at boot and before a backup; `quick_check` every hour (10 §4); at a start a log of the database that cannot be read whole, healthy again once `integrity_check` has passed (10 §4, ADR-0056); a journal row that cannot be read when the engine looks up whether a key was processed before (REQ-A-017) |
| `engine_heartbeat_age` | < 2 s | 2 s | 5 s | HALT | the watchdog, on a thread other than the trading core it watches; and the trading core for the watchdog (04 §7a) |
| `ledger_unbalanced_entries` | 0 | — | ≥ 1 | HALT | the AccountAuthority before it emits an entry, and the journal writer before it commits one (10 §4) |
| `unprotected_exposure_seconds_over_budget` | 0 | > 0 | > 2 s on any key | SCOPE | facts, every second: the open quantity in the ledger and the engine's sells that cover it; never the state of protection or of the stop ladder (13 §6, ADR-0041) |
| `protection_over_coverage` | 0 | — | ≥ 1 key | SCOPE | protection FSM |
| `unknown_orders` | 0 | 1 | ≥ 3 | SCOPE | order FSM (UNKNOWN and UNKNOWN_OWNER_ACKNOWLEDGED both count) |
| `late_fill_watches` | 0 | 1 | ≥ 3 | REPORT | order FSM (each keeps its ExposureKey quarantined) |
| `oversell_events` | 0 | — | ≥ 1 | SCOPE | ledger (short where long expected) |
| `reconcile_mismatches` | 0 | 1 | ≥ 3 | SCOPE | reconciliation |
| `wealth_drift` | $0.00 | — | not $0.00, in either direction | SCOPE (automated entries on that plan in that environment) | wealth projector, per plan and environment (15 §7): any value is a defect, and the stage capital is unknown while it stands (`PLAN_CAPITAL_UNKNOWN`, 30 §3a) |
| `fill_to_protection_p999` | ≤ 35 ms | 20 ms | 35 ms | REPORT | PipelineTrace histograms (durable commit included) |
| `signal_to_handoff_p999` | ≤ 35 ms | 20 ms | 35 ms | REPORT | PipelineTrace histograms (durable commit included) |
| `executable_sell_over_long` | 0 | — | ≥ 1 allocation | SCOPE | protection (REQ-PRT-015, REQ-PRT-018): Σ over distinct native sells; any value starts the excess rule (13 §1). Its cause is a defect, or a sale by the owner at the broker (ADR-0041) |
| `orphan_intellect_orders` | 0 | — | ≥ 1 | SCOPE | reconciliation (ADR-0011 §6) |
| `replace_gap_ms_max` | < 2,000 | 1,000 | 2,000 | REPORT | protection REPLACING timers (REQ-PRT-016) |
| `allocation_ledger_mismatch` | 0 | — | ≥ 1 key | SCOPE | projector (REQ-A-024) |
| `fill_booked_twice` | 0 | — | ≥ 1 key | SCOPE | projector (REQ-ACC-001): an `exec_key` with more than one fill entry in one trade that no reversal took back. Its cause is a defect (ADR-0054) |
| `risk_committed_over_capital` | 0 | — | > $0 | SCOPE (all entries) | RiskAuthority (REQ-RSK-005): the amount by which Σ committed risk exceeds risk capital (30 §5); any value blocks new entries. An order that came back (30 §5), a fall of the equity and a lower `risk.capital_cap` can cause it; anything else is a defect |
| `unqualified_quote_entry_attempts` | 0 | 1 | ≥ 3 | REPORT | dispatch-time gate (REQ-API-009) |
| `marketable_buy_unfilled` | 0 | 1 | ≥ 3 per session | REPORT | OrderTrace watchdog (17b L-26) |
| `feed_stale_instruments` | 0 | 1 | ≥ 2 | HEAL | MarketHub feed FSM |
| `option_history_coverage_pct` | 100 | < 100 | < 95 | SCOPE (entries on the instrument) | history keeper (REQ-MD-022), per instrument |
| `history_vendor_unavailable` | 0 | 1 | ≥ 5 contracts | REPORT | history keeper |
| `history_topup_overdue` | 0 | 1 run late | 2 runs late | REPORT | history scheduler (REQ-MD-020) |
| `instrument_switch_unready_s` | < 60 | 60 | `md.history.switch_alert_s` | REPORT | history keeper (REQ-MD-021) |
| `studio_plan_mismatch` | 0 | — | ≥ 1 | SCOPE (entries of that strategy) | plan check at boot and at every apply (REQ-STU-007, REQ-STU-008): the active plan holds a definition version that is not ACTIVE, or the evaluation job and subscription sets in use differ from the sets derived from the active plan and the open trades (12 §9.8) |
| `live_entry_without_approval` | 0 | — | ≥ 1 | SCOPE (entries of that strategy) | trading core (REQ-RSH-006): a live automated entry order whose strategy version held no journaled approval when the order was created; any value is a defect |
| `recorder_gap_s` | 0 | ≥ 15 | ≥ 60 | REPORT | recorder (REQ-RSH-002): the longest time in the session for which the feed, while LIVE, sent messages of a series that is recorded and none of them was written to `recordings/`. A series of which nothing comes does not count; the limits are the feed's own stale and down times (REQ-MD-002) |
| `alert_critical_backlog` | < 10 | 10 | 50 | REPORT | notify lanes |
| `journal_commit_p999_ms` | < 10 | 10 | 25 | REPORT | journal writer, per OS |
| `disk_free_mb` | > 2,048 | 2,048 | 512 | SCOPE (all entries) | Doctor. The warning alerts and blocks nothing; the block starts at the critical limit (`DISK_SPACE_LOW`, 16 §7) |
| `clock_drift_ms` | < 100 | 100 | 1,000 | REPORT | Doctor (NTP) |

A collector that cannot measure **raises**; it never returns a healthy default. A failed
collector for a HALT invariant is itself HALT. No HALT invariant is measured on the thread whose
failure it would show (ADR-0041).

## Review checklist (pull-request template, REQ-TEST-011)

Any "yes" means changes are required.

1. Does this introduce a second writer for any state in 06?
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
13. Can any venue mutation leave the engine before its journal record is committed and durable (`seq ≤ durable_seq`)?
14. Can two sells that are both able to fill cover the same quantity at any moment?
15. Can a trade become FINAL, or an order be released, while something can still fill?
16. Does this add rule, sizing, ledger, protection or fill logic under `ui/`?
17. Does this relax a configured rule to produce a trade?
18. Does this add a line that no requirement needs, repeat something that exists, or add a test that proves only what another one proves? (ADR-0059)

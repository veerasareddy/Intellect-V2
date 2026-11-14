# 24 — Decision Register

Each open decision is `DECISION_PENDING` until the owner signs it off. The spec states the
safe default that Phase 1 uses so work is not blocked.

| ID | Question | Options | Safe default used now | Affects | Status |
|---|---|---|---|---|---|
| D-01 | Return % denominator | (a) net ÷ entry premium cost; (b) net ÷ capital allocated; (c) gross ÷ premium | (a) | REQ-ACC-004, receipts, analytics | DECISION_PENDING |
| D-02 | Keep V1's sizing ceiling (sizing capital capped at week-1 seed)? | (a) keep; (b) drop, size from ladder level | (a) keep, to match V1 behaviour in shadow mode | REQ-SIG-011, 15-wealth | DECISION_PENDING |
| D-03 | Confirm dialog for `Shift+X` / `Shift+F` in live | (a) none (V1); (b) confirm in live only; (c) always | (b) | REQ-UI-021 | DECISION_PENDING |
| D-04 | Fee timeout before a receipt becomes FINAL | 5 / 30 / 120 minutes | 30 minutes | REQ-ACC-006 | DECISION_PENDING |
| D-05 | Automated spread lane in V2.0 or V2.1 | (a) V2.0; (b) V2.1 (manual spreads in V2.0) | (b) | 14-spreads §8 | DECISION_PENDING |
| D-06 | IBKR client implementation | (a) `ibapi` crate; (b) owned TWS socket client | (a) after a Phase 2 S0 spike proves place, amend, cancel, BAG combos, executions, commission reports and reconnect | REQ-A-002 | DECISION_PENDING |
| D-07 | ES/NQ option expiry cut-off time | 16:00 ET or 16:15 ET | 16:00 ET | 11-market-data §1 | DECISION_PENDING |
| D-08 | Licensing | (a) off (interface only); (b) signed license file with tiers | (a) | REQ-REL-011 | DECISION_PENDING |
| D-09 | Default target % for new lanes | 3% / 10% / 25% | 25% (V1 `profit_pct_override`) | 18-config-manifest | DECISION_PENDING |

## Owner decisions signed 2026-11-13 (independent review response)

The owner answered the review questions on 2026-11-13 ("Yes … do it sensibly … UI we are
good"). Items marked **delegated** were decided by Kiro under that instruction; the owner can
override any of them before `ARCHITECTURE_FROZEN`.

| ID | Question | Decision | Basis | Affects | Status |
|---|---|---|---|---|---|
| D-10 | Durable intent before any broker side effect? | Yes. Every venue mutation (place, cancel, replace) waits for its journal record to be fsynced; ADR-0011 replaces ADR-0004 | Review B01 | REQ-A-013, 03, 04 §5, 10 §2 | SIGNED |
| D-11 | Repricing on a venue without a certified atomic replace | Cancel, wait for the confirm, then place; a bounded coverage gap is accepted; two executable sells for the same quantity are never allowed (ADR-0012) | Review B02 | REQ-PRT-004, REQ-PRT-015, 13 §3 | SIGNED |
| D-12 | Binding latency target | Validated signal → transport handoff p99.9 ≤ 35 ms on the reference workload, durability and queue time included; microsecond figures are non-binding stretch targets | Review H02 | REQ-PERF-001, REQ-PERF-002, 03 | SIGNED |
| D-13 | Page set | The V1 page set the owner tested in `ui-v1` (ADR-0013), plus the V2 additions listed in 28 §1; not the five-workspace layout | Review B07; owner "UI we are good" | REQ-UI-002, 28 | SIGNED |
| D-14 | Features deferred from V2.0 | Backtest lab, AI postmortem, Labs/Discovery, Options Intelligence page (GEX walls, max pain, IV rank charts), Charts and Live Feed pages (their content lives on Health and Manual), real SMS delivery → V2.1. Each is a row in 29-parity-register with its version | Review B07, H07 (delegated) | 01 §1, 28 §6, 29 | SIGNED (delegated) |
| D-15 | Crate count | Nine crates kept; 04 §3 gives the reason for each. Reconciled against the reviewer's eight-crate list when that list is received | Review H10 (delegated) | REQ-A-014 | SIGNED (delegated) |
| D-16 | Spread leg exposure when the owner does not answer | Cancel the combo remainder at once; after `spread.leg_exposure_owner_window_s` (60 s) buy back any naked short leg with a marketable-limit ladder. Risk-reducing only, never a new leg | Review H05 (delegated) | REQ-SPR-012, 14 §7 | SIGNED (delegated) |
| D-17 | Unattended trading | Two modes: ATTENDED (default) and UNATTENDED_ALWAYS_ON (AC power, OS sleep inhibited by the engine). Broker-side stop orders stay off until a venue's native OCO is certified | Review H09 (delegated) | REQ-REL-013, 25 §9 | SIGNED (delegated) |
| D-18 | Alert recipients | One owner per install; the owner may enroll several verified receive-only recipients per channel. Recipients have no command authority | Review H07 (delegated) | REQ-ALR-008 | SIGNED (delegated) |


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

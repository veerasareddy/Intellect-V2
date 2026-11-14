# 22 — V1 Gold Register

V1 took a year of production incidents to get these right. V2 keeps every one on purpose.
Each item maps to a V2 requirement and a test, so it cannot be lost in the rebuild.

| ID | Kept from V1 | V1 source (reference only) | Requirement | Test |
|---|---|---|---|---|
| G-01 | Single-sell invariant; fill → protection obligation; partial sell counts as live coverage; `required_exit = attributable_exposure − confirmed_exits` | `sell_protection_guarantor.py`, steering laws | REQ-PRT-001, REQ-PRT-002, REQ-PRT-003 | T-PRT-002 |
| G-02 | No amend within 1 tick (Error 201 lessons); IBKR amend in place. V1's place-then-cancel on other brokers is **not** kept: it allowed two executable sells (review B02); V2 uses certified replace modes or cancel-then-place (ADR-0012) | `multi_broker_protection.py`, `outbox_protocol.py` | REQ-PRT-004 | T-PRT-004 |
| G-03 | Exactly two shields with durable rule state; hard stop always armed on the fresh bid; stop-exit ladder; market-time hold | `v2_position_watchdog.py`, `stop_exit_ladder.py`, `shield_resolver.py` | REQ-PRT-007, REQ-PRT-008, REQ-PRT-010, REQ-PRT-011 | T-PRT-011 |
| G-04 | Dry Run asymmetry: blocks automated entries only; never protection, manual orders or cancels; badged alerts; auto-dry-run option | `order_executor.py`, `system.py` | REQ-DRY-003, REQ-DRY-005, REQ-DRY-006, REQ-DRY-008 | T-DRY-005 |
| G-05 | VOG on the selected strike's own chart; OSS two layers; Veera Moxy; TOS-exact SMA-seeded EMA; trend decision gate; VIX regime; signal cooling key; delta tolerance table | `strike_chart_gate.py`, `option_strike_scanner.py`, `veera_rule_contract.py`, `delta_strike_picker.py`, `signal_cooling.py` | REQ-SIG-002, REQ-SIG-005, REQ-SIG-007, REQ-SIG-013, REQ-SIG-015 | T-SIG-007 |
| G-06 | DXFeed owns option history; 5-session seeding with 09:25–09:43 burst reseed; bar-origin precedence; fresh-bar and last-bar-age checks; canonical contract index | `option_chain_bar_cache.py`, `history_fill_service.py` | REQ-MD-004, REQ-MD-006, REQ-MD-007, REQ-A-015 | T-MD-006 |
| G-07 | Feed liveness 15 s re-subscribe / 60 s escalate; boot readiness gate; RTH restart blackout | `feed_liveness_supervisor.py`, `_evaluate_startup_gate`, `system.py` | REQ-MD-002, REQ-MD-011, REQ-API-007 | T-MD-002 |
| G-08 | Broker-zero closure; position absent ≠ closed; orphans imported as UNRESOLVED; per-key quarantine; protection readiness separate from entry readiness | `trade_close_service.py`, `exposure_owner_resolver.py` | REQ-ACC-006, REQ-A-023, REQ-PRT-014 | T-ACC-006 |
| G-09 | Execution broker persisted per trade, fail closed with no fallback; target % resolved at entry, fail closed if missing | `v2_execution_engine.py` (EBR), canonical runtime contract §4 | REQ-A-019, REQ-A-020 | T-A-019 |
| G-10 | Capital changes only with a ledger row; seed floor with PLAN_FLOOR_CREDIT; simulated trades never in wealth; live-price sizing with re-ask after a tick move | `wealth_ledger.py`, `wealth_manager.py` | REQ-WM-002, REQ-WM-004, REQ-WM-005, REQ-SIG-011 | T-WM-004 |
| G-11 | Serialized Tastytrade token store; spread close-price bounds; refuse unsafe legging | `tastytrade_token_store.py`, spread integrity rules | REQ-A-002, REQ-SPR-003, REQ-SPR-005 | T-SPR-005 |
| G-12 | Every refusal names its evidence; invariant tiers HALT/SCOPE/REPORT/HEAL; the 12-question review | `runtime-invariants.md` | REQ-A-018, REQ-A-022, REQ-TEST-011 | T-A-018 |
| G-13 | UI: Quick Buy; preflight with live-bid drift (now inline, two-press); T/M/W spread pill; parity-implied underlying; instrument switch conflict with pinned protection; after-hours ES badge; keep-alive pages; hotkeys | `ManualOrdersPage.tsx`, `ConfirmDialog.tsx`, `DeltaStrikeGrid.tsx`, `App.tsx` | REQ-UI-019, REQ-UI-022, REQ-UI-021, REQ-MD-013 | T-UI-013 |
| G-14 | Per-stage PipelineTrace timing, now in nanoseconds with HDR histograms | `pipeline_telemetry.py` | REQ-PERF-005 | T-PERF-005 |
| G-15 | Wealth plan ladders WM231K–WM2320K with weekly T1/T2/T3 milestones | `modules/wealth_model/*.csv` | REQ-WM-001 | T-WM-001 |
| G-16 | Shield rule state survives restart; MKT-requested flags re-arm and dedupe | `_DURABLE_SHIELD_ATTRS` | REQ-PRT-010 | T-PRT-010 |

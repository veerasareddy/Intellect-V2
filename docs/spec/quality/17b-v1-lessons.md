# 17b — V1 lessons, kept behaviours and isolation

V1 is the source of three things and nothing else: the incidents V2 must never repeat (§1), the
behaviours a year of production proved right (§2), and a running system V2 must never disturb
(§3). V1 output is never an expected value in a V2 test (ADR-0026).

## 1. Lessons

Each V1 incident below is turned into a V2 rule and a permanent test (REQ-TEST-004). The replay
fixture of each test reproduces the V1 conditions and states what must not happen; the test fails
if V2 would repeat the incident.

| ID | V1 incident | Root cause | V2 rule | Requirement | Test |
|---|---|---|---|---|---|
| L-01 | 27 stacked protective sells, IBKR Error 201 margin rejections | Six independent SELL paths raced on the same contract | One AccountAuthority per account; exits only via protection desired-state | REQ-A-001, REQ-A-009 | T-L-001 |
| L-02 | SPG oversell S42246 | Sweep sold directly after the protective sell had already filled | All sells come from desired state computed after every fill on the same thread | REQ-PRT-003 | T-L-002 |
| L-03 | Target drifted from 6% to 2% | Post-fill code re-read raw config instead of the resolved target | Target % resolved at entry, persisted, missing → fail closed | REQ-A-020 | T-L-003 |
| L-04 | One UNKNOWN order blocked protection for every position | Single readiness flag for entries and protection | Per-ExposureKey quarantine; protection readiness separate from entry readiness | REQ-PRT-014, REQ-A-022 | T-L-004 |
| L-05 | Orphan position left unprotected | Dispatcher refused to act for a trade it did not own | Unknown positions imported as EXTERNAL/UNRESOLVED and alerted, never silently ignored | REQ-A-023 | T-L-005 |
| L-06 | Oversell from a stale `ib.portfolio()` snapshot after a sell filled | Position truth read from a lagging cache | Closure and sizing of exits use ledger quantity plus a fresh broker query | REQ-ACC-006 | T-L-006 |
| L-07 | Wealth applied twice for one trade | Several close paths each posted P&L | One close path; wealth posting in the same journal transaction as CLOSED_FINAL; UNIQUE(event_id) | REQ-WM-002, REQ-WM-006 | T-L-007 |
| L-08 | 92% of trades on 2026-09-10 had `con_id = 0`, so VOG saw 0/200 bars while the cache held 200 | Broker conId used as the bar cache identity | ContractId is the only identity; broker IDs are mappings | REQ-A-015 | T-L-008 |
| L-09 | OSS `cooldown_seconds` shown in the UI but never read; strikes re-alerted every 60 s | Config field with no consumer | Schema-coverage test: every manifest field is read | REQ-CFG-002 | T-L-009 |
| L-10 | OSS and the engine evaluated the same Veera rule with different Moxy defaults | Rule table copied in two places | One Veera rule registry with one default per sub-option | REQ-SIG-014, REQ-A-011 | T-L-010 |
| L-11 | Dry run refused to protect a real position (M08338A8F, −$1,240) | Dry run gated protective sells as well as entries | Dry Run applies to automated entries only | REQ-DRY-005 | T-L-011 |
| L-12 | A 0.35 catastrophic floor silently replaced the operator's 65% stop (Oct 26–30 losers closed at −35..−42%) | Several overlapping stop systems | Exactly two shields; one hard stop per shield, always armed, level validated | REQ-PRT-007, REQ-PRT-008 | T-L-012 |
| L-13 | Stop evaluated on `marketPrice` that refreshed every 3 min (S33FD5B67 sat at −32..−47% for 7 min) | Stale mark read before the streaming bid | Stop price = fresh bid ≤ 15 s first, fallbacks named | REQ-PRT-008 | T-L-013 |
| L-14 | `round_to_tick` turned 2.40 into 2.35 | Floating-point rounding | Fixed-point integer tick math; on-tick prices unchanged | REQ-A-016, REQ-MD-008 | T-L-014 |
| L-15 | Every fill raised for a week (2026-09-21 to 09-28) because a local import shadowed a module name in `on_order_filled` | Dynamic language runtime error on the hottest path | Rust compile-time name resolution; fill handler covered by replay tests | REQ-G-007, REQ-TEST-004 | T-L-015 |
| L-16 | WM232K fell from $2,000 to $120 on 41 simulated trades | Simulated fills entered the real wealth ladder | DRY and simulated venues never post to wealth | REQ-WM-005 | T-L-016 |
| L-17 | Release seed shipped other users' accounts with working passwords and the Telegram bot token | Distribution built from the live database | No database ships; a release carries plain versioned data files only; secrets in the keychain | REQ-SEC-004, REQ-SEC-003 | T-L-017 |
| L-18 | "Go Live" call turned dry run ON | Dry-run command defaulted `enabled=true` | `enabled` is required with no default | REQ-DRY-002 | T-L-018 |
| L-19 | Market flatten oversold (S868B3C1E, short 19) | Market sell placed while an old sell could still fill | Before MKT flatten, every other sell on the key must be confirmed dead, else refuse | REQ-PRT-011 | T-L-019 |
| L-20 | A partially filled sell was recorded as terminal, allowing a second sell | Liveness list excluded PARTIAL | PARTIAL is live coverage | REQ-PRT-002 | T-L-020 |
| L-21 | Tastytrade refresh token invalidated by concurrent re-auth | Single-use token exchanged from several places | One serialized token store per venue | REQ-A-002 | T-L-021 |
| L-22 | Restart re-ran a time stop over a profit lock | Shield state lived only in memory | Shield state journaled and restored before first evaluation | REQ-PRT-010 | T-L-022 |
| L-23 | Spread close recorded at 436.00 on a 10-point spread | Parent spread price guessed instead of validated | Close-price bounds; P&L from per-leg executions | REQ-SPR-005, REQ-SPR-006 | T-L-023 |
| L-24 | VOG passed trades with insufficient data while its comment said fail-closed | Two behaviours behind one flag | INSUFFICIENT_DATA always rejects | REQ-SIG-008 | T-L-024 |
| L-25 | A 12,082-line config page and fields drifting between UI and backend | Hand-written forms and types | Manifest-generated forms; generated TS contract | REQ-CFG-001, REQ-API-008 | T-L-025 |
| L-26 | BUY limit above both the displayed bid and ask; the UI said the order was placed; no fill was confirmed (owner P0 report, intermittent) | Quote shown, limit sent and broker status were never tied together, so the cause (stale quote, offer moved, broker price cap or hold, missed fill callback, UI showing "placed" before the venue ack) could not be told apart | Every order carries an OrderTrace (displayed quote and age → preflight quote → submitted limit after tick snap → native contract and account → each venue status → executions → UI state); the UI never says "placed" before the venue ack; marketability is recorded as a diagnostic, never as a fill promise; a marketable BUY unfilled after `entry.marketable_unfilled_alert_ms` raises `order.marketable_not_filled` with the trace | REQ-TEST-012, REQ-MD-015, REQ-UI-048 | T-L-026 |
| L-27 | V1 evaluated an entry or exit condition the wrong way round (owner report) | No test fixed the direction of each relation or the sign of each exit rule, so a reversed comparison passed unnoticed | Each relation is evaluated exactly as written, with its result at exact equality fixed in the catalogue; truth tables for every relation, mirrored for calls and puts, and a sign test for every exit rule; a flipped comparison fails the mutation run | REQ-TEST-013, REQ-STU-004 | T-TEST-013 |
| L-28 | Broker onboarding from the UI was unreliable (owner report) | A connect attempt did not say which step failed or why | One card and one button per broker, asking only what that broker needs; every attempt reports the stage it reached (reach, authenticate, entitlements, accounts found) and the exact reason for a failure; the adapter declares its authentication needs and the engine checks them before routing | REQ-UI-041, REQ-A-031 | T-UI-041 |
| L-29 | Strategy creation from the UI was unreliable (owner report) | A definition could reach the engine without one validated, acknowledged path from draft to effective | A definition change follows draft → validate → preview → apply → effective with an acknowledged version; an invalid definition is rejected with a named reason; the whole Studio lifecycle has automated tests (26 §3e) | REQ-STU-006, REQ-STU-018 | T-STU-002, T-STU-011 |

L-27, L-28 and L-29 come from the owner's reports (ADR-0026). The incident fixture of each is
written when the owner supplies the V1 evidence; until then the root-cause cell states what V2
guards against, not a finding. Their tests do not wait for the fixture: each exists from the
milestone that builds the feature (27): T-TEST-013 with the evaluator in M1, T-STU-002 and
T-STU-011 with the Studio in M1, T-UI-041 with the connect flow in M2.

### L-26 regression catalogue (REQ-TEST-012)

Each case is a replay fixture and, where marked, a venue-conformance case on a paper account.
"Marketable" means limit ≥ ask at the moment of submit; it is recorded, not promised.

| Case | Setup | Expected |
|---|---|---|
| L-26a stale displayed quote | UI shows an ask 6 s old; the real ask moved up 3 ticks | Preflight FAIL `SIDE_STALE:ask` (REQ-MD-015); no order |
| L-26b offer moved between preflight and send | Ask rises above the limit after the token | Dispatch re-check refuses with `RISK_FAT_FINGER` or sends a now non-marketable limit that the trace marks `marketable_at_submit=false` |
| L-26c broker price cap or hold | Venue holds or caps the order (IBKR PreSubmitted / held; a tastytrade price-limit response) | UI shows the venue status text; `order.marketable_not_filled` after the alert time; no second order |
| L-26d missed fill callback (conformance) | Venue fills; the execution event is dropped | Execution history recovery finds the fill (REQ-ACC-008); protection placed; trace shows `fill_source=history` |
| L-26e UI shows placed before ack | Socket write succeeds, venue never acks | UI state stays SENT; order goes UNKNOWN after the ack timeout; never shown as working |
| L-26f wrong native contract or account | Mapping points at another series or account | Refused before send (`CONTRACT_MAPPING_CONFLICT`, account fence) |
| L-26g paper venue slow fill (conformance) | Paper account fills 3–10 s late | Trace shows each venue status with timestamps; no duplicate order |

## 2. Kept behaviours

V1 took a year of production incidents to get these right. V2 keeps every one on purpose. Each
item maps to a V2 requirement and a test, so it cannot be lost in the rebuild. What is kept is
the behaviour, proven by V2's own tests against independent oracles (ADR-0026); the V1 source
column is named for the record and no V2 task opens those files (§3).

| ID | Kept from V1 | V1 source (reference only) | Requirement | Test |
|---|---|---|---|---|
| G-01 | Single-sell invariant; fill → protection obligation; partial sell counts as live coverage; `required_exit = attributable_exposure − confirmed_exits` | `sell_protection_guarantor.py`, steering laws | REQ-PRT-001, REQ-PRT-002, REQ-PRT-003 | T-PRT-002 |
| G-02 | No amend within 1 tick (Error 201 lessons); IBKR amend in place. V1's place-then-cancel on other brokers is **not** kept: it allowed two executable sells (review B02); V2 uses certified replace modes or cancel-then-place (ADR-0012) | `multi_broker_protection.py`, `outbox_protocol.py` | REQ-PRT-004 | T-PRT-004 |
| G-03 | Exactly two shields with durable rule state; hard stop always armed on the fresh bid; stop-exit ladder; market-time hold | `v2_position_watchdog.py`, `stop_exit_ladder.py`, `shield_resolver.py` | REQ-PRT-007, REQ-PRT-008, REQ-PRT-010, REQ-PRT-011 | T-PRT-011 |
| G-04 | Dry Run asymmetry: it applies to automated entries only (V2 sends them to the simulator and measures the result); never to protection, manual orders or cancels; badged alerts; auto-dry-run option | `order_executor.py`, `system.py` | REQ-DRY-003, REQ-DRY-005, REQ-DRY-006, REQ-DRY-008 | T-DRY-005 |
| G-05 | VOG on the selected strike's own chart; OSS two layers; Veera Moxy; TOS-exact SMA-seeded EMA; trend decision gate; VIX regime; signal cooling key; delta tolerance table | `strike_chart_gate.py`, `option_strike_scanner.py`, `veera_rule_contract.py`, `delta_strike_picker.py`, `signal_cooling.py` | REQ-SIG-002, REQ-SIG-005, REQ-SIG-007, REQ-SIG-013, REQ-SIG-015 | T-SIG-007 |
| G-06 | DXFeed owns option history when the DXLink stream is the provider; 5-session seeding with 09:25–09:43 burst reseed; bar-origin precedence; fresh-bar and last-bar-age checks; canonical contract index | `option_chain_bar_cache.py`, `history_fill_service.py` | REQ-MD-004, REQ-MD-006, REQ-MD-007, REQ-A-015 | T-MD-006 |
| G-07 | Feed liveness 15 s re-subscribe / 60 s escalate; boot readiness gate; RTH restart blackout | `feed_liveness_supervisor.py`, `_evaluate_startup_gate`, `system.py` | REQ-MD-002, REQ-MD-011, REQ-API-007 | T-MD-002 |
| G-08 | Broker-zero closure; position absent ≠ closed; orphans imported as UNRESOLVED; per-key quarantine; protection readiness separate from entry readiness | `trade_close_service.py`, `exposure_owner_resolver.py` | REQ-ACC-006, REQ-A-023, REQ-PRT-014 | T-ACC-006 |
| G-09 | Execution broker persisted per trade, fail closed with no fallback; target % resolved at entry, fail closed if missing | `v2_execution_engine.py` (EBR), canonical runtime contract §4 | REQ-A-019, REQ-A-020 | T-A-019 |
| G-10 | Capital changes only with a ledger row; simulated trades never in wealth; sizing at the live price, sized again after a tick move | `wealth_ledger.py`, `wealth_manager.py` | REQ-WM-002, REQ-WM-005, REQ-RSK-003 | T-WM-002 |
| G-11 | Serialized tastytrade token store; spread close-price bounds; refuse unsafe legging | `tastytrade_token_store.py`, spread integrity rules | REQ-A-002, REQ-SPR-003, REQ-SPR-005 | T-SPR-005 |
| G-12 | Every refusal names its evidence; invariant tiers HALT/SCOPE/REPORT/HEAL; the pull-request review checklist (20) | `runtime-invariants.md` | REQ-A-018, REQ-A-022, REQ-TEST-011 | T-A-018 |
| G-13 | UI: Quick Buy; preflight with live-bid drift (now inline, two-press); T/M/W spread pill; parity-implied underlying; instrument switch conflict with pinned protection; keep-alive pages; hotkeys | `ManualOrdersPage.tsx`, `ConfirmDialog.tsx`, `DeltaStrikeGrid.tsx`, `App.tsx` | REQ-UI-019, REQ-UI-022, REQ-UI-021, REQ-MD-013 | T-UI-019 |
| G-14 | Per-stage PipelineTrace timing, now in nanoseconds with HDR histograms | `pipeline_telemetry.py` | REQ-PERF-005 | T-PERF-005 |
| G-15 | Wealth plan ladders WM231K–WM2320K with weekly T1/T2/T3 milestones, as tracking targets; a TradeStart, T1 or T2 that the book has reached also bounds a size, and only downward (ADR-0042) | `modules/wealth_model/*.csv` | REQ-WM-001 | T-WM-001 |
| G-16 | Shield rule state survives restart; MKT-requested flags re-arm and dedupe | `_DURABLE_SHIELD_ATTRS` | REQ-PRT-010 | T-PRT-010 |

## 3. Isolation

V1 (`/Users/veera/Intellect-FinLab-Dev`) is a production system and runs indefinitely. V2 must
never disturb it (REQ-G-008).

| Area | V1 | V2 | Rule |
|---|---|---|---|
| Source folder | `/Users/veera/Intellect-FinLab-Dev` | `/Users/veera/Intellect-V2` | V2 work never reads or writes in the V1 folder and never runs git there |
| Git repository | V1 repo | Separate repo | No submodule, no shared remote branch |
| UI dev server port (development only) | 5173 | 5373 (`strictPort`) | V2 refuses to start if 5373 is taken rather than move to another port |
| Engine port | 8000 | None | The V2 engine opens no listening socket (REQ-SEC-002), so it cannot take a V1 port |
| Data directory | `databases/` inside the repo | `<app data>/IntellectV2/` (`~/Library/Application Support/IntellectV2` on macOS, and the OS equivalents) | No V1 database is read or copied |
| Secrets | `.encryption_key`, `intellect.env` | OS keychain, items `com.intellect.v2.*` | Never copied |
| Services | `com.intellect.finlab`, `com.intellect.kiroguardian` | None: the engine runs inside the desktop app (ADR-0025) | The V2 installer installs no service and never touches V1 plists |
| IBKR client IDs | V1's IDs | 700–799 (configurable 500–999) | Never collides with V1 |
| Broker accounts | Accounts V1 trades | Same accounts possible only with explicit owner opt-in | V2 detects V1 activity (V1 order references and client IDs) and refuses with `ACCOUNT_IN_USE_BY_V1` |
| Expected values in tests | V1 output | Golden vectors with independent provenance (REQ-TEST-003) | CI rejects a vector whose provenance is V1; V1 supplies incident fixtures only (ADR-0026) |

What V2 may take from V1: behaviour, rules, numbers, UI look, and plain business data such as
the wealth-plan ladders — always reimplemented or held as V2's own data files and fixtures, never
imported as running code. The evidence of an incident is supplied by the owner; no V2 task opens
the V1 folder to fetch it.

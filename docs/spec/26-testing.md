# 26 — Testing

Regression safety is designed in: every rule in this spec has a planned test ID, every V1
incident is a replay fixture, and the engine is deterministic so any recorded session can be
replayed bit-for-bit.

## 1. Layers

| # | Layer | What it proves | Tooling | Requirement |
|---|---|---|---|---|
| 1 | Unit | Every FSM transition (T-FSM-001…133), shield rule, ladder step, tick rounding, posting rule | `cargo test` | REQ-TEST-001 |
| 2 | Property | Balanced ledger; no oversell; ≤ 1 protective order per ExposureKey; duplicate fill has no effect; ≤ 1 trade per signal; spread leg conservation; deterministic replay | `proptest` (engine), fast-check (mock) | REQ-TEST-002 |
| 3 | Golden | Indicators, VOG decisions and sizer results equal values captured from V1 on recorded SPX and ES bars | `insta` | REQ-TEST-003 |
| 4 | Replay | Recorded sessions and every 17b lesson fixture produce the expected journal | replay harness | REQ-TEST-004 |
| 5 | Venue conformance | Place, amend, cancel, combo, partial fill, reject, disconnect, unknown order — per venue, per order type | adapter suites against paper accounts and recorded sessions | REQ-TEST-005 |
| 6 | Fault injection | Power loss at every row of the ADR-0011 crash matrix (after enqueue, after append before flush, after flush before send, after send before ack), restart twice, disk full, venue disconnect mid-replace, feed stall, alert provider down | fault harness with a power-cut block device | REQ-TEST-006 |
| 7 | Performance | Internal budgets in 03-latency; no hot-path allocation | `criterion`, allocation-counting allocator, HDR | REQ-PERF-006, REQ-PERF-008 |
| 8 | UI | Components, every control, every scenario, visual baselines 1440/1280 px, axe, render budget, network guard | Vitest, RTL, Playwright | REQ-TEST-010 |
| 9 | Shadow | V2 beside V1 on the same market data; decision diff within tolerance | shadow runner | REQ-TEST-008 |

Rules: no skipped or quarantined tests (REQ-TEST-007); a confirmed defect adds a permanent
test before its fix merges; a failing golden value is investigated, never re-blessed to make
CI green.

## 2. Venue conformance matrix

Status per cell: CERTIFIED, LIMITED (with stated policy), UNSUPPORTED, NOT_TESTED. Every cell
starts NOT_TESTED; a cell changes only with official API documentation **and** paper-account
evidence stored with the test run (REQ-TEST-005, review H08). The earlier "UNSUPPORTED
(place-then-cancel)" cells were assumptions and are withdrawn.

| Capability | IBKR | Tastytrade | Schwab | Tradier |
|---|---|---|---|---|
| LMT buy / sell | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| MKT sell | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| `replace_mode` = ATOMIC_AMEND | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| `replace_mode` = BROKER_CANCEL_REPLACE | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Cancel, with terminal confirmation | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Native combo (vertical, IC) and leg mapping | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Partial fill events | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Client order ID accepted and echoed | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Client order ID lookup is authoritative (includes closed and cancelled orders of the session) | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Execution history recovery (window, completeness) | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Execution corrections and busts | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Late fill after cancel confirm | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Commission reports | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Option contract mapping (every class in 05 §1) | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Startup authentication and re-authentication | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Reconnect + resync | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Native OCO / broker-side stop | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Auto-buyback prerequisites (single-leg buy-to-close on a spread leg, fresh position query after fill) | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |
| Expiration: exercise, assignment and cash-settlement reporting | NOT_TESTED | NOT_TESTED | NOT_TESTED | NOT_TESTED |

Data venues are certified separately: DXFeed direct (without Tastytrade), DXFeed via
Tastytrade, IBKR market data — per instrument, for quote side timestamps, epoch on reconnect,
Greeks and history (REQ-MD-014, REQ-MD-016).

Certification order per venue: **SPX → SPY → ES → NQ → QQQ → IWM** (REQ-TEST-009).

## 3. Scenario catalogue (Phase 1 mock and Phase 2 replay)

Built SPX first, then repeated for SPY, ES, NQ, QQQ and IWM (REQ-MOCK-005).

| # | Scenario | What must happen | Key requirements |
|---|---|---|---|
| 1 | `NORMAL_SESSION` | Quotes stream, scanners evaluate, a few decisions, one trade round trip | REQ-SIG-006 |
| 2 | `BUY_PARTIAL_FILL_PROTECT` | SPX BUY 1000: 200 fill → protection 200; 200 sell; 300 more fill → protection 300; remainder working | REQ-PRT-001, REQ-ACC-003 |
| 3 | `TARGET_HIT` | Protective target fills; broker-zero; receipt PROVISIONAL → FINAL | REQ-ACC-006 |
| 4 | `SHIELD_HARD_STOP_LADDER_TO_MKT` | Loss passes hard stop; RUNG0…RUNG3 never upward; MKT | REQ-PRT-011 |
| 5 | `TIME_STOP_PROFIT_LOCK` | Green at time stop → target to entry + trail, profit lock; later dip cannot reprice lower | REQ-PRT-009 |
| 6 | `SOFT_STOP_REPRICE` | Loss ≥ soft stop after time stop → target to entry − modify % | REQ-PRT-009 |
| 7 | `MAX_HOLD_EXIT` | Max hold reached → market sell via ladder | REQ-PRT-009 |
| 8 | `CANCEL_REPLACE_FILL_RACE` | Fill arrives while a cancel-replace is pending; no oversell; coverage correct | REQ-PRT-004 |
| 9 | `SPREAD_CREDIT_ENTRY_EXIT` | SPX put credit spread as native combo; take-profit at 50% | REQ-SPR-003, REQ-SPR-004 |
| 10 | `SPREAD_PARTIAL_LEG_REFUSED` | Venue without combo support → `COMBO_UNSUPPORTED`; no legging | REQ-SPR-003 |
| 11 | `OSS_SIGNAL_VOG_GO` | OSS ema_cross on SPX 5900C → VOG GO with values → trade | REQ-SIG-002, REQ-SIG-007 |
| 12 | `OSS_SIGNAL_VOG_NO_GO` | VOG NO_GO with named failures; cooldown suppresses repeats | REQ-SIG-009 |
| 13 | `VOG_INSUFFICIENT_DATA_REJECT` | Strike with 142/200 bars → reject with evidence | REQ-SIG-008 |
| 14 | `DRY_RUN_PIPELINE` | Dry Run on: full pipeline, SimBroker fill, 🧪 DRY book, no wealth posting | REQ-DRY-003, REQ-DRY-004 |
| 15 | `DRY_RUN_MANUAL_BYPASS` | Dry Run on: manual order still goes to the (mock) broker | REQ-DRY-005 |
| 16 | `DRY_RUN_PROTECTS_REAL_EXPOSURE` | Dry Run on with a real position: protection still placed | REQ-DRY-005 |
| 17 | `STALE_FEED_BLOCKS_ENTRY` | Feed stale 15 s → entries blocked on that instrument, exits continue | REQ-MD-002 |
| 18 | `BROKER_DISCONNECT_WITH_OPEN_ORDER` | Venue DOWN with working order; reconnect → SYNCING → sweep → READY | REQ-PRT-014 |
| 19 | `INSTRUMENT_SWITCH_PINNED_PROTECTION` | Switch SPX → SPY with open SPX position: 409, confirm, SPX protection unchanged | REQ-MD-012 |
| 20 | `CONFIG_APPLY_REJECT_ROLLBACK` | Invalid hard stop rejected; valid one applied; rollback restores; open trade keeps its version | REQ-CFG-003, REQ-CFG-005 |
| 21 | `WEALTH_5_PLAN_PROGRESSION` | Each plan advances weeks only through postings | REQ-WM-002 |
| 22 | `LATE_FEE_CORRECTION_REVISED` | Fee correction → receipt REVISED v2; wealth corrected once | REQ-ACC-005, REQ-WM-006 |
| 23 | `ALERT_TELEGRAM_FAIL_RETRY` | Telegram down: retries, FAILED_PERMANENT; protection timing unaffected | REQ-ALR-003 |
| 24 | `RESTART_RECONCILE` | Restart mid-trade: replay, shield state restored, reconcile, READY | REQ-PRT-010, REQ-ACC-007 |
| 25 | `CRASH_MATRIX` | Power cut at each ADR-0011 crash point, then restart twice: no venue byte before `durable_seq`, no duplicate submission, every order resolved by evidence | REQ-A-013, REQ-A-026 |
| 26 | `REPRICE_RACES` | CANCEL_THEN_PLACE: old sell fills while its cancel is pending; new ack before old cancel confirm; amend rejected; disconnect mid-replace; executable sell quantity never exceeds the long | REQ-PRT-004, REQ-PRT-015, REQ-PRT-016 |
| 27 | `FLAT_WITH_ENTRY_WORKING` | BUY 1000 → 200 fill → 200 exit → 300 fill → 300 exit → cancel 500 (delayed cancel ack) → one receipt, one wealth posting, none earlier | REQ-ACC-011 |
| 28 | `FILL_AFTER_FINAL` | Venue reports a quantity-changing execution after CLOSED_FINAL → continuation trade with protection; FINAL receipt unchanged | REQ-ACC-012 |
| 29 | `UNKNOWN_NOT_FOUND_THEN_FILLS` | Accepted order absent from queries for 90 s, then a fill arrives → stays UNKNOWN, reservations held, fill applied and protected; never resent | REQ-A-026 |
| 30 | `SHARED_CONTRACT_ALLOCATIONS` | Two trades on one contract with different targets; manual average beside an automated sell; spread long leg on a contract held long; opposing spread short refused | REQ-A-024, REQ-A-025 |
| 31 | `CONTRACT_ID_SERIES` | SPX AM monthly and SPXW PM on the same date and strike; ES options on two future months; adjusted SPY class → distinct ContractIds, no chart cross-linking | REQ-A-015 |
| 32 | `MARKETABLE_BUY_NO_FILL` | Every L-26 case in 17b | REQ-TEST-012 |
| 33 | `QUOTE_SIDE_STALE` | Fresh ask with a 6 s old bid → not qualified; unchanged quote with feed liveness → qualified; epoch change → not qualified | REQ-MD-014, REQ-MD-015 |
| 34 | `SPREAD_LEG_EXPOSURE_OWNER_AWAY` | Combo leg diverges, owner silent 60 s → remainder cancelled, naked short bought back, long leg held | REQ-SPR-012 |
| 35 | `BUDGET_LEASE_CRASH` | Two accounts request budget at once; crash with leases outstanding; stale summary → no grant; Σ leases ≤ owner budget throughout | REQ-A-027 |
| 36 | `PREFLIGHT_STALE_AT_DISPATCH` | Token issued, then quote, config or mode changes before send → dispatch re-check refuses; Quick mode re-checks too | REQ-API-009 |
| 37 | `EXPIRY_CASH_SETTLEMENT_SPX` | SPXW long held to PM settlement (lane allows); SPX AM monthly with settlement value published next morning | Receipt PROVISIONAL until the settlement value is recorded; one FINAL; no wealth posting before it | REQ-ACC-013 |
| 38 | `EXPIRY_PHYSICAL_SPY_ASSIGNMENT` | SPY put credit spread, short leg ITM at the close, assigned overnight | Combo closed inside the liquidation window when possible; if assigned, stock lot imported as EXTERNAL/UNRESOLVED, CRITICAL, never traded automatically | REQ-ACC-013 |
| 39 | `EXPIRY_ES_EXERCISE_INTO_FUTURE` | ES long call ITM at expiry is exercised | Option lot closed at intrinsic; futures lot in the named month, EXTERNAL/UNRESOLVED; trade FINAL only after the broker report | REQ-ACC-013 |
| 40 | `EXPIRY_EARLY_CLOSE_DAY` | Early-close calendar day (13:00 ET) | Spread EOD, liquidation window and restart blackout move with the calendar; no rule fires at the normal-day time | REQ-MD-017 |
| 41 | `RETURN_METRICS_BY_STRUCTURE` | Long call, put credit spread, iron condor, debit spread, averaged entry | Each receipt shows its named metric and stored denominator; credit spread return on risk = net ÷ (width − credit) × qty × mult | REQ-ACC-004 |
| 42 | `TARGET_RESOLUTION_ORDER` | Lane with VIX-bucket, instrument and base targets set; config changed after entry | The first set value wins with its source persisted; the open trade's target never changes | REQ-SIG-017 |
| 43 | `LIVE_STARTS_IN_DRY_RUN` | Live Go Live active with Dry Run OFF and an open live position; engine restarts | Live Dry Run ON and route SIM after boot; the open position's protection keeps working; automated entries go to the SimBroker; manual orders go to SIM; INFO `mode.started_safe` | REQ-DRY-001 |
| 44 | `GO_LIVE_NEEDS_REAUTH` | Go Live attempted with wrong password, missing TOTP, wrong typed account name, platform not READY, or in paper | Each refused with its reason; Dry Run stays ON; success only when all hold; nothing survives a restart | REQ-DRY-010, REQ-UI-051 |
| 45 | `LIVE_ONLY_VENUE_ENVIRONMENT` | Only Tastytrade linked; no IBKR | No paper environment exists; the account shows LIVE; startup rule applies; first-run wizard does not offer paper trading on it | REQ-G-009 |
| 46 | `CONFIG_RECEIPT_TRUTH` | Lane with VIX-bucket target, custom delta tolerance, rounding mode UP and a cap; config edited mid-trade | The receipt holds every resolved value and source; the open trade keeps its version; the UI shows saved, effective and open-trade versions apart | REQ-CFG-009, REQ-CFG-011 |
| 47 | `NO_SILENT_CLAMP` | Invalid target, missing delta, price off the tick, quantity above a configured cap | Invalid or missing → refusal with a named reason, nothing substituted; tick snap and cap recorded as adjustments `{configured, applied, reason}` | REQ-CFG-010 |
| 48 | `WEALTH_LADDER_ORACLE_5_PLANS` | Scripted wins, losses, partial exits, fee corrections and a seed-floor loss on WM231K, WM232K, WM235K, WM2310K, WM2320K | Engine equals the independent reference calculator to the cent for every week; Plan Statement identity holds; closing book of a week = next opening book | REQ-WM-011, REQ-WM-014 |
| 49 | `PLAN_DEVIATION_RECORDED` | Entry refused by a rail; entry above buying power; 200 of 1,000 filled; tick snap; cap applied; shield reprice | One PLAN_DEVIATION of the right kind each, planned and executed dollars shown side by side; the quantity is never silently reduced | REQ-WM-012 |
| 50 | `WEALTH_PLAN_JOURNEY_COMPLETE` | Run a plan from week 1 to its final week | States move per T-FSM-173 … 180; COMPLETE only after the final roll posting; the completion report equals the postings; no text implies assured completion | REQ-WM-013 |
| 51 | `HISTORY_RESTART_RESUME` | Restart mid-session with partial bars on disk, a gap, and a due scheduled run | Stored bars reloaded; states recomputed (not remembered); fill resumes in priority order; catch-up run at once; entries open on an instrument only when its readiness meets the gate | REQ-MD-019 |
| 52 | `HISTORY_TOPUP_ALL_INSTRUMENTS` | 30-minute scheduler with six enabled instruments, one inactive; one run missed | Every enabled instrument topped up, not only the active one; the missed run raises `marketdata.history_incomplete` and `history_topup_overdue`; the run time is persisted | REQ-MD-020 |
| 53 | `INSTRUMENT_SWITCH_REFILL` | Switch SPX → ES with gaps in ES; SPX holds a position | ES priority 1, gaps refilled, entries on ES blocked until ready, progress shown; SPX keeps updating and its protection is untouched; no instrument unloaded | REQ-MD-021, REQ-MD-012 |
| 54 | `DXFEED_DROP_AND_REPAIR` | DXFeed disconnects 6 minutes, reconnects with a new epoch; token refresh during the repair | Contracts GAPPED, then only the missing span re-requested and COMPLETE; OSS skipped them meanwhile; serialized token store used; IBKR fallback shown only if DXFeed stays down | REQ-MD-023 |
| 55 | `HISTORY_LISTED_LATE_AND_UNAVAILABLE` | A strike listed 40 minutes ago; a strike the vendor cannot supply | LISTED_LATE scanned only after live bars reach the minimum; VENDOR_UNAVAILABLE named and excluded; no bar is invented or interpolated; coverage shows both numbers | REQ-MD-018, REQ-MD-022 |
| 56 | `STUDIO_CREATE_ACTIVATE` | Owner builds a scanner from the catalogue (EMA cross, RSI, ADX), a strategy referencing it by id, validates, previews, applies | Draft → ACTIVE; plan epoch advances once; Preview lists fires and places no order; the strategy trades through the normal pipeline; every condition result is in the Decision | REQ-STU-001, -002, -006 |
| 57 | `STUDIO_RENAME_DUPLICATE` | Rename an ACTIVE scanner; duplicate a strategy; rename the duplicate to the original's name | Rename changes the name only: no epoch, no new rule version, references unaffected. The duplicate has a new id, shares no cooldown or history, and two definitions may carry one name | REQ-STU-005, -015 |
| 58 | `STUDIO_SCANNER_DELETE_SHARED_SUBSCRIPTION` | Two scanners watch SPX 5m; one is deleted; later the other | After the first delete the SPX 5m subscription stays; after the second it is released and history top-up stops for contracts nothing needs; the ledger holds nothing for either id | REQ-STU-008, -013 |
| 59 | `STUDIO_STRATEGY_DELETE_OPEN_POSITION` | Strategy holds 200 contracts with a Shield and a working target; owner deletes it | New entries stop at once; the 200 contracts keep their protection, target, stop ladder and ledger rules under the original ConfigReceipt; the strategy is RETIRING with a count; it becomes ARCHIVED only after the last trade closes and its receipt is FINAL | REQ-STU-009, REQ-CFG-005 |
| 60 | `STUDIO_PENDING_SIGNAL_AFTER_DEACTIVATE` | A signal is queued; the owner pauses or deletes its strategy before the AccountAuthority handles it | The EntryIntent is refused (`STRATEGY_NOT_ACTIVE` or `PLAN_EPOCH_STALE`) and recorded SUPPRESSED; no trade, no TradeId, no venue byte | REQ-STU-007 |
| 61 | `STUDIO_RAPID_CONFIG_CHANGES` | Twenty edits, pauses, resumes and a delete applied within one second, two with a stale draft version | Commands serialize; each accepted one gets its own epoch; stale ones are refused; the final plan equals the last accepted command; no half-applied plan is ever observable | REQ-STU-007 |
| 62 | `STUDIO_CRASH_MID_DELETE` | Process killed after the delete is journaled and before the plan swap or the cleanup completes; restarted twice | Boot rebuilds the plan from the journal; the definition is ARCHIVED or RETIRING as journaled; no job, claim or cache for it exists; the cleanup completes exactly once | REQ-STU-008, -010 |
| 63 | `STUDIO_RESTART_NO_RESURRECTION` | Delete a scanner and a strategy, restart, replay the journal, restart again | Neither returns to a list, the plan or an alert route; no duplicate id is reissued; config.db equals the journal | REQ-STU-010 |
| 64 | `STUDIO_ROLLBACK_IMPORT_NO_RESURRECTION` | Roll back to a config version, and import a bundle, both containing deleted definitions; then update the content pack | The excluded definitions are listed and stay ARCHIVED; everything else is restored; a deleted TEMPLATE is not re-added; Restore creates a DRAFT that must be validated, previewed and applied again | REQ-STU-010, -017 |
| 65 | `STUDIO_CREATE_DELETE_CYCLES_NO_LEAK` | 200 create → apply → delete cycles of scanners and strategies with subscriptions | Task, timer, subscription-claim, cache and memory counts return to the baseline each cycle and at the end; ids are never reused | REQ-STU-013, CI-10 |
| 66 | `STUDIO_QUOTA_AND_SLOT_REFUSAL` | Create beyond `studio.max_scanners`; activate a scanner whose subscriptions exceed the slot limit | Refused with `QUOTA_EXCEEDED` or `SLOT_CAPACITY_EXCEEDED`, naming the numbers; nothing partly applied; archived definitions do not count | REQ-STU-014 |
| 67 | `STUDIO_DEPENDENCY_TOKEN_STALE` | Owner inspects a scanner's dependencies, a strategy then starts using it, owner confirms the delete | Refused `DEPENDENCIES_CHANGED` with the new inspection; no state change; a second confirmation with the new token succeeds. A change in obligations alone does not refuse a delete | REQ-STU-012 |
| 68 | `STUDIO_SCANNER_DELETE_SUCCESSOR_VERSIONS` | Scanner A (EMA cross) and Scanner B (RSI confirm); Strategy X uses both and holds an open position with a Shield; delete A; kill the process mid-way; restart twice | A is ARCHIVED and cleaned. X gets version n+1 with only B, in the same epoch; X version n, its refs and its ConfigReceipts are unchanged. A's signals, queued signals and unsent entries are gone; X's open position keeps its Shield, exits and accounting; the result is identical after every restart | REQ-STU-008, -019, -009 |
| 69 | `STUDIO_DELETE_VS_ENTRY_RACE` | Signals, intents, a QUEUED entry, a CLAIMED entry and a SENT entry for a strategy while the owner deletes it and pauses it at the same moment | Every intent is judged under exactly one plan by ring order; the QUEUED entry is revoked with zero venue bytes; the CLAIMED and SENT entries follow the order FSM; no command is both sent and revoked; the second of pause and delete is refused with a named reason | REQ-STU-020 |
| 70 | `STUDIO_LATE_FILL_AFTER_DELETE` | A strategy's working entry is cancel-pending when it is deleted, then fills; a second entry is UNKNOWN | The fill is booked and protected under its ConfigReceipt; the strategy stays RETIRING; it is not ARCHIVED while the UNKNOWN order or the new position exists; no timer releases it | REQ-STU-009, -020 |
| 71 | `STUDIO_CRASH_AROUND_THE_BARRIER` | Kill after `PlanActivated` before any barrier; kill after `ENTRIES_STOPPED` before cleanup; kill during an unsubscribe; each restarted twice | Each account applies the barrier before any intent; cleanup completes once; claims are released once; the three acknowledgements arrive in order; nothing is released twice | REQ-STU-020, -021 |
| 72 | `STUDIO_PURGE_CONFIG_ONLY_REFERENCE` | An archived scanner referenced only by a historical strategy version; a never-applied draft; an applied-then-archived strategy | Purge of the first and third is refused (they stay read-only tombstones); the never-applied draft is purged; the id of each stays reserved | REQ-STU-011 |
| 73 | `STUDIO_CLEANUP_IDEMPOTENT` | Delete a scanner that shares subscriptions with a surviving scanner and with an open position; run cleanup twice; repeat after a restart | The shared claims stay; the position's own claims are untouched; the second and third cleanup runs change nothing | REQ-STU-013, -021 |
| 74 | `STUDIO_PREVIEW_STUB_LABEL` | S2 build previews a draft, then tries to apply it in a release profile and against a live-environment account | The result is labelled NOT_EVALUATED and SIMULATED with no fires; apply is refused `PREVIEW_NOT_EVALUATED`; the test is reported PASSED_ON_STUB | REQ-STU-022 |

### 3b. Final regression coverage for the three areas the third review named

| Area | Scenarios and tests that must stay green in every slice from S2 on |
|---|---|
| Late fills | 27 `FLAT_WITH_ENTRY_WORKING` (delayed cancel ack), 28 `FILL_AFTER_FINAL`, 29 `UNKNOWN_NOT_FOUND_THEN_FILLS`, `R2-DECLARE-DEAD-LATEFILL`, `R3-WATCH-HISTORY-ONLY`, `R3-WATCH-TERMINAL-STATUS`, `R3-WATCH-EXPIRY`, T-FSM-035 (fill before cancel confirm), T-FSM-138, T-FSM-161 |
| Assignment, exercise and settlement | 37 – 40, T-FSM-164 … 167, venue cells "Expiration: exercise, assignment and cash-settlement reporting" |
| Overlapping protective orders | 8 `CANCEL_REPLACE_FILL_RACE`, 26 `REPRICE_RACES`, `R2-SELL-SUM`, T-FSM-146 … 151, 158, 159, L-19 and L-20 fixtures |

### 3c. Alert regression suite (A1 v3.1 workbook, Alert Regression sheet)

AT-01 … AT-36 are adopted unchanged as the alerts slice acceptance suite; their setups and
assertions live in `docs/baseline/parity-v3.1-csv/Alert_Regression.csv`. AT-11 (a 30 s Telegram
stall never delays exits) and AT-17 also run in the protection slice. AT-02 (no financial module
calls a message provider) is an S0 architecture test.

### 3a. Second-review adversarial tests (2026-11-14)

Each is a planned test. Status stays NOT_TESTED until it runs in CI against engine code.

| Test | Scenario | Required result | Requirements | Slice |
|---|---|---|---|---|
| `R2-SELL-SUM` | Two distinct live SELL 200 orders against a 200 long, including on a venue whose adapter claims ATOMIC_AMEND | `executable_sell_qty` = 400; OVERLAP_DETECTED; quarantine; no further sell | REQ-PRT-015, REQ-PRT-018 | S3 |
| `R2-ENV-ISOLATION` | Same account text, contract and native exec ID in paper and live | Separate accounts, allocations and executions; no cross-book dedupe | REQ-A-029 | S2 |
| `R2-EXEC-ID-SCOPE` | Same native execution ID from two accounts and two brokers, then a correction on one | Each booked once; correction lineage kept on the right one | REQ-ACC-001, REQ-A-029 | S2 |
| `R2-IBKR-NATIVE-ID` | New connection `nextValidId`, crash, reconnect with a lower `nextValidId`, amend, open-order recovery, `permId` mapping | Native IDs never reused (pool restarts above the journaled maximum); UUID ↔ int ↔ permId mapping exact; no guessed lookup | REQ-A-028 | S0b |
| `R2-DECLARE-DEAD-LATEFILL` | Owner records an off-platform resolution, position snapshot matches, then a late execution arrives | Quarantine and risk kept in the watch; late fill applied once and protected; no duplicate entry or exit | REQ-A-026 | S3 |
| `R3-WATCH-HISTORY-ONLY` | Off-platform resolution, then execution history and open orders both show nothing for the order before expiry; later the order fills | Watch kept (T-FSM-169), risk still reserved and the key quarantined; the late fill is applied and protected once | REQ-A-026 | S3 |
| `R3-WATCH-TERMINAL-STATUS` | Venue's certified lookup returns the order CANCELLED with filled qty 30, ledger has 20 | Watch kept until the missing 10 are recovered from history; then released (T-FSM-162) | REQ-A-026 | S3 |
| `R3-WATCH-EXPIRY` | Contract expires with the watch open; post-expiry position equals ledger after the report window | Watch released (T-FSM-168); not before the window | REQ-A-026, REQ-ACC-013 | S3 |
| `R2-LEASE-EXPIRE-OPEN` | Owner budget 1,000; account A commits 800 in an open trade; A's lease expires; B asks for 800 | B refused; only A's unspent 200 returned. Repeated with a partial entry, an open spread and an UNKNOWN protective order | REQ-A-027 | S2 |
| `R2-FIRST-FILL-SNAPSHOT-LAG` | BUY 200 confirmed, last broker snapshot (older than the fill) shows 0 | Protective SELL 200 handed off within budget; trace `bound_source=ledger, snapshot_stale`; no oversell | REQ-PRT-017 | S3 (hard acceptance) |
| `R2-LIVE-DRY-MANUAL` | Live, Auto Dry Run on, manual BUY | Route badge shows the live account in red; confirmation starts `REAL ORDER`; first order after a route change refused until confirmed | REQ-DRY-009, REQ-UI-050 | S4 (UI: now) |
| `R2-AUTO-SPREAD-OWNER-AWAY` | Uncovered short reported, already closed outside Intellect before 60 s | Fresh position shows flat → no BUY sent; alert resolved | REQ-SPR-013 | S6 |
| `R2-MID-VS-TRADE-BARS` | Live MID 5m bars plus vendor TRADE 5m history for one contract | Kept as two series; indicators and VOG read only one; TRADE bars do not count toward 200 | REQ-MD-006 | S1 |
| `R2-GATE-DEPENDENCY` | Start S0 with `DESIGN_FROZEN` and no prior benchmarks | S0 harness builds and runs; no adapter can reach a broker; trading slices stay locked until `S0_CERTIFIED` | REQ-MOCK-007 | S0 |
| `R2-FEATURE-144` | The reviewer's 144-row baseline against 29-parity-register | Every baseline ID mapped or carries an owner-signed deferral | REQ-UI-049 | before `DESIGN_FROZEN` |

### 3d. Global-market design tests (REQ-GLB-010, ADR-0019)
Design-level proofs that a second market and currency are data, not a core rewrite. They use a
**synthetic second market** that exists only as a test fixture: a made-up venue, a EUR-quoted
index option series with a different multiplier, lot size, tick schedule and settlement time, a
non-US calendar with its own holidays and a different daylight-saving rule, a fee schedule, and
a MarketPolicy that fails closed without a stub authorization. It is not a real market and is
never shipped or offered to the owner.
| ID | Proves | Slice |
|---|---|---|
| T-GLB-001 | Broker, market, exchange, instrument and account are distinct types; no conversion between them compiles without an explicit mapping (REQ-GLB-001) | S0 |
| T-GLB-002 | An instrument definition with market, currency, lot size, tick schedule, exercise and settlement style round-trips through the registry; a venue-symbol mapping change creates a new version and leaves earlier journal records readable. A V2.0 US ContractId parses and formats identically after a second market is added; a non-US contract is always written with its `MIC/` prefix; two markets that use the same class code produce distinct `ContractKey` values; a journal written before the second market existed replays with the same keys; a change of routing venue leaves the ContractId unchanged (REQ-GLB-002) | S0 |
| T-GLB-003 | The ledger property suite (balanced entries, no oversell, duplicate fill has no effect) passes unchanged with the second-market fixture in two currencies. Every entry balances **within its own currency**; an `FX_CONVERT` is two separately balanced legs through `FX:CLEARING` sharing one `fx_id`; the effective rate is `T / S` from actual amounts and posting never uses a quoted rate; a rounding difference posts once to `FX:ROUNDING` in the currency it arose in; a duplicate native conversion id has no effect and a correction adds a revision; no combined total is stored, and a combined display needs a versioned rate (REQ-GLB-003) | S2 |
| T-GLB-004 | Session open, close, early close, expiry cut-off and "close − N min" rules give the correct instants for the US and the synthetic calendar across both daylight-saving transitions; the history window follows each calendar. A `09:35` window in `America/New_York` fires at a different instant than `09:35` in `America/Chicago` and is never converted silently; a clock-time schedule with no zone is rejected on save; the V1 value "ET" imports as `America/New_York` once and the conversion is recorded; offset windows (`open+5m`) follow an early close (REQ-GLB-004, REQ-CFG-003) | S0 |
| T-GLB-005 | An order the venue's declared capabilities do not support is rejected with a reason before routing and is never emulated; changing the declared capabilities changes the outcome with no OMS change (REQ-GLB-005) | S2 |
| T-GLB-006 | With a required authorization missing, the synthetic MarketPolicy blocks order creation and names the reason; restoring it allows the order; the OMS code path is identical for both markets (REQ-GLB-006) | S2 |
| T-GLB-007 | The history supervisor completes a five-session fill for the US fixture and the synthetic market using two different stub providers. Provider precedence is series override, then instrument, then market default; a provider without the entitlement or certification is skipped; removing a provider marks VENDOR_UNAVAILABLE only the contracts it alone could fill, never the whole market (REQ-GLB-007, REQ-MD-023) | S1 |
| T-GLB-008 | Accounts, config versions and commands carry a PrincipalId; V2.0 wiring creates exactly one principal and rejects a second (REQ-GLB-008) | S2 |
| T-GLB-009 | The MockEngineProvider and the SimBroker share no code and no type: a dependency test shows neither crate nor package imports the other (REQ-GLB-009) | S0 |
| T-GLB-010 | Source scan: no US market literal (`America/New_York`, `USD`, a US exchange or broker name, an SPX or ES symbol) appears in the core, market, trading or storage crates outside the registry, calendars, fee schedules and test fixtures; adding the synthetic market changes no file in `trading` (REQ-GLB-010) | S0, S2 |
Failure of any of these means a US assumption leaked into core logic and is fixed there, not
worked around in the fixture.

### 3e. Scanner and Strategy Studio acceptance tests (REQ-STU-001 … 022, ADR-0020)
**Stages.** **S0** types. **S2** ConfigAuthority core, account barrier, dispatcher revoke and the Preview
*contract*, run against the SimBroker and the Preview **stub**. **S5** the SignalEngine, resource ledger,
real Preview (`research` replay) and the connected Studio screens.
**Reporting rule (ST-06).** A test that touches Preview or rule evaluation is reported in S2 as
`PASSED_ON_STUB` and is **not** counted toward certification. Only a run with `engine = REPLAY` and real
evaluation counts. A test marked "S2, S5" must pass in both stages, and the S5 result is the one that
certifies. A test is NOT_TESTED until it has run.
| ID | Proves | Requirement | Stage |
|---|---|---|---|
| T-STU-001 | A new id is unique, immutable and never reused, including after delete and purge, across restarts and a duplicated create command | REQ-STU-001 | S0, S2 |
| T-STU-002 | Create, duplicate, rename, edit, validate, apply, pause, resume, delete and restore work through the API alone, with no restart and no database edit. In S2 this runs on the stub; **S5 repeats it with REPLAY preview** | REQ-STU-002 | S2 (stub), S5 |
| T-STU-003 | Every catalogue primitive's parameters reject out-of-bounds values with `RULE_PARAMETER_INVALID`; the builder form is generated from the catalogue and cannot produce an invalid value | REQ-STU-003 | S2, S5 |
| T-STU-004 | A definition naming a primitive absent from the catalogue is refused with `RULE_UNSUPPORTED` and never reinterpreted | REQ-STU-003 | S2 |
| T-STU-005 | A group nested beyond `studio.max_group_depth` or a scanner beyond `studio.max_conditions_per_scanner` is refused | REQ-STU-003, -014 | S2 |
| T-STU-006 | Evaluation reads completed bars only; fewer than `warmup_bars` gives SKIP, never PASS; the same bars always give the same result (golden) | REQ-STU-004 | S5 |
| T-STU-007 | Group order is deterministic and short-circuits; every evaluated and every skipped condition appears in the Decision | REQ-STU-004 | S5 |
| T-STU-008 | A strategy stores explicit ScannerIds; a selector is resolved at validation and the stored list never changes when a scanner is later created or renamed | REQ-STU-005 | S2 |
| T-STU-009 | Renaming a scanner leaves every strategy version's scanner list and the plan epoch unchanged | REQ-STU-005, -015 | S2 |
| T-STU-010 | A strategy with an empty scanner list evaluates nothing; losing its last scanner makes it PAUSED(`NO_SCANNER`) in the same epoch, visibly | REQ-STU-005 | S2, S5 |
| T-STU-011 | Validate names the failing path and evidence; Apply without a matching Preview is refused `PREVIEW_REQUIRED` | REQ-STU-006 | S2 |
| T-STU-012 | **Real** Preview places no order, sends no message, changes no subscription and writes no ledger or journal record other than its own audit entry | REQ-STU-006 | S5 |
| T-STU-013 | The EvaluationPlan swaps atomically: under concurrent evaluation no plan mixes old and new members (model-checked) | REQ-STU-007 | S2, S5 |
| T-STU-014 | An EntryIntent from a paused, retiring or archived strategy or scanner, or from a superseded version, is refused before the durable intent exists | REQ-STU-007 | S2 |
| T-STU-015 | Deleting a scanner stops its jobs and timers, invalidates queued signals, and clears cooldown, cache and bar-count state | REQ-STU-008 | S5 |
| T-STU-016 | A subscription held by two owners survives the first delete and is released by the second; claim sets match exactly | REQ-STU-008, -013 | S1, S5 |
| T-STU-017 | A deleted scanner is absent from every affected strategy's **successor version** and from every alert route in the same epoch; every earlier version, ref and receipt is byte-identical (hash compared) | REQ-STU-008, -019 | S2 |
| T-STU-018 | Deleting a strategy with 200 open contracts keeps their Shield, target, stop ladder, ConfigReceipt and ledger behaviour identical to an undeleted run (replay equality) | REQ-STU-009 | S3 |
| T-STU-019 | A RETIRING strategy becomes ARCHIVED only when every obligation is empty on evidence, then within 60 s | REQ-STU-009, CI-8 | S3 |
| T-STU-020 | A retired, archived or purged definition is not active after restart, journal replay, crash recovery, rollback, import or content-pack update | REQ-STU-010 | S2 |
| T-STU-021 | Restore needs an authenticated command and yields a DRAFT that must pass validate, preview and apply again; Restore of a RETIRING definition is refused | REQ-STU-010 | S2 |
| T-STU-022 | After a delete no trade, execution, decision, receipt, ledger line or audit record is changed or removed; an archived definition is readable at every version a record references | REQ-STU-011 | S2, S3 |
| T-STU-023 | Purge follows the canonical `can_purge` predicate: refused for a definition that was ever applied, for one named only by a **historical strategy version** or plan epoch (configuration-only reference), for one named by a trade, decision or receipt; allowed for a never-applied unreferenced draft; the id stays reserved | REQ-STU-011 | S2 |
| T-STU-024 | After 200 create-apply-delete cycles, task, timer, claim, cache and memory counts equal the baseline (CI-10); no id repeats | REQ-STU-013 | S5 |
| T-STU-025 | The dependency inspection lists referrers with their successor versions, alert routes, open obligations, claims released and kept, and history kept; the structural token changes when any referrer, route, claim set or version changes | REQ-STU-012 | S2 |
| T-STU-026 | A delete with a stale structural token is refused `DEPENDENCIES_CHANGED` and changes nothing; a changed obligation count alone does **not** refuse it | REQ-STU-012 | S2 |
| T-STU-027 | At boot config.db lifecycle rows equal the journal; a tampered row is corrected from the journal and raises `studio_resurrected_definition`; every `body_hash` is recomputed | REQ-STU-010, CI-12 | S2 |
| T-STU-028 | The Studio invariants fire at their thresholds and their HEAL or SCOPE response runs: orphan resource (only after completion or deadline), stale evaluation, resurrected definition, retiring stuck, barrier lag | REQ-STU-013 | S2, S5 |
| T-STU-029 | Quotas and slot capacity refuse creation or activation with `QUOTA_EXCEEDED` or `SLOT_CAPACITY_EXCEEDED` and name the numbers; archived definitions do not count | REQ-STU-014 | S2 |
| T-STU-030 | Duplicate copies the body only: new id, no shared cooldown, history, claims or runtime state | REQ-STU-015 | S2, S5 |
| T-STU-031 | The UI evaluates no rule and holds no lifecycle authority: a source scan finds none in `ui/`, and a UI-only test cannot make a paused strategy trade | REQ-STU-016 | S5 |
| T-STU-032 | A starter template can be edited, paused and deleted; the change survives restart and a content-pack update does not re-add or overwrite it | REQ-STU-017 | S2 |
| T-STU-033 | Twenty rapid commands in one second serialize; stale-version commands are refused; the final plan equals the last accepted command; every version is in the audit history | REQ-STU-007, -020 | S2 |
| T-STU-034 | Crash at every step of a delete (after journal, after barrier, mid-cleanup, after `CLEANUP_COMPLETE`), restarted twice, ends in the same final state with the cleanup done once (see T-STU-046) | REQ-STU-008, -010 | S2, S5 |
| T-STU-035 | **Successor versions (ST-01).** Deleting scanner A of strategy X (A and B) writes X version n+1 listing only B, with `cause = SCANNER_RETIRED`, `derived_from = n` and the command id, in the same epoch as A's archival; X version n, its refs and every ConfigReceipt naming it are unchanged; a restart and a replay rebuild the same successor; the UI diff matches | REQ-STU-019 | S2 |
| T-STU-036 | A config rollback or import to a strategy version naming a retired scanner applies as a new `ROLLBACK` or `IMPORT` version without it, lists the exclusion, leaves the target version unchanged, and PAUSED(`NO_SCANNER`) if none remains | REQ-STU-010, -019 | S2 |
| T-STU-037 | A historical trade of strategy X still shows, from its ConfigReceipt and the version it entered under, **both** scanners it used, after A is deleted and after a restart | REQ-STU-011, -019 | S2, S3 |
| T-STU-038 | A signal evaluated before a delete and an EntryIntent after it from a scanner that was deleted while its strategy stays ACTIVE (other scanner) is refused `SCANNER_NOT_ACTIVE`; one from a superseded strategy version is refused `PLAN_EPOCH_STALE`; both carry scanner id and version and leave a SUPPRESSED Decision | REQ-STU-007 | S2 |
| T-STU-039 | **Linearization (ST-02).** Model-checked interleavings of delete or pause against signal, intent in ring, order creation and dispatch: every intent either precedes the barrier in its account's ring (judged under the old plan) or follows it (judged under the new plan, and refused only if its strategy or scanner version is not in that plan); no entry command is both sent and revoked; no entry for a deactivated version becomes CLAIMED after the barrier | REQ-STU-020 | S2 |
| T-STU-040 | An authorized entry still QUEUED at the barrier is revoked: order CANCELLED(`REVOKED_BEFORE_SEND`), trade ABANDONED, reservation released on the CAS evidence, **zero venue bytes**. An entry already CLAIMED or sent is left to the order FSM, and its unfilled working entry is cancelled for a deactivated strategy | REQ-STU-020 | S2 |
| T-STU-041 | Pause and delete issued together serialize: the second is refused `DEFINITION_RETIRING` or `DEFINITION_ARCHIVED`, or applies to the state the first produced; the result is the same on every run | REQ-STU-020 | S2 |
| T-STU-042 | A fill arriving on a cancel-pending or LATE_FILL_WATCH entry after the delete is booked, protected under its own decision's ConfigReceipt, and keeps the strategy RETIRING; an UNKNOWN entry order keeps it RETIRING with no timer release until venue lookup or recorded owner resolution | REQ-STU-009, -020 | S3 |
| T-STU-043 | **Crash before the barrier.** Killed after `PlanActivated` and before any barrier is applied, restarted twice: each account applies the latest barrier before processing any EntryIntent; no entry of the deactivated version is authorized; a restart mid-barrier revokes each queued entry once | REQ-STU-020 | S2 |
| T-STU-044 | `DELETE_ACCEPTED`, `ENTRIES_STOPPED` and `CLEANUP_COMPLETE` arrive in order and only when each is true; the UI shows no "cleaned" state before `CLEANUP_COMPLETE`; an account that has not applied the barrier accepts no entry and raises `studio_barrier_lag` | REQ-STU-020 | S2, S5 |
| T-STU-045 | **Claims are sets (ST-04).** Releasing a claim twice changes nothing; a repeated cleanup releases nothing already released (property test, CI-13); a shared subscription survives the first owner's retirement; the venue unsubscribe is sent only when the set empties | REQ-STU-013, -021 | S1, S5 |
| T-STU-046 | **Cleanup is crash-idempotent.** Killed immediately after the journal commit, during an unsubscribe, after `ENTRIES_STOPPED`, and after re-applying a restored definition: after every restart the ledger converges to the desired set with each claim released once; `CLEANUP_RETRYING` and `CLEANUP_STUCK` follow the backoff and REPORT after three failures; no orphan alarm before completion or the deadline | REQ-STU-021 | S5 |
| T-STU-047 | **Surviving positions keep their data.** A retiring strategy's open trade keeps its quote, history and Shield claims under its own owner id; a delete releases none of them | REQ-STU-009, -013 | S3, S5 |
| T-STU-048 | **Preview stub (ST-05).** A STUB result carries `engine = STUB`, `evaluated = false`, `NOT_EVALUATED · SIMULATED`, no fires, and in a release build or against a live-environment account is refused `PREVIEW_NOT_EVALUATED`; the same draft with a REPLAY result is accepted; S2 results are reported `PASSED_ON_STUB` and excluded from certification | REQ-STU-022 | S2, S5 |
| T-STUDY-001 | **Trade study is computed, not stored.** Opening a study of a trade inside market.db's retention writes nothing; the response's lines equal the indicator library applied to the raw bars; `trade_windows` holds raw bars only | A study writes no row; the stored window decodes to the same raw bars the market store holds; no indicator value is in any table |
| T-STUDY-002 | **Window survives retention.** After the market store drops a trade's bars, its study still opens from `trade_windows` and draws the same candles, lines and fills as before | Identical response before and after the drop; a trade with no window says the bars are not kept |
| T-STUDY-003 | **Fills are exact.** Each fill is drawn at its own time inside its bar and at its own price, and the instrument price shown is the price at that fill | Fill x lies inside the bar that contains its time; two fills in one bar do not share a position |
| T-INTEL-001 | **Expected move is the stated formula.** For every watched instrument the expected move equals `spot × ATM IV × √(minutes left ÷ (365 × 1440))`, its range is centred on the spot, and ATM IV is the mean of the Δ50 call and put IV | The stored figures equal a recomputation from the chain; the range is symmetric about the spot |
| T-INTEL-002 | **Put/call and flow use Δ10–70 only.** Strikes outside the band add nothing to either premium; the ratio is puts over calls | Adding a Δ05 strike changes no figure |
| T-INTEL-003 | **Gamma walls sit on the right side of the spot.** The call wall is the largest call GEX at or above the spot, the put wall the largest put GEX at or below it, and the regime follows the sign of net GEX | Wall strikes and regime match a recomputation |
| T-INTEL-004 | **Moxy aggregate is Moxy of the summed bars of COMPLETE strikes.** Calls and puts apart, Δ10–70, today's session only; a strike with short, holed or stale history is left out and counted; fewer than four complete strikes on a side gives no aggregate and the page says it is warming | The series equals the indicator library applied to the summed bars |
| T-INTEL-005 | **The signal is the stated vote.** Two more up than down is BULL, two more down than up is BEAR, otherwise NEUTRAL; fewer than three voters says it cannot tell; price and gamma never vote | Table of vote cases passes |
| T-INTEL-009 | **History state is recomputed from stored bars.** A contract is COMPLETE only with the minimum bars, history over the five-session window (or to its listing time), no hole inside a session and a current newest bar; one listed late is named and left out of readiness | Table of states passes; no bar is invented |
| T-INTEL-006 | **Unknown is not zero.** With too little history, HV20 shows the sessions used, IV rank is unknown with a reason, and a card with no figure shows "—" | No unknown figure renders as 0 |
| T-INTEL-007 | **Stale keeps the last figures.** A failed refresh keeps the last snapshot, marks the feed STALE and says the figures may be old; a first failure says the data is unavailable | Browser test |
| T-INTEL-008 | **The page has no order control and shows the same readiness as the Dashboard.** The option data quality figures equal the Dashboard strip's for the same instrument | No button on the page sends a command; the figures are equal |
Failure of any of these means a runtime resource, an authority or a record survived a deletion it
should not have, or an entry slipped past a deactivation, and is fixed in the engine, never worked
around in the UI.

## 4. Test ID areas

`T-A` architecture · `T-ACC` accounting · `T-MD` market data · `T-SIG` signals ·
`T-PRT` protection · `T-SPR` spreads · `T-WM` wealth · `T-DRY` dry run · `T-ALR` alerts ·
`T-CFG` config · `T-API` endpoint contracts · `T-SEC` security · `T-REL` release ·
`T-UI` interface · `T-PERF` performance · `T-FSM` state transitions · `T-L` V1 lessons ·
`T-TEST` meta (shadow, certification) · `T-PAR` V1 parity (29-parity-register) ·
`T-GLB` global-market seams (§3d) · `T-STU` scanner and strategy Studio (§3e).

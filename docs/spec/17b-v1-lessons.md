# 17b — V1 Lessons Register

Each V1 incident below is turned into a V2 rule and a permanent test (REQ-TEST-004). The
replay fixture for each test reproduces the V1 conditions; the test fails if V2 would repeat
the incident.

| ID | V1 incident | Root cause | V2 rule | Requirement | Test |
|---|---|---|---|---|---|
| L-01 | 27 stacked protective sells, IBKR Error 201 margin rejections | Six independent SELL paths raced on the same contract | One AccountAuthority per account; exits only via protection desired-state | REQ-A-001, REQ-A-009 | T-L-001 |
| L-02 | SPG oversell S42246 | Sweep sold directly after the protective sell had already filled | All sells come from desired state computed after every fill on the same thread | REQ-PRT-003 | T-L-002 |
| L-03 | Target drifted from 6% to 2% | Post-fill code re-read raw config instead of the resolved target | Target % resolved at entry, persisted, missing → fail closed | REQ-A-020 | T-L-003 |
| L-04 | One UNKNOWN order blocked protection for every position | Single readiness flag for entries and protection | Per-ExposureKey quarantine; protection readiness separate from entry readiness | REQ-PRT-014, REQ-A-022 | T-L-004 |
| L-05 | Orphan position left unprotected | Dispatcher refused to act for a trade it did not own | Unknown positions imported as EXTERNAL/UNRESOLVED and alerted, never silently ignored | REQ-A-023 | T-L-005 |
| L-06 | Oversell from a stale `ib.portfolio()` snapshot after a sell filled | Position truth read from a lagging cache | Closure and sizing of exits use ledger quantity plus a fresh broker query | REQ-ACC-006 | T-L-006 |
| L-07 | Wealth applied twice for one trade | Several close paths each posted P&L | One close path; wealth posting in the same journal batch as CLOSED_FINAL; UNIQUE(event_id) | REQ-WM-002, REQ-WM-006 | T-L-007 |
| L-08 | 92% of trades on 2026-09-10 had `con_id = 0`, so VOG saw 0/200 bars while the cache held 200 | Broker conId used as the bar cache identity | ContractId is the only identity; broker IDs are mappings | REQ-A-015 | T-L-008 |
| L-09 | OSS `cooldown_seconds` shown in the UI but never read; strikes re-alerted every 60 s | Config field with no consumer | Schema-coverage test: every manifest field is read | REQ-CFG-002 | T-L-009 |
| L-10 | OSS and the engine evaluated the same Veera rule with different Moxy defaults | Rule table copied in two places | One Veera rule registry with one default per sub-option | REQ-SIG-014, REQ-A-011 | T-L-010 |
| L-11 | Dry run refused to protect a real position (M08338A8F, −$1,240) | Dry run gated protective sells as well as entries | Dry run gates automated entries only | REQ-DRY-005 | T-L-011 |
| L-12 | A 0.35 catastrophic floor silently replaced the operator's 65% stop (Oct 26–30 losers closed at −35..−42%) | Several overlapping stop systems | Exactly two shields; one hard stop per shield, always armed, level validated | REQ-PRT-007, REQ-PRT-008 | T-L-012 |
| L-13 | Stop evaluated on `marketPrice` that refreshed every 3 min (S33FD5B67 sat at −32..−47% for 7 min) | Stale mark read before the streaming bid | Stop price = fresh bid ≤ 15 s first, fallbacks named | REQ-PRT-008 | T-L-013 |
| L-14 | `round_to_tick` turned 2.40 into 2.35 | Floating-point rounding | Fixed-point integer tick math; on-tick prices unchanged | REQ-A-016, REQ-MD-008 | T-L-014 |
| L-15 | Every fill raised for a week (2026-09-21 to 09-28) because a local import shadowed a module name in `on_order_filled` | Dynamic language runtime error on the hottest path | Rust compile-time name resolution; fill handler covered by replay tests | REQ-G-007, REQ-TEST-004 | T-L-015 |
| L-16 | WM232K fell from $2,000 to $120 on 41 simulated trades | Simulated fills entered the real wealth ladder | DRY and simulated venues never post to wealth | REQ-WM-005 | T-L-016 |
| L-17 | Release seed shipped other users' accounts with working passwords and the Telegram bot token | Distribution built from the live database | No database ships; signed content packs only; secrets in keychain | REQ-SEC-004, REQ-SEC-003 | T-L-017 |
| L-18 | "Go Live" call turned dry run ON | Dry-run endpoint defaulted `enabled=true` | `enabled` is required with no default | REQ-DRY-002 | T-L-018 |
| L-19 | Market flatten oversold (S868B3C1E, short 19) | Market sell placed while an old sell could still fill | Before MKT flatten, every other sell on the key must be confirmed dead, else refuse | REQ-PRT-011 | T-L-019 |
| L-20 | A partially filled sell was recorded as terminal, allowing a second sell | Liveness list excluded PARTIAL | PARTIAL is live coverage | REQ-PRT-002 | T-L-020 |
| L-21 | Tastytrade refresh token invalidated by concurrent re-auth | Single-use token exchanged from several places | One serialized token store per venue | REQ-A-002 | T-L-021 |
| L-22 | Restart re-ran a time stop over a profit lock | Shield state lived only in memory | Shield state journaled and restored before first evaluation | REQ-PRT-010 | T-L-022 |
| L-23 | Spread close recorded at 436.00 on a 10-point spread | Parent spread price guessed instead of validated | Close-price bounds; P&L from per-leg executions | REQ-SPR-005, REQ-SPR-006 | T-L-023 |
| L-24 | VOG passed trades with insufficient data while its comment said fail-closed | Two behaviours behind one flag | INSUFFICIENT_DATA always rejects | REQ-SIG-008 | T-L-024 |
| L-25 | A 12,082-line config page and fields drifting between UI and backend | Hand-written forms and types | Manifest-generated forms; generated TS contract | REQ-CFG-001, REQ-API-008 | T-L-025 |
| L-26 | BUY limit above both the displayed bid and ask; the UI said the order was placed; no fill was confirmed (owner P0 report, intermittent) | Quote shown, limit sent and broker status were never tied together, so the cause (stale quote, offer moved, broker price cap or hold, missed fill callback, UI showing "placed" before the venue ack) could not be told apart | Every order carries an OrderTrace (displayed quote and age → preflight quote → submitted limit after tick snap → native contract and account → each venue status → executions → UI state); the UI never says "placed" before the venue ack; marketability is recorded as a diagnostic, never as a fill promise; a marketable BUY unfilled after `entry.marketable_unfilled_alert_ms` raises `order.marketable_not_filled` with the trace | REQ-TEST-012, REQ-MD-015, REQ-UI-048 | T-L-026 |

### L-26 regression catalogue (REQ-TEST-012)

Each case is a replay fixture and, where marked, a venue-conformance case on a paper account.
"Marketable" means limit ≥ ask at the moment of submit; it is recorded, not promised.

| Case | Setup | Expected |
|---|---|---|
| L-26a stale displayed quote | UI shows an ask 6 s old; the real ask moved up 3 ticks | Preflight FAIL `SIDE_STALE:ask` (REQ-MD-015); no order |
| L-26b offer moved between preflight and send | Ask rises above the limit after the token | Dispatch re-check refuses with `RISK_FAT_FINGER` or sends a now non-marketable limit that the trace marks `marketable_at_submit=false` |
| L-26c broker price cap or hold | Venue holds or caps the order (IBKR PreSubmitted / held; REST "price outside limits") | UI shows the venue status text; `order.marketable_not_filled` after the alert time; no second order |
| L-26d missed fill callback (conformance) | Venue fills; the execution event is dropped | Execution history recovery finds the fill (REQ-ACC-008); protection placed; trace shows `fill_source=history` |
| L-26e UI shows placed before ack | Socket write succeeds, venue never acks | UI state stays SENT; order goes UNKNOWN after the ack timeout; never shown as working |
| L-26f wrong native contract or account | Mapping points at another series or account | Refused before send (`CONTRACT_MAPPING_CONFLICT`, account fence) |
| L-26g paper venue slow fill (conformance) | Paper account fills 3–10 s late | Trace shows each venue status with timestamps; no duplicate order |


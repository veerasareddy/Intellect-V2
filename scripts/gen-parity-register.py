#!/usr/bin/env python3
"""Generates docs/spec/29-parity-register.md from the A1 v3.1 Feature Register (144 rows) plus the
V2 mapping below. Re-run after editing MAP. The baseline CSV is the source of row IDs and text."""
import csv
SRC='docs/baseline/parity-v3.1-csv/Feature_Register.csv'
rows=list(csv.reader(open(SRC)))[1:]
assert len(rows)==144
V20,CHG,DEF,OWN='V2.0','V2.0 CHANGED','V2.1','OPEN_OWNER'
# id: (V2 location, owner crate::module, slice, status, note)
MAP={
'001':('Trade Story (V1 Trade Center) + Positions','api, trading::account','S4',V20,''),
'002':('Manual','trading::account (OMS), UI','S4',V20,''),
'003':('Manual: live quote panel + safety bar','market','S4',CHG,'quote shows per-side age and qualification (REQ-MD-015); route badge (REQ-UI-050)'),
'004':('Manual: active orders strip','trading::account','S4',CHG,'order truth SENT→WORKING→FILLED (REQ-UI-048)'),
'005':('Manual: scalp panel','trading::account','S4',V20,''),
'006':('Manual: delta strike grid','market','S4',V20,''),
'007':('Manual: option chart modal','market','S4',CHG,'bars keyed by price basis (REQ-MD-006)'),
'008':('Manual: spread builder (MULTI ticket)','trading::account (Spread Desk)','S6',V20,''),
'009':('Spreads page','trading::account (Spread Desk)','S6',CHG,'armed exit rules instead of NO EXIT (28 A9)'),
'010':('Positions','trading::account','S4',CHG,'protection badge, shield ETA, policy menu (28 A7)'),
'011':('Portfolio','trading::portfolio_guard, api','S7',CHG,'book / sizing credit / buying power separate (REQ-WM-009)'),
'012':('Wealth','trading::account (wealth postings)','S7',V20,''),
'013':('Analytics','research (reporting)','S7',CHG,'trimmed panels; removed panels listed as IFL-091 and in 28 §5'),
'014':('Health (landing)','runtime (Doctor), market','S1',CHG,'readiness strip names blocking reason and scope (28 A3)'),
'015':('— (Health candles, Manual chart)','market','—',DEF,'Charts page; content available on Health and Manual'),
'016':('Health market-context strip (metrics); full page later','market (intelligence)','S1',DEF,'P0 in baseline: page deferred, metrics computed in V2.0 (REQ-MD-010). Needs explicit sign-off'),
'017':('Health event feed','api (live events)','S1',DEF,'separate Live Feed page; feed shown on Health'),
'018':('—','research (backtest)','—',DEF,'backtest simulator and strategy builder UI'),
'019':('Dry Run DRY book (Analytics, Trade Story 🧪)','trading::account (SimBroker)','S2',CHG,'paper simulation is the Dry Run pipeline (16), not a separate page'),
'020':('—','runtime (certification)','—',DEF,'integration test page'),
'021':('—','—','—',DEF,'Labs navigation'),
'022':('Login','api (auth)','S4',V20,''),
'023':('Config','runtime (ConfigAuthority)','S2',CHG,'manifest-generated forms, Review & save, rollback (28 A12)'),
'024':('Health readiness strip + V1 WhyNotTrading','runtime (diagnostics)','S5',V20,'gate reasons from Decision records'),
'025':('Global (V1 CommandPalette)','UI','S4',V20,''),
'026':('—','trading::account (trade cycle FSM)','S2',CHG,'08 trade cycle with closure barrier'),
'027':('—','trading::account + storage (durable_seq)','S0',CHG,'ADR-0011 durable before effect'),
'028':('—','trading::account (protection)','S3',CHG,'REQ-PRT-001, REQ-PRT-017'),
'029':('—','trading::account','S3',CHG,'FLAT_ENTRY_WORKING (REQ-ACC-011)'),
'030':('Manual, Positions: Modify','trading::account','S3',CHG,'certified replace_mode, no sell overlap (ADR-0012)'),
'031':('Manual: Quick mode','trading::account','S4',CHG,'dispatch-time gates still run (REQ-API-009)'),
'032':('Analytics: execution-quality stat','research (execution_quality)','S7',V20,''),
'033':('—','trading::account (ledger)','S2',CHG,'ExecKey scoped per account (REQ-A-029)'),
'034':('—','trading::account (closure)','S2',CHG,'REQ-ACC-006, -011, -012, -013'),
'035':('Trade Story','research (trade_story)','S4',V20,''),
'036':('—','research (postmortem)','—',DEF,'AI postmortem'),
'037':('Manual result, Trade Story','core (reason registry)','S2',V20,'every refusal names its evidence (REQ-A-018)'),
'038':('Health Diagnostics: latency per stage','runtime (telemetry)','S0',V20,'PipelineTrace (03 §3)'),
'039':('—','trading::account (protection)','S3',CHG,'stale-sell rescue + UNKNOWN handling, no blind resend'),
'040':('—','trading::account (stop ladder)','S3',V20,'REQ-PRT-011'),
'041':('Manual ticket','trading::account (risk rails)','S2',CHG,'token bound to quote/config/mode, re-check at dispatch (REQ-API-006, -009)'),
'042':('Positions','trading::account (shields)','S3',V20,'Rapid / Day shields'),
'043':('Spreads','trading::account (Spread Desk)','S6',CHG,'leg-exposure policy; auto-buyback certified and opt-in (REQ-SPR-012)'),
'044':('Manual MULTI, Spreads','trading::account (Spread Desk)','S6',V20,'native combos only'),
'045':('—','trading::account (reconciliation)','S3',CHG,'UNKNOWN protocol, LATE_FILL_WATCH (REQ-A-026)'),
'046':('Manual','trading::account','S4',V20,''),
'047':('Portfolio, Manual broker selector','adapters','S2',V20,''),
'048':('Positions','trading::account (allocations)','S3',CHG,'broker positions vs allocations (REQ-A-024, -025)'),
'049':('—','adapters (dxfeed), market','S1',CHG,'per-side timestamps, epoch (REQ-MD-014); direct DXFeed (REQ-MD-016)'),
'050':('—','adapters (ibkr), market','S1',V20,''),
'051':('Manual chain health','market','S1',CHG,'execution-qualified quote (REQ-MD-015)'),
'052':('Manual chart, VOG','market (bars)','S1',CHG,'exact 120/300/900 s, price basis (REQ-MD-005, -006)'),
'053':('Health readiness; Manual after a switch','market (history keeper)','S1',CHG,'30-min all-instrument top-up, restart resume, instant refill on switch (REQ-MD-018 … 023)'),
'054':('Health','market (readiness)','S1',CHG,'readiness % of fillable contracts, excluded contracts named (REQ-MD-022, 28 A17)'),
'055':('Manual chain Δ / IV','market (greeks)','S1',V20,''),
'056':('Health market-context strip','market (intelligence)','S1',V20,'GEX profile and walls (REQ-MD-010)'),
'057':('Health market-context strip','market (intelligence)','S1',V20,'IV rank, HV20, strike zones; charts with IFL-016 later'),
'058':('Health 0DTE flow','market (flow)','S1',V20,''),
'059':('—','market (regime)','—',DEF,'regime classification and regime attribution'),
'060':('—','market (subscriptions)','S1',CHG,'priority planner shared with history fills (11 §3, §4a)'),
'061':('Config → Scanners','trading::signal','S5',V20,'ported scanner by scanner; count claimed only after the port'),
'062':('Config → Scanner & Strategy Studio','trading::signal + runtime (ConfigAuthority)','S2, S5',V20,'REQ-SIG-001, REQ-STU-001 … 022 (create, edit, duplicate, rename, disable, delete, restore; zero operational residue)'),
'063':('Config → Option Strike Scanners','trading::signal','S5',V20,'REQ-SIG-002, -003'),
'064':('—','trading::signal','S5',V20,''),
'065':('Trade Story → Decisions','trading::signal','S5',V20,'gate order REQ-SIG-006'),
'066':('Config → Strategies','trading::signal','S5',CHG,'target resolution order (REQ-SIG-017); T1/T2/T3 partial exits per D-22'),
'067':('—','trading::signal','—',DEF,'scanner fusion and candidate ranking'),
'068':('—','trading::signal + Spread Desk','—',DEF,'automated spread lane (D-05)'),
'069':('Config → History','runtime (ConfigAuthority)','S2',V20,'REQ-CFG-003, REQ-STU-006, -007 (preview, atomic plan swap)'),
'070':('Config','runtime (ConfigAuthority)','S2',CHG,'every field in the manifest, schema-coverage test (REQ-CFG-002)'),
'071':('Config → Instruments','runtime (ConfigAuthority)','S2',CHG,'plus option-series registry and calendars (05 §1, REQ-MD-017)'),
'072':('—','api (identity)','—',DEF,'multi-user roles; V2.0 is one owner per install (D-24 signed)'),
'073':('Config → Owner Profile','api (identity)','S4',V20,''),
'074':('Config → Updates & Backups','runtime (updater)','S10',V20,''),
'075':('Config → Updates & Backups','storage (retention)','S10',V20,''),
'076':('Config → Brokers & Routing','adapters','S9',V20,''),
'077':('—','research (backtest)','—',DEF,'Rust-native backtesting core'),
'078':('—','research (discovery)','—',DEF,'AI discovery'),
'079':('—','research (ai_rules)','—',DEF,'Ask-AI rules'),
'080':('—','research (dna)','—',DEF,'strategy DNA'),
'081':('—','research (validation)','—',DEF,'failure blocks'),
'082':('—','research (validation)','—',DEF,'walk-forward'),
'083':('—','research (validation)','—',DEF,'Monte Carlo'),
'084':('—','research (drift)','—',DEF,'strategy drift monitor'),
'085':('—','research (mining)','—',DEF,'pattern mining'),
'086':('—','research (live_track)','—',DEF,'live-track vs history'),
'087':('—','research (replay)','—',DEF,'theatre replays'),
'088':('—','market (history), storage','S1',CHG,'5-session option dataset in V2.0; historical-data browser page in V2.1'),
'089':('Dry Run DRY book','trading::account (SimBroker)','S2',CHG,'simulation = Dry Run pipeline; separate simulation engine V2.1'),
'090':('Wealth','trading::signal (sizer)','S7',V20,''),
'091':('—','research (reporting)','—',DEF,'daily system report'),
'092':('—','adapters (ibkr)','S0b',CHG,'native order identity (REQ-A-028); combos certified per structure'),
'093':('—','adapters (tastytrade)','S9',V20,'certified per 26 §2'),
'094':('—','adapters (tradier)','S9',V20,'certified per 26 §2'),
'095':('—','adapters (schwab)','S9',V20,'certified per 26 §2'),
'096':('—','adapters (capabilities)','S0',CHG,'every cell starts NOT_TESTED, evidence required (REQ-TEST-005)'),
'097':('Config → Brokers','api (broker_auth)','S9',V20,'tokens in OS keychain'),
'098':('Health','adapters (connections)','S1',V20,'venue FSM (08)'),
'099':('Config → Alerts','trading::alert_policy, runtime::alert_dispatch','S8',V20,''),
'100':('Config → Alerts','adapters::messaging','S8',V20,''),
'101':('Health readiness','runtime (readiness)','S1',V20,''),
'102':('—','runtime (certification)','S9',CHG,'conformance suites per venue in CI; certification page V2.1 (IFL-020)'),
'103':('Login','api (auth)','S4',V20,'REQ-SEC-001, -002'),
'104':('Config → Updates','runtime (updater)','S10',V20,''),
'105':('Top bar Restart/Stop','runtime (supervision)','S10',CHG,'RTH restart blackout by calendar (REQ-API-007)'),
'106':('Health Diagnostics','runtime (invariants)','S0',V20,'20-invariants'),
'107':('Top bar, Health','runtime (ModeController)','S2',CHG,'manual route separate from Auto Dry Run (REQ-DRY-009); live starts in Dry Run and needs Go Live (REQ-DRY-010)'),
'108':('Config → Updates & Backups','runtime (security)','S10',V20,'REQ-SEC-003, -004'),
'109':('Wealth','core (plan data), trading::account','S7',CHG,'ladder notes are plan labels (REQ-WM-010)'),
'110':('—','trading::account','S7',V20,'plan attribution at entry (REQ-WM-008)'),
'111':('—','trading::account (wealth postings)','S7',V20,'REQ-WM-002, -006'),
'112':('Wealth','trading::account (wealth postings)','S7',V20,''),
'113':('Config → Wealth Models','runtime (ConfigAuthority)','S7',CHG,'config receipt and named adjustments (REQ-CFG-009, -010)'),
'114':('Wealth reconcile','trading::account, storage (replay)','S7',CHG,'weekly Plan Statement to the cent; independent oracle (REQ-WM-011, -014)'),
'115':('Wealth','api (wealth)','S7',CHG,'V1 Wealth page kept; plan vs actual, deviations, journey (28 A16)'),
'116':('—','trading::account','S7',CHG,'environment in every key (REQ-A-029)'),
'117':('—','trading::alert_policy','S8',CHG,'37 canonical keys adopted (17 §8)'),
'118':('—','trading::alert_policy','S8',V20,'AT-02'),
'119':('Config → Alerts','runtime::alert_dispatch','S8',CHG,'one owner + verified receive-only recipients (REQ-ALR-008, D-24); per-user enrollment with IFL-072 in V2.1'),
'120':('Config → Alerts','adapters::messaging','S8',V20,'bounce and unsubscribe added to S8 scope'),
'121':('Config → Alerts (mock)','adapters::messaging','S8',CHG,'interface + mock in V2.0; real delivery needs consent, opt-out and a certified provider (REQ-ALR-009)'),
'122':('Health inbox','api (alerts)','S8',V20,''),
'123':('—','trading::alert_policy','S8',V20,'typed templates (REQ-ALR-005)'),
'124':('Config → Alerts: template editor + preview','api (alerts)','S8',V20,''),
'125':('Config → Alerts: routing matrix','trading::alert_policy','S8',CHG,'per recipient and channel; per-user depends on D-24'),
'126':('—','runtime::alert_dispatch','S8',V20,'three lanes (REQ-ALR-002)'),
'127':('—','trading::account','S3',V20,'AT-11; REQ-ALR-003'),
'128':('—','runtime::alert_dispatch','S8',CHG,'recipient and paper/live isolation in V2.0; cross-user isolation with IFL-072 in V2.1'),
'129':('Config → Alerts: delivery audit','runtime::alert_dispatch','S8',V20,'REQ-ALR-006'),
'130':('—','runtime::alert_dispatch','S8',V20,'AT-14'),
'131':('Config → Alerts','trading::alert_policy','S8',V20,''),
'132':('—','trading::alert_policy','S8',V20,''),
'133':('—','trading::alert_policy','S8',V20,''),
'134':('—','trading::alert_policy','S8',V20,''),
'135':('—','trading::alert_policy','S8',V20,''),
'136':('—','trading::alert_policy','S8',V20,''),
'137':('—','runtime (ConfigAuthority)','S8',V20,'alert config versioned (REQ-CFG-003)'),
'138':('Config → Alerts','trading::alert_policy','S8',V20,'digests exist; quiet hours, locale and DST added to S8 scope'),
'139':('—','adapters::messaging','S8',V20,'no webhook can command a trade (AT-36)'),
'140':('—','adapters::messaging','S8',V20,'REQ-ALR-005 masking'),
'141':('Config → Alerts: provider health','runtime::alert_dispatch','S8',V20,''),
'142':('Config → Alerts','api (alerts)','S8',V20,''),
'143':('—','adapters::messaging','S8',V20,'per-channel escaping'),
'144':('—','runtime::alert_dispatch','S8',CHG,'account-scoped critical escalation to verified recipients; SMS part V2.1 (REQ-ALR-009, D-26)'),
}
assert len(MAP)==144
from collections import Counter
cnt=Counter(); out=[]
for r in rows:
    n=r[0].split('-')[1]; where,owner,sl,st,note=MAP[n]; cnt[st]+=1
    test=f"T-IFL-{n}" + (" + AT-xx" if r[1]=='Alerts' else '')
    out.append(f"| {r[0]} | {r[1]} | {r[5]} | {r[2]} | {where} | {owner} | {sl} | {test} | **{st}**{(' — '+note) if note else ''} |")
pri=Counter((MAP[r[0].split('-')[1]][3],r[5]) for r in rows)
head=f'''# 29 — Feature Parity Register (A1 v3.1 baseline, 144 rows)

Rebuilt 2026-11-14 from the authoritative baseline (third review item 1). The source is the
Feature Register sheet of `docs/baseline/IntellectFinLab_V2_FINAL_Feature_Parity_Acceptance_v3_1.xlsx`
(extracted to `docs/baseline/parity-v3.1-csv/`). Every one of its 144 IDs appears below exactly
once; nothing is removed. Generated by `scripts/gen-parity-register.py`; edit the mapping there.

Status values (all signed with `DESIGN_FROZEN`, 2026-11-14, decision register 24):
- **V2.0** — ships in V2.0 as specified; the slice and test are named.
- **V2.0 CHANGED** — ships in V2.0 with the stated change (a safety correction or a different place in the UI).
- **V2.1** — deferred to V2.1 by owner signature (D-14).

Tests: `T-IFL-NNN` is the planned acceptance test for row IFL-NNN, built in the named slice;
alert rows also run the workbook's AT-01 … AT-36 (26 §3c). Every status is NOT_TESTED until its
test runs against engine code.

| Status | Count | of which P0 | P1 | P2 |
|---|---|---|---|---|
'''
for st in [V20,CHG,DEF]:
    head+=f"| {st} | {cnt[st]} | {pri[(st,'P0')]} | {pri[(st,'P1')]} | {pri[(st,'P2')]} |\n"
head+='''| **Total** | **144** | | | |

Two deferrals are **P0** rows: IFL-016 (Options Intelligence page; its metrics still ship on the
Health page) and IFL-068 (automated spread lane; manual spreads ship in V2.0).

| ID | Category | Pri | Baseline feature | V2 location | Owner (crate::module, ADR-0014) | Slice | Test | Status |
|---|---|---|---|---|---|---|---|---|
'''
tail='''

## V1 UI rows kept from the earlier register

The 56 V1 page rows (P-01 … P-56) of 2026-11-13 are superseded by the IFL rows above. Their
content is covered there; P-55 Hunter Gate and P-56 T1/T2/T3 partial targets map to IFL-066
and decision D-22.
'''
open('docs/spec/29-parity-register.md','w').write(head+'\n'.join(out)+tail)
print(dict(cnt)); print(dict(pri))

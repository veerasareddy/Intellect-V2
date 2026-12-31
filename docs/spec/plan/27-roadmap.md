# 27 — Roadmap

Milestones M0 … M7 replace the slices S0 … S11 (ADR-0034). Two things changed: an installable app
is the first milestone, not the last, and research comes before any live gate (ADR-0027). The proving
milestone MP comes after M6; no live automated entry of M7 starts before it is done (D-81, ADR-0060).

This file holds the order, the scope and the gates. It holds no task list: atomic tasks are
written for the next milestone only, in `docs/proposals/`, and the milestone starts when the
owner approves them (REQ-G-011). A list may be approved in parts; the milestone starts with its
first part, and no task of a later part starts before that part is approved (ADR-0062). There are
two exceptions. The capability spike M1b is outside the product code, has its own list and runs
beside M0 and M1 (ADR-0036). M3's list is written and approved when M1 is done, and M3 runs beside
M2 (ADR-0062).

## 1. Markers

| Marker | Who | When | Unlocks |
|---|---|---|---|
| `DESIGN_FROZEN` | Owner types it. **Typed on 2026-12-23** (decision D-44) and **renewed on 2026-12-23** with ADR-0036 (decision D-47). A later change to the frozen text needs an ADR and a renewed freeze; writing a result into a cell or a licence row of 31 is not such a change: it needs the strict review and the owner's merge (31 §2, §6), and neither is the entry of a reason code whose name stands already (05 §5); the register (`docs/adr/README.md`) holds each renewal | After reading this specification as updated on 2026-12-23 (ADR-0023 … ADR-0035) | The M0 task list |
| Milestone approval | Owner | After reading the milestone's task list | That milestone's implementation |
| Milestone done | Owner | Its exit criteria pass in CI and the owner signs off | The next milestone's task list, except where a decision record unlocks it earlier (ADR-0062: M3's list on M1 done) |
| `UI_PROTOTYPE_APPROVED` | Owner types it. **Typed on 2026-12-24** (decision D-69) | After he has seen the pages on simulated data. It approves their look and layout and proves no addition of 28 §1b (REQ-UI-049) | Moving the first screen to the Rust engine (M1) |
| Strategy live approval | Owner, per strategy version | 16 §8 | Live automated entries of that version |

One milestone is active at a time, with M1b beside it as §2 says, and M3 beside M2 (ADR-0062). If a measurement misses a target, the owner changes the design
or the target in the spec (a new freeze); trading code never starts on a missed target.

## 2. Milestones

| M | Scope | Entry | Exit criteria |
|---|---|---|---|
| **M0 — Installable shell** | Cargo workspace: the eight crates, `desktop`, `xtask` (04 §3). `core` types (ids, fixed-point numbers, ContractId, reason registry). `api` contract with generated TypeScript and the CI diff. `storage`: `intellect.db` with the journal, one projection (settings) and the single-instance lock. Tauri app that shows the approved UI with the simulated-data banner; one setting saved and read through the contract. CI on macOS arm64, Windows x64 and Linux x64: spec, UI, Rust, installer build, smoke test. The durable-commit measurement on each OS (03 §1a), with journal growth, backup size and duration and the cost of the integrity checks from the same run (10 §2a). No trading code | `DESIGN_FROZEN`; M0 task list approved | Installer built and smoke-tested on the three targets (T-REL-015); architecture test green (T-A-014); contract diff test green (T-APIREQ-008); commit histograms stored per OS and the storage decision of ADR-0031 §7 confirmed or changed by the owner |
| **M1 — Vertical slice on replay** | SPX and VIX from recorded or synthetic sessions (`adapters::replay`) → MarketHub, bars, the indicator library → the one evaluator → `TradeProposal` → RiskAuthority → SimBroker with the one fill model → AccountAuthority: orders, protection, shields, stop ladder, ledger, receipts → journal → the UI. The wiring of a backtest, headless on the replay feed, without the study command (33 §4). Scanner and strategy definitions with four states and the plan swap. Safety states. The alerts in the app (17 §1a). No-trade outcomes shown with their reasons. Automated entries sized by the risk settings alone, each Decision saying "plan not connected" (30 §3a). Crash recovery. The screens of the slice (Login, Dashboard, Options, Trade Story, Positions, Portfolio, Analytics, Manual on the simulator, Config with the Studio) move to the generated contract and their TypeScript mock code is deleted (ADR-0028); Spreads follows in M4 and Wealth in M6 | M0 done; `UI_PROTOTYPE_APPROVED` | Golden indicator vectors with provenance (T-TEST-003); evaluator truth tables and mutation run (T-TEST-013); risk properties (T-RSK-002 … T-RSK-008); safety table (T-SAF-001); ledger and protection property tests (REQ-TEST-002); crash matrix of 04 §5; one session identical through backtest, replay and Dry Run (T-TEST-014); 35 ms handoffs measured on the simulator transport; the session player and the events drawer (A13) built on the contract and green in their end-to-end test (REQ-UI-046, REQ-UI-049); every addition of 28 §1b that names M1, whole and green in its end-to-end tests (REQ-UI-049) |
| **M1b — Capability spike** (runs beside M0 and M1, outside the product code; its results are an input to the order rules of M1) | IBKR paper through IB Gateway with the `ibapi` crate (D-06): connect, ids, place, amend and cancel the smallest paper order, executions, reconnect, market-data lines and subscriptions, history pacing. tastytrade sandbox: sign-in, order life cycle, multi-leg order, account stream; DXLink quote token and candles on the owner's account. The provider terms for storing data | `DESIGN_FROZEN`; the M1b task list approved (ADR-0036) | 31 filled as 31 §8 says: every cell is CERTIFIED, LIMITED or UNSUPPORTED with evidence, or stays NOT_TESTED with the written reason why it cannot be tested yet and the milestone that tests it; the data provider for M2 chosen by the owner; licence rows recorded (REQ-MD-024) |
| **M2 — IBKR paper** | `adapters::ibkr`: market data, orders, executions, reconciliation, the UNKNOWN protocol, on a paper account. The history keeper. The recorder, on from the first live-data session (REQ-RSH-002). Backups, daily and before a migration (10 §5). TOTP, before the first broker is linked (25 §2). The connect flow with staged feedback (REQ-UI-041). SPX first, then SPY and QQQ (REQ-TEST-009). Manual page on paper | M1 done; M1b done. Its first part, which holds no order path, starts on the results of M1b that ADR-0062 names | SPX manual and automated round trips on IBKR paper; IBKR conformance cells certified (26 §2), except the combination rows T-CONF-006 and T-CONF-018 and the combination part of T-CONF-033, which M4 certifies, and a cell that is NOT_TESTED with a recorded reason that names a later milestone (31 §8); reconciliation and UNKNOWN scenarios green; the marketable-buy no-fill suite on paper (REQ-TEST-012); recordings written and verified for ten sessions; fill → protective handoff measured on paper; the parts of the additions of 28 §1b that name M2 (REQ-UI-049) |
| **M3 — Research and the forward gate** | The backtest runner in `runtime`: the study command, the study folder and the registry check on the wiring that M1 built, with recordings through the real engine (33 §4). `research`: statistics and reports, the hypothesis registry, the study workflow (32). The forward report from the journal. The live-approval command and its Studio screen (16 §8, REQ-UI-059) | M1 done; data sets and their licences recorded in `research/datasets.toml` (ADR-0062) | A registered study runs end to end and reproduces from its commit hash and data checksum; T-RSH-001 … T-RSH-008 green; a strategy version without approval cannot send a live entry (T-RSH-006); the live approval of addition A18 of 28 §1b (REQ-UI-049); M2 done |
| **M4 — Spreads** | Spread Desk: credit and debit verticals, iron condors; native combos on IBKR; spread exits; Spreads page on the contract | M3 done | Spread scenarios green; combo cells certified on IBKR paper; leg-exposure handling proven on the simulator; addition A9 of 28 §1b (REQ-UI-049) |
| **M5 — tastytrade** | `adapters::tastytrade`: orders and account stream, DXLink data as a provider. Certified in the sandbox first, then by owner-approved smallest-size live orders for what the sandbox cannot show (REQ-TEST-005). The start-safe rule applies throughout | M4 done | Conformance matrix filled for tastytrade; provider switch between IBKR data and DXLink proven without mixing bars (REQ-MD-004); the red `REAL ORDER` confirmation of addition A14 of 28 §1b, unless an earlier milestone linked a live account and proved it (REQ-UI-049) |
| **M6 — Wealth tracker and alerts** | Wealth tracker and projection (15); the stage capital and the plan step (30 §3a), built with the first list that writes a wealth posting, this one at the latest, together with the ladder as a versioned record in the database (CR-97, whose text is not written yet); the owner then opens each plan's book. Wealth page on the contract, with the stage capital, what of it is in use and what is free as upper bounds under the risk settings. Telegram and email alerts, pairing, delivery audit (17); the alerts in the app are built in M1 (17 §1a, ADR-0047) | M5 done | Wealth drift 0 on replay; plan statements balance to the cent (T-WM-011); the tracker gives one value, which only lowers a size (T-WM-015); week, stage and planned withdrawal equal the independent reference calculator on all five ladders (T-WM-014), and so do the columns that Intellect calculates (15 §1, D-82, ADR-0060); scenarios 94 … 98 green; alert scenarios green; addition A16, and of A10 the two numbers and the stage capital, of 28 §1b (REQ-UI-049) |
| **MP — Proving** (D-81, ADR-0060) | Every block of the proving plan once more, complete, on the version that is to trade live: the system, the trades, the strategies and the wealth plans, with simulated and paper trades each counted by itself. The plan is `docs/proposals/2026-12-27-proving-plan.md`. Its blocks, their counts and their figures are settled with the task list of this milestone, which the owner approves (REQ-G-011) | M6 done | The exit criteria of its task list pass in CI and on paper as that list says, and the owner signs off |
| **M7 — Live readiness** | Signed installers if the owner's certificates exist (D-42); backup, restore and update drills; the full scenario catalogue on the release build; Doctor; the first strategy version taken through 16 §8 by the owner; the first live automated entry, which needs a connected plan (30 §3a) | M6 done; its first live automated entry also needs MP done (D-81, ADR-0060) | Every REQ has a passing test; every conformance cell needed for live is CERTIFIED; restore and rollback drills pass on the three targets; the owner signs live use, with the smallest size, per broker |

**Exceptions that hold for M0 only (ADR-0036).** M0 has no owner login: none of its operations
can trade or read an account, CI fails if it serves any other, and the session check of 19 §1 is
the first task of M1. Its one setting, `backups.keep`, is stored and served but nothing acts on
it until the backup feature exists. The coverage test of REQ-CFG-002 starts in M1 and carries
`backups.keep` as its one named exception until then. **Backups are built in M2 (ADR-0045),** with the
decision record on compression, encryption and frequency before them (ADR-0036): from M2 on the journal
holds broker facts and forward evidence that cannot be made again. Until M2 REQ-REL-008 is not met,
`backups.daily_time` is an exception of the same kind, and a migration makes the plain copy of 10 §5 first
(REQ-REL-012). The updater is built in M7; until then an update is made by hand (25 §5). A journal commit
failure in M0 makes the engine refuse every later command with `HALTED_RESUME_REQUIRED` until the
app is restarted and its boot checks pass; the journaled latch and the Resume command arrive
with the safety states in M1. An OptionClass
is a checked text in M0; refusals that need the option-series registry arrive with its data
files in M1.

**"Certified" in the exit criteria (ADR-0039).** Where an exit criterion above asks for a
certified or CERTIFIED cell, a cell that is LIMITED with its stated policy meets it too, as the
first paragraph of 31 says for routing. A NOT_TESTED cell does not, unless the criterion itself
names the exception. An UNSUPPORTED cell meets a criterion only where the specification says
that the engine does not depend on that capability at that venue. Today these are T-CONF-004
(it switches no replace mode on, 31 §4), T-CONF-017 (protection is engine-managed, 31 §4) and
T-CONF-029 (information for research planning, 31 §8). Any other UNSUPPORTED cell holds the
exit until a decision record says how the engine does without that capability. REQ-SPR-012 is
not read this way: automatic buyback needs CERTIFIED cells.

**Left to evidence.** A V2.0 trade has one target plus the shields. Partial targets (T1/T2/T3)
and a trailing stop are registered as hypotheses (32 §7). One that a study supports comes back as
an ADR with its requirements, state-machine rows and tests (ADR-0035, which changes D-22). The
automated spread lane is not in V2.0 either (D-05).

Zero approved strategies at M7 is an acceptable result. The system is then complete and trades
in Dry Run and on paper only.

## 3. What each milestone may not contain

| Milestone | Not allowed |
|---|---|
| M0 | Any venue adapter, order path or trading logic. Any operation beyond the four operations and the one topic of its task list |
| M1 | Any code that can reach a broker; any new rule logic in TypeScript |
| M1b | Product code. Spike scripts are disposable and stay outside the repository; only the evidence notes and the cells of 31 enter it (26 §2) |
| M2 | A live account. Spreads. tastytrade |
| M3 | A strategy approved by a backtest or a model; a filter loosened to reach a trade count (REQ-SIG-018) |
| M4 – M6 | Live orders other than the certification orders of M5 that the owner approves one by one |
| MP | A live order (ADR-0060) |
| M7 | A live automated entry from a strategy version without the owner's approval |

**Live orders for certification (ADR-0039).** M1b sends no live order. A tastytrade cell that
needs one waits for M5. An IBKR cell that needs one waits for M7, which allows the smallest-size
IBKR certification orders that the owner approves one by one, as M5 does for tastytrade
(REQ-TEST-005).

**Before M6 an alert reaches only a person at the screen (ADR-0047).** So the owner is at the app from
the approval of each certification order of M5 until that order has ended and the position it made is closed.

## 4. Ownership

Who implements and who reviews each module is in root `CLAUDE.md`. In short: Opus builds the Rust
engine, Sonnet builds the UI and the Tauri shell, GPT Astra proposes research hypotheses and study
plans, Fable audits and plans, and Veera approves scope, architecture, strategies and live use.
Every milestone task list and every exit report is reviewed by a model that did not write it
before the owner signs (ADR-0036).

**The size is part of the exit report (ADR-0059):** the lines of product code and of tests for each crate, beside those of
the milestone before, and the reason where a crate grew.

# Decisions

Two lists live here and nowhere else (ADR-0034):

1. **Architecture decision records** — one file per decision: context, decision, consequences.
2. **The owner decision register** — every product, trading and engineering choice the owner
   made, with the owner's words where they were given.

A change to authority, order semantics, identities, durability, events, crates or scope needs a
new record, the owner's approval and a new freeze. A superseded record stays as history and
carries a dated note at its top.

## 1. Architecture decision records

| ADR | Decision | Status |
|---|---|---|
| [0001](0001-rust-engine.md) | Rust engine, no Python | Accepted |
| [0002](0002-account-authority-actor.md) | One AccountAuthority actor per account | Superseded by 0031 |
| [0003](0003-fixed-point-money.md) | Fixed-point money and prices | Accepted |
| [0004](0004-journal-group-commit.md) | Memory-mapped journal, group commit, deterministic client order IDs | Superseded by 0031 |
| [0005](0005-ts-rs-contract.md) | Generated TypeScript contract | Accepted |
| [0006](0006-venue-classes.md) | Venue classes A, B, C | Superseded by 0023 |
| [0007](0007-tauri-shell-os-service.md) | Tauri shell plus an OS service engine | Superseded by 0025 |
| [0008](0008-mock-engine-worker.md) | Mock engine behind the IntellectClient interface | Superseded by 0028 |
| [0009](0009-single-owner-content-packs.md) | Single-owner installs and signed content packs | Superseded by 0032 |
| [0010](0010-licensing-interface.md) | Licensing behind one interface, off in V2.0 | Superseded by 0032 |
| [0011](0011-durable-before-effect.md) | Durable intent before every broker side effect | Accepted; amended by 0031 |
| [0012](0012-no-executable-sell-overlap.md) | No two executable sells for the same quantity | Accepted |
| [0013](0013-v1-ui-on-v2-engine.md) | The V2 UI is the V1 UI, fed by the V2 engine | Accepted |
| [0014](0014-baseline-eight-crates.md) | Adopt the baseline eight crates | Accepted; amended by 0025, 0031, 0034, 0036 |
| [0015](0015-live-starts-in-dry-run.md) | Live always starts in Dry Run; Go Live is explicit | Accepted; amended by 0023, 0030 |
| [0016](0016-config-and-plan-fidelity.md) | Strategy and plan fidelity | Accepted; amended by 0024 |
| [0017](0017-option-history-keeper.md) | Option history keeper | Accepted; amended by 0023, 0027 |
| [0018](0018-clean-ui-rebuild.md) | Rebuild the UI code clean; the look and every feature stay | Accepted |
| [0019](0019-global-market-seams.md) | Global-market seams (design boundaries only) | Superseded by 0032 |
| [0020](0020-scanner-strategy-studio.md) | Scanner and Strategy Studio: a configuration-driven, zero-residue lifecycle | Accepted; amended by 0033 |
| [0021](0021-one-data-broker-one-execution-broker.md) | One data broker and one execution broker | Accepted; amended by 0023 |
| [0022](0022-one-condition-language.md) | One condition language for scanners, strategy gates and VOG | Accepted; amended by 0028 |
| [0023](0023-closed-scope.md) | Closed scope: two brokers, three tradeable instruments, VIX for analytics | Accepted |
| [0024](0024-wealth-tracker-risk-sizing.md) | The wealth plan tracks; the risk authority sizes | Accepted |
| [0025](0025-engine-inside-the-desktop-app.md) | The engine runs inside the desktop app | Accepted |
| [0026](0026-independent-oracles.md) | Independent test oracles; V1 is not the judge | Accepted |
| [0027](0027-research-and-evidence.md) | Research, backtest and the live-approval gate are part of V2.0 | Accepted; amended by 0035, 0036 |
| [0028](0028-rust-simulator-replaces-ts-mock.md) | The Rust simulator serves the UI; the TypeScript mock engine is retired | Accepted |
| [0029](0029-one-risk-authority.md) | One risk authority: proposal, approved intent, order | Accepted; amended by 0035 |
| [0030](0030-safety-states.md) | Three safety states; HALTED latches | Accepted |
| [0031](0031-simple-concurrency-sqlite-journal.md) | One trading-core thread and a SQLite journal; optimise only what is measured | Accepted; amended by 0035, 0036 |
| [0032](0032-single-owner-product.md) | A single-owner product: remove what exists for other customers and markets | Accepted |
| [0033](0033-studio-four-states.md) | The Studio lifecycle has four states; delete means archive | Accepted |
| [0034](0034-repository-governance-delivery.md) | Repository layout, governance and delivery order | Accepted; amended by 0036 |
| [0035](0035-corrections-after-line-audits.md) | Corrections after the line-level audits | Accepted |
| [0036](0036-m0-readings-and-review-corrections.md) | M0 readings and corrections after the independent reviews | Accepted (D-45, D-46); freeze renewed (D-47) |
| [0037](0037-corrections-after-the-v1-comparison.md) | Corrections and accepted decisions after the comparison with V1 | Accepted (D-50); freeze renewed (D-51) |

## 2. Owner decision register

Status values: **SIGNED** (the owner decided), **RESOLVED_IN_SPEC** (an engineering correction
with no product choice left), **OPEN_OWNER** (waiting for the owner), **CHANGED** (a later
decision replaced it; see §2.4).

The rows of §2.1 to §2.3 are kept as they were signed with `DESIGN_FROZEN` on 2026-11-14 and by
the owner's later instructions. They are the record of what was decided then; §2.4 lists what
the decision of 2026-12-23 changed. Where a row and §2.4 differ, §2.4 wins.

### 2.1 Product scope

| ID | Question | Options | Proposal | Owner's stated preference | Affects | Status |
|---|---|---|---|---|---|---|
| D-13 | UI page structure | (a) V1 page set the owner tested (now `ui/`) plus additions A1–A14 (ADR-0013); (b) the baseline's five workspaces (A1 v3.1 §2.0) with every V1 capability as a subview | (a) | Session 2026-11-13: "how about we use exact same as v1 today we have but backend is whatwe planned"; "yes i agree with u.. do it"; "I checked the V2 UI seems good u got same as V1 great job". The five-workspace design was never shown in this session. The mapping between the two is in 28 §1 | REQ-UI-002, 28 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-14 | Each proposed V2.1 deferral | Sign or reject each **PROPOSED V2.1** row of 29-parity-register (22 rows: research and backtesting, AI features, Options Intelligence / Charts / Live Feed / Labs / integration pages, regime, fusion, automated spread lane, daily report) | Defer as listed | AI features "may be deferred, but only with explicit feature-parity sign-off" | 29, 01 §1 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-05 | Spreads | (a) manual and automated in V2.0; (b) manual V2.0, automated lane V2.1 | (b) | "Manual spreads: V2.0. Automated spread strategy: V2.1" | 14 §8, IFL-068 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-22 | T1/T2/T3 partial exits and trailing stop | (a) V2.0 after OMS and protection are certified (S3); (b) V2.1 | (a), as a slice after S3 using the same target resolution order and the single-sell rule | "target V2.0 after the OMS and protection engine are certified" | IFL-066, 12, 13 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-25 | Hunter Gate | (a) V2.1; (b) V2.0 | (a). V1 retired HunterLoop (`modules/config/migrations/remove_hunterloop.py`); the config columns remain with value `default` but no V1 engine reads them, so parity does not need it | "V2.1 unless necessary for existing strategy parity" | 12 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-24 | Users per install | (a) one owner plus verified receive-only alert recipients (current spec, REQ-G-002, REQ-ALR-008); (b) several users with roles, per-user enrollment and cross-user isolation (baseline IFL-072, -119, -125, -128, -144) | (a) for V2.0; (b) would add identity, RBAC and tenant isolation to every API and alert path | — | REQ-G-002, 17, 21, 29 OPEN_OWNER rows | SIGNED (DESIGN_FROZEN, as proposed) |
| D-26 | SMS | (a) mock-only adapter in V2.0, real delivery V2.1 after consent, opt-out and provider certification; (b) real SMS in V2.0 | (a) | — | REQ-ALR-009, IFL-121 | SIGNED (DESIGN_FROZEN, as proposed) |

### 2.2 Trading and financial policy

| ID | Question | Options | Proposal | Owner's stated preference | Affects | Status |
|---|---|---|---|---|---|---|
| D-01 | Return metrics | Named per structure (09 §3): long options and debit structures `return_on_premium_pct`; credit spreads and iron condors `return_on_risk_pct` + `credit_captured_pct`; gross and net versions; denominators fixed at entry | As stated | Reviewer: purchased options and credit spreads need different metrics | REQ-ACC-004 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-02 | Keep V1's sizing ceiling at the week-1 seed | (a) keep; (b) drop | (a), to match V1 in shadow mode | — | REQ-SIG-011 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-03 | Confirm for `Shift+X` / `Shift+F` | (a) none; (b) live only; (c) always | (b) | — | REQ-UI-021 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-04 | Fee timeout before a receipt is FINAL | 5 / 30 / 120 min | 30 min | — | REQ-ACC-006 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-07 | Expiry cut-off times | Replaced by exchange calendars and per-series last-trade times (REQ-MD-017) | — | Reviewer: contract-specific calendars, no universal cut-off | 11 §1 | RESOLVED_IN_SPEC |
| D-09 | Profit targets | Fully configurable per lane, lane × instrument, lane × VIX bucket, instrument and manual (REQ-SIG-017); shipped default 25% only where nothing is set | As stated | Reviewer: "fully configurable by strategy and instrument" | 12, 18 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-19 | Manual route default in live | (a) `SIM` until switched; (b) `ACCOUNT` | (a) | "Manual live-order route: SIM by default" | REQ-DRY-009 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-20 | Automatic naked-short buyback | Off by default; enabled per venue and account by the owner only after that venue's prerequisite cells are CERTIFIED (14 §7) | As stated | Reviewer: "certified, explicitly authorized; do not activate before broker-specific testing" | REQ-SPR-012 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-21 | Owner override on an UNKNOWN order | (a) acknowledge or off-platform resolution only; risk kept in a late-fill watch until the venue reports the order itself terminal or the contract expires (fill history alone never ends it); (b) release at once | (a) | "must never release risk without adequate evidence" | REQ-A-026 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-23 | Expiration policy | Exit system-managed positions on physically settled classes inside `expiry.liquidation_offset_min` (15) before the calendar close; cash-settled classes held to settlement only when the lane allows; delivered stock or futures imported as EXTERNAL/UNRESOLVED (09 §5a) | As stated | — | REQ-ACC-013 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-16 | Spread leg exposure | Cancel combo remainder, block spread entries, repeat CRITICAL alert; buyback only per D-20 | As stated | — | REQ-SPR-007 | SIGNED (DESIGN_FROZEN, as proposed) |

### 2.3 Engineering

| ID | Question | Decision | Basis | Status |
|---|---|---|---|---|
| D-10 | Durable intent before any broker side effect | Yes (ADR-0011) | Owner "Yes" to the 2026-11-13 questions; reviewer accepted | SIGNED |
| D-11 | Repricing without a certified atomic replace | Cancel → confirm → place; bounded gap; never two executable sells (ADR-0012) | Owner "Yes"; reviewer accepted after R01 | SIGNED |
| D-12 | Binding latency target | Signal → transport handoff p99.9 ≤ 35 ms with durability; µs targets non-binding | Owner "Yes"; matches A1 v3.1 §0.1 | SIGNED |
| D-15 | Crates | The baseline eight crates (ADR-0014); our nine-crate split mapped module by module | Baseline §3; reviewer: mapping required | SIGNED (DESIGN_FROZEN, as proposed) |
| D-06 | IBKR client | `ibapi` crate after the S0b paper spike; owned TWS client otherwise | — | SIGNED (DESIGN_FROZEN, as proposed) |
| D-08 | Licensing | Off (interface only) | — | SIGNED (DESIGN_FROZEN, as proposed) |
| D-17 | Unattended operation | ATTENDED default; UNATTENDED_ALWAYS_ON needs AC power and a sleep inhibitor | A1 v3.1 §2.2 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-18 | Alert recipients | Per D-24 | — | SIGNED (DESIGN_FROZEN, as proposed) |
| D-27 | Live start rule and venue environments | Every engine start with any live account linked forces live Auto Dry Run ON and live manual route SIM; Go Live is explicit, re-authenticated and does not survive a restart. IBKR has paper and live; Tastytrade, Schwab and Tradier are live only (ADR-0015) | Owner, 2026-11-14: "IBKR has paper/live, other brokers only live. Whenever system starts if any live account must be default Dry Run true, user needs to explicitly go live." | REQ-DRY-001, -010, REQ-G-009, REQ-UI-051 | SIGNED (owner instruction, after DESIGN_FROZEN) |
| D-28 | Wealth ladder formulas | The rules for advance, held, withdrawal and roll of each of the five plans are written as plan data with worked examples and approved by the owner before S7 starts; the engine and the independent reference calculator must agree to the cent (REQ-WM-014) | Owner, 2026-11-14: "If wealth models were selected it must be ladder tracked dollar to dollar without flaws" | REQ-WM-014, 15 §8 | OPEN_OWNER — due before S7, not before S0 |
| D-29 | Strategy and plan fidelity | ConfigReceipt on every trade, named adjustments only, PLAN_DEVIATION records, weekly Plan Statement, plan journey states (ADR-0016) | Owner, 2026-11-14: "Strategy config must be respected 100% truthful" | REQ-CFG-009 … 011, REQ-WM-011 … 013 | SIGNED (owner instruction, after DESIGN_FROZEN) |
| D-30 | Option history is always fresh and complete | History keeper: DXFeed owns the fill, state recomputed from stored bars on every restart, 30-minute top-up of ALL enabled instruments, immediate refill on instrument switch, entries gated at 100% of fillable contracts, unavailable contracts named and never invented (ADR-0017) | Owner, 2026-11-14: "OSS data always ensure to keep fresh option data. If DXFeed is connected it will fix, that must always be restart survive, every 30 min scheduler to fill all instruments. When instrument switched instantly refill and make sure all are 100% so no stale, no data issues" | REQ-MD-018 … 023, REQ-UI-053 | SIGNED (owner instruction, after DESIGN_FROZEN) |
| D-31 | Clean UI rebuild | The V1-copied UI code is frozen as a reference; `ui/` is rebuilt page by page with the same look and every feature, under lint, type and size gates that CI enforces (ADR-0018) | Owner, 2026-11-15: "yes rebuild, same UI pages, config, all features, clean, zero mess" | REQ-UI-001, REQ-MOCK-002 | SIGNED (owner instruction, after DESIGN_FROZEN) |
| D-32 | Global-market seams | Design boundaries only: market, currency, calendar, capability and policy are separate canonical concepts so a second market is data plus an adapter; V2.0 ships US markets and no other region; no new crate (ADR-0019) | Owner, 2026-11-15: "design for future global market and broker extensibility from the beginning ... This is an extensibility requirement, not authorization to begin global-market development." | REQ-GLB-001 … 010, REQ-MD-023 | SIGNED (owner instruction, after DESIGN_FROZEN) |
| D-33 | Scanner and Strategy Studio | P0: scanners and strategies are 100% configuration-driven and self-service (create, duplicate, rename, edit, preview, apply, pause, delete, restore) with immutable ids, a journaled lifecycle, an atomic evaluation-plan swap, zero operational residue on deletion and untouched financial history; strategies reference scanners by id, never by name pattern; only a new rule primitive needs code (ADR-0020) | Owner, 2026-11-15: "100% config driven scanners, strategies. Users must be able to create scanners of their own, on-board the strategies, update, delete them cleanly, zero residue in the system" | REQ-STU-001 … 018, REQ-SIG-001, -004, REQ-CFG-003 | SIGNED (owner instruction, after DESIGN_FROZEN) |
| D-34 | One data broker, one execution broker | Routing is two settings, not one per instrument: `routing.data_venue` serves every instrument's quotes and bars, `routing.execution_venue` receives every new order, including every lane's and every spread's; a lane cannot name its own venue; a trade keeps the venue it was created on (REQ-A-019) (ADR-0021) | Owner, 2026-11-15: "all instruments must come from that data broker only ... when exec broker then all those instruments point to that broker only. If we choose broker per instrument, complex confusion" | REQ-MD-004, REQ-A-019 | SIGNED (owner instruction, after DESIGN_FROZEN; the owner is asked to confirm it in the next freeze) |
| D-35 | One condition language | A condition is `[look at] · [time frame] · [indicator and relation]`, looking at an instrument, the VIX or the option strike; one scanner with no kind to choose (a strike filter appears when a condition looks at the strike); VOG and the Veera rules are editable condition groups; one evaluator for scanners, strategy gates, VOG and Preview; the simulator runs applied definitions (ADR-0022) | Owner, 2026-11-15: "i agree with you ... accuracy and ease of use no flaws, and all that options to select" | REQ-SIG-001, REQ-SIG-002, REQ-SIG-014, REQ-STU-003 | SIGNED (owner instruction, after DESIGN_FROZEN; the owner is asked to confirm it in the next freeze) |
| D-36 | Options Intelligence page returns to V2.0 | The Options Intelligence page (IFL-016), deferred to V2.1 by D-14 with the note "needs explicit sign-off", is built in V2.0 as an eleventh page, `Options`, beside the Dashboard: today's signal, IV regime, expected move, put/call ratio, gamma exposure, strike zones, the Veera Moxy aggregate and option data quality, for one instrument at a time. Its metrics are REQ-MD-010 (11 §6); its option data quality panel shows the figures of REQ-MD-022 that the Dashboard readiness strip already shows. It is context for a decision and sends no order. | Owner, 2026-11-16: "Option data OSS is important for our system can u pls built this tab in V2?" | REQ-UI-055, REQ-MD-010, REQ-MD-022, IFL-016 | SIGNED (owner instruction, after DESIGN_FROZEN; the owner is asked to confirm it in the next freeze) |
| D-37 | Trade Story tabs and the Tracking page | Trade Story has four tabs: Story, Trade List, Decisions and Strike chart. Decisions carries what the first prototype's Tracking page had: instrument tabs that filter the scanner board, the signal tape and the decision log; a market context strip (VIX regime, expected move, Moxy for calls and puts, options ready); the readings the strike had at each signal (bars, EMA 8 / 21 / 50, Moxy, Heikin-Ashi); and a way from a decision to its strike's chart. The Strike chart tab shows any strike of any watched instrument, call or put, with Heikin-Ashi, EMAs, SMA 18 and Moxy, stored history shaded and live bars clear. There is no Active tab (active trade operations are on Positions) and no Compare tab (the configured-versus-executed comparison is the ConfigReceipt in each trade's story, REQ-UI-052). | Owner, 2026-11-17: asked for the strike chart back ("I loved it"), approved the Tracking parity work, and removed the Active and Compare tabs ("I don't want them") | REQ-UI-034, REQ-UI-035, REQ-UI-036, REQ-UI-052, IFL-001 | SIGNED (owner instruction, after DESIGN_FROZEN; the owner is asked to confirm it in the next freeze) |
| D-38 | Spreads page: history, account and the day on one page | The Spreads page carries what V1's Spread Command Center had and more: a headline band (open, unrealized, closed today, total today, working orders, session time left, recent form); the book's most-it-can-make and lose and its nearest short strike; per open spread the most it can make and lose, and its result at expiry; closed-spread history with symbol, direction, exit and result filters, paging and export (CSV and an HTML page; D-14 had listed HTML export as not provided); and a Spreads account (booked-P&L curve, twelve figures, splits by direction, structure, exit and width) over a range (today, 7 days, 30 days, all, or two chosen days). The range is a query of `GET /v1/spreads` and the engine computes the account, so the page and the engine agree; filters, paging and export are display only. Per-leg fills in and out come from the receipt's lots. Dry runs and provisional receipts stay out of every figure and are named (REQ-SPR-011). | Owner, 2026-12-02: compared V2 with V1 and said V2 must cover everything V1 had and be better, as spreads play a major role | REQ-UI-030, REQ-UI-031, 28 §5, 19 | SIGNED (owner instruction, after DESIGN_FROZEN; the owner is asked to confirm it in the next freeze) |
| D-39 | Spreads page reads like V1: flat, and the ticket opens on demand | Many owner-side reviewers found V1's Spread Command Center easy to read and V2's harder. The page is rebuilt in V1's order: four headline cards, a day row (session, total, streak), working orders, open spreads as one flat line each with plain headers, and the closed spreads with the account beside them. The ticket, which took a quarter of the width all day, opens from a Quick spread button in a side drawer (reverses the "at all times, not a dialog" part of REQ-UI-028); it is the same ticket, and the drawer keeps the SIMULATED DATA banner in view. Everything D-38 added stays. | Owner, 2026-12-02: reviewers said V1's spread page is easy to understand and V2's is complicated; "take ownership, do it great, spreads are most used" | REQ-UI-027, REQ-UI-028 | SIGNED (owner instruction, after DESIGN_FROZEN; the owner is asked to confirm it in the next freeze) |

### 2.4 Decisions from 2026-12-23

| ID | Question | Decision | Basis | Status |
|---|---|---|---|---|
| D-40 | The V2 rescope: change register rows CR-01 … CR-16 (`docs/proposals/2026-12-23-v2-rescope.md`) | All sixteen rows accepted, with CR-03 option (a), the engine inside the desktop app, and CR-13, Studio delete becomes archive. Recorded as ADR-0023 … ADR-0034 | Owner, 2026-12-23: "Accept all rows" | SIGNED |
| D-41 | Risk and research defaults | `risk.per_trade_risk_pct` 1.0, `risk.size_on_full_premium` on, `risk.max_position_cost_pct` 20, `research.forward_min_sessions` 20, `research.forward_min_trades` 30, `wealth.projection_min_trades` 30 (18). Proposed values; the owner may change any of them | — | OPEN_OWNER — due before M1 ends |
| D-42 | Code signing | Until the owner's Apple and Windows certificates exist, CI builds unsigned installers marked OWNER BUILD for the owner's own machines; the update manifest is signed with the project's ed25519 key from the first release (25) | — | OPEN_OWNER — due before M7 |
| D-43 | Change register rows CR-17 … CR-29, found by the line-level audits (`docs/proposals/2026-12-23-v2-rescope.md` §10) | Twelve rows applied as recommended: CR-19 option (a), the single-sell rule stays strict; CR-22 option (b), no foreign key on broker facts; CR-28 option (a), no automated spread lane; CR-29 option (b), one target per trade; CR-26, the two Wealth dialogs and the 0DTE flow panel leave the screens. CR-24, V1 trigger behaviours with no catalogue condition, stays open until question Q5 is answered. Recorded as ADR-0035 | Owner, 2026-12-23: "Apply as recommended" | SIGNED (CR-24 OPEN_OWNER) |
| D-44 | The freeze of the specification as updated on 2026-12-23 | Frozen with ADR-0023 … ADR-0035. CR-24 was open at the freeze; D-41, D-42 and D-28 keep their due dates. The next step is the M0 task list (27) | Owner, 2026-12-23: "DESIGN_FROZEN" | SIGNED |
| D-45 | The M0 task list (`docs/proposals/2026-12-23-m0-task-list.md`) | Approved with its sixteen recommended readings R1 … R16 and the dependency set of its §4. Task M0-02 writes them down as ADR-0036; the owner then reads that record and renews the freeze, and Rust code starts only after that. M0 is the active milestone and only the tasks of the list are worked | Owner, 2026-12-23: "Approve M0 list" | SIGNED |
| D-46 | The register of the independent review (`docs/proposals/2026-12-23-m0-review-findings.md`) | Approved with its recommended fixes: RV-01 … RV-08 before the first Rust code; RV-14, RV-18 and RV-21 now; ST-1 … ST-3 for the agent rules. Written down as ADR-0036 together with the readings of D-45. Rows RV-09 … RV-13, RV-15 … RV-17, RV-19 and RV-20 wait for the M1 planning and get their own record | Owner, 2026-12-23: "Approve register" | SIGNED |
| D-47 | Renewal of the freeze with ADR-0036 | ADR-0036 changes frozen text in 02, 03, 04, 05, 10, 18, 19, 21, 25, 27, 33, the index `00`, `CLAUDE.md` and `README.md`, and no requirement. Its section F lists the points that go beyond D-45 and D-46. A second independent review checked the change set and the updated M0 task list; a third read confirmed the corrected text. All findings are worked in (register, §6). Frozen again with ADR-0036 as corrected, its section F included. Rust work may start, task by task, in the order of the M0 list | Owner, 2026-12-23: "DESIGN_FROZEN" | SIGNED |
| D-48 | The M1b task list (`docs/proposals/2026-12-23-m1b-task-list.md`) | Approved with its nineteen recommended readings B1 … B19, after two independent reviews whose findings are worked in. The question put to the owner named B17 and B18, which change the wording of REQ-TEST-005 and REQ-MD-004. Task M1b-01 writes the readings down as a decision record; the owner then reads that record and renews the freeze, and no spike run happens before that. M1b runs beside M0, outside the product code; M0 stays the active milestone and comes first | Owner, 2026-12-23: "Approve M1b list", in answer to "Do you approve the M1b task list, including readings B17 and B18?" | SIGNED |
| D-49 | One read-only look into the V1 folder, as an exception to rule 11 of `CLAUDE.md`, to ADR-0026 and to 17b §3 | Allowed once, for the comparison of V1 with the frozen specification. Limits: read-only; source code and default settings only; no secret, database or log is opened; nothing is run and no git command is used there; nothing is copied into V2; nothing found there is an expected value of a V2 test, and V1 is still not a test oracle. The findings are a working paper outside the public repository and reach the specification only through a change register, ADRs and a renewed freeze. The rule itself is unchanged and applies again as soon as the look ends | Owner, 2026-12-23: "Yes, read-only once", in answer to "Allow one read-only look into the V1 folder Intellect-FinLab-Dev to find what the baseline misses?" | SIGNED |
| D-50 | The change register of the comparison with V1 and with the owner's goals (`docs/proposals/2026-12-24-v1-comparison-register.md`) | The 44 rows that are not marked OWNER and the twelve corrections of text W-01 … W-12 are accepted as recommended, after three reads by another model whose findings are worked in. Written down as ADR-0037. Applied now: the corrections of text, CR-61, CR-83, the capability row T-CONF-032 and four measurements for the M1b task list. The owner's answer named the rows; the M1b additions are applied because rows CR-30, CR-32, CR-36, CR-48 and CR-50 each name their measurement, which is a reading. W-05 changes the wording of REQ-RSK-007 and REQ-RSK-004, and CR-83 that of REQ-ALR-006. The owner confirms that reading and these three requirements by name when renewing the freeze (ADR-0037, section E). The other 42 rows are accepted decisions whose text is written with the task list each names; until then the frozen text stands. The 23 rows marked OWNER stay open. The look into V1 allowed by D-49 has ended and rule 11 applies again. The owner then reads the record and renews the freeze | Owner, 2026-12-24: "Apply as recommended", in answer to "Accept the register rows that are not marked OWNER as recommended?" | SIGNED |
| D-51 | Renewal of the freeze with ADR-0037 | ADR-0037 changes frozen text in 01, 07, 08, 10, 12, 17, 18, 19, 21, 25, 26, 28 and 31 and in the M1b task list, and the wording of three requirements: REQ-RSK-007 and REQ-RSK-004 (a manual order is not held to the per-trade risk budget; every other rail applies to it) and REQ-ALR-006 (alerts are deduplicated per recipient). Its section E lists the points that go beyond D-50, the M1b additions among them. Another model reviewed the record and its edits: no blocker, six major and nine minor points, all worked in; a confirming read found them resolved, and its two last follow-ups were applied and not read again. Frozen again with ADR-0037. Its section B holds 42 accepted rows whose text is not written yet: until a row's text is written and frozen, the frozen text stands. The 23 rows marked OWNER and row CR-97 stay open | Owner, 2026-12-24: "DESIGN_FROZEN", in answer to "Renew the freeze with ADR-0037, including its three reworded requirements?" | SIGNED |

Rows of §2.1 to §2.3 changed by D-40:

| Row | What changed | Record |
|---|---|---|
| D-02 | The sizing ceiling at the week-1 seed is removed; the wealth plan never sizes | ADR-0024 |
| D-06 | The IBKR spike runs in milestone M1b | ADR-0034 |
| D-08 | The licensing interface is removed | ADR-0032 |
| D-12 | The 35 ms targets stay; the microsecond stretch targets are removed | ADR-0031 |
| D-14 | Research, backtest and the recorder move into V2.0. The other deferred rows stay deferred as signed; adding one needs an ADR and a new freeze (01 §1) | ADR-0027 |
| D-15 | The eight crates stay; `desktop` hosts the engine | ADR-0025, ADR-0034 |
| D-18, D-26 | Alerts go to the owner by Telegram and email; SMS is removed | ADR-0032 |
| D-27 | The brokers are IBKR (paper and live) and tastytrade (live; sandbox for certification) | ADR-0023 |
| D-28 | Still open: the ladder rules are plan data and are due before M6. They no longer touch sizing | ADR-0024 |
| D-29 | PLAN_DEVIATION records are removed; ConfigReceipt and the Plan Statement stay | ADR-0024 |
| D-30 | Instruments are SPX, SPY and QQQ; the data provider is chosen from the capability matrix | ADR-0023, ADR-0027 |
| D-31 | The TypeScript mock engine is retired screen by screen | ADR-0028 |
| D-32 | Global-market seams are removed | ADR-0032 |
| D-33 | Delete becomes archive; four lifecycle states | ADR-0033 |
| D-34 | The venue lists are IBKR, tastytrade and the simulator | ADR-0023 |
| D-35 | The one evaluator is the Rust evaluator | ADR-0028 |

Rows changed by D-43:

| Row | What changed | Record |
|---|---|---|
| D-05 | Confirmed as signed: the automated spread lane is not in V2.0. Its requirements and settings, which the specification still carried, are removed | ADR-0035 |
| D-22 | Partial targets T1/T2/T3 and a trailing stop are not in V2.0. A trade has one target; both are registered as hypotheses and return only with a study and an ADR | ADR-0035 |

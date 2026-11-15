# 24 — Decision Register (frozen 2026-11-14)

> **`DESIGN_FROZEN` typed by the owner on 2026-11-14** with the instruction: "DESIGN_FROZEN..
> but i dont want anything to do from v1 now.. and i m asuming u know how to fill all the
> functipolaity cleaner". Every PROPOSED and PRELIMINARY row below is therefore SIGNED as
> proposed (for D-13 that is option (a), the V1-derived page set; for D-24 option (a), one
> owner). Changing any row now needs an ADR and a new freeze (A1 v3.1 §16.1). The fourth-review
> fix (late-fill watch, T-FSM-162/168/169) is in the spec; the reviewer's confirmation of that
> single change is still to come.

Rewritten 2026-11-14 after the third review. One table, every open owner decision.

Status values:
- **SIGNED** — the owner decided; the basis quotes the owner.
- **PRELIMINARY** — the owner stated a preference in the third-review handoff ("my preliminary
  preferences are…"). The owner said these are **not** blanket approval, so each still needs a
  signature.
- **PROPOSED** — Kiro's proposal; needs a signature.
- **RESOLVED_IN_SPEC** — an engineering correction the reviewer required; no product choice left.

Every row is SIGNED or RESOLVED_IN_SPEC.

## A. Product scope

| ID | Question | Options | Proposal | Owner's stated preference | Affects | Status |
|---|---|---|---|---|---|---|
| D-13 | UI page structure | (a) V1 page set the owner tested (now `ui/`) plus additions A1–A14 (ADR-0013); (b) the baseline's five workspaces (A1 v3.1 §2.0) with every V1 capability as a subview | (a) | Session 2026-11-13: "how about we use exact same as v1 today we have but backend is whatwe planned"; "yes i agree with u.. do it"; "I checked the V2 UI seems good u got same as V1 great job". The five-workspace design was never shown in this session. Side-by-side in `docs/review/GATE0-2026-11-14b.md` §2 | REQ-UI-002, 28 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-14 | Each proposed V2.1 deferral | Sign or reject each **PROPOSED V2.1** row of 29-parity-register (22 rows: research and backtesting, AI features, Options Intelligence / Charts / Live Feed / Labs / integration pages, regime, fusion, automated spread lane, daily report) | Defer as listed | AI features "may be deferred, but only with explicit feature-parity sign-off" | 29, 01 §1 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-05 | Spreads | (a) manual and automated in V2.0; (b) manual V2.0, automated lane V2.1 | (b) | "Manual spreads: V2.0. Automated spread strategy: V2.1" | 14 §8, IFL-068 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-22 | T1/T2/T3 partial exits and trailing stop | (a) V2.0 after OMS and protection are certified (S3); (b) V2.1 | (a), as a slice after S3 using the same target resolution order and the single-sell rule | "target V2.0 after the OMS and protection engine are certified" | IFL-066, 12, 13 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-25 | Hunter Gate | (a) V2.1; (b) V2.0 | (a). V1 retired HunterLoop (`modules/config/migrations/remove_hunterloop.py`); the config columns remain with value `default` but no V1 engine reads them, so parity does not need it | "V2.1 unless necessary for existing strategy parity" | 12 | SIGNED (DESIGN_FROZEN, as proposed) |
| D-24 | Users per install | (a) one owner plus verified receive-only alert recipients (current spec, REQ-G-002, REQ-ALR-008); (b) several users with roles, per-user enrollment and cross-user isolation (baseline IFL-072, -119, -125, -128, -144) | (a) for V2.0; (b) would add identity, RBAC and tenant isolation to every API and alert path | — | REQ-G-002, 17, 21, 29 OPEN_OWNER rows | SIGNED (DESIGN_FROZEN, as proposed) |
| D-26 | SMS | (a) mock-only adapter in V2.0, real delivery V2.1 after consent, opt-out and provider certification; (b) real SMS in V2.0 | (a) | — | REQ-ALR-009, IFL-121 | SIGNED (DESIGN_FROZEN, as proposed) |

## B. Trading and financial policy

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

## C. Engineering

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

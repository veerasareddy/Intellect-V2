# Intellect V2 — rules for every agent and every session

This is the one always-on rules file. `.kiro/steering/` only points here, and to 05 and 06 for engine
work. If a rule here and a spec disagree, stop and tell the owner; do not pick one.

## 1. What this is

A compact, installable 0DTE options trading workstation for one owner (Veera). Rust engine inside
a Tauri 2 desktop app, React and TypeScript UI. Intellect owns every trading decision; brokers
only transport orders and report events.

Priorities, in order: (1) evidence before exposure, (2) exact rule adherence, (3) safe execution
and truthful accounting, (4) small clean code. A conflict resolves toward less exposure. Placing
no trade is a correct outcome. Nothing here promises profit.

**Closed scope (ADR-0023).** Brokers: IBKR through IB Gateway, and tastytrade. Tradeable: SPX,
SPY, QQQ. Analytics only: VIX. DXFeed is market data, never a broker. Anything else needs an ADR
and the owner's approval first.

## 2. Current gate

The owner froze the specification on 2026-12-23 (`DESIGN_FROZEN`, decision D-44; ADR-0023 …
ADR-0035), renewed the freeze the same day with ADR-0036 (decision D-47) and five times on
2026-12-24, with ADR-0037 (decision D-51), with ADR-0038 and ADR-0039 (decision D-56), with
ADR-0040 to ADR-0043 (decision D-61), with ADR-0044 to ADR-0047 (decision D-66) and with ADR-0048
(decision D-68), six times on 2026-12-25, with ADR-0049 (decision D-70), with
ADR-0050 (decision D-71), with ADR-0051 (decision D-73), with ADR-0052 (decision D-74), with
ADR-0053 and ADR-0054 (decision D-75) and with ADR-0055 (decision D-76), on 2026-12-26 with
ADR-0056 (decision D-77), three times on 2026-12-27, with ADR-0057 and ADR-0058 (decision D-78),
with ADR-0059 (decision D-80) and with ADR-0060 (decision D-84), on 2026-12-28 with ADR-0061
(decision D-87), on 2026-12-29 with ADR-0062 (decision D-91), and on 2026-12-31 with ADR-0063
(decision D-92). A change to it needs an ADR, the owner's approval and a new freeze.
Two things are not such a change: a result written into a cell or a licence row of 31, which needs
the strict review and the owner's merge (31 §2, §6), and the entry of a reason code whose name the
specification reserves, which the task that builds its refusal path writes and its review judges
(05 §5).

The owner approved the M0 task list on 2026-12-23 (decision D-45;
`docs/proposals/2026-12-23-m0-task-list.md`) and signed M0 off on 2026-12-24 (decision D-65). He
approved the M1 task list the same day (decision D-67; `docs/proposals/2026-12-24-m1-task-list.md`).
**M1 is the active milestone**: only the tasks of that list are worked, in its order
(`docs/spec/plan/27-roadmap.md`).

An independent review followed, and the owner approved its register of corrections on 2026-12-23
(decision D-46). ADR-0036 holds them together with the M0 readings; the renewed freeze covers
it. **Rust code is written only inside a task of the approved list of the active milestone, or of M3's
list while M3 runs beside M2 (ADR-0062), in that list's order.** Two pieces of work may run beside the
active milestone, each on its own approved task list: the capability spike M1b, outside the product
code, and from M2 on, M3 beside M2 (ADR-0062).

A comparison with V1 followed (decision D-50). ADR-0037 holds its corrections. Its section B and
that of ADR-0038 list accepted decisions; ADR-0040 to ADR-0042 and ADR-0044 to ADR-0047 have
written the text of most of them, and D-64 names the rows that wait. For every other row: **until
a row's text is written and frozen, the frozen specification stands, and no code or test relies on
that row.** The author of a task list reads those sections first.

**Fable is not used until the owner says so again (decisions D-57, D-63 and D-72).** Where §4 names
Fable as the reviewer, a separate session of Claude Opus 5.6, and while that model is not available
Claude Opus 5.5 (ADR-0064, D-93), that did not write the change reviews it; what §4 gives Fable to
write, Opus writes and another model reads. The one read of everything at the end, at the latest
before the first order with real money, is done by such a session too.

The Rust workspace stands; `research` is still empty, and `adapters` holds only the simulator and
the replay of recorded days. The pages that M1 has moved read the engine; the others run on a frozen
in-browser TypeScript mock. The mock (`ui/src/engine`, `ui/src/mock`) is deleted screen by screen
as the Rust simulator takes over (ADR-0028). Do not add logic to it.

## 3. Where things are

| Path | What |
|---|---|
| `docs/README.md` | Map of the documents and the read order |
| `docs/spec/` | The specification. Start at `00-index.md`; requirements (`REQ-…`) are defined only in `product/01` |
| `docs/adr/` | Decision records and the owner decision register (`README.md`) |
| `docs/proposals/` | Change registers and milestone task lists waiting for the owner |
| `docs/ui/` | The record of every screen and its contract map |
| `ui/` | The approved UI |
| `crates/`, `desktop/`, `xtask/` | Rust workspace, created in M0 (layout: spec 04 §9) |
| `content/`, `testdata/`, `research/` | Shipped data files, test vectors and sessions, study registry (created when first needed) |
| `scripts/` | Spec checker and dev scripts |

Spec files are cited by number: "08 §Order" is `docs/spec/trading/08-state-machines.md`.

## 4. Who owns what

One implementer per module. Nobody else edits it without that owner's review, and no agent
redesigns an approved interface.

| Authority | Module | Implements | Reviews |
|---|---|---|---|
| Rule evaluation (scanner, validation, preview, replay, backtest, paper, live) | `trading/signal` | Opus | Fable |
| Indicators | `market` | Opus | Astra (definitions), Fable |
| Risk: sizing, rails, approval | `trading/risk` | Opus | Fable |
| Orders, protection, ledger, reconciliation | `trading/account` | Opus | Fable |
| Safety state, config versions, recovery, the backtest runner | `runtime` | Opus | Fable |
| Journal and projections | `storage` | Opus | Fable |
| Broker and feed I/O | `adapters` | Opus | Fable |
| Fill model, statistics and reports | `adapters/sim`, `research` | Opus | Astra, Fable |
| UI contract types; the generated folder `ui/src/contract/`, written only by the generator | `api` | Opus | Sonnet |
| Build entry point and CI workflows | `xtask`, `.github/workflows/` | Opus | Fable |
| Screens, Tauri shell, UI tests | `ui`, `desktop` | Sonnet | Fable |
| Hypotheses and study plans | `research/` | Astra | Fable |
| Milestone task lists, exit reports, the pull-request template | `docs/proposals/`, `.github/pull_request_template.md` | Fable | A model that did not write it, before the owner signs |
| Scope, architecture, strategy approval, live use | — | Veera | — |

## 5. Rules that do not bend

1. **One authority each.** One evaluator, one RiskAuthority, one order-state manager, one
   broker-reconciled ledger (06). The UI displays state and sends commands; it never decides a
   trade, a size, an exit or a number (REQ-UI-056).
2. **Proposal → approved intent → order.** A strategy proposes; only the RiskAuthority approves
   and sizes; an order is built only from an approved intent (30).
3. **Durable before effect.** Nothing reaches a broker before its record is committed (ADR-0011).
   An acknowledgement is never a fill.
4. **Safety states.** NORMAL, DEGRADED, HALTED (16 §7). Stale data, uncertain broker state or a
   reconciliation mismatch blocks new exposure; risk reduction stays allowed. A sell can still wait
   for the causes that 13 §5 names, and after a start or a lost link for the broker's answer (08
   §Venue connection). HALTED ends only by the owner's Resume.
5. **No strategy goes live on a backtest or a model.** Live automated entries need registered
   evidence and the owner's approval of that strategy version (16 §8, 32).
6. **No filter is relaxed to produce a trade.** Rules and configs are versioned data (REQ-SIG-018).
7. **Wealth plans name capital, under the risk limits.** The stage a plan has reached is an upper bound
   of a trade's size; a plan never raises size above the risk settings and never forces a trade (15,
   ADR-0042). Plans are hypothetical planning objectives, never expected returns.
8. **Numbers.** Money, prices and quantities are fixed-point integers, never floats. Money carries
   its currency. Every time of day names its zone.
9. **Brokers stay in `adapters`.** No broker SDK type in any other crate (CI checks the graph).
10. **Rust only** for the backend. No Python, C++ or Zig. No `unsafe`. No new crate, dependency,
    service or framework without an ADR.
11. **V1 is off limits.** Never read from or write to a V1 folder, port, database or secret. V1
    is not a test oracle (ADR-0026). One exception, for the capability spike only: what
    ADR-0043 names, under its rules.
12. **No secrets in the repository.** Broker credentials live only in the OS keychain.
13. **Nothing rough in the repository.** Experiments, generated scripts and scratch output stay
    outside this folder. Permanent tests and reproducibility evidence are committed. The one
    exception is the owner's `Work bench/` folder: git ignores it, and no code, test or CI job
    may use anything in it.
14. **Live starts in Dry Run.** Go Live is an explicit, re-authenticated owner command and does
    not survive a restart (ADR-0015).
15. **Adapters declare their capabilities.** The engine checks the declaration before routing and
    never emulates a missing capability (REQ-A-031).
16. **One identity each.** A ContractId is the only identity of an option. An account is venue,
    environment and number. Nothing is derived from another by matching text (05).

## 6. Change checklist

Before writing:
1. State the goal and the check that proves it. Ask when a requirement is unclear.
2. The work belongs to the approved milestone's task list (§2). No trading code before its gate.
3. If the change touches authority, order semantics, identities, durability, events, crates,
   scope or an approved interface: stop. It needs an ADR, the owner's approval and a new freeze.
4. If a screen needs a field the contract lacks, raise a contract change. Do not invent it in the UI.

In the change:
5. Test first for engine work: write the failing test the spec names, then the code.
6. Every changed line traces to the task. No unrequested refactor. Delete dead code; do not
   comment it out. Look first whether it exists already. A test names what it proves and repeats
   no other test (ADR-0059).
7. Handle and show honestly: stale, disconnected, rejected, partial fill, loading, empty,
   unknown. A missing value is "—", never zero.
8. Refer to scanners and strategies by immutable id. Never derive an instrument from a contract
   string.

Before reporting done:
9. Run the gates and report only what ran:
   - `node scripts/check-spec.mjs`
   - in `ui/`: `npm run check` and `npm run test:e2e`
   - Rust, once M0 exists: `cargo xtask check` (fmt, clippy `-D warnings`, tests, `cargo deny`,
     architecture test, contract diff)
10. Say what passed, what failed and what was not run. A planned test is never reported as passed.
11. Nothing is committed unless the owner asks. `main` is protected by CI and human review.

## 7. How to work

- **Think first.** State assumptions. If two readings exist, show both. If something is unclear,
  stop and ask.
- **Simplest thing that meets the requirement.** No feature, abstraction or option that was not
  asked for. If 200 lines could be 50, rewrite.
- **Surgical changes.** Touch only what the task needs. Mention unrelated problems; do not fix
  them in passing.
- **Verify.** Turn the task into a check, then loop until the check passes.
- **When a tool rejects code, fix the code.** Never loosen a rule to make it pass.

UI code rules (enforced by `npm run check`): no `any`, no `!`, no inline `style`, no `fetch`
outside `src/data`, files at most 300 lines, functions at most 60, complexity at most 12, no dead
exports; layers one way, `app → features → shared / data`; a feature never imports another
feature (`docs/ui/README.md`).

Rust code rules (gates from M0): `#![forbid(unsafe_code)]`; deny `unwrap`, `expect`, `panic`
and indexing outside tests; deny float arithmetic outside tests and the analysis modules the
specification names (02: Greeks and IV, research statistics); time and new identifiers come only
from the injected clock and id source; files at most 500 lines of product code, functions at most
80, and what is longer today may only shrink (ADR-0059; `cargo xtask check` judges it from M1-114
on); `cargo xtask` is the one entry point.

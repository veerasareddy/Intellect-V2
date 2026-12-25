# Intellect V2 — Specification index

**Status:** **FROZEN 2026-12-23** by the owner's `DESIGN_FROZEN` (decision D-44) · **Owner:** Veera Sareddy
**Basis:** the freeze of 2026-11-14, changed by owner decisions D-40 and D-43 (ADR-0023 … ADR-0035).
**Now:** milestone M0 by its task list (`../proposals/2026-12-23-m0-task-list.md`), approved by the owner on 2026-12-23 (decision D-45).
**Open at the freeze:** CR-24, V1 trigger behaviours with no catalogue condition (ADR-0035).
**Freeze renewed on 2026-12-23 (decision D-47):** with ADR-0036, the M0 readings and the corrections of the independent reviews (decisions D-45 and D-46).
**Freeze renewed on 2026-12-24 (decision D-51):** with ADR-0037, the corrections after the comparison with V1 (decision D-50). Its section B lists accepted decisions whose text is not written yet; until a row's text is written and frozen, this text stands.
**Freeze renewed on 2026-12-24 (decision D-56):** with ADR-0038, one configuration version per save and values that wait to take effect (decision D-52), and ADR-0039, the readings of the M1b task list (decision D-48). Section B of ADR-0038 lists accepted decisions whose text is not written yet; until a row's text is written and frozen, this text stands.

**Changed since that freeze, freeze not yet renewed (decision D-50, 2026-12-24):** ADR-0040, ten of the eighteen accepted rows that ADR-0037 section B lists as due before the M1 task list. Its section A names every changed text; its section B names the eight rows still not written, four of which, the exit path, wait for a record of their own.

**Changed since that freeze, freeze not yet renewed (decisions D-46 and D-50, 2026-12-24):** ADR-0041, the exit path: the stop ladder and its rounds, rejected protective sells, the owner's takeover, the liquidation window and a journal commit that hangs. It writes the four rows named above and the findings RV-09, RV-10, RV-11 and RV-17. Its section A names every changed text, its section B the points beyond the accepted words. Four figures are open. Two independent reviews said no; their findings are corrected in the text, and the text corrected after the second has not been reviewed yet.

**Changed since that freeze, freeze not yet renewed (decision D-58, 2026-12-24):** ADR-0042, a draft: the stage a wealth plan has reached is an upper bound of a trade's size, under the risk settings. It also writes the rows CR-62 to CR-65 of the V1 comparison: when a week completes, the plan of a trade, and one book per plan and environment. Its section A names every changed text, its section B the readings where the record was silent. Until the owner renews the freeze with it, ADR-0024 and the frozen text stand, and no code or test relies on it. Three independent reads by a model that did not write it; the corrections of the third are in its own words.

A change to this specification needs a decision record, the owner's approval and a new freeze
(`../adr/README.md`). Writing a result into a cell or a licence row of 31 is not such a change:
it needs the strict review and the owner's merge (31 §2, §6).

## How to review

1. Read **01** first: the goal, the closed scope and every requirement. Every other file traces
   to its ids.
2. Read **04**, **06**, **30** and **16**. They decide whether the system can be safe: who owns
   what, who may approve a trade, and when the system must stop.
3. Read **09** with its worked example. If the numbers do not reconcile in your head, the design
   is wrong.
4. Read **32** and **33**: how a strategy earns the right to trade live.
5. Skim the remaining files for the behaviour you care about.
6. Check the open decisions in `../adr/README.md` §2.4 and the open rows in `../proposals/`.
7. Run `node scripts/check-spec.mjs`. It checks the traceability rules mechanically.

Reference requirement ids (`REQ-…`) and test ids (`T-…`) in comments, so each comment lands on
one rule.

## Documents

Files keep their numbers; the folder says the area. A citation such as "08 §Order" names the
file by number.

| # | Document | What it decides |
|---|---|---|
| | **product/** | |
| 01 | [Scope and requirements](product/01-scope-and-requirements.md) | Goal, closed scope, success criteria, every requirement with an id, the retired ids |
| 28 | [Pages and flows](product/28-pages-and-flows.md) | The ten screens, what each shows, the flows, the statistics |
| | **architecture/** | |
| 02 | [Technology stack](architecture/02-tech-stack.md) | Languages, libraries, what is deliberately not used |
| 03 | [Performance](architecture/03-performance.md) | The 35 ms handoff targets, load cases, how latency is measured |
| 04 | [Architecture](architecture/04-architecture.md) | One process, components, crates, threads, durability, repository layout, data directory |
| 05 | [Identities](architecture/05-identities.md) | Ids, number types, enums, reason codes |
| 06 | [Authority laws](architecture/06-authority-laws.md) | Who may write what, and how that is enforced |
| | **trading/** | |
| 07 | [Trade lifecycle](trading/07-trade-lifecycle.md) | End-to-end sequences: automated, manual, spread, Dry Run, restart |
| 08 | [State machines](trading/08-state-machines.md) | Every state machine, one test id per transition |
| 12 | [Rules and signals](trading/12-rules-and-signals.md) | The condition language, scanners, strike scanner, strategies, VOG, the Studio |
| 13 | [Protection](trading/13-protection.md) | The single-sell rule, shields, the stop ladder |
| 14 | [Spreads](trading/14-spreads.md) | Multi-leg plans, combos, spread exits |
| 16 | [Modes and safety states](trading/16-modes-and-safety-states.md) | Dry Run, environments, NORMAL / DEGRADED / HALTED, strategy live approval |
| 30 | [Risk authority](trading/30-risk-authority.md) | Proposal → approved intent → order, sizing, rails, the plan step, the risk budget |
| | **money/** | |
| 09 | [Ledger](money/09-ledger.md) | Double-entry ledger, FIFO lots, receipts, worked example |
| 15 | [Wealth tracker](money/15-wealth.md) | Five plans as a tracker and a projection; the stage capital, an upper bound of a trade's size |
| | **data/** | |
| 10 | [Storage](data/10-storage.md) | The journal, projections, schema, integrity, backups |
| 11 | [Market data](data/11-market-data.md) | Instrument registry, feeds, bars, indicators, history keeper, recorder |
| 31 | [Brokers and data](data/31-brokers-and-data.md) | What each broker and data source can do, with evidence per cell; data licences |
| | **interface/** | |
| 17 | [Alerts](interface/17-alerts.md) | Telegram and email catalogue, lanes, templates |
| 18 | [Config manifest](interface/18-config-manifest.md) | Every setting, its default, bounds and activation class |
| 19 | [UI contract](interface/19-ui-contract.md) | Every query, command and event between the UI and the engine |
| | **research/** | |
| 32 | [Methodology](research/32-methodology.md) | Hypothesis registry, splits, statistics, the evidence the owner sees |
| 33 | [Backtest and simulation](research/33-backtest.md) | One engine for backtest, replay and Dry Run; the one fill model |
| | **quality/** | |
| 17b | [V1 lessons](quality/17b-v1-lessons.md) | Every V1 incident → V2 rule → V2 test; V1 solutions kept on purpose; isolation from V1 |
| 20 | [Invariants](quality/20-invariants.md) | Runtime invariants and what each does when broken |
| 21 | [Security](quality/21-security.md) | Local trust model, secrets, re-authentication, signing |
| 25 | [Release](quality/25-release.md) | Installers, updates, backup and restore, Doctor |
| 26 | [Testing](quality/26-testing.md) | Test layers, oracles, scenario catalogue, conformance matrix |
| | **plan/** | |
| 27 | [Roadmap](plan/27-roadmap.md) | Milestones M0 … M7 and their gates |

Numbers 22, 23, 24 and 29 are retired: 22 and 23 are sections of 17b, 24 is
`../adr/README.md`, and 29 (the feature-parity register) is history at the git tag
`pre-rescope-2026-12-23`.

## Why V2 is built this way

Each row is a claim to be proven by the tests named beside it, not a promise.

| Choice | Why it matters | Proven by |
|---|---|---|
| **One evaluator.** The scanner, validation, preview, replay, backtest, Dry Run, paper and live all run the same rule code | A rule cannot mean one thing in a backtest and another in live trading | REQ-SIG-014, T-TEST-013, T-TEST-014 |
| **One risk authority.** A strategy proposes; only the RiskAuthority sizes and approves, on real capital | A plan can lower a size and never raise one, no plan target is an input, and no path reaches an order without approval | REQ-RSK-001, T-RSK-002 |
| **One writer.** One trading-core thread owns orders, fills, positions, protection and the ledger | V1's worst incidents came from several components writing the same state | REQ-A-001, T-A-001 |
| **Ledger first.** Every fill and fee is an immutable double-entry posting; positions, P&L and receipts are calculated from it | Accounting drift becomes impossible rather than detected afterwards | REQ-ACC-002, T-ACC-002 |
| **Protection as desired state.** The engine computes what must be protected and converges the broker to exactly one live protective sell | Never unprotected, never oversold | REQ-PRT-002, T-PRT-002 |
| **Durable before effect.** Nothing reaches a broker before its record is committed | A crash never leaves an order the engine cannot prove it sent | REQ-A-013, T-A-013 |
| **Stop when unsure.** NORMAL, DEGRADED, HALTED: unknown state blocks new exposure and keeps risk reduction | The system fails toward less exposure | REQ-SAF-001, T-SAF-001 |
| **Evidence before live.** A strategy version trades live only with registered evidence and the owner's approval | A backtest or a model cannot approve a strategy | REQ-RSH-006, T-RSH-006 |
| **Determinism.** The same ordered input gives the same output | Any incident becomes a replay test | REQ-A-012, T-A-012 |
| **Schema-driven config.** One manifest generates the engine struct, the UI form, validation and docs | No setting the code never reads | REQ-CFG-001, REQ-CFG-002 |

**Largest open risks.** IBKR from Rust through a community crate (D-06, milestone M1b). The
history available for expired options, which limits how far back any backtest can reach (31, 32
§2). Whether any strategy has an edge after costs: the system is complete even if none does.

## Conventions

- Requirement ids: `REQ-<GROUP>-<NNN>`, defined only in 01. A retired id is listed in 01 §4 and
  never reused.
- Test ids: `T-<AREA>-<NNN>`. A test id in this specification is a planned test that the build
  must create. It is reported as passed only after it ran. Requirement `REQ-X-nnn` is proven by
  test `T-X-nnn`; further tests named beside a rule are in addition. The id rules and their three
  exceptions are in 26 §4.
- Money is written as `$1,234.56`, prices as decimal strings. In the engine and in config, every
  time-of-day value names its zone and comes from the instrument's calendar (05).
- "Must not" rules are stated as SHALL NOT.
- Instrument order for fixtures, certification and display: **SPX, SPY, QQQ**; the VIX is
  analytics only.

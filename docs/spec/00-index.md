# Intellect V2 — Specification Index

**Status:** FROZEN — `DESIGN_FROZEN` typed by the owner on 2026-11-14 · **Owner:** Veera Sareddy
**Reviews applied:** first (B01–B08, H01–H10), second (R01–R14), third (items 1–9), fourth
(late-fill watch); every review item is folded into the specification.
**Next:** S0, the no-broker Rust harness (27). The UI in `ui/` runs on the V2 mock engine.
Changes need an ADR and a new freeze (A1 v3.1 §16.1).

## How to review

0. Read `../handoff/00-start-here.md` first if you are building the engine; the signed baseline is in `../baseline/`. Then **28-product-and-pages**: page map, ownership, flows, stats.
1. Read **01-goal-and-requirements** next. Every other document traces back to its IDs.
2. Read **04-architecture**, **06-single-authority-laws** and **08-state-machines**. These
   decide whether the system can be safe at all.
3. Read **09-accounting-ledger** with the worked example. If the numbers there do not
   reconcile in your head, the design is wrong.
4. Skim the domain documents (11–18) for the behaviour you care about.
5. Check **24-decisions**. These are the questions the owner still has to answer.
6. Run `node scripts/check-spec.mjs`. It verifies the traceability rules mechanically.

Mark comments inline or in a review file; reference requirement IDs (`REQ-…`) and test IDs
(`T-…`) so each comment lands on a specific rule.

## Documents

| # | Document | What it decides |
|---|---|---|
| 01 | [Goal and requirements](01-goal-and-requirements.md) | Goal, success criteria, every requirement with an ID |
| 02 | [Tech stack](02-tech-stack.md) | Languages, libraries, what is deliberately not used |
| 03 | [Latency](03-latency.md) | Internal µs budgets per stage, venue classes, measurement |
| 04 | [Architecture](04-architecture.md) | Process, crates, threads, durability, failure behaviour |
| 05 | [Canonical identities](05-canonical-identities.md) | IDs, number types, enums, reason codes |
| 06 | [Single-authority laws](06-single-authority-laws.md) | Who may write what, and how that is enforced |
| 07 | [Trade lifecycle](07-trade-lifecycle.md) | End-to-end sequences: automated, manual, spread, dry run, restart |
| 08 | [State machines](08-state-machines.md) | Every state machine with a test ID per transition |
| 09 | [Accounting and ledger](09-accounting-ledger.md) | Double-entry ledger, FIFO lots, receipts, worked example |
| 10 | [Database](10-database.md) | Journal format, DDL, integrity, retention, backups |
| 11 | [Market data](11-market-data.md) | Instrument registry, tick grid, feeds, bars, indicators |
| 12 | [Signals, OSS, VOG](12-signals-oss-vog.md) | Scanners, option strike scanner, strategies, VOG, sizer, risk rails; §9 the Scanner and Strategy Studio (ADR-0020) |
| 13 | [Protection and shields](13-protection-shields.md) | Single-sell invariant, Rapid/Day shields, stop ladder |
| 14 | [Spreads](14-spreads.md) | Multi-leg plans, combos, spread exits, Spread Desk separation, spread sizing |
| 15 | [Wealth](15-wealth.md) | Five plans, postings, sizing capital |
| 16 | [Dry Run and modes](16-dry-run-modes.md) | Dry Run semantics, environments, kill switch |
| 17 | [Alerts](17-alerts.md) | Telegram and email catalogue, lanes, templates |
| 17b | [V1 lessons](17b-v1-lessons.md) | Every V1 incident → V2 rule → V2 test |
| 18 | [Config manifest](18-config-manifest.md) | Every setting, its default, bounds and activation class |
| 19 | [API](19-api.md) | One endpoint, one responsibility; WebSocket topics |
| 20 | [Invariants](20-invariants.md) | Runtime invariants, tiers, review checklist |
| 21 | [Security](21-security.md) | Login, secrets, signing, fencing |
| 22 | [V1 gold register](22-gold-register.md) | V1 solutions kept on purpose |
| 23 | [V1 isolation](23-isolation.md) | How V2 avoids touching V1 |
| 24 | [Decisions](24-decisions.md) | Open decisions for the owner |
| 25 | [Install, update, release](25-install-update-release.md) | Installers, services, updates, content packs |
| 26 | [Testing](26-testing.md) | Test layers, scenario catalogue, certification order |
| 27 | [Phase 2 slices](27-phase-2-slices.md) | Build order after the UI is approved |
| 28 | [Product, pages and flows](28-product-and-pages.md) | V1 page set (ADR-0013), V2 additions A1–A17, spread separation, Scalper Grade targets, flows, actionable stats |
| 29 | [Feature parity register](29-parity-register.md) | All 144 A1 v3.1 baseline features → V2 location, owner module, slice, test, status |

Also: [`../adr/`](../adr/) (architecture decisions), [`../baseline/`](../baseline/) (A1 v3.1
baseline), [`../ui-rebuild/`](../ui-rebuild/) (the record of every UI page) and
[`../handoff/`](../handoff/) (start here when building the engine).

## Why V2 is built this way

These are the design choices that make V2 different from V1 and from typical retail
platforms. Each one is a claim to be proven by the tests named beside it, not a promise.

| Choice | Why it matters for 0DTE options | Proven by |
|---|---|---|
| **One writer per broker account, by construction.** Each account's orders, fills, positions, protection and ledger live on one thread that nothing else can mutate. | V1's worst incidents (27 stacked sells, SPG oversell, duplicate wealth) came from several components writing the same state. In V2 a second writer does not compile. | REQ-A-001, T-A-001 |
| **Ledger first.** Every fill and fee is an immutable double-entry posting; positions, P&L, receipts and wealth are calculated from it. Receipts are revised, never edited. Closure needs broker-zero evidence and no order that can still fill. | Accounting drift becomes impossible rather than detected after the fact. | REQ-ACC-002, T-ACC-002 |
| **Protection as desired state.** The engine computes how much must be protected and converges each broker to exactly one live protective sell, using only certified change methods; two sells able to fill the same quantity never exist at once. | The single-sell invariant holds across four brokers with different order semantics. | REQ-PRT-002, REQ-PRT-015, T-PRT-002 |
| **Option-chart-native signals.** OSS scans each strike's own bars; VOG re-checks the selected strike's chart before sizing; insufficient data rejects. | Most platforms signal on the underlying only; this checks the instrument actually being bought. | REQ-SIG-002, REQ-SIG-008 |
| **Determinism.** The same ordered input produces the same output. | Any incident becomes a replay test; shadow mode next to V1 is possible; restart recovery is provable. | REQ-A-012, T-A-012 |
| **Durable before fast, then fast.** No broker byte leaves before its journal record is on disk; the binding target is 35 ms p99.9 from signal to broker handoff with that flush included, and compute stages carry microsecond stretch targets. Broker legs are measured per venue and never claimed. | A crash can never leave an order the engine cannot prove it sent; speed is measured with durability, not without it. | REQ-A-013, REQ-PERF-001, REQ-PERF-007 |
| **Local first, broker independent.** Each customer runs their own engine with their own brokers, credentials in the OS keychain, signed updates that only apply when flat. | No shared infrastructure to fail; no database ever ships with other users' data. | REQ-G-001, REQ-SEC-004 |
| **Schema-driven config.** One manifest generates engine struct, UI form, validation and docs; CI proves every field is read. | V1 had settings the code never read and a 12,082-line config page. | REQ-CFG-001, REQ-CFG-002 |
| **Full-pipeline Dry Run in its own book.** Dry trades run the real pipeline, are auditable, and never touch real P&L or wealth. | Strategies can be proven without risk, and dry results are kept for analysis. | REQ-DRY-003, REQ-DRY-004 |

**Caveats.** These claims become true only when their tests pass. The largest technical
risks are IBKR in Rust (community `ibapi` crate, decision D-06) and broker-specific order
quirks. Shadow mode beside V1 (REQ-TEST-008) is the proof required before any live use.

## Conventions

- Requirement IDs: `REQ-<GROUP>-<NNN>`, defined only in 01.
- Test IDs: `T-<AREA>-<NNN>`. A test ID in this spec is a planned test that Phase 2 must create.
- Money is written as `$1,234.56`, prices as decimal strings, times in ET (`America/New_York`) unless another zone or UTC is marked. In the engine and config, every time-of-day value names its zone explicitly and is never inferred from an instrument (05 §3, REQ-GLB-004).
- "Must not" rules are stated as SHALL NOT.
- Instrument order for fixtures, certification and display: **SPX, SPY, ES, NQ, QQQ, IWM**.

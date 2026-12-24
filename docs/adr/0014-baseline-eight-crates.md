# ADR-0014 — Adopt the baseline eight crates

> **Amended by ADR-0025, ADR-0031 and ADR-0034 on 2026-12-23** (owner decision D-40): the eight crates stay; `desktop` hosts the engine, and what each crate holds is in spec 04 §3. Where the two differ, the later record wins.
> **Amended by ADR-0036 on 2026-12-23** (owner decision D-46): the backtest runner is part of `runtime`; `research` holds statistics, reports and the study workflow and depends on `core`, `market` and `storage` only. Where the two differ, the later record wins.

**Status:** Accepted (D-15 signed with `DESIGN_FROZEN`, 2026-11-14) · **Date:** 2026-11-14
**Supersedes:** the nine-crate table in spec 04 §3 (2026-11-12)

## Context
The A1 Master Architecture v3.1 §3 (in `docs/baseline/`) fixes exactly eight crates: `core`,
`market`, `trading`, `adapters`, `storage`, `research`, `api`, `runtime`, and forbids new crates
without an ADR. Our nine-crate design split trading into `signal` and `account`, split alerts
into `notify`, and had no home for research (backtest, simulation, reporting). The third review
accepted nine crates only with a full responsibility mapping. Mapping showed that the baseline
eight already cover everything, and add `research`, which nine did not.

## Decision
Use the baseline eight crates. Every V2 responsibility maps as follows:

| Our nine-crate design | Baseline crate :: module | Note |
|---|---|---|
| `core` | `core` | Unchanged: IDs, fixed-point types, ContractId, series registry types, calendars, reason registry, config schema |
| `market` | `market` | Unchanged: MarketHub, quote book, chains, bars with price basis, indicators, options intelligence |
| `signal` | `trading::signal` | Pure functions: scanners, OSS, lanes, VOG, sizer, target resolution |
| `account` | `trading::account` | AccountAuthority: OMS, protection, shields, ladder, ledger, closure, receipts, wealth postings, risk rails, Spread Desk |
| (part of `engine`) PortfolioGuard | `trading::portfolio_guard` | Global budget arbiter (04 §8) |
| `notify` (policy) | `trading::alert_policy` | Pure event → NotificationIntent decisions |
| `notify` (workers) | `runtime::alert_dispatch` | Lanes, retries, outbox draining |
| `notify` (providers) | `adapters::messaging` | Telegram, SMTP, SMS mock |
| `venue` | `adapters` | `ExecutionVenue` / `MarketFeed` traits, `ibkr`, `tastytrade`, `schwab`, `tradier`, `dxfeed`, `sim` |
| `store` | `storage` | Journal with `durable_seq`, projector, SQLite writers, migrations, backups, Parquet bar history |
| — (missing) | `research` | Backtest, replay, simulation, reporting, execution-quality analytics; reads storage, never writes trading state |
| `api` | `api` | Axum, WebSocket, owner session, read models |
| `engine` | `runtime` | Binary, wiring, supervisor, ModeController, ConfigAuthority, Doctor, updater, recovery |

Dependency direction (CI architecture test on `cargo metadata`, T-A-014):
`core` ← `market`, `trading`, `adapters`, `storage` ← `research`, `api` ← `runtime`.
`trading` never depends on `adapters`, `storage`, `api` or `runtime`; `research` never depends on
`trading::account` mutable types or `adapters`.

**Boundaries that the nine-crate split enforced by crates are now enforced inside `trading`:**
- `trading::signal` and `trading::alert_policy` are private modules exposing only pure functions
  over immutable snapshot types; a CI test parses `use` paths and fails if either imports
  `trading::account`, Tokio, I/O or any crate other than `core` and `market` snapshot types
  (T-A-006).
- `trading::account` state is private to the AccountAuthority struct (law L1); nothing outside the
  module holds a mutable reference.

## Consequences
- Matches the signed baseline; no crate deviation needs approval.
- The purity law L6 moves from a crate boundary to a module boundary plus a CI test, which is
  slightly weaker; the test is part of S0 and must exist before any `trading` code merges.

---
inclusion: always
---

# Intellect V2 — project context

## What this is
A local 0DTE options trading workstation with its own Rust execution engine (React UI, Rust
backend, one owner per install). Brokers and data feeds are adapters; Intellect owns every
trading decision, every order, protection and the ledger.

## Where things are
- `docs/spec/` — the frozen specification. Start at `00-index.md`. Requirements are in `01`
  (`REQ-…` IDs); state machines in `08`; ledger in `09`; protection in `13`; slices and gates
  in `27`; feature parity in `29`; decisions in `24`.
- `docs/adr/` — architecture decisions. `docs/baseline/` — the signed A1 v3.1 baseline.
- `ui/` — the finished V2 UI, built under strict gates (ADR-0018, `docs/ui-rebuild/`),
  on the in-browser mock engine (`ui/src/engine`, `ui/src/mock`). Run `./scripts/dev.sh` (port 5373).
- `docs/handoff/` — start here when building the engine: read order, rules, what is still a stand-in.
- Always-on notes: `engineering-discipline.md` (clean-code rules and sequence) and
  `architecture-broker-independence.md` (Intellect owns the logic; brokers are adapters).
- `crates/` — Rust workspace, created in S0: `core`, `market`, `trading`, `adapters`,
  `storage`, `research`, `api`, `runtime` (ADR-0014). No other crate without an ADR.

## Current gate
`DESIGN_FROZEN` was typed on 2026-11-14. The next allowed work is **S0**: the no-broker Rust
harness (workspace, `core` types, journal with `durable_seq`, dispatcher gate, SimBroker,
benchmarks). Not allowed until later gates: any adapter that can reach a broker, production
AccountAuthority / OMS / protection / ledger logic, order submission.

## Live safety rule (ADR-0015)
IBKR has paper and live accounts; Tastytrade, Schwab and Tradier are live only. On every engine
start with any live account linked, live Auto Dry Run is ON and the live manual route is SIM.
Going live is an explicit, re-authenticated owner command that does not survive a restart.

## Fidelity rule (ADR-0016)
A strategy runs exactly as configured and a selected wealth plan is tracked to the cent. Every
trade carries a ConfigReceipt; only recorded adjustments may change a configured value; every
plan-versus-execution difference is a PLAN_DEVIATION; each plan week has a balanced Plan
Statement. Promise fidelity and arithmetic, never profit.

## Option data rule (ADR-0017)
The OSS and VOG scan only COMPLETE contracts. A history keeper recomputes each contract's state
from stored bars on every restart, tops up ALL enabled instruments every 30 minutes, refills at
once on an instrument switch, and lets the market's certified data provider own the fill (DXFeed for the US in V2.0, ADR-0019). Unfillable contracts are named and
excluded, never invented.

## Working rules
- The spec is frozen. A change to authority, order semantics, identities, durability, events
  or crates needs an ADR and a new freeze. Do not redesign to make a task easier.
- Test first for engine work: write the failing test named in the spec, then the code.
- Never report a planned test as passed; label results PROVED_BY_TEST only after they ran.
- Before committing: `node scripts/check-spec.mjs`; in `ui/`: `npm run check` and `npm run test:e2e`.
- This project is independent of V1: never read from or write to a V1 folder, port, database
  or secret. No secrets in the repository; broker credentials live only in the OS keychain.
- Money, prices and quantities are fixed-point integers, never floats (REQ-A-016).
- Keep the repository tidy: generated output, bundles and caches stay git-ignored.

# Intellect V2

A local, installable 0DTE options trading workstation with its own Rust execution engine.
One owner per install. Intellect owns every trading decision; brokers (IBKR, Tastytrade,
Schwab, Tradier) and data feeds (DXFeed, IBKR) are replaceable adapters.

**Status:** design frozen (`DESIGN_FROZEN`, 2026-11-14). The UI runs on an in-browser mock
engine. No Rust engine, broker connection or network call exists yet. Next slice: **S0**, the
no-broker Rust harness.

## Run the UI

```bash
./scripts/dev.sh
```

Opens on <http://127.0.0.1:5373/login>. Sign in with any username and password (Paper).
Everything is simulated: the UI answers its own `/api` and `/ws` calls from the mock engine
and blocks every other request. Add `?scenario=TARGET_HIT` (or any scenario in
`ui/src/engine/scenarios.ts`) to the URL to change the market.

## Layout

| Path | What it is |
|---|---|
| `ui/` | The V2 UI (React + TypeScript + Vite) |
| `ui/src/engine/` | Deterministic V2 mock engine: market, AccountAuthority, ledger, protection, shields, wealth, alerts. Its rules follow the spec |
| `ui/src/mock/` | Adapter that answers the UI's `/api` and `/ws` calls from the mock engine; the written contract the Rust engine will implement |
| `ui/tests/e2e/` | Playwright browser tests |
| `docs/spec/` | The frozen specification — start at `00-index.md` |
| `docs/adr/` | Architecture decisions |
| `docs/baseline/` | A1 Master Architecture v3.1 and the Feature Parity v3.1 workbook (the signed baseline) |
| `docs/review/` | Gate 0 review packets and their diffs |
| `docs/archive/` | Superseded plans and the first UI prototype (history only) |
| `scripts/` | Spec checker, parity-register generator, dev server, review bundle |
| `.kiro/steering/` | Project context for Kiro |
| `crates/` | Rust workspace — created in S0 (eight crates, ADR-0014) |

## Commands

| Command | Does |
|---|---|
| `./scripts/dev.sh` | Start the UI |
| `cd ui && npm test` | Unit tests: mock engine and UI logic (Vitest) |
| `cd ui && npm run test:e2e` | Browser tests: every page, main actions, no network (Playwright) |
| `cd ui && npm run typecheck` | TypeScript strict check |
| `node scripts/check-spec.mjs` | Spec cross-reference checks (IDs, tests, endpoints, config fields) |
| `python3 scripts/gen-parity-register.py` | Rebuild `docs/spec/29-parity-register.md` from the baseline workbook |
| `./scripts/review-bundle.sh` | Clean review zip from the current commit (`review-bundles/`) |

Node 22 is required. `scripts/dev.sh` uses `.tools/node` when present (not committed).

## Rules

- This project is independent of V1. It reads nothing from, and writes nothing to, any V1
  installation, port, database or secret. Ports: UI 5373, future engine 8710.
- No trading code before its slice gate (`docs/spec/27-phase-2-slices.md`). S0 has no broker
  adapter that can reach a broker.
- Every rule in the spec has a planned test; a test is reported as passed only after it ran.

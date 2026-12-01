# Start here (handoff to the engine builders)

Written 2026-11-17. This repository holds **the V2 UI screens and the V2 specification, and nothing else**. The Rust engine does not exist yet.
The job after this handoff is to build it: Rust, Tokio, Axum and the other pieces in `docs/spec/02-tech-stack.md`, slice by slice from S0
(`docs/spec/27-phase-2-slices.md`). The owner directs; a second reviewer checks the plan and each slice.

## Read in this order

1. `README.md`, then `docs/spec/00-index.md` and `docs/spec/01-goal-and-requirements.md` (every `REQ-…` id).
2. `docs/spec/06-single-authority-laws.md`, `04-architecture.md`, `02-tech-stack.md`, `docs/adr/0014-baseline-eight-crates.md` (the crates; no other crate without an ADR).
3. `docs/spec/27-phase-2-slices.md` (S0 first), `26-testing.md` (the named tests), `24-decisions.md` (D-01 … D-37, every owner decision).
4. `docs/spec/19-api.md` (the contract the UI is written against), `18-config-manifest.md`, `05-canonical-identities.md`, `08-state-machines.md`, `09-accounting-ledger.md`.
5. `docs/ui-rebuild/PAGES.md` (what each page does and what was decided about it).
6. `docs/handoff/studio-runtime-and-delete.md` (the one big piece the owner deliberately left for the engine).

## Rules that do not bend

- The spec is frozen. A change to authority, order semantics, identities, durability, events or crates needs an ADR and a new freeze. Do not redesign to make a task easier.
- Intellect owns every trading decision; brokers and data feeds are adapters (`.kiro/steering/architecture-broker-independence.md`).
- Money, prices and quantities are fixed-point integers, never floats (REQ-A-016). Every money value carries a currency. Every time of day names its zone; never hard-code "ET" in engine logic.
- Live safety (ADR-0015): on every engine start with a live account linked, live Auto Dry Run is ON and the live manual route is SIM. Going live is an explicit, re-authenticated owner command that does not survive a restart.
- Keep the project folder to the project. Local tools live in `~/.intellect-v2-tools` and Rust build output (`target/`, often several gigabytes) must be git-ignored and may be pointed outside the folder with `CARGO_TARGET_DIR`. `./scripts/review-zip.sh` packs only the project (about 1.5 MB today) and is how it is sent for review.
- Test first. Report a result as passed only after it ran. A spec check passing is not runtime certification.
- Rust gates from S0: `forbid(unsafe_code)`, `clippy -D warnings`, no `unwrap`, `expect`, `panic`, indexing or float arithmetic in non-test code, `cargo deny`, a crate dependency architecture test, generated TypeScript types checked in CI, `cargo xtask` as the one entry point.

## What the UI is today

`ui/` is the finished V2 UI (React, TypeScript, Vite). It runs on an **in-browser mock engine** (`ui/src/engine`, `ui/src/mock`) that answers the UI's `/api` and `/ws` calls.
The mock engine plays the part of the Rust engine and follows the spec's rules, but it is a stand-in, not the engine: it restarts clean on a page reload,
its market is simulated (including volume), and a few things are deliberately not built (listed in section "Not real yet").
Run it with `./scripts/dev.sh` (port 5373). Gates: `node scripts/check-spec.mjs`; in `ui/`: `npm run check` and `npm run test:e2e`.

## The contract still has to be reconciled (do this at the S0 contract freeze)

Two requirements are not met by the UI as built and belong to this task: REQ-MOCK-004 (the mock speaks the `/v1/live` topic, seq, snapshot and delta envelope; today the UI polls REST and opens two V1-style sockets) and the `IntellectClient` shape of REQ-MOCK-002 (realised as `ui/src/data`, with `mock` and `live` only).

The UI's data layer (`ui/src/data/*.ts`) calls **V1-shaped paths under `/api/...`**. `docs/spec/19-api.md` defines **`/v1/...`**.
Of the 54 distinct paths the UI calls, these have no counterpart in spec 19 under the same name, and need a mapping, a spec row or a removal:

`/api/analytics`, `/api/auth/login`, `/api/auth/tws-status`, `/api/config/instruments`, `/api/config/meta`, `/api/connections` (and `/{id}`, `/brokers/{id}`),
`/api/flow/{symbol}`, `/api/health/full`, `/api/health/pipeline`, `/api/manual/bars`, `/api/settings` (and `/alerts`, `/alerts/preview`, `/alerts/test`, `/apply`, `/export`, `/history`, `/import`, `/restore`, `/validate`),
`/api/signals/tape`, `/api/spreads/orders/{id}`, `/api/system/app-version`, `/api/system/dry-run`, `/api/system/kill-switch`, `/api/system/stop`, `/api/wealth/reset-preview`, `/api/wealth/verify`.

Suggested path: generate the TypeScript client and types from spec 19 (the plan already says generated types replace the hand-written ones, F03), switch `ui/src/data` to it,
and move the mock behind the same client. Shapes the UI relies on that were added late are already written into spec 19: Studio preview and apply, strikes, market context, bar origins, decision `instrument` and `contract_id` (D-37).

## Not real yet (stand-ins to replace, not to copy)

- Everything in `ui/src/engine` and `ui/src/mock` is the stand-in. The real engine reads no mock fixture.
- The Studio runtime and delete flow: `docs/handoff/studio-runtime-and-delete.md`.
- Simulated volume, simulated option history for earlier sessions, bars only from 1m to 15m (30m, 1h, 1d and the trend decision are not built), the Preview open-trade limit.
- Open interest and volume on the Options page are simulated; IV rank is unknown until history exists.
- Telegram pairing, email verification, the OS keychain and the signed settings bundle are mock or not built (REQ-CFG-007).
- Not built in the UI: the live event feed and alert inbox (REQ-UI-013) and the Diagnostics drawer (REQ-UI-014) on the Dashboard; the engine-link-lost banner (A2), the order trace (A8) and the scenario player (A13).

## Page status at handoff

Owner-approved: Login, Dashboard (frozen), Spreads. Built and shown to the owner, sign-off recorded in conversation only for the pieces named in `docs/ui-rebuild/PAGES.md`:
Trade Story (four tabs, D-37), Portfolio, Positions, Wealth, Analytics, Manual, Config (with the Studio), Options. Each row of `PAGES.md` is the record of what was decided and what remains.

## Cleanup (done 2026-12-01, on the owner's instruction)

The repository holds only the V2 UI and the V2 specification. Removed: the frozen V1 clone, the review bundles, the archive (superseded plans and the first UI prototype),
the gate review packets, the scripts that ran the V1 reference and built review bundles, and the V1-shaped routes, streams, helpers and fixtures of the mock engine (47 of its 68 routes and 9 of its 11 streams were
called by nothing in the V2 UI). Every reference to them in the README, the steering notes, the ADR, the spec and the UI docs was rewritten; the one table the spec needed from a review packet
is now inline in `docs/spec/28` §1. Files that were tracked stay in git history.

Kept: `ui/`, `docs/spec/`, `docs/adr/`, `docs/baseline/` (the signed A1 v3.1 baseline that the spec cites, and its parity workbook), `docs/ui-rebuild/`, `docs/handoff/`,
`scripts/` (`check-spec.mjs`, `gen-manifest.mjs`, `gen-parity-register.py`, `xlsx2csv.py`, `dev.sh`), `.kiro/steering/`, `.github/`.
`crates/` is created in S0.

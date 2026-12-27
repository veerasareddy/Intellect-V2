# Intellect V2

A compact, installable 0DTE options trading workstation for one owner. A Rust engine inside a
Tauri 2 desktop app, with a React and TypeScript UI. Intellect owns every trading decision; the
two brokers (IBKR through IB Gateway, and tastytrade) only transport orders and report events.
Instruments: SPX, SPY and QQQ are traded; the VIX is read for context and never traded.

**Status (2026-12-24):** the specification is frozen at the final scope (ADR-0023 … ADR-0035).
The owner approved the task list of the first milestone on 2026-12-23
(`docs/proposals/2026-12-23-m0-task-list.md`). Independent reviews followed; their corrections
are in ADR-0036, and the owner renewed the freeze with it. A comparison with V1 followed; its
corrections are in ADR-0037, and the owner renewed the freeze again on 2026-12-24, and four
times more that day, with ADR-0038 and ADR-0039, with ADR-0040 to ADR-0043, with ADR-0044 to
ADR-0047 and with ADR-0048, on 2026-12-25 with ADR-0049, ADR-0050, ADR-0051, ADR-0052, ADR-0053, ADR-0054 and ADR-0055, on 2026-12-26 with ADR-0056, and on 2026-12-27 with ADR-0057 and ADR-0058. The UI, the specification, the Rust workspace, the desktop app and its unsigned installers for three systems
exist. The engine keeps a journal and serves one setting, "Backups kept"; every other screen runs on
simulated data. There is no trading logic, no broker connection and no network call yet. Milestone
**M0**, an installable shell with CI on three operating systems, is done (its report is
`docs/proposals/2026-12-24-m0-exit-report.md`). Now: **M1**, the vertical slice on replay
(`docs/spec/plan/27-roadmap.md`; its tasks are in `docs/proposals/2026-12-24-m1-task-list.md`).

Nothing here promises profit. No strategy trades live without evidence and the owner's approval.

## Run the UI

```bash
./scripts/dev.sh
```

Opens on <http://127.0.0.1:5373/login>. Sign in with any username and password. Everything is
simulated by a frozen in-browser mock that the Rust simulator will replace (ADR-0028). Add
`?scenario=TARGET_HIT` (or any name in `ui/src/engine/scenarios.ts`) to the URL to change the
market.

## Layout

| Path | What it is |
|---|---|
| `CLAUDE.md` | The rules for every agent and session: scope, ownership, change checklist |
| `docs/` | Everything written: start at `docs/README.md` |
| `docs/spec/` | The specification, grouped by area; `00-index.md` is its map |
| `docs/adr/` | Decision records and the owner decision register |
| `docs/proposals/` | Change registers and milestone task lists waiting for the owner |
| `docs/ui/` | The record of every screen and its contract map |
| `ui/` | The approved UI (React, TypeScript, Vite). `ui/tests/` holds the Playwright browser tests |
| `scripts/` | Spec checker, dev server, review bundle, and the frozen mock's manifest generator |
| `.github/workflows/` | CI |
| `.kiro/steering/` | Two files: one includes `CLAUDE.md`, one includes specs 05 and 06 for work under `crates/` |
| `crates/` | The Rust engine: `core`, `storage`, `api` and `runtime`; `market`, `trading`, `adapters` and `research` are still empty |
| `desktop/` | The Tauri 2 app that hosts the engine |
| `xtask/` | The one build and check entry point (`cargo xtask`) |
| `testdata/` | The measurement of the commit time (`perf/`). Golden vectors and small recorded sessions follow |

Created by later milestones (the full tree is in spec 04 §9):

| Path | What it will be |
|---|---|
| `content/` | Data files shipped with the app: calendars, fee schedules, templates, wealth plans |
| `research/` | The hypothesis registry, data-set register and study reports |

The owner's data (database, recordings, backups, logs) lives in the operating system's app-data
folder and never in this repository.

## Commands

| Command | Does |
|---|---|
| `./scripts/dev.sh` | Start the UI (port 5373) |
| `node scripts/check-spec.mjs` | Spec checks: ids, tests, operations, config fields, scope |
| `cd ui && npm run check` | Typecheck, lint, dead-code check and unit tests |
| `cd ui && npm run test:e2e` | Browser tests: every page, main actions, no network |
| `cargo xtask check` | Every check of the Rust code, with the spec check and the contract check |
| `cargo xtask mutants` | Turn each comparison of the evaluator and the exit rules around; a test has to fail |
| `cargo xtask release` | Build the installers of this system into `target/installers/` |
| `cargo xtask smoke <installer>` | Install it, test the app in a real window, remove it |
| `./scripts/review-zip.sh` | Pack the project, and only the project, into one zip for review |

A smoke test removes what it has made, also after Ctrl-C. One that was killed (`kill -9`, or the
computer went off) could not. End its app, and then remove:

- on macOS its disk image: `hdiutil detach <folder>/unpacked`, if it is still attached;
- on Linux the package, if it tested the `.deb`: `sudo dpkg --purge intellect-v2`;
- on Windows "Intellect V2" in the list of installed apps;
- on each of them its folder `intellect-smoke-<number>`, which is in the temporary folder.

Node 22 is required. `scripts/dev.sh` uses a private Node 22 in `~/.intellect-v2-tools/node`
(outside this folder; set `INTELLECT_TOOLS` to move it) when present, otherwise the Node 22 on
your PATH. Rust work needs `rustup`, `cargo-deny` and `tauri-cli`; the
mutation run needs `cargo-mutants`.

## Rules

The full list is in `CLAUDE.md`. The three that matter most to a visitor:

- This project is independent of V1. It reads nothing from, and writes nothing to, any V1
  installation, port, database or secret.
- No trading code before its milestone gate, and a change to the specification needs a decision
  record and the owner's approval.
- A test is reported as passed only after it ran.

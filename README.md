# Intellect V2

A compact, installable 0DTE options trading workstation for one owner. A Rust engine inside a
Tauri 2 desktop app, with a React and TypeScript UI. Intellect owns every trading decision; the
two brokers (IBKR through IB Gateway, and tastytrade) only transport orders and report events.
Instruments: SPX, SPY and QQQ are traded; the VIX is read for context and never traded.

**Status (2026-12-27):** milestone M0, an installable app checked on three operating systems, is
done. The active milestone is **M1**, the whole way of a trade on recorded and invented days
(`docs/proposals/2026-12-24-m1-task-list.md`). The engine plays an invented day: it finds signals, sizes,
buys, protects, sells and keeps the books. Sign-in, Config with the Studio, Options, Trade Story, the
chart and the chain of Manual and the top bar are on the engine; the other pages still show examples. **No
broker is connected, and no order can leave this computer.** The specification is frozen; `CLAUDE.md` §2
names the records of the freeze (`docs/adr/README.md`).

Nothing here promises profit. No strategy trades live without evidence and the owner's approval.

## Set up a computer, and start

The same on macOS, Ubuntu or Debian, and Windows. On Windows, type it into Git Bash, which comes with
[Git](https://git-scm.com).

```bash
git clone https://github.com/veerasareddy/Intellect-V2.git
cd Intellect-V2
./scripts/setup.sh
./scripts/app.sh
```

`setup.sh` installs what is missing: the packages of the system, Node 22, Rust, and the tools of the
checks. It can run again at any time. `app.sh` builds the app from this folder and starts it with the
engine, and with data of its own. The first time each takes some minutes. The first start asks for a new
password; "Sample day" plays an invented day.

The pages alone, in a browser, with examples only: `./scripts/dev.sh`, then
<http://127.0.0.1:5373/login>; any password will do. Everything there comes from a frozen in-browser
mock that the engine replaces page by page (ADR-0028). Add `?scenario=TARGET_HIT` (or any name in
`ui/src/engine/scenarios.ts`) to the address to change the market.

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
| `crates/` | The Rust engine: `core`, `market`, `trading`, `adapters`, `storage`, `research`, `api` and `runtime` |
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
| `./scripts/setup.sh` | Install what is missing to build, start and check |
| `./scripts/app.sh` | Build the app from this folder and start it |
| `./scripts/dev.sh` | Start the pages alone in a browser (port 5373) |
| `node scripts/check-spec.mjs` | Spec checks: ids, tests, operations, config fields, scope |
| `cd ui && npm run check` | Typecheck, lint, dead-code check and unit tests |
| `cd ui && npm run test:e2e` | Browser tests: every page, main actions, no network |
| `cargo xtask check` | Every check of the Rust code, with the spec check and the contract check |
| `cargo xtask mutants` | Turn each comparison of the evaluator and the exit rules around; a test has to fail |
| `cargo xtask release` | Build the installers of this system into `target/installers/`. On Linux, first the step "tools of the .AppImage" of the workflow |
| `cargo xtask smoke <installer>` | Install it, test the app in a real window, remove it |
| `./scripts/review-zip.sh` | Pack the project, and only the project, into one zip for review |

A smoke test removes what it has made, also after Ctrl-C. One that was killed (`kill -9`, or the
computer went off) could not. End its app, and then remove:

- on macOS its disk image: `hdiutil detach <folder>/unpacked`, if it is still attached;
- on Linux the package, if it tested the `.deb`: `sudo dpkg --purge intellect-v2`;
- on Windows "Intellect V2" in the list of installed apps;
- on each of them its folder `intellect-smoke-<number>`, which is in the temporary folder.

The scripts find Node 22 in `~/.intellect-v2-tools/node`, outside this folder (`INTELLECT_TOOLS`
moves it), or on your PATH. For the other commands, `setup.sh` prints the line that sets the PATH. Only
the mutation run needs one tool more, `cargo-mutants`.

## Rules

The full list is in `CLAUDE.md`. The three that matter most to a visitor:

- This project is independent of V1. It reads nothing from, and writes nothing to, any V1
  installation, port, database or secret.
- No trading code before its milestone gate, and a change to the specification needs a decision
  record and the owner's approval.
- A test is reported as passed only after it ran.

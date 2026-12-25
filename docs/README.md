# Documents

Everything written about Intellect V2 is here. One fact lives in one place; other files point to
it (ADR-0034).

## Map

```
docs/
├── README.md        this file
├── spec/            what the system must do, and how it is built
│   ├── 00-index.md  the map of the specification and its status
│   ├── product/     scope, requirements, screens and flows
│   ├── architecture/ stack, performance, components, identities, authority laws
│   ├── trading/     trade lifecycle, state machines, rules, protection, spreads, modes, risk
│   ├── money/       ledger, wealth tracker
│   ├── data/        storage, market data, brokers and data capability
│   ├── interface/   alerts, config manifest, the UI contract
│   ├── research/    methodology, backtest and simulation
│   ├── quality/     V1 lessons, invariants, security, release, testing
│   └── plan/        roadmap
├── adr/             decision records; README.md is the index and the owner decision register
├── proposals/       change registers and milestone task lists waiting for the owner
└── ui/              the record of every screen, and the map from screens to contract operations
```

Spec files keep their numbers so a citation such as "08 §Order" stays valid when a file moves.

## Read in this order

| If you are | Read |
|---|---|
| The owner, reviewing | `spec/00-index.md`, then `spec/product/01`, `adr/README.md` and the open proposal in `proposals/` |
| Building the engine | Root `CLAUDE.md`; `spec/product/01`; `spec/architecture/04` and `06`; `spec/trading/30`, `16`, `08`; `spec/money/09`; `spec/interface/19`; `spec/quality/26`; then the approved task list of the current milestone |
| Building the UI | Root `CLAUDE.md`; `ui/README.md`, `ui/PAGES.md`, `ui/CONTRACT-MAP.md`; `spec/interface/19`; `spec/product/28` |
| Planning research | `spec/research/32` and `33`; `spec/trading/12`; `spec/data/31` |

## What is real today (2026-12-24)

- The UI in `ui/` is built and reviewed screen by screen (`ui/PAGES.md` records each decision).
- It runs on an in-browser TypeScript mock (`ui/src/engine`, `ui/src/mock`). Two things use the Rust
  engine instead, inside the app only: the field "Backups kept" and the version check at the start.
  The mock is a
  stand-in: it restarts clean on a reload, its market and volume are simulated, and it is not
  driven by the Studio registry. It is frozen and is deleted screen by screen as the Rust
  simulator takes over (ADR-0028). The real engine reads no mock fixture and copies no mock code.
- Every other call of the UI goes to a path under `/api/…` that the mock answers. These become the typed operations of
  `spec/interface/19`; the mapping of every call is in `ui/CONTRACT-MAP.md`.
- Not built in the UI yet: the live event feed and alert inbox, the Diagnostics drawer, the
  engine-link banner, the order trace, the session player, the live-approval screen
  (`ui/PAGES.md` lists them).
- The Rust engine holds the journal, the configuration and the contract of M0, and the desktop app
  hosts it. `market`, `trading`, `adapters` and `research` are empty: there is no trading logic and no
  broker connection, and the login page is still the mock's. Installers are built for three systems
  and are not signed.
- Telegram pairing, email verification and the OS keychain are mock only.

## History

The state before the 2026-12-23 rescope is kept in git at the tag `pre-rescope-2026-12-23`: the
A1 v3.1 baseline, the feature-parity register (spec 29), the handoff notes and the five steering
files. They are not working documents any more.

## Rules for these documents

- Requirements (`REQ-…`) are defined only in `spec/product/01`; every one has a test id in
  `spec/quality/26` or beside its rule. Retired ids are listed in 01 §4 and never reused.
- A change to the specification needs a decision record in `adr/`, the owner's approval and a
  new freeze. Proposals wait in `proposals/` until then. Writing a result into a cell or a
  licence row of 31 is not such a change: it needs the strict review and the owner's merge
  (31 §2, §6).
- `node scripts/check-spec.mjs` checks ids, tests, operations, config fields and the closed
  scope. A passing check proves the documents are consistent, not that the system works.
- Write for a reader who has no other context: short sentences, plain words, one table instead
  of three paragraphs, a worked example where numbers are involved.

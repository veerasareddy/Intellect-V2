# 02 — Technology stack

Every choice below has one rule attached. A pull request that breaks a rule fails CI or
review. Versions are pinned in `rust-toolchain.toml`, `Cargo.lock`, `package-lock.json`.
A new dependency needs an ADR (ADR-0034).

## Engine

| Layer | Choice | Rule | Why |
|---|---|---|---|
| Language | Rust stable, edition 2024, pinned toolchain | `unsafe` is forbidden in the workspace (`#![forbid(unsafe_code)]`); `clippy -D warnings` | Memory safety without a garbage collector; the borrow checker enforces the single-writer design (REQ-A-001, REQ-G-007) |
| Trading core | Plain OS threads and bounded channels from the standard library | One trading-core thread owns every account's state (ADR-0031); time and new identifiers come from injected sources, never from the system clock or a random generator inside the logic (REQ-A-012, 04 §4) | Simple to reason about, deterministic, replayable |
| Edge I/O | Tokio | Bounded channels only; no blocking call inside async code; no Tokio type in `trading` | Mature async runtime for sockets and HTTP |
| UI bridge | Tauri 2 commands and events, in `desktop` | Handlers are thin: validate → send one typed message to one owner → return (REQ-API-002). No listening socket (REQ-SEC-002) | One process, one contract (ADR-0025) |
| Contract | `serde` types in `api`, sent as JSON with `serde_json`; `ts-rs` generates TypeScript | CI fails when generated UI types differ from committed ones (REQ-API-008) | One source of truth for UI and engine |
| Identifiers and hashes | `uuid` (version 7 only), `sha2` | Every identifier the engine creates comes from the injected id source (05 §1): random in production, seeded in replay, backtest and tests. Security randomness comes from the operating system and is never seeded | The same input gives the same journal bytes (33 §1) |
| Numbers | `Px` = i64 micro-dollars, `Qty` = i64, `Money` = i128 micro-dollars with its currency | No floats in price, quantity or money (REQ-A-016). Float arithmetic is denied by lint in every crate and allowed only in tests and in the analysis modules this specification names: Greeks and IV (05 §2) and research statistics. Indicators are not among them: they are whole numbers with one rule of rounding (11 §5a) | V1 lost 2.40 → 2.35 to float rounding |
| Journal and projections | SQLite via `rusqlite` (bundled), WAL mode, `synchronous=FULL` (`fullfsync` on macOS); one append-only `journal` table and its projections in one file. Journal payloads are encoded with `postcard` and framed with `crc32c` (10 §2); the JSON columns of the tables are written with `serde_json` (ADR-0054) | The only source of truth; one writer thread; every venue mutation waits for its commit (REQ-A-007, REQ-A-008, REQ-A-013, ADR-0031) | A proven durable store instead of a hand-written log |
| Bar cache, recordings | SQLite files (`market.db`, one file per recorded session and instrument) | One writer; refillable or append-only; never on the trading path | Same dependency, queryable |
| Migrations | `rusqlite_migration` | Forward only; backup first (REQ-REL-012) | |
| Free disk space | `fs4`, without its default features (ADR-0058) | Only the function `available_space`, and only in one module of `storage`; the architecture test refuses it in every other crate and module | One safe call on macOS, Windows and Linux. The standard library has none, and `rustix`, already in the build, does not cover Windows |
| IBKR | `ibapi` crate (TWS API through IB Gateway) | Spike first (D-06); fallback is a small owned TWS socket client | No official Rust SDK exists |
| tastytrade | `reqwest` + `rustls`; `tokio-tungstenite` for the account and DXLink streams | One serialized token store; a refresh is never run twice at once | V1 lesson: concurrent refreshes invalidated the token |
| Simulator | `adapters::sim` (SimBroker, the one fill model), `adapters::replay` (recorded data as a feed) | The only fill model; used by backtest, replay, Dry Run and simulated manual orders (REQ-RSH-001) | One engine for research and trading |
| Alerts | Telegram Bot API over `reqwest`; SMTP via `lettre` | Never on the trading path (REQ-ALR-003) | |
| Time | `jiff` with the table of time zones that is built into it (feature `tzdb-bundle-always`, without its default features), calendar data files, monotonic clock | All timestamps i64 nanoseconds; session dates in the calendar's named zone (REQ-A-032). The computer's own table of zones is never read, so a session is the same on every system (ADR-0050) | |
| Observability | `tracing` with `tracing-subscriber`, `hdrhistogram`; figures shown in the Dashboard Diagnostics drawer | Every pipeline stage stamped (REQ-PERF-005). No metrics endpoint, no telemetry (REQ-SEC-007) | |
| Secrets | OS keychain via `keyring` | Never in a file, log or database (REQ-SEC-003) | |
| Password hash | `argon2` (RustCrypto), without its default features | Only for the owner's password and recovery code, with the parameters of 21 §1 (REQ-SEC-001) | Argon2id from the family of `sha2`, not written by us (ADR-0045) |
| Security randomness | `getrandom` | Only for salts, codes and keys; never seeded, and never inside the logic | The operating system's own source; already in the build through `uuid` (ADR-0045) |
| Shipped data files | `toml`, reading only | Only for the files of `content/` and the data registry of 32 §2; a price or an amount never passes through a float (REQ-A-016) | A person can read and review them; already in `Cargo.lock` through Tauri (ADR-0045) |
| Desktop | Tauri 2; the engine is linked into the app | Closing the window hides it and never stops the engine (REQ-REL-004) | Small installer, native webview, no service |
| Updates | Tauri updater with an ed25519-signed manifest; one channel | Owner-started; applied only in a safe window; rolled back on a failed health check (REQ-REL-002, REQ-REL-003) | |
| Build | `cargo xtask` (check, test, bench, spec-check, release, rebuild-projections). Tools that are run and never linked: `tauri-cli`, `cargo-deny` | Single entry point. `xtask` depends on no workspace crate | |

Third-party code compiled into the binary that is not Rust: SQLite (C, bundled by `rusqlite`) and
the operating system's webview used by Tauri. The project writes no C, C++, Python or Zig
(REQ-G-007).

## UI

Written to match the UI as built and approved (2026-12-01). The data layer changes when each
screen moves to the generated contract (ADR-0028); the screens themselves stay.

| Layer | Choice | Rule |
|---|---|---|
| Framework | React 19, TypeScript 5 strict | `strict`, `noUncheckedIndexedAccess` on; no `any`, no non-null `!` (lint) |
| Build | Vite 8, Node 22 LTS | Dev server on port 5373 with `strictPort` (never 5173, V1's port) |
| Live data | Today: one small polling hook (`useFeed`) per screen feed. Target: event topics from the engine, snapshot then deltas, no polling (REQ-API-004) | A screen never keeps its own copy of engine state; it shows what the engine last said. If a store is needed for streamed topics, Zustand is the approved choice and is added with the first streamed screen, not before |
| Charts | Hand-drawn SVG candles, lines and Moxy in `src/shared/chart`, one component for Manual, the Strike chart and the trade study | When ticks stream, move the drawing to canvas behind the same component; no page changes |
| Forms | The Config forms are generated from the config manifest (18); the Studio's condition builder is generated from the rule catalogue | No hand-written config forms (REQ-CFG-001) |
| Validation | `zod` at the data boundary: every response is checked against a schema before a screen sees it | A bad reply is a visible error, never a silent default; a missing value shows as "—", never zero |
| Data access | Typed functions in `src/data/*` over the generated contract in `src/contract/`; the bridge is called through `@tauri-apps/api` | Pages never call the bridge directly; lint enforces it. No rule, sizing, ledger, protection or fill logic under `ui/` (REQ-UI-056) |
| Styling | CSS Modules and design tokens (`theme/tokens.css`); data-driven values reach CSS through one hook, never inline `style` | No inline `style`; files at most 300 lines, functions at most 60, complexity at most 12 |
| Fonts | Bundled locally (`@fontsource`) | No network request of any kind (REQ-UI-043) |

The in-browser TypeScript mock in `ui/src/engine` and `ui/src/mock` is frozen and is deleted
screen by screen as the Rust simulator takes over (ADR-0028).

## Testing

| Area | Tools |
|---|---|
| Engine | `cargo test`, `proptest`, `insta` snapshots, `criterion` benchmarks, the replay harness, `cargo-mutants` on the evaluator and exit rules (ADR-0026) |
| UI | Vitest, fast-check, Playwright on recorded contract fixtures (REQ-UI-057); knip for dead code; axe-core for accessibility |
| Size of the Rust code (ADR-0059) | A step of `cargo xtask check`, without a new crate: a file at most 500 lines of product code, a function at most 80. Tests, comments, empty lines and generated files do not count. One list in `xtask` holds what is longer; it only shrinks |
| CI | GitHub Actions on macOS arm64, Windows x64 and Linux x64: spec check, UI checks, Rust checks, installer build and smoke test (REQ-REL-015) |

## Deliberately not used

| Not used | Reason |
|---|---|
| Python, C++, Zig | Owner decision (REQ-G-007) |
| An OS service, a local HTTP server, a WebSocket | One process and one typed bridge are enough for one owner (ADR-0025) |
| Docker | A desktop app must install like a desktop app |
| Redis, Kafka, message brokers, microservices | One process owns all state |
| A hand-written durable log, memory mapping, lock-free structures, core pinning | Not before a measurement shows a miss (ADR-0031) |
| Parquet and Arrow | SQLite files are enough for the bar cache and the recordings; revisit on a measured need |
| ORM | Hides the SQL that the single-writer and append-only rules depend on |
| Floats for money | Rounding errors (17b L-14) |

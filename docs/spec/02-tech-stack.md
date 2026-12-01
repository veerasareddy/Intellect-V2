# 02 — Technology Stack

Every choice below has one rule attached. A pull request that breaks a rule fails CI or
review. Versions are pinned in `rust-toolchain.toml`, `Cargo.lock`, `package-lock.json`.

## Engine (Phase 2)

| Layer | Choice | Rule | Why |
|---|---|---|---|
| Language | Rust stable, edition 2024, pinned toolchain | No `unsafe` outside an approved list (journal mmap, SPSC ring); `clippy -D warnings` | No garbage collector pauses, no interpreter lock; the borrow checker enforces the single-writer design (REQ-A-001) |
| Hot core | Plain OS threads pinned to cores; lock-free SPSC rings (`rtrb`); preallocated state | No async, no heap allocation, no locks, no system calls except the venue socket write (REQ-PERF-008) | Predictable microsecond latency |
| Edge I/O | Tokio | Bounded channels only; no blocking call inside async code | Mature async runtime for sockets, HTTP, storage |
| API | Axum: REST commands and queries, one WebSocket `/v1/live` | Handlers are thin: authenticate → validate → send one typed message to one owner → return (REQ-API-002) | Small, typed, fast |
| Contract | `serde` types; `ts-rs` generates TypeScript | CI fails when generated UI types differ from committed ones (REQ-API-008) | One source of truth for UI and engine |
| Numbers | `Px` = i64 micro-dollars, `Qty` = i64, `Money` = i128 micro-dollars | No floats in price, quantity or money (REQ-A-016) | V1 lost 2.40 → 2.35 to float rounding |
| Journal | Custom append-only segment log: length-prefixed records with CRC32C, memory-mapped, demand-driven durable flush that gates every venue mutation (ADR-0011) | The only source of truth (REQ-A-007) | Microsecond appends, provable recovery |
| Databases | SQLite via `rusqlite` (bundled), WAL mode | One writer thread per file (REQ-A-008); no ORM | Embedded, zero admin, fast reads |
| Migrations | `rusqlite_migration` | Forward only; backup first (REQ-REL-012) | |
| IBKR | `ibapi` crate (TWS API) | Spike first in Phase 2 S0; fallback is a small owned TWS socket client (D-06) | No official Rust SDK exists |
| Tastytrade + DXFeed | `reqwest` + `rustls`; `tokio-tungstenite` for DXLink | Single-use refresh token exchanged under one serialized token store | V1 lesson: concurrent refreshes invalidated the token |
| Schwab, Tradier | REST + their streamers | Same `ExecutionVenue` and `MarketFeed` traits | |
| Future venues | FIX engine adapter; native CME iLink 3 and Cboe BOE; OPRA / CME MDP feeds | Interfaces specified now (ADR-0006), adapters built later | Direct market access path |
| Alerts | Telegram Bot API over `reqwest`; SMTP via `lettre` | Never on the trading path (REQ-ALR-003) | |
| Time | `chrono`, `chrono-tz`, exchange calendar module, monotonic clock | All timestamps i64 nanoseconds; session dates in exchange time zone | |
| Observability | `tracing`, Prometheus `/metrics`, `hdrhistogram` | Every pipeline stage stamped (REQ-PERF-005) | |
| Secrets | OS keychain via `keyring` | Never in a file, log or database (REQ-SEC-003) | |
| Desktop | Tauri 2 shell; engine registered as an OS service | Closing the window never stops protection (REQ-REL-004) | Small installer, native webview |
| Updates | Tauri updater with ed25519-signed manifest; stable, beta, nightly | Apply only in a safe window; roll back on failed health check (REQ-REL-003) | |
| Build | `cargo xtask` (dev, test, bench, spec-check, release, rebuild-projections) | Single entry point | |

## UI
Written to match the UI as built and approved (2026-12-01). The first version of this table named libraries that were not used; this one names what is in `ui/package.json`.
| Layer | Choice | Rule |
|---|---|---|
| Framework | React 19, TypeScript 5 strict | `strict`, `noUncheckedIndexedAccess` on; no `any`, no non-null `!` (lint) |
| Build | Vite 8, Node 22 LTS | Dev server on port 5373 with `strictPort` (never 5173, V1's port) |
| Live data | One small polling hook (`useFeed`) per screen feed: it pauses while the browser tab is hidden, keeps the last good value and marks it stale when an update fails. TanStack Query for the few one-off reads (the instrument list) | A screen never keeps its own copy of engine state; it shows what the engine last said |
| Charts | Hand-drawn SVG candles, lines and Moxy in `src/shared/chart`, one component for Manual, the Strike chart and the trade study | Fine at poll rates of 2 to 5 seconds. When the real engine streams ticks over the WebSocket, move the drawing to canvas (uPlot is the planned choice) behind the same component; no page changes |
| Forms | The Config forms are generated from the config manifest (`docs/spec/18`); the Studio's condition builder is generated from the rule catalogue | No hand-written config forms (REQ-CFG-001) |
| Validation | `zod` at the data boundary: every response is checked against a schema before a screen sees it | A bad reply is a visible error, never a silent default; a missing value shows as "—", never zero |
| Data access | Typed functions in `src/data/*`, one schema per endpoint. The mock engine answers `/api` and `/ws` inside the browser (`src/mock/install`); the real engine replaces it by serving the same paths | Pages never call `fetch` directly; lint enforces it. REQ-MOCK-002's `IntellectClient` is realised as this `src/data` layer with `VITE_DATA_SOURCE` set to `mock` or `live`; there is no `fixture` implementation. REQ-MOCK-004 (the mock speaks the `/v1/live` envelope) is not met yet: the mock answers V1-shaped `/api` paths, and reconciling them with spec 19 is the first contract task (`docs/handoff/00-start-here.md`) |
| Styling | CSS Modules and design tokens (`theme/tokens.css`); data-driven values reach CSS through one hook, never inline `style` | No inline `style`; files at most 300 lines, functions at most 60, complexity at most 12 |
| Fonts | Bundled locally (`@fontsource`) | No Google Fonts or CDN (REQ-UI-043) |
| Not used, though earlier drafts named them | Zustand, uPlot, react-hook-form, an `IntellectClient` interface | Revisit only if a measured need appears (charts at tick rate is the likely one) |
## Testing

| Area | Tools |
|---|---|
| Engine | `cargo test`, `proptest`, `insta` snapshots, `criterion` benchmarks, replay harness |
| UI | Vitest, fast-check, Playwright (browser tests of every page); knip for dead code. Accessibility checks with axe-core are planned and not yet added |
| CI | GitHub Actions matrix: macOS arm64 and x64, Windows x64, Linux x64 and arm64 |

## Deliberately not used

| Not used | Reason |
|---|---|
| Python | Interpreter latency and GIL; operator decision (REQ-G-007) |
| Docker for customers | A desktop app must install like a desktop app |
| Redis, Kafka, message brokers | One process; an in-process journal is faster and has fewer failure modes |
| Microservices | One engine process owns all state; distribution adds failure modes without benefit locally |
| ORM | Hides the SQL that the single-writer and append-only rules depend on |
| Floats for money | Rounding errors (V1 lesson L-14) |

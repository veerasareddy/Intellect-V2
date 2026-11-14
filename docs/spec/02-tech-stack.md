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

| Layer | Choice | Rule |
|---|---|---|
| Framework | React 19, TypeScript 5 strict | `strict`, `noUncheckedIndexedAccess` on |
| Build | Vite, Node 22 LTS | Dev server on port 5273 with `strictPort` (never 5173, V1's port) |
| State | Zustand for live projections; TanStack Query for request/response | One WebSocket client for the whole app |
| Charts | uPlot (canvas) | No per-tick React re-render of charts |
| Forms | react-hook-form + zod, generated from the config manifest | No hand-written config forms (REQ-CFG-001) |
| Data access | `IntellectClient` interface with `fixture`, `mock`, `live` implementations | Pages never call `fetch` directly (REQ-MOCK-002) |
| Fonts | Bundled locally | No Google Fonts or CDN (REQ-UI-043) |

## Testing

| Area | Tools |
|---|---|
| Engine | `cargo test`, `proptest`, `insta` snapshots, `criterion` benchmarks, replay harness |
| UI | Vitest, React Testing Library, fast-check, Playwright with axe-core |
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

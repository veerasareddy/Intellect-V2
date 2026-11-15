# 27 — Phase 2 Slices

Corrected 2026-11-14 (second review R06). The earlier gate was circular: S0 needed
`ARCHITECTURE_FROZEN`, and `ARCHITECTURE_FROZEN` needed S0's benchmarks. Design approval and
measured certification are now separate markers, in this order:

| Marker | Who | When | Unlocks |
|---|---|---|---|
| `DESIGN_FROZEN` ✅ typed 2026-11-14 | Owner types it | After the reviewer returns GO on the spec (every R01–R08 resolved in the spec, R09 specified) and the owner has signed every OPEN_OWNER item in the Gate 0 packet | S0 only |
| `S0_CERTIFIED` | Owner types it | After S0's exit criteria pass: crash matrix and durable-flush / 35 ms benchmarks measured on every supported OS | S0b and S1 |
| `UI_PROTOTYPE_APPROVED` | Owner types it | After `ui/` passes the A1–A17 checks (REQ-UI-049) | S4 (the first slice that connects the UI to the engine) |

**S0 is a no-broker harness.** It may build `core` types, the journal with `durable_seq`, the
dispatcher gate, a SimBroker and benchmarks. It may not contain a venue adapter that can reach
a broker, an order path to any real or paper account, or production AccountAuthority / OMS /
protection / ledger logic. If S0's measurements miss a binding target, the owner changes the
design or the target in the spec (a new `DESIGN_FROZEN`); trading code never starts on a
missed target.

Before `DESIGN_FROZEN` only these are allowed: offline UI prototype work, spec corrections,
non-trading TypeScript fixes, read-only audits, and synthetic fixture definitions. One slice is
active at a time. A slice is done when its exit criteria pass in CI and the owner signs off.

| Slice | Scope | Entry criteria | Exit criteria |
|---|---|---|---|
| S0 | No-broker harness: Cargo workspace (the baseline 8 crates + xtask, ADR-0014), `core` types (ContractId, option-series registry, NativeOrderIdentity, ExecKey), `ts-rs` codegen with CI diff, journal segments with `durable_seq`, dispatcher gate, SimBroker, durable-flush and 35 ms handoff benchmarks against the SimBroker transport | `DESIGN_FROZEN` | Architecture test green; ADR-0011 crash matrix (scenario `CRASH_MATRIX`) green with a power-cut device; flush and handoff histograms per OS (03 §1a); `R2-GATE-DEPENDENCY` green; owner types `S0_CERTIFIED` |
| S0b | IBKR `ibapi` spike (D-06) on a **paper** account: connect, `nextValidId`, place / amend / cancel the smallest paper order, `permId`, `reqCompletedOrders`, `reqExecutions`, reconnect | `S0_CERTIFIED`; reviewer GO for broker adapters | Spike report; `R2-IBKR-NATIVE-ID` green; conformance evidence stored for each cell exercised |
| S1 | MarketHub: DXLink and IBKR data, quote book, chains, separate 2m/5m/15m bars with declared price basis, 5-session history, indicator library | `S0_CERTIFIED` | Golden indicators vs V1 (T-MD-009); feed FSM tests; SPX live data on Health page; `R2-MID-VS-TRADE-BARS`; history keeper: scenarios 51–55, restart resume, 30-minute all-instrument top-up and instrument-switch refill measured, readiness 100% of fillable on recorded sessions |
| S2 | AccountAuthority: OMS, order FSM, ledger, receipts, Dry Run, risk rails, PortfolioGuard | S1 done | All property tests (REQ-TEST-002) green; worked example T-ACC-010 green; SimBroker scenarios 1–3, 14–16; `R2-ENV-ISOLATION`, `R2-EXEC-ID-SCOPE`, `R2-LEASE-EXPIRE-OPEN` |
| S3 | Protection, shields, stop ladder, reconciliation, allocations, UNKNOWN protocol | S2 done | Scenarios 2–8, 24–30, 33 replay green; T-L-001…T-L-026 relevant fixtures green; fill → protective handoff p99.9 ≤ 35 ms with durability; hard acceptance: `R2-FIRST-FILL-SNAPSHOT-LAG`, `R2-SELL-SUM`, `R2-DECLARE-DEAD-LATEFILL` |
| S3b | T1/T2/T3 partial exits and trailing stop (D-22) | S3 done and certified | Partial-target scenarios on the single-sell rule (no level can make `executable_sell_qty` exceed the long); target resolution per level; replay of the 1,000/200/800 case with three levels |
| S4 | Manual page on live paper (UI `live` client); IBKR paper SPX first | S3 done; `UI_PROTOTYPE_APPROVED` | SPX manual round trip on IBKR paper; IBKR conformance cells certified with evidence: LMT, MKT, `replace_mode`, cancel confirmation, partial fills, client-ID lookup authority; scenario `MARKETABLE_BUY_NO_FILL` on paper; `R2-LIVE-DRY-MANUAL` |
| S5 | Scanners, OSS, strategy lanes, VOG, sizer | S4 done | Golden VOG and sizer; scenarios 11–13; shadow diff for SPX signals |
| S6 | Spreads | S5 done | Scenarios 9–10; combo certification on IBKR; `R2-AUTO-SPREAD-OWNER-AWAY` |
| S7 | Wealth | S6 done | Scenarios 21–22; wealth drift 0 on replay |
| S8 | Alerts (Telegram, email) | S7 done | Scenario 23; delivery audit; pairing |
| S9 | Venue certification: Tastytrade, Schwab, Tradier (live only: certified by owner-approved smallest-size live orders, REQ-G-009; the start-safe rule applies throughout); instruments SPX → SPY → ES → NQ → QQQ → IWM | S8 done | Conformance matrix filled for every venue × instrument |
| S10 | Signed installers for all OSes, shadow run beside V1, then controlled live per venue | S9 done | Shadow diff within tolerance for 10 sessions; live with smallest size per venue; owner sign-off |
| S11 | FIX / direct-exchange venue adapter, class B latency measurement | S10 done; FIX session available | Class B signal → fill measured and reported on marketable orders as a conditional benchmark (stretch < 10 ms) |

## Crosswalk to the A1 v3.1 delivery gates

The baseline (`docs/baseline/`, Delivery Gates sheet) orders slices differently. Every baseline
gate maps to V2 slices; nothing is dropped.

| Baseline gate | Baseline content | V2 slice(s) |
|---|---|---|
| U0 | Interactive UI prototype | `ui/` + additions A1–A17, `UI_PROTOTYPE_APPROVED` |
| G0 | Requirements and architecture sign-off (`ARCHITECTURE_FROZEN`) | Gate 0 packets + `DESIGN_FROZEN` (renamed per second review R06) |
| S0 | Rust foundation, replay, config | S0 (no-broker harness) → `S0_CERTIFIED` |
| S1 | Market authority, option chain | S1 |
| S2 | Financial authority, OMS, ledger | S2 |
| S3 | Scalper UI on the simulated engine | S4 runs against SimBroker first, then paper |
| S4 | First broker/feed conformance | S0b (IBKR paper spike) + S4 |
| S5 | Multi-leg spreads | S6 |
| S6 | Shields, health and expiration | S3 (shields, protection) + expiration rules (09 §5a) in S3 |
| S7 | Declarative scanner and strategy editor | S5 |
| S8 | Research, backtest and wealth parity | S7 (wealth); research rows are PROPOSED V2.1 (D-14) — if the owner keeps any in V2.0, they become slice S7b |
| S9 | Other brokers and distribution | S9 + S10 (installers) |
| S10 | Production qualification | S10 |
| (baseline S7 Alerts) | Alerts Center | S8 |


# 27 — Phase 2 Slices

Phase 2 starts only after **all** of the following (independent review gate, 2026-11-13):

1. The independent reviewer returns GO on the Gate 0 packet (`docs/review/`), with every
   blocker B01–B07 corrected and B08 in the test catalogue.
2. The owner types `UI_PROTOTYPE_APPROVED` (REQ-MOCK-007), after `ui-v1` passes the A1–A13
   checks (REQ-UI-049).
3. The owner types `ARCHITECTURE_FROZEN`, after the S0 durability and latency benchmarks
   (03 §1a) meet the binding targets on every supported OS.

Until then only these are allowed: offline UI prototype work, spec corrections, non-trading
TypeScript fixes, read-only audits, and synthetic fixture definitions. No production Rust in
`account`, OMS, protection or ledger; no adapter connected to a real account; no order
submission. One slice is active at a time. A slice is done when its exit criteria pass in CI
and the owner signs off.

| Slice | Scope | Entry criteria | Exit criteria |
|---|---|---|---|
| S0 | Cargo workspace (9 crates + xtask), `core` types including the new ContractId and option-series registry, `ts-rs` codegen with CI diff, journal segments with durable `durable_seq`, ConfigAuthority, SimBroker, CI release pipeline for 3 OSes, IBKR `ibapi` spike (D-06), durable-flush and 35 ms benchmarks | Reviewer GO; UI approved; D-06 spike plan agreed | Architecture test green; ADR-0011 crash matrix (scenario `CRASH_MATRIX`) green with a power-cut device; flush and handoff histograms per OS (03 §1a); signed nightly installers for all OSes; spike report; owner types `ARCHITECTURE_FROZEN` |
| S1 | MarketHub: DXLink and IBKR data, quote book, chains, separate 2m/5m/15m bars, 5-session history, indicator library | S0 done | Golden indicators vs V1 (T-MD-009); feed FSM tests; SPX live data on Health page |
| S2 | AccountAuthority: OMS, order FSM, ledger, receipts, Dry Run, risk rails, PortfolioGuard | S1 done | All property tests (REQ-TEST-002) green; worked example T-ACC-010 green; SimBroker scenarios 1–3, 14–16 |
| S3 | Protection, shields, stop ladder, reconciliation, allocations, UNKNOWN protocol | S2 done | Scenarios 2–8, 24–30, 33 replay green; T-L-001…T-L-026 relevant fixtures green; fill → protective handoff p99.9 ≤ 35 ms with durability |
| S4 | Manual page on live paper (UI `live` client); IBKR paper SPX first | S3 done | SPX manual round trip on IBKR paper; IBKR conformance cells certified with evidence: LMT, MKT, `replace_mode`, cancel confirmation, partial fills, client-ID lookup authority; scenario `MARKETABLE_BUY_NO_FILL` on paper |
| S5 | Scanners, OSS, strategy lanes, VOG, sizer | S4 done | Golden VOG and sizer; scenarios 11–13; shadow diff for SPX signals |
| S6 | Spreads | S5 done | Scenarios 9–10; combo certification on IBKR |
| S7 | Wealth | S6 done | Scenarios 21–22; wealth drift 0 on replay |
| S8 | Alerts (Telegram, email) | S7 done | Scenario 23; delivery audit; pairing |
| S9 | Venue certification: Tastytrade, Schwab, Tradier; instruments SPX → SPY → ES → NQ → QQQ → IWM | S8 done | Conformance matrix filled for every venue × instrument |
| S10 | Shadow run beside V1, then controlled live per venue | S9 done | Shadow diff within tolerance for 10 sessions; live with smallest size per venue; owner sign-off |
| S11 | FIX / direct-exchange venue adapter, class B latency measurement | S10 done; FIX session available | Class B signal → fill measured and reported on marketable orders as a conditional benchmark (stretch < 10 ms) |

# 27 — Phase 2 Slices

Phase 2 starts only after the owner types `UI_PROTOTYPE_APPROVED` (REQ-MOCK-007). One slice
is active at a time. A slice is done when its exit criteria pass in CI and the owner signs off.

| Slice | Scope | Entry criteria | Exit criteria |
|---|---|---|---|
| S0 | Cargo workspace (9 crates + xtask), `core` types, `ts-rs` codegen with CI diff, journal segments, ConfigAuthority, SimBroker, CI release pipeline for 3 OSes, IBKR `ibapi` spike (D-06) | UI approved; D-06 spike plan agreed | Architecture test green; journal crash tests (T-TEST-006 subset) green; signed nightly installers for all OSes; spike report |
| S1 | MarketHub: DXLink and IBKR data, quote book, chains, separate 2m/5m/15m bars, 5-session history, indicator library | S0 done | Golden indicators vs V1 (T-MD-009); feed FSM tests; SPX live data on Health page |
| S2 | AccountAuthority: OMS, order FSM, ledger, receipts, Dry Run, risk rails, PortfolioGuard | S1 done | All property tests (REQ-TEST-002) green; worked example T-ACC-010 green; SimBroker scenarios 1–3, 14–16 |
| S3 | Protection, shields, stop ladder, reconciliation | S2 done | Scenarios 2–8, 24 replay green; T-L-001…T-L-022 relevant fixtures green; internal fill → protection p99 ≤ 100 µs |
| S4 | Manual page on live paper (UI `live` client); IBKR paper SPX first | S3 done | SPX manual round trip on IBKR paper; conformance cells for IBKR LMT/MKT/amend/cancel/partial certified |
| S5 | Scanners, OSS, strategy lanes, VOG, sizer | S4 done | Golden VOG and sizer; scenarios 11–13; shadow diff for SPX signals |
| S6 | Spreads | S5 done | Scenarios 9–10; combo certification on IBKR |
| S7 | Wealth | S6 done | Scenarios 21–22; wealth drift 0 on replay |
| S8 | Alerts (Telegram, email) | S7 done | Scenario 23; delivery audit; pairing |
| S9 | Venue certification: Tastytrade, Schwab, Tradier; instruments SPX → SPY → ES → NQ → QQQ → IWM | S8 done | Conformance matrix filled for every venue × instrument |
| S10 | Shadow run beside V1, then controlled live per venue | S9 done | Shadow diff within tolerance for 10 sessions; live with smallest size per venue; owner sign-off |
| S11 | FIX / direct-exchange venue adapter, class B latency certification | S10 done; FIX session available | Class B signal → fill < 10 ms measured on marketable orders |

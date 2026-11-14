# 29 — V1 Feature Parity Register

Added 2026-11-13 (review B07, decisions D-13 and D-14). One row per V1 feature: where it lives
in V2, which engine component owns it, the setting that controls it, the acceptance test, and
the version that ships it. A feature not in this table is not promised.

Source: the V1 frontend as copied unchanged into `ui-v1/` (13 sidebar pages) and the V1 engine
services read without modification. **Not yet reconciled:** the reviewer's 144-row
feature-parity workbook (v3.1) is not in this repository; when it is supplied, every one of its
rows is mapped here or given a signed deferral (Gate 0 packet item G-11).

Status values: **V2.0** (ships), **V2.0 CHANGED** (ships with the stated change), **V2.1**
(deferred by D-14, owner-signed), **NEEDS OWNER DECISION**.

| ID | V1 feature | V1 location | V2 page | Engine owner | Setting | Test | Status |
|---|---|---|---|---|---|---|---|
| P-01 | Readiness: engine, brokers, feeds, option history, Dry Run, kill switch | Health | Health (A3 adds blocking reason and scope) | ModeController, MarketHub | `mode.*` | T-PAR-001 | V2.0 CHANGED |
| P-02 | Prices and market-data panels | Health | Health | MarketHub | `instrument.*` | T-PAR-002 | V2.0 |
| P-03 | Options chain Δ50 call/put cards | Health | Health | MarketHub | `md.exec_quote_max_age_ms` | T-PAR-003 | V2.0 |
| P-04 | Candle grid 1m/2m/5m/10m per symbol | Health | Health | MarketHub | — | T-PAR-004 | V2.0 |
| P-05 | 0DTE flow (call/put premium, C/P ratio) | Health | Health | MarketHub (REQ-MD-010) | — | T-PAR-005 | V2.0 |
| P-06 | Pipeline monitor and component status | Health | Health → Diagnostics | Doctor, invariant engine | — | T-PAR-006 | V2.0 |
| P-07 | Instrument tabs SPX, SPY, ES, NQ, QQQ, IWM | Manual | Manual | MarketHub | `instrument.*.display_order` | T-PAR-007 | V2.0 |
| P-08 | Underlying chart with EMA21/100, VWAP, HA, Moxy badges | Manual | Manual | MarketHub | — | T-PAR-008 | V2.0 |
| P-09 | Delta option chain with Moxy markers, position and order markers, chart button | Manual | Manual | MarketHub | — | T-PAR-009 | V2.0 |
| P-10 | Option chart modal: HA, EMA 8/21/50, Moxy, bid/ask | Manual | Manual | MarketHub | — | T-PAR-010 | V2.0 |
| P-11 | Single-leg ticket: delta presets, capital, AUTO/MAN qty, target presets, TRG, LMT/MKT | Manual | Manual (A8 adds order truth and OrderTrace) | AccountAuthority | `manual.*` | T-PAR-011 | V2.0 CHANGED |
| P-12 | Spread ticket: vertical, iron condor, straddle, strangle | Manual (MULTI) | Manual | Spread Desk | `spread.*` | T-PAR-012 | V2.0 |
| P-13 | Working orders and positions strip: Modify, Limit exit, Market exit, Cancel All, Flatten All | Manual | Manual | AccountAuthority | — | T-PAR-013 | V2.0 |
| P-14 | Broker selector and per-broker buying power | Manual | Manual | venue adapters | `routing.*` | T-PAR-014 | V2.0 |
| P-15 | Dry Run toggle, kill switch, paper/live pill | top bar | top bar | ModeController | `mode.dry_run.*` | T-PAR-015 | V2.0 |
| P-16 | Quick mode | Manual | Manual (engine gates still run, REQ-API-009) | AccountAuthority | `manual.quick_mode` | T-PAR-016 | V2.0 CHANGED |
| P-17 | Keyboard shortcuts | Manual | Manual | UI | — | T-PAR-017 | V2.0 |
| P-18 | Positions table with Limit and Market exit | Positions | Positions (A7 adds protection badge, shield ETA, policy menu; A11 engine-side notice) | AccountAuthority | — | T-PAR-018 | V2.0 CHANGED |
| P-19 | Working spread orders | Spreads | Spreads | Spread Desk | — | T-PAR-019 | V2.0 |
| P-20 | Open spreads: legs, credit, current, target, P&L, Exit, Close | Spreads | Spreads (A9 armed exit rules, breakevens, short-strike distance) | Spread Desk | `spread.*` | T-PAR-020 | V2.0 CHANGED |
| P-21 | Spread history | Spreads | Spreads | Spread Desk | — | T-PAR-021 | V2.0 |
| P-22 | Session clock, P&L ring, streak | Spreads | Spreads | projector | — | T-PAR-022 | V2.0 |
| P-23 | Broker account cards (net liq, cash, BP, today P&L) | Portfolio | Portfolio (A10 separate book, credit, BP) | venue adapters, ledger | — | T-PAR-023 | V2.0 CHANGED |
| P-24 | Risk summary and trade analytics block | Portfolio | Portfolio | ledger projections | `risk.*` | T-PAR-024 | V2.0 |
| P-25 | AI postmortem button | Portfolio, Analytics | — | — | — | T-PAR-025 | V2.1 |
| P-26 | Wealth Milestone Tracker: ladder table, stage bar, glyphs, growth chart | Wealth | Wealth (ladder notes labelled as plan notes, REQ-WM-010) | wealth projector | `wealth.*` | T-PAR-026 | V2.0 CHANGED |
| P-27 | Wealth reconcile and withdrawal | Wealth | Wealth | AccountAuthority wealth postings | — | T-PAR-027 | V2.0 |
| P-28 | Trade Story timeline per trade | Trade Story | Trade Story | projector | — | T-PAR-028 | V2.0 |
| P-29 | Trade list, live trades, compare tabs | Trade Story | Trade Story | projector | — | T-PAR-029 | V2.0 |
| P-30 | Decision log with every gate and VOG reasons; scanner board; signal tape | (V2 prototype Tracking) | Trade Story → Decisions (A4) | SignalEngine Decision records | `oss.*`, `lane.*` | T-PAR-030 | V2.0 |
| P-31 | Wealth Journey panel | Analytics | Analytics | wealth projector | — | T-PAR-031 | V2.0 |
| P-32 | Strategy performance table | Analytics | Analytics (A5 adds last-20 expectancy and the decision it informs) | ledger projections | — | T-PAR-032 | V2.0 CHANGED |
| P-33 | Trade history with filters (strategy, date, instrument, exit, direction, env, broker, held) | Analytics | Analytics (A6 receipt status; CSV export) | ledger projections | — | T-PAR-033 | V2.0 CHANGED |
| P-34 | Donuts, quick stats, equity curve, risk and streaks | Analytics | Analytics | ledger projections | — | T-PAR-034 | V2.0 |
| P-35 | Attribution by VIX and hour | Analytics | Analytics | ledger projections | — | T-PAR-035 | V2.0 |
| P-36 | Attribution by market regime | Analytics | — | — | — | T-PAR-036 | V2.1 |
| P-37 | Conversion funnel and blocker analysis | Analytics | Analytics "Blocked signals" stat replaces both | Decision records | — | T-PAR-037 | V2.0 CHANGED |
| P-38 | Timing intelligence grid | Analytics | Analytics "Time window" stat covers the decision | ledger projections | — | T-PAR-038 | V2.1 |
| P-39 | MFE/MAE excursion panel | Analytics | — | — | — | T-PAR-039 | V2.1 |
| P-40 | Daily system report | Analytics | — | — | — | T-PAR-040 | V2.1 |
| P-41 | Per-trade bars, trade heatmap, hold-time histogram, HTML export | Analytics | — (CSV export instead of HTML) | — | — | T-PAR-041 | V2.1 |
| P-42 | Config domains, audit log, export/import | Config | Config (A12 manifest-generated forms, Review & save, rollback) | ConfigAuthority | all | T-PAR-042 | V2.0 CHANGED |
| P-43 | Charts page | Charts | — (Health candles and Manual chart cover it) | — | — | T-PAR-043 | V2.1 |
| P-44 | Options Intelligence page: GEX walls, max pain, IV rank charts | Options | Metrics on the Health market-context strip (REQ-UI-036); page in V2.1 | MarketHub (REQ-MD-010) | — | T-PAR-044 | V2.0 CHANGED |
| P-45 | Live Feed page | Live Feed | Health event feed (REQ-UI-013) | projector | — | T-PAR-045 | V2.1 |
| P-46 | Labs: backtest simulator, discovery, paper sim, wealth simulator, historical data, integration tests | Labs | — | — | — | T-PAR-046 | V2.1 |
| P-47 | Telegram alerts | engine | Config → Alerts | Notify | `alerts.telegram.*` | T-PAR-047 | V2.0 |
| P-48 | Email alerts | engine | Config → Alerts | Notify | `alerts.email.*` | T-PAR-048 | V2.0 |
| P-49 | Several alert recipients | engine | Config → Alerts | Notify | `alerts.recipients.*` | T-PAR-049 | V2.0 |
| P-50 | SMS alerts | engine | Config → Alerts (mock-only adapter) | Notify | `alerts.sms.enabled` | T-PAR-050 | V2.0 CHANGED (no delivery until V2.1) |
| P-51 | Restart, stop, version and update status | top bar | top bar | engine supervisor, updater | `mode.rth_restart_blackout` | T-PAR-051 | V2.0 |
| P-52 | Rapid Shield and Day Shield | engine | Positions, Config → Shields | AccountAuthority | `shield.*` | T-PAR-052 | V2.0 |
| P-53 | Wealth-model sizing on live price | engine | Manual, lanes | sizer | `wealth.*` | T-PAR-053 | V2.0 CHANGED (buying-power rail refuses, REQ-WM-009) |
| P-54 | Multi-broker execution (IBKR, Tastytrade, Schwab, Tradier) | engine | Config → Brokers | venue adapters | `routing.*` | T-PAR-054 | V2.0 (each venue certified per 26 §2) |
| P-55 | Hunter Gate (entry delay bars) | engine | — | — | — | T-PAR-055 | NEEDS OWNER DECISION |
| P-56 | T1/T2/T3 partial targets and trailing stop on single-leg trades | engine | — | — | — | T-PAR-056 | NEEDS OWNER DECISION |

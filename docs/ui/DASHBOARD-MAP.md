# Dashboard redesign: where every feature goes

**FROZEN 2026-11-16, approved by the owner.** This layout and this map change only on the owner's word. The guard is `ui/tests/dashboard.spec.ts`: it checks that every V1 panel is still under Live details, that the five tiles and the day strip are there, that the kill switch asks first (until the page moves to the engine in M1; from then on it engages with one click and asks before its release, REQ-UI-003, ADR-0044), and that a failed refresh is said out loud.

Owner instruction, 2026-11-16: make the Dashboard new thinking, "but doesn't mean any important feature we have in V1 we lose". This file is the promise. Every V1 feature, every
requirement and every parity row that lands on the Dashboard (Health) has a named place below. A row is removed from this table only when the feature is moved to another page by
a decision of the owner.

The idea: the top of the page answers the one question the page exists for (28 §1: "Is it safe to trade, and why not?") and gives the day at a glance. Everything V1 showed is
kept, one press away, under **Live details**.

Note of 2026-12-23, references only: the IFL-nnn ids are rows of the parity register (spec 29, kept only under the tag `pre-rescope-2026-12-23`, ADR-0034). 28 §1 is `docs/spec/product/28-pages-and-flows.md`. What this page still shows that the specification no longer has is listed in `docs/ui/PAGES.md`, section "Gaps against the 2026-12-23 specification".

## V1 features that were on the page

| V1 feature | Where it is now |
|---|---|
| Environment pill (PAPER or LIVE) and Online state | Control bar, top right of the page (no longer floats over the title) |
| Dry Run switch and Go Live (two-step) | Control bar, unchanged behaviour |
| Restart system, Shutdown system (with confirmation) | Control bar, unchanged |
| Signed-in user and Sign out | Control bar, unchanged |
| Runtime Running chip, broker chip, Feed LIVE chip, runtime badge, build tag | Page header chips, unchanged |
| Generated time, seq, age, local time | Page header sub line, unchanged |
| Restart and recovering and live-orders banners | Top of the page, unchanged |
| FEEDS strip (Price, ES Chain, SPX Chain, 0DTE Flow, SPX Bars) | Inside the verdict card, under **What was checked**; every item also decides the verdict |
| Prices panel (symbol, price, age, ES 0DTE options) | Live details, tab Markets |
| Market Data panel (slots, price feeds, greeks, data type, chain contracts, timeframes, bars cached) | Live details, tab System |
| System panel (ES gate, running, PID, brokers, shutdown, greeks, scanners, CPU, memory, threads, open FDs) | Live details, tab System |
| Trading Instrument panel (price, change, trend chart, scanners) | Live details, tab Markets |
| Options chain panel (ATM call and put, strikes, greeks range, spread) | Live details, tab Markets |
| Candles panel (bars per time frame for ES, SPX, NQ) | Live details, tab Candles and flow |
| 0DTE flow panel (calls, puts, net, C/P, history, bullish or bearish) | Live details, tab Candles and flow |
| Pipeline strip (TRADING SAFE, TWS, IB, orders, portfolio, fills, exec pipeline, DXFeed, Tastytrade, greeks, chain, engine, v2, mkt data) | Live details, tab System |

## Requirements and parity rows that land on this page

| Item | Where it is now |
|---|---|
| REQ-UI-011 readiness strip: engine mode, each broker, feed of each instrument, option history, Dry Run, kill switch; names the blocking reason and its scope | Verdict card: the verdict, each blocker with its scope, the kill switch state and control |
| REQ-UI-012 today's P/L, daily loss against the limit, open positions, open spreads, working orders, plan week progress, each linking to its page | Today strip, every figure links to its page |
| REQ-UI-013 live event feed | NOT BUILT YET (needs an events stream; planned with A13). Listed as open in PAGES.md |
| REQ-UI-013 last 5 closed trades | Recent trades card |
| REQ-UI-013 alerts that need acknowledgement (IFL-122 inbox) | NOT BUILT YET (needs the alert inbox data). Listed as open in PAGES.md |
| REQ-UI-014 Diagnostics drawer (invariants, latency per stage, alert delivery, storage, Doctor) | NOT BUILT YET. The engine internals of V1 (System, Market Data, Pipeline) are kept under Live details, System, until it is. Listed as open |
| IFL-014, 024 why-not-trading and readiness | Verdict card |
| IFL-053, 054 option history readiness (A17) | Health tile Option history, and the Options page panel |
| IFL-056, 057 gamma, IV rank, zones | The Options page (D-36); the signal is shown in the market line |
| IFL-058 0DTE flow | Live details, tab Candles and flow |
| IFL-098 broker connection state | Health tile Brokers |
| IFL-101 operational readiness | Verdict card |
| IFL-107 system mode and controls | Control bar and verdict card |
| REQ-UI-004 controls appear once | Control bar is now in the page flow and no longer covers the title |

## New on the page (not in V1)

The verdict, the five health tiles, the Today strip, What is running (scanners and strategies, with a link to the Studio), Recent trades, and an engaged or released kill switch with
confirmation.

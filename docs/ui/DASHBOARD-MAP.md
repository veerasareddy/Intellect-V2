# Dashboard redesign: where every feature goes
**FROZEN 2026-11-16, approved by the owner.** This layout and this map change only on the owner's word. **M1-76** (the M1 task list the owner approved, decision D-67) moved the page to the engine on 2026-12-28: the market strip, the 0DTE flow panel and the brokers and instruments out of scope left it, Live details with them, and the verdict became the engine's safety state (CR-129). The owner judges the new look from its pictures. The guard is `ui/tests/dashboard.spec.ts`, on the engine's recording of a played day.
Owner instruction, 2026-11-16: make the Dashboard new thinking, "but doesn't mean any important feature we have in V1 we lose". This file is the promise. Every V1 feature, every
requirement and every parity row that lands on the Dashboard (Health) has a named place below. A row is removed from this table only when the feature is moved to another page by
a decision of the owner.

The idea: the top of the page answers the one question the page exists for (28 §1: "Is it safe to trade, and why not?") and gives the day at a glance. Until M1-76
everything V1 showed was kept, one press away, under **Live details**.

Note of 2026-12-23, references only: the IFL-nnn ids are rows of the parity register (spec 29, kept only under the tag `pre-rescope-2026-12-23`, ADR-0034). 28 §1 is `docs/spec/product/28-pages-and-flows.md`. What this page still shows that the specification no longer has is listed in `docs/ui/PAGES.md`, section "Gaps against the 2026-12-23 specification".

## V1 features that were on the page

| V1 feature | Where it is now |
|---|---|
| Environment pill (PAPER or LIVE) and Online state | The top bar of every page (M1-70) |
| Dry Run switch and Go Live (two-step) | The top bar (M1-70); no Go Live in M1. The readiness strip says whether Dry Run is on |
| Restart system, Shutdown system (with confirmation) | The top bar (M1-70) |
| Signed-in user and Sign out | The top bar (M1-70) |
| Runtime Running chip, broker chip, Feed LIVE chip, runtime badge, build tag | The readiness strip: the engine, each linked broker and the feed of each instrument, in the engine's words |
| Generated time, seq, age, local time | Left with M1-76: the top bar has the clock in ET, and a figure that is old says so where it stands |
| Restart and recovering and live-orders banners | The top bar and its banners (M1-70) |
| FEEDS strip (Price, ES Chain, SPX Chain, 0DTE Flow, SPX Bars) | The readiness strip, one light for each feed and each option history the engine names; none decides anything on the page |
| Prices panel (symbol, price, age, ES 0DTE options) | Left with M1-76 (the market strip); the prices are on Options and Manual |
| Market Data panel (slots, price feeds, greeks, data type, chain contracts, timeframes, bars cached) | Diagnostics: the age of each feed. The rest left with M1-76 |
| System panel (ES gate, running, PID, brokers, shutdown, greeks, scanners, CPU, memory, threads, open FDs) | Diagnostics: the invariants and Doctor. The rest left with M1-76 |
| Trading Instrument panel (price, change, trend chart, scanners) | Left with M1-76 (the market strip); the chart is on Manual |
| Options chain panel (ATM call and put, strikes, greeks range, spread) | Left with M1-76 (the market strip); the chain is on Manual |
| Candles panel (bars per time frame for ES, SPX, NQ) | Left with M1-76: ES and NQ are out of scope (ADR-0023) |
| 0DTE flow panel (calls, puts, net, C/P, history, bullish or bearish) | Left with M1-76: not in V2.0 (ADR-0035) |
| Pipeline strip (TRADING SAFE, TWS, IB, orders, portfolio, fills, exec pipeline, DXFeed, Tastytrade, greeks, chain, engine, v2, mkt data) | The safety card and Diagnostics: the latency per stage |

## Requirements and parity rows that land on this page

| Item | Where it is now |
|---|---|
| REQ-UI-011 readiness strip: engine mode, each broker, feed of each instrument, option history, Dry Run, kill switch; names the blocking reason and its scope | The readiness strip, and the safety card with each block, its scope and reason |
| REQ-UI-012 today's P/L, daily loss against the limit, open positions, open spreads, working orders, plan week progress, each linking to its page | Today strip, every figure links to its page; open spreads and the plan week read "—" until Spreads (M4) and Wealth (M6) move |
| REQ-UI-013 live event feed | NOT BUILT YET on this page; the events drawer of the player (A13) shows the journal while a day is loaded. Listed as open in PAGES.md |
| REQ-UI-013 last 5 closed trades | Recent trades card |
| REQ-UI-013 alerts that need acknowledgement (IFL-122 inbox) | NOT BUILT YET (M1-84). Listed as open in PAGES.md |
| REQ-UI-014 Diagnostics drawer (invariants, latency per stage, alert delivery, storage, Doctor) | The Diagnostics drawer. Alert delivery and storage say that Intellect does not report them yet: no operation of the engine answers them. Listed as open |
| IFL-014, 024 why-not-trading and readiness | The safety card and the readiness strip |
| IFL-053, 054 option history readiness (A17) | The Option history card, the same figures as the Options page, and its one link there |
| IFL-056, 057 gamma, IV rank, zones | The Options page (D-36) only (T-UI-036) |
| IFL-058 0DTE flow | Left with M1-76: not in V2.0 (ADR-0035) |
| IFL-098 broker connection state | The readiness strip names each linked broker (M2 on) |
| IFL-101 operational readiness | The safety card |
| IFL-107 system mode and controls | The top bar (M1-70) |
| REQ-UI-004 controls appear once | In the top bar only (M1-70) |

## New on the page (not in V1)

The safety card, the readiness strip, the Today strip, the Option history card, What is running (scanners and strategies, with a link to the Studio), Recent trades and the
Diagnostics drawer. The verdict and the five health tiles that the page worked out itself left with M1-76 (CR-129).

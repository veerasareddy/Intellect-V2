# 28 — Product, Pages and Flows

This file is the product contract for the UI; 01 holds the SHALL statements, and the running UI
in `ui/` is the reference layout.

Rule for every feature: **it changes a trading decision or protects money, or it is out.**

## 1. Page map and ownership (REQ-UI-002, REQ-UI-008, ADR-0013, D-13)

**Signed with `DESIGN_FROZEN`, 2026-11-14 (D-13 option (a)).** The owner compared three new V2
designs with V1 and chose V1's UI on the V2 engine (`ui/`), instead of the five workspaces in A1
v3.1 §2.0 (the mapping between the two is the table below). Pages
deferred to V2.1 (D-14) are not in the sidebar and are listed in 29-parity-register.

| V2 page (chosen) | Where it sits in the baseline's five workspaces |
|---|---|
| Dashboard (was Health, the landing page) | Global status header and Configuration → Health |
| Manual | 1. Manual Trading |
| Positions | 2. Positions |
| Spreads | 2. Positions → Spreads subview |
| Portfolio | 3. Portfolio & Accounting |
| Wealth | 3. Portfolio & Accounting → Wealth |
| Trade Story | 3. Portfolio & Accounting → Trade Story |
| Analytics | 4. Analytics |
| Options | 4. Analytics → Options Intelligence (D-36) |
| Config | 5. Configuration |

| # | Page (V1 name) | One job | Owns (full tables live only here) | Replaces prototype page |
|---|---|---|---|---|
| 1 | Login | Get the owner in safely | Session, first-run wizard | Login |
| 2 | Health (landing) | "Is it safe to trade, and why not?" | Readiness, feeds, venues, invariants, Diagnostics, kill switch, Dry Run | Dashboard |
| 3 | Trade Story | Why each trade happened or did not | Decisions (scanner board, signal tape, decision log with every gate), Trade Story drawer, live trade timeline | Tracking (decisions part) |
| 4 | Portfolio | Where the money is | Broker accounts, risk summary | Portfolio |
| 5 | Positions | Manage open single-leg exposure | Single-leg positions and their working orders | Positions |
| 6 | Wealth | Is the plan on track | Wealth plans, ladder, wealth journal, withdrawals | Wealth |
| 7 | Analytics | What to change | Actionable statistics and attribution (statistics only: the trade list lives in Portfolio and Trade Story, REQ-UI-038) | Trade Logs + Tracking (stats part) |
| 8 | Manual | Place a trade as fast and safely as possible | Underlying chart, option chain, ticket (single-leg; spread ticket as in V1) | Manual |
| 9 | Spreads (Spread Command Center) | Everything multi-leg after entry | Open spreads, spread orders, spread history, spread stats | Spread Manager |
| 10 | Config | Change behaviour safely | All settings, versions, rollback; the Scanner & Strategy Studio (A18) | Configuration |
| 11 | Options (Options Intelligence, D-36) | "What is the option chain saying, and is the history behind it enough to trade on?" | Today's signal, IV regime, expected move, put/call ratio, gamma exposure, strike zones, the Moxy aggregate and option data quality, per instrument (context only; it sends no order; 11 §6) | Options Intelligence |

Sidebar order is V1's: Health, Options, Trade Story, Portfolio, Positions, Wealth, Analytics, Manual,
Spreads, Config. Other pages may show a count or a 1–5 row summary that links to the owner
(REQ-UI-008).

### 1b. V2 additions to the V1 shell (REQ-UI-049)

These features from the V2 prototype change a decision or protect money, and V1 lacks them.
Each is added in V1's visual language; none changes V1's layout beyond its own panel.

| # | Addition | Page | Requirement |
|---|---|---|---|
| A1 | Permanent `SIMULATED DATA — NO LIVE TRADING / NO MESSAGES SENT` banner on mock or fixture data | all | REQ-UI-005 |
| A2 | Engine-link-lost banner with time since data froze; command controls disabled | all | REQ-UI-007 |
| A3 | Readiness strip that names what blocks entries and its scope | Health | REQ-UI-011 |
| A4 | Decisions tab: scanner board, signal tape, decision log with each gate's PASS/FAIL/SKIP, values and VOG reasons | Trade Story | REQ-UI-034, REQ-UI-035 |
| A5 | Actionable statistics (§5), each with the decision it informs | Analytics | REQ-UI-037 |
| A6 | Receipt status PROVISIONAL / FINAL / REVISED / VOID on every closed trade | Portfolio, Trade Story | REQ-UI-038 |
| A7 | Protection badge (covered, partial n/m, none with reason), shield next rule with ETA, policy menu | Positions | REQ-UI-026 |
| A8 | Order truth: SENT → WORKING → FILLED, press-to-ack ms, OrderTrace drawer | Manual, Positions | REQ-UI-020, REQ-UI-048 |
| A9 | Spread exits shown as armed rules with trigger levels (not "NO EXIT"), max loss, breakevens, short-strike distance in points and expected moves | Spreads | REQ-UI-029 |
| A10 | Book capital, sizing credit and broker buying power as three separate numbers | Wealth, Portfolio | REQ-WM-009 |
| A11 | Engine-side vs broker-side protection notice while exposure is open | Positions, top bar | REQ-REL-013 |
| A12 | Config forms generated from the manifest: plain-English names, essentials first, one Review & save, History and rollback | Config | REQ-UI-040 |
| A13 | Scenario player and events drawer (mock only) | all | REQ-UI-046 |
| A15 | Trade Story: ConfigReceipt and configured-versus-executed comparison with adjustments | Trade Story | REQ-UI-052, REQ-CFG-009 |
| A16 | Wealth: weekly Plan Statement, plan-versus-actual dollars per ladder row, journey state, PLAN_DEVIATION list | Wealth | REQ-UI-052, REQ-WM-011 … 013 |
| A17 | Option-history readiness per instrument on Health; fill progress and blocking reason on Manual after a switch | Health, Manual | REQ-UI-053, REQ-MD-021, REQ-MD-022 |
| A18 | Scanner & Strategy Studio in Config (P0): list with lifecycle badges (Active, Paused, Retiring, Archived), a visual rule builder generated from the rule catalogue, Validate → Preview → Apply with the acknowledged version and plan epoch, create / duplicate / rename / disable / delete / restore, and a delete confirmation showing dependencies and open obligations | Config | REQ-STU-002, -003, -006, -012 |
| A14 | Manual route badge next to BUY/SELL and on every order row; `AUTO: …` Dry Run chip; red `REAL ORDER` confirmation for a live account | Manual, Positions, top bar | REQ-UI-050 |

### 1c. V1 behaviour kept on purpose

- The Manual page keeps V1's spread ticket (SINGLE / MULTI). Open spreads, spread orders and
  spread history are tables only in Spreads; Manual shows V1's one-line "Spread positions &
  orders" strip that links there (REQ-UI-009). The engine-side Spread Desk separation
  (14 §9) is unchanged.
- Where a REQ-UI statement describes a prototype control, the V1 control satisfies it when
  the behaviour is the same; each case is a row in 29-parity-register with its test.

## 2. Spread separation (REQ-UI-009, REQ-SPR-008 … REQ-SPR-011)

Spreads have their own engine desk (14-spreads §9), their own live topics, their own
statistics and one owning page (Spreads). They follow the wealth plan their lane names
(14-spreads §10). Positions and Analytics never list spreads; single-leg stats never count
them. Manual offers V1's spread ticket and a one-line summary; Health and Portfolio show one
"Spreads" summary line each.

## 3. Scalper Grade (Manual page) (REQ-UI-015 … REQ-UI-025)

"Scalper Grade" means the fastest, friendliest single-leg execution the owner has used.
It is measured, not described.

| Measure | Target | How it is met |
|---|---|---|
| Actions from page open to order sent | 2 (BUY, BUY) with the configured delta preselected | `manual.default_delta`, `manual.default_target_pct` and `manual.default_capital` preselected; ticket pre-computed |
| Actions from a chain row to order sent | 3 (row, BUY, BUY) | Row click loads strike and right |
| Keyboard-only trade | `1`–`5`, `B`, `Enter` | REQ-UI-021 |
| Press → command leaves UI | ≤ 50 ms p99 | No modal; token from live preflight already held |
| Quote → ticket refresh | ≤ 100 ms | Coalesced 10/s topic, memoised ticket maths |
| Confirmation | Inline two-press, `manual.arm_window_s` (default 5 s) | Replaces V1's modal; same safety, one less screen |
| Stale price protection | Disarm when bid moves > 1 tick after arm | Owner always confirms the price that is sent |
| Feedback | Press-to-ack ms, then fill price, then protection state | Toast + row in the strip |
| Blocked state | Button label names the first failing check | Never a silent grey button |

Preflight runs continuously (REQ-UI-018): venue ready, kill switch, feed fresh, tick grid,
fat-finger band, max quantity, max positions, cost vs capital. The single-use preflight token
(REQ-API-006) is refreshed in the background, so pressing BUY never waits on a round trip.

## 4. Product flows

**F1 First run.** Install → Login creates the owner → wizard: environment (paper), Dry Run
(on for live), link brokers, pair Telegram/email, import starter config → Health.

**F2 Session start.** The Health readiness strip turns green item by item: engine READY →
brokers synced → feeds live → option history warm. Automated entries stay blocked until all
are green, and the strip names what is missing and its scope (REQ-UI-011).

**F3 Automated single-leg trade.** Scanner fires → Veera Rules → VOG (INSUFFICIENT_DATA
rejects) → strike by delta → wealth model sizes on the live price → risk rails → entry →
fill → one protective target sell → shield (hard stop, time stop, max hold) → exit fill →
broker-zero → receipt → one wealth posting. Seen in: Trade Story (decision) → Positions (open) →
Analytics (closed) → Wealth (plan).

**F4 Manual scalp.** Manual → instrument → delta → BUY → confirm (destination shown: account
or 🧪 SIM, red `REAL ORDER` for a live account) → strip shows the order with its destination,
then the position → exit with `X` or the strip button. Manual orders follow the manual route,
not Auto Dry Run (16 DRY-9). Manual positions are USER_MANAGED unless TRG or PROTECTION_ONLY
was chosen.

**F5 Spread trade.** Manual (MULTI ticket) → structure, side, delta, width → quantity from
the plan (lane) or entered (manual) → two-press confirm → one native combo → Spreads tracks
net, % of max, breach distance → exits close the combo → Spreads history → wealth posting
tagged SPREAD.

**F6 End-of-day review.** Analytics (what happened, what to change) →
Configuration draft → validate → apply. The new version applies to the next trade; open trades
keep their entry version (REQ-CFG-005).

**F7 Something breaks.** Broker down, feed stale or engine link lost → Health turns amber
or red and names the cause → entries stop for that scope only → exits and protection continue
→ alert sent (REQ-UI-007, REQ-UI-011).

## 5. Actionable statistics (REQ-UI-037, REQ-UI-030, REQ-SPR-011)

Inputs: FINAL and REVISED receipts (latest revision) and Decision records, filtered by date
range and book. A win is a receipt with `net > 0`. Expectancy = Σ net ÷ trades.

| Stat | Definition | Decision it informs | Where |
|---|---|---|---|
| Strategy / scanner table | trades, win %, avg win, avg loss, expectancy, last-20 expectancy | Keep, tune or disable a scanner or lane | Analytics |
| Time window | win % and expectancy per 30-min entry bucket (in the lane's `time_zone`) | Restrict trade windows | Analytics |
| Exit mix | count and avg net per exit reason (target, hard stop, time stop, max hold, manual, EOD) | Tune target % and shield levels | Analytics |
| Blocked signals | suppressed decisions per reason code, with share | Loosen or keep a gate | Analytics |
| VIX regime | win % and expectancy per VIX bucket at entry (< 15, 15–20, 20–25, ≥ 25) | Set the VIX gate | Analytics |
| Execution quality | avg slippage (fill − limit, in ticks) per broker; fill-to-protection p50/p99 | Change entry discount or broker | Analytics |
| Daily loss used | today's realized + open P&L vs `risk.max_daily_loss_owner` | Stop for the day | Health |
| Plan vs actual | this week's actual vs plan target for the active plan | Size up, hold or reset | Portfolio |
| Spread table | per structure: trades, win %, avg credit kept %, breach count, exit mix | Tune width, delta and spread exits | Spreads |

Analytics also keeps V1's Wealth Journey panel, strategy performance table, Win/Loss / Exit Type / Direction donuts, quick stats, equity curve, risk and streaks,
and attribution by VIX and hour (owner-approved trim, 2026-11-13).

Not provided in V2.0 (D-14, 29-parity-register): weekday heatmap, conversion funnel
(blocked-signals covers it), timing-intelligence grid, daily system report, MFE/MAE excursion
panel, AI postmortem, per-trade bar chart, trade heatmap, hold-time histogram, regime
attribution, HTML export. GEX walls, max pain and IV rank are still computed by the engine
(REQ-MD-010) and shown in the Health market-context strip; their charts return with the Options
Intelligence page in V2.1.

## 6. Website concepts (intellectfinlab.com, read 2026-11-13)

| Concept on the site | V2 | Note |
|---|---|---|
| 0DTE on SPX, ES, SPY, NQ, QQQ, IWM | Yes | 11-market-data |
| VIX regime filter | Yes | Strategy rules, Analytics stat |
| 10-year yield (TNX) regime axis | **No** | Owner decision 2026-11-13: dropped. Remove from the site. |
| Scanner catalogue (MACD, EMA, Fib, SMI, ADX, ORB, VWAP …) | Yes, ported one by one | Claim a count only after the port is counted |
| Delta strike selection, liquidity gate | Yes | 12-signals |
| Veera Rules | Yes | Ported rule by rule |
| Single authority, one protective sell, broker-zero close, durable outbox | Yes | 06, 13; V2 names differ from V1 Python names |
| Rapid Shield / Day Shield | Yes, per position | Site copy is out of date (it says entry halt / daily ceiling) |
| Daily loss ceiling | Yes, as a risk rail | `risk.max_daily_loss_owner`, Health stat |
| Multi-broker, one path | Yes | Non-IBKR automated fills to be proven live |
| Wealth plans, plan vs actual, compounding curve, milestones, trade diary | Yes | Wealth, Analytics |
| Paper/live isolation, simulated trades never touch capital | Yes | 16-dry-run-modes |
| Manual-trade sovereignty | Yes | REQ-PRT-013 |
| Telegram and email alerts, live event feed, Trade Story | Yes | 17-alerts, Health, Trade Story |
| Hunter Gate, T1/T2/T3 targets, trailing stop, backtest pipeline, AI discovery, AI post-mortem | Not in V2.0 | Open owner decision; until decided, the site should not promise them for V2 |
| "<35 ms signal to fill" | Not claimed | Measured per broker, venue class A (03-latency) |

# 28 — Product, Pages and Flows

Approved direction: owner review of docs/PRODUCT_PLAN.md, 2026-11-13. This file is the
product contract for the UI; 01 holds the SHALL statements, docs/ui/wireframes/ the layouts.

Rule for every feature: **it changes a trading decision or protects money, or it is out.**

## 1. Page map and ownership (REQ-UI-002, REQ-UI-008)

| # | Page | One job | Owns (full tables live only here) |
|---|---|---|---|
| 1 | Login | Get the owner in safely | Session, first-run wizard |
| 2 | Dashboard | "Is it safe, and how is today going?" in 5 seconds | Readiness, kill switch, Dry Run, event feed, alerts inbox, Diagnostics |
| 3 | Manual (Scalper Grade) | Place one single-leg option trade as fast and safely as possible | Underlying chart, option chain, single-leg ticket |
| 4 | Positions | Manage open single-leg exposure | Single-leg positions and their working orders |
| 5 | Spread Manager | Everything multi-leg | Spread ticket, open spreads, spread orders, spread decisions, spread stats, spread logs |
| 6 | Portfolio | Where the money is, and is the plan on track | Broker accounts, wealth plans, wealth journal, withdrawals |
| 7 | Tracking | Why trades happen or not, and what to change | Scanner board, signal tape, decision log, strike charts, single-leg stats |
| 8 | Trade Logs | The record of every closed single-leg trade | Closed single-leg trades, receipts, Trade Story |
| 9 | Configuration | Change behaviour safely | All settings, versions, rollback |

Other pages may show a count or a 1–5 row summary that links to the owner (REQ-UI-008).

## 2. Spread separation (REQ-UI-009, REQ-SPR-008 … REQ-SPR-011)

Spreads have their own engine desk (14-spreads §9), their own live topics, their own
statistics and one UI page. They follow the wealth plan their lane names (14-spreads §10).
Manual never offers spreads; Positions and Trade Logs never list them; single-leg stats never
count them. The Dashboard and Portfolio show one "Spreads" summary line each.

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
(on for live), link brokers, pair Telegram/email, import starter config → Dashboard.

**F2 Session start.** The Dashboard readiness strip turns green item by item: engine READY →
brokers synced → feeds live → option history warm. Automated entries stay blocked until all
are green, and the strip names what is missing and its scope (REQ-UI-011).

**F3 Automated single-leg trade.** Scanner fires → Veera Rules → VOG (INSUFFICIENT_DATA
rejects) → strike by delta → wealth model sizes on the live price → risk rails → entry →
fill → one protective target sell → shield (hard stop, time stop, max hold) → exit fill →
broker-zero → receipt → one wealth posting. Seen in: Tracking (decision) → Positions (open) →
Trade Logs (closed) → Portfolio (wealth).

**F4 Manual scalp.** Manual → instrument → delta → BUY, BUY → strip shows the order, then the
position → exit with `X` or the strip button. Manual orders reach the broker even with Dry
Run on; the armed button says so. Manual positions are USER_MANAGED unless TRG or
PROTECTION_ONLY was chosen.

**F5 Spread trade.** Spread Manager → Ticket → structure, side, delta, width → quantity from
the plan (lane) or entered (manual) → two-press confirm → one native combo → Open tab tracks
net, % of max, breach distance → exits close the combo → Logs tab → wealth posting tagged
SPREAD.

**F6 End-of-day review.** Trade Logs (what happened) → Tracking stats (what to change) →
Configuration draft → validate → apply. The new version applies to the next trade; open trades
keep their entry version (REQ-CFG-005).

**F7 Something breaks.** Broker down, feed stale or engine link lost → Dashboard turns amber
or red and names the cause → entries stop for that scope only → exits and protection continue
→ alert sent (REQ-UI-007, REQ-UI-011).

## 5. Actionable statistics (REQ-UI-037, REQ-UI-030, REQ-SPR-011)

Inputs: FINAL and REVISED receipts (latest revision) and Decision records, filtered by date
range and book. A win is a receipt with `net > 0`. Expectancy = Σ net ÷ trades.

| Stat | Definition | Decision it informs | Where |
|---|---|---|---|
| Strategy / scanner table | trades, win %, avg win, avg loss, expectancy, last-20 expectancy | Keep, tune or disable a scanner or lane | Tracking |
| Time window | win % and expectancy per 30-min entry bucket (ET) | Restrict trade windows | Tracking |
| Exit mix | count and avg net per exit reason (target, hard stop, time stop, max hold, manual, EOD) | Tune target % and shield levels | Tracking |
| Blocked signals | suppressed decisions per reason code, with share | Loosen or keep a gate | Tracking |
| VIX regime | win % and expectancy per VIX bucket at entry (< 15, 15–20, 20–25, ≥ 25) | Set the VIX gate | Tracking |
| Execution quality | avg slippage (fill − limit, in ticks) per broker; fill-to-protection p50/p99 | Change entry discount or broker | Tracking |
| Daily loss used | today's realized + open P&L vs `risk.max_daily_loss_owner` | Stop for the day | Dashboard |
| Plan vs actual | this week's actual vs plan target for the active plan | Size up, hold or reset | Portfolio |
| Spread table | per structure: trades, win %, avg credit kept %, breach count, exit mix | Tune width, delta and spread exits | Spread Manager → Tracking |

Not provided, by decision: weekday heatmap, donuts, conversion funnel (blocked-signals covers
it), GEX walls, max pain, IV rank, MFE/MAE scatter, AI-generated text.

## 6. Website concepts (intellectfinlab.com, read 2026-11-13)

| Concept on the site | V2 | Note |
|---|---|---|
| 0DTE on SPX, ES, SPY, NQ, QQQ, IWM | Yes | 11-market-data |
| VIX regime filter | Yes | Strategy rules, Tracking stat |
| 10-year yield (TNX) regime axis | **No** | Owner decision 2026-11-13: dropped. Remove from the site. |
| Scanner catalogue (MACD, EMA, Fib, SMI, ADX, ORB, VWAP …) | Yes, ported one by one | Claim a count only after the port is counted |
| Delta strike selection, liquidity gate | Yes | 12-signals |
| Veera Rules | Yes | Ported rule by rule |
| Single authority, one protective sell, broker-zero close, durable outbox | Yes | 06, 13; V2 names differ from V1 Python names |
| Rapid Shield / Day Shield | Yes, per position | Site copy is out of date (it says entry halt / daily ceiling) |
| Daily loss ceiling | Yes, as a risk rail | `risk.max_daily_loss_owner`, Dashboard stat |
| Multi-broker, one path | Yes | Non-IBKR automated fills to be proven live |
| Wealth plans, plan vs actual, compounding curve, milestones, trade diary | Yes | Portfolio, Trade Logs |
| Paper/live isolation, simulated trades never touch capital | Yes | 16-dry-run-modes |
| Manual-trade sovereignty | Yes | REQ-PRT-013 |
| Telegram and email alerts, live event feed, Trade Story | Yes | 17-alerts, Dashboard, Trade Logs |
| Hunter Gate, T1/T2/T3 targets, trailing stop, backtest pipeline, AI discovery, AI post-mortem | Not in V2.0 | Open owner decision; until decided, the site should not promise them for V2 |
| "<35 ms signal to fill" | Not claimed | Measured per broker, venue class A (03-latency) |

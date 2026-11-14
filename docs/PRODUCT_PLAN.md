# Intellect V2 — Product Plan (for owner review)

> **Superseded in part (2026-11-13).** The page map below was replaced by the V1 page set
> (ADR-0013, spec 28 §1). Spread separation, actionable statistics and Scalper Grade targets
> still apply as written in spec 28.

Status: APPROVED by the owner 2026-11-13 ("go ahead"), with the decisions in §9.
Date: 2026-11-13. Applied to the spec in docs/spec/28-product-and-pages.md and 01; wireframes in docs/ui/wireframes/.

This plan comes before the final spec. It fixes the product flow, the page map and who owns what.
The detailed spec and the wireframes are rewritten from it after approval.

---

## 1. Honest check: clean V2, or over-engineering again?

Partly over-engineered. The safety core is right; the surface area around it grew too big.

| Area | What we have now | Verdict |
|---|---|---|
| Safety core: one writer per trade, one protective sell, broker-zero close, exact money, journal first | Spec 07–10, 13, tested in the mock engine | **Keep.** This is the product. |
| Requirements | 208 REQs across 28 spec files | Reorganised: UI requirements rewritten per page (47), 6 added for spread separation, spread sizing and config levels. Now 226. On a second look the engine requirements each guard a real V1 failure, so they stay; the review starts at 28-product-and-pages instead. |
| API | 93 endpoints | Now 89: 10 options/analytics endpoints removed, spreads, stats, market context and dashboard added. Each remaining endpoint is one owner action or one read, so merging them would mix responsibilities. |
| Config | 157 field templates → 306 concrete fields, 13 sections | Too much for an owner. Split each section into **Basic** (shown) and **Advanced** (collapsed). Basic should fit on one screen per section. |
| Pages | 7 pages; spreads mixed into Manual and Positions | Wrong shape. Replaced by the 9-page map below. |
| Analytics | Heatmaps, donuts, funnel, attribution, MFE/MAE | Mostly decoration. Replaced by the actionable stats in §5. |
| Options intelligence | GEX walls, max pain, IV rank, Moxy aggregate | Keep only what a gate or a decision uses (VOG, Moxy per strike, expected move, VIX regime). The rest goes. |
| Venue latency classes A/B/C, signed content packs, receipt revisions UI | Spec 03, 24, 15 | Keep in the engine spec; remove from the UI except where an owner acts on it. |
| Mock scenarios | 24 + 20 instrument variants | Keep as regression tests. Show the owner 6–8 in a demo menu, not 44. |

Rule for every feature from here: **it must change a trading decision or protect money. Otherwise it is out.**

---

## 2. Responsibilities: one owner per thing

Each object lives on exactly **one** page. Other pages may show a count with a link, never a second copy of the table.

| Object | Owning page | Others may show |
|---|---|---|
| System readiness, broker/feed state, kill switch, Dry Run | Dashboard | Status chip in the header bar |
| Order ticket (single-leg), option chain, underlying chart | Manual (Scalper) | — |
| Open single-leg positions and their working orders | Positions | Count on Dashboard |
| Everything multi-leg: ticket, open spreads, spread orders, spread logs, spread stats | **Spread Manager** | One "Spreads" line on Dashboard and Portfolio |
| Accounts, cash, buying power, wealth plan vs actual, withdrawals | Portfolio | Today P&L on Dashboard |
| Signals: scanners, OSS, VOG decisions, why a signal did or did not trade, strategy/scanner stats | Tracking | Last signal on Dashboard |
| Closed single-leg trades, receipts, trade story | Trade Logs | Last 5 on Dashboard |
| All settings, versions, rollback | Configuration | — |

**Spread separation is a product rule and an engine rule, not only a UI rule:**
- Spread trades carry `structure ≠ SINGLE` and are owned by the Spread Desk in the engine (own lifecycle, own exits: take-profit, stop, EOD, breach).
- Positions, Trade Logs and Tracking stats never include a spread. Spread Manager never includes a single-leg trade.
- Single-leg shields (Rapid/Day) never act on a spread leg. Spreads close only as one combo; the engine never legs out.

---

## 3. Page map (9 pages)

| # | Page | One job | Main contents |
|---|---|---|---|
| 1 | **Login** | Get the owner in safely | Username, password, optional TOTP. First-run wizard once (owner, mode, brokers, alerts). |
| 2 | **Dashboard** | "Is it safe, and how is today going?" in 5 seconds | Readiness strip (brokers, feeds, engine, Dry Run, kill switch); today P&L, open positions, open spreads, working orders; daily loss vs limit; live event feed; last 5 closed trades; alerts needing attention. Replaces Health. |
| 3 | **Manual (Scalper Grade)** | Place one single-leg option trade fast and correctly | Instrument tabs SPX→SPY→ES→NQ→QQQ→IWM; underlying chart; chain with delta, bid/ask width, Moxy marker; ticket (delta preset, entry → target, qty from capital, TRG, LMT/MKT); preflight confirm; working orders and positions strip for **this instrument only**. No spreads. |
| 4 | **Positions** | Manage open single-leg exposure | Hero: net P&L, positions, working, if-targets-fill, time left. One table: position, protection badge (covered / gap / none), shield and next rule with ETA, policy, Limit / Market exit, Modify / Cancel. Flatten all, cancel all. |
| 5 | **Spread Manager** | Everything about multi-leg trades | Tabs: **Ticket** (credit spread, iron condor, straddle, strangle; width, delta, net, max loss) · **Open** (combos, legs, net now, % of max, breach distance, close) · **Tracking** (spread lane signals and stats) · **Logs** (closed spreads with legs and P&L). |
| 6 | **Portfolio** | Where the money is and whether the plan is on track | Broker accounts (net liq, cash, BP, today); wealth plan: week, plan vs actual, compounding curve, weekly milestones, withdrawal; book vs sizing capital explained in one line. |
| 7 | **Tracking** | Why trades happen or not, and what to change | Scanner board (scanner × symbol, on/off, last fire, cooldown); signal tape; VOG decisions with named reasons; strike chart workspace; actionable stats (§5). |
| 8 | **Trade Logs** | The record of every closed single-leg trade | Filterable table (date, instrument, strategy/scanner, book LIVE/PAPER/DRY, result); row opens Trade Story: every state change, fills, fees, net, exit reason, greeks at entry, scanner that fired. Export CSV. |
| 9 | **Configuration** | Change behaviour safely | Sections: Brokers & Routing · Instruments · Scanners · Strategies (Veera Rules, shield, targets, wealth plan) · Shields · Spreads · Wealth Models · Risk · Alerts · Mode · Updates & Backups. Basic/Advanced split; draft → validate → apply; versions and rollback. |

Removed as separate pages: Options (folded into Tracking and Manual), Analytics (replaced by §5 in Tracking), Health (folded into Dashboard; deep diagnostics stay one click away inside Dashboard).

---

## 4. Product flows

**F1 First run.** Install → Login creates the owner → wizard: environment (paper), Dry Run (on for live), link brokers, pair Telegram/email, import starter config → Dashboard.

**F2 Session start.** Dashboard readiness strip goes green item by item: engine READY → brokers synced → feeds live → option history warm. Automated entries are blocked until all are green, and the strip names what is missing.

**F3 Automated single-leg trade.**
Scanner fires → Veera Rules → VOG (INSUFFICIENT_DATA rejects) → strike by delta → wealth model sizes on the live price → risk rails → entry order → fill → one protective target sell → shield watches (hard stop, time stop, max hold) → exit fills → broker-zero confirmed → receipt → wealth posting once.
Owner sees it in: Tracking (signal and decision), Positions (open), Trade Logs (closed), Portfolio (wealth).

**F4 Manual scalp.** Manual → pick instrument and delta → ticket shows entry, target, qty, cost → preflight dialog lists checks → BUY → position appears on Positions as USER_MANAGED unless TRG/protection was chosen. Manual orders reach the broker even with Dry Run on, and the dialog says so.

**F5 Spread trade.** Spread Manager → Ticket → structure and width → one native combo order → Open tab tracks net, % of max, breach distance → exits by take-profit / stop / EOD / breach as one combo → Logs tab. Nothing appears in Positions or Trade Logs.

**F6 End-of-day review.** Trade Logs (what happened) → Tracking stats (what to change) → Configuration draft → validate → apply. The new version applies to the next trade; open trades keep their entry version.

**F7 Something breaks.** Broker down, feed stale or engine link lost → Dashboard turns amber/red and names the cause → entries stop for that scope only → exits and protection continue → alert sent. The owner never has to guess which component failed.

---

## 5. Actionable stats (the only analytics kept)

Each stat is listed with the decision it drives. Anything without a decision is dropped.

| Stat | Where | Decision it drives |
|---|---|---|
| Per strategy/scanner: trades, win %, avg win, avg loss, expectancy ($/trade), last-20 trend | Tracking | Keep, tune or disable a scanner/strategy |
| Win % and expectancy by entry time window (30-min buckets) | Tracking | Restrict trade windows (e.g. lunch) |
| Exit mix: target / hard stop / time stop / max hold / manual, with avg P&L each | Tracking | Tune target % and shield settings |
| Blocked signals by reason (VOG reason, cooldown, risk, feed) | Tracking | Loosen or keep a gate |
| Win % by VIX regime at entry | Tracking | Set the VIX gate |
| Slippage (fill vs limit) and fill-to-protection time | Tracking | Change entry discount or broker |
| Daily P&L vs daily loss limit | Dashboard | Stop for the day |
| Plan vs actual for the week | Portfolio | Size up, hold, or reset the plan |
| Spread: win %, avg credit kept, breach count, exit mix | Spread Manager → Tracking tab | Tune width, delta and spread exits |

Dropped: weekday heatmap, donuts, conversion funnel (blocked-by-reason covers it), GEX/max pain, IV rank, MFE/MAE scatter (may return later if target tuning needs it).

---

## 6. intellectfinlab.com coverage check

Read on 2026-11-13. "Mismatch" means the site describes something V1 no longer does, or V2 does differently. Those need a product decision or a copy change before launch.

| Marketed concept | V2 home | Status |
|---|---|---|
| 0DTE, SPX · ES · SPY · NQ · QQQ · IWM | Engine, Manual, Config | Covered |
| VIX regime filter | Strategies / Risk, Tracking stat | Covered |
| **TNX (10-yr yield) as second regime axis** | — | **Gap.** Not in the V2 spec. Add as a data-only instrument, or remove from the site. |
| 80+ technical scanners (MACD, EMA, Fib, SMI, ADX, ORB, VWAP …) | Scanners + Tracking scanner board | Partly. V2 has a scanner rule builder and OSS; the V1 catalogue still has to be ported. Do not claim a V2 count until ported and counted. |
| Delta-precision strike selection, liquidity gate | Engine, Manual | Covered |
| Veera Rules (10 confirmation rules) | Strategies config, Tracking decisions | Covered in pipeline; the rule list must be ported one by one. |
| **Hunter Gate / Hunter Loop modes** | — | **Gap.** Not in the V2 spec. Confirm it is still used. |
| **T1 / T2 / T3 profit targets** | — | **Gap.** V2 has one target %. Confirm whether multi-target exits are wanted. |
| Rapid Shield / Day Shield | Shields, Positions badges | **Mismatch.** Site says Rapid "halts new entries" and Day is a "session daily loss ceiling". In V1 (since 2026-10-31) both are per-position shields; the daily loss ceiling is a risk rail. Fix the copy. |
| **Position Guard trailing stop** | — | **Mismatch.** Trailing/ratchet rules were removed from V1 on 2026-10-31. Remove from site or decide to bring back. |
| Single authority, single-sell invariant, ≤2 s fill-to-protection, durable outbox, broker-zero close | Engine core | Covered (V2 targets much less than 2 s). Site names V1 Python components; copy must change for V2. |
| 12-stage lifecycle state machine | Engine | **Mismatch.** V2 uses 7 trade states. Copy change. |
| Multi-broker, one path (IBKR, Tastytrade, Schwab, Tradier) | Engine, Config | Covered. Real non-IBKR automated fills still unproven. |
| "<35 ms signal to fill" | Dashboard latency | **Unproven claim.** Broker legs must be measured per broker before stating a number. |
| Wealth models, plan vs actual, compounding curve, weekly milestones, trade diary | Portfolio, Trade Logs | Covered |
| Paper/live isolation; simulated trades never touch the capital ladder | Mode, DRY book | Covered |
| Manual-trade sovereignty (USER_MANAGED) | Engine, Positions | Covered |
| Telegram + email alerts | Alerts | Covered |
| Live event feed | Dashboard | Covered |
| Trade Story | Trade Logs | Covered |
| Scanner leaderboard, scanner × symbol board | Tracking | Covered (from paper/live results, not backtests) |
| **Backtest validation pipeline (2-yr replay, 8 gates)** | — | **Gap.** Not in V2 scope. |
| **AI Discovery Engine (RandomForest pattern search)** | — | **Gap.** Not in V2 scope. |
| **Post-mortem AI recommendations** | — | **Gap.** Was dropped from V2. The Tracking stats give the same facts without AI text. |

---

## 7. What happens to the work already done

| Item | Action |
|---|---|
| Safety-core spec (lifecycle, protection, ledger, money, identities) | Keep; edit to match this plan |
| Mock engine core (market sim, order authority, tick grid, money, wealth, 79 unit tests passing) | Keep |
| UI DNA (tokens, cards, chips, dialogs) | Keep |
| 7 pages written on 2026-11-13 | Rework into the 9-page map; spreads move out to Spread Manager |
| Old wireframes (`docs/ui/wireframes/`) | Replace with 9 new wireframes after this plan is approved |
| Phase 2 Rust engine | Not started; unchanged |

Honest status of the current code: typecheck, lint and 79 unit tests pass. The browser run of the 7 pages was interrupted and is **not verified**. The page work since the last commit (`812f263`) is uncommitted.

---

## 8. Order of work after approval

1. Owner approves this plan and answers the open questions (§9).
2. Rewrite the spec by page and flow, with the trimmed requirement, API and config counts. Run `check-spec`.
3. Wireframes for the 9 pages (Login, Dashboard, Configuration, Manual/Scalper, Portfolio, Positions, Spread Manager, Tracking, Trade Logs) → owner review.
4. Build the clickable React/TypeScript prototype on the mock engine, page by page, with browser screenshots for each.
5. STOP for `UI_PROTOTYPE_APPROVED`.

---

## 9. Owner decisions (2026-11-13)

1. **Tracking** — accepted as the signals and strategy page (scanners, decisions, strike charts, actionable stats).
2. **Spread money** — spreads follow the wealth plan their strategy config selects: that plan sizes them and receives their P&L (REQ-SPR-009). Manual spreads post to the plan chosen in the ticket (REQ-SPR-010).
3. **TNX** — dropped. Remove it from the website.
4. **Scalper Grade** — the fastest, friendliest execution experience: two presses to trade, live preflight, inline confirm, keyboard-complete, measured press-to-ack (28-product-and-pages §3).
5. **Still open** — Hunter Gate, T1/T2/T3 targets, trailing stop, backtest pipeline, AI discovery and AI post-mortem. Not in V2.0 until decided.

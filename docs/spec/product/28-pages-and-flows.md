# 28 — Product, Pages and Flows

This file is the product contract for the UI; 01 holds the SHALL statements, and the running UI
in `ui/` is the reference layout.

Rule for every feature: **it changes a trading decision or protects money, or it is out.**

## 1. Page map and ownership (REQ-UI-002, REQ-UI-008, ADR-0013, D-13)

**Chosen 2026-11-14 (D-13 option (a)); the page set is unchanged by the update of 2026-12-23.**
The owner compared three new V2 designs with V1 and chose V1's page set on the V2 engine (`ui/`).
Pages that are not in V2.0 (01 §1) are not in the sidebar.

| # | Page (V1 name) | One job | Owns (full tables live only here) | Replaces prototype page |
|---|---|---|---|---|
| — | Login (not in the sidebar) | Get the owner in safely | Session, first-run wizard | Login |
| 1 | Dashboard (landing) | "Is it safe to trade, and why not?" | Readiness, feeds, venues, invariants, Diagnostics, kill switch, Dry Run | Dashboard |
| 2 | Options (Options Intelligence, D-36) | "What is the option chain saying, and is the history behind it enough to trade on?" | Today's signal, IV regime, expected move, put/call ratio, gamma exposure, strike zones, the Moxy aggregate and option data quality, per instrument (context only; it sends no order; 11 §6) | Options Intelligence |
| 3 | Trade Story | Why each trade happened or did not | Decisions (scanner board, signal tape, decision log with every gate, the market-context strip), Trade Story drawer, live trade timeline | Tracking (decisions part) |
| 4 | Portfolio | Where the money is | Broker accounts, risk summary | Portfolio |
| 5 | Positions | Manage open single-leg exposure | The working single-leg orders, in a panel of their own, and the single-leg positions | Positions |
| 6 | Wealth | Where the book stands against the plan | The tracker: wealth plans, the ladder as a hypothetical target line, wealth journal, withdrawals. The projection from the owner's own closed trades. The stage capital, what of it is in use and what is free, as upper bounds under the risk settings (ADR-0042, REQ-UI-033, REQ-WM-016) | Wealth |
| 7 | Analytics | What to change | Actionable statistics and attribution (statistics only: the trade list lives in Portfolio and Trade Story, REQ-UI-038) | Trade Logs + Tracking (stats part) |
| 8 | Manual | Place a trade as fast and safely as possible | Underlying chart, option chain, ticket (single-leg; a spread ticket is optional, REQ-UI-015) | Manual |
| 9 | Spreads (Spread Command Center) | Everything multi-leg after entry | Open spreads, spread orders, spread history, spread stats | Spread Manager |
| 10 | Config | Change behaviour safely | All settings, versions, rollback; Connect; the Scanner & Strategy Studio (A18) | Configuration |

Sidebar order: Dashboard, Options, Trade Story, Portfolio, Positions, Wealth, Analytics, Manual,
Spreads, Config (REQ-UI-002). The landing page after login is the Dashboard. Other pages may show
a count or a 1–5 row summary that links to the owner (REQ-UI-008).

The global top bar shows once, for every page: brand, environment, engine link, Dry Run, alerts,
clock and session controls (REQ-UI-004), and the safety state (REQ-UI-058, A19). In simulator
mode it also carries the session player (REQ-UI-046, A13).

What the update of 2026-12-23 changed on a page:

| Page | Change | Requirement |
|---|---|---|
| Every page | Instrument tabs and lists name SPX, SPY and QQQ; VIX is shown as analytics only and never in a ticket | REQ-G-004, REQ-UI-015 |
| Top bar | Safety state: nothing extra in NORMAL, `DEGRADED` with its scope and reason, `HALTED` with the cause and a Resume control that asks for re-authentication | REQ-UI-058, 16 §7 |
| Top bar, simulator mode | Session player: choose a recorded or synthetic session, play, pause, step. Events drawer with the event stream | REQ-UI-046 |
| Wealth | Tracker and projection. The ladder and the projection are labelled hypothetical; with too few closed trades the projection reads "not enough trades". Book capital and broker buying power are separate numbers. The stage figures were added by ADR-0042 (below) | REQ-UI-033, REQ-WM-015, REQ-WM-016 |
| Config → Connect | Two broker cards, IBKR and tastytrade, each with one button. A connect attempt reports the stage it reached (reach, authenticate, entitlements, accounts found) and the exact reason for a failure | REQ-G-003, REQ-UI-041 |
| Config → Studio | Four states: Draft, Active, Paused, Archived. The action is Archive; Restore creates a new Draft. Every strategy version shows whether it is approved for live entries, and reads `DRY RUN ONLY` without approval | REQ-STU-001, REQ-STU-010, REQ-UI-059 |

What ADR-0040 changed on a page:

| Page | Change | Requirement |
|---|---|---|
| Portfolio | The curve is named **trade results**, not account growth or account value: the running final result of the account's closed trades since the first trade the journal holds. A line under it says that deposits and withdrawals are not in it (19 §4) | REQ-ACC-004, REQ-DRY-004 |
| Positions, Trade Story | A rejected order shows the reason and, beside it, the broker's own text | REQ-A-018 |
| Trade Story, Analytics | VIX at entry from the trade's own record, "—" when it was not known | REQ-UI-037 |
| Config → Studio | The Archive confirmation says what Archive does: the definition stops at once and its history stays | REQ-STU-010, REQ-STU-012 |

What ADR-0041 changed on a page:

| Page | Change | Requirement |
|---|---|---|
| Positions | An exit that has not closed shows its step, its round and what it waits for, with the order that holds it (19 §4) | REQ-PRT-011 |
| Positions | A protective sell that is retried slowly or cannot be placed shows the broker's reason, the next try, and whether a hard stop is armed | REQ-PRT-001 |
| Positions | A position the owner manages carries the line "Intellect does not sell this position before the close" on the contract's expiry day. For SPY and QQQ it adds that an option in the money can be exercised | REQ-ACC-013, REQ-PRT-013 |
| Positions | The owner's own exit order over a stop that stood before it is marked: the stop is breached and this order is the only sell. The form says that a later stop replaces the order | REQ-PRT-011 |
| Positions | The confirmation of a cancel says that the position moves to "You manage", and, when an exit runs, that this exit stops. The one for all orders names the exits that go on (19 §4) | REQ-PRT-013 |
| Positions | A sale at the broker that no trade owns asks which trade was sold (19 §4) | REQ-PRT-017 |

What ADR-0042 changed on a page:

| Page | Change | Requirement |
|---|---|---|
| Wealth | The stage capital with its week and milestone, what of it is in use and what is free, each labelled "Upper bound under the risk settings"; for an unknown stage the cause, and that automated entries on this plan in this environment are blocked (15 §3a) | REQ-UI-033, REQ-WM-015 |
| Wealth | The page shows the book of the environment in force and names that environment. A paper book is called practice and never real money | REQ-WM-003 |
| Wealth | The owner opens a plan's book here. Opening, adjusting, resetting and repairing ask for re-authentication (21 §5). An opening and a reset are refused while a trade on the plan is unfinished (15 §6), and the page names the trades. The reset dialog shows the book capital of that moment and says that the held money of the weeks before is traded again. The withdrawal dialog shows the plan's figure as the planned amount | REQ-WM-013, REQ-WM-014 |
| Trade Story | A sized Decision shows the plan step: plan, week, milestone, stage capital, what was in use, both quantities and which one decided; or "plan not connected"; or the cause of an unknown stage | REQ-SIG-006, REQ-UI-052 |
| Manual, Spreads | The ticket names the wealth plan the trade counts toward, by default the active plan, or none, and shows the plan's free capital as information. It changes no quantity. While the plan's book is not opened, the ticket says that the result will not count | REQ-SPR-010, REQ-RSK-007 |
| Positions, Manual | While the broker has not said what is held, Flatten asks: "The broker has not confirmed what you hold. If you already sold there, this sale opens a short position." Flatten all, also by its key, asks once with the same words and names each position that waits for this reason. Without the yes these wait, and the others are sold. When a position begins to wait for this reason after the command was given, the page asks then, by itself, once for all that wait (ADR-0056) | 13 §5c |
| Positions, Manual | Modify of an automated entry shows a larger quantity and a higher limit as disabled, with the reason: "The engine sized this entry. To buy more, place your own order beside it. To pay more, cancel it and place your own order." | REQ-UI-025, REQ-RSK-001 |
| Config | The setting for the weekly roll day is gone; a week completes with a posting | REQ-WM-013 |

What ADR-0057 changes on a page:

| Page | Change | Requirement |
|---|---|---|
| Positions, Manual | Before the owner hands a position back to Intellect, the page says when a rule is due already: "Intellect judges this position by its rules at once. One of them is due now, so it can be sold right away" (13 §5c) | REQ-PRT-013 |
| Manual | The pill for the spread width in the option chain shows the gap between bid and ask itself, and no letter T, M or W until the owner names the two limits | REQ-UI-016 |
| Config | The confirmation of an archive names the money at risk in the open trades of the definition, or "—" with the reason (19 §4) | REQ-STU-012 |

What ADR-0047 changed on a page:

| Page | Change | Requirement |
|---|---|---|
| Dashboard, Trade Story, Options | The market context is on the Options page and on the Decisions tab. The Dashboard shows option-data readiness and one link to the Options page | REQ-UI-036 |
| Positions | Working Orders is a panel of its own above the positions | REQ-UI-026 |
| Config | Every name and explanation comes from the words file (18). Before Apply, Restore and the apply of an import the page shows the engine's check: what changes, when it takes effect, and first the changes that need the password, with the reason (19 §4) | REQ-UI-040, REQ-RSK-008 |
| Every page | The top bar counts the alerts that wait for the owner and opens the inbox. The Login page shows only their number | REQ-UI-061, REQ-UI-013 |
| Every page | A time is shown in ET. Only a field that sets a time in another zone shows that zone, with its name | REQ-UI-047 |

### 1b. V2 additions to the V1 shell (REQ-UI-049)

These features from the V2 prototype change a decision or protect money, and V1 lacks them.
Each is added in V1's visual language; none changes V1's layout beyond its own panel.

| # | Addition | Page | Requirement | Proven in |
|---|---|---|---|---|
| A1 | Permanent `SIMULATED DATA — NO LIVE TRADING / NO MESSAGES SENT` banner whenever the engine runs on simulated or replayed data | all | REQ-UI-005 | M0; again in M1 on the engine |
| A2 | Engine-link-lost banner with time since data froze; command controls disabled | all | REQ-UI-007 | M1 |
| A3 | Readiness strip that names what blocks entries and its scope | Dashboard | REQ-UI-011 | M1; the state of each broker M2 |
| A4 | Decisions tab: scanner board, signal tape, decision log with each gate's PASS/FAIL/SKIP, values and VOG reasons | Trade Story | REQ-UI-034, REQ-UI-035 | M1 |
| A5 | Actionable statistics (§5), each with the decision it informs | Analytics | REQ-UI-037 | M1 |
| A6 | Receipt status PROVISIONAL / FINAL / REVISED / VOID on every closed trade | Portfolio, Trade Story | REQ-UI-038 | M1 |
| A7 | Protection badge (covered, partial n/m, none with reason), shield next rule with ETA, policy menu | Positions | REQ-UI-026 | M1 |
| A8 | Order truth: SENT → WORKING → FILLED, press-to-ack ms, OrderTrace drawer | Manual, Positions | REQ-UI-020, REQ-UI-048 | M1 |
| A9 | Spread exits shown as armed rules with trigger levels (not "NO EXIT"), max loss, breakevens, short-strike distance in points and expected moves | Spreads | REQ-UI-029 | M4 |
| A10 | Book capital and broker buying power as two separate numbers; on Wealth the stage capital, in use and free, as upper bounds under the risk settings | Wealth, Portfolio | REQ-UI-033, REQ-WM-003 | M1 for the buying power on Portfolio; the two numbers side by side and the stage capital M6 |
| A11 | Engine-side vs broker-side protection notice while exposure is open | Positions, top bar | REQ-REL-013 | M1 |
| A12 | Config forms generated from the manifest: plain-English names, essentials first, one Review & save, History and rollback | Config | REQ-UI-040 | M0; again in M1 on the engine |
| A13 | Session player (choose a recorded or synthetic session, play, pause, step) and events drawer, in simulator mode only | all | REQ-UI-046 | M1 |
| A15 | Trade Story: ConfigReceipt and configured-versus-executed comparison with adjustments | Trade Story | REQ-UI-052, REQ-CFG-009 | M1 |
| A16 | Wealth: weekly Plan Statement, plan-versus-actual dollars per ladder row, journey state | Wealth | REQ-UI-052, REQ-WM-011, REQ-WM-012, REQ-WM-013 | M6 |
| A17 | Option-history readiness per instrument on the Dashboard; fill progress and blocking reason on Manual after a switch | Dashboard, Manual | REQ-UI-053, REQ-MD-021, REQ-MD-022 | M1 on the replayed instruments; all instruments, and Manual after a switch, M2 |
| A18 | Scanner & Strategy Studio in Config (P0): list with lifecycle badges (Draft, Active, Paused, Archived), a visual rule builder generated from the rule catalogue, Validate → Preview → Apply with the acknowledged version, create / duplicate / rename / pause / resume / archive / restore, an archive confirmation showing what the engine reports as affected, and a live-approval badge on every strategy version (`DRY RUN ONLY` without approval) | Config | REQ-STU-002, REQ-STU-003, REQ-STU-006, REQ-STU-012, REQ-UI-059 | M1; the live approval M3 |
| A14 | Manual route badge next to BUY/SELL and on every order row; `AUTO: …` Dry Run chip; red `REAL ORDER` confirmation for a live account | Manual, Positions, top bar | REQ-UI-050 | M1; the red `REAL ORDER` with the first live link, M5 at the latest |
| A19 | Safety state in the top bar: `DEGRADED` with scope and reason, `HALTED` with the cause and a re-authenticated Resume control | top bar | REQ-UI-058 | M1 |

"Proven in" names the milestone that builds the part whole, on the engine, with its end-to-end test; it is an
exit condition of that milestone (REQ-UI-049, 27, ADR-0048). "M0" means that the page on simulated data had
it already.

### 1c. V1 behaviour kept on purpose

- The Manual page may offer V1's spread ticket (SINGLE / MULTI); V2 offers it on the Spreads
  page as Quick spread (REQ-UI-009, REQ-UI-015, REQ-UI-028). Open spreads, spread orders and
  spread history are tables only in Spreads; Manual shows V1's one-line "Spread positions &
  orders" strip that links there (REQ-UI-009). The engine-side Spread Desk separation
  (14 §9) is unchanged.
- Where a REQ-UI statement describes a prototype control, the V1 control satisfies it when
  the behaviour is the same; each case has its end-to-end test (REQ-TEST-010).

## 2. Spread separation (REQ-UI-009, REQ-SPR-008 … REQ-SPR-011)

Spreads have their own engine desk (14 §9), their own live topics, their own
statistics and one owning page (Spreads). Their results count toward the wealth plan chosen in
the ticket, by default the active plan, or toward none (REQ-SPR-010, 14 §10). Positions and Analytics never list spreads; single-leg stats never count
them. Manual carries a one-line summary and may offer V1's spread ticket (REQ-UI-009); the
Dashboard and Portfolio show
one "Spreads" summary line each.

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

Preflight runs continuously (REQ-UI-018): venue ready, kill switch, safety state, feed fresh,
tick grid, fat-finger band, max quantity, max positions, position cost and broker buying power.
The RiskAuthority checks the owner's quantity against every rail except the per-trade risk
budget, which the ticket shows as information (30 §6), and never resizes it (REQ-RSK-007). The single-use preflight token (REQ-API-006) is refreshed in the background, so
pressing BUY never waits on a round trip.

## 4. Product flows

**F1 First run.** Install → Login asks for a new password → the recovery code, shown once → the
set-up list, every line optional: try a sample day, install the starter templates, connect a broker,
get alerts → Dashboard (REQ-REL-005). The steps are in 25 §2. Without a paper account the first run ends
with paper Dry Run ON and the paper manual route SIM (16 §4a).

**F1a No broker linked.** The app runs as a simulator only (REQ-G-003). The banner of REQ-UI-005 stands.
A page that is empty because something is not set up yet says so and links to the next step (REQ-UI-060):

| Page | Next step it names |
|---|---|
| Dashboard, Options, Positions, Portfolio, Trade Story, Analytics, Manual | Try a sample day; from M2 also "Connect a broker" |
| The Studio in Config | Install the starter templates, or create a definition |

The sample day plays the shipped templates or, once a strategy is ACTIVE, the owner's own (33 §5).
Spreads and Wealth follow with their milestones (M4, M6). "No broker linked" is read from `venues.list`, from
its two brokers alone: the simulator that it names while a session is loaded is no broker (19 §4, ADR-0060). It is shown as a
fact, not as a fault.

**F2 Session start.** The Dashboard readiness strip turns green item by item: engine READY →
brokers synced → feeds live → option history warm. Automated entries stay blocked until all
are green, and the strip names what is missing and its scope (REQ-UI-011). Until then the top
bar reads `DEGRADED` with that scope (REQ-UI-058). With a live account linked, the app starts in
Dry Run and waits for the owner's Go Live (REQ-UI-051).

**F3 Automated single-leg trade.** Scanner fires → Veera Rules → strike by delta → VOG
(INSUFFICIENT_DATA rejects) → TradeProposal → the RiskAuthority sizes it from the risk settings
and applies the rails, then lowers it to what the plan's free capital allows (a size below one
contract ends as NO_TRADE, 30 §3, §3a) → ApprovedIntent →
entry → fill → one protective target sell → shield (hard stop, time stop, max hold) → exit fill →
broker-zero → receipt → one wealth posting. The wealth plan never raises a size and never forces a
trade; it receives the result (REQ-WM-015). A strategy version without the owner's live approval runs this path in Dry
Run only (16 §8). Seen in: Trade Story (decision) → Positions (open) → Analytics (closed) →
Wealth (tracker).

**F4 Manual scalp.** Manual → instrument → delta → BUY → confirm (destination shown: account
or 🧪 SIM, red `REAL ORDER` for a live account) → strip shows the order with its destination,
then the position → exit with `X` or the strip button. Manual orders follow the manual route,
not Auto Dry Run (16 DRY-9). Manual positions are USER_MANAGED unless TRG or PROTECTION_ONLY
was chosen. With TRG off the ticket says that nothing will protect the position. An entry is always a limit order
(30 §6, ADR-0056; the owner decides).

**F5 Spread trade.** Spreads (Quick spread, REQ-UI-028) or Manual (MULTI ticket) → structure,
side, delta, width → quantity entered by the owner and checked by the RiskAuthority
(REQ-SPR-010) → two-press
confirm → one native combo → Spreads tracks
net, % of max, breach distance → exits close the combo → Spreads history → wealth posting
tagged SPREAD.

**F6 End-of-day review.** Analytics (what happened, what to change) →
Configuration draft → validate → apply: one draft, one new version. Each changed setting takes
effect by its class (18 §Activation); open trades keep their entry version (REQ-CFG-005).

**F7 Something breaks.** Broker down, feed stale or engine link lost → the Dashboard turns
amber or red and names the cause, and the top bar reads `DEGRADED` with the scope → entries stop
for that scope only → exits and protection continue → alert sent (REQ-UI-007, REQ-UI-011,
REQ-SAF-003). A HALT-tier fault latches `HALTED`: the top bar names the cause, exits and
protection continue, and entries stay off until the owner's re-authenticated Resume
(REQ-SAF-002, REQ-UI-058).

**F8 A strategy reaches live.** Register the hypothesis (REQ-RSH-004) → backtest on recordings
(33) → run the version forward in Dry Run or on paper for the minimum sessions and trades
(REQ-RSH-007) → the owner opens the approval dialog in the Studio, which lists the study, the
out-of-sample report and the forward report, and approves with re-authentication (REQ-RSH-006,
REQ-UI-059) → Go Live for the session (REQ-DRY-010). Until then the Studio labels the version
`DRY RUN ONLY`. No backtest, model or assistant approves a strategy, and no screen states an
expected profit (REQ-RSH-008).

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
| Daily loss used | the loss counted today, open losses less today's realized result (30 §4), vs `risk.max_daily_loss_owner` | Stop for the day | Dashboard |
| Plan vs actual | this week's actual vs plan target for the active plan | See whether the book is ahead of or behind the plan; this comparison changes no size (REQ-WM-015) | Portfolio |
| Spread table | per structure: trades, win %, avg credit kept %, breach count, exit mix | Tune width, delta and spread exits | Spreads |
| Spreads account (D-38) | booked-P&L curve over a chosen range; win rate, profit factor, expectancy, average win and loss, best, worst, maximum drawdown, streak, average hold, trades; splits by direction, structure, exit and width | See which structures, directions and widths earn, and how deep the worst fall was | Spreads |

Analytics also keeps V1's Wealth Journey panel, strategy performance table, Win/Loss / Exit Type / Direction donuts, quick stats, equity curve, risk and streaks,
and attribution by VIX and hour (owner-approved trim, 2026-11-13).

Not provided in V2.0 (D-14): weekday heatmap, conversion funnel
(blocked-signals covers it), timing-intelligence grid, daily system report, MFE/MAE excursion
panel, AI postmortem, per-trade bar chart, trade heatmap, hold-time histogram, regime
attribution, an HTML export of the single-leg trades (the spread history keeps its own,
REQ-UI-031). GEX walls, max pain and IV rank are still computed by the engine
(REQ-MD-010) and shown on the Options page (D-36, REQ-UI-036, REQ-UI-055).

## 6. Website concepts (intellectfinlab.com, read 2026-11-13)

| Concept on the site | V2 | Note |
|---|---|---|
| 0DTE on six instruments | SPX, SPY and QQQ; VIX for analytics only | REQ-G-004. ADR-0023 excludes ES, NQ and IWM; remove them from the site |
| VIX regime filter | Yes | Strategy rules, Analytics stat |
| 10-year yield (TNX) regime axis | **No** | Owner decision 2026-11-13: dropped. Remove from the site. |
| Scanner catalogue (MACD, EMA, Fib, SMI, ADX, ORB, VWAP …) | Yes, for the conditions of the rule catalogue (12 §9.2), ported one by one. Fib and SMI have no condition there and are not offered | Claim a count only after the port is counted; remove Fib and SMI from the site until a condition exists |
| Delta strike selection, liquidity gate | Yes | 12 |
| Veera Rules | Yes | Ported rule by rule |
| Single authority, one protective sell, broker-zero close, durable outbox | Yes | 06, 13; V2 names differ from V1 Python names |
| Rapid Shield / Day Shield | Yes, per position | Site copy is out of date (it says entry halt / daily ceiling) |
| Daily loss ceiling | Yes, as a risk rail | `risk.max_daily_loss_owner`, Dashboard stat |
| Multi-broker, one path | Yes: IBKR and tastytrade (REQ-G-003) | tastytrade is certified in its sandbox first, then by owner-approved smallest-size live orders (REQ-TEST-005) |
| Wealth plans, plan vs actual, compounding curve, milestones, trade diary | Yes, as a tracker, and the reached stage as an upper bound of a trade's size | Wealth, Analytics. A plan is a hypothetical objective, never an expected return, and never raises a size or forces a trade (REQ-WM-001, REQ-WM-015) |
| Paper/live isolation, simulated trades never touch capital | Yes | 16 |
| Manual-trade sovereignty | Yes | REQ-PRT-013 |
| Telegram and email alerts, live event feed, Trade Story | Yes | 17, Dashboard, Trade Story |
| Backtest pipeline | Yes | 32, 33. Every result is shown with its sample size and uncertainty; none is an expected profit (REQ-RSH-008) |
| Hunter Gate, AI discovery, AI post-mortem | Not in V2.0 | 01 §1; the site should not promise them for V2 |
| T1/T2/T3 partial targets, trailing stop | Not in V2.0 | A trade has one target plus the shields. Both are registered as hypotheses (32 §7) and return only with a study and an ADR (ADR-0035); the site should not promise them |
| Automated spread strategies | Not in V2.0 | Spreads are entered by the owner (D-05, 14 §8) |
| The "<35 ms" speed claim | Not claimed as a fill time | 35 ms is the p99.9 budget from a validated signal to the broker transport handoff (REQ-PERF-001, 03). Acknowledgement and fill times are measured per broker and never promised (REQ-PERF-007) |

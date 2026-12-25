# ADR-0042 — The plan stage names the capital of a trade, under the risk limits

> **Amended by ADR-0047 on 2026-12-24**: the texts of its reason codes follow the writing rule of 05 §5. The owner renewed the freeze with that record the same day (D-66). Where the two differ, the later record wins.

**Status:** Accepted — owner decision D-58 (2026-12-24, CR-31, way (b)). It also
writes the text of CR-62, CR-63, CR-64 and CR-65, which D-54 accepted, because the stage has no
meaning without them. **The owner renewed the freeze with this record on 2026-12-24**
(decision D-61).
**Review:** three independent reads on 2026-12-24 by a model that did not write it. The first read an
earlier text of the rule and said no: one blocker, ten majors, seven minors. The second read the page
texts and the sections A to E and said not yet: no blocker, three majors, nine minors. The third read the
corrected text and said yes after its corrections. This text holds the corrections of all three; the
corrections of the third are in its own words.
**Changes the wording of ten requirements:** REQ-RSK-002, REQ-RSK-008, REQ-SIG-004, REQ-SPR-010,
REQ-WM-003, REQ-WM-013, REQ-WM-014, REQ-WM-015, REQ-RSH-003 and REQ-UI-033. None is added or retired.
**Amends:** ADR-0024 (points 1, 2, 4, 5 and 7), ADR-0016 (its note on sizing) and ADR-0037 (its
section B, for CR-64).
**Keeps unchanged:** every risk setting and its bounds, the sizing formula of 30 §3, every rail, the
manual quantity, protection, exits and the ladder files.

## Context
ADR-0024 took sizing away from the wealth plan, because the earlier text let a target decide
exposure: it put the whole plan capital into one trade, rounded up, and credited losses back so that
size did not fall. The owner has now chosen that the plan's current stage names the capital a trade
uses, with the limits of the RiskAuthority as a ceiling that the plan can never pass.

ADR-0024 also rejected a milder form of plan sizing with the words "It still lets a target decide
exposure". That objection is met here in one way only: the plan's figure can lower a quantity and never
raise one. The milestones T1 and T2 do become inputs, and only after real money has reached them.

The first draft of this record used "the plan's current week" without saying what that is. With the
accepted rule of CR-63 (below a week's Start the plan falls back a week) a loss of $1 at the start of a
week raised the stage by 14% to 78%, in 13 or 14 of the 25 weeks of every plan, because the week before
holds less money back. Point 2 closes that.

## Decision

1. **The plan is the last step, and it can only lower.** For an automated entry the RiskAuthority sizes,
   and judges every bound and rail of 30 §4, on the quantity the risk settings give, exactly as today.
   An entry that is refused there is refused, whatever the plan says. Only then:

   ```
   qty_plan = floor(free_plan_capital ÷ (entry_limit × multiplier))
   qty      = min(qty_risk, qty_plan)
   ```

   Rounding is down only. Below one contract the outcome is NO_TRADE with `SIZE_BELOW_ONE_CONTRACT`; its
   evidence names both quantities and which one decided. The reservation (30 §5) is for `qty`.
2. **The week in use never moves back by a loss.** A week completes when a posting takes book capital to
   its EndWeek figure (CR-62); one posting may complete several weeks; there is no calendar roll (CR-63).
   The opening and a RESET start at week 1, and the book capital of that moment may complete weeks at once.
   A loss, a withdrawal or a correction never moves the week in use back. After the last week has completed,
   its row stays in use.
3. **The stage.**

   ```
   traded_part   = book capital − pending loss − HeldAmt of the week in use
   stage_capital = the highest of TradeStart, T1 and T2 that traded_part has reached
                 = traded_part, when it is below TradeStart
                 = 0, when that is negative
   ```

   T3 is not a stage. **Pending loss** is the realized loss, fees included, on closed quantity of this
   book's trades that no TRADE_PNL posting holds yet, counted for each closing fill (15 §2); a pending gain
   counts as zero, as in 30 §3. The RiskAuthority uses the value that the trading core computes from its own state at that moment, never one
   read from a projection table.
4. **What is in use counts.** `free_plan_capital = stage_capital − in use`, never below zero. In use is the
   committed risk of 30 §5, all four terms, over the trades whose stored plan is this one, in the same
   environment and book, whatever their origin or account. Real trades never count DRY trades, nor the
   reverse.
5. **The plan of a trade is fixed at entry and stored** in the order record and on the trade (CR-64): the
   lane's plan for an automated trade; the ticket's choice for a manual trade or a spread, "none" allowed.
   A manual order keeps the owner's quantity (REQ-RSK-007); the ticket shows the free plan capital as
   information.
6. **One book per plan and environment** (CR-65). Each posting stores its environment and account, so a plan
   continues across brokers and a paper result never moves the capital of a live trade. A paper book is
   practice and is never called real money. Opening balance, owner postings and `wealth_drift` are per plan
   and environment. A book takes the results of trades that became final after its opening, and it is opened
   or RESET only when no trade on the plan is unfinished there. `wealth.active_plan` names one plan; each environment shows and uses its own book of it.
7. **Unknown means no trade.** The stage is unknown when the plan has no opened book in that environment, its
   ladder is missing or failed its check, or `wealth_drift` is not zero. Then automated entries on that plan
   in that environment end as NO_TRADE with the new reason `PLAN_CAPITAL_UNKNOWN`. `wealth_drift` moves from
   REPORT to SCOPE for exactly that scope. Exits, protection, manual orders and the other plans go on. Go
   Live stays refused while any such block stands, in a paper book too, because a drift is a defect. A
   completed plan is not unknown.
8. **What stays forbidden.** No milestone that the book has not reached, no shortfall, journey state or week
   grade is an input. The plan never raises a limit, forces or hurries a trade, or gates an exit. No sizing
   credit, no floor credit, no rounding up. Because an adjustment, a reset or a repair can raise the stage,
   `wealth.adjust` needs re-authentication.
9. **One authority.** The RiskAuthority still sizes alone (ADR-0029). `trading::wealth` offers it one value,
   the stage capital with the week and milestone it came from, and no quantity, approval or block. Scanners,
   strategies, shields and the account do not read it.
10. **Dry Run and research.** A Dry Run entry uses the stage of its environment's book, which DRY trades never
    move (REQ-WM-005). **A backtest is sized by the risk settings alone and reads no plan:** a plan carried
    from session to session would break the independence of sessions on which 32 §5 rests. T-TEST-014 compares
    its three paths when they are given the same equity and no wealth plan lowers a size or refuses an entry,
    and it leaves the values of the plan step out. The forward report says for each trade whether a plan was
    connected, and counts the Decisions in which the plan's quantity was zero.
11. **When it is built.** With the list that first writes a wealth posting, M6 at the latest, together with
    CR-97 (the ladder as a versioned record in the database). Until then an automated entry on the simulator
    or on paper is sized without a plan and its Decision says "plan not connected". That is a property of
    the build and no stored mark (30 §3a). The state ends with the first build that has the step. A rollback
    to the build before it (25 §5) brings it back, and a live entry is refused there as before. The owner
    opens each book when the step arrives; earlier paper results are not carried into it. A live automated
    entry without a connected plan is refused with `PLAN_CAPITAL_UNKNOWN`; the first one is planned for M7.
12. **A change to a working entry.** An automated entry is never enlarged by a change, because its quantity
    and limit come from its ApprovedIntent. On a manual entry or a spread, a change that adds exposure is
    judged by the RiskAuthority for the new total before it is sent (30 §5).

### What it means in figures

Plan WM235K, the ladder files of 15 §1.

| Case | Book capital | Week in use | Held | Traded part | Stage capital |
|---|---|---|---|---|---|
| Opened | 5,000 | 1 | 0 | 5,000 | 5,000 (TradeStart) |
| A gain of 1,200 | 6,200 | 1 | 0 | 6,200 | 6,150 (T1) |
| Then a loss of 700 | 5,500 | 1 | 0 | 5,500 | 5,000 (TradeStart) |
| Below the seed | 4,500 | 1 | 0 | 4,500 | 4,500 |
| Week 1 completes | 9,305 | 2 | 3,475 | 5,830 | 5,225 (T1) |
| The planned withdrawal of 1,582 | 7,723 | 2 | 3,475 | 4,248 | 4,248 (TradeStart) |
| Then a loss of 1 | 7,722 | 2 | 3,475 | 4,247 | 4,247 |

**Held money stays held.** In week 14 of WM235K, 104,095 of a book of 134,095 is held. If the traded
30,000 is lost, the stage is 0 and automated entries on that plan end, until the owner adds money or resets
the plan. That narrows CR-63, where the plan would have fallen back a week.

**On a $5,000 account at the proposed settings this choice changes no size.** An SPY option at 0.45,
full-premium sizing on, nothing open:

| Account equity | `risk.per_trade_risk_pct` | Stage capital | `qty_risk` | `qty_plan` | Quantity | Capital used |
|---|---|---|---|---|---|---|
| 5,000 | 1.0, the proposed value | 5,000 | 1 | 111 | 1 | $45, 0.9% of the stage |
| 5,000 | 5.0, the highest value 18 allows | 5,000 | 5 | 111 | 5 | $225, 4.5% of the stage |
| 200,000, SPX option at 4.00 | 5.0 | 5,000 | 25 | 12 | 12 | $4,800, 96% of the stage |

- The ladder's week assumes three trades of the whole stage at +23% each (5,000 → 6,150 → 7,565 → 9,305).
  At $45 a trade, T1 takes about 112 wins at the full target with no loss, before fees.
- The plan decides only when the free plan capital is below the risk budget divided by the stop fraction,
  which means an account much larger than the plan, a low stage, or a stage that is mostly in use.
- Where the plan decides, **a stage reached after a win raises the size of the next trade** (5,000 → 6,150 is
  +23%), never above the risk settings.

How much one trade may lose is the owner's figure (D-41). This record proposes none and widens no bound.

### A. Applied with this record

The text of this section binds once the owner renews the freeze.

#### The rows, with the authority and the record of each

| Row | The rule, in short | Who decides | Journal record |
|---|---|---|---|
| CR-31 | The free part of the reached stage is an upper bound of an automated entry, after the risk sizing | RiskAuthority; the trading core computes the stage | `DecisionRecorded` with the values of the plan step; the reservation in `OrderCreated` |
| CR-31, unknown stage | No automated entry on that plan in that environment; a scoped block | RiskAuthority per entry; the invariant engine for the block | `DecisionRecorded` with `PLAN_CAPITAL_UNKNOWN` and its cause |
| CR-62 | A week completes at its EndWeek figure | The wealth projector, from postings only | `WealthPosted`; no record of its own |
| CR-63 | No calendar roll; a loss never moves the week back; a withdrawal stays the owner's command | The wealth projector; the owner for a withdrawal | `WealthPosted` |
| CR-64 | The plan of a trade is fixed at entry | The lane, or the owner in the ticket | `TradePlanned` and `OrderCreated` carry it |
| CR-65 | One book per plan and environment | AccountAuthority posts; the owner opens each book | `WealthPosted` carries plan, venue, environment and account |

#### The requirements whose words change

The owner confirms each by name when renewing the freeze.

**REQ-RSK-002 (CR-31).** Old words:

> The RiskAuthority SHALL size every automated entry as `floor(risk_capital × risk.per_trade_risk_pct ÷ loss_per_unit)`, where risk_capital is the execution account's real equity limited by `risk.capital_cap` (30 §3), and loss_per_unit is entry limit × multiplier × the shield's hard-stop fraction for a long option (the full premium when `risk.size_on_full_premium` is on) and the maximum loss per unit for a spread; a strategy MAY lower the risk fraction and SHALL NOT raise it.

New words:

> The RiskAuthority SHALL size every automated entry as `floor(risk_capital × risk.per_trade_risk_pct ÷ loss_per_unit)`, where risk_capital is the execution account's real equity limited by `risk.capital_cap` (30 §3), and loss_per_unit is entry limit × multiplier × the shield's hard-stop fraction for a long option (the full premium when `risk.size_on_full_premium` is on) and the maximum loss per unit for a spread; a strategy MAY lower the risk fraction and SHALL NOT raise it. For an automated entry that is judged with a wealth plan (30 §3a) the approved quantity SHALL be the smaller of the quantity these settings give and `floor(free plan capital ÷ (entry limit × multiplier))` of the trade's wealth plan (30 §3a); every bound and rail that depends on the quantity SHALL be judged on the quantity the risk settings give, so that a plan never lets an entry pass that the risk settings alone would refuse.

**REQ-RSK-008 (CR-31).** Old words:

> No risk setting SHALL rise automatically: the engine SHALL NOT increase size after a loss, after a win, to recover a drawdown or to reach a wealth-plan target, and SHALL NOT force or hurry a trade; raising a risk limit SHALL be an owner command with re-authentication.

New words:

> No risk setting SHALL rise automatically, and raising a risk limit SHALL be an owner command with re-authentication. The engine SHALL NOT size above what the risk settings allow. A loss, a withdrawal, a negative correction, a drawdown or a shortfall against a plan SHALL NOT raise the quantity above what the same proposal would have got immediately before it, with the same positions open. A gain SHALL raise it only through real equity and through a stage the book has reached (30 §3a). The engine SHALL NOT force or hurry a trade.

**REQ-SIG-004 (CR-31).** Old words:

> A strategy lane SHALL reference its scanners by immutable ScannerId and SHALL define its condition gates, direction, strike selection, VOG settings, shield, target %, the wealth plan its results count toward, trade windows, cooldown and max concurrent positions; it SHALL NOT set position size, except an optional risk fraction lower than the global one (REQ-RSK-002).

New words:

> A strategy lane SHALL reference its scanners by immutable ScannerId and SHALL define its condition gates, direction, strike selection, VOG settings, shield, target %, the wealth plan its results count toward and whose stage capital bounds its size, trade windows, cooldown and max concurrent positions; it SHALL NOT set position size, except an optional risk fraction lower than the global one (REQ-RSK-002).

**REQ-SPR-010 (CR-31, CR-64).** Old words:

> A manual spread SHALL use the quantity the owner entered, checked by the RiskAuthority against the rails without being resized (REQ-RSK-007), and SHALL post its net P&L exactly once at CLOSED_FINAL to the wealth plan chosen in the ticket, defaulting to the active plan, for tracking only.

New words:

> A manual spread SHALL use the quantity the owner entered, checked by the RiskAuthority against the rails without being resized (REQ-RSK-007), and SHALL post its net P&L exactly once at CLOSED_FINAL to the wealth plan chosen in the ticket, defaulting to the active plan, once that plan's book is opened in the environment; the plan SHALL NOT change the quantity.

**REQ-WM-003 (CR-31, CR-65).** Old words:

> Book capital of a plan SHALL equal its opening balance plus Σ money postings; there SHALL be no sizing capital, sizing credit or floor credit, and no posting that is not real money (ADR-0024).

New words:

> Book capital of a plan in an environment SHALL equal its opening balance plus Σ money postings of that book. The stage capital SHALL be computed only from book capital, the losses not posted yet and the row of the week in use; it SHALL be zero when the result is negative and SHALL otherwise never exceed book capital. There SHALL be no sizing credit or floor credit. The engine SHALL post by itself only the net result of a closed trade of that environment's accounts and its later corrections; every other posting SHALL be an owner command. A paper book is practice and SHALL NOT be called real money (ADR-0042).

**REQ-WM-013 (CR-62, CR-63).** Old words:

> The system SHALL show each plan's journey state (ON_PLAN, AHEAD, BEHIND, BELOW_SEED, RECONCILING, COMPLETE) derived from postings only; COMPLETE SHALL mean the final week's roll was posted, and the system SHALL NOT state or imply that completion, profit or any week's target is assured.

New words:

> The system SHALL show each plan's journey state (ON_PLAN, AHEAD, BEHIND, BELOW_SEED, RECONCILING, COMPLETE) derived from postings only; COMPLETE SHALL mean that book capital has reached the EndWeek figure of the final week, and the system SHALL NOT state or imply that completion, profit or any week's target is assured.

**REQ-WM-014 (CR-31, CR-62, CR-63).** Old words:

> Every rule that turns actual results into the next week's numbers (advance, held, withdrawal, roll) SHALL be data in the plan's file with a worked example per plan, SHALL use integer micro-dollar arithmetic rounded to the cent with remainders kept in capital, and SHALL be verified against an independently written reference calculator that does not share engine code.

New words:

> Every rule that turns actual results into the next week's numbers (completion of a week, held amount, stage, planned withdrawal) SHALL be data in the plan's file with a worked example per plan, SHALL use integer micro-dollar arithmetic rounded to the cent with remainders kept in capital, and SHALL be verified against an independently written reference calculator that does not share engine code.

**REQ-WM-015 (CR-31).** Old words:

> The wealth tracker SHALL read the ledger only; it SHALL NOT size, approve, block, delay or force any trade, and no plan target, shortfall, journey state or week grade SHALL be an input to the RiskAuthority, a scanner, a strategy or a shield.

New words:

> The wealth tracker SHALL read the ledger only and SHALL offer one value to the RiskAuthority, the stage capital, which SHALL only lower the quantity the risk settings allow. It SHALL NOT approve, force or hurry a trade, and no milestone the book has not reached, no shortfall, journey state or week grade SHALL be an input to the RiskAuthority, a scanner, a strategy or a shield. WHEN the stage capital is unknown, an automated entry on that plan and environment SHALL end as NO_TRADE with `PLAN_CAPITAL_UNKNOWN`. An automated entry that is judged without a plan (a build without the plan step outside live, a backtest, a preview, the session player) SHALL say so.

**REQ-RSH-003 (CR-31).** Old words:

> A backtest SHALL drive the same evaluator, RiskAuthority, AccountAuthority and protection code as live trading through the `sim` and `replay` adapters; one recorded session SHALL produce the same decisions, trades and P&L through backtest, replay and Dry Run.

New words:

> A backtest SHALL drive the same evaluator, RiskAuthority, AccountAuthority and protection code as live trading through the `sim` and `replay` adapters; one recorded session SHALL produce the same decisions, trades and P&L through backtest, replay and Dry Run when the three are given the same equity and no wealth plan lowers a size or refuses an entry.

**REQ-UI-033 (CR-31).** Old words:

> The Wealth page SHALL reproduce the V1 Wealth Milestone Tracker: hero strip (book capital, stage and ladder, next target, week grade, overall ring), stage progress bar with T1/T2/T3 markers, the Wealth Growth Plan table with V1 columns, colours and milestone glyphs, week P&L tracker, phase breakdown, plan summary, wealth curve and stats strip, plus the wealth journal with single-leg and spread postings marked and a withdrawal action; Portfolio SHALL show only a plan summary that links to it; the page SHALL show book capital and broker buying power as separate numbers, SHALL label the ladder and the projection as hypothetical (REQ-WM-016), and SHALL show no sizing figure.

New words:

> The Wealth page SHALL reproduce the V1 Wealth Milestone Tracker: hero strip (book capital, stage and ladder, next target, week grade, overall ring), stage progress bar with T1/T2/T3 markers, the Wealth Growth Plan table with V1 columns, colours and milestone glyphs, week P&L tracker, phase breakdown, plan summary, wealth curve and stats strip, plus the wealth journal with single-leg and spread postings marked and a withdrawal action; Portfolio SHALL show only a plan summary that links to it; the page SHALL show book capital and broker buying power as separate numbers, SHALL label the ladder and the projection as hypothetical (REQ-WM-016), and SHALL show the stage capital, what of it is in use and what is free, each labelled as an upper bound under the risk settings.

#### Requirements that were read again and stay

| Requirement | Why its words still hold |
|---|---|
| REQ-RSK-004 | The bounds are judged on the quantity of the risk settings. The approved quantity is that one or a smaller one, so it satisfies them too |
| REQ-RSK-001, REQ-RSK-006 | An intent keeps its terms. A change that adds exposure to its working order would depart from them, so it is refused with the same reason (30 §5) |
| REQ-RSK-005 | The reservation equals the worst-case loss after a change too: it is raised before the change is sent (30 §5) |
| REQ-RSK-007 | The plan is not a rail, and a manual quantity is never resized. A change to a manual order is checked against the same rows as the order |
| REQ-WM-002 | It says how wealth capital changes. A trade that was final before the opening changes none |
| REQ-WM-005 | A Dry Run entry reads the stage of the environment's book and posts nothing to it |
| REQ-WM-007 | A withdrawal, a reset and an adjustment stay owner commands with a reason. That `wealth.adjust` needs re-authentication is in 21 §5 and 15 §6 |
| REQ-WM-011 | The statement identity does not name how a week ends. It holds also when one posting completes several weeks (15 §8.1). It writes a withdrawal as the amount taken out, hence its minus; the postings are negative, so 15 §8.1 adds them |
| REQ-WM-012 | An entry that the plan lowered is explained by its Decision record like a refused one, and is no plan event (15 §8.3, 12 §4) |
| REQ-TEST-014 | It cites REQ-RSH-003, which now names the condition under which the three paths are compared. With the same equity, and no wealth plan that lowers a size or refuses an entry, they are identical |
| REQ-UI-025 | The Modify dialog still offers a price and a quantity. For an automated entry it shows a larger quantity and a higher limit as disabled, and says why (28 §1) |
| REQ-UI-040 | The active plan is still set on the Wealth page and not on Config |
| REQ-SAF-003 | It names three causes that must block. It does not say that nothing else may, and the block of a plan rests on REQ-WM-015. The scopes it lists have no wealth plan among them; 16 §7 has |
| REQ-SIG-006, REQ-CFG-009, REQ-CFG-010 | Their lists do not name the plan step. It is a part of sizing by the RiskAuthority, its values are in the Decision and the receipt, and a lowered quantity is an adjustment with a reason (12 §4, §5) |

#### Changed transitions of 08

Each row carries its own test id.

| Machine | Changed rows, old words → new words |
|---|---|
| Decision | T-FSM-223: also the plan step leaves at least one contract, or no plan is connected and the entry is not a live one. T-FSM-224: "the size is below one contract" → "the size is below one contract, by the risk settings or, after every bound and rail is PASS, by the free plan capital (30 §3a)"; both quantities and which one decided are recorded |
| Wealth plan journey | Heading: "per plan" → "per plan and environment". T-FSM-173: "OPENING_BALANCE posted" → "OPENING_BALANCE posted in this environment". T-FSM-177: "no entry is paused" → "automated entries on this plan in this environment are blocked with `PLAN_CAPITAL_UNKNOWN` while the drift stands (16 §7)"; it can happen while running too. T-FSM-179: "Week advance posted per the plan's rule" → "A posting takes book capital to the EndWeek figure of the week in use, the opening and a RESET included (15 §2)". T-FSM-180: "Final week's roll posted" → "A posting takes book capital to the EndWeek figure of the final week" |

New rows:

| Machine | Id | What it says |
|---|---|---|
| Decision | T-FSM-315 | An automated entry whose plan's stage is unknown, or a live one without a connected plan, ends NO_TRADE with `PLAN_CAPITAL_UNKNOWN` |
| Wealth plan journey | T-FSM-316 | A RESET starts the plan at week 1 again |

The table "Events that change no order state" of §Order gets one row, which carries no id like the others
there: a change that adds exposure is refused, nothing was sent, and the order and its reservation stay.

#### Changed text of the other files

"New" in the column "Old words" means that text is added and no frozen words are removed. A long
new text is summed up here; the file holds its words.

| File, place | Old words | New words |
|---|---|---|
| `CLAUDE.md` §5, rule 7 | "7. **Wealth plans track; they never size, block or force a trade** (15, ADR-0024). They are hypothetical planning objectives, never expected returns." | "7. **Wealth plans name capital, under the risk limits.** The stage a plan has reached is an upper bound of a trade's size; a plan never raises size above the risk settings and never forces a trade (15, ADR-0042). Plans are hypothetical planning objectives, never expected returns." |
| 00, status | New | The line on this record |
| 00, documents | "Sizing, rails, the risk budget"; "Five plans as a tracker and a projection; never sizing" | "sizing, rails, the plan step, the risk budget"; "Five plans as a tracker and a projection; the stage capital, an upper bound of a trade's size" |
| 00, why V2 is built this way | "Size never comes from a plan target, and no path reaches an order without approval" | "A plan can lower a size and never raise one, no plan target is an input, and no path reaches an order without approval" |
| 01 §2, S9 | New | "(REQ-RSH-003)" |
| 04 §2, RiskAuthority | New | "the stage capital of the trade's wealth plan (30 §3a)" among what it reads |
| 04 §2, WealthTracker | "Nothing; a read model over ledger postings (REQ-WM-015)" | "Nothing; a read model over ledger postings. It offers one value, the stage capital, to the RiskAuthority (REQ-WM-015, ADR-0042)" |
| 04 §3, §9 | "`wealth` (tracker and projection; reads the ledger)"; "tracker and projection; reads the ledger, never sizes" | "`wealth` (tracker, projection and the stage capital; reads the ledger)"; "tracker, projection and stage capital; reads the ledger, never sizes" |
| 04 §8 | New | "What a wealth plan has in use is the part of this committed risk that belongs to its trades, not a second budget (30 §3a, ADR-0042)." |
| 05 §5 | New | The full entries of `PLAN_CAPITAL_UNKNOWN`, with its five causes, of `TRADES_NOT_FINAL`, and of `WEALTH_COMMAND_REFUSED`, with its three causes: category, text and evidence |
| 06, L12 | "Only the RiskAuthority sizes, applies rails, reserves risk and approves an entry" | "Only the RiskAuthority sizes, applies rails, takes the smaller of the risk quantity and the plan quantity, reserves risk and approves an entry" |
| 06, L19 | "The wealth tracker never influences a trade."; "and `trading::risk`, `trading::signal` and `trading::account` do not import it" | "A wealth plan can lower the size of an automated entry and never raise it, approve, force or hurry one."; "`trading::risk` imports from it only the type of the stage capital, with the week and milestone it came from; `trading::signal` and `trading::account` do not import it" |
| 06, allowed paths | New | The path "Plan bound" |
| 07 §1 | "every rail PASS; risk reserved"; "It is tracking only: the wealth plan never sizes a trade (REQ-WM-015)." | "every rail PASS; plan step floor(free plan capital 5,000 ÷ 400) = 12, so 10 stays; risk reserved"; "The stage that book has reached is an upper bound of the next automated entry's size; it never raises one and never forces a trade (REQ-WM-015, 30 §3a)." |
| 07 §2 | "Sizing, risk rails"; "below one contract ends the decision as NO_TRADE with `SIZE_BELOW_ONE_CONTRACT`" | "Sizing, risk rails, the plan step", in the diagram too; "below one contract, by the risk settings or by the plan's free capital, ends the decision as NO_TRADE with `SIZE_BELOW_ONE_CONTRACT`; an unknown stage capital ends it as NO_TRADE with `PLAN_CAPITAL_UNKNOWN` (30 §3a)" |
| 07 §3, §5 | "Owner selects contract and parameters on the Manual page."; "Same decision pipeline as §2, sizing and rails included." | The ticket also names the plan, or none; "Same decision pipeline as §2, sizing, rails and the plan step included.", on the book of the plan in this environment |
| 09 §3 | "net ÷ the wealth plan's book capital at entry" | "net ÷ the book capital at entry of the trade's wealth plan in that environment"; "—" for a trade with no plan |
| 09 §5 | New | Where a wealth posting goes; no plan or no opened book, no posting; when and how a realized loss counts as pending |
| 10 §2, event families | New | `TradePlanned`, `OrderCreated` and `WealthPosted` carry the plan; the last one also venue, environment and account. `OrderReplaceRequested` carries the raised reservation |
| 10 §3, `trades`, `orders` | New | The column `wealth_plan` in both |
| 10 §3, `decisions` | New | What `gates_json` holds of the plan step |
| 10 §3, `wealth_postings` | "Real money only: trade P&L, deposits, withdrawals, owner adjustments (REQ-WM-003, 15)." | "Never a credit. By itself the engine posts only the net result of a closed trade of the environment's accounts and its later corrections; opening balance, deposits, withdrawals and adjustments are owner commands (REQ-WM-003, 15 §2)."; the columns `venue`, `environment` and `account`; a check that a withdrawal is negative |
| 12 §4, `wealth_plan` | "It tracks; it sizes nothing (REQ-WM-015)" | "Its stage capital is an upper bound the RiskAuthority applies after its own sizing (30 §3a, REQ-WM-015). The strategy never reads it" |
| 12 §4, ConfigReceipt | New | The plan is a resolved setting and the values of the plan step are observed values; a quantity lowered by the plan is a named adjustment; it is no plan event |
| 12 §5, RiskAuthority | "Sizing, bounds, risk rails, reservation" | "Sizing, bounds, risk rails, the plan step (`SIZE_BELOW_ONE_CONTRACT` and `PLAN_CAPITAL_UNKNOWN` end the Decision as NO_TRADE), reservation" |
| 12 §7, §8 | "A wealth plan never sizes a trade (ADR-0024, REQ-WM-015)." | "the free capital of the lane's wealth plan can lower that quantity and never raise it (30 §3a, REQ-WM-015, ADR-0042)."; "the plan step is not a rail (30 §3a)" |
| 14 §3 | New | "Each step that raises the debit or lowers the credit is first judged by the RiskAuthority (30 §5, ADR-0042)." |
| 14 §10 | "Wealth plan that receives the P&L (tracking only)"; "The wealth plan is never an input to any check (REQ-WM-015)." | "Wealth plan that receives the P&L", with "none" allowed, and nothing posted while the book is not opened; "The wealth plan is never an input to any check of a spread (REQ-WM-015)"; the spread's maximum loss counts as in use |
| 15, introduction | "They never size, approve, block, delay or force a trade (REQ-WM-015, ADR-0024). Position size comes only from the RiskAuthority (30)." | "They never approve, force or hurry a trade, and only the RiskAuthority sizes (30)."; the stage capital is the one value that reaches it |
| 15 §1 | "The exact ladder rules are owner decision D-28." | "When a week completes and what a withdrawal is are settled in §2 and §6 (ADR-0042); the other ladder rules are owner decision D-28."; the column HeldAmt in the example; what the ladder's check is |
| 15 §2, week | "Advances when book capital reaches the week's T3 or at the scheduled weekly roll (`roll_at_advance`)" | "A week completes when a posting takes book capital to its EndWeek figure, and the next week is then in use."; "There is no calendar roll." |
| 15 §2, stage | "highest milestone reached by book capital in the current week. A display value"; "There is no sizing capital, sizing credit or floor credit." | The book, the pending loss, the traded part and the stage capital, with two computed examples; "There is no sizing credit and no floor credit." |
| 15 §2, book | "Real money only"; no environment | One book per plan and environment; a paper book is practice; a posting goes to the book of the plan stored on the trade; "A trade that was final before it posts nothing to it, and neither does a later correction of that trade"; what the engine posts by itself |
| 15 §3 | "Nothing is credited back and nothing about sizing changes" | "Nothing is credited back. The stage capital falls with the book" |
| 15 §3a | "No. It is a report" | The rows "Stage capital" and "In use, and free"; the label "Upper bound under the risk settings" |
| 15 §4 | "## 4. No sizing interaction"; "that name routes the TRADE_PNL posting and nothing else (REQ-SIG-004)" | "## 4. One value for the RiskAuthority, and the plan of a trade (REQ-WM-015, ADR-0042)", written anew |
| 15 §6 | New | Opening a book, and when it, a RESET and every other command that posts are refused; the amounts of a RESET, a REPAIR and a withdrawal; the adjustment command is re-authenticated; the planned amount beside a withdrawal; every command names the plan and the account. Since ADR-0041 also: an execution that opened a continuation trade counts for that trade alone |
| 15 §7 | "It is reported; it never pauses trading." | SCOPE, per plan and environment, over the trades that became final after the opening; the block; how a REPAIR ends a drift |
| 15 §8.1, the statement | "− Σ WITHDRAWAL" | "+ Σ WITHDRAWAL (negative postings)" |
| 15 §8.1, §8.2 | "(when a week advances, held amount, withdrawal, roll)"; "`Σ withdrawals + roll = closing book` holds exactly" | "(completion of a week, held amount, stage, planned withdrawal)"; "In every row of a ladder `Withdraw + Roll = EndWeek` holds exactly."; "(RESET and REPAIR included)"; the statements when one posting completes several weeks |
| 15 §8.3, §8.4 | "a defect, shown until explained. It does not pause entries"; "The final week's roll was posted." | Automated entries on that plan in that environment are blocked meanwhile; COMPLETE by the EndWeek figure; the state is never an input to a trade |
| 15 §9, spreads | "No figure on this page feeds back into the engine." | "No figure of the projection feeds back into the engine."; the projection leaves the bound of a stage out and says so; "none" for a spread |
| 16 §1, §3 | New | The per-key block also per wealth plan and environment; which book bounds an entry, in both books |
| 16 §7 | New | The cause row of `PLAN_CAPITAL_UNKNOWN`, and what its block covers; the row of the wealth commands; in the row "Update install", that the block of a wealth plan alone does not refuse it |
| 16 §7, Modify | "Modify of a working entry that adds exposure (more quantity, higher buy limit)" | "Modify of a working entry that adds exposure (more quantity, higher buy limit or net debit, lower net credit)"; "Allowed after the check of 30 §5; never on an automated entry" |
| 16 §8 | "a live automated entry needs both." | The same, and "It also needs a connected wealth plan; without one it is refused with `PLAN_CAPITAL_UNKNOWN` (30 §3a, ADR-0042)."; the plan facts in the forward report |
| 17 §3, §5, §8 | New | The texts of `safety.degraded`, `risk.size_below_one_contract` and row 31; "none" for a trade without a plan |
| 17b, G-15 | "as tracking targets" | "as tracking targets; a TradeStart, T1 or T2 that the book has reached also bounds a size, and only downward (ADR-0042)" |
| 18, lanes | "it never sizes a trade (REQ-WM-015)" | "Its stage capital is an upper bound of the lane's entries and never raises a size (30 §3a, REQ-WM-015)" |
| 18, Wealth Models | "The wealth plans track results. No field here sizes, approves or blocks a trade (REQ-WM-015)."; the field `wealth.weekly_roll_day` | "The wealth plans track results and name one upper bound, the stage capital (15 §2, 30 §3a)."; **the field is removed**, and one sentence says why |
| 19 §2 | "Record an audited adjustment, reset or repair"; "Publish the active plan state with each posting" | "Record a re-authenticated, audited opening, adjustment, reset or repair of one plan's book (15 §6)"; "Publish the active plan's state in the environment in force with each posting" |
| 19 §3 | "Sizing rounds down to less than one contract; the Decision ends as NO_TRADE" | The same for the free capital of the plan, with both quantities; new: `PLAN_CAPITAL_UNKNOWN`, `TRADES_NOT_FINAL` and `WEALTH_COMMAND_REFUSED`; `INTENT_TERMS_CHANGED` also names a change that gives an automated entry more quantity or a higher limit; 21 §5 as a source of `REAUTH_REQUIRED` |
| 19 §4, dispatch | New | "a change that adds exposure is judged again (30 §5)" |
| 19 §4, §5 | "it sizes nothing (REQ-SIG-004, REQ-WM-015)" | "whose stage capital bounds its size; it never raises one (REQ-SIG-004, REQ-WM-015)"; new: "The wealth plan (ADR-0042)", what a ticket, a Decision, a plan's state and a posting command carry. No example is changed |
| 20 | "REPORT" for `wealth_drift`, warning above $0, breach above $5 | SCOPE for any value that is not $0.00; the tier's text names that scope |
| 21 §5 | New | `wealth.adjust` among the re-authenticated commands |
| 25 §5 | New | "The block of a wealth plan alone does not refuse it, because an update may repair the fault (ADR-0042). A wealth drift that stood before the update does not fail its health check." |
| 26 §1, §5 | New | Rows 3 and 7; T-RSK-002, 003, 004 and 008, T-SAF-001 and 003, T-WM-015, T-RSH-007 and T-TEST-014 |
| 26 §3, §3b, §3c | "COMPLETE only after the final roll posting"; "Tracking only: no plan target, shortfall or journey state changes a quantity, an approval or a block" | Scenarios 21, 47, 48, 50 and 76 and row AT-19 in the new words; new: scenarios 94 … 98 and the milestone they run from |
| 27 §2 | "the tracker cannot influence a trade (T-WM-015)"; "Wealth page on the contract without sizing figures." | M1: entries say "plan not connected". M6: the stage capital and the plan step, with CR-97; "the tracker gives one value, which only lowers a size (T-WM-015)". M7: the first live automated entry |
| 28 §1 | "No sizing figure (ADR-0024, REQ-UI-033, REQ-WM-016)"; "No figure sizes a trade" | "The stage capital, what of it is in use and what is free, as upper bounds under the risk settings (ADR-0042, REQ-UI-033, REQ-WM-016)"; new: the table "What ADR-0042 changed on a page", with the sentence for Modify; A10 |
| 28 §2, §4, §5, §6 | "The wealth plan sizes nothing; it receives the result (REQ-WM-015)."; "it changes no size (REQ-WM-015)"; "and sizes no trade (REQ-WM-001, REQ-WM-015)" | "The wealth plan never raises a size and never forces a trade; it receives the result (REQ-WM-015)."; "this comparison changes no size (REQ-WM-015)"; "and never raises a size or forces a trade (REQ-WM-001, REQ-WM-015)" |
| 30, introduction, §1, §2 | "size (§3) → bounds (§4) → rails (§4) → reserve (§5)" | "plan step (§3a, automated entries only) → reserve (§5)" after the rails; what the ApprovedIntent holds of the plan |
| 30 §3, §4 | "qty = floor(risk_budget ÷ loss_per_unit)" | "qty_risk = floor(risk_budget ÷ loss_per_unit)"; every row of §4 is judged on `qty_risk` |
| 30 §3a | New | The plan step, the unknown stage and its causes, "plan not connected" and "no plan read", Dry Run and backtests, and the two tables of figures |
| 30 §5, §6 | New | What a plan has in use; a change that adds exposure; the plan a ticket names |
| 30 §7 | "Size does not grow after a loss, after a win, to recover a drawdown or to reach a plan week."; "The wealth tracker (15) is not an input here." | The new words of REQ-RSK-008; "The wealth tracker (15) gives one value to §3a, the stage capital." |
| 30 §8 | New | T-RSK-002, 003, 004 and 008 |
| 32 §4, §5, §8 | New | The plan facts of the forward report; why a backtest reads no plan |
| 33 §1, §4, §5, §6, §8 | New | "when the three are given the same equity and no wealth plan lowers a size or refuses an entry", with the values of the plan step left out of the comparison; a backtest, a preview and the session player read no plan and say so |
| `docs/ui/PAGES.md` | "no sizing figure (REQ-UI-033)"; "the plan only counts the result (REQ-WM-015)" | What Trade Story, Positions, Wealth, Manual, Spreads, the Studio and the settings will need |
| `docs/ui/CONTRACT-MAP.md` | "The answer loses the sizing figures and the deviation list (ADR-0024)."; "The plan is where results are counted; it sizes nothing" | What the wealth calls and the preflight will carry, and what a change to an order can be refused with |
| `docs/proposals/2026-12-24-ui-and-controls-register.md` | New | A dated note on row CR-134; the row itself is not changed |
| `docs/adr/README.md` | New | The index rows and the notes at D-40, D-02 and D-28 |

The new scenarios and the point each one covers:

| Scenario | Points of the Decision |
|---|---|
| 94 `PLAN_STAGE_BOUNDS_SIZE` | 1, 3, 4, 5, 12 |
| 95 `PLAN_CAPITAL_UNKNOWN_BLOCK` | 7, 8 |
| 96 `PLAN_WEEK_COMPLETES_BY_POSTING` | 2, 3 |
| 97 `PLAN_BOOKS_KEPT_APART` | 4, 5, 6 |
| 98 `PLAN_NOT_CONNECTED` | 6, 10, 11 |

Point 9 is tested by T-WM-015, the backtest of point 10 by T-TEST-014, and the manual side of point 12 by
T-RSK-004.

### B. Readings

Where the record was silent, or two pages would have disagreed, one reading was taken. The owner
confirms them by renewing the freeze. **"Looser" marks a reading that permits more than the other one.**

**Readings the owner would notice**

| No. | Point | Written here | Other reading | Stricter or looser? |
|---|---|---|---|---|
| P1 | Which unknown stage is a standing block (point 7) | A drift always. A book that is not opened, or a ladder that is missing or failed its check, only while an ACTIVE strategy names the plan in the environment in force. "Not connected" is judged at each entry and is no standing block | Every plan whose stage is unknown blocks | **Looser for Go Live only:** a plan nobody uses does not keep it refused. Every entry is judged in the same way in both |
| P2 | What the block covers | Dry Run entries of that environment too | New real entries only | Stricter |
| P5 | How a book is opened | A kind of `wealth.adjust`, re-authenticated, once per plan and environment, with a reason. No new operation | An operation of its own, or without re-authentication | Stricter: an opening sets the stage |
| P8 | From which value a drift blocks | From one cent, in either direction. The frozen page had a step at $5 | Above $5 | Stricter |
| P9 | A REPAIR and the drift | A REPAIR counts in book capital and not among the owner postings it is compared with. It is accepted only while a drift stands, and the engine computes its amount | It counts on both sides | **Looser:** a block can end. In the other reading no posting could ever end a drift, and T-FSM-178 could not happen. A REPAIR needs re-authentication |
| P11 | The plan a manual single-leg ticket starts with | The active plan, as for a spread; "none" can be chosen | None | Stricter: its risk counts as in use, so less is free for automated entries |
| P22 | A position the engine did not open (REQ-A-023) | It has no plan: it posts nothing to wealth and is not in use in a plan | It counts for the active plan | **Looser for the plan's bound:** the plan may have more free. The committed risk of the account counts it all the same |
| P24 | A change that adds exposure (30 §5). It binds every working entry | On an automated entry it is refused. On a manual entry or a spread it is judged for the new total before it is sent, and refused, never resized, when it breaks a row | Judged only when the entry is decided, as 30 was silent | Stricter |
| P25 | "Not connected" | A property of the build: a build without the plan step. Nothing is stored. The first build that has the step asks for an opened book on paper too; a rollback to the build before it brings the state back | A stored mark that the owner sets | Stricter: a paper entry cannot go on without a plan in a build that has the step. A live entry is refused in both builds until its plan is known |
| P26 | The amount of a RESET | The owner enters the book capital the plan starts again with, and the engine computes the posting | Always the seed of the ladder | Neither. The command is re-authenticated and gives its reason |
| P27 | Wealth commands in a safety state | Allowed while NORMAL and DEGRADED, refused while HALTED, like a config apply | Allowed in every state | Stricter. They place no order; a REPAIR has to be possible while DEGRADED, because it ends a drift |
| P28 | An update while only the block of a wealth plan stands | It is not refused for that block | Refused, like in every other DEGRADED state (25 §5) | **Looser.** The update may hold the repair of the fault. The rule of NORMAL still holds: flat, or the market closed |
| P29 | What a book counts, and when it is opened or RESET | Only trades that became CLOSED_FINAL after its opening. An opening and a RESET wait until every trade on the plan is finished there | Earlier trades count too, or an opening at any time | Neither for the count: earlier results are never carried in (point 11). Stricter for the moment |

**Wording and layout**

| No. | Point | Written here | Other reading | Stricter or looser? |
|---|---|---|---|---|
| P3 | Where the step stands among the outcomes | After every bound and rail: first a size below one contract by the risk settings, then the rails, then an unknown stage, then the plan's quantity | An unknown stage is named first | Neither. The entry ends in every case; only the reason named differs |
| P4 | `qty_plan` when the risk settings alone give less than one contract | Recorded as "not judged" | Computed all the same | Neither |
| P6 | What an owner's posting names | The plan and the account. The environment is the account's. `wealth_postings` stores the venue too, because an account is venue, environment and number (05) | Plan and environment only | Neither |
| P7 | Several weeks completed by one posting | Each week has a statement; those without a posting open and close at the same figure. A RESET belongs to the week it ends | One statement for all of them | Neither |
| P10 | What the ladder's check is | Written in 15 §1: whole weeks, no missing or negative figure, EndWeek rising, TradeStart ≤ T1 ≤ T2. All five ladders pass it | Left to the task list | Stricter |
| P12 | An entry added to a trade, and a continuation trade | They keep the plan of the trade | The plan the lane names at that moment | Neither |
| P13 | The preview and the session player | They read no plan, like a backtest | They read today's stage | Neither. No order comes from them |
| P14 | "Real money of that environment's account" in REQ-WM-003, for a paper book that point 6 says is never called real money | The requirement says what the engine posts by itself, the net result of a closed trade of that environment's accounts and its later corrections, and that every other posting is an owner command. A paper book is practice and is never called real money | The words "real money" kept; read literally, they allow no posting in a paper book | Neither. It is what point 6 says |
| P15 | What `trading::risk` may import | Only the type of the stage capital, with its week and milestone | The module | Stricter |
| P16 | The committed-risk rail (30 §4) | Judged with the reservation that the quantity of the risk settings would need; the reservation held is for the approved quantity | Judged with the smaller one | Stricter |
| P17 | A RESET in the table of 08 | A row of its own, T-FSM-316 | Left out, as in the frozen table | Neither. Point 2 names it |
| P18 | When a drift is seen | On a rebuild and while running | On a rebuild only, as the frozen row said | Stricter |
| P19 | What T-WM-015 compares | One proposal, judged on one account state, under each plan and under none | A whole session under each plan | Neither. In a whole session later equity and open trades differ, so the quantities may differ too |
| P20 | Which book the Wealth page and its topic show | The one of the environment in force; the topic is also sent when what is in use changes | Both books | Neither |
| P21 | The plan and the preflight token | The engine keeps the ticket's plan with the token, and a place command that names another plan is refused. The list in REQ-API-006 is not changed: it names what a token is bound to at least | The plan may differ between the two calls | Stricter |
| P23 | The retired field `wealth.weekly_roll_day` | The row is removed and one sentence of 18 says why. 18 has no form for a retired field | Kept as retired | Neither |
| P30 | A trade on the plan that ended without a fill | It holds up no opening and no RESET, whatever its state is called; a standing late-fill watch does | "Not CLOSED_FINAL" taken by the letter: one abandoned trade refuses them for ever | Neither. Such a trade had no fill |

### C. Open figures

This record adds none. The figures of D-41 stay the owner's, and the values in the tables above show the
arithmetic only.

### D. Built work that must change

No code is changed by this record. The table is written from a search of `crates/`, `xtask/`,
`ui/src/contract/` and `ui/src/data/`.

| File | What must change | When |
|---|---|---|
| `crates/trading/src/lib.rs` | One comment, "`wealth` (tracker and projection; reads the ledger)". The module is empty | With the list that builds the tracker |
| `crates/core/src/reason.rs` | `PLAN_CAPITAL_UNKNOWN`, `TRADES_NOT_FINAL` and `WEALTH_COMMAND_REFUSED` enter the registry, each with its refusal path | The same list |
| `crates/core/src/event.rs` | Nothing. The three event types that carry the plan are not built | When each is first built. `TradePlanned` and `OrderCreated` come with M1, so their first version should have the field; so should `OrderReplaceRequested` have the raised reservation |
| `ui/src/contract/` | Nothing. No generated type names a plan | — |
| `ui/src/data/wealth.ts` | `sizing_credit`, `sizing_capital` and `deviations` go, as ADR-0024 already said; the stage figures of 19 §4 come | M6, when the page moves to the contract |
| `ui/src/data/spreads.ts` | The size mode `AUTO` ("sizes from the wealth plan") goes; the plan of a request may be none | M4 |
| `ui/src/data/studio.ts` | `size.wealth_plan` may be null there; a lane names a plan (18) | M1, when the Studio moves |

The mock in `ui/src/engine` and `ui/src/mock` is frozen (ADR-0028), and four of its files name
`wealth.weekly_roll_day`. One of them, `fixtures/manifest.json`, is generated from 18 by
`scripts/gen-manifest.mjs`. It was not generated again; whoever does so changes the other three files
too. The Wealth page says "New entries will be sized from this plan's capital."; row CR-134 of the UI
register already takes that sentence out. No task of the M0 list touches a plan.

### E. What the renewed freeze will cover

- This record, its section B included.
- The changed text of 00, 01, 04 … 10, 12, 14 … 21, 17b, 25 … 28, 30, 32 and 33, of `CLAUDE.md` §5 and
  of the two files in `docs/ui/`. 02, 03, 11, 13 and 31 are not changed.
- The ten reworded requirements. The question to the owner names all ten.
- The dated notes on ADR-0016, 0024 and 0037, the index rows, and the notes at D-40, D-02 and D-28.

Not covered: the text of CR-97, which is not written, and every risk figure (D-41). Point 11 builds the
plan step together with CR-97, so that text must be written and frozen first.

Since ADR-0041, 08 has a row for a trade whose only entry ended without a fill, NOT_ACCEPTED and an ended
late-fill watch included (T-FSM-011), and one for an execution on an ABANDONED trade (T-FSM-313).

## What the owner should know before the freeze

The figures are computed from the ladder files. They show the arithmetic and recommend nothing. No plan and
no stage is expected to be reached.

1. **On a $5,000 account at the proposed settings, with a book just opened, this choice changes no size.**
   One SPY option at 0.45 uses $45 of the $5,000. How much one trade may lose stays your figure (D-41); this
   record recommends none.
2. **Where the plan decides, a stage reached after a win raises the size of the next trade,** never above the
   risk settings. From 5,000 to 6,150 it is +23%: with an SPX option at 4.00, 15 contracts instead of 12.
3. **Completing a week usually lowers the bound,** because the next week holds money back. At the end of week
   1 of WM235K it goes from 7,565 to 5,225 (−31%). In that plan it falls at 12 of the first 13 completions, by
   11% to 34%.
4. **A RESET puts held money back at risk.** WM235K in week 14 with 110,000 in the book has a stage of 5,905,
   because 104,095 is held. After a RESET to the same 110,000, weeks 1 to 11 complete at once, week 12 is in
   use, and the stage is 42,361.
5. **The day the plan step arrives, automated entries stop,** Dry Run included, and Go Live is refused, until
   you have opened the book of every plan that an active strategy names. That is one opening for paper and
   one for live, so two for each such plan. Paper entries wait for the paper book, live entries for the live
   book. An opening waits until every trade on that plan is finished there.
6. **One cent of unexplained difference in a practice book refuses Go Live,** until a REPAIR. $0.01 is enough.
   Without Go Live no new live position opens, by hand or automatically. Exits and protective orders of a
   position you already hold still go out.
7. **Paper sizes can differ from live sizes,** because the accounts differ. At the proposed 1.0% and an SPY
   option at 0.45, a paper account of $200,000 gets 44 contracts and a live account of $5,000 gets 1, with the
   same $5,000 stage.
8. **An automated entry cannot be enlarged by hand.** A change from 12 to 13 contracts is refused. You place
   an order of your own beside it.
9. **A plan can stop trading.** In week 14 of WM235K, 104,095 of 134,095 is held. If the other 30,000 is
   lost, the stage is 0 and automated entries on that plan end until you add money or reset it.
10. **Your own trades use the plan too.** A manual ticket or a spread starts with the active plan. While it is
    open it takes room from automated entries, and its result moves the book. Choose "none" to keep it out.

## Consequences
- For the same state, price and configuration, no quantity is above the one ADR-0024 would have given. The
  owner's rule "no leverage escalation or forced trades to meet a wealth target" holds against that measure.
  Measured against the trade before it, size can rise after a win, as said above.
- Later Decisions of a session can differ, because an entry the plan refused leaves room for another one.
- The plan becomes an input to trading. A fault in the tracker can stop automated entries, which is why its
  independent calculator (T-WM-014) covers the stage and comes before live use.
- A plan's book capital is the plan's own count. A $5,000 plan on a $2,000 account names $5,000; the risk
  settings, which use real equity, hold there.

## Alternatives not taken
- **The plan's capital replaces the risk budget.** One stop could then lose a large part of the account; it
  is the state ADR-0024 ended.
- **The stage as the base of the risk percent,** `risk_capital = min(equity, cap, stage capital)`. One formula
  instead of two, and the stage would shape every trade; but sizes shrink further (week 2 of WM235K at 1.0%:
  a budget of $42.48 instead of $77.23), and the owner asked to deploy the plan's capital, not less.
- **A week that falls back, with a stage that may not rise by it.** It needs a second memory of the stage
  before, and the held money of a later week would be traded again after a loss.
- **The plan's free capital taken off the tickets.** The approved ticket already works with the capital of the
  plan, so the figure stays as information. It is no check, and no quantity depends on it (19 §4).
- **A change to an automated entry judged like a new entry,** by the risk budget and the plan step. Refusing it
  is simpler, and the quantity and the limit then always come from the ApprovedIntent.

## Found while writing this record
What was open and is settled now stands in section B (P14, P21, P24 … P30), in 15 §9 and in 17 §5. These
points are not changed here.

- **CR-97 has no text yet.** 04 §9, 10 §3a, 15 §1, 21 §1, 25 and REQ-WM-014 still say that a plan is a data
  file. This record keeps that; point 11 and the M6 row of 27 name CR-97. Its text comes with a record of
  its own, before the task list that first writes a wealth posting. Its text has to say what a new ladder
  version does to the week in use, and that choosing one needs re-authentication.
- **In two ladders EndWeek is not T3 plus the held amount.** It is lower by $1 to $52, in 9 weeks of WM2310K
  and in 19 of WM2320K. There a week completes a little before the traded part has reached T3. The rule of
  CR-62 is clear in both cases; the figures belong to D-28.
- **"Active plan" names two things** in the specification: the evaluation plan of the engine (04, 08, 12)
  and the wealth plan the page shows. That is older than this record.
- **ADR-0022, point 4,** still describes a size taken from a plan or from a fixed amount. ADR-0024 is the
  later record and ended that; this record does not bring it back.
- **Another plan for a lane can raise the bound of that lane.** It needs no rule of its own: it is an edit of
  the strategy, so it makes a new version, and a new version sends no live entry before the owner has approved
  it with re-authentication (16 §8). The risk settings stay the ceiling.

## Verification
Run on 2026-12-24 on the text of this record.

- `node scripts/check-spec.mjs` passes on the changed text.
- The old and the new words of the ten requirements were compared with the files by a script, and so were
  the words this record quotes in the tables of changed text; none differs.
- The rule was run on all five ladders by a script: 1,197,902 steps of gains and losses, 598,497 of them
  losses. No loss raised the stage, and no stage was above the money that was there.
- Every figure in this record, in 07, 15 §2, 30 §3a and in scenarios 76, 94 and 96 was computed from the
  ladder files by a script. `Withdraw + Roll = EndWeek` holds in every row of the five ladders.
- The Rust tests of `core` and `api`, which read some of these pages, were run on the changed text. One
  fails, the test of the examples of 19 §4 that ADR-0038 section E names. It fails in the same way on the
  text before this record. The other crates' tests were not run.
- No file under `ui/`, `crates/` or `xtask/` is changed, so the UI gates were not run.
- Not tested: the rule as built. No code of the plan step exists.
- The page texts were written by Claude Opus 5.6. Three independent reads were made by a model that did not
  write it, the second and the third of the page texts too; the corrections of the third are in its own words.
  The sentences that only follow from them were fitted by the author and not read again: T-RSK-004, the rows
  of 19 §3, the row of 28 §1 on opening a book, `docs/ui/` and the tables of this record.

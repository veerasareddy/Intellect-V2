# 15 — Wealth tracker

The wealth plans are a **tracker and a projection**. They read the ledger. They never approve, force
or hurry a trade, and only the RiskAuthority sizes (30). One value of a plan reaches it, the **stage
capital** (§2): an upper bound that can lower the quantity of an automated entry and never raise it
(REQ-WM-015, ADR-0042).

Every plan is a hypothetical planning objective. $5,000 to $500,000 and 23% per successful trade
are the arithmetic of a ladder, not an expected or promised return (REQ-WM-001, REQ-RSH-008).

## 1. Plans (REQ-WM-001)

| Plan | Seed | Weeks in ladder |
|---|---|---|
| WM231K | $1,000 | 25 |
| WM232K | $2,000 | 25 |
| WM235K | $5,000 | 25 |
| WM2310K | $10,000 | 25 |
| WM2320K | $20,000 | 25 |

The week counts are those of the ladder files; the plan file is the truth and a test compares
this table with it (T-WM-001).

Each plan is a weekly ladder with the columns of the V1 files:
`Week, Start, TradeStart, T1, T2, T3, Held%, HeldAmt, Profit, EndWeek, W%, Withdraw, Roll,
CumWithdraw, Total, Phase, Notes`.

**A ladder is a plan template, not a forecast.** Every number in it is a target. `Notes` is a
template label from V1; texts such as "GUARANTEED WEEK" are shown with the prefix "Plan note:"
and never as a promise of returns (REQ-WM-010).

Example, WM235K weeks 1–4:

| Week | Start | TradeStart | T1 | T2 | T3 | Held% | HeldAmt | Profit | EndWeek | Withdraw | Roll | Phase | Notes |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 5,000 | 5,000 | 6,150 | 7,565 | 9,305 | 0% | 0 | 4,305 | 9,305 | 1,582 | 7,723 | Foundation | Plan note: GUARANTEED WEEK |
| 2 | 7,723 | 4,248 | 5,225 | 6,427 | 7,905 | 45% | 3,475 | 3,657 | 11,380 | 1,369 | 10,011 | Foundation | Plan note: GUARANTEED WEEK |
| 3 | 10,011 | 5,506 | 6,772 | 8,330 | 10,246 | 45% | 4,505 | 4,740 | 14,751 | 1,624 | 13,127 | Foundation | Plan note: GUARANTEED WEEK |
| 4 | 13,127 | 7,220 | 8,881 | 10,923 | 13,435 | 45% | 5,907 | 6,215 | 19,342 | 1,989 | 17,353 | Foundation | $15K HIT |

Ladders are data files in `content/wealth/`, one per plan, with their rules and worked examples
(REQ-WM-014). The owner may edit a copy. When a week completes and what a withdrawal is are settled
in §2 and §6 (ADR-0042); the other ladder rules are owner decision D-28.

**What Intellect calculates (D-82, ADR-0060).** A column that follows from other columns is not data: Intellect calculates it
and reads no value of it from a file. These are Profit = EndWeek − Start; Roll = EndWeek − Withdraw; CumWithdraw, the sum of
Withdraw from week 1 to this week; Total = Roll + CumWithdraw; and the Start of every week after the first, which is the Roll of
the week before. Every other column is data of the plan. The reference calculator of REQ-WM-014 calculates these columns too
(T-WM-014). Built in M6, with the ladder as a versioned record (CR-97).

**The ladder's check.** The engine checks a ladder before it uses it: the weeks run from 1 to the
last without a gap; TradeStart, T1, T2, HeldAmt and EndWeek are there in every week and none is
negative; EndWeek rises from week to week; and TradeStart ≤ T1 ≤ T2 in every week. When a ladder is
missing or fails this check, the stage capital of its plan is unknown (30 §3a).

## 2. Capital (REQ-WM-002, REQ-WM-003)

| Quantity | Definition |
|---|---|
| Book | One per plan and environment, `paper` or `live`. Every posting stores its environment and its account. So a plan continues across brokers, and a paper result never moves the capital of a live trade. A paper book is practice and is never called real money. A book takes the results of trades that became CLOSED_FINAL after its opening. A trade that was final before it posts nothing to it, and neither does a later correction of that trade |
| Book capital | `OPENING_BALANCE + Σ money postings` of that book (TRADE_PNL, WITHDRAWAL, RESET, MANUAL_ADJUST, REPAIR). Never a credit: by itself the engine posts only the net result of a closed trade of this environment's accounts and its later corrections, and every other posting is an owner command |
| Week in use | The opening and a RESET start at week 1. A week completes when a posting takes book capital to its EndWeek figure, and the next week is then in use. One posting may complete several weeks; so may the opening and a RESET. There is no calendar roll. A loss, a withdrawal or a correction never moves the week in use back. After the last week has completed, its row stays in use |
| Pending loss | The realized loss, fees included, on closed quantity of this book's trades that no TRADE_PNL posting holds yet. It is counted for each closing fill: the loss of the quantity it closes, with its own fees and the entry fees of that quantity; a fee not reported yet is taken from the fee schedule (09 §2a). A pending gain counts as zero and offsets no loss, as in 30 §3 |
| Traded part | `book capital − pending loss − HeldAmt of the week in use` |
| Stage capital | The highest of TradeStart, T1 and T2 that the traded part has reached. Below TradeStart it is the traded part itself. When that is negative it is 0. T3 is not a stage |

There is no sizing credit and no floor credit. The stage capital is an upper bound (30 §3a), not
money of its own.

**Example, several weeks at once.** A WM235K book opened with $20,000 completes weeks 1 to 4 with its
opening (EndWeek 9,305, 11,380, 14,751 and 19,342). Week 5 is in use and holds 7,809. The traded part
is 12,191 and the stage capital 11,739 (T1). More cases are in 30 §3a.

**Held money stays held.** In week 14 of WM235K, 104,095 of a book of 134,095 is held. If the traded
30,000 is lost, the stage capital is 0, and automated entries on that plan end until the owner adds
money or resets the plan.

Posting kinds: `OPENING_BALANCE`, `TRADE_PNL`, `WITHDRAWAL`, `RESET`, `MANUAL_ADJUST`, `REPAIR`.
A TRADE_PNL posting is written by the AccountAuthority in the **same journal commit** as the
trade's `TradeClosedFinal`, so a closed trade that counts for an opened book cannot exist without its
wealth effect and the reverse (REQ-WM-002). It goes to the book of the plan stored on the trade (§4), in
the environment of the trade's account. Corrections post a separate TRADE_PNL with the difference (09 §7).

## 3. A loss below the seed

When losses take book capital below the week-1 seed, the full loss is posted and book capital
shows the truth. The journey state becomes BELOW_SEED (§8.4). Nothing is credited back. The stage
capital falls with the book, and the RiskAuthority goes on sizing on the account's real equity
(30 §3).

Example (WM235K in week 1, book capital $5,200, loss $700): TRADE_PNL −700.00 → book $4,500, state
BELOW_SEED, gap to seed $500, stage capital $4,500.

## 3a. What each number is

| Number | What it is | Does it decide a trade? |
|---|---|---|
| Book capital | Opening balance plus money postings attributed to the plan in one environment. It is the plan's own count: a $5,000 plan on a $2,000 account still names $5,000, and the risk settings, which use real equity, hold there | No. The stage capital is computed from it |
| Stage capital | The capital of the stage the book has reached (§2) | It is an upper bound under the risk settings: what is free of it can lower the quantity of an automated entry, never raise it (30 §3a) |
| In use, and free | The committed risk of the plan's trades (30 §5), and the stage capital less that, never below zero | The free part is the bound |
| Broker buying power | What the broker will accept now | It is a ceiling checked by the RiskAuthority (REQ-RSK-004) |
| Risk capital | The execution account's real equity, limited by `risk.capital_cap` | Yes: it is the base of sizing (30 §3) |

The Wealth and Portfolio pages show book capital and broker buying power as separate numbers. The
Wealth page shows the stage capital, what of it is in use and what is free, each with the label
"Upper bound under the risk settings" (REQ-UI-033).

`wealth_drift` must be 0 (§7), including after partial fills and fee corrections: fees are
attributed per execution (09 §3), and a fee correction posts the difference once to the plan
that received the trade (T-WM-006, scenario `LATE_FEE_CORRECTION_REVISED`).

## 4. One value for the RiskAuthority, and the plan of a trade (REQ-WM-015, ADR-0042)

**The value.** `trading::wealth` offers the RiskAuthority the stage capital with the week and the
milestone it came from, or "unknown" with its cause (30 §3a). The trading core computes it from its
own state at the moment of the decision, never from a projection table. The tracker offers no
quantity, no approval and no block. No milestone the book has not reached, no shortfall, no journey
state and no week grade is an input to the RiskAuthority, a scanner, a strategy or a shield.
Scanners, strategies, shields and the account do not read the stage capital (06 L19).

**The plan of a trade.** It is fixed at entry and stored in the order record and on the trade:

| Trade | Its plan |
|---|---|
| Automated | The plan its lane names (REQ-SIG-004) |
| Manual single-leg, spread | The ticket's choice, by default the active plan; "none" is allowed (REQ-SPR-010) |

The stored plan does two things. It routes the TRADE_PNL posting, and it counts the trade's committed
risk as in use (30 §5). A trade with no plan posts nothing to wealth. A later entry of the same trade
keeps the trade's plan, and a continuation trade keeps the plan of the trade it continues
(REQ-ACC-012). A later change of the lane, or of the active plan, moves no trade. While the plan's book
is not opened in the environment, a ticket says that the result will not count (§2).

## 5. Exclusions (REQ-WM-005)

DRY-book trades and trades executed by a simulated venue never post to wealth. The posting
function refuses them with `WEALTH_EXCLUDED_BOOK`. So a Dry Run entry reads the stage capital of its
environment's book and never moves it.

## 6. Owner actions (REQ-WM-007)

| Action | Operation (19) | Posting |
|---|---|---|
| Open the book of a plan | The adjustment command, re-authenticated | OPENING_BALANCE, once per plan and environment, with a mandatory reason. Refused with `TRADES_NOT_FINAL` while a trade that names this plan in this environment is unfinished: it is PLANNED, or an order of it can still fill (a late-fill watch included, 08 §Order), or it has a fill and is not CLOSED_FINAL. A trade that ended without a fill holds nothing up. An execution that opened a continuation trade counts for that trade alone. The refusal names the trades. DRY trades do not count here |
| Record withdrawal | The withdrawal command | WITHDRAWAL (negative). The amount entered is above zero. The plan's Withdraw figure is shown beside it as the planned amount; a plan never moves money |
| Adjust / reset / repair | The adjustment command, re-authenticated | MANUAL_ADJUST, RESET or REPAIR with a mandatory reason. A RESET is refused with `TRADES_NOT_FINAL` under the rule of the opening. A REPAIR is accepted only while a drift stands; the engine computes the amount, which is the drift with the opposite sign |
| Reset, the amount | The same command | The owner enters the book capital the plan starts again with; the seed of the ladder is proposed. The posting is that figure less the book capital of the moment. The dialog shows the book capital of that moment and says that the held money of the weeks before is traded again; the engine computes the posting when it accepts the command |
| Switch active plan | The active-plan command | none; attribution of past trades is unchanged. `wealth.active_plan` names one plan, and each environment shows and uses its own book of it |

Every command that posts names the plan and the account the money belongs to; the environment is that
of the account (05). The adjustment command needs re-authentication, because an opening, an
adjustment, a reset or a repair can raise the stage capital (21 §5). Before the opening every other
command that posts is refused. That, a second opening and a REPAIR without a drift are refused with
`WEALTH_COMMAND_REFUSED`.

## 7. Invariant

`wealth_drift` (SCOPE, 20) compares, per plan and environment, book capital against
`OPENING_BALANCE + Σ net P&L of the LIVE or PAPER trades (never DRY or simulated, §5) that name the plan in that environment and became CLOSED_FINAL after the opening + Σ owner postings`.
Any non-zero value is a code defect (T-WM-006). While it stands the stage capital is unknown, and
automated entries on that plan in that environment end as NO_TRADE with `PLAN_CAPITAL_UNKNOWN`. Exits,
protection, manual orders and the other plans go on (16 §7).

A drift ends when its cause is explained by a REPAIR posting (08 T-FSM-178). A REPAIR corrects the
book to its trades and owner postings, so it counts in book capital and not among the owner postings
of this comparison.

## 8. Dollar-to-dollar plan tracking (REQ-WM-011 … REQ-WM-014)

The goal of a selected plan is to carry it through its ladder with every dollar accounted for.
V2 guarantees the **tracking**; it does not guarantee that the plan is completed or that any
week's target is reached.

**8.1 Plan Statement (per plan, environment and week).**

```
opening book capital
 + Σ TRADE_PNL            (net of fees; late corrections included)
 + Σ deposits and owner adjustments (RESET and REPAIR included)
 + Σ WITHDRAWAL (negative postings)
 = closing book capital          (= next week's opening book capital, exactly)
```

Each term is a sum of journal postings; the statement is rebuilt from the journal and must equal
the live projection (T-WM-006). Next to each ladder row the Wealth page shows **plan** and
**actual** (Start, TradeStart, T1, T2, T3, Profit, EndWeek, Withdraw, Roll) with the variance in
dollars (REQ-WM-012). A trade still PROVISIONAL is shown as pending, not as plan progress. `Roll` is
what the plan leaves in the book after the planned withdrawal; nothing is rolled on a date.

A week ends with the posting that completes it (§2). A posting belongs to the week that was in use
when it was posted. When it completes further weeks at once, each of them has a statement without a
posting, whose opening equals its closing. A RESET belongs to the week it ends; the weeks are then
counted from 1 again, and the statements before it stay as they are.

**8.2 Rules are data, rounding is exact.** The rules that turn actual results into the next
week's numbers (completion of a week, held amount, stage, planned withdrawal) are fields of the plan
file, each with a worked example for that plan, a week with a held amount among them. They are not in
engine code. All arithmetic is integer micro-dollars rounded to the cent (half up); the remainder
stays in capital. In every row of a ladder `Withdraw + Roll = EndWeek` holds exactly. An independent
reference calculator, written without engine code, replays scripted win, loss, partial-exit and
fee-correction sequences for all five plans and must match the engine to the cent, the week in use
and the stage capital included (T-WM-014). It comes before live use, because a fault here can stop
automated entries.

**8.3 Why a trade differed from what was hoped.** There is no plan-deviation record. An entry
that was refused, sized to zero, lowered by the plan's bound or partly filled is explained by its
Decision record and its ConfigReceipt (REQ-SIG-006, REQ-CFG-009), which name the gate, the values
and the reason. The Wealth page links each week to the Decisions of that week.

**8.4 Plan journey (per plan and environment, derived from postings only; 08 §Wealth plan journey).**
The state is shown and is never an input to a trade (§4).

| State | Meaning |
|---|---|
| ON_PLAN | Book capital within the plan's band for the week (the band is plan data) |
| AHEAD / BEHIND | Above or below the band, with the dollar gap |
| BELOW_SEED | Book capital is under the week-1 seed (§3), with the dollar gap |
| RECONCILING | `wealth_drift` ≠ 0: a defect, shown until explained. Automated entries on this plan in this environment are blocked while it stands (§7) |
| COMPLETE | Book capital has reached the EndWeek figure of the final week. This is arithmetic completion, not a promise of profit. The row of that week stays in use (§2) |

On COMPLETE the system issues a completion report: weeks on plan, total variance in dollars,
withdrawals, final book capital.

## 9. Projection (REQ-WM-016)

The Wealth page shows two lines, each labelled:

| Line | What it is | Label |
|---|---|---|
| The ladder | The plan's targets week by week | "Hypothetical plan. Not a forecast." |
| At your results | Book capital carried forward week by week using the owner's own closed LIVE or PAPER trades: win rate, average win, average loss, fees, trades per week and the largest drawdown, at the risk settings in force (30 §3) | "From n closed trades. Past results do not predict future results." |

Rules:
- The projection includes losing weeks and costs. It is computed by the engine from the ledger.
- With fewer than `wealth.projection_min_trades` closed trades it shows "not enough trades" and
  no number.
- It does not take the bound of a stage into account (30 §3a), and the page says so.
- It shows a range, not a single line, and never states a probability of reaching a target
  unless the study workflow of 32 produced it with its sample size.
- No figure of the projection feeds back into the engine. Of the ladder the engine uses only the row of
  the week in use and the EndWeek figures (§2).

## Spreads and structure tagging (REQ-SPR-010, REQ-WM-008)

A spread posts its result to the wealth plan chosen in its ticket, by default the active plan, or to
none, once that plan's book is opened in the environment (§2). The plan never changes its quantity; its
maximum loss counts as in use (30 §5).
Spread quantity and its checks are in 14 §10 and 30 §6. Every posting records `structure` (SINGLE or SPREAD) and
`lane` (the strategy lane, or `MANUAL` for a trade the owner entered), so Portfolio can show the plan total and, inside it, how much came from spreads.

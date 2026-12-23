# 15 — Wealth tracker

The wealth plans are a **tracker and a projection**. They read the ledger. They never size,
approve, block, delay or force a trade (REQ-WM-015, ADR-0024). Position size comes only from the
RiskAuthority (30).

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

| Week | Start | TradeStart | T1 | T2 | T3 | Held% | Profit | EndWeek | Withdraw | Roll | Phase | Notes |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 5,000 | 5,000 | 6,150 | 7,565 | 9,305 | 0% | 4,305 | 9,305 | 1,582 | 7,723 | Foundation | Plan note: GUARANTEED WEEK |
| 2 | 7,723 | 4,248 | 5,225 | 6,427 | 7,905 | 45% | 3,657 | 11,380 | 1,369 | 10,011 | Foundation | Plan note: GUARANTEED WEEK |
| 3 | 10,011 | 5,506 | 6,772 | 8,330 | 10,246 | 45% | 4,740 | 14,751 | 1,624 | 13,127 | Foundation | Plan note: GUARANTEED WEEK |
| 4 | 13,127 | 7,220 | 8,881 | 10,923 | 13,435 | 45% | 6,215 | 19,342 | 1,989 | 17,353 | Foundation | $15K HIT |

Ladders are data files in `content/wealth/`, one per plan, with their rules and worked examples
(REQ-WM-014). The owner may edit a copy. The exact ladder rules are owner decision D-28.

## 2. Capital (REQ-WM-002, REQ-WM-003)

| Quantity | Definition |
|---|---|
| Book capital | `OPENING_BALANCE + Σ money postings` (TRADE_PNL, WITHDRAWAL, RESET, MANUAL_ADJUST, REPAIR). Real money only |
| Week | Advances when book capital reaches the week's T3 or at the scheduled weekly roll (`roll_at_advance`) |
| Level | `trade_start` / T1 / T2 / T3 = highest milestone reached by book capital in the current week. A display value |

There is no sizing capital, sizing credit or floor credit.

Posting kinds: `OPENING_BALANCE`, `TRADE_PNL`, `WITHDRAWAL`, `RESET`, `MANUAL_ADJUST`, `REPAIR`.
A TRADE_PNL posting is written by the AccountAuthority in the **same journal commit** as the
trade's `TradeClosedFinal`, so a closed trade cannot exist without its wealth effect and the
reverse (REQ-WM-002). Corrections post a separate TRADE_PNL with the difference (09 §7).

## 3. A loss below the seed

When losses take book capital below the week-1 seed, the full loss is posted and book capital
shows the truth. The journey state becomes BELOW_SEED (§8.4). Nothing is credited back and
nothing about sizing changes: the RiskAuthority sizes on the account's real equity (30 §3).

Example (WM235K, book capital $5,200, loss $700): TRADE_PNL −700.00 → book $4,500, state
BELOW_SEED, gap to seed $500.

## 3a. What each number is

| Number | What it is | Does it decide a trade? |
|---|---|---|
| Book capital | Opening balance plus money postings attributed to the plan | No. It is a report |
| Broker buying power | What the broker will accept now | It is a ceiling checked by the RiskAuthority (REQ-RSK-004) |
| Risk capital | The execution account's real equity, limited by `risk.capital_cap` | Yes: it is the base of sizing (30 §3) |

The Wealth and Portfolio pages show book capital and broker buying power as separate numbers
(REQ-UI-033).

`wealth_drift` must be 0 (§7), including after partial fills and fee corrections: fees are
attributed per execution (09 §3), and a fee correction posts the difference once to the plan
that received the trade (T-WM-006, scenario `LATE_FEE_CORRECTION_REVISED`).

## 4. No sizing interaction

The tracker is not an input to the RiskAuthority, a scanner, a strategy or a shield
(REQ-WM-015, 06 L19). A strategy lane names the plan its results count toward; that name routes
the TRADE_PNL posting and nothing else (REQ-SIG-004).

## 5. Exclusions (REQ-WM-005)

DRY-book trades and trades executed by a simulated venue never post to wealth. The posting
function refuses them with `WEALTH_EXCLUDED_BOOK`.

## 6. Owner actions (REQ-WM-007)

| Action | Operation (19) | Posting |
|---|---|---|
| Record withdrawal | The withdrawal command | WITHDRAWAL (negative) |
| Adjust / reset / repair | The adjustment command | MANUAL_ADJUST, RESET or REPAIR with a mandatory reason |
| Switch active plan | The active-plan command | none; attribution of past trades is unchanged |

## 7. Invariant

`wealth_drift` (REPORT) compares, per plan, book capital against `OPENING_BALANCE + Σ net P&L
of CLOSED_FINAL trades attributed to the plan + Σ owner postings`. Any non-zero value is a
code defect (T-WM-006). It is reported; it never pauses trading.

## 8. Dollar-to-dollar plan tracking (REQ-WM-011 … REQ-WM-014)

The goal of a selected plan is to carry it through its ladder with every dollar accounted for.
V2 guarantees the **tracking**; it does not guarantee that the plan is completed or that any
week's target is reached.

**8.1 Plan Statement (per plan, per week).**

```
opening book capital
 + Σ TRADE_PNL            (net of fees; late corrections included)
 + Σ deposits and owner adjustments
 − Σ WITHDRAWAL
 = closing book capital          (= next week's opening book capital, exactly)
```

Each term is a sum of journal postings; the statement is rebuilt from the journal and must equal
the live projection (T-WM-006). Next to each ladder row the Wealth page shows **plan** and
**actual** (Start, TradeStart, T1, T2, T3, Profit, EndWeek, Withdraw, Roll) with the variance in
dollars (REQ-WM-012). A trade still PROVISIONAL is shown as pending, not as plan progress.

**8.2 Rules are data, rounding is exact.** The rules that turn actual results into the next
week's numbers (when a week advances, held amount, withdrawal, roll) are fields of the plan file,
each with a worked example for that plan. They are not in engine code. All arithmetic is integer
micro-dollars rounded to the cent (half up); the remainder stays in capital, so
`Σ withdrawals + roll = closing book` holds exactly. An independent reference calculator, written
without engine code, replays scripted win, loss, partial-exit and fee-correction sequences for
all five plans and must match the engine to the cent (T-WM-014).

**8.3 Why a trade differed from what was hoped.** There is no plan-deviation record. An entry
that was refused, sized to zero or partly filled is explained by its Decision record and its
ConfigReceipt (REQ-SIG-006, REQ-CFG-009), which name the gate, the values and the reason. The
Wealth page links each week to the Decisions of that week.

**8.4 Plan journey (derived from postings only; 08 §Wealth plan journey).**

| State | Meaning |
|---|---|
| ON_PLAN | Book capital within the plan's band for the week (the band is plan data) |
| AHEAD / BEHIND | Above or below the band, with the dollar gap |
| BELOW_SEED | Book capital is under the week-1 seed (§3), with the dollar gap |
| RECONCILING | `wealth_drift` ≠ 0: a defect, shown until explained. It does not pause entries |
| COMPLETE | The final week's roll was posted. This is arithmetic completion, not a promise of profit |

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
- It shows a range, not a single line, and never states a probability of reaching a target
  unless the study workflow of 32 produced it with its sample size.
- No figure on this page feeds back into the engine.

## Spreads and structure tagging (REQ-SPR-010, REQ-WM-008)

A spread posts its result to the wealth plan chosen in its ticket, by default the active plan.
Spread quantity and its checks are in 14 §10 and 30 §6. Every posting records `structure` (SINGLE or SPREAD) and
`lane` (the strategy lane, or `MANUAL` for a trade the owner entered), so Portfolio can show the plan total and, inside it, how much came from spreads.

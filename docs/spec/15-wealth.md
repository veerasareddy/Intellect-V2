# 15 — Wealth Models

## 1. Plans (REQ-WM-001)

| Plan | Seed | Weeks in ladder |
|---|---|---|
| WM231K | $1,000 | 25 |
| WM232K | $2,000 | 25 |
| WM235K | $5,000 | 24 |
| WM2310K | $10,000 | 24 |
| WM2320K | $20,000 | 24 |

Each plan is a weekly ladder with columns (from the V1 CSVs):
`Week, Start, TradeStart, T1, T2, T3, Held%, HeldAmt, Profit, EndWeek, W%, Withdraw, Roll,
CumWithdraw, Total, Phase, Notes`.

**A ladder is a plan template, not a forecast.** Every number in it is a target. `Notes` is a
template label from V1; texts such as "GUARANTEED WEEK" are shown as plan labels with the
prefix "Plan note:" and never as a promise of returns (REQ-WM-010).

Example, WM235K weeks 1–4:

| Week | Start | TradeStart | T1 | T2 | T3 | Held% | Profit | EndWeek | Withdraw | Roll | Phase | Notes |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 5,000 | 5,000 | 6,150 | 7,565 | 9,305 | 0% | 4,305 | 9,305 | 1,582 | 7,723 | Foundation | Plan note: GUARANTEED WEEK |
| 2 | 7,723 | 4,248 | 5,225 | 6,427 | 7,905 | 45% | 3,657 | 11,380 | 1,369 | 10,011 | Foundation | Plan note: GUARANTEED WEEK |
| 3 | 10,011 | 5,506 | 6,772 | 8,330 | 10,246 | 45% | 4,740 | 14,751 | 1,624 | 13,127 | Foundation | Plan note: GUARANTEED WEEK |
| 4 | 13,127 | 7,220 | 8,881 | 10,923 | 13,435 | 45% | 6,215 | 19,342 | 1,989 | 17,353 | Foundation | $15K HIT |

Ladders ship in the starter content pack; the owner may edit a copy.

## 2. Capital (REQ-WM-002, REQ-WM-003)

| Quantity | Definition |
|---|---|
| Book capital | `OPENING_BALANCE + Σ money postings` (TRADE_PNL, WITHDRAWAL, RESET, MANUAL_ADJUST, REPAIR) |
| Sizing credit | `Σ PLAN_FLOOR_CREDIT` (memo, not money) |
| Sizing (working) capital | Book capital + sizing credit |
| Week | Advances when sizing capital reaches the week's T3 or at the scheduled weekly roll (`roll_at_advance`) |
| Level | `trade_start` / T1 / T2 / T3 = highest milestone reached by working capital in the current week |

Posting kinds: `OPENING_BALANCE`, `TRADE_PNL`, `WITHDRAWAL`, `PLAN_FLOOR_CREDIT`, `RESET`,
`MANUAL_ADJUST`, `REPAIR`. A TRADE_PNL posting is written in the **same journal record
batch** as the trade's `TradeClosedFinal`, so a closed trade cannot exist without its wealth
effect and vice versa (REQ-WM-002). Corrections post a separate TRADE_PNL with the
difference (09-accounting-ledger §7).

## 3. Seed floor (REQ-WM-004)

Working capital never goes below the week-1 seed. When a loss would take it below:

1. Post the full loss as TRADE_PNL (book capital tells the truth).
2. Post the shortfall as PLAN_FLOOR_CREDIT (sizing capital returns to the seed).

Example (WM235K, working capital $5,200, loss $700): TRADE_PNL −700.00 → book $4,500;
PLAN_FLOOR_CREDIT +500.00 → sizing $5,000.

## 3a. Planning capital is not buying power (REQ-WM-009, review H06)

| Number | What it is | Can it buy contracts? |
|---|---|---|
| Book capital | Opening balance + money postings; real money attributed to the plan | Yes, up to broker buying power |
| Sizing credit (PLAN_FLOOR_CREDIT) | A memo that keeps the plan's sizing level at the seed after a loss | **No.** It changes the wealth model's quantity, never the money available |
| Broker buying power | What the broker will accept now | The ceiling for every entry |

The wealth model stays the only sizing authority. Its quantity is never silently reduced: if
the order's cost plus open reservations exceeds the broker's buying power, the entry is refused
with `INSUFFICIENT_BUYING_POWER` and the evidence (cost, reservations, buying power) is shown.
The UI shows the three numbers separately on Wealth and Portfolio.

`wealth_drift` must be 0 (§7), including after partial fills and fee corrections: fees are
attributed per execution (09 §3), and a fee correction posts the difference once to the plan
that received the trade (T-WM-006, scenario `LATE_FEE_CORRECTION_REVISED`).

## 4. Sizing interaction

The sizer (12-signals-oss-vog §7) reads the level capital for the active plan of the lane.
V1 also capped sizing capital at the week-1 seed ("the max is the start point"); whether V2
keeps that ceiling is decision D-02.

## 5. Exclusions (REQ-WM-005)

DRY-book trades and trades executed by a simulated venue never post to wealth. The posting
function refuses them with `WEALTH_EXCLUDED_BOOK`.

## 6. Owner actions (REQ-WM-007)

| Action | Endpoint | Posting |
|---|---|---|
| Record withdrawal | `POST /v1/wealth/withdrawals` | WITHDRAWAL (negative) |
| Adjust / reset / repair | `POST /v1/wealth/adjustments` | MANUAL_ADJUST, RESET or REPAIR with mandatory reason |
| Switch active plan | `PUT /v1/wealth/active-plan` | none; attribution of past trades is unchanged |

## 7. Invariant

`wealth_drift` (REPORT) compares, per plan, book capital against `OPENING_BALANCE + Σ net P&L
of CLOSED_FINAL trades attributed to the plan + Σ owner postings`. Any non-zero value is a
code defect (T-WM-006).

## 8. Dollar-to-dollar plan tracking (REQ-WM-011 … REQ-WM-014, owner goal 2026-11-14)

The goal of a selected plan is to carry it through its ladder with every dollar accounted for.
V2 guarantees the **tracking**; it does not guarantee that the plan is completed or that any
week's profit target is reached.

**8.1 Plan Statement (per plan, per week).**

```
opening book capital
 + Σ TRADE_PNL            (net of fees; late corrections included)
 + Σ deposits and owner adjustments
 − Σ WITHDRAWAL
 = closing book capital          (= next week's opening book capital, exactly)
sizing credit: shown apart; never part of book capital
```

Each term is a sum of journal postings; the statement is rebuilt from the journal and must equal
the live projection (T-WM-006). Next to each ladder row the Wealth page shows **plan** and
**actual** (Start, TradeStart, T1, T2, T3, Profit, EndWeek, Withdraw, Roll) with the variance in
dollars. A trade still PROVISIONAL is shown as pending, not as plan progress.

**8.2 Rules are data, rounding is exact.** The rules that turn actual results into the next
week's numbers (when a week advances, held amount, withdrawal, roll) are fields of the plan in
the content pack, each with a worked example for that plan. They are not in engine code. All
arithmetic is integer micro-dollars rounded to the cent (half up); the remainder stays in capital,
so `Σ withdrawals + roll = closing book` holds exactly. The mock engine's implementation is not
the reference: an independent reference calculator, written without engine code, replays scripted
win, loss, partial-exit and fee-correction sequences for all five plans and must match the engine
to the cent (scenario 48).

**8.3 Plan deviations (REQ-WM-012).** A PLAN_DEVIATION is recorded whenever execution differs
from what the plan or strategy specified:

| Kind | Example |
|---|---|
| `RAIL_REFUSED` | Entry refused: max positions, daily loss, fat finger |
| `BUYING_POWER_REFUSED` | Plan quantity above broker buying power (REQ-WM-009) |
| `PARTIAL_FILL` | 200 of 1,000 filled; the rest cancelled |
| `TICK_SNAP` | Entry snapped down, target snapped up (REQ-MD-008) |
| `QTY_ROUNDED` | Rounding mode applied to the plan quantity |
| `CAP_APPLIED` | Owner-configured `max_contracts_cap` reduced the quantity |
| `TARGET_CHANGED` | A shield repriced the target (13 §4) |
| `ENTRY_MISSED` | Dry Run, kill switch, stale feed or start-safe pause (16 §4a) |

Each records planned and executed quantity and dollars. The runtime never reduces a quantity
silently: it either sends the wealth model's quantity or refuses with a named reason (8b rule).

**8.4 Plan journey (derived from postings only; 08 §Wealth plan journey).**

| State | Meaning |
|---|---|
| ON_PLAN | Book capital within the plan's band for the week (band is plan data) |
| AHEAD / BEHIND | Above or below the band, with the dollar gap |
| FLOOR_ENGAGED | Seed floor credit is active (§3) |
| RECONCILING | `wealth_drift` ≠ 0: a defect, entries on the plan paused until explained |
| COMPLETE | The final week's roll was posted. This is arithmetic completion, not a promise of profit |

On COMPLETE the system issues a completion report: weeks on plan, deviations by kind, total
variance in dollars, withdrawals, final book capital.

## Spreads and structure tagging (REQ-SPR-009, REQ-SPR-010, REQ-WM-008)

Spreads follow the wealth plan their strategy lane names, exactly like single-leg lanes. The
sizing rule is in 14-spreads §10. Every posting records `structure` (SINGLE or SPREAD) and
`lane`, so Portfolio can show the plan total and, inside it, how much came from spreads.


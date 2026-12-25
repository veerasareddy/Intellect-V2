# ADR-0024 — The wealth plan tracks; the risk authority sizes

> **Amended by ADR-0042 on 2026-12-24** (owner decision D-58), in points 1, 2, 4, 5 and 7: the stage a plan has reached is an upper bound of the size of an automated entry, applied after the sizing of point 2 and only downward; an unknown stage ends that entry as NO_TRADE; book capital is one book per plan and environment; a trade's plan is fixed at entry and "none" is allowed for a manual trade; a gain can raise a size through a stage the book has reached, never above the risk settings. What point 4 removed stays removed. The owner renewed the freeze with that record the same day (D-61). Where the two differ, the later record wins.

**Status:** Accepted — owner decision D-40, 2026-12-23 (change register row CR-02).
**Supersedes:** owner decision D-02, the sizing rule of 12 §7 and 15 §3–§4, REQ-SIG-011,
REQ-WM-004 and REQ-WM-009. **Amends:** ADR-0016 items 3 and 4.

## Context
The frozen text made the wealth plan "the only sizing authority". With the shipped defaults
(allocation 100%, round up) plan WM235K put $5,200 into one trade on a $5,000 plan; one Day Shield
stop (60%) lost about $3,100; the seed floor then posted about $3,100 of sizing credit so the next
trade was sized on $5,000 against about $1,900 of real money. A +23% target against a −60% stop
needs about 72% winners before costs. That is leverage escalation driven by a target.

## Decision
1. **Wealth is a tracker and a projection.** It reads the ledger and nothing else. It never sizes,
   approves, blocks, delays or forces a trade (REQ-WM-015).
2. **Size comes from the one risk authority** (ADR-0029):
   `qty = floor(risk_capital × risk.per_trade_risk_pct ÷ loss_per_unit)`, where risk capital is
   the execution account's real equity (limited by `risk.capital_cap`) and loss per unit is the
   loss at the shield's hard stop for a long option, or the maximum loss per unit for a spread
   (REQ-RSK-002). Rounding is down only; below one contract the outcome is NO_TRADE (REQ-RSK-003).
3. **Bounds:** position cost never exceeds `risk.max_position_cost_pct` of risk capital, and never
   the broker's buying power (REQ-RSK-004).
4. **Removed:** sizing capital, sizing credit, `PLAN_FLOOR_CREDIT`, `wealth.allocation_pct`,
   `wealth.rounding_mode`, the `PLAN_DEVIATION` record and the FLOOR_ENGAGED journey state. Book
   capital is opening balance plus real money postings (REQ-WM-003).
5. **Kept:** the five ladders as data, the weekly Plan Statement that balances to the cent, the
   journey state, plan and actual side by side, and the rule that a trade's net P&L posts once to
   the plan its lane names. All of it is reporting.
6. **Projection.** The Wealth page shows the ladder as a target line labelled hypothetical, and a
   projection from the owner's own closed trades that includes losing weeks, with its sample size
   (REQ-WM-016). $5,000 to $500,000 and 23% per successful trade are planning figures, never an
   expected return.
7. **No escalation.** No risk setting rises automatically; size never grows to recover a loss or
   to reach a plan target (REQ-RSK-008).

## Consequences
- A small account may size to zero contracts on SPX. That is correct behaviour and is shown with
  its reason; the owner chooses the risk fraction, the instrument or the capital.
- The defaults of `risk.per_trade_risk_pct`, `risk.max_position_cost_pct` and
  `risk.size_on_full_premium` are an owner decision (D-41). Until it is made the shipped defaults
  are the conservative ones in 18.
- The Wealth page loses its sizing figures; the spread ticket loses "size from a wealth plan".
  These are UI tasks of the wealth milestone (27).

## Alternative not taken
Keep plan-driven sizing with a low default allocation, round down and no sizing credit. It still
lets a target decide exposure.

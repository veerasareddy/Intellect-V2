# ADR-0029 — One risk authority: proposal, approved intent, order

> **Amended by ADR-0035 on 2026-12-23** (owner decision D-43): the age limit of the broker account summary is set per venue, and between two summaries the RiskAuthority lowers equity by realized losses and adds no gain. Where the two differ, the later record wins.
> **Amended by ADR-0046 on 2026-12-24**: point 5: the sums of the risk budget belong to one account and one book, no longer to all accounts together. The owner renewed the freeze with that record the same day (D-66). Where the two differ, the later record wins.

**Status:** Accepted — owner decision D-40, 2026-12-23 (change register row CR-07).
**Supersedes:** gates 6 to 8 of 12 §5 as signal-pipeline gates, the earlier REQ-API-009 wording,
the PortfolioGuard of 04 §8 (with ADR-0031).

## Context
Risk was judged twice: sizing, rails and mode ran in the pure signal pipeline on a snapshot, and
the account re-checked them at dispatch on the truth. Nothing was called the risk authority. A
Decision could say "risk PASS" for an order that was never allowed, or the reverse.

## Decision
1. **Three immutable records** (REQ-RSK-001):

   | Record | Made by | Holds | Says nothing about |
   |---|---|---|---|
   | `TradeProposal` | Signal pipeline (pure) | Contract, direction, entry and exit terms, strategy and config versions, market snapshot | Risk, quantity |
   | `ApprovedIntent` | RiskAuthority | The proposal's terms unchanged, quantity, risk reserved, every rail checked with its value | Whether the venue can take it now |
   | Order | AccountAuthority | The intent's terms unchanged, native identity | — |

2. **The RiskAuthority is the only place** that sizes, applies rails, reserves risk and approves
   (REQ-A-010). It lives in `trading::risk` and runs on the trading-core thread, so it decides on
   the same state the account will act on.
3. **Execution may refuse, never change.** Immediately before dispatch the account checks
   operational safety only: quote qualification, price band against the current quote, venue
   readiness and capability, mode, management policy, plan version, and that the intent is
   unexpired with its reservation held (REQ-API-009, REQ-RSK-006). A price move of more than one
   tick voids the intent and the proposal is sized again (REQ-RSK-003).
4. **Manual orders** pass through the same authority. The owner's quantity is checked against the
   rails and refused with a reason; it is never resized (REQ-RSK-007).
5. **One budget.** Every working entry holds a journaled reservation of its worst-case loss,
   released only on terminal evidence. `risk_capital − Σ committed risk ≥ 0` holds across all
   accounts and is rebuilt from the journal (REQ-RSK-005). There are no leases.
6. **Risk reduction is separate.** Protection, exits and cancels of entry orders are authorized by
   their own rule and are never gated by the RiskAuthority (REQ-SAF-004).
7. **The Decision record** names, for each gate, the component that judged it (REQ-SIG-006).

## Consequences
- 30 is the single description of sizing, rails, reservation and approval. 12 keeps the signal
  gates only.
- The type system carries the rule: an `ApprovedIntent` can be built only by `trading::risk`, and
  the account's entry function accepts nothing else.

## Alternative not taken
Keep the snapshot check in the signal pipeline as an early filter. It is a second judge of the
same question and was the source of the disagreement.

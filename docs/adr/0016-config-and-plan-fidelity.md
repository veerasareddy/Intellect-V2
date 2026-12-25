# ADR-0016 — Strategy and plan fidelity

> **Amended by ADR-0024 on 2026-12-23** (owner decision D-40): the wealth plan tracks and never sizes; there is no PLAN_DEVIATION record. The ConfigReceipt and the Plan Statement stay. Where the two differ, the later record wins.
> **Amended by ADR-0038 on 2026-12-24** (owner decision D-52): a ConfigReceipt holds the values in force at the entry decision, not the body of the version it names, and names the fields whose applied value was still waiting (REQ-CFG-009). Where the two differ, the later record wins.
> **Amended by ADR-0042 on 2026-12-24** (owner decision D-58): the first note above, "the wealth plan tracks and never sizes", now reads: the plan can lower the size of an automated entry and never raise it. The ConfigReceipt also holds the values of the plan step. There is still no PLAN_DEVIATION record. The owner renewed the freeze with that record the same day (D-61). Where the two differ, the later record wins.

**Status:** Accepted (owner instruction 2026-11-14, recorded as D-29)

## Context
The spec already stored a config version on each trade (REQ-CFG-005) and checked wealth drift.
The owner's goal is stronger: a strategy must run exactly as configured, and a selected wealth
plan must be tracked dollar for dollar. Without a record of what the config resolved to, and of
every difference between plan and execution, neither claim can be audited.

## Decision
1. A ConfigReceipt is written with every entry decision (REQ-CFG-009).
2. Only registered, recorded adjustments may change a configured value; no silent clamp,
   substitution or ignored setting (REQ-CFG-010). Every setting has a behavior test (REQ-CFG-011).
3. Each plan week has a Plan Statement that balances to the cent (REQ-WM-011); rules are plan
   data checked against an independent reference calculator (REQ-WM-014).
4. Differences between plan and execution are PLAN_DEVIATION records (REQ-WM-012); the plan has
   a derived journey and a completion report that promises arithmetic, not profit (REQ-WM-013).

## Consequences
- Two new journal events and tables (`config_receipts`, `plan_deviations`), eight transitions
  (T-FSM-173 … 180), five scenarios (46 – 50). No new crate, service or authority.
- The exact ladder formulas become an owner approval before S7 (D-28).

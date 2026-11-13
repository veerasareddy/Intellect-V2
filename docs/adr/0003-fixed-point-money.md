# ADR-0003 — Fixed-point money and prices

**Status:** Accepted · **Date:** 2026-11-12

## Context
V1's `round_to_tick` once turned 2.40 into 2.35 through floating-point error (L-14).

## Decision
`Px` = i64 micro-dollars, `Qty` = i64, `Money` = i128 micro-dollars. Decimal strings on the
wire. Tick rounding is integer division against the registry tier (REQ-A-016, REQ-MD-008).

## Consequences
- Exact ledger arithmetic; balanced entries can be checked with equality.
- Greeks and IV stay f64 because they never enter money math.

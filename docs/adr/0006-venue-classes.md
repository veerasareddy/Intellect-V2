# ADR-0006 — Venue classes A, B, C

**Status:** Accepted · **Date:** 2026-11-12

## Context
The owner wants sub-10 ms signal-to-fill on direct access (venue class B) and a path to
co-located exchange access. A broker API reached from a home connection cannot meet that
because network distance alone exceeds it.

## Decision
`ExecutionVenue` and `MarketFeed` are traits with three adapter classes: A (broker APIs:
IBKR, Tastytrade, Schwab, Tradier), B (FIX / DMA), C (native exchange: CME iLink 3, Cboe
BOE, with OPRA/MDP feeds). Only class A is built in V2.0. Latency commitments: internal
p99 ≤ 100 µs for all classes; venue class A measured per broker; class B signal → fill under
10 ms; class C signal → fill under 1 ms (REQ-PERF-007).

## Consequences
- Adding a class B or C venue changes no business logic.
- No latency number is claimed for a leg Intellect does not control.

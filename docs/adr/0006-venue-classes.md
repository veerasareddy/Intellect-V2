# ADR-0006 — Venue classes A, B, C

> **Superseded by ADR-0023 on 2026-12-23** (owner decision D-40): two broker adapters, no venue classes. Kept as history; do not build from it.

**Status:** Accepted · **Date:** 2026-11-12

## Context
The owner wants sub-10 ms signal-to-fill on direct access (venue class B) and a path to
co-located exchange access. A broker API reached from a home connection cannot meet that
because network distance alone exceeds it.

## Decision
`ExecutionVenue` and `MarketFeed` are traits with three adapter classes: A (broker APIs:
IBKR, Tastytrade, Schwab, Tradier), B (FIX / DMA), C (native exchange: CME iLink 3, Cboe
BOE, with OPRA/MDP feeds). Only class A is built in V2.0. Latency commitments (amended
2026-11-13, D-12): signal → transport handoff p99.9 ≤ 35 ms for all classes, durability
included; venue class A measured per broker; class B and C signal → fill reported as observed,
conditional benchmarks with stretch goals of 10 ms and 1 ms, never guaranteed (REQ-PERF-007).

## Consequences
- Adding a class B or C venue changes no business logic.
- No latency number is claimed for a leg Intellect does not control.

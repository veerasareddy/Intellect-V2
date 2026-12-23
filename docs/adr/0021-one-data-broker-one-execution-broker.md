# ADR-0021 — One data broker and one execution broker

> **Amended by ADR-0023 on 2026-12-23** (owner decision D-40): the venue lists are IBKR, tastytrade and the simulator. Where the two differ, the later record wins.
**Status:** Accepted — owner instruction 2026-11-15, recorded as D-34. Amends REQ-MD-004 and
REQ-A-019, the routing rows of 18, 11 §1 and 19 (`PUT /v1/routing`), and removes
`lane.{lane}.execution_venue`. It is a configuration simplification; it does not change order
semantics, authority, identities, durability or events.
## Context
The manifest let the owner pick a data venue and an execution venue for each instrument (12
settings), and a lane could name yet another execution venue. That is many ways to get a mixed
setup (SPX quoted by one broker and sent to a second, QQQ quoted and sent somewhere else) that
nobody intended, and each combination has to be certified and explained. The owner asked for the
opposite: one data broker for everything, one execution broker for everything.
## Decision
1. `routing.data_venue` (default tastytrade) is the one broker whose quotes and option data serve
   every instrument. `routing.execution_venue` (default ibkr) receives every new order for every
   instrument, lane, manual ticket and spread.
2. `routing.{instrument}.*` and `lane.{lane}.execution_venue` are removed. A lane has no venue.
3. Both must name a linked, connected venue. A change to `routing.execution_venue` applies to new
   trades only: a trade keeps the venue it was created on (REQ-A-019) and is managed there until
   it is closed. A change to `routing.data_venue` applies when no position is open (NEXT_FLAT).
4. The Config page shows the two as the first two choices under Connect, listing only connected
   brokers. A broker that serves orders or data cannot be disconnected until it is no longer the
   chosen one and holds no open trade.
5. Provider precedence (11 §1) becomes: series override, the configured data venue and the
   instrument's `history_provider`, then the market default. The history provider remains an
   instrument-level seam for global markets (ADR-0019).
## Consequences
Twelve settings become two. Certification is per venue, not per instrument-venue pair. A later
need for per-instrument routing (for example a futures broker) returns by a new ADR, not by a
silent setting.

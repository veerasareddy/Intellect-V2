# ADR-0017 — Option history keeper

> **Amended by ADR-0023 and ADR-0027 on 2026-12-23** (owner decision D-40): instruments are SPX, SPY and QQQ; the provider is chosen from the capability matrix (spec 31); the recorder is added. Where the two differ, the later record wins.

**Status:** Accepted (owner instruction 2026-11-14, recorded as D-30)

## Context
The Option Strike Scanner and VOG decide on each strike's own bars. V1 needed several fixes to
keep that data whole: history fills that missed contracts, a switch that unloaded data, token
refreshes racing a fill, and a fill counted complete with too few bars. The owner's rule is that
option data is always fresh, complete and survives restarts.

## Decision
A history keeper inside the MarketHub (no new authority, crate or service) keeps a per-contract
state recomputed from stored bars (REQ-MD-018), resumes after every restart (REQ-MD-019), tops up
all enabled instruments every 30 minutes (REQ-MD-020), refills at once on an instrument switch
(REQ-MD-021), gates entries on readiness of fillable contracts (REQ-MD-022) and lets DXFeed own
and repair fills (REQ-MD-023). Contracts no vendor can supply are named and excluded, never
invented.

## Amendment (ADR-0019)
DXFeed owning the fill is the V2.0 rule for the US markets. The provider is chosen per market from
certified providers (REQ-GLB-007); the keeper itself is unchanged.
## Consequences
- Entries on an instrument wait for its history; after a switch or restart there is a short
  pause. This is intended and measured in S1.
- Vendor pacing is real: fill speed depends on DXFeed and IBKR limits, found in S1.
- New: 11 §4a, 11 FSM rows T-FSM-181 … 191, scenarios 51 – 55, five config fields, four
  invariants, two alert keys, A17 on Health and Manual.

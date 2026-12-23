# ADR-0004 — Memory-mapped journal, group commit, deterministic client order IDs

> **Superseded by ADR-0031 on 2026-12-23** (owner decision D-40): the journal is a SQLite table; deterministic client order ids stay (ADR-0011). Kept as history; do not build from it.

**Status:** Superseded by ADR-0011 (2026-11-13) for steps 2–3 · **Date:** 2026-11-12

> Superseded: sending before the fsync completes is no longer allowed (review B01). The
> journal format and replay below still apply; client order IDs are replaced by the
> per-venue NativeOrderIdentity (spec 05 §1a, second review R03).

## Context
Durability must not cost the send path milliseconds of fsync, but a crash must never leave an
order whose existence the engine cannot prove.

## Decision
1. Append the order intent to a memory-mapped journal segment (about 1 µs).
2. Send the order with client order ID = OrderId.
3. A background thread fsyncs every 1 ms or 64 KB.
4. On restart, replay the journal and query every venue by client order ID; unknown orders
   stay UNKNOWN and block entries on their ExposureKey (REQ-A-013).

## Consequences
- The send path never waits for disk.
- The one crash window (sent, not yet fsynced) is closed by venue reconciliation: a venue order
  with an Intellect client ID and no journal record is imported and alerted.
- Requires every venue to support client order IDs or order references (conformance test).

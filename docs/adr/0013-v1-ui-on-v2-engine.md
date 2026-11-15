# ADR-0013 — The V2 UI is the V1 UI, fed by the V2 engine

**Status:** Accepted — owner signed D-13 option (a) with `DESIGN_FROZEN`, 2026-11-14. It replaces the
five-workspace layout of A1 v3.1 §2.0.

## Context
Three new V2 UI designs were built and compared with V1 side by side. The owner preferred V1's
look and page set. The reason for V2 is the engine (single authority by construction,
durable ledger, deterministic replay, Rust speed), not a new UI.

## Decision
1. The V1 frontend was copied into `ui/` and talks to the V2 engine contract. Pages deferred to
   V2.1 and code nothing used were removed on 2026-11-14. Until S4 an in-browser adapter
   (`ui/src/mock/`) backed by the V2 mock engine (`ui/src/engine/`) answers V1's `/api` and `/ws` calls
   from the V2 mock engine; it is the written-down contract the Rust engine implements.
2. The page set is V1's, minus pages deferred by D-14, plus the V2 additions listed in
   28 §1. The five-workspace layout in the reviewer's baseline is not adopted.
3. Every V2 safety rule still applies to the UI: simulated-data banner, no network except the
   local engine, explicit absent/null/stale/zero display, engine-link-lost banner, two-step
   confirmations where V1 had them.
4. Pages move from the adapter to the native `/v1` contract one at a time in Phase 2; the
   adapter is deleted when no page uses it.

## Consequences
- The prototype in `ui/` (DNA v3) is kept only as a reference for the V2 additions; it is
  not shipped.
- The UI requirements in 01 are re-pointed at V1 page names (28 §1 has the mapping).

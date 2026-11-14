# ADR-0013 — The V2 UI is the V1 UI, fed by the V2 engine

**Status:** Proposed — awaits the owner's explicit choice in D-13 (third review item 7). The A1 v3.1
baseline §2.0 specifies five workspaces; this ADR is the alternative the owner asked for on 2026-11-13.

## Context
Three new V2 UI designs were built and compared with V1 side by side. The owner preferred V1's
look and page set. The reason for V2 is the engine (single authority by construction,
durable ledger, deterministic replay, Rust speed), not a new UI.

## Decision
1. The V1 frontend is copied unchanged into `ui-v1/` and talks to the V2 engine contract.
   In Phase 1 an in-browser adapter (`ui-v1/src/mock/`) answers V1's `/api` and `/ws` calls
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

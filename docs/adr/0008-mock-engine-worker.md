# ADR-0008 — Mock engine behind the IntellectClient interface

> **Superseded by ADR-0028 on 2026-12-23** (owner decision D-40): the Rust simulator serves the UI. Kept as history; do not build from it.

**Status:** Accepted · **Date:** 2026-11-12

## Context
The owner approves the UI on mock data before any engine work. Switching to the real engine
later must not require rewriting pages.

## Decision
Pages use only the `IntellectClient` interface (REQ-MOCK-002). Implementations:
`fixture` (rich static data), `mock` (deterministic simulated engine speaking the `/v1/live`
envelope, intended to run in a Web Worker), `live` (the Rust engine, Phase 2). Chosen by
`VITE_DATA_SOURCE`.

## Consequences
- The prototype exercises the same contract the engine will serve.
- The mock implements the spec's ledger, protection, shield and Dry Run rules, so the UI
  shows real behaviour, not decoration (REQ-MOCK-006).

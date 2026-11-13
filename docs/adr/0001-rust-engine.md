# ADR-0001 — Rust engine, no Python

**Status:** Accepted · **Date:** 2026-11-12

## Context
V1 runs on Python 3.13. Its internal latency is dominated by event-loop scheduling, garbage
collection and the interpreter lock, and a whole class of incidents came from runtime name
errors on hot paths (V1 lesson L-15). The owner directed: no more Python.

## Decision
All engine code is Rust (stable, edition 2024, pinned toolchain). The UI stays React +
TypeScript. No Python runtime, dependency or plugin ships (REQ-G-007).

## Consequences
- Internal budgets in microseconds become achievable (REQ-PERF-001).
- The borrow checker enforces single ownership of account state (REQ-A-001).
- IBKR has no official Rust SDK; this is the main risk (D-06).
- Strategy logic is declarative config, not user code, so no scripting runtime is needed.

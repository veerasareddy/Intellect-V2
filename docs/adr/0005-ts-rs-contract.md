# ADR-0005 — Generated TypeScript contract

**Status:** Accepted · **Date:** 2026-11-12

## Context
V1 kept frontend types by hand; fields drifted between UI and backend (L-25).

## Decision
Rust contract types derive `ts-rs`; generated `.ts` files are committed; CI regenerates and
fails on any diff (REQ-API-008). In Phase 1 the hand-written `ui/src/engine/contract` types follow
19-api exactly and are replaced by generated files in Phase 2 S0.

## Consequences
- A contract change is one Rust edit plus a regenerated file in the same pull request.

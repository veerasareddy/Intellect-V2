# ADR-0010 — Licensing behind one interface, off in V2.0

**Status:** Accepted · **Date:** 2026-11-12

## Context
Whether V2 is sold commercially is not decided (D-08).

## Decision
A `License` trait with one implementation, `Unlicensed`, that grants all features. Feature
checks call the trait. A signed, offline-verifiable license file implementation can be added
later (REQ-REL-011).

## Consequences
- No licensing code paths affect trading in V2.0.

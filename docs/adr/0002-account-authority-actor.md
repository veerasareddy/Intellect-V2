# ADR-0002 — One AccountAuthority actor per account

**Status:** Accepted · **Date:** 2026-11-12

## Context
V1's repeat incidents (stacked sells, oversell, duplicate wealth) came from several components
writing orders, positions and P&L for the same account. Rules and CI scans reduced but never
removed new second writers.

## Decision
Each (venue, account, environment) has exactly one AccountAuthority running on its own pinned
thread. It owns orders, executions, positions, lots, protection, shields, lifecycle, closure,
receipts and ledger postings privately. Everything else sends it typed messages and reads
immutable snapshots (REQ-A-001). Its loop drains venue events, then commands, then intents,
then quotes, then timers.

## Consequences
- Races between protection, shields and reconciliation cannot occur: they run in sequence.
- The authority is a pure function of ordered input, so replay and shadow mode work (REQ-A-012).
- Cross-account limits need the PortfolioGuard lease model (REQ-A-010).

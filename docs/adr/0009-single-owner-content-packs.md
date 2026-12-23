# ADR-0009 — Single-owner installs and signed content packs

> **Superseded by ADR-0032 on 2026-12-23** (owner decision D-40): single owner stays; content packs are removed. Kept as history; do not build from it.

**Status:** Accepted · **Date:** 2026-11-12

## Context
V1's release seed shipped other users' accounts with working passwords and the bot token
(L-17). V2 is sold or given to many customers, each on their own machine.

## Decision
One owner per install (REQ-G-002). No database is ever shipped (REQ-SEC-004). Templates
(instruments, scanners, OSS, VOG, strategies, wealth ladders, alert templates) ship as signed,
versioned content packs that import as drafts and never overwrite owner edits (REQ-REL-006).

## Consequences
- A fresh install is empty and safe.
- Template updates do not need an app release.

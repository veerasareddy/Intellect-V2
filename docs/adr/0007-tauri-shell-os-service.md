# ADR-0007 — Tauri shell plus an OS service engine

**Status:** Accepted · **Date:** 2026-11-12

## Context
Customers install on their own machines. Protection must continue when the window closes.

## Decision
The engine is an OS service (launchd, Windows Service, systemd). The UI is a Tauri 2 shell
that connects to it on 127.0.0.1, or any browser. Updates use the Tauri updater with a
signed manifest and apply only in a safe window (REQ-REL-003, REQ-REL-004).

## Consequences
- Small native installers, no Docker.
- A sleeping laptop stops protection; Doctor warns about power settings (REQ-REL-009).

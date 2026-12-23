# ADR-0032 — A single-owner product: remove what exists for other customers and markets

**Status:** Accepted — owner decision D-40, 2026-12-23 (change register row CR-12).
**Supersedes:** ADR-0009 (signed content packs), ADR-0010 (licensing interface), ADR-0019
(global-market seams), the GLB requirements, REQ-REL-006, REQ-REL-011, REQ-ALR-009, the earlier
REQ-REL-002 and REQ-SEC-007 wording.

## Context
The frozen spec carried seams for products that are not being built: other markets (market codes
in identities, currency conversion legs in the ledger, a MarketPolicy per jurisdiction, a
PrincipalId on every record), other customers (licensing, signed content packs, staged rollout to
10%, 50% and 100% of installs, opt-in telemetry) and an SMS channel with a mock-only adapter. Each
is code, tests and review time that serves nobody in V2.0.

## Decision
**Removed:**
- Market codes in identities, per-currency clearing accounts and conversion legs, MarketPolicy,
  PrincipalId, the T-GLB tests.
- The licensing interface.
- Content packs and their signing. Templates, calendars, fee schedules, instrument definitions and
  wealth plans are plain versioned data files under `content/`, shipped inside the app
  (REQ-SEC-004). An app update never overwrites the owner's edits (REQ-STU-017).
- Stable, beta and nightly channels and staged rollout. There is one channel, and the owner starts
  every update (REQ-REL-002).
- Telemetry and remote crash reports. Crash details stay local (REQ-SEC-007).
- The SMS channel.

**Kept, because correctness needs it:**
- Every money amount carries its currency; V2.0 accepts USD only (REQ-A-016).
- Session rules read named time zones and versioned calendars as data (REQ-MD-017, REQ-A-032).
- Each adapter declares its capabilities and the engine checks them before routing (REQ-A-031).
- Installers and updates are signed and verified (REQ-SEC-005). A build without the owner's
  certificates is marked OWNER BUILD and is never offered by the updater. Whether V2.0 ships
  unsigned owner builds is decision D-42.
- Configuration export and import use one bundle with a checksum, validated before apply
  (REQ-CFG-007).

## Consequences
- 05, 09, 10, 11, 17, 18, 19, 21, 25 and 26 lose the corresponding sections, fields, operations
  and tests.
- Adding a second market or user later is a new design, written when it is wanted.

## Alternative not taken
Keep the seams as types with no implementation. Unused types still shape every signature and
every test.

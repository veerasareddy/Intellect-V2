# ADR-0015 — Live always starts in Dry Run; Go Live is explicit

> **Amended by ADR-0023 and ADR-0030 on 2026-12-23** (owner decision D-40): the brokers are IBKR and tastytrade only; safety states are in spec 16 §7. Where the two differ, the later record wins.

**Status:** Accepted (owner instruction 2026-11-14, after `DESIGN_FROZEN`; recorded as D-27)

## Context
Earlier text kept the live Dry Run switch across restarts and defaulted it ON only at first
install. A restart could therefore bring the engine back with live automated entries running
that the owner had not just re-approved. IBKR has paper and live accounts; Tastytrade, Schwab
and Tradier are live only, so for those venues there is no paper safety net.

## Decision
1. Venues declare their environments: IBKR paper and live; Tastytrade, Schwab, Tradier live
   only (REQ-G-009).
2. On every engine start, if any live account is linked, live Auto Dry Run is ON and the live
   manual route is SIM, whatever was saved (REQ-DRY-001, DRY-10).
3. Leaving that state needs an explicit Go Live command: re-authentication plus a typed
   confirmation naming each live account (REQ-DRY-010, REQ-UI-051). It lasts until the next start.
4. Protection and exits of real exposure are unaffected (REQ-DRY-005).

## Consequences
- A mid-day restart pauses automated entries until Go Live. It cannot leave a position
  unprotected.
- Live-only venues are certified with owner-approved smallest-size live orders (REQ-TEST-005);
  there is no paper evidence for them.
- This changes the saved-state rule in 16 and `mode.dry_run.live` in 18. No new crate, service
  or authority.

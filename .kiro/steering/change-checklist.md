---
inclusion: always
---
# Change checklist — every change passes this before it is considered

This is the gate for any change, in any session. It points to the detailed rules; it does not
replace them. If a change fails an item, fix the change. Do not loosen the rule.

## Before writing code
1. **Scope.** State the goal and the check that proves it. Ask when requirements are unclear
   (`CLAUDE.md`).
2. **Current gate.** The work is allowed by the current gate in `project.md` (S0: no-broker Rust
   harness). No adapter that reaches a broker, no production OMS, protection, ledger or order
   submission before its gate.
3. **Frozen spec.** The change does not alter authority, order semantics, identities, durability,
   events or crates. If it does, it needs an ADR and a new freeze first (`docs/spec/`, `docs/adr/`).
4. **Contract first.** If a UI page needs a field the contract lacks, raise a contract change.
   Do not invent the field in the UI.

## In the change
5. **Broker independence.** Core crates (`core`, `market`, `trading`, `storage`, `api`, `runtime`)
   never import broker SDK types. Broker-specific code lives only in `adapters`, behind the
   Intellect-defined interfaces (`architecture-broker-independence.md`).
6. **UI is not an engine.** The UI displays state and sends commands. It decides no order state,
   exit, target or accounting. Pages never import `src/engine` or `src/mock`.
7. **Numbers.** Money, prices and quantities are fixed-point integers, never floats. Money carries a
   currency. Every time-of-day value names its zone. No hard-coded US zone or "ET" in engine logic.
8. **Identity.** Refer to scanners and strategies by immutable id. Never derive an instrument from a
   contract string; parse the identity.
9. **Honest states.** A missing value shows "—", not zero. Handle stale, disconnected, rejected,
   partial fill, loading and empty states. Mock screens show the `SIMULATED DATA` banner.
10. **Surgical.** Every changed line traces to the request. No unrequested refactors. Delete dead
    code; do not comment it out. No stray `.bak` or `.orig` files.
11. **Test first for engine work.** Write the failing test named in the spec, then the code.

## Before reporting done
12. **Run the gates and report only what ran:**
    - `node scripts/check-spec.mjs`
    - in `ui/`: `npm run check` and `npm run test:e2e`
    - Rust (once S0 exists): `cargo xtask` gates, `clippy -D warnings`, `cargo deny`
13. **Report honestly.** Label a result PROVED_BY_TEST only after the test ran. Report flaky or failed
    runs as they happened. Never say something passed unless it ran.
14. **Nothing is committed** unless the owner asks.

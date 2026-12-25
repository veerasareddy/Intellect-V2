# ADR-0030 — Three safety states; HALTED latches

> **Amended by ADR-0041 on 2026-12-24** (owner decisions D-46 and D-50): a journal commit that hangs counts as a failed append, and a watchdog on a thread of its own sees it and a stalled trading core. There are still four HALT invariants. After a journal failure or hang the owner's Resume passes through REPLAYING and RECONCILING. The owner renewed the freeze with that record the same day (D-61). Where the two differ, the later record wins.
> **Amended by ADR-0044 on 2026-12-24**: the safety state during a planned stop, two new causes of a block, and a table row for each control that had none. The owner renewed the freeze with that record the same day (D-66). Where the two differ, the later record wins.

**Status:** Accepted — owner decision D-40, 2026-12-23 (change register row CR-09).
**Supersedes:** the automatic `HALTED → READY` transition of 08 (T-FSM-097) and the "clears
automatically" rule for the HALT tier in 20.

## Context
What the platform may do when something is wrong was spread over 04 §7, 08, 16 and 20. A HALT-tier
breach (journal failure, database integrity, unbalanced ledger, stalled engine) cleared by itself
when the condition recovered, so entries could resume without the owner after the kind of fault
that most needs a human look. There was no word for "partly restricted".

## Decision
1. **Three states**, derived by the ModeController and shown in the top bar (REQ-SAF-001):
   - **NORMAL**: platform mode READY and no block.
   - **DEGRADED**: any scoped block (ExposureKey, instrument, account, venue), the kill switch
     (EXIT_ONLY), or a platform that is still booting, replaying or reconciling. It always names
     its scope and reason, and clears by evidence.
   - **HALTED**: a HALT-tier invariant has fired.
2. **One table** (16 §7) says, for each state, whether each action is allowed: automated entry,
   manual entry, an entry modify that adds exposure, risk-reducing exit, cancel of an entry order,
   protection placement and repair, config apply, Go Live, update. One test per cell.
3. **HALTED latches** (REQ-SAF-002). It survives recovery of the condition and a restart. It ends
   only with the owner's re-authenticated Resume command, which is refused while any HALT
   condition is unhealthy. Resume is journaled.
4. **New exposure is blocked on doubt** (REQ-SAF-003): stale data for the contract or its
   underlying, uncertain order or position state at the broker, or a reconciliation mismatch, in
   the smallest scope that contains the fault.
5. **Risk reduction is always available** (REQ-SAF-004): a sell within the attributable long, a
   buy that closes an attributable short spread leg, and the cancel of an entry order work in
   every state. When the journal cannot be written they use the emergency record path of
   ADR-0011 §7.
6. **An acknowledgement is not a fill** (REQ-SAF-005). Positions change only on execution reports.

## Consequences
- The platform-mode machine keeps its modes; `HALTED → READY` now needs the Resume command.
- The invariant tiers of 20 are unchanged except that HALT no longer clears itself.
- No other behaviour changes: SCOPE blocks, EXIT_ONLY and START_SAFE (ADR-0015) work as before
  and are now read from one table.

## Alternative not taken
Latch only some HALT invariants. Four invariants are HALT-tier; each of them means the platform
cannot trust its own record or clock, so all four latch.

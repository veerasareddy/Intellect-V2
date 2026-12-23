# ADR-0033 — The Studio lifecycle has four states; delete means archive

**Status:** Accepted — owner decision D-40, 2026-12-23 (change register row CR-13). This reverses
part of the owner's P0 instruction D-33; the owner accepted that explicitly.
**Amends:** ADR-0020 (decisions 3, 5, 6 and 7 and its sections on barriers, cleanup and purge).
**Supersedes:** REQ-STU-013, REQ-STU-019, REQ-STU-020, REQ-STU-021, REQ-STU-022, the purge
predicate of 10 §3b. The rule language of ADR-0022 is unchanged.

## Context
ADR-0020 gave scanners and strategies six states (DRAFT, ACTIVE, PAUSED, RETIRING, ARCHIVED,
PURGED), tombstones, a purge predicate, dependency tokens, a resource ledger with cleanup
invariants, quotas, name-pattern selectors, plan barriers with a compare-and-swap revoke, and
three acknowledgements per delete. Its purpose, no residue and no stale signal, is right. The
machinery was larger than the rule model it protects, and most of it existed because several
threads had to agree. With one trading-core thread (ADR-0031) they no longer do.

## Decision
1. **States:** DRAFT, ACTIVE, PAUSED, ARCHIVED (REQ-STU-001). The UI action is Archive. Restore
   creates a new DRAFT that must pass validation and apply again (REQ-STU-010). Nothing is purged;
   every version stays readable (REQ-STU-011).
2. **Ids and versions** are unchanged: immutable ids never reused, immutable versions, relations
   by id as an explicit list (REQ-STU-005). Name-pattern selectors are removed.
3. **No stale signal.** Apply swaps one immutable plan. The trading core holds the plan and
   receives proposals on one ordered queue, so a proposal is judged against the plan in force when
   it arrives and is refused if its strategy or scanner version is not ACTIVE (REQ-STU-007). No
   barrier, epoch comparison or revoke is needed.
4. **No residue by construction.** Evaluation jobs, market-data subscriptions and cooldowns are
   derived from the active plan at every swap. Nothing is registered per definition, so nothing
   can be left behind (REQ-STU-008). The test compares the derived sets before and after.
5. **Archiving a scanner** that an ACTIVE or PAUSED strategy uses is refused with the list. The
   owner edits or archives those strategies first. No successor versions are written.
6. **Archiving or pausing a strategy** stops entries at once. Open trades finish under the version
   and ConfigReceipt they entered with (REQ-STU-009). "Finishing n open trades" is shown from the
   trades themselves; it is not a state.
7. **The engine judges** an archive command on the state it holds when the command is applied
   (REQ-STU-012). The UI's list is information, not a token.
8. **Limits** are validation rules of the catalogue plus the provider's certified subscription
   capacity (REQ-STU-014).

## Consequences
- The definition machine in 08 shrinks to four states; the retirement and cleanup machine, the
  resource ledger, its invariants in 20 and its tests in 26 are removed.
- History is never altered by an archive. A definition that was never applied also stays; its cost
  is one row.

## Alternative not taken
Keep hard delete for definitions that were never applied. It needs the purge predicate back for a
saving of a few rows.

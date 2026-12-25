# ADR-0012 — No two executable sells for the same quantity

> **Amended by ADR-0041 on 2026-12-24** (owner decisions D-46 and D-50), in the stricter direction: the sum also counts an order in CREATED, UNKNOWN_OWNER_ACKNOWLEDGED, and OFF_PLATFORM_RESOLVED while its late-fill watch lasts; an in-place change without a clear answer counts the larger quantity until the venue settles it; an order leaves the sum only with every execution in the ledger, and one that works after its end counts again at once; a new sell is written for the room that is left, so a sell the engine did not send makes it smaller; one rule cancels every engine sell above the long, zero included, in every state, and the oldest stays only within the long and only when no exit runs; two trades on one contract are judged each for itself, with the ExposureKey as the outer bound. The owner renewed the freeze with that record the same day (D-61). Where the two differ, the later record wins.

**Status:** Accepted (owner decision D-11, 2026-11-13) · **Supersedes:** the place-new →
cancel-old method in REQ-PRT-004

## Context
The earlier spec repriced protection on Tastytrade, Schwab and Tradier by placing the new sell,
waiting for its ack, then cancelling the old one, and counted only the old order as coverage
during the overlap. The review (B02) is right: both orders can fill in that window, and not
counting one in Intellect's books does not reduce what the broker can execute. That is the
V1 stacked-sell failure (L-01, L-19) in a new form.

## Decision
1. **Anti-oversell bound, per allocation and per ExposureKey** (corrected 2026-11-14, second
   review R01). The bound sums **every distinct native order** that can still fill:

   ```
   executable_sell_qty = Σ over distinct native sell orders o in
                         {SUBMITTING, UNKNOWN, ACKED, PARTIAL, CANCEL_PENDING, REPLACE_PENDING}
                         of exec_qty(o)
   exec_qty(o) = remaining_qty(o)                                   normally
               = max(remaining_old, remaining_new) of the SAME native order
                 only while a certified ATOMIC_AMEND of that order is pending
   ```

   Two native orders are always two terms, even when they are an "old" and a "replacement"
   and even when the adapter claims an atomic replace: an old SELL 200 and a new SELL 200 that
   are both live count 400. `BROKER_CANCEL_REPLACE` creates a second native order, so both count
   until the venue reports the original terminal. The earlier `Σ max(old, new)` could hide
   exactly the overlap this ADR forbids and is withdrawn.

   A new or larger sell is refused with `SELL_WOULD_EXCEED_LONG` when it would make
   `executable_sell_qty` exceed the allocation's `open_qty`, or the ExposureKey sum exceed the
   sell bound of REQ-PRT-017 (execution-confirmed long, never a stale snapshot).
2. **Overlap detector.** Whenever `executable_sell_qty` already exceeds the long (an adapter
   assumption failed, a venue raced, or an UNKNOWN sell surfaced), protection goes to
   `OVERLAP_DETECTED`: no further sell is sent, the ExposureKey is quarantined, every sell
   except the oldest acked one is cancelled (cancels only reduce risk), and the CRITICAL alert
   `protection.sell_overlap` fires. It clears only when terminal evidence brings the sum back
   within the long.
3. **Replace mode is a certified venue capability** (`replace_mode`), not an assumption.
   Every value starts `NOT_TESTED` (26 §2) and is set only by conformance evidence:

   | Mode | Meaning | When used |
   |---|---|---|
   | `ATOMIC_AMEND` | The venue changes the working order in place; total fills can never exceed the original quantity | Certified venues (expected: IBKR modify on the same order ID) |
   | `BROKER_CANCEL_REPLACE` | One venue request; the venue guarantees the replacement is live only after the original is dead and reduces it by fills that raced | Certified venues (candidates: Tastytrade replace, Schwab replace, Tradier modify) |
   | `CANCEL_THEN_PLACE` | Intellect cancels, waits for a terminal confirmation (CANCELLED or FILLED), then places the remainder | Default for every venue until one of the above is certified |

4. **CANCEL_THEN_PLACE has a named, bounded gap.** Protection state `REPLACING` holds while the
   old order is CANCEL_PENDING. The new sell is placed for `open_qty − fills that raced`
   only after the terminal confirmation. If the confirmation does not arrive within
   `protection.replace_gap_max_ms` (default 2,000 ms), the old order goes UNKNOWN, nothing new
   is placed, the ExposureKey is quarantined and the CRITICAL alert `protection.replace_stuck`
   fires. The gap counts toward `unprotected_exposure_seconds_over_budget`.
5. **Hard stops during a gap.** A stop decided during REPLACING starts the stop ladder only
   after the old order is confirmed dead (the existing MKT rule, REQ-PRT-011).
6. A price change within one tick is not sent; a quantity-only decrease uses the same mode as a
   price change.

## Consequences
- Coverage can be briefly absent on CANCEL_THEN_PLACE venues; it is never doubled. The owner
  accepted this trade-off (D-11).
- Required tests (scenario `REPRICE_RACES`, T-PRT-015 … T-PRT-021): both sells would fill
  during an overlap (must be impossible); old sell fills while its cancel is pending; new ack
  arrives before old cancel confirm; amend rejected; disconnect mid-replace; 1,000 ordered /
  200 filled / 200 exited / 300 more fill while the BUY is still working. Added for R01:
  `R2-SELL-SUM` injects two distinct live SELL 200 orders against a 200 long, including on a
  venue whose adapter claims ATOMIC_AMEND, and requires a computed 400, OVERLAP_DETECTED,
  quarantine and no further sell.

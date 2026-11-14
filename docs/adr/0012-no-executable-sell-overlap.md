# ADR-0012 — No two executable sells for the same quantity

**Status:** Accepted (owner decision D-11, 2026-11-13) · **Supersedes:** the place-new →
cancel-old method in REQ-PRT-004

## Context
The earlier spec repriced protection on Tastytrade, Schwab and Tradier by placing the new sell,
waiting for its ack, then cancelling the old one, and counted only the old order as coverage
during the overlap. The review (B02) is right: both orders can fill in that window, and not
counting one in Intellect's books does not reduce what the broker can execute. That is the
V1 stacked-sell failure (L-01, L-19) in a new form.

## Decision
1. **Anti-oversell bound, per allocation and per broker position.**
   `executable_sell_qty = Σ max(remaining_old, remaining_new)` over every sell in
   SUBMITTING, UNKNOWN, ACKED, PARTIAL, CANCEL_PENDING or REPLACE_PENDING. A new or larger sell is
   refused with `SELL_WOULD_EXCEED_LONG` when it would make `executable_sell_qty` exceed the
   allocation's open long quantity, or the broker-confirmed long quantity of the ExposureKey.
   UNKNOWN and CANCEL_PENDING sells count in full, because they can still fill.
2. **Replace mode is a certified venue capability** (`replace_mode`), not an assumption.
   Every value starts `NOT_TESTED` (26 §2) and is set only by conformance evidence:

   | Mode | Meaning | When used |
   |---|---|---|
   | `ATOMIC_AMEND` | The venue changes the working order in place; total fills can never exceed the original quantity | Certified venues (expected: IBKR modify on the same order ID) |
   | `BROKER_CANCEL_REPLACE` | One venue request; the venue guarantees the replacement is live only after the original is dead and reduces it by fills that raced | Certified venues (candidates: Tastytrade replace, Schwab replace, Tradier modify) |
   | `CANCEL_THEN_PLACE` | Intellect cancels, waits for a terminal confirmation (CANCELLED or FILLED), then places the remainder | Default for every venue until one of the above is certified |

3. **CANCEL_THEN_PLACE has a named, bounded gap.** Protection state `REPLACING` holds while the
   old order is CANCEL_PENDING. The new sell is placed for `open_qty − fills that raced`
   only after the terminal confirmation. If the confirmation does not arrive within
   `protection.replace_gap_max_ms` (default 2,000 ms), the old order goes UNKNOWN, nothing new
   is placed, the ExposureKey is quarantined and the CRITICAL alert `protection.replace_stuck`
   fires. The gap counts toward `unprotected_exposure_seconds_over_budget`.
4. **Hard stops during a gap.** A stop decided during REPLACING starts the stop ladder only
   after the old order is confirmed dead (the existing MKT rule, REQ-PRT-011).
5. A price change within one tick is not sent; a quantity-only decrease uses the same mode as a
   price change.

## Consequences
- Coverage can be briefly absent on CANCEL_THEN_PLACE venues; it is never doubled. The owner
  accepted this trade-off (D-11).
- Required tests (scenario `REPRICE_RACES`, T-PRT-015 … T-PRT-021): both sells would fill
  during an overlap (must be impossible); old sell fills while its cancel is pending; new ack
  arrives before old cancel confirm; amend rejected; disconnect mid-replace; 1,000 ordered /
  200 filled / 200 exited / 300 more fill while the BUY is still working.

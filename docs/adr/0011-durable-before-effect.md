# ADR-0011 — Durable intent before every broker side effect

> **Amended by ADR-0031 on 2026-12-23** (owner decision D-40): the durable commit is a SQLite transaction, not a segment-log flush; the rule "durable before any broker side effect" is unchanged. Where the two differ, the later record wins.
> **Amended by ADR-0041 on 2026-12-24** (owner decisions D-46 and D-50): the trading core releases a command, once, and may withdraw it before that; a withdrawn command is never released. A commit that hangs counts as one that failed. `emergency.log` has a writer of its own and admits more records. After a crash a cancel is not issued again under its old key; it is decided again while its reason stands. The owner renewed the freeze with that record the same day (D-61). Where the two differ, the later record wins.

**Status:** Accepted (owner decision D-10, 2026-11-13) · **Supersedes:** ADR-0004 steps 2–3

## Context
ADR-0004 wrote the order to the broker socket before the journal record was fsynced and relied
on reconciliation to find an order whose record was lost. The independent review (B01) showed
that this is unsafe: no broker guarantees a complete client-order-ID lookup and execution
history during an outage, so the engine could hold exposure it cannot prove it created.

## Decision
1. Every venue mutation — place, cancel, replace/amend — is a journal record first
   (`OrderCreated`, `OrderCancelRequested`, `OrderReplaceRequested`).
2. The journal writer publishes `durable_seq`, the highest sequence number whose bytes have
   completed a durable flush: `fdatasync` on Linux, `fcntl(F_FULLFSYNC)` on macOS (plain
   `fsync` on macOS does not reach stable media), `FlushFileBuffers` on Windows. Segments are
   preallocated so a data flush needs no metadata update.
3. The account dispatcher releases a `VenueCommand` only when its record's `seq ≤ durable_seq`.
   No broker byte is written before that.
4. Group commit is **demand-driven**: a pending mutation record starts a flush at once; records
   that arrive during an in-flight flush join the next one. There is no fixed 1 ms timer on the
   critical path. One flush covers a fill and the protective order it causes, because the
   journal is ordered.
5. A command never re-sends after a crash. Recovery resolves each non-terminal order through the
   UNKNOWN protocol (08 §Order, REQ-A-026); protection and strategies then derive fresh intents
   with new OrderIds.
6. An `ORPHAN_INTELLECT_ORDER` (a venue order carrying an Intellect `client_ref` or journaled native ID with no journal
   record) is impossible by construction. If one is found it is a CRITICAL defect: the ExposureKey
   is quarantined, the order is imported as EXTERNAL/UNRESOLVED and the owner is alerted.
7. If the journal cannot be written, the platform goes HALTED. Risk-reducing commands
   (cancelling entries, protective or exit sells within the attributable long quantity) are
   written synchronously to the preallocated emergency segment `journal/emergency.seg` on a
   second path and then sent. If that also fails, nothing is sent; protective orders already
   resting at the broker stay in place and the owner is alerted.

## Crash matrix

| Crash point | Journal after reboot | Venue | Recovery |
|---|---|---|---|
| Before append | No record | Nothing (send impossible) | Nothing to do |
| Appended, flush not complete | Record may or may not exist | Nothing (send gated on `durable_seq`) | Record absent → nothing. Record present → order UNKNOWN(`POSSIBLY_SENT`), resolved by the UNKNOWN protocol; never re-sent |
| Durable, bytes not yet written | Record | Nothing | UNKNOWN(`POSSIBLY_SENT`) → UNKNOWN protocol |
| Bytes written, no ack | Record (`OrderSubmitted` may be missing) | Order may exist | UNKNOWN protocol: query by native identity (05 §1a), client ID, execution history, position |
| Acked | Record (+ `OrderAcked` if flushed) | Order | Lookup by host ID → adopt true state |
| Cancel durable, not sent | `OrderCancelRequested` | Original order still working | Order stays live coverage until the venue confirms; cancel re-issued under the same idempotency key |

Native identity (amended 2026-11-14, R03): the venue never receives the UUID as its order ID.
Any native ID a venue needs before submit is allocated and journaled inside the same durable
record, so recovery knows exactly what was sent (05 §1a).

## Consequences
- The send path now waits for one durable flush. That cost is measured per OS in S0 and is
  counted inside the binding 35 ms p99.9 budget (D-12, 03-latency). The microsecond figures in
  03 remain stretch targets for compute only.
- macOS `F_FULLFSYNC` is the slowest of the three; the reference machine benchmark reports it
  separately so the owner's Mac is measured, not assumed.
- Required tests: T-A-013 (no venue byte before `durable_seq`), T-A-030 … T-A-037 (crash
  matrix rows, double restart, client-ID unsupported, reconnect after accept, partial fills
  before discovery).

# ADR-0023 — Closed scope: two brokers, three tradeable instruments, VIX for analytics

> **Amended by ADR-0039 on 2026-12-24** (owner decision D-48): for the market-data rows of tastytrade's DXLink stream, evidence may also come from a data-only session on the owner's live tastytrade account (point 5). Where the two differ, the later record wins.

**Status:** Accepted — owner decision D-40, 2026-12-23 (change register rows CR-01 and CR-15).
**Supersedes:** ADR-0006 (venue classes B and C), the four-broker and six-instrument scope of the
2026-11-14 freeze. **Amends:** ADR-0015, ADR-0017, ADR-0021.

## Context
The frozen specification was written for four brokers (IBKR, Tastytrade, Schwab, Tradier) and six
tradeable instruments (SPX, SPY, ES, NQ, QQQ, IWM), with interfaces for FIX and direct exchange
access. The owner's final scope is smaller. An implementer following the old text would build
four adapters, futures-option identity and a conformance matrix with twice the cells needed.

## Decision
1. **Venues are a closed set:** `ibkr` (through IB Gateway), `tastytrade`, and the built-in `sim`.
   DXFeed data arriving through tastytrade's DXLink stream is market data. DXFeed is never an
   execution venue.
2. **Instruments are a closed set:** SPX (SPXW options), SPY and QQQ are tradeable. VIX is
   analytics-only: it feeds the regime and context figures and never appears in an order.
3. **Excluded:** Schwab, Tradier, ES, NQ, IWM, futures options, FIX, direct exchange access,
   co-location, and every instrument or venue not named above. The engine refuses anything outside
   the sets with `OUT_OF_SCOPE` (REQ-G-010). Widening a set needs an ADR and a new freeze.
4. **Environments:** IBKR has paper and live. tastytrade is live for trading; its sandbox is used
   for adapter certification only, because its quotes are reported as delayed and it resets
   (REQ-G-009, REQ-TEST-005).
5. **Capability before use.** Every broker and data capability is a cell in 31 that starts
   NOT_TESTED and is certified from a paper or sandbox spike before any milestone depends on it.
   The data provider for the first live-data milestone is chosen from that matrix.
6. **Data licence.** Recorded and stored market data is kept only under provider terms recorded as
   verified in 31 (REQ-MD-024).

## Consequences
- Seven of the ten V1 template scanners read ES and are removed; so are the cross-market rules
  that read ES or NQ and the after-hours ES routing (REQ-SIG-016, retired).
- Futures-option identity (classes `EW`, `QN1`, underlying contract months) leaves 05. SPY and QQQ
  options are physically settled, so the liquidation window of REQ-ACC-013 stays.
- The conformance matrix has two venue columns. Venue classes are gone: there is one kind of
  venue, a broker API reached from the owner's machine, and its latency is measured, never
  promised (REQ-PERF-007).
- `scripts/check-spec.mjs` fails on an excluded name in `docs/spec/` unless the line cites this ADR.

## Alternative not taken
Keep ES and NQ as data-only signals for cross-market rules. The final scope excludes them.

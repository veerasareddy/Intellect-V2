# ADR-0026 — Independent test oracles; V1 is not the judge

**Status:** Accepted — owner decision D-40, 2026-12-23 (change register rows CR-04 and CR-08).
**Supersedes:** the V1-golden wording of REQ-MD-009 and REQ-TEST-003, REQ-TEST-008 (shadow mode
beside V1), the "match V1 in shadow mode" reason of D-02.

## Context
The frozen spec certified V2 by matching values captured from V1 and by a shadow diff beside V1.
The owner reports that V1 reversed entry and exit conditions. If V1 evaluates a condition the
wrong way round, a golden file captured from it records the wrong answer and V2 is certified for
reproducing it. The lesson list (17b) had no row for reversed conditions, broker onboarding or
strategy creation.

## Decision
1. **Provenance on every golden vector.** A vector comes from the published definition worked by
   hand, or from a named independent reference with its version. CI rejects provenance V1
   (REQ-TEST-003).
2. **V1 supplies incidents only.** Each V1 incident is a replay fixture that states what must not
   happen (REQ-TEST-004). V1 output is never an expected value.
3. **Truth tables for the one evaluator** (REQ-TEST-013): for every relation of every catalogue
   primitive the cases true, false, exactly equal, missing data, stale data and the inverse
   relation; each mirrored for calls and puts; a sign test for every exit rule (target, hard stop,
   soft stop, time stop, profit lock, spread take-profit and stop-loss).
4. **A flipped comparison must fail.** A mutation run over the evaluator and the exit rules flips
   each comparison in turn; a surviving mutant fails CI. `cargo-mutants` is approved as a
   development tool for this, scoped to `trading::signal` and the exit rules; it is not a runtime
   dependency.
5. **One session, three paths** (REQ-TEST-014): a recorded session gives identical decisions,
   trades and P&L through backtest, replay and Dry Run.
6. **Forward evidence replaces the shadow gate** (REQ-RSH-007, ADR-0027).
7. **New lesson rows** L-27 (reversed entry or exit condition), L-28 (broker onboarding from the
   UI) and L-29 (strategy creation) are added to 17b. Their incident fixtures are written when
   the owner supplies the V1 evidence; their tests exist from the first milestone that builds the
   evaluator, the connect flow and the Studio.

## Consequences
- Indicator vectors must be produced independently before the indicator library is built. This is
  work, and it is the point.
- No task reads the V1 folder (17b §3).

## Alternative not taken
Keep V1 golden values as a non-blocking difference report. It keeps a second, untrusted oracle in
the build.

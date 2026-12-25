# ADR-0027 — Research, backtest and the live-approval gate are part of V2.0

> **Amended by ADR-0035 on 2026-12-23** (owner decision D-43): partial targets and a trailing stop join the first hypotheses to register; neither is in V2.0 until a study supports it. Where the two differ, the later record wins.
> **Amended by ADR-0036 on 2026-12-23** (owner decision D-46): the backtest runner lives in `runtime`, not in `research`, so a backtest uses the same engine components as the app. Where the two differ, the later record wins.
> **Amended by ADR-0049 (proposed):** a recording holds what the feed sent and the earlier bars, so that a replay reproduces every input of a decision. Where the two differ, the later record wins.

**Status:** Accepted — owner decision D-40, 2026-12-23 (change register row CR-05).
**Supersedes:** the deferral of research to V2.1 (01 §1 of the 2026-11-14 freeze, D-14 rows
IFL-077, IFL-082, IFL-083), the earlier REQ-DRY-003. **Amends:** ADR-0017.

## Context
The owner's first priority is a statistically defensible edge. The frozen spec deferred backtest
and walk-forward to V2.1, made every Dry Run trade close at its entry price (so its result was
always zero), kept option bars for five sessions and stored mid prices only. IBKR serves no
history for expired options, so 0DTE chains cannot be fetched later. Strategies would have reached
live trading with no measured result while the system discarded the data a test needs.

## Decision
1. **One fill model** in `adapters::sim` (REQ-RSH-001): buy at the ask, sell at the bid, the
   venue's fees, slippage in ticks, a limit fills only when the quote reaches it, no fill on a
   quote that is not execution-qualified. Backtest, replay, Dry Run and simulated manual orders
   all use it.
2. **Dry Run measures.** A Dry Run trade is filled by that model on live quotes and is protected,
   shielded and closed by the same rules as a real trade (REQ-DRY-003).
3. **Recorder** (REQ-RSH-002): from the first live-data session, bid, ask, sizes and timestamps of
   the scanned chain, the underlying and the VIX are stored under `recordings/`, with no
   five-session limit. Sampling rate and file size are set from a measurement in the first
   live-data milestone. Recording is allowed only under verified provider terms (REQ-MD-024).
4. **Backtest drives the real engine** through `sim` and `replay` (REQ-RSH-003). There is no
   second implementation of any rule.
5. **Method** (32): every hypothesis is registered before its first run, with its split and pass
   criteria; out-of-sample and walk-forward results are reported apart; the number of variants
   tried is stated and corrected for; fees and slippage are at or above measured values; failed
   runs stay in the registry (REQ-RSH-004, REQ-RSH-005).
6. **Live-approval gate** (REQ-RSH-006, REQ-RSH-007): a strategy version sends live automated
   entries only while it holds a journaled, re-authenticated owner approval naming its study, its
   out-of-sample report and its forward report. Without it the version runs in Dry Run only. No
   backtest, model or assistant grants the approval. A new version needs a new approval.
7. **Roles.** GPT Astra proposes hypotheses and study plans; Fable reviews the method; Opus
   builds the backtest; Veera approves.
8. **Carried-over thresholds are hypotheses.** The VOG minimum of 200 two-minute bars, the delta
   bands and the V1 targets are registered for testing; none is an established edge.

## Consequences
- `research` and the recorder are built before any live gate (27).
- Results are always shown with sample size and uncertainty; nothing states or implies an
  expected profit (REQ-RSH-008).
- Zero approved strategies, and so zero live automated trades, is an acceptable outcome.

## Alternative not taken
Carry the V1 strategies to live trading and test later. It reverses the first priority.

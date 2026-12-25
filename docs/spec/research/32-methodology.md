# 32 — Research methodology

The owner's first priority is a statistically defensible edge (01 §1). This file says how a
trading idea becomes evidence, and what evidence the owner sees before approving a strategy
version for live entries (16 §8, ADR-0027).

A backtest or a model never approves a strategy. No result here is a promise or a forecast of
profit (REQ-RSH-008). Zero approved strategies is an acceptable outcome.

## 1. Roles

| Who | Does |
|---|---|
| GPT Astra | Proposes hypotheses and study plans; defines indicators precisely enough to test |
| Claude Fable | Reviews each plan and report against this file; rejects a study that breaks it |
| Claude Opus | Builds and maintains the backtest and statistics code (33) |
| Veera | Supplies data and its licence; approves or rejects each strategy version |

## 2. Data

Every data set is registered in `research/datasets.toml` before it is used. The data itself stays
outside the repository.

| Field | Meaning |
|---|---|
| `name`, `vendor`, `licence` | What it is, where it came from, and the terms that allow storing and using it (REQ-MD-024) |
| `instruments`, `from`, `to` | Coverage |
| `kind` | `underlying_bars`, `underlying_quotes`, `option_quotes`, `option_bars`, `recording` |
| `resolution`, `fields` | Timestamp resolution; whether bid, ask, sizes, Greeks are present |
| `checksum` | Of the files as used; a study names it |
| `quality` | Result of the checks below, with the date |

Quality checks, run before any study: time order, session coverage against the calendar, gaps
and their length, crossed or zero-width quotes, stale runs, duplicate rows, contract mapping to
ContractId, time zone. A failed check is recorded; the affected sessions are excluded by name
before the study is registered, never after seeing results.

What each kind of data can support:

| Data | Supports | Does not support |
|---|---|---|
| Underlying bars or quotes only (about two years are expected) | How often a scanner's instrument conditions fire, by regime and time of day | Any profit figure: there is no option price to fill at |
| Option quotes with bid and ask (about six months are expected) | Fills, P&L, strike-level conditions, VOG | Conclusions outside the covered period |
| The recorder's files (from the first live-data session, 11) | Everything, at the recorded sampling rate | History before recording began; IBKR serves none for expired options (31) |

## 3. Hypothesis registry (REQ-RSH-004)

`research/registry.md` has one entry per hypothesis, written **before** its first run:

| Field | Content |
|---|---|
| Id and title | `H-001 …` |
| Statement | What is claimed, in one sentence that could be false |
| Rules | The scanner and strategy definition versions under test |
| Universe and data | Instruments, data set names and checksums, date range |
| Split | In-sample range, out-of-sample range, walk-forward windows, fixed here |
| Primary metric and pass criteria | One metric and its threshold (§5), fixed here |
| Variant budget | The largest number of variants that may be tried |
| Status | REGISTERED, RUNNING, FAILED, PASSED_OUT_OF_SAMPLE, FORWARD, APPROVED, WITHDRAWN |
| Runs | Every run: date, commit, variant, result. Failed runs stay |

A hypothesis that failed is never deleted or edited into a pass. A changed idea is a new entry
that cites the old one.

## 4. Protocol

1. **Register** the hypothesis (§3). Fable reviews the entry.
2. **Explore in sample only.** Every variant tried is counted in the registry.
3. **Freeze** one variant: its definition versions are fixed.
4. **Out-of-sample: one run.** The frozen variant on data never used in step 2.
5. **Walk-forward:** the same procedure rolled over the windows fixed at registration.
6. **Report** (§6), reviewed by Fable.
7. **Forward:** the version runs in Dry Run or on a paper account on live data for at least
   `research.forward_min_sessions` sessions and `research.forward_min_trades` trades. The engine
   writes the forward report from the journal (REQ-RSH-007). It says for each trade whether a wealth
   plan was connected (30 §3a), and it counts the Decisions in which the plan's quantity was zero,
   because the version made no trade there although the risk settings allowed one.
8. **Owner decision** (16 §8). Approval is per version.

Not allowed, and a reason to reject a study:
- Tuning anything after looking at the out-of-sample result. A second out-of-sample run is a new
  hypothesis and one more variant in the count.
- Removing losing sessions, or excluding data after seeing results.
- Loosening a filter to reach a trade count (REQ-SIG-018). Too few trades is a result.
- Reporting in-sample numbers as the result.
- Carrying a result into a wealth plan as an expected return.

## 5. Statistics (REQ-RSH-005)

**Primary metric:** mean net P&L per trade, in dollars per contract, after fees and slippage.

**Pass criterion:** the lower bound of its confidence interval is above zero in the
out-of-sample run and in the walk-forward aggregate.

| Rule | Why |
|---|---|
| The interval is a bootstrap that resamples whole **sessions**, not single trades | 0DTE trades of one day share the day's move and are not independent. Sessions must be independent of each other, so a backtest is sized by the risk settings alone and reads no wealth plan: a plan's stage would carry the result of one session into the size of the next (30 §3a, ADR-0042) |
| The confidence level is `1 − 0.05 ÷ k`, where k is the number of variants tried for the hypothesis | The more variants tried, the more likely one passes by luck |
| At least 30 out-of-sample trades on at least 20 sessions; below that the result is "insufficient", never a pass | A handful of trades proves nothing |
| Fees and slippage at or above measured values; the decision-to-order delay at or above the measured handoff plus broker latency (33 §2) | A backtest that fills better than the market is worthless |

Every report also shows, without pass thresholds: number of trades and sessions, win rate with
its interval, average win and loss, profit factor, largest drawdown, longest losing streak, time
in the market, and the same figures by VIX regime and by time of day. It shows the break-even
win rate implied by the strategy's target and stop next to the measured win rate. For example a
+23% target against a 20% stop needs about 47% winners before costs, and against a 60% stop about
72%.

## 6. Study files

```
research/studies/H-001-short-name/
├── plan.md        the registry entry, expanded
├── report.md      results, limits, what failed
└── results.json   machine-readable figures, written by the backtest (33 §6)
```

A report names the commit hash, the engine version, the data checksums and the fill-model
settings. `intellect backtest` with those inputs reproduces `results.json` exactly (T-RSH-003).

## 7. First hypotheses to register

The rules carried over from V1 are hypotheses, not established edges. Astra registers each before
any of them is used to justify a live approval:

| Topic | Question |
|---|---|
| VOG data rule | Does requiring 200 two-minute bars of the strike's own chart help? 200 bars are 400 minutes, more than one session, so a 0DTE strike is partly judged on days when it was not 0DTE. Compare with shorter minimums |
| Delta band | Which target delta, if any, has a positive result after costs |
| Target and stop | Whether +23% with the Rapid or Day Shield stops clears its break-even win rate |
| Each template scanner | Whether its signals have any edge on SPX, SPY and QQQ after costs |
| VIX regime | Whether results differ by regime enough to gate on it |
| Partial targets and trailing stop | Whether scaling out at T1/T2/T3, or trailing the stop, beats one target with the same shields after costs. Neither is in V2.0 until a study supports it (ADR-0035) |

Until a study passes, the defaults in 12 and 18 are just defaults. They run in Dry Run and on
paper and produce forward evidence.

## 8. Tests

| Test | Proves |
|---|---|
| T-RSH-004 | The backtest refuses to run a study whose hypothesis is not in the registry with a split and pass criteria |
| T-RSH-005 | A report without a variant count, without separate out-of-sample figures or with fees below the fee schedule fails validation |
| T-RSH-007 | The forward report is generated from the journal and matches the trades in it; it says for each trade whether a wealth plan was connected and counts the Decisions in which the plan's quantity was zero |
| T-RSH-008 | No report or screen text states or implies an expected or guaranteed profit (text check over templates) |

# 33 — Backtest and simulation

There is one engine. A backtest, a replay, a Dry Run trade and a simulated manual order all run
the same evaluator, RiskAuthority, AccountAuthority and protection code as live trading. What
differs is only the two adapters at the edge: where quotes come from, and who fills the order
(REQ-RSH-001, REQ-RSH-003, ADR-0027).

| Mode | Market data | Execution | Clock |
|---|---|---|---|
| Live | Provider feed (11) | Broker | Real |
| Paper | Provider feed | IBKR paper account | Real |
| Dry Run | Provider feed | SimBroker | Real |
| Replay (session player, Preview) | `adapters::replay` | SimBroker | Virtual, at chosen speed |
| Backtest | `adapters::replay` | SimBroker | Virtual, as fast as possible |

There is no second implementation of a rule, in any language (REQ-UI-056).

## 1. Determinism

Time comes from the input (REQ-A-012). The replay adapter emits each quote with its recorded
timestamp, and timer events are generated from the same virtual clock. Identifiers come from a
seeded id source (05 §1). The same session, config version, fill-model settings and seed give
byte-identical journals. The seed of a run is written with its results (§6). One recorded session produces the
same decisions, trades and P&L through backtest, replay and Dry Run when the three are given the same
equity and no wealth plan lowers a size or refuses an entry (REQ-RSH-003, T-TEST-014). A Dry Run entry
is judged with its plan and a backtest is not (30 §3a), so the comparison leaves the values of the plan
step out.

## 2. The one fill model (REQ-RSH-001)

`adapters::sim` holds the only fill model. It decides on quotes, never on bars.

| Case | Rule |
|---|---|
| Quote not execution-qualified (REQ-MD-015) | No fill |
| Marketable buy | Fills at the ask plus `sim.slippage_ticks` |
| Marketable sell, stop-ladder market order | Fills at the bid minus `sim.slippage_ticks` |
| Resting buy limit | Fills when the ask is at or below the limit, at the limit |
| Resting sell limit (target, protective sell) | Fills when the bid is at or above the limit, at the limit |
| Size | At most the displayed size of that side per quote update; the rest stays working, so partial fills occur |
| Latency | A fill is possible only from `sim.latency_ms` after the order was sent; the default is the measured broker acknowledgement time (31) |
| Combo | Judged on the natural net price of the legs (buy legs at the ask, sell legs at the bid); fills only when it reaches the limit; all legs fill together |
| Fees | The fee schedule of the venue being simulated (`content/fees/`) |
| Cancel and replace | Take effect after `sim.latency_ms`; a fill inside that window wins, so races are exercised |
| Expiry | Cash settlement or exercise by the series rules (09) |

It never fills at the mid, never fills on a stale quote, and never fills more than was shown.
`sim.slippage_ticks` and `sim.latency_ms` are config (18); a study states the values it used and
may raise them, never lower them below the measured ones (32 §5).

## 3. Replay feed

`adapters::replay` reads the recorder's files (11) and the small sessions in `testdata/sessions/`
and presents them through the same `MarketFeed` trait as a live provider. The MarketHub builds
bars and indicators from them exactly as it does live; nothing is precomputed. Vendor data sets
are converted once into the recorder's format by a registered converter, so the engine sees one
format.

## 4. Runner

The runner is part of `runtime`. It builds the engine from the same components as the app (the
evaluator, the RiskAuthority, the AccountAuthority, the journal writer), with the replay feed,
the SimBroker, a virtual clock and a seeded id source in place of the live ones. No component
has a second implementation. `research` holds the statistics, the reports and the study workflow
that read what a run wrote; it starts no engine (04 §3). The headless binary runs a study:

```
intellect backtest --study H-001 --variant v3 --from 2027-01-04 --to 2027-03-31
```

- It refuses a study that is not registered with a split and pass criteria (T-RSH-004).
- A 0DTE session starts flat and ends flat or expired, so sessions are independent units. To keep them
  so, a backtest reads no wealth plan and is sized by the risk settings alone, and its Decisions say so
  (REQ-WM-015, 32 §5, ADR-0042).
- It runs single-threaded and deterministic. Parallel sessions are an optimisation to add only
  when run time is measured to matter.
- It writes into the study folder (32 §6) and nowhere else; it never touches the owner's
  `intellect.db`.

The UI can start a run, list runs and read a report through the operations of 19.

## 5. Preview and the session player

Preview (REQ-STU-006) is a replay of a draft definition over recorded sessions: read-only, no
order to any venue, no message sent. The session player (REQ-UI-046) is the same replay driven
from the UI with play, pause and step. Both run on this engine; there is no stub (ADR-0028). Like a
backtest, neither reads a wealth plan, and their Decisions say so.

## 6. Outputs

| Output | Content |
|---|---|
| Journal of the run | The same record types as live, in a scratch database |
| Decisions | Every signal with each gate's result, including every no-trade and its reason |
| Trades and receipts | From the same ledger code (09) |
| `results.json` | The statistics of 32 §5, the settings, the seed, the commit hash, data checksums |
| Forward report | The same statistics computed from the owner's journal for a strategy version's Dry Run or paper trades, with the plan facts of 32 §4 (REQ-RSH-007) |

## 7. What a backtest cannot show

Every report states these limits:
- Queue position and hidden liquidity: a resting limit may not fill in the market when the model
  fills it, and the reverse.
- The recorder samples quotes at `recorder.sample_ms`; moves between samples are not seen.
- Broker rejections, halts, wide markets at the open and the close, and the owner's own market
  impact are not modelled.
- Results cover only the recorded period and its regimes.

That is why forward evidence on live data is required before approval (16 §8).

## 8. Tests

| Test | Proves |
|---|---|
| T-RSH-001 | Each row of §2: no fill on an unqualified quote, never at the mid, never more than displayed size, latency respected |
| T-RSH-002 | The recorder writes every scanned contract, the underlying and the VIX for a session; a replay of the file reproduces the quotes in order |
| T-RSH-003 | A study reproduces `results.json` exactly from its commit, checksums and settings |
| T-TEST-014 | One session: identical decisions, trades and P&L through backtest, replay and Dry Run, when the three are given the same equity and no wealth plan lowers a size or refuses an entry; the values of the plan step are left out of the comparison |

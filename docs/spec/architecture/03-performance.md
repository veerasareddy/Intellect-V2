# 03 — Performance

Latency is split into the part Intellect controls (its own code, its queues and its durable
commit) and the part it does not (the network to the broker and the broker's matching). V2 sets a
target only for the first and measures the second.

Nothing here is optimised ahead of a measurement (ADR-0031, REQ-PERF-009). Strategies evaluate on
two-minute bars and the broker hop is over 10 ms, so the design starts simple: plain threads,
bounded channels, a SQLite commit. A stored run that misses the target is put to the owner, who
decides whether to optimise or to change the target.

## 1. Target (REQ-PERF-001, REQ-PERF-002)

| Path | From | To | Target | Counts |
|---|---|---|---|---|
| Entry | `TradeProposal` reaches the trading core | Order bytes handed to the transport (TWS socket write, or the HTTPS request written to the TLS socket) | **p99.9 ≤ 35 ms** | Queue residence, sizing, rails, the **durable commit**, encoding, the socket or SDK write |
| Protection | Fill event read from the venue socket | Protective order bytes handed to the transport | **p99.9 ≤ 35 ms** | Same; the fill record and the protective order share one commit |

Measured on the reference machine and on the owner's Mac, under each load in §1a, and reported as
p50, p95, p99 and p99.9.

## 1a. Load cases (REQ-PERF-009)

| Case | Quote rate | Duration | Other conditions |
|---|---|---|---|
| Reference | The measured rate of the scan window for SPX, SPY and QQQ plus the VIX (31 gives the contract count), with the template strategies active | 30 min | — |
| Burst 10× | Ten times the reference rate | 60 s | During a burst of 50 fills |
| Burst 20× | Twenty times the reference rate | 60 s | During a burst of 50 fills |
| Reconnect | Reference | 5 min | One venue drops and resyncs mid-run |
| Durable commit | Reference. In M0, before recorded sessions exist, a declared synthetic day (10 §2a); repeated in M2 at the recorded rate | One trading day | SQLite full-sync commit on Linux, macOS (`F_FULLFSYNC`) and Windows, each as its own histogram, with the records that waited behind a checkpoint reported separately. This run decides ADR-0031 §7. Results are stored under `testdata/perf/` |

The reference rate is taken from the first recorded live-data sessions, not assumed.

## 1b. Other local budgets

| Path | Target | Requirement |
|---|---|---|
| Committed event → UI render | p50 ≤ 16 ms, p99 ≤ 50 ms, p99.9 ≤ 100 ms | REQ-PERF-003 |
| Config HOT apply → acknowledged effective | p99 ≤ 1 s | REQ-PERF-004 |
| UI cached page switch | p99 ≤ 100 ms | REQ-UI-006 |
| Durable commit before a venue mutation | Inside the 35 ms target; reported per OS | REQ-A-013 |

For comparison, V1's fill → protection budget was 2 s.

## 2. Broker latency (what Intellect does not control)

Both venues are broker APIs reached from the owner's machine. For each, the Dashboard shows the
measured signal → acknowledgement and acknowledgement → fill times (REQ-PERF-007). The network
distance from a home connection to the exchanges is often more than 10 ms, and a marketable limit
can still go unfilled (17b L-26). No signal → fill time is promised: it is a measured value only.

## 3. Measurement

- Each Decision and each order carries a `PipelineTrace`: monotonic nanosecond stamps per stage
  (`feed_rx`, `book_published`, `indicators`, `rules`, `vog`, `proposed`, `sized`, `approved`,
  `order_built`, `journal_committed`, `socket_written`, `venue_ack`, `first_fill`,
  `protect_written`, `protect_ack`), plus the time spent waiting in each queue.
- Stamps aggregate into HDR histograms per stage and per venue. The Dashboard Diagnostics drawer
  shows p50, p95, p99 and p99.9 (REQ-PERF-005, REQ-UI-014).
- `criterion` benchmarks replay the reference workload; CI fails when an internal p99 regresses
  by more than 10% against the stored baseline (REQ-PERF-006, T-PERF-006).
- **Evidence.** Every benchmark run stores its raw histograms, the commit hash, machine and OS,
  the load case and the commit primitive. Venue traces keep dispatch, venue acknowledgement and
  fill as separate stamps. No target is reported as met without a stored run, and a planned test
  is never reported as passed.
- Latency breaches raise the REPORT invariants `fill_to_protection_p999` and
  `signal_to_handoff_p999` (20).

## 4. What could break the target, and the first response

| Risk | First response (only after a stored run shows it) |
|---|---|
| Durable commit too slow on one OS | Projections applied after the commit in a second file; then the segment log of ADR-0004 (ADR-0031 §7) |
| Queue residence under bursts | Coalesce quotes of the same contract before the trading core; then split the market thread |
| Evaluation cost at bar close | Precompute bar rules at bar close so the tick path is a lookup |
| Logging on the trading core | Fixed-size trace records drained by another thread |
| Alert or UI back-pressure | Already bounded: alerts and UI read committed events from bounded queues; a full queue drops with an audit record (REQ-ALR-003) |
| CPU frequency scaling or sleep | Doctor warns when power saving is on or the machine has slept (REQ-REL-009) |

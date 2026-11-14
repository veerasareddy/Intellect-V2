# 03 — Latency

Latency is split into the part Intellect controls (its own code, its queues and its disk
flush) and the part it does not (network to the venue and the venue's matching). V2 commits
hard numbers only for the first and measures the second.

Changed 2026-11-13 (review H02, decision D-12). The binding target now includes the durable
journal flush required by ADR-0011 and queue residence time. The microsecond table in §1b is a
stretch target for compute only; none of its numbers is binding until measured.

## 1. Binding budget (REQ-PERF-001, REQ-PERF-002)

| Path | From | To | Binding target | Counts |
|---|---|---|---|---|
| Entry | Validated signal (Decision APPROVED) | Order bytes handed to the transport (TWS socket write, or the HTTPS request written to the TLS socket for REST venues) | **p99.9 ≤ 35 ms** | Queue residence in every ring, sizing, risk rails, journal append, **durable flush**, encoding, socket or SDK write |
| Protection | Fill event read from the venue socket | Protective order bytes handed to the transport | **p99.9 ≤ 35 ms** | Same as above; the fill record and the protective order share one flush |

Measured on the reference machine and on the owner's Mac, under each load in §1a. A run that
does not meet the target on any supported OS blocks `S0_CERTIFIED` until the design or
the target is changed by the owner.

## 1a. Load cases (REQ-PERF-009)

| Case | Quote rate | Duration | Other conditions |
|---|---|---|---|
| Reference | 5,000 updates/s, 600 contracts, 6 instruments, 20 lanes, 6 OSS | 30 min | — |
| Burst 10× | 50,000 updates/s | 60 s | During a burst of 50 fills |
| Burst 20× | 100,000 updates/s | 60 s | During a burst of 50 fills |
| Reconnect | Reference | 5 min | One venue drops and resyncs mid-run |
| Durable flush | Reference | 30 min | Linux `fdatasync`, macOS `F_FULLFSYNC`, Windows `FlushFileBuffers`, each reported as its own histogram |

## 1b. Compute stretch targets (non-binding)

Measured from a market-data packet arriving at the feed thread to the order bytes written to
the venue socket, on the reference machine (8 performance cores, 16 GB RAM, NVMe SSD) under
the reference workload: 6 instruments, 600 subscribed option contracts, 5,000 quote updates
per second, 20 active strategy lanes, 6 OSS scanners.

| Stage | p50 | p99 | p99.9 | Mechanism |
|---|---|---|---|---|
| Parse and normalize feed message | 5 µs | 20 µs | 40 µs | Zero-copy parser into a preallocated struct |
| Publish to quote book | 0.5 µs | 2 µs | 5 µs | Seqlock slot per contract |
| Incremental indicator update | 1 µs | 5 µs | 10 µs | O(1) recurrence per tick (EMA, Moxy, VWAP) |
| Rules, VOG lookup, risk rails | 3 µs | 15 µs | 30 µs | VOG and bar rules precomputed at bar close; tick path is a lookup |
| Sizing on live price | 0.5 µs | 2 µs | 5 µs | Integer arithmetic on cached plan level |
| Build order from pre-armed template | 0.5 µs | 2 µs | 5 µs | Template per candidate contract prepared at bar close |
| Journal append (mmap) | 1 µs | 5 µs | 15 µs | Write to mapped page; the durable flush is measured separately in §1a and counted in §1 |
| Venue encode and socket write | 5 µs | 30 µs | 80 µs | Preallocated encode buffer, non-blocking write |
| Signal → wire, compute only | ≤ 20 µs | ≤ 100 µs | ≤ 250 µs | Stretch; excludes the durable flush and queue waits |
| Fill → protective order, compute only | ≤ 15 µs | ≤ 100 µs | ≤ 250 µs | Stretch; excludes the durable flush and queue waits |

Other local budgets:

| Path | Target | Requirement |
|---|---|---|
| Committed event → UI render | p50 ≤ 16 ms, p99 ≤ 50 ms, p99.9 ≤ 100 ms | REQ-PERF-003 |
| Config HOT apply → acknowledged effective | p99 ≤ 1 s | REQ-PERF-004 |
| UI cached page switch | p99 ≤ 100 ms | REQ-UI-006 |
| Durable flush before a venue mutation | Inside the 35 ms budget; reported per OS | REQ-A-013 |

For comparison, V1's fill → protection budget was 2 s; V2's binding budget is 35 ms with durability included.

## 2. Venue classes (what Intellect does not control)

| Class | Venues | Target | Note |
|---|---|---|---|
| **A** — broker API from the customer's machine | IBKR TWS, Tastytrade, Schwab, Tradier | Measured and displayed per broker: signal → ack, ack → fill (venue class A) | Network distance to Chicago matching engines is often more than 10 ms from a home connection, so no software can promise a lower class A signal → fill time |
| **B** — FIX / DMA | Broker FIX or sponsored access (future) | Observed class B signal → fill for marketable orders, reported as a conditional benchmark (stretch < 10 ms); never a guarantee | Requires a FIX adapter and a broker FIX session |
| **C** — native exchange, co-located | CME iLink 3, Cboe BOE (future) | Observed class C signal → fill, conditional benchmark (stretch < 1 ms); never a guarantee | Requires co-location and exchange membership or sponsorship |

A fill time depends on the market and is never claimed in any class; a marketable limit can still go unfilled (17b L-26).

## 3. Measurement

- Each Decision and each order carries a `PipelineTrace`: a fixed array of monotonic
  nanosecond stamps, one per stage (`feed_rx`, `normalized`, `book_published`,
  `indicators`, `rules`, `vog`, `sized`, `order_built`, `journal_appended`, `socket_written`,
  `durable`, `venue_ack`, `first_fill`, `protect_written`, `protect_ack`), plus queue residence
  per ring.
- Stamps aggregate into HDR histograms per stage and per venue. The Health page Diagnostics drawer shows
  p50/p99/p99.9 and the venue class for each broker (REQ-PERF-005, REQ-UI-014).
- `criterion` benchmarks replay the reference workload; CI fails when any internal p99
  regresses by more than 10% against the stored baseline (REQ-PERF-006, T-PERF-006).
- **Evidence (second review R12).** Every benchmark run stores its raw HDR histograms, the
  commit hash, machine and OS description, load case and durable-flush primitive. Venue traces
  keep dispatch (bytes handed to the transport), venue ack and fill as separate stamps. No
  target is reported as met without a stored run, and planned tests are never reported as
  passed.
- Latency breaches raise the REPORT invariant `fill_to_protection_p99` (20-invariants).

## 4. What could break the budget, and the guard

| Risk | Guard |
|---|---|
| Heap allocation on the hot path | Allocation-counting test allocator in benchmarks fails on any allocation (T-PERF-008) |
| Lock contention | Hot threads share data only through SPSC rings and seqlocks |
| Durable flush on the send path | Required (ADR-0011); demand-driven group commit so one flush serves every waiting command; preallocated segments so the flush is data-only; measured per OS (§1a) |
| Logging on the hot path | Hot threads write fixed-size trace records into a ring drained by the edge |
| Alert or UI back-pressure | Alerts and UI read committed events from bounded queues; full queues drop with an audit record (REQ-ALR-003) |
| CPU frequency scaling or sleep | Doctor warns when power-saving mode is on or the machine has slept (REQ-REL-009) |

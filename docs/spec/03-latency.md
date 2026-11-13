# 03 — Latency

Latency is split into the part Intellect controls (its own code, measured in microseconds)
and the part it does not (network to the venue and the venue's matching). V2 commits hard
numbers only for the first and measures the second.

## 1. Internal budget (Intellect's code)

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
| Journal append (mmap, no fsync) | 1 µs | 5 µs | 15 µs | Write to mapped page; fsync by background group commit |
| Venue encode and socket write | 5 µs | 30 µs | 80 µs | Preallocated encode buffer, non-blocking write |
| **Signal → wire (total)** | **≤ 20 µs** | **≤ 100 µs** | **≤ 250 µs** | REQ-PERF-001 |
| **Fill event → protective order on wire** | **≤ 15 µs** | **≤ 100 µs** | **≤ 250 µs** | REQ-PERF-002 |

Other local budgets:

| Path | Target | Requirement |
|---|---|---|
| Committed event → UI render | p50 ≤ 16 ms, p99 ≤ 50 ms, p99.9 ≤ 100 ms | REQ-PERF-003 |
| Config HOT apply → acknowledged effective | p99 ≤ 1 s | REQ-PERF-004 |
| UI cached page switch | p99 ≤ 100 ms | REQ-UI-006 |
| Durable fsync of an order intent | ≤ 1 ms after append | REQ-A-013 |

For comparison, V1's fill → protection budget was 2 s; V2's internal budget is 100 µs.

## 2. Venue classes (what Intellect does not control)

| Class | Venues | Target | Note |
|---|---|---|---|
| **A** — broker API from the customer's machine | IBKR TWS, Tastytrade, Schwab, Tradier | Measured and displayed per broker: signal → ack, ack → fill (venue class A) | Network distance to Chicago matching engines is often more than 10 ms from a home connection, so no software can promise a lower class A signal → fill time |
| **B** — FIX / DMA | Broker FIX or sponsored access (future) | Class B signal → fill < 10 ms for marketable orders | Requires a FIX adapter and a broker FIX session |
| **C** — native exchange, co-located | CME iLink 3, Cboe BOE (future) | Class C signal → fill < 1 ms | Requires co-location and exchange membership or sponsorship |

A resting limit order's fill time depends on the market and is never claimed in any class.

## 3. Measurement

- Each Decision and each order carries a `PipelineTrace`: a fixed array of monotonic
  nanosecond stamps, one per stage (`feed_rx`, `normalized`, `book_published`,
  `indicators`, `rules`, `vog`, `sized`, `order_built`, `journal_appended`, `socket_written`,
  `venue_ack`, `first_fill`, `protect_written`, `protect_ack`).
- Stamps aggregate into HDR histograms per stage and per venue. The Dashboard Diagnostics drawer shows
  p50/p99/p99.9 and the venue class for each broker (REQ-PERF-005, REQ-UI-014).
- `criterion` benchmarks replay the reference workload; CI fails when any internal p99
  regresses by more than 10% against the stored baseline (REQ-PERF-006, T-PERF-006).
- Latency breaches raise the REPORT invariant `fill_to_protection_p99` (20-invariants).

## 4. What could break the budget, and the guard

| Risk | Guard |
|---|---|
| Heap allocation on the hot path | Allocation-counting test allocator in benchmarks fails on any allocation (T-PERF-008) |
| Lock contention | Hot threads share data only through SPSC rings and seqlocks |
| fsync on the send path | fsync is off the send path; durability by group commit plus venue reconciliation (ADR-0004) |
| Logging on the hot path | Hot threads write fixed-size trace records into a ring drained by the edge |
| Alert or UI back-pressure | Alerts and UI read committed events from bounded queues; full queues drop with an audit record (REQ-ALR-003) |
| CPU frequency scaling or sleep | Doctor warns when power-saving mode is on or the machine has slept (REQ-REL-009) |

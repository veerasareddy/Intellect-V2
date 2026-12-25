# ADR-0031 — One trading-core thread and a SQLite journal; optimise only what is measured

> **Amended by ADR-0035 on 2026-12-23** (owner decision D-43): tables that record broker facts carry no foreign key and no check a broker fact could break; a fact that matches nothing is stored and blocks its ExposureKey. Where the two differ, the later record wins.
> **Amended by ADR-0036 on 2026-12-23** (owner decision D-46): SQLite's automatic checkpoint is off on the journal's write connection; the journal writer checkpoints when it is idle, and the threshold comes from the M0 measurement. Where the two differ, the later record wins.
> **Amended by ADR-0041 on 2026-12-24** (owner decisions D-46 and D-50): two threads are added, the emergency writer and the watchdog. The core's queue takes the writers' answers after venue events. A hung commit follows the emergency path of step 6, and the records of `emergency.log` enter the journal at the next start or at the owner's Resume. The owner renewed the freeze with that record the same day (D-61). Where the two differ, the later record wins.
> **Measured and confirmed on 2026-12-24** (step 7, owner decision D-62): the storage design stays. The checkpoint threshold is 1,000 frames, and the write-ahead file has no hard limit for now. Report: `docs/proposals/2026-12-24-m0-storage-report.md`. The measurement is repeated in M2 at recorded rates.

**Status:** Accepted — owner decision D-40, 2026-12-23 (change register rows CR-10 and CR-11).
The storage half is confirmed by the measurement in step 7 (D-62).
**Supersedes:** ADR-0002 (one pinned thread per account), ADR-0004 (memory-mapped segment log),
REQ-A-027, REQ-PERF-008, the compute stretch table of 03 §1b. **Amends:** ADR-0011 (the durable
commit is a SQLite commit), ADR-0014 (crate contents).

## Context
The frozen design had pinned threads, lock-free rings, seqlocks, a no-allocation rule, a
hand-written memory-mapped log needing `unsafe`, four SQLite files, budget leases between
per-account threads and a compare-and-swap to revoke commands. Strategies evaluate on two-minute
bars and the broker hop is over 10 ms. None of the machinery had a measurement behind it, and a
hand-written durable log is the easiest place to lose data on three operating systems.

## Decision
1. **One trading-core thread** owns every account's state, the RiskAuthority, the mode and safety
   state and the active plan. It drains one ordered, bounded queue: venue events first, then owner
   commands, proposals, quotes of held contracts and timers. Each account stays a private module;
   the single-writer law is unchanged.
2. **Plain threads and bounded channels.** Market thread (quote book, bars, indicators), signal
   thread (pure evaluation), trading core, journal writer, market-store writer, and a Tokio pool
   for sockets and HTTP. No core pinning, no lock-free rings, no seqlocks. `unsafe` is forbidden
   in the workspace.
3. **The journal is one append-only SQLite table** with full synchronous commits (`F_FULLFSYNC`
   on macOS). Its projections are updated in the same transaction by the journal writer, so the
   tables can never disagree with the journal. One file, `intellect.db`, one writer thread.
4. **Durable before effect is unchanged** (ADR-0011): `durable_seq` is the last committed
   sequence, and no venue byte leaves before its record is committed. Records waiting when a
   commit starts join it.
5. **Second file** `market.db` holds the bar cache; it can be refilled from the provider at any
   time. Recordings are files under `recordings/` (ADR-0027).
6. **Emergency path.** If the journal commit fails the platform is HALTED. Risk-reducing commands
   are first appended and synced to a preallocated plain file, `emergency.log`, and replayed into
   the journal at the next start (ADR-0011 §7, without memory mapping).
7. **Measure, then decide.** Before the first trading milestone the durable commit is measured on
   macOS, Windows and Linux for one day of the reference load. The 35 ms handoff targets
   (REQ-PERF-001, REQ-PERF-002) stay. If the commit misses them the fallbacks are, in order:
   projections applied after the commit in a second file; then the segment log of ADR-0004. The
   owner decides on the stored histograms (REQ-PERF-009).
8. **No leases, no PortfolioGuard.** With one thread there is one budget, held by the
   RiskAuthority (ADR-0029).

## Consequences
- The data directory is two database files, `recordings/`, `backups/` and `logs/`. This corrects
  §5.2 of the proposal, which drew three folders, to match the accepted finding F-14.
- Replay, deterministic accounts (REQ-A-012) and projection rebuild are unchanged in meaning.
- Latency is reported as p50, p95, p99 and p99.9 per stage; there are no microsecond promises.

## Alternative not taken
Keep the frozen design and prove it with benchmarks first. It spends the first milestones on
machinery the product may not need.

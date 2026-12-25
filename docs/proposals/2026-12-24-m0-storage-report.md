# M0 — Storage report

**Task:** M0-54 · **Written:** 2026-12-24 by Claude Opus 5.6, in the place of Claude Fable 5.2, whose
task it is and who is not available before 2026-12-30 · **Reviewed:** by a second Opus session (eight
points) and then by Claude Sonnet 5.6 (six points); neither wrote it, and all points are worked in ·
**Decided:** by Veera on 2026-12-24, as proposed (D-62)

**Data:** `testdata/perf/m0/`, four result sets of one program on one commit (`d78cb8e`). Every figure
here is from there or worked out from it, and then it says so.

## 1. For the owner

**The question.** Before an order leaves, Intellect writes a record of it to your disk and waits until
the disk confirms it. That costs time. Is it fast enough to keep the simple design, one SQLite file?

**The answer: yes, keep it.** The target is 35 ms from the decision to the order leaving the app, met
999 times in 1,000. On your Mac the writing takes about 3 ms as a rule and 19 ms in the slowest one of
1,000. That leaves about 16 ms for everything else, which has not been built or measured yet. One of the
twelve runs, on a rented test Mac, missed the target through the writing alone (36 ms); the cause is not
known.

| Proposed | What it means |
|---|---|
| **1. Keep the storage design** of ADR-0031 | No second file and no log format of our own |
| **2. Keep the checkpoint threshold at 1,000,** the value the program has now | SQLite must tidy its working file now and then, and a record that arrives in that moment waits. A higher value makes this rarer and each wait longer. The target figure stays the same (19.0 against 18.9 ms) |
| **3. No hard limit on that working file for now** | The test day cannot show whether one is needed. Beside twenty copies in a row the file reached 13 MB |

**What you should know**

- **Your Mac needs more free disk space before Intellect trades on it.** The file grew by 30 MB in the
  test day. That is about 7.5 GB in a year of 252 trading days, and it is never cut. Fourteen daily
  copies of it would then need up to 105 GB before compression. On 2026-12-24 the disk had about 4 GB
  free. Without compression that is enough for about 11 trading days until the warning, and for about
  15 until Intellect takes no new trades. A real day may grow the file more; bar data and recordings also
  need space and are not counted.
- **Expect a warning about the disk's speed.** The specification warns when the slowest one in 1,000
  reaches 10 ms (`journal_commit_p999_ms`, 20). Your Mac had 18 to 19 at every setting. Either the
  warning stays, or a decision record changes the limit.
- **A daily copy should not run while you trade.** While copies ran, one record on your Mac took
  413 ms. The shipped time of the daily copy is 17:30 in your time zone, after the close in New York if
  that is your zone.
- The day was made up, not recorded, and the file was new. How fast the writing is on a file that is a
  year old was not measured. The measurement is repeated in M2 with real sessions.

## 2. The commit against the target

03 §1 sets p99.9 ≤ 35 ms for the way from a proposal to the order bytes and from a fill to the bytes of
the protective order (REQ-PERF-001, REQ-PERF-002). The durable commit is one part of it. Time in ms,
from the hand-over of a record until the caller knows that it is durable; about 10,300 commits a run.

| System | Threshold | p50 | p95 | p99 | p99.9 | max | Left of 35 at p99.9 |
|---|---|---|---|---|---|---|---|
| **The owner's Mac** | 250 | 3.7 | 10.0 | 14.0 | 17.9 | 31.9 | 17.1 |
| | **1,000** | 3.2 | 4.2 | 12.1 | 19.0 | 23.0 | **16.0** |
| | 4,000 | 3.9 | 4.2 | 6.0 | 18.9 | 23.0 | 16.1 |
| macOS, CI | 250 | 1.0 | 5.7 | 12.9 | **36.2** | 566.2 | none |
| | 1,000 | 0.9 | 1.9 | 7.9 | 22.7 | 65.2 | 12.3 |
| | 4,000 | 0.8 | 1.4 | 3.3 | 14.9 | 33.1 | 20.1 |
| Windows, CI | 250 | 0.5 | 4.4 | 5.5 | 6.3 | 20.5 | 28.7 |
| | 1,000 | 0.5 | 0.7 | 7.5 | 10.4 | 20.8 | 24.6 |
| | 4,000 | 0.5 | 0.7 | 1.2 | 13.1 | 16.2 | 21.9 |
| Linux, CI | 250 | 0.3 | 1.5 | 1.9 | 5.0 | 7.9 | 30.0 |
| | 1,000 | 0.3 | 0.6 | 2.0 | 4.0 | 6.7 | 31.0 |
| | 4,000 | 0.3 | 0.6 | 1.2 | 4.0 | 6.8 | 31.0 |

**Which numbers decide.** Those of the owner's Mac: it is the computer that will trade. A CI machine is
a shared virtual one with another disk. It shows that the program runs on that system and what order of
size to expect, and nothing about a user's own computer.

**One miss.** The macOS CI machine at 250 went over the target with the commit alone. In the same part
three fills took 566, 332 and 169 ms, and a copy of the file took four times as long as in the other two
parts. The cause is not known. No checkpoint explains it (the longest wait for one was 24 ms), so another
threshold may not prevent it.

**"Left" is a rough figure.** The slowest commit and the slowest of the other stages need not fall on the
same order, so percentiles do not subtract exactly. It shows the size of what is left: about half of the
target on the computer that decides. The first real check is the whole path in M1.

## 3. Checkpoints and the threshold

The journal writer runs a checkpoint only when no record waits (10 §2). In the test day the next record
follows at once, so every checkpoint makes one record wait. On a real day about 2.3 seconds lie between
two commits on average (worked out in `load.json`), so most checkpoints will make nobody wait.

| The owner's Mac | 250 | 1,000 | 4,000 |
|---|---|---|---|
| Checkpoints in the day | 693 | 178 | 44 |
| One checkpoint, p50 / max, ms | 4.9 / 25.2 | 6.9 / 13.2 | 9.9 / 16.2 |
| Median of one checkpoint, first / second half of the day, ms | 4.1 / 5.0 | 7.7 / 6.3 | 8.5 / 10.0 |
| A record handed over around a checkpoint, p50, ms | 11.0 | 12.6 | 16.0 |
| Longest wait for a checkpoint, ms | 25.0 | 13.2 | 16.2 |
| All of them together, ms | 3,655 | 1,313 | 426 |
| Commit p99, ms | 14.0 | 12.1 | 6.0 |
| Working file at the end of the day, MB | 1.2 | 4.3 | 16.6 |
| Largest working file beside copies that follow one another at once, MB | 11.9 | 13.4 | 162.9 |

- **1,000 or 4,000.** The figure of the target, p99.9, does not differ on the owner's Mac. All
  checkpoints of the day together take 1.3 seconds at 1,000 and 0.4 at 4,000.
- **For 4,000:** its commit p99 is the lowest of the three on all four systems (6.0 against 12.1 ms on
  the owner's Mac), because a quarter as many records meet a checkpoint. That counts in a day without
  pauses, which is not a real one, and in short bursts. Beside copies on the owner's Mac its p99.9 was
  15 ms against 54, and no commit took over 35 ms against eight (cause not known). On the macOS CI machine
  its p99.9 was 14.9 against 22.7 ms; on Windows 1,000 was better (10.4 against 13.1).
- **For 1,000:** a record handed over around a checkpoint is durable sooner as a rule (12.6 against 16.0
  ms; the slowest is 23.0 at both). The checkpoints of 4,000 got slower while the file grew, on every
  system: on Windows from 7.0 to 12.0 ms between the two halves of the day, on the macOS CI machine from
  4.5 to 8.3. Those of 1,000 got slower too, except on the owner's Mac. The working file is a quarter as
  large, and on the owner's Mac, beside copies, less than a tenth.
- **So 1,000 is proposed.** It meets the target as well, its working file is much smaller, and nothing
  has to change. The repeat in M2 on recorded sessions can move it. Values between 1,000 and 4,000 were
  not measured.

**A hard limit on the working file** is not proposed for now. The test day never holds a checkpoint back,
so it cannot show whether one is needed. Beside twenty copies, one directly after another, the file
reached 13 MB at 1,000 on the owner's Mac. The product makes one copy a day and one check an hour. If no
checkpoint could finish for a whole test day, the file would reach about 0.7 GB (worked out from the
frames written). Doctor watches the free space (REQ-REL-009, `disk_free_mb` in 20).

## 4. Growth, copies and checks

| | Measured on the owner's Mac, file of 30 MB | Worked out for 7.5 GB, one year, if it grows in step |
|---|---|---|
| Growth in a day | 29.9 MB | |
| One copy, nothing beside it | 59 to 75 ms | 15 to 19 s |
| `integrity_check` | 26 to 38 ms | 7 to 10 s |
| `quick_check` | 11 to 29 ms | 3 to 7 s |

- The checks ran right after the file was written, so its pages were in memory. From a cold disk they
  take longer. The full check runs at every start (10 §4), so a start gets slower over the years.
- Fourteen copies (`backups.keep`) of a file of 7.5 GB are 105 GB before compression. How far a copy
  compresses is not known: the records of the test day hold filler. The disk needs room for the file,
  the copies and one more copy while it is made.
- **Commits beside a copy** on the owner's Mac: p99.9 was 26, 54 and 15 ms at the three thresholds.
  Eight commits took more than 35 ms, all at 1,000, and one of them 413 ms. The cause is not known.
- **Not measured:** commits beside the hourly `quick_check`, which does run while the owner trades.

## 5. What this measurement cannot show

- The day is declared, not recorded, and its rows are stand-ins. Real rows are written from M1 on.
- p99.9 rests on about ten values of a run, and each system ran once.
- Other programs ran on the owner's Mac, and the load fell during the run, so the three thresholds did
  not have equal conditions. Small differences between them prove nothing.
- No quotes, no strategy and no broker connection ran beside it.
- In most runs checkpoints got slower while the file grew. Commits on a file that is a year old, or
  after the idle gaps of a real day, were not measured.
- A start after a crash with a full working file was not measured.
- No file larger than 38 MB was measured. The figures for a year assume that time and size grow in step.

## 6. Points for the M1 list

1. **`journal.hang_limit_ms`** (open figure of ADR-0041, the owner's). The slowest commit of a machine
   without a known fault took 566 ms in CI and 413 ms on the owner's Mac. A limit below that would halt
   the app for nothing. Against a high limit: no stop can leave meanwhile. The watchdog looks once a
   second, so a limit of 2,000 ms means about 3 seconds, and longer if `emergency.log` hangs too; 20
   calls more than 2 seconds without protection critical. 1,000 ms is also above the slowest commit seen
   and means about 2 seconds. The choice is the owner's, with the M1 list, not here.
2. Measure commits beside `quick_check`, on a file of the size of a year.
3. A copy that starts while a position is open should wait. The specification sets only a time of day.
4. `disk_free_mb` (20) warns below 2,048 MB and blocks entries below 512. Whether that is early enough for
   a file and copies of these sizes is to be judged when backups are built.
5. The whole way of 03 §1 is measured as soon as it exists. If less than half of the target is not
   enough for the rest, the first fallback of ADR-0031 §7 is put to the owner again.

## 7. What happens after the decision

The owner took the three proposals of section 1 on 2026-12-24. The decision is D-62 in the register, and
ADR-0031 names it. The constant `CHECKPOINT_THRESHOLD` in `crates/storage/src/journal.rs` already was
1,000; its comment no longer calls it provisional.

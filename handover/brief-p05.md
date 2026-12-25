# P05: instruments, calendars and fees (M1-08), the sample day (M1-09), the simulated broker (M1-21)

Read first: `common.md` beside this file, then your rows in `docs/proposals/2026-12-24-m1-task-list.md` and the sections
they name. You are the one implementer of `market/registry`, `adapters/replay`, `storage/recording` and `adapters/sim`.

- Copy: `<old scratch folder>/m1/p05`. Build folder: `…/m1/target-b5` as `CARGO_TARGET_DIR`.
- Report, kept current from the first hour: `…/m1/p05-report.md`. Whoever goes on needs nothing else.
- Facts for the data files, read from the official pages on 2026-12-24 with their addresses: `…/m1/facts-p05.md`. A value that
  is "not confirmed" there does not enter a data file as if it were known: ask the lead.
- Order: M1-08, then M1-09, then M1-21. M1-08 needs only M1-02. M1-21 needs the trading types of M1-03 and starts when they
  are merged. After each task: tests, break trials, the report, and a message to the lead, who has it reviewed.

## Agreements that are not in the rows

**M1-08**
1. The rounding to a price step stands in `core/contract` on `TickGrid` (tests T-MD-008 and T-L-014, 11 §2): entry limits
   and the rungs of a stop ladder down, target sells up, always onto the step of the band that the rounded price is in. A
   price on a step never changes. Integers only.
2. The table of the instruments stands in `market/registry`. It holds exactly SPX, SPY, QQQ (tradeable) and the VIX (analytics
   only). An order that names the VIX or an option class outside the set is refused with `OUT_OF_SCOPE` and its evidence.
3. `core` checks only the form of a zone name. The reader of the calendars refuses a zone that does not exist. `chrono` and
   `chrono-tz` are approved for this (M1 list, R1) and lie in the offline cache; they enter `Cargo.toml` with this task.
4. No clock time of a close stands in code. It comes from the calendar and the series record; a rule about the close is an
   offset (11 §1). A date outside the published calendar is `CALENDAR_UNKNOWN`, never guessed.
5. `exercise_style` is written `EUROPEAN` and `AMERICAN`. The VIX has `display_order` 4 (ADR-0049).
6. The files are read once at the start. A file that is wrong stops the start with its name, line and reason.

**The data of M1-08, decided by the lead on `facts-p05.md`**
- Every value in a file has beside it its source (the page's address), the day on which it was read and whether it is
  `confirmed` or `provisional`. The reader of the files refuses an entry without them.
- Calendars: from 2026-12-24 to the end of 2027, from the confirmed rows of the exchange pages. 2028 is left out, because
  Cboe has not published it; from there the answer is `CALENDAR_UNKNOWN`.
- The regular session of all three instruments and of the VIX is 09:30 to 16:00 New York time, and to 13:00 on an early-close
  day. It is the session in which a contract that expires that day surely trades, and the 1,950 two-minute bars of 11 §4 fit
  only this one. The later close of other series (16:15, 13:15) is not needed and stands in a comment of the file.
- The last trade of an expiring SPXW contract: 16:00 and 13:00, confirmed. Of an expiring SPY or QQQ contract the official pages
  do not say it. Take 16:00 and 13:00 as `provisional`: earlier or equal is the safe side.
- Fees serve the simulator only; a live fee is what the broker reports. Where two official pages differ, the higher amount is
  taken, so that no strategy looks better than it is, and the entry is `provisional`. The temporary holidays of a fee (OCC,
  FINRA in December 2026) are not modelled; the normal amount is taken. The broker tests (M1b) confirm the IBKR amounts by
  the broker's own reports before a study relies on them.
- A fee that an official page names without an amount is not left out and not guessed: tell the lead which one.

**M1-09** (starts only when the owner has frozen ADR-0049)
7. The format is 10 §9 and the replay is 33 §3, both in the text of ADR-0049. Read the record itself first: its points 1 to 5
   were found by trying them, and each has a case in T-RSH-002. What goes wrong most easily: the age of a side that did not
   change; what the replay keeps at a `GAP` (the finished bars and nothing else); a request for history over a time in which the
   feed was not connected; a series that is asked for later than in the recording.
8. `adapters` may depend on `core` alone, and SQLite stands only in `storage` (CI checks both). So `storage/recording` reads
   and writes such a file, `adapters/replay` turns its messages into a `MarketFeed`, and `runtime` joins the two.
9. The sample day is a small text file in `content/sessions`, made by a rule with a written seed; the generator is part of the
   repository only as far as a test needs it to prove the file. Its provider is `synthetic`. It is no history of a real market,
   and every place that shows it says so.
10. A replay never waits and reads no clock: every time comes from the message. A bar is given at its place in the file, never
    before.

**M1-21**
11. One fill model for replay, backtest and Dry Run. No fill on a quote that does not qualify, never at the mid, never more
    than the shown size, never before the delay. The fees come from the file of the simulated broker.
12. The capital of a run is typed by the owner and recorded with it. There is no default (ADR-0045, CR-76).

## What to hand over

For each task: the gates (`cargo xtask check` on your copy at the end of a task), one break trial for each test, and in the
report what each test proves, what did not run, and every place where two sections of the specification disagree. A type of
`core` that you have to change is told to the lead before you change it.

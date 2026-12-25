# ADR-0049 — What a recorded day holds

**Status:** Proposed on 2026-12-24. It takes effect with the owner's freeze.
**Changes the wording of one requirement:** REQ-RSH-002. None is added or retired.
**Amends:** ADR-0027 (its point on the recorder), ADR-0045 (the sample day in the recorder's format), the tables of
10 §8 and §9, 11 §4b, 33 §3, the test T-RSH-002, one figure of 20 and one row of the M1 list. It also gives a name to
two causes in 08 §Order.
**Keeps unchanged:** which contracts are recorded and from when, how long a file is kept, the condition of REQ-MD-024
that the provider's terms must allow it, and every rule by which the engine trades.

## The problem

REQ-RSH-002 asks for a recording from which "a replay reproduces every input of a decision". While the types of the
market side were written, the tables of 10 §9 were compared with what the feed sends and what a rule can read. The
tables hold quotes and Greeks. This is missing:

| Input | Who reads it | What a replay without it does |
|---|---|---|
| The earlier bars of a contract | The Confirm gate asks for 200 two-minute bars of the contract itself, more than one session holds (12 §6). A scanner that looks at the strike needs its warm-up | Every such entry ends as INSUFFICIENT_DATA. The shipped SPX strategy could be tested on no recorded day |
| The last price, with size and volume | The bars of an instrument and of the VIX are built from it (basis TRADE, 11 §4), and an index has no bid and no ask. `rvol` and `vwap_relation` read the volume | It has no bar of SPX or of the VIX |
| The time at which each side of a quote came | Each side has its own age, and a provider may send no time of its own (11 §3a) | It renews the age of both sides with each row, and a stale bid looks fresh |
| The time at which the open interest came | It comes by itself and rarely. In the row of the Greeks it renews the age of the delta, which strike selection judges (`GREEKS_STALE`) | It chooses a strike by a delta that the live engine refused as old |
| The state of the connection | An unchanged quote stays qualified only while the feed confirms that it lives (11 §3a) | It judges a quote otherwise than the live engine did |
| One order of all rows | A replay gives the same journal byte for byte (33 §1) | Two rows with the same time have no order |

**The first one cannot be made good later.** A 0DTE contract cannot be fetched again once it has expired (11 §4b), and
the bar cache drops its bars after ten sessions. Each day that is recorded without them is lost for every strategy that
looks at the option's own chart.

One smaller gap: `market.db` takes the names of two providers, and the sample day of ADR-0045 comes from neither.

## The decision

1. **A recorded day is what the engine was given, in the order in which it was given.** One row is one message of the
   feed. A row of a quote holds both sides as they then stood, each with its own times. So the sampling rule, which M2
   sets by a measurement, can leave a row out and spoils no other; it never changes one.
2. **The earlier bars belong to it.** When the recording of a contract, of the underlying or of the VIX begins, the bars
   that the engine holds of it are written first. Bars that a provider sends later are written when they come, with the
   span that was asked for and whether all of it was answered. That is how a contract that was listed late is told from
   a short answer. A bar that the engine built from the rows of the file is not written, because the replay builds it
   again.
3. **One number gives each message its place,** over all tables and all files of the session. A replay follows it.
4. **No look into the future.** A replay answers a request for history with the bars that stand before its place in the
   file, and sends the later ones when it reaches them. A span that they do not cover is a span that the provider did
   not answer.
5. **`synthetic` is the third name of a provider in `market.db`.** It stands only in the scratch file of a run.
6. **Two names.** An order that becomes UNKNOWN because its submit or its change was not answered now has the cause
   `SUBMIT_UNANSWERED` or `CHANGE_UNANSWERED`, as the unanswered cancel has `CANCEL_UNANSWERED`. Nothing that the
   engine does changes.

## What it costs

In a trial with SQLite a bar takes 47 bytes. A contract with its whole history has about 2,990 bars (1,950 of 2 minutes,
780 of 5 and 260 of 15), so 0.14 MB a day; 250 contracts are about 36 MB a day and 9 GB in a year. The quotes are
measured in M2, as before.

## The changed words

**REQ-RSH-002.** Old words:

> From the first session with live market data the recorder SHALL store, per session date and instrument, the bid, ask, sizes and provider timestamps of every contract in the scan window, of the underlying and of the VIX, and for each option contract the Greeks, implied volatility and open interest as the provider sent them, so that a replay reproduces every input of a decision, with no retention limit other than the owner's, under `recordings/` in the data directory.

New words:

> From the first session with live market data the recorder SHALL store, per session date and instrument, what the feed sends of every contract in the scan window, of the underlying and of the VIX, as it was sent and in the order in which it came: bid, ask, last price, sizes, volume and provider timestamps, for each option contract the Greeks, implied volatility and open interest, and the state of the connection; and the earlier bars that the engine held or received of each of them, with the time at which it had them; so that a replay reproduces every input of a decision, with no retention limit other than the owner's, under `recordings/` in the data directory.

| File | Place | Change |
|---|---|---|
| 10 | §8, `bars.provider` | `synthetic` is allowed, with its limit |
| 10 | §9 | `row_no` is the key of each table. `quotes` has a receive time for each side. New: `last_prices`, `open_interest`, which leaves `greeks`, `bar_sets` with their `bars`, and `feed_events`. `greeks` has the epoch and the sequence of its message |
| 11 | §4b | "What" in the new words; new rows for the earlier bars and the connection |
| 33 | §3 | How a replay gives the earlier bars |
| 33, 26 | T-RSH-002 | The same messages in the same order, no renewed age and no bar before its time. The reading is proven in M1, the recorder in M2 |
| 20 | `recorder_gap_s` | A last price counts beside a quote: an index has no quote, and the figure would always have warned |
| 04, 25 | The recorder and its folder | "quotes" becomes "sessions" |
| 08 | T-FSM-025, T-FSM-232 | The two names |
| M1 list | M1-09 | The replay adapter reads this format; T-RSH-002, the reading |

## Considered and not taken

- **Keep the option bars in `market.db` for ever.** That file is a cache which may be deleted and filled again. A recorded
  day has to stand by itself, with its checksum (32 §2).
- **Take the earlier bars from the recordings of earlier days.** They are not there: the engine watches the contracts
  that expire today (11 §3), and tomorrow's are in no file of today.
- **Record the indicators.** Then a changed indicator could not be tested, and 33 §3 precomputes nothing.
- **Leave it to M2.** The sample day of M1 is written into the same format and needs the index values and earlier bars.

## Not decided here

- The sampling rule and the size of the files: measured in M2, as before. **A limit that M2 has to measure with it:** a
  replay always repeats itself exactly, but if the rule leaves quotes out, an option bar that the replay builds can
  differ from the one that the live engine built from every quote. REQ-RSH-002 judges the rule by that.
- A change of the provider within a session: it comes with the second provider. Until then a file has one provider.

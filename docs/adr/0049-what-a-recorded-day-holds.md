# ADR-0049 — What a recorded day holds

**Status:** Accepted. **The owner renewed the freeze with this record on 2026-12-25** (decision D-70).
**Changes the wording of one requirement:** REQ-RSH-002. None is added or retired.
**Amends:** ADR-0027 (its point on the recorder), ADR-0045 (the sample day in the recorder's format), the tables of
10 §8 and §9, 11 §3 and §4b, 33 §3, the test T-RSH-002, one figure of 20 and one row of the M1 list. It also names four
causes in 08, says who writes the entry of a reserved reason code (05 §5), and settles six places where two texts
disagreed (08, 10 §3b, 11 §1, 12 §4, 18, 19).
**Keeps unchanged:** how long a file is kept, the condition of REQ-MD-024 that the provider's terms must allow it, and
every rule by which the engine trades.

## The problem

REQ-RSH-002 asks for a recording from which "a replay reproduces every input of a decision". While the types of the
market side were written, the tables of 10 §9 were compared with what the feed sends and what a rule can read. The
tables hold quotes and Greeks. This is missing:

| Input | Who reads it | What a replay without it does |
|---|---|---|
| The earlier bars of a contract | The Confirm gate asks for 200 two-minute bars of the contract itself, more than one session holds (12 §6). A scanner that looks at the strike needs its warm-up | Every such entry ends as INSUFFICIENT_DATA. The shipped SPX strategy could be tested on no recorded day |
| The last price, with size and volume | The bars of an instrument and of the VIX are built from it (basis TRADE, 11 §4), and an index has no bid and no ask. `rvol` and `vwap_relation` read the volume | It has no bar of SPX or of the VIX |
| The time and the epoch of each side of a quote | Each side has its own age, and a side from before a reconnect does not qualify (11 §3a) | It renews the age of both sides with each row, and a stale bid looks fresh |
| The time at which the open interest came | It comes by itself and rarely. In the row of the Greeks it renews the age of the delta, which strike selection judges (`GREEKS_STALE`) | It chooses a strike by a delta that the live engine refused as old |
| The contracts that the provider listed, and when | No chain, no LIVE feed (T-FSM-086). Strike selection chooses among the listed strikes (12 §4) | It knows at 09:30 a strike that was listed at noon |
| The state of the connection | An unchanged quote stays qualified only while the feed confirms that it lives (11 §3a) | It judges a quote otherwise than the live engine did |
| One order of all rows | A replay gives the same journal byte for byte (33 §1) | Two rows with the same time have no order |

**The first one cannot be made good later.** A 0DTE contract cannot be fetched again once it has expired (11 §4b), and
the bar cache drops its bars after ten sessions. Each day that is recorded without them is lost for every strategy that
looks at the option's own chart.

**A contract that leaves the scan window is lost in the middle of a trade.** On a day with a strong move the price runs
away from the strikes of the morning. A strategy under test that bought one of them would have no price for its exit,
on the very days that decide its result.

One smaller gap: `market.db` takes the names of two providers, and the sample day of ADR-0045 comes from neither.

## The decision

1. **A recorded day is what the engine was given, message by message.** One number gives each message its place, over all
   tables and all files of the session, and a replay follows it. Of a quote only the side that changed gets a row, with
   its own time and epoch. So nothing renews the age of the other side.
2. **What may be left out.** The sampling rule, which M2 sets by a measurement, may leave out a value only when a newer
   value of the same thing follows within its interval: the same side of the same quote, the same bar. So the last value
   before a rest is always there. Nothing else is left out.
3. **A contract is followed to the end of its session.** One that has entered the scan window stays subscribed and
   recorded until its session ends. When the provider's capacity is limited it is the first to be given up, and then its
   quote is written as taken away. It belongs to no plan: no plan is refused and no apply is blocked for its sake.
4. **The earlier bars belong to the day.** When the recording of a contract, of the underlying or of the VIX begins, and
   again after a gap, the bars that the engine holds and the file lacks are written first. Bars that a provider sends
   later are written when they come, with the span that was asked for and whether all of it was answered. A bar that the
   engine built from the rows of the file is not written, because the replay builds it again.
5. **No look into the future, and no trust across a gap.** A replay gives a bar only when it reaches the place at
   which the engine had it. A request for history that is not yet covered stays open until then, and a time in which
   the feed was stale or not connected covers nothing. A replay gives every series from the place where its recording
   begins, also when the engine under test looks at it later. A file begins with the whole state that the engine
   holds. Where messages are missing, because the recorder was off, lost one or was started again, the event `GAP`
   stands, and the whole state follows when it goes on. At a `GAP` the replay forgets everything but the finished
   bars, and until the whole state comes it counts the feed as not connected. Without this a price from before the gap
   would look current for the rest of the day.
6. **`synthetic` is the third name of a provider in `market.db`.** It stands only in the scratch file of a run.
7. **Four names.** An order that becomes UNKNOWN because its submit or its change was not answered has the cause
   `SUBMIT_UNANSWERED` or `CHANGE_UNANSWERED`, as the unanswered cancel has `CANCEL_UNANSWERED`. An approval that is
   void or has run out has the reason `INTENT_VOID` or `INTENT_EXPIRED`. Nothing that the engine does changes.
8. **Who writes the entry of a reserved code.** 05 §5 lets a reason code into the registry only with its full entry, and
   gives a reserved name its entry "in the milestone that builds its refusal path". The task that builds the path
   writes it, by the rules of 05 §5, and the review of that task judges its words. It needs no ADR and no new freeze,
   because the name and its meaning are frozen already. A code without a name in this specification still needs one. 05
   §5, 00, 27 and `CLAUDE.md` §2 say so.

9. **Six places where two texts disagreed.** Writing the types showed them. The stricter text wins, or else the more
   detailed one:

   | Question | One section | The other | Now |
   |---|---|---|---|
   | May a gate that could not be judged (SKIP) let a signal pass? | 08 T-FSM-003: yes | 12 §5: it ends the Decision as a FAIL does | It ends the Decision |
   | Which kinds of definition are stored? | 10 §3b: UNDERLYING, OSS, STRATEGY | 12 §9.1: SCANNER, STRATEGY; a scanner has no sub-kind | SCANNER, STRATEGY |
   | Whose is the time frame? | 19: the scanner has one | 12 §1: each condition names its own, and what it looks at | The condition's |
   | Which definition does a Studio command mean? | 19 §4: the bodies of `rename`, `validate`, `preview`, `apply`, `restore` and `discard_draft` do not say it | 19 §4: `archive` and every answer name it by `id` | Every command and query on a definition that exists has `id` |
   | How is the exercise style written? | 11 §1: in small letters | 05 §1: EUROPEAN, AMERICAN | As in 05 |
   | Which VIX buckets can a target have? | 18: not said | 28 §5: below 15, to 20, to 25, above | Four names; a value on a border belongs to the higher bucket. The VIX is shown after the three instruments |

## What it costs

In a trial with these tables a bar takes 40 bytes. A contract with its whole history has about 2,990 bars (1,950 of 2
minutes, 780 of 5 and 260 of 15), so 0.12 MB a day; 250 contracts are about 30 MB a day and 8 GB in a year. The quotes
are measured in M2, as before.

## The changed words

**REQ-RSH-002.** Old words:

> From the first session with live market data the recorder SHALL store, per session date and instrument, the bid, ask, sizes and provider timestamps of every contract in the scan window, of the underlying and of the VIX, and for each option contract the Greeks, implied volatility and open interest as the provider sent them, so that a replay reproduces every input of a decision, with no retention limit other than the owner's, under `recordings/` in the data directory.

New words:

> From the first session with live market data the recorder SHALL store, per session date and instrument, what the feed sends of the underlying, of the VIX and of every subscribed contract, as it was sent and in the order in which it came: the listed contracts, bid, ask, last price, sizes, volume and provider timestamps, for each option contract the Greeks, implied volatility and open interest, and the state of the connection; and the earlier bars that the engine held or received of each of them, with the time at which it had them; so that a replay reproduces every input of a decision. A contract that has entered the scan window SHALL stay subscribed until its session ends, as far as the provider's capacity allows. The files are kept under `recordings/` in the data directory with no retention limit other than the owner's.

| File | Place | Change |
|---|---|---|
| 10 | §8, `bars.provider` | `synthetic` is allowed, with its limit |
| 10 | §9 | `msg_no` gives each message its place. The whole state and the event `GAP`. `quotes` has a row for each side that changed. New: `chains`, `last_prices`, `open_interest`, which leaves `greeks`, `bar_sets` with their `bars`, and `feed_events`. When a file begins, and what may be left out |
| 11 | §3 | The last place in the order of subscriptions: contracts that have left the scan window |
| 11 | §4b | "What" in the new words; new rows for the contracts and the earlier bars |
| 33 | §3 | `storage` reads a file and the replay adapter plays it, because an adapter depends on `core` alone (04 §3). How a replay answers a request for history and a later subscription, and what it does in a gap |
| 12 | §9.8 | The contracts kept for the recorder alone stand outside the sets that an apply compares |
| 33, 26 | T-RSH-002 | The same messages in the same order, no renewed age and no bar before its time, with the cases that break it. The reading is proven in M1, the recorder in M2 |
| 20 | `recorder_gap_s` | It counts what the feed sent and nobody wrote. Before, a strike in which nothing happened would have warned every day |
| 04, 10, 25 | The recorder and its folder | "quotes" becomes "sessions" |
| 05, 00, 27 | §5; the word on changes; `DESIGN_FROZEN` | Who writes the entry of a reserved code; the two names of an approval |
| 08 | T-FSM-025, 232, 227, 233 | The four names |
| 08, 10, 11, 12, 18, 19 | T-FSM-003 and 004; §3b; §1; §4; `display_order`; the scanner body and the Studio commands | The six places of point 9 |
| M1 list | M1-09 | The replay adapter plays this format, and `storage` reads and writes it; T-RSH-002, the reading |

## Considered and not taken

- **One row for both sides of a quote.** The first version of this record had it. It needs a rule for telling which side
  changed, and that rule fails when a side vanishes, when two changes come in the same moment, when the clock is set
  back, and after a reconnect.
- **Keep the option bars in `market.db` for ever.** That file is a cache which may be deleted and filled again. A recorded
  day has to stand by itself, with its checksum (32 §2).
- **Take the earlier bars from the recordings of earlier days.** They are not there: the engine watches the contracts
  that expire today (11 §3), and tomorrow's are in no file of today.
- **Record the indicators.** Then a changed indicator could not be tested, and 33 §3 precomputes nothing.
- **Leave it to M2.** The sample day of M1 is written into the same format and needs the index values and earlier bars.

## Tried before the freeze

A model of the engine, the recorder and the replay ran on 6,000 random sessions through these tables, with pauses, lost
messages, restarts, reconnects and contracts given up. The replay always knew what the engine had known. With any one of
the rules left out, 714 to 1,492 of 1,500 sessions went wrong. The reader made a model of the bars as well: none of 3,000
sessions went wrong by the rules of point 4 and 5.

## Not decided here

- The sampling rule and the size of the files: measured in M2, as before. **A limit that M2 has to measure with it:** a
  replay always repeats itself exactly, but if the rule leaves quotes out, an option bar that the replay builds can
  differ from the one that the live engine built from every quote. REQ-RSH-002 judges the rule by that.
- A change of the provider within a session: it comes with the second provider. Until then a file has one provider.

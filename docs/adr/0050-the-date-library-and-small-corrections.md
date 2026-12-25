# ADR-0050 — The date library, and ten small corrections

**Status:** Accepted. **The owner renewed the freeze with this record on 2026-12-25** (decision D-71).
**Changes the wording of no requirement.** None is added or retired.
**Amends:** the row "Time" of 02, 05 §1, §2 and §5, two rows of 08, 10 §2 and §3, 12 §9.2, 19 §4, and in the M1 list R1,
M1-100 and the count of the rows of 08.
**Keeps unchanged:** every rule by which the engine trades, every risk rule and every screen. Point 7 adds one way in which an
order ends.

## The problem

**Two libraries of the approved list are given up by their makers.** 02 names `chrono` and `chrono-tz` for dates, times
of day and time zones. Since 2026-09-14 the security database of Rust marks both as unmaintained (RUSTSEC-2026-0543 and
RUSTSEC-2026-0555), and our own check refuses a build that contains them. It does so rightly: `chrono-tz` carries the table
of the time zones, and nobody will correct that table any more. A wrong clock change would be a wrong session. The first
task that needs the two, the calendars (M1-08), is written and waits for this.

**Ten places where the text is silent, or where two texts disagree.** The tasks of the first round of M1 found them
while they wrote the types.

## The decision

1. **`jiff` takes the place of `chrono` and `chrono-tz`.** Both notices recommend it. It knows the time zones by itself.
   Only the table that is built into it is used, on every system, and never the one of the computer, which the library would
   read first if it were built in its usual way. So a session begins at the same moment on every computer, and a replay
   repeats itself. A change of the clock rules reaches the app with an update, as the calendars do.
2. **An entry of the rule catalogue names its rule.** It gets `label`, `family` and `sentence`. The approved builder shows
   them, and 12 §9.2 had no place for them.
3. **A Decision records how the chosen strike stood at the signal:** the values of EMA 8, 21 and 50 and of SMA 18,
   the states MOM, ACCEL and ZERO of Moxy, how many of the last Heikin-Ashi bars were green and of how many, and the number
   of bars. The approved Trade Story page shows them, and no record held them. They judge nothing.
4. **The text of an ExecKey.** Its five parts are joined with colons. A native ID can hold a colon itself, so the text is
   read from both ends.
5. **One name for a missing series record.** 05 §1 said `UNKNOWN_OPTION_SERIES`; REQ-MD-017, 11 §1 and 12 §4 say
   `CALENDAR_UNKNOWN`. The requirement wins.
6. **A quantity goes over the wire as a decimal string.** REQ-A-016 and 19 §1 say so; the table of 05 §2 said integer.
7. **A smaller quantity that has filled already completes the order.** A sell of 10 is changed to 7, and when the venue
   confirms it, 7 have filled. No row of 08 said FILLED then, so the order would have counted as working for ever. The row
   asks that the venue itself names the smaller total, and that it counts no fill that the ledger lacks. A change to a larger
   quantity that is still open never ends an order this way.
8. **An outcome at expiry may stand in the ledger's table before its price.** The broker reports the delivery first, and the
   settlement price can follow later (09 §5a). Until then the price is missing, and no price is invented.
9. **A block of the safety state brings its text.** 19 §3 wants a text beside every code that a page shows, and the
   example of 19 §4 had none.
10. **Two reserved names for the adjustments of REQ-CFG-010,** which asks for "a registered reason" and names none:
    `ADJUSTED_TO_TICK` for a price that was put onto a price step, and `QTY_ROUNDED_DOWN` for a quantity that was rounded down.
    The tasks that make the first adjustment of each kind write the entries (05 §5).
11. **The ticket names its account whole.** The example of 19 §4 gave the venue and the number, and not whether the account is
    paper or live. 05 §1 makes the environment a part of the account, and the other places of 19 write it whole. The cost in
    the answer of the preflight carries its currency, as 05 §2 asks. What the owner types at Go Live stays the text that he
    typed.

## The changed words

| File | Place | Change |
|---|---|---|
| 02 | Row "Time" | `jiff` with its built-in table |
| 05 | §1, ExecKey and the series registry; §2, `Qty`; §5, the reserved names | Points 4, 5, 6 and 10 |
| 08 | §Order, T-FSM-361 and "A late answer to a change" | Point 7 |
| 10 | §2, `DecisionRecorded`; §3, `decisions.strike_json` and `executions.px` | Points 3 and 8 |
| 12 | §9.2 | Point 2 |
| 19 | §4, safety state; preflight | Points 9 and 11 |
| M1 list | R1; M1-100 and the count of the rows of 08 | `jiff` in place of the two; T-FSM-361 has its task |

## Considered and not taken

- **An exception for the two libraries in `deny.toml`.** It would loosen a gate for the one table that has to be right on
  the days when the clocks change.
- **Our own rule for New York.** It is short today. But a calendar names its zone, the law on clock changes can change, and
  a table that others keep up to date is safer than one of ours.
- **The table of the computer.** Windows has none in this form, and two computers could disagree about the same session.

## Not decided here

- The place of the ticket's entry prices in 19 (REQ-UI-017), the type of the owner's trend decision (REQ-SIG-015) and the
  data quality of the option chain (REQ-MD-022): with the tasks of those pages.

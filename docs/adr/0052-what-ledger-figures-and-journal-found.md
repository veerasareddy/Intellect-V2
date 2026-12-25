# ADR-0052 — What the ledger, the option figures and the journal found

**Status:** Accepted. **The owner renewed the freeze with this record on 2026-12-25** (decision D-74).
**Changes the wording of no requirement.** None is added or retired.
**Amends:** 05 §1 and §1a, 08 §Trade (T-FSM-021, T-FSM-139, T-FSM-313) and §Update by hand (T-FSM-339), 09 §2a, §3 and §5, 10 §2, §3 and §4, 11 §5a and §6,
16 §7, 19 §4, 20 (one cell), 33 §3.
**Keeps unchanged:** what makes the engine enter a trade, what makes it leave one, every risk rule, every setting and its default.
Points 1 and 14 can only make the engine trade less: a figure is unknown sooner, and money without a price counts as risk and as loss.

## The problem

Three parts of the engine were built and then read by someone who had not built them: the ledger, the figures of the Options page
and the hand-over to the journal. Each reading compared the code with a second calculation. They found places where the text is
silent and two people would calculate two numbers. This record names one number for each. Where there was a choice, it takes
"unknown" before a guess, and the record of a broker's fact before a tidy book.

## The decision

**Indicators and option figures**

1. **VWAP needs every bar since the open.** It is a sum over the whole day. When one bar of the frame is missing, the sum may lack
   volume, and nobody can tell a hole from a quiet minute. So it has no value from there on until the bar is filled in, and a
   condition on it is SKIP (12 §10).
2. **Only figures of today.** Greeks count from the regular open on; before the open, from the close of the session before. A traded
   volume counts with a trade of today; a volume of zero counts when it was received since the last close. The books keep the
   last value of a contract however old it is, and an old one must not look like a new one. For the same reason the implied price of
   the underlying (REQ-MD-013) comes only from two option quotes that pass the quote check at this moment. The change of a price is
   counted against the close before its day, and until midnight, exchange time, its day is still the one that is over.
3. **Put and call premium** is the day's volume times the last traded price times the multiplier. The volume of the day has no price
   of its own, and the last trade is the only price that a provider sends with it.
4. **Δ50** is the strike whose delta is nearest to 0.50 among the neighbours that have it between them; of two as near, the
   lower strike. There is no limit for the distance.
5. **One missing part, no figure.** When a strike that a figure needs has no delta, no gamma, no open interest or no volume, the figure is
   unknown and says how many strikes are missing. A sum over the rest would look exact and be wrong. Only the Moxy aggregate leaves a
   strike out and counts it, as 11 §6 says.
6. **A quiet strike does not blank the Moxy aggregate.** A provider sends no bar for a stretch in which the mark did not change (11 §4a).
   In the sum such a strike goes on with its last close of today and no volume. A real gap still takes the strike out.
7. **Walls and zones.** The call wall is the largest call exposure at or above the spot, the put wall the largest put exposure at or below
   it, as T-INTEL-003 already says and 11 §6 does not. Resistance reads the gammas of the calls, support those of the puts. With a
   net exposure of exactly zero the regime is unknown, and the walls stand.
8. **Quiet stretches are shown.** The readiness answer (19 §4) names the contracts whose mark did not change for more than ten minutes, with the beginning
   and the end. The engine knows them already; today nobody can see them.

**The ledger**

9. **The first number of an execution decides its order.** A correction belongs to the order and the trade of the execution that it
   corrects, whatever else it names. If its contract or its side contradict that, it moves nothing, is kept as unmatched, and
   opens no EXTERNAL trade: its quantity is in the books already.
10. **The order of lots** is the venue's time of the execution, then the order of the journal; without a venue time, the time of its
    receipt. A correction keeps the time of what it corrects. When a correction or a late execution changes which lots later sells
    closed, those sells are taken back and posted again in this order, each with entries of its own.
11. **A correction of the quantity after FINAL.** The closed trade keeps its quantity and takes the corrected price (a REVISED receipt). The
    difference in contracts is a late execution at that price (T-FSM-139). Example: 10 bought at 4.00 and closed, then corrected to 12 at 4.10. The
    closed trade has 10 at 4.10, the continuation 2 at 4.10, together 4,920, which is what the broker says.
12. **A trade whose executions were all taken back** ends as any other trade does (09 §5). Its receipt names no lot and no price, shows the fees that
    stay as the loss, and has no percentage. So no fee is hidden, and no trade stays open for ever.
13. **Late executions** join the newest trade of the chain; when that one has ended, a new one continues it. A trade is final only when no order of
    the whole chain can still fill.
14. **An execution whose money cannot be booked:** a price below zero, an amount outside 64 bits, or an entry that does not balance. **Its quantity
    counts at once** for its order, for the open quantity, for protection and for the sell bound, so no stop waits for a price. Only the
    money is missing: no entry is posted for it or for a sell that closes what it opened, and the trade gets no final receipt until a
    correction brings a price. An earlier price that could be booked, or a valid price whose entry does not balance, still counts for the target and the
    stops. With neither, a CRITICAL alert says that no stop by price can act; the stops by time still do. The amount reserved for the execution
    counts as risk in use and, once it is sold, as loss of the day, so nothing is hidden. New entries on that contract stop, and the alert names the execution.
15. **Fees** belong to the execution, whatever the number of its correction. The report for the highest correction counts, and of two for the same
    one the later.
16. **T-FSM-021** (nobody can mark an open trade as failed) is true because no command, no report and no function asks for it. The row says so;
    the reason `FILL_EVIDENCE_PRESENT` is retired without having been used.
17. **An entry that does not balance** halts the engine, whether the account finds it or the writer of the journal; 20 named only the second. It is
    never written, also not at a Resume, so the books balance without it, and the owner can give Resume at once. Point 14 says what becomes of its execution.

**The journal and the update**

18. **A commit is bounded.** It takes no further event once it holds 1,024 records. One event is never split, and neither is the replay of
    `emergency.log` or of what waited for a Resume. Without the bound a full queue was one commit of up to 0.8 seconds on the owner's Mac, and its first
    record, perhaps a stop, waited for all others. With it the first records are safe after about a tenth of that. The last record of a full
    queue waits as long as before, so the limit that counts as "the disk hangs" has to stand above that time; the owner sets it later.
19. **The version of a build** is its version number and its commit. A build without a known commit is always checked in full at the start.

**The replay**

20. **From when a replayed connection counts.** 33 §3 counts it from the beginning of the recording. When a recording begins in the middle of a
    disturbance, it counts from the moment from which the quote check counts the feed as connected.

**Orders**

21. **When the comparison after a lost answer has run** (05 §1a, only for a broker that names an order in its answer and not before). Until it has
    run, nothing new goes out on the account. It has run when a complete answer shows exactly one matching order, or two, or a partial match.
    When it shows none, the broker's list can be late: for every other submit it has run only when `order.unknown_min_settle_s` has passed since the submit
    was released, and until then the question is asked again. **An exit or a protective sell that differs from every lost order in its contract or its side
    waits only for the first complete answer**, because the two can never be taken for each other. Each answer is compared with every lost order before
    its numbers count as known, so the fill of a lost entry never looks like somebody else's. A record of its own, `VenueOrdersCompared`,
    keeps the order numbers of the broker that the journal did not know: 05 already asks for them, and no record had a place for them. The hold never
    waits for that record to be durable; after a crash without it the comparison runs again.
22. **A contract that both sides leave out.** 09 §5 never takes a position that a broker does not name for zero. That stays wherever the ledger
    holds something. Where the ledger holds 0, a broker that has nothing may simply not name the contract, and then no trade could ever become final there.
    So two complete answers in a row that do not name it, the first asked for after the last execution in it and the second after the first had come,
    mean 0. This never ends a late-fill watch: a lost buy that filled unseen and then expired would be hidden by it.

## The changed words

| File | Place | Change |
|---|---|---|
| 05 | §1, ExecKey; §1a, rules 2 and 3 and the submit hold | Points 9, 21 |
| 08 | §Trade, T-FSM-021, and T-FSM-139 and 313; §Update by hand, T-FSM-339 | Points 16, 13, 19 |
| 09 | §2a; §3; §5, last paragraph | Points 15; 9 to 14; 22 |
| 10 | §2, Commit and the list of events; §3, unmatched facts and `lots.cost_px`; §4, "Entry balances" | Points 18, 21; 9, 14; 17 |
| 11 | §5a, the rule on missing bars; §6 | Points 1; 2 to 7 |
| 16 | §7, "What blocks new exposure" | Point 14 |
| 19 | §4, `market.history_readiness` | Point 8 |
| 20 | `ledger_unbalanced_entries`, "Evaluated from" | Point 17 |
| 33 | §3 | Point 20 |

## Consequences

- P10 (M1-14) can start once this is frozen: VWAP is a value that rules read.
- Built already, or being built now, in the words above: 1 to 5, 7, 9 to 11, 13, 15 and 18 to 20. Still to be built: 6 and 8 in P09; 12, 14 and 22 in
  P11; 21 in P32; the block of entries of 14 in M1-35; 17 in M1-38 and M1-56.
- Not decided here, because only a broker can answer it (M1b): how each broker reports a trade that is broken, whether a provider sends a volume of
  zero, and what ends a late-fill watch when a broker names nothing at all after the expiry (T-FSM-168). Until then such a watch stays, and with it the
  amount reserved: too much counts, never too little.

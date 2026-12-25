# ADR-0051 — What the first engine parts found: orders, expiry, bars and the replay

**Status:** Accepted. **The owner renewed the freeze with this record on 2026-12-25** (decision D-73).
**Changes the wording of no requirement.** None is added or retired.
**Amends:** 04 §5, two reserved names in 05 §5, §Order, §Protection and the feed and quote tables of 08, 09 §5a, 10 §2 and §9, 11 §4
and §4a, 19 §4, 30 §5, 33 §3, and in the M1 list M1-23, the count of the rows of 08 and the needs of P21.
**Keeps unchanged:** what makes the engine enter a trade, what makes it leave one, every risk rule, every figure and every
screen. Points 2 to 5 say more exactly how an order is counted, changed and cancelled.

## The problem

The order machine, the quote check, the bars and the sample day are the first parts of the engine that meet
every order of events. Searches through these orders, and the independent readings of the code, found places where the
text is silent, where two places disagree, or where following it to the letter counts too little. Where there was a
choice, this record takes the higher count of open contracts, or fewer trades.

Points 1 to 4 and 6 are still to be built (M1-23, M1-26, and the protection tasks for the last sentence of point 4), and point 9 is
being built into the bars. The others write down what the code does already.

## The decision

**Orders**

1. **Two reason names.** `CHANGE_REFUSED`: the broker refused a change, and the order goes on as it was. Today only
   `VENUE_REJECTED` exists, and its text sounds as if the order had ended. `CANCELLED_BEFORE_SEND`: an order was cancelled before it
   left. The task that builds each path writes the entry (05 §5).
2. **A wanted cancel is not lost.** 08 said that whoever wants the cancel asks again. An owner's cancel that comes
   while a change waits for its answer could be lost, and a restart would lose it surely. Now the account keeps the wish. For an
   entry, and for the owner, the kill switch and the planned stop, it lasts until the order has ended, also through a restart
   (one exception: 13 §5d). A sell that protects the position is different: when the reason to replace it is gone, the wish
   is gone too, so that the only protection is not cancelled for nothing.
3. **An end that a correction takes back** (T-FSM-362). The broker can correct an execution after the order was complete: 5
   filled become 4. The order would then count nothing open, although one contract may still work. Now that one
   contract counts at once, and the broker is asked. When the broker says that the order has ended, it has ended.
4. **What the broker shows, counts.** When a report names more contracts than the order is known to have, the higher number counts at
   once, also while the order is unknown. Fewer never free anything by themselves, because the message could be an old one. But
   as protection an order counts no more than the broker last showed.
5. **No way back in place.** The messages about a change do not say which change they mean. An example: a sell goes from 4.20 to 4.30
   and is wanted at 4.20 again. A late message "works at 4.20" could be the old one or the new one. So after a refused
   change, and for terms that the order had before, the way is cancel and a new order, as it is already for an unsettled
   change.
6. **One outcome at expiry for several trades.** The broker reports a number for a contract, and two trades can hold it. Each
   trade closes its own quantity at the same price. If the sum does not fit, nothing is booked and the difference is
   shown as a mismatch. If some were exercised and others expired, the owner says which trade had which.

**Quotes and bars**

7. **Two gaps in the tables of 08.** Silence leads to STALE also while a feed warms up or recovers, as REQ-MD-002 asks, and
   a feed that was never LIVE still needs its first valid quote and the chain. `UNCONFIRMED`, a reason that 11 §3a names, gets its
   place in the table of the quote.
8. **Which hours the bars hold.** An option: the regular session. SPY and QQQ: the extended hours too, each stretch with a grid of its
   own, and no bar across the regular open or close. A daily bar is the regular session. The storage limit
   counts regular bars, so that extended hours never push out what the checks need.
9. **When a live bar is live.** Only when the feed stood through the whole bar, for an option contract from its first quote on. Otherwise the
   provider's bar stands there. A price that is older than the bar's beginning is no price of that bar, so that delayed data never passes as
   live.
10. **The minimum count of a contract's bars** goes by the 2-minute frame. Holes count on all three frames.

**The replay**

11. **A complete set of bars covers no time after its receipt.** A set that came at 10:00 says nothing about 10:02.
12. **A new epoch ends the time in which the connection stood,** also when no message says that it was lost: the feed counts its
    connections, and a new number means that there was a break. That time never answers a request for `MARK` bars, because no message carries a mark.
13. **A recorded day with a hole is refused:** a missing number, or the missing file of an instrument. This holds as long as every message is
    recorded. Whether anything may be left out is decided with the recorder (M2).

## The changed words

| File | Place | Change |
|---|---|---|
| 04 | §5, step 1 | Point 2: the record of a wish queues nothing |
| 05 | §5, the reserved names | Point 1 |
| 08 | §Order: T-FSM-038, 233, 249, T-FSM-362 (new), "A cancel is decided", "A late answer to a change", and four paragraphs | Points 1 to 5 |
| 08 | §Protection: T-FSM-147 and T-FSM-150 | Point 5 |
| 08 | The feed, T-FSM-087 and T-FSM-090; the quote, T-FSM-157 | Point 7 |
| 09 | §5a | Point 6 |
| 10 | §2, `OrderCancelRequested`; §9 | Points 2 and 13 |
| 11 | §4, bucketing and retention; §4a | Points 8 to 10 |
| 19 | §4, `positions.assign_execution` | Point 6: it takes an outcome at expiry too |
| 30 | §5, the reservation | Points 3 and 4 |
| 33 | §3 | Points 11 and 12 |
| M1 list | M1-23 and the count of the rows of 08; the needs of P21 | T-FSM-362 has its task. The trading core needs P32 too: until M1-23 is there, an unknown order can count too little |

## Considered and not taken

- **To raise the count of an unknown order only in memory.** It is quicker, but a restart would forget it.
- **To keep every wanted cancel until the order has ended.** For a protective sell that would cancel again and again what
  protection has decided to keep.
- **To ask for a sign of life from the same instrument before a quiet quote may be used.** Today a sign from any contract on the
  same connection counts (11 §3a). The stricter rule could make quiet contracts, and the VIX, unusable for a whole day,
  and nobody has measured yet what the providers send.
- **To give the first live bar of an option's day the volume of the provider's bar.** That would mix two sources in one bar. A
  rule on the volume of a strike has no value until enough bars carry one, and then it does not pass.

## Not decided here

- What makes a quiet quote usable, above all after a new connection, when a provider sends it with an old time. The code takes the
  strict side: it is not usable until it changes. The broker tests measure what the providers send (M1b), and it is decided
  before M2.
- The places of 19 that the ticket pages need: entry prices, AUTO quantity and dollar target (REQ-UI-017), the type of the owner's trend
  decision (REQ-SIG-015), the data quality of the option chain (REQ-MD-022), the price step of the Modify dialog (REQ-UI-025), and the total
  and the filter of `trades.list`. They come with the tasks of those pages (M1-45, M1-57, M1-77, M1-80).
- The recorder's answer to a message that repeats a quote unchanged (M2). Until then the writer of a recorded day refuses it.

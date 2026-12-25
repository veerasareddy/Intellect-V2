# ADR-0053 — What the signals, the settlement and the update found

**Status:** Accepted. **The owner renewed the freeze with this record on 2026-12-25** (decision D-75).
**Changes the wording of one requirement:** REQ-REL-003 (point 25). None is added or retired.
**Amends:** 01 (that requirement), 04 §4, §7 and §7a, 05 §1a, §3a and one reason of §5, 08 §Order (T-FSM-256, T-FSM-312, T-FSM-362), §Feed quality (T-FSM-363, new),
§Definition (T-FSM-208, T-FSM-365, new) and §Update by hand (T-FSM-330, T-FSM-360, T-FSM-364, new), 09 §3, §5, §5a and §6, 10 §2, §3, §3a, §3b and §10,
11 §6, 12 §2, §4, §5, §6, §9.2, §9.3 and §10, 13 §1, §5c and §6, 16 §7, 17 §3, 18 (`vog.bypass`), 19 §2, §4 and §5, 25 §5 and §7, 26 (five tests), and in the M1 list
six tasks and the count of the rows of 08.
**Keeps unchanged:** every risk rule and the default of every setting; `vog.bypass` covers less than before (point 7). No screen is added; the start screen has one case more. One point can make the
engine judge a condition sooner than the text to the letter: point 2. Point 4 can end a pause one bar sooner than a count from the moment of the trade.
Point 7 settles a contradiction: one old line of 12 §6 refused at any failed or missing condition, also inside a group that passes as a
whole; 12 §10 lets such a group pass, and that holds. With the bypass on, so does a group ANY or NOT that only missing data leaves undecided. No other point lets the engine enter a trade that the text refuses. Point 12 gives the
owner one order that was missing: the buy that closes a short.

## The problem

Five parts of the engine were built and then read by someone who had not built them: the signals, the settlement of expired options,
orders whose fate is unknown, the market data for the screens, and the update. The readings found places where the text is
silent, where two places disagree, or where following it to the letter counts too few contracts. Where there was a choice, this
record takes less exposure, and "unknown" before a guess.

## The decision

**Signals**

1. **A choice has a shown text.** A rule parameter such as the direction of the ADX has a stable key that is stored. Today the sentence
   of the rule shows that key: "with any". Each option gets a text for people, and the sentence reads "with either direction".
2. **`warmup_bars` is the number for the longest lengths.** The catalogue names one number for each rule. Read to the letter, an RSI of 14 would
   wait for the 101 bars that an RSI of 100 needs. A condition waits for the bars that its own lengths need. How many
   bars are kept still follows the largest number (11 §4).
3. **One bar, one judgement.** A scanner judges a closed bar once, also when it did not fire. After a restart it judges only bars
   that close after the start, so it never fires at an old bar. For this and for the pauses of point 4
   the signal side remembers seven things: the last bar each scanner judged, the last signal of each contract, the last trade of each strategy per scanner, instrument
   and direction, the proposals still being decided, the last NO_GO of each strategy per strike and direction, the signals each strategy has had, and the moment of
   the start. After a restart no proposal is open, and the other six are made again from the Decisions and the start, so nothing new is stored.
4. **Pauses are counted from bar close to bar close,** so a replay gives the same decisions as the live day. A trade follows its bar by a moment. Counted
   from the trade, a pause of 15 minutes would just miss the bar that closes 15 minutes later, and live and replay could differ.
   A proposal still being decided counts like the trade of its bar, until it ends without an order. Else two signals two minutes apart could
   both become a trade.
5. **A strike without a delta is not judged,** like one whose delta is too old. The price of a strike is the middle of its quote.
6. **Only a feed that is LIVE counts.** 12 §10 named "stale or down". A feed that is starting or recovering is no better proof.
7. **The Confirm gate judges all its conditions.** 12 §6 wants a list of every failed condition, while 12 §10 stops at the first one.
   Worse, a missing value could hide a failed condition behind it, and a missing value can be bypassed where a failure cannot. So this
   gate is judged a second time without any stop, in every group. What fails then is NO_GO, whatever is missing beside it. GO needs
   what 12 §10 asks for: the group as a whole passes. A failed condition inside a group ANY or NOT that passes is no NO_GO.
   And the bypass is for missing market data alone. Neither a group that holds a condition whose type the engine does not know, nor an error inside
   the gate, is ever bypassed.
8. **The tolerance "ETF OTM"** (SPY and QQQ, out of the money) had no upper end. It ends at a target delta of 0.34, as the one for SPX does. Above it the base of 0.03 holds,
   which is narrower.
9. **A scanner with conditions on the daily chart alone is refused** when it is checked. Its bar closes together with the session, so it could never
   trade, and the owner would wait for nothing.
10. **A strategy for one direction hears no signal of the other.** The text did not say it.
11. **An edit of a paused definition can be applied.** It is checked like any other and becomes a new version, and the definition stays paused:
    nothing starts by an edit. An apply that is refused changes nothing in any state.

**The owner's way out of a short**

12. **A late sell can leave the account short,** and no command could close that. A new command is not needed: `positions.limit_exit`
    becomes a buy for the short that a late sell left. It takes over the checks that already guard the buyback of a spread leg, so
    it is never sent for more than the short. The short can still become smaller while the buy works, for example when the owner closes it at the
    broker. Then the buy is cancelled at once, but it can fill first; that quantity is a long, and it is protected at once. The engine never buys by itself, because
    the owner should first see what the broker shows. So an unfilled rest is the owner's to order again. A flatten is refused there: its steps are
    made for a sell. The excess rule of 13 §1 sends nothing new while sells can still fill above the long; this buy is the one exception.
    The buy and its cancel are allowed in every safety state. This permission rests on 16 §7, not on REQ-SAF-004, whose list
    does not speak of this buy.

**Orders and the broker's answers**

13. **Each question to a broker has a number, and the answer names it.** 05 §1a already needs answers that were "asked for after" something. Without a
    number, one lost answer makes every later one count for the wrong question. An answer without a number never proves that an order does not
    exist. An answer to a question from before the last sign-in counts for nothing, also when it is about positions. For a broker without such
    numbers the adapter counts them itself, one question of a kind at a time. After a lost answer the later ones then count for less, never for more, until
    the next sign-in.
14. **The end of an old number is not the end of the order.** A change can give an order a new number at the broker, and the end of the old one can
    arrive before the new one is known. So an order ends only when no other number of it can still work and no change is open that can bring a new one.
    Otherwise the engine asks for the order, and the answer ends it when it shows the newest number that the engine knows as ended.
15. **An order that ended as filled can come back.** An order ends as filled when the broker shows that a change to a smaller quantity is in force and that
    all of it is filled (T-FSM-361). When the broker later shows the order working, with something still open and no fewer filled than the ledger has,
    that was wrong, and the rest can fill. An execution above the smaller quantity shows the same, also without a status. Until now the order stayed
    filled, and too little counted. A message with fewer filled is an old one. A message that names no filled quantity counts as coming back.
16. **An increase that was never answered can still take effect.** An order had ended although its increase had no answer (T-FSM-306). It comes back
    by the same two signs as in point 15, and with the larger quantity. When a correction takes a fill back, the increase counts again too.
17. **`INTENT_VOID` has one cause:** the price moved. An order that nobody wants any more has had its own reason since ADR-0051.

**The ledger**

18. **An outcome at expiry that changes.** A new value for the same quantity is booked in place of the old one. Another quantity, or a report that
    takes the outcome back, is shown as a difference when the outcome is booked already: the books still have it, and nobody knows what became of the
    position. The trade gets no final receipt while the difference stands. When it was not booked yet, the last word counts. An outcome whose amounts cannot be booked waits.
19. **A closed trade whose price is corrected to one that cannot be booked** loses that entry and keeps its receipt, until a price comes that can be booked.
20. **No fee is estimated while a price is missing,** because a fee can depend on it.

**Market data and screens**

21. **The market thread has a watcher too.** All prices come through one thread. When it ends or stands still, no feed can say that it is stale, because
    the thread itself would have to say it. The watchdog tells the trading core, and every feed counts as DOWN. No entry follows, exits and protection go on, and with a
    position open a CRITICAL alert says that the engine gets no market prices. That alert says nothing about the cover of the position, so the net of 13 §6 still
    raises its own. When the thread runs again, each feed starts from DOWN. It is no HALT: the core still works, and a halt would add
    nothing for the position.
22. **A page confirms that it reads.** Today a page that hangs gets messages that it never shows, and nobody notices. It answers each heartbeat. Without an answer
    for 5 seconds the host is silent, so the page shows its own banner, and at the next answer every topic begins with a whole picture.
23. **Three small corrections of the contract.** The example of 19 for RSI and ADX uses the names of the catalogue. The topic of the bars takes a
    symbol, as the query does. A decision stores its instrument, because the list of decisions is filtered by it and a decision without a contract had none.
24. **Discarding a draft has an event of its own,** `DefinitionDraftDiscarded`. Without it the draft would come back when the tables are made
    again from the journal.

**The update and the data folder**

25. **A copy goes back only over the same records.** The database must end at the last record of the copy: the same number and the same id. If it ends
    elsewhere, it can hold newer trades, and if it cannot be read, nobody can say. Then both files stay. When the file can be read, a corrected build is
    needed. When it cannot, no build helps, and the screen offers what it offers for a damaged database. The cost: the engine does not start until then.
    REQ-REL-003 said that a failed update always puts the data back, so its words change (below).
26. **A missing database is not a first start when copies of it are there.** Until now the app began with an empty journal and knew nothing of
    open positions. Now it refuses, names the newest copy and sends the owner to the broker's own app.
27. **What is read before the check of the file.** A file of a newer build is refused without the check, because this build cannot judge it. A file
    without any table counts as none. A file that cannot be read at a start is damaged data and no failed update.

**Smaller gaps**

28. **"Filled" with too few contracts.** When a broker calls an order filled with fewer contracts than it has, and no change explains the number, the order
    becomes UNKNOWN: it still counts, and the engine asks for the executions.
29. **Single sentences that were missing.**
    - A condition with one missing value is SKIP, also when its other values would settle it.
    - `trend_decision` is in the list of rules but comes only with M2.
    - `open+5-close-30` is read like `open+5m-close-30m`, and the engine shows the second form.
    - The Moxy aggregate of a side has no value while a complete strike of it has no bar of today.
    - The amount that the owner repeats for an unknown order is the amount reserved for it, 0 for a sell that closes.
    - In a mismatch, a number that the broker has not given is "—".
    - A trade held to its expiry has no receipt before the outcome is reported. 09 and scenario 37 spoke of a provisional one, 08 has none.
    - Two columns can be empty: the last execution of a position that has none yet, and the last change of a TOTP that was never on.
    - A build without a version and a commit does not open the data folder of the installed app by itself.

## The changed words

**REQ-REL-003,** the end of its second sentence. Old: "and WHEN that fails SHALL put the data back, send nothing and name the build to install again, which the
owner installs." New: "and WHEN that fails SHALL send nothing, and SHALL either put the data back and name the build to install again, which the owner
installs, or, WHEN putting it back could lose records, keep both files and say so."

| File | Place | Change |
|---|---|---|
| 01 | REQ-REL-003 | Point 25 |
| 04 | §4, Signal and Watchdog; §7, a new row; §7a | Points 3, 21 |
| 05 | §1a, a new paragraph; §3a; §5, `INTENT_VOID` | Points 13; 29; 17 |
| 08 | §Order: T-FSM-256 | Point 28 |
| 08 | §Order: T-FSM-312, T-FSM-362, the row "FILLED, any status message", "An end that a correction takes back", "Native identities" | Points 14 to 16 |
| 08 | §Feed quality: T-FSM-363 (new) and the sentence below the table | Point 21 |
| 08 | §Definition: T-FSM-365 (new), T-FSM-208 | Point 11 |
| 08 | §Update by hand: the introduction, T-FSM-330, T-FSM-360, T-FSM-364 (new) | Points 25 to 27 |
| 09 | §3; §5, twice; §5a; §6 | Points 19; 20 and 13; 18 and 29; 29 |
| 10 | §2, two rows of the list for `emergency.log`; §3, `decisions` and `broker_positions`; §3a, `owner_profile`; §3b; §10 | Points 12; 23 and 29; 29; 24; 25 |
| 11 | §6, the Moxy aggregate | Point 29 |
| 12 | §2; §4, the tolerances and `cooldown_minutes`; §5, the gate "Signal cooling"; §6; §9.2; §9.3; §10 | Points 3 to 5; 8 and 4; 4; 7; 1, 2, 9 and 29; 10; 6, 7 and 29 |
| 13 | §1, the excess rule; §5c, a new paragraph; §6, when the owner has been told | Points 12; 12; 21 |
| 16 | §7, a new row | Point 12 |
| 17 | §3: `protection.gap` and `position.exit_not_closed`, and when they close | Points 12 and 21 |
| 18 | `lane.{lane}.vog.bypass` | Point 7 |
| 19 | §2 and §5, `bars`; §4, the example, the refusal beside it, `positions.limit_exit` and `orders.owner_resolution`; §5, the heartbeat | Points 23; 23, 12 and 29; 22 |
| 25 | §5, step 5; §7 | Points 25; 26, 27 and 29 |
| 26 | Scenarios 28, 37 and 91, T-STU-011, T-REL-003 | Points 12, 29, 21, 11, 26 |
| M1 list | M1-20, 23, 35, 46, 62 and 98, the place of scenario 28, and the count of the rows of 08 | Each new and each changed row of 08 has the task that proves it, and point 22 has its own (M1-98) |

## Considered and not taken

- **To let the engine buy a short back by itself.** It would be quicker. But the short comes from a report that contradicts an earlier one, and a
  second wrong report would then cost real money.
- **To halt when the market thread ends.** A halt needs the owner's Resume, and it protects nothing that DOWN does not protect.
- **To put a copy back over newer records when the owner agrees.** That is a restore, and a restore has no text yet (25 §8).

## Consequences

- **Built already in the words above,** by the reports of the packages: 2, 3, 5, 6, 8, 18 to 20 and 28, 17 with the text of this record, of 13 the half about sign-ins, of 27 the first
  two cases, and most of 29. The numbers of the questions and point 14 are built with the corrections of P32 (M1-23).
- **Still to be built:** 1 in P10; the open proposals of 4 and the second judgement and the bypass of 7, with the corrections of P10; 9 with the check of a definition (M1-18, M1-19); 10 in M1-17; 11 and 24 in M1-18 to M1-20; 12 in M1-35 and M1-46;
  21 in M1-62; 22 in M1-98, both sides; 23 where the code compares the words and in the table of M1-39; 25 in the code of M1-37,
  which compares only the number today, proven in M1-98; 26 and the last case of 27 in M1-98; the empty columns of 29 in M1-38 and M1-39. Points 15 and 16 count too little until they are built, so they come before M2.
- **Not decided here:** what the owner can do with a short when the broker does not confirm it; how a trade ends whose booked outcome was taken back, and what is reserved for it;
  whether the engine should start a market thread again by itself; and what tells a missing database from a first start when the folder holds no copy at all. It still starts
  as new then, and that is the normal case until the first migration or the backups of M2 have made a copy.

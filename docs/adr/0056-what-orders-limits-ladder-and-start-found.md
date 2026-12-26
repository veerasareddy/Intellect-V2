# ADR-0056 — What the orders, the limits, the stop ladder and the start found

**Status:** PROPOSED. **Nothing of it holds before the owner freezes it.**

**What changes for you:**

- **You decide: a new version of a scanner ends the live approval** of the strategies that listen to it. You approve them again before they trade live (point 13).
- **You decide: the ticket offers no market order for an entry.** A market buy does not say what it can cost. For an exit it stays (point 12).
- **You decide: after a start with a real broker, or a lost connection that comes back,** a stop that is hit can sell some seconds late. If the broker does not even say what you hold, the app does not sell by itself: it warns you, and waits for the broker or for your Flatten. A missing target order is placed only when the broker has said what you hold and which orders you have there (point 3).
- **You decide: a damaged file can lose the newest records.** The app then keeps the file if it can, starts, warns you as critical, and takes new trades only after you press Resume. Stops and exits go on (point 17).
- **When you make a sell of the app larger at the broker,** and it had already filled, the app cancels the rest. It places no second sell beside it.
- **When somebody deletes the lock file of the running app,** it takes no new trade until you open it again. Exits go on.
- **Two settings of a strategy now do what their page says.** With "Open trades at once" on 1, a strategy opens no second trade while it has one open (point 28). "Cancel if not filled in" cancels what a strategy could not buy in that time; what it did buy stays and is protected (point 29). Unless you change them, that is one trade at a time and five minutes.
- **You should know:** four of your limits count all accounts together; live, paper and Dry Run are counted each by itself. With 5 open positions allowed and two live accounts, it is 5 together, not 5 each (points 9 and 28).
- **You should know: a sell order of the app that got lost can hold an exit until the broker says what became of it,** at worst until the contract expires. Your word that it never arrived does not free the exit, and Flatten does not either. You can sell at the broker yourself; if the lost order fills after that, you end up short (point 25). No rule changes here.
- **You should know: when the broker names fewer contracts than the app counts, the last ones wait.** The app counts 11, the broker names 10, and 10 are sold. The last one may not exist. It waits for the broker's next report, with a critical alert. Look at the broker first: sell there only if it still shows the contract, because otherwise you open a short position (point 26).
- **You should know: when the password store of your computer does not answer, nobody may know for a while whether your new password or recovery code was stored.** The old and the new one then both work, until the store shows the new one or you start the app again. So a password that somebody else knows can still open the app in that time. The app says so. Keep both, also after that start: only the stored one works then (point 30).

No limit and no default has another value, and there is no new page.

**Changes the wording of six requirements:** REQ-SAF-004 and REQ-PRT-014 (point 3), REQ-PRT-017 (point 26), REQ-PRT-011 (point 14), REQ-UI-017 (point 12) and REQ-RSH-006 (point 13). None is added or retired.
**Changes what an order means:** points 1, 2, 3, 24, 26 and 29. Point 3 delays an exit, against the rule that risk reduction always goes. **Changes who decides:** point 13, because an approval can end without a command of the owner that names it. **Changes durability:** points 17 and 18.
**No identity changes.**
**Amends:** 01 (those six), 09 §6, 04 §6, 05 §1a, §3 (`mono_ns`), the reserved names of §5 and there two new pairs of `SECRET_STORE_UNAVAILABLE`, 08 §Order (T-FSM-367, 369 and 371, new; T-FSM-039; "What counts as more" and "The time of an entry", new), §Protection (T-FSM-045, 159), §Stop ladder (T-FSM-068, 069, 277, 280, 281, 301, 308; T-FSM-370, "A rung has a number" and "The one try", new), §Venue
connection (T-FSM-079, 084; T-FSM-368, new; "The first list after a start or a reconnect", new), §Platform mode (T-FSM-230, 326) and §Update by hand (T-FSM-330, 364; three paragraphs), 10 §2, §3, §3b and §4, 12 §4, §9.1, §9.5 and §9.10,
13 §1, §2, §5, §5a and §5c, 16 §7 and §8, 17 §3, 18 (`ladder.reprices` and `ladder.round_pause_ms`, one sentence each), 19 §1 to §5, 20 (`database_integrity`), 21 §2, §3 and §5, 25 §7, 26 (T-CONF-008; scenarios 90 and 104; scenarios 115, 116 and 117, new), 28 (one row of the page rules, F4), 30 §3 to §6 and T-RSK-003, 31 §5a, 33 §5, and
in the M1 list twenty-nine tasks, two of them new, the packages P33, P42 and P51 with rule 3 of §4, two rounds, §7, and the proof of §9.
**Keeps unchanged:** every setting with its default and its bounds, every table with its columns, and every state of 08. Five transitions are new. Four reason codes, two alerts, one cause of a record and six fields are new:
`quit_waits` and `session` of `system.status`, `over` of the topic `player`, `position_unconfirmed` in an exit and in the flatten, and `scanners` in the record of a live approval. No crate is added.
**Changes a rule of the owner's own, and is part of what the owner freezes:** rule 4 in §5 of `CLAUDE.md`. In place of "risk reduction stays allowed." it then reads: "risk reduction stays allowed. A sell can still wait for the causes
that 13 §5 names, and after a start or a lost link for the broker's answer (08 §Venue connection)." The file itself is not changed yet. The words go in with the owner's yes.

## The problem

The orders, the RiskAuthority, the stop ladder, the definitions of scanners and strategies, and the start of a second process were built or planned in detail. Their reports and reviews name places where the text is
silent, where two places disagree, or where a rule does not hold in one order of events.

## The decision

**Orders at the broker**

In M1 only the simulated broker takes orders, and nobody can change an order there from outside. So points 1 to 3 are built by M1-35 (point 3 with four more tasks), before the first order at a real broker (M2).

1. **A filled sell that was made larger at the broker.**
   *Today* (08) two cases bring an order back after it has filled. *Silent:* the owner makes the engine's sell larger at the broker, and the engine hears of it only after the old quantity has filled. The order works
   on, and the engine takes it for finished. *New:* when the venue shows it working for more than the ledger has filled, it counts again as an order that can still fill. Its trade comes back,
   no second sell stands beside it, and the engine cancels it. An execution above the known quantity alone does not say how much is still open. So the order is UNKNOWN from that moment:
   no second sell of its trade goes out before the answer, its trade does not close, it is asked for like every unknown order, and a critical alert says so at once. *Known limit:* against another trade on the same contract it counts nothing
   before the answer.
   *Built by* M1-35 (T-FSM-367, T-FSM-369, scenario 115).
2. **What counts as more.**
   *Today* "more" and "fewer" are said without saying than what. *Wrong:* 20 is changed to 10, an old report of 20 comes in, then 15 is asked for. Measured against 20 this is fewer, and five contracts are
   counted by nobody. *New:* "more" is measured against the smallest quantity that may be in force at that moment, and for a buy also against the lowest limit. In doubt a change is an increase.
   *Built by* M1-35.
3. **After a start or a lost link, an exit waits for what the broker says. (The owner decides.)**
   *Today* (T-FSM-079) a new sell goes as soon as the connection stands. *Wrong:* you may have sold at the broker in between, or placed a sell there. The list of orders shows only what still rests; only the position shows what was sold. *New:* a new protective
   order waits for both. An exit waits for the list at most one answer time of the broker, 3 s at IBKR and 5 s at tastytrade (`venue.{venue}.ack_timeout_ms`, unchanged). Then it goes without the list, but never before the broker has named the position in answer to a question asked since the return; one that it sends unasked can be old.
   Until then it is held with a critical alert and without a limit of time, and cancels no sell of the engine. Your own Flatten goes at once after a confirmation; Flatten all asks once and names each position that waits so. The confirmation holds until the engine stops.
   A heartbeat that was only late starts none of this; a link that the broker itself had lost does, as between the IB Gateway and IBKR (T-FSM-368). **The price:** an exit can be some seconds late, against the rule that risk reduction is never held, and longer while the broker
   names no position. And an order of yours that rests at the broker unseen can still sell too much. *Built by* M1-35, with M1-102 for the held exit and M1-46, M1-77 and M1-80 for the Flatten.
4. **Every word about an order names its terms.**
   *Silent* (05 §1a): whether a venue reports the whole quantity or what is left, and whether an answer about an ended order names its terms. The engine relies on both. *New:* both are promises
   of every adapter, with a test in each and a look in the certification run. What the venue does not tell is left out. *Built by* each adapter: IBKR in M2, tastytrade in M5. The simulated
   broker does it already.

**Limits**

All readings about limits stand here together. Points 5 to 11 are built in M1-27 and M1-28, but for what a point says itself.

5. **How a size is worked out.** The loss of one unit is rounded up. An intent ends when the price moves by *more than* one tick; T-RSK-003 said "one tick", every other place "more than one".
6. **Equity between two summaries of the broker.** A loss of the same moment as the summary counts as after it. A result that nobody knows yet means that there is no equity and no entry. What was bought since the
   summary counts against the buying power, because the summary cannot know of it. The lowest equity since the last summary counts, also when a loss is corrected afterwards; only a summary with a later time raises it, and the buying power
   follows the same figure. It is kept beside the summary and has no record. So after a restart there is no equity and no new entry until the broker reports again.
7. **The capital of a Dry Run trade.**
   *Today* (30 §3) it is the equity of the account that the trade would have used, but nothing says which that is. *New:* the simulator holds one account for each linked broker account. A Dry Run trade goes to the one that stands for its broker account. So
   it never has more capital than that account, and no record gets a new field. *Built by* M1-43, which passes the account on. It matters from M2, when a broker account can be linked.
8. **The smallest capital that would have given one contract** is named for every entry that reads no plan. It is "—" when no capital gives a contract that may also be paid for, and when the owner's cap lies below it.
9. **Whose trades count. (The owner should know.)**
   *Silent* (30 §4) for open positions, quantity per contract and orders per second. *New:* all accounts of one environment together; live, paper and Dry Run each by itself, as for the daily loss. Of a contract
   counts what is held, what can still fill, and the new entry. Orders per second counts exits too, but never holds one back.
10. **Exactly at a limit an entry is allowed.** This is not new and not the stricter reading: the frozen table of 30 §4 says "≤" for the risk budget, the cost and the buying power, and "max" for the others. With 5 open positions allowed, the fifth
    goes and the sixth is refused. The daily loss is the exception, as before: there the limit itself refuses. The fat-finger band is measured from the middle of bid and ask; without both the entry is refused.
11. **An entry while a changed setting takes effect** is judged neither by the old value nor by the new one. It is refused with a code of its own, `SETTING_TAKES_EFFECT` (point 23). Until then the engine says `VENUE_NOT_READY`, which blames the broker.
    **The raise of a manual entry** is judged for the new total. More contracts and a higher limit each count by themselves. Its approval names the order and the new terms, holds for this change alone, and expires.
12. **A manual entry has a limit price. (The owner decides.)**
    *Today* REQ-UI-017 offers LMT and MKT in the ticket. *Wrong:* a market buy has no worst price, so three limits cannot be judged, and the engine already refuses it with `POSITION_COST_EXCEEDED`. *New:* the ticket offers no market order for an
    entry; exits keep it. *The other way:* it goes out as a limit at the ask plus a margin that the ticket states; the figure would be the owner's. *Built by* M1-45 and M1-80.

**Strategies and scanners**

13. **A new version of a scanner ends the live approval. (The owner decides.)**
    *Today* (16 §8) the approval names one version of a strategy. *Wrong:* its scanners find its entries, and they can be replaced without touching the approval. The strategy would then trade live by rules
    that no evidence covers. *New:* the approval also names the version of each scanner. When another one takes effect, it ends, and the strategy runs in Dry Run until it is approved again. The page names the approvals that will end
    before the owner confirms. **The price:** even a small change of a scanner stops live trading of these strategies until they are approved again. *Needed* in M3: the fields and the record of such an end are written by the task of M3 that builds
    the approval. M1-20 leaves the place for it in the preview.

28. **"Open trades at once" of a strategy is obeyed.**
    *Today* the setting (12 §4, `max_concurrent`) is saved and shown. *Silent:* no text says who judges it, and nothing does. *New:* the RiskAuthority judges it as a limit beside the others, because there every entry is counted in the same step in which it
    is approved. It counts for the strategy over all its versions, in the same environment and book as the other limits (point 9). A trade counts while it holds something or has an entry that can still fill; one that waits only for its fees does not. Manual
    trades do not count. A lower value closes nothing. The refusal has a code of its own, `STRATEGY_TRADES_FULL` (point 23). *Built by* M1-113, a new task, before the first automated trade.
29. **"Cancel if not filled in" of a strategy is obeyed.**
    *Today* 13 §5a says it in one sentence (12 §4, `order_timeout_s`). *Wrong:* no transition of 08 does it, so an entry would work until the end of the day and could fill long after its signal. *New:* when the time has passed, what is still open of an
    automated entry is cancelled (T-FSM-371). What has filled stays and is protected. The time runs from the record `OrderSubmitted`, and for an order that was only created when the engine stopped, from its creation. So a restart neither forgets it nor
    starts it anew. A clock of the computer that is set back does not make it longer while the app runs, because a second clock that is never set back counts too (05 §3). *Known limit:* one that is set back while the app is closed, but not before the record,
    makes it longer by that much. The value is that of the strategy version with which the trade began; when it cannot be read, the time counts as over. After a start the cancel waits until the account may send, and an order whose fate is unknown is asked for first. A manual entry
    has no such time. No event gets a new field. *Built by* M1-113 (scenario 117).

**The stop ladder**

14. **A rung has a number.**
    *Today* the setting `ladder.reprices` allows 0 to 10, REQ-PRT-011 says three times, and 08 names four rungs. *New:* the setting is obeyed, and a rung is named by its number. The page and the records say RUNG3 for
    the third reprice and every later one, so older records stay readable. The default stays three. *Built by* M1-31.
15. **Two smaller places.** "The position is seen" was defined nowhere and nothing needs it, so the words and `LADDER_TO_MKT:POSITION_NOT_SEEN` go: what is held is what the ledger says. And a step whose record could not be stored in time is decided again
    at once when a record can be stored, with at most one new order for one event. While none can be stored, the exit is held. *Built by* M1-31.

Points 24 to 30 came later, so their numbers stand out of order.

24. **A refused exit that still has room.** This changes P25 of ADR-0041.
    *Today* (T-FSM-308, T-FSM-279) an exit that the engine's last check refused waits one `ladder.round_pause_ms`. *Wrong:* 11 are asked and there is room for 10, and the 10 wait too. *New:* after a refusal for the sell bound, or because the contract is set apart (`SELL_OVERLAP`, for example
    when you place a sell at the broker at that moment), the exit has one try without a pause, for the room of that moment. It comes at once when there is room (T-FSM-370), otherwise as soon as there is room and the contract is no longer set apart. The next refusal waits
    for the pause, because a bound that goes up and down could otherwise turn without an end; only a released order gives a new try. *Wrong* too: no row ended the setting apart while an exit runs, so such an exit stayed held until the close (T-FSM-159). Refusals for other
    reasons and protective sells keep their rules.
    The text of `SELL_WOULD_EXCEED_LONG`, which is written into 05 §5 with P22, says "What Intellect sells by itself goes out as soon as there is room." After a second refusal that is not true. It becomes: "What Intellect sells by itself is tried again when
    there is room; after a refusal that can take a short pause." *Built by* M1-102 when this record is frozen before P22 merges, otherwise by M1-90. The same task changes the text.
25. **A lost sell can hold an exit although you settled it. (The owner should know.)**
    You record that a lost sell never arrived. The watch over it still ends only by the broker's word or with the contract (T-FSM-162, 168, 169, 282). Until then the exit can stay held, because a second sell could sell twice. A sale of yours at the
    broker that is assigned to no trade can hold it in the same way. No rule changes. *New is only what you read:* the page and the alert say what frees the exit. *Built by* M1-55 (alert) and M1-77 (page).
26. **A broker's position below the ledger goes on limiting.**
    *Today* (13 §1, REQ-PRT-017) such a position limits only until the next execution. *Wrong:* the ledger says 11, the broker names 10, and 10 are sold. The position is now older than the last execution, the ledger says 1, and the engine may sell 1
    more. If the broker was right, the account is then short by 1. *New,* for every sell: the position goes on limiting until a newer answer. Nobody can be sure which executions a position contains, because the clocks differ and IBKR gives it no time of its
    own. So only an answer that was asked for after the report of the last execution ends the limit; it begins with such an answer, or with a position that the broker sent unasked and that came after that report. In doubt a sale counts as not contained and is taken off, and a buy counts as contained and is not added. A lost link does not end the limit. The next
    position is asked for at once. **The price:** the last contracts can wait although the broker was wrong, for as long as no newer answer comes; the critical alert names both figures. *Known limits:* a sale and a buy that are missing at once can hide each
    other. After a restart the limit is gone, which is safe only with point 3. *Built by* M1-35, before the first order at a broker. In M1 the simulator's positions always agree with the ledger.

**The start and the files**

16. **The lock file is taken away while the app runs.**
    *Today* (21 §3) nothing looks. *Wrong:* a second Intellect could start on the same data. *New:* the watch that looks into this folder anyway compares the file with the one that is held. When it is
    another one or none: no new exposure until the next start, and a critical alert. Exits go on. *Built by* M1-48.
17. **A damaged log of the database. (The owner decides.)**
    *Today* (10 §4) the start checks the database, not its log. The log holds the newest records. *Wrong:* SQLite reads a damaged log up to the damage and drops the rest without an error. In a trial 60 of 120
    stored records were gone, and the next write overwrote them. *New:* the start compares what the log holds with what SQLite reads. When the log holds more, it is put aside as a file of its own, the start goes on, and a critical
    alert says that records may be missing. The comparison with the broker finds missing orders and positions, but not a missing kill switch, halt or lowered limit. So the platform is HALTED from the start on, by the cause `database_integrity` that exists
    already: stops and exits run, and new trades wait for the owner's Resume. Because no trade can follow by itself, the start goes on also when the file cannot be put aside; the record and the halt come then too. *The other way:* new trades again by themselves after the comparison.
    A refusal would be wrong: a power cut can leave the same picture with nothing lost, and stops need a running app. Such a false warning costs one Resume. *What it cannot find:* damage to the mark of the very last commit looks like the end of the log. *Built by* M1-112, a new task, before the exit of M1.
18. **A log without its database.** *Today* (T-FSM-364) only a copy in `backups/` shows that there was a database. *Wrong:* without one, SQLite deletes the log and begins anew.
    *New:* a missing or empty database beside a log that holds something is refused, and the screen names the log. *Built by* M1-98.
19. **The rows of the definitions in an update.** *Today* 08 stops the update at any difference in the tables, and 10 §3b corrects a wrong row of `definitions`. *New:* that correction runs first. The screen gives the advice to free disk space only when
    the disk was the cause. *Built by* M1-50.
20. **When a Restart does not get the lock,** the new process cannot know whether the old one hangs or the owner opened another by hand. One text now says what to do in both cases. *Built by* M1-98.

**The Studio, the page and the sign-in**

21. **The Studio.** The activation decides whether the data provider has room; Validate says the same in advance, with the same code. A name has a letter or a digit and at most 80 characters. The limits on conditions hold for a draft, never for what
    runs. A scanner draft that would move a strategy to another instrument is refused at Validate too. Three mistakes come alone with their own code, all others together. A stored body that a build
    cannot read is set aside and shown, never guessed. *Built by* M1-18 and M1-19.
22. **The page.** What the host and the page do around the heartbeat is written down as built (19 §5, M1-98). A question that a page asks by itself is no activity and does not keep the app unlocked (21 §5, built for the market; M1-70 for the rest). A Quit
    that waits for the check of the data is carried in one new field, `quit_waits` of `system.status`; the start page shows it (M1-108).
27. **What the page of the sample day could not know.** A locked page could not tell that a session is loaded, so it could not show "Leave", as 33 §5 asks. `system.status` gets `session`, with the session and its kind. The topic `player` gets
    `over`, true from the last message of the day on. Two things are written down as built: a start that fails rejects every call with `{"start_failed": reason}`, and `not_loaded` also ends with a LOAD that is refused. The starting capital gets an upper bound of 1,000,000,000 USD, so that no money of a run leaves the range that can be stored (19 §4). A copy of the owner's ACTIVE strategies brings the PAUSED scanners along that these name, because 12 lets a strategy name them. They stay paused and give no signal. *Built by* M1-42; the page by M1-72.
30. **A password store that does not say whether it stored something.** *Today* `SECRET_STORE_UNAVAILABLE` knows three causes: locked, none, refused. *Wrong:* on Linux a slow store can keep a new password or a new recovery code and still report an error. "It is locked" is then not true, and an owner who throws the new paper away
    may hold only the one that no longer counts. *New:* the engine reads the item back. While that does not show the new state, the old one and the new one both count, each as a whole with its password, its recovery code and its TOTP (21 §5). It ends when the item shows the newest state, when a
    later change is stored, or when the app starts again; then what is stored counts. At most three states count, and no entry waits for the store. An item that still shows the old state ends nothing, because the write can still arrive. **The price:** an old password that somebody knows opens the app that much longer, and they can also change the sign-in in that time. A read without an answer changes nothing; after an update macOS asks the
    owner on the screen, and gives no answer until they have answered. The code gets two more pairs. A write: "it did not answer, so nobody knows yet whether the change was stored", "Keep the old and the new sign-in at hand". A read, and `owner.create`, which has no old sign-in: "it does not answer",
    "Answer the question of your computer if there is one, or wait a moment". *Built by* M1-65; the pairs are added to 05 §5 after the freeze.
23. **Four reason codes.** Each task writes its entry into 05 §5 with its refusal path. `SESSION_NOT_LOADED` is the reason in `not_loaded` when no other code fits. Its text is true in all its cases: no data to copy or read, a data file that needs
    this build's form first, no folder for the run, or any other cause that keeps the run from beginning.

| `code` | `category` | `text` (template) | `evidence_schema` | Task |
|---|---|---|---|---|
| `SETTING_TAKES_EFFECT` | `CONFIG` | "A changed setting is taking effect at this moment, so this entry was not judged and nothing was sent. Try again" | `{venue: text}` | M1-28 |
| `STRATEGY_TRADES_FULL`, right after `RISK_MAX_POSITIONS` | `RISK` | "As many trades of this strategy as you allow at once are open or wait for their entry to fill: {open}, and {limit} is the most. It opens no new one until one of them has ended. Stops and exits go on. This is the rule working. Nothing to do" | `{strategy: StrategyId, open: integer, limit: integer}` | M1-113 |
| `INSTANCE_LOCK_LOST` | `SYSTEM` | "The file that keeps a second Intellect away from your data was removed. No new trade is taken, and exits go on. Close any other Intellect window, then quit this one and open it again" | `{file: text}` | M1-48 |
| `SESSION_NOT_LOADED` | `MODE` | "The session was not loaded, because {problem}. The attempt changed none of your trades, and Intellect is in its normal start. Load the session again. If the same reason comes back, it has to be put right first" | `{session: text, problem: text}` | M1-42 |

**Places left open for work that still runs**

- **P19 (M1-28):** its last readings about the budget and the limits go into the part "Limits", points 6 and 9.
- **P22 (M1-31, M1-102):** points 24 and 25 come from it. What its last review brings goes there too.

## The changed words

| File | Place | Point |
|---|---|---|
| `CLAUDE.md` | §5, rule 4, in the words of the head; only with the owner's freeze | 3 |
| 00 | The paragraph "Proposed, and not frozen" | — |
| 01 | REQ-SAF-004, REQ-PRT-014; REQ-PRT-017; REQ-PRT-011; REQ-UI-017; REQ-RSH-006 | 3; 26; 14; 12; 13 |
| 09 | §6, "Protection while RECONCILING" | 26 |
| 04 | §6, steps 1, 2 and 4, "Halted before step 3 is done" | 3, 17 |
| 05 | §1a, a new paragraph; §3, `mono_ns`; §5, the reserved names; one sentence in the text of `SELL_WOULD_EXCEED_LONG`, whose entry comes with P22; a fourth and a fifth pair of `SECRET_STORE_UNAVAILABLE`, whose entry changes after the freeze | 4; 29; 23, 28; 24; 30 |
| 08 | §Order: T-FSM-039, 367, 369, the table of events, "What counts as more"; T-FSM-371, "The time of an entry" | 1, 2; 29 |
| 08 | §Protection, T-FSM-045 and 159; §Venue connection, T-FSM-079, 084, 368, "The first list after a start or a reconnect" | 3, 24; 3 |
| 08 | §Stop ladder: T-FSM-068, 069, 277, 280, 281, 301, 308, 370; "A rung has a number"; "The one try" | 3, 14, 15, 24, 26 |
| 08 | §Platform mode, T-FSM-230, 326; §Update by hand, T-FSM-330, 364 and three paragraphs | 17, 20; 18, 19 |
| 10 | §2; §3; §3b; §4, "A damaged log" | 1, 13, 17; 1, 13; 19, 21; 17 |
| 12 | §4; §9.1; §9.5; §9.10 | 28, 29; 13, 21; 21; 21 |
| 13 | §1; §2; §5; §5a; §5c | 1, 3, 26; 3; 3, 14, 15, 24, 25, 26; 29; 3 |
| 16 | §7; §8 | 3, 16, 17; 13 |
| 17 | §3: `engine.instance_lock_lost`, `journal.log_set_aside`, `order.late_fill_after_resolution`, `position.exit_not_closed`, `protection.gap` | 16; 17; 1; 24, 25, 26; 26 |
| 18 | The sentence below the settings of the ladder; the open figure `ladder.round_pause_ms`, its use | 14; 24 |
| 19 | §1; §2, `system.status`; §3; §4; §5 | 27; 27; 23, 28, 30; 3, 13, 14, 22, 23, 27; 22, 27 |
| 20 | `database_integrity`, where it is evaluated from | 17 |
| 21 | §2; §3; §5 | 30; 16; 22, 30 |
| 25 | §7 | 17, 18, 20 |
| 26 | T-CONF-008; scenarios 115, 116 and 117; §3b; scenario 90; scenario 104 | 4; 1, 3, 16, 17, 18, 26, 28, 29; 24; 30 |
| 28 | The page rules, a new row for Positions and Manual; F4 | 3; 12 |
| 30 | §3; §4; §5; §6; T-RSK-003 | 5 to 8; 6, 9 to 11, 28; 1, 2, 11; 12, 28; 5 |
| 31 | §5a | 4 |
| 33 | §5, points 1 and 3 | 23, 27 |
| M1 list | M1-18, 19, 20, 27, 28, 31, 35, 42, 43, 45, 46, 48, 50, 55, 65, 70, 72, 77, 80, 90, 98, 102, 108; M1-112 and 113, new; the packages P42 and P51; rule 3 of §4; §9 | The task stands at each point |
| M1 list | M1-34 names the setting that it reads, `lane.{lane}.hold_to_cash_settlement` | No rule changes (13 §5d) |
| M1 list | M1-30, 49 and 91 share T-FSM-258 anew; the package P33; the rounds 8 and 9; §7 | "Consequences" |

## Considered and not taken

- **A refusal to start with a damaged log** (point 17). No stop would run, and mostly nothing is lost.
- **To start with the kill switch on after a damaged log** (point 17). HALTED does the same and names its cause.
- **To make the lock file again** (point 16). A second Intellect may hold the new one already.
- **An exit at once after a start or a reconnect** (point 3, answer B). When you sold there yourself, you can end short, and that loss has no limit.
- **An exit that waits for the list however long it takes** (point 3, answer C). A list that never comes would hold it without an end.
- **A field for the account in a Dry Run trade** (point 7). One simulated account for each broker account says the same without it.
- **A state for each rung up to ten** (point 14). The page needs the number of the step, not eleven names.

## Consequences

- **Built already, in the working copies, as readings:** points 5, 6 and 8 to 11 but for the new code (P19), 18 and 20 (P13), and the part of 21 that belongs to M1-18 (P17). Points 14 and 15 are being built (P22). When the freeze changes
  one of them, that copy changes too.
- **Still to be built:** the task stands at each point.
- **What has to be merged together:** `SESSION_NOT_LOADED` before M1-42 and M1-72 go into `main`.
- **The order of the work:** package P51 has a third task, M1-113, and waits for no more packages than before. Package P42 now waits for P38, because M1-112 needs the start and the alerts. A script followed the needs of all packages: no circle arises, and every package still stands in a later round than what it needs.
- **A protective sell that was withdrawn before it left (T-FSM-258).** Its row says that it is decided again at once. It stood only under M1-91, which waits for a figure of the spike. But without it a position can stay without its sell after the Resume that M1-49
  builds. So M1-30 builds the part "at once", which needs no figure, M1-91 keeps the slow pace, and M1-49 comes after M1-30. No rule changes. Package P33 now waits for P30, and P30 changes its round with P29. The longest chain is no longer than before.
- **Not decided here:**
  - *When the watch over an order ends that never got an id from the venue* (T-FSM-162). It waits for what the brokers show in M1b.
  - *A new sell while the broker's own link is lost and the connection to Intellect stands.* It is tried as today, becomes UNKNOWN, and holds the exit until the return shows what became of it. That is safe but slow. M1b should show what IBKR does.

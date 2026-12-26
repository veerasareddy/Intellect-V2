# ADR-0055 — What the session player, the link to the page and the ids of an order found

**Status:** Accepted. **The owner renewed the freeze with this record on 2026-12-25** (decision D-76).

**What changes for you:**

- **The sample day** plays at its own pace, can be paused, or goes on moment by moment. When it cannot be loaded, the app says why. To load another day you leave the first one.
- **When a Restart does not work,** because the old Intellect still runs, a screen says so, that your stops may not be running, and how to end the old one.
- **Two settings belong together:** after how many seconds a price feed counts as late, and after how many as lost. Lost before late is refused, and the message names both.
- **When a setting is not saved because the app was busy,** the message says that, and no longer that your value was wrong. On Linux the text says which systems the app can run on.
- **Later, with a real broker,** it can happen that nobody knows whether a sell of yours still works, because the broker does not answer. Then the app places no second sell
  beside it, because both could fill. For that time your position can be without a stop. The app tells you so at once, as critical. Then look at your orders in the broker's own app.
- **When the app asks and the broker answers that an order has ended,** the app accepts it. By the rules until now it could miss one, and the contract stayed blocked for new trades.
- Nothing else changes for you: no risk limit, no default, no new page.

**Changes the wording of no requirement.** None is added or retired.
**Amends:** 05 §1a and the reserved names of §5, 08 §Order (T-FSM-037, T-FSM-038, T-FSM-039, T-FSM-232; T-FSM-366, new; "What the venue shows", "An unsettled change", "Native identities")
and T-FSM-102, 10 §3, 17 §3 (`order.unknown`), 18 (the entry format), 19 §3, §4 and §5, 21 §4 and T-SEC-002, 25 (its head), §1 and §7, 26 (T-CONF-008, scenario 107, scenario 114, new, and T-CFG-003), 31 §5a, 33 (the
first table), §4 and §5, and in the M1 list eight tasks and the proof of §9.
**Keeps unchanged:** every risk rule, every setting and its default, every event and its fields, every table with its columns, and every state of 08. One transition is new and three have an
exception more (point 17). T-FSM-102 only names the place of its rule. One reason code is new (point 16). No crate is added.

## The problem

Four parts of the engine were built or planned in detail: the orders with an unknown fate, the tables made from the journal, the settings, and the
session player with the start of a second process. Their reports and reviews name places where the text is silent or where two places disagree. The
heartbeat of ADR-0053 also left an old number in two places.

## The decision

**The ids of an order at the broker**

These four points, and point 17, matter only where the broker gives an order a new id with a change. By the documents of both brokers that does not happen for a change that the engine sends:
IBKR keeps the id, and at tastytrade the engine cancels and places anew (31, not tested yet).

**Until M1-35 the code follows ADR-0053 here.** M1-23 is finished on the words of that record. Points 1, 2, 4 and 17 are built by M1-35. The case cannot
come up in between: in M1 only the simulated broker takes orders of the engine, and it keeps the id of an order. M1-35 is done before the engine sends its first order to a real broker, because
IBKR paper (M2) begins only when M1 is done.

1. **Which end is the end of the order.**
   *Today* (08 "Native identities", ADR-0053): the answer to the question ends the order when it shows "the newest id that the engine knows" as ended, and the end of an older id ends
   nothing. *Wrong:* after a change that was refused, the newest known id can be that of the refused change. The older id is the order then. Its end would end nothing, and
   the engine would ask without end. The engine can also learn an old id last. *New:* the engine keeps for each id whether it can still work. An id cannot when it
   has ended, when a confirmed change has put a new one in its place, or when it belongs to a refused change. The order has ended when none of its ids can work and none can be missing;
   in every other case it is asked for. An end without an id counts only while the order has no more than one. Once a change has left there is one condition more: the end has to name the id that the
   broker last confirmed or showed working. An end without an id, or with an id never heard of before, can be that of a change that was refused or of an older id, and then the order would count as
   ended while it works. *Built by* M1-35.
2. **A change that was confirmed without its new id.**
   *Today* the text does not say it, and by the letter the end of the old id ends the order. *Wrong:* where a change gives a new id, the order works on under an id that the engine does not
   know. *New:* there the order is asked for, until the broker names the new id. Where an order keeps its id, the end of that id ends it, also after a change. This is
   narrower than the first wording of the point, which let the old id end the order everywhere. The sign that an order keeps its id is `lookup` = `BY_NATIVE_ID`, and an adapter gets a
   field of its own for it only when one needs it. *Built by* M1-35.
3. **An adapter answers for the whole order.**
   *Today* (05 §1a) nothing says which id an answer speaks of. "The newest id at the broker" would not do: after a refused change it is the id of that change, and
   it has ended while the order works. *New:* an answer shows the order working when one of its ids works, and ended only when none does. It never names the id of a refused
   change. Its two quantities, the filled and the total one, are those of the whole order, or it names none. When the adapter cannot tell, it gives no answer. *Built by* each adapter: IBKR in
   M2, and tastytrade in M5, where the ids change. The simulated broker has one id for each order.
4. **An end raises no quantity, and an old id is no cover.**
   *Today* (08 "What the venue shows") any report with more contracts raises the count at once. *Wrong:* a sell of 8 became one of 5. The late end of the old id names 8, the count goes back to
   8, and no later report brings it down. The sell then counts for more than is held. *New:* the terms that an end names raise nothing, because nothing fills under an
   id that has ended. More contracts filled than the ledger has count as before. As cover only what the broker showed for an id that can still work counts, and when it showed two such ids, the
   smaller one. *Built by* M1-35. One test of M1-23 expects the opposite today and changes with it.

**The tables**

5. **What the table of the reservations counts.**
   *Today* (10 §3) the text gives the table and does not say how its quantity follows from the records. *Wrong:* the code takes it from the newest record. When the broker has shown more
   contracts before, an acknowledgement or a fill after that names less, and the table shows less than the account counts. *New:* the table takes the largest quantity named since the last record that
   settled it. A change that was refused counts no more. When an end was wrong, the order counts again as 08 says (T-FSM-255, T-FSM-312, T-FSM-362), also with the quantity from before a smaller
   total that had ended it. No record gets a new field: the account counts from the same records alone, and `OrderUnknown` has named the larger quantity in its `counted_qty`. *Built by* M1-38: its
   package P49 is held until this record is frozen, and its developer builds the rule there before it is merged.
   - Both sequences of the review come out right, worked through by hand and not yet in code. A sell of 5 that the broker showed with 8 is acknowledged with 5: 8 stands, as in the account. The same sell fills 3 and ends, a
     correction makes them 2, and 2 more fill: 8 less 4 are 4, as in the account.
   - A third one, from the same reviewer: an order of 10 is changed to 8, 8 fill and it has ended (T-FSM-361), and one more fills. It comes back with 10 (T-FSM-312): 10 less 9 is 1, as in the account.
     The code of P49 shows 0 today. While the order has ended the table counts nothing, also no open change.
   - One difference is known and stays. A change that is withdrawn before it leaves has no record (10 §2). Until the answer about the order is stored, the table counts that change too, and shows
     more than the account.
   - The comment of `native_host_ids` in 10 §3 named the newest id as the key of a lookup. It follows 05 §1a now: the newest that can still work. P49 takes the same words into its migration.
   - Only a page would read this table. The engine rebuilds its risk from the journal (30 §5), and the amounts of money were never different.

**The app and its page**

6. **The heartbeat has a form.**
   *Today* 19 §5 and 21 §4 speak of three transport calls, and ADR-0053 made a fourth, without the form of the message or the place where it arrives. *New:* four calls. The message is
   `{ "v": 1, "kind": "heartbeat", "ts_ns": … }`, one for each page every 2 seconds, on the channel of its oldest subscription. Only the call `heartbeat` answers it. What a silent
   page asks is still answered; only what the host sends by itself stops. A locked page may send the call. *Built by* M1-98.
7. **The version is answered while the data is checked.**
   *Today* 19 §1 serves `system.version` always, and 19 §4 refuses everything but `system.status` until the check has ended. *Wrong:* the page asks for the version first, so it would show a
   fault during an update. *New:* `system.version` is answered from the lock on. That `owner` is absent until then stands in 19 §4 already; only the type of the contract makes it mandatory, and that
   changes. *Built by* M1-98.
8. **A sixth screen without an engine.**
   *Today* 25 §7 lists five cases. The one of T-FSM-326 is not among them: after a Restart the old process still runs. *New:* it is the sixth, with the same words about stops and open
   positions as the case of a process that does not answer. *Built by* M1-98; M1-108 gives it the look of the others.
9. **What a Linux system must have.**
   *Today* 25 says that there is nothing else to install. *Wrong* for the `.AppImage`: on a plain Ubuntu it did not start without `libegl1`, `libgles2` and
   `glycin-loaders`, and it needs glibc 2.43 or newer. *New:* 25 §1 says so. *Found by* M1-67; there is nothing to build. Older systems would need an older build machine, which is a question for the
   tasks of the release.

**The session player**

10. **Why a session was not loaded.**
    *Today* 33 §5 wants the app to say it, and no field holds it. *New:* `not_loaded` in the topic `player`, a reason with its evidence, until the next LOAD or the next start. It also says it when
    the owner's data cannot be copied or read, or needs a migration first. *Built by* M1-42, shown by M1-72.
11. **No LOAD while a session is loaded.**
    *Today* 19 §4 lets `player.control` work as always, so a LOAD would jump from one session into another. *Wrong:* the process of a played session has not read the owner's
    accounts, so it cannot judge whether they are flat. *New:* the LOAD is refused with `SESSION_LOADED`. *Built by* M1-42.
12. **PLAY and STEP.**
    *Today* 33 speaks of a "chosen speed", and no command has a field for one. What a step is stands nowhere. *New:* PLAY runs at the pace of a real clock. STEP gives every message of the next recorded
    moment, and the clock stands again. There is no other speed. *Built by* M1-42.
13. **How the owner's data is read for a run, and what is kept of the run.**
    *Today* 33 §5 says that the owner's `intellect.db` is only read, once. *Silent:* opening it would write beside it, and a normal start writes into it. *New:* under the lock the file is
    copied, only the copy is opened, and it is removed before the run begins. `run.json` beside the scratch database holds the session with its checksum, the starting capital, what runs, the seed
    and the build. The lines of a run in the owner's log carry its mark. *Built by* M1-42; M1-60 takes what a result needs from `run.json` before the folder goes.
14. **A locked app and the player.** It serves `player.control` for LEAVE only, and only while a session is played. 19 §1 says so since ADR-0053, and 33 §5 point 4 has the
    "Leave" of the locked page. No word changes. *Built by* M1-42.

**Settings**

15. **Two settings that depend on each other.**
    *Today* 08 T-FSM-102 says "cross-field" and names no rule, and 18 has none. So `market.feed_down_s` can be set below `market.feed_stale_s`, and a feed would be lost before it is late. *New:* a
    draft, a rollback or an import that would leave it so is refused with `CONFIG_VALIDATION_FAILED`. It names `market.feed_down_s`, and the sentence names both, because the
    owner may have changed the other one. *Built by* M1-54. Until then a feed counts as lost at the later of the two times.
16. **A change that is not saved because the journal writer is busy.**
    *Today* no reason code says it, so the code uses `CONFIG_VALIDATION_FAILED`. *Wrong:* the text of that code tells the owner to correct values, and the values are right. *New:* the name
    `JOURNAL_BUSY`, reserved in 05 §5 and 19 §3. A new code is better than the old one, because the owner can do the one thing that helps only when the message names the true cause. This is
    not a full disk, which stops the engine: the writer has too much waiting and takes nothing more at that moment. *Built by* M1-54, with this entry:

    | `code` | `category` | `text` (template) | `evidence_schema` |
    |---|---|---|---|
    | `JOURNAL_BUSY` | `SYSTEM` | "This was not saved, because Intellect had too much to store at that moment. Nothing was changed. Save it again" | `{operation: text}` |

**What a sell covers**

Points 1 to 4 were checked against two questions: can an order be taken as ended although it can still fill, and can more cover be shown than there is? The second gave these two points.

17. **A sell that may have ended is not cover for ever.**
    *Today* an id of a sell can end while it is not clear whether the order ended with it (point 1). The order is asked for. In REPLACE_PENDING and CANCEL_PENDING that has a time limit; in ACKED and
    PARTIAL it has none. *Wrong:* the sell counts as cover for as long as the broker does not answer, and the position may have no sell at all. *New:* the row T-FSM-366 gives it the limit of the
    other two, `venue.{venue}.ack_timeout_ms`. After it the order is UNKNOWN(`CHANGE_UNANSWERED`), with CRITICAL `order.unknown`: no cover, still able to fill, and nothing is placed beside it. The
    same holds for an end that names no id. A sell whose new id was confirmed or shown working is not touched by the end of the old one. After a restart only what the broker has shown since then
    counts, because the records do not say which id belonged to a refused change. After a change that was confirmed without its new id, no earlier id counts, because it was replaced by one that
    nobody has named. *Built by* M1-35, with scenario 114.
    - **A confirmation, a refusal or an older report that comes after such an end** says nothing about an order whose ids have all ended. T-FSM-037, T-FSM-038 and T-FSM-039 made it ACKED, and so cover. Now it is judged again
      whether an id is left. If none is, the order stays as it was and is asked for. It does not end by that either: a question costs little, and a second sell beside one that works costs
      much. The code of M1-23 takes a late refusal as a sign that the order goes on as it was, so M1-35 changes it.
    - **What the owner reads.** The texts of `CHANGE_REFUSED` and `CHANGE_UNANSWERED` say that the order still works as before. That is not true here, so neither is shown, and `CHANGE_UNANSWERED` is
      only the name of the cause of UNKNOWN. The owner reads the alert `order.unknown`. For a sell it says now that no second sell is placed, that the position can be without a stop, and to look at
      the broker (17 §3). That text is written with the alerts of the app (M1-55).
18. **While a change is open, a sell covers the smallest quantity.**
    *Today* 08 "An unsettled change" says that the order counts the larger quantity "in every sum". *Wrong* for the cover: when 8 become 5, only 5 are sure. This holds at every broker that
    changes an order in place, also when the id stays. *New:* as cover the order counts the smallest of the quantity in force, that of a change that has left and is not settled, and that
    which the broker last showed. For what can still fill the larger one stays. *Built by* M1-29, which counts so already.

## The changed words

| File | Place | Change |
|---|---|---|
| 05 | §1a, the row `native_host_ids`; a new paragraph after the numbers of the questions | Points 1; 3 |
| 05 | §5, the reserved names | Point 16 |
| 08 | §Order, T-FSM-366 (new); T-FSM-037, T-FSM-038, T-FSM-039, T-FSM-232 | Point 17 |
| 08 | §Order, "What the venue shows"; "An unsettled change" | Points 4, 18; 18 |
| 08 | §Order, "Native identities"; the new paragraph "Which end is the end of the order" | Points 1, 2, 4, 17 |
| 08 | §Config version, T-FSM-102 | Point 15 |
| 10 | §3, a new paragraph after the tables; the comment at `native_host_ids.seq` | Point 5 |
| 17 | §3, `order.unknown` | Point 17 |
| 18 | The entry format, a new paragraph | Point 15 |
| 19 | §3: `SESSION_LOADED`; `JOURNAL_BUSY` | Points 11; 16 |
| 19 | §4: `data_state`; "Rejected"; the session player | Points 7; 16; 10, 11 |
| 19 | §5: the transport calls and the heartbeat; the row `player` | Points 6; 10 |
| 21 | §4, "Allowlist"; T-SEC-002 | Point 6 |
| 25 | The head and §1; §7 | Points 9; 8 |
| 26 | Scenario 107; scenario 114 (new); T-CFG-003 | Points 10, 11; 1, 2, 4, 17; 15, 16 |
| 26, 31 | 26 §2a, T-CONF-008; 31 §5a, a new row | The duty under "Not decided here" |
| 33 | The first table, §4, §5 | Points 12; 10, 11, 13 |
| M1 list | M1-35; M1-29; M1-38; M1-98; M1-42; M1-60; M1-72; M1-54 | Points 1, 2, 4, 17; 18; 5; 6 to 8; 10 to 13; 13; 10; 15, 16 |
| M1 list | §9: the count of the rows of 08, the order machine, the scenarios | Point 17 |

## Considered and not taken

- **A field `counted_qty` in `OrderAcked` and in the records of a fill.** The records before them hold the number already (point 5). A new field would change three events for a table that only a page reads.
- **`CONFIG_VALIDATION_FAILED` for a busy writer.** Its text sends the owner to look for a mistake that is not there (point 16).
- **The end of an old id ends the order everywhere after a change without a new id.** It is simpler and wrong where a change gives a new id (point 2).
- **A speed for the player.** No screen asks for one, and a step reaches every moment.
- **No cover from the end of the id until the answer** (point 17). T-FSM-045 would then cancel a sell that may work, only because an answer is slow.

## Consequences

- **Built already:** point 18, in P15. P32 has the rule of ADR-0053 for points 1 and 2, and it stays so until M1-35; P49 has the table of point 5 with the older count, and is not merged before it
  has the new one; P23 refuses with the older code of point 16.
- **Still to be built:** the task stands at each point.
- **What has to be merged together:** the page has to know the message of point 6 before a host sends it, because today it would take it for a broken message of a topic. 19 §5 keeps the
  words "three transport calls" and their example, because a test of `api` reads them.
- **Not decided here:**
  - *The owner replaces an order of the engine in the broker's own app.* tastytrade is documented to give it a new id then. The engine has sent no change, so it would take the end of the old id for the
    end of the order while the new one works, and could place a sell beside it. It is decided with the tastytrade adapter, after a test has shown what the broker sends. That test is a duty now:
    31 §5a and 26, T-CONF-008. IBKR keeps its id.
  - On which build machine the release for Linux is made.

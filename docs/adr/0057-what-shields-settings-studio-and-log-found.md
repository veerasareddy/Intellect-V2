# ADR-0057 — What the shields, the settings, the Studio and the log found

**Status:** PROPOSED. Nothing in it holds before the owner renews the freeze. Its words stand in the specification with the mark "(ADR-0057)", so that they can be read in their place.

**What changes for you:**

- **An archive tells you the money.** Before you archive a scanner or a strategy, the page names the money at risk in its open trades, or says why it is not known (point 14).
- **A Restore of earlier settings brings your scanners and strategies back too,** and the page names what comes back and what stays out. A strategy that comes back, or whose scanner comes back, needs your live approval again (point 11).
- **An imported strategy that never ran here comes as a draft.** You check it, preview it and apply it like one that you made (point 11).
- **A signal that had to wait too long is not traded, and after a broker corrects a trade no new one starts on that account** until the broker has reported your money again. The Decision names the reason, and stops and exits go on (points 7 and 8).
- **The option chain shows the gap between bid and ask itself,** and no letter T, M or W. The letters come when you name their limits (point 31).
- **A kill switch, a takeover or a Flatten that you give while the app cannot store anything will outlive a restart;** today it is forgotten, and this is built before the first order at a real broker. A hand-back, a pause, an archive or the withdrawal of a live approval in such a time is still forgotten, and its answer says "not confirmed" (points 2, 9 and 30).
- **Limit: a trade that you managed yourself can be sold at once when you hand it back,** because the rules count from the first fill. The page will say so before you confirm (point 16).
- **Limit: until you name the time between two slow tries of a protective sell, there is no slow try,** and the page shows "—" with a critical alert. The stop is still watched, but not for a position that you manage yourself (point 1).
- **Limit: while your broker names fewer contracts than the app's books, contracts that you buy then have no target** until the broker's next answer, and an alert says so (point 34).
- **Limit: when the app starts and its emergency file contradicts the books, no stop is watched.** A critical alert tells you to watch your positions at the broker (point 3).

No limit of yours and no default has another value, and there is no new page.

**Two questions to you.** The frozen text stands until you answer. None of them holds up the freeze.

1. **An old price and the stop.** When there is no fresh price, a price from before your purchase, or from the day before, can start the hard stop today. Shall such an old price count? *Recommendation:* no. The price of it: until the first price of that session, no stop acts.
2. **A target far below what you paid.** Three settings let a target go down as far as 100 % below your entry, which is a sale at almost any price: `soft_stop_modify_pct`, `extension_loss_pct` and the own distance of the longest hold. Shall each get a lowest value that you name? *Recommendation:* yes, and the figures are yours.

**Changes the wording of no requirement.** None is added or retired.
**Changes what an order means:** point 34, because a buy no longer raises the bound of a sell while the position is below the ledger; and point 5, because a change of an entry that reduces exposure no longer waits for the comparison with the broker, once the broker has named the order. **Changes who decides:** no point. **Changes durability:** points 2, 3, 4, 28, 29 and 30. **No identity changes.**
**Amends:** 04 §4, the reserved names of 05 §5, 08 §Order ("Refused before send", "A change while the venue is away", new), §Protection (T-FSM-045, 260, 307), §Stop ladder ("The one try"), §Venue connection (the record of a missing list) and §Config version (T-FSM-106), 09 §3 and §6, 10 §2, §3, §3c, §4 and §7, 12 §5, §6, §9.5, §9.7 and §9.9, 13 §1, §3a, §4, §5, §5c and §5d,
16 §7, 17 §3 (`protection.gap`), 19 §3 and §4, 21 §5, 26 (scenarios 64, 83, 85, 115 and 116), 28 (three page rules), 30 §3, 33 §5, and in the M1 list the rows of M1-30, 35, 44 to 46, 49, 50, 54, 57, 58, 77, 79, 80 to 82 and 112.
**Keeps unchanged:** every setting with its default and its bounds, every state and every transition of 08 but for the words of the four named, every requirement, and every need, round and package of the M1 list. New are one column, one stored value for an order whose purpose nobody knows, one thread, two reason codes, four rows of what `emergency.log` admits and the wish in its first row, and these fields:
- in the records: the opening execution in the `TradePlanned` of a continued trade, in `OrderCreated` whether an exit went without the list of orders, and in the record of a change which way it goes;
- in the contract: `runs` and `problem` with its `path` in the Studio, `command_id` and `evidence` on its topic, `options` in its catalogue, `at_risk` and `at_risk_unknown` in the impact of an archive, `kind`, `comes_as`, `approvals_end` and `problem` in the check of the settings, and `before` in `decisions.list`.

No crate is added.

## The problem

The shields, the owner's exits, the settings with their rollback, the Studio, the session player, the password store, the first half of the trading core and the check of a damaged log were built or planned in detail. Their reports and reviews name places where the text is silent, where two places disagree, or where a frozen table lacks what a page or a rule needs.

## The decision

### A. Changes of frozen words, tables, events, fields and reason codes

**Protection and orders**

1. **The next try of a protective sell can have no time.**
   *Today* (19 §4) SLOW_RETRY carries the time of the next try, and the record `ProtectionChanged` and the contract require it. *Wrong:* until `protection.slow_retry_s` has a value there is no such time, so an engine that keeps to the form would have to invent one. *New:* the time is absent then, in the record, the contract and the alert, and the page shows "—". Nothing says that a try will come. The hard stop and the shields work on, and a newer desired version is still sent. *Built by* M1-30, which waits for this point; M1-91 brings the time. Not built.
2. **The kill switch goes into `emergency.log`.**
   *Today* (10 §2) the file admits exits and other steps with less exposure, and not the kill switch. *Wrong:* the owner presses it while the journal is dead. It counts at once, but the next start forgets it. *New:* engaging it is admitted, and a start or a Resume brings it into the journal. It is appended at once and goes along until an append with it was answered "yes". One whose record stood in the very commit that failed goes into the first append. A release is not admitted. The wish to cancel an UNKNOWN entry, of the owner or of the kill switch, is admitted too; without it that entry could go on after a restart and fill. *Built by* M1-49, before the first order at a real broker. Not built: until then it is lost at a restart after a failed journal.
3. **A record of `emergency.log` that contradicts the tables.**
   *Silent* (10 §2): what happens when a record of the file cannot be right, for example an order whose trade no table has and the file does not name. Point 28 closes the one way to it that is known. *New:* nothing of the file is committed and nothing is left out by itself. The file stays as it is. The engine answers, is HALTED with `journal_append_failures`, and names the record. **The price:** at a start no stop is judged then, because the state was never loaded, and the owner has to watch the positions at the broker. *Known limit:* the way out is not written (group C). *Built by* M1-49 and M1-50. Not built.
28. **A trade that only memory knows goes into the file with the order that needs it.**
    *Wrong:* the journal is dead, and a fill comes after the end of its trade. A trade that continues it opens (T-FSM-139), and its protective sell goes through `emergency.log`. The record of the new trade, `TradePlanned`, waits only in memory. After a restart the sell names a trade that no table has. The whole replay fails, the latch with it, and no stop of any position is judged. It is the same for T-FSM-313, and for a position that the owner bought at the broker meanwhile and sells in Intellect: its EXTERNAL trade is only in memory too (REQ-A-023).
    *New:* one more record is admitted: the `TradePlanned` of such a trade, only in the append of the sell, the buy or the owner's word (point 30) that needs it, and before it. When that trade continues one that no table has either, that one goes first. It adds no exposure, because the contracts are held already. After the restart the import opens no second EXTERNAL one. It takes what the broker holds, plus what the sells of that trade have filled.
    *Which trade gets the fill.* There were three answers: this trade, the newest of the chain (09 §3), and in the code the first of the chain that has not ended. The end of the earlier trade can be in memory only. Then the fill would go to that one, and contracts that the owner has taken over would be sold. *New:* the record of a continued trade also names the execution that opened it. A fill of an order of an earlier trade goes to the last trade of the chain whose opening execution is not later than it. *Code that follows:* `shares` in `trading/account/ledger.rs`, and `trading/account/trade/replay.rs`, which takes every EXTERNAL trade for delivered shares today. *Built by* M1-35.
    *Every other row was gone through.* The wish to cancel an entry was missing in the first row and is added (point 2). A cancel, a change and the owner's cancel with its policy name an order, whose record is durable or stands earlier in the file. A refusal of an unknown order changes no row. The latch, the kill switch and the mark name nothing. *Built by* M1-49; the EXTERNAL trade with M1-35, before the first order at a real broker, because in the simulator nobody buys from outside. Not built.
29. **The latch and a cut file.** *Wrong:* when the append of the latch fails and a later one does not, a sell stands in the file and the latch does not. *New:* every append begins with the latch until one was answered "yes". *Wrong too:* a file with damage in the middle is laid out anew, and the whole records behind the damage are gone. *New:* it is put aside first, like a damaged log of the database, and the alert names it. *Built by* M1-49. Not built.
30. **The owner's word goes into the file.**
    *Wrong:* while the journal is dead, a takeover and a flatten wait only in memory. A restart forgets them, and Intellect sells what the owner has taken over, or stops selling what the owner wanted sold. *New:* two more records are admitted: the takeover (USER_MANAGED), and the beginning and the end of a flatten. Both mean fewer sales by the engine or less exposure. A hand-back is not admitted.
    *Why the end too:* a flatten sells everything, the entry fills again, and the app starts anew. Without a record of the end the flatten comes to life and sells what was bought since. That holds also for a flatten that was durable before the failure.
    *When the trade is known only through point 28,* its `TradePlanned` goes first. The tables have no allocation for it yet, and today the record of a flatten fails on that; so the first of these records makes it. The replay takes from them the owner's word only and no quantity, because the fills behind the quantity can be missing in the tables. A takeover after a flatten ends it, by their order in the file; the owner's cancel of a sell that the engine placed is such a takeover. A start that finds a takeover raises its alert again, because that was in memory only.
    *When it is written:* at once, also when no order follows, and again as in point 2, also from the commit that failed.
    *No end on missing fills.* Right after a start the ledger can be empty only because fills are missing. A flatten would then end, and what comes would get a target instead of being sold. So before the order sync and the execution history have answered and the position asked for since then agrees, no end of a flatten, no end of a trade and no sell above the long is judged from an empty ledger.
    *Known limits:* a hand-back in that time is forgotten by a restart, and its answer says "not confirmed". When the end of a flatten could not be stored at all and the entry has filled since, the flatten is taken up again. *Built by* M1-49, and by M1-50 for the start; before the first order at a real broker. Not built.
4. **A damaged log: one more case, and three details.**
   The rule of ADR-0056 (point 17, 10 §4) stays: every piece of the log behind the place where SQLite stops halts the start. *New:*
   - A log whose head is that of the round before counts as damaged too, because the disk can lose the write of a new head.
   - The writer empties the log when it opens the file. Without that the next start would halt again for the same damage.
   - The name of the file put aside carries the time of its last write, in UTC, so that the next start knows it again. A log that cannot be read at all is a failed start with `database_integrity`.

   *Known limit, as before:* a kill in the middle of a commit can halt a start with nothing lost, and then costs the owner one Resume. *Built by* M1-112, which has the emptying and the name already.
5. **A change of an entry that reduces exposure does not wait for the broker's comparison.**
   *Today* 16 §7 allows it in every state, and the code asks for every change whether the account agrees with the broker. *New:* fewer contracts, a lower buy limit, a lower net debit or a higher net credit is allowed also while the account does not agree with the broker or nobody has asked yet. More contracts, a higher buy limit, a higher net debit or a lower net credit, each by itself, waits for that. "More" and "fewer" are measured as in 08 "What counts as more". After a start or a return of the link the broker must have named this order first. An order that is UNKNOWN, or whose earlier change is unsettled, takes no change at all (08). *Built by* M1-45, which lets the owner change an entry; the record of a change then says which way it goes. Not built: the code is stricter today.
6. **A trade that sold more than it held.**
   *Silent:* two trades hold one contract, and a sell of one of them that was reported as cancelled fills after all, beside its exit. *New:* what that trade sold beyond what it held is a sale that no trade owns, and the owner is asked which trade was sold (REQ-PRT-017). Until the answer the exit of the other trade is HELD with its alert. *Built by* M1-35, and M1-77 shows the question. Until then it is HELD without the question.
32. **An order with our mark and no record.** ADR-0011 §6 says "import it", 13 §1 says "it is ours, and an exit cancels it". *New:* both hold, in this order. It is imported with `TradePlanned` (EXTERNAL, UNRESOLVED), `OrderCreated` and `OrderAcked`, CRITICAL names it, and the contract is set apart. After that a sell is cancelled only by an exit or by the excess rule. A buy blocks the contract, and the owner cancels it. The stored purpose of an order gets one more value, for one that nobody knows. *Built by* M1-35 with a migration. Not built.
33. **Where a missing list is recorded.** *Today* (08, ADR-0056) an exit can go without the list of orders, and "the record of the order says so", but no field does. *New:* `OrderCreated` gets one field, yes or no, in a second version of its payload. The first version stays readable. Absent means "nobody recorded it", not "no". *Built by* M1-35. Not built.
34. **A bought contract is never added to a position below the ledger.** *Today* (13 §1, ADR-0056) a buy is added when the venue's own time puts it later than the second of the answer. *Wrong:* that compares the venue's clock with ours. When ours is slow, a buy is added that the answer holds already, and more is sold than is held. *New:* it is never added. The next answer, which is asked for after each execution, brings it. **The price:** until then the new contracts have no target, an exit sells only what the bound allows, and the alert says so. *Built by* M1-35. Not built.

**The way of a signal, and the account**

7. **A proposal does not wait without an end.**
   *Silent:* the time of an intent begins with the approval, and nothing limits how long a proposal may wait before it. *New:* after `risk.intent_ttl_ms` it ends with `PROPOSAL_TOO_OLD`. Its age, and that of a quote, is counted by the wall clock and by the clock that is never set back, and the first that says "over" ends it. *Known limit:* an entry can leave up to twice that time after its proposal, about four seconds with the shipped value. *Built already* with `VENUE_NOT_READY` and the right words; the code of its own comes with M1-44.
8. **A correction by the broker blocks new entries until the next summary.**
   *Silent* (30 §3): a summary from before a correction can name more money than there is. *New:* after a correction, a bust, or a first report that is already a correction, no entry starts on that account and on the simulated account that stands for it, until a summary comes that is later than that report. The reason is `BROKER_SUMMARY_STALE`, whose text knows both causes already. An adapter asks for the summary anew, and only that answer counts. *Known limit:* a summary without a time of its own that was made before and arrives after ends the block. *Built* in M1-27; the question to the broker comes with each adapter, IBKR in M2.
9. **Three commands get their reason.** `owner.finish_setup` is refused with `HALTED_RESUME_REQUIRED` while the journal cannot commit, and ends REJECTED with it when its record is not confirmed. `JOURNAL_BUSY` is also the answer to a command that lets new entries start, such as the release of the kill switch or Dry Run off. In HALTED a Studio apply and a Studio resume are refused, and every other Studio command but the live approval is allowed: 16 §7 gets two rows. *Known limit:* while the journal cannot commit, a pause, an archive and the withdrawal of a live approval are answered "not confirmed", and a restart forgets them (group C). *Built already,* but for that answer, which comes with M1-49; the apply comes with M1-20.

**Settings**

10. **The wording of T-FSM-106.** A rollback that changes no setting but brings a scanner or a strategy back makes a version. *Today* it ends REJECTED, and nothing would come back. *Built by* M1-54.
11. **What a rollback and an import bring back.**
    *Today* (12 §9.7) scanners and strategies come back, but not which, in what form, or what happens to a draft. *New:* a table in 12 §9.7. The last plan of that version comes back as new versions, in today's state, without a live approval. Archived ones and waiting drafts stay out, named with `DEFINITION_ARCHIVED` or `DRAFT_WAITS`; the others still come. What is there today and was not there then stays. All that comes back is judged together by the rules of an apply; one body that fails refuses the whole. An import brings back like that only what was once applied here under the same id. Everything else is a draft. The check says for each what it is, whether it comes as a version or as a draft, or why it stays out, and it has a place for the reason that refuses the whole. It also names every live approval that would end, also that of a strategy which only gets another version of its scanner (16 §8).
    **The price:** it is judged by the limits of today, so a rollback that brings a higher limit back can take two steps. What stays out is named in the answer and in no record. *Built by* M1-54, but for three things that are not built: today one waiting draft refuses the whole rollback with `CONFIG_VALIDATION_FAILED`, and the check has neither `comes_as` and `problem` nor `approvals_end`.
12. **The form of a settings file.** *Silent* (19). *New:* one JSON object of at most 1 MiB with its form, its number, the build, the settings, the scanners and strategies without a version (`scanners_and_strategies`), and a checksum. It is read only in exactly the form of its number: a changed or newly laid out file is refused with `BUNDLE_NOT_READABLE`. It holds no mode, no secret and no account number. *Known limit:* the checksum protects against damage and not against a person, so every value is checked like one that is typed. *Built by* M1-54; the field whose id holds an account number comes with M4.

**The Studio and the pages**

13. **What a page needs to tell the truth about a definition.** *Wrong:* `state` says ACTIVE for a strategy that runs and for one that was set aside. *New:* `runs` says whether the plan in force evaluates it. `problem` names the place, such as one condition, and every condition that can never give a result is told, whatever the cause. A validate, pause, resume, archive or restore that is refused after it was accepted is told on the topic, with the id of its command. A choice in the catalogue is a list of keys with their texts. `slot_use` is null without a provider. A page says itself which scanners a strategy template needs first. *Built by* M1-19 without `runs`, the place, the id of the command and the full list of silent conditions; these four come with M1-82. Not built.
14. **The money at risk before an archive.** *Today* 12 §9.9 promises counts and exposure, and 19 has the counts only. *New:* 19 gets the exposure: what the quantity that is still open has cost, by the ledger, with its currency. When it is unknown, it is absent with its reason and never zero. For a credit spread, which costs nothing, M4 says what it is. *Built by* M1-57 or the task after it. Not built.
15. **Facts and threads that the served pages need.**
    - `orders` gets the column `acked_ts`, the time of the first acknowledgement by the venue. The two figures on the way from a fill to its protection need it, and no column holds it (10 §3).
    - One more thread answers the queries of the pages, over a connection that cannot write (04 §4). So a long query never holds up a command such as the kill switch. It decides nothing.

    *Built by* M1-57, the column with a migration. Not built.
16. **The words before a position is handed back.** The rules of the shields count from the first fill, also for the time in which the owner managed the trade (13 §5c). So a trade older than its longest hold is sold at once. *New:* the page says before the confirmation that a rule is due. The rule itself does not change. *Built by* M1-46, with M1-77 and M1-80 for the page. Not built.
17. **No Export while a session is loaded.** The queries then show the settings of the run, and a file could be taken for the owner's own. `config.validate` is refused with `SESSION_LOADED`. *Built* in M1-42; M1-81 takes the Export away on the page, which is not built.
31. **The gap in the option chain.** REQ-UI-016 asks for a pill with T, M or W, for a tight, a middling and a wide gap, and nobody has said where one ends. *New:* until the owner names the two limits, the pill shows the gap itself and no letter (28). *Built by* M1-79. Not built.
18. **Two reason codes.** Their names are reserved in 05 §5. The task that builds the refusal writes the entry, at the same place in 05 and in `reason.rs`.

| `code` and place | `category` | `text` (template) | `evidence_schema` | Task |
|---|---|---|---|---|
| `PROPOSAL_TOO_OLD`, right before `QUOTE_NOT_QUALIFIED` | `SIGNAL` | "This signal was not traded, because it was too old when it could be judged. {cause}. This is the rule working. Nothing to do" | `{waited_ms: integer, limit_ms: integer, cause: text}`. `cause` is "It waited 2400 ms for the connection to the broker, and 2000 ms is the most", with "the journal" or "its turn" in the other cases; or "The clock of this computer was set back, so nobody knows how long it waited" | M1-44 |
| `DRAFT_WAITS`, right after `NEVER_APPLIED` | `CONFIG` | "{name} was not brought back, because a draft of it waits and would be lost. Apply or discard that draft, then try again" | `{definition: text, name: text}` | M1-54 |

### B. Readings of silent places

They are built, or being built, as they stand here. Each is now written in its place.

19. **The shields** (13 §4, M1-32). The age counts from the first fill; while market time cannot be worked out, no rule that reads the age decides, and the hard stop works on. The extension begins with the time stop. A longest hold with a target action is no exit, and the rescue stays. While an exit from before a restart is in doubt, no rule moves the target. A target at or below zero becomes one tick.
20. **The ladder** (13 §5, 08, M1-31, M1-33, M1-102). The lowest limit that a round has asked for is its bound, sent or not. After a wait the step is kept; at the first rung there is no bound. When the bid has risen while a later rung waited, nothing is lifted (T-FSM-068): a sell with a low limit fills at the bid that is there, so the low limit costs nothing in a normal market, and a higher one could miss the fill. A market without any bid is what the rounds are for. A sell larger than the bid can fill down to its limit, as a market order would. A buyback never goes to the market, so there a step that waited takes its limit from the fresh ask. A rung from before a restart whose exit no longer stands is cancelled, but only after every rule was judged with facts of now. A new round alone gives no new try, and the owner's own order has no try and uses none.
21. **A protective sell and the closed session** (13 §3a, T-FSM-045 and 307). A sell that is refused at the re-check because the session is closed waits and goes out at the open. It is not SLOW_RETRY. SLOW_RETRY and CANNOT_PLACE outlive the end of a session, but not the close of the expiry day.
22. **The owner's exit and the window** (13 §5c, §5d, M1-33, M1-34). A rule that was breached while another exit ran, and that never decided, counts once as newer than the owner's order. The window stays open for its session although the clock is set back.
23. **Orders while something is missing** (08, 12 §9.5, M1-43). An entry that ends with `INTENT_VOID` is not proposed again. A change while the venue is away is not decided and has no record; a cancel is kept and goes at the sign-in, for an UNKNOWN order once it is found. A scanner that is paused after the approval does not end the entry; the text names the strategy only. Until M1-35 builds the comparison, only a new account of the simulator counts as agreeing with its broker: a restored one, or one after a lost connection, takes no entry.
24. **What a failed journal withdraws, and the order of a Resume** (10 §2). An entry carries `HALTED_RESUME_REQUIRED`, every other command `NO_DURABLE_RECORD`. When two records have the same time, what was kept in memory goes before what only the file has; the refusal of an order follows its create all the same. The file holds no release of a reservation, so after a replay an order can be NOT_SENT with its reservation still held, which would block entries for no visible reason. The start releases it, but only with the refusal record of that order, which proves that nothing was sent: a duty of M1-50, not built.
25. **The market and the trading core** (04 §4, 10 §2, 12 §6, 33 §5, M1-44). Both run on one clock, and the clock of a played session stands while the core has work or waits for a commit. A Decision without a proposal goes through the queue of the core too. After a fault of the market thread the core gets a snapshot without instruments. A Decision holds at least six Heikin-Ashi bars. A strategy whose Confirm is off does not count for the smallest number of bars. M1-44 also changes `runtime/market_loop`, which no row named.
26. **What the pages are served** (04 §4, 10 §3, §3c, 19 §4, M1-57, M1-58). The trading core hands out one finished view with its `seq`, shown only when the tables have reached it. `decisions.list` takes `before`, and a list that was cut says so. The window of a trade study is taken by the MarketHub at CLOSED_FINAL. `shield_state` has no column that says whether the excursion is whole; the record has it.
27. **The password store** (21 §5, M1-65). When a recovery is seen late, a session opened with the old password ends and one with the new goes on. "None" or "refused" with the old item still there means that nothing was stored. A change that waits, or the fourth one, counts no try.
35. **What history does not explain** (REQ-A-023, 09 §6, M1-35). When a trade is on the contract, nothing is imported: RECONCILING, and the owner decides. When none is on it, the position is imported once as EXTERNAL, UNRESOLVED; with which entry it comes into the ledger is open (group C). Until that is written, M1-35 names such a position, raises the alert and keeps its contract RECONCILING. In the simulator there is none. 09 §6 says so already. One row of 10 §7 said the opposite, an EXTERNAL allocation beside the trade, and now follows 09. Not built.

### C. What stays open

| Question | Who decides | By when |
|---|---|---|
| The two questions at the top, and the two limits for T, M and W | The owner | No date; the frozen text stands, and the chain shows the gap |
| **A continued trade whose fill never comes** after a replay, for example because the history does not reach back so far. No row ends it, and the import could open a second trade beside it. Who takes the position, and how does the empty trade end? | The lead proposes, the owner freezes | Before the first order at a real broker |
| **A pause, an archive or the withdrawal of a live approval while the journal is dead** is forgotten by a restart, and the strategy trades again after the Resume. Shall they go into `emergency.log`? | The lead proposes, the owner freezes | Before the first order at a real broker |
| **No alert says that the calendar is missing** while a position is open, though neither the rules of time nor the window act then (13 §4, §5d). The Dashboard names the contract | The lead proposes, the owner freezes | Before the first order at a real broker |
| **The command with which the owner takes over the broker's quantity** is missing in 19, though 09 §6 names it (point 35) | The lead proposes, the owner freezes | Before the first order at a real broker |
| **The ledger entry of an imported position** (point 35). The allocations of a contract must sum to the ledger (10 §4), and no more may be sold than the ledger holds (13 §1). So the import needs an entry of its own, whose cost nobody knows. Without it `allocation_ledger_mismatch` comes, and the owner cannot sell the position in Intellect | The lead proposes, the owner freezes | Before the first order at a real broker |
| **The rescue while the target is being replaced** sells at the market, though the new target would not ask for it. Shall it wait for the new target? | The lead | Before the first order at a real broker |
| **The age of a mark.** A bid has a limit of age in the hard stop, a mark has none | The lead, with question 1; a figure is the owner's | With question 1 |
| **The way out of a record that contradicts the tables** (point 3) | The lead proposes, the owner freezes | Before the first order at a real broker |
| **Signals that no strategy hears** leave no record, so the page cannot count them. Shall they get one? | The lead | With the M2 list |
| **Two clocks for the next rung and for the time stop.** After a sleep of the computer the next rung can come up to one interval late; after a clock that was set back the time stop and the longest hold come late | The lead | Before the first order at a real broker |
| **How many Decisions a definition has** is counted by a look at all of them, on the thread of the trading core | The lead | Before M1-44 is merged, or with M2 |
| **The mark of the broker** in the facts of an option, the new question for a summary after a correction, and a `send` that neither waits nor asks for the mode | Each adapter's task list | M2 |
| **Fewer than 200 bars and "ready"** on the page, when the smallest number of the plan is lower | M1-83 | With M1-83 |
| **The way of 35 ms with 100 trades on one contract** was above the target at the median, on a busy Mac. That is no clean measurement | M1-63 measures, the owner judges a missed target | M1-63 |

## The changed words

| File | Place | Point |
|---|---|---|
| 04 | §4, the row "Reader" and four paragraphs | 15, 25, 26 |
| 05 | §5, two reserved names | 18 |
| 08 | "Refused before send"; "A change while the venue is away"; "The one try"; T-FSM-045, 260, 307; T-FSM-106; "The first list after a start or a reconnect" | 1, 10, 20, 21, 23, 33 |
| 09 | §3, late executions; §6, what history does not explain | 28, 35 |
| 10 | §2, the checkpoint, the list of `emergency.log` with four new rows and the wish in the first, its steps 1, 4 and 5, the Heikin-Ashi bars; `OrderCreated`; §3, three paragraphs, the first with `acked_ts`; §3c; §4, "A damaged log"; §7, one row | 2, 3, 4, 15, 24, 25, 26, 28, 29, 30, 32, 33, 35 |
| 12 | §5 and its table; §6; §9.5; §9.7, two parts; §9.9 | 7, 11, 14, 23, 25 |
| 13 | §1, §3a, §4, §5, §5c (points 11 and 12), §5d | 1, 6, 16, 19 to 22, 30, 32, 34 |
| 16 | §7: a cause, two rows, one cell and a rule | 2, 5, 8, 9 |
| 17 | §3, `protection.gap` | 1 |
| 19 | §3, five rows, two of them new; §4: protection, the lists, rollback, the check, the bundle, the Studio, the player | 1, 7 to 14, 17, 18, 26 |
| 21 | §5, the store that does not answer | 27 |
| 26 | Scenarios 64, 83, 85, 115, 116 | 1, 2, 3, 4, 11, 21, 24, 28, 29, 30, 32, 33, 34 |
| 28 | Three page rules | 14, 16, 31 |
| 30 | §3, one row and the known limit | 8 |
| 33 | §5, the pace of the player | 25 |
| M1 list | Sixteen rows; no need, round or package | All |

## Considered and not taken

- **A finer rule for the damaged log** (point 4): to halt only when a piece behind the place where SQLite stops ends a commit, or would do so with another value in one field. It would spare most halts without a loss: a kill left such a piece in 135 of 900 kills of a process that does nothing but commit, and of the last 600 kills 9 of 104 halts would remain. Not taken: in a trial of the review, one damaged block of 512 or 4096 bytes with the head of the last piece was silent under the finer rule, and today's rule halts. A halt without a loss costs the owner one Resume; the finer rule can lose a kill switch, a halt or a lowered limit without a word, and the comparison with the broker finds none of these.
- **To admit a hand-back** (point 30). It lets the engine sell again by itself. The alert after the start tells the owner instead.
- **To cut the promise of 12 §9.9 to counts** (point 14). The owner would learn less before an archive than the specification says.
- **To skip a contradicting record of `emergency.log`** (point 3). The books would then say something that nobody has judged.
- **To refuse the whole rollback for one waiting draft** (point 11). The owner would lose nothing by the others coming back.
- **To bring an unknown strategy of a bundle straight into force** (point 11). It would trade without a check and a preview on this machine.
- **A figure for the next try, or a guessed one, until the owner names it** (point 1). 18 forbids a guess.
- **A code of its own for a strategy template before its scanners** (point 13). The page knows what is missing before it sends anything.

## Consequences

- **Built already as readings, in `main` or in the working copies:** group B, and of group A what each point says itself. When the freeze changes one of them, that code changes too.
- **Still to be built:** the task stands at each point, with the words "not built".
- **What has to be merged together with these words:**
  - The test over the table of 16 §7 (`runtime/mode_controller/tests/table.rs`) reads every row and counts them. It is red until its list names the two new rows for the Studio, so that change goes in with the text.
  - The table `orders` of 10 §3 is compared with the database. So the column `acked_ts` stands beside that table in words now, and M1-57 writes it into the table together with its migration. The same holds for the unknown purpose in `role`, with M1-35.
  - The first part of M1-49 (`storage/emergency/admitted.rs`, not in `main` yet) has a test that counts the rows of the table of `emergency.log`. It gets the four new rows when it meets this text.
  - Two examples of 19 §4, the check of the settings and the impact of an archive, are compared with the contract types. So their new fields stand in words now, and the task that builds them writes them into the example.
  - The absent time of point 1 changes the record, the contract types and the generated file, all in M1-30.
- **The order of the work:** no task gets a new need. M1-30 can go on after the freeze.
- **No run is claimed here.** The counts of the finer rule come from the report and the review of M1-112, and its trial from the review of this record. None of the new scenarios of 26 has run.

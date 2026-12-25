# ADR-0054 — What the protection, the tables and the settings found

**Status:** Accepted. **The owner renewed the freeze with this record on 2026-12-25** (decision D-75).

**What changes for you:**

- **The price that your stops count from (point 1).** It matters only when a part is sold and the purchases had different prices. Example: one entry buys
  2 contracts at 1.20 and 2 at 1.40, then 2 are sold. The oldest go first, so you hold the two at 1.40. The proposal counts the stops from 1.30, the mean of all that
  the trade bought, as the target does already. A stop at 60 % then acts at 0.52. Counted from 1.40 it would act at 0.56. So here it comes later, and what you hold has
  lost about 63 % of its own cost. When the second purchase is the cheaper one, the stop comes sooner. After the time stop, the target can lie below what
  you paid for what you still hold. **You chose this way with the freeze (D-75); the other ways are at the end.**
- When several faults stop the app, it keeps all of them and names the first as the cause. An alert about too many sell orders names each order.
- An update that fails never puts old data over newer records, also when the app updates itself one day. Intellect may then not start, and no stop runs, until a
  corrected build is there. What already rests at your broker, as a rule the target sell, works on until its trading session ends.
- Nothing else changes for you: no risk limit, no default, no page. No signal is traded that was refused before.

**Changes the wording of one requirement:** REQ-REL-003 (point 6). None is added or retired.
**Amends:** 01 (that requirement), 02 (Journal and projections), 05 §5 (the example), 08 §Order ("A wanted cancel"), §Platform mode (the events
that change no mode) and §Update (T-FSM-124), 10 §2, §3, §3a, §3c and §10, 12 §6, 13 §4, 16 §7 (one cause of a block), 18 (the entry format, "A new build and the stored
values"), 19 §1 (the example), 20 (one invariant), 25 §5, and in the M1 list four tasks, one line of §9 and one note of §12.
**Keeps unchanged:** every risk rule, every setting and its default, every reason code, every state of 08 and every transition but T-FSM-124. No crate is
added. Point 4 says what the frozen text gives already.

## The problem

Four more parts of the engine were built: the protective sell, the tables that are made from the journal, the settings, and the
corrections of the signals. Their reports name places where the text is silent, where two places disagree, or where an example is older than the
rule that it shows.

## The decision

**Protection**

1. **One entry price for the target and the stops.** 13 §2 counts the target from the mean price of everything the trade bought. 13 §4 says
   "entry", "loss" and "P&L" and does not say from which price. Two are possible: the mean of all purchases, or the mean of what is still open. Lots
   close oldest first, so they differ only when a part was sold and the purchases had different prices. The proposal takes the first one.
   - The shields move the target, in steps that are written as "entry plus or minus". With two prices, a position could count as a winner
     while its new target lies below the price that made it one.
   - With the mean of what is open, the stop could move by itself at a partial sale, although no price and no setting has changed. With the mean of
     all purchases it stands still from the last purchase on, unless the broker corrects the price or the quantity of a purchase.
   - The size of a trade is worked out for the whole trade (30 §3), and one price keeps one measure for all of it.
   - Neither price always means less exposure: which stop comes first depends on whether the later purchase was the dearer one.
   - What it costs: the page shows the mean of what is open, so the percentage beside a position can differ from the one that the stop
     counts. A limit exit that the owner gives in percent counts from the shown mean, as before. The amount of risk that is held for the position does not
     change: it is the full cost of what is open (30 §5).
2. **The record of protection names the sells that are too many.** The alert of 17 has to name them, and an alert is made from records
   alone. Until now the record gave only their sum. The new field is set in every state of protection, also while an exit runs, because the rule that
   finds such sells holds in every state (13 §1).
3. **The engine's cancel of the owner's buy is no lasting wish.** The engine cancels a buy that is larger than the short that it closes. When that
   cancel is refused, or after a restart, the short can be another one. So the cancel is decided anew from what is true then. An old wish could end a buy that is
   needed again.

**The Confirm gate**

4. **What its record shows.** Since ADR-0053 the gate is judged twice, and the record holds the second time, because the list of failed
   conditions comes from it. So a group can read PASS there although the gate did not pass. 12 §6 says so now, that nobody takes it for a
   fault. It also says beside the rule for errors what 12 §10 gives for a condition that the engine does not know: beside one that passes, in a group "any of
   these", it does not stop the entry.

**Halt and update**

5. **All causes of a halt are kept,** in their order and with their times. One of the two places spoke of one cause, the other said that a further one is
   added. The first one is the cause that messages name, because the others can follow from it.
6. **The copy never goes back over newer records, also not by the updater.** ADR-0053 has the rule for the update by hand. The updater of M7 connects
   the brokers before its check has ended, so there new records are even more likely. The price of the rule is the one of ADR-0053: by hand, the engine does not
   start until a corrected build is there, and its stops do not run (25 §5). What rests at the broker works on there (25 §10), as a day order (13 §5a).

**The tables**

7. **How the bars of a trade study are written.** 10 §3c wanted whole ticks and a compression. The middle of a bid and an ask can lie between two
   ticks, and a compression would need a new crate. Differences in small numbers reach the wanted size without it: about 1.5 KB a trade, measured with invented bars.
8. **One index more on the journal.** When a broker names a contract for the first time, the engine has to know whether broker and trades differ at that
   moment. The last record of that kind says it, and without the index every such report would read the whole journal.
9. **An execution can reach its table a second time,** when its order becomes known later (08 T-FSM-243). The comment in 10 §3 denied it.
10. **`storage` writes the JSON columns with `serde_json`.** The workspace has it already, and 02 named it only for the contract.
11. **Some facts have no column yet.** They are in the journal. The task that serves one of them to a page adds its column; the M1 list names them.

**Settings and the contract**

12. **`ms` is a type of a setting.** The tables of 18 use it, and the list of the types lacked it.
13. **A renamed setting names its old id in the reason,** as `RENAMED <old id>`, because the change line has no other place for it.
14. **The example of a refusal** in 19 §1 and in 05 §5 has the two values `cause` and `next_step` that its registry entry asks for.

**The order of the work**

15. **T-FSM-147 and T-FSM-148 are built with the first sell (M1-29).** Without them the sell cannot follow a further fill. The rest of the changes of a
    sell stays in M1-30.

## The changed words

**REQ-REL-003,** the end of its first sentence. Old: "and WHEN the health check fails SHALL roll back automatically." New: "and WHEN the health check fails SHALL
roll back automatically, but SHALL never put the backup back over newer records."

| File | Place | Change |
|---|---|---|
| 01 | REQ-REL-003 | Point 6 |
| 02 | The row "Journal and projections" | Point 10 |
| 05 | §5, the example of an entry | Point 14 |
| 08 | §Order, "A wanted cancel" | Point 3 |
| 08 | §Platform mode, the first row of the events that change no mode | Point 5 |
| 08 | §Update, T-FSM-124 | Point 6 |
| 10 | §2: the index `journal_differences`; the field `overlap` of `ProtectionChanged` | Points 8; 2 |
| 10 | §3: the comment at `executions`; two comments in `trade_windows` | Points 9; 7 |
| 10 | §3a, `mode_state`; §3c; §10, when the copy may go back | Points 5; 7; 6 |
| 12 | §6, two new paragraphs | Point 4 |
| 13 | §4, a new paragraph | Point 1 |
| 16 | §7, the row of `EXPOSURE_RECONCILING` | "Considered and not taken", the check in the journal writer |
| 18 | The entry format, `type`; "A new build and the stored values" | Points 12; 13 |
| 19 | §1, the example of a refusal | Point 14 |
| 20 | The row `fill_booked_twice` | "Considered and not taken", the check in the journal writer |
| 25 | §5, first paragraph | Point 6 |
| M1 list | M1-29, M1-30 and the row "Protection" of §9; M1-101; §12 | Points 15; 2; 11 |
| M1 list | M1-56, one invariant more | "Considered and not taken", the check in the journal writer |

## Considered and not taken

- **To count the stops from the mean price of what is open.** It is the number that the page shows. But then the target counts from
  another price than the stops, or 13 §2 has to change too, and both could move at a partial sale (point 1).
- **To take the higher of the two prices for the hard stop.** It always gives the earlier stop, so it is the choice with the least exposure. But no text asks for
  it, and it parts the stop from the target and from the time stop. The owner can choose it instead of the proposal.
- **A second check in the journal writer that a fill is booked once.** Only the trading core discards a repeated execution. If it ever failed, the tables would take the
  second entry, and money and contracts would count twice. A unique key, or a check before the write, would stop that. But each would also refuse rightful entries:
  - A late or corrected execution changes which contracts a later sell has closed. The entry of that sell is taken back and posted again under the
    same key (09 §3). A unique key refuses it.
  - A correction after the final receipt changes the price and the quantity. The closed trade takes the price, and the difference in contracts is booked in the trade
    that continues it (09 §3). So one key is booked in two trades, and a check that allows the first case still refuses this one.

  A refused entry halts the platform, and every Resume would replay it and halt again, perhaps with a position open. A check whose exceptions are found
  one by one is a danger of its own. So the trading core stays the one place that discards a repeated execution. In place of the check, M1-56 gets an
  invariant that every fill counts once in its trade (20, `fill_booked_twice`). It refuses no record and halts nothing; it blocks new entries on that contract
  and raises an alert.
- **A new row of 08 for the edit of a paused definition.** ADR-0053 has it already (T-FSM-365): the definition stays paused, and nothing starts
  until the owner resumes. The instrument of a decision, the two columns that can be empty and the event of a discarded draft are in ADR-0053 as well.

## Consequences

- **Built already:** 5, 7, 8, 9 and 10 in P49; 12 and 13 in P23; 4 and the registry entry of 14 in P10; 15 in P15, and of 1 the target.
- **Still to be built:** the stops of 1 in M1-31 and M1-32, and the comment of `AllocationChanged.avg_cost` in the code, which says the opposite; 2 in M1-101, before the
  alerts of M1-55; 3 in M1-35; 6 with the updater in M7; 11 with the tasks that serve the facts; the invariant in M1-56.
- **What has to be merged together:** a test holds the types of 18 against the code, so point 12 goes in with P23, whose exception for `ms` then ends. The migrations of P49 take the
  comments of points 7 and 9 before they are merged, because a merged migration is never changed.
- **Not decided here:** what the updater does when its copy may not go back (M7).

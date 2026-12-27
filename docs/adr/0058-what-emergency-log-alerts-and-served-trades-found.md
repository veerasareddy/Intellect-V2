# ADR-0058 — What the emergency log, the alerts and the served trades found

**Status:** Accepted. **The owner renewed the freeze with this record and ADR-0057 on 2026-12-27** (decision D-78). Its words stand in the specification with the mark "(ADR-0058)". This text stands on ADR-0057. The owner answered the one question below on the same day, after the freeze: **B, ask first** (decision D-79).

**What changes for you:**

- **"I have seen it" counts for the text that you read.** When an alert got worse while you pressed, the app refuses the press and shows the new text (point 3).
- **An exit no longer hangs on an order that the app finds at your broker while it cannot store anything.** The app may then store that order and its cancel in the emergency file, and the exit goes. It also ends such an order at once when it would sell more than you hold (point 1).
- **A block of new trades gives one alert, from its cause.** You do not get a second one that says only "degraded". A bad price of an option that you hold, or that you are about to buy, gives one as before. A setting that is refused gives no alert, because the page that you are on tells you (point 4).
- **A target that failed says who ended it:** your broker refused it, your broker ended it, or the app itself kept it back (point 6).
- **On a recorded day an SPX option that you hold to the end is settled** at the last SPX value of that day. SPY and QQQ options stay open there (point 7).
- **The app measures your free disk space.** When too little is free, or the measurement fails or hangs, no new trade is opened and exits go on, and an alert says so. You read which folder it is and what the system answered, and "Check again" measures anew. This needs one new building block from outside, `fs4`; **your freeze is your yes to it** (point 9).
- **Limit: the app cannot measure the mains power or the clock yet.** Doctor says "Not measured" for both and never shows them as passed. So the mode for running without you, UNATTENDED_ALWAYS_ON, opens no new trade until the mains power can be measured. The normal mode is not touched (point 9).
- **Limit: the price of SPX at the moment of a fill is not known yet,** and the study shows "—" (point 6).

No limit of yours and no default has another value, and there is no new page.

**One question to you. You answered it on 2026-12-27: B, ask first** (decision D-79). It is not built yet: until it is, the app does what "A. As today" says, and no order can reach a real broker before it is built.

**You cancel the app's sell order at your broker and sell the contracts there yourself. Shall the app ask your broker what you still hold before it sells again?**

*What happens today.* The app has a sell order at your broker. You cancel it in the broker's own app and sell by hand. Your broker reports two things, the cancel and your sale. When the cancel comes first, the app only sees that its sell order is gone. It places a new one at once. For a moment there are sell orders for contracts that you no longer hold. If one fills, you are short: you owe contracts that you never wanted to sell. A test of the engine found this order of events. The app cannot tell your cancel from one that the broker made by itself, because both look the same.

| Choice | What the app does | What it costs you |
|---|---|---|
| **A. As today** | It sells again at once | You can end up short, as above. In return your target is away for the shortest time |
| **B. Ask first (recommended)** | It asks your broker what you hold, and places the next sell only after that answer | Your target is away a little longer, until the answer is here. How long that is has not been measured yet. A stop can come later too, but only by a limited time (below) |
| **C. Leave it to you** | It takes every such cancel as "I manage this position", and never sells it again by itself | If your broker cancelled the order by itself, your position stands without a target and without a stop until you act |

*How B works, case by case:*

- **The hard stop.** It is watched all the time. When it is hit during the wait, it waits for the answer too, but at most as long as the app already waits for the list of orders after a lost connection. That is an existing setting. It stands at 3 seconds for IBKR and 5 seconds for tastytrade today; this record names these figures and recommends none. By that time a stop can come later than today. Then it sells without the answer, because the connection stands and a loss can grow.
- **An exit that already runs.** The same. When its order is cancelled at the broker, the next step waits for the answer, and at most that time.
- **The broker never answers.** The target stays away, the app asks again and again, and a critical alert says that the position has no target and why. The alert also names what goes on working: the hard stop, the longest holding time and your Flatten. Each of them waits at most the limited time above and then sells without the answer. An exit that already runs does the same.
- **The connection is lost during the wait.** Then the rule for a lost connection holds, as you know it: every sell waits until the broker has said what you hold, and a Flatten that you confirm goes at once.
- **The broker cancelled the order by itself.** The app asks in the same moment in which it learns of the cancel. The answer says that you still hold everything, and the target goes to the broker again at once, with no further pause. So your position is without its target only for the time of that one question and its answer. This holds for the first such cancel. When your broker cancels the new order too, the pauses of today hold as well, so that no endless row of orders goes out.
- **You sold a part, or all.** The answer names fewer contracts than the app's books. The app sells no more than the broker names, and nothing when it names none.
- **A position that you manage yourself, with a target only.** It has no stop, today as well. During the wait it has no order at all. When the answer has not come after the limited time, the alert says so, and names only your Flatten as what still works.
- **What B cannot do.** You can still sell twice, and end up short, in three cases. (1) You sell after the broker has answered: a new sell order of the app is there already. (2) The answer does not contain your sale yet. (3) The broker does not answer, and a stop or another exit sells after the limited time. So the safest way stays: take the position over in the app first.

While the target waits, a position that the app manages has its stop, which is watched. A position that you manage yourself has neither an order nor a stop until the answer is here, and the alert comes only after the limited time.

*Recommendation:* B. A position without its target for a short time can miss a gain. A short position that nobody wanted can lose more than you paid. The words that a yes brings in stand in "The words of a yes" below.

**Changes the wording of no requirement.** None is added or retired. A yes to the question would change one, REQ-SAF-004.
**Changes what an order means:** no point; the question would. **Changes who decides:** no point. **Changes durability:** point 1. **No identity changes.**
**Amends:** the reserved names of 05 §5, 08 ("A wanted cancel", T-FSM-078), 09 §5a, 10 §2, §3 and §3c, 13 §5 and §5c, 16 §7 (the table of the blocks), 17 §1a, §3 and §8, 19 §3 and §4, 25 §9 and §10, 26 (scenarios 37, 85 and 112; T-STU-012, T-STUDY-002, T-STUDY-003, T-REL-009), the table of 02 (one new crate), and in the M1 list the rows of M1-48, 49 and 55 to 58.
**Keeps unchanged:** every setting with its default and its bounds, every state and every transition of 08 but for the words of T-FSM-078, every requirement, and every need, round and package of the M1 list. New are one row and two half rows of what `emergency.log` admits, one reason code (`ALERT_CHANGED`), one that was used before and is reserved now (`UNATTENDED_REQUIREMENTS_UNMET`), and these fields and values:
- in the records: the price of the instrument in `ExecutionConfirmed`, a field that can be missing;
- in the evidence of `DISK_SPACE_LOW`: the folder and the answer of the system, and `free_mb` can be missing (point 9);
- in the contract: `times` in `alerts.ack`; `KEPT_BACK` and `ENDED_BY_VENUE` as classes of a failed sell; `trigger` and `currency` on a row of the tape; `currency` on a row of the trades; `sign_in_refused` in the list of events. `more`, `config_receipt`, `automated_book`, and `currency`, `time_zone` and `trigger` of the study, and `hand_back` of a position, are built already in packages that wait, and get their words here.

One alert key goes, `config.rejected`. One crate is added, `fs4`, and the owner's freeze is the yes to it (point 9). 20 and the condition of 10 §2 for the Resume keep every word. No block of 16 §7 is taken away or made smaller.

## The problem

The second part of the failed journal, the alerts, the health page, the settlement of a played day and the pages of a trade were built. Their reports and reviews name places where the text is silent, or where it promises something that has no source.

## The decision

The points keep the numbers of the list from which this record was written.

### A. Changes of frozen words, events, fields and reason codes

1. **The emergency file and an order found at the broker** (10 §2, M1-49).
   - *Today* the row for a lower stop says: "A lower price of a protective sell, decided by `SOFT_STOP`, `TIME_STOP_PROFIT_LOCK`, `EXTENSION_LOSS` or `MAX_HOLD`". *Wrong:* a venue that ends the old order first needs a cancel, and the row does not name it. *New:* "… or `MAX_HOLD`: its change, or its cancel where the venue ends the old order before the new one (13 §3)".
   - *Silent:* a sell with the engine's own mark that is found while the journal cannot commit. *Wrong:* its cancel names an order that no table has, so it could not be stored, and the exit would wait for the Resume. *New row:* "`OrderCreated` of a sell with the engine's own mark that was found at the broker while the journal cannot commit, so that only memory has its record (13 §1). Only in the append of its cancel, and before it, when that cancel serves an exit already decided or when the excess rule ends the sell because it is above the long (13 §1)". It sends nothing.
   - **Why the second case is in it.** 16 §7 and an older row of 10 §2 promise the cancel of a sell above the long through the file, and 13 §1 says that this holds for a found sell too. Without its `OrderCreated` that cancel would wait for the Resume, and until then the sell could make the owner short.
   - **The owner's own cancel** (added after the second review of the code). *Wrong:* the owner's cancel of an order that was found while the journal cannot commit is refused, and a found buy could fill in HALTED although the owner wanted it gone. 16 §7 allows the owner's cancel of a sell through the file, and the cancel of an entry in every state (REQ-SAF-004). *New:* the row holds for a found buy too, and the owner's cancel is one more case: "For a sell and a buy: when the owner cancels it (16 §7). The engine cancels no found buy by itself (13 §1)". So the row begins with "an order" in place of "a sell", and the row of `TradePlanned` says "the found order" in place of "the found sell".
   - *Follows from it,* in the row of `TradePlanned`. *Old:* "… or an EXTERNAL one (REQ-A-023). Only in the append of the sell, the buy or the owner's word (the next two rows) that needs it". *New:* "… or an EXTERNAL one (REQ-A-023); for the found order of the row above also when nothing is held. Only in the append of the sell, the buy, the found order (the row above) or the owner's word (the next two rows) that needs it". The row spoke only of trades "whose contracts are held already", and a found order can stand where nothing is held.
   - *Silent* in 08 "A wanted cancel". *New:* "An exit that is decided takes over a cancel that was wanted for a replacement, with the cause of the exit, although the two stand equally long." Without it the target would rest until the Resume, as the review of M1-49 showed. *New* too: a takeover that the owner has changed or taken back before its cancel has a record no longer wants the order dead. When the wish is recorded, or the newer policy ends the order too, the cancel is recorded with the cause `Owner`, which names no policy.
   - *Silent* in 13 §5 "An old rung after a restart". *New:* while the journal cannot commit, such a sell that is not above the long is not ended by itself. It works on, and an exit that is decided ends it. It follows from 10 §2, which admits no such cancel. When it is above the long, the excess rule ends it at once, through the file.
   - **What changes with the found order, for the second part of M1-49:** 10 §2, the row of `OrderCreated`, the row of `TradePlanned` and the row for the cancel of an entry order; 13 §1, the owner's cancel; 13 §5, "An old rung after a restart"; 26, scenario 85, the steps with the found order; and in the code the test over the table of 10 §2 (below). 16 §7 and the older row of 10 §2 for the cancel of a sell stay, and hold now for this order too.
   - The words for the exit come from the author of M1-49, who builds them in its second part.

2. **A sell that ended and that nobody asked to end.** The question above. Nothing of it stands in the specification.

3. **An acknowledgement names what was read** (17 §1a, 19 §3 and §4, M1-55). *Today* "Acknowledged means 'I have seen it'", and the command names only the alert. *Wrong:* when the open quantity grows between the look and the press, the press silences a text that nobody has read. *New:* the command carries `times`, the count that the page showed. *Old* in 19: "`COMMAND alerts.ack` `{ "alert_id": "01JD…" }` acknowledges one alert. A second one for the same alert is accepted and changes nothing." *New:* "… acknowledges one alert. It gets one more field, `times`, such as `4`: the count that the page showed with the text that the owner has read. … When the alert has changed since that count, the command is refused with `ALERT_CHANGED` and the alert goes on waiting; the topic brings the new text. A second one for the same alert that has not changed is accepted and changes nothing." A mere repeat is no change: otherwise an alert that repeats every 60 s could refuse an honest press. *Known limit:* after a restart one press can be refused although nothing changed. Not built.

4. **Two alerts without a source** (17 §3 and §8, M1-55, M1-56, M1-48).
   - **`safety.degraded`.** *Old:* "The safety state changed from NORMAL to DEGRADED; the message names the scope and the reason." *Wrong:* DEGRADED is worked out from the blocks and has no record, and most blocks have an alert of their own already, so the owner would get two for one fault. *New:* "A block of 16 §7 begins whose cause has no alert of its own". A new table in 17 §3 names the alert of each cause. **This promises less than before in one way:** the change of the state by itself gives no alert. Each cause still gives one, but for the kill switch, a start and a planned stop. A bad quote on a contract with exposure or a pending entry keeps its `safety.degraded`; on any other contract it makes nothing DEGRADED (16 §7), as before. M1-56 built it for four values of 20; the bad quote, the broker summary, an execution whose money cannot be booked and the plan come with M1-48 and M6.
   - **`config.rejected`.** *Old:* a row of 17 §3, "`config.rejected` | WARNING | info | in-app". *New:* the row is gone, and the canonical key in §8 says "never raised". A refused save changes nothing, and the page that asked shows the reason.

5. **A refused sign-in at a broker** (08 T-FSM-078, 10 §3, 17 §3, 19 §4). **The record itself is settled:** the built `VenueStateChanged` carries it. *Wrong* was the alert. *Old:* "DISCONNECTED + `venue.auth_failed`", a key that the catalogue does not have. *New:* "DISCONNECTED, and the record says that the sign-in was refused; the alert `venue.disconnected` says so too". The list of events gets `sign_in_refused` (M1-57). The alert says it already in the package that waits.

6. **What the pages of a trade lack** (19 §4, M1-57, M1-58).
   - **The class of a failed sell.** *Old:* "its class (`TEMPORARY`, `PERMANENT` or `UNCLASSIFIED`)". *Wrong:* a sell that Intellect kept back, or that the broker cancelled, was rejected by nobody, and is shown as `UNCLASSIFIED` today. *New:* two more, "or, when no broker rejected the sell, `KEPT_BACK` … or `ENDED_BY_VENUE`". How the engine goes on does not change: such an end still counts as a temporary rejection (13 §3a). Not built.
   - **The time from a fill to its protection** needs no field. **Dropped:** `execution.fill_to_protection` of `stats.single` exists, and `orders.acked_ts` fills it. 19 says so now.
   - **The trigger of a row of the tape** and **the currency** of the rows of trades and tape: new fields. Not built.
   - **The price of the instrument at a fill** (10 §3, T-STUDY-003). The choice was a field or the sentence that it stays unknown. REQ-UI-054 asks for "every fill drawn at its exact time and price on both charts", so the sentence alone would contradict it. *New:* `ExecutionConfirmed` carries the last price of the instrument that the trading core held when the report came, with that price's time; missing when the feed was not LIVE or the fill came from history. *The price of it:* a new payload version of one record. A record of an earlier version stays readable, its price counts as missing, and the study shows "—" for that fill. *Known limit:* it is the price at the report and not at the exchange. Until it is built the page shows "—", and that half of T-STUDY-003 is not proved. Not built.

7. **The settlement of a replayed day** (09 §5a, scenario 37). *Silent:* no broker reports an outcome there. *New:* when the data of the day end, the simulator settles SPXW at the last index value, if it is from the settlement time or later. Without one, and for SPY, QQQ and series that settle at the opening prices, the trade waits. An official close needs a message of its own in the format of 10 §9. Never on live data. *Known limit:* the reason why such a trade waits stands only in the log. Built in the package that waits.

8. **The audit entry of a preview** (T-STU-012, M1-20). *Old:* "writes no ledger or journal record other than its own audit entry". *New:* "writes no ledger and no journal record. Its audit entry is one line in the log that names the draft". No event type exists for it, and a preview changes nothing. *Known limit:* the log is not kept for ever, the journal is. Built.

9. **Doctor and the free disk space** (02, 25 §9, T-REL-009, M1-56, M1-48).
   - *Wrong:* the package that waits cannot measure the free disk space. It reports FAIL and blocks nothing. But 25 §9 refuses entries at FAIL with `DISK_SPACE_LOW`, and 10 §2 lets the owner resume after a failed journal only when "Doctor's disk check passes". Both sentences stand word for word. So the space is measured.
   - **The crate:** `fs4`, without its default features, and of it only the function `available_space`. It gives the bytes that this user may still write on the disk that holds a folder, on macOS, Windows and Linux. Only one module of `storage` may use it, and the architecture test refuses it everywhere else.
   - **What its published pages say** (read on 2026-12-27; nothing was downloaded): version 1.1.1 of 2026-12-02, five versions in 2026, licence "MIT OR Apache-2.0", which `deny.toml` allows already. The function is safe to call and needs no feature. It asks for `rustix` 1 on macOS and Linux and `windows-sys` 0.101 on Windows. Our lock file has both, so by these pages **one package is new, `fs4` itself**. Whether a security notice exists for it was not found out; `cargo deny` checks that in the build.
   - *New:* when the system answers with an error, the check counts as failed, and entries are refused as at the critical limit. The owner reads the folder and the answer of the system. "Check again" measures anew. An exit goes on.
   - *New:* a measurement that hangs counts as failed too, from the moment at which the next one is due. An older value does not count on. The measurement never runs on a thread that the trading core waits for. 16 §7 and 19 §3 say now "or not measured" beside the critical limit.
   - *New:* the block has an alert of its own. The warning and the block have the same severity, so by 17 §1a the open alert of the warning would have kept its old text, and the block would have begun without a word. *New* in 17 §3: the FAIL of the disk is a cause of its own. The alert of the warning closes, and a new one says that no new trade is opened and that exits go on. **Code of M1-56:** the text in the package that waits says "Trading goes on as before" (`trading/alert_policy/checks`). That becomes false when the block begins, so M1-56 changes it together with the new cause.
   - *New:* for the Resume the check passes when the disk has been measured since the start and the check is not FAIL, because by 20 the warning "alerts and blocks nothing". Before the first answer the Resume is refused.
   - *Silent:* what a check says that the build cannot measure. *New:* FAIL with the words "Not measured", and its alert; never passed. This is left for the clock drift and the mains power. Neither blocks anything in the attended mode; 20 gives the clock drift no effect on trading. Built in the package that waits.
   - **The mode UNATTENDED_ALWAYS_ON** (25 §10, 16 §7, 19 §3, 05 §5). *Old:* "Entries are refused (`UNATTENDED_REQUIREMENTS_UNMET`) while on battery or when the inhibitor cannot be held". *Silent:* what holds when nobody can tell. *New, behind it:* "Mains power that is not measured is a requirement that is not met: entries are refused with the same code". The code stood in no other file. It is reserved in 05 §5 now, and 16 §7, 19 §3 and the table of 17 §3 name it. M1-48 builds the refusal, because 18 lets the owner choose the mode. Not built.
   - **Who builds it:** M1-56 the crate, the measurement, the evidence and the refusal of entries that comes with it. M1-48, which already needs M1-56, proves the block and lets the Resume ask the check. The code of the Resume does not ask it today. Not built.

11. **When the window of a trade is stored** (10 §3c, T-STUDY-002, M1-57). *Old:* "When the session is over, what is there is stored." *Wrong* in one case: a picture without the bars before the first fill shows nothing of why the trade began, and the row is never updated. *New:* what is there of the bars after the last fill is stored; when the bars before the first fill are not there, nothing is stored and the log says so. A trade that began soon after the open, when the market had fewer bars than the window asks for, is no such case: it is stored with those that there were, as the code does already. "The session is over" means the end of the regular hours of the last session that had begun at the last fill. Built in the package that waits.

13. **What a hand-back would sell** (13 §5c point 12, 19 §4, M1-46). It came after the list. *Silent:* ADR-0057, point 16, orders that the page says before a hand-back which rule would sell at once, but 19 had no field for it. *New:* `hand_back` on a position, with `due`: the rule, or null for none. As a whole it is null while the engine manages the position, and when the engine cannot rule out a sale. Then the page says "not known", never "nothing". The field is built in the package of M1-46 that waits; the page comes with M1-77 and M1-80.

### B. Readings of silent places

10. **How the served trade is read** (19 §4, M1-57, M1-58): the place of the ConfigReceipt, what `more` says, configured, observed and executed, the words of a trigger, `automated_book`, and the currency and the time zone of the study. 19 has each as one line. The words of a trigger follow 12 §10: a "not" over several parts says that none of them is true. Built in the package that waits.

12. **Who owns three leftovers.**
    - **An entry that a failed journal withdrew must not be listed as CANCELLED.** The text settles it: a withdrawn create ends NOT_SENT and its trade ABANDONED (10 §2 step 1, 08 T-FSM-008). M1-49 brings the order there, and M1-57 shows it.
    - **`EXIT_BUY` for the owner's closing buy.** The text settles it: this buy is a `positions.limit_exit` and carries the reason `OWNER_LIMIT_EXIT` (13 §5c, 19 §4), so no new name is needed. M1-46 serves it.
    - **The command with which the owner accepts the broker's quantity.** Silent, and already in group C of ADR-0057, together with the ledger entry that it needs. **M2 owns it:** the M2 list gives it a task, before the first order at a real broker.

### C. What stays open

| Question | Who decides | By when |
|---|---|---|
| The question at the top | Answered by the owner on 2026-12-27: B (D-79) | Built before the first order at a real broker |
| **How mains power and clock drift are measured.** The power needs a way to ask each system, and the clock a connection to a time server. REQ-REL-009 asks for the clock | The lead proposes, the owner approves a crate or a connection | Before M7 |
| **Does a trade that was settled at the last index value count as evidence for a strategy** (32)? | The lead | With the M3 list |
| **An official close in a recorded day,** and with it SPY, QQQ and the series that settle at the opening prices | The lead | With the recorder, M2 |

## What is less strict than before

Every changed sentence was compared with the old one. No limit is higher and no block of new trades is gone. No new kind of order can go out, but for the cancels of the first row while the journal is down, and the exits that wait for them. These sentences are less strict:

| What | Before | Now | Why it is accepted |
|---|---|---|---|
| The emergency file (point 1) | It took no `OrderCreated` of a found order, no `TradePlanned` where nothing is held, and no cancel of a target for a lower stop price | It takes them, so more can happen while the journal is down | They only end orders. The first lets an exit go, ends a sell that could make the owner short, or does what the owner asked for |
| An old rung while the journal is down (point 1) | 13 §5 said without a limit that "it is cancelled" | Within the long it works on until an exit or the Resume | 10 §2 did not admit that cancel before either. The sentence now says what already held |
| A takeover that is taken back (point 1) | Silent: its wish to end the order stood on | The order may live on, when the cancel has no record yet | The owner took the wish back |
| `safety.degraded` (point 4) | Every change from NORMAL to DEGRADED gave one | A cause with an alert of its own gives only that. The kill switch, a start and a planned stop give none | One fault, one alert. The owner did it or sees it |
| `config.rejected` (point 4) | An alert | None | The page that asked shows the refusal |
| The price of the instrument at a fill (point 6) | T-STUDY-003: "the price at that fill" | The last price when the report came, or "—" | Nobody sends the exact one |
| The settlement of a recorded day (point 7) | Only an outcome that a broker reported | On a recorded day the last index value counts | Never with live data. Whether it is evidence is open (group C) |
| The audit entry of a preview (point 8) | T-STU-012 let it stand in the journal, which is kept for ever | A line in the log, which is not | A preview changes nothing |
| The window of a trade (point 11) | What is there is stored | Without the bars before the first fill nothing is stored, but for a trade soon after the open | The row is never updated, and the picture would mislead |
| The Resume and the disk (point 9) | "Doctor's disk check passes" could be read as PASS alone | A warning passes too | 20: the warning "alerts and blocks nothing" |

A yes to the question would add one more: after a sell that ended although nobody asked for it, the target waits for the broker's answer, and an exit waits for a limited time.

## The words of a yes

The owner said yes to B (decision D-79). They go into the specification with the change that builds them, because the tests hold its tables against the code, and before the first order at a real broker. Until then the text of today stands. The time is `venue.{venue}.ack_timeout_ms`, which exists. No figure is new.

| Place | Old | New |
|---|---|---|
| 01 REQ-SAF-004 | "The one wait that a missing answer of the broker may add to an exit after a start or a lost link is stated in 08 §Venue connection" | "The waits that a missing answer of the broker may add to an exit, after a start, after a lost link and after a sell that ended although nobody asked for it, are stated in 08 §Venue connection" |
| 08 §Venue connection, a new paragraph behind "The first list …" | — | See below |
| 08 T-FSM-045 | "… the venue's first list of orders or its position after a start or a reconnect (§Venue connection)" | The same, and: "the position after a sell that ended although nobody asked for it" |
| 08 T-FSM-056 | "GAP (repair immediately)" | "GAP; the position is asked for at once, and the repair goes as soon as the answer is here (§Venue connection)" |
| 08 T-FSM-047, a cancel by the venue | "OBLIGATED (quick try with backoff …)" | The same, and: "after a cancel by the venue no try goes before the answer about the position, and the backoff holds too" |
| 08 T-FSM-074, a rung that the venue cancelled or let expire | "with no order left that can fill, the market order goes out now" | The same, and: "after such an end it first waits for the position, at most `venue.{venue}.ack_timeout_ms`" |
| 08, the row that leads to HELD, and T-FSM-281 | "… an exit waits for the position or the first list after a start or a reconnect" | The same, and: "or for the position after a sell that ended although nobody asked for it"; it goes on with the answer or when its time has passed |
| 10 §2, `OrderCreated` | It says whether an exit went without the list of orders | It also says whether an exit went without the position |
| 13 §3 | "`PROTECTION_STATE_UNKNOWN:{… \| no_order_list}`" | One more value, `no_position_answer` |
| 13 §3a | "A venue that cancels the protective order by itself gets one immediate repair per version" | "… gets one repair per version, as soon as the position is here" |
| 13 §5, the table of HELD | — | One more row: "A sell of the engine ended although nobody asked for it, and the position is not here (`POSITION_NOT_ANSWERED`)"; it goes on when "the answer is here or its time has passed" |
| 05 §5 and 19 §3 | — | The reason code `POSITION_NOT_ANSWERED` |
| 16 §7, the rows of the risk-reducing exit | "after a start or a lost link with the short wait of 08 §Venue connection" | "with the short waits of 08 §Venue connection" |
| 26 | — | A scenario: run 4694 and each case of the list above, with a stand-in of the test for the broker |

The paragraph for 08 §Venue connection:

> **A sell that ended although nobody asked for it.** The venue reports a sell of the engine as cancelled, or as expired inside the session, and neither the engine nor the owner in the app had asked for that. The owner may have cancelled it at the broker and sold the contracts, and the cancel can be reported first. So the position is asked for at once, and again every `venue.{venue}.ack_timeout_ms` while the answer is missing. Only the answer to a question that was asked after that report counts. A rejection and the end of the session are no such end.
> - **Until then no new sell of the engine goes on that contract,** and none is made larger. Sells that work stay, and a cancel or a change to fewer goes.
> - **Protection** waits for the answer without a limit. It names `no_position_answer`, and from `venue.{venue}.ack_timeout_ms` on CRITICAL `protection.gap` says so. The message names what goes on working: the hard stop, the longest hold and a flatten, or for a position that the owner manages the flatten alone. **When the answer is here, the one immediate repair of 13 §3a goes at once,** for what the answer still leaves to sell. Each further cancel of the same desired version counts as a temporary rejection, as today: its try waits for the answer and for its backoff, whichever is later, and after the quick tries SLOW_RETRY holds (T-FSM-260).
> - **An exit,** a stop, a running round, a flatten or a limit exit of the owner's, waits at most `venue.{venue}.ack_timeout_ms` from the first of these questions, HELD with `POSITION_NOT_ANSWERED`. Then it goes for the room of 13 §1, and its record says that the position was missing. A further end of this kind starts the time anew only after an answer or after an exit has gone.
> - **The answer** is judged as in 13 §1: a position below the ledger limits every sell.
> - **A lost link or a restart** in the meantime: the rule of "The first list after a start or a reconnect" holds instead, for an exit without this limit of time.
> - **Known limit.** The owner can still sell twice: by a sale after the answer, by one that the answer does not contain yet, and when an exit goes after its time without an answer.

**One reading to confirm with it.** The bound in time holds for exits only. The target waits on, because a target guards no loss and a short can cost more than was paid. After a lost link the text has the same difference (08 §Venue connection).

## The changed words

| File | Place | Point |
|---|---|---|
| 02 | The table of the engine, one row: `fs4` | 9 |
| 05 | §5, two reserved names | 3, 9 |
| 08 | "A wanted cancel"; T-FSM-078 | 1, 5 |
| 09 | §5a, a recorded day | 7 |
| 10 | §2, two rows of `emergency.log` changed and one new; §3, two paragraphs; §3c | 1, 5, 6, 11 |
| 13 | §5, an old rung; §5c, point 12 | 1, 13 |
| 16 | §7, the table of the blocks: one row changed, one new | 9 |
| 17 | §1a, the acknowledgement; §3, one row gone, one changed, one new, and the table of the blocks; §8, two rows | 3, 4, 5, 9 |
| 19 | §3, two rows new and one changed; §4: how the served trade is read, the class of a failed sell, what a hand-back would sell, `alerts.ack` | 3, 5, 6, 9, 10, 13 |
| 25 | §9, what cannot be measured, and the measurement of the free disk space; §10, the mode UNATTENDED_ALWAYS_ON | 9 |
| 26 | Scenarios 37, 85, 112; T-STU-012, T-STUDY-002, T-STUDY-003, T-REL-009 | 1, 3, 4, 6, 7, 8, 9, 11 |
| M1 list | Six rows; no need, round or package | 1, 3, 4, 6, 9, 10 |

## Considered and not taken

- **To compare `last`, the time of the newest repeat, instead of `times`** (point 3). A repeat moves it, so an honest press could be refused every 60 s.
- **A record for every change between NORMAL and DEGRADED** (point 4). It would say a second time what the record of the cause says.
- **A record for a refused save** (point 4). Nothing changed, so there is nothing to keep.
- **The close of a bar as the price of the instrument at a fill** (point 6). It is another moment, and the page would show it as if it were exact.
- **To settle SPY and QQQ at their last trade** (point 7). They are settled in shares at the official close, and the last trade is not that.
- **An event for the audit entry of a preview** (point 8). It would write into the journal for something that changes nothing.
- **To let an unmeasured disk block nothing, or to take the disk check out of the Resume** (point 9). It would make two promises of the frozen text smaller.
- **`rustix` for the free disk space** (point 9). It is in our lock file already, but it does not cover Windows. There the call of the system needs `unsafe`, which we forbid.
- **To guess from the broker's words whether the owner cancelled a sell** (point 2). The text of a broker decides nothing (10 §3).

## Consequences

- **What has to be merged together with these words:**
  - The test over the table of `emergency.log` (`the_table_of_10_has_a_ground_for_each_row` in `storage/emergency/admitted.rs`) counts the rows. It is red until the second part of M1-49 brings the ground for the new row.
  - `ALERT_CHANGED` and `UNATTENDED_REQUIREMENTS_UNMET` are reserved names until M1-55 and M1-48 write their entries in 05 §5. A test compares the example of `alerts.ack` in 19 with the code (`t_api_074_…` in `api/types/system.rs`), so `times` stands beside it in words, and M1-55 writes it into both.
  - The mock of the UI still has a key `config.rejected` (`ui/src/engine/alerts.ts`). It goes when the mock goes.
  - The two new classes, the new fields of 19 and the field of `ExecutionConfirmed` stand in words. No example and no table that a test compares holds them.
  - `fs4` comes into `Cargo.toml` and `Cargo.lock` with M1-56, not before the freeze, and its rule in the architecture test with it. `deny.toml` needs no new line for its licence. The entry `DISK_SPACE_LOW` of 05 §5 still has its old evidence, because a test compares it with the code; M1-56 changes both together.
- **The order of the work:** no task gets a new need.
- **No run is claimed here.** Run 4694 comes from the report of M1-35. None of the new parts of the scenarios in 26 has run.

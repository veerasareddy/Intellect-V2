# ADR-0060 — What the rest of M1 needs: the owner's answers, the simulator as a venue, and the places the last packages found

**Status:** Accepted. **The owner renewed the freeze with this record on 2026-12-27** (decision D-84). He gave his yes in
advance, "yes agreed freeze", on the condition that the record holds only the eighteen points listed for it, and Kiro, the
orchestrator, relayed it at 20:14:59 EST with five fixes of the last review, which are in the frozen text. Its words stand in
the specification with the mark "(ADR-0060)". Three of its points write the text of answers that the owner gave on 2026-12-27
(D-81, D-82, D-83). He left the two questions below to Kiro the same day ("i given u the choice to both the answers"), and
Kiro chose the answer with less exposure, B to both (D-85, D-86).

**What changes for you:**

- **The proving milestone is in the roadmap** (D-81). It comes after M6 and before the first automatic trade with real money. Its
  plan moves to `docs/proposals/2026-12-27-proving-plan.md`. Only its place is decided; its blocks and figures come with its task
  list, which you approve (point 3).
- **The journal may hang for 1 second** before the app halts (D-83). This record carries the figure that was written into the
  settings before a renewal (point 1).
- **The totals of a wealth plan are calculated** (D-82), built in M6. Until then the Wealth page of the mock shows the wrong
  Total of its files (point 4).
- **A played day names its simulator account** in the list of venues. Manual can then place on it. The simulator is never called
  a broker, and "No broker linked" stays as it is (point 2).
- **Telegram sends only three kinds of message by default:** a filled entry, a closed trade with its result, and every danger
  (CRITICAL). Fourteen others stay in the app. Built in M6 (point 14).
- **A stop's limit order uses only a bid that is at most 2 seconds old.** Today a bid up to 15 seconds old can price it. With an
  older bid the stop sells at the market price at once. The 15 seconds still decide which price judges a stop (point 13).
- **"Cancel all" names each order that it could not cancel,** and why (point 10).
- **An alert about old prices comes after 15 seconds without prices,** as the app does today, and not only after 60 (point 15).
- **Once the target has sold, the rest of the buy order is cancelled** (question 1, D-85).
- **Rapid's soft stop is off.** It never acted before Rapid's hard stop, so the app behaves as today (question 2, D-86).

No limit of yours changes, and no setting's default but `journal.hang_limit_ms` (D-83) and the alert routing of point 14, which
`alerts.categories.routing` takes from the catalogue of 17 §3, and the two answers: `trade.cancel_entry_remainder_on_flat` becomes
`true`, and Rapid's `soft_stop_enabled` becomes off. No new page, crate or event.

**Two questions to you.** You left both to Kiro, who chose B to both (D-85, D-86).

**Question 1. You buy 1,000, 250 fill, and those 250 are sold at the target. What happens to the 750 still on order?**

| Choice | What the app does | What it costs you |
|---|---|---|
| **A. Keep it open (as frozen, `false`)** | The buy order works on. When more fill, the trade opens again and those get their own target and stop | You can be in a trade again after the move you wanted has happened |
| **B. Cancel it (`true`, the lead's proposal)** | The app cancels the rest of the buy order as soon as the position is flat | A fill that you would have liked is lost. Contracts that fill before the broker confirms the cancel still count and get their own cover |

In both cases an automatic buy order ends after its own time (08 "The time of an entry"), and you can cancel the rest by hand.
*The lead's recommendation:* B, because it is less exposure. Today the setting is fixed at `false` in the code and is not on the
Config page; this record puts it there with the value `true`. **Answer: B** (D-85).

**Question 2. Rapid's soft stop never acts.** Its hard stop sells at a loss of 20 %. Its soft stop would move the target at a loss
of 25 %, which the hard stop has already sold. Day is not affected (60 % and 30 %).

| Choice | What changes |
|---|---|
| **A. As today** | Nothing. The table shows a rule for Rapid that cannot act |
| **B. Soft stop off for Rapid** | `soft_stop_enabled` of Rapid becomes off. The app behaves as today; the table no longer shows a rule that cannot act |
| **C. A lower figure** | You name `soft_stop_pct` below 0.20 for Rapid, and with it `soft_stop_modify_pct`. The soft stop then moves the target after 6 minutes at that loss |

Nobody recommends a figure. **Answer: B** (D-86). No new figure; the app behaves as today, because the soft stop at 25 % never
acted before the hard stop at 20 %.

**Changes the wording of three requirements:** REQ-MD-015 and REQ-PRT-011 (point 13), and REQ-MD-002 (point 15). None is added or retired.
**Changes what an order means:** point 13, the price of a rung. **Changes who decides:** no point. **Changes durability:** point 10,
what `emergency.log` admits, and one word of a projection table with its migration. **No identity changes. No new crate, event or
reason code.**
**Amends:** the roadmap 27 (§2, §3 and its head) and 00 (the row of 27), 01 (REQ-MD-002, REQ-MD-015, REQ-PRT-011), 07 §6 (the exit
ladder mid-rung), 08 (T-FSM-068, 069, 070, 087, 088), 10 §2 and the schema of §3, 11 §3 and §3a, 12 §5, 13 §4 to §6, 15 §1, 16 §7 and §8, 17 §3, 18 (two defaults, D-85 and D-86), 19 §4 and §5 with two
rows of §2, 28 F1a, the M1 task list, and ADR-0059 by one mark. One proposal file is new, the proving plan.
**Keeps unchanged:** every limit; every setting with its default and its bounds but `journal.hang_limit_ms` (D-83) and
`alerts.categories.routing`, whose default is the catalogue of 17 §3 that point 14 changes, `trade.cancel_entry_remainder_on_flat`
(D-85) and Rapid's `soft_stop_enabled` (D-86); every state and every
transition of 08 but for the words of the five rows above, every reason code and every event; no block of 16 §7 is taken away. New are two
rows of permitted actions, one row of the blocks with its row in 17 §3, one milestone, two tasks (M1-115, M1-116), and these
fields and values:
- in the contract: `origin` on an order; `left_out` in the answer of `orders.cancel_all`, with the type `LeftOutOrder`
  (`order_id`, `reason_code`, `message`); `sim` as a third venue of `venues.list`
  while a session is loaded;
- in the tables: `EXIT_BUY` as a kind of `exposure_reservations`;
- in the gates: the closed list of `consent` of `intent_valid`.

## The problem

M1 has about thirty tasks left. Their reports, reviews and the owner's answers of 2026-12-27 name places where the frozen text is
silent, where it says two things, or where an answer has no text yet. ADR-0059 was first to hold them; it became the size rule
alone (D-80), and the rest moved here. One edit of the frozen text was made without a renewal (point 1). The lead's running notes
list the points; this record takes every one of them and says for each what changes, or why nothing does.

## The decision

The points are numbered 1 to 19. A point that names an M1 task is built there; the last section lists who builds what.

### A. Answers of the owner, written out

1. **`journal.hang_limit_ms` is 1,000 ms** (D-83, 18). *Done before a renewal:* the commit d874fd6d of 2026-12-27 wrote `1000`
   into the row of 18 and took the figure off "Open figures". `CLAUDE.md` §2 admits only two changes without a renewal, and this is
   neither. This record carries the edit, and it holds with the freeze. Until then the row says 1000 and nothing relies on it.
   - *What it means:* a commit that has waited 1 s halts the platform (10 §2). 10 §2 says that the figure must stand above the wait
     of the last record of a full commit. The slowest healthy commit was 413 ms on the owner's Mac and 566 ms in CI (D-83). His new
     computer is not measured; a slower healthy commit there halts without a fault until he raises the figure.
   - *What follows in code, in M1-89:* the row in the code manifest and its words, and the net's cover of a sell in CREATED,
     which counts nothing while the figure has no value (13 §6).
   - The M1 list says in §7 that the figure is answered.

3. **The proving milestone** (D-81). The owner's words: "Yes, before real money". *Old:* the roadmap goes from M6 to M7, and M7
   holds the first live automated entry. *New:*
   - 27 §2 gets a row between M6 and M7, **MP — Proving**. Its scope is every block of the proving plan once more, complete, on
     the version that is to trade live. Its blocks, their counts and their figures are settled with its task list, which the owner
     approves (REQ-G-011). Its entry is M6 done; its exit is the exit criteria of that list and the owner's sign-off.
   - M7 keeps its scope. Its first live automated entry needs the proving milestone done.
   - 27 §3: MP allows no live order. *A reading, the stricter one:* D-81 speaks of the first automatic trade with real money, the
     table had no row for a milestone between M6 and M7, and the certification orders of M5 are done by then. The real-money part of
     the plan (its Part 5) comes after MP.
   - 16 §8: no strategy version is approved for live entries before the proving milestone is done on the release that is to
     trade live. The owner gives that word. The engine does not check it, and the command of the approval is built in M3.
   - The draft moves from the owner's `Work bench` to `docs/proposals/2026-12-27-proving-plan.md`, with its head saying what is
     decided. The rest of it, among it the figures of its Part 3 and whether strategies may trade spreads automatically (D-05), is
     open.

4. **The totals of a wealth plan are calculated** (D-82). The owner's words: "Yes, calculate them". *Found:* in all five ladders
   of the mock (`ui/src/engine/fixtures/wealth`) the column Total is not Roll + CumWithdraw: WM235K shows 763,547 in its last week
   where the columns give 496,547. In WM2310K CumWithdraw is wrong too, in 18 weeks. Profit, Roll and the Start of each later
   week agree with the formulas below in every week of all five. The engine uses none of these columns today. *New* in 15 §1: a
   column that follows from other columns is not data; Intellect calculates it and reads no value of it from a file. These are
   Profit = EndWeek − Start; Roll = EndWeek − Withdraw; CumWithdraw, the sum of Withdraw up to that week; Total = Roll +
   CumWithdraw; and the Start of every week after the first, which is the Roll of the week before. Every other column stays data,
   because its rule is D-28's or the file's (ADR-0042 found EndWeek below T3 + HeldAmt in two ladders). The reference calculator
   of REQ-WM-014 calculates them too. Built in M6 with CR-97. *Known limit:* the frozen mock gets no logic, so its Wealth page
   shows the wrong Total until M6 replaces it.

14. **Telegram by default** (17 §3, M6). The owner's words of 2026-12-27, asked whether dangers go to Telegram too: "Yes, only
    danger". He wants a message when an order fills and when a trade closes with its result, and none at a planned stop. *New:*
    by default Telegram gets `order.entry.filled`, `trade.final` and every CRITICAL key. These fourteen leave Telegram and stay in
    the app: `vog.go`, `vog.insufficient`, `order.entry.submitted`, `order.entry.partial`, `order.entry.rejected`,
    `order.entry.cancelled`, `order.exit.filled`, `mode.started_safe`, `venue.recovered`, `mode.dry_run_changed`,
    `doctor.warning` (also for low disk space), `safety.resumed`, `strategy.live_approved`, `recorder.stopped`. Email keeps its
    defaults. *Readings:* "filled" is the entry; the exit is told by `trade.final`, which carries the result after fees, so
    `order.exit.filled` would be a second message for one close. "Danger" is the severity CRITICAL, so the end of a danger
    (`venue.recovered`, `safety.resumed`) is read in the app. A planned stop raises no key today. These are defaults: the
    routing matrix of Config → Alerts can still send a lane to Telegram (17 §4), and AT-11 routes its own alerts there.

### B. Changes of frozen words and of the contract

2. **The simulator in `venues.list`** (19 §2 and §4, 28 F1a, M1-59, M1-116). *Silent:* `venues.list` names only the two brokers, so the
   ticket of Manual has no account to place on in a played day. *New:* while a session is loaded, `venues.list` names a third
   venue after the brokers, `sim`, with the accounts of the simulator on which the day trades. Its state is always `READY`; it
   never carries another state and never null. Without a session, and after LEAVE, it is absent and the answer is as today. The contract types stay. *Old* in 28 F1a: "'No broker
   linked' is read from `venues.list`." *New:* "… from its two brokers alone: the simulator that it names while a session is loaded
   is no broker". The simulator is never linked and never in `not_connected` (19 §4). The topic `venues` is not built; what it names
   is decided when it is.
   - *Pages:* Portfolio (`connection()`) and Positions (`connected()`) say "Broker Connected" when any venue of the answer is
     `READY`. With the simulator named they would say so in every played day and lose "Broker Offline", as the browser run of
     p81 showed (`portfolio.spec.ts`). Both read their chip from the two brokers alone. The screens' package builds this, M1-116
     (P63 · S), with `brokerState.ts` of Portfolio, the page of Positions and the browser tests `portfolio.spec.ts` and
     `positions.spec.ts`. The chips need neither M1-115 nor M1-59. They reach `main` in a pull request of their own, before the
     simulator account of M1-59 (piece p81), so no merge leaves `ui/tests/portfolio.spec.ts` failing; the origin half of M1-116
     follows after P43 and P62. M1-59 (P27 · O) builds the answer alone. The broker cards of Portfolio already show the
     simulator as "simulated" and stay as built.

5. **The origin of an order** (19 §4, M1-115, M1-116, M1-80). *Missing:* a position and a trade carry `origin`, an order does not.
   So the page cannot tell whether a working entry without a position is automated, and 16 §7 never lets such an entry grow. The
   page of Positions now says this only conditionally. *New:* every single-leg order carries `origin`, that of its trade
   (`STRATEGY`, `MANUAL` or `EXTERNAL`). The engine still refuses such a change by itself.

7. **The net after an alert that said why** (13 §6, M1-36, built). *Silent:* when an alert of the first point closes and the
   position is still not fully covered, 13 §6 lets the net speak at once. Then the sell that follows such an alert would be called
   a fault in the moment before it leaves. *New:* the time in which the owner was not told counts from that close, so the net speaks
   only when the critical limit (2 s, 20) has passed since then. This holds only after such an alert stood, and not after a cause
   that ended below the limit. The block of new trades counts from the first moment without full cover and does not wait. An
   alert that opens and closes again and again leaves no silent stretch: while it stands it tells.

9. **Rows of the owner's commands in 16 §7** (M1-48). *Silent:* the table of permitted actions has no row for a takeover, a
   hand-back, an assignment or the owner's word on an unclear order. The built commands follow 10 §2, which admits a takeover into
   `emergency.log` and no other policy. *New:*
   - "The owner takes a position over, USER_MANAGED (13 §6)": Allowed in every state; through `emergency.log` if the journal
     cannot commit.
   - "Every other policy of a position, a hand-back included; the assignment of a sale or of an outcome at expiry
     (`positions.assign_execution`); the owner's word on an unclear order (`orders.owner_resolution`)": Allowed in every state.
     While the journal cannot commit, the answer says "not confirmed": it counts at once, and a restart before the Resume forgets it,
     as ADR-0057 says of the Studio commands.
   - The two rows go into 16 §7 with M1-48, because T-SAF-001 holds that table against the code ("Words that go in with their code").

10. **Five places of the owner's orders** (19 §4, 10 §2 and §3, 12 §5, M1-115, M1-50).
    - **What Cancel all left.** *Today* `orders.cancel_all` answers "accepted" also when an order was not cancelled. *New:* the answer
      carries `left_out`, each order that could still fill and that it did not cancel, with the refusal that `orders.cancel` would
      give for it, in a row of its own keyed by `order_id`, beside the `LeftOut` of `positions.flatten_all`, which is keyed by
      `trade_id`. An empty list says that it cancelled every one.
    - **An exit that buys.** *Today* the owner's buy that closes a short reserves as `EXIT_SELL` in `exposure_reservations`, because
      the projection takes the word from the purpose alone. ADR-0058 point 12 settled the reason of that buy, not this word. *New:*
      `EXIT_BUY` for an exit whose side is buy, with a forward migration of the table, after the copy of 10 §5. No record changes:
      `OrderCreated` holds the purpose and the terms with the side. Nothing reads the column today. The words of 10 §3 go in with
      M1-115 and its migration ("Words that go in with their code").
    - **The owner's consent.** *Silent:* the gate `intent_valid` of a manual order holds `consent`, and no text has a closed list of its
      values. *New* in 12 §5: `TOKEN` when the order was checked with a one-use token, `QUICK` in quick mode, and no other. An automated
      entry, and an order of a journal from before this record, has none, and a page shows "—".
    - **A cancel of a sell that can only be wished.** *Today* such a cancel, for example of a sell with an unsettled change, is only a
      wish while the journal cannot commit, and it is not in `emergency.log`; a restart forgets it. 10 §2 admits the wish alone for
      an entry only. *New:* a row that admits the cancel of a sell admits it also as the wish alone (08 "A wanted cancel"). It only
      ends orders that a row already lets end.
    - **The alert of 08 T-FSM-255 after a restart.** The build does not raise `order.late_fill_after_resolution` when the resolution
      came before the restart. The text says nothing else, so this is a fault of the code. M1-50 repairs it; no text changes.

11. **The block of the net in 16 §7** (M1-48, built in M1-36). *Silent:* the invariant `unprotected_exposure_seconds_over_budget`
    is of the tier SCOPE (20), and 16 §7 has no row for its block. *New row:* "A long without full cover above the critical limit of
    `unprotected_exposure_seconds_over_budget` (20, 13 §6)", scope ExposureKey, reason `PROTECTION_STATE_UNKNOWN` with `missing` =
    `order_unknown`, as built. 17 §3 names its alert: the one that said why, else the net's own `protection.gap`. *Known limit:* the
    text of that code speaks of the target sell; for this block it is not exact. A code of its own would be a new name and is not
    proposed. *Meanwhile* the Dashboard explains this block by its alert of 17 §3, and not by the text of the reason code; 17 §3
    says so in the row of the block.

12. **A page of past trades follows `trades`** (19 §2, §4, §5, built in M1-57 and M1-78). *Today* 19 says that the topic carries open
    and today's trades. *Built:* it also carries, once, a trade of an earlier day that a later record changed, such as a corrected
    receipt. The topic `receipts` carries today's receipts only. *New:* 19 says so, and that a page showing past trades follows
    `trades`.

13. **The bid that prices a rung** (01 REQ-MD-015 and REQ-PRT-011, 07 §6, 08, 11 §3a, 13 §5, M1-115). *Two texts:* REQ-MD-015 and
    11 §3a ask for an execution-qualified quote for every rung, with each side at most `md.exec_quote_max_age_ms` old (2,000 ms).
    13 §5, 08 T-FSM-068 to 070, REQ-PRT-011 and 07 §6 ("from the fresh bid") and the built ladder take any bid younger than
    `shield.fresh_bid_max_age_s` (15 s). *Effect today:* a bid 2 to 15 s old prices a limit; in a falling market up to about four
    seconds of rungs can go before the market order. *New:* a rung is priced only from a **qualified bid**: present with a size
    above zero, its source age within `md.exec_quote_max_age_ms` or unchanged while the feed confirms liveness, and of the current
    epoch. The ask is not needed, because a sell is priced from the bid. Without such a bid the step is the market order, named
    `LADDER_SKIPPED:NO_FRESH_BID` as today. The 15 s stay for the stop price that judges a breach (13 §4). REQ-MD-015 says this in
    its own words; REQ-PRT-011 reprices "from the qualified bid of REQ-MD-015", and a ladder that starts again after a restart
    starts "from the qualified bid" (07 §6). The help of `shield.fresh_bid_max_age_s` (`docs/settings.md`,
    `content/config/words.json`) says today that a stop sells at the market price only while the bid is older than 15 s. With the
    code it says: "This age decides when a stop judges a breach by the broker's value instead of the bid. A stop that sells sets a
    limit only from a bid at most `md.exec_quote_max_age_ms` old, and otherwise sells at the market price at once." Built before any
    order at a real broker, in M1-115.
15. **The alert at STALE** (01 REQ-MD-002, 08 T-FSM-087, 088, 11 §3, built). *Two texts:* REQ-MD-002 and T-FSM-088 raise the alert at DOWN,
    after 60 s. 17 §3 names `marketdata.stale` as the alert of the block, which begins at STALE, after 15 s, and the build raises it
    then and keeps it open through DOWN. *New:* REQ-MD-002, 08 and the liveness of a subscription in 11 §3 say what 17 and the build do. The alert is a WARNING in the app; it
    sends nothing to Telegram (point 14).

### C. Records

8. **The figures of ADR-0059.** The record froze with "about 84,000 lines in 298 files. 46 files are above 500 lines, 11 above 1,000,
   and the longest has 1,954. Of about 5,000 functions, 28 are above 80 lines" (D-80). The lead then found that a test folder had
   been counted as product code, and the commit of M1-114 (5bc84c60) replaced the sentence by its own measurement: "41 files are above
   500 lines, 9 of them above 1,000, and the longest has 1,954. 23 functions are above 80 lines." That was an edit of a frozen record.
   This record carries it, and ADR-0059 gets the mark. None of its eight points changes.

17. **The words of `backups.keep`.** The help promised that Intellect deletes old backups, while nothing acts on the setting before
    M2. Settled already: M1-110 wrote "This version of Intellect makes no backups by itself yet, so this number does nothing now."
    No text changes.

18. **`ContractQuote` has no "stale".** Found by the contract review of 2026-12-26 and left without a record. This record does not
    take it, because no page marks a quote old yet (see "What stays open").

19. **`CLAUDE.md` §2 is out of date.** It says that `market`, `trading`, `adapters` and `research` are empty and that the UI runs on
    the mock but for two places. The freeze renews §2 anyway, and these words go in with it: "The Rust workspace stands; `research`
    is still empty, and `adapters` holds only the simulator and the replay of recorded days. The pages that M1 has moved read the
    engine; the others run on a frozen in-browser TypeScript mock." The rest of the paragraph stays.

### D. The two questions

6. **`trade.cancel_entry_remainder_on_flat`** (18, 08 T-FSM-137, M1-115). Question 1 above. *Today* 18 ships `false`, and the code
   holds `false` without a row in the manifest (`runtime/trading_core/wiring`), so the owner cannot change it. Either answer puts the
   row into the code manifest and its words into the words file. Only B changes frozen text: the default in 18. **Answer: B**
   (D-85): 18 ships `true`, and M1-115 builds the row with it.

16. **Rapid's soft stop** (13 §4). Question 2 above. Only B and C change frozen text. **Answer: B** (D-86): Rapid's
    `soft_stop_enabled` is off in 13 §4 and in 18. Both go in with M1-115 ("Words that go in with their code").

## What stays open

| Question | Who decides | By when |
|---|---|---|
| The blocks, counts and figures of the proving plan; automatic spread strategies (D-05) | The owner, with the task list of MP | Before MP |
| **`ContractQuote` has no "stale"** (the contract review of 2026-12-26). This record does not take it: no page marks a quote old yet | The lead, as a change of the contract | Before a page marks a quote old |
| What the topic `venues` names while a session is loaded | The lead | When the topic is built |
| A code of its own for the block of the net (point 11) | The lead | Before M2 |
| The hang limit on the owner's new computer (point 1) | The owner, from its commit times | Before trading on it |

## What is less strict than before

Every changed sentence was compared with the old one. No limit is higher and no block of new trades is gone.

| What | Before | Now | Why it is accepted |
|---|---|---|---|
| REQ-MD-015 for a rung (point 13) | Both sides of the quote qualified | The bid side alone | A sell is priced from the bid. The built rule was looser still: a bid up to 15 s old |
| `emergency.log` (point 10) | The wish alone of a cancel only for an entry | Also for a sell that a row lets end | It only ends orders |
| The net (point 7) | It could speak at once when an explaining alert closed | 2 s more | Without it the sell that follows the alert is called a fault. The block does not wait |
| 16 §7 (point 9) | Silent on the owner's policies, assignments and words in HALTED | Allowed, "not confirmed" while the journal cannot commit | They are the owner's own commands. Only a takeover sells less, and it is admitted into the file |
| Telegram (point 14) | Fourteen more keys | In the app only | The owner's words |
| Rapid's soft stop (point 16) | On, at a loss of 25 % | Off | It never acted: the hard stop sells at 20 % first (D-86) |

## Words that go in with their code

Two tables of the specification are tested against the code word for word: the permitted actions of 16 §7 (T-SAF-001) and the
statements of the schema of 10 (`the_schema_holds_the_statements_of_10_word_for_word`). So are the defaults of 18 that the code
manifest holds (`t_cfg_001_every_setting_of_the_manifest_is_its_row_of_18`), which Rapid's soft stop of D-86 changes; 13 §4
changes with it, so that the two agree. Their new words therefore go into the specification with the change that builds them,
as the words of D-79 do (ADR-0058), and not before. With the freeze they are decided; until that change they stand only here.

| Place | New | Goes in with |
|---|---|---|
| 16 §7, Permitted actions, a row behind "The cancel of the owner's buy that closes a short" | Action: "The owner takes a position over, USER_MANAGED (13 §6, ADR-0060)". NORMAL: "Allowed". DEGRADED, in scope: "Allowed". HALTED: "Allowed; through `emergency.log` if the journal cannot commit" | M1-48 |
| 16 §7, Permitted actions, the row behind it | Action: "Every other policy of a position, a hand-back included; the assignment of a sale or of an outcome at expiry (`positions.assign_execution`); the owner's word on an unclear order (`orders.owner_resolution`) (ADR-0060)". NORMAL: "Allowed". DEGRADED, in scope: "Allowed". HALTED: "Allowed. While the journal cannot commit, the answer says 'not confirmed': it counts at once, and a restart before the Resume forgets it" | M1-48 |
| 10 §3, the statement of `exposure_reservations` | `'EXIT_BUY'` joins the list of `kind` after `'EXIT_SELL'`, with the comment "EXIT_BUY: an exit whose side is buy, such as the owner's buy that closes a short (13 §5c, ADR-0060)" | M1-115, with its migration |
| 18, Shields, the row of `shield.{shield}.soft_stop_enabled` | Default `false / true` | M1-115, with the code manifest |
| 13 §4, Defaults, the row of the soft stop | Rapid `off / 0.25 / 0.20` | M1-115 |

## The words of the two answers

| Answer | Place | Old | New | Goes in |
|---|---|---|---|---|
| Question 1, B (D-85) | 18, the row of `trade.cancel_entry_remainder_on_flat` | default `false` | default `true` | With the freeze |
| Question 2, B (D-86) | 13 §4, Defaults, Rapid; 18, `shield.{shield}.soft_stop_enabled` | `on / 0.25 / 0.20`; `true / true` | `off / 0.25 / 0.20`; `false / true` | With M1-115 |

## What it changes in the text

27 (head, §2 rows M6, MP and M7, §3) and the row of 27 in 00; REQ-MD-002, REQ-MD-015 and REQ-PRT-011 in 01; 07 §6 (the exit ladder
mid-rung); 08 T-FSM-068, 069, 070, 087 and 088; 10 §2 (a cancel that can only be wished); 11 §3 and §3a; 12 §5; 13 §5 and §6; 15 §1; 16 §7 (the blocks) and §8;
17 §3 (with what the Dashboard shows for the block of point 11); 19 §2, §4 and §5; 28 F1a; the M1 task list (§5, §6, §7, §9); the mark in ADR-0059; and the new
`docs/proposals/2026-12-27-proving-plan.md`. `CLAUDE.md` §2 changes with the freeze (point 19). 18 changed already (point 1),
and its default of `trade.cancel_entry_remainder_on_flat` changes with the freeze (D-85). The permitted actions of 16 §7, the schema of 10 §3 and
Rapid's soft stop in 13 §4 and 18 (D-86) change with their code ("Words that go in with their code").

## Who builds what

| Point | Task |
|---|---|
| 1 | M1-89: the code row, its words and the cover of a sell in CREATED |
| 2 | M1-59, by the package of the simulator in `venues.list` and the recordings, for the engine answer; M1-116 for the chips of Portfolio and Positions and their browser tests, in a pull request of their own before the simulator account of M1-59 (piece p81); the page of Manual in M1-80 |
| 5 | M1-115 for the contract and the engine; M1-116 for Positions; M1-80 for Manual |
| 6, 10 (but the alert after a restart), 13 with the help of `shield.fresh_bid_max_age_s` | M1-115 |
| 9, 11 | M1-48 tests their cells (T-SAF-001) |
| 10, the alert of T-FSM-255 after a restart | M1-50 |
| 3, 4, 14 | Not M1: MP, M6 |
| 7, 12, 15, 17 | Built; the text follows |
| 8, 19 | Text only |
| 18 | Not taken |
| 16 | M1-115: Rapid's soft stop off in the code manifest, in 13 §4 and in 18 (D-86) |

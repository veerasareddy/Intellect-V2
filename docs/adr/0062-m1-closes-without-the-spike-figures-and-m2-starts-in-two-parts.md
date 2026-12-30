# ADR-0062 — M1 closes without the spike's figures, the risk settings are due before paper, and M2 starts in two parts
**Status:** Accepted. **The freeze was renewed with this record on 2026-12-29** (decision D-91). The three decisions are the
owner's decisions by delegation (D-88, D-89, D-90): on 2026-12-29 he left them to Kiro, the orchestrator, in the words "its ur
decision think best behalf of me", after "Pls decide for em all i wnmated is fast". His freeze word was given on the condition
that the record holds only these three decisions and the text they need, and that a model that did not write it approves it.
The freeze of this record holds with that approval. Its words stand in the text with the mark "(ADR-0062)".
**What changes for you:** M1 can be signed without the four figures that the capability spike measures and without your risk
settings. The three tasks that need the spike's figures are built in M2, before any order is sent to a paper account. Your risk
settings are due before the first automated entry on a paper account, and no agent proposes or invents a figure for them.
Recording of real days can start before the broker tests of orders are finished, and research on your own data can run while
M2 is built. No screen, setting, limit or default changes, and no gate before an order, before live money or before a strategy
approval moves.
**Changes what an order means:** no. **Changes who decides:** no. **Changes durability:** no. **No requirement, state,
transition, reason code, event, crate or setting changes.**
**Amends:** the M1 task list (R8; P45 and the note under the rounds of §5; M1-16, M1-30, M1-61, M1-90, M1-91, M1-92 and
M1-96 in §6; §7; §8; §9;
§11); 27 (its head, §1 under the table and the marker row "Milestone done", §2 rows M2 and M3); §7 I of the M1b task list;
`CLAUDE.md` §2; the register (the index row, the due date of D-41, D-88 to D-91) and the head of 00. **Keeps unchanged:**
every exit criterion of 27 §2, all of 27 §3, the wording of REQ-G-011, REQ-RSH-006, REQ-RSH-007 and REQ-MD-024, 18 and its
open figures, 31 §6, 32, 33, and every row of ADR-0037 §B.
## The problem
1. **M1 waits for the spike.** M1-90, M1-91 and M1-92 build the wait for a market sell and the further rounds of the stop
   ladder (13 §5b), the slow retry of a protective sell (13 §3a) and the largest age of the Greeks (12 §2, §4). Their four
   figures (`ladder.market_order_wait_ms`, `ladder.round_pause_ms`, `protection.slow_retry_s`, `md.greeks_max_age_ms`) are
   open in 18 and come from runs of M1b. §7 of the M1 list says that M1 cannot be signed without them. M1 reaches no broker,
   so the sign-off waits for figures that no M1 trade can use against a broker.
2. **The risk settings are due before M1 ends.** D-41, CR-66 and CR-67, with the four limits that the comparison with V1 found
   without a figure, are due before the sign-off M1-97. In M1 every entry is simulated; the first entry that a broker sees is
   an automated entry on a paper account in M2.
3. **The order of 27 makes the first recorded day late.** 27 §2 lets M3 start only when M2 is done, and 27 §1 allows one
   active milestone at a time, with M1b beside it. M2 starts only when M1 and M1b are both done. M1b is done only when every
   row of 31 has its result, the order runs RUN-17 to RUN-20, the combination run and the tastytrade and DXLink runs included
   (31 §8, M1b-35 to M1b-39). ADR-0037 §B says that a task list reaching its date without the text of its rows is not ready
   for approval, and the M2 list rests on six records, several of which wait for those order runs. Read as written, the
   first recorded day comes after the last broker test of M1b and after all six records, and research on the owner's data
   comes after the last exit criterion of M2. Recorded days cannot be hurried: the exit of M2 needs ten of them, and every
   study and forward record needs real days.
## The decision
1. **M1-90, M1-91 and M1-92 move to the M2 task list** (D-88), as M1-93 and M1-94 move when unanswered. They are built there,
   with their figures and their tests, before any order is sent to a paper account. M1's exit criteria, the full run M1-96
   and the sign-off M1-97 no longer depend on them. Until they are built the frozen text for an open figure stands (18
   §Open figures): no code, test or draft carries a guess in place of a figure. In M1, on the simulator, the stop ladder
   therefore has no wait for its market sell and no further round, a protective sell in SLOW_RETRY gets no slow try and
   shows "—" as the time of the next try (13 §3a, ADR-0057), and no check of the age of the Greeks is built. A ladder held
   after a second refusal has no release in M1, because T-FSM-279 is its only one: it stays held, with CRITICAL
   `position.exit_not_closed`, until the session closes or the position is flat. Nothing in M1 reaches a broker. The parts
   of scenarios 83, 86 and 100 that need none of the four figures stay in M1 with the tasks that build them: of 83 all but
   the slow tries (M1-30), of 86 the day without a series (M1-16), of 100 all but the ladder between two rounds (M1-61).
2. **The owner's risk settings are due before the first automated entry on a paper account in M2** (D-89), no longer before
   M1-97. They are D-41, CR-66 and CR-67, and beside them, without a figure, the four limits that the comparison with V1
   found: trades per day, a pause after losing trades, a pause after repeated rejections, a limit per direction. **No agent
   proposes or invents a figure.** Each figure is the owner's own words. Until he has given them, no automated entry is sent
   to a paper account. M1 keeps the defaults that 18 holds, as R8 of the M1 list says.
3. **The order after M1** (D-90).
   1. **M3's research may run beside M2.** M3 starts when M1 is done, its task list is approved, and the owner's historical
      data set is registered in `research/datasets.toml` with its licence row of 31 §6 answered as VERIFIED (REQ-MD-024,
      32 §2). M3 is signed off only after M2 is done. Its exit criteria do not change.
   2. **M2's first part may start before M1b is done.** It holds the IBKR market data, the history keeper, the recorder,
      the link of the paper account for prices, and the second code of the sign-in. It holds no order path, and the
      architecture test refuses an execution venue in `adapters/ibkr` until the second part's gate. It starts when M1 is
      done and these results of M1b are in: the IBKR cells T-CONF-014, T-CONF-015, the read side of T-CONF-016, and
      T-CONF-021 to T-CONF-028 in 31; the two IBKR licence rows of 31 §6 answered; the owner's choice of the data provider
      for M2 and of the client library (D-06); and the decision record of M1b's results for those rows, frozen (M1b-37 for
      that part). Every other task of M2 starts only when M1b is done, as 27 §2 says.
   3. **The M2 task list may be approved in two parts.** The first part holds the tasks of point 2 and is ready for approval
      when the rows of ADR-0037 §B, D-64 and the records that its tasks rest on are written and frozen. The second part
      holds every other task and is ready when the rest are. The milestone starts with the approval of its first part; no
      task of the second part starts before that part is approved. REQ-G-011 keeps its wording and reads this way, and so
      does ADR-0037 §B: a row due before the M2 list is due before the part whose tasks rest on it.
   4. **`CLAUDE.md` §2** names, beside M1b, M3 (point 1) as what may run beside the active milestone, on its own approved
      list. The first part of M2 (point 2) is the active milestone itself and needs no such sentence.
## What does not change
- **The forward minimum.** A strategy version needs `research.forward_min_sessions` sessions and
  `research.forward_min_trades` trades forward, in Dry Run or on paper, on live data (REQ-RSH-007, 32 §4 step 7). Nothing
  here shortens it. Approval is per version (16 §8): a version that research changes starts its count again.
- **No strategy goes live on a backtest or a model** (27 §3, REQ-RSH-006). A study of the owner's data is a study; it is
  never forward evidence.
- **Every exit criterion of M1 and M2,** the ten recorded sessions, the conformance cells and the round trips on paper
  included.
- **The order after M3.** M4 starts when M3 is done; M3 is done only after M2. MP comes after M6, and no live automated
  entry of M7 starts before MP is done (D-81, ADR-0060). IBKR live orders, certification included, wait for M7 (27 §3).
- **The licence rule.** The recorder writes IBKR data only when its storing row of 31 §6 is VERIFIED (REQ-MD-024). If it
  is not, the first part of M2 records nothing and point 2 of decision 3 brings no earlier day.
- **The figures.** The four open figures of 18 stay open, and the risk settings stay the owner's. This record gives none.
- **The owner's target of a first smallest-size real-money trade in late February 2027** is his target, not a date of
  this record. It moves no gate.
## Considered and not taken
- **Keep M1-90 to M1-92 in M1.** The sign-off would wait for runs of M1b that no M1 trade needs, because M1 reaches no
  broker.
- **Keep the risk settings due before M1-97.** They size simulated entries only until M2; the first entry a broker sees
  is the first automated entry on a paper account, and they are due before it.
- **Keep 27 as it is.** The first recorded day would wait for the order runs of M1b, the tastytrade and DXLink runs and
  all six records, and research would wait for all of M2. It lowers no exposure, because no part of point 2 can send an
  order, and it costs real days that cannot be recorded later.
- **Start M3 before M1 is done.** M3 builds on M1's wiring of a backtest (33 §4) and on M1's replay of the recorder's
  format; without M1 it would build on code that still changes.
- **Let M2's first part also place paper orders.** The order rules rest on rows that M1b has not run yet (T-CONF-001 to
  T-CONF-013, T-CONF-032, T-CONF-033); building on them before their results would be building on documentation alone.
- **Approve the whole M2 list at once, later.** Then point 2 brings nothing, because the list could not be approved
  before the order runs.
## Consequences
- **The M2 list holds M1-90 to M1-92** with their rows, figures and tests, among the tasks that come before the first order
  on a paper account, and the search of M1-36 is run again with them. M1-93 and M1-94 go with them if unanswered.
- **The sign-off of M1** waits for no figure: the full run M1-96 runs every scenario of §9 that M1 builds. Scenario 82,
  the slow tries of 83, the old Greeks of 86 and the ladder between two rounds of 100 move to the column of later
  milestones; the rest of 83, 86 and 100 stays in M1.
- **Two lists are open at once:** M2's and M3's. One implementer per module stays (`CLAUDE.md` §4). Both lists touch
  `runtime`; each package changes only the files its tasks name, and when packages of both lists change one file, the
  second to merge joins them, as rule 7 of the M1 list says.
- **M3 needs no code of M2.** 33 §3 converts a vendor data set once into the recorder's format of 10 §9 by a registered
  converter; that format is frozen and M1 reads it already.
- **The recorded days as the locked data.** 32 §3 fixes the split of each hypothesis at registration, so a hypothesis can
  name the days that M2 records as its out-of-sample range without any change of text. The M3 list says how each
  registration does it.
- **What the owner's data can support** is decided by 32 §2 and its quality checks, run before any study: vendor, real bid
  and ask or prices from a model, gaps, licence. 32 §2 names no kind for option prices that a model made. The M3 list raises
  it before a study uses such prices; until then they support what underlying bars support and no profit figure.
- **The first part of M2 cannot be approved before M1b's market-data run** (RUN-21A to RUN-21H, M1b-21) has run, been
  reviewed and written into 31, and before the owner has answered the IBKR licence rows.
- **The second part waits for the order runs** RUN-17 to RUN-20E and the records that rest on them. Forward paper trading
  therefore cannot start before those runs, whatever the order of building.
- **M1b reports twice.** M1b-35 to M1b-37 run once for the rows of point 2 and once for the rest. No run and no task is
  added to the M1b list.
## The changed words
**The M1 task list.**
- R8. *Old:* "You confirm them before M1 ends (D-41, CR-66, CR-67)." *New:* "You confirm them before the first automated
  entry on a paper account in M2 (D-41, CR-66, CR-67; D-89, ADR-0062)."
- §5, P45, column Needs. *Old:* "All before it; P47 with M1-92 only". *New:* "All before it except P46, P47 and P48
  (ADR-0062)". Under the rounds, a note: P46 is not built in M1, P47 holds M1-94 alone, and the counts and rounds below
  are those of the list as approved, P46 included.
- §6, M1-90, M1-91 and M1-92 begin with "**On the M2 list (D-88, ADR-0062),** built there before any order is sent to a
  paper account." Their scenarios name only the parts that need their figures: scenario 82 and of 100 the ladder between
  two rounds (M1-90), of 83 the try every `protection.slow_retry_s` (M1-91), of 86 the old Greeks (M1-92). M1-16, M1-30
  and M1-61 take the rest of 86, 83 and 100, marked "(ADR-0062)". M1-96, column Needs. *Old:* "Every task except M1-67, M1-93, M1-94 and M1-97". *New:* "Every task except
  M1-67, M1-90 to M1-94 and M1-97 (ADR-0062)".
- §7, the rows of the three figures of the ladder and protection, of the age of the Greeks and of the risk settings, and the
  first two sentences under the table, as decisions 1 and 2 say, with the scenarios split as above.
- §8, a new point: the four rules of M1-90 to M1-92 with their parts of the scenarios and their rows go to the M2 list, and
  a ladder held after a second refusal stays held in M1.
- §9: T-FSM-258 but for its part "at once", 262 and 304 (Protection), T-FSM-279, 284 and 287 (Stop ladder), scenario 82,
  the slow tries of 83, the old Greeks of 86 and the ladder between two rounds of 100 move to the column of later
  milestones, marked "(M2, ADR-0062)"; the rest of 83 goes to M1-30, of 86 to M1-16 and of 100 to M1-61.
- §11, the risk of the measured figures: they no longer hold up the sign-off.
**27.**
- Head, the last two sentences. *Old:* "atomic tasks are written for the next milestone only, in `docs/proposals/`, and
  the milestone starts when the owner approves them (REQ-G-011). The capability spike M1b is the one exception: it is outside
  the product code, has its own list and runs beside M0 and M1 (ADR-0036)." *New:* "atomic tasks are written for the next
  milestone only, in `docs/proposals/`, and the milestone starts when the owner approves them (REQ-G-011). A list may be
  approved in parts; the milestone starts with its first part, and no task of a later part starts before that part is
  approved (ADR-0062). There are two exceptions. The capability spike M1b is outside the product code, has its own list and
  runs beside M0 and M1 (ADR-0036). M3's list is written and approved when M1 is done, and M3 runs beside M2 (ADR-0062)."
- §1, marker table, row "Milestone done", column Unlocks. *Old:* "The next milestone's task list". *New:* "The next
  milestone's task list, except where a decision record unlocks it earlier (ADR-0062: M3's list on M1 done)".
- §1, the sentence under the table. *Old:* "One milestone is active at a time, with M1b beside it as §2 says." *New:* "One
  milestone is active at a time, with M1b beside it as §2 says, and M3 beside M2 (ADR-0062)."
- §2, row M2, column Entry. *Old:* "M1 done; M1b done". *New:* "M1 done; M1b done. Its first part, which holds no order
  path, starts on the results of M1b that ADR-0062 names".
- §2, row M3, column Entry. *Old:* "M2 done; data sets and their licences recorded in `research/datasets.toml`". *New:*
  "M1 done; data sets and their licences recorded in `research/datasets.toml` (ADR-0062)". Column Exit criteria, added at
  its end: "; M2 done".
**The M1b task list, §7 I.** One sentence before the table: M1b-35 to M1b-37 run once for the rows that the first part of M2
needs and once for the rest; no run and no task is added.
**`CLAUDE.md` §2.**
- The sentence on M1b. *Old:* "The capability spike M1b is the one piece of work that may run beside the active milestone,
  on its own approved task list and outside the product code." *New:* "Two pieces of work may run beside the active
  milestone, each on its own approved task list: the capability spike M1b, outside the product code, and from M2 on, M3
  beside M2 (ADR-0062)."
- The sentence on Rust code. *Old:* "**Rust code is written only inside a task of the approved list of the active
  milestone, in its order.**" *New:* "**Rust code is written only inside a task of the approved list of the active
  milestone, or of M3's list while M3 runs beside M2 (ADR-0062), in that list's order.**"
- The sentence on the freeze names this renewal (D-91).
**The register.** The due date of D-41 becomes "before the first automated entry on a paper account in M2 (D-89)". The
dates "before M1 ends" and "M1 exit" for D-41, CR-66 and CR-67 in the comparison register (§7, §14) and in Part C of the
decision sheet of 2026-12-24 read this way; those accepted documents are not edited.

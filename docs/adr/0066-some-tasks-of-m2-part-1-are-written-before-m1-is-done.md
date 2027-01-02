# ADR-0066 — Some tasks of M2's first part are written and reviewed before M1 is done; none merges before M1-97
**Status:** Proposed, not frozen. Draft of 2027-01-01 (decision D-95, open). It counts only when a model that did not write
it has approved it and the owner has renewed the freeze with it. Until then `CLAUDE.md` §2 stands as it is: Rust code is
written only inside a task of the approved list of the active milestone, and M1 is the active milestone.
**What changes for you:** while M1 closes, seven tasks of M2's first part can be written and reviewed on their own branches:
the gates, the stand-in gateway for tests, the numbers, the contracts, the earlier calendar years, the second code and its
screens. None of them reaches a broker, and none of them reaches `main` before you sign M1 off (M1-97) and the gates of
ADR-0062 for the first part are met. The other tasks of the first part wait, as today, for the market-data run of M1b, for
IBKR's licence rows and for the connection run. No setting, limit, default or gate before an order moves.
**Changes what an order means:** no. **Changes who decides:** no. **Changes durability:** no. **No requirement, state,
transition, reason code, event, crate or setting changes.**
**Amends:** ADR-0062 decision 3 point 2, for the start of seven tasks only (their merge stays behind the whole of that
point); for those seven tasks, the rule of §1 of the M2 task list (`docs/proposals/2026-12-31-m2-task-list.md`) that a
package starts when its needs are merged and its part is approved, and the need of package Q02 on Q01 for M2-05 to M2-07
(§5 of that list); `CLAUDE.md` §2 (the sentence on the active milestone and the sentence on Rust code); the row M2 of 27 §2
(column Entry); the head and §1 of the M2 list. **Keeps unchanged:** every gate of ADR-0062 decision 3 for a merge and for
every other task of M2, D-94 and when it takes effect, ADR-0065, every other need of the M2 list, every exit criterion of
27 §2, and all of 27 §3.
## The problem
ADR-0062 decision 3 point 2 lets the first part of M2 start when M1 is done and the results of M1b for its rows are in 31.
D-94 approved that part in advance, in effect at those gates. On 2027-01-01 none of them holds: the last M1 tasks, the full
run M1-96 and the sign-off M1-97 are open; RUN-16A stopped at its step 5, RUN-16B and RUN-21A to RUN-21H have not run; the
two IBKR licence rows of 31 §6 are not VERIFIED; ADR-0065 is not frozen. Until they hold, no task of M2 is written, and the
engine places of the M2 list stay empty although several of its tasks need no result of M1b and no open task of M1.
## The decision
1. **Seven tasks of part 1 may be written and reviewed now,** each only after ADR-0065 is frozen. This amends ADR-0062
   decision 3 point 2 for their start; their merge waits for the whole of that point (point 2 below). What their writing
   needs is met without a result of RUN-21, without any other result of M1b and without an open task of M1:

   | Task | Why it can be written now |
   |---|---|
   | M2-01, the gates of part 1 | It needs no task. A1 points 4 and 17 of ADR-0065 hold without a result. Its line for `ibapi` rests on the owner's answer "3 yes", given provided that RUN-21 passes: if M1b-36 chooses a client of our own, the line for `ibapi` and the exception for `time-tz` leave the branch before it merges |
   | M2-02, the stand-in gateway | It needs no task. It speaks the gateway's protocol as IBKR's documentation gives it, and plays silence, a break, a late answer, a second answer and a restart without any result. Its last check, one sequence for each row that M1b showed, is made again on its branch when those results are in 31, before it merges |
   | M2-05, the numbers | It needs no task. F1 point 4 holds without a result. The markers of "no value" come from IBKR's documentation until RUN-21B (ADR-0065 §Runs), and its branch is compared with RUN-21B's evidence before it merges |
   | M2-06, the contracts | It needs no task. 05 §1 and §1b and 11 §1 and §2 give the mapping; its tests play the stand-in of M2-02. The cell T-CONF-014 is run under the adapter by the program of PAPER-1 (M2-21), later |
   | M2-07, the earlier calendar years | It needs no task and no run: F1 point 3 computes the first date from the catalogue and 11 §4, and the holidays come from the exchange's own lists |
   | M2-17, the second code | It needs M2-01 (package Q06 needs Q00). Record D of ADR-0065 needs no run and no figure. It builds on the sign-in that M1 built and merged (M1-69, M1-108) |
   | M2-23, the second code on the screens | It needs M2-17 (package Q10 needs Q06). The Login page and the section "Sign-in" of Config already read the engine |

   For these seven tasks two rules of the M2 list read differently, for writing and review only. A need approved on its
   branch is enough to write on, where §1 of the list asks that it be merged, and the part need not be approved in effect
   (D-94). Package Q02 needs Q01: for M2-05, M2-06 and M2-07 that need is met by M2-02 alone, whose stand-in their tests
   use, while M2-03 and M2-04 wait. If the writing of one of them needs the declaration of M2-03 or the connection of
   M2-04, it stops at that point and waits with them. Nothing merges before its needs: M2-01 first, M2-05 to M2-07 after
   M2-02, M2-03 and M2-04, M2-17 after M2-01, and M2-23 after M2-17.
2. **Nothing of M2 merges to `main` before the owner's M1-97.** The first merge of M2 also waits, in full, for every gate of
   ADR-0062 decision 3 point 2 and for D-94 to take effect (point 3 of that decision): the IBKR cells T-CONF-014,
   T-CONF-015, the read side of T-CONF-016 and T-CONF-021 to T-CONF-028 run, reviewed and written into 31 (RUN-16A,
   RUN-16B and RUN-21A to RUN-21H); the two IBKR licence rows of 31 §6 answered; the owner's choice of the data provider for
   M2 and of the client library (D-06, M1b-36); the decision record of M1b's results for those rows, frozen (M1b-37 for that
   part); and ADR-0065 frozen. It waits as well for the three items that §7.1 of the M2 list names from M1: the rule for a damaged log file,
   the decision record on damaged database files, and the code of its own for the block of the net. A branch whose review
   is approved before then waits, unmerged.
3. **The other tasks of part 1 wait as the M2 list says.**
   - **For RUN-21A to RUN-21H:** M2-03 (the lines and the history pacing it declares, and T-CONF-020 from RUN-20E), M2-08
     (RUN-21A to 21C, 21E, 21H), M2-09 (the number of lines of RUN-21D, a figure), M2-11 to M2-13 (the pacing of RUN-21F
     and 21G), and M2-21 (the rows 021 to 028).
   - **Because a task they need waits:** M2-10 (package Q03 and M2-19), M2-14 (package Q04), M2-15 and M2-16 (package Q05
     needs Q03), M2-18 and M2-19 (package Q07 needs Q01; M2-19 also needs the choice of the price broker of M1b-36), M2-20
     (package Q08 needs Q03), M2-22 (package Q09 needs Q07: its browser tests play answers recorded from the engine of
     M2-18; its text is in ADR-0065, points 5, 12, 13 and 16), and M2-24 (M2-18, Q04, Q05).
   - **For RUN-16A:** M2-04. Its row says "after RUN-16A", and the three figures of its keep-alive come from RUN-16A step 7
     (ADR-0065 A1 point 8).
   - **For the licence rows of 31 §6:** M2-15 writes nothing until the storing row is VERIFIED, and PAPER-1 (M2-25) and
     the ten recorded days (M2-26) need both rows and every task before them.
4. **Branches start from `main` and are rebased after M1's last merge.** Each task's branch starts from the head of `main`
   on the day its writing begins. When the last pull request of M1 has merged, every M2 branch is rebased onto `main`, its
   gates run again on the rebased head, and the reviewer reads what the rebase changed. Where an M1 change and an M2 branch
   touch one file, the M1 change stands and the M2 branch joins them (rule 7 of the M1 list).
5. **Apart from the start of point 1, the rules of work of M1 hold unchanged.** One developer and one reviewer of another session per package, test first,
   the gates of `CLAUDE.md` §6 with their output recorded, every required check of CI green on the exact head before a
   merge, and every heavy run through the limiter of the owner's computer. When the computer is full, M1's work goes
   first. No test and no CI job reaches a broker (rule 2 of §4 of the M2 list).
## tastytrade and DXFeed stay in M5
This record moves neither. The owner may ask for a separate record that moves the tastytrade adapter and the DXFeed data
(DXLink) of M5 earlier. Its cost in plain words: 27 §3 keeps tastytrade out of M2, so a gate moves and needs a freeze; the
tastytrade and DXLink runs of M1b must run first and their rows and licence rows be answered; the libraries for tastytrade
and its messages need a record, because M2-01 refuses them; a second adapter with its own conformance cells is written by
the same few sessions on the same computer, so the IBKR paper work of M2 comes later; and the owner's tastytrade sign-in
enters the keychain earlier.
## Considered and not taken
- **Wait for M1-97, as ADR-0062 says.** The engine places of the M2 list stay empty for the days M1 still needs, and the
  seven tasks above need nothing that those days bring.
- **Merge the seven tasks after M1-97 but before RUN-21.** It would move a gate of ADR-0062 and gain little: the chain to
  the first recorded day waits for RUN-21 and the storing row in any case.
- **Write M2-04 now from IBKR's documentation.** Its row waits for RUN-16A, and its keep-alive has no figure; code written
  before the run would be written again after it.
- **Write every task of part 1 now.** M2-09 and M2-11 to M2-13 have no figure (rule 6 of §4 of the M2 list), and the rest
  would rest on documentation alone, as ADR-0062 refused for orders.
## Consequences
- If RUN-21 fails and M1b-36 chooses a client of our own, M2-01, M2-05 and M2-06 are changed on their branches before they
  merge, and one package comes before Q01 (§7.1 of the M2 list). The cost is work, not exposure.
- Reviews approved before M1's last merge are read again for what the rebase changed.
- On 2027-01-01 the owner asked for a review and hardening pass after M1's sign-off, **before M2 code**. This record writes
  M2 code on branches before that pass, so for the seven tasks it reverses the order he asked for. The pass still runs after
  M1-97, and the branches are rebased onto its fixes. Question 2 asks him whether that is acceptable.
## Question for the owner
1. **The freeze word** for this record, after a model that did not write it has approved it. Its first task can begin only
   once ADR-0065 is frozen too.
2. **You asked for the review and hardening pass before M2 code. This record writes M2 code on branches before that pass.
   Is that acceptable, and should M2's first merges wait for the fixes you approve?** Proposal: yes to both; the M2 branches
   are rebased onto those fixes as point 4 says. If the first answer is no, this record is withdrawn and the seven tasks wait
   for the pass.
## The changed words
Each new sentence replaces the old one; none is added beside it.
**`CLAUDE.md` §2.**
- The sentence on the active milestone. *Old:* "**M1 is the active milestone**: only the tasks of that list are worked, in
  its order (`docs/spec/plan/27-roadmap.md`)." *New:* "**M1 is the active milestone**: only the tasks of that list are
  worked, in its order (`docs/spec/plan/27-roadmap.md`), and beside them the seven tasks of M2's first part that ADR-0066
  names, written and reviewed on branches; none of them merges to `main` before the owner's M1-97 and every gate of
  ADR-0062 decision 3 point 2."
- The sentence on Rust code. *Old:* "**Rust code is written only inside a task of the approved list of the active
  milestone, or of M3's list while M3 runs beside M2 (ADR-0062), in that list's order.**" *New:* "**Rust code is written
  only inside a task of the approved list of the active milestone, of the seven tasks of M2 that ADR-0066 names while M1
  closes, or of M3's list while M3 runs beside M2 (ADR-0062), in that list's order.**"
- The sentence on the freeze names this renewal (D-95).
**27 §2, row M2, column Entry.** *Old:* "M1 done; M1b done. Its first part, which holds no order path, starts on the results
of M1b that ADR-0062 names". *New:* "M1 done; M1b done. Its first part, which holds no order path, starts on the results of
M1b that ADR-0062 names; seven of its tasks may be written and reviewed on branches before M1 is done and before those
results are in, and merge only after both (ADR-0066)".
**The M2 task list, its head.** *Old:* "By ADR-0062 decision 3 point 2 no task of part 1 starts before M1 is done and the
results of M1b that it names are in 31." *New:* "By ADR-0062 decision 3 point 2 no task of part 1 starts before M1 is done
and the results of M1b that it names are in 31, except the seven that ADR-0066 names: M2-01, M2-02, M2-05, M2-06, M2-07,
M2-17 and M2-23 may be written and reviewed on branches before, each after ADR-0065 is frozen, and none merges before
M1-97 and every gate of that point."
**The M2 task list, §1.** *Old:* "A bundle is an order of delivery, not a barrier: a free place takes the next package whose
needs are merged and whose part is approved." *New:* "A bundle is an order of delivery, not a barrier: a free place takes
the next package whose needs are merged and whose part is approved. For the seven tasks that ADR-0066 names, a need approved
on its branch is enough to write on, M2-05 to M2-07 are written on M2-02 alone, and each merges only after its needs and the
gates of ADR-0066 point 2."
## Verification
The record is a document. `node scripts/check-spec.mjs` checks its form and its references. Its rule is kept when `main`
holds no commit of an M2 task before the merge of M1-97 and before the cells, rows and records of point 2 are in, and each
early branch names its task of the table above.

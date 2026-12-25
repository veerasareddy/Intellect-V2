# ADR-0035 — Corrections after the line-level audits

> **Amended by ADR-0041 on 2026-12-24** (owner decisions D-46 and D-50): both transitions of step 4 are wider. NOT_SENT (T-FSM-233) also takes a create the trading core withdraws, and only a create. A query that shows the old terms of a change (T-FSM-232) leaves the change unsettled. The owner renewed the freeze with that record the same day (D-61). Where the two differ, the later record wins.

**Status:** Accepted — owner decision D-43, 2026-12-23 ("Apply as recommended": change register
rows CR-17 … CR-29 of `docs/proposals/2026-12-23-v2-rescope.md` §10, except CR-24, which stays
open).
**Amends:** ADR-0029 (age of the account summary), ADR-0031 (constraints on tables that record
broker facts), ADR-0027 (two more hypotheses). Changes owner decision D-22. Confirms D-05.
**Keeps unchanged:** ADR-0012. The single-sell rule stays strict.

## Context
After the owner accepted the rescope (D-40), four line-level audits compared the updated
specification with documented broker behaviour, with the built Studio, with every call the UI
makes, and with its own ledger arithmetic. They found thirteen issues that the sixteen accepted
rows did not cover. Six were rated high: one would have refused every IBKR entry, one counted
money twice. The owner accepted the recommendations for twelve of them. Broker facts named here
come from documentation; milestone M1b confirms or corrects them (31).

## Decision
1. **The account summary has one age limit per venue (CR-17).** The single 5-second limit is
   replaced by a limit per venue, shipped with a value above the venue's documented refresh and
   replaced by the refresh measured in M1b (T-CONF-031). Between two summaries the RiskAuthority
   lowers the last equity by every loss realized since and adds no gain. A summary older than its
   limit blocks new entries on that account with `BROKER_SUMMARY_STALE` (30 §3, 18).
2. **An order keeps the list of its host ids (CR-18).** tastytrade is documented to return the
   order id only in the reply to the submit, and to issue a new id on a replace. M1b certifies
   whether it echoes a client reference. If it does not, the adapter keeps one submit in flight
   per account and resolves a lost reply by comparing the venue's orders with the journal before
   the next submit. Until then the order is UNKNOWN and its ExposureKey stays blocked (05 §1a, 08).
3. **A broker cancel-replace still counts as two sells (CR-19).** ADR-0012 is not relaxed.
   tastytrade changes protection by cancel, confirm, place. Counting a certified broker replace as
   one sell is left open and is looked at again with the M1b evidence (13, 31 §4).
4. **Two transitions are added and six broker behaviours are listed for M1b (CR-20).** A
   REPLACE_PENDING order with no confirmation inside its timeout is queried. An order refused
   before any send reaches a terminal state that releases its risk reservation (08, 30 §5). The
   behaviours to verify, each with its capability row and the engine rule that depends on it, are
   in 31.
5. **Delivered stock is opened at the settlement price (CR-21).** On exercise or assignment the
   option lot closes at intrinsic value, cash moves at the strike, and the stock lot opens at the
   strike plus or minus that intrinsic value in its own position account. Intrinsic value is
   counted once (09 §5a).
6. **A broker fact is always recorded (CR-22).** Tables that record what a broker reported carry
   no foreign key and no check that such a fact could break. A fact that matches no known order
   or trade is stored, handled as EXTERNAL or UNRESOLVED (REQ-A-023) and blocks its ExposureKey.
   It never fails the commit. The constraints that remain assert the engine's own output (10 §3).
7. **Ledger and storage corrections (CR-23).** Receipts are append-only revisions. A buy that
   closes a short lot has its posting row. A FINAL receipt states what it shows when fees are
   late. The contract identity used on an order is journaled with the order. Recordings are not
   in the backups. A spread-level table exists. Wealth postings carry structure and lane. Fee
   entries carry the ExecKey. Stored money is checked to fit 64 bits. The journal records that a
   password changed, never its hash. The worked example of 09 §7 is corrected (09, 10).
8. **Evaluator rules are stated (CR-25).** Volume conditions are refused at Validate on an index.
   A series is current only when its newest completed bar is the bar of the latest bucket that
   has ended; no number of frames is tolerated. Equal strike distances take the lower strike. A
   trade window excludes its end (11 §4, 12 §2, §4, §9.2, §10). The frozen mock tolerates three
   frames and lets "falling" pass on a flat line; neither is carried over.
9. **The automated spread lane is not in V2.0 (CR-28).** This is D-05 as signed. REQ-SPR-009 and
   REQ-DRY-007 are retired and the three `spread.auto_lane.*` settings are removed. Manual spreads
   stay (14 §8, §10).
10. **A trade has one target (CR-29).** Partial targets T1/T2/T3 and a trailing stop are not in
    V2.0. They are registered as hypotheses (32 §7) and return only with a study that supports
    them and an ADR. This changes D-22.
11. **Three UI items leave the screens (CR-26).** The Wealth reset preview and the Wealth Verify
    dialog are removed with the Wealth work of M6. The 0DTE flow panel of the Dashboard is not in
    V2.0: no requirement covers it and it needs an option trade tape. It returns only with a
    requirement the owner asks for (`docs/ui/PAGES.md`, `docs/ui/CONTRACT-MAP.md`).
12. **The alert key table no longer pairs keys with tests by position (CR-27).** The mapping is
    written with the M6 task list (17 §8).

**Open: CR-24.** V1's live EMA cross, its four trigger modes, soft fan, EMA 8 minimum slope,
SMA 18 slope, cross-retest and the zone condition have no primitive in the catalogue (12 §2).
Each is added, with truth tables and a registered hypothesis, or dropped. The owner and Astra
decide per item, and the answer to question Q5 is needed first.

## Consequences
- An IBKR entry is no longer refused only because the broker refreshes its summary slowly. The
  price is equity that can be up to one refresh old, corrected downward by the engine's own
  realized losses and never upward.
- A tastytrade protection change has a window with no working sell, bounded by
  `protection.replace_gap_max_ms` (13). It is measured in M5.
- A defect in the engine's ordering can no longer stop a real fill from being recorded.
- The first release has fewer exit and entry features than V1: one target, no trailing stop, no
  automated spreads. Each can return with evidence.
- No UI code changed. The removals are tasks of M1 and M6.

## Alternatives rejected
- **Counting a broker replace as one sell now.** It rests on a broker guarantee nobody has tested.
- **Keeping foreign keys and adding a fuzz test.** The test lowers the chance of the failure; it
  does not remove the consequence, an unrecorded fill.
- **Writing the partial-target and trailing-stop requirements now.** It adds order states and
  tests for behaviour no study supports.

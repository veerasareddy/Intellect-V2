# P07: the account as one function, and the order machine (M1-22, M1-100)

Read first: `common.md` beside this file, then your rows in `docs/proposals/2026-12-24-m1-task-list.md`, its rule 10 in §4, and the
sections they name, in full: 04 §4 and §5; 06 L1; 08 "Order"; 13 §5a. Read also the rows that build on yours (M1-23, 24, 25, 27, 36), so
that your places fit what they will do. You are the one implementer of `trading/account` with its entry function, and of
`trading/account/orders`.

- Copy: `<old scratch folder>/m1/p07`. For a comparison, the untouched tree: `…/m1/base-2`.
- Build folder: `…/m1/target-b7` as `CARGO_TARGET_DIR`.
- Report, kept current from the first hour: `…/m1/p07-report.md`. Whoever goes on needs nothing else.
- Order: M1-22, then M1-100. After each task: tests, break trials, the report, one message to the lead, who has it reviewed. Go on with
  M1-100 without waiting for the review of M1-22.

## What is there already

The types are those of M1-03: `core/trading_types`, `core/event`, `core/ports`, `adapters/venue`, and `trading/risk/intent.rs`. Their readings stand in
`…/m1/p03-report.md`, sections "The first review of M1-03, and what stands now", "Agreements with the lead", "Readings taken", "Open, for others" and "The events".
A type that you have to change is told to the lead before you change it: the types of the contract for the screens (M1-06) stand on them and are
nearly merged.

## Agreements that are not in the rows

1. **One function owns the whole.** It takes the state and one event and gives the new state, the records to write and the commands that may
   leave once those records are durable. The ledger, protection, ladder, shields and window get a named place in it and nothing more: no
   placeholder logic and no trait with one implementer. Say in the report how M1-23 to M1-36 hang in.
2. `DurableCommand::after_durable_record` may be named only in the trading core; the gate checks it.
3. `OrderAcked` means "the venue says this order works, with these terms". Its outcome is `Works`, `ChangeRefused`, `ChangeUnsettled` or
   `IncreaseNeverTookEffect`. A fifth case, a decrease that is confirmed when the fills have reached it already, waits for a row in 08 (M1-36): do
   not invent it, but say in the report what your machine does then. It must not lose a fill and not claim an end.
4. T-FSM-361 (ADR-0050): an order ends when all of its smaller total has filled only if the venue confirms the pending or unsettled change to that
   total, or shows it in force. An increase that is still open never ends an order by itself.
5. 10 §3 says that a venue's id is written "as it arrived". An id in a report that changes no state waits for the order's next record. A text for
   that is collected for the next ADR.
6. A reason code whose name the specification has already gets its entry in 05 §5 and `core/reason.rs` from the task that builds its refusal path
   (D-70): the entry goes into the last table of 05 §5, at the end, and at the end of the list in the code. Yours could be `INTENT_EXPIRED` and `INTENT_VOID`; not
   `SUBMIT_UNANSWERED` and `CHANGE_UNANSWERED`, unless your rows need them. Tell the lead the name before you write one that the specification lacks.
7. The search over the events is exhaustive up to a bound that you name, and written by hand; no new dependency. It runs in a few seconds in `cargo
   test`; a deeper bound may stand behind `#[ignore]` with its command in the report.
8. What the machine does not know stays unknown. An acknowledgement is no fill; a silence is no refusal; a cancel that was sent is no end.

## What to hand over

For each task `cargo xtask check` on your copy, one break trial for each test, and in the report: what each test proves, one table from each row
of 08 that is yours to its test, what did not run, and every place where two sections of the specification disagree.

Beside you P05 writes `adapters/sim`, and later P06 writes `market`. Shared files: the lock file, `Cargo.toml`, `trading/lib.rs`, `core/reason.rs`,
05 §5. Change there only your own lines.

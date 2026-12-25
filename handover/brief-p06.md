# P06: quotes (M1-10), bars (M1-11), indicators (M1-12)

Read first: `common.md` beside this file, then your rows in `docs/proposals/2026-12-24-m1-task-list.md` and the sections
they name. You are the one implementer of `market/quotes`, `market/bars`, `market/indicators`, `storage/market_db`,
`storage/migrations/market`, `testdata/golden` and `xtask/golden`.

- Copy: `<old scratch folder>/m1/p06`. Build folder: `…/m1/target-b6` as `CARGO_TARGET_DIR`.
- Report, kept current from the first hour: `…/m1/p06-report.md`. Whoever goes on needs nothing else.
- Order: M1-10, then M1-11, then M1-12. All three need only the types of M1-02, which are in your copy. After each task:
  tests, break trials, the report, and a message to the lead, who has it reviewed.
- Beside you P05 writes `market/registry`, `adapters/replay` and `storage/recording`. Shared files (rule 7 of the list): the
  lock file, `Cargo.toml`, `market/lib.rs`, `storage/lib.rs`. Change there only your own lines.

## Agreements that are not in the rows

1. The types are those of M1-02 (`core/market_types`, `core/num`, `adapters/feed`). A type that you have to change is told
   to the lead before you change it. What a feed sends is a `FeedMessage`: of a quote only the side that changed, and an
   open interest or a last price by itself. Nothing may renew the age of a value that the message does not carry.
2. `market` reads no clock and calls no provider. Every time comes with the message or as an argument.
3. **M1-10.** There is one test whether a quote is good enough to act on, and everybody calls it. It judges each side by
   itself: its age, its epoch, and whether the feed has confirmed that it lives. After a new epoch no side of the old one
   qualifies, also when its price is the same.
4. **M1-11.** SQL stands only in `storage`. `market.db` is a cache: it may be deleted and filled again, and no state is read
   back from it as true; the history state of a contract is computed from the bars after every start. Bars of different
   price bases or providers are never merged. The provider `synthetic` stands only in the scratch file of a run (ADR-0049).
   No bar is made up for a bucket without a qualified quote.
5. **M1-12.** A value is carried in trillionths (`Carried`) and read in millionths (`Reading`), with the one rounding of
   `core/num`; no second rounding is written. A divisor that reads as zero gives no value and never zero. The lengths of
   an indicator come from the owner's catalogue (12), so no fixed set of lengths is built; the lengths of 11 §5 are those of
   the shipped content.
6. The definitions of 11 §5 are taken as they stand. The question to the reviewer of the definitions is unanswered; say in
   the report where a definition allows two readings, and which one you took.
7. A golden vector says where each expected value comes from: worked out by hand with its steps, or a public definition with
   its address. Never the older product, and never your own code. `xtask/golden` refuses a vector without that.

## What to hand over

For each task: the gates (`cargo xtask check` on your copy at the end of a task), one break trial for each test, and in the
report what each test proves, what did not run, and every place where two sections of the specification disagree.

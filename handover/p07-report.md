# P07: the account as one function, and the order machine (M1-22, M1-100)

**State: both tasks are written and tested, the break trials are done, `cargo xtask check` is the last line of section 8.**
Whoever goes on needs nothing else than this file and the tree.

- Tree: `<old scratch folder>/m1/p07`; untouched tree: `…/m1/base-2`; build folder: `…/m1/target-b7`, `CARGO_BUILD_JOBS=3`.
- Rules: `common.md` and `brief-p07.md` beside this file.

## 1. The shape

- `Account::step(self, Input, &mut Wiring) -> Result<(Account, Step), IdError>` is the one way to change an account. By value: after an error nobody
  holds a half-changed account. No clock and no id source inside; time comes with the input, ids from the wiring.
- `What`: `Entry` (takes an `ApprovedIntent`, nothing else), `Release`, `Withdraw`, `Report`, `Cancel`, `Change`, `Tick`.
- `Step`: `records` (one item for the journal, in order), `commands` (released in this step, so they leave now), `queries`, `refused`.
- An order holds its command under the EventId of its record. The core answers `Release(EventId)` when the record is durable and its re-check passed, or
  `Withdraw`. Only then does the command stand in `Step.commands`. `Release` or `Withdraw` for an id that holds nothing changes nothing and is the
  refusal `NothingHeld`. `DurableCommand::after_durable_record` is named nowhere in my files.
- An order counts `max(old, new) − filled` until its end is proven. Its reservation follows that number.

## 2. Files (SHA-256)

| File | SHA-256 |
|---|---|
| `crates/trading/src/account.rs` (new) | `e3c500fcadc97430ca9fb8a29aec1a3adac97435b134f12cf2ec00c6d7c3b2ec` |
| `crates/trading/src/account/orders.rs` (new) | `a64939e85a293a89f7741a6a4230812824cf212c84f226866480f4ef9dc842e2` |
| `crates/trading/src/account/orders/search.rs` (new, tests) | `eccc6114edf61854df032ab90b6f1ecfbfd150a53e0de0bd9502ec546e9f4b9e` |
| `crates/trading/src/account/tests.rs` (new, fixture) | `62af2fca7b6d29c2527bb51b24a6d1e234f93bdd90c001ae275905e735effa97` |
| `crates/trading/src/account/tests/create.rs` (new) | `fd41e48fe53c09791e680fe87b64df3721a78a750bf4c2b96a769cad450ee330` |
| `crates/trading/src/account/tests/entries.rs` (new) | `63420d2df7f6ded157ff2b2828c59c72c571ec08d0ab234a2373137877f011d0` |
| `crates/trading/src/account/tests/fills.rs` (new) | `bac282052c24ede478f5a6e51581d0407fc87fc89683f1281c904bfdea16feea` |
| `crates/trading/src/account/tests/cancels.rs` (new) | `1d7a1a2f7af0c454990daa808a856ed9f8a89213325d6db157d753b596a94743` |
| `crates/trading/src/account/tests/changes.rs` (new) | `605ea99859eaab27014642850d2abe025948ed6048c901d991d25cb7b7be5750` |
| `crates/trading/src/lib.rs` (one line) | `37eb7755bf6bb83834dfddf27b6408212ab36cb8c49baf1f3895b7a44613af90` |
| `crates/core/src/trading_types/order.rs` (`SmallerTotalFilled`) | `b43a71fba89921bab5ac0e0cfca8cfe1a814f7f91ceba074ad158ca0ad2af865` |
| `crates/core/src/event/order.rs` (its stored form in a test) | `9a5f2de765c4f0aabdc122f9cd11fccf996a9993b67ae277d813bfda9d6450c2` |
| `crates/core/src/reason.rs` (four reason codes) | `7c3fa4976709f67bcd9ff21b549d9fb6b18010cf6be04455e153c7413541409e` |
| `docs/spec/architecture/05-identities.md` (the same four, end of §5) | `e1d995b595d29d70a313671e50c6b24390a7c2b5dd7e6710302edea661f4ee2c` |

- `desktop/gen` and `desktop/permissions` are also in the tree now: build output of the gate, which git ignores. Do not copy them.
- Dependencies and licences: none added. `Cargo.lock` and `Cargo.toml` are unchanged.
- Changed type of M1-03, agreed with the lead: `AckOutcome::SmallerTotalFilled`, last in the list. It is used in `crates/core` and `crates/trading` only.
  The contract check of the gate passes, so no generated file changes with it.
- Reason codes with an entry from here: `INTENT_EXPIRED`, `INTENT_VOID`, `INTENT_TERMS_CHANGED`, `CHANGE_UNANSWERED`. All four names were reserved.

## 3. Rows of 08 §Order and their tests

| Row | Test (`account/tests/…`) |
|---|---|
| T-A-001 | the three doc tests at `Account`: everybody reads, nobody writes, nobody copies |
| 022 | `create.rs` `t_fsm_022_…` (4), `a_refusal_names_the_venue_…`, `without_an_id_no_step_comes_out` |
| 023 | `create.rs` `t_fsm_023_…` (2); search `t_fsm_023_…` |
| 024 | `entries.rs` `t_fsm_024_…` (2), `a_late_ack_…`, `a_report_is_applied_to_the_order_that_its_ids_name` |
| 025 | `entries.rs` `t_fsm_025_…` (2) |
| 026, 027 | `entries.rs` `t_fsm_026_…`, `t_fsm_027_…` |
| 028 to 031 | `fills.rs` `t_fsm_028_…` to `t_fsm_031_…`, `the_history_repeats_…`, `an_execution_beyond_the_order_…` |
| 032, 033, 034, 035 | `cancels.rs` `t_fsm_032_…` to `t_fsm_035_…`; search `t_fsm_035_…` |
| 036, 245 | `changes.rs` `t_fsm_036_…`, `t_fsm_245_…`, `a_change_of_a_sell_has_its_mark_…` |
| 037 | `changes.rs` `t_fsm_037_…`, `only_a_report_that_names_the_new_terms_…`, `a_late_confirmation_…` |
| 038 | `changes.rs` `t_fsm_038_…` (2) |
| 042, 247 | `entries.rs` `t_fsm_042_…`, `t_fsm_247_…` |
| 146 | `changes.rs` `t_fsm_146_…`; three searches `t_fsm_146_…` |
| 232 | `changes.rs` `t_fsm_232_…` (3) |
| 233 | `create.rs` `t_fsm_233_…` (2); `cancels.rs` `t_fsm_233_…` |
| 243, 244 | `fills.rs` `t_fsm_243_…` (2), `t_fsm_244_…`, `an_id_that_comes_with_an_execution_…` |
| 246 | `changes.rs` `t_fsm_246_…` |
| 248 | `cancels.rs` `t_fsm_248_…` (2) |
| 249 | `cancels.rs` `t_fsm_249_…` (2); `changes.rs` `t_fsm_249_…` |
| 250 | `cancels.rs` `t_fsm_250_…` (2), `an_order_with_a_cancel_on_its_way_…` |
| 252 | `cancels.rs` `t_fsm_252_…` (2); `changes.rs` `t_fsm_252_…` (3) |
| 253 | `entries.rs` `t_fsm_253_…` |
| 256 | `entries.rs` `t_fsm_256_…` (3) |
| 306 | `changes.rs` `t_fsm_306_…`, `an_increase_of_which_a_part_filled_…` |
| 361 | `changes.rs` `t_fsm_361_…` (4); search `t_fsm_361_…` |
| 08 "events that change no state" | `fills.rs` `an_execution_that_completes_an_ended_order_…`; `entries.rs` `a_lost_connection_…`, `other_terms_in_a_report_…` |

The names say what each test proves. Without a row, by decision of the lead: the remembered cancel (`cancels.rs`: `a_cancel_waits_…`,
`a_waiting_cancel_…` (2), `a_refused_cancel_comes_again_…`, `the_cause_that_stands_longest_…`, `a_stronger_cause_…`,
`a_fill_and_its_correction_leave_a_decided_cancel_…`) and the terms of an approval (`changes.rs`: `a_change_that_would_let_an_entry_cost_more_…`).

**The searches** (`account/orders/search.rs`) go breadth first through every order of events against a small model of a venue: commands that arrive, are
refused or get lost, single fills, ends, messages that arrive or get lost, executions that overtake them, answers, late and double `Release` and
`Withdraw`, time that runs out. After every step they compare the account with the venue: never two commands for one record, never less open than can
still fill, an end only when the venue has ended the order, a remembered cancel never lost and never two on the way.

| Search | Bound | States |
|---|---|---|
| `t_fsm_023_…` | 2 contracts, 1 order sync, 4 messages | 1,835 |
| `t_fsm_035_…` | 2 contracts, two causes, 2 messages | 11,319 |
| `t_fsm_361_…` | 3 contracts, one change to 1 | 11,283 |
| `t_fsm_146_…entry` | 2 contracts, one change of three kinds, one cause | 54,928 |
| `t_fsm_146_…sell` | 2 contracts, one change of two kinds, one cause | 80,330 |
| `t_fsm_146_the_same_with_two_changes_and_two_causes`, `#[ignore]` | two changes, two causes, 1 order sync | 1.13 million, 19 s |

- The five regular ones take 7 s together in a debug build. The deeper one: `cargo test --release -p trading --lib two_changes -- --ignored`.
- What they assume: messages about one order arrive in the order in which the venue made them; only executions overtake them. Not more messages at
  once than the bound names.
- The deeper one found a real fault: the venue confirms a smaller total while it counts more executions than that total, and the ledger lacks them. The
  account then counted too little open. Mended in `changed()`, with a test of its own and the search `t_fsm_361_…`.

## 4. Break trials: 134, each caught

One small wrong change at a time in `account.rs` or `orders.rs`, then the tests, then the change taken back; the checksum after each group shows that.
All failures are failing tests, not compile errors. Eleven were not caught at first and led to a better or a new test: they are marked **T**.

| No. | What was broken | Caught by |
|---|---|---|
| 1 to 4 | wait of a replacement; a released change is not kept; a withdrawn cancel comes at once; no question after a withdrawal | `t_fsm_248`, `t_fsm_037`, `t_fsm_252` |
| 5, 6, **7 T** | deadline one moment late; list of another account; list that names an order by the venue's number only | `t_fsm_248`, `t_fsm_250` (2) |
| 8, 9, 10, **11 T**, 12 | cancel of an ended and of a created order; equal cause; command of the stronger cause; held change under a cancel | `a_cancel_or_a_change_…`, `t_fsm_233`, `the_cause_…`, `a_waiting_cancel_goes_…`, `t_fsm_252` |
| 13 to 17 | change of an order wanted dead, waiting, unsettled, at a venue that cannot; no question about the replaced one | `a_change_is_not_taken_…`, `t_fsm_232`, `a_venue_that_cannot_…`, `t_fsm_252` |
| 18 to 22 | quantity or price alone confirms; change counts late; only the new quantity counts; part of a micro-dollar dropped | `only_a_report_…`, `a_change_of_a_sell_…`, `t_fsm_146`, `what_is_held_…` |
| 23 to 26, 133 | lower limit refused; market order allowed; more contracts allowed; sell held to the entry's rule; same limit refused | `a_change_that_would_let_an_entry_cost_more_…`, `t_fsm_038` |
| 27, 51, 52, 53 | what belongs to a state outlives it: command, deadline, question | `a_change_of_a_sell_…`, `a_refused_cancel_…`, the searches, `t_fsm_233` |
| 28 to 33 | other account; end of the approval; no record of the dispatch; any record releases; command stays held; withdrawn order counts | `a_report_is_applied_…`, `t_fsm_233`, `t_fsm_023`, `t_fsm_252` |
| 34 to 37, **38 T**, 39, 40, 46 | the ways to find an order, their order, and a number of another connection | `an_execution_belongs_…`, `t_fsm_243`, `an_order_that_was_never_released_…` |
| 41, 42, 47, 48, 49, **67 T**, **68 T** | executions of another contract, side, account or impossible quantity; recorded twice; waiting ones taken or forgotten | `an_execution_that_cannot_be_…`, `t_fsm_243` |
| 43, 44, 45, 131 | strength of the causes | `the_cause_that_stands_longest_…` |
| **50 T**, 66 | an id of the venue recorded or kept twice | `t_fsm_024`, `a_late_ack_…` |
| 54, 55, 56, 57 | unknown recorded twice; the owner's acknowledgement lost; who is asked for by name | `t_fsm_256` (2), `t_fsm_025` |
| **58 T**, 59, 60 | every question gives more time; unknown before the question; no question when unknown | `t_fsm_361`, `t_fsm_232`, `t_fsm_248` |
| 61 to 65 | when a cancel is decided, and under which command | `t_fsm_032`, `a_refused_cancel_…`, `a_waiting_cancel_goes_…` |
| 69 to 75 | reports for ended and unknown orders; unlisted messages; the count of the venue; what is an answer | `t_fsm_244`, the searches, `t_fsm_232`, `t_fsm_361`, `t_fsm_249` |
| 76 to 79, **88 T** | no release at an end; an ack by itself; one question with two answers; unsettled change not named | `t_fsm_306`, `t_fsm_024`, `t_fsm_252` (2) |
| 80 to 87 | the confirmation of a change, its bounds, and a cancel on its way beside it | `t_fsm_361` (3), `t_fsm_037`, the searches, `a_late_confirmation_…`, `t_fsm_249` |
| 89 to 93 | refused cancel: counted twice, without a cancel, number of patient tries, wait, question | `t_fsm_249`, `a_late_refusal_…`, `a_refused_cancel_…` |
| 94 to 98 | refused change: without one, after the old quantity filled, stays open, no code, beside a cancel | `t_fsm_038`, `t_fsm_306`, `t_fsm_249` |
| 99, 100, 101 | not found: partly filled, before and after the question | `t_fsm_250`, `t_fsm_232` |
| 102 to 109 | ends: missing executions, smaller total, increase that never was, endless questions, open change | `t_fsm_256`, `t_fsm_361`, `an_increase_…`, `a_filled_order_…`, the searches |
| 110, 111, **112 T**, 113 to 116, **117 T**, 118, 119, 120 | fills: twice, older correction, after the end, complete, before the ack, while waiting, the question at a reached quantity, the average | `fills.rs`, `t_fsm_306`, `t_fsm_361` |
| 121 to 123, **124 T**, 125 to 130, 132, 134 | the account function: book, account, day orders, end of the approval, history, trade, key, decided cancels, time of the history, waits, name of the venue | `t_fsm_022`, `the_history_…`, `t_fsm_248`, `a_refusal_names_the_venue_…` |

One fault came up while I prepared the trials: a correction that took a fill back (PARTIAL to ACKED) dropped a cancel that waited for its record. The
cancel was then decided a second time. Mended in `stand()`; test `a_fill_and_its_correction_leave_a_decided_cancel_as_it_is`, seen failing first.

## 5. Lines that no test runs

**Line coverage was not measured.** The tools on this Mac read profile format 10, the compiler writes 11, and no other version is installed. By reading:
- the `else` of the quantity in `Order::fill`: `can_have` has already turned such an execution away;
- the fallbacks `u32::MAX` and `i64::MAX` in `filled_qty` and `Turn::after`;
- in `Account::report` the arms for fees, expiry, account summary and positions, which do nothing until their tasks;
- `OFF_PLATFORM_RESOLVED` in `is_unknown`: nothing reaches that state before M1-23.

## 6. How the next tasks hang in

| Task | Place |
|---|---|
| M1-23 unknown | `Order::answered`, the line `is_unknown`: every report about such an order passes there and changes nothing yet, except an end. `Orders::tick` for its questions. T-FSM-312 (an order that comes back): the first line of `answered` and `was_over` in `fill` |
| M1-24 ledger | `Account::executed`, before the orders read the execution. An execution that was recorded as `Unmatched` can come again as `Fill` with the same key: that is a re-attribution and no second execution |
| M1-25, 26 trade, settlement | `Account::step`, the named place after the match; `VenueReport::Expiry` in `Account::report` |
| M1-29, 31, 33 protection, ladder, owner's exits | `Orders::create` with `OrderPurpose::Protect` or `Exit`, reservation 0 and no `expires_at`; `Orders::cancel` with their cause. They stand before `cancel_what_is_wanted_dead`, which stays last in the step |
| M1-101 bound of the sells | reads `Order::open_qty()` |
| M1-30 changes of protection | `Orders::change` marks a sell with `OWNER_MODIFY`; it gets the mark as an argument then. At a venue without `ATOMIC_AMEND`, or with an unsettled change, the refusal is `NotInPlace`: a cancel with `Replacement` and a new order (T-FSM-147) |
| M1-34, 35 window, reconciliation | `Orders::cancel`; `VenueReport::Connection` and `Positions` in `Account::report`; the order sync is `Orders::listed` |
| M1-27, 28 risk | `Order::reservation()`; the records `RiskReservationReleased` |
| M1-36 | the model of the venue in `search.rs` |
| M1-43 core | lends `Wiring` with the settings `venue.{venue}.ack_timeout_ms`, `protection.replace_gap_max_ms` and `ladder.rung_interval_ms`; sends `Tick`; answers every record that has a command with `Release` or `Withdraw`; logs the texts of unlisted messages; gives `INTENT_VOID` with cause `PRICE_MOVED` when its re-check fails |
| M1-45 manual orders | `What::Cancel`, `What::Change`. To raise an entry it needs a new approval, and `reservation()` then needs the new limits |

**After a restart.** `Account::new` starts with no order at all. There is no way yet from records to an account; M1-23 builds it with T-FSM-145 and 251:
CREATED or SUBMITTING becomes UNKNOWN(`POSSIBLY_SENT`), every other live order UNKNOWN(`RESTARTED`). Held commands are not rebuilt, so none is ever
released by itself, and nobody has to withdraw one from before the restart. Before a restart the core (M1-43) withdraws what did not become durable.

## 7. Readings and open points

**For ADR-0051 (the lead's list)**
1. A cancel that is wanted is remembered until the order has ended, whoever wants it (owner, kill switch, planned stop). The cause that stands longer
   replaces the other, never the reverse: owner, then kill switch, then planned stop, then all others.
2. After a refusal it comes again after the ack timeout, three times, then every `ladder.rung_interval_ms`. T-FSM-100 names `rung_interval_ms` from the
   first refusal on.
3. The cancel of a CREATED order ends it at once: NOT_SENT with `INTENT_VOID`, evidence `cause` = `PRICE_MOVED` or `NOT_WANTED`.
4. **Open: a cancel that waits has no record.** `OrderCancelRequested{cause}` is written when the cancel is decided. A wish that waits in SUBMITTING,
   REPLACE_PENDING or UNKNOWN, or a stronger cause that comes in CANCEL_PENDING, is lost in a restart. My proposal: write `OrderCancelRequested` already
   when the wish is taken, and again when the command is decided. I have added no record.
5. Names that are missing: `CHANGE_REFUSED` (a refused change uses `VENUE_REJECTED`, whose text speaks of an order that was not accepted) and
   `CANCELLED_BEFORE_SEND`. Neither is in any file.

**Readings taken, each the stricter one**
6. A change of an entry to more contracts, a higher limit or a market price is refused with `INTENT_TERMS_CHANGED`. For an automated entry this is final
   (30 §5); for a manual one it holds until M1-45.
7. A change is not remembered. Where 08 says "it waits", the account answers `NotNow`, and whoever wants the change asks again. A newer change takes the
   place of one that has not left.
8. A lower limit does not lower the reservation: the amount per contract stays as approved.
9. Only a report with both the new quantity and the new price confirms a change. One without a price confirms nothing.
10. An end counts only when the venue names its filled quantity and the ledger has all of it; otherwise UNKNOWN(`EXECUTIONS_MISSING`).
11. T-FSM-306 only when the ledger equals the old quantity exactly. More than that explains nothing, and the order goes on counting.
12. While an order is unknown, a late refusal or confirmation of its change is left to M1-23; the larger quantity goes on counting.
13. An order missing from an order list becomes UNKNOWN(`NOT_FOUND`), also when the list was made just before it was placed: the safe direction.
14. `NotAccepted` for an order that was already acknowledged is treated as "not found".
15. A withdrawn cancel is decided again after `ladder.rung_interval_ms`.
16. The average price after a correction to zero is the price of that execution.

**Where two places of the specification disagree**
17. T-FSM-037 (a confirmed change gives the new terms) against the venue's own count above the new total: the history is asked first.
18. "Two kinds of refusal": asked "as after a timeout"; T-FSM-253: an unlisted message decides nothing. Taken: it is asked once, at once, and no timer moves.
19. 05 §3 calls the monotonic clock one "for latency only"; the deadlines run on it, because the other clock can jump.
20. The comment at `OrderUnknown.host_ids` says "Empty when no report caused it". By agreement 5 an id from a report that changed nothing waits for the
    next record of the order, so the record of a timeout can carry one. I have left the comment (M1-03) as it is.
21. 10 §2 speaks of one event for one item; an answer with the whole history is one step with several executions.

**No row for it**
22. Terms that the owner changed at the broker; an execution for an order that is FILLED (recorded, the state stays).
23. The CRITICAL alert `order.unknown` is derived elsewhere from `OrderUnknown`; the account writes no alert.
24. The owner's cancel of a sell that the engine runs (`ORDER_OF_RUNNING_EXIT`, USER_MANAGED) belongs to M1-33 and M1-34. Until then the account does it.

## 8. What ran, on the final code

- `cargo test -p trading`: 103 passed, 1 ignored (the deeper search), and 6 doc tests of the crate, of which 3 are mine. `cargo test -p core`: 161 + 1 + 1 passed.
- The deeper search in a release build: passed, 19 s.
- `node scripts/check-spec.mjs`: PASS.
- `cargo xtask check`: see the last line.
- Not run: `npm run check` and the browser tests (nothing in `ui/` changed), line coverage (section 5), mutation tools.
- Not done: nothing of my two rows is left out. Nothing was changed outside the tree except this file, the build folder and my helper
  `<old scratch folder>/m1/p07-try.sh`, which runs the tests after a trial.

`cargo xtask check` on the final tree: **PASS, exit 0**, 2 min 46 s (format, clippy without and with all features, the generated contract, all tests,
`cargo deny`, the architecture test, the spec check). Log: `<old scratch folder>/m1/p07-check.log`.

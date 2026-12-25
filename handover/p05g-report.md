# P05, second half: the simulated broker (M1-21), then the sample day and the replay (M1-09)

**State: M1-21 is built, tested and broken on purpose; its independent review is open. M1-09 is being shaped.** This file is kept current,
so that somebody who knows nothing of our messages can go on from it. M1-08 has its own report, `p05-report.md`.

## How to go on

- Tree: `<old scratch folder>/m1/p05g`; untouched tree: `…/m1/base-p05g`; build folder: `…/m1/target-b5`,
  `CARGO_BUILD_JOBS=3`.
- Rules: `common.md` and `brief-p05.md` beside this file. The date library is `jiff` (ADR-0050).
- Code of M1-21: `crates/adapters/src/sim.rs` and the folder `crates/adapters/src/sim/`.
- M1-09: code in `crates/storage/src/recording.rs` with `crates/storage/migrations/recording/`, and `crates/adapters/src/replay.rs` with its
  folder. Its shape is accepted (section M1-09 below).
- One break trial: `…/m1/p05g-trial.sh "<name>" [crate]`. The state before the last trials is in `…/m1/p05g-keep`, with checksums.

---

# M1-21: the simulated broker with the one fill model

## Files

| File | SHA-256 |
|---|---|
| `crates/adapters/Cargo.toml` (the feature `faults-for-tests`) | `c5e7414e4e43c1fde3cd16ef6347036403c803c60b0d8e070cf0bb4a4791e305` |
| `crates/adapters/src/lib.rs` (one line, `pub mod sim;`) | `ade1b8c8d82df136d3ef2f79f8bfbdeffc300d05f11c3dbc0b410692dd24c9f4` |
| `crates/adapters/src/sim.rs` (the broker) | `1967246c23750fd8019760ae3e05343960ac1e9a7ff6dcb28f6636bed97288c3` |
| `crates/adapters/src/sim/account.rs` (positions, cash, equity, expiry) | `b22c974fd963067823cf5a1d2b359892475fe23441e1da3e43d66ef611c99b41` |
| `crates/adapters/src/sim/faults.rs` (what goes wrong, by order of a test) | `51e866563ddcea664da0a2a19a7cb5f18fd3c24163c54a9f2427e69352fa024a` |
| `crates/adapters/src/sim/fill.rs` (the one fill model) | `99c989dcad7ef45bfe894c5408e5d2ffe55dcd52e341b79b160789921c523c70` |
| `crates/adapters/src/sim/orders.rs` (an order at the venue, the refusals) | `3071f1b01d095612098672b2a3786e3ce78030df8a10acad816382dd3a90a3c9` |

`diff -rq` against the untouched tree shows these files only, and `desktop/gen` and `desktop/permissions`, which the build of the app writes and
git ignores. Nothing in `core` changed. No dependency was added, `Cargo.lock` and `deny.toml` are untouched.

## The shape

- `SimBroker` is an `ExecutionVenue`. Beside the port it has `list` (a series and the fee table of the broker it stands for), `quote` (an
  `OptionState`), `hold` (a position that the account has already) and `settle` (the settlement price of a series).
- Everything takes effect at its own due time, so how often the engine polls changes nothing.
- `fault(Call, Fault)` says what becomes of the next command or question of a kind. `act(Act)` lets something happen at the venue now. Both are
  there with the feature `faults-for-tests` only (my first message called it `for_tests`). No app may have a feature of ours on: the
  architecture test `no_crate_of_ours_is_in_the_app_with_a_feature_on` goes through all crates, this one too.

### What a test can order

| What a venue does to us | How |
|---|---|
| A command or a question is lost on its way | `Fault::NeverArrives` |
| It takes effect and the answer is lost | `Fault::Unanswered` |
| It comes late, and can be overtaken | `Fault::Delayed` |
| It is refused, with any class and code; an answer that names nothing | `Fault::Refused` |
| The connection is lost, also in the middle of a cancel or a change; what happened meanwhile is told to nobody | `Act::ConnectionLost`, then `connect` |
| The heartbeat is late, reports come in one heap | `HeartbeatLate`, `HeartbeatRestored` |
| The sign-in is refused | `SignInRefused` |
| It cancels, expires or rejects a working order by itself | `OrderEnded` |
| An ended order works again | `OrderBack` |
| A fill after the end, a fill that completes a cancelled order, more filled than ordered | `OrderFilled` |
| A code of no list | `UnlistedCode` |
| An execution comes again, also an old one after its correction | `ExecutionRepeated` |
| An execution is corrected or taken back (quantity zero) | `ExecutionCorrected` |
| The owner places an order at the broker, which rests or trades | `OwnerPlaced` |
| Executions, fees, filled quantities or the order ids of executions are held back | `Withhold`, `Release` |

For the two points of the order machine (M1-22): every end names the filled quantity, "0" for a rejection too, and
`Withhold(FilledQuantities)` leaves it out. An execution without the ids of its order and then again with them, under the same key, is
`Withhold(OrderIdsOfExecutions)`, the fill, `Release(…)`, `ExecutionRepeated(key)`.

`OwnerPlaced` replaced the `OwnerTraded` of my shape: an order of the owner that rests at the broker is a case of 13 §5, and one that trades is
the same with a price that is there.

## What the lead decided

1. The simulator draws nothing at random, so it takes no seed. "The same seed gives the same answers in the same order" is proven so: two runs
   with equal ids and inputs give the same reports byte for byte, and other order ids change ids only, never a fill
   (`t_rsh_001_equal_ids_and_inputs_give_equal_reports_and_other_ids_change_no_fill`).
2. `market` alone judges a quote. The side that a fill uses has to stand as qualified at the moment of the fill: if it became unqualified while
   the order travelled, there is no fill.
3. What was taken from a side stays taken until a new `Timed` arrives, also across two orders and across a partial fill.
4. For slippage and for the resting part the wording of 33 §2 counts. Where it leaves a choice, the one that is worse for the strategy.
5. `hold` refuses a position that the simulator holds already.
6. The row "Combo" of 33 §2 waits for M4, because the port has no command with several legs.
7. An order on a contract that was never listed, on the VIX, or with a capability that the simulator does not declare is refused by a report,
   never by a panic or by silence.

## Tests

74 unit tests and one doc test in `adapters` (70 of M1-21, 4 of before). `cargo xtask check` of 2026-12-25 on exactly these files: **PASS**,
1430 tests over all crates and both feature runs, 0 failed, 1 min 49 s.

| File | What the tests prove |
|---|---|
| `fill.rs` (9, `t_rsh_001_…`) | No fill on a quote without the verdict, with any of the eight reasons; the price of a buy and of a sale with 0 to 9 ticks, over the bound of two tick tiers, between two steps and at the last step; never beyond the limit; a resting order pays its limit; nothing between bid and ask; over every pair of steps up to 4.00 and every limit no price better than the side; never more than was shown; no side, no size, zero |
| `account.rs` (7) | FIFO, short, fees at once, order of the positions, a position from before moves no money, an amount that no number holds changes nothing |
| `sim.rs` (34) | The delay to the nanosecond; an acknowledgement is not a fill; the verdict at the moment of the fill; polling often or seldom gives the same reports; parts and shared size; a fill inside the delay of a cancel or a change wins; the three replace modes, with the gap, a cancel and the end of the session in it; every refusal with its code; the end of the session; the account; expiry in cash and in shares with the worked examples of 09 §5a; the fee of a closing order; every kind of lookup; no id twice; every question; two equal runs |
| `faults.rs` (20) | Each row of the table above, for each kind of end the filled quantity, with nothing and with 3 filled |
| doc test | Without the feature there is no `act` |

The tests were written before the code and seen to fail against a stub: 7 of 9 in `fill.rs` (the two others only say that nothing fills), 7 of 7
in `account.rs`, 33 of 33 in `sim.rs`. **Not so in `faults.rs`:** its tests were written first, but I did not run them against the stub of `act`;
the break trials stand for it.

## Break trials

75 wrong changes, one at a time, each restored and the restored files proven by checksum. Eleven were not caught at first. Nine of them (marked ●)
got a test, or the code became simpler, and a second run caught them; for X2 and X3 the changed line itself was not needed and is gone.

- **Fill model:** F1 every quote qualifies · F2 what was taken is shown again · F3 a side without a size shows one · F4 more than the order asks
  for · F5 a fill of nothing · F6 the same side counts as new · F7 a price of one step is none · F8 a price below a step is one · F9 a buy has to
  be above the ask · F10 a resting order gets the better price · F11 slippage beyond the limit is no fill · F12 a sale slips below its limit ·
  F13 between two steps the better one · F14 a sale slips to zero. All caught by the tests of `fill.rs`.
- **Account:** A1 last lot first · A2 a gain is a loss · A3 a fee is no part of the equity · A4 an option worth less than nothing · A5 exercised at
  the strike · A6 a put brings shares as a call does · A7 a closed position stays · A8 a second lot is lost. All caught.
- **Broker:** S1 due only after its time · S2● the end of trading last at the same moment (`a_day_order_ends_with_the_trading_of_its_series`) · S3 it
  happens when somebody asks · S4 the end has the time of the question · S5 a command arrives without a connection · S6 no delay · S7 the later of
  two calls first · S8● a quote of another contract lets an order trade (`an_order_can_come_back_after_its_end`) · S9● a short position held twice
  (`a_position_from_before_is_taken_over_once`) · S10 settled at the last trade · S11 settled at zero · S12 every series is settled · S13 a used id
  makes a second order · S14● another version of the record is taken (`an_order_that_no_venue_would_take_is_rejected_with_a_code`) · S15 an order for
  another account trades · S16● an order comes at the very end (`a_day_order_ends_…`) · S17 a new order counts as resting · S18 no gap · S19 a change
  to what has filled is refused · S20 a change of the side is taken · S21 a closing order opens · S22 nothing is taken from the side · S23 a late
  fill tells the end again · S24 answers for the time before · S25 the first moment left out · S26, S27, S28, S29 "never accepted" without knowing
  ended orders, without an id, of an order from before, from an empty answer · S30● the lookup by the oldest host id (the code now goes by every id
  of the list, 05 §1a; `every_host_id_of_its_list_names_an_order`) · S31, S32 ids given twice · S33 an answer finds the next connection · S34 a
  command under way is lost · S35 reports wait on after the loss · S36● shares that did not change are told
  (`an_option_on_a_fund_becomes_shares_at_its_strike`) · S37 a book without history names what ended · S38 an order trades after its end · S39 a
  replacement for an ended order.
- **Orders:** O1 another expiry is listed · O2 a limit of zero · O3 the owner's order names an order of the engine. All caught.
- **Faults:** X1 a second late heartbeat loses what waits · X2, X3 an execution of nothing or below zero (the check was double, `core::fees` refuses
  both; mine is gone and the test names both) · X4 the second correction starts from the first report · X5 the order keeps the wrong quantity ·
  X6 back at the very end · X7 back with its old code · X8● back and still in the gap (`an_order_can_come_back_…`) · X9 the owner orders at the very
  end · X10● the last ordered fault first (`a_command_can_be_lost_on_its_way`) · X11 the doors open without the feature (doc test).

A mistake that the trials brought up: after an execution had been taken back, its order never filled again in the simulator, because the fee table
refuses an earlier fill of zero. Corrected, with a test in `an_execution_can_be_corrected`.

**Lines that no test runs:** the texts of `SimError` and `ActError`; the branches for an id, a key or a number that cannot be made (more than
2^64 orders, an amount beyond i128), except in `account.rs`.

## Readings, for the review

1. "Marketable" is judged at the moment the order reaches the market (its arrival, or a change). Then a limit order pays the ask and the
   slippage, at most its limit. In every other case, also when no qualified quote stood at its arrival, it rests and pays its limit.
2. A price between two steps counts as the worse step. A price below one step is no price. A side without a size showed nothing. The slippage of a
   sale stops at one tick.
3. A side that comes with a new `Timed` and equal values is an update; an equal `Timed` is not.
4. At one and the same moment the end of trading comes before everything else. A day order ends EXPIRED at the last trade of its series; an order
   that comes at that moment or later is rejected.
5. A used id is answered with a code of no list (`Unlisted`), because the order that has the id may still work and nothing may end it.
6. A change below the filled quantity is refused; one to exactly it ends the order as filled. A change of side or contract is refused.
7. `BROKER_CANCEL_REPLACE`: the original is dead when the change arrives, the replacement lives one delay later with a new host id. A second change
   in between is refused, a cancel works. `CANCEL_THEN_PLACE`: a change is refused.
8. `NOT_ACCEPTED` is said only by a venue that knows ended orders, about an order with an id to go by, drawn after the broker was made. Otherwise
   `NOT_FOUND`, which proves nothing.
9. Commands sent without a connection are lost; those under way arrive. Answers to questions die with their connection. A question about another
   account gets no answer. An answer about executions names every version of a corrected one, and the fees follow it.
10. Equity is capital plus realized results by FIFO per contract, less every fee at once (30 §3); buying power is the cash. The simulator rejects
    nothing for lack of buying power, because 33 §2 names no such rule.
11. At expiry at the strike an option is worthless; a worthless one has a fee report of zero. Shares come at the settlement price, so the cash of
    both together moves at the strike.
12. After a correction quantity and cash are right at once; where the contract was traded in between, the equity is right as soon as it is flat.

## Open

- Changing `sim.slippage_ticks` or `sim.latency_ms` in a running simulator (18: NEXT_TRADE) has no way in yet. The wiring task needs a setter, or
  makes a new broker.
- After a restart of the app the resting DRY orders do not exist in the new simulator; a lookup says `NOT_FOUND`. Who ends them is for M1-22 and
  the wiring.
- An expiry report that was sent while the connection was down cannot be asked for: the port has no such question.
- No type in `core` records the starting capital of a run (33 §5); the simulator takes it without a default. M1-42 and M1-60 record it.
- `UnderlyingId` has no value for the VIX, so no order can name it; the refusal of 7 above is in the types.
- The amounts of the fee tables are provisional (M1-08).
- Missing: the row "Combo" of 33 §2 (M4).
- Places where the specification contradicts itself: none found in this task.

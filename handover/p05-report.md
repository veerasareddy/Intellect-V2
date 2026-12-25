# P05: M1-08 (M1-09 and M1-21 are not begun)

Whoever goes on needs this file, `common.md`, `brief-p05.md`, `facts-p05.md` and the copy
`<old scratch folder>/m1/p05` (build folder `…/m1/target-b5`).

## Where it stands

| Task | State |
|---|---|
| M1-08, step 1: instruments, calendars, series records and their reader | Whole |
| M1-08, step 2: rounding on `TickGrid` | Whole |
| M1-08, step 3: the fees | Whole |
| M1-08, step 4: the two reason codes and `Refusal::reason` | Whole |
| `cargo xtask check` | **Red at its last cargo step only**: `cargo deny` refuses `chrono` and `chrono-tz` as unmaintained. See "Open" and "Gates" |
| M1-09, M1-21 | Not begun, by the lead's word of 2026-12-25 |

## Open: a decision that is not mine

**`cargo deny check` refuses `chrono` and `chrono-tz`, so `cargo xtask check` is red.** Both are listed as unmaintained, with no version
that helps (RUSTSEC-2026-0543 and RUSTSEC-2026-0555, both of 2026-09-14), and `deny.toml` has `unmaintained = "all"`. 02 (row "Time") and
R1 of the M1 list name both crates, so the frozen text and the gate contradict each other. I changed neither `deny.toml` nor the crates.
"Unmaintained" is not a known fault, and 21 §6 asks only that a build fails on critical advisories; `deny.toml` is stricter than that.

| Way | What it needs | For and against |
|---|---|---|
| `jiff` in place of both (**my advice**) | An ADR for the row "Time" of 02, the owner's word and a new freeze. `jiff` 1.0.3 (Unlicense or MIT) is in the offline cache; `jiff-tzdb`, which puts the zone data into the program, is not and has to be fetched. Not tried | It is what both advisories recommend. Zone data goes on being updated, and a wrong zone rule would move every close. In this package it touches `instant`, `day`, the check of a zone name and the walk over the days, about 15 lines, with tests against moments written by hand |
| An exception for the two advisories in `deny.toml` | The owner's word: it loosens a gate | Quick. But the zone data stays as it is today, and M1-15 and others would build on it |

## What there is now

- `market/registry` reads the eight files of `content/` once, checks them, and answers: the instrument, the session of a moment, the
  record of an option series (newest or a named version), the record for an order, whether an open position keeps its meaning, the
  fee table of a broker. Zones and summer time are worked out while reading; afterwards every question is a look-up.
- `core/contract`: `TickGrid::down` and `TickGrid::up`.
- `core/fees`: the fee table and the one calculation of the commission and the exchange fee of an execution. It is in `core`, because
  `adapters/sim` may depend on `core` alone and `trading/account` estimates a missing fee with the same table (09 §5).
- `core/reason` and 05 §5: `CALENDAR_UNKNOWN` and `SERIES_CHANGE_WITH_EXPOSURE`, at the end of the list and of the table.

## For the join with M1-03

Both changes touch the end of `registry!` in `core/reason.rs` and the end of the first table of 05 §5: keep both. In 05 §5 I also changed
the sentence over that table ("The entries of M0, and after them those that M1 has built") and took `CALENDAR_UNKNOWN` out of the list
of reserved names. The five new texts of ADR-0047 and the removal of their paragraph are in M1-03, so they are not here.

## Readings

- `CALENDAR_UNKNOWN` answers a missing calendar and a missing series record. 05 §1 names `UNKNOWN_OPTION_SERIES` for the second;
  REQ-MD-017, 11 §1 and 12 §4 say `CALENDAR_UNKNOWN`. The requirement wins (the lead has noted the word in 05 §1).
- `exchange_tz` is the zone of the instrument's calendar and stands only there. `enabled`, `tradeable`, `scannable` are settings of 18.
- Settlement, exercise style and price steps stand in the record of the series alone. The multiplier stands in both places, as 05 §1
  and 11 §1 ask, and a file in which the two differ is refused.
- The trading class of SPY and QQQ is written out in their files (the seed table of 11 §1 has "—", 12 §4 derives it from the symbol):
  nothing is derived by matching text (05).
- The calendar of SPY and QQQ is called `US_EQUITY_OPTIONS`, as in the approved mock; names, colours and icons are from there too.
- A record holds for all expiries of its class from a date on. What is listed on a day says the provider's chain.
- The SPX monthly class is known with its AM settlement (05 §1); an order on it is refused.
- `session` moves on to the next session at the regular close, also for SPY and QQQ with their extended hours (11 §3).
- A moment that the clocks skip or show twice gives no answer, never a guess.
- Fees: the second table is called `US_ETF_OPTIONS` (SPY, QQQ); 11 §1 names only `US_OPTIONS_STD`.
- Fees: the least and the most of an order count for each of its legs. tastytrade says so of its most; for the least of IBKR it is the
  higher reading. An order that fills in parts pays them once.
- Fees: a part of a millionth of a dollar is rounded up. Fees that are waived until the end of December 2026 (OCC, FINRA) stand in full.
- Fees: all amounts are `provisional`, also the few that their page says itself, until reports of an account have been compared.

## Decisions that others will meet

- The files are inside the program (`include_str!`), so a file cannot be changed or missing in an installed app.
- A test holds the first 8 bytes of the SHA-256 of every file beside its version. A change of a file needs a new line there.
- An entry without its page, day and status is refused by the reader.
- `Registry::fees` has no table for `sim`: the simulator takes the fees of the broker it stands for (33 §2). M1-21 has to know which.

## What was not done

- **T-A-041, two halves**: each venue's symbology parsed and formatted back, and `CONTRACT_MAPPING_CONFLICT`. M1 has no venue symbols. They
  belong to the adapters of M2 (with T-CONF-014) and have to be named in the exit report of M1.
- Nothing reads the registry in the running engine yet. The first task with a use for it is M1-40 (`runtime/market_loop`).
- Nobody asks `Registry::holds_for` yet: the recovery at the start has to ask it for every open position.
- `FeeSchedule::exercise` (tastytrade 5.00, IBKR nothing) is read and tested, and no task of M1 uses it yet; M1-26 may.

## Where two sections of the specification disagree

1. 05 §1 `UNKNOWN_OPTION_SERIES` against REQ-MD-017, 11 §1, 12 §4 `CALENDAR_UNKNOWN`.
2. 11 §1 trading class "—" for SPY and QQQ, 12 §4 "the symbol", 05 §1 the classes `SPY` and `QQQ`.
3. 11 §1 lists `exchange_tz`, `settlement`, `exercise_style`, `tick_grid` per instrument; 05 §1 and 05 §3a give them to the calendar and to
   the record of the series.

## Open facts (all `provisional` in the files)

- IBKR: every amount was read in the results of a search only. The exchange fee of SPY and QQQ (0.48) is the higher of two exchanges
  that were read, Cboe BZX and Cboe C2; another exchange may take more. The broker tests compare them with the paper account.
- tastytrade: exchange fee of SPX 0.65 or 0.60; whether the CAT fee is passed on; the regulatory fee of SPY and QQQ is the highest of six
  exchanges that were read.
- The price steps of SPXW and SPX, the last trade of the SPX monthly class on an early-close day (12:00 taken) and the extended end of
  QQQ on such a day (17:00 taken).

## Tests, and what each proves

| Test | Proves |
|---|---|
| `t_g_010_the_registry_holds_the_closed_set…` | The four instruments with the values of the seed table of 11 §1 |
| `t_g_010_an_order_outside_the_set_is_refused` | SPXW, SPY, QQQ may be ordered. SPX monthly, SPY1, VIX, VIXW and a class of another underlying may not |
| `t_a_018_every_refusal_has_its_registered_reason` | Each refusal gives its code, and evidence that fits the schema |
| `t_a_018_the_registry_holds_exactly_the_entries_of_the_table` (was there) | The two new entries are those of 05 §5; seen to fail before the code had them |
| `t_a_039_the_weekly_and_the_monthly_class…` | Scenario 31: on one day PM and AM are two series with their own last trade and settlement, also around a holiday |
| `t_areq_030_a_shipped_record_never_changes` | Every value of the three traded records, on a normal and on an early-close day |
| `t_areq_030_a_new_version_leaves_the_old_one…` | The newest version from its first expiry on; the old one keeps its meaning on the same expiry |
| `t_areq_030_a_change_of_meaning_is_refused…` | Settlement, multiplier, deliverable each refuse; times and price steps do not |
| `t_areq_032_both_clock_changes_and_an_early_close…` | The sessions of all four on both sides of both changes of 2027 and on both early closes, as UTC |
| `t_areq_032_a_time_belongs_to_the_zone_that_is_named` | 09:35 in two zones is two moments; an unknown zone, a skipped and a repeated time give none |
| `the_session_moves_on…`, `a_series_without_a_session…`, `extended_hours_without…`, `both_calendars…` | The ends of a session and of the calendar; holidays, Saturdays; the number of sessions |
| `a_wrong_calendar…`, `a_wrong_instrument…`, `a_wrong_fee_file…`, `a_calendar_without_a_source…`, `a_file_that_is_not_there…` | Every rule of the reader: the file, the line and the reason |
| `the_ends_of_each_range_are_accepted` | The values at the ends of each range are right |
| `a_shipped_file_changes_only_with_its_version` | Every file of the three folders is read; a change of one changes its line in the test |
| `t_md_008_…` (2), `t_l_014_…`, `a_price_below_zero…` | The steps of both bands against a list written by hand; a price on a step stays; no step below zero or beyond all numbers |
| `the_fees_of_the_worked_example_of_09` | E1 and E4 of T-ACC-010 |
| `every_premium_has_one_amount…`, `a_share_of_the_value…`, `the_least_and_the_most…`, `a_closing_order…`, `what_is_no_execution…` | The bands, the side, the share of the value, least and most over several fills, free closing, numbers that do not fit |
| `the_shipped_fees_of_an_execution` | Nine executions at both brokers, worked out by hand from the files |

## Break trials (each seen to fail, all taken back; the checksums were equal after each round)

| Wrong change | Caught by |
|---|---|
| The session ends one moment later; the first moment of the calendar is outside | `the_session_moves_on…` |
| A version is given before its first expiry; it starts a day late; the oldest version wins | `t_areq_030_a_new_version…` |
| Settlement, multiplier or deliverable left out of the meaning (three) | `t_areq_030_a_change_of_meaning…` |
| Any known class may be ordered | `t_g_010_an_order…` |
| A class without a record is called unknown | `a_series_without_a_session…` |
| The first of two repeated moments is taken | `t_areq_032_a_time_belongs…` |
| The AM class trades on its expiry day | The reader refuses its own files: 15 tests |
| Extended hours go on after an early close without an end of their own | `extended_hours_without…` |
| Saturday is a session day | `both_calendars…` and others |
| Early close at the open, at the close, extended end at the early close (three) | `a_wrong_calendar…` |
| Extended hours may not begin, or end, with the session; may not end at the usual end (three) | `the_ends_of_each_range…` |
| Multiplier 0; versions with a gap; the file of another symbol (three) | `a_wrong_instrument…` |
| `up` always goes one step on; a price of -0.000001 is rounded | `t_l_014_…`, `t_md_008_…`; `a_price_below_zero…` |
| Fees: two bands with one bound; a band after the last one; a premium at the bound in the lower band (three) | `every_premium_has_one_amount…` |
| Fees: the share rounded down; without the multiplier; the wrong side (three) | `a_share_of_the_value…` |
| Fees: the first fill does not pay the least; no most (two) | `the_least_and_the_most…` |
| Fees: a sell that opens is free; closing is free everywhere (two) | `a_closing_order…` |
| Fees: quantity 0; an earlier fill not checked; a premium below zero (three) | `what_is_no_execution…` |
| Fees: the most equal to the least refused | `the_ends_of_each_range…` |
| Fees: an amount below zero read; the file of the other broker (two) | `a_wrong_fee_file…`; `the_shipped_fees…` |
| Codes: the two dates exchanged; the two versions exchanged (two) | `t_a_018_every_refusal…` |

Not run, by reasoning without effect: `<=` for `<` at the bound of a price band in `TickGrid`, because the bound is a step of both bands.

## Dependencies and licences

`market` has `chrono` 0.4.46 and `chrono-tz` 0.10.4 (both without default features, so without a clock; see "Open"), `toml` 1.2.3 (reading
only), `serde`, and `sha2` for a test. New in the lock file: `chrono`, `chrono-tz`, `phf`, `phf_shared`. All are MIT or Apache-2.0;
`deny.toml` is unchanged.

## Lines no test runs

No coverage tool was run. By reading: the arms that answer "no number" for a date or a time that the types already exclude (`day`, `sessions`,
`step_at` beyond the last band), and `_ => false` in `Charge::new` for a pair that is no pair. `Registry::shipped` runs in tests only,
until M1-40 calls it.

## Gates (final state, 2026-12-25)

| Step of `cargo xtask check` | Result |
|---|---|
| `fmt --check`, `clippy -D warnings` without and with all features, the contract check | Passed |
| `cargo test --workspace`, without and with `--all-features` | Passed; `core` 134, `market` 21; none failed |
| `cargo deny check` | **FAILED**: advisories (`chrono`, `chrono-tz`, see "Open"). Bans, licences and sources are ok |
| The spec check | Not reached inside this command. Run by itself on the final state, `node scripts/check-spec.mjs`: PASS |

Not run: anything of `ui/`, because nothing there was changed.

One slip: I sent the output of one gate run into `…/m1/p05-gate.log` by shell redirection, which `common.md` forbids. I stopped that run and
repeated it without. The file is outside the copy and holds nothing of use.

## Files (SHA-256 of the final state)

```
faaf36cb45964553198dfd29708b13ce0ad0cf36908726628549e1ec6f89ad0a  Cargo.toml                                    (was cba81244…)
d7ff7566dcbebfb1cb1a12fde30c992f6d5fc5da166735a0a9520fbeba1d61b2  Cargo.lock                                    (was 9bcf2215…)
91d9ec38997c9c849b9d51742d1219a75cc2c7c27d3de84cfabd83c824b1489b  crates/market/Cargo.toml                      (was 048b2228…)
26b326a86158b41cf613bbb4494a673a993204e9cc97fdb8b657d51a71ce3a49  crates/market/src/lib.rs                      (was 20492eaf…)
82a7aeacd9c402ea5a6c4345c225dab234cd204c0bae9e941126ccd4de619fff  crates/market/src/registry.rs                 (new)
2c8d9c7108607c95f743c2f1df5ad2b77277cff1a80df86b1270123147e840f7  crates/market/src/registry/files.rs           (new)
1dbf7a15597a52dbe4b4210a84238393533e4a29fa3f712ffe715b29721afce9  crates/market/src/registry/files/fees.rs      (new)
53bcce0d27eaf0582386c57c114ec4e404d5490c04b0bd1b47330323f1ea6e66  crates/market/src/registry/tests.rs           (new)
20bd011fb9aa92fb8adb23f637b38f74983ebba83f6b3e6da09ab69451a67ae2  crates/core/src/lib.rs                        (was 683fb3cb…)
0815817f6d3bb02fb6482e156e9afdbf4c1ab84680ef32476cb6693a490aa02b  crates/core/src/contract.rs                   (was 7f70ee53…)
800f7fab2e6550c16f4dd52a9733877c1c7f261fbcff5b0c2256df1fddd961bc  crates/core/src/fees.rs                       (new)
f6d3437fa3ba85ccf8a4b653f4f49d9805f5779a866a774a50e3039520b998e5  crates/core/src/reason.rs                     (was 03d7d606…)
b7ce8147ab4b4d1d990c8ffa40ecc74988317ef02fea18cacc3342bc94dd6ac0  docs/spec/architecture/05-identities.md       (was 0cc9de0c…)
5f9106c1303c4edc16d154fcd58918ab7765b14f9ca7ff24db1dad092fe1c0c2  content/calendars/cboe_index_options.toml     (new)
f11ec5dad8dbc8baaf2553b02bf39d126d84b3d0874ba3ef551fea220121ff91  content/calendars/us_equity_options.toml      (new)
9b6305368b0e7b946c19f2a8a6005df0f3175abfec64530fd1f8aae5e9854994  content/fees/ibkr.toml                        (new)
53c14245fd6b58009b1bf7bb63e09c14744af301c81b8563a5cf2be06766b41c  content/fees/tastytrade.toml                  (new)
d80f5e6e3f96ce5ec234f4a64a9bf7251975d0f961b6e5fc403220ce491ed763  content/instruments/qqq.toml                  (new)
b5c5f1cbb37fae95010a2fd3eb00a91500b50ab60026098058ddb55e6b2a6bee  content/instruments/spx.toml                  (new)
4fec85beab728d5f3caa25da3ad797dd670ecc8fab469a215d255f9a3f3107ca  content/instruments/spy.toml                  (new)
c893ab668060e74d9124986c1129a4072bb83d7b69f63ecb6153671088769eca  content/instruments/vix.toml                  (new)
```

`deny.toml` is as it was (85902d48…). Rounding, instruments, calendars, fees and codes are all in the files above.

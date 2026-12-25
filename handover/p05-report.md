# P05: M1-08, with the corrections of its review

The state is the copy `<old scratch folder>/m1/p05f` (build folder `…/m1/target-b5`): this work joined with
ADR-0050, M1-03 and M1-05. `…/m1/base-2` is the state before the corrections. M1-09 and M1-21 went to somebody else.

## Where it stands

| Task | State |
|---|---|
| M1-08, step 1: instruments, calendars, series records and their reader | Whole |
| M1-08, step 2: rounding on `TickGrid` | Whole |
| M1-08, step 3: the fees | Whole |
| M1-08, step 4: the two reason codes and `Refusal::reason` | Whole |
| The corrections of the independent review | Whole, see the next section |
| `cargo xtask check` | Passed |
| M1-09, M1-21 | Not begun here; somebody else has them |

## The corrections of the review (2026-12-25)

Each test was written first. Those of points 1 to 5 were seen to fail on the old code; the five missing ones pass on it, because the code was
right and only the test was missing.

| Point | Change | Test | Wrong change that it catches |
|---|---|---|---|
| 1 | A record whose last trade is not after the open of its day is refused at the line of the record, on the first day of the calendar too (a PM record was not checked there) | `a_wrong_instrument…` | `<` for `<=` at the open; the first day left out |
| 2 | `Refusal::NoRecord` names class, expiry and version. It is given only when the day has a session. Its reason stays `CALENDAR_UNKNOWN` with the same evidence; 05 §5 is unchanged | `a_record_that_is_missing…`, `t_areq_030_a_new_version…`, `t_a_018_every_refusal…` | The old answer; the session not asked for first |
| 3 | The hours of `cboe_index_options.toml` are `provisional`, and a comment says what the page names. Version 1 stays, because the file has not been merged; its digest in the test is new | `a_shipped_file_changes…` | The changed file against the old digest |
| 4 | `Entry` keeps the clocks of its zone; `series()`, the sessions and the first moment use them. `instant()` still reads the table, for a zone that a caller names | `a_series_takes_the_clocks…` | `instant()` in `series()`. The tests of `market` took 5.5 s in that round, and 0.1 s otherwise |
| 5 | `session = "eth"` without extended hours in the calendar | `a_wrong_instrument…` | The check left out |
| 5 | A class that has a record in the file of another instrument too | `a_wrong_instrument…` | The check left out |
| 5 | A premium bound that is not above zero (`Charge::new` in `core`, the line from the reader) | `every_premium_has…`, `a_wrong_fee_file…` | A bound of 0 accepted |
| 5 | The same display order twice | `a_wrong_instrument…` | The check left out |
| Missing | An AM class takes the early close of its last trading day | `t_a_039_…` | That of the expiry date |
| Missing | The multiplier of the instrument is that of the newest record | `the_instrument_has_the_multiplier…` | The oldest record |
| Missing | Earlier fills are priced at their own premium | `each_execution_counts_at_its_own_premium` | The premium of the newest |
| Missing | The share of the value takes the multiplier of the contract | `a_share_of_the_value…` | At least 100 |
| Missing | `for_order` gives the newest version | `t_areq_030_a_new_version…` | The first version |

All wrong changes were taken back, and the checksums were equal afterwards. One restore did not take at first; the checksum showed it, and
the trials that had run on that state were repeated.

Two readings. When two files hold the same class or display order, the program cannot know which is wrong: it refuses the first in the
order SPX, SPY, QQQ, VIX, and names the other. And the class check asks only whether another file has the class. A class that no file knows,
such as SPXX, is still accepted as a record of SPX; it is not the trading class, so no order can use it.

## What there is now

- `market/registry` reads the eight files of `content/` once, checks them, and answers: the instrument, the session of a moment, the
  record of an option series (newest or a named version), the record for an order, whether an open position keeps its meaning, the
  fee table of a broker. Zones and summer time are worked out while reading; afterwards every question is a look-up.
- `core/contract`: `TickGrid::down` and `TickGrid::up`.
- `core/fees`: the fee table and the one calculation of the commission and the exchange fee of an execution. It is in `core`, because
  `adapters/sim` may depend on `core` alone and `trading/account` estimates a missing fee with the same table (09 §5).
- `core/reason` and 05 §5: `CALENDAR_UNKNOWN` and `SERIES_CHANGE_WITH_EXPOSURE`, at the end of the list and of the table.

## Readings

- `CALENDAR_UNKNOWN` answers a missing calendar and a missing series record (ADR-0050, point 5). Inside the program they are two refusals.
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

1. Settled by ADR-0050: 05 §1 said `UNKNOWN_OPTION_SERIES`, and now `CALENDAR_UNKNOWN`.
2. 11 §1 trading class "—" for SPY and QQQ, 12 §4 "the symbol", 05 §1 the classes `SPY` and `QQQ`.
3. 11 §1 lists `exchange_tz`, `settlement`, `exercise_style`, `tick_grid` per instrument; 05 §1 and 05 §3a give them to the calendar and to
   the record of the series.

## Open facts (all `provisional` in the files)

- IBKR: every amount was read in the results of a search only. The exchange fee of SPY and QQQ (0.48) is the higher of two exchanges
  that were read, Cboe BZX and Cboe C2; another exchange may take more. The broker tests compare them with the paper account.
- tastytrade: exchange fee of SPX 0.65 or 0.60; whether the CAT fee is passed on; the regulatory fee of SPY and QQQ is the highest of six
  exchanges that were read.
- The regular close of the index options, 15:00: the page gives it for the contracts that expire on the day, and 15:15 for the others.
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
| `a_record_that_is_missing…`, `a_series_takes_the_clocks…`, `the_instrument_has_the_multiplier…`, `each_execution_counts…` | New with the corrections, see the table there |
| `the_shipped_fees_of_an_execution` | Nine executions at both brokers, worked out by hand from the files |

## Break trials before the review (each seen to fail, all taken back; the checksums were equal after each round)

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

`market` has `jiff` 1.1.1 (ADR-0050: without default features, with its built-in table of the zones, so it reads neither the clock nor the
table of the computer), `toml` 1.2.3 (reading only), `serde`, and `sha2` for a test. The lead put `jiff` in place of `chrono` and
`chrono-tz`. The corrections change no dependency, and `deny.toml` is unchanged.

## Lines no test runs

No coverage tool was run. By reading: the arms that answer "no number" for a date or a time that the types already exclude (`day`, `sessions`,
`step_at` beyond the last band), and `_ => false` in `Charge::new` for a pair that is no pair. `Registry::shipped` runs in tests only,
until M1-40 calls it.

## Gates (final state, 2026-12-25)

`cargo xtask check` ran once on the final state and passed. It stops at the first step that fails, and its last step, the spec check, said
"PASS — all checks green"; `cargo deny` said "advisories ok, bans ok, licenses ok, sources ok". The lines of its test runs were cut from the
output that I kept, so the counts come from my own last run on the same files: `core` 162, `market` 24, none failed.

Not run: anything of `ui/`, because nothing there was changed.

One slip, before the review: I sent the output of one gate run into `…/m1/p05-gate.log` by shell redirection, which `common.md` forbids. I stopped that run and
repeated it without. The file is outside the copy and holds nothing of use.

## Files (SHA-256 of the final state)

Changed by the corrections, against `…/m1/base-2`:

```
48243aa33c630e39dfb5bd68f9877e88fd7a2bec5af6391ce2e72340164f215d  crates/market/src/registry.rs                 (was bfe4e561…)
7e747cee2a2c4749775abbe52e494db8bb423356f541c9ed03adb09e84e59e9b  crates/market/src/registry/files.rs           (was f6271698…)
fb565670e5aa2abde76748dff9af0e6616bad44408911c72404f7f4e3af346ae  crates/market/src/registry/tests.rs           (was 89415147…)
736d47b75304db413e8972557e4fc34070fd2ad7c6fc8937f5962ef4d63fe75a  crates/core/src/fees.rs                       (was 800f7fab…)
a746b473bbb7bd282c9a9065f2b22a2730f3baaf75c2401f57c6664660ef8170  content/calendars/cboe_index_options.toml     (was 5f9106c1…)
```

The other files of M1-08, unchanged by them. The first seven hold work of the lead or of M1-03 and M1-05 too:

```
a0506c5666f5bb0369119295b5693547ff89618d69739bb64c3a6c4e8467460f  Cargo.toml
c065debcd329c91dc1692528b8a9e6fec7975cf50728338b6a8b92f819996130  Cargo.lock
a94d1020f09d9d42b50e2f22b254f53f5ac5048c4462fbae4f12b2adf785204b  crates/market/Cargo.toml
77c22fe978ce3b712b8cb1169f5fe5d9238707ca1711e160e0047fd01635698d  crates/core/src/lib.rs
4499ce5deadd44ab330f5b79c50ee02eeca1acedc7559778a76ba1940824e18e  crates/core/src/contract.rs
b2fffba35f4169a3c7a76fd9eaafe0351ff97d3976d1c48d4f8ce05c8d902e95  crates/core/src/reason.rs
480d559902c85029f7e8fc12176137390f05e32a1217966e49f7e07b662b43a7  docs/spec/architecture/05-identities.md
26b326a86158b41cf613bbb4494a673a993204e9cc97fdb8b657d51a71ce3a49  crates/market/src/lib.rs
1dbf7a15597a52dbe4b4210a84238393533e4a29fa3f712ffe715b29721afce9  crates/market/src/registry/files/fees.rs      (new)
f11ec5dad8dbc8baaf2553b02bf39d126d84b3d0874ba3ef551fea220121ff91  content/calendars/us_equity_options.toml      (new)
9b6305368b0e7b946c19f2a8a6005df0f3175abfec64530fd1f8aae5e9854994  content/fees/ibkr.toml                        (new)
53c14245fd6b58009b1bf7bb63e09c14744af301c81b8563a5cf2be06766b41c  content/fees/tastytrade.toml                  (new)
d80f5e6e3f96ce5ec234f4a64a9bf7251975d0f961b6e5fc403220ce491ed763  content/instruments/qqq.toml                  (new)
b5c5f1cbb37fae95010a2fd3eb00a91500b50ab60026098058ddb55e6b2a6bee  content/instruments/spx.toml                  (new)
4fec85beab728d5f3caa25da3ad797dd670ecc8fab469a215d255f9a3f3107ca  content/instruments/spy.toml                  (new)
c893ab668060e74d9124986c1129a4072bb83d7b69f63ecb6153671088769eca  content/instruments/vix.toml                  (new)
```

`deny.toml` is as it was (85902d48…). Rounding, instruments, calendars, fees and codes are all in the files above.

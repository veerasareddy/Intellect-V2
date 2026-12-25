# P02: M1-02, then M1-105, then M1-05

Working report. Whoever goes on needs nothing but this file, `common.md` and the copy
(`<old scratch folder>/m1/p02`, saved by the lead as the branch
`m1-p02-market-types`).

## Where it stands

| Task | State |
|---|---|
| M1-02 | Done. The eight points of its independent review are worked in, each with its trial (below) |
| M1-105 | Done: code, tests, break trials |
| M1-05 | Begun: nothing written yet |

**Checked on this state:** `cargo xtask check` ended with "all checks green": format, clippy with and without all
features, contract check, 1,010 tests over both feature sets, `cargo deny`, architecture test, `check-spec`.
**Red, and not mine:** the typecheck of `npm run check`, in the three files of the section "UI" below.

**Next step:** M1-05, the types of the market operations of 19 in `crates/api/src/types/market.rs`.

## M1-105: what it is

- `core/config.rs` holds the typed value (`SettingValue`), the types of the manifest with their bounds (`ValueType`:
  flag, whole number, percent, price, money, time of day with the field of its zone, choice, list), the default per
  item (`Shipped`), the field ids that stand once per instrument, venue, shield, side, VIX bucket, strategy or
  scanner (`Item`, `fields`), and the one check (`Field::check`) with its typed refusal (`ConfigError`).
- `MANIFEST` still holds `backups.keep` alone: a setting enters with the task that reads it (R2).
- The value on the wire (`api/ops/config.rs`) has the shapes of JSON only. The type of the field turns it into a
  typed value, so a text never becomes a number by its look.

**Files outside its row, agreed by the lead (rule 7).** `runtime/config_authority.rs`, `api/read/config.rs` and
`api/ops/config.rs` match on `ValueType` without a wildcard, so none compiles once there is a second kind.
`runtime/contract_suite.rs` and `desktop/tests/contract.rs` each held one line that was a refused shape in M0 and is a
value now: `"15"` and `[]` became `15.5`. In return `t_api_165_topic_config` sends `"backups.keep": "15"` and `[]`
over every transport and sees `config.apply` end REJECTED with `CONFIG_VALIDATION_FAILED`, the field and the reason;
the stored section is unchanged. `t_cfg_003_a_draft_with_a_refused_value_makes_no_version_and_applies_nothing` sees
that the journal gets no record.

**UI.** The generated type is `SettingValue = boolean | number | string | Array<string> | null`. These places no longer
compile and went to the screen developer: `ui/src/data/configEngine.ts` lines 12, 13; `ui/src/data/bridge.test.ts` lines
24, 25; `ui/src/features/config/logic/keep.ts` line 78.

**Readings.**
- A value of another type is refused by the check at `config.apply`, not as a shape at `config.save_draft`. A number
  with a decimal point stays a refused shape: a percent, a price and money are texts.
- Fields of `lane.*`, `scanner.*` and `oss.*` belong to the versions of a definition (18), so the body of a config
  version is built without them (`Defined::default()`).
- `{bucket}` is an item because M1-16 needs `target_pct_by_vix`. `{structure}`, `{account}` and `{channel}` wait for
  their milestones. `venue.{venue}.environment` is written as two rows with the broker named, because tastytrade has only
  `live`.
- A list has no bound for its length, because no row of 18 names one. No `text` type: 18 leaves it to the first task
  with such a field.

**Left to others.** The facts of the instruments ("per seed") have no case in `Shipped`: M1-08 or M1-52 adds it. The item
form of `trade_windows` needs a type of `core` with `FromStr` from M1-15; 19 writes a window with a hyphen, 12 and 18
with a dash. Bounds across two fields belong to the task that reads both. Waiting values, `NEW_FIELD`, the generator
and the words: M1-52, 53, 109, 111.

## The review of M1-02: eight points

| Point | What changed | Seen to fail |
|---|---|---|
| 1 | `FeedEvent::Bars` and `HistoryFailed` have `from` and `to`; `FeedEvent::Gap`; `Connected` is "in the epoch of this message"; `FeedCapabilities` stands in `core/market_types` with serde and `max_series: Option<u32>` | Two fields exchanged; an empty limit left out → `a_declaration_is_stored_in_the_json_of_its_first_version`. Without `from`, `to` or `Gap` the test `an_answer_names_the_whole_request` does not compile |
| 2 | `Judged::Signal` has `contract`, the strike that was chosen | Exchanged with the proposal → `a_strike_that_confirm_refused_is_stored…`, a new sample |
| 3 | Nothing: `a_value_keeps_its_place_in_the_journal_and_is_plain_in_json_and_for_a_person` of M1-105 pins the bytes and the JSON of every kind, `Unset` as null, and that JSON is not read back | JSON read back; unset as a text; the two forms exchanged |
| 4 | `Ticket` beside `TradeProposal`: contract, version of its series (decided by the lead afterwards, REQ-A-030), quantity, price, target, wealth plan, market. `Judged::Manual(Box<Ticket>)`. `Target { pct, source }` in `ExitTerms`, and as an `Option` in the ticket. `WealthPlan` in `enums.rs` and `OrderPrice` beside `EntryTerms`, word for word from P03, with the test of the five plans | Target and plan exchanged; version and quantity exchanged; percent and source exchanged; the cases of `OrderPrice` exchanged; two plans exchanged; two texts exchanged → `a_refused_ticket…`, `a_case_with_content…`, `every_closed_enum…`, `every_wealth_plan_is_a_row_of_15` |
| 5 | The new sample holds `SignalOn::Instrument` with QQQ and a put. All five Greeks, the source times and the IV rank of the approved sample have values of their own | The two fields exchanged → `a_strike_that_confirm…`; gamma and vega exchanged → `an_approved_decision…` |
| 6 | The words at `FeedEpoch` and at `MarketFeed::subscribe`. No test can hold words | — |
| 7 | `PriceBasis`, `Judge`, `WealthPlan` and also `VixBucket` stand in the list of `stored.rs` | Two values of each exchanged → `every_closed_enum_keeps_its_positions` |
| 8 | `EntryMarket::atm_strike`, optional: the listed strike nearest to the price | Exchanged with the price → `an_approved_decision…` |

- **The ticket has no side.** A Decision judges an entry: 30 decides what is risked "on a new position" and "never
  gates an exit"; a sale has its own commands (`positions.limit_exit`, `positions.flatten`) and rule (REQ-SAF-004); the
  approved ticket sends BUY only.
- `Judged::Signal` holds its signal in a box, because clippy refuses two cases of so different a size.

**P03 must follow:** `ExitTerms.target` (was `target_pct` and `target_source`), `Judged::Manual(Box<Ticket>)`,
`Judged::Signal { contract, .. }`, `WealthPlan` from `enums`, `OrderPrice` and `Target` from `signal_types`,
`FeedCapabilities` from `market_types`.

## Files (SHA-256)

Mine:

```
9bcf2215a1318a92b2edc4836ac00cf918c26bdaea003966497574f786af491d  Cargo.lock
540fd6fc58e79e22ee127eac6bc22f971c04a1043d2ad1b6537721e3c778d568  crates/adapters/Cargo.toml
628be6ee6a7bbdc7afeac26d1b7821772b70b733aa35ab392aca1f848fe1a2b9  crates/adapters/src/feed.rs
4a14e235f3fdfc572229ba2265cc364165edce7c8a5bc33e9a222cc665033d3e  crates/adapters/src/lib.rs
5849b4d7122fccdd2ae66df85e58419f800a76ea5c049652cb6f833b81737295  crates/api/src/contract_version.rs (generated)
0c9c295e8ba00cd7b9241264ae3bb5c9e70d94ee56011d6bf361745f3f3a877b  crates/api/src/ops/config.rs
6cfc8743e2ef681a71e44f880fb1b3c7547dce32fcbf1affbb987ab13502ce63  crates/api/src/read/config.rs
821fbb78cb46020a74ced8797f737294e86a41351d6ab9a040ef1f1198e5501c  crates/core/Cargo.toml
a5d828147faf3d46d1dd82f86b1ec4f25afb0e6d4d0d4d32caf4debadde0d6c0  crates/core/src/calendar.rs
cd3634dd08c7d09f3514d9a2c3b5e96a76587a0a92022e983249661a458d37f3  crates/core/src/config.rs
7f70ee539535d7f6fd92e464209caee4d6ab4a044919cb9b21b64e9cb97d3d9b  crates/core/src/contract.rs
ed849d000d0f3c0b713baf5b0cecb1da20785afeaa0042940fc34905dcd43634  crates/core/src/definition.rs
4196bb266e0c3c8454e0787eee13970acd2b9d2ae3d39b624a1b6e93e756d3b9  crates/core/src/enums.rs
b9afc8e79122f8b179096e7e657cc9fdd4364a00872845314ad07c620ab8b11f  crates/core/src/id.rs
683fb3cb8cf4bdac05d3041e14a213dfabbbeca53c4130a4f1bae2bb96b99832  crates/core/src/lib.rs
f580ed6f3359b9910d0dbe0e0ab874b9c04a7de9c40c0297445913aedba3b65c  crates/core/src/market_types.rs
e857a0737ea79563e94d8f38bfb3e7e48fabf33b20ee3504e7ca83c3d28fe532  crates/core/src/num.rs
ec8a7594ec45634c554f2112b99e5fb234c3f7698df723d396c73f9582161e75  crates/core/src/rule.rs
ebc5af0899dad3c47986ed5b9f30c23c7cb5b2d5eac1a5576e9cb04521c7be2c  crates/core/src/scope.rs
23039a8fded8a3087656185de1fefa17b46d20c247a39cbec4a127714658b9c0  crates/core/src/signal_types.rs
b590284ab646dc05cb68f53108b159c37b45cde321cf02cd6b70a14466b7d58c  crates/core/src/stored.rs
3f30fc7fd8eddcf278c81286cf1bfb3734bcd96d71fa13207a9bb30be873a0be  crates/core/src/time.rs
4b9e09404e1c019672e3e84061e5f882158becea862e1acfdd914530a8d3a48c  crates/runtime/src/config_authority.rs
745f5cc72bb3d57aae1c8653a09ac0b09b44e2f4ae5dfded75b84114db951417  crates/runtime/src/contract_suite.rs (with lines of P03)
b46306fa56a2ecbb7c7b24ee5da804e20364c57afeebfde42e699438f8c11696  desktop/tests/contract.rs
94363da87d2010ba786e6dd5b20ed52dc1e33855c7c7350ea01e2008d2d12f95  ui/src/contract/types.ts (generated)
94241ef7ee920b63d8f8488480aa851e959b86eba8237940c10ccbb970ac0d6b  ui/src/contract/version.ts (generated)
```

In the copy but not mine, leave as they are: `crates/core/src/reason.rs`, `crates/runtime/src/engine.rs` and the
lines on `Kind::Text(_)`, `Kind::Items` and `_` in `contract_suite.rs` (P03); `xtask/src/arch.rs`,
`crates/api/src/ops/mod.rs` (P00, pull request 66). P03 also changes two lines of `InstallId` in `core/id.rs`, the words
of `ScopeError::OutOfScope.kind` in `core/scope.rs`, `message()` in `api/envelope.rs`, and two
`let Event::ConfigVersionApplied(event) = … else` in the tests of `runtime/config_authority.rs`. The lead joins the
versions.

**Dependencies.** None new for the product. `core` has the dev-dependency `postcard`, which the workspace had already.

## Agreements with the lead

1. **Stored form.** serde once for all identities. A closed enum is its position in the journal and its text in
   JSON; the hand-written list `every_closed_enum_keeps_its_positions` in `stored.rs` is permanent. A record type is
   a payload of the journal: here `Decision` (for `DecisionRecorded`) and `FeedQualityChanged`. Each has its committed
   `postcard` samples in the tests of its module. Registering them in `core/event` is P03's.
2. **`MarketFeed`** is pulled with `next` and a longest wait. A replay never waits; all times come from the message.
3. **The snapshot carries the indicator values**, with an honest "none" and its cause.
4. **`Reason`, `Evidence`, `EvidenceValue` are P03's.** Write none of our own. Results of conditions are ours and hold
   their compared values as `Evidence`. A value that a condition could not read is its skip reason, never `Absent`.
5. **Reason codes.** A code enters the registry of 05 §5 only with its full entry, in the change that builds its
   refusal path. So our types carry a `ReasonCode` and no list of codes. `DUPLICATE_SIGNAL` comes with M1-17. The
   lead reserves `INTENT_VOID` and `INTENT_EXPIRED` in ADR-0049.
6. **`core/contract`** holds the price steps. The rounding to a step stands there on `TickGrid` and is written by M1-08.
   A lost cut-off or settlement time cannot be written as zero.
7. **A zone name** is checked for its form in `core`. **M1-08 has the duty to refuse a zone that does not exist.**
   `chrono-tz` is approved and fetched by the lead before M1-08.
8. **Records of the lead for 10 §8 and §9 (ADR-0049):** open interest in a table of its own, a receive time per side,
   last price with size, day volume and source time, answers of the history with their span, live bars of a provider
   kept as sent, the declaration of the feed in the recording. No SQL from this package.
9. **`OptionFigures`** (ATM IV, IV rank, expected move, put/call, net GEX, max pain) are in the stored Decision from
   its first version, each value may be absent (`docs/ui/PAGES.md` row 3). M1-13 fills them.
10. **The lengths of an `Indicator`** are chosen by the owner in the catalogue of 12. Those of 11 §5 are the lengths of
    the shipped content and of the option figures. M1-12 builds no fixed set.
11. **M1-105, three conditions.** Every new kind goes once the whole way in a test with an entry of the test: default,
    draft, refusal outside its bound with the field and the bound, stored JSON, reading back, wire. The wire form of
    the whole number does not change. A file outside `ui/src/contract` that no longer compiles is not changed but sent
    to the lead with its lines.
12. **Decided by the lead for ADR-0049** (places where two sections disagreed): SKIP ends a Decision as a FAIL does
    (12 §5). The stored kinds of a definition are `SCANNER` and `STRATEGY` (12 §9.1). The time frame and `look_at`
    belong to each condition, also in the scanner body of 19, and the scanner itself has none: M1-05 is built so.
    `exercise_style` is written `EUROPEAN` and `AMERICAN`. The VIX buckets of `target_pct_by_vix` are `under_15`,
    `15_to_20`, `20_to_25`, `from_25`; a value on a border belongs to the higher one. `display_order` of the VIX is 4.
13. **After the merge the samples of `Decision` and `FeedQualityChanged` may not change any more.** A new version of a
    record gets a new sample.

## Readings and notes of M1-02

- A zone name needs a `/`. `exchange_tz` is the zone of the calendar. Hours that begin on the evening before are not
  held. A session date is an expiry date.
- The reason of a Decision stands once, in its outcome, because only the last gate can end it.
- Observed values of the receipt are the values of the gates in the same record.
- The market at the decision is in the proposal of a strategy, and in the ticket of a manual order. A Decision that the
  signal pipeline ended has none.
- The conditions that need more than two values are served by `Chart.bars` with its lines: `ema_cross_sustained`,
  `ema_slope`, `moxy_cross_zero`, `moxy_cross_signal`, `ha_candles`, `consecutive_candles`, `price_move`,
  `price_vs_orb`.

## Break trials

Each was one small wrong change, seen to fail, and taken back (the checksums of the files are equal afterwards).
Those of the review points are in their table above.

**M1-02**

| Place | Wrong change | Caught by |
|---|---|---|
| `num::rounded` | exactly half stays; the sign of the step turned; zero divisor called out of range | `a_fraction_goes_to_the_nearest_and_a_half_away_from_zero`, `example_1…`, `a_divisor_that_reads_as_zero_is_zero` |
| `num::root` | the half dropped; a part below zero let through; zero divisor called out of range | `a_root_is_the_nearest_whole_number`, `example_3…`, `what_does_not_fit…`, `a_divisor…` |
| `num::Carried` | `read` cuts off; `as_divisor` looks at the trillionths; a price and a reading enter without their scale | `a_carried_value…`, `example_4…`, `a_price_enters_exactly` |
| `calendar` | 24:00 allowed; the one text of a minute not asked for; a zone without `/`; an empty part of a zone; close equal to open | `a_time_of_day…`, `a_zone_is…`, `hours_close…` |
| `contract::TickGrid` | a tier that does not start on a step; a bound that is not above the last; a bound off the step; no last tier; a step below zero | `a_tick_grid_covers_every_price_once` |
| `contract::SeriesTimes` | a last trade at zero; a settlement at the last trade refused | `a_series_has_its_cut_off_and_its_settlement` |
| `scope`, `id`, `stored` | the account stored masked; an unknown environment read as live; an id that is no version 7; an empty id of a venue | `a_key_holds_its_whole_account…`, `an_account_is_read…`, `a_drawn_id_is_its_16_bytes` |
| `rule` | a wrong length of a frame; a parameter on another scale | `a_time_frame_has…`, `a_decimal_is_compared…` |
| `market_types` | the key of a contract read as an instrument; two fields of `FeedQualityChanged` exchanged; two values of `HistoryState` exchanged | `a_series_key…`, `a_change_of_the_feed_quality…`, `every_closed_enum…` |
| `signal_types` | the cases of `Verdict`, `StrikeFault`, `Outcome`, `SignalOn` exchanged; two fields of `GateRecord` and of `Decision` exchanged; a gate given to another judge; the texts of `Verdict` and `Outcome` dropped | the samples, `a_case_with_content…`, `the_gates_stand…`, `a_verdict_and_an_outcome…` |
| `adapters::feed` | the text of a refusal | `a_refusal_says_what_is_missing` |

One change had no effect: `minutes > 60` for `minutes > 59`, because the comparison with the one text refused the
minute 60 as well. The check was double, so it was taken out and the reading of a time became shorter.

**M1-105** (20 runs)

| Place | Wrong change | Caught by |
|---|---|---|
| `SettingValue`, its forms | JSON and journal form exchanged; JSON read back; a list as a text; a whole number as a text; unset as a text or "none"; a list joined without a space | `a_value_keeps_its_place…` |
| `ValueType::read` | a choice not read; a whole number read from a text; a time read as a text; a price read as a percent; the refusal of money without its words | `a_text_is_read…` |
| `Field::check`, bounds | the least or the greatest value refused; no greatest value refuses all; "is below" exchanged; the greatest value lost in the refusal; a choice in small letters; only the first item of a list checked | `each_type_refuses…`, `a_value_is_accepted_from_the_least…` |
| `Field::check`, types | unset accepted everywhere; a time takes a text | `a_value_of_another_type…` |
| `fields`, items | the simulator as a venue; a side as "c"; a shield in capitals; items in the reverse order; the first default for every item; an unset default gives no setting; the text of a bucket; the order of the instruments; `{scanner}` kept when nobody is named | `a_setting_stands_once…`, `a_strategy_or_a_scanner…` |
| `calendar` | a number of minutes above a day | `a_time_of_day_has_one_text_for_each_minute` |
| `api/read/config` | the check left out; values of another section; a waiting value not compared; an unknown stored field accepted; an unreadable text called out of bounds; a waiting item of another section; a text not read by its type | `a_stored_value_outside_the_bounds…`, `a_stored_text…`, `a_section_has_all…`, `a_waiting_row_that_contradicts…`, `what_the_tables…` |
| `api/ops/config` | the TypeScript type of `values` and of `in_force` | `the_typescript_types…` |
| `config_authority` | the line of a change not JSON; the text of "is its value already" as JSON; a refused value not reported; the values of the draft not given back | `a_setting_of_each_type_goes_the_whole_way…`, `a_line_is_made…`, `t_cfg_003_…`, `the_newest_version…` |
| The contract suite | a refused value not reported (in process, headless, shell); a text taken as a whole number; a list taken as a whole number | `t_api_165_topic_config`, `t_a_018_refusals` |

## Lines no test runs

None known in M1-02 and M1-105. The words at `FeedEpoch` and at the trait `MarketFeed` bind the adapters and have no
code yet.

## A slip

Once the output of `cargo xtask check` went into a file through the shell (`target-b/check.log`, in the build folder),
which `common.md` forbids. It holds the log only. It was not done again.

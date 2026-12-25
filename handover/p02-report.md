# P02: M1-02, then M1-105, then M1-05

Working report. Whoever goes on needs nothing but this file, `common.md` and the copy
`<old scratch folder>/m1/p02j`. It is `main` with M1-02, M1-105, ADR-0049 and M1-03, and
holds M1-05. The older copy `p02` stays as it was when the lead took M1-02 and M1-105 from it.

## Where it stands

| Task | State |
|---|---|
| M1-02 | Done. The eight points of its independent review are worked in, each with its trial (below) |
| M1-105 | Done: code, tests, break trials |
| M1-05 | Done but for one list that needs `trading.rs` of P03 (the topic `events`, below): types, tests, break trials |

**Checked on `p02j`:** `cargo xtask check` went through to its last step and ended with "all checks green": format, clippy
with and without all features, contract check, 1,205 tests over both feature sets, `cargo deny`, architecture test,
`check-spec`. After it one comment in `studio.rs` changed, and format and the 98 tests of `api` ran again.
`npm run check`: typecheck, lint, dead code and 1,330 tests passed. **Not run:** `npm run test:e2e`.

**Next step:** when `api/types/trading.rs` of P03 stands, the list of the topic `events` in `studio.rs`, its line in
`declarations`, and the generator. No independent review of M1-05 has taken place yet.

## M1-05: what it is

- `api/types/text.rs`: how a type of `core` stands in a text (`Text`, `Masked`), a closed list of `core` as a union in
  TypeScript (`Word`, `words!`), `OptionSide` (CALL, PUT) and the empty request `NoFields`.
- `api/types/market.rs`: `market.*`, `player.*` and the topics `quotes`, `chain`, `bars` and `player` (T-API-020 to 024,
  026, 116 to 118, 123, 139, 140, 147 to 149, 167).
- `api/types/studio.rs`: `scanners.list`, `decisions.list`, `decisions.get`, `signals.tape`, the topics `decisions`,
  `scanners` and `studio`, `config.schema`, `validate`, `rollback`, `versions`, `export`, `import`, and all
  operations of the Studio that M1 serves (054 to 056, 129, 158 to 160, 064, 067, 069 to 072, 098 to 112, 119, 179).
- `Reauth { password }` stands in `ops/session.rs`, as agreed. The catalogue goes out as `core::rule::Primitive` writes
  it; `CatalogueRule` is its form in TypeScript, and a test holds the two equal.
- Nothing is served and the allowlist is unchanged. The files under `ui/src/contract` come from the generator alone. The
  three recordings in `ui/tests/fixtures` carry the contract version, so they were written anew with the command
  that their test names; nothing else in them changed.

**What the tests prove.** The examples of 19 are read from 19 itself and compared with what the types write, so a change of
either one fails. The closed lists of the settings are compared with the table of 18, the causes of a version with 10 §3a
and 12 §9.1, and each of the 33 fields that 18 has of a scanner or a strategy has its place in a body. A request is
read, and it is refused without each field that it needs and with one that it does not know.

**Left out, because M1 does not serve them.** M2 and M3 find them here: `market.set_focus` (T-API-025),
`studio.approve_live`, `studio.withdraw_live_approval`, `studio.live_approval`, `studio.forward_report` (131 to 134),
`recorder.status` (138).

**Waits for `api/types/trading.rs` of P03:** the snapshot of the topic `events` (T-API-157), a list of the one type for
a journal event that P03 writes there. The delta is that type itself. It is one struct and one line.

**Owed by later tasks.**

| What | Where in the specification | Task |
|---|---|---|
| `ConfigOutcome`: `command_id` (or null, directly after `state`) and `{"state": "IN_FORCE", "fields": [{"field", "value", "version"}]}` | 19 §4 Config apply, ADR-0040 | M1-53 |
| `ConfigApply`: `reauth`. A password that is accepted and that nobody checks would be wrong. `config.rollback` and `studio.restore` have it | 19 §4 Config check, 21 §5 | M1-54 |
| `CatalogueRule`: `label`, `family` and `sentence` of a rule, which the approved builder shows. They enter the entry of the catalogue first | 12 §9.2, a row of the next ADR | M1-14 |
| `DecisionRow`: the readings of the strike at the signal (EMA 8, 21, 50, Moxy, Heikin-Ashi). The approved log shows them, and the Decision must record them first. `bars` is there | a row of the next ADR | M1-16, M1-17 |
| The entry prices of the ticket (BID, MID, ASK and the discounts) have no place in 19 | REQ-UI-017 | open |

**An unknown field and a malformed `idempotency_key`.** Where both got through, found with two trials on the tests of M0:

- The key was tested for its length only. A reading that takes capital letters or a wrong character passed all tests of
  `api`, the engine and the headless transport. Now the suite sends a key of 64 capitals and one of 64 wrong letters.
- The shell checks a command itself before the engine is called. A shell that left an unknown field and a wrong key to
  the engine passed all its tests, because the engine refused them. Now `malformed()` in `desktop/tests/contract.rs` has
  both, and an unknown `command_id`, and sees that the engine is not called.
- The types that nobody serves yet are reached by no transport test. `every_type_that_a_page_sends_refuses_an_unknown_field`
  in `contract.rs` reads the sources, so a type of P03 or of a later task without the attribute fails.

**Readings.**

- Times are ISO texts with the offset of the exchange. Where 19 has a number, the text stands beside it: `applied_ts_ns` and
  `applied` in the list of versions.
- What 19 marks as optional (`live_approved?`, `open_trades?`, `reason_code?`) is sent as null or not in that state,
  because the UI knows no optional keys.
- `version` of a definition is the applied one, and in the state DRAFT that of the draft. `draft_version` is the draft that
  waits. So a page can validate after a save.
- The editor gets one `body`: the draft, or the applied version when none waits. Every applied version comes with its body,
  for the comparison of REQ-STU-011.
- A value of a body may be null, because a draft may be unfinished. Closed words are typed; an instrument, a scanner id, a
  window and a zone are plain texts, because `studio.validate` names what is wrong in them.
- Create and duplicate answer with the `id` of the new definition. The exported bundle is one text in both directions.
- `config.schema` carries the sentence of each fixed label and leaves out `affects_open_trades`, which is always false.
- `config.schema` gives a field of a definition once, with `{lane}` or `{scanner}`; M1-52 decides it.
- A missing password is null in the type, so that the refusal is `REAUTH_REQUIRED` and not a refused shape.
- A row of the tape is a signal as one strategy heard it. `cooling_until` is a time and not a number of seconds, so it does
  not grow old and is right in a played session.
- The chain and the bars send the snapshot's type as the delta. `implied` of a quote is REQ-MD-013. `market.feed_health`
  gives the quality only.
- Left out because no approved screen shows them: `origin` and `updated` of a definition, the time and the base of a
  draft, a rename in the history, the strikes that a signal left out, the plan epoch and the quota meters
  (ADR-0033).
- Notes on fields are `//` comments. A `///` would enter the TypeScript and change the contract version.
- `text.rs` differs from the copy of P03 by one shorter comment; take this one. `identity.rs` has no list, because its
  TypeScript is written by hand.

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

**M1-05, in `p02j`:**

```
92575039d5cbe306b378e84df2f5bf65171a8c3745e1bd75233e37e9c8cdf481  crates/api/src/contract.rs
c88c0935aba132122995843383aa060acc89da787d0aec918f5539070fad9247  crates/api/src/contract_version.rs (generated)
3af4a40954cbec88115ffd90687cd86f1a7549e38c6d07ab7a2edc467d487f0b  crates/api/src/ops/session.rs
7549030fa4f5e4223fde40859c389959c4acd5448fff1d47be73bb41528a793c  crates/api/src/types/market.rs
bfc4b6876ce851e4a4cfb05a0a17379ddc3bc989b0bec1d2832e684d84ec3886  crates/api/src/types/mod.rs
794a50b369733d95a77b9bea313cdd2a8b2f758be6d10c71204d5df0f49d8399  crates/api/src/types/studio.rs
f4aba83395a531e4ad4e3b266ce6086c2c12a5edc3241599928736657a233b9e  crates/api/src/types/text.rs
55f671a9918b0542ed9b6bf166609f31e189910b5ddefbf488729302f72b87da  crates/runtime/src/contract_suite.rs
a01548850497696a14162112007d81239ee00e5838f6652c514aeba4d6f02e68  desktop/tests/contract.rs
fb444993c92ed120540e03925b89449354b9a13326c33028c0d3f98bdab892bb  ui/src/contract/types.ts (generated)
ae95733006ab909cc98f22c886d9550c248bad456523390d7008adc1a5749dea  ui/src/contract/version.ts (generated)
66a610678bab2a53e2d1c2d0123db4065323b7b2b6b7f61cd3955a70819552f2  ui/tests/fixtures/config-apply.json (generated)
153f36959c3ef0f4933c6ecdfc83c266f91ff8fbfdaeb5b6b5eb1b8d3b97bf7b  ui/tests/fixtures/config-refused.json (generated)
eafef86967010cf130cf7e6b0f01dbfd07d524d3a3d2fc4e9f631cfbcfea1e62  ui/tests/fixtures/config-rejected.json (generated)
```

`contract_suite.rs` and `desktop/tests/contract.rs` got the cases for an unknown field and a wrong key; P03 has lines in
the first one too. Every join changes the contract version, so the generator and the recordings run again after it:
`cargo xtask gen-contract`, then `cargo test -p runtime --test recordings -- --ignored`.

**M1-02 and M1-105, as the lead took them from `p02`:**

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

**M1-05** (38 changes; several ran together, each aimed at a test of its own)

| Place | Wrong change | Caught by |
|---|---|---|
| `types/studio.rs`, 19 changes | a name of 19, 18 or 12 written another way (`type`, `reads`, `in_force_version`, `no_go_cooldown_s`, `bundle`, `UPDATE`, `ONLY_IF_SKIPPED`, `RENAMED`, the kinds of a parameter, the two cases of a scanner delta) | each by the test of its operation: `t_api_064…`, `t_api_179…`, `t_api_110…`, `a_body_has_a_place…`, `t_api_071…`, `t_api_070…`, `t_api_106…`, `t_api_160…`, `t_api_098…`, `t_api_159…` |
| | the parts of a flattened type no longer beside the others | `t_api_067_a_check…`, `t_api_099_and_100…`, `t_api_055_and_056…` |
| | an unknown field accepted in `CheckRollback`, `ConfigRollback`, `ScannerBody`, `ConditionGroup`, `CreateBlank`, `StudioValidate` | the test of the operation, and `every_type_that_a_page_sends…`, which named exactly these six |
| `types/market.rs`, 12 changes | a missing value left out instead of null; a renamed Greek, line, list or bucket; the two cases of `Known`; `action` renamed; a flattened type not flattened, twice; a capital of zero accepted; an unknown field accepted in `ContractBars` | the test of the operation |
| | an unknown field accepted in `QuotesRequest` | `every_type_that_a_page_sends…` alone |
| `types/text.rs`, `ops/session.rs` | call and put exchanged; an unknown field accepted in `NoFields` and in `Reauth` | `a_side_is_call_or_put…`, `a_request_without_fields…`, `a_password_asked_again…` |
| `api/envelope.rs` (restored) | a key in capitals accepted; a key with a wrong character accepted | passed all tests before; now `t_a_018_refusals` over every transport |
| `desktop/src/bridge.rs` (restored) | an unknown field and a wrong key left to the engine; the wrong key alone | passed all tests before; now `a_malformed_body_is_refused_by_each_command_and_the_engine_is_not_called` |

## Lines no test runs

None known in M1-02, M1-105 and M1-05. The words at `FeedEpoch` and at the trait `MarketFeed` bind the adapters and have no
code yet.

## A slip

Once the output of `cargo xtask check` went into a file through the shell (`target-b/check.log`, in the build folder),
which `common.md` forbids. It holds the log only. It was not done again.

## Corrections after the second reader

By another session than the author. Written by hand: `types/market.rs` and `types/studio.rs` with their tests. All other
changed files are generated.

| Point | What changed | Tests, each seen to fail first |
|---|---|---|
| 1 | `BarsRequest`, `ConfigValidate`, `StudioCreate` and `ConditionNode` are no longer read as `untagged`. `read_either` in `market.rs` looks for the field that tells the case (`symbol` or `contract_id`; `draft_hash` or `rollback_to`; `template` or `kind`; `type` or `group`) and reads this type only. `Fields` puts the name of a field before the refusal of its value, which serde leaves out. The parameters of a condition are checked by name before, because serde reads flattened fields without their names. No new crate; the four unions in TypeScript are unchanged | `a_chart_is_asked_for…`, `t_api_067_a_draft_or_an_earlier_version…`, `t_api_101…`, `a_refused_condition_names_its_field_however_deep_it_stands` (new, through `StudioSaveDraft`). `reads_only` now asks every type of `studio.rs` to name a missing and an unknown field |
| 2 | `PreviewCount.key` is `PreviewCountKey`: a `PreviewStep` (`moments`, `passed`, `cooled`, `fired`, `heard`) or a `PreviewOutcome`. `PreviewSkipped.code` is the closed list `SkipReason` of `core` | `t_api_106_what_a_preview_counts_and_why_it_skips_are_the_closed_lists_of_19` (new) reads the words from 19. Before the types existed it did not compile |
| 3 | `GammaExposure` has `currency` beside `net_gex` and `top_calls`, as the curves of 19 have it beside their amounts | `the_gamma_exposure_is_a_plain_amount_beside_its_currency` (new). It also holds the formula of 11 §6. Before the field existed it did not compile |

**Checked on the final state.** `cargo xtask check`: "all checks green", exit code 0, 1,211 tests passed over both feature
sets, none failed, 2 ignored (the writer of the recordings, once per feature set). `cargo xtask gen-contract` and the recordings
ran before it. `npm run check`: typecheck, lint, dead code, 1,330 tests in 142 files; after it only two comments in
`market.rs` changed. **Not run:** `npm run test:e2e`, and everything that opens a window.

**How a refusal reads now.** "unknown field `limit`, expected one of `symbol`, `tf`, `sessions`" · "`tf`: unknown variant
`3m`, expected one of …" · "missing field `type` or `group`" · three groups deep, one name for each level below the outermost
group: "`members`: `members`: `time_frame`: unknown variant `3m`, …".

**Break trials** (8 changes in three rounds; afterwards the checksums were those from before):

| Wrong change | Caught by |
|---|---|
| The first type is read whenever the field of the second is missing | the four tests of point 1 |
| The name before a refused value left out | the four tests of point 1 |
| The parameters of a condition not checked | `a_refused_condition…` |
| The steps in capitals; the key of a count not a plain text | both `t_api_106…`, each time |
| Two codes of `SkipReason` exchanged | `t_api_106_what_a_preview_counts…` |
| `currency` left out; `gex` under another name | `the_gamma_exposure…`, each time |

The deepest tree that the JSON parser lets through (60 groups) was read on a stack of 512 kB in a debug build; 256 kB was
too little. A thread has 2 MB or more. This was a trial and is no test.

**Readings.**

- **GEX.** 11 §6 does not leave the unit open: `gamma × open interest × 100 × spot² × 0.01` is an amount of money, in plain
  dollars and not in millions, for a move of 1 %. `core` says the same at `net_gex`. The approved page shows $M per 1 %, so it
  shortens the amount when it shows it. The wire says the currency. That the amount is for a move of 1 % stands in 11 §6 and in
  the comment only. `currency` of `Intelligence` stays, for the prices and the premiums.
- **Skip codes.** 19 §4 names seven. The union has an eighth, `RULE_UNSUPPORTED`: 12 §10 lets the one evaluator give it, and
  a preview could not write it otherwise.
- **Keys of the counts.** 19 says "each outcome", so `SIGNAL` is in the union, though no signal of a strategy ends in it.
- With both telling fields the first decides, and the other one is the unknown field. With neither, both are named. A node
  with `type` is a condition, also when a parameter is called `group`, as before. A node that is a list is refused.
- `read_either` stands in `market.rs` because only the two files were to change. `text.rs` would be the better place.

**Open, for the lead.**

- `field` in the evidence is still `body`, and the name stands in `problem`, as for every type since M0. `read_object` in
  `api/envelope.rs` writes it.
- In a type that is no union, a wrong value is still refused without its name: `expiry` of `market.chain`, a field of a
  scanner body, the `group` of the outermost group. `read_object` could read through `Fields` too.
- `SettingValue` in `ops/config.rs` is `untagged` as well. `config.save_draft` with `1.5` names no setting, and
  `config.validate` names `values` but not the setting in it.
- These corrections have had no independent review.

**Files (SHA-256).** They replace the lines of the same files in "M1-05, in `p02j`" above; the other files there are unchanged.

```
ca9df51e601bc04b5e2d0e0b6d844019d3187656b2386332e8171ef40a3bc959  crates/api/src/contract_version.rs (generated)
87b539cedd801485704439ae1309291851a0e0668049f440c6538da9b54e2ff0  crates/api/src/types/market.rs
0a6c75ebb9c3c11d51fcea254b2e882b9980c9d8a55830e6550f643a490729b6  crates/api/src/types/studio.rs
f22780565b7f5aeed4203ff27f62290276021cfc2f98397022a5ac4601443f31  ui/src/contract/types.ts (generated)
ab72a26d7f439d021221cf5a80ca3e13297b4645ce4867a5ee1d4a14e96f184a  ui/src/contract/version.ts (generated)
d429f35630b74f48e69bfb10b9b27479ef0bf74f235d809fdd3ddeb6d2895ff1  ui/tests/fixtures/config-apply.json (generated)
f591fb56e732eaab52ffc3a3dedc441ee1e7b35eed8d0decaf34167a06689cd4  ui/tests/fixtures/config-refused.json (generated)
168471568a7271d1eadce3de9cd5888946842082a1f1d2ba930f23132f2f50f6  ui/tests/fixtures/config-rejected.json (generated)
```

For the comparison of the two TypeScript files a copy of the old one was made with `cp` in the scratchpad, outside the
tree, and removed again.

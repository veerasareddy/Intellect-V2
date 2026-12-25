# P02: M1-02, then M1-105, then M1-05

Working report. Whoever goes on needs nothing but this file, `common.md` and the copy
(`<old scratch folder>/m1/p02`, saved by the lead as the branch
`m1-p02-market-types`).

## Where it stands

| Task | State |
|---|---|
| M1-02 | Everything but `core/signal_types` is written and green: `cargo test -p core -p adapters` 108 + 2 passed, clippy with `-D warnings` clean on both. Open: `core/signal_types` (design below), the stored samples of `Decision` and `FeedQualityChanged`, the break trials |
| M1-105 | Not begun. Design below, agreed with the lead |
| M1-05 | Not begun. Not before M1-105 is whole |

**Next step:** write `crates/core/src/signal_types.rs` by the design below, add `pub mod signal_types;` to
`crates/core/src/lib.rs`, and add its closed enums to the list in `crates/core/src/stored.rs`.

Not run yet on this state: the tests of the whole workspace, `--all-features`, `cargo deny`, the
architecture test, the contract check, `check-spec`, `npm run check`, any break trial.

## Files

Mine so far: `crates/core/src/{num,stored,id,scope,definition,time,rule,calendar,contract,enums,lib,market_types}.rs`,
`crates/core/Cargo.toml` (dev-dependency `postcard`), `Cargo.lock`, `crates/adapters/src/{feed,lib}.rs`,
`crates/adapters/Cargo.toml`.

In the copy but not mine, leave as they are: `crates/core/src/reason.rs`, `crates/runtime/src/contract_suite.rs`,
`crates/runtime/src/engine.rs` (P03), `xtask/src/arch.rs`, `crates/api/src/ops/mod.rs` (P00, pull request 66).
P03 also changes two lines of `InstallId` in `core/id.rs`, the words of `ScopeError::OutOfScope.kind` in
`core/scope.rs`, `message()` in `api/envelope.rs`, and two `let Event::ConfigVersionApplied(event) = … else`
in the tests of `runtime/config_authority.rs`. The lead joins the versions.

M1-105 also changes three files its row does not name, agreed by the lead (rule 7):
`runtime/config_authority.rs`, `api/read/config.rs`, `api/ops/config.rs`. Each matches on `ValueType`
without a wildcard, so none compiles once there is a second kind. Nothing else changes there: waiting
values, `NEW_FIELD`, the generator and the words stay with M1-52, 53, 109 and 111.

## Agreements with the lead

1. **Stored form.** serde once for all identities. A closed enum is its position in the journal and its text in
   JSON; the hand-written list `every_closed_enum_keeps_its_positions` in `stored.rs` is permanent. A record type is
   a payload of the journal: here `Decision` (for `DecisionRecorded`) and `FeedQualityChanged`. Each needs one
   committed `postcard` sample. Registering them in `core/event` is P03's.
2. **`MarketFeed`** is pulled with `next` and a longest wait. A replay never waits; all times come from the message.
3. **The snapshot carries the indicator values**, with an honest "none" and its cause.
4. **`Reason`, `Evidence`, `EvidenceValue` are P03's.** Write none of our own. Results of conditions are ours and hold
   their compared values as `Evidence`. A value that a condition could not read is its skip reason, never `Absent`.
   New reason codes: send them to the lead.
5. **`core/contract`** holds the price steps. The rounding to a step stands there on `TickGrid` and is written by M1-08.
   A lost cut-off or settlement time cannot be written as zero.
6. **A zone name** is checked for its form in `core`. **M1-08 has the duty to refuse a zone that does not exist.**
   `chrono-tz` is approved and fetched by the lead before M1-08.
7. **Records of the lead for 10 §8 and §9 (ADR-0049):** open interest in a table of its own, a receive time per side,
   last price with size, day volume and source time, answers of the history with their span, live bars of a provider
   kept as sent. No SQL from this package. `SideChange`, `Last`, `Bars`, `Connected`, `Disconnected`, `Alive` and
   `HistoryRequest` stay as they are.
8. **M1-105, three conditions.** Every new kind goes once the whole way in a test with an entry of the test: default,
   draft, refusal outside its bound with the field and the bound, stored JSON, reading back, wire. The wire form of
   the whole number does not change. After generating, `npm run check` runs in `ui/`; a file outside
   `ui/src/contract` that no longer compiles is not changed but sent to the lead with its lines.

## Design of `core/signal_types` (not written yet)

- `Verdict{Pass, Fail, Skip(SkipReason)}` for a condition, a group, a tree and a gate. What a group did not reach has
  none (`Option`), which is `NOT_EVALUATED`.
- `SkipReason`: the seven words of 19 §4 (Preview) and `RULE_UNSUPPORTED` (12 §10).
- `NodeResult{path, node, verdict}`, flat like the wire of 19: `node` is a group of its kind, or a condition with what
  it looks at, its time frame, its rule type and its values as `Evidence`.
- `Signal{scanner, on, price, time_frame, bar_ts, bar_count, conditions, skipped}`; `on` is a contract, or an
  instrument with a direction; `skipped` names each strike that the data gate left out, with its cause.
- `TradeProposal` as 30 §1 lists it. It has no quantity. The direction is the right of the contract. The version of
  the series is in it (REQ-A-030).
- `GateRecord{gate, verdict, values, conditions}`; the judge follows from the gate. The reason stands once, in the
  outcome of the Decision, because only the last gate can end it.
- `ConfigReceipt{config, resolved, waiting, adjustments}`. `resolved` maps a field id, or the name of a value that
  several places can give, to its value and its source. What the gates observed is in their records beside it.
- `Decision{…, outcome: Approved | NoTrade(Reason) | Suppressed(Reason), trace}`.

## Design of M1-105 (not written yet)

- `SettingValue` in `core/config` is the typed value for the engine, the receipt and the journal. The wire type of the
  same name in `api` stays apart: it has the shapes of JSON only and becomes a typed value by the entry's type.
- `ValueType` gets a flag, percent, price, money, time of day (it names the field that holds its zone), choice and
  list. No `text` type: 18 says that the first M1 task with such a field adds it.
- `… or unset` is a default that is not there. The refusal text stays "2 is outside the bounds 3 to 90".
- A field id with an item (`shield.{shield}.hard_stop_pct`) is read for a concrete id and refused when the instrument
  is unknown or the lane or scanner is not among the ids the caller knows.

## Readings and notes for the lead

- A zone name needs a `/`. `exchange_tz` is the zone of the calendar. Hours that begin on the evening before are not
  held. A session date is an expiry date.
- Observed values of the receipt are the values of the gates in the same record.
- 10 §3b allows the kinds `UNDERLYING, OSS, STRATEGY`; 12 §9.1 has `SCANNER` and `STRATEGY`.
- 08 T-FSM-003 lets a gate pass with SKIP; 12 §5 says that a SKIP ends the Decision.
- The scanner body in 19 has one `timeframe`; 12 §1 gives each condition its own.
- `exercise_style` is lower case in 11 §1 and upper case in 05.
- 18 gives no `display_order` for the VIX and names no buckets for `target_pct_by_vix`; 28 §5 names four.
- 11 §5 names fixed lengths (RSI 14, MACD 12/26/9, ADX 14, Stochastic 14/3/3, ATR 14); the approved catalogue lets the
  owner choose them, so `Indicator` carries them.
- The conditions that need more than two values are served by `Chart.bars` with its lines: `ema_cross_sustained`,
  `ema_slope`, `moxy_cross_zero`, `moxy_cross_signal`, `ha_candles`, `consecutive_candles`, `price_move`,
  `price_vs_orb`.
- The approved Trade Story shows six option figures at the decision (ATM IV, IV rank, expected move, put/call, max
  pain, net GEX), "from a snapshot the engine journals with the decision" (`docs/ui/PAGES.md`). The specification says
  only "market snapshot". Open question to the lead: are they in the record from the first version?

## Break trials

None run yet.

# P03, tasks M1-03 and M1-06: the types of the trading side

**State: M1-03 in progress. M1-06 not started.** This file is kept current after each step, so that somebody who
knows nothing of our messages can go on from it.

**Next step in one sentence:** write the remaining states of 08 (`crates/core/src/trading_types/`) and the payloads
of the trading events of 10 §2 (`crates/core/src/event/`), each with its permanent number and one stored sample, by
the plan under "What is left of M1-03".

## How to go on

- Tree: `<old scratch folder>/m1/p03` (saved by the lead on the branch
  `m1-p03-trading-types`). Rules of work: `common.md` beside it, the rows M1-03 and M1-06 of
  `docs/proposals/2026-12-24-m1-task-list.md`, and `CLAUDE.md`.
- `cargo test -p core -p adapters -p storage -p runtime -p api`, `cargo clippy --all-targets -- -D warnings`,
  `cargo xtask check` at the end.
- The task: types only, no logic. An impossible state should not be expressible. A type that a later task has to
  change is a mistake of this package, and so is a field that nobody named needs.

## Done

| Part of M1-03 | Where | State |
|---|---|---|
| `OwnerProfileChanged` (needed by M1-01) | `core/event/owner.rs`, registry in `core/event.rs` | done, accepted by the lead and by the developer of M1-01 |
| `Reason` with typed `Evidence`, the schema of a code with kinds | `core/reason.rs` | done, accepted. The codes and their new texts are still those of M0 |
| Orders: what goes to a venue and what comes back | `core/trading_types/{order,venue}.rs` | done, read in full and accepted by the lead |
| `ExecutionVenue` | `adapters/venue.rs` | done; `connect` takes the last native id (below) |
| The rule for `DurableCommand` | `xtask/src/arch.rs`, module `durable_command`, one call in `check`, one test at the end | done; not yet run on the real tree by `cargo xtask check` |

Ran green on this state: `cargo test -p core -p adapters -p storage -p runtime -p api` (core 113, adapters 2, storage
109, api 47 + 1, runtime 38 + 12 + 7 + 7 + 13 + 5, no failure) and `cargo test -p xtask --bin xtask arch` (18).
**Not run yet:** `cargo xtask check`, `node scripts/check-spec.mjs`, `npm run check`, and all break trials.

## What is left of M1-03

1. **States of 08 and the events of 10 §2.** The plan is in the last section of this file.
2. **Reason codes** (`core/reason.rs`, 05 §5, ADR-0047): the five codes of M0 get the texts of the table "Code | Its
   text from M1 on" (that second table and its paragraph then go), and these codes join the registry with the entry
   of 05 §5: GREEKS_STALE, NO_SERIES_TODAY, VENUE_REJECTED, PLAN_CAPITAL_UNKNOWN, TRADES_NOT_FINAL,
   WEALTH_COMMAND_REFUSED, BUNDLE_NOT_READABLE, STOP_NEEDS_CONFIRMATION, CONFIRMATION_REQUIRED, PLATFORM_STOPPING,
   DISK_SPACE_LOW, VENUE_NOT_READY, NOT_LOGGED_IN, REAUTH_REQUIRED, SIGN_IN_REFUSED, SIGN_IN_WAIT, OWNER_EXISTS,
   PASSWORD_NOT_ACCEPTED, SECRET_STORE_UNAVAILABLE, OWNER_SECRET_MISSING, NOT_SIMULATOR_MODE, SESSION_LOADED,
   REPLAY_NOT_FLAT, ENGINE_STOPPED, CONFIG_NOT_READABLE, NO_EQUITY, SESSION_CLOSED, NO_SESSION_TO_REPLAY,
   RISK_COMMITTED_OVER_CAPITAL. No text ends with a full stop. One test reads every code and fails when its text,
   category or evidence is missing. Follow-up: the nouns in `core/scope.rs`, `message()` in `api/envelope.rs` (whole
   numbers, money with its currency, prices and percentages as decimal text, times with their zone; a field that a
   text names and that is missing is an error of the test), the literal texts in `runtime/src/contract_suite.rs` and
   `runtime/src/engine.rs`. `api` builds its refusal from `Reason` in one place.
3. **`ApprovedIntent`** in `trading/src/risk/intent.rs` (30 §1): private constructor, a test feature until M1-27, a
   compile-fail test. It needs `TradeProposal` of P02 (`core/signal_types`), which was not there yet.
4. Break trials for everything, then the gates.

## Agreements with the lead

- `Reason` and `Evidence` are used everywhere a record or an answer carries a reason. The kinds of evidence are, in
  this permanent order: Text, Integer, Money, Price, Percent, Reading, At, Flag, Absent, Texts, Items. Evidence is
  written to JSON as the value alone, and never read back from JSON. `Absent` is null, only where the schema of the
  code allows it. `fits_schema()` is called by T-A-018 on every refusal path; reading an old record does not check
  the schema. M0's own `Refused` in `runtime/config_authority.rs` is the one place left to join with it.
- Closed enums are stored by position (postcard) and written as their text (JSON). Every closed enum of the trading
  side has its line in the one list in `core/trading_types.rs`.
- `storage/projection.rs` names every event without a projection. There is no wildcard arm.
- `VenueQuery` needs no record: it changes nothing (REQ-A-013). `next_event()` never waits; what wakes the core is
  wiring of M2. `SUBMIT_UNANSWERED` and `CHANGE_UNANSWERED` are names of causes that 08 does not spell out
  (T-FSM-025, T-FSM-232); the lead brings them into 08.
- `connect(last_recorded)` takes the highest native order id that the journal holds for the venue and environment
  (05 §1a). No id is ever given twice.
- `AccountRef` is stored as its full text and must never reach a log or a message unmasked; its `Debug` and `Display`
  are masked.
- A price step and a settlement time are read from the series; no second copy.
- `DecisionRecorded` and `FeedQualityChanged` are registered in `core/event` by this package with payloads that P02
  writes.

**Outside my rows, agreed:** `storage/src/{journal,projection,read,rebuild}.rs`, tests in
`runtime/src/config_authority.rs`, `runtime/src/contract_suite.rs`, one test line in `runtime/src/engine.rs`, the
`InstallId` lines in `core/src/{id,stored}.rs`, the nouns in `core/src/scope.rs`, `message()` in
`api/src/envelope.rs`, `postcard` as a dev-dependency of `core`, the table of 05 §5.

**Changed after the lead read it:** the constructor `DurableCommand::release` is now `after_durable_record`, because
the architecture test looks for a name in the text that nothing else has. The rule lets the name stand in
`runtime/src/trading_core.rs`, under `runtime/src/trading_core/`, in a crate's folder `tests/`, and inside a file's
`#[cfg(test)] mod tests`. So the scenario harness of M1-29 lives in `crates/runtime/tests/` or in such a module, and
not behind a feature in `src`.

## Readings taken

- `ClientRef` is `I2` and 10 characters of Crockford's base32, the rule of 05 §1a. The example there shows 9.
- An order of M1 is for one contract. The role LEG and combinations join at the end of the lists with M4.
- A venue's capabilities hold only what a task of M1 checks (T-AREQ-031 is M2).
- An empty list fits the schema of a list.
- The trait has no `disconnect`: ending a session on the owner's word is M2.

## Lines that no test runs

- `storage/src/read.rs`, `journaled_version`: the arm for an event that is no configuration version.

## Dependencies

- `adapters` depends on `core` (04 §3 allows it). `postcard` is a dev-dependency of `core`, for the stored samples.
  No licence was added.

## Plan for the states and events

The tables of 10 §3 are the measure: a record carries all that its rows need, and the projection only copies, without
a clock and without logic. Where 08 allows more than one state after an event, the record names the state after it;
otherwise the event implies it. The id of the command is in the header (`causation_id`, `idempotency_key`) and is not
repeated. The state of an account can be built again from its records alone (M1-29).

Numbers: 1 ConfigVersionApplied, 2 OwnerProfileChanged, then in the order of 10 §2: 3 TradePlanned, 4 OrderCreated,
5 OrderSubmitted, 6 OrderAcked, 7 OrderRejected, 8 OrderUnknown, 9 OrderNotSent, 10 OrderNotAccepted,
11 OrderOwnerAcknowledged, 12 OrderResolvedOffPlatform, 13 LateFillWatchReleased, 14 OrderCancelRequested,
15 OrderCancelled, 16 OrderReplaceRequested, 17 OrderReplaced, 18 OrderExpired, 19 ExecutionConfirmed,
20 CommissionReported, 21 ExecutionCorrected, 22 LedgerEntryPosted, 23 ProtectionChanged, 24 ShieldStateChanged,
25 TradeStateChanged, 26 AllocationChanged, 27 BrokerPositionObserved, 28 RiskReservationReleased, 29 ReceiptIssued,
30 DecisionRecorded (P02), 31 ReconcileMismatch, 32 ReconcileResolved, 33 ConfigFieldsActivated, 34 ModeChanged,
35 VenueStateChanged, 36 FeedQualityChanged (P02), 37 TradeWindowCaptured, 38 AlertIntentCreated, 39 AlertClosed,
40 AlertAcknowledged. Events of later milestones get their number with them.

**Open questions for the lead, with proposals:** (a) who registers the events of the definitions (10 §3b), which M1-18
and M1-39 need: this package, once P02 has the definition body; (b) the outcome of an expiry (09 §5a) has no event of
its own in 10 §2: a second case of `ExecutionConfirmed`; (c) a change that the venue refuses, and T-FSM-306, are
recorded by `OrderAcked`; (d) a holding outside the closed instruments gets no trade (`trades.instrument` is NOT NULL)
but its row in `broker_positions` and an alert; (e) TRG under USER_MANAGED has no column in 10 §3: it travels with the
policy in `AllocationChanged`; (f) `ProtectionChanged` carries the exit that stands, because 13 §5c reads it again
after a restart; (g) the series version of REQ-A-030 is in the records and has no column.

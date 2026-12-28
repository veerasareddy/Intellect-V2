# 12 — Rules and signals

Everything in this document is a **pure function** (REQ-A-006): the input is a MarketHub snapshot,
the configuration in force (18 §Activation) and the active evaluation plan; the output is a Decision record and,
when every signal gate passes, a `TradeProposal` (30 §1). Nothing here sends an order, sizes a
trade or writes state.

There is one condition language and one evaluator (ADR-0022, D-35). A scanner, a strategy's two
gates, VOG, Preview, replay, backtest, Dry Run, paper and live all call the same function (§10),
so they cannot disagree.

**Defaults are hypotheses.** The thresholds carried over from V1 (the VOG minimum of 200 bars, the
delta target and its tolerances, the premium band, the profit targets, each template scanner) are
defaults under test. They are registered in 32 §7 and none is an established edge (ADR-0027). They
run in Dry Run and on paper and produce forward evidence; a strategy version sends live entries
only with the owner's approval (16 §8).

## 1. The condition language and the scanner (REQ-SIG-001)

A condition is `[look at] · [time frame] · [indicator and relation]`, for example
`SPX · 5m · Moxy momentum crosses above the zero line`.

| Part | Choices |
|---|---|
| Look at | A tradeable instrument (SPX, SPY, QQQ), the VIX, or **the option strike** itself, which means the strike's own option bars |
| Time frame | Belongs to the condition, so one scanner may read SPX 15m, the VIX 5m and the strike's 2m chart. An instrument or the VIX: 1m, 2m, 5m, 10m, 15m, 30m, 1h, 1d. An option strike: 2m, 5m, 15m (11 §4). A condition names no frame the engine cannot supply |
| Indicator and relation | One entry of the condition catalogue (§9.2), with its parameters inside their bounds |

Conditions combine in groups `ALL`, `ANY` and `NOT`, nested within the configured depth (§9.2).

**One scanner.** There is no scanner kind to choose. A scanner definition holds:

| Field | Meaning |
|---|---|
| Instrument | The tradeable instrument whose options it signals |
| Direction | CALL or PUT |
| `cooldown_seconds` | Default 60, kept per contract (§2). **Read by the engine** (V1 lesson L-09) |
| Conditions | At least one, in nested groups. A scanner with no condition is refused at validation |
| Strike filter | Present when any condition looks at the option strike: a premium band and a delta range (§2) |

Whether a scanner is evaluated once per instrument or once per strike is derived from its
conditions. It is never stored as a choice.

A scanner reads as a sentence:

```
Buy a call on SPX when all of these are true:
  • SPX · 5m · EMA 8 crosses above EMA 21
  • SPX · 5m · Close is above EMA 21
  • SPX · 5m · ADX 14 is at least 20, with either direction
```

**Template scanners and strategies** (REQ-STU-017). Starter definitions are ordinary definitions
with origin TEMPLATE, installed once from `content/templates/`. Those that remain:

| Template | What it holds |
|---|---|
| `spx_oss_call_2m` | Scanner. Calls on SPX. The option strike · 2m · EMA 8 crosses above EMA 21. Premium band 2.50–5.00 |
| `spx_oss_put_2m` | Scanner. Puts on SPX. The same condition: a put scanner reads the put's own price, so "above" is unchanged (§10) |
| `spy_move_call_5m` | Scanner. Calls on SPY. SPY · 5m · Price has moved up by at least 5 points within the last 1 bar |
| `spy_move_put_5m` | Scanner. Puts on SPY. SPY · 5m · Price has moved down by at least 5 points within the last 1 bar |
| `spx_sr_zone_call` | Scanner. Calls on SPX at a support and resistance zone. Open item: the catalogue has no zone condition, so this template ships only when one is added (§9.2) |
| `spx_oss_2m` | Strategy. Listens to the two SPX strike scanners, trades calls and puts, Only if off (§3), Confirm at STANDARD (§6), Day Shield |

The V1 templates and rules that read an instrument outside the closed set are removed (ADR-0023).

## 2. Scanners that look at the option strike (REQ-SIG-002, REQ-SIG-003)

A scanner with a condition that looks at the option strike is evaluated per strike. Each such
condition reads that strike's **own** option bars; its other conditions read the instrument's or
the VIX's bars (REQ-SIG-002). The requirements call this scanner the OSS.

**Data gate (REQ-MD-018).** The scanner evaluates only contracts whose history state is COMPLETE
and whose live quote is execution-qualified or confirmed live. A contract that is filling,
gapped, listed late or vendor-unavailable is skipped and named in the Decision record, never
scanned on partial data (11 §4a).

**Strike filter.** Only strikes inside the premium band (`oss.{scanner}.price_min` to
`price_max`, default 2.50–5.00) and the delta range (`oss.{scanner}.delta_min` to `delta_max`)
are evaluated. A zero-priced strike never qualifies. The delta range reads the provider's delta,
so a strike whose Greeks are older than `md.greeks_max_age_ms` is not evaluated either: it is
named in the Decision record with `GREEKS_STALE` (11 §3a). A strike without a delta is treated the
same way. The price of a strike is the middle of its qualified quote (ADR-0053).

**History.** The completed bars a scanner needs on each chart are the largest warm-up of its
conditions on that chart (§9.2). That one number drives both the bar fetch and the sufficiency
check (V1 lesson).

**When.** A scanner is evaluated once at every close of the smallest time frame its conditions
name, on completed bars only, and fires at most once for that bar and contract (REQ-SIG-010). A bar that
was judged is not judged again, also when the scanner did not fire. After a restart only the bars that
close after the start are judged (ADR-0053).

**Selection.** When several strikes qualify in one evaluation, the scanner emits at most one per
direction: the strike whose price is nearest the middle of the premium band (REQ-SIG-003). When
two strikes are equally near, the lower strike is taken, so the choice never depends on the order
of the chain.
`cooldown_seconds` is kept per contract and is checked again atomically before emission. This pause, signal
cooling (§4) and the pause after a NO_GO (§6) are counted from bar close to bar close, so a replay
counts them as the live day did (ADR-0053).

**Output.** A signal `{scanner id and version, contract, direction, price, bar_ts, bar_count,
each condition's result and values}` with an idempotency key `hash(scanner, contract, bar_ts)`
(REQ-SIG-010). A scanner that does not look at the option strike names no contract: its key uses
the instrument and the direction, and the strategy that hears it selects the strike (§4).

**V1 triggers and filters as conditions.** Each looks at the option strike:

| V1 trigger or filter | Condition |
|---|---|
| EMA cross, bar-close variant | EMA fast crosses above EMA slow: the cross lies between the last two completed bars |
| Third EMA stack | EMA 21 is above EMA 50 |
| SMA18 position, price against EMA | Close is above or below SMA 18; Close is above or below the EMA |
| Moxy (MOM, ACCEL, ZERO with direction) | Moxy momentum, Moxy acceleration, Moxy against the zero line |
| Fresh Moxy cross only | Moxy momentum crosses the zero line, or its signal line, within the last N bars |
| Heikin-Ashi (green N of lookback) | At least N of the last M Heikin-Ashi candles are green |
| EMA slope | The EMA has been rising for N bars |

V1 behaviours with **no catalogue condition** are not offered. Each needs a new primitive with
its unit, golden and truth-table tests (§9.2, §10) before a definition may use it:

| V1 behaviour | What it was |
|---|---|
| EMA cross, live variant | Completed bars plus the live mark as the last point. A live-price condition must be its own named primitive (§9.2) |
| `ema50_pullback` | Moxy MOM and ZERO bull, EMA 21 > EMA 50, and the close touches EMA 50 |
| `ema_cross_then_sma18_retest` | EMA fast crossed above EMA slow within `retest_window_bars`, and the close is at or under SMA 18 while SMA 18 is rising |
| `ema8_cross_then_ema21_pullback` | First close below EMA 21 after an EMA 8 / EMA 21 cross, within a timeout in bars |
| `moxy_aggregate_zero_cross` | The Δ10–70 Moxy aggregate crosses zero; it fired on the underlying bar advance, not per strike |

## 3. Market context: the Only if gate (REQ-SIG-014, REQ-SIG-015)

The Veera rules are condition groups built from the same catalogue as scanners and VOG. They are
not a registry in code. A strategy holds them as its **Only if** gate:

- **One gate per side.** A call needs the market to agree one way and a put the other, so a
  strategy that trades both sides has one Only if gate for calls and one for puts.
- **Where it looks.** Instruments and the VIX only. A condition on the option strike belongs to
  the Confirm gate (§6).
- **Presets.** OFF, STANDARD, STRICT or CUSTOM. A preset is an ordinary condition group. Choosing
  one fills the editor; changing any condition makes the gate CUSTOM. A gate named STANDARD or
  STRICT must equal that preset's conditions or the engine refuses it, so the name on screen is
  always true.
- **One default per sub-option.** Every parameter of every condition starts at its catalogue
  default.

| Preset | For calls | For puts |
|---|---|---|
| OFF | No condition; the gate is not evaluated | The same |
| STANDARD | SPY · 5m · Close is above EMA 21. VIX · 5m · Close is below EMA 21 | SPY · 5m · Close is below EMA 21. VIX · 5m · Close is above EMA 21 |
| STRICT | STANDARD, and SPY · 10m · EMA 8 is above EMA 21, and SPY · 5m · ADX 14 is at least 20, with either direction | STANDARD, and SPY · 10m · EMA 8 is below EMA 21, and SPY · 5m · ADX 14 is at least 20, with either direction |

The V1 rule groups, written as conditions:

| V1 group | Conditions that express it |
|---|---|
| Market context | Close against EMA and EMA against EMA on SPY or the VIX, on 5m, 10m or 1d; the trend decision |
| Momentum | MACD state and MACD cross, EMA direction, ADX strength, Stochastic state and cross |
| Cross-market | The same conditions looking at another instrument of the closed set, for example QQQ · 10m · EMA 5 is above EMA 12. Rules that read an instrument outside the set are removed (ADR-0023) |
| Guards | Not stretched from the EMA (the overextension guard), Bar size against ATR at most (the spike guard), Relative volume (on SPY or QQQ; an index has no volume, §9.2) |
| Multi-timeframe | Close against SMA 18, Heikin-Ashi candles, the Moxy conditions, EMA against EMA and Hull MA direction, each on the frame the condition names |
| Time | The strategy's trade windows (§4), not a condition |

The **trend decision** is the V1 multi-timeframe verdict (STRONG_UP, LEAN_UP, CHOP, LEAN_DOWN,
STRONG_DOWN) from ROC, MACD expansion, EMA stack, ADX/DI and Stochastic on the underlying. The
VIX regime is written as conditions that look at the VIX. Both are available to every gate and
are shown on the Manual page (REQ-SIG-015).

## 4. Strategy lanes (REQ-SIG-004)

A scanner is the indicators. A strategy is the trade handling: which scanners and sides, when,
what must be true first, the order and the exit. A strategy never sets position size.

| Field | Meaning |
|---|---|
| `lane_id`, `enabled` | Immutable StrategyId, and the on/off switch (`enabled = false` is PAUSED; 08, §9.4) |
| `scanner_ids` | The ScannerIds the strategy listens to: an explicit list stored in the definition version (§9.3) |
| `direction` | CALL, PUT or BOTH |
| `only_if` | The market gate, one per side traded (§3) |
| `confirm` | The gate on the chosen strike's own chart, with the VOG data rules (§6) |
| `strike_selection` | Delta target (default 0.30) with the tolerance table below, or the strike the scanner chose when the scanner looks at the option strike |
| `shield` | RAPID or DAY. The strategy chooses a shield; the shield's numbers stay in the Shields section (13 §4) |
| `target_pct` | Profit target, resolved once at entry by the target resolution order below and persisted on the trade (REQ-A-020, REQ-SIG-017) |
| `wealth_plan` | The wealth plan the strategy's results count toward (15). Its stage capital is an upper bound the RiskAuthority applies after its own sizing (30 §3a, REQ-WM-015). The strategy never reads it |
| `per_trade_risk_pct` | Optional. A risk fraction **lower** than the global one, for this strategy's entries. It can never raise it (REQ-RSK-002, 30 §3) |
| `trade_windows` | Windows in the lane's `time_zone` (default `America/New_York`), e.g. `09:35–11:30, 13:30–15:30`, or `open+N`/`close−N` offsets (05 §3a). A window includes its start and excludes its end: with `09:35–11:30`, a signal evaluated at 09:35:00 is inside and one evaluated at 11:30:00 is outside. The time compared is the close of the signal's bar |
| `cooldown_minutes` | Signal cooling (default 15) keyed by (lane, scanner, symbol, direction) (REQ-SIG-013). A proposal of the same key that is still being decided counts as the trade of its bar, until it ends without an order (ADR-0053) |
| `max_concurrent` | Open trades allowed for this lane. The RiskAuthority judges it at every entry of the strategy and refuses with `STRATEGY_TRADES_FULL` (30 §4, ADR-0056) |
| `entry_price_basis`, `entry_discount_pct` | The quote the entry limit is priced from (BID default, MID or ASK), and how far below it (default 0). Entries are limit orders; a market entry is not offered (a 0DTE option can fill far from its quote) |
| `order_timeout_s` | Unfilled entry cancel after (default 300), counted from the release of the order; a part that has filled stays (08 "The time of an entry", ADR-0056) |

The venue is always the configured execution venue (`routing.execution_venue`, ADR-0021), never
a lane setting. Every field's id, default and bounds are in 18.

**Delta tolerance table** (REQ-SIG-005, from V1 DeltaStrikePicker):

| Case | Tolerance |
|---|---|
| Base | 0.03 |
| ATM (target Δ ≥ 0.45) | 0.02 |
| SPX deep OTM (Δ < 0.30) | 0.06 |
| SPX border OTM (Δ 0.30–0.34) | 0.06 |
| ETF OTM (Δ ≤ 0.34, ADR-0053) | 0.05 |

A target that no other row names has the base tolerance.
No strike within tolerance → `NO_STRIKE_IN_TOLERANCE` with the nearest strike and its delta. The
tolerance is never widened to find a strike (REQ-SIG-018).

**Which expiry a lane trades (ADR-0040).** A lane trades the series of its instrument's trading
class (11 §1) that expires on the instrument's **current session date**, read from the
instrument's calendar in the calendar's own zone (REQ-MD-017). When the registry names no trading
class, the class is the instrument's symbol (`SPY`, `QQQ`; 05 §1); an adjusted class such as `SPY1`
is never traded. A lane trades no other expiry. When no series expires on that date, the Decision
ends as NO_TRADE with `NO_SERIES_TODAY` (08 T-FSM-240), which names the class that was used; the next
expiry is never taken in its place (REQ-SIG-018). When the calendar has no valid record for the date,
or the chain lists a series that has no record, the gate is FAIL with `CALENDAR_UNKNOWN` (11 §1), not
`NO_SERIES_TODAY`. The strike selection gate judges this first, before it reads any delta.

**The age of the Greeks (ADR-0040).** Strike selection reads the provider's delta, so it needs a
delta that is not old. The strike the selection picks must have Greeks no older than
`md.greeks_max_age_ms` (18, 11 §3a). When they are older, or have neither a source time nor a
receive time, the gate is FAIL with `GREEKS_STALE`, which names the strike, the age and the limit. The selection does not
move to another strike because the picked one's Greeks are old. A lane that takes the strike from
its scanner passes the same check on that strike.

### Target resolution order (REQ-SIG-017, third review item 6)

Every target is configuration; no target percentage is hard-coded. At entry the first value that
is set wins, and the winning value **and its source** are persisted on the trade:

1. Owner value typed in the ticket (manual orders)
2. `lane.{lane}.target_pct_by_vix.{bucket}` for the VIX bucket at entry: `under_15`, `15_to_20`, `20_to_25` or
   `from_25`. A value on a border belongs to the higher bucket
3. `lane.{lane}.target_pct_by_instrument.{instrument}`
4. `lane.{lane}.target_pct`
5. `instrument.{instrument}.default_target_pct`
6. `manual.default_target_pct` (manual orders only)

A lane with no value at steps 2–5 cannot be enabled (`CONFIG_VALIDATION_FAILED: target_unset`).
After entry the trade keeps its persisted target; a later config change never alters it, and a
shield reprice creates a newer desired state without changing the recorded target provenance
(REQ-A-020). A trade has one target. Partial targets and a trailing stop are not in V2.0; they
are registered as hypotheses (32 §7, ADR-0035).

### Strategy fidelity (REQ-CFG-009, REQ-CFG-010, owner rule 2026-11-14)

A strategy lane does exactly what its configuration says, and the record proves it.

- **ConfigReceipt.** At the entry decision the engine writes the ConfigReceipt with the trade
  (10 `config_receipts`): config version and hash, the resolved value and source of every
  setting that mattered (lane rules, delta target and tolerance, VOG options, shield, target and
  its source, risk capital, risk fraction, loss per unit, caps, windows, cooldown) and what each
  gate observed against it. The wealth plan is one of these settings, and the plan step's values
  (30 §3a) are observed values: the week in use, the milestone, the stage capital, what of it was in
  use, both quantities and which one decided, or "plan not connected" or "no plan read". The resolved
  values are the values in force at that moment, not the body of the version, and the receipt names the
  fields that were waiting (18 §Activation).
  Trade Story shows it with a configured-versus-executed comparison (REQ-UI-052).
- **Named adjustments only.** A configured value may change only through a registered
  adjustment: entry price snapped **down** to the tick, target snapped **up**, quantity rounded
  **down** by the RiskAuthority (30 §3) or lowered by it to what the plan's free capital allows
  (30 §3a), a venue increment. Each is recorded as
  `{field, configured, applied, reason_code}`. No silent clamp, no default substituted for a
  missing value, no setting ignored: an invalid or missing value refuses the action with its
  reason (REQ-A-018).
- **No hidden strategy logic.** A lane has no rule that is not in its definition or in the
  manifest. A new behavior becomes a catalogue primitive or a manifest field with a behavior
  test first (REQ-CFG-011).
- **Saved ≠ in force.** The UI shows the latest saved version, which of its values still wait
  beside the values in force (18 §Activation), and the version each open trade runs under; a
  setting is shown as active only after the engine says it is in force (REQ-CFG-011,
  REQ-CFG-003).
- **Not a plan event.** An entry that a rail or the broker refuses, that sizes below one
  contract, that the plan step lowers or ends, or that fills in part is explained by its Decision
  record. It is never a wealth-plan event (REQ-WM-012).

## 5. Decision record (REQ-SIG-006)

Every signal produces one Decision record. Its gates run in the order below. Each gate records
PASS, FAIL or SKIP, its values and the component that judged it.

**Signal pipeline (SignalEngine, this document).** It ends in a `TradeProposal`.

| Gate | Order | PASS evidence | FAIL reason codes |
|---|---|---|---|
| Session and trade window | 1 | session state, window matched | `SESSION_CLOSED`, `TRADE_WINDOW_CLOSED` |
| Signal cooling | 2 | the bar close of the last trade, cooldown | `SIGNAL_COOLING` |
| Strategy conditions (Only if, §3) | 3 | each condition's result with values | `STRATEGY_RULE_FAILED` (condition list) |
| Strike selection | 4 | session date and expiry, contract, delta, tolerance, age of the Greeks | `NO_STRIKE_IN_TOLERANCE`, `GREEKS_STALE`, `CALENDAR_UNKNOWN`; `NO_SERIES_TODAY` ends the Decision as NO_TRADE (§4) |
| VOG (Confirm, §6) | 5 | outcome, bar count, indicator values | `VOG_NO_GO`, `VOG_INSUFFICIENT_DATA` |

**A signal ends with its session (ADR-0046).** A signal belongs to the regular session of its bar. That
session includes its start and excludes its end, as a trade window does (§4), and the time compared is the
close of the bar. So the bar that closes exactly at the session end is outside, and its Decision ends
`SESSION_CLOSED`; the session is judged before the window. When the session ends while a Decision waits at
any later gate and no order exists yet, the Decision ends `SESSION_CLOSED` too (08 T-FSM-340). It is
never carried into the next session, and no strike of that session's series is tried for it.

A gate that ends SKIP stops the Decision exactly as a FAIL does (§10). The `TradeProposal` holds
the contract, the direction, the entry and exit terms, the strategy and scanner ids and versions,
the config version and the market snapshot. It holds no quantity and no risk claim (REQ-RSK-001).

**A proposal does not wait long (ADR-0057).** A `TradeProposal` that is not yet judged `risk.intent_ttl_ms` after it was made ends
with `PROPOSAL_TOO_OLD`. The time counts by the wall clock and by the clock that is never set back (05 §3), and the first of
them that says "over" ends it; a wall clock that stands before the moment of the proposal says so too. The approval has the same
time again (30 §1). So an entry can leave at most twice `risk.intent_ttl_ms` after its proposal, about four seconds with the
shipped value. The age of a quote is counted by the same two clocks.

**After the proposal.** These gates are recorded in the same Decision record. They are defined
where their judge is defined, not here:

| Judge | Gates | Ends in | Defined in |
|---|---|---|---|
| Trading core | The proposal is not too old (`PROPOSAL_TOO_OLD`, ADR-0057); the strategy and scanner versions are ACTIVE in the plan it holds (`STRATEGY_NOT_ACTIVE`, `SCANNER_NOT_ACTIVE`); the strategy version is approved for live entries, else it runs in Dry Run (`STRATEGY_NOT_LIVE_APPROVED`) | — | §9.5, 16 §8 |
| RiskAuthority | Sizing, bounds, risk rails, the plan step (`SIZE_BELOW_ONE_CONTRACT` and `PLAN_CAPITAL_UNKNOWN` end the Decision as NO_TRADE), reservation | `ApprovedIntent` | 30 §3 to §5 |
| AccountAuthority | Mode and route, quote qualification, price band, venue readiness, an unexpired intent; and that the open liquidation window would not sell the position at once (13 §5d, ADR-0041) (`ENTRIES_DISABLED`, `VENUE_NOT_READY`, `EXPOSURE_RECONCILING`, `TRADE_WINDOW_CLOSED`) | Order | 16, REQ-API-009 |

The Decision's `trace` holds the PipelineTrace stamps (REQ-PERF-005). A FAIL or SKIP at any gate
ends the Decision with its named reason. Nothing is retried with looser values (REQ-SIG-018).

**The owner's consent (ADR-0060).** The gate `intent_valid` of a manual order holds `consent`: `TOKEN` when the order was
checked with a one-use token (19 §4), `QUICK` when it went in quick mode (REQ-UI-019). No other value exists. An automated
entry, and an order of a journal from before ADR-0060, has none, and a page shows "—".

## 6. VOG — Veera Option Gateway (REQ-SIG-007, REQ-SIG-008, REQ-SIG-009)

VOG re-checks the **selected strike's own chart** between strike selection and the proposal. It
is the strategy's **Confirm** gate: one condition group that looks only at the option strike. It
is one gate for both sides, because it always tests "option price going up" for calls and puts
alike (buying a put is buying its price rising).

**Data rules.** These are strategy settings (`lane.{lane}.vog.*` in 18), judged before the
conditions:

| Check | Default | Fails as |
|---|---|---|
| Minimum bars | 200 | INSUFFICIENT_DATA `bars:N/200` with evidence `contract_not_in_cache` or `subscribed_but_only_N_bars` |
| Last bar age (RTH) | ≤ 10 min | INSUFFICIENT_DATA `last_bar_age` |
| Fresh bars from current session | ≥ 8 | INSUFFICIENT_DATA `fresh_bars` |

The history of a strike counts as ready with the smallest minimum of bars among the ACTIVE strategies whose Confirm is on, and with the
shipped 200 when there is none. A strategy whose Confirm is off does not count, because nothing reads its number (ADR-0057).

**Conditions.** The gate's preset is OFF, STANDARD, STRICT or CUSTOM, with the preset rules of
§3. Each condition names its own time frame: 2m, 5m or 15m. The presets use 2m.

| V1 check | Condition, looking at the option strike | STANDARD | STRICT |
|---|---|---|---|
| Moxy MOM bull | Moxy momentum is bullish | yes | yes |
| Moxy ACCEL up | Moxy acceleration is up | yes | yes |
| Moxy ZERO above | Moxy is above the zero line | — | yes |
| EMA 8 > 21 | EMA 8 is above EMA 21 | yes | yes |
| EMA 21 > 50 | EMA 21 is above EMA 50 | yes | yes |
| Heikin-Ashi bullish | At least N of the last N Heikin-Ashi candles are green | 2 of 2 | 3 of 3 |
| SMA18 position | Close is above SMA 18 (below, for a retest) | — | above |
| Overextension guard | Not stretched from the EMA, at 20% | — | — |
| Downtrend block | A NOT group that holds one ALL group: EMA 21 is below EMA 50, EMA 8 is below EMA 21, Moxy is below the zero line | — | — |

V1 checks with **no catalogue condition** are not offered until a primitive exists (§9.2):

| V1 check | What it was |
|---|---|
| Soft fan | EMA 21 rising faster than EMA 50 toward a cross; it turned the 21/50 check into a pass when converging |
| EMA8 slope ≥ min | A minimum slope value. The catalogue's EMA direction counts rising bars and has no minimum |
| SMA18 slope rising | The catalogue has no SMA direction |
| Cross-retest | Fast 8, slow 21, window 15, line `ema_or_sma`, max above 0%, Moxy above zero |

Outcomes:
- **GO** — the data rules hold and the condition group is PASS.
- **NO_GO** — the condition group is FAIL when it is judged without any stop (below). Every failed condition is listed with what it
  looked at, its frame and the values it compared. The (strategy, strike, direction) is not
  re-evaluated for `no_go_cooldown_s` (default 300; a retest lane typically sets about 110).
- **INSUFFICIENT_DATA** — a data rule fails, or the group is not PASS and not NO_GO. Always a reject (V1 passed
  these trades; that is corrected). VOG also requests an on-demand backfill for the strike so the
  next signal can be evaluated.
- **BYPASSED** — only when the lane explicitly sets `vog.bypass = true`: an entry that would end
  INSUFFICIENT_DATA goes on instead, and the trade shows a badge (REQ-SIG-008). A NO_GO is never
  bypassed. The bypass is for missing market data alone: neither a group that holds a condition whose type the
  engine does not know (`RULE_UNSUPPORTED`) nor a `gate_error` is ever bypassed (ADR-0053).
- An exception inside VOG returns INSUFFICIENT_DATA with `gate_error`, never GO.

**All members are judged (ADR-0053).** A missing value must not hide a FAIL from a gate that may be bypassed. So this gate
is judged twice. The first time is that of §10, and only its PASS is GO. The second time no group stops:

| Group | Without any stop |
|---|---|
| `ALL` | FAIL when a member is FAIL; else SKIP when one is SKIP; else PASS |
| `ANY` | PASS when a member is PASS; else SKIP when one is SKIP; else FAIL |
| `NOT` | FAIL when a member is PASS; else SKIP when one is SKIP; else PASS |

FAIL the second time is NO_GO, also inside a group and whatever is missing beside it. The list of failed conditions comes
from this second time, so it is complete. Where §10 says PASS or FAIL, both agree; the second time differs only where §10
says SKIP.

**What the record shows (ADR-0054).** The conditions and the groups in the Decision are those of the second time; the
outcome of the gate follows from both. So a group can read PASS although the gate did not pass. In
`NOT[ALL[SKIP, FAIL]]` the second time ends in PASS and the first one in SKIP: the outcome is INSUFFICIENT_DATA and not GO.

**A condition whose type the engine does not know** is SKIP like any other without a value. Beside a PASS in an `ANY` it
does not block a GO (§10). An error inside the gate is different: beside it nothing is GO (above).

## 7. Sizing

This document sizes nothing. The RiskAuthority sizes every automated entry from the account's
real equity, the risk fraction and the loss per unit, rounds down only, and ends in NO_TRADE
below one contract (30 §3, REQ-RSK-002, REQ-RSK-003). It then applies the plan step: the free capital
of the lane's wealth plan can lower that quantity and never raise it (30 §3a, REQ-WM-015, ADR-0042).
Nothing in this document reads the stage capital. A strategy may only lower the risk fraction (§4).

## 8. Risk rails

The risk rails are judged by the RiskAuthority, after sizing and before the reservation (30 §4,
REQ-SIG-012). They gate **new entries only**: protection, exits, cancels and the stop ladder are
never blocked by a rail (REQ-SAF-004). A rail refuses with a reason and never reduces a
quantity; the plan step is not a rail (30 §3a). Their settings are the Risk Rails section of 18.

## 9. Scanner and Strategy Studio (REQ-STU-001 … REQ-STU-018, ADR-0020, ADR-0033, D-33)

Scanners and strategies are **data**. The owner creates, changes, pauses, archives and restores
them in Configuration without a developer, a restart or a database edit. The Rust engine owns
what a definition means and whether it may trade; the React Studio only edits definitions and
sends lifecycle commands (REQ-STU-016).

**What "100% configuration-driven" promises.** The owner can compose any scanner or strategy from
the catalogue's primitives (§9.2): any mix, any parameters within their bounds, any instrument of
the closed set, time frame and group, and can change, pause, archive and restore it. **What still
needs a developer:** a new indicator, a new kind of condition or a new execution behaviour. That
is added to the catalogue in an engine release with its unit, golden and truth-table tests. The
Studio shows the catalogue version in use and never offers a primitive the engine cannot
evaluate.

### 9.1 Entities, identity and versions
Scanners and strategies share one record shape and one lifecycle (08, definition machine).
| Field | Meaning | Rule |
|---|---|---|
| `id` | ScannerId or StrategyId (05 §1) | Immutable. Assigned at creation, unique for the life of the install, never reused. Config keys, journal records, trades, decisions and alert routes use the id and never the name |
| `kind` | `SCANNER` or `STRATEGY` | Fixed at creation. A scanner has no sub-kind (§1) |
| `name` | Display name | Changes with Rename only. Two definitions may share a name; the UI shows the id suffix. It has at least one letter or digit and at most 80 characters (ADR-0056) |
| `version` | DefinitionVersion | A new version for every applied change. **A version is never edited or deleted** (REQ-STU-001, REQ-STU-011) |
| `cause` | Why the version exists | `OWNER_EDIT`, `ROLLBACK`, `RESTORE`, `IMPORT` or `TEMPLATE` |
| `state` | DRAFT, ACTIVE, PAUSED or ARCHIVED | Held in the journaled lifecycle record, separate from config values (§9.7) |
| `origin` | `USER`, `TEMPLATE` or `IMPORT` | A TEMPLATE is an ordinary definition (REQ-STU-017) |
| `body` | The validated definition (§1 for scanners, §4 for strategies) | Validated against the catalogue version it names |
| `catalogue_version` | Rule catalogue version used to validate it | A definition naming a primitive removed from a later catalogue is refused at the next apply with `RULE_UNSUPPORTED`; it never silently changes meaning |
| Live approval | For each strategy version: approved for live entries, or not | A version without approval runs in Dry Run only and is labelled `DRY RUN ONLY`. Every edit is a new version, which starts unapproved (16 §8, REQ-RSH-006, REQ-UI-059). A new version of a scanner that the strategy listens to ends the approval (16 §8, ADR-0056; **the owner decides**) |

**A stored body that a build cannot read (ADR-0056).** Every build reads the bodies that earlier builds have stored; a test
keeps one of each form. A body that it cannot read all the same, for example one of a newer build, is never guessed.
The definition keeps its state and is set aside: the plan names it as paused, nothing of it runs, and the Studio shows its id,
its version and the reason. A strategy that listens to such a scanner waits with it. Open trades go on by their receipt.

Starter scanners and strategies ship as TEMPLATE definitions. Archiving one is permanent for that
install: an app update never re-adds, overwrites or re-enables it (REQ-STU-017).

### 9.2 Rule catalogue (REQ-STU-003, REQ-STU-004)
The catalogue is a versioned data file shipped with the engine (`content/rules/`) and read by both
the engine and the UI builder. The builder is generated from it, as the config forms are from the
manifest (REQ-CFG-001). Each primitive declares:
| Catalogue field | Meaning |
|---|---|
| `type` | The rule type key |
| `label` | The name of the rule, as the builder and the lists show it |
| `family` | The group under which the builder offers it, as in the table below |
| `sentence` | The rule as one sentence with a gap for each parameter, for example "EMA {fast} crosses above EMA {slow}". A list shows a stored condition with its gaps filled (ADR-0050). The gap of a choice is filled with the shown text of its option |
| `params` | Each parameter's type, bounds, default and plain-English label; the builder cannot produce a value outside them. A number is a fixed-point decimal (REQ-A-016). Each option of a choice has a stable key, which the definition stores, and a shown text, for example `any` and "either direction" (ADR-0053) |
| `inputs` | What it may look at (an instrument, the VIX, the option strike) and on which time frames |
| `relations` | Each relation it offers and the result at exact equality (§10) |
| `warmup_bars` | Completed bars that it needs with the longest lengths its bounds allow. With shorter lengths a condition needs fewer: as many as its indicators need for them. Fewer than that gives SKIP (ADR-0053) |
| `semantics` | One paragraph of execution semantics shown in the builder |
| `since` | Catalogue version that introduced it |

The primitives of the current catalogue:
| Family | Type keys | May look at |
|---|---|---|
| EMA, SMA, Hull, VWAP | `ema_cross`, `ema_cross_sustained`, `ema_relation`, `ema_slope`, `price_vs_ema`, `sma_relation`, `hull_direction`, `ema_distance` | An instrument, the VIX, the option strike |
| EMA, SMA, Hull, VWAP | `vwap_relation` | SPY, QQQ; SKIP on a series with no volume |
| Veera Moxy | `moxy_momentum`, `moxy_accel`, `moxy_zero`, `moxy_cross_zero`, `moxy_cross_signal` | An instrument, the VIX, the option strike |
| MACD | `macd_cross`, `macd_relation` | An instrument, the VIX, the option strike |
| RSI | `rsi_threshold`, `rsi_cross` | An instrument, the VIX, the option strike |
| Stochastic and ADX | `stoch_cross`, `stoch_relation`, `adx_threshold` | An instrument, the option strike |
| Heikin-Ashi and candles | `ha_candles`, `consecutive_candles` | An instrument, the VIX, the option strike |
| Price and range | `price_level`, `atr_expansion` | An instrument, the VIX, the option strike |
| Price and range | `price_move` | An instrument, the option strike |
| Price and range | `price_vs_orb` | An instrument |
| Volume | `rvol` | SPY, QQQ, the option strike; SKIP on a series with no volume |
| Market context | `trend_decision` | An instrument; offered from M2 on (ADR-0053) |

Validate refuses a condition that looks at something its row does not allow. `vwap_relation`
and `rvol` need volume, and an index reports none: on SPX or the VIX they are refused with
`CONFIG_VALIDATION_FAILED`, not left to SKIP on every bar (the registry field `type`, 11 §1).
`vwap_relation` on the option strike is refused the same way: VWAP is for the underlying only (11 §5,
ADR-0046). So is a scanner whose conditions are all on the daily frame: its bar closes with the
session, so no entry could ever follow (ADR-0053).

Composition: conditions combine in groups `ALL`, `ANY` or `NOT`, nested to
`studio.max_group_depth`, with at most `studio.max_conditions_per_scanner` conditions in one
scanner or gate (§9.10). An empty group is refused at validation. Evaluation semantics, fixed for
every primitive and group (the full contract is §10):
- **Completed bars only.** A live-price variant is a separate named primitive (`*_live`), never an
  option on another (11 §4). The current catalogue has none.
- **Missing data is SKIP, never PASS.** Fewer bars than the condition needs, a stale feed or an incomplete
  contract gives SKIP and the scanner does not fire (REQ-MD-018).
- **Deterministic order.** A group evaluates its members in written order and short-circuits; every
  condition evaluated, and every one skipped by short-circuit, is recorded in the Decision.
- **One evaluation, one outcome.** A scanner evaluates once per completed bar of its smallest time
  frame and fires at most once for that bar and direction (REQ-SIG-010).
A catalogue never changes a primitive's meaning in place: a changed meaning is a new `type`.

### 9.3 Strategy → scanner references (REQ-STU-005; replaces `scanner_patterns`)
A strategy lists the ScannerIds it listens to (`lane.{lane}.scanner_ids`). The V1 regex list is
removed because a rename or delete silently changed what it matched. There is no name pattern
and no tag filter: the list is explicit.
- **Every listener hears the fire (ADR-0046).** When a scanner fires, each ACTIVE strategy that lists it
  receives a signal of its own, with a Decision of its own and an idempotency key of its own: the key of
  the fire (§2) and the StrategyId. Preview counts them the same way (`heard`, 19 §4), and the RiskAuthority
  judges the entries one after the other. A strategy that trades one direction only receives no signal
  of the other one (ADR-0053).
- The id list is stored in the definition version. A scanner created or renamed later does not
  join or leave an existing version.
- A stored version is **immutable**. Nothing rewrites a strategy version when a scanner changes
  state (§9.6).
- Validation refuses an id that does not exist or is ARCHIVED (`DEFINITION_ARCHIVED`).
- A strategy with an empty scanner list evaluates **nothing**; it is never "matches everything".
- V1 import: each V1 pattern is resolved once against the imported scanners; the id list and the
  original pattern are recorded in the import receipt (REQ-CFG-009).

### 9.4 What each state means at run time
| State | Evaluated | New entries | Open trades | Listed in | In effective config |
|---|---|---|---|---|---|
| DRAFT | Only by Preview, read-only | No | None | Drafts | No |
| ACTIVE | Yes | Yes; live only with the version's approval, else Dry Run (16 §8) | Managed | Active | Yes |
| PAUSED | No | No | **Managed to closure** under the version of their entry (§9.7) | Paused, with the count of trades still open | Yes, `enabled = false` |
| ARCHIVED | No | No | **Managed to closure** under the version of their entry (§9.7) | Archived (read-only), with the count of trades still open | No |

"Finishing n open trades" is read from the trades themselves. It is not a state.

### 9.5 Apply, the plan swap and the ordering rule (REQ-STU-006, REQ-STU-007)
1. **Draft.** The owner edits a DRAFT. Nothing runs.
2. **Validate.** ConfigAuthority checks schema, bounds, catalogue version, references, limits and
   capacity (§9.10) and venue capability. Failure gives `CONFIG_VALIDATION_FAILED` with the named
   reason and evidence; nothing changes. Too little capacity has its own code, `SLOT_CAPACITY_EXCEEDED`: Validate says in
   advance what the activation would say, and the activation decides (ADR-0056).
   - All problems of a draft are named together. Three come alone with their own code: a condition that the catalogue
     does not know, a wrong value in a condition, and an instrument out of scope (ADR-0056).
   - A scanner draft is refused here too when it would move an ACTIVE or PAUSED strategy that listens to it to another
     instrument or side (ADR-0056).
3. **Preview.** The engine replays the draft over recorded sessions, read-only: no order, no
   message, no subscription change. It returns what would have fired and each condition's value.
   Apply is refused without a preview of that exact draft hash (`PREVIEW_REQUIRED`). Preview always
   runs on the Rust replay engine (§9.12). **With no session to replay it is a refusal and never a
   pass (ADR-0046):** when no stored session holds every instrument the draft reads, Preview is refused
   with `NO_SESSION_TO_REPLAY` and counts for no draft hash, so Apply stays refused. A synthetic session
   counts as a session, and the result says how many of its sessions were synthetic.
4. **Compile and activate.** In **one serialized step** (ConfigAuthority is the single writer) it
   journals the lifecycle event and the new version, compiles an immutable EvaluationPlan and
   journals `PlanActivated`. This journal record is **the linearization point of the command**:
   the command is accepted here and not earlier. The trading core then swaps the plan it holds.
5. **Effective.** The acknowledgement carries the version. The UI states only what the engine
   acknowledged.

**The ordering rule.** The trading core holds the active plan. The plan swap and every
`TradeProposal` reach it on one ordered queue (ADR-0031), so a proposal is judged against the plan
in force when it arrives. The proposal carries `(strategy_id, strategy_version, scanner_id,
scanner_version, decision_id)`. The core refuses a proposal whose strategy or scanner version is
not ACTIVE in the plan it holds. A signal for an unaffected strategy survives an unrelated plan
change, because the check compares versions.
| Where the entry is when the plan is swapped | What happens | Evidence |
|---|---|---|
| A signal in the signal pipeline, not yet a proposal | Its proposal arrives after the swap and is refused: its strategy or scanner version is not in the plan | plan check |
| A `TradeProposal` that arrived **before** the swap | Judged under the old plan; if approved it becomes an order with its own ConfigReceipt and a durable record | queue order |
| A `TradeProposal` that arrives **after** the swap | Refused with the first reason that applies: `STRATEGY_NOT_ACTIVE` or `SCANNER_NOT_ACTIVE`. This includes a version that was edited since the signal. A SUPPRESSED Decision is recorded | plan check |
| An entry order that already exists | It follows the order state machine (08). The unfilled entry of a paused or archived strategy is cancelled; one not yet sent is cancelled with no venue message. That is about the strategy: a scanner that is paused after the order was approved does not end it (ADR-0057). The entry of a strategy that was only edited is left to work under its own ConfigReceipt | order state machine |
| A fill arrives for a cancelled or cancel-pending entry | A normal late fill (08 LATE_FILL_WATCH): booked and protected under the ConfigReceipt of its own decision. The trade runs to closure (§9.7) | broker execution |
Protection, exits, cancels and Shields are not entries and are never blocked by any of this
(REQ-SIG-012, REQ-SAF-004).
**Recovery.** `PlanActivated` is durable before the plan is swapped. After a restart the trading
core loads the latest activated plan **before it accepts any proposal**.
**Serialization.** Lifecycle commands (apply, pause, resume, archive, restore) pass through
ConfigAuthority one at a time; each has an idempotency key (REQ-A-017); one naming a stale draft
or definition version is refused. Pause and archive issued together therefore have a defined
order: the second sees the state the first produced, and is refused with `DEFINITION_ARCHIVED` if
it no longer applies. Every intermediate version stays in the audit history.

### 9.6 Archiving a scanner (REQ-STU-008)
Delete means archive. A scanner has no financial obligations, so an archive takes it out of the
plan in one swap (ACTIVE, PAUSED or DRAFT → ARCHIVED).
1. The owner sees what is affected (§9.9) and confirms.
2. The engine judges the command on the state it holds when the command is applied. While an
   ACTIVE or PAUSED strategy lists the scanner, the archive is **refused** with
   `DEFINITION_REFERENCED` and the list of those strategies. The owner edits or archives them first.
   No strategy version is written by the engine on the owner's behalf.
3. Otherwise ConfigAuthority journals the archival and activates a plan without the scanner
   (§9.5). Its evaluation jobs, subscriptions and cooldowns are gone at the swap, because they are
   derived from the plan (§9.8). Subscriptions that another definition or an open trade still
   needs stay.
Kept: the archived definition and every version of it, the Decisions it produced, and every trade
that came from it. A historical version can always be shown and replayed with the scanner it
actually used.

### 9.7 Pausing or archiving a strategy, open trades and the no-resurrection rule (REQ-STU-009 … REQ-STU-011)
**New entries stop at once; open trades never do.** At the plan swap the strategy stops
evaluating, the trading core refuses its proposals and its unfilled entry orders are cancelled
(§9.5). Each open trade keeps its own ConfigReceipt and the config version it entered under
(REQ-CFG-005), so its Shield, target, stop ladder, exits and accounting continue exactly as
recorded, with no reference to the definition still being active. A fill that arrives after the
archive is booked and protected under the trade's own ConfigReceipt. The UI shows how many of the
strategy's trades are still open.
**Rollback and import.** A config rollback or import never edits a stored version and is
validated as a whole before apply (REQ-CFG-007). A strategy version it would restore that names
an ARCHIVED scanner is refused with `DEFINITION_ARCHIVED` and the list; the owner changes the
scanner list or restores the scanner first.

**What a rollback brings back (ADR-0057).** The scanners and strategies of the last plan that was activated while version N, or an
earlier one, was the latest. For each of them, as it stands today:

| Today | What happens |
|---|---|
| The same body is in force. The name and the number of the catalogue do not count as a difference | Nothing |
| ACTIVE or PAUSED with another body | A new version with the body of then, cause `ROLLBACK`. PAUSED stays PAUSED. A new strategy version has no live approval |
| DRAFT, because it was archived and restored since, and nobody has edited it | The body of then becomes its saved draft. It is not applied |
| A draft waits beside the applied version, or somebody has edited a restored one | It stays out with `DRAFT_WAITS`, because the draft would be lost |
| ARCHIVED, or a strategy that names an archived scanner | It stays out with `DEFINITION_ARCHIVED` |

What is there today and was not in that plan stays as it is. What stays out is named in the answer of the check and in the outcome, and
in no record.
- **All that comes back is judged together,** by the rules of an apply: today's catalogue, today's capacity, and the scanner that would
  move a strategy of today to another instrument or side (§9.5). When one body fails, the whole rollback is refused with the reason.
- **By today's limits.** That holds also when the rollback itself brings a higher limit back. Then it takes two steps.
- A rollback that changes no setting and brings a definition back makes a version all the same (19 §4).

**What an import brings (ADR-0057).** A body that was once applied here under the same id comes back like that, with the cause
`IMPORT`. Every other one comes as a DRAFT and has to pass validate, preview and apply. An id that was never used here becomes a new
DRAFT with the origin `IMPORT`; an id that does not have the form of one of Intellect's own stays out. Archived ones and waiting
drafts stay out as in a rollback.
**Resurrection is impossible by construction.**
- The lifecycle state is its own journaled record. Config values never contain ARCHIVED, so a
  rollback, an import or an app update restoring old config values cannot set a definition ACTIVE.
- On startup and on every apply, ConfigAuthority reads each definition's lifecycle record first.
  An id that is ARCHIVED and is named active is refused (`DEFINITION_ARCHIVED`) and audited.
- A definition returns only through **Restore**, an authenticated command creating a new DRAFT
  (`cause = RESTORE`) that goes through validate, preview and apply again. A restored strategy
  version starts without a live approval (16 §8).
**What is preserved (REQ-STU-011).** Trades, orders, executions, lots, ledger and wealth
postings, Decisions, ConfigReceipts, the journal and the audit log are never altered or removed.
Every version of every definition stays readable for ever, whether it was applied or not. No
definition is ever deleted; a draft that was never applied costs one row.

### 9.8 Jobs, subscriptions and cooldowns are derived from the plan (REQ-STU-008)
Nothing is registered per definition, so nothing can be left behind.
- **Derived at every swap.** The set of evaluation jobs, market-data subscriptions, history
  interest and cooldowns is computed from the active plan at every plan swap. A definition that is
  not ACTIVE in the plan contributes nothing to it.
- **Open trades bring their own data.** The quotes and history that protect an open trade and its
  Shield come from the trade itself (11 §3), never from its strategy. Pausing or archiving a
  strategy cannot drop data a surviving position needs.
- **Shared subscriptions stay** while the plan or an open trade still needs them.
- **The contracts that stay subscribed for the recorder alone** (11 §3, place 6) belong to no definition. They
  stand in neither of the sets that are compared here, in 20 or in a test, and they never block an apply
  (ADR-0049).
| Rule kept | Checked by |
|---|---|
| The running job, subscription and cooldown sets equal the sets derived from the active plan and the open trades, before and after any create, edit, pause, resume, archive or restore; repeated create-then-archive cycles leave them unchanged | REQ-STU-018 (26 §3e) |
| A `TradeProposal` of a strategy or scanner version that is not ACTIVE in the plan is refused | REQ-STU-007 (26 §3e) |

### 9.9 What an archive affects (REQ-STU-012)
Before the owner confirms an archive, the Studio shows what the engine reports as affected, read
with the dependencies query (19):
- the strategies that reference a scanner, which is the list that would refuse the archive (§9.6);
- alert routes that name the definition;
- for a strategy, its open trades and working orders, with counts and exposure: the money at risk in the open trades, by the ledger
  (19 §4, ADR-0057);
- the history that remains readable (Decisions, trades, versions).
The list is information, not a token. The engine judges the archive command against the state it
holds when the command is applied, never against what the UI showed. If the state changed in
between, the result is the engine's: an archive that has become refused is refused with its
reason, and the UI shows it.

### 9.10 Limits and capacity (REQ-STU-014)
There is no count limit on definitions. The limits are:
- **Catalogue bounds, at Validate.** A scanner or a gate beyond
  `studio.max_conditions_per_scanner`, or a group nested beyond `studio.max_group_depth`, is
  refused with `CONFIG_VALIDATION_FAILED` and the numbers. They count for a draft at Validate and at Apply. A lower limit
  stops nothing that runs, and a paused definition can be resumed (ADR-0056).
- **Provider capacity, at activation.** Activating a definition is refused when the active plan
  would then need more market-data subscriptions than the provider's certified capacity (31),
  after the subscription priority rules (11 §3) are applied (`SLOT_CAPACITY_EXCEEDED`), naming
  what is in use and what it would add.
Archived definitions need no subscription and do not count.

### 9.11 Rename, duplicate and templates (REQ-STU-015, REQ-STU-017)
- **Rename** changes `name` only, takes effect at once, creates no new plan and no new version.
- **Duplicate** creates a new id with the source's body as a DRAFT. It copies no cooldown, history
  or runtime state, and a duplicated strategy references the same ScannerIds until changed. It
  copies no live approval.
- **Templates** ship as definitions with `origin = TEMPLATE`, installed once from
  `content/templates/`. The owner may edit, pause, duplicate or archive them; an app update only
  offers new templates as DRAFTs the owner may adopt. **A template is installed as a DRAFT**, at first
  run too (ADR-0046). It passes Validate, Preview and Apply like any other draft, and nothing of it runs
  before. The scanners are applied first: the strategy draft names them, and it fails validation with
  `CONFIG_VALIDATION_FAILED` until each of them is ACTIVE or PAUSED (18, `lane.{lane}.scanner_ids`). A CI
  test validates every shipped template against the shipped catalogue, the scanners before the strategies.

### 9.12 Preview and the build mapping (REQ-STU-006)
Preview is a replay of the draft over recorded sessions on the Rust replay engine, with the one
evaluator of §10 and the one fill model (33 §5, ADR-0028). There is no second Preview engine: a
Preview result is always an evaluated result. Preview covers at most
`studio.preview_max_sessions` sessions. A Preview never approves a strategy for live entries;
only the owner does (16 §8).
The build order is in 27. M0 holds the id, version and lifecycle types and the catalogue schema
types in `core`. M1 builds the definition registry with four states, the plan swap, the one
evaluator and Preview on replay. M3 builds the live-approval command and its Studio screen. The
Studio acceptance tests are in 26 §3e (REQ-STU-018).

## 10. Evaluator contract (REQ-STU-004, REQ-SIG-018, REQ-TEST-013)

One function in `trading/signal` evaluates a condition tree. Scanners, the Only if and Confirm
gates, validation, Preview, replay, backtest, Dry Run, paper and live all call it (REQ-A-006).

**Inputs.**
- The completed bars of each chart a condition names: what it looks at, on its time frame. A bar
  that has not closed is never an input.
- For a scanner that looks at the option strike: each strike's quote with its age, for the strike
  filter and the data gate (§2).
- The definition version and the catalogue version it was validated against.
- The evaluation time. The function reads no clock and holds no state, so the same inputs always
  give the same result.

**Outputs.** For every condition: PASS, FAIL or SKIP, the values it compared and, for a SKIP, the
reason. For every group and for the tree: PASS, FAIL or SKIP. A condition that a group did not
reach is recorded as NOT_EVALUATED. All of it is written into the Decision record (REQ-SIG-006).

**Missing or stale data is SKIP, never PASS.** A condition is SKIP when:
- the chart has fewer completed bars than the condition's warm-up;
- the indicator has no value on the bar;
- the series is not current: its newest completed bar is not the bar of the latest bucket that
  has ended (11 §4). An older bar is never evaluated as the current one;
- the series' feed is in any state but LIVE (08 §Feed quality, REQ-MD-002), or the contract's history is not COMPLETE
  (REQ-MD-018);
- the series cannot supply what the condition needs, for example volume;
- the engine does not know the condition's type (`RULE_UNSUPPORTED`).

One missing value is enough, also when the other values would settle the condition (ADR-0053).

**Groups.** Members are evaluated in written order.

| Group | PASS | Otherwise | Stops at |
|---|---|---|---|
| `ALL` | Every member is PASS | The result of the first member that is not PASS: FAIL or SKIP | The first member that is not PASS |
| `ANY` | One member is PASS; a SKIP before it does not block it | SKIP when no member is PASS and one is SKIP; else FAIL | The first member that is PASS |
| `NOT` | Every member is FAIL ("none of these is true") | FAIL when the first member that is not FAIL is PASS; SKIP when it is SKIP | The first member that is not FAIL |

A scanner fires only when its tree is PASS. A gate lets an entry on only when its group is PASS.
A SKIP is never a PASS at any level, and `NOT` of a SKIP is SKIP. The Confirm gate is judged a second time
without any stop, to find a FAIL behind a SKIP (§6).

**Exact equality.** The catalogue records, for every relation of every primitive, the result when
the two sides are exactly equal (§9.2). Values are fixed-point, so equal is exact (REQ-A-016).

| Relation | Rule | At exact equality |
|---|---|---|
| above; bullish; up | left > right | FAIL |
| below; bearish; down | left < right | FAIL |
| crosses above | The bar before: left ≤ right. This bar: left > right | Touching counts as the old side, so a cross is one bar and only one |
| crosses below | The bar before: left ≥ right. This bar: left < right | The same |
| at least | left ≥ right | PASS |
| at most; no more than | left ≤ right | PASS |
| rising; falling | The value is above, or below, the bar before | FAIL for both |
| green; red | Close above, or below, the open | A candle with close equal to open is neither |

**Calls and puts.** The evaluator never inverts a relation because the side is a put. Mirroring
is written, not inferred:
- A condition on the option strike reads the option's own price, which rises for a winning call
  and for a winning put alike. The Confirm gate is therefore the same for both sides (§6).
- A condition on an instrument or the VIX is written per side. The put preset of the Only if gate
  is the written mirror of the call preset (§3).

**No relaxation (REQ-SIG-018).** Every condition is evaluated exactly as its definition version
writes it. The engine never widens a band, lowers a threshold, drops a condition, lengthens a
window, counts a SKIP as a PASS or tries a second set of values in order to produce a trade. A
scanner or strategy that finds no qualifying setup produces no trade, and that is a correct
outcome (REQ-G-006). Only a new version applied by the owner changes a rule.

**Tests** (26).

| Suite | Proves |
|---|---|
| Truth tables (REQ-TEST-013) | For every relation of every catalogue primitive: true, false, exactly equal, missing data, stale data and the inverse relation, each mirrored for a call and a put |
| Golden vectors (REQ-STU-003) | Every primitive against vectors in `testdata/golden/`, each with its provenance (ADR-0026) |
| Groups (REQ-STU-004) | `ALL`, `ANY` and `NOT` over every mix of PASS, FAIL and SKIP, with the order and the stop recorded |
| One evaluator (REQ-TEST-014) | One recorded session through backtest, replay and Dry Run gives identical decisions |
| No relaxation (REQ-SIG-018) | A session with no qualifying setup ends with no trade and no changed threshold |

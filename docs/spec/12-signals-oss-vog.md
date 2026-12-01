# 12 — Signals: Scanners, OSS, Strategies, VOG, Sizer, Risk Rails

Everything in this document is a **pure function** (REQ-A-006): input is a MarketHub snapshot
plus the effective config version; output is a Decision record and, when approved, an
EntryIntent. Nothing here sends orders or writes state.

## 1. Scanners and the custom scanner builder
> **ADR-0022 (D-35) supersedes the split below.** There is one scanner and one condition language: `[look at] · [time frame] · [indicator and relation]`, looking at an
> instrument, the VIX or the option strike. §1 to §4 and §6 describe the same ideas as they were first written; the Studio's catalogue (§9.2) is the authority.

A scanner is a declarative rule set (REQ-SIG-001):

```json
{
  "name": "spx_5pt_breakout_call",
  "symbol": "SPX",
  "timeframe": "5m",
  "direction": "CALL",
  "rules": [
    {"type": "ema_cross", "fast": 8, "slow": 21, "direction": "above"},
    {"type": "vwap_relation", "relation": "above"},
    {"type": "adx_threshold", "min": 20}
  ],
  "logic": "ALL"
}
```

Rule catalogue (fixed; a new rule type needs code review): `ema_cross`,
`ema_cross_sustained`, `ema_relation`, `ema_slope`, `macd_cross`, `macd_relation`,
`rsi_threshold`, `stoch_cross`, `stoch_relation`, `adx_threshold`, `vwap_relation`,
`atr_expansion`, `consecutive_candles`, `price_vs_orb`, `price_vs_ema`, `vix_ema_relation`,
`cross_market_sync`, and every Veera rule key in §3 as `veera_<key>`.

Built-in scanners carried from V1 as templates in the starter content pack:
`es_512_curl`, `es_5pt_move_call/put`, `es_8pt_move_call/put`, `es_one_box_scalper_call/put`,
`spx_sr_zone_call`, `spy_5pt_move_call/put`.

## 2. Option Strike Scanner (OSS)

**Data gate (REQ-MD-018).** The OSS evaluates only contracts whose history state is COMPLETE and
whose live quote is execution-qualified or confirmed live. A contract that is filling, gapped,
listed late or vendor-unavailable is skipped and named in the Decision record, never scanned on
partial data (11 §4a).

OSS scans every subscribed strike's **own** option bars (REQ-SIG-002).

**Layer 2 — option chart (runs first).** One trigger mode per scanner:

| Trigger mode | Fires when |
|---|---|
| `ema_cross` | EMA fast crosses EMA slow on the option series. Live variant uses completed bars plus the live mark as the last point; bar-close variant requires the cross between the last two completed bars |
| `ema50_pullback` | Moxy MOM and ZERO bull, EMA21 > EMA50, and the close touches EMA50 |
| `ema_cross_then_sma18_retest` | EMA fast crossed above EMA slow within `retest_window_bars` and the close is at or under SMA18 while SMA18 is rising |
| `ema8_cross_then_ema21_pullback` | First close below EMA21 after an EMA8/EMA21 cross, within a timeout in bars |
| `moxy_aggregate_zero_cross` | The Δ10–70 Moxy aggregate crosses zero (fires on the underlying bar advance, not per strike) |

Optional Layer 2 filters (each on/off): third EMA stack, SMA18 position, price vs EMA, Moxy
(MOM/ACCEL/ZERO with direction), Heikin-Ashi (green N of lookback), fresh Moxy cross only,
EMA slope.

**Layer 1 — underlying Veera rules (runs only after Layer 2 passes).** The same registry and
dispatch as strategy lanes (REQ-SIG-014).

**Fields** (full list with defaults in 18-config-manifest): instrument, direction
(CALL/PUT/BOTH), price band (default 2.50–5.00), timeframe (default 120 s), EMA fast/slow/third
(8/21/50), trigger mode, filters, `cooldown_seconds` (default 60, **read by the engine** —
V1 lesson L-09), `required_history_bars` (one number drives both the bar fetch and the
sufficiency gate — V1 lesson).

**Selection.** When several strikes qualify in one pass, OSS emits at most one per direction:
the strike whose price is nearest the middle of the price band (REQ-SIG-003). A zero-priced
strike never qualifies. Cooldown is checked again atomically before emission.

**Output.** A signal `{scanner, contract, direction, price, timeframe, trigger, bar_count,
indicator_values}` with an idempotency key `hash(scanner, contract, bar_ts, trigger)`
(REQ-SIG-010).

## 3. Veera rule registry (REQ-SIG-014)

One registry, used by OSS Layer 1 and strategy lanes, with one default per sub-option:

| Group | Keys |
|---|---|
| Market context | `spy_ema`, `vix_ema`, `vix_21_200`, `vix_12_5_10m`, `trend_decision`, `daily_4_8_ema` |
| Momentum | `macd`, `ema_slope`, `adx_5m`, `stoch_10m` |
| Cross-market | `es_5_12_10m`, `nq_5_12_10m`, `qqq_5_12_10m` |
| Guards | `overextension_guard`, `spike_guard`, `volume`, `rvol` |
| Multi-timeframe | `sma18_{2m,5m,10m,30m}`, `ha_{2m,5m,10m,30m}`, `moxy_{2m,5m,10m,30m}`, `ema_{2m,5m}`, `hma_{2m,5m,15m,30m,1h}` |
| Time | `trade_hours` (windows) |

`trend_decision` is the V1 multi-timeframe verdict (STRONG_UP/DOWN, LEAN_UP/DOWN, CHOP) from
ROC, MACD expansion, EMA stack, ADX/DI and Stochastic on the underlying (REQ-SIG-015).

## 4. Strategy lanes (REQ-SIG-004)

| Field | Meaning |
|---|---|
| `lane_id`, `enabled` | Immutable StrategyId, and the on/off switch (`enabled = false` is PAUSED; 08, 12 §9) |
| `scanner_ids` | ScannerIds the strategy listens to. An optional `scanner_selector` is resolved to this list when validated and the list is stored in the version (§9.3); the V1 regex list is no longer a runtime relation |
| `veera_rules` | Enabled rule keys with sub-options. In the Studio these are the **Only if** gate, one per side the strategy trades (a call needs the market to agree one way, a put the other), and the VOG settings are the **Confirm on the strike's chart** gate, one for both sides because each side looks at its own option (ADR-0022 addendum) |
| `direction` | CALL, PUT or BOTH |
| `strike_selection` | Delta target (default 0.30) with the tolerance table below, or "pre-selected by OSS" |
| `vog` | VOG settings (§6) or bypass |
| `shield` | RAPID or DAY |
| `target_pct` | Profit target, resolved once at entry by the target resolution order below and persisted on the trade (REQ-A-020, REQ-SIG-017) |
| `wealth_plan` | Plan used for sizing. Optional: when unset a trade is sized by the custom amount in the configuration (`manual.default_capital`, Manual ticket capital), never by a plan chosen silently (ADR-0022 addendum b) |
| `trade_windows` | Windows in the lane's `time_zone` (default `America/New_York`), e.g. `09:35–11:30, 13:30–15:30`, or `open+N`/`close−N` offsets (05 §3a) |
| `cooldown_minutes` | Signal cooling (default 15) keyed by (lane, scanner, symbol, direction) (REQ-SIG-013) |
| `max_concurrent` | Open trades allowed for this lane |
| `execution` | Instrument; after-hours ES-only routing flag (REQ-SIG-016). The venue is always the configured execution venue (`routing.execution_venue`, ADR-0021), never a lane setting |
| `entry_price_basis`, `entry_discount_pct` | The quote the entry limit is priced from (BID default, MID or ASK), and how far below it (default 0). Entries are limit orders; a market entry is not offered (a 0DTE option can fill far from its quote) |
| `order_timeout_s` | Unfilled entry cancel after (default 300) |

**Delta tolerance table** (REQ-SIG-005, from V1 DeltaStrikePicker):

| Case | Tolerance |
|---|---|
| Base | 0.03 |
| ATM (target Δ ≥ 0.45) | 0.02 |
| ES/NQ in last 90 min of session | 0.04 |
| ES extended hours, OTM (Δ ≤ 0.30) | 0.12 |
| ES RTH opening 09:30–10:00, OTM | 0.04 |
| SPX deep OTM (Δ < 0.30) | 0.06 |
| SPX border OTM (Δ 0.30–0.34) | 0.06 |
| ETF OTM | 0.05 |

No strike within tolerance → `NO_STRIKE_IN_TOLERANCE` with the nearest strike and its delta.

### Target resolution order (REQ-SIG-017, third review item 6)

Every target is configuration; no target percentage is hard-coded. At entry the first value that
is set wins, and the winning value **and its source** are persisted on the trade:

1. Owner value typed in the ticket (manual orders)
2. `lane.{lane}.target_pct_by_vix.{bucket}` for the VIX bucket at entry
3. `lane.{lane}.target_pct_by_instrument.{instrument}`
4. `lane.{lane}.target_pct`
5. `instrument.{instrument}.default_target_pct`
6. `manual.default_target_pct` (manual orders only)

A lane with no value at steps 2–5 cannot be enabled (`CONFIG_VALIDATION_FAILED: target_unset`).
After entry the trade keeps its persisted target; a later config change never alters it, and a
shield reprice creates a newer desired state without changing the recorded target provenance
(REQ-A-020). Partial targets T1/T2/T3 (29 IFL-066, D-22) use the same order per level.

### Strategy fidelity (REQ-CFG-009, REQ-CFG-010, owner rule 2026-11-14)

A strategy lane does exactly what its configuration says, and the record proves it.

- **ConfigReceipt.** At the entry decision the engine writes the ConfigReceipt with the trade
  (10 `config_receipts`): config version and hash, the resolved value and source of every
  setting that mattered (lane rules, delta target and tolerance, VOG options, shield, target and
  its source, wealth level, allocation %, rounding mode, caps, windows, cooldown) and what each
  gate observed against it. Trade Story shows it with a configured-versus-executed comparison
  (REQ-UI-052).
- **Named adjustments only.** A configured value may change only through a registered
  adjustment: entry price snapped **down** to the tick, target snapped **up**, quantity rounded
  by `wealth.rounding_mode`, a configured `max_contracts_cap`, a venue increment. Each is
  recorded as `{field, configured, applied, reason_code}`. No silent clamp, no default
  substituted for a missing value, no setting ignored: an invalid or missing value refuses the
  action with its reason (REQ-A-018).
- **No hidden strategy logic.** A lane has no rule that is not in the manifest. A new behavior
  becomes a manifest field with a behavior test first (REQ-CFG-011).
- **Saved ≠ effective.** The UI shows the saved version, the engine's effective version and the
  version each open trade runs under; a setting is shown as active only after the engine
  acknowledges it (REQ-CFG-011, REQ-CFG-003).
- **Plan fidelity.** Where a rail or the broker stops the entry the plan asked for, the
  difference is a PLAN_DEVIATION (15 §8), never a silently smaller trade.

## 5. Decision record (REQ-SIG-006)

| Gate | Order | PASS evidence | FAIL reason codes |
|---|---|---|---|
| Session and trade window | 1 | session state, window matched | `SESSION_CLOSED`, `TRADE_WINDOW_CLOSED` |
| Signal cooling | 2 | last trade ts, cooldown | `SIGNAL_COOLING` |
| Strategy rules | 3 | each rule's pass with values | `STRATEGY_RULE_FAILED` (rule list) |
| Strike selection | 4 | contract, delta, tolerance | `NO_STRIKE_IN_TOLERANCE` |
| VOG | 5 | outcome, bar count, indicator values | `VOG_NO_GO`, `VOG_INSUFFICIENT_DATA` |
| Sizing | 6 | plan level, capital, price, qty | `UNAFFORDABLE_PREMIUM` |
| Risk rails | 7 | each rail's headroom | `RISK_*`, `KILL_SWITCH` |
| Mode | 8 | entries enabled, book | `ENTRIES_DISABLED`, `VENUE_NOT_READY`, `EXPOSURE_RECONCILING` |

Each gate records PASS, FAIL or SKIP and its values; the decision's `trace` holds the
PipelineTrace stamps (REQ-PERF-005).

## 6. VOG — Veera Option Gateway (REQ-SIG-007, REQ-SIG-008, REQ-SIG-009)

VOG re-checks the **selected strike's own chart** between strike selection and sizing. It
always tests "option price going up" for calls and puts alike (buying a put is buying its
price rising).

| Check | Default | Fails as |
|---|---|---|
| Minimum bars | 200 | INSUFFICIENT_DATA `bars:N/200` with evidence `contract_not_in_cache` or `subscribed_but_only_N_bars` |
| Last bar age (RTH) | ≤ 10 min | INSUFFICIENT_DATA `last_bar_age` |
| Fresh bars from current session | ≥ 8 | INSUFFICIENT_DATA `fresh_bars` |
| Moxy MOM bull | on | NO_GO `moxy_mom_not_bull` |
| Moxy ACCEL up | on | NO_GO `moxy_accel_not_up` |
| Moxy ZERO above | off | NO_GO `moxy_not_above_zero` |
| EMA 8 > 21 | on | NO_GO `ema_8_vs_21_failed` |
| EMA 21 > 50 | on | NO_GO `ema_21_vs_50_failed` |
| Soft fan (21 rising faster than 50 toward cross) | off | — (turns the 21/50 check into a pass when converging) |
| EMA8 slope ≥ min | off | NO_GO `ema_slope_8_below_min` |
| Heikin-Ashi last 2 bullish | on | NO_GO `ha_k_of_n_not_bullish` |
| SMA18 position (price above, or below for retest) | off | NO_GO `price_below_sma18` / `price_above_sma18` |
| SMA18 slope rising | off | NO_GO `sma18_slope_not_rising` |
| Overextension guard | off, 20% | NO_GO `overextended` |
| Downtrend block (EMA50 > 21 > 8 and Moxy < 0) | off | NO_GO `downtrend_block` (fail closed `downtrend_block_unavailable`) |
| Cross-retest (fast 8, slow 21, window 15, line `ema_or_sma`, max above 0%, Moxy above zero) | off | NO_GO `cross_retest:<reason>` |
| Timeframe | 2m (or 5m) | — |

Outcomes:
- **GO** — all enabled checks pass.
- **NO_GO** — at least one check fails; every failure is listed. The (strategy, strike,
  direction) is not re-evaluated for `no_go_cooldown_seconds` (default 300; a retest lane
  typically sets about 110).
- **INSUFFICIENT_DATA** — always a reject (V1 passed these trades; that is corrected). VOG
  also requests an on-demand backfill for the strike so the next signal can be evaluated.
- **BYPASSED** — only when the lane explicitly sets `vog.bypass = true`; shown as a badge.
- An exception inside VOG returns INSUFFICIENT_DATA with `gate_error`, never GO.

## 7. Sizer (REQ-SIG-011)

```
level_capital = plan level for current week (trade_start, T1, T2 or T3 by milestone)
effective     = level_capital × allocation_pct
raw_qty       = effective ÷ (live_price × multiplier)
qty           = round(raw_qty, rounding_mode)      # UP (default), DOWN, NEAREST
qty           = min(qty, max_contracts_cap)        # when cap > 0
qty < 1       → UNAFFORDABLE_PREMIUM with max affordable premium in evidence
```

- `live_price` is the current executable price from the MarketHub, never a scanner snapshot.
- When the order price moves by more than one tick after sizing, the sizer runs again with the
  new price (REQ-SIG-011).
- Seed floor and sizing credit come from 15-wealth.

## 8. Risk rails (REQ-SIG-012)

| Rail | Scope | Default | On breach |
|---|---|---|---|
| Max daily loss | Owner (PortfolioGuard) and per account | $1,000 owner; off per account | `RISK_DAILY_LOSS`; entries off for the session |
| Max open positions | Per account | 5 | `RISK_MAX_POSITIONS` |
| Max quantity per contract | Per account | 50 | `RISK_MAX_QTY` |
| Max orders per second | Per account | 5 | `RISK_ORDER_RATE` |
| Fat-finger band | Per order | limit within 20% of NBBO mid | `RISK_FAT_FINGER` |
| Kill switch | Owner | off | `KILL_SWITCH`; platform → EXIT_ONLY |

Rails gate **new entries only**. Protection, exits, cancels and the stop ladder are never
blocked by a rail.

## 9. Scanner and Strategy Studio (REQ-STU-001 … 022, P0, ADR-0020, D-33)

Scanners and strategies are **data**. The owner creates, changes and removes them in Configuration
without a developer, a restart or a database edit. The Rust engine owns what a definition means and
whether it may trade; the React Studio only edits definitions and sends lifecycle commands
(REQ-STU-016).

**What "100% configuration-driven" promises.** The owner can compose any scanner or strategy from the
catalogue's primitives (§9.2): any mix, any parameters within their bounds, any instrument,
timeframe and group, and can change, pause, delete and restore it. **What still needs a developer:** a
new indicator, a new kind of condition or a new execution behaviour. That is added to the catalogue in
an engine release with its unit and golden tests. The Studio shows the catalogue version in use and
never offers a primitive the engine cannot evaluate.

### 9.1 Entities, identity and versions
Both kinds share one record shape and one lifecycle (08, definition FSM). Scanner kinds are
`UNDERLYING` (§1) and `OSS` (§2).
| Field | Meaning | Rule |
|---|---|---|
| `id` | ScannerId or StrategyId (05 §1) | Immutable. Assigned at creation, unique for the life of the install, never reused. Config keys, journal records, trades, decisions and alert routes use the id and never the name |
| `kind` | `UNDERLYING`, `OSS` or `STRATEGY` | Fixed at creation |
| `name` | Display name | Changes with Rename only. Two definitions may share a name; the UI shows the id suffix |
| `version` | DefinitionVersion | A new version for every applied change. **A version is never edited or deleted** (REQ-STU-001, REQ-STU-019) |
| `cause` | Why the version exists | `OWNER_EDIT`, `SCANNER_RETIRED`, `ROLLBACK`, `RESTORE`, `IMPORT` or `TEMPLATE`. A system-made version also records `derived_from` and `caused_by_command` |
| `owner` | PrincipalId | One principal in V2.0 (REQ-GLB-008) |
| `state` | Lifecycle state | Held in the journaled lifecycle record, separate from config values (§9.7) |
| `origin` | `USER`, `TEMPLATE` or `IMPORT` | A TEMPLATE is an ordinary definition (REQ-STU-017) |
| `body` | The validated definition (§9.2, and §4 for strategies) | Validated against the catalogue version it names |
| `catalogue_version` | Rule catalogue version used to validate it | A definition naming a primitive removed from a later catalogue is refused at the next apply with `RULE_UNSUPPORTED`; it never silently changes meaning |
Starter scanners and strategies ship as TEMPLATE definitions. Deleting one is permanent for that
install: a content-pack update never re-adds, overwrites or re-enables it (REQ-STU-017).

### 9.2 Rule catalogue (REQ-STU-003, REQ-STU-004)
The catalogue is a versioned, signed data file shipped with the engine and read by both the engine
and the UI builder (the UI form is generated from it, as the config forms are from the manifest,
REQ-CFG-001). Each primitive declares:
| Catalogue field | Meaning |
|---|---|
| `type` | The rule type key (the §1 list, and `veera_<key>`) |
| `params` | Each parameter's type, bounds, default and plain-English label; the builder cannot produce a value outside them |
| `inputs` | The timeframes, instruments and price basis it may use |
| `warmup_bars` | Completed bars required before it can evaluate; fewer gives SKIP |
| `semantics` | One paragraph of execution semantics shown in the builder |
| `since` | Catalogue version that introduced it |
Composition: conditions combine in groups `ALL`, `ANY` or `NOT`, nested to
`studio.max_group_depth`. Evaluation semantics, fixed for every primitive and group:
- **Completed bars only.** A live-price variant is a separate named primitive (`*_live`), never an
  option on another (11 §4).
- **Missing data is SKIP, never PASS.** Fewer than `warmup_bars` bars, a stale feed or an incomplete
  contract gives SKIP and the scanner does not fire (REQ-MD-018).
- **Deterministic order.** A group evaluates its members in written order and short-circuits; every
  condition evaluated, and every one skipped by short-circuit, is recorded in the Decision.
- **One evaluation, one outcome.** A scanner evaluates once per completed bar of its timeframe and
  fires at most once for that bar and direction (REQ-SIG-010).
A catalogue never changes a primitive's meaning in place: a changed meaning is a new `type`.

### 9.3 Strategy → scanner references (REQ-STU-005; replaces `scanner_patterns`)
A strategy lists the ScannerIds it listens to (`lane.{lane}.scanner_ids`). The V1 regex list is
removed as a runtime relation because a rename or delete silently changed what it matched.
- A **selector** (`lane.{lane}.scanner_selector`) only *picks* scanners in the editor. When the
  draft is validated it is resolved to explicit ids and **that id list is stored in the definition
  version**. A scanner created or renamed later does not join or leave an existing version.
- A stored version is **immutable**. When a referenced scanner is retired, no existing version is
  edited: ConfigAuthority writes a **successor version** of each affected strategy (§9.6).
- Validation refuses an id that does not exist, is ARCHIVED or PURGED, or is of the wrong kind
  (`DEFINITION_ARCHIVED`).
- A strategy with an empty scanner list evaluates **nothing**; it is never "matches everything".
- V1 import: each V1 pattern is resolved once against the imported scanners; the id list and the
  original pattern are recorded in the import receipt (REQ-CFG-009).

### 9.4 What each state means at run time
| State | Evaluated | New entries | Claims held (§9.8) | Open obligations | Listed in | In effective config |
|---|---|---|---|---|---|---|
| DRAFT | Only by Preview, read-only | No | None | None | Drafts | No |
| ACTIVE | Yes | Yes | By its rules | Managed | Active | Yes |
| PAUSED | No | No | Released unless another owner needs them | Managed | Paused | Yes, `enabled = false` |
| RETIRING | No | No | Its own released; **obligation holders keep theirs** | **Managed to the end**: open trades and every unresolved entry order (§9.7) | Retiring, with what is left | No |
| ARCHIVED | No | No | None | None | Archived (read-only) | No |
| PURGED | No | No | None | None | Nowhere; the id is reserved | No |

### 9.5 Apply, the plan swap and the ordering rule (REQ-STU-006, REQ-STU-007, REQ-STU-020)
1. **Draft.** The owner edits a DRAFT. Nothing runs.
2. **Validate.** ConfigAuthority checks schema, bounds, catalogue version, references, quotas (§9.10),
   slot capacity and venue capability. Failure gives `CONFIG_VALIDATION_FAILED` with the named
   reason and evidence; nothing changes.
3. **Preview.** The engine replays the draft over recorded bars, read-only: no order, no message, no
   subscription change. It returns what would have fired and each condition's value. Apply is refused
   without a preview of that exact draft hash (`PREVIEW_REQUIRED`). A preview states which engine
   produced it (§9.12); a stub never satisfies this step outside the test profile.
4. **Compile and activate.** In **one serialized step** (ConfigAuthority is the single writer) it
   journals the lifecycle events and any successor versions, compiles an immutable EvaluationPlan, and
   journals `PlanActivated(epoch)`. This journal record is **the linearization point of the command**:
   the command is ACCEPTED here and not earlier. It then posts `PlanBarrier(epoch)` to the SignalEngine
   and into the input ring of **every AccountAuthority**.
5. **Effective.** The acknowledgement carries the version and the epoch.

**The ordering rule.** For each account, the order of messages in its own input ring is the order of
truth. An EntryIntent that reaches the ring before the barrier is judged under the old plan; one
after it is judged under the new. The signal thread may evaluate under an older plan than the account
now holds; the check below catches that. At the barrier the account, in this order:
1. adopts the new plan;
2. **revokes** every entry command that is still unsent and belongs to a deactivated or superseded
   strategy version, or whose originating scanner is deactivated or superseded: the dispatcher's
   queue entry changes `QUEUED → REVOKED` by one compare-and-swap, the order becomes
   `CANCELLED(REVOKED_BEFORE_SEND)`, the trade `ABANDONED(STRATEGY_NOT_ACTIVE)`, the reservation is
   released. The evidence is the CAS result: **nothing was written to the venue**. The dispatcher's own
   `QUEUED → CLAIMED` is the competing CAS, so exactly one wins and a command is never both sent and
   revoked;
3. leaves every command already claimed or sent alone (it is a submitted order, see the table);
4. journals `PlanBarrierApplied(account, epoch)` and reports it to ConfigAuthority.
| Where the entry is when the barrier is processed | What happens | Evidence |
|---|---|---|
| A signal in the SignalEngine, not yet an intent | Dropped when taken from the queue: its strategy or scanner version is not in the plan | plan check |
| An EntryIntent in an account ring **before** the barrier | Judged under the old plan; if allowed it becomes PLANNED, a CREATED order and a durable record | ring order |
| Authorized, command still QUEUED in the dispatcher | **Revoked** as above; no venue byte | dispatcher CAS |
| Command already CLAIMED or sent (SUBMITTING, ACKED, PARTIAL, CANCEL_PENDING, UNKNOWN) | **Not revoked.** It is a submitted order and follows the order FSM. For a *deactivated* strategy its unfilled working entry is cancelled (CANCEL_PENDING until the venue confirms); for a merely *superseded* one it is left to work | order FSM |
| An EntryIntent in the ring **after** the barrier | Refused with the first reason that applies: `STRATEGY_NOT_ACTIVE`, `SCANNER_NOT_ACTIVE`, or `PLAN_EPOCH_STALE` (both ACTIVE but edited since the signal: the intent's version is not the plan's). A SUPPRESSED Decision is recorded | plan check |
| A fill arrives for a cancelled or cancel-pending entry | A normal late fill (08 LATE_FILL_WATCH): booked, protected under the ConfigReceipt of its own decision, and an obligation that keeps the strategy RETIRING | broker execution |
**Why the revoke rule differs before and after the claim.** An entry that was authorized before the
barrier was judged correctly under the old plan, and the ring rule does not undo that judgement. The
revoke is a separate safety rule: an *unsent* entry of a deactivated or superseded version is withdrawn
because withdrawing costs nothing (no venue byte exists) and a stale version must not start new venue
exposure after `ENTRIES_STOPPED`. After the CLAIM the order may already be at the venue, so the only
permitted action is an order-FSM action (cancel a deactivated strategy's unfilled entry; let a merely
superseded one work under its own ConfigReceipt). Deleting a scanner supersedes its strategies' versions,
so the same split applies to them.
The intent carries `(strategy_id, strategy_version, scanner_id, scanner_version, plan_epoch,
decision_id)`; the check compares versions with the plan's, not epochs, so a signal for an
unaffected strategy survives an unrelated plan change. Protection, exits, cancels and Shields are
not entries and are never blocked by any of this (REQ-SIG-012).
**Acknowledgement phases** (08, retirement FSM): `ACCEPTED` (the journal record), `ENTRIES_STOPPED`
(every account has applied the barrier), then `CLEANUP_COMPLETE` (§9.8). The UI states only what the
current phase proves and never says "cleaned" before `CLEANUP_COMPLETE`.
**Recovery.** `PlanActivated` is durable before any barrier is posted. After a crash each account
applies the barrier of the latest activated epoch **before it processes any EntryIntent**, and an
account that has not applied it accepts no entry (`studio_barrier_lag`, SCOPE).
**Serialization.** Lifecycle commands (pause, delete, apply, restore) pass through ConfigAuthority
one at a time; each gets its own epoch and an idempotency key (REQ-A-017); one naming a stale draft or
definition version is refused. Pause and delete issued together therefore have a defined order: the
second sees the state the first produced, and is refused with `DEFINITION_RETIRING` or
`DEFINITION_ARCHIVED` if it no longer applies. Every intermediate version stays in the audit history.

### 9.6 Deleting a scanner (REQ-STU-008, REQ-STU-019)
A scanner has no financial obligations, so a delete retires it in one plan epoch (ACTIVE or PAUSED →
ARCHIVED). In order:
1. Inspect dependencies (§9.9); the owner confirms with the DependencyToken.
2. **One serialized ConfigAuthority step** (§9.5 step 4): re-check the token's structural part
   (`DEPENDENCIES_CHANGED` on a mismatch); journal the scanner's archival; for **each strategy that
   references it, write a successor version** (`cause = SCANNER_RETIRED`, `derived_from` = its version
   in force, `caused_by_command` = this command), identical to that version except that the scanner id
   is absent; if the successor lists no scanner the strategy is also PAUSED(`NO_SCANNER`) in the same
   epoch (T-FSM-198); compile the plan from the successors; journal `PlanActivated`. **No existing
   version is edited.** Its `definition_versions` and `definition_refs` rows, and every ConfigReceipt
   that names it, stay byte-identical, so a historical version can always be shown and replayed with
   the scanner it actually used.
3. Barrier (§9.5): signals from the scanner are dropped; unsent entry commands originating from it, and
   from the superseded strategy versions, are revoked. This is `ENTRIES_STOPPED`.
4. Cleanup (§9.8): stop its jobs and timers; release its claims; invalidate queued signals; clear its
   cooldowns, caches and bar-count markers; remove it from alert routes and active lists. Shared
   resources stay while another owner still holds a claim. This ends in `CLEANUP_COMPLETE`.
Kept: the archived definition and every version of it, the Decisions it produced, and every trade
that came from it. The owner sees, before confirming, each affected strategy's successor and whether
it will be PAUSED(`NO_SCANNER`) (§9.9).

### 9.7 Deleting a strategy, obligations and the no-resurrection rule (REQ-STU-009 … 011)
**New entries stop at once; obligations never do.** At the barrier the strategy stops evaluating and
the AccountAuthority refuses its intents and revokes its unsent entries (§9.5). Each open trade keeps
its own ConfigReceipt and the config version it entered under (REQ-CFG-005), so its Shield, target,
stop ladder, exits and accounting continue exactly as recorded, with no reference to the definition
still being active.
**A strategy's obligations** are all of: (1) any trade not CLOSED_FINAL (OPEN, EXITING,
FLAT_PENDING_FINAL, RECONCILING); (2) any PLANNED trade, and any entry order in CREATED, SUBMITTING,
ACKED, PARTIAL, CANCEL_PENDING or UNKNOWN, including an order under LATE_FILL_WATCH; (3) any receipt
that is not FINAL. The strategy is RETIRING while any exists and becomes ARCHIVED only when **all are
empty, shown by evidence under L17 and never by a timer**: an UNKNOWN entry order keeps it RETIRING
until the venue's lookup or the owner's recorded resolution ends it (T-FSM-209). A fill that arrives
after the delete is therefore always attributed to a strategy that still exists as RETIRING.
**Rollback and import.** A config rollback or import never edits a stored version. If a strategy
version it would restore names a RETIRING, ARCHIVED or PURGED scanner, it is applied as a **new version**
(`cause = ROLLBACK` or `IMPORT`) without that scanner, the exclusion is listed in `evidence.excluded`
and shown as a diff before the owner confirms, and the strategy is PAUSED(`NO_SCANNER`) if none remains
(T-FSM-211).
**Resurrection is impossible by construction.**
- The lifecycle state is its own journaled record. Config values never contain it, so a rollback,
  import or content-pack update restoring old config values cannot set a definition ACTIVE.
- On startup and on every apply, ConfigAuthority reads each definition's lifecycle record first. An id
  that is RETIRING, ARCHIVED or PURGED and is named active is refused (`DEFINITION_ARCHIVED` or
  `DEFINITION_RETIRING`) and audited.
- A definition returns only through **Restore**, an authenticated command creating a new DRAFT that
  goes through validate, preview and apply again. Restore of a RETIRING definition is refused.
**What is preserved, and when a body may be purged (REQ-STU-011).** Trades, orders, executions, lots,
ledger and wealth postings, Decisions, ConfigReceipts, the journal and the audit log are never altered
or removed. **A definition that was ever applied is kept as a read-only tombstone for ever**, with
every version, because applied versions are referenced by plans, receipts and the journal. Only a
definition that **was never applied** and that nothing refers to may be purged, by the single canonical
predicate `can_purge` (10 §3b). The id stays reserved either way.

### 9.8 Resource claims, cleanup and the cleanup invariants (REQ-STU-013, REQ-STU-021)
Every runtime resource a definition causes is registered in a resource ledger kept by the component
that creates it (SignalEngine for evaluation jobs, caches and cooldowns; MarketHub for subscriptions
and history interest). No new crate or thread.
**Claims are sets, not counters.** A claim is the pair `(resource key, owner id)`. A resource exists if
and only if its claim set is non-empty. Adding or removing a claim is a set operation, so doing it twice
has the effect of doing it once: **a claim can never be released twice**. The venue unsubscribe is sent
only when a set becomes empty, and is itself idempotent at the venue.
**Owners.** A definition owns the claims its evaluation needs. **Obligation holders own their own
claims:** an open trade holds `trade:<TradeId>` and a Shield holds `shield:<ExposureKey>` for the
quotes and history that protect them. They are never held under the strategy id, so retiring a
strategy cannot release data a surviving position needs.
**Cleanup is a reconcile, not a script.** The engine computes the *desired* claim set from the
effective plan and from all open obligations, compares it with the ledger, and removes only what is
extra. It can run any number of times and be interrupted at any step; running it again finishes the job
and changes nothing already done. Its progress (attempts, last error, phase times) is journaled and
kept in `retirements` for audit; **correctness never depends on that record**, because after a restart
the desired set is recomputed from the plan and the journal.
**Completion.** Cleanup ends in `CLEANUP_COMPLETE` when the ledger holds nothing for the retired id.
Until then the retirement is *in progress*, not an orphan: `studio_orphan_resources` is evaluated only
after `CLEANUP_COMPLETE` or after `studio.cleanup_deadline_s` (default 30 s). A failed or slow step
moves the retirement to `CLEANUP_RETRYING` with backoff, and after three failures to `CLEANUP_STUCK`
(REPORT, retries continue); entries stay stopped throughout.
| # | Cleanup invariant | Checked by |
|---|---|---|
| CI-1 | After `CLEANUP_COMPLETE`, the ledger holds no task, timer, cache, cooldown, queued signal or claim for the id | `studio_orphan_resources` (HEAL) |
| CI-2 | Every market-data subscription exists iff its claim set is non-empty | MarketHub subscription test |
| CI-3 | The effective plan contains only definitions whose lifecycle state is ACTIVE or PAUSED | `studio_stale_evaluation` (SCOPE) |
| CI-4 | No strategy in the plan references a scanner that is not in the plan | validation, and the same invariant |
| CI-5 | No entry command for a deactivated or superseded definition version moves from QUEUED to CLAIMED after its account applied the barrier | dispatcher CAS test |
| CI-6 | No queued signal for a retired scanner remains after `CLEANUP_COMPLETE` | `studio_orphan_resources` |
| CI-7 | No definition is ACTIVE in the plan while its journaled state is RETIRING, ARCHIVED or PURGED | `studio_resurrected_definition` (SCOPE) |
| CI-8 | A RETIRING strategy whose obligations are all empty becomes ARCHIVED within 60 s | `studio_retiring_stuck` (HEAL) |
| CI-9 | An open trade of a retired strategy still has its protection, ConfigReceipt, ledger entries and its own data claims | protection invariants (13) |
| CI-10 | Repeated create-then-delete cycles return task, claim and cache counts to the baseline | T-STU-024 |
| CI-11 | An id is never assigned twice | registry primary key (10 §3b) |
| CI-12 | config.db lifecycle rows equal the journal's lifecycle events at boot | boot check (10 §4) |
| CI-13 | Releasing a claim twice changes nothing; a repeated cleanup run releases nothing already released | claim-set property test |
| CI-14 | An account entering a plan epoch it has not yet applied accepts no entry | `studio_barrier_lag` (SCOPE) |

### 9.9 Dependency inspection and confirmation (REQ-STU-012)
`GET /v1/studio/definitions/{id}/dependencies` returns the affected objects and a DependencyToken:
- scanners and strategies that reference it, and for each strategy the **successor version** that
  would be written (`from_version`, `to_version`, the scanner removed, and whether it will be
  PAUSED(`NO_SCANNER`)), so the owner sees the diff;
- alert routes that name it;
- **open obligations** for a strategy (open trades, working and unresolved entry orders, active
  Shields and exits, counts and exposure);
- the claims it holds, which are shared and stay, and which are released;
- the history that remains readable (Decisions, trades, versions).
**What the token covers.** The token hashes the *structure*: referrers and their version numbers, alert
routes, claim sets, the definition's own version and the current plan epoch. It is re-checked **inside
the serialized ConfigAuthority step** (§9.5 step 4), so no other lifecycle change can occur between the
check and the journal write. **Obligations are not trusted from the inspection**: they are recomputed
at the account barrier, which is their single authoritative point. A delete therefore proceeds on
actual obligations (RETIRING or ARCHIVED as they really are), and the UI shows the result. A changed
structure gives `DEPENDENCIES_CHANGED` and the new inspection; a changed obligation count does not
refuse the delete, because it can only make the outcome RETIRING.

### 9.10 Quotas and capacity (REQ-STU-014)
Quotas are config (`studio.*` in 18) and apply at Validate. Creating a DRAFT beyond
`studio.max_scanners` or `studio.max_strategies` is refused (`QUOTA_EXCEEDED`). Activating a scanner is
also refused when its subscriptions would exceed the market-data slot limit after the subscription
priority rules (11 §3) are applied (`SLOT_CAPACITY_EXCEEDED`), naming the slots in use and what it
would add. Archived and purged definitions do not count.

### 9.11 Rename, duplicate and templates (REQ-STU-015, REQ-STU-017)
- **Rename** changes `name` only, takes effect at once, creates no plan epoch and no new rule version.
- **Duplicate** creates a new id with the source's body as a DRAFT. It copies no cooldown, history,
  claim or runtime state, and a duplicated strategy references the same ScannerIds until changed.
- **Templates** ship as definitions with `origin = TEMPLATE`. The owner may edit, pause, duplicate or
  delete them; a content-pack update only offers new templates as DRAFTs the owner may adopt.

### 9.12 Preview engines and the build mapping (REQ-STU-022)
Every Preview result carries `engine`: **`REPLAY`** (the real `research` replay over recorded bars,
S5) or **`STUB`** (a recorded-fixture stand-in, S2 only). A STUB result is labelled
`NOT_EVALUATED` and `SIMULATED` in the response and in the UI, shows no fires as findings, and
**can never authorize a strategy**: it satisfies `PREVIEW_REQUIRED` only in the `test` build profile; a
release build, and any activation against a live-environment account, refuse it with
`PREVIEW_NOT_EVALUATED`. S2 tests that use the stub are reported as `PASSED_ON_STUB` and are not counted
toward certification; the same tests run again in S5 with `REPLAY` (26 §3e).
S0 holds the id, version, epoch and lifecycle types and the catalogue schema types in `core`. S2 builds
ConfigAuthority's definition registry, lifecycle, successor versions, the serialized plan activation,
the account barrier and dispatcher revoke, dependency inspection and the Preview *contract*. S5 builds
the SignalEngine's plan evaluation, the resource ledger and reconcile, real Preview through
`research`, and connects the Studio screens (the baseline's "S7 declarative scanner and strategy editor"
is our S5). T-STU tests and scenarios 56 – 74 are in 26.

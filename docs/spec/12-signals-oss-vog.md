# 12 — Signals: Scanners, OSS, Strategies, VOG, Sizer, Risk Rails

Everything in this document is a **pure function** (REQ-A-006): input is a MarketHub snapshot
plus the effective config version; output is a Decision record and, when approved, an
EntryIntent. Nothing here sends orders or writes state.

## 1. Underlying scanners and the custom scanner builder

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
| `lane_id`, `enabled` | Identity and on/off |
| `scanner_patterns` | Regex list matched against signal scanner names |
| `veera_rules` | Enabled rule keys with sub-options |
| `direction` | CALL, PUT or BOTH |
| `strike_selection` | Delta target (default 0.30) with the tolerance table below, or "pre-selected by OSS" |
| `vog` | VOG settings (§6) or bypass |
| `shield` | RAPID or DAY |
| `target_pct` | Profit target, resolved once at entry by the target resolution order below and persisted on the trade (REQ-A-020, REQ-SIG-017) |
| `wealth_plan` | Plan used for sizing |
| `trade_windows` | ET windows, e.g. `09:35–11:30, 13:30–15:30` |
| `cooldown_minutes` | Signal cooling (default 15) keyed by (lane, scanner, symbol, direction) (REQ-SIG-013) |
| `max_concurrent` | Open trades allowed for this lane |
| `execution` | Venue and instrument; after-hours ES-only routing flag (REQ-SIG-016) |
| `entry_discount_pct` | Limit below bid at entry (default 0) |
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

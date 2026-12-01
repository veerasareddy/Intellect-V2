# 18 — Config Manifest

Every setting is declared once here (REQ-CFG-001). Phase 2 turns this table into
`config/manifest.toml`; a build step generates the Rust struct, the zod schema, the UI form
and the reference page from it. CI fails if any field is not read by the engine
(REQ-CFG-002).

## Manifest entry format

| Key | Meaning |
|---|---|
| `id` | Dotted path, e.g. `shield.rapid.hard_stop_pct` |
| `section` | Config page section |
| `label`, `help` | UI text |
| `type` | `bool`, `int`, `pct`, `px`, `money`, `minutes`, `seconds`, `enum`, `time`, `text`, `list` |
| `unit`, `min`, `max`, `default` | Validation and default |
| `scope` | `global`, `instrument`, `strategy`, `scanner`, `venue` |
| `activation` | `HOT` (next event), `NEXT_TRADE` (new trades only), `NEXT_FLAT` (when no exposure), `RESTART` (REQ-CFG-004) |
| `affects_open_trades` | Always `false`: trades keep their entry config version (REQ-CFG-005) |
| `ui_widget` | `toggle`, `number`, `percent`, `select`, `time`, `chips`, `table` |

`{lane}`, `{scanner}`, `{instrument}`, `{venue}` and `{shield}` in an ID mean one entry per item.

## Brokers & Routing

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `venue.{venue}.enabled` | bool | false | — | RESTART | REQ-G-003 |
| `venue.{venue}.environment` | enum paper/live | paper | — | NEXT_FLAT | REQ-G-003 |
| `venue.ibkr.host` | text | 127.0.0.1 | — | RESTART | REQ-G-003 |
| `venue.ibkr.port_paper` | int | 7497 | 1–65535 | RESTART | REQ-G-003 |
| `venue.ibkr.port_live` | int | 7496 | 1–65535 | RESTART | REQ-G-003 |
| `venue.ibkr.client_id_base` | int | 700 | 500–999 | RESTART | REQ-G-008 |
| `venue.{venue}.ack_timeout_ms` | int | 3000 (IBKR), 5000 (REST) | 500–15000 | HOT | REQ-A-013 |
| `routing.data_venue` | enum venue | tastytrade | linked venues; one for every instrument (ADR-0021) | NEXT_FLAT | REQ-MD-004 |
| `routing.execution_venue` | enum venue | ibkr | linked venues; one for every instrument and lane (ADR-0021) | NEXT_TRADE | REQ-A-019 |
| `protection.replace_gap_max_ms` | ms | 2000 | 250–10,000 | HOT | REQ-PRT-016 |
| `order.unknown_escalate_s` | seconds | 30 | 5–300 | HOT | REQ-A-026 |
| `order.unknown_min_settle_s` | seconds | 60 | 10–600 | HOT | REQ-A-026 |
| `venue.reconcile_interval_s` | seconds | 5 | 1–60 | HOT | REQ-ACC-007 |

## Instruments

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `instrument.{instrument}.enabled` | bool | true | — | NEXT_FLAT | REQ-G-004 |
| `instrument.{instrument}.tradeable` | bool | true | the six traded instruments; VIX is regime-only and is not listed | NEXT_TRADE | REQ-G-004 |
| `instrument.{instrument}.scannable` | bool | true | — | HOT | REQ-G-004 |
| `instrument.{instrument}.multiplier` | int | per seed | 1–1000 | RESTART | REQ-G-005 |
| `instrument.{instrument}.strike_step` | px | per seed | > 0 | RESTART | REQ-G-005 |
| `instrument.{instrument}.tick_grid` | list | per seed | ascending tiers | RESTART | REQ-MD-008 |
| `instrument.{instrument}.calendar` | enum calendar | per seed | content-pack calendars | RESTART | REQ-MD-017 |
| `instrument.{instrument}.display_order` | int | SPX 1 … IWM 6 | 1–99 | HOT | REQ-UI-002 |
| `instrument.{instrument}.strike_window` | int | 20 | 5–60 | NEXT_FLAT | REQ-MD-007 |
| `md.exec_quote_max_age_ms` | ms | 2000 | 250–15,000 | HOT | REQ-MD-015 |
| `md.history.topup_interval_min` | minutes | 30 | 5–120 | HOT | REQ-MD-020 |
| `md.history.entry_gate_coverage_pct` | pct | 100 | 90–100 | HOT | REQ-MD-022 |
| `md.history.max_parallel` | int | 4 | 1–16 (vendor pacing) | HOT | REQ-MD-023 |
| `md.history.max_attempts` | int | 5 | 1–20 | HOT | REQ-MD-023 |
| `md.history.switch_alert_s` | seconds | 120 | 30–900 | HOT | REQ-MD-021 |
| `market.feed_stale_s` | seconds | 15 | 5–60 | HOT | REQ-MD-002 |
| `market.feed_down_s` | seconds | 60 | 15–300 | HOT | REQ-MD-002 |
| `market.option_bar_sessions` | int | 5 | 1–10 | RESTART | REQ-MD-007 |
| `market.boot_fresh_underlying_s` | seconds | 5 | 1–30 | HOT | REQ-MD-011 |

## Scanners

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `scanner.{scanner}.enabled` | bool | false | the pause switch: false is PAUSED; ARCHIVED and RETIRING are never config values (08) | HOT | REQ-SIG-001 |
| `scanner.{scanner}.symbol` | enum instrument | SPX | tradeable | HOT | REQ-SIG-001 |
| `scanner.{scanner}.timeframe` | enum | 5m | 1m–1h | HOT | REQ-SIG-001 |
| `scanner.{scanner}.direction` | enum | CALL | CALL/PUT | HOT | REQ-SIG-001 |
| `scanner.{scanner}.rules` | list | [] | catalogue types only | HOT | REQ-SIG-001 |
| `scanner.{scanner}.logic` | enum | ALL | ALL/ANY | HOT | REQ-SIG-001 |

## Option Strike Scanners

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `oss.{scanner}.enabled` | bool | false | the pause switch: false is PAUSED (08) | HOT | REQ-SIG-002 |
| `oss.{scanner}.instrument` | enum | SPX | tradeable | HOT | REQ-SIG-002 |
| `oss.{scanner}.direction` | enum | BOTH | CALL/PUT/BOTH | HOT | REQ-SIG-002 |
| `oss.{scanner}.price_min` | px | 2.50 | 0.05–100 | HOT | REQ-SIG-003 |
| `oss.{scanner}.price_max` | px | 5.00 | > price_min | HOT | REQ-SIG-003 |
| `oss.{scanner}.timeframe_s` | seconds | 120 | 120/300/900 | HOT | REQ-SIG-002 |
| `oss.{scanner}.trigger_mode` | enum | ema_cross | 5 modes | HOT | REQ-SIG-002 |
| `oss.{scanner}.ema_cross_live` | bool | true | — | HOT | REQ-SIG-002 |
| `oss.{scanner}.ema_fast` | int | 8 | 2–50 | HOT | REQ-SIG-002 |
| `oss.{scanner}.ema_slow` | int | 21 | > fast | HOT | REQ-SIG-002 |
| `oss.{scanner}.ema_third_enabled` | bool | false | — | HOT | REQ-SIG-002 |
| `oss.{scanner}.ema_third` | int | 50 | > slow | HOT | REQ-SIG-002 |
| `oss.{scanner}.cross_above` | bool | true | — | HOT | REQ-SIG-002 |
| `oss.{scanner}.filter_moxy` | bool | false | — | HOT | REQ-SIG-002 |
| `oss.{scanner}.filter_ha` | bool | false | — | HOT | REQ-SIG-002 |
| `oss.{scanner}.ha_lookback` | int | 2 | 1–5 | HOT | REQ-SIG-002 |
| `oss.{scanner}.filter_sma18` | bool | false | — | HOT | REQ-SIG-002 |
| `oss.{scanner}.filter_moxy_fresh_cross` | bool | false | — | HOT | REQ-SIG-002 |
| `oss.{scanner}.filter_ema_slope` | bool | false | — | HOT | REQ-SIG-002 |
| `oss.{scanner}.veera_rules_enabled` | bool | false | — | HOT | REQ-SIG-014 |
| `oss.{scanner}.veera_rules` | list | [] | registry keys | HOT | REQ-SIG-014 |
| `oss.{scanner}.cooldown_seconds` | seconds | 60 | 10–3600 | HOT | REQ-SIG-003 |
| `oss.{scanner}.required_history_bars` | int | 200 | 50–2500 | HOT | REQ-SIG-002 |

## Strategies (lanes)

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `lane.{lane}.enabled` | bool | false | the pause switch: false is PAUSED (08) | HOT | REQ-SIG-004 |
| `lane.{lane}.scanner_ids` | list ScannerId | [] | existing, ACTIVE or PAUSED scanners of the right kind; empty means the strategy evaluates nothing | HOT | REQ-STU-005 |
| `lane.{lane}.scanner_selector` | selector or unset | unset | name pattern or tag filter; resolved to `scanner_ids` at validation and never evaluated at run time | HOT | REQ-STU-005 |
| `lane.{lane}.direction` | enum | BOTH | CALL/PUT/BOTH | HOT | REQ-SIG-004 |
| `lane.{lane}.veera_rules` | list | [] | registry keys | HOT | REQ-SIG-014 |
| `lane.{lane}.target_delta` | pct | 0.30 | 0.05–0.70 | NEXT_TRADE | REQ-SIG-005 |
| `lane.{lane}.strike_from_signal` | bool | true for OSS lanes | — | NEXT_TRADE | REQ-SIG-005 |
| `lane.{lane}.shield` | enum | DAY | RAPID/DAY | NEXT_TRADE | REQ-PRT-007 |
| `lane.{lane}.target_pct` | pct | 0.25 | 0.01–5.00 | NEXT_TRADE | REQ-SIG-017 |
| `lane.{lane}.target_pct_by_instrument.{instrument}` | pct or unset | unset | 0.01–5.00 | NEXT_TRADE | REQ-SIG-017 |
| `lane.{lane}.target_pct_by_vix.{bucket}` | pct or unset | unset | 0.01–5.00 | NEXT_TRADE | REQ-SIG-017 |
| `lane.{lane}.wealth_plan` | enum plan | WM235K | 5 plans | NEXT_TRADE | REQ-SIG-011 |
| `lane.{lane}.trade_windows` | list | 09:35–15:30 | clock ranges in `lane.{lane}.time_zone`, or `open+N`/`close−N` offsets from the calendar | HOT | REQ-SIG-006 |
| `lane.{lane}.time_zone` | IANA zone | America/New_York | IANA name; never inferred from the instrument (05 §3a) | HOT | REQ-SIG-006 |
| `lane.{lane}.cooldown_minutes` | minutes | 15 | 0–240 | HOT | REQ-SIG-013 |
| `lane.{lane}.max_concurrent` | int | 1 | 1–10 | HOT | REQ-SIG-004 |
| `studio.max_scanners` | int | 200 | 1–1000; counts non-archived definitions | HOT | REQ-STU-014 |
| `studio.max_strategies` | int | 50 | 1–200; counts non-archived definitions | HOT | REQ-STU-014 |
| `studio.max_active_scanners` | int | 40 | 1–200; also limited by market-data slots | HOT | REQ-STU-014 |
| `studio.max_conditions_per_scanner` | int | 12 | 1–40 | HOT | REQ-STU-014 |
| `studio.max_group_depth` | int | 3 | 1–5 | HOT | REQ-STU-003 |
| `studio.preview_max_sessions` | int | 5 | 1–20 | HOT | REQ-STU-006 |
| `studio.cleanup_deadline_s` | seconds | 30 | 5–600; after this a retirement still not CLEANUP_COMPLETE is repaired and reported | HOT | REQ-STU-021 |
| `lane.{lane}.after_hours_es_only` | bool | false | — | HOT | REQ-SIG-016 |
| `lane.{lane}.entry_price_basis` | enum | BID | BID/MID/ASK: the quote the entry limit is priced from, before `entry_discount_pct` is taken off it (ADR-0022 addendum) | NEXT_TRADE | REQ-SIG-004 |
| `lane.{lane}.entry_discount_pct` | pct | 0 | 0–0.30 | NEXT_TRADE | REQ-SIG-004 |
| `lane.{lane}.order_timeout_s` | seconds | 300 | 30–1800 | NEXT_TRADE | REQ-SIG-004 |
| `lane.{lane}.vog.enabled` | bool | true | — | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.bypass` | bool | false | — | HOT | REQ-SIG-008 |
| `lane.{lane}.vog.timeframe_s` | seconds | 120 | 120/300 | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.min_bars` | int | 200 | 50–2500 | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.max_last_bar_age_min` | minutes | 10 | 1–60 | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.fresh_bars` | int | 8 | 0–50 | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.moxy_mom` | bool | true | — | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.moxy_accel` | bool | true | — | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.moxy_zero` | bool | false | — | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.ema_8_21` | bool | true | — | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.ema_21_50` | bool | true | — | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.soft_fan` | bool | false | — | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.ha_lookback` | int | 2 | 0–5 | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.sma18_enabled` | bool | false | — | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.sma18_above` | bool | true | — | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.sma18_slope_up` | bool | false | — | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.overextension_pct` | pct | 0 (off) | 0–1.00 | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.downtrend_block` | bool | false | — | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.cross_retest_enabled` | bool | false | — | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.no_go_cooldown_s` | seconds | 300 | 30–3600 | HOT | REQ-SIG-009 |

## Shields

| Field id | Type | Default (Rapid / Day) | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `shield.{shield}.hard_stop_pct` | pct | 0.20 / 0.60 | 0.01–0.99 | NEXT_TRADE | REQ-PRT-008 |
| `shield.{shield}.time_stop_minutes` | minutes | 6 / 15 | 1–240 | NEXT_TRADE | REQ-PRT-009 |
| `shield.{shield}.time_stop_trail_pct` | pct | 0.03 / 0.05 | 0–1 | NEXT_TRADE | REQ-PRT-009 |
| `shield.{shield}.time_stop_negative_trail_pct` | pct | 0.01 / 0.02 | 0–1 | NEXT_TRADE | REQ-PRT-009 |
| `shield.{shield}.time_stop_extension_minutes` | minutes | 2 / 5 | 0–120 | NEXT_TRADE | REQ-PRT-009 |
| `shield.{shield}.extension_loss_enabled` | bool | false / false | — | NEXT_TRADE | REQ-PRT-009 |
| `shield.{shield}.extension_loss_pct` | pct | 0.06 / 0.08 | 0–1 | NEXT_TRADE | REQ-PRT-009 |
| `shield.{shield}.soft_stop_enabled` | bool | true / true | — | NEXT_TRADE | REQ-PRT-009 |
| `shield.{shield}.soft_stop_pct` | pct | 0.25 / 0.30 | 0–1 | NEXT_TRADE | REQ-PRT-009 |
| `shield.{shield}.soft_stop_modify_pct` | pct | 0.20 / 0.25 | 0–1 | NEXT_TRADE | REQ-PRT-009 |
| `shield.{shield}.max_hold_minutes` | minutes | 10 / 60 | 1–390 | NEXT_TRADE | REQ-PRT-009 |
| `shield.{shield}.max_hold_action` | enum | market_sell | market_sell/breakeven_plus/custom_pct | NEXT_TRADE | REQ-PRT-009 |
| `shield.{shield}.max_hold_custom_pct` | pct | 0 / 0 | −1–1 | NEXT_TRADE | REQ-PRT-009 |
| `shield.{shield}.stale_sell_enabled` | bool | false / true | — | NEXT_TRADE | REQ-PRT-009 |
| `shield.{shield}.stale_sell_gap_pct` | pct | 0.20 / 0.20 | 0–1 | NEXT_TRADE | REQ-PRT-009 |
| `shield.fresh_bid_max_age_s` | seconds | 15 | 1–60 | HOT | REQ-PRT-008 |
| `ladder.ticks_below_bid` | int | 2 | 0–10 | HOT | REQ-PRT-011 |
| `ladder.rung_interval_ms` | int | 1000 | 200–5000 | HOT | REQ-PRT-011 |
| `ladder.reprices` | int | 3 | 0–10 | HOT | REQ-PRT-011 |

## Spreads

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `spread.structure.{structure}.enabled` | bool | credit, debit, IC on; straddle, strangle off | — | HOT | REQ-SPR-001 |
| `spread.default_delta` | pct | 0.30 | 0.05–0.50 | HOT | REQ-SPR-002 |
| `spread.default_width` | px | 5 | 1–100 | HOT | REQ-SPR-002 |
| `spread.price_mode` | enum | mid | natural/mid/aggressive | HOT | REQ-SPR-003 |
| `spread.fill_timeout_s` | seconds | 120 | 10–900 | HOT | REQ-SPR-003 |
| `spread.reprice_attempts` | int | 3 | 0–10 | HOT | REQ-SPR-003 |
| `spread.take_profit_pct` | pct | 0.50 | 0.05–1 | NEXT_TRADE | REQ-SPR-004 |
| `spread.stop_loss_pct` | pct | 1.00 | 0.10–5 | NEXT_TRADE | REQ-SPR-004 |
| `spread.leg_exposure_auto_buyback.{venue}.{account}` | bool | false | settable only when the venue's prerequisite cells are CERTIFIED; re-auth | HOT | REQ-SPR-012 |
| `expiry.liquidation_offset_min` | minutes before the contract's calendar close | 15 | 1–120 | NEXT_TRADE | REQ-ACC-013 |
| `expiry.pin_warning_points` | points | 2 | 0–50 | HOT | REQ-ACC-013 |
| `expiry.settlement_report_timeout_h` | hours | 24 | 1–96 | HOT | REQ-ACC-013 |
| `lane.{lane}.hold_to_cash_settlement` | bool | false | cash-settled classes only | NEXT_TRADE | REQ-ACC-013 |
| `spread.leg_exposure_owner_window_s` | seconds | 60 | 15–600 | HOT | REQ-SPR-012 |
| `spread.eod_close_offset_min` | minutes before the contract's calendar close | 10 | 1–120 | NEXT_TRADE | REQ-SPR-004, REQ-MD-017 |
| `spread.gamma_shield_minutes` | minutes | 30 | 0–120 | NEXT_TRADE | REQ-SPR-004 |
| `spread.breach_warn_strikes` | int | 3 | 0–20 | NEXT_TRADE | REQ-SPR-004 |
| `spread.breach_auto_close` | bool | true | — | NEXT_TRADE | REQ-SPR-004 |
| `spread.close_price_tolerance_ticks` | int | 2 | 0–10 | HOT | REQ-SPR-005 |
| `spread.auto_lane.enabled` | bool | false | — | HOT | REQ-SPR-001 |
| `spread.auto_lane.vix_pause_above` | pct | 35 | 10–80 | HOT | REQ-SPR-004 |
| `spread.auto_lane.wealth_plan` | enum | WM235K | 5 plans | NEXT_TRADE | REQ-SPR-009 |

## Wealth Models

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `wealth.active_plan` | enum plan | WM235K | 5 plans | NEXT_TRADE | REQ-WM-001 |
| `wealth.allocation_pct` | pct | 1.00 | 0.05–1 | NEXT_TRADE | REQ-SIG-011 |
| `wealth.rounding_mode` | enum | UP | UP/DOWN/NEAREST | NEXT_TRADE | REQ-SIG-011 |
| `wealth.max_contracts_cap` | int | 0 (off) | 0–1000 | NEXT_TRADE | REQ-SIG-011 |
| `wealth.seed_floor_enabled` | bool | true | — | NEXT_TRADE | REQ-WM-004 |
| `wealth.weekly_roll_day` | enum weekday | Monday | Mon–Fri | NEXT_FLAT | REQ-WM-003 |

## Risk Rails

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `risk.max_daily_loss_owner` | money | 1000.00 | 0–1,000,000 | HOT | REQ-SIG-012 |
| `risk.max_daily_loss_account` | money | 0 (off) | 0–1,000,000 | HOT | REQ-SIG-012 |
| `risk.max_open_positions` | int | 5 | 1–100 | HOT | REQ-SIG-012 |
| `risk.max_qty_per_contract` | int | 50 | 1–10,000 | HOT | REQ-SIG-012 |
| `risk.max_orders_per_second` | int | 5 | 1–100 | HOT | REQ-SIG-012 |
| `risk.fat_finger_pct` | pct | 0.20 | 0.01–1 | HOT | REQ-SIG-012 |
| `risk.budget_summary_max_age_s` | seconds | 5 | 1–60 | HOT | REQ-A-027 |
| `risk.budget_lease_ttl_s` | seconds | 60 | 10–600 | HOT | REQ-A-027 |
| `trade.cancel_entry_remainder_on_flat` | bool | false | — | NEXT_TRADE | REQ-ACC-011 |

## Alerts

Field keys follow the A1 v3.1 workbook (Config Manifest sheet, CFG-ALERT-001 … 024) so the two
documents use one name per setting. "Scope: user" in the workbook means "per recipient" under
decision D-24 (a).

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `alerts.global.enabled` | bool | true | critical in-app audit always kept (CFG-ALERT-001) | HOT | REQ-ALR-006 |
| `alerts.channel.telegram.enabled` | bool | false | paired only (CFG-ALERT-002) | HOT | REQ-ALR-004 |
| `alerts.channel.email.enabled` | bool | false | verified only (CFG-ALERT-003) | HOT | REQ-ALR-004 |
| `alerts.channel.sms.enabled` | bool | false | mock-only in V2.0 (CFG-ALERT-004) | HOT | REQ-ALR-009 |
| `alerts.categories.routing` | matrix event × channel × recipient | per catalogue | in-app always on (CFG-ALERT-005) | HOT | REQ-ALR-007 |
| `alerts.templates.active_version` | map template → version | latest signed | one active per template, channel, locale (CFG-ALERT-006) | HOT | REQ-ALR-005 |
| `alerts.templates.locale` | enum locale | en-US | content-pack locales (CFG-ALERT-007) | HOT | REQ-ALR-005 |
| `alerts.rate.normal_per_minute` | int | 20 trade / 10 info | 1–120 (CFG-ALERT-008) | HOT | REQ-ALR-006 |
| `alerts.rate.critical_per_minute` | int | 30 | 1–120 (CFG-ALERT-009) | HOT | REQ-ALR-006 |
| `alerts.dedup.normal_window_seconds` | seconds | 60 | 0–3600; never merges distinct fills (CFG-ALERT-010) | HOT | REQ-ALR-006 |
| `alerts.quiet_hours` | schedule in `owner.timezone` | off | critical never suppressed (CFG-ALERT-011) | HOT | REQ-ALR-006 |
| `alerts.digest.schedule` | schedule in `owner.timezone` | info every 60 s | 0–3600 s or daily time (CFG-ALERT-012) | HOT | REQ-ALR-006 |
| `alerts.critical.escalation_targets` | list verified recipients | [] | verified, consented (CFG-ALERT-013) | HOT | REQ-ALR-008 |
| `alerts.critical.escalation_delay_seconds` | seconds | 120 | 30–3600 (CFG-ALERT-014) | HOT | REQ-ALR-006 |
| `alerts.provider.retry_policy` | backoff spec | 5 tries, jitter | max 10 (CFG-ALERT-015) | HOT | REQ-ALR-006 |
| `alerts.provider.timeout_ms` | ms | 5000 | 500–30,000 (CFG-ALERT-016) | HOT | REQ-ALR-003 |
| `alerts.privacy.external_pnl` | enum | masked | masked / amounts / hidden (CFG-ALERT-017) | HOT | REQ-ALR-005 |
| `alerts.template.preview_mode` | bool | true in mock | (CFG-ALERT-018) | HOT | REQ-UI-041 |
| `alerts.in_app.retention_days` | days | 90 | 7–3650 (CFG-ALERT-019) | HOT | REQ-ALR-006 |
| `alerts.sms.opt_in_state` | enum per destination | NONE | NONE / PENDING / CONSENTED / STOPPED (CFG-ALERT-020) | HOT | REQ-ALR-009 |
| `alerts.telegram.pairing_ttl_seconds` | seconds | 600 | 60–3600 (CFG-ALERT-021) | HOT | REQ-ALR-004 |
| `alerts.scanner.subscriptions` | list scanner ids | [] | (CFG-ALERT-022) | HOT | REQ-ALR-007 |
| `alerts.critical.ack_required` | bool | true | (CFG-ALERT-023) | HOT | REQ-ALR-006 |
| `alerts.in_app.show_risk_feed` | bool | true | (CFG-ALERT-024) | HOT | REQ-UI-013 |
| `alerts.email.smtp_host` | text | — | — | HOT | REQ-ALR-004 |
| `alerts.email.smtp_port` | int | 587 | 1–65535 | HOT | REQ-ALR-004 |
| `alerts.mask_account` | bool | true | — | HOT | REQ-ALR-005 |
| `alerts.recipients.{channel}` | list | [] | verified only | HOT | REQ-ALR-008 |
| `entry.marketable_unfilled_alert_ms` | ms | 2000 | 500–30,000 | HOT | REQ-TEST-012 |

## Mode

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `mode.environment` | enum | paper | paper/live | NEXT_FLAT | REQ-A-005 |
| `mode.dry_run.paper` | bool | false | — | HOT | REQ-DRY-001 |
| `mode.dry_run.live` | bool | true | **not persisted**: forced true at every start; Go Live clears it for the session (REQ-DRY-010) | HOT | REQ-DRY-001 |
| `mode.auto_dry_run_after_live_trade` | bool | false | — | HOT | REQ-DRY-008 |
| `mode.rth_restart_blackout` | bool | true | — | HOT | REQ-API-007 |
| `mode.fee_final_timeout_min` | minutes | 30 | 1–1440 | HOT | REQ-ACC-006 |
| `mode.manual_route.paper` | enum | ACCOUNT | ACCOUNT/SIM | HOT | REQ-DRY-009 |
| `mode.manual_route.live` | enum | SIM | ACCOUNT/SIM; forced SIM at every start (REQ-DRY-001); re-auth to ACCOUNT | HOT | REQ-DRY-009 |
| `mode.operating_mode` | enum | ATTENDED | ATTENDED/UNATTENDED_ALWAYS_ON | HOT | REQ-REL-013 |

## Updates & Backups

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `updates.channel` | enum | stable | stable/beta/nightly | HOT | REQ-REL-002 |
| `updates.auto_apply` | bool | true | — | HOT | REQ-REL-003 |
| `backups.daily_time_et` | time | 17:30 | — | HOT | REQ-REL-008 |
| `backups.keep` | int | 14 | 3–90 | HOT | REQ-REL-008 |
| `telemetry.crash_reports` | bool | false | — | HOT | REQ-SEC-007 |

## Owner Profile

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `owner.display_name` | text | — | 1–40 chars | HOT | REQ-G-002 |
| `owner.totp_enabled` | bool | false | — | HOT | REQ-SEC-001 |
| `owner.session_hours` | int | 12 | 1–24 | HOT | REQ-SEC-002 |
| `owner.timezone` | text | America/New_York | IANA; display, alert schedules and backup time only, never trading windows (05 §3a) | HOT | REQ-UI-001 |
| `manual.default_delta` | pct | 0.30 | 0.10–0.50 | HOT | REQ-UI-017 |
| `manual.default_target_pct` | pct | 0.25 | 0.01–5.00 | HOT | REQ-SIG-017 |
| `instrument.{instrument}.default_target_pct` | pct or unset | unset | 0.01–5.00 | NEXT_TRADE | REQ-SIG-017 |
| `manual.default_capital` | money | 5000 | 0–1,000,000 | HOT | REQ-UI-017 |
| `manual.arm_window_s` | seconds | 5 | 2–15 | HOT | REQ-UI-019 |
| `manual.quick_mode` | bool | false | — | HOT | REQ-UI-019 |
| `manual.preflight_token_ttl_s` | seconds | 10 | 2–60 | HOT | REQ-API-006 |

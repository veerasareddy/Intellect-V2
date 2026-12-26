# 18 — Config Manifest

Every setting is declared once here (REQ-CFG-001). These tables and the words file (§The words of a
setting) are the source of the manifest: a build step generates the Rust struct, the UI validation
schema, the Config forms and the reference page from them. CI fails if any field is not read by the
engine (REQ-CFG-002).

## Manifest entry format

| Key | Meaning |
|---|---|
| `id` | Dotted path, e.g. `shield.rapid.hard_stop_pct` |
| `section` | Config page section: the heading under which the field stands below |
| `label`, `help`, `level`, `unit`, `factor` | What the page shows: the name, the explanation, `basic` or `advanced` (REQ-CFG-008), and the unit with the factor of a number; in the words file |
| `type` | `bool`, `int`, `pct`, `px`, `money`, `minutes`, `seconds`, `ms`, `enum`, `time`, `text`, `list` |
| `min`, `max`, `default` | Validation and default |
| `scope` | `global`, `instrument`, `strategy`, `scanner`, `venue` |
| `activation` | `HOT` (next event), `NEXT_TRADE` (new trades only), `NEXT_FLAT` (when flat, §Activation), `RESTART` (REQ-CFG-004) |
| `affects_open_trades` | Always `false`: trades keep their entry config version (REQ-CFG-005) |
| `ui_widget` | `toggle`, `number`, `percent`, `select`, `time`, `chips`, `table` |

`{lane}`, `{scanner}`, `{instrument}`, `{venue}` and `{shield}` in an ID mean one entry per item.
`{venue}` is `ibkr` or `tastytrade`. `{instrument}` is an instrument of the registry
(REQ-G-004). `{side}` is `call` or `put`.

**Settings that depend on each other (ADR-0055).** Some values are right only together. The check of a draft, a
rollback and an import judges them as they would stand after the change, whichever of them it changes. There is one
such pair: `market.feed_down_s` is not below `market.feed_stale_s`, because a feed is late before it is lost. The two
can be equal. A change that would leave it below is refused with `CONFIG_VALIDATION_FAILED`. `problems` names
`market.feed_down_s`, and its sentence names both settings and both values, because the owner may have changed the
other one. A version that already holds such a pair stays as it is, and a feed then counts as lost at the later of the
two times. Until the pair is put right no other setting can be saved either, and the message then names the pair.

## The words of a setting (REQ-CFG-001, REQ-CFG-008, ADR-0047)

The tables below say what a setting is. What the page says about it stands in one file beside them,
`content/config/words.json`, with one entry per field id as it is written here. An entry holds `label`,
`help`, `level` and `ui_widget`, for a number `unit` and `factor`, and for a choice the words of each
value. `scope` follows from the item in the id: `{instrument}`, `{venue}` or a named broker, `{lane}` for a
strategy, `{scanner}`, else global. So each key has one home, and no screen and no code holds a text of its
own.

The file also holds one plain sentence for each fixed label of the top bar and the Studio: the labels of
16 §6, `DEGRADED`, `HALTED` and `DRY RUN ONLY`. The page shows it when the owner points at the label or
opens it.

**No words, no build.** The generator stops when a field of the build has no entry, when an entry has no
field, or when an entry lacks a key (T-CFG-001).

**The rule for the texts.** The reader trades, and knows nothing about the inside of Intellect.

- The **label** says what the setting does. It holds no name from the inside of the product (lane, rung,
  arm, shield family, TTL) and appears once in a section. Where a field repeats for an item, the page adds
  the item.
- The **help** is one or two whole sentences: what happens at this value, and what 0, off or empty means
  where the table says it. Where a change can cost money, it says how.
- The **unit** is a word the reader uses. The **factor** is the exact decimal, written as text, that turns
  the stored number into the shown one, because the tables store a share in two ways: 100 where 0.20 is
  shown as 20 %, 1 where 1.0 is shown as 1 %, 0.001 where milliseconds are shown as seconds. A refusal
  names the value as it is shown.
- The help does not repeat the default, the limits or when a change takes effect: the page shows these
  beside it from the tables (REQ-UI-040).
- No text promises a profit, advises to raise a limit or loosen a filter, or names a figure of another
  setting.

| Setting | Label | Help |
|---|---|---|
| `risk.max_daily_loss_owner` | Daily loss limit | While the loss counted today, open trades included, is at or above this amount, Intellect takes no new trade; at 0 it takes none at all. Stops and exits keep working, and trades that are open can still lose more than this amount. |
| `ladder.rung_interval_ms` | Wait before a stop's sell order is lowered | When the sell order of a stop has not filled after this many seconds, Intellect looks at the newest bid and lowers the order if the bid has fallen. A longer wait can mean a lower price while the market falls. |
| `manual.arm_window_s` | Time to confirm an order | After the first press on BUY or SELL you have this many seconds for the second press, which sends the order. When the time is over, nothing is sent and you start again. |

A text field needs a widget `text`, which the entry format does not list yet. The M1 task that first shows
such a field adds it there and in the code in one change, because a test compares the two.

## Activation: when an applied value takes effect (REQ-CFG-004, ADR-0038)

An apply journals the new version at once, whatever the classes of its fields (19 §4). That
version is then the **latest version** of the configuration. Each field it changes takes effect
by its own class:

| Class | The new value is in force | It waits |
|---|---|---|
| `HOT` | From the version's journal record on: the next event the engine handles reads it | Never |
| `NEXT_TRADE` | From the version's journal record on, for every entry decision made after it. An open trade keeps the values of its ConfigReceipt (REQ-CFG-005, REQ-CFG-009) | Never |
| `NEXT_FLAT` | When the field's scope is flat (below). If that holds when the version is journaled, the value is in force from that record on | Until then |
| `RESTART` | At the next engine start, before any component reads the configuration (04 §6) | Until then |

**Flat (ADR-0044)** is defined here once, and every other text cites it. An environment, a venue or an
account is flat when all of this holds in it:

- no open position of any origin; an imported position the owner has not assigned counts;
- no working order, no order UNKNOWN and no late-fill watch;
- every venue in scope is connected and reconciled, with no open mismatch. What the engine cannot see is
  not flat.

A venue that is not linked or not enabled is out of scope, unless the journal holds a position, an order
that can still fill or a late-fill watch there. Simulated positions and orders count, except where the scope
is an environment, a linked venue or a linked account.

The scope of a `NEXT_FLAT` field is its venue (`venue.{venue}.*`), its instrument
(`instrument.{instrument}.*`: only positions and orders on that instrument count, in every environment), or
else the whole platform. `mode.environment` changes through its own command, and what that command asks for
is said in 16 §5.

**"From the record on" means a committed record.** A value is in force once the journal has
committed the record that puts it in force, that is, once `durable_seq` covers that record
(10 §2). Until then every decision uses the earlier version and its values, and its receipt
names them.

For a field that waits:

- **Two values.** The engine keeps the value in force and the value waiting, and uses the value
  in force. Both are stored (10 §3a, `config_effective`) and both are published, on the `config`
  topic and by `QUERY config.section` (19 §4).
- **The moment it takes effect is a journal record of its own**, `ConfigFieldsActivated`
  (10 §2). It names the field and the version that holds the value. The value is in force from
  that record on.
- **A waiting value survives a restart.** The version was journaled when it was applied, so the
  waiting value is rebuilt from the journal with everything else. After a start a `NEXT_FLAT`
  value goes on waiting until its moment comes.
- **A later version replaces a waiting value.** When a later version changes the field again
  before the waiting value took effect, that value never takes effect, and the record of the
  later version says so. The later value takes effect by the field's class. If it equals the
  value in force, nothing waits for that field any more.
- **A rollback is a new version** (08). Its fields take effect by their class like those of any
  other version.
- **A trade's ConfigReceipt** holds the values in force at its entry decision, not the body of
  the version it names, and names the fields that were waiting (REQ-CFG-009).
- **A `NEXT_FLAT` value never takes effect under new exposure.** Between the moment the
  condition of a `NEXT_FLAT` field is found to hold and the commit of the record that puts the
  value in force (`ConfigVersionApplied` or `ConfigFieldsActivated`), no new exposure in the
  field's scope is approved.

**The state the ModeController holds is not read from a version.** A field with no waiting
value has the value of the latest version in force. That rule does not hold for the state the
ModeController holds (16 §1): the environment, Dry Run per environment and the manual route per
environment, which are `mode.environment`, the two `mode.dry_run.*` fields and the two
`mode.manual_route.*` fields of the Mode table. For those fields the value in force is the
ModeController's state, not the body of the latest version: the engine forces two of them at
every start (16 §4a), and the mode commands change them without making a version.
`QUERY config.section` returns that state as their value in force (19 §4). For the two manual
routes, the table's "in force from the version's journal record on" is not asserted here
either: what a version does to a manual route is not written here (the paragraph under the
Mode table).

## A new build and the stored values (ADR-0047)

**An update never changes a setting of the owner by itself.** A stored value stays when the shipped default
has changed, whether the owner ever set it or not. The page shows the shipped default beside the value, so
the owner sees the new one and takes it or not.

At every start the ConfigAuthority compares the latest version with the manifest of its build. When the body
does not fit, it journals one version with the cause `UPDATE`, after this build's version and before
`ConfigFieldsActivated` (04 §6). One change line stands for each difference, with its reason:

| What differs | The new version holds | Reason |
|---|---|---|
| The body does not have the field | The value of the last earlier version that had it, which matters when an earlier build is installed again (10 §10 says when it may open the data). If a later `RENAMED` line names this field as the old id, the value stored under the new id. If none had it, the shipped default: it keeps the behaviour of the earlier build or is stricter, and the record that adds the field says so | `NEW_FIELD` |
| The field has a new id | The stored value. The record that renames the field names the old id | `RENAMED <old id>`: the old id stands in the reason, because a change line has no other place for it (ADR-0054) |
| The build does not have the field | No such field; the earlier versions keep it | `FIELD_GONE` |
| The stored value is outside the new bounds | The value that the record of the narrower bounds names for it, never one that raises exposure | `NEW_LIMITS` |
| A field with the default "per seed" has another shipped value | The shipped value. It is a fact about the instrument and no setting of the owner: no page edits it (REQ-UI-040), so a wrong one would stay for ever. An open trade keeps the multiplier of its series version (05 §1) | `SHIPPED_FACT` |

- **It is tried first.** An update tries it in CHECKING (08 §Update by hand), before this build's version is
  journaled. A body that cannot be brought over, because no record names a value, undoes the update. When
  that shows at any other start, for example of an earlier build that was installed again, the start ends
  HALTED with `CONFIG_NOT_READABLE` and changes nothing.
- **When the values take effect.** A new and a renamed field are in force at once. Every other line follows
  its class, and the `ConfigFieldsActivated` of the same start puts a `RESTART` value in force. The rules
  hold for both values of a field that waits.
- **Not touched:** the state the ModeController holds (above), a version of a scanner or a strategy, which
  never changes, and the ConfigReceipt of an open trade.
- **What the receipt of an open trade lacks** because an earlier build wrote it: a renamed field is read under
  its old id, and a field that this build adds has the value of the `UPDATE` version.
- History shows the version as made by the update, and it raises `config.applied` (17 §3). Its idempotency
  key is the SHA-256 of the cause, the version number and the body hash.

## Brokers & Routing

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `venue.{venue}.enabled` | bool | false | — | RESTART | REQ-G-003 |
| `venue.{venue}.environment` | enum paper/live | paper (IBKR), live (tastytrade) | IBKR: paper or live. tastytrade: live only; its sandbox is for adapter certification and is never a trading environment (31) | NEXT_FLAT | REQ-G-009 |
| `venue.ibkr.host` | text | 127.0.0.1 | — | RESTART | REQ-G-003 |
| `venue.ibkr.port_paper` | int | 4002 | 1–65535 | RESTART | REQ-G-003 |
| `venue.ibkr.port_live` | int | 4001 | 1–65535 | RESTART | REQ-G-003 |
| `venue.ibkr.client_id_base` | int | 700 | 500–999 | RESTART | REQ-G-008 |
| `venue.{venue}.ack_timeout_ms` | int | 3000 (IBKR), 5000 (tastytrade) | 500–15000 | HOT | REQ-A-013 |
| `routing.data_venue` | enum venue | tastytrade | linked venues for which every data cell the engine depends on is CERTIFIED, or LIMITED with a stated policy (31; the requirement names the cells); one for every instrument (ADR-0021) | NEXT_FLAT | REQ-MD-004 |
| `routing.execution_venue` | enum venue | ibkr | linked venues; one for every instrument and lane (ADR-0021) | NEXT_TRADE | REQ-A-019 |
| `journal.hang_limit_ms` | ms | open (§Open figures) | > 0 | HOT | REQ-A-013 |
| `protection.replace_gap_max_ms` | ms | 2000 | 250–10,000 | HOT | REQ-PRT-016 |
| `protection.slow_retry_s` | seconds | open (§Open figures) | > 0 | HOT | REQ-PRT-001 |
| `order.unknown_escalate_s` | seconds | 30 | 5–300 | HOT | REQ-A-026 |
| `order.unknown_min_settle_s` | seconds | 60 | 10–600 | HOT | REQ-A-026 |
| `venue.reconcile_interval_s` | seconds | 5 | 1–60 | HOT | REQ-ACC-007 |

## Instruments

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `instrument.{instrument}.enabled` | bool | true | — | NEXT_FLAT | REQ-G-004 |
| `instrument.{instrument}.tradeable` | bool | true | SPX, SPY and QQQ only; VIX is analytics-only and has no such field | NEXT_TRADE | REQ-G-004 |
| `instrument.{instrument}.scannable` | bool | true | — | HOT | REQ-G-004 |
| `instrument.{instrument}.multiplier` | int | per seed | 1–1000 | RESTART | REQ-G-004 |
| `instrument.{instrument}.strike_step` | px | per seed | > 0 | RESTART | REQ-G-004 |
| `instrument.{instrument}.tick_grid` | list | per seed | ascending tiers | RESTART | REQ-MD-008 |
| `instrument.{instrument}.calendar` | enum calendar | per seed | the calendars shipped as data files | RESTART | REQ-MD-017 |
| `instrument.{instrument}.display_order` | int | SPX 1, SPY 2, QQQ 3, VIX 4 | 1–99 | HOT | REQ-G-004 |
| `instrument.{instrument}.strike_window` | int | 20 | 5–60 | NEXT_FLAT | REQ-MD-007 |
| `md.exec_quote_max_age_ms` | ms | 2000 | 250–15,000 | HOT | REQ-MD-015 |
| `md.greeks_max_age_ms` | ms | open (§Open figures) | > 0 | HOT | REQ-MD-014 |
| `md.history.topup_interval_min` | minutes | 30 | 5–120 | HOT | REQ-MD-020 |
| `md.history.entry_gate_coverage_pct` | pct | 100 | 90–100 | HOT | REQ-MD-022 |
| `md.history.max_parallel` | int | 4 | 1–16 (vendor pacing) | HOT | REQ-MD-023 |
| `md.history.max_attempts` | int | 5 | 1–20 | HOT | REQ-MD-023 |
| `md.history.switch_alert_s` | seconds | 120 | 30–900 | HOT | REQ-MD-021 |
| `market.feed_stale_s` | seconds | 15 | 5–60 | HOT | REQ-MD-002 |
| `market.feed_down_s` | seconds | 60 | 15–300 | HOT | REQ-MD-002 |
| `market.option_bar_sessions` | int | 10 | 1–10 | RESTART | REQ-MD-007 |
| `market.boot_fresh_underlying_s` | seconds | 5 | 1–30 | HOT | REQ-MD-011 |
| `recorder.enabled` | bool | true | records only under provider terms recorded as verified in 31 (REQ-MD-024) | HOT | REQ-RSH-002 |
| `recorder.sample_ms` | ms | 1000 | > 0; the shipped value is set from a measurement in the first live-data milestone (ADR-0027) | HOT | REQ-RSH-002 |

## Scanners

The rows of Scanners, Option Strike Scanners and Strategies describe the fields a definition
version holds (12 §1, §4, §9.1), so each has one declared default and bound; the owner edits
them in the Studio, not on a Config form, and the conditions themselves come from the condition
catalogue (12 §9.2), not from this manifest.

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `scanner.{scanner}.enabled` | bool | false | the pause switch: false is PAUSED; ARCHIVED is never a config value (08) | HOT | REQ-SIG-001 |
| `scanner.{scanner}.instrument` | enum instrument | SPX | tradeable instruments: the instrument whose options the scanner signals | HOT | REQ-SIG-001 |
| `scanner.{scanner}.direction` | enum | CALL | CALL/PUT | HOT | REQ-SIG-001 |
| `scanner.{scanner}.cooldown_seconds` | seconds | 60 | 10–3600; kept per contract | HOT | REQ-SIG-003 |
| `scanner.{scanner}.conditions` | list | [] | nested ALL / ANY / NOT groups of catalogue conditions, each naming what it looks at and its time frame; at least one condition (12 §9.2) | HOT | REQ-SIG-001 |

## Option Strike Scanners

The strike filter of a scanner that has a condition looking at the option strike (12 §2).

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `oss.{scanner}.price_min` | px | 2.50 | 0.05–100 | HOT | REQ-SIG-003 |
| `oss.{scanner}.price_max` | px | 5.00 | > price_min, at most 100 | HOT | REQ-SIG-003 |
| `oss.{scanner}.delta_min` | pct | 0.10 | 0.05–0.95 | HOT | REQ-SIG-002 |
| `oss.{scanner}.delta_max` | pct | 0.70 | > delta_min, at most 0.95 | HOT | REQ-SIG-002 |

## Strategies (lanes)

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `lane.{lane}.enabled` | bool | false | the pause switch: false is PAUSED; ARCHIVED is never a config value (08) | HOT | REQ-SIG-004 |
| `lane.{lane}.scanner_ids` | list ScannerId | [] | existing ACTIVE or PAUSED scanners; an explicit list, never a name pattern; empty means the strategy evaluates nothing | HOT | REQ-STU-005 |
| `lane.{lane}.direction` | enum | BOTH | CALL/PUT/BOTH | HOT | REQ-SIG-004 |
| `lane.{lane}.only_if.{side}` | gate | OFF | preset OFF/STANDARD/STRICT/CUSTOM with its condition group; instruments and the VIX only; one per side traded (12 §3) | HOT | REQ-SIG-014 |
| `lane.{lane}.confirm` | gate | STANDARD | preset OFF/STANDARD/STRICT/CUSTOM with its condition group; the option strike only (12 §6) | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.bypass` | bool | false | when true, an entry that would end INSUFFICIENT_DATA for missing market data alone goes on with a badge (12 §6) | HOT | REQ-SIG-008 |
| `lane.{lane}.vog.min_bars` | int | 200 | 50–2500 | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.max_last_bar_age_min` | minutes | 10 | 1–60 | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.fresh_bars` | int | 8 | 0–50 | HOT | REQ-SIG-007 |
| `lane.{lane}.vog.no_go_cooldown_s` | seconds | 300 | 30–3600 | HOT | REQ-SIG-009 |
| `lane.{lane}.target_delta` | pct | 0.30 | 0.05–0.70 | NEXT_TRADE | REQ-SIG-005 |
| `lane.{lane}.strike_from_signal` | bool | true when its scanners look at the option strike | — | NEXT_TRADE | REQ-SIG-005 |
| `lane.{lane}.entry_price_basis` | enum | BID | BID/MID/ASK: the quote the entry limit is priced from, before `entry_discount_pct` is taken off it (ADR-0022 addendum) | NEXT_TRADE | REQ-SIG-004 |
| `lane.{lane}.entry_discount_pct` | pct | 0 | 0–0.30 | NEXT_TRADE | REQ-SIG-004 |
| `lane.{lane}.order_timeout_s` | seconds | 300 | 30–1800 | NEXT_TRADE | REQ-SIG-004 |
| `lane.{lane}.shield` | enum | DAY | RAPID/DAY | NEXT_TRADE | REQ-PRT-007 |
| `lane.{lane}.target_pct` | pct | 0.25 | 0.01–5.00 | NEXT_TRADE | REQ-SIG-017 |
| `lane.{lane}.target_pct_by_instrument.{instrument}` | pct or unset | unset | 0.01–5.00 | NEXT_TRADE | REQ-SIG-017 |
| `lane.{lane}.target_pct_by_vix.{bucket}` | pct or unset | unset | 0.01–5.00 | NEXT_TRADE | REQ-SIG-017 |
| `lane.{lane}.wealth_plan` | enum plan | WM235K | 5 plans; the plan the strategy's results count toward. Its stage capital is an upper bound of the lane's entries and never raises a size (30 §3a, REQ-WM-015) | NEXT_TRADE | REQ-SIG-004 |
| `lane.{lane}.per_trade_risk_pct` | pct or unset | unset | 0.1 up to `risk.per_trade_risk_pct`, in percent of risk capital; it can only lower the risk fraction (30 §3) | NEXT_TRADE | REQ-RSK-002 |
| `lane.{lane}.trade_windows` | list | 09:35–15:30 | clock ranges in `lane.{lane}.time_zone`, or `open+N`/`close−N` offsets from the calendar | HOT | REQ-SIG-006 |
| `lane.{lane}.time_zone` | IANA zone | America/New_York | IANA name; never inferred from the instrument (05 §3a) | HOT | REQ-SIG-006 |
| `lane.{lane}.cooldown_minutes` | minutes | 15 | 0–240 | HOT | REQ-SIG-013 |
| `lane.{lane}.max_concurrent` | int | 1 | 1–10 | HOT | REQ-SIG-004 |
| `studio.max_conditions_per_scanner` | int | 12 | 1–40; applies to a scanner and to each gate | HOT | REQ-STU-014 |
| `studio.max_group_depth` | int | 3 | 1–5 | HOT | REQ-STU-003 |
| `studio.preview_max_sessions` | int | 5 | 1–20 | HOT | REQ-STU-006 |
| `research.forward_min_sessions` | int | 20 | ≥ 1; forward sessions a strategy version needs before live approval (16 §8); owner decision D-41 | HOT | REQ-RSH-007 |
| `research.forward_min_trades` | int | 30 | ≥ 1; forward trades a strategy version needs before live approval (16 §8); owner decision D-41 | HOT | REQ-RSH-007 |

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
| `shield.fresh_bid_max_age_s` | seconds | 15 | 1–60 | NEXT_TRADE | REQ-PRT-008 |
| `ladder.ticks_below_bid` | int | 2 | 0–10 | NEXT_TRADE | REQ-PRT-011 |
| `ladder.rung_interval_ms` | int | 1000 | 200–5000 | NEXT_TRADE | REQ-PRT-011 |
| `ladder.reprices` | int | 3 | 0–10 | NEXT_TRADE | REQ-PRT-011 |
| `ladder.market_order_wait_ms` | ms | open (§Open figures) | > 0 | NEXT_TRADE | REQ-PRT-011 |
| `ladder.round_pause_ms` | ms | open (§Open figures) | > 0 | NEXT_TRADE | REQ-PRT-011 |

`ladder.reprices` is the number of rungs after the first one; at 0 the market order follows RUNG0 (08 §Stop ladder, ADR-0056).

**An open trade exits by the values of its ConfigReceipt (ADR-0046, REQ-CFG-005).** Every `shield.*` and
`ladder.*` value steers how a trade ends, so all of them are NEXT_TRADE. A ladder that runs while one of
them is changed goes on with the values it started with, also after a restart. A continuation trade uses
the receipt of the trade it continues. A position with no receipt (REQ-A-023) uses the values in force
when the owner assigns its policy; they are stored in the record of that assignment. An exit that the
owner commands on a position with no policy assigned uses the values in force when it is accepted, stored
in the record of that exit. `expiry.liquidation_offset_min` follows the same rule; as long as no policy is
assigned, the window only warns (13 §5d), at the value in force.

**HOT fields that can act while a trade is open.** Each has its reason why it is no parameter of the trade:

| Fields | Why a change acts at once |
|---|---|
| `venue.{venue}.ack_timeout_ms`, `venue.reconcile_interval_s`, `order.unknown_escalate_s`, `order.unknown_min_settle_s`, `protection.replace_gap_max_ms`, `protection.slow_retry_s`, `journal.hang_limit_ms` | Waits and limits of handling an order, a venue or the journal. They decide neither when a trade should end nor at which price |
| `md.exec_quote_max_age_ms`, `market.feed_stale_s`, `market.feed_down_s` | When a quote or a feed counts as good. That is a fact about the data and the same for every position |
| `mode.fee_final_timeout_min`, `expiry.settlement_report_timeout_h` | Waits for a report after the position is closed or has expired |
| The HOT fields of Risk Rails, of the lanes and scanners, of the manual ticket, and `mode.dry_run.*`, `mode.auto_dry_run_after_live_trade` and `mode.manual_route.*` | They judge or route entries and changes that add exposure, never an exit (REQ-SIG-012) |
| `spread.price_mode`, `spread.fill_timeout_s`, `spread.reprice_attempts`, `spread.close_price_tolerance_ticks`, `spread.leg_exposure_owner_window_s`, `spread.leg_exposure_auto_buyback.{venue}.{account}` | HOT until the M4 list decides each one: NEXT_TRADE, or a reason here. No spread is built before M4 |

No other HOT field decides when a trade ends, at which price or by which order. The rest prepare or judge
entries (`md.greeks_max_age_ms` too: only the choice of a strike reads the Greeks), or serve data collection,
screens, messages, backups, sign-in, and the start and stop of the engine.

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

## Wealth Models

The wealth plans track results and name one upper bound, the stage capital (15 §2, 30 §3a). No field
here raises a size, approves or forces a trade, and no stage figure is a setting: it comes from the
ladder and the book (REQ-WM-015). A week completes with a posting and not on a day, so there is no
roll day (ADR-0042).

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `wealth.active_plan` | enum plan | WM235K | 5 plans; the plan the Wealth page shows and the tickets start with. Each environment uses its own book of it (15 §2) | NEXT_TRADE | REQ-WM-001 |
| `wealth.projection_min_trades` | int | 30 | ≥ 1; with fewer closed trades the Wealth page shows "not enough trades" | HOT | REQ-WM-016 |

## Risk Rails

The RiskAuthority reads these (30). Raising any limit in this section is an owner command with
re-authentication (REQ-RSK-008).

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `risk.per_trade_risk_pct` | pct | 1.0 | 0.1–5.0, in percent of risk capital; owner decision D-41 | NEXT_TRADE | REQ-RSK-002 |
| `risk.capital_cap` | money or unset | unset | > 0; unset means the account's equity is the risk capital (30 §3) | NEXT_TRADE | REQ-RSK-002 |
| `risk.size_on_full_premium` | bool | true | true sizes a long option on its full premium, false on the shield's hard stop (30 §3); owner decision D-41 | NEXT_TRADE | REQ-RSK-002 |
| `risk.max_position_cost_pct` | pct | 20 | 1–100, in percent of risk capital; owner decision D-41 | NEXT_TRADE | REQ-RSK-004 |
| `risk.intent_ttl_ms` | ms | 2000 | > 0 | HOT | REQ-RSK-006 |
| `risk.max_daily_loss_owner` | money | 1000.00 | 0–1,000,000 | HOT | REQ-SIG-012 |
| `risk.max_daily_loss_account` | money | 0 (off) | 0–1,000,000 | HOT | REQ-SIG-012 |
| `risk.max_open_positions` | int | 5 | 1–100 | HOT | REQ-SIG-012 |
| `risk.max_qty_per_contract` | int | 50 | 1–10,000 | HOT | REQ-SIG-012 |
| `risk.max_orders_per_second` | int | 5 | 1–100 | HOT | REQ-SIG-012 |
| `risk.fat_finger_pct` | pct | 0.20 | 0.01–1 | HOT | REQ-SIG-012 |
| `venue.{venue}.account_summary_max_age_s` | seconds | 200 (IBKR), 30 (tastytrade) | 1–600. The shipped values are replaced by the refresh interval measured in M1b (T-CONF-031) | HOT | REQ-RSK-005 |
| `trade.cancel_entry_remainder_on_flat` | bool | false | — | NEXT_TRADE | REQ-ACC-011 |

## Alerts

"Per recipient" means each enrolled, verified recipient of a channel (D-24).

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `alerts.global.enabled` | bool | true | critical in-app audit always kept | HOT | REQ-ALR-006 |
| `alerts.channel.telegram.enabled` | bool | false | paired only | HOT | REQ-ALR-004 |
| `alerts.channel.email.enabled` | bool | false | verified only | HOT | REQ-ALR-004 |
| `alerts.categories.routing` | matrix event × channel × recipient | per catalogue | in-app always on | HOT | REQ-ALR-007 |
| `alerts.templates.active_version` | map template → version | latest | one active per template, channel, locale | HOT | REQ-ALR-005 |
| `alerts.templates.locale` | enum locale | en-US | en-US only in V2.0 | HOT | REQ-ALR-005 |
| `alerts.rate.normal_per_minute` | int | 20 trade / 10 info | 1–120 | HOT | REQ-ALR-006 |
| `alerts.rate.critical_per_minute` | int | 30 | 1–120 | HOT | REQ-ALR-006 |
| `alerts.dedup.normal_window_seconds` | seconds | 60 | 0–3600; never merges distinct fills | HOT | REQ-ALR-006 |
| `alerts.quiet_hours` | schedule in `owner.timezone` | off | critical never suppressed | HOT | REQ-ALR-006 |
| `alerts.digest.schedule` | schedule in `owner.timezone` | info every 60 s | 0–3600 s or daily time | HOT | REQ-ALR-006 |
| `alerts.critical.escalation_targets` | list verified recipients | [] | verified, consented | HOT | REQ-ALR-008 |
| `alerts.critical.escalation_delay_seconds` | seconds | 120 | 30–3600 | HOT | REQ-ALR-006 |
| `alerts.provider.retry_policy` | backoff spec | 5 tries, jitter | max 10 | HOT | REQ-ALR-006 |
| `alerts.provider.timeout_ms` | ms | 5000 | 500–30,000 | HOT | REQ-ALR-003 |
| `alerts.privacy.external_pnl` | enum | masked | masked / amounts / hidden | HOT | REQ-ALR-005 |
| `alerts.template.preview_mode` | bool | false | — | HOT | REQ-ALR-005 |
| `alerts.in_app.retention_days` | days | 90 | 7–3650; how far back the inbox shows finished alerts. Nothing is deleted (17 §1a) | HOT | REQ-UI-061 |
| `alerts.telegram.pairing_ttl_seconds` | seconds | 600 | 60–3600 | HOT | REQ-ALR-004 |
| `alerts.scanner.subscriptions` | list scanner ids | [] | — | HOT | REQ-ALR-007 |
| `alerts.critical.ack_required` | bool | true | the repeats on Telegram and email only (M6); in the app a CRITICAL alert always waits for the owner (17 §1a) | HOT | REQ-ALR-006 |
| `alerts.in_app.show_risk_feed` | bool | true | — | HOT | REQ-UI-013 |
| `alerts.email.smtp_host` | text | — | — | HOT | REQ-ALR-004 |
| `alerts.email.smtp_port` | int | 587 | 1–65535 | HOT | REQ-ALR-004 |
| `alerts.recipients.{channel}` | list | [] | verified only | HOT | REQ-ALR-008 |
| `entry.marketable_unfilled_alert_ms` | ms | 2000 | 500–30,000 | HOT | REQ-TEST-012 |

## Mode

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `mode.environment` | enum | paper | paper/live | NEXT_FLAT | REQ-A-005 |
| `mode.dry_run.paper` | bool | false | false needs a READY paper account; set to true when first run ends without one (16 §4a) | HOT | REQ-DRY-001, REQ-REL-005 |
| `mode.dry_run.live` | bool | true | **not persisted**: forced true at every start; Go Live clears it for the session (REQ-DRY-010) | HOT | REQ-DRY-001 |
| `mode.auto_dry_run_after_live_trade` | bool | false | — | HOT | REQ-DRY-008 |
| `mode.fee_final_timeout_min` | minutes | 30 | 1–1440 | HOT | REQ-ACC-006 |
| `mode.manual_route.paper` | enum | ACCOUNT | ACCOUNT/SIM; ACCOUNT needs a READY paper account; set to SIM when first run ends without one (16 §4a) | HOT | REQ-DRY-009, REQ-REL-005 |
| `mode.manual_route.live` | enum | SIM | ACCOUNT/SIM; forced SIM at every start (REQ-DRY-001); re-auth to ACCOUNT | HOT | REQ-DRY-009 |
| `mode.operating_mode` | enum | ATTENDED | ATTENDED/UNATTENDED_ALWAYS_ON | HOT | REQ-REL-013 |
| `sim.slippage_ticks` | int | 1 | ≥ 0; ticks against the order in the one fill model (33 §2), used by backtest, replay, Dry Run and simulated manual orders | NEXT_TRADE | REQ-RSH-001 |
| `sim.latency_ms` | ms | 250 | ≥ 0; the delay before the one fill model may fill, cancel or replace an order (33 §2). The shipped value is replaced by the broker acknowledgement time measured in M1b (31); a study may raise it, never lower it below the measured value | NEXT_TRADE | REQ-RSH-001 |

`mode.environment`, `mode.dry_run.paper` and `mode.dry_run.live` are written only by the
ModeController, through the mode commands (REQ-A-005, 16). A settings draft that carries one of
them is refused. A rollback or an import leaves them as they are: the new version takes these
three fields from the latest version, not from the earlier version or the bundle, so it has no
change line for them (19 §4, ADR-0038).

The two manual routes aside, every other field of this table stays a setting, among them
`mode.auto_dry_run_after_live_trade`, `mode.fee_final_timeout_min` and `mode.operating_mode`.
Whether a settings draft or a rollback may carry a manual route, how such a change reaches the
ModeController and what its value is compared with are not written here (ADR-0038, section C).
The frozen rules on the routes stand (16 §1, 16 §4a, 21 §5, REQ-DRY-009).

## Updates & Backups

There is one release channel and the owner starts every update (REQ-REL-002); neither is a
setting.

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `backups.daily_time` | time | 17:30 | read in `owner.timezone` | HOT | REQ-REL-008 |
| `backups.keep` | int | 14 | 3–90 | HOT | REQ-REL-008 |

## Owner Profile

TOTP is not a setting: it is switched by `owner.set_totp` only (21 §5, ADR-0045).

| Field id | Type | Default | Bounds | Activation | Req |
|---|---|---|---|---|---|
| `owner.display_name` | text | — | 1–40 chars | HOT | REQ-G-002 |
| `owner.session_hours` | int | 12 | 1–24; hours before the app locks and asks for the owner login again | HOT | REQ-SEC-001 |
| `owner.timezone` | text | America/New_York | IANA, chosen from a list; the alert schedules and the backup time only, never a shown time (REQ-UI-047) and never a trading window (05 §3a) | HOT | REQ-UI-001 |
| `manual.default_delta` | pct | 0.30 | 0.10–0.50 | HOT | REQ-UI-017 |
| `manual.default_target_pct` | pct | 0.25 | 0.01–5.00 | HOT | REQ-SIG-017 |
| `instrument.{instrument}.default_target_pct` | pct or unset | unset | 0.01–5.00 | NEXT_TRADE | REQ-SIG-017 |
| `manual.default_capital` | money | 5000 | 0–1,000,000; the Manual ticket's capital only; it never sizes an automated entry (ADR-0024) | HOT | REQ-UI-017 |
| `manual.arm_window_s` | seconds | 5 | 2–15 | HOT | REQ-UI-019 |
| `manual.quick_mode` | bool | false | — | HOT | REQ-UI-019 |
| `manual.preflight_token_ttl_s` | seconds | 10 | 2–60 | HOT | REQ-API-006 |

## Open figures

A default that reads "open" has no figure yet (ADR-0040). Its rule is settled; its figure is not.
The task that builds the rule does not start before the figure stands in the table above, and no
code, test or draft carries a guess in its place.

| Open figure | Who sets it, and from what |
|---|---|
| `md.greeks_max_age_ms` | The owner, from the update rate of the Greeks that M1b measures (T-CONF-023) |
| `journal.hang_limit_ms` | The owner, from the commit histograms of M0 (10 §2a). Below the slowest healthy commit it halts without a fault; every moment above it is time in which no stop can leave |
| `protection.slow_retry_s` | The owner, from the order limits of the venues (T-CONF-020). It also paces a protective sell that the engine's own re-check refused (13 §3a) |
| `ladder.market_order_wait_ms` | The owner, from the time a market sell needs to fill at each venue (T-CONF-002) |
| `ladder.round_pause_ms` | The owner, from the same run and the order limits of the venues (T-CONF-002, T-CONF-020). It also paces the next try of an exit that was refused or has no durable record (13 §5), but for the one try at once of 08 T-FSM-370 (ADR-0056). V1 sent the exit again every 30 s; that is information, not a proposal |

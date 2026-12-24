# 19 — UI contract

The UI reaches the engine through one contract: a list of **commands**, **queries** and
**event topics**, defined once in the `api` crate and generated to TypeScript (REQ-API-008).
The desktop shell serves them as Tauri commands and events. The headless binary serves the
same list for replay, backtest and CI (REQ-API-010, ADR-0025). Neither holds business logic.

The engine opens no listening network socket. The bridge is limited by an allowlist to the
app's own window and the operations of this file (REQ-SEC-002). The UI is the only client.

## 1. Conventions

- **One operation, one responsibility, one owner, one contract test** (REQ-API-002).
- **Three kinds.** A `COMMAND` asks an owner to change something. A `QUERY` reads. An `EVENT`
  is a topic the engine publishes.
- **Command envelope.** Every command carries `command_id` (UUIDv7) and `idempotency_key`
  beside its body. The UI makes the key once per user action, 32 random bytes written as 64
  hexadecimal characters, and reuses it only to send that same action again (05 §1). The answer
  is either accepted, `{"command_id": …}` plus the ids the command
  created, or refused, `{"reason_code", "message", "evidence"}` (REQ-API-001). The outcome
  (fill, reject, applied) arrives as an event on the topic of the command's domain.
- **Check commands.** `orders.preflight`, `spreads.preflight` and `studio.preview` change
  nothing but the token or the remembered draft hash. Their accepted answer carries the result
  of the check, and no outcome event follows.
- A repeated idempotency key returns the original answer and has no second effect
  (REQ-A-017). A resend carries the same `command_id` and key as the first send. A new user
  action always has a new key, so a deliberate repeat (the kill switch engaged again, a setting
  saved back to an earlier value) takes effect.
- **Queries** read projections only and change no state (REQ-API-003).
- **Event topics** send a snapshot, then sequenced deltas. When the UI sees a sequence gap it
  resyncs that topic (REQ-API-004, §5).
- **No polling.** The UI does not poll for data that a topic carries (REQ-API-004). A query
  gives the first screen or a detail view; the topic keeps it current.
- Handlers are thin: check the owner session → validate the shape → send one typed message
  to one owner → return. Business rules live in the owner, not the handler.
- Money, prices and quantities are decimal strings (REQ-A-016). A number with more than six
  decimals is refused with `INVALID_SHAPE`, never rounded. Times are `ts_ns` integers (UTC)
  plus ISO strings for display. A `ts_ns` is larger than a browser reads exactly, so the UI
  shows times from the ISO string, never sends a `ts_ns` back and never uses one as a key;
  order comes from `seq`.
- **One contract version.** The UI and the engine ship in one app. `QUERY system.version`
  returns the contract version and the UI checks it when it starts. The contract version is the
  SHA-256 of the generated type files; the generator writes it as a constant for both sides. CI
  fails when the generated TypeScript types differ from the committed ones (REQ-API-008).
- **Owner session.** `COMMAND session.login` unlocks the app for the owner (REQ-SEC-001).
  While the app is locked, only the operations the Login page needs are served
  (`owner.create` on first run, `session.login`, `system.status`, `system.version`).
- **Re-authentication.** A command marked re-authenticated carries
  `"reauth": {"password": …, "totp": …}` and is checked afresh, whatever the session's age.
  The one list of these commands is 21 §5.

Refusal envelope:

```json
{ "reason_code": "VOG_INSUFFICIENT_DATA",
  "message": "VOG has 142 of 200 required bars for SPXW:SPX:20261112:5900:C",
  "evidence": { "bars": 142, "required": 200, "contract": "SPXW:SPX:20261112:5900:C" } }
```

Every refusal uses this envelope; there is no second error channel. A refusal that is not a
business rule has its own code (§3): a body that does not match the contract type, no owner
session, an unknown id, a missing or failed re-authentication, an owner component that is
not ready.

## 2. Operations

The Operation cell is `QUERY domain.name`, `COMMAND domain.verb` or `EVENT topic.name`. Names are
unique in this file. A keyed topic (`quotes`, `chain`, `bars`) has one row; its keys are in §5.

| Operation | Owner | Responsibility | Test |
|---|---|---|---|
| `COMMAND owner.create` | api (session) | Create the owner account on first run | T-API-001 |
| `COMMAND session.login` | api (session) | Log in | T-API-002 |
| `COMMAND session.logout` | api (session) | Log out | T-API-003 |
| `COMMAND owner.set_totp` | api (session) | Enable or disable TOTP | T-API-004 |
| `QUERY system.status` | engine | Return engine, mode and readiness summary | T-API-005 |
| `QUERY system.version` | engine | Return build and contract version | T-API-006 |
| `COMMAND system.restart` | engine supervisor | Restart the engine (RTH blackout unless confirmed) | T-API-007 |
| `COMMAND system.shutdown` | engine supervisor | Shut down cleanly | T-API-008 |
| `QUERY mode.get` | ModeController | Return environment, Dry Run and kill switch | T-API-009 |
| `COMMAND mode.set_environment` | ModeController | Switch paper or live | T-API-010 |
| `COMMAND mode.set_dry_run` | ModeController | Set Dry Run for one environment | T-API-011 |
| `COMMAND mode.set_kill_switch` | ModeController | Engage or release the kill switch | T-API-012 |
| `COMMAND mode.go_live` | ModeController | Leave the start-safe state of the live environment after re-authentication (REQ-DRY-010) | T-API-120 |
| `QUERY safety.state` | ModeController | Return the safety state with the scope and reason of every block (REQ-SAF-001) | T-API-121 |
| `COMMAND safety.resume` | ModeController | Resume from HALTED after re-authentication (REQ-SAF-002) | T-API-122 |
| `QUERY venues.list` | venue registry | List brokers with connection state | T-API-013 |
| `COMMAND venues.link` | venue registry | Store credentials in the OS keychain | T-API-014 |
| `COMMAND venues.unlink` | venue registry | Remove stored credentials | T-API-015 |
| `COMMAND venues.connect` | venue adapter | Open the broker session | T-API-016 |
| `COMMAND venues.disconnect` | venue adapter | Close the broker session | T-API-017 |
| `QUERY venues.accounts` | venue adapter | Return accounts with balances | T-API-018 |
| `COMMAND routing.set` | ConfigAuthority | Set the one market-data provider and the one execution venue, used for every instrument (ADR-0021) | T-API-019 |
| `QUERY market.quotes` | MarketHub | Return underlying quotes for the symbols asked | T-API-020 |
| `QUERY market.expiries` | MarketHub | Return the expiry list of one instrument | T-API-021 |
| `QUERY market.chain` | MarketHub | Return the chain with Greeks for one expiry | T-API-022 |
| `QUERY market.bars` | MarketHub | Return bars of one instrument or option contract for one time frame | T-API-023 |
| `QUERY market.feed_health` | MarketHub | Return feed quality per instrument | T-API-024 |
| `QUERY market.history_readiness` | MarketHub | Return option-history readiness per enabled instrument (REQ-MD-022, REQ-UI-053) | T-API-123 |
| `QUERY market.intelligence` | MarketHub | Return the option intelligence of one watched instrument (REQ-MD-010, REQ-UI-055) | T-API-116 |
| `QUERY market.strikes` | MarketHub | Return the strikes of one instrument (D-37) | T-API-117 |
| `QUERY market.context` | MarketHub | Return the market context of one instrument (D-37) | T-API-118 |
| `COMMAND market.set_focus` | MarketHub | Switch the trading instrument (refused with the conflict list until confirmed) | T-API-025 |
| `QUERY tracking.market_context` | MarketHub | Return the market-context strip for one instrument | T-API-026 |
| `COMMAND orders.preflight` | AccountAuthority | Run checks and issue a single-use preflight token | T-API-029 |
| `COMMAND orders.place` | AccountAuthority | Place one single-leg order | T-API-030 |
| `COMMAND orders.modify` | AccountAuthority | Modify price or quantity of one order | T-API-031 |
| `COMMAND orders.cancel` | AccountAuthority | Cancel one order | T-API-032 |
| `COMMAND orders.cancel_all` | AccountAuthority | Cancel every working order | T-API-033 |
| `COMMAND orders.owner_resolution` | AccountAuthority | Record the owner's acknowledgement or off-platform resolution of one UNKNOWN order | T-API-094 |
| `QUERY orders.trace` | api (read model) | Return one order's OrderTrace from displayed quote to UI state | T-API-095 |
| `COMMAND spreads.preflight` | AccountAuthority | Check a combo and issue a preflight token | T-API-034 |
| `COMMAND spreads.place` | AccountAuthority | Place one spread as a native combo | T-API-035 |
| `COMMAND spreads.close` | AccountAuthority | Close one spread | T-API-036 |
| `COMMAND spreads.modify_order` | AccountAuthority | Change the net limit price of one working spread order (REQ-UI-027) | T-API-124 |
| `COMMAND spreads.cancel_order` | AccountAuthority | Cancel one working spread order (REQ-UI-027) | T-API-125 |
| `QUERY spreads.exits_preview` | AccountAuthority | Return the trigger prices of proposed exits for one open spread (REQ-UI-027) | T-API-126 |
| `COMMAND spreads.set_exits` | AccountAuthority | Adjust the take-profit and stop-loss of one open spread (REQ-UI-027) | T-API-127 |
| `QUERY spreads.state` | api (read model) | Return the Spreads page state over a range (D-38) | T-API-059 |
| `QUERY spreads.closed` | api (read model) | Return closed spreads with receipts | T-API-060 |
| `QUERY positions.list` | api (read model) | Return positions with protection state | T-API-037 |
| `COMMAND positions.limit_exit` | AccountAuthority | Exit one position with a limit order | T-API-038 |
| `COMMAND positions.flatten` | AccountAuthority | Exit one position at market via the ladder | T-API-039 |
| `COMMAND positions.flatten_all` | AccountAuthority | Exit every position | T-API-040 |
| `COMMAND positions.set_policy` | AccountAuthority | Set the management policy of one position | T-API-041 |
| `QUERY trades.list` | api (read model) | Return the filtered single-leg trade list | T-API-042 |
| `QUERY trades.get` | api (read model) | Return one trade | T-API-043 |
| `QUERY trades.timeline` | api (read model) | Return one trade's journal events in order | T-API-044 |
| `QUERY trades.study` | api (read model) | Return one closed single-leg trade's study (REQ-UI-054) | T-API-115 |
| `QUERY receipts.get` | api (read model) | Return one receipt with every revision | T-API-045 |
| `QUERY portfolio.summary` | api (read model) | Return per-broker balances with today's P&L | T-API-046 |
| `QUERY portfolio.growth` | api (read model) | Return the account growth series | T-API-047 |
| `QUERY wealth.plans` | api (read model) | Return plans with current state | T-API-048 |
| `QUERY wealth.ladder` | api (read model) | Return one plan's weekly ladder | T-API-049 |
| `QUERY wealth.journal` | api (read model) | Return one plan's postings | T-API-050 |
| `QUERY wealth.projection` | WealthTracker | Return the projection from the owner's closed trades with its sample size (REQ-WM-016) | T-API-128 |
| `COMMAND wealth.set_active_plan` | AccountAuthority | Select the active plan | T-API-051 |
| `COMMAND wealth.withdraw` | AccountAuthority | Record a withdrawal | T-API-052 |
| `COMMAND wealth.adjust` | AccountAuthority | Record an audited adjustment, reset or repair | T-API-053 |
| `QUERY scanners.list` | SignalEngine read model | Return scanners and OSS with live status | T-API-054 |
| `QUERY signals.tape` | SignalEngine read model | Return the most recent signal-tape rows (REQ-UI-035) | T-API-129 |
| `QUERY decisions.list` | api (read model) | Return the filtered decision log | T-API-055 |
| `QUERY decisions.get` | api (read model) | Return one decision with gate detail | T-API-056 |
| `QUERY stats.single` | api (read model) | Return single-leg actionable statistics for a range and book | T-API-057 |
| `QUERY stats.spreads` | api (read model) | Return spread statistics for a range and book | T-API-058 |
| `QUERY dashboard.summary` | api (read model) | Return the Dashboard readiness and today summary | T-API-061 |
| `QUERY risk.settings` | RiskAuthority | Return the risk settings in force with the risk capital they apply to (30 §3) | T-API-130 |
| `QUERY config.schema` | ConfigAuthority | Return the field manifest | T-API-064 |
| `QUERY config.section` | ConfigAuthority | Return one section's values in force with its waiting values and the latest version | T-API-065 |
| `COMMAND config.save_draft` | ConfigAuthority | Save a draft: one set of edits across any sections | T-API-066 |
| `COMMAND config.validate` | ConfigAuthority | Validate a draft as a whole | T-API-067 |
| `COMMAND config.apply` | ConfigAuthority | Apply a validated draft as one new version or none | T-API-068 |
| `COMMAND config.rollback` | ConfigAuthority | Roll back to an earlier version | T-API-069 |
| `QUERY config.versions` | ConfigAuthority | Return version history with diffs | T-API-070 |
| `QUERY config.export` | ConfigAuthority | Export the config bundle with its checksum (REQ-CFG-007) | T-API-071 |
| `COMMAND config.import` | ConfigAuthority | Import a config bundle as one draft | T-API-072 |
| `QUERY studio.catalogue` | ConfigAuthority | Return the versioned rule catalogue the builder is generated from | T-API-098 |
| `QUERY studio.definitions` | ConfigAuthority | Return definitions filtered by kind and state | T-API-099 |
| `QUERY studio.definition` | ConfigAuthority | Return one definition with its versions and lifecycle history | T-API-100 |
| `COMMAND studio.create` | ConfigAuthority | Create a blank or template-based DRAFT with a new immutable id | T-API-101 |
| `COMMAND studio.duplicate` | ConfigAuthority | Copy a definition into a new DRAFT with a new id | T-API-102 |
| `COMMAND studio.save_draft` | ConfigAuthority | Save an edit of the draft body | T-API-103 |
| `COMMAND studio.rename` | ConfigAuthority | Rename the display name without changing the plan | T-API-104 |
| `COMMAND studio.discard_draft` | ConfigAuthority | Discard the draft saved beside an applied definition | T-API-119 |
| `COMMAND studio.validate` | ConfigAuthority | Validate a draft against the catalogue, its references and the provider's subscription capacity | T-API-105 |
| `COMMAND studio.preview` | runtime backtest runner (read-only replay) | Replay a validated draft over recorded bars, read-only | T-API-106 |
| `COMMAND studio.apply` | ConfigAuthority | Apply a validated, previewed draft as the next version and swap the plan | T-API-107 |
| `COMMAND studio.pause` | ConfigAuthority | Pause a definition (Disable) | T-API-108 |
| `COMMAND studio.resume` | ConfigAuthority | Resume a paused definition | T-API-109 |
| `QUERY studio.archive_impact` | ConfigAuthority | Return what an archive would affect (REQ-STU-012) | T-API-110 |
| `COMMAND studio.archive` | ConfigAuthority | Archive a definition (REQ-STU-008, REQ-STU-009) | T-API-111 |
| `COMMAND studio.restore` | ConfigAuthority | Restore an archived definition as a new DRAFT | T-API-112 |
| `COMMAND studio.approve_live` | ConfigAuthority | Record the owner's re-authenticated live approval of one strategy version (REQ-RSH-006) | T-API-131 |
| `COMMAND studio.withdraw_live_approval` | ConfigAuthority | Withdraw the live approval of one strategy version (16 §8) | T-API-132 |
| `QUERY studio.live_approval` | ConfigAuthority | Return the approval status of one strategy version with the evidence it names (REQ-UI-059) | T-API-133 |
| `QUERY studio.forward_report` | research | Return the forward report of one strategy version, generated from the journal (REQ-RSH-007) | T-API-134 |
| `COMMAND research.start_run` | runtime backtest runner | Start one backtest or study run on recorded sessions (33) | T-API-135 |
| `QUERY research.runs` | research | List runs with their state | T-API-136 |
| `QUERY research.report` | research | Return the report of one run (REQ-RSH-005) | T-API-137 |
| `QUERY recorder.status` | Recorder | Return the recorder's state with its last write per instrument (REQ-RSH-002) | T-API-138 |
| `QUERY player.sessions` | replay adapter | List the recorded and synthetic sessions that can be played (REQ-UI-046) | T-API-139 |
| `COMMAND player.control` | replay adapter | Load, play, pause or step one session in simulator mode (REQ-UI-046) | T-API-140 |
| `QUERY alerts.inbox` | notify | Return in-app alerts | T-API-073 |
| `COMMAND alerts.ack` | notify | Acknowledge one alert | T-API-074 |
| `QUERY alerts.channels` | notify | Return each channel and recipient with its verification state (REQ-ALR-004, REQ-ALR-008) | T-API-141 |
| `COMMAND alerts.pair_telegram` | notify | Start Telegram pairing with a one-time token | T-API-075 |
| `COMMAND alerts.verify_email` | notify | Verify the email address with a code | T-API-076 |
| `COMMAND alerts.enroll_recipient` | notify | Enroll one receive-only recipient for verification | T-API-096 |
| `COMMAND alerts.remove_recipient` | notify | Remove one recipient | T-API-097 |
| `QUERY alerts.preview` | notify | Return one alert's rendered message per channel (REQ-UI-041) | T-API-142 |
| `COMMAND alerts.test` | notify | Send a TEST message to one channel | T-API-077 |
| `QUERY alerts.deliveries` | notify | Return the delivery audit | T-API-078 |
| `QUERY health.summary` | engine | Return the health summary | T-API-079 |
| `QUERY health.invariants` | engine | Return invariant values with tiers | T-API-080 |
| `QUERY health.latency` | engine | Return histograms per stage and venue | T-API-081 |
| `COMMAND doctor.run` | Doctor | Run Doctor checks | T-API-082 |
| `QUERY doctor.report` | Doctor | Return the last Doctor report | T-API-083 |
| `COMMAND backups.create` | storage | Create a backup | T-API-084 |
| `QUERY backups.list` | storage | List backups | T-API-085 |
| `COMMAND backups.restore` | storage | Restore one backup | T-API-086 |
| `COMMAND support.create_bundle` | engine | Build a redacted support bundle | T-API-087 |
| `QUERY updates.status` | updater | Return update status | T-API-088 |
| `COMMAND updates.apply` | updater | Install the offered update, refused outside a safe window (REQ-REL-003) | T-API-090 |
| `EVENT topic.system` | engine | Publish engine status, platform mode and readiness | T-API-143 |
| `EVENT topic.mode` | ModeController | Publish environment, Dry Run per environment and kill switch | T-API-144 |
| `EVENT topic.safety` | ModeController | Publish the safety state with the scope and reason of every block (REQ-UI-058) | T-API-145 |
| `EVENT topic.venues` | venue registry | Publish each venue's state, accounts and connect stage (REQ-UI-041) | T-API-146 |
| `EVENT topic.quotes` | MarketHub | Publish the underlying quote of one instrument with age and quality | T-API-147 |
| `EVENT topic.chain` | MarketHub | Publish the chain of one expiry with Greeks | T-API-148 |
| `EVENT topic.bars` | MarketHub | Publish the bars of one contract and time frame | T-API-149 |
| `EVENT topic.orders` | AccountAuthority | Publish working and recent single-leg orders | T-API-150 |
| `EVENT topic.positions` | AccountAuthority | Publish single-leg positions with P&L and protection | T-API-151 |
| `EVENT topic.spreads` | AccountAuthority | Publish open spreads with legs, combo orders and exit levels | T-API-152 |
| `EVENT topic.protection` | AccountAuthority | Publish required and working protection per ExposureKey | T-API-153 |
| `EVENT topic.trades` | AccountAuthority | Publish open and today's single-leg trades | T-API-154 |
| `EVENT topic.receipts` | AccountAuthority | Publish today's single-leg receipts | T-API-155 |
| `EVENT topic.spread_receipts` | AccountAuthority | Publish today's spread receipts | T-API-156 |
| `EVENT topic.events` | Journal writer | Publish the last 150 journal events for the Dashboard feed | T-API-157 |
| `EVENT topic.decisions` | SignalEngine read model | Publish the last 200 decisions | T-API-158 |
| `EVENT topic.scanners` | SignalEngine read model | Publish scanner and OSS status with each signal | T-API-159 |
| `EVENT topic.studio` | ConfigAuthority | Publish definitions with state, version and live approval | T-API-160 |
| `EVENT topic.wealth` | WealthTracker | Publish the active plan state with each posting | T-API-161 |
| `EVENT topic.alerts` | notify | Publish unacknowledged in-app alerts | T-API-162 |
| `EVENT topic.health` | engine | Publish the readiness strip, invariants, feed ages and Doctor summary | T-API-163 |
| `EVENT topic.latency` | engine | Publish histogram summaries | T-API-164 |
| `EVENT topic.config` | ConfigAuthority | Publish the latest version with every waiting field | T-API-165 |
| `EVENT topic.research` | research | Publish the progress and result of each run | T-API-166 |
| `EVENT topic.player` | replay adapter | Publish the session player's state (REQ-UI-046) | T-API-167 |

Test ids keep their numbers from the earlier revision of this file. Ids of removed operations
are never reused:

| Retired id | What it tested | Why it is gone |
|---|---|---|
| T-API-089 | The choice of a release channel | One channel; the owner starts every update (ADR-0032, REQ-REL-002) |
| T-API-091 | The list of template bundles to install | Templates ship inside the app as data files (ADR-0032, REQ-STU-017) |
| T-API-092 | The import of one template bundle | The same |
| T-API-093 | The one stream that carried every topic | One `EVENT` row per topic, T-API-143 … T-API-167 (ADR-0025) |
| T-API-113 | Hard removal of a never-applied definition | Nothing is removed; every version stays readable (ADR-0033, REQ-STU-011) |
| T-API-114 | Progress of a delete or pause in phases | Archive and pause are one step (ADR-0033) |

T-API-027, T-API-028, T-API-062 and T-API-063 were dropped in earlier revisions and stay
unused. New operations take ids above T-API-167.

`QUERY spreads.state` takes an optional range: `today`, `7d`, `30d`, `all`, or `custom` with `from` and `to` days in the market's own zone. It returns open spreads with legs and result at expiry, working orders, the headline figures (including total today and session seconds left), book risk (most it can make, nearest short strike), the closed spreads in the range with direction, width, risk and per-leg fills in and out, the Spreads account over the range (curve, twelve figures, splits by direction and width) and the recent-form strip (last twenty results; it ignores the range). The engine computes every figure; the page only filters, pages and exports what it received (D-38).

## 3. Reason codes

There is one registry, `core::reason` (05 §5, REQ-A-011), and every refusal returns a
registered code with evidence (REQ-A-018, T-A-018). This table lists the codes a UI operation
can answer with or show. A code of another spec keeps the meaning that spec gives it.

| Code | Answered when | Source |
|---|---|---|
| `INVALID_SHAPE` | The body does not match the contract type; `evidence` names the field | REQ-API-008 |
| `NOT_LOGGED_IN` | The app is locked and the operation needs the owner session | REQ-SEC-001 |
| `UNKNOWN_ID` | The id named by the operation does not exist | REQ-A-018 |
| `REAUTH_REQUIRED` | A re-authenticated command came without valid `reauth` | REQ-DRY-010, REQ-SAF-002, REQ-RSH-006 |
| `PLATFORM_NOT_READY` | The owner component has not finished its boot gate | 16 §7 |
| `CONFIRMATION_REQUIRED` | Live Dry Run is turned off without `confirm` | REQ-DRY-002 |
| `RTH_RESTART_BLOCKED` | A restart or quit inside the session window does not confirm the open positions and working orders | REQ-API-007 |
| `OUT_OF_SCOPE` | A venue, instrument or option class outside the closed sets is named | REQ-G-010 |
| `HALTED_RESUME_REQUIRED` | An entry, Go Live, a config apply or an approval is asked while the safety state is HALTED | REQ-SAF-002, 16 §7 |
| `KILL_SWITCH` | An entry is asked while the kill switch is engaged | 16 §4 |
| `MANUAL_ROUTE_UNCONFIRMED` | The first live manual order after install or a route change | REQ-DRY-009 |
| `SWITCH_CONFLICT` | An instrument switch meets open exposure and is not confirmed | REQ-MD-012 |
| `PREFLIGHT_TOKEN_INVALID` | A preflight token is used twice, has expired, or a bound field changed | REQ-API-006 |
| `INTENT_TERMS_CHANGED` | An ApprovedIntent differs from its TradeProposal | REQ-RSK-001 |
| `SIZE_BELOW_ONE_CONTRACT` | Sizing rounds down to less than one contract; the Decision ends as NO_TRADE | REQ-RSK-003 |
| `RISK_BUDGET_EXCEEDED` | `qty × loss_per_unit` is above the risk budget | REQ-RSK-004 |
| `POSITION_COST_EXCEEDED` | The position cost is above `risk.max_position_cost_pct` of risk capital | REQ-RSK-004 |
| `INSUFFICIENT_BUYING_POWER` | The broker's buying power after committed reservations does not cover the order | REQ-RSK-004 |
| `BROKER_SUMMARY_STALE` | The broker summary is older than its venue's limit, `venue.{venue}.account_summary_max_age_s` | REQ-RSK-005 |
| `RISK_DAILY_LOSS`, `RISK_MAX_POSITIONS`, `RISK_ORDER_RATE`, `RISK_FAT_FINGER` | A risk rail refuses a new entry | REQ-SIG-012, 30 §4 |
| `STRATEGY_NOT_LIVE_APPROVED` | A strategy version without a live approval would send a live entry | REQ-RSH-006 |
| `STRATEGY_NOT_ACTIVE`, `SCANNER_NOT_ACTIVE` | A proposal names a version that is not ACTIVE in the plan in force | REQ-STU-007 |
| `QUOTE_NOT_QUALIFIED` | The exact contract's quote is not execution-qualified | REQ-MD-015 |
| `FEED_STALE` | The feed of the instrument or its underlying is STALE or DOWN | REQ-MD-002 |
| `HISTORY_NOT_READY` | Option history is below the readiness gate | REQ-MD-022 |
| `VENUE_NOT_READY` | The venue is not READY | REQ-PRT-014 |
| `ORDER_UNKNOWN`, `EXPOSURE_RECONCILING`, `SELL_OVERLAP` | New exposure is blocked on that ExposureKey | REQ-SAF-003 |
| `SELL_WOULD_EXCEED_LONG` | A sell would exceed the attributable long | REQ-PRT-015 |
| `OPPOSING_ALLOCATION_ON_CONTRACT` | An order would create allocations of opposite sign on one contract | REQ-A-025 |
| `PROTECTION_STATE_UNKNOWN` | Protection state is unknown, so nothing is placed | REQ-PRT-005 |
| `COMBO_UNSUPPORTED` | The venue cannot send the spread as a native combo | REQ-SPR-003 |
| `INVALID_SPREAD_CLOSE_PRICE` | A spread close price is outside 0 … width plus tolerance | REQ-SPR-005 |
| `LEG_EXPOSURE` | Spread entries are blocked on the account after a leg divergence | REQ-SPR-007 |
| `CONFIG_VALIDATION_FAILED` | A config or Studio draft fails validation. A settings draft that carries `mode.environment` or a `mode.dry_run.*` field fails it (§4) | REQ-CFG-003, REQ-A-005 |
| `RULE_UNSUPPORTED`, `RULE_PARAMETER_INVALID` | A definition uses a primitive or a value the catalogue does not allow | REQ-STU-003, REQ-STU-006 |
| `PREVIEW_REQUIRED` | Apply names a draft that changed since its preview | REQ-STU-006 |
| `SLOT_CAPACITY_EXCEEDED` | The plan would need more market-data subscriptions than the provider's certified capacity | REQ-STU-014 |
| `DEFINITION_REFERENCED` | Archive of a scanner that an ACTIVE or PAUSED strategy uses | REQ-STU-008 |
| `DEFINITION_ARCHIVED` | A lifecycle command other than restore names an archived definition; a rollback or import would restore a strategy version that names an archived scanner | REQ-STU-010 |
| `NO_DRAFT`, `NEVER_APPLIED` | Discard of a draft that does not wait, or with no applied version to return to | REQ-STU-006 |

## 4. Key payloads

### Preflight and place order

`COMMAND orders.preflight`

```json
{ "venue": "ibkr", "account": "DU1234567", "contract": "SPXW:SPX:20261112:5900:C",
  "side": "BUY", "qty": "10", "type": "LMT", "limit_px": "4.00",
  "target": { "enabled": true, "pct": "0.25" } }
```

Accepted answer:

```json
{ "token": "pf_01JD…", "expires_ts_ns": 1762960000000000000,
  "checks": [
    { "name": "venue_ready", "result": "PASS" },
    { "name": "fat_finger", "result": "PASS", "values": { "limit": "4.00", "mid": "4.05" } },
    { "name": "max_qty", "result": "PASS", "values": { "qty": "10", "max": "50" } },
    { "name": "tick_grid", "result": "PASS", "values": { "tick": "0.10" } } ],
  "route": { "manual_route": "ACCOUNT", "destination": "ibkr:paper:DU…4567", "real_money": false },
  "warnings": [],
  "can_submit": true,
  "summary": { "cost": "4000.00", "target_px": "5.00" } }
```

Preflight runs the RiskAuthority's rails for the owner's quantity and shows each as one check;
the quantity is checked, never resized (REQ-RSK-007, 30 §6).

`COMMAND orders.place` with `{ …same fields…, "preflight_token": "pf_01JD…" }` or
`"quick": true` → accepted `{ "command_id": "01JD…", "trade_id": "01JD…", "order_id": "01JD…" }`.
A token is single-use, expires after `manual.preflight_token_ttl_s` (10 s), and is bound to
venue, account, environment, contract, side, quantity, type, limit, the quote snapshot it was
checked against, the config version and the mode version (REQ-API-006); any mismatch is refused
with `PREFLIGHT_TOKEN_INVALID` and the field that changed.

**Dispatch-time re-check (REQ-API-009, review H04).** A token proves the owner saw the checks;
it is not permission to skip them. Immediately before dispatch, the AccountAuthority re-checks
every operational gate against current state: quote qualification (REQ-MD-015), the price band
against the current quote, venue capability and readiness, mode, management policy, plan
version, and an unexpired ApprovedIntent whose reservation is held. Sizing and the risk rails
are judged once, by the RiskAuthority, when it issues the ApprovedIntent (30); the
AccountAuthority never changes an order's terms (REQ-RSK-006). A failure refuses the order with
its reason code; nothing is sent. `quick: true` skips only the token and the UI confirmation;
it never skips a gate.

`COMMAND orders.owner_resolution`
`{ "kind": "ACKNOWLEDGE_RISK" | "OFF_PLATFORM_RESOLVED", "reauth": {…}, "ack_text": "…",
"broker_reference": "…", "note": "…" }` is accepted only for an order in UNKNOWN (or
UNKNOWN_OWNER_ACKNOWLEDGED for the second kind) after a fresh password (and TOTP) check.
`ack_text` must repeat the worst-case exposure the engine shows. Neither kind releases a
reservation: ACKNOWLEDGE_RISK keeps everything; OFF_PLATFORM_RESOLVED ends the order and starts a
LATE_FILL_WATCH that keeps quarantine and worst-case risk until the venue reports the order itself
terminal, or the contract has expired with a matching post-expiry position; fill history alone never
ends it
(08 §Order T-FSM-160 … 162, REQ-A-026).

### Dry Run and Go Live

`COMMAND mode.set_dry_run` `{ "environment": "live", "enabled": false, "confirm": true }`.
Missing `enabled` → refused `INVALID_SHAPE` (REQ-DRY-002). Missing `confirm` when turning live
Dry Run off → `CONFIRMATION_REQUIRED`. Turning Dry Run on never asks for confirmation.

After a start with a live account linked, the live environment is in its start-safe state and
leaves it only through `COMMAND mode.go_live` (REQ-DRY-001, 16 §4a):
`{ "reauth": {…}, "typed_accounts": ["U…1605"], "manual_route": "ACCOUNT" | "SIM" }`.
`typed_accounts` must name every live broker account the command enables (REQ-DRY-010). It is
refused unless the safety state is NORMAL, and in the paper environment. It is journaled and
does not survive a restart.

### Safety state

`QUERY safety.state` and the `safety` topic carry the same shape (REQ-SAF-001, 16 §7):

```json
{ "state": "DEGRADED",
  "blocks": [ { "scope": "INSTRUMENT", "key": "SPX", "reason_code": "FEED_STALE" } ],
  "halt": null }
```

In HALTED, `halt` is
`{ "cause": "ledger_unbalanced_entries", "since_ts_ns": …, "conditions": [ { "invariant": "ledger_unbalanced_entries", "healthy": false } ] }`.

`COMMAND safety.resume` `{ "reauth": {…} }` is refused with `HALT_CONDITION_UNHEALTHY`, with the
unhealthy conditions in `evidence`, while any HALT condition is unhealthy (REQ-SAF-002). When accepted it is journaled
and the `safety` topic publishes the state that follows.

### Instrument switch

`COMMAND market.set_focus` `{ "symbol": "SPY" }` → accepted, or refused with

```json
{ "reason_code": "SWITCH_CONFLICT", "message": "Open exposure on SPX",
  "evidence": { "previous": "SPX", "positions": ["ibkr:paper:DU…:SPXW:SPX:20261112:5900:C"],
                "working_orders": 1 } }
```

Repeat with `"confirm": true` to switch; protection stays pinned.

### Market queries

`QUERY market.bars` takes `{ "symbol" | "contract_id", "tf", "sessions" }`: the instrument for
the underlying chart, the contract for an option chart. Bars carry `origins`, one of `live`,
`vendor_hist` or `snapshot` for each bar in the order of `bars`, so a chart can show which bars
are stored history and which were seen live (11 §5, REQ-MD-005).

`QUERY market.strikes` returns each contract of the instrument with its side (the option right, call or put), its strike, its history state (COMPLETE, FILLING, GAPPED, LISTED_LATE, VENDOR_UNAVAILABLE or UNFILLED, 11 §6, REQ-MD-018) and its stored two-minute bar count, with the instrument's currency and market zone, the at-the-money strike and the watched instruments; it carries no bars. `QUERY market.context` returns the VIX with its regime, the day's expected move with its range, Moxy (momentum, acceleration, zero line) for calls and for puts, and the strikes ready of the strikes total; a part the engine cannot work out is null.

`QUERY market.history_readiness` returns, per enabled instrument, the readiness share, the
number of contracts filling, gapped, listed late and vendor-unavailable with their names, the
history source, the last and next scheduled top-up and the oldest incomplete contract
(REQ-MD-022, REQ-UI-053).

A decision and a signal-tape row carry `instrument` and `contract_id`, read by the engine from the contract identity (05 §3), so a screen filters and links by them and never parses a contract's text.

### Config apply

**One draft, one version or none (REQ-UI-040, REQ-CFG-003, ADR-0038).** A settings draft is one
set of edits across any sections. The engine checks it as a whole and makes one new version of
the configuration, or none. The configuration has one version number; a section has none of
its own.

`COMMAND config.save_draft` `{ "values": { "backups.keep": 15, "market.option_bar_sessions": 7 } }` →
accepted `{ "command_id": "01JD…", "draft_hash": "9f1c…" }`. `values` maps field ids of the
manifest (18) to their new values. The fields may belong to different sections; the command
names no section. `draft_hash` names the draft in the commands that follow.

**The name of a draft.** A draft is named by a hash of its content, never by a number.
`draft_hash` is the SHA-256, in lower-case hex, of the draft: the number of the latest version
when the draft was saved, then the draft's values in the order of their field ids. The engine
computes it; a screen treats it as a name and never computes it. An equal base and equal values
give the equal hash; any difference gives another. The bytes that are hashed are fixed, with a
test vector, by the task that builds the ConfigAuthority (the M0 task list, M0-32).

**The life of a draft.** The ConfigAuthority holds one settings draft, in memory. It is lost
when the engine stops; only an applied version is journaled.

- A new `config.save_draft`, or the draft a `config.import` makes, replaces the held draft.
- When another version is applied, the held draft is dropped: its base is no longer the latest
  version, so an apply of it would rest on a stale review and is refused.
- An apply that names a hash the ConfigAuthority does not hold is refused with `UNKNOWN_ID`.
- An apply that the engine accepts ends the draft, whether its outcome is `APPLIED` or
  `REJECTED`. An apply that is refused before it is accepted, for example with
  `REAUTH_REQUIRED`, leaves the draft held.
- A draft that fails `config.validate` is no longer held either: the owner corrects the edits
  and saves again.
- A field id the manifest does not hold fails the check, like a value outside its bounds.
- A change line is written only for a value that differs from the latest version. A draft none
  of whose values differs makes no version: the apply ends `REJECTED` with
  `CONFIG_VALIDATION_FAILED`, and `problems` names each field with the problem that it changes
  nothing. This rule does not speak for the two `mode.manual_route.*` fields: what their value
  is compared with is part of the text that is not written here (below).

`COMMAND config.validate` takes the draft and checks it as a whole (08).

`COMMAND config.apply` `{ "draft_hash": "9f1c…" }` → accepted `{ "command_id": "01JD…" }`. The
command names the draft and no section. It makes one version from the whole draft, or none:
when any value of the draft is refused, no value of it is applied. The outcome arrives on the
`config` topic.

**Applied is not yet in force (18 §Activation).** An applied version is journaled at once,
whatever the classes of its fields, as one `ConfigVersionApplied` record. Each field it changes
then takes effect by its own class. A field that waits has two values, the value in force and
the value waiting; the engine publishes both. Because the version is journaled when it is
applied, a waiting change survives a restart.

A **waiting item**, the same wherever it appears:
`{ "field": "market.option_bar_sessions", "in_force": 5, "value": 7, "version": 44, "waits_for": "RESTART" }`.
`in_force` is the value the engine uses, `value` the value that waits, `version` the version
that holds it, and `waits_for` is `NEXT_FLAT` or `RESTART`.

**The `config` topic.** The shapes below are the `data` of the event envelope (§5).

Snapshot: `{ "version": 43, "waiting": [] }`. `version` is the latest version of the
configuration. `waiting` lists every field that waits, each as a waiting item; it is empty when
every value of the latest version is in force.

Deltas, one per outcome. There are three:

- **Applied.**
  `{ "state": "APPLIED", "version": 44, "applied_ts_ns": …, "waiting": [ { "field": "market.option_bar_sessions", "in_force": 5, "value": 7, "version": 44, "waits_for": "RESTART" } ] }`
  `version` is the new latest version and `applied_ts_ns` the time of its journal record.
  `waiting` is the whole list, as a snapshot taken after this version would give it. A field
  the version changed that is not in the list is in force from that record on. The list also
  shows a replacement, which has no delta of its own. A waiting item whose `version` is this
  version replaced whatever waited for that field before. A field that waited and is absent
  from the list was changed by this version to a value that is in force from this record on.
  The journal records the replacement in the change line of this version (10 §3a).
- **Rejected.**
  `{ "state": "REJECTED", "reason_code": "CONFIG_VALIDATION_FAILED", "evidence": { "target": "config", "problems": [ { "field": "backups.keep", "problem": "2 is outside the bounds 3 to 90" } ] } }`
  No version was made. The evidence is that of the reason code (05 §5).
- **A waiting value took effect.**
  `{ "state": "IN_FORCE", "fields": [ { "field": "market.option_bar_sessions", "value": 7, "version": 44 } ] }`
  The engine has journaled `ConfigFieldsActivated` (10 §3a), and the listed fields leave the
  waiting list.

`QUERY config.section` `{ "section": "Instruments" }` →
`{ "version": 44, "values": { "instrument.SPX.strike_window": 20, "market.option_bar_sessions": 5 }, "waiting": [ { "field": "market.option_bar_sessions", "in_force": 5, "value": 7, "version": 44, "waits_for": "RESTART" } ] }`.
A section is named by its heading in 18. The example shows two of the section's fields:
`values` holds the value in force of every field of the section, and `waiting` the waiting
items of its fields. `version` is the latest version of the configuration, the same number in
every section's answer. The answer does not repeat the section it was asked for. For the state
the ModeController holds (the environment, Dry Run per environment and the manual route per
environment, 16 §1), the value in force in `values` is that state, not the value in the latest
version (18 §Activation).

**Fields the mode commands own (REQ-A-005).** `mode.environment` and the two `mode.dry_run.*`
fields, `mode.dry_run.paper` and `mode.dry_run.live`, are written only by the ModeController,
through the mode commands. A draft that carries one of them fails the check as a whole with
`CONFIG_VALIDATION_FAILED`, the field named in `problems`, and `config.apply` makes no version.
A draft across sections can therefore never carry a change of the environment or of Dry Run
past the Go Live checks (REQ-DRY-010).

The two manual routes aside, every other field of the Mode section stays a setting, among them
`mode.auto_dry_run_after_live_trade`, `mode.fee_final_timeout_min` and `mode.operating_mode`
(18). Whether a settings draft or a rollback may carry a manual route, how such a change
reaches the ModeController and what its value is compared with are not written here (ADR-0038,
section C). The frozen rules on the routes stand (16 §1, 16 §4a, 21 §5, REQ-DRY-009).

**Rollback and import.** `COMMAND config.rollback` makes a new version; its fields take effect
by their class like those of any other version. A rollback or an import leaves
`mode.environment` and the `mode.dry_run.*` fields as they are, so a version saved in another
environment is not refused whole. For a rollback this means: the new version takes these three
fields from the latest version, not from the earlier version, and so has no change line for
them. For an import it means: the draft that `config.import` makes does not carry them,
whatever the bundle holds. A rollback whose new version would differ from the latest version
in no value makes no version: it ends `REJECTED` in the same way as a draft that changes
nothing.

`config.apply` and `config.rollback` carry `reauth` in the cases 21 §5 lists (the result raises a
risk limit, sets the live manual route to `ACCOUNT` or enables automatic buyback); without a
valid one they are refused with `REAUTH_REQUIRED`.

At the first start on an empty data directory the ConfigAuthority journals version 1 with the
manifest defaults (cause `DEFAULTS`). The engine makes this record itself, so its idempotency
key is a content hash (05 §1): the SHA-256 of the cause and the body hash. Every version a
trade or a receipt names then has a stored body (REQ-CFG-005), and `QUERY config.section`
always answers with a version.

### Spread exits and working spread orders (REQ-UI-027)

`QUERY spreads.exits_preview` `{ "trade_id", "take_profit_pct", "stop_loss_pct" }` returns the
engine's trigger price and the result at each level. `COMMAND spreads.set_exits` with the same
body records the change on the trade's ConfigReceipt as an adjustment (REQ-CFG-010).
`COMMAND spreads.modify_order` `{ "order_id", "net" }` changes the net limit price of one
working combo order; `COMMAND spreads.cancel_order` `{ "order_id" }` cancels it. Their outcomes
arrive on the `spreads` topic.

### Scanner and Strategy Studio (REQ-STU-001 … REQ-STU-018)
Every Studio command uses the command envelope of §1, and its outcome arrives on the `studio` topic.
**Scanner definition body** (there is one kind of scanner, ADR-0022; the catalogue names every `type`):
```json
{ "kind": "SCANNER", "name": "My SPX momentum", "catalogue_version": 7,
  "instrument": "SPX", "timeframe": "5m", "direction": "CALL",
  "condition": { "group": "ALL", "members": [
    { "type": "ema_cross", "fast": 8, "slow": 21, "direction": "above" },
    { "type": "rsi_threshold", "period": 14, "min": 55 },
    { "type": "adx_threshold", "period": 14, "min": 20 } ] } }
```
**Strategy definition body** (the lane fields of 12 §4, with ids):
```json
{ "kind": "STRATEGY", "name": "SPX momentum calls", "catalogue_version": 7,
  "scanner_ids": ["sc_7f3k2q4m"],
  "direction": "CALL", "instrument": "SPX", "target_delta": "0.30", "shield": "DAY",
  "target_pct": "0.25", "wealth_plan": "WM235K", "time_zone": "America/New_York",
  "trade_windows": ["09:35-15:30"], "cooldown_minutes": 15, "max_concurrent": 1,
  "vog": { } }
```
`scanner_ids` is an explicit list stored in the version (REQ-STU-005). `wealth_plan` names the
plan the strategy's results count toward; it sizes nothing (REQ-SIG-004, REQ-WM-015).
**Validate** `COMMAND studio.validate {"draft_version": 4}` → accepted, then on `studio`:
`{"id":"st_m2x9d1ab","draft_version":4,"state":"VALIDATED","warmup_bars":{"sc_7f3k2q4m":34},"slot_use":{"current":61,"adds":8,"limit":95},"draft_hash":"9f1c…"}`
or `{"state":"REJECTED","reason_code":"RULE_PARAMETER_INVALID","evidence":{"path":"condition.members[1].min","allowed":"0–100","got":155}}`.
`slot_use` counts market-data subscriptions against the provider's certified capacity (REQ-STU-014).
**Preview** `COMMAND studio.preview` (no body; it runs the draft saved beside the definition, or the applied version when there is none) → accepted with the result:
`{"engine":"REPLAY","label":"SIMULATED · …","kind":"SCANNER|STRATEGY","draft_hash":"9f1c…","sessions":5,"from":…,"to":…,"counts":[{"key":"moments","count":815},…],"samples":[{"at":…,"outcome":"SIGNAL|ENTRY|BYPASSED|OUTSIDE_WINDOW|COOLING|ONLY_IF_FAILED|ONLY_IF_SKIPPED|NO_STRIKE|NO_GO_WAIT|NO_GO|INSUFFICIENT_DATA","scanner":"…","contract":"…","strike":…,"premium":…,"gates":[{"name":"signal|only_if|confirm","verdict":"PASS|FAIL|SKIP","recorded":[{"path":[0],"on":"…","frame":"2m","type":"…","result":"PASS|FAIL|SKIP|NOT_EVALUATED","reason":"CODE: text"}],"note":"bars:150/200"}]}],"samples_total":78,"skipped":[{"code":"INSUFFICIENT_BARS","count":3}],"conditions":[{"gate":"signal","path":[0],"type":"…","on":"…","frame":"2m","pass":14,"fail":615,"skip":0,"not_evaluated":0}],"notes":["…"]}`.
`counts` for a scanner are `moments` (judged), `passed` (every condition true), `cooled` (held back by its cooldown) and `fired`; for a strategy they are `heard` and the number of signals that ended in each outcome. A scanner is judged at every close of its smallest time frame, on completed bars only; it fires at most one strike per direction, the one nearest the middle of its premium band, with its cooldown per contract (REQ-SIG-003). A strategy takes each signal through the trade window, cooling, Only-if, strike selection, the wait after a NO-GO and VOG with its data rules and bypass, in that order (REQ-SIG-006); the limit on open trades is not judged. A condition the engine cannot judge on that chart is SKIP with a reason code, never PASS (`INSUFFICIENT_BARS`, `STALE`, `NO_BARS`, `NO_VALUE`, `NO_VOLUME`, `FRAME_NOT_BUILT`, `NOT_BUILT`). `engine` is always `REPLAY`: Preview runs on the Rust replay engine with the one evaluator (REQ-STU-006, ADR-0028). No order is placed, no message is sent, no subscription changes. The engine remembers the `draft_hash` it last previewed for each definition.
**Apply** `COMMAND studio.apply {"draft_hash":"9f1c…","base_version":2}` → accepted, then `{"state":"APPLIED","id":"st_m2x9d1ab","version":3,"config_version":88,"live_approved":false}`.
Apply swaps one immutable plan (REQ-STU-007). Refused with `PREVIEW_REQUIRED` when the draft changed since its preview,
`CONFIG_VALIDATION_FAILED`, `RULE_UNSUPPORTED` or `SLOT_CAPACITY_EXCEEDED`. A new strategy version starts
without a live approval and runs in Dry Run only until it has one (16 §8).
**Archive impact** `QUERY studio.archive_impact` →
```json
{ "id": "sc_7f3k2q4m", "kind": "SCANNER", "state": "ACTIVE", "version": 4,
  "referenced_by": [{ "id": "st_m2x9d1ab", "name": "SPX momentum calls", "state": "ACTIVE",
                      "in_force_version": 3 }],
  "alert_routes": ["trade.signal"],
  "open": { "open_trades": 0, "working_orders": 0 },
  "history_kept": { "decisions": 412, "trades": 9, "versions": 4 } }
```
The list is information for the owner. The engine judges the archive command on the state it
holds when the command is applied (REQ-STU-012).
**Archive** `COMMAND studio.archive {"id"}` → accepted, then on `studio` the definition's state
`ARCHIVED`. Archiving a scanner that an ACTIVE or PAUSED strategy uses is refused with
`DEFINITION_REFERENCED` and that list in `evidence`; the owner edits or archives those strategies
first (REQ-STU-008). Archiving or pausing a strategy stops its new entries at once; its open
trades finish under the version they entered with, and the delta carries `open_trades` so the
UI shows how many are still open (REQ-STU-009). Nothing is removed (REQ-STU-011).
**Restore** `COMMAND studio.restore` (re-authenticated) → `{"state":"DRAFT","version":5}`. The
new DRAFT must pass validation and apply again (REQ-STU-010).
**Rename** `COMMAND studio.rename {"name":"My SPX scalper"}` → `{"state":"RENAMED"}`; no plan swap, no new rule version.
**Discard draft** `COMMAND studio.discard_draft` is refused `NO_DRAFT` when none waits and `NEVER_APPLIED` when the definition has no applied version to return to.
**`studio` topic delta** (every event): `{"id","kind","name","state","version","live_approved?","open_trades?","reason_code?"}`.
`COMMAND config.rollback` and `COMMAND config.import` never edit a stored version and are
validated as a whole before apply. A strategy version they would restore that names an ARCHIVED
scanner is not restored: it is refused with `DEFINITION_ARCHIVED` and listed in `evidence`, and
everything else is restored. The owner changes the scanner list or restores the scanner first
(12 §9.7, 26 scenario 64, REQ-STU-010).

### Strategy live approval (REQ-RSH-006, REQ-RSH-007, 16 §8)

`COMMAND studio.approve_live`
`{ "strategy_id": "st_m2x9d1ab", "version": 3, "study": "…", "oos_report": "…", "forward_report": "…", "reauth": {…} }`
names the registered study (32), its out-of-sample report (33) and the forward report. The
ConfigAuthority journals `StrategyLiveApproved{strategy_id, version, study, reports}` and the
`studio` topic publishes `live_approved: true` for that version. It is refused with `LIVE_EVIDENCE_INSUFFICIENT` when the forward
report is below `research.forward_min_sessions` or `research.forward_min_trades` or the study
is not registered, and with `HALTED_RESUME_REQUIRED` while the safety state is HALTED. Only this owner command grants the
approval; no backtest, model or assistant can.

`QUERY studio.live_approval` `{ "strategy_id", "version" }` returns whether the version is
approved, the label `DRY RUN ONLY` when it is not, the study and the two reports the approval
names, and the forward counts against their minimums (REQ-UI-059).
`QUERY studio.forward_report` returns the report the engine generates from the journal:
sessions, trades and results, each with its sample size and its uncertainty (REQ-RSH-008).
`COMMAND studio.withdraw_live_approval` `{ "strategy_id", "version" }` ends the approval; open
trades continue under their recorded version.

### Research runs (33)

`COMMAND research.start_run` names the registered study, the strategy version and the recorded
sessions; 33 defines the fields. A run of a study that is not registered is refused
(REQ-RSH-004). Progress and the finished or failed result arrive on the `research` topic.
`QUERY research.runs` lists runs with their state. `QUERY research.report` returns one run's
report: in-sample, out-of-sample and walk-forward results apart, the number of variants tried,
and every result with its sample size and uncertainty (REQ-RSH-005, REQ-RSH-008). The headless
binary serves the same three operations for CI.

### Recorder and session player

`QUERY recorder.status` returns whether the recorder is writing, the last write per instrument
and the reason when it is stopped (REQ-RSH-002, REQ-MD-024).

`QUERY player.sessions` lists the recorded and synthetic sessions. `COMMAND player.control`
`{ "action": "LOAD" | "PLAY" | "PAUSE" | "STEP", "session": "…" }` drives the replay adapter.
It is accepted only while the engine runs on simulated or replayed data; otherwise it is refused
with `NOT_SIMULATOR_MODE` (REQ-UI-005, REQ-UI-046). The `player` topic carries the loaded session, its position in time and whether
it is playing. The events drawer reads the `events` topic.

## 5. Event topics (REQ-API-004)

The operation `EVENT topic.name` publishes the topic `name`: the UI subscribes with the bare
topic name, which every message carries.

The bridge has three transport calls for topics. They carry no business meaning and belong to
the bridge, not to an owner component:

```json
{ "op": "subscribe", "topics": ["mode", "safety", "positions", "orders", "quotes:SPX", "chain:SPX:20261112"] }
{ "op": "unsubscribe", "topics": ["chain:SPX:20261112"] }
{ "op": "resync", "topic": "orders" }
```

Event envelope:

```json
{ "v": 1, "topic": "positions", "kind": "snapshot", "seq": 1042, "ts_ns": 1762960000123000000,
  "data": { … } }
{ "v": 1, "topic": "positions", "kind": "delta", "seq": 1043, "ts_ns": …, "data": { "upsert": [ … ], "remove": [ … ] } }
```

- Each topic has its own gap-free `seq`. A gap makes the UI send `resync` for that topic.
- P&L-bearing topics are coalesced to at most 10 deltas per second (REQ-API-005).
- A `heartbeat` message is sent every 2 s; the UI marks the engine link stale after 5 s and
  shows the banner of REQ-UI-007.

| Topic | Key | Snapshot | Delta |
|---|---|---|---|
| `system` | — | engine status, platform mode, readiness | status changes |
| `mode` | — | environment, dry run per env, kill switch | changes |
| `safety` | — | safety state, each block with scope and reason, the HALT cause | state change, block added or cleared |
| `venues` | — | each venue's state and accounts | state changes, the stage a connect attempt reached |
| `quotes` | `{symbol}` | underlying quote with age and quality | each quote |
| `chain` | `{symbol}:{expiry}` | full chain with Greeks | changed strikes |
| `bars` | `{contract}:{tf}` | last N bars | new or replaced bar |
| `orders` | — | working and recent single-leg orders | upserts |
| `positions` | — | single-leg positions with P&L and protection | upserts, removals |
| `spreads` | — | open spreads with legs, combo orders and exit levels | upserts, removals |
| `protection` | — | per ExposureKey required, working, state | changes |
| `trades` | — | open and today's single-leg trades | state changes |
| `receipts` | — | today's single-leg receipts | new revision |
| `spread_receipts` | — | today's spread receipts | new revision |
| `events` | — | last 150 journal events for the Dashboard feed | new event |
| `decisions` | — | last 200 decisions | new decision |
| `scanners` | — | scanners and OSS status | status, signal |
| `studio` | — | definitions with state, version and live approval | created, draft saved, renamed, applied, paused, resumed, archived, restored, approval granted or withdrawn, refused |
| `wealth` | — | active plan state | postings |
| `alerts` | — | unacknowledged in-app alerts | new, acked |
| `health` | — | readiness strip, invariants, feed ages, recorder state, Doctor summary | changes |
| `latency` | — | histogram summaries | every 5 s |
| `config` | — | the latest version, and every waiting field with its value in force and its value waiting | applied, rejected, a waiting value took effect |
| `research` | — | runs in progress | progress, finished, failed |
| `player` | — | loaded session, position, playing or paused | each change |

A connect attempt reports the stage it reached (reach, authenticate, entitlements, accounts
found) and the exact reason for a failure on the `venues` topic (REQ-UI-041).

Single-leg topics never carry a spread or a spread leg, and the spread topics never carry a single-leg trade (REQ-UI-009, REQ-SPR-008).

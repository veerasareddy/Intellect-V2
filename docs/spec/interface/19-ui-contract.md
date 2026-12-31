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
- **Check commands.** `orders.preflight`, `spreads.preflight`, `studio.preview` and `config.validate`
  change nothing but the token or the draft that is held. Their accepted answer carries the result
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
  (`owner.create` on first run, `session.login`, `owner.recover`, `system.status`, `system.version`, and
  the LEAVE of `player.control` while a session is played, 33 §5).
  Every other operation is refused with `NOT_LOGGED_IN`.
- **Re-authentication.** A command marked re-authenticated carries
  `"reauth": {"password": …, "totp": …}` and is checked afresh, whatever the session's age.
  The one list of these commands is 21 §5.

Refusal envelope:

```json
{ "reason_code": "VOG_INSUFFICIENT_DATA",
  "message": "This strike has only 142 of the 200 price bars that the last check before an entry needs, so it is not traded. This is the rule working. Nothing to do: the next signal is checked again",
  "evidence": { "bars": 142, "required": 200, "contract": "SPXW:SPX:20261112:5900:C",
                "cause": "only 142 of the 200 price bars that the last check before an entry needs",
                "next_step": "This is the rule working. Nothing to do: the next signal is checked again" } }
```

Every refusal uses this envelope; there is no second error channel. A start that ended without an engine (25 §7) gives no refusal: the shell
rejects every call with `{"start_failed": reason}`, and the page shows the reason. Every other rejection of a call is a
plain text (ADR-0056). A refusal that is not a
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
| `COMMAND owner.set_totp` | api (session) | Enable or disable TOTP after re-authentication, from M2 (ADR-0045) | T-API-004 |
| `COMMAND owner.set_password` | api (session) | Change the owner password after re-authentication (REQ-SEC-001) | T-API-175 |
| `COMMAND owner.recover` | api (session) | Set a new password with the recovery code (REQ-SEC-001) | T-API-176 |
| `COMMAND owner.new_recovery_code` | api (session) | Offer a new recovery code after re-authentication (REQ-SEC-001) | T-API-177 |
| `COMMAND owner.confirm_recovery_code` | api (session) | Put the offered recovery code in force (REQ-SEC-001) | T-API-180 |
| `COMMAND owner.finish_setup` | api (session) | Record that the owner has left the set-up list (REQ-REL-005) | T-API-178 |
| `QUERY system.status` | engine | Return the status summary of the engine, the owner state, the loaded session, the sessions of today and the number of alerts that wait (§4) | T-API-005 |
| `QUERY system.version` | engine | Return build and contract version | T-API-006 |
| `COMMAND system.restart` | ModeController | Run the planned stop, then start the whole app again (§4) | T-API-007 |
| `COMMAND system.shutdown` | ModeController | Run the planned stop (§4) | T-API-008 |
| `COMMAND system.answer_stop` | ModeController | Answer the question that a planned stop asks (§4) | T-API-169 |
| `QUERY mode.get` | ModeController | Return environment, kill switch, Dry Run and manual route per environment | T-API-009 |
| `COMMAND mode.set_environment` | ModeController | Switch paper or live | T-API-010 |
| `COMMAND mode.set_dry_run` | ModeController | Set Dry Run for one environment | T-API-011 |
| `COMMAND mode.set_kill_switch` | ModeController | Engage or release the kill switch | T-API-012 |
| `COMMAND mode.go_live` | ModeController | Leave the start-safe state of the live environment after re-authentication (REQ-DRY-010) | T-API-120 |
| `QUERY safety.state` | ModeController | Return the safety state with the scope and reason of every block (REQ-SAF-001) | T-API-121 |
| `COMMAND safety.resume` | ModeController | Resume from HALTED after re-authentication (REQ-SAF-002) | T-API-122 |
| `QUERY venues.list` | venue registry | List brokers with connection state, with the simulator while a session is loaded (ADR-0060) | T-API-013 |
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
| `COMMAND positions.limit_exit` | AccountAuthority | Exit one position, its whole open quantity, with one limit order of the owner's own (§4) | T-API-038 |
| `COMMAND positions.flatten` | AccountAuthority | Exit one position at market via the ladder | T-API-039 |
| `COMMAND positions.flatten_all` | AccountAuthority | Exit every position | T-API-040 |
| `COMMAND positions.set_policy` | AccountAuthority | Set the management policy of one position | T-API-041 |
| `COMMAND positions.assign_execution` | AccountAuthority | Say which trade a sale at the broker belongs to (§4) | T-API-168 |
| `QUERY trades.list` | api (read model) | Return the filtered single-leg trade list | T-API-042 |
| `QUERY trades.get` | api (read model) | Return one trade | T-API-043 |
| `QUERY trades.timeline` | api (read model) | Return one trade's journal events in order | T-API-044 |
| `QUERY trades.study` | api (read model) | Return one closed single-leg trade's study (REQ-UI-054) | T-API-115 |
| `QUERY receipts.get` | api (read model) | Return one receipt with every revision | T-API-045 |
| `QUERY portfolio.summary` | api (read model) | Return per-broker balances with today's P&L | T-API-046 |
| `QUERY portfolio.growth` | api (read model) | Return the trade-results curve: per account, the running final result of its closed trades (§4) | T-API-047 |
| `QUERY wealth.plans` | api (read model) | Return plans with current state | T-API-048 |
| `QUERY wealth.ladder` | api (read model) | Return one plan's weekly ladder | T-API-049 |
| `QUERY wealth.journal` | api (read model) | Return one plan's postings | T-API-050 |
| `QUERY wealth.projection` | WealthTracker | Return the projection from the owner's closed trades with its sample size (REQ-WM-016) | T-API-128 |
| `COMMAND wealth.set_active_plan` | AccountAuthority | Select the active plan | T-API-051 |
| `COMMAND wealth.withdraw` | AccountAuthority | Record a withdrawal | T-API-052 |
| `COMMAND wealth.adjust` | AccountAuthority | Record a re-authenticated, audited opening, adjustment, reset or repair of one plan's book (15 §6) | T-API-053 |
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
| `QUERY studio.templates` | ConfigAuthority | List the starter templates that ship with the app (REQ-STU-017) | T-API-179 |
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
| `COMMAND player.control` | replay adapter | Load, play, pause, step or leave one session (REQ-UI-046) | T-API-140 |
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
| `EVENT topic.system` | engine | Publish engine status, platform mode, readiness and the sessions of today | T-API-143 |
| `EVENT topic.mode` | ModeController | Publish environment, kill switch, Dry Run and manual route per environment | T-API-144 |
| `EVENT topic.safety` | ModeController | Publish the safety state with the scope and reason of every block (REQ-UI-058) | T-API-145 |
| `EVENT topic.venues` | venue registry | Publish each venue's state, accounts and connect stage (REQ-UI-041) | T-API-146 |
| `EVENT topic.quotes` | MarketHub | Publish the underlying quote of one instrument with age and quality | T-API-147 |
| `EVENT topic.chain` | MarketHub | Publish the chain of one expiry with Greeks | T-API-148 |
| `EVENT topic.bars` | MarketHub | Publish the bars of one symbol or contract and one time frame | T-API-149 |
| `EVENT topic.orders` | AccountAuthority | Publish working and recent single-leg orders | T-API-150 |
| `EVENT topic.positions` | AccountAuthority | Publish single-leg positions with P&L and protection | T-API-151 |
| `EVENT topic.spreads` | AccountAuthority | Publish open spreads with legs, combo orders and exit levels | T-API-152 |
| `EVENT topic.protection` | AccountAuthority | Publish required and working protection per ExposureKey | T-API-153 |
| `EVENT topic.trades` | AccountAuthority | Publish open and today's single-leg trades, with each later change of an earlier one (ADR-0060) | T-API-154 |
| `EVENT topic.receipts` | AccountAuthority | Publish today's single-leg receipts | T-API-155 |
| `EVENT topic.spread_receipts` | AccountAuthority | Publish today's spread receipts | T-API-156 |
| `EVENT topic.events` | Journal writer | Publish the last 150 journal events for the Dashboard feed | T-API-157 |
| `EVENT topic.decisions` | SignalEngine read model | Publish the last 200 decisions | T-API-158 |
| `EVENT topic.scanners` | SignalEngine read model | Publish scanner and OSS status with each signal | T-API-159 |
| `EVENT topic.studio` | ConfigAuthority | Publish definitions with state, version and live approval | T-API-160 |
| `EVENT topic.wealth` | WealthTracker | Publish the active plan's state in the environment in force with each posting | T-API-161 |
| `EVENT topic.alerts` | notify | Publish the in-app alerts that wait for the owner | T-API-162 |
| `EVENT topic.health` | engine | Publish the readiness strip, invariants, feed ages and Doctor summary | T-API-163 |
| `EVENT topic.latency` | engine | Publish histogram summaries | T-API-164 |
| `EVENT topic.config` | ConfigAuthority | Publish the latest version with every waiting field | T-API-165 |
| `EVENT topic.research` | research | Publish the progress and result of each run | T-API-166 |
| `EVENT topic.player` | replay adapter | Publish the session player's state (REQ-UI-046) | T-API-167 |
| `EVENT topic.risk` | RiskAuthority | Publish the loss counted today beside its limits (30 §4) | T-API-185 |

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
unused. New operations take ids above T-API-168.

`QUERY spreads.state` takes an optional range: `today`, `7d`, `30d`, `all`, or `custom` with `from` and `to` days in the market's own zone. It returns open spreads with legs and result at expiry, working orders, the headline figures (including total today and session seconds left), book risk (most it can make, nearest short strike), the closed spreads in the range with direction, width, risk and per-leg fills in and out, the Spreads account over the range (curve, twelve figures, splits by direction and width) and the recent-form strip (last twenty results; it ignores the range). The engine computes every figure; the page only filters, pages and exports what it received (D-38).

## 3. Reason codes

There is one registry, `core::reason` (05 §5, REQ-A-011), and every refusal returns a
registered code with evidence (REQ-A-018, T-A-018). This table lists the codes a UI operation
can answer with or show. A code of another spec keeps the meaning that spec gives it. The words the
owner reads are the entry's `text`, written by the rule of 05 §5; a page adds none of its own.

| Code | Answered when | Source |
|---|---|---|
| `INVALID_SHAPE` | The body does not match the contract type; `evidence` names the field | REQ-API-008 |
| `NOT_LOGGED_IN` | The app is locked and the operation needs the owner session | REQ-SEC-001 |
| `SIGN_IN_REFUSED` | A sign-in or a recovery came with a wrong password, TOTP code or recovery code; the answer never says which | REQ-SEC-001, 21 §5 |
| `SIGN_IN_WAIT` | A password or a code came while the wait after five wrong entries runs; `evidence` gives the seconds left | REQ-UI-010, 21 §5 |
| `OWNER_EXISTS` | `owner.create` when the install has an owner | REQ-G-002, 21 §5 |
| `PASSWORD_NOT_ACCEPTED` | A new password is too short, too long, or typed differently the second time | REQ-SEC-001, 21 §5 |
| `SECRET_STORE_UNAVAILABLE` | The computer's secret store is locked, missing, refuses or does not answer (ADR-0056) | REQ-SEC-003, 21 §2 |
| `OWNER_SECRET_MISSING` | The journal holds an owner and the store answers that it has no item for this install | REQ-SEC-001, 21 §5 |
| `NOT_SIMULATOR_MODE` | The session player is asked to play, pause, step or leave with no session loaded | REQ-UI-046 |
| `SESSION_LOADED` | A command that changes what the owner keeps, or the LOAD of another session, is asked while a session is played (§4) | REQ-UI-046, 33 §5 |
| `REPLAY_NOT_FLAT` | A session is loaded while a linked account is not flat (18 §Activation) | REQ-UI-046, 33 §5 |
| `SESSION_NOT_LOADED` | Shown in `not_loaded` of the topic `player` (§4), never as a refusal: the owner's data could not be copied or read, needs a migration first, the folder of the run could not be made, or any other cause that keeps the run from beginning (ADR-0056) | REQ-UI-046, 33 §5 |
| `ENGINE_STOPPED` | The engine ended before it answered; whether the command took effect is not known | REQ-A-018 |
| `CONFIG_NOT_READABLE` | The stored configuration could not be read | REQ-CFG-003 |
| `NO_EQUITY` | An entry is asked, automated or manual, and neither an account is linked in the environment in force nor a session played | REQ-RSK-002, 30 §3 |
| `UNKNOWN_ID` | The id named by the operation does not exist | REQ-A-018 |
| `REAUTH_REQUIRED` | A re-authenticated command came without valid `reauth` | REQ-DRY-010, REQ-SAF-002, REQ-RSH-006, 21 §5 |
| `PLATFORM_NOT_READY` | The owner component has not finished its boot gate | 16 §7 |
| `CONFIRMATION_REQUIRED` | Live Dry Run is turned off, or the kill switch is released, without `confirm` | REQ-DRY-002, REQ-UI-003 |
| `STOP_NEEDS_CONFIRMATION` | A quit or a restart that needs a confirmation comes without a token that still holds; `evidence` carries the list and its token | REQ-API-007, REQ-REL-004 |
| `PLATFORM_STOPPING` | An entry, a Resume, a Go Live or an early answer to the stop's question is asked while the planned stop runs | 16 §7, 08 §Platform mode |
| `DISK_SPACE_LOW` | An entry is asked while the free disk space is at or below the critical limit of `disk_free_mb`, or while it is not measured (ADR-0058) | 16 §7, 20, 25 §9 |
| `UNATTENDED_REQUIREMENTS_UNMET` | An entry is asked in the mode UNATTENDED_ALWAYS_ON while the computer runs on battery, while Intellect cannot tell whether it does, or while it cannot keep the computer awake (ADR-0058) | 16 §7, 25 §10 |
| `INSTANCE_LOCK_LOST` | An entry is asked after the lock file was deleted or replaced while the app runs (ADR-0056) | REQ-REL-016, 16 §7, 21 §3 |
| `SETTING_TAKES_EFFECT` | An entry is judged in the moment in which a changed setting takes effect (ADR-0056) | REQ-CFG-005, 30 §4 |
| `OUT_OF_SCOPE` | A venue, instrument or option class outside the closed sets is named | REQ-G-010 |
| `HALTED_RESUME_REQUIRED` | An entry, Go Live, a config apply, a wealth command, an approval, the release of the kill switch, a Studio apply or resume (ADR-0057) or the LOAD of a session is asked while the safety state is HALTED, `owner.create` or `owner.finish_setup` (ADR-0057) is asked while the journal cannot commit (21 §5) or its record could not be confirmed, or the record of an accepted command of the list in 10 §2 could not be confirmed as stored (§4): a config apply, rollback or import, a Studio apply or resume, a strategy approval, a Go Live, Dry Run off, a change of environment or manual route, a kill-switch release, a wealth command | REQ-SAF-002, 16 §7 |
| `KILL_SWITCH` | An entry is asked while the kill switch is engaged | 16 §4 |
| `MANUAL_ROUTE_UNCONFIRMED` | The first live manual order after install or a route change | REQ-DRY-009 |
| `SWITCH_CONFLICT` | An instrument switch meets open exposure and is not confirmed | REQ-MD-012 |
| `PREFLIGHT_TOKEN_INVALID` | A preflight token is used twice, has expired, or a bound field changed | REQ-API-006 |
| `INTENT_TERMS_CHANGED` | An ApprovedIntent differs from its TradeProposal, or a change would give a working automated entry more quantity or a higher limit, each by itself; the order stays as it is | REQ-RSK-001, 30 §5 |
| `SIZE_BELOW_ONE_CONTRACT` | Sizing rounds down to less than one contract, or the free capital of the lane's wealth plan is less than one contract needs; the Decision ends as NO_TRADE and names both quantities and which one decided | REQ-RSK-003, 30 §3a |
| `PLAN_CAPITAL_UNKNOWN` | The stage capital of an automated entry's wealth plan is unknown in its environment, or a live automated entry has no connected plan; the Decision ends as NO_TRADE. Go Live is refused with it while such a block stands | REQ-WM-015, 30 §3a, 16 §7 |
| `TRADES_NOT_FINAL` | The book of a wealth plan would be opened or reset while a trade that names the plan in that environment is unfinished (15 §6); `evidence` names the trades | REQ-WM-003, 15 §6 |
| `WEALTH_COMMAND_REFUSED` | A command that posts comes before the opening of the plan's book, a book is opened a second time, or a REPAIR comes without a drift; `evidence` names the cause | REQ-WM-007, 15 §6 |
| `RISK_BUDGET_EXCEEDED` | `qty × loss_per_unit` is above the risk budget | REQ-RSK-004 |
| `POSITION_COST_EXCEEDED` | The position cost is above `risk.max_position_cost_pct` of risk capital | REQ-RSK-004 |
| `INSUFFICIENT_BUYING_POWER` | The broker's buying power after committed reservations does not cover the order | REQ-RSK-004 |
| `RISK_COMMITTED_OVER_CAPITAL` | An entry is asked while the committed risk of an account is above its risk capital | 16 §7, 30 §4 |
| `BROKER_SUMMARY_STALE` | The broker summary is older than its venue's limit, `venue.{venue}.account_summary_max_age_s`, or the venue has corrected an execution of the account since that summary (ADR-0057) | REQ-RSK-005, 30 §3 |
| `RISK_DAILY_LOSS`, `RISK_MAX_POSITIONS`, `RISK_ORDER_RATE`, `RISK_FAT_FINGER` | A risk rail refuses a new entry | REQ-SIG-012, 30 §4 |
| `STRATEGY_TRADES_FULL` | An automated entry is asked while its strategy has as many open trades as its `max_concurrent` allows, or more (ADR-0056) | REQ-SIG-004, 30 §4 |
| `STRATEGY_NOT_LIVE_APPROVED` | A strategy version without a live approval would send a live entry | REQ-RSH-006 |
| `STRATEGY_NOT_ACTIVE`, `SCANNER_NOT_ACTIVE` | A proposal names a version that is not ACTIVE in the plan in force | REQ-STU-007 |
| `PROPOSAL_TOO_OLD` | Shown on a Decision: its proposal waited longer than `risk.intent_ttl_ms` before it was judged (ADR-0057) | 12 §5 |
| `QUOTE_NOT_QUALIFIED` | The exact contract's quote is not execution-qualified | REQ-MD-015 |
| `FEED_STALE` | The feed of the instrument or its underlying is STALE or DOWN | REQ-MD-002 |
| `GREEKS_STALE` | The Greeks of a strike are older than `md.greeks_max_age_ms`, or have neither a source time nor a receive time; shown on a Decision and on a scanner's strike row | REQ-MD-014, 12 §2, §4 |
| `NO_SERIES_TODAY` | No series of the instrument expires on its current session date; the Decision ends as NO_TRADE | REQ-SIG-005, 12 §4 |
| `VENUE_REJECTED` | The venue rejected an order and the adapter maps its code to no other reason; the venue's own text is shown beside it (§4) | REQ-A-018, 10 §3 |
| `HISTORY_NOT_READY` | Option history is below the readiness gate | REQ-MD-022 |
| `VENUE_NOT_READY` | The venue is not READY; or paper Dry Run is turned off, or the paper manual route is set to ACCOUNT, and no paper account is READY (16 §4a) | REQ-PRT-014, REQ-REL-005 |
| `ORDER_UNKNOWN`, `EXPOSURE_RECONCILING`, `SELL_OVERLAP` | New exposure is blocked on that ExposureKey | REQ-SAF-003 |
| `SELL_WOULD_EXCEED_LONG` | A sell would exceed the attributable long. Also shown as the cause of an exit that has no room | REQ-PRT-015, 13 §1 |
| `SESSION_CLOSED` | An exit of the owner's own is asked outside the contract's session; also shown on a Decision whose session has ended (12 §5), on an entry refused before dispatch (08 T-FSM-233), and as the state of a protective sell that waits for the session | 13 §5c, 08 T-FSM-267 |
| `TRADE_WINDOW_CLOSED` | An entry is asked for a position that the open liquidation window would sell at once; also shown on a Decision | 13 §5d, 12 §5 |
| `ORDER_OF_RUNNING_EXIT` | `orders.modify` names an order of the stop ladder | 13 §5c |
| `MARKET_SELL_REFUSED_LIVE_SELL`, `NO_DURABLE_RECORD`, `ACCOUNT_SUBMIT_HOLD` | Shown as the cause of an exit that is HELD, or of a protective sell that waits (`exit.waits_for`, §4) | 13 §5, 05 §1a |
| `OPPOSING_ALLOCATION_ON_CONTRACT` | An order would create allocations of opposite sign on one contract | REQ-A-025 |
| `PROTECTION_STATE_UNKNOWN` | Protection state is unknown, so nothing is placed | REQ-PRT-005 |
| `COMBO_UNSUPPORTED` | The venue cannot send the spread as a native combo | REQ-SPR-003 |
| `INVALID_SPREAD_CLOSE_PRICE` | A spread close price is outside 0 … width plus tolerance | REQ-SPR-005 |
| `LEG_EXPOSURE` | Spread entries are blocked on the account after a leg divergence | REQ-SPR-007 |
| `CONFIG_VALIDATION_FAILED` | A config or Studio draft fails validation. A settings draft that carries `mode.environment` or a `mode.dry_run.*` field fails it (§4) | REQ-CFG-003, REQ-A-005 |
| `JOURNAL_BUSY` | An apply, a rollback or an import of settings, or a command that lets new entries start, such as the release of the kill switch or Dry Run off (ADR-0057), is not saved, because the journal writer took no more records at that moment. Nothing was changed, and the owner can try again (ADR-0055) | REQ-CFG-003, REQ-A-013 |
| `RULE_UNSUPPORTED`, `RULE_PARAMETER_INVALID` | A definition uses a primitive or a value the catalogue does not allow | REQ-STU-003, REQ-STU-006 |
| `PREVIEW_REQUIRED` | Apply names a draft that changed since its preview, or that no Preview has replayed | REQ-STU-006 |
| `NO_SESSION_TO_REPLAY` | Preview of a draft while no stored session holds every instrument it reads | REQ-STU-006, 12 §9.5 |
| `SLOT_CAPACITY_EXCEEDED` | The plan would need more market-data subscriptions than the provider's certified capacity | REQ-STU-014 |
| `DEFINITION_REFERENCED` | Archive of a scanner that an ACTIVE or PAUSED strategy uses | REQ-STU-008 |
| `BUNDLE_NOT_READABLE` | The file of a config import cannot be read, or its checksum does not match | REQ-CFG-007 |
| `DEFINITION_ARCHIVED` | A lifecycle command other than restore names an archived definition; a rollback or import would restore a strategy version that names an archived scanner | REQ-STU-010 |
| `NO_DRAFT`, `NEVER_APPLIED` | Discard of a draft that does not wait, or with no applied version to return to | REQ-STU-006 |
| `DRAFT_WAITS` | Shown in `strategies` of the check and of the outcome of a rollback or an import: a scanner or a strategy stays out, because a draft of it waits and would be lost (ADR-0057) | REQ-STU-010, 12 §9.7 |
| `ALERT_CHANGED` | An acknowledgement names an earlier text of the alert than the one that stands now. The alert goes on waiting, and the page shows the new text (ADR-0058) | REQ-UI-061, 17 §1a |

## 4. Key payloads

### Owner, sign-in and status (ADR-0045)

The rules are in 21 §5. A password, a code or a TOTP secret in a command or an answer is never journaled
and never logged. The answer to a resend therefore says that the command was accepted, without the code or
secret the first answer carried. A code that was not seen was not confirmed either, so the next sign-in
offers another.

| Command | Body | Accepted answer |
|---|---|---|
| `owner.create` | `{"password", "password_again"}` | `{"recovery_code"}`; it opens the session |
| `session.login` | `{"password", "totp"?}` | `{"recovery_code"?}`, with a code while one is due (21 §5) and no session is played. `totp` is sent when `system.status` says `"totp": true` |
| `owner.set_password` | `{"password", "password_again"}`, re-authenticated | `{}` |
| `owner.recover` | `{"recovery_code", "password", "password_again"}` | `{}`; it opens no session, and the next sign-in offers the next code |
| `owner.new_recovery_code` | `{}`, re-authenticated | `{"recovery_code"}` |
| `owner.confirm_recovery_code` | `{"recovery_code"}`, sent back by the page, not typed | `{}`; from now on this code counts, and no other. A code that is not the one offered last is refused with `INVALID_SHAPE` |
| `owner.set_totp` | `{"enabled": true}`, then `{"enabled": true, "code"}`; or `{"enabled": false}`. Each re-authenticated | To the first: `{"secret"}`, held in memory only, and nothing is switched yet. Else `{}` |
| `owner.finish_setup` | `{"show_again": true}` or `false` (25 §2) | `{}` |

`QUERY system.status` adds these six fields to the engine status, platform mode and readiness. They are
the only ones about the owner, the brokers and the market that a locked app is given:

```json
{ "data_state": "CHECKING" | "UPDATING" | "READY",
  "owner": { "state": "NONE" | "PRESENT" | "SECRET_MISSING", "totp": false, "earlier_install": false,
             "setup_due": true },
  "stops": { "running": true, "not_connected": ["ibkr"], "not_watched": false },
  "alerts_waiting": 2,
  "session": { "session": "sample-day", "kind": "RECORDED" | "SYNTHETIC" },
  "sessions": { "now": "2026-11-27T13:05:00-05:00", "instruments": [
    { "id": "SPX", "state": "CLOSED", "reason": "EARLY_CLOSE",
      "open": "2026-11-27T09:30:00-05:00", "close": "2026-11-27T13:00:00-05:00",
      "next_open": "2026-11-30T09:30:00-05:00" } ] } }
```

- `data_state` is answered from the moment the lock is taken. It is `READY` once step 1 of the start has
  ended (04 §6), also when it ended in HALTED. Until then `owner`, `stops`, `alerts_waiting`,
  `session` and `sessions` are absent, and every other operation is refused with `PLATFORM_NOT_READY`. Only `system.version` is
  answered too, because the page asks it first and the answer needs none of the data (ADR-0055). Nobody can be
  signed in yet, so no other command is lost. A Quit asked before then is kept: the window says that it
  follows when the check has ended, and it is then handled like any other. The answer carries `"quit_waits": true` from
  that Quit on, so that the window can say it. The field is absent otherwise, and always once `data_state` is `READY` (ADR-0056).
- `session` is there only while a session is loaded, also in a locked app and before the first sign-in: the session and
  its kind, as `player.sessions` names them. By it the locked page shows the banner and "Leave" (33 §5, point 4).
  Otherwise it is absent (ADR-0056).
- `state` of the owner is `NONE` on a first run and `SECRET_MISSING` when the code of the same meaning (§3)
  would be the answer to a sign-in. `earlier_install` is true when a first run finds the marker of 21 §2.
- `setup_due` says whether the set-up list of 25 §2 is shown after sign-in. It is true while the owner's `state` is
  `PRESENT`, no session is loaded, no `owner.finish_setup` since the owner was created carried `"show_again": false`,
  and none has been accepted since the engine's last start (04 §6); otherwise false. So an `owner.finish_setup` hides
  the list for the rest of that start, and with `"show_again": true` it is shown again at the next. The page follows
  the field and stores nothing about the list (T-API-178, ADR-0063).
- `stops` is what the locked page says about stops (21 §5). `running` is false until the start has
  finished, while the trading core stalls (04 §7a), and while neither the journal nor `emergency.log` takes
  a record. `not_connected` lists the linked and enabled brokers that are not connected. `not_watched` is
  true while a session is played and a broker is linked.
- `sessions` comes from the engine's calendar (11 §1) and is the regular session of each enabled
  instrument. `state` is `OPEN`, `CLOSED` or `UNKNOWN`. `reason` is `OUTSIDE_HOURS`, `WEEKEND`, `HOLIDAY` or
  `EARLY_CLOSE`; on an open day that closes early it is given from the open on. A day without a session has
  no `open` and no `close`. A date the calendar does not hold is `UNKNOWN` and shown as "—".
- `now` is the engine's time. While a session is played it is the virtual clock, and so are the sessions.
- The `system` topic keeps the sessions current. The locked page has no topic, so it asks again every 5
  seconds while it is shown. No page works a session out from the computer's clock.

### Preflight and place order

`COMMAND orders.preflight`

```json
{ "account": "ibkr:paper:DU1234567", "contract": "SPXW:SPX:20261112:5900:C",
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
  "summary": { "cost": { "amount": "4000.00", "currency": "USD" }, "target_px": "5.00" } }
```

Preflight runs the RiskAuthority's rails for the owner's quantity and shows each as one check;
the quantity is checked, never resized (REQ-RSK-007, 30 §6).

`COMMAND orders.place` with `{ …same fields…, "preflight_token": "pf_01JD…" }` or
`"quick": true` → accepted `{ "command_id": "01JD…", "trade_id": "01JD…", "order_id": "01JD…" }`.
A token is single-use, expires after `manual.preflight_token_ttl_s` (10 s), and is bound to
venue, account, environment, contract, side, quantity, type, limit, the quote snapshot it was
checked against, the config version and the values in force, and the mode version (REQ-API-006); any
mismatch is refused with `PREFLIGHT_TOKEN_INVALID` and the field that changed.

**The config version and the values in force (ADR-0046).** Every newly applied version voids every token,
also one that holds only fields of the class `RESTART`. So does a waiting value that takes effect
(`ConfigFieldsActivated`, 18 §Activation), whatever field it is. The refusal names the configuration as
what changed, and the owner runs preflight again. Tokens are held in memory only, so none survives a
restart.

**Dispatch-time re-check (REQ-API-009, review H04).** A token proves the owner saw the checks;
it is not permission to skip them. Immediately before dispatch, the AccountAuthority re-checks
every operational gate against current state: quote qualification (REQ-MD-015), the price band
against the current quote, venue capability and readiness, mode, management policy, plan
version, and an unexpired ApprovedIntent whose reservation is held. Sizing and the risk rails
are judged once, by the RiskAuthority, when it issues the ApprovedIntent (30); a change that adds
exposure is judged again (30 §5). The AccountAuthority never changes an order's terms (REQ-RSK-006). A
failure refuses the order with its reason code; nothing is sent. `quick: true` skips only the token and
the UI confirmation; it never skips a gate.

`COMMAND orders.owner_resolution`
`{ "kind": "ACKNOWLEDGE_RISK" | "OFF_PLATFORM_RESOLVED", "reauth": {…}, "ack_text": "…",
"broker_reference": "…", "note": "…" }` is accepted only for an order in UNKNOWN (or
UNKNOWN_OWNER_ACKNOWLEDGED for the second kind) after a fresh password (and TOTP) check.
`ack_text` must repeat the worst-case exposure the engine shows. That is the amount reserved for the order,
so it is 0 when nothing is reserved for it, as for a sell that closes (ADR-0053). Neither kind releases a
reservation: ACKNOWLEDGE_RISK keeps everything; OFF_PLATFORM_RESOLVED ends the order and starts a
LATE_FILL_WATCH that keeps quarantine and worst-case risk until the venue reports the order itself
terminal, or the contract has expired with a matching post-expiry position; fill history alone never
ends it
(08 §Order T-FSM-160 … 162, REQ-A-026). When the venue later shows the order still working, the
resolution is void and the order counts again as itself (T-FSM-255). A resolution never lets a held
exit go on by itself: the order can still fill while its watch lasts (T-FSM-282), and the confirmation
text says so.

### The wealth plan (ADR-0042)

- **On a ticket.** `orders.preflight`, `orders.place` and the two spread commands name the trade's
  wealth plan: a plan id, or null for none. The ticket starts with the active plan (15 §4). The
  preflight answers with the free capital of that plan in the account's environment, or with the cause
  when it is unknown. It is information beside the checks and not one of them: it has no PASS and no
  FAIL, and `can_submit` and the quantity never depend on it (30 §6). When the plan's book is not opened
  there, the answer says that the result will not count (15 §2). The engine keeps the plan with the
  token: a place command that names another plan is refused with `PREFLIGHT_TOKEN_INVALID`.
- **A Decision** carries the values of the plan step (12 §4, ConfigReceipt).
- **The state of a plan** (`QUERY wealth.plans`, topic `wealth`) is given per plan and environment:
  journey state, book capital, week in use, milestone, stage capital, what of it is in use and what is
  free, or the cause of an unknown stage. The engine computes every figure, and the page labels the
  last three as upper bounds under the risk settings (REQ-UI-033).
- **A command that posts** (`wealth.withdraw`, `wealth.adjust`) names the plan and the account the money
  belongs to. `wealth.adjust` carries `reauth` for every kind (21 §5). The amount of a withdrawal is above
  zero. For a RESET the command carries the new book capital, and for a REPAIR no amount: the engine
  computes both postings (15 §6). When the record of such a command could not be confirmed as stored, its
  outcome is that of an apply ("Config apply"): REJECTED with `HALTED_RESUME_REQUIRED`, "not confirmed". The
  book shows the posting once the owner's Resume or the next start has found it stored, and only then.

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
  "blocks": [ { "scope": "INSTRUMENT", "key": "SPX", "reason_code": "FEED_STALE", "message": "…" } ],
  "halt": null }
```

In HALTED, `halt` is
`{ "cause": "ledger_unbalanced_entries", "since_ts_ns": …, "conditions": [ { "invariant": "ledger_unbalanced_entries", "healthy": false } ] }`.

`COMMAND safety.resume` `{ "reauth": {…} }` is refused with `HALT_CONDITION_UNHEALTHY`, with the
unhealthy conditions in `evidence`, while any HALT condition is unhealthy (REQ-SAF-002). When accepted it is journaled
and the `safety` topic publishes the state that follows.

### Stop, restart and kill switch (ADR-0044)

`COMMAND system.shutdown` and `COMMAND system.restart` take `{}` or `{ "token": "st_01JD…" }`. Quit in each
of its forms (08 §Platform mode) sends `system.shutdown`. While the journal holds no owner nothing can be
open, and Quit stops the app without a question. The journal says so, never the keychain, and a journal
that cannot be read does not say it. Where no engine runs (`ENGINE_STOPPED`, 25 §7, or NOT_UPDATED of 08
§Update by hand) nothing can be asked: Quit ends the process at once, and the page has already said what to
check at the broker. In every other case the engine asks for a confirmation when one of
these holds, and no setting turns it off:

- the moment lies inside the session window of REQ-API-007;
- a position is open or an order can still fill, a simulated one too (REQ-REL-004);
- what is open is not known: the start has not finished, or a venue in scope (18 §Activation, Flat) is
  neither READY nor DEGRADED.

The first call is then refused, and the refusal carries the engine's list:

```json
{ "reason_code": "STOP_NEEDS_CONFIRMATION", "message": "…",
  "evidence": { "token": "st_01JD…", "in_session_window": true, "state_known": true,
    "positions": [ { "position": "ibkr:paper:DU…:SPXW:SPX:20261112:5900:C", "side": "LONG", "qty": "10",
                     "simulated": false, "protection": "AT_BROKER" } ],
    "orders": [ { "order_id": "01JD…", "account": "ibkr:paper:DU…", "contract": "SPXW:SPX:20261112:5950:C",
                  "side": "BUY", "open_qty": "5", "simulated": false, "state": "ACKED", "at_stop": "CANCELLED" } ],
    "venues_not_ready": [], "halt": null, "fees_not_final": 0 } }
```

- `protection` says what is left when the app has ended: `AT_BROKER` (an order for the whole quantity
  rests there; every stop ends with the app), `WITH_ENGINE` (simulated, so everything ends with the app),
  `EXIT_RUNS` (the stop waits for this exit or this running buyback, whose orders are not listed again),
  `LEG_EXPOSED` (a short leg is uncovered; it waits for you), `AWAITS_SETTLEMENT` (it only waits for
  settlement and needs no order) or `NONE` (nothing covers the whole quantity: unprotected).
- An order for a combination carries its legs, each with contract and side, in place of the two fields.
- `at_stop` is `CANCELLED` for an entry order, `STAYS` for an order that reduces risk and rests at the
  broker, `ENDS` for a simulated one, and `MAY_FILL` for one that is UNKNOWN or in its late-fill watch.
- `fees_not_final` counts receipts and is information; it asks for no confirmation by itself.
- **The token** is good for one use, and the second call carries it with a new idempotency key. The list
  holds no price, so a price never voids it. The call is refused with the new list when a position or an
  order is new, a quantity is larger, a `protection` became anything but `AT_BROKER` or
  `AWAITS_SETTLEMENT`, an `at_stop` became `MAY_FILL`, a venue is newly not ready, or a halt is new. A list
  that only became shorter needs no new confirmation.

**When the owner is asked** (08 T-FSM-319). From the acceptance on, the `system` topic carries the stop: when
it began, whether it ends in a quit or a restart, and whether the owner is asked. Once the owner is asked it
also carries the list above, reduced to what is unfinished, and its token; an empty list says that
everything has finished, and the window says so. `COMMAND system.answer_stop` takes
`{ "answer": "QUIT_ANYWAY", "token": "st_01JD…" }` or `{ "answer": "KEEP_RUNNING" }`. The rule of the token
holds for the first, which is refused with `STOP_NEEDS_CONFIRMATION`. Before the owner is asked either
answer is refused with `PLATFORM_STOPPING`, and with `UNKNOWN_ID` when no stop runs. Like every command it
needs the owner's session.

**Kill switch.** `COMMAND mode.set_kill_switch` `{ "engaged": true }` acts at once.
`{ "engaged": false, "confirm": true }` releases it; without `confirm` the release is refused with
`CONFIRMATION_REQUIRED`, whose evidence says what starts again (16 §4).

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
(REQ-MD-022, REQ-UI-053). It also names each contract whose mark did not change for more than ten minutes today,
with the beginning and the end of each such stretch (ADR-0052). That is no gap (11 §4a) and counts against no readiness.

A decision and a signal-tape row carry `instrument` and `contract_id`, read by the engine from the contract identity (05 §3), so a screen filters and links by them and never parses a contract's text.

### Orders, trades and the trade-results curve (ADR-0040)

**A rejected order.** An order carries `reject`, null when the venue did not reject it, wherever
an order is shown: the `orders` and `spreads` topics, `QUERY trades.timeline` and
`QUERY orders.trace`.

```json
{ "reject": { "reason_code": "VENUE_REJECTED", "message": "ibkr did not accept the order (code 201). Read …",
              "venue_text": "The broker's own words, unchanged" } }
```

`message` is the text of the reason code's registry entry with its evidence filled in (05 §5).
`venue_text` is null when the venue sent none. It is plain text: the UI shows it as text beside
the reason, never as markup, and reads nothing from it.

**The origin of an order (ADR-0060).** Every single-leg order that the engine serves carries `origin`, that of its trade:
`STRATEGY`, `MANUAL` or `EXTERNAL`, as a position and a trade do. A page reads from it whether a working entry is automated, which
16 §7 never lets grow; the engine refuses such a change by itself too.

**VIX at entry.** A trade carries `vix_at_entry`, a decimal string, or null when the VIX had no
live value at the entry decision (10 §3).

**The lists of signals and Decisions (ADR-0057).** `QUERY decisions.list` takes `before`, the last Decision that the page holds, as `trades.list` does with
its trades, and a list that was cut says so. Only a signal with a Decision stands in `signals.tape`. A signal that no strategy listens to leaves no record
today. So for a scanner without a listener `signals_today` and its first and last signal are absent, and the page shows "—", never zero.

**How the served trade and its lists are read (ADR-0058).**
- **A page that shows past trades** follows the topic `trades` (ADR-0060). It is the one topic that tells of a change of a trade of an
  earlier day, such as a corrected receipt; the topic `receipts` carries today's receipts only.
- **A list that was cut** says so with `more`, in `trades.list`, `decisions.list` and `signals.tape`. When it is false there is no further page to ask for. In the topic
  `trades` it is always false.
- **The ConfigReceipt of a trade** is `config_receipt` in `QUERY trades.timeline`, with the adjustments that came after the Decision; null for a trade that
  the engine did not decide. It is not in `decisions.get`: a late fill can open a second trade on one Decision, and each trade has its own adjustments.
- **Configured, observed, executed.** "Configured" is the ConfigReceipt, "observed" the gates of `decisions.get`, and "executed" the trade itself.
- **The trigger** of a scanner, on the board, in the study of a trade and on a row of the tape (`trigger`), is its condition tree in the labels of the catalogue,
  without parameters and time frames. It is that of the scanner version which the row names. Parts are joined with "and", "or" and brackets, and a
  "not" over several parts says that none of them is true (12 §10). The study has null when no scanner started the trade.
- **The currency.** `trades.study`, each row of `trades.list` and of the open trades, and each row of the tape carry `currency`, that of their prices. The study also
  carries `time_zone`, that of the times of the trade and its fills. A bar keeps the offset of its instrument.
- **From a fill to its protection:** the two figures of Analytics (28) are `execution.fill_to_protection` of `stats.single`, worked out from `orders.acked_ts` (10 §3). No
  further field is needed. It is null while no trade has both times.
- **The price of the instrument at a fill** (`instrument_px` of the study) is null when the record of the fill does not hold it (10 §3).
- **The book of automated entries** is `automated_book` in `QUERY mode.get`: `LIVE`, `PAPER` or `DRY`. The engine always knows it, so it is never null. Whether an entry
  may go is not said there but by the safety state. A page takes the book from it and not from the environment, because a played day runs in the paper environment and
  its trades are in the book DRY.
- **The connection of a broker** in the list of events: the record `VenueStateChanged` shows `sign_in_refused` beside `venue` and `state` when the broker refused the
  sign-in.

`trigger` and `currency` on a row of the tape, `currency` on a trade row, and `sign_in_refused` are not built yet.

**The trade-results curve.** `QUERY portfolio.growth` takes no parameter and returns one curve per
account:

```json
{ "curves": [ { "account": "ibkr:paper:DU…", "currency": "USD",
                "points": [ { "trade_id": "…", "closed_ts_ns": 1794508200000000000,
                              "closed": "2026-11-12T13:30:00-05:00", "total": "128.40" } ] } ] }
```

Each point is one trade that is CLOSED_FINAL, in the order they closed, then by `trade_id`, and `total` is the sum of
the net results, fees included, of that trade and every earlier one, each at its current receipt
revision. The first point is the first closed trade the journal holds; the curve shows nothing
from before it. Trades of the DRY book are not in it (REQ-DRY-004). It is **not** the account's
value: deposits and withdrawals are not in it, and the broker's own figure is the latest summary in
`QUERY portfolio.summary` (10 §3). An account with no closed trade has no point.

### An exit that has not closed (ADR-0041)

A position carries `exit`, null when no exit was decided, wherever a position is shown. The engine
fills every field; the UI words them and decides nothing.

| Field | Meaning |
|---|---|
| `step` | The state of the stop ladder (08): `CLEARING`, `RUNG0` … `RUNG3`, `MKT`, `ROUND_PAUSE`, `HELD`, `OWNER_ORDER` or `ENDED`. `RUNG3` stands for the third reprice and every later one (ADR-0056) |
| `reason` | Why the exit was decided: a reason of 13 §2 |
| `round` | The number of the round, from 1 |
| `waits_for` | Null, or what the exit waits for: the reason code of the cause of 13 §5, the order it names, and whether only the owner can end that order at the broker. `position_unconfirmed` is true while the exit waits because the broker has not named the position since a start or a reconnect (ADR-0056) |
| `next_try_ts_ns` | Null, or the time of the next round |
| `stop_stands` | True when the owner's own order rests over a stop exit that stood before it (13 §5c) |

The protection state of a position is a state of 08 §Protection. `SLOW_RETRY` and `CANNOT_PLACE` carry
the rejection as an order does (`reject`, above), its class (`TEMPORARY`, `PERMANENT` or
`UNCLASSIFIED`; or, when no broker rejected the sell, `KEPT_BACK`, Intellect itself did not send it, or `ENDED_BY_VENUE`, the broker cancelled it or let it
expire, ADR-0058) and, for `SLOW_RETRY`, the time of the next try. That time is null while `protection.slow_retry_s` has no value
(18): no time is known then, the page shows "—", and nothing says that a try will come (ADR-0057). `hard_stop_armed` says whether a
hard stop still protects the position.

**What a hand-back would sell (ADR-0058).** Each position of `positions.list` and of the topic `positions` carries `hand_back`, for the words before the owner gives it back to the engine (13 §5c, point 12):

- `{ "due": "MAX_HOLD" }`: this rule would sell it at once. The value is a reason of 13 §2. The page names the rule before the owner confirms.
- `{ "due": null }`: no rule would sell it at once.
- `hand_back` is null as a whole while the engine manages the position, and also when the owner manages it and the engine cannot rule out that it would be sold. In the
  second case the page says "not known", never "nothing": it says that Intellect cannot tell now whether the position would be sold at once. The policy tells the two
  apart: under SYSTEM_MANAGED and PROTECTION_ONLY null means that the engine manages the position; under USER_MANAGED and UNRESOLVED it means "not known".

- `COMMAND positions.limit_exit` is accepted when the engine has taken over the task, not when the
  order works: other sells are ended first (13 §5c). It is refused with `SESSION_CLOSED` outside the
  contract's session, and with `SELL_WOULD_EXCEED_LONG` while an earlier one is waiting or rests. It is
  for the whole open quantity, and for less only while a sell the engine did not send takes the room. A
  stop exit that is decided after it replaces it (13 §5c), and the confirmation says so. For the short
  that a late sell left (13 §5c) it is a buy, with the rules and the refusals that stand there.
- `COMMAND positions.flatten` on a ladder that runs is accepted and changes nothing. On an ended ladder
  it starts a new round. While `position_unconfirmed` is true, the page asks with the words of 13 §5c, and the command then carries
  `"position_unconfirmed": true`. Only with it does the flatten end that wait. Without it, and at any other time, the rule
  above holds (ADR-0056). `positions.flatten_all` carries `position_unconfirmed` in the same way, for the positions that the
  confirmation named and for no other. So there it is the list of their trade ids: `"position_unconfirmed": ["01JD…"]`.
- `COMMAND orders.cancel` and `COMMAND orders.cancel_all` on a sell the engine placed for itself, a target
  or an order of the ladder, are also the command USER_MANAGED with TRG off for that position (13 §5c).
  The confirmation says that nothing will protect the position and, when an exit runs, that this exit
  stops. For cancel all it also names each exit that runs without a working order, because that exit goes
  on. On the owner's own limit exit they end that order and nothing else.
- `COMMAND orders.cancel_all` answers `{ "command_id": "…", "left_out": [ { "order_id": "01JD…", "reason_code": "…", "message": "…" } ] }`:
  each order that could still fill and that it did not cancel, with the refusal that `orders.cancel` would give for it. The field has
  the name under which `positions.flatten_all` names the positions that it leaves out, but a type of its own, `LeftOutOrder`
  (`order_id`, `reason_code`, `message`), keyed by `order_id`, beside the `LeftOut` of `positions.flatten_all`, which is
  keyed by `trade_id`. An empty list says that it cancelled every one (ADR-0060). The `left_out` of `config.validate` (Config check) is another field: the fields that this build does not have.
- `COMMAND orders.modify` on a target sets a new target price. On the owner's own limit exit it takes a new
  price and no quantity. On an order of the ladder it is refused with `ORDER_OF_RUNNING_EXIT`.
- Both commands are accepted under every management policy (13 §6). An order of a flatten carries the
  reason `OWNER_FLATTEN`, the owner's own limit order `OWNER_LIMIT_EXIT`.
- A flatten that was accepted and is not finished is taken up again after a restart in the same session
  (13 §5c); `exit` then shows it again. Before the state is loaded a position's fields are "—".

**Which trade was sold (ADR-0041).** `COMMAND positions.assign_execution`
`{ "exec_key": "…", "trade_id": "01JD…" }` answers the alert `reconcile.mismatch` of 13 §1: a sale at the
broker while more than one trade holds the contract. `exec_key` is the ExecKey of the execution (05 §1).
The command is accepted for an execution of a sell that the engine did not send, or an outcome at expiry
(09 §5a), that no trade owns yet, and for a trade that is open on the same ExposureKey or waits there in
EXPIRY_PENDING_SETTLEMENT; anything else is refused with `UNKNOWN_ID`. The
record is `AllocationChanged`. It changes only the allocation: the execution and the long of the
ExposureKey stay as they are. It takes at most the trade's open quantity; for a rest the question stays
open, or arithmetic answers it. No older command can carry this: `positions.set_policy` names no
execution, and `orders.owner_resolution` is for an order that is UNKNOWN.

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

`COMMAND config.validate` takes the draft and checks it as a whole (08). Its answer, and the rollback
and the import that go through the same check, are under "Config check" below.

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
  `{ "state": "APPLIED", "command_id": "01JD…", "version": 44, "applied_ts_ns": …, "waiting": [ { "field": "market.option_bar_sessions", "in_force": 5, "value": 7, "version": 44, "waits_for": "RESTART" } ] }`
  `version` is the new latest version and `applied_ts_ns` the time of its journal record.
  `waiting` is the whole list, as a snapshot taken after this version would give it. A field
  the version changed that is not in the list is in force from that record on. The list also
  shows a replacement, which has no delta of its own. A waiting item whose `version` is this
  version replaced whatever waited for that field before. A field that waited and is absent
  from the list was changed by this version to a value that is in force from this record on.
  The journal records the replacement in the change line of this version (10 §3a).
- **Rejected.**
  `{ "state": "REJECTED", "command_id": "01JD…", "reason_code": "CONFIG_VALIDATION_FAILED", "evidence": { "target": "config", "problems": [ { "field": "backups.keep", "problem": "2 is outside the bounds 3 to 90" } ] } }`
  With `CONFIG_VALIDATION_FAILED`, and with `JOURNAL_BUSY` (§3), no version was made. An apply that was accepted can also end
  REJECTED with `HALTED_RESUME_REQUIRED`, when its record could not be confirmed as stored. The
  version is then not in force until the owner's Resume or the next start shows that it was stored
  (10 §2). When a Resume shows it, an outcome APPLIED that names the command follows. Until then
  the screen says "not confirmed", never "not saved". The same words serve an apply that is sent again
  and refused with this code, because its first run may have stored it. The evidence is that of the reason code (05 §5).
- **A waiting value took effect.**
  `{ "state": "IN_FORCE", "fields": [ { "field": "market.option_bar_sessions", "value": 7, "version": 44 } ] }`
  The engine has journaled `ConfigFieldsActivated` (10 §3a), and the listed fields leave the
  waiting list.

**Which command an outcome answers (ADR-0040).** An outcome APPLIED or REJECTED also carries
`command_id`, the id of the command it answers, or null when the engine made the version itself. A
screen takes an outcome for its own only when the id is that of its own command; any other outcome is
another change. Without it a late outcome of an earlier save can be shown as the outcome of the newer
one.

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
nothing. One that brings a scanner or a strategy back does make a version, although no setting differs (ADR-0057). The same holds
for the apply of an import. The outcome `APPLIED` of either then carries `strategies`, as in the check below, with what came back and what stayed out.

`config.apply` and `config.rollback` carry `reauth` in the cases 21 §5 lists (the result raises a
risk limit, sets the live manual route to `ACCOUNT` or enables automatic buyback); without a
valid one they are refused with `REAUTH_REQUIRED`.

At the first start on an empty data directory the ConfigAuthority journals version 1 with the
manifest defaults (cause `DEFAULTS`). The engine makes this record itself, so its idempotency
key is a content hash (05 §1): the SHA-256 of the cause and the body hash. Every version a
trade or a receipt names then has a stored body (REQ-CFG-005), and `QUERY config.section`
always answers with a version.

### Config check (ADR-0047)

`COMMAND config.validate` is a check command (§1). It says what an Apply, a Restore or an import would do
before anything changes, so a page never works out by itself which change needs the password or when it
takes effect (REQ-UI-056). It takes `{ "draft_hash": "9f1c…" }`, a draft saved or imported, or
`{ "rollback_to": 41, "values": {} }`, and answers:

```json
{ "base": 44, "draft_hash": "9f1c…", "valid": true,
  "fields": [
    { "field": "risk.max_daily_loss_owner", "old": "1000.00", "new": "1500.00", "problem": null,
      "takes_effect": "NOW", "reauth": "RAISES_RISK_LIMIT" },
    { "field": "market.option_bar_sessions", "old": 5, "new": 7, "problem": null,
      "takes_effect": "RESTART", "reauth": null } ],
  "left_out": [],
  "strategies": [
    { "id": "st_m2x9d1ab", "version": 3, "refused": null, "reauth": null } ] }
```

- `base` is the latest version the check compared with. `draft_hash` is null for a rollback.
- `fields` holds each field that would change or is refused, and no other. `old` is its value in `base`,
  `new` the value asked for. `problem` is null or says why the value cannot be used, by the rule of 05 §5.
- `valid` is false when a field has a problem or nothing would change. A draft is then no longer held
  ("The life of a draft"): the owner corrects the values and saves again.
- `takes_effect` is `NOW`, `NEXT_TRADE`, `NEXT_FLAT` or `RESTART`, and null beside a problem. It is `NOW`
  when the new value equals the one in force, and for a `NEXT_FLAT` field whose scope is flat (18
  §Activation). It is what holds at the check; the outcome on the `config` topic is what happened.
- `reauth` is null or why the change needs the password (21 §5): `RAISES_RISK_LIMIT` or
  `AUTOMATIC_BUYBACK`. The live manual route joins with the text ADR-0038 leaves open. The page lists these
  changes first and asks for the password there.
- `left_out` names the fields of an earlier version or a bundle that this build does not have.
- `strategies` names each strategy version that a rollback or an import would bring back, and each scanner version too, which `kind` tells
  apart (ADR-0057). `version` is the version of then; a bundle names none, so there it is the version here with the same body. `comes_as` is `VERSION` for one that comes as a new version, `DRAFT` for one that
  comes as a draft and has to be checked, previewed and applied, and null for one that stays out. `refused` is null, or why it stays out:
  `DEFINITION_ARCHIVED` (Studio, below) or `DRAFT_WAITS` (ADR-0057). Both lists are empty for a draft that
  `config.save_draft` made.
- `problem` is null, or the reason why nothing can come back at all: `{ "id": "st_m2x9d1ab", "reason_code": "SLOT_CAPACITY_EXCEEDED",
  "message": "…" }`, when one body fails the check of today or the provider cannot carry the plan (12 §9.7). `valid` is then false (ADR-0057).
- `approvals_end` names the strategy versions whose live approval would end, each with `id` and `version`: also one that does not change itself, when
  another version of its scanner comes back (16 §8). The page shows them before the owner confirms (ADR-0057).
- `kind`, `comes_as`, `approvals_end` and `problem` are not in the example above yet: the task that builds them (M1-54) writes them into it, because a test compares the
  example with the contract types (ADR-0057).
- "Nothing would change" means here: no field differs, and no scanner or strategy comes back (ADR-0057).

**What raises a risk limit.** The new value is compared with the one in `base`:

- a number of Risk Rails (18) that goes up, `risk.capital_cap` that goes to unset,
  `risk.max_daily_loss_account` that goes to 0, which is off, and `risk.size_on_full_premium` that goes to
  false;
- because trades get larger or more of them can be open, also inside a strategy version that comes back:
  `shield.{shield}.hard_stop_pct` that goes down, and `lane.{lane}.shield` that changes to a shield with a
  lower hard stop, both while the new `risk.size_on_full_premium` is false (30 §3);
  `lane.{lane}.per_trade_risk_pct` that goes up or to unset, and `lane.{lane}.max_concurrent` that goes up.

What the engine cannot compare counts as raised. No password is asked where the risk falls:
`risk.max_daily_loss_account` from 0 to a figure, `risk.capital_cap` from unset to a figure, and
`risk.max_daily_loss_owner` to 0, which refuses every entry (30 §4). `trade.cancel_entry_remainder_on_flat`
is no limit.

**The page asks, the engine does not rely on it.** The page sends the check before it offers Apply, Restore
or the apply of an import, and shows the answer. `config.apply` and `config.rollback` are checked again as a
whole when they come, and one that needs the password and has none is refused with `REAUTH_REQUIRED`.

`COMMAND config.rollback` `{ "version": 41, "values": {}, "base": 44 }`, with `reauth` where the check asks
for it, is refused with `UNKNOWN_ID` when `base` is no longer the latest version: the owner has then seen an
answer that no longer holds. `COMMAND config.import` `{ "bundle": "…", "values": {} }` answers with a
`draft_hash` as `config.save_draft` does. A bundle that cannot be read, or whose checksum does not match, is
refused with `BUNDLE_NOT_READABLE`.

**The form of a bundle (ADR-0057).** One JSON object of at most 1 MiB: `format`, the name of the form; `format_version`, now 1; `build`, the build that
wrote it; `values`, the settings; `scanners_and_strategies`, each scanner and strategy in force with its id and its body, without a version, and with
every scanner that a strategy names; and `sha256` over all the rest.
- **It is read only in exactly the form that its number stands for.** A higher number, a field given twice, and a file that somebody has changed or only laid
  out anew are refused with `BUNDLE_NOT_READABLE`. The checksum protects against damage and not against a person, so every value is checked
  like one that is typed.
- **What it never holds:** a `mode.*` value, a fact of an instrument (below), a secret, an account number. The id of
  `spread.leg_exposure_auto_buyback.{venue}.{account}` holds one, so an export leaves that field out; M4 builds the field and this rule.
- **An import that is saved again** with the same values by `config.save_draft` stays an import, with its definitions and its `left_out`.

**An earlier version or a bundle of another build.** A field it does not have keeps its latest value. A value
outside today's bounds is a problem of the check and is never changed in silence. It closes no version
(REQ-CFG-003): the page opens the whole change for editing, with that value marked, and sends the owner's
corrections as `values`, which replace the values of the version or the bundle. `values` may hold only what
`config.save_draft` accepts; anything else is refused as it is there. So the strategy versions come
back with the settings, which a new `config.save_draft` could not do.

**The facts of the instruments,** the fields of 18 with the default "per seed", are not the owner's to change.
An export leaves them out, a rollback takes them from the latest version, and a draft or a bundle that holds
one has a problem there.

### In-app alerts (ADR-0047)

The rules are in 17 §1a. An alert has one shape in `QUERY alerts.inbox` and on the `alerts` topic. `scope`
is what the alert is about, so that the page can open it:

```json
{ "alert_id": "01JD…", "key": "risk.protection.coverage_gap.v1", "severity": "CRITICAL",
  "text": "…", "scope": { "kind": "trade", "id": "01JD…" },
  "first": "2026-11-12T10:31:05-05:00", "last": "2026-11-12T10:34:05-05:00", "times": 4,
  "closed": null, "acknowledged": null, "waits_for_owner": true }
```

- `QUERY alerts.inbox` `{ "before": null }` returns first every alert that is not finished, whatever its
  age, then the finished ones of the last `alerts.in_app.retention_days` days, newest first, in pages:
  `before` names the last alert the page holds.
- The `alerts` topic holds the alerts that wait for the owner, and their number is the count in the top bar.
  An INFO or WARNING alert is only in the inbox.
- `COMMAND alerts.ack` `{ "alert_id": "01JD…" }` acknowledges one alert. It gets one more field, `times`, such as `4`: the count that the page showed with the text
  that the owner has read (17 §1a, ADR-0058). M1-55 builds it and writes it into this example. When the alert has changed since that count, the command is refused with
  `ALERT_CHANGED` and the alert goes on waiting; the topic brings the new text. A second one for the same alert that has not changed is
  accepted and changes nothing. It needs the owner's session and works in every safety state.
- `QUERY system.status` carries `alerts_waiting`, that number and nothing else about them, because the
  Login page may not show what they say. While the app is locked and its window is visible, that page asks
  every 5 seconds: no topic carries the number there, so REQ-API-004 holds.

### Spread exits and working spread orders (REQ-UI-027)

`QUERY spreads.exits_preview` `{ "trade_id", "take_profit_pct", "stop_loss_pct" }` returns the
engine's trigger price and the result at each level. `COMMAND spreads.set_exits` with the same
body records the change on the trade's ConfigReceipt as an adjustment (REQ-CFG-010).
`COMMAND spreads.modify_order` `{ "order_id", "net" }` changes the net limit price of one
working combo order; `COMMAND spreads.cancel_order` `{ "order_id" }` cancels it. Their outcomes
arrive on the `spreads` topic.

### Scanner and Strategy Studio (REQ-STU-001 … REQ-STU-018)
Every Studio command uses the command envelope of §1, and its outcome arrives on the `studio` topic.
A command or a query on a definition that exists names it by `id`, beside the fields shown below (ADR-0049).
**Scanner definition body** (there is one kind of scanner, ADR-0022; the catalogue names every `type`):
```json
{ "kind": "SCANNER", "name": "My SPX momentum", "catalogue_version": 7,
  "instrument": "SPX", "direction": "CALL",
  "condition": { "group": "ALL", "members": [
    { "type": "ema_cross", "look_at": "SPX", "time_frame": "5m", "fast": 8, "slow": 21, "direction": "above" },
    { "type": "rsi_threshold", "look_at": "SPX", "time_frame": "5m", "length": 14, "relation": "above", "level": "55" },
    { "type": "adx_threshold", "look_at": "SPX", "time_frame": "15m", "length": 14, "min": "20", "di": "any" } ] } }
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
plan the strategy's results count toward and whose stage capital bounds its size; it never raises one
(REQ-SIG-004, REQ-WM-015).
**Starter templates** `QUERY studio.templates` →
`{"templates":[{"template":"spx_oss_2m","kind":"STRATEGY","name":"…","reads":["SPX"],"listens_to":["spx_oss_call_2m","spx_oss_put_2m"],"definition":null}]}`.
`reads` names the instruments it needs data for, `listens_to` the scanner templates a strategy needs first,
and `definition` the definition last made from it, or null. `COMMAND studio.create {"template":"spx_oss_2m"}`
makes a DRAFT of it, and is refused with `UNKNOWN_ID` while a scanner it listens to has not been made.
**Validate** `COMMAND studio.validate {"draft_version": 4}` → accepted, then on `studio`:
`{"id":"st_m2x9d1ab","draft_version":4,"state":"VALIDATED","warmup_bars":{"sc_7f3k2q4m":34},"slot_use":{"current":61,"adds":8,"limit":95},"draft_hash":"9f1c…"}`
or `{"state":"REJECTED","reason_code":"RULE_PARAMETER_INVALID","evidence":{"path":"condition.members[1].level","allowed":"0–100","got":"155"}}`.
`slot_use` counts market-data subscriptions against the provider's certified capacity (REQ-STU-014). It is null while no provider is connected (ADR-0057).
**Preview** `COMMAND studio.preview` (`id` alone; it runs the draft saved beside the definition, or the applied version when there is none) → accepted with the result:
`{"engine":"REPLAY","label":"SIMULATED · …","kind":"SCANNER|STRATEGY","draft_hash":"9f1c…","sessions":5,"synthetic_sessions":1,"from":…,"to":…,"counts":[{"key":"moments","count":815},…],"samples":[{"at":…,"outcome":"SIGNAL|ENTRY|BYPASSED|OUTSIDE_WINDOW|COOLING|ONLY_IF_FAILED|ONLY_IF_SKIPPED|NO_STRIKE|NO_GO_WAIT|NO_GO|INSUFFICIENT_DATA","scanner":"…","contract":"…","strike":…,"premium":…,"gates":[{"name":"signal|only_if|confirm","verdict":"PASS|FAIL|SKIP","recorded":[{"path":[0],"on":"…","frame":"2m","type":"…","result":"PASS|FAIL|SKIP|NOT_EVALUATED","reason":"CODE: text"}],"note":"bars:150/200"}]}],"samples_total":78,"skipped":[{"code":"INSUFFICIENT_BARS","count":3}],"conditions":[{"gate":"signal","path":[0],"type":"…","on":"…","frame":"2m","pass":14,"fail":615,"skip":0,"not_evaluated":0}],"notes":["…"]}`.
`counts` for a scanner are `moments` (judged), `passed` (every condition true), `cooled` (held back by its cooldown) and `fired`; for a strategy they are `heard` and the number of signals that ended in each outcome. A scanner is judged at every close of its smallest time frame, on completed bars only; it fires at most one strike per direction, the one nearest the middle of its premium band, with its cooldown per contract (REQ-SIG-003). A strategy takes each signal through the trade window, cooling, Only-if, strike selection, the wait after a NO-GO and VOG with its data rules and bypass, in that order (REQ-SIG-006); the limit on open trades is not judged. A condition the engine cannot judge on that chart is SKIP with a reason code, never PASS (`INSUFFICIENT_BARS`, `STALE`, `NO_BARS`, `NO_VALUE`, `NO_VOLUME`, `FRAME_NOT_BUILT`, `NOT_BUILT`). `engine` is always `REPLAY`: Preview runs on the Rust replay engine with the one evaluator (REQ-STU-006, ADR-0028). No order is placed, no message is sent, no subscription changes. The engine remembers the `draft_hash` it last previewed for each definition. `synthetic_sessions` counts those of `sessions` that were made and not recorded; when it is above zero the screen says so beside the result. A Preview with no session to replay is refused with `NO_SESSION_TO_REPLAY` and leaves the remembered hash as it was (12 §9.5).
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
`open` gets two more fields, `at_risk`, such as `{ "amount": "412.00", "currency": "USD" }`, and `at_risk_unknown`. M1-57 or the task after it builds them and
writes them into the example (ADR-0057). `at_risk` is the money at risk in the open trades of the definition: what the quantity that is still open has cost, by the ledger, over every version of it
(12 §9.9, ADR-0057). For a credit spread, which costs nothing, M4 says what it is. For a scanner these are the trades that its signals began. When it cannot be worked out, `at_risk` is null, and
`at_risk_unknown` says why in plain words, for example that a position is being compared with the broker. The page then shows "—" with that reason, never zero.
`versions` counts every saved version.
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
**`studio` topic delta** (every event): `{"id","kind","name","state","version","runs","problem","live_approved?","open_trades?","reason_code?","evidence?","command_id?"}`.
- **`runs` (ADR-0057)** is true when the plan in force evaluates the definition. A row of `QUERY studio.definitions` and a delta both carry it. `state` alone does
  not say it: an ACTIVE strategy can wait for a scanner or be set aside, because this build cannot read it.
- **`problem` (ADR-0057)** is null, or `{ "reason_code", "message", "path" }`: why the definition does not run although it is ACTIVE, why its draft cannot be read, or
  which condition of what runs never gives a result. `path` is the place in the definition, such as `condition.members[1]`, or null when it is about the
  whole. A row, the detail and a delta carry it. The body of a version that this build cannot read is null, with the `problem` beside it. Every condition
  that can never give a result is told, whatever the cause: an unknown type, a wrong value, a time frame or a look-at that the catalogue does not
  allow for it, an empty group.
- **What is told of a refusal (ADR-0057).** A command that is refused in its answer has only that answer. A validate, pause, resume, archive or restore that
  was accepted and then refused is told as `REJECTED` with `reason_code` and `evidence`. A delta that answers a command carries its `command_id`, by the rule
  of the `config` topic; every other delta carries none.
- **The choices of the catalogue (ADR-0057).** In `QUERY studio.catalogue` a parameter that is a choice carries `options`, a list of `{ "key", "text" }`, and its
  `default` is a key. A definition stores the key, and a page shows the text.
- **A strategy template before its scanners (ADR-0057).** The page says from `listens_to` which scanners have to be made first, and does not send the command.
`COMMAND config.rollback` and `COMMAND config.import` never edit a stored version and are
validated as a whole before apply. A strategy version they would restore that names an ARCHIVED
scanner is not restored: it is refused with `DEFINITION_ARCHIVED` and listed in `evidence`, and
everything else is restored. The owner changes the scanner list or restores the scanner first
(12 §9.7, 26 scenario 64, REQ-STU-010).

### Strategy live approval (REQ-RSH-006, REQ-RSH-007, 16 §8)

`COMMAND studio.approve_live`
`{ "strategy_id": "st_m2x9d1ab", "version": 3, "study": "…", "oos_report": "…", "forward_report": "…", "reauth": {…} }`
names the registered study (32), its out-of-sample report (33) and the forward report. The
ConfigAuthority journals `StrategyLiveApproved{strategy_id, version, scanners, study, reports}`, where `scanners` names the version of each scanner that
the strategy listens to (16 §8, ADR-0056), and the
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

`COMMAND research.start_run` names the registered study, the strategy version, the recorded
sessions and the starting capital (33 §5); 33 defines the fields. A run of a study that is not
registered is refused (REQ-RSH-004), and so is a synthetic session, whose result is no evidence. Progress and the finished or failed result arrive on the
`research` topic.
`QUERY research.runs` lists runs with their state. `QUERY research.report` returns one run's
report: in-sample, out-of-sample and walk-forward results apart, the number of variants tried,
and every result with its sample size and uncertainty (REQ-RSH-005, REQ-RSH-008). The headless
binary serves the same three operations for CI.

### Recorder and session player

`QUERY recorder.status` returns whether the recorder is writing, the last write per instrument
and the reason when it is stopped (REQ-RSH-002, REQ-MD-024).

`QUERY player.sessions` lists the recorded and synthetic sessions, each with its kind. `COMMAND
player.control` `{ "action": "LOAD", "session": "…", "start_capital": "…", "runs": "SHIPPED" | "OWN" }`
enters a session, and `{ "action": "PLAY" | "PAUSE" | "STEP" | "LEAVE" }` drives or ends it (33 §5).
`start_capital` is the owner's input in USD: a LOAD without it, with zero or less, or with more than 1,000,000,000 USD (ADR-0056), is refused with
`INVALID_SHAPE`, and the page proposes no figure. `runs` names the settings and definitions that play: the
shipped ones, or a copy of the owner's. `SHIPPED` for a recorded session, and `OWN` for the sample day
while no strategy of the owner is ACTIVE, are refused with `INVALID_SHAPE`. The first LOAD ends the
first run (25 §2). A LOAD is refused with `REPLAY_NOT_FLAT` unless every linked account is flat
(18 §Activation), and with `HALTED_RESUME_REQUIRED` while the platform is HALTED. The other actions
without a loaded session are refused with `NOT_SIMULATOR_MODE` (REQ-UI-005, REQ-UI-046). A LOAD while a session is
loaded is refused with `SESSION_LOADED`: the owner leaves first (33 §5, ADR-0055). LOAD and LEAVE
restart the app, so they ask for the confirmation of a restart where it is needed and then carry its `token` (Stop, restart
and kill switch).

While a session is loaded, `orders.*`, `spreads.*`, `positions.*`, `market.set_focus` and
`mode.set_kill_switch` act on the played session only, and `player.control` but for LOAD, `session.*`, `system.*`,
`alerts.ack` (for the alerts of the run, 17 §1a) and `doctor.run` work as always. Every other command that
changes something is refused with `SESSION_LOADED`, and so is `config.validate`. Queries show the run and never the owner's own data,
`config.versions`, `config.export` and the definitions among them. So the page offers no Export then: the file could be taken for the owner's settings (ADR-0057).

**The simulator in `venues.list` (ADR-0060).** While a session is loaded, `venues.list` names a third venue after the two brokers,
`{ "id": "sim", "state": "READY", "accounts": [ … ] }`, with the accounts of the simulator on which the played day trades. While a
session is loaded the simulator is always `READY`; it never carries another state and never null. Without a loaded session, and
after LEAVE, it is absent and the answer names the two brokers only. The simulator is
no broker: it is never linked, never in `not_connected`, and "No broker linked" is read from the two brokers alone (28 F1a). The
ticket of Manual takes the account of a played day from it.

The `player` topic carries the loaded session, its kind, its starting capital, what `runs`, its position in
time, whether it is playing, whether it is over, and whether a linked broker is not watched meanwhile (33 §5). `over` is
true from the last message of the day on; the clock of the session can still go on then. It stays true when the day is paused, and a STEP then
brings no further message. It is false after a fault, also one that comes after the last message; nothing plays then, PLAY and STEP do
nothing, and only LEAVE helps. After LEAVE no session is loaded, and the field is absent (ADR-0056). When the last LOAD
did not load its session (33 §5, point 1), the topic carries `not_loaded` instead: the reason with its evidence, in the form
of a refusal. It stands until the next LOAD, also one that is refused and whose own answer says why, or the next start of the app, it is stored nowhere, and otherwise it is
absent (ADR-0055). The reason is `REPLAY_NOT_FLAT` for an account that is not flat, `HALTED_RESUME_REQUIRED` for a halt, and
`SESSION_NOT_LOADED` with `{session, problem}` for every other cause; a session that this build does not play so gives the refusal of `player.control` (ADR-0056). A start that finds no fresh word of a LOAD is an ordinary start and says nothing here, only in
the log: the word is older than five minutes, or another build or another folder for temporary files looks for it (ADR-0056). The events drawer reads the `events` topic.

## 5. Event topics (REQ-API-004)

The operation `EVENT topic.name` publishes the topic `name`: the UI subscribes with the bare
topic name, which every message carries.

The bridge has three transport calls for topics, and the heartbeat of a page as a fourth (below). They carry no
business meaning and belong to the bridge, not to an owner component:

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
  shows the banner of REQ-UI-007. The message is `{ "v": 1, "kind": "heartbeat", "ts_ns": … }`, without `topic`, `seq`
  and `data`. A page gets one for all its topics together, on the channel of its oldest subscription, and none while it has no
  subscription. It is no message of that topic: it moves no `seq` and asks for no `resync` (ADR-0055).
- **A page that no longer reads (ADR-0053).** The page answers each heartbeat with the transport call
  `{ "op": "heartbeat" }`, and it repeats this call every 2 s while it counts the link as stale. When no such call has come
  for 5 s, counted from the page's first subscription at the earliest, the host sends the page nothing more, not even a
  heartbeat, so a page that still runs shows
  the banner and never old figures as new ones. At the next call the host begins every topic of
  the page again with a snapshot. No other call counts as this answer. What a silent page asks is still answered, because
  only what the host sends by itself stops. A locked page may send the call too (ADR-0055).
- **Around the heartbeat, at the host (ADR-0056).** The call counts at the moment it arrives, and it is answered past the queue
  of the other calls. A page that had fallen silent and was locked meanwhile has lost its subscriptions: its call is refused
  with `NOT_LOGGED_IN`, evidence `operation: "heartbeat"`. A subscription that ends by itself makes its page silent for the
  host, and the next call is answered in the same way with the cause. The headless host sends no heartbeat and answers the
  call with `null`.
- **Around the heartbeat, at the page (ADR-0056).** The link stops being stale at the first heartbeat. A topic stops being
  stale only with a snapshot. At that first heartbeat each topic that has had no snapshot since asks for one `resync`, and for
  no second one in the same stale time. A snapshot that comes while the link is still stale counts for one repeat of
  the call; after that it is old. A heartbeat on the channel of a topic that the page has just left counts too. After
  `NOT_LOGGED_IN` every topic is stale and none is followed. A subscription that was refused is not followed; one whose
  outcome is not known is.

| Topic | Key | Snapshot | Delta |
|---|---|---|---|
| `system` | — | engine status, platform mode, readiness, the sessions of today (§4), the planned stop while it runs (§4) | status changes, a session opened or closed, each change of the stop |
| `mode` | — | environment, dry run per env, manual route per env, kill switch | changes |
| `safety` | — | safety state, each block with scope and reason, the HALT cause | state change, block added or cleared |
| `venues` | — | each venue's state and accounts | state changes, the stage a connect attempt reached |
| `quotes` | `{symbol}` | underlying quote with age and quality | each quote |
| `chain` | `{symbol}:{expiry}` | full chain with Greeks | changed strikes |
| `bars` | `{symbol or contract}:{tf}` | last N bars | new or replaced bar |
| `orders` | — | working and recent single-leg orders | upserts |
| `positions` | — | single-leg positions with P&L and protection | upserts, removals |
| `spreads` | — | open spreads with legs, combo orders and exit levels | upserts, removals |
| `protection` | — | per ExposureKey required, working, state | changes |
| `trades` | — | open and today's single-leg trades | state changes; once, a trade of an earlier day that a later record changed, such as a corrected receipt (ADR-0060) |
| `receipts` | — | today's single-leg receipts | new revision |
| `spread_receipts` | — | today's spread receipts | new revision |
| `events` | — | last 150 journal events for the Dashboard feed | new event |
| `decisions` | — | last 200 decisions | new decision |
| `scanners` | — | scanners and OSS status | status, signal |
| `studio` | — | definitions with state, version and live approval | created, draft saved, renamed, applied, paused, resumed, archived, restored, approval granted or withdrawn, refused |
| `wealth` | — | the active plan's state in the environment in force | postings, a change of what is in use |
| `alerts` | — | the in-app alerts that wait for the owner (17 §1a) | raised, raised again, closed, acknowledged |
| `health` | — | readiness strip, invariants, feed ages, recorder state, Doctor summary | changes |
| `latency` | — | histogram summaries | every 5 s |
| `config` | — | the latest version, and every waiting field with its value in force and its value waiting | applied, rejected, a waiting value took effect |
| `research` | — | runs in progress | progress, finished, failed |
| `player` | — | loaded session, its kind, starting capital, what runs, position, playing or paused, over or not, a linked broker that is not watched; or why the last LOAD did not load its session (§4) | each change |
| `risk` | — | in the environment in force, for the real and the Dry Run book: the loss counted today over all accounts with the owner's limit, and the same for each account with its own limit, or no limit when it is off (30 §4) | a changed figure or limit, a new day |

A connect attempt reports the stage it reached (reach, authenticate, entitlements, accounts
found) and the exact reason for a failure on the `venues` topic (REQ-UI-041).

Single-leg topics never carry a spread or a spread leg, and the spread topics never carry a single-leg trade (REQ-UI-009, REQ-SPR-008).

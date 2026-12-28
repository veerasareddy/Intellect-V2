# 17 — Alerts (Telegram and email)

Alerts observe the trading system; they never take part in it (REQ-ALR-003).

## 1. Flow

1. **Fact** — an authority commits a journal event (REQ-ALR-001).
2. **Policy** — Notify maps the event key to severity, lane, template and channels using the
   effective alert config version.
3. **Intent** — the alert is written to the inbox of the app (`alert_inbox`, §1a). For Telegram and
   email one alert intent per channel and recipient is written to `alert_outbox`
   (QUEUED) with a dedupe key `hash(event_id, channel, recipient, template_version)`.
4. **Delivery** — lane workers send with a 5 s timeout, rate limit and retry (08 alert FSM).
5. **Audit** — every attempt is stored with status, provider reference and error.

A full lane queue records SUPPRESSED(`LANE_FULL`) instead of waiting. A provider outage
causes retries with backoff; nothing upstream waits.

**While the journal cannot commit (REQ-ALR-001, ADR-0041).** A CRITICAL alert does not wait for steps 1
and 3. Notify builds it from the event in memory and hands it at once to the ways that need no
disk: the app's own window, Telegram and email. Its fact and its intents are written when the
journal commits again, with the event id it was sent with, so the dedupe key prevents a second
message. After a restart in between, its record is missing and the message has been sent; only the alert of a
planned stop is raised again, from its mark (10 §2).

## 1a. The alerts in the app (REQ-UI-061, ADR-0047)

The app is the first channel, and until M6 the only one. It needs no provider and no delivery, so steps 4
and 5 do not concern it. The inbox holds one row per alert, never one per repeat (10 §3), under the
canonical key of §8 from the first day. The task that raises a key writes its in-app text, by the rule of
05 §5.

**An alert names a state or an event.** A state has a cause that stands and can end:

| Alert | It closes when |
|---|---|
| The alerts of the ladder and of protection | §3 says so ("Open while its cause stands") |
| `order.unknown`, `order.marketable_not_filled` | The order has left UNKNOWN; it has filled or ended |
| `venue.disconnected`, `reconcile.mismatch` | The venue is READY again, is unlinked or is not enabled any more; the mismatch is resolved |
| `marketdata.stale`, `recorder.stopped`, `doctor.warning` | The feed is LIVE or the instrument is disabled; the recorder writes again or the session has ended; the check passes, and for the free disk space also when its WARN becomes FAIL or its FAIL becomes WARN (§3) |
| `safety.halted`, `safety.degraded` | The owner's Resume; the block it names has ended |
| `journal.flush_lag`, `latency.breach` and every other value of 20 | The value is back at its target |

Every other key names an event, something that has happened and cannot end. Each event is an alert of its
own, so two fills are never merged. A milestone that builds a further state adds its row here.

**One open alert per cause and scope.** The scope is what the alert is about: a trade, an order, a contract,
an instrument, a venue, an account, a plan or the platform. While the alert is open:

- the same cause, and each repeat of §3, only raises its count and the time of the last one;
- a state that gets worse (a larger open quantity, a higher severity) also gives it the new text and
  severity, and a CRITICAL one waits for the owner again, also when it was acknowledged.

When the cause is gone the alert closes and stays in the list. When the cause comes back, the last alert of
that cause and scope opens again and counts on if it still waits for the owner, whatever the time, or if it
first opened less than 5 minutes ago; otherwise a new one opens. A CRITICAL one that opens again waits for
the owner again. So at most one alert waits per cause and scope, a value that keeps crossing its limit
cannot fill the list, and a CRITICAL alert always shows.

**Acknowledged** means "I have seen it". It ends the repeats and takes the alert out of the count. It
changes no order, no block and no state, and the alert stays in the list.
It is about the text that the owner has read (ADR-0058). The page sends the count that it showed with that text, `times`. When the alert has got a new text or
severity since that count, or has opened again, the acknowledgement is refused with `ALERT_CHANGED`, the alert goes on waiting, and the page shows the new
text. A mere repeat raises the count and is no change. After a restart the engine does not know when the text last changed. So until the next change it
takes the count that the alert had at the start as the moment of the last change.

**A CRITICAL alert waits for the owner until it is acknowledged,** also when its cause has gone; it then says
since when it is over, and it is not repeated. No setting changes that: `alerts.critical.ack_required`
steers only the repeats on Telegram and email. While an alert waits:

- it is counted in the top bar on every page and shown on the Dashboard (REQ-UI-013);
- it is repeated where §3 says so;
- when it was raised while the window was closed or minimized, the app brought the window forward,
  once each time the alert starts to wait and not for each repeat (the step of a second start, REQ-REL-016). A window that is open stays where it is;
- before M6 nobody is told outside the app. Until then an alert reaches only a person at the screen
  (27 §3).

An alert is **finished** when it does not wait for the owner and names no state that still stands. The
inbox shows finished alerts of the last `alerts.in_app.retention_days` days. That is a window of the
query: nothing is deleted, here or in the journal.

| Case | What happens |
|---|---|
| Raised while the app is locked, or before the first sign-in after a start | It is stored as always, because the engine does not wait for a sign-in. The Login page says how many alerts wait and not what they say (19 §4). After the sign-in the owner sees them |
| Raised around a restart | A stored alert comes back with its count and its acknowledgement. At a start Notify first reads the journal from the fact of its newest alert on, so a fact committed just before the end still gets its alert, and only one. When the start has finished, a state that this run has not found again is closed; a CRITICAL one still waits for the owner |
| While a session is played (33 §5) | The inbox, the count and the acknowledgement are those of the run, and they go with its scratch folder. The owner's own alerts are not touched and are back after the normal start |
| Raised twice for the same cause | One alert with its count, as above |
| Its cause has gone | It closes. INFO and WARNING are then finished; CRITICAL waits |
| The journal cannot commit | A CRITICAL alert is shown from memory (§1). An acknowledgement given then ends the repeats at once and is written when the journal commits again; if the app ends before that, the alert asks again |

## 2. Lanes (REQ-ALR-002)

| Lane | Queue size | Workers | Rate limit | Contents |
|---|---|---|---|---|
| critical | 256 | 2 | 30/min per channel | Coverage gaps, shield actions, unknown orders, disconnects, reconcile mismatch, journal lag, a HALTED safety state, the warning before the computer sleeps |
| trade | 1,024 | 2 | 20/min per channel | Entries, fills, protection, exits, receipts |
| info | 1,024 | 1 | 10/min per channel; scanner events digested every 60 s | Signals, decisions, no-trade outcomes, strategy approvals, config, wealth, updates, the recorder |

## 3. Catalogue (REQ-ALR-007)

| Event key | Severity | Lane | Default channels | Must not claim |
|---|---|---|---|---|
| `strategy.approved` | INFO | info | in-app | that an order was placed |
| `strategy.suppressed` | INFO | info | in-app (digest) | — |
| `vog.go` | INFO | info | in-app | a fill |
| `vog.no_go` | INFO | info | in-app (first per setup only) | — |
| `vog.insufficient` | INFO | info | in-app | — |
| `order.entry.submitted` | INFO | trade | in-app | a fill |
| `order.entry.partial` | INFO | trade | in-app | full fill |
| `order.entry.filled` | INFO | trade | in-app, Telegram | — |
| `order.entry.rejected` | WARNING | trade | in-app | — |
| `order.entry.cancelled` | INFO | trade | in-app | that nothing of the order has filled; the message names the reason |
| `protection.working` | INFO | trade | in-app | — |
| `shield.action` | CRITICAL | critical | in-app, Telegram | that the exit filled |
| `order.exit.filled` | INFO | trade | in-app | final P&L before fees |
| `trade.provisional` | INFO | trade | in-app | final |
| `trade.final` | INFO | trade | in-app, Telegram, email | — |
| `trade.revised` | WARNING | trade | in-app, email | — |
| `protection.gap` | CRITICAL | critical | in-app, Telegram, email | — |
| `position.exit_not_closed` | CRITICAL | critical | in-app, Telegram, email | that the position is closed or protected; the message names what still rests and what the owner can do |
| `position.owner_managed_at_expiry` | CRITICAL | critical | in-app, Telegram, email | that Intellect will sell the position |
| `protection.over` | CRITICAL | critical | in-app, Telegram, email | — |
| `order.unknown` | CRITICAL | critical | in-app, Telegram, email | rejection, or that the order is dead; for a sell the message says that no second sell is placed beside it until its fate is known, that the position can be without a stop for that time or, when nothing is held, that the sell can still fill and leave the account short, and to look at the orders in the broker's own app (ADR-0055) |
| `order.late_fill_after_resolution` | CRITICAL | critical | in-app, Telegram, email | that the earlier resolution was right |
| `mode.started_safe` | INFO | info | in-app | that automated entries are running |
| `order.marketable_not_filled` | CRITICAL | critical | in-app, Telegram | that the order was rejected or will fill |
| `order.orphan_intellect` | CRITICAL | critical | in-app, Telegram, email | — |
| `protection.replace_stuck` | CRITICAL | critical | in-app, Telegram, email | that the position is protected |
| `protection.sell_overlap` | CRITICAL | critical | in-app, Telegram, email | that the excess was cancelled before confirmation |
| `trade.fill_after_terminal` | CRITICAL | critical | in-app, Telegram, email | a final P&L |
| `position.delivered_at_expiry` | CRITICAL | critical | in-app, Telegram, email | that the delivered position is managed |
| `spread.pin_risk` | CRITICAL | critical | in-app, Telegram | that assignment will or will not happen |
| `trade.fill_after_final` | CRITICAL | critical | in-app, Telegram, email | that the earlier receipt changed |
| `venue.disconnected` | CRITICAL | critical | in-app, Telegram, email | — |
| `venue.recovered` | INFO | critical | in-app | recovery before reconciliation completes |
| `reconcile.mismatch` | CRITICAL | critical | in-app, Telegram, email | — |
| `spread.leg_exposure` | CRITICAL | critical | in-app, Telegram, email | — |
| `latency.breach` | WARNING | critical | in-app | — |
| `journal.flush_lag` | CRITICAL | critical | in-app, Telegram | — |
| `marketdata.stale` | WARNING | info | in-app | — |
| `marketdata.recovered` | INFO | info | in-app | — |
| `mode.dry_run_changed` | WARNING | info | in-app | — |
| `config.applied` | INFO | info | in-app | — |
| `owner.password_recovered` | CRITICAL | critical | in-app, Telegram, email | that it was the owner |
| `wealth.milestone` | INFO | info | in-app, email | — |
| `update.applied` | INFO | info | in-app | — |
| `update.rolled_back` | WARNING | info | in-app, email | — |
| `doctor.warning` | WARNING | info | in-app | — |
| `system.sleep_imminent` | CRITICAL | critical | in-app, Telegram, email | that stops and shields keep running while the computer sleeps |
| `engine.stopped_with_exposure` | CRITICAL | critical | in-app, Telegram, email | that a stop still runs |
| `engine.unplanned_stop` | CRITICAL; WARNING when nothing was open | critical | in-app, Telegram, email | when exactly the engine stopped |
| `engine.instance_lock_lost` | CRITICAL | critical | in-app, Telegram, email | that a second Intellect runs, or that none does |
| `journal.log_set_aside` | CRITICAL | critical | in-app, Telegram, email | that records are surely missing, or that none is |
| `safety.halted` | CRITICAL | critical | in-app, Telegram, email | that it will clear by itself; only the owner's Resume ends it |
| `safety.resumed` | INFO | critical | in-app | that every block is gone; the state that follows is named |
| `safety.degraded` | WARNING | info | in-app | that every entry is blocked; the scope is named |
| `strategy.live_approved` | INFO | info | in-app | that live entries are on; Go Live is separate (16 §4a) |
| `strategy.not_live_approved_entry_refused` | INFO | info | in-app (digest) | that an order was sent |
| `risk.size_below_one_contract` | INFO | info | in-app (digest) | a fault; no trade is a correct outcome |
| `recorder.stopped` | WARNING | info | in-app | that trading is affected |

**Telegram by default (ADR-0060).** By default Telegram gets a filled entry (`order.entry.filled`), a closed trade with its result
(`trade.final`) and every CRITICAL key, and nothing else; a planned stop sends nothing. These are defaults: the routing matrix of
Config → Alerts can still send a lane to Telegram (§4).

When Dry Run is on, every operational alert gets the 🧪 DRY RUN badge (REQ-DRY-006).

The safety, approval, sizing and recorder keys come from the states added on 2026-12-23:

| Key | Raised when | Source |
|---|---|---|
| `safety.halted` | A HALT-tier invariant fired and the HALTED state latched; the message names the cause | REQ-SAF-002, 16 §7 |
| `safety.resumed` | The owner's re-authenticated Resume command was accepted | REQ-SAF-002 |
| `safety.degraded` | A block of 16 §7 begins whose cause has no alert of its own ("A block and its alert", below, ADR-0058); the message names the scope and the reason. The scope can be one wealth plan in one environment (`PLAN_CAPITAL_UNKNOWN`, 16 §7) | REQ-SAF-001, REQ-SAF-003 |
| `venue.disconnected` | Also: the broker refused the sign-in (08 T-FSM-078). The message says so (ADR-0058) | 08 §Venue connection |
| `strategy.live_approved` | The owner approved one strategy version for live entries; the message names the version | REQ-RSH-006, 16 §8 |
| `strategy.not_live_approved_entry_refused` | A live entry of a version without approval was refused with `STRATEGY_NOT_LIVE_APPROVED`; the version keeps running in Dry Run | REQ-RSH-006 |
| `risk.size_below_one_contract` | Sizing rounded down to less than one contract, or the free capital of the lane's wealth plan was less than one contract needs, and the Decision ended as NO_TRADE with `SIZE_BELOW_ONE_CONTRACT`; the message names both quantities and which one decided | REQ-RSK-003, 30 §3a |
| `recorder.stopped` | The recorder stopped writing during a session with live market data; the message names the reason | REQ-RSH-002, REQ-MD-024 |
| `owner.password_recovered` | The password was set again with the recovery code. The message says when, and that somebody else holds the code if it was not the owner (ADR-0045, ADR-0047) | REQ-SEC-001, 21 §5 |
| `system.sleep_imminent` | The operating system announced sleep while a position is open whose stops are engine-side; the message names each such position (added 2026-12-24, ADR-0037) | REQ-REL-013, 25 §10 |
| `engine.stopped_with_exposure` | A planned stop is about to end the process while a position is open or an order can still fill. The message names each position with what rests at the broker for it, calls the others unprotected, also one whose exit ran at "Quit anyway", and names each order that can still fill. A lot that only waits for settlement does not raise it and is not called unprotected. One attempt per channel is made and waited for, for at most 5 s; the in-app alert is shown again at the next start until it is acknowledged | REQ-REL-004, 08 §Platform mode |
| `engine.unplanned_stop` | A start finds that the run before did not end by a planned stop (10 §2). It is raised when the protection sweep has ended or as soon as a venue cannot be reached, at the latest before this run writes its own mark, and says: no record since the time of the last record, and each position that had no engine-side stop since then. A lot that only waits for settlement counts as nothing open | REQ-REL-013, 10 §2 |
| `engine.instance_lock_lost` | The lock file was deleted or replaced while the app runs. The message says that no new entry is taken, that exits go on, to look whether another Intellect window is open on this data and to close that one, and to quit and open the app again when it suits (ADR-0056) | REQ-REL-016, 21 §3 |
| `journal.log_set_aside` | A start found a log of the database that could not be read whole. The message says that the newest records may be missing, also a kill switch, a halt or a lowered limit; to check these settings and to compare the positions with the broker's own app; that no new trade is taken until the owner presses Resume; that a limit can be changed only after that, so when one has to be lowered again, to engage the kill switch first, press Resume, then lower the limit, then release the kill switch; and the name of the file that was put aside, which is to be kept. When it could not be put aside, the message says that instead (ADR-0056) | 10 §4 |

**A block and its alert (ADR-0058).** DEGRADED is worked out from the blocks that stand and has no record of its own. So its alert comes from the cause of
the block, once per cause and scope, and most causes have an alert already:

| Cause of 16 §7 | Its alert |
|---|---|
| Feed STALE or DOWN | `marketdata.stale` |
| Option history below the gate | `marketdata.history_incomplete.v1` (§8) |
| An order UNKNOWN, or a late-fill watch | `order.unknown` |
| Reconciliation mismatch | `reconcile.mismatch` |
| Sell overlap; spread leg exposure | `protection.sell_overlap` or `protection.over`; `spread.leg_exposure` |
| A long without full cover above the critical limit (13 §6, ADR-0060) | The alert that said why (13 §6), else the net's own `protection.gap`. The Dashboard explains the block by this alert, and not by the text of its reason code `PROTECTION_STATE_UNKNOWN`, which speaks of a target sell |
| `wealth_drift` is not zero | `wealth.capital.discrepancy.v1` (§8) |
| Venue not READY | `venue.disconnected` |
| Free disk space at the critical limit, or not measured | `doctor.warning`. The FAIL of the disk is a cause of its own beside its WARN: when the block begins, the alert of the warning closes and a new one opens. It says that no new trade is opened and that exits go on |
| The lock file was taken away | `engine.instance_lock_lost` |
| An execution whose money cannot be booked, a fill booked twice, more sold than held, an allocation that does not fit the ledger, a broker summary that is too old, committed risk above the capital, every other cause of `PLAN_CAPITAL_UNKNOWN`, the requirements of UNATTENDED_ALWAYS_ON that are not met (25 §10) | `safety.degraded` |
| A quote that is not good enough, on a contract with exposure or a pending entry (16 §7) | `safety.degraded`, with the contract as its scope |
| A quote that is not good enough, on any other contract | None. It makes nothing DEGRADED, and the Decision or the ticket names it |
| The kill switch, a start or a planned stop that runs | None. The owner did it, or sees it |

Like every other value of 20, a cause of `safety.degraded` is judged from what is stored, and the record of the alert is the only one that is written for it.
A quote and the mains power are not stored. They are judged where they are held, like a measured value of 20.

`strategy.approved` is a different event: the signal pipeline accepted a setup. It says nothing
about the owner's live approval.

The keys and causes of the exit path (ADR-0041):

| Key | Raised when | Source |
|---|---|---|
| `position.exit_not_closed` | An exit was decided and quantity is left. The message names the reason: a round ended without closing the position; the ladder is held, and the cause of 13 §5 (which order, no room and which sells take it, or what the ledger holds, what the broker named and since when no newer answer has come, a contract that is set apart with each sell that can still fill there (ADR-0056), a sell at the broker that only the owner can end, the venue, the account's submit hold, the want of a record, or the refusal), and for a sale that is assigned to no trade also that assigning it frees the exit, and for a lost sell: "Intellect cannot sell while this order may still fill. To close the position now, sell at the broker. If the lost order fills after that, you are short." (ADR-0056); a flatten of an earlier session, or a limit exit that still waited when the engine stopped, was dropped; the rounds ended on a permanent rejection; the venue refuses to cancel a sell that the exit must clear; the owner's own order rests over a stop that stood before it; the owner's own order is UNKNOWN or was resolved off-platform, and its evidence has not come; the owner's own order is smaller than the position and no stop covers the rest, with the uncovered quantity; a newer exit has replaced the owner's own order; under "You manage" with TRG off the owner's own order has ended, and nothing protects the position; the owner took the position over or cancelled a sell of the exit, and no stop protects it any more, with the owner's own order named when it still rests or its cancel is on its way; the owner's buy of a short has ended and a short is left (ADR-0053); the contract's session closed | 13 §5 to §5d, 08 §Stop ladder |
| `position.owner_managed_at_expiry` | The liquidation window opens for a position the owner manages, or such a position comes into it. The message says that it is not sold, and for SPY and QQQ that an option in the money can be exercised | REQ-ACC-013, 13 §5d |
| `protection.gap` | Also: a protective sell is retried slowly or cannot be placed (the message gives the class of the rejection, the time of the next try or "—" while none is set (ADR-0057), and whether a hard stop is armed), an obligation that waits for evidence past the critical limit of 20, a part that stays uncovered because other sells take the room or because the broker named fewer than the ledger holds (then with both figures and since when no newer answer has come, ADR-0056), an entry that fills again after the position was flat, under a policy that asks for no protection, an owner who took the position over or cancelled its target while no exit ran, an owner who took over with nothing open while the entry can still fill, a position that is not covered although no alert has said why, the owner's buy of a short that filled for more than was left of the short, and an open position while the market thread has ended or stalls: the engine then gets no market prices (ADR-0053) | 13 §1, §6, §3a, §5c, 08 T-FSM-045, T-FSM-135, T-FSM-270, T-FSM-363 |
| `order.late_fill_after_resolution` | Also: an order comes back after its end. The message names the order and its end, says that the engine cancels it, and that it can fill until then. For an order that was made larger at the broker after it had filled, it names both quantities (ADR-0056) | 08 T-FSM-312, T-FSM-367 |
| `trade.fill_after_final` | Also: an execution of an entry arrives for a trade that is ABANDONED | 08 T-FSM-313 |
| `protection.sell_overlap`, `protection.over` | The sells that can still fill are above the long, zero included: `protection.over` for one sell, `protection.sell_overlap` for more. The message names the sells, says that the engine cancels its own, and that a fill before the cancel leaves the account short | 13 §1, 08 T-FSM-158 |
| `reconcile.mismatch` | Also: a sale at the broker that no allocation owns while more than one is open. The message asks which trade was sold and names the command that says it (`positions.assign_execution`, 19 §4) | 13 §1 |
| `safety.halted` | Also by the watchdog, when the trading core stalls. The message then says that stops do not run. And by the core, when the watchdog stands still | 04 §7a |
| `safety.halted` | Also when the start did not finish. The message says that Intellect knows no position, judges no stop and sends nothing, and that the owner must watch and close positions at the broker | 04 §6 |

**Repeats.** An open `position.exit_not_closed` or `protection.gap`, and a `safety.halted` after a start that
did not finish, is repeated every 60 s until the owner acknowledges it or it closes, the pace that 08
(T-FSM-129) and 14 §7 already use. Each repeat is an event of its own, so the dedupe key does not
swallow it.

**Open while its cause stands.** An alert of the ladder closes when the ladder is DONE. An alert of
protection closes when the position is COVERED, or NONE with nothing left open. Both close when the
contract no longer trades; an alert of the ladder closes also at a takeover, but not the one that names an
order of the owner's own whose evidence has not come (08 T-FSM-280, T-FSM-295) or that is smaller than the
position (T-FSM-317), one of protection only at a takeover with TRG off. The one of T-FSM-317 closes as that
row says. **The alert of the net (13 §6)** never closes by a state, because the net distrusts the states: it
closes when its own facts show full cover or a flat position, at a takeover with TRG off, which sends its own
message, or when the contract no longer trades. The alert of T-FSM-363 closes when the feed of the position's instrument is
LIVE again or the position is flat. The one about the owner's buy of a short (13 §5c) closes when the trade has no short any more. A closed alert is not repeated. A message that the end or
the takeover itself raises, with quantity left or an entry that can still fill (the owner took the position
over, the owner's own order ended under "You manage", an entry filled again under such a policy, the session
closed), is sent once. A new cause is a new alert.

## 4. Destinations (REQ-ALR-004)

- **Telegram:** the owner starts pairing in Config → Connect (REQ-UI-041); the engine shows a one-time token
  valid 10 minutes; the owner sends `/start <token>` to the bot; the engine binds that chat ID
  to this install's owner. The chat ID is stored in the keychain.
- **Email:** SMTP settings in Config → Connect; a verification code is mailed and must be
  entered before the address receives alerts.
- **In-app:** always on; the inbox of §1a.
- **Additional recipients (REQ-ALR-008, D-18):** one owner per install, but the owner may
  enroll several receive-only recipients per channel (a second Telegram chat, other email
  addresses). Each is verified the same way before use, can be removed in one action, and can
  never send a command. The routing matrix in Config → Alerts lists each recipient per lane.
- **Channels:** Telegram, email and in-app are the only channels (ADR-0032).

## 5. Templates (REQ-ALR-005)

Templates are typed: each declares its fields (`money`, `pct`, `qty`, `contract`, `ts`,
`duration`, `status`, `text`). Rendering escapes per channel (Telegram HTML, email HTML,
plain text). Account numbers are masked to the last 4 digits.

```text
TPL order.entry.partial / Telegram
🟡 PARTIAL BUY [{env}{dry_badge}] · {contract_short}
Filled now {fill_qty} · Total {cum_filled}/{order_qty} @ {fill_px}
Working {remaining} · Protection {covered}/{owned}
{trade_ref} · {venue} ····{acct_last4} · {ts_et}

TPL protection.gap / Telegram + Email
🚨 PROTECTION GAP [{env}] · {contract_short}
Owned {owned} · Covered {covered} · Unprotected {uncovered}
Reason {reason_code} · {venue} ····{acct_last4}
The exit is NOT confirmed. Open Intellect → Positions now.

TPL trade.final / Email
Subject: [Intellect {env}] Trade final · {contract_short} · {net_signed}
Entry {first_fill_ts} · Last exit {last_fill_ts} · Held {hold}
Bought {buy_qty} @ VWAP {entry_vwap} · Sold {sell_qty} @ VWAP {exit_vwap}
Gross {gross} · Fees {fees} · NET {net} · {return_metric_label} {return_pct}
Plan {wealth_plan} · Receipt {receipt_ref} v{revision}
```

`{wealth_plan}` reads "none" when the trade has no plan (15 §4, ADR-0042).

## 6. Delivery rules (REQ-ALR-006)

- Dedupe: same `(event_id, channel, recipient, template_version)` is sent once, so every
  enrolled recipient gets the message (REQ-ALR-008).
- Distinct fills are never merged; repeated partial fills may be coalesced into one message
  only when the in-app record keeps every fill.
- Retries: backoff 1 s, 4 s, 16 s, 60 s, 300 s with jitter; then FAILED_PERMANENT.
- `SENT_TO_PROVIDER` means the provider accepted the message, not that the phone received it.
- Test messages (`COMMAND alerts.test`, 19) are labelled TEST.

## 7. V1 alert mapping (review H07)

V1's canonical alert steps (`backend/app/services/canonical_alerts.py`, read-only, 14 steps)
map to V2 keys as follows. The reviewer's 37-row template catalogue was not found in the V1
code; its source is the A1 Master v3.1 baseline, adopted in §8. The mapping names events only:
no V1 output is a test oracle (ADR-0026).

| V1 step | V2 key |
|---|---|
| `strategy_fired` | `strategy.approved` |
| `buy_submitted` | `order.entry.submitted` |
| `buy_filled` | `order.entry.filled` (and `order.entry.partial`) |
| `sell_placed` | `protection.working` |
| `sell_amended` | `protection.working` (with the change) |
| `shield_action` | `shield.action` |
| `sell_filled` | `order.exit.filled` |
| `trade_closed` | `trade.final` (and `trade.provisional`, `trade.revised`) |
| `orphan_protected` | `reconcile.mismatch` + EXTERNAL import (V2 never protects an orphan automatically, REQ-A-023) |
| `coverage_gap` | `protection.gap` |
| `disconnect` | `venue.disconnected` |
| `reconnect` | `venue.recovered` |
| `latency_breach` | `latency.breach` |
| `margin_genuine` | `order.entry.rejected` with reason `INSUFFICIENT_BUYING_POWER` |

## 8. Canonical event keys — A1 Master v3.1 §12.2 (third review item 2)

The 37 stages in the baseline (the Alert Templates sheet of the A1 Master v3.1 workbook) are the
**canonical V2 event keys**. The workbook is no longer in the tree; the tag
`pre-rescope-2026-12-23` holds it (ADR-0034). They are proposed V2 events, not existing V1
alerts. The short keys used in §3 above are retired aliases. The code uses the canonical keys: the in-app
path from M1 (§1a), Telegram and email from M6 (27). V1's 14 canonical steps
(`canonical_alerts.py`, §7) map into this list or the additions below (`latency_breach` → `engine.latency.breach.v1`); 19 of
the 37 have no V1 equivalent.

| # | Canonical key (template) | Severity | Previous V2 key | V1 step |
|---|---|---|---|---|
| 1 | `scanner.signal.fired.v1` (TPL-SCANNER-SIGNAL-FIRED) | INFO | vog.go / strategy.approved (scanner part) | strategy_fired |
| 2 | `strategy.signal.suppressed.v1` (TPL-STRATEGY-SIGNAL-SUPPRESSED) | INFO | strategy.suppressed, vog.no_go, vog.insufficient | — |
| 3 | `strategy.trade.plan_approved.v1` (TPL-STRATEGY-TRADE-PLAN_APPROVED) | INFO | strategy.approved | strategy_fired |
| 4 | `risk.preflight.rejected.v1` (TPL-RISK-PREFLIGHT-REJECTED) | WARNING | order.entry.rejected (preflight cause) | margin_genuine |
| 5 | `order.entry.submitted.v1` (TPL-ORDER-ENTRY-SUBMITTED) | INFO | order.entry.submitted | buy_submitted |
| 6 | `order.entry.accepted.v1` (TPL-ORDER-ENTRY-ACCEPTED) | INFO | — (new) | — |
| 7 | `order.entry.partial_fill.v1` (TPL-ORDER-ENTRY-PARTIAL_FILL) | INFO | order.entry.partial | buy_filled |
| 8 | `order.entry.filled.v1` (TPL-ORDER-ENTRY-FILLED) | INFO | order.entry.filled | buy_filled |
| 9 | `order.protection.obligation_created.v1` (TPL-ORDER-PROTECTION-OBLIGATION_CREATED) | INFO | — (new) | — |
| 10 | `order.protection.accepted.v1` (TPL-ORDER-PROTECTION-ACCEPTED) | INFO | protection.working | sell_placed |
| 11 | `order.target.triggered.v1` (TPL-ORDER-TARGET-TRIGGERED) | INFO | — (new) | — |
| 12 | `order.exit.partial_fill.v1` (TPL-ORDER-EXIT-PARTIAL_FILL) | INFO | order.exit.filled (partial) | sell_filled |
| 13 | `order.exit.filled.v1` (TPL-ORDER-EXIT-FILLED) | INFO | order.exit.filled | sell_filled |
| 14 | `order.cancel_replace.pending.v1` (TPL-ORDER-CANCEL_REPLACE-PENDING) | INFO | protection.working (change) | sell_amended |
| 15 | `order.cancelled.v1` (TPL-ORDER-CANCELLED) | INFO | order.entry.cancelled | — |
| 16 | `order.rejected.v1` (TPL-ORDER-REJECTED) | WARNING | order.entry.rejected | margin_genuine |
| 17 | `order.submission_unknown.v1` (TPL-ORDER-SUBMISSION_UNKNOWN) | CRITICAL | order.unknown | — |
| 18 | `spread.partial_leg_exposure.v1` (TPL-SPREAD-PARTIAL_LEG_EXPOSURE) | CRITICAL | spread.leg_exposure | — |
| 19 | `risk.shield.triggered.v1` (TPL-RISK-SHIELD-TRIGGERED) | CRITICAL | shield.action | shield_action |
| 20 | `risk.protection.coverage_gap.v1` (TPL-RISK-PROTECTION-COVERAGE_GAP) | CRITICAL | protection.gap | coverage_gap |
| 21 | `risk.daily_limit_reached.v1` (TPL-RISK-DAILY_LIMIT_REACHED) | WARNING | — (new) | — |
| 22 | `risk.emergency_flatten.requested.v1` (TPL-RISK-EMERGENCY_FLATTEN-REQUESTED) | CRITICAL | — (new) | — |
| 23 | `broker.disconnected.v1` (TPL-BROKER-DISCONNECTED) | CRITICAL | venue.disconnected | disconnect |
| 24 | `broker.recovered.v1` (TPL-BROKER-RECOVERED) | INFO | venue.recovered | reconnect |
| 25 | `marketdata.stale.v1` (TPL-MARKETDATA-STALE) | WARNING | marketdata.stale | — |
| 26 | `marketdata.recovered.v1` (TPL-MARKETDATA-RECOVERED) | INFO | marketdata.recovered | — |
| 27 | `trade.cycle.provisional_close.v1` (TPL-TRADE-CYCLE-PROVISIONAL_CLOSE) | INFO | trade.provisional | trade_closed |
| 28 | `trade.cycle.finalized.v1` (TPL-TRADE-CYCLE-FINALIZED) | INFO | trade.final | trade_closed |
| 29 | `trade.cycle.corrected.v1` (TPL-TRADE-CYCLE-CORRECTED) | WARNING | trade.revised | — |
| 30 | `wealth.plan.milestone.v1` (TPL-WEALTH-PLAN-MILESTONE) | INFO | wealth.milestone | — |
| 31 | `wealth.capital.discrepancy.v1` (TPL-WEALTH-CAPITAL-DISCREPANCY) | CRITICAL | — (new; wealth_drift invariant; names the plan and the environment, and says that automated entries on it are blocked, 16 §7) | — |
| 32 | `config.version.activated.v1` (TPL-CONFIG-VERSION-ACTIVATED) | INFO | config.applied | — |
| 33 | `config.version.rejected.v1` (TPL-CONFIG-VERSION-REJECTED) | WARNING | — (never raised: the page that asked gets the refusal with its reason, and nothing has changed, ADR-0058) | — |
| 34 | `security.broker_credential.revoked.v1` (TPL-SECURITY-BROKER_CREDENTIAL-REVOKED) | CRITICAL | — (new) | — |
| 35 | `engine.reconciliation.incomplete.v1` (TPL-ENGINE-RECONCILIATION-INCOMPLETE) | CRITICAL | reconcile.mismatch | orphan_protected |
| 36 | `engine.update.failed.v1` (TPL-ENGINE-UPDATE-FAILED) | WARNING | update.rolled_back | — |
| 37 | `report.session.summary.v1` (TPL-REPORT-SESSION-SUMMARY) | INFO | — (new) | — |

**V2 additions** (needed by the spec's safety rules, same naming scheme, added as versioned keys
as §12.2 allows):

| Key | Severity | Cause |
|---|---|---|
| `order.marketable_not_filled.v1` | CRITICAL | 17b L-26 |
| `order.orphan_intellect.v1` | CRITICAL | ADR-0011 §6 |
| `order.late_fill_after_resolution.v1` | CRITICAL | 08 T-FSM-161, T-FSM-255, T-FSM-312, T-FSM-367 |
| `risk.protection.replace_stuck.v1` | CRITICAL | REQ-PRT-016 |
| `risk.protection.sell_overlap.v1` | CRITICAL | REQ-PRT-018 |
| `trade.cycle.fill_after_terminal.v1` | CRITICAL | 08 T-FSM-138 |
| `trade.cycle.fill_after_final.v1` | CRITICAL | REQ-ACC-012 |
| `position.delivered_at_expiry.v1` | CRITICAL | REQ-ACC-013 |
| `spread.pin_risk.v1` | CRITICAL | 09 §5a |
| `engine.journal.flush_lag.v1` | CRITICAL | 20 invariants |
| `engine.latency.breach.v1` | WARNING | V1 step `latency_breach`; 03 §1 binding budget |
| `marketdata.history_incomplete.v1` | WARNING | REQ-MD-020; a top-up did not complete, or readiness is below the gate |
| `marketdata.history_recovered.v1` | INFO | REQ-MD-022; readiness back at the gate |
| `safety.halted.v1` | CRITICAL | REQ-SAF-002; a HALT-tier invariant fired |
| `safety.resumed.v1` | INFO | REQ-SAF-002; the owner's Resume command |
| `safety.degraded.v1` | WARNING | REQ-SAF-001; a block whose cause has no alert of its own, with scope and reason (§3, ADR-0058) |
| `strategy.live_approved.v1` | INFO | REQ-RSH-006; the owner's approval of one strategy version |
| `strategy.not_live_approved_entry_refused.v1` | INFO | REQ-RSH-006; `STRATEGY_NOT_LIVE_APPROVED` |
| `risk.size_below_one_contract.v1` | INFO | REQ-RSK-003; `SIZE_BELOW_ONE_CONTRACT` |
| `recorder.stopped.v1` | WARNING | REQ-RSH-002; the recorder stopped in a live-data session |
| `security.owner_password.recovered.v1` | CRITICAL | REQ-SEC-001; the password was set again with the recovery code (short key `owner.password_recovered`, ADR-0045) |
| `risk.protection.over_coverage.v1` | CRITICAL | REQ-PRT-003; working protection exceeds the open quantity (short key `protection.over`) |
| `engine.mode.started_safe.v1` | INFO | REQ-DRY-001; the engine started with live Auto Dry Run on (short key `mode.started_safe`) |
| `engine.mode.dry_run_changed.v1` | WARNING | REQ-DRY-002; a Dry Run switch changed (short key `mode.dry_run_changed`) |
| `engine.update.applied.v1` | INFO | REQ-REL-002; an update the owner started was installed (short key `update.applied`) |
| `engine.doctor.warning.v1` | WARNING | REQ-REL-009; a Doctor check reports WARN or FAIL (short key `doctor.warning`) |
| `engine.sleep.imminent.v1` | CRITICAL | REQ-REL-013, 25 §10; sleep announced while a position is open whose stops are engine-side (short key `system.sleep_imminent`) |
| `position.exit_not_closed.v1` | CRITICAL | REQ-PRT-011; an exit was decided and quantity is left (ADR-0041) |
| `position.owner_managed_at_expiry.v1` | CRITICAL | REQ-ACC-013; a position the owner manages is open in the liquidation window (ADR-0041) |
| `engine.stop.exposure_open.v1` | CRITICAL | REQ-REL-004; a planned stop ends with a position or an order open (short key `engine.stopped_with_exposure`, ADR-0044) |
| `engine.stop.unplanned.v1` | CRITICAL; WARNING when nothing was open | REQ-REL-013; the run before did not end by a planned stop (short key `engine.unplanned_stop`, ADR-0044) |
| `engine.instance_lock.lost.v1` | CRITICAL | REQ-REL-016; the lock file is no longer the one that the app holds (short key `engine.instance_lock_lost`, ADR-0056) |
| `engine.journal.log_set_aside.v1` | CRITICAL | 10 §4; a log of the database could not be read whole at a start (short key `journal.log_set_aside`, ADR-0056) |

The alert regression tests AT-01 … AT-36 are written out in 26 §3c, where AT-05 and AT-12 are
retired. They are the M6 alert acceptance suite and test behaviours, not single keys: which test
covers which key is mapped in the M6 task list (27). The seven keys added on 2026-12-23 are tested with their
requirements (T-SAF-001, T-SAF-002, T-RSH-006, T-RSK-003, T-RSH-002). The six keys added on
2026-12-24 (ADR-0037) are five short keys of §3 that had no canonical key and the warning
before sleep, whose short key `system.sleep_imminent` is, like the others, only the name §3
uses; their tests are mapped in the M6 task list with the others. The two keys of ADR-0041 are
tested with the exit path (26 §3, scenarios 82, 84, 88, 89 and 90), and the two keys of ADR-0044 with the
planned stop (scenarios 99 to 101).

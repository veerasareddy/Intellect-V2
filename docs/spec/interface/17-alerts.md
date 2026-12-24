# 17 — Alerts (Telegram and email)

Alerts observe the trading system; they never take part in it (REQ-ALR-003).

## 1. Flow

1. **Fact** — an authority commits a journal event (REQ-ALR-001).
2. **Policy** — Notify maps the event key to severity, lane, template and channels using the
   effective alert config version.
3. **Intent** — one alert intent per channel and recipient is written to `alert_outbox`
   (QUEUED) with a dedupe key `hash(event_id, channel, recipient, template_version)`.
4. **Delivery** — lane workers send with a 5 s timeout, rate limit and retry (08 alert FSM).
5. **Audit** — every attempt is stored with status, provider reference and error.

A full lane queue records SUPPRESSED(`LANE_FULL`) instead of waiting. A provider outage
causes retries with backoff; nothing upstream waits.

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
| `vog.go` | INFO | info | in-app, Telegram | a fill |
| `vog.no_go` | INFO | info | in-app (first per setup only) | — |
| `vog.insufficient` | INFO | info | in-app, Telegram | — |
| `order.entry.submitted` | INFO | trade | in-app, Telegram | a fill |
| `order.entry.partial` | INFO | trade | in-app, Telegram | full fill |
| `order.entry.filled` | INFO | trade | in-app, Telegram | — |
| `order.entry.rejected` | WARNING | trade | in-app, Telegram | — |
| `protection.working` | INFO | trade | in-app | — |
| `shield.action` | CRITICAL | critical | in-app, Telegram | that the exit filled |
| `order.exit.filled` | INFO | trade | in-app, Telegram | final P&L before fees |
| `trade.provisional` | INFO | trade | in-app | final |
| `trade.final` | INFO | trade | in-app, Telegram, email | — |
| `trade.revised` | WARNING | trade | in-app, email | — |
| `protection.gap` | CRITICAL | critical | in-app, Telegram, email | — |
| `protection.over` | CRITICAL | critical | in-app, Telegram, email | — |
| `order.unknown` | CRITICAL | critical | in-app, Telegram, email | rejection, or that the order is dead |
| `order.late_fill_after_resolution` | CRITICAL | critical | in-app, Telegram, email | that the earlier resolution was right |
| `mode.started_safe` | INFO | info | in-app, Telegram | that automated entries are running |
| `order.marketable_not_filled` | CRITICAL | critical | in-app, Telegram | that the order was rejected or will fill |
| `order.orphan_intellect` | CRITICAL | critical | in-app, Telegram, email | — |
| `protection.replace_stuck` | CRITICAL | critical | in-app, Telegram, email | that the position is protected |
| `protection.sell_overlap` | CRITICAL | critical | in-app, Telegram, email | that the excess was cancelled before confirmation |
| `trade.fill_after_terminal` | CRITICAL | critical | in-app, Telegram, email | a final P&L |
| `position.delivered_at_expiry` | CRITICAL | critical | in-app, Telegram, email | that the delivered position is managed |
| `spread.pin_risk` | CRITICAL | critical | in-app, Telegram | that assignment will or will not happen |
| `trade.fill_after_final` | CRITICAL | critical | in-app, Telegram, email | that the earlier receipt changed |
| `venue.disconnected` | CRITICAL | critical | in-app, Telegram, email | — |
| `venue.recovered` | INFO | critical | in-app, Telegram | recovery before reconciliation completes |
| `reconcile.mismatch` | CRITICAL | critical | in-app, Telegram, email | — |
| `spread.leg_exposure` | CRITICAL | critical | in-app, Telegram, email | — |
| `latency.breach` | WARNING | critical | in-app | — |
| `journal.flush_lag` | CRITICAL | critical | in-app, Telegram | — |
| `marketdata.stale` | WARNING | info | in-app | — |
| `marketdata.recovered` | INFO | info | in-app | — |
| `mode.dry_run_changed` | WARNING | info | in-app, Telegram | — |
| `config.applied` | INFO | info | in-app | — |
| `config.rejected` | WARNING | info | in-app | — |
| `wealth.milestone` | INFO | info | in-app, email | — |
| `update.applied` | INFO | info | in-app | — |
| `update.rolled_back` | WARNING | info | in-app, email | — |
| `doctor.warning` | WARNING | info | in-app | — |
| `system.sleep_imminent` | CRITICAL | critical | in-app, Telegram, email | that stops and shields keep running while the computer sleeps |
| `safety.halted` | CRITICAL | critical | in-app, Telegram, email | that it will clear by itself; only the owner's Resume ends it |
| `safety.resumed` | INFO | critical | in-app, Telegram | that every block is gone; the state that follows is named |
| `safety.degraded` | WARNING | info | in-app | that every entry is blocked; the scope is named |
| `strategy.live_approved` | INFO | info | in-app, Telegram | that live entries are on; Go Live is separate (16 §4a) |
| `strategy.not_live_approved_entry_refused` | INFO | info | in-app (digest) | that an order was sent |
| `risk.size_below_one_contract` | INFO | info | in-app (digest) | a fault; no trade is a correct outcome |
| `recorder.stopped` | WARNING | info | in-app, Telegram | that trading is affected |

When Dry Run is on, every operational alert gets the 🧪 DRY RUN badge (REQ-DRY-006).

The safety, approval, sizing and recorder keys come from the states added on 2026-12-23:

| Key | Raised when | Source |
|---|---|---|
| `safety.halted` | A HALT-tier invariant fired and the HALTED state latched; the message names the cause | REQ-SAF-002, 16 §7 |
| `safety.resumed` | The owner's re-authenticated Resume command was accepted | REQ-SAF-002 |
| `safety.degraded` | The safety state changed from NORMAL to DEGRADED; the message names the scope and the reason | REQ-SAF-001, REQ-SAF-003 |
| `strategy.live_approved` | The owner approved one strategy version for live entries; the message names the version | REQ-RSH-006, 16 §8 |
| `strategy.not_live_approved_entry_refused` | A live entry of a version without approval was refused with `STRATEGY_NOT_LIVE_APPROVED`; the version keeps running in Dry Run | REQ-RSH-006 |
| `risk.size_below_one_contract` | Sizing rounded down to less than one contract and the Decision ended as NO_TRADE with `SIZE_BELOW_ONE_CONTRACT` | REQ-RSK-003 |
| `recorder.stopped` | The recorder stopped writing during a session with live market data; the message names the reason | REQ-RSH-002, REQ-MD-024 |
| `system.sleep_imminent` | The operating system announced sleep while a position is open whose stops are engine-side; the message names each such position (added 2026-12-24, ADR-0037) | REQ-REL-013, 25 §10 |

`strategy.approved` is a different event: the signal pipeline accepted a setup. It says nothing
about the owner's live approval.

## 4. Destinations (REQ-ALR-004)

- **Telegram:** the owner starts pairing in Config → Connect (REQ-UI-041); the engine shows a one-time token
  valid 10 minutes; the owner sends `/start <token>` to the bot; the engine binds that chat ID
  to this install's owner. The chat ID is stored in the keychain.
- **Email:** SMTP settings in Config → Connect; a verification code is mailed and must be
  entered before the address receives alerts.
- **In-app:** always on; persisted inbox with read and acknowledge states.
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
alerts. The short keys used in §3 above are retired aliases; milestone M6 implements the
canonical keys (27). V1's 14 canonical steps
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
| 15 | `order.cancelled.v1` (TPL-ORDER-CANCELLED) | INFO | — (new) | — |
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
| 31 | `wealth.capital.discrepancy.v1` (TPL-WEALTH-CAPITAL-DISCREPANCY) | CRITICAL | — (new; wealth_drift invariant) | — |
| 32 | `config.version.activated.v1` (TPL-CONFIG-VERSION-ACTIVATED) | INFO | config.applied | — |
| 33 | `config.version.rejected.v1` (TPL-CONFIG-VERSION-REJECTED) | WARNING | config.rejected | — |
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
| `order.late_fill_after_resolution.v1` | CRITICAL | 08 T-FSM-161 |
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
| `safety.degraded.v1` | WARNING | REQ-SAF-001; NORMAL to DEGRADED with scope and reason |
| `strategy.live_approved.v1` | INFO | REQ-RSH-006; the owner's approval of one strategy version |
| `strategy.not_live_approved_entry_refused.v1` | INFO | REQ-RSH-006; `STRATEGY_NOT_LIVE_APPROVED` |
| `risk.size_below_one_contract.v1` | INFO | REQ-RSK-003; `SIZE_BELOW_ONE_CONTRACT` |
| `recorder.stopped.v1` | WARNING | REQ-RSH-002; the recorder stopped in a live-data session |
| `risk.protection.over_coverage.v1` | CRITICAL | REQ-PRT-003; working protection exceeds the open quantity (short key `protection.over`) |
| `engine.mode.started_safe.v1` | INFO | REQ-DRY-001; the engine started with live Auto Dry Run on (short key `mode.started_safe`) |
| `engine.mode.dry_run_changed.v1` | WARNING | REQ-DRY-002; a Dry Run switch changed (short key `mode.dry_run_changed`) |
| `engine.update.applied.v1` | INFO | REQ-REL-002; an update the owner started was installed (short key `update.applied`) |
| `engine.doctor.warning.v1` | WARNING | REQ-REL-009; a Doctor check reports WARN or FAIL (short key `doctor.warning`) |
| `engine.sleep.imminent.v1` | CRITICAL | REQ-REL-013, 25 §10; sleep announced while a position is open whose stops are engine-side (short key `system.sleep_imminent`) |

The alert regression tests AT-01 … AT-36 are written out in 26 §3c, where AT-05 and AT-12 are
retired. They are the M6 alert acceptance suite and test behaviours, not single keys: which test
covers which key is mapped in the M6 task list (27). The seven keys added on 2026-12-23 are tested with their
requirements (T-SAF-001, T-SAF-002, T-RSH-006, T-RSK-003, T-RSH-002). The six keys added on
2026-12-24 (ADR-0037) are five short keys of §3 that had no canonical key and the warning
before sleep, whose short key `system.sleep_imminent` is, like the others, only the name §3
uses; their tests are mapped in the M6 task list with the others.

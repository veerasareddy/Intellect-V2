# 17 — Alerts (Telegram and email)

Alerts observe the trading system; they never take part in it (REQ-ALR-003).

## 1. Flow

1. **Fact** — an authority commits a journal event (REQ-ALR-001).
2. **Policy** — Notify maps the event key to severity, lane, template and channels using the
   effective alert config version.
3. **Intent** — one alert intent per channel is written to `alert_outbox` (QUEUED) with a
   dedupe key `hash(event_id, channel, template_version)`.
4. **Delivery** — lane workers send with a 5 s timeout, rate limit and retry (08 alert FSM).
5. **Audit** — every attempt is stored with status, provider reference and error.

A full lane queue records SUPPRESSED(`LANE_FULL`) instead of waiting. A provider outage
causes retries with backoff; nothing upstream waits.

## 2. Lanes (REQ-ALR-002)

| Lane | Queue size | Workers | Rate limit | Contents |
|---|---|---|---|---|
| critical | 256 | 2 | 30/min per channel | Coverage gaps, unknown orders, disconnects, reconcile mismatch, journal lag |
| trade | 1,024 | 2 | 20/min per channel | Entries, fills, protection, exits, receipts |
| info | 1,024 | 1 | 10/min per channel; scanner events digested every 60 s | Signals, decisions, config, wealth, updates |

## 3. Catalogue (REQ-ALR-007)

| Event key | Severity | Lane | Default channels | Must not claim |
|---|---|---|---|---|
| `strategy.approved` | INFO | info | in-app | that an order was placed |
| `strategy.suppressed` | INFO | info | in-app (digest) | — |
| `vog.go` | INFO | info | in-app, Telegram | a fill |
| `vog.no_go` | INFO | info | in-app (first per setup only) | — |
| `vog.insufficient` | WARNING | info | in-app, Telegram | — |
| `order.entry.submitted` | INFO | trade | in-app, Telegram | a fill |
| `order.entry.partial` | INFO | trade | in-app, Telegram | full fill |
| `order.entry.filled` | INFO | trade | in-app, Telegram | — |
| `order.entry.rejected` | WARNING | trade | in-app, Telegram | — |
| `protection.working` | INFO | trade | in-app | — |
| `shield.action` | WARNING | trade | in-app, Telegram | that the exit filled |
| `order.exit.filled` | INFO | trade | in-app, Telegram | final P&L before fees |
| `trade.provisional` | INFO | trade | in-app | final |
| `trade.final` | INFO | trade | in-app, Telegram, email | — |
| `trade.revised` | WARNING | trade | in-app, email | — |
| `protection.gap` | CRITICAL | critical | in-app, Telegram, email | — |
| `protection.over` | CRITICAL | critical | in-app, Telegram, email | — |
| `order.unknown` | CRITICAL | critical | in-app, Telegram, email | rejection |
| `venue.disconnected` | CRITICAL | critical | in-app, Telegram, email | — |
| `venue.recovered` | INFO | critical | in-app, Telegram | recovery before reconciliation completes |
| `reconcile.mismatch` | CRITICAL | critical | in-app, Telegram, email | — |
| `spread.leg_exposure` | CRITICAL | critical | in-app, Telegram, email | — |
| `latency.breach` | WARNING | critical | in-app | — |
| `journal.fsync_lag` | CRITICAL | critical | in-app, Telegram | — |
| `marketdata.stale` | WARNING | info | in-app | — |
| `marketdata.recovered` | INFO | info | in-app | — |
| `mode.dry_run_changed` | WARNING | info | in-app, Telegram | — |
| `config.applied` | INFO | info | in-app | — |
| `config.rejected` | WARNING | info | in-app | — |
| `wealth.milestone` | INFO | info | in-app, email | — |
| `update.applied` | INFO | info | in-app | — |
| `update.rolled_back` | WARNING | info | in-app, email | — |
| `doctor.warning` | WARNING | info | in-app | — |

When Dry Run is on, every operational alert gets the 🧪 DRY RUN badge (REQ-DRY-006).

## 4. Destinations (REQ-ALR-004)

- **Telegram:** the owner starts pairing in Config → Alerts; the engine shows a one-time token
  valid 10 minutes; the owner sends `/start <token>` to the bot; the engine binds that chat ID
  to this install's owner. The chat ID is stored in the keychain.
- **Email:** SMTP settings in Config → Alerts; a verification code is mailed and must be
  entered before the address receives alerts.
- **In-app:** always on; persisted inbox with read and acknowledge states.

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
Gross {gross} · Fees {fees} · NET {net} · Return {return_pct}
Plan {wealth_plan} · Receipt {receipt_ref} v{revision}
```

## 6. Delivery rules (REQ-ALR-006)

- Dedupe: same `(event_id, channel, template_version)` is sent once.
- Distinct fills are never merged; repeated partial fills may be coalesced into one message
  only when the in-app record keeps every fill.
- Retries: backoff 1 s, 4 s, 16 s, 60 s, 300 s with jitter; then FAILED_PERMANENT.
- `SENT_TO_PROVIDER` means the provider accepted the message, not that the phone received it.
- Test messages (`POST /v1/alerts/test`) are labelled TEST.

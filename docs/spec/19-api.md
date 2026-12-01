# 19 — API

The engine exposes REST commands and queries plus **one** WebSocket. The UI is the only
client. The API binds to `127.0.0.1:8710` (REQ-SEC-002).

## 1. Conventions

- **One endpoint, one responsibility, one owner, one contract test** (REQ-API-002).
- **Commands** (`POST`, `PUT`, `PATCH`, `DELETE`) carry headers `X-Command-Id` (UUIDv7) and
  `X-Idempotency-Key`. Answer: `202 {"command_id": …}` when accepted, or
  `4xx {"reason_code", "message", "evidence"}` when refused (REQ-API-001). The outcome
  (fill, reject, applied) arrives on the WebSocket.
- A repeated idempotency key returns the original answer and has no second effect
  (REQ-A-017).
- **Queries** (`GET`) read projections only (REQ-API-003).
- Handlers are thin: authenticate → validate shape → send one typed message to one owner →
  return. Business rules live in the owner, not the handler.
- Money and prices are decimal strings; quantities are integers; times are `ts_ns` integers
  (UTC) plus ISO strings for display.
- Versioned path prefix `/v1`. Breaking changes create `/v2` routes; the contract version is
  returned by `GET /v1/system/version` and checked by the UI on connect.

Error envelope:

```json
{ "reason_code": "VOG_INSUFFICIENT_DATA",
  "message": "VOG has 142 of 200 required bars for SPXW:SPX:20261112:5900:C",
  "evidence": { "bars": 142, "required": 200, "contract": "SPXW:SPX:20261112:5900:C" } }
```

HTTP status mapping: 400 invalid shape, 401 not logged in, 403 CSRF or fence, 404 unknown ID,
409 conflict (instrument switch, state changed), 422 business refusal (reason code), 423
blocked by mode (HALTED, EXIT_ONLY, RTH restart), 503 owner component not ready.

## 2. Endpoints

| Endpoint | Owner | Responsibility | Test |
|---|---|---|---|
| `POST /v1/owner` | api (session) | Create the owner account on first run | T-API-001 |
| `POST /v1/session` | api (session) | Log in | T-API-002 |
| `DELETE /v1/session` | api (session) | Log out | T-API-003 |
| `PUT /v1/owner/totp` | api (session) | Enable or disable TOTP | T-API-004 |
| `GET /v1/system/status` | engine | Return engine, mode and readiness summary | T-API-005 |
| `GET /v1/system/version` | engine | Return build and contract version | T-API-006 |
| `POST /v1/system/restart` | engine supervisor | Restart the engine (RTH blackout unless confirmed) | T-API-007 |
| `POST /v1/system/shutdown` | engine supervisor | Shut down cleanly | T-API-008 |
| `GET /v1/mode` | ModeController | Return environment, Dry Run and kill switch | T-API-009 |
| `PUT /v1/mode/environment` | ModeController | Switch paper or live | T-API-010 |
| `PUT /v1/mode/dry-run` | ModeController | Set Dry Run for one environment | T-API-011 |
| `PUT /v1/mode/kill-switch` | ModeController | Engage or release the kill switch | T-API-012 |
| `GET /v1/venues` | venue registry | List brokers with connection state | T-API-013 |
| `POST /v1/venues/{venue}/link` | venue registry | Store credentials in the OS keychain | T-API-014 |
| `DELETE /v1/venues/{venue}/link` | venue registry | Remove stored credentials | T-API-015 |
| `POST /v1/venues/{venue}/connect` | venue adapter | Open the broker session | T-API-016 |
| `POST /v1/venues/{venue}/disconnect` | venue adapter | Close the broker session | T-API-017 |
| `GET /v1/venues/{venue}/accounts` | venue adapter | Return accounts with balances | T-API-018 |
| `PUT /v1/routing` | ConfigAuthority | Set the one data venue and the one execution venue, used for every instrument (ADR-0021) | T-API-019 |
| `GET /v1/market/quotes` | MarketHub | Return underlying quotes for `?symbols=` | T-API-020 |
| `GET /v1/market/expiries/{symbol}` | MarketHub | Return the expiry list | T-API-021 |
| `GET /v1/market/chain/{symbol}` | MarketHub | Return the chain with Greeks for `?expiry=` | T-API-022 |
| `GET /v1/market/bars/{contract_id}` | MarketHub | Return bars for `?tf=&sessions=` | T-API-023 |
| `GET /v1/market/feed-health` | MarketHub | Return feed quality per instrument | T-API-024 |
| `GET /v1/market/intelligence` | MarketHub | Return the option intelligence of one watched instrument for `?symbol=` (REQ-MD-010, REQ-UI-055) | T-API-116 |
| `GET /v1/market/strikes` | MarketHub | Return the strikes of one instrument for `?symbol=` (D-37) | T-API-117 |
| `GET /v1/market/context` | MarketHub | Return the market context of one instrument for `?symbol=` (D-37) | T-API-118 |
| `PUT /v1/market/focus` | MarketHub | Switch the trading instrument (409 with conflicts) | T-API-025 |
| `GET /v1/tracking/market-context/{symbol}` | MarketHub | Return the market-context strip for one instrument | T-API-026 |
| `POST /v1/orders/preflight` | AccountAuthority | Run checks and issue a single-use preflight token | T-API-029 |
| `POST /v1/orders` | AccountAuthority | Place one single-leg order | T-API-030 |
| `PATCH /v1/orders/{order_id}` | AccountAuthority | Modify price or quantity of one order | T-API-031 |
| `DELETE /v1/orders/{order_id}` | AccountAuthority | Cancel one order | T-API-032 |
| `POST /v1/orders/cancel-all` | AccountAuthority | Cancel every working order | T-API-033 |
| `POST /v1/orders/{order_id}/owner-resolution` | AccountAuthority | Record the owner's acknowledgement or off-platform resolution of one UNKNOWN order | T-API-094 |
| `GET /v1/orders/{order_id}/trace` | api (projection) | Return one order's OrderTrace from displayed quote to UI state | T-API-095 |
| `POST /v1/spreads/preflight` | AccountAuthority | Check a combo and issue a preflight token | T-API-034 |
| `POST /v1/spreads` | AccountAuthority | Place one spread as a native combo | T-API-035 |
| `POST /v1/spreads/{trade_id}/close` | AccountAuthority | Close one spread | T-API-036 |
| `GET /v1/spreads` | projector | Return open spreads with legs | T-API-059 |
| `GET /v1/spreads/closed` | projector | Return closed spreads with receipts | T-API-060 |
| `GET /v1/positions` | projector | Return positions with protection state | T-API-037 |
| `POST /v1/positions/{exposure_key}/limit-exit` | AccountAuthority | Exit one position with a limit order | T-API-038 |
| `POST /v1/positions/{exposure_key}/flatten` | AccountAuthority | Exit one position at market via the ladder | T-API-039 |
| `POST /v1/positions/flatten-all` | AccountAuthority | Exit every position | T-API-040 |
| `PUT /v1/positions/{exposure_key}/policy` | AccountAuthority | Set the management policy of one position | T-API-041 |
| `GET /v1/trades` | projector | Return the filtered single-leg trade list | T-API-042 |
| `GET /v1/trades/{trade_id}` | projector | Return one trade | T-API-043 |
| `GET /v1/trades/{trade_id}/timeline` | projector | Return one trade's journal events in order | T-API-044 |
| `GET /v1/trades/{trade_id}/study` | projector | Return one closed single-leg trade's study (REQ-UI-054) | T-API-115 |
| `GET /v1/receipts/{receipt_id}` | projector | Return one receipt with every revision | T-API-045 |
| `GET /v1/portfolio/summary` | projector | Return per-broker balances with today's P&L | T-API-046 |
| `GET /v1/portfolio/growth` | projector | Return the account growth series | T-API-047 |
| `GET /v1/wealth/plans` | projector | Return plans with current state | T-API-048 |
| `GET /v1/wealth/plans/{plan}/ladder` | projector | Return one plan's weekly ladder | T-API-049 |
| `GET /v1/wealth/plans/{plan}/journal` | projector | Return one plan's postings | T-API-050 |
| `PUT /v1/wealth/active-plan` | AccountAuthority | Select the active plan | T-API-051 |
| `POST /v1/wealth/withdrawals` | AccountAuthority | Record a withdrawal | T-API-052 |
| `POST /v1/wealth/adjustments` | AccountAuthority | Record an audited adjustment, reset or repair | T-API-053 |
| `GET /v1/scanners` | SignalEngine read model | Return scanners and OSS with live status | T-API-054 |
| `GET /v1/decisions` | projector | Return the filtered decision log | T-API-055 |
| `GET /v1/decisions/{decision_id}` | projector | Return one decision with gate detail | T-API-056 |
| `GET /v1/stats/single` | projector | Return single-leg actionable statistics for `?range=&book=` | T-API-057 |
| `GET /v1/stats/spreads` | projector | Return spread statistics for `?range=&book=` | T-API-058 |
| `GET /v1/dashboard/summary` | projector | Return the Health page readiness and today summary | T-API-061 |
| `GET /v1/config/schema` | ConfigAuthority | Return the field manifest | T-API-064 |
| `GET /v1/config/{section}` | ConfigAuthority | Return effective values with version | T-API-065 |
| `PUT /v1/config/{section}/draft` | ConfigAuthority | Save a draft | T-API-066 |
| `POST /v1/config/{section}/validate` | ConfigAuthority | Validate a draft | T-API-067 |
| `POST /v1/config/{section}/apply` | ConfigAuthority | Apply a validated draft as a new version | T-API-068 |
| `POST /v1/config/{section}/rollback` | ConfigAuthority | Roll back to an earlier version | T-API-069 |
| `GET /v1/config/{section}/versions` | ConfigAuthority | Return version history with diffs | T-API-070 |
| `GET /v1/config/export` | ConfigAuthority | Export a signed config bundle | T-API-071 |
| `POST /v1/config/import` | ConfigAuthority | Import a signed config bundle as drafts | T-API-072 |
| `GET /v1/studio/catalogue` | ConfigAuthority | Return the versioned rule catalogue the builder is generated from | T-API-098 |
| `GET /v1/studio/definitions` | ConfigAuthority | Return definitions filtered by `?kind=&state=` with quota use | T-API-099 |
| `GET /v1/studio/definitions/{id}` | ConfigAuthority | Return one definition with its versions and lifecycle history | T-API-100 |
| `POST /v1/studio/definitions` | ConfigAuthority | Create a blank or template-based DRAFT with a new immutable id | T-API-101 |
| `POST /v1/studio/definitions/{id}/duplicate` | ConfigAuthority | Copy a definition into a new DRAFT with a new id | T-API-102 |
| `PUT /v1/studio/definitions/{id}/draft` | ConfigAuthority | Save an edit of the draft body | T-API-103 |
| `PATCH /v1/studio/definitions/{id}/name` | ConfigAuthority | Rename the display name without changing the plan | T-API-104 |
| `DELETE /v1/studio/definitions/{id}/draft` | ConfigAuthority | Discard the draft saved beside an applied definition | T-API-119 |
| `POST /v1/studio/definitions/{id}/validate` | ConfigAuthority | Validate a draft against catalogue, references, quotas and slot capacity | T-API-105 |
| `POST /v1/studio/definitions/{id}/preview` | research (read-only replay) | Replay a validated draft over recorded bars, read-only | T-API-106 |
| `POST /v1/studio/definitions/{id}/apply` | ConfigAuthority | Apply a validated, previewed draft as the next version and swap the plan | T-API-107 |
| `POST /v1/studio/definitions/{id}/pause` | ConfigAuthority | Pause a definition (Disable) | T-API-108 |
| `POST /v1/studio/definitions/{id}/resume` | ConfigAuthority | Resume a paused definition | T-API-109 |
| `GET /v1/studio/definitions/{id}/dependencies` | ConfigAuthority | Return what a delete would affect with a DependencyToken | T-API-110 |
| `DELETE /v1/studio/definitions/{id}` | ConfigAuthority | Retire (delete) a definition, bound to a DependencyToken | T-API-111 |
| `POST /v1/studio/definitions/{id}/restore` | ConfigAuthority | Restore an archived definition as a new DRAFT | T-API-112 |
| `POST /v1/studio/definitions/{id}/purge` | ConfigAuthority | Purge a never-applied definition when `can_purge` holds | T-API-113 |
| `GET /v1/studio/retirements/{retirement_id}` | ConfigAuthority | Return the phase, attempts and last error of one delete or pause | T-API-114 |
| `GET /v1/alerts/inbox` | notify | Return in-app alerts | T-API-073 |
| `POST /v1/alerts/{alert_id}/ack` | notify | Acknowledge one alert | T-API-074 |
| `POST /v1/alerts/telegram/pair` | notify | Start Telegram pairing with a one-time token | T-API-075 |
| `POST /v1/alerts/email/verify` | notify | Verify the email address with a code | T-API-076 |
| `POST /v1/alerts/recipients` | notify | Enroll one receive-only recipient for verification | T-API-096 |
| `DELETE /v1/alerts/recipients/{recipient_id}` | notify | Remove one recipient | T-API-097 |
| `POST /v1/alerts/test` | notify | Send a TEST message to one channel | T-API-077 |
| `GET /v1/alerts/deliveries` | notify | Return the delivery audit | T-API-078 |
| `GET /v1/health` | engine | Return the health summary | T-API-079 |
| `GET /v1/health/invariants` | engine | Return invariant values with tiers | T-API-080 |
| `GET /v1/health/latency` | engine | Return histograms per stage and venue | T-API-081 |
| `POST /v1/doctor/run` | Doctor | Run Doctor checks | T-API-082 |
| `GET /v1/doctor` | Doctor | Return the last Doctor report | T-API-083 |
| `POST /v1/backups` | store | Create a backup | T-API-084 |
| `GET /v1/backups` | store | List backups | T-API-085 |
| `POST /v1/backups/{backup_id}/restore` | store | Restore one backup | T-API-086 |
| `POST /v1/support-bundle` | engine | Build a redacted support bundle | T-API-087 |
| `GET /v1/updates` | updater | Return update status | T-API-088 |
| `PUT /v1/updates/channel` | updater | Choose the release channel | T-API-089 |
| `POST /v1/updates/apply` | updater | Apply the downloaded update in the next safe window | T-API-090 |
| `GET /v1/content-packs` | ConfigAuthority | List installed and available content packs | T-API-091 |
| `POST /v1/content-packs/{pack_id}/import` | ConfigAuthority | Import one signed content pack as drafts | T-API-092 |
| `WS /v1/live` | api (fan-out) | Stream topic snapshots and deltas | T-API-093 |

## 3. Key payloads

### Preflight and place order

`POST /v1/orders/preflight`

```json
{ "venue": "ibkr", "account": "DU1234567", "contract": "SPXW:SPX:20261112:5900:C",
  "side": "BUY", "qty": 10, "type": "LMT", "limit_px": "4.00",
  "target": { "enabled": true, "pct": "0.25" } }
```

`200`

```json
{ "token": "pf_01JD…", "expires_ts_ns": 1762960000000000000,
  "checks": [
    { "name": "venue_ready", "result": "PASS" },
    { "name": "fat_finger", "result": "PASS", "values": { "limit": "4.00", "mid": "4.05" } },
    { "name": "max_qty", "result": "PASS", "values": { "qty": 10, "max": 50 } },
    { "name": "tick_grid", "result": "PASS", "values": { "tick": "0.10" } } ],
  "route": { "manual_route": "ACCOUNT", "destination": "ibkr:paper:DU…4567", "real_money": false },
  "warnings": [],
  "can_submit": true,
  "summary": { "cost": "4000.00", "target_px": "5.00" } }
```

`POST /v1/orders` with `{ …same fields…, "preflight_token": "pf_01JD…" }` or
`"quick": true` → `202 { "command_id": "01JD…", "trade_id": "01JD…", "order_id": "01JD…" }`.
A token is single-use, expires after `manual.preflight_token_ttl_s` (10 s), and is bound to
venue, account, environment, contract, side, quantity, type, limit, the quote snapshot it was
checked against, the config version and the mode version (REQ-API-006); any mismatch returns
`422 PREFLIGHT_TOKEN_INVALID` with the field that changed.

**Dispatch-time re-check (REQ-API-009, review H04).** A token proves the owner saw the checks;
it is not permission to skip them. Immediately before the order record is written, the
AccountAuthority re-runs every mandatory gate against current state: risk rails and buying
power, capacity and open-position count, fat-finger band against the current quote, quote
qualification (REQ-MD-015), venue readiness and capability, kill switch and mode, management
policy. A failure refuses the order with its reason code; nothing is sent. `quick: true`
skips only the token and the UI confirmation; it never skips a gate.

`POST /v1/orders/{order_id}/owner-resolution`
`{ "kind": "ACKNOWLEDGE_RISK" | "OFF_PLATFORM_RESOLVED", "reauth": {…}, "ack_text": "…",
"broker_reference": "…", "note": "…" }` is accepted only for an order in UNKNOWN (or
UNKNOWN_OWNER_ACKNOWLEDGED for the second kind) after a fresh password (and TOTP) check.
`ack_text` must repeat the worst-case exposure the engine shows. Neither kind releases a
reservation: ACKNOWLEDGE_RISK keeps everything; OFF_PLATFORM_RESOLVED ends the order and starts a
LATE_FILL_WATCH that keeps quarantine and worst-case risk until the venue reports the order itself
terminal, or the contract has expired with a matching post-expiry position; fill history alone never
ends it
(08 §Order T-FSM-160 … 162, REQ-A-026).

### Dry Run

`PUT /v1/mode/dry-run` `{ "environment": "live", "enabled": false, "confirm": true }`.
Missing `enabled` → `400`. Missing `confirm` when turning live dry run off → `422
CONFIRMATION_REQUIRED`.

### Instrument switch

`PUT /v1/market/focus` `{ "symbol": "SPY" }` → `200` or

```json
{ "reason_code": "SWITCH_CONFLICT", "message": "Open exposure on SPX",
  "evidence": { "previous": "SPX", "positions": ["ibkr:paper:DU…:SPXW:SPX:20261112:5900:C"],
                "working_orders": 1 } }
```

with status `409`. Repeat with `"confirm": true` to switch; protection stays pinned.

### Config apply

`POST /v1/config/shields/apply` `{ "draft_version": 43 }` →
`202 { "command_id": … }`, then on the WebSocket `config` topic:
`{ "section": "shields", "version": 43, "state": "APPLIED", "effective_ts_ns": … }` or
`{ "state": "REJECTED", "reason_code": "CONFIG_VALIDATION_FAILED", "evidence": { … } }`.

### Scanner and Strategy Studio (REQ-STU-001 … 022)
All commands carry `X-Command-Id` and `X-Idempotency-Key`; each answers `202 {"command_id"}` or
`4xx {"reason_code","message","evidence"}`, and the outcome arrives on the `studio` topic.
**Scanner definition body** (`kind` is `UNDERLYING` or `OSS`; the catalogue names every `type`):
```json
{ "kind": "UNDERLYING", "name": "My SPX momentum", "catalogue_version": 7,
  "instrument": "SPX", "timeframe": "5m", "direction": "CALL",
  "condition": { "group": "ALL", "members": [
    { "type": "ema_cross", "fast": 8, "slow": 21, "direction": "above" },
    { "type": "rsi_threshold", "period": 14, "min": 55 },
    { "type": "adx_threshold", "period": 14, "min": 20 } ] } }
```
**Strategy definition body** (the §4 lane fields, with ids):
```json
{ "kind": "STRATEGY", "name": "SPX momentum calls", "catalogue_version": 7,
  "scanner_ids": ["sc_7f3k2q4m"], "scanner_selector": { "name_contains": "SPX momentum" },
  "direction": "CALL", "instrument": "SPX", "target_delta": "0.30", "shield": "DAY",
  "target_pct": "0.25", "wealth_plan": "WM235K", "time_zone": "America/New_York",
  "trade_windows": ["09:35-15:30"], "cooldown_minutes": 15, "max_concurrent": 1,
  "vog": { }, "execution": { "venue": "ibkr", "instrument": "SPX" } }
```
`scanner_selector` is accepted on a draft and is **resolved to `scanner_ids` by validate**; the
stored version holds the resolved list only (12 §9.3).
**Validate** `POST …/validate {"draft_version": 4}` → `202`, then on `studio`:
`{"id":"st_m2x9d1ab","draft_version":4,"state":"VALIDATED","resolved_scanner_ids":["sc_7f3k2q4m"],"warmup_bars":{"sc_7f3k2q4m":34},"slot_use":{"current":61,"adds":8,"limit":95},"draft_hash":"9f1c…"}`
or `{"state":"REJECTED","reason_code":"RULE_PARAMETER_INVALID","evidence":{"path":"condition.members[1].min","allowed":"0–100","got":155}}`.
**Preview** `POST …/preview` (no body; it runs the draft saved beside the definition, or the applied version when there is none) → `200` with the result:
`{"engine":"REPLAY","label":"SIMULATED · …","kind":"SCANNER|STRATEGY","draft_hash":"9f1c…","sessions":5,"from":…,"to":…,"counts":[{"key":"moments","count":815},…],"samples":[{"at":…,"outcome":"SIGNAL|ENTRY|BYPASSED|OUTSIDE_WINDOW|COOLING|ONLY_IF_FAILED|ONLY_IF_SKIPPED|NO_STRIKE|NO_GO_WAIT|NO_GO|INSUFFICIENT_DATA","scanner":"…","contract":"…","strike":…,"premium":…,"gates":[{"name":"signal|only_if|confirm","verdict":"PASS|FAIL|SKIP","recorded":[{"path":[0],"on":"…","frame":"2m","type":"…","result":"PASS|FAIL|SKIP|NOT_EVALUATED","reason":"CODE: text"}],"note":"bars:150/200"}]}],"samples_total":78,"skipped":[{"code":"INSUFFICIENT_BARS","count":3}],"conditions":[{"gate":"signal","path":[0],"type":"…","on":"…","frame":"2m","pass":14,"fail":615,"skip":0,"not_evaluated":0}],"notes":["…"]}`.
`counts` for a scanner are `moments` (judged), `passed` (every condition true), `cooled` (held back by its cooldown) and `fired`; for a strategy they are `heard` and the number of signals that ended in each outcome. A scanner is judged at every close of its smallest time frame, on completed bars only; it fires at most one strike per direction, the one nearest the middle of its premium band, with its cooldown per contract (REQ-SIG-003). A strategy takes each signal through the trade window, cooling, Only-if, strike selection, the wait after a NO-GO and VOG with its data rules and bypass, in that order (REQ-SIG-006); the limit on open trades is not judged. A condition the engine cannot judge on that chart is SKIP with a reason code, never PASS (`INSUFFICIENT_BARS`, `STALE`, `NO_BARS`, `NO_VALUE`, `NO_VOLUME`, `FRAME_NOT_BUILT`, `NOT_BUILT`). `engine` is `REPLAY` (the real replay, S5) or `STUB` (S2 only). A stub result is `{"engine":"STUB","evaluated":false,"label":"NOT_EVALUATED · SIMULATED","counts":[],"samples":[]}`: it shows no findings and cannot satisfy Apply outside the `test` profile (REQ-STU-022). No order is placed, no message is sent, no subscription changes. The engine remembers the `draft_hash` it last previewed for each definition.
**Apply** `POST …/apply {"draft_hash":"9f1c…","base_version":2}` → `202`, then `{"state":"APPLIED","id":"st_m2x9d1ab","version":3,"config_version":88,"plan_epoch":118,"phase":"ACCEPTED"}`
followed by `ENTRIES_STOPPED`. Refused with `PREVIEW_REQUIRED` when the draft changed since its preview,
`PREVIEW_NOT_EVALUATED` for a stub preview in a release build or against a live-environment account,
`CONFIG_VALIDATION_FAILED`, `RULE_UNSUPPORTED`, `QUOTA_EXCEEDED` or `SLOT_CAPACITY_EXCEEDED`.
**Dependencies** `GET …/dependencies` →
```json
{ "id": "sc_7f3k2q4m", "kind": "UNDERLYING", "state": "ACTIVE", "version": 4, "plan_epoch": 117,
  "referenced_by": [{ "id": "st_m2x9d1ab", "name": "SPX momentum calls", "in_force_version": 3,
    "successor": { "to_version": 4, "cause": "SCANNER_RETIRED", "removes": ["sc_7f3k2q4m"],
                   "remaining_scanners": ["sc_a81m0k2z"], "will_become": "ACTIVE" } }],
  "alert_routes": ["trade.signal"],
  "open_obligations": { "open_trades": 0, "unresolved_entry_orders": 0, "active_shields": 0, "exposure": "0.00",
                        "note": "shown for the owner; recomputed at the account barrier" },
  "claims": { "released": 6, "kept_shared": 2 },
  "history_kept": { "decisions": 412, "trades": 9, "versions": 4 },
  "dependency_token": "sha256:5e2a…", "token_covers": "structure" }
```
**Delete** `DELETE …/{id}` with body `{"dependency_token":"sha256:5e2a…"}` → `202 {"command_id","retirement_id"}`.
The outcome arrives on `studio` as ordered phases, each stating only what it proves:
`{"retirement_id","phase":"ACCEPTED","plan_epoch":118}` (the journaled activation),
`{"phase":"ENTRIES_STOPPED","accounts_applied":2,"entries_revoked":1}`,
`{"phase":"CLEANUP_COMPLETE","released":6,"kept_shared":2}`, and the definition's resulting state:
`ARCHIVED` for a scanner, or `RETIRING` with `remaining` for a strategy with obligations
(`{"open_trades":2,"unresolved_entry_orders":1}`). Each affected strategy also reports its successor
version (`SuccessorVersionWritten`, `cause = SCANNER_RETIRED`), or PAUSED(`NO_SCANNER`). A structural
mismatch is refused with `DEPENDENCIES_CHANGED` and the new inspection in `evidence`.
**Retirement progress** `GET /v1/studio/retirements/{retirement_id}` →
`{"phase":"CLEANUP_RETRYING","attempts":2,"last_error":"unsubscribe timeout","accepted_ts":…,"entries_stopped_ts":…}`.
**Restore** `POST …/restore` (requires the owner's session re-authentication) → `{"state":"DRAFT","version":5}`.
**Rename** `PATCH …/name {"name":"My SPX scalper"}` → `{"state":"RENAMED"}`; no epoch, no new rule version.
**`studio` topic delta** (every event): `{"id","kind","name","state","version","plan_epoch","phase?","reason_code?","remaining?"}`.
Rollback and import under `/v1/config/…` never edit a stored version. A strategy version that names a
RETIRING, ARCHIVED or PURGED scanner is applied as a **new** version without it (`cause = ROLLBACK` or
`IMPORT`); each exclusion is listed in `evidence.excluded` and shown as a diff before confirmation
(REQ-STU-010, REQ-STU-019).
## 4. WebSocket `/v1/live` (REQ-API-004)

Client → server:

```json
{ "op": "subscribe", "topics": ["mode", "positions", "orders", "quotes:SPX", "chain:SPX:20261112"] }
{ "op": "unsubscribe", "topics": ["chain:SPX:20261112"] }
{ "op": "resync", "topic": "orders" }
```

Server → client envelope:

```json
{ "v": 1, "topic": "positions", "kind": "snapshot", "seq": 1042, "ts_ns": 1762960000123000000,
  "data": { … } }
{ "v": 1, "topic": "positions", "kind": "delta", "seq": 1043, "ts_ns": …, "data": { "upsert": [ … ], "remove": [ … ] } }
```

- Each topic has its own gap-free `seq`. A gap makes the client send `resync` for that topic.
- P&L-bearing topics are coalesced to at most 10 deltas per second (REQ-API-005).
- A `heartbeat` message is sent every 2 s; the UI marks the link stale after 5 s.

| Topic | Snapshot | Delta |
|---|---|---|
| `system` | engine status, platform mode, readiness | status changes |
| `mode` | environment, dry run per env, kill switch | changes |
| `venues` | each venue's state and accounts | state changes |
| `quotes:{symbol}` | underlying quote with age and quality | each quote |
| `chain:{symbol}:{expiry}` | full chain with Greeks | changed strikes |
| `bars:{contract}:{tf}` | last N bars | new or replaced bar |
`/v1/market/strikes` returns each contract of the instrument with its side (`CALL` or `PUT`), its strike, its history state (COMPLETE, FILLING, GAPPED, LISTED_LATE, VENDOR_UNAVAILABLE or UNFILLED, 11 §6, REQ-MD-018) and its stored two-minute bar count, with the instrument's currency and market zone, the at-the-money strike and the watched instruments; it is read about once a minute and carries no bars. `/v1/market/context` returns the VIX with its regime, the day's expected move with its range, Moxy (momentum, acceleration, zero line) for calls and for puts, and the strikes ready of the strikes total; a part the engine cannot work out is null. Discarding a draft is refused `NO_DRAFT` when none waits and `NEVER_APPLIED` when the definition has no applied version to return to.
Bars carry `origins`, one of `live`, `vendor_hist` or `snapshot` for each bar in the order of `bars`, so a chart can show which bars are stored history and which were seen live (11 §5, REQ-MD-005). A decision and a signal-tape row carry `instrument` and `contract_id`, read by the engine from the contract identity (05 §3), so a screen filters and links by them and never parses a contract's text.
| `orders` | working and recent single-leg orders | upserts |
| `positions` | single-leg positions with P&L and protection | upserts, removals |
| `spreads` | open spreads with legs, combo orders and exit levels | upserts, removals |
| `protection` | per ExposureKey required, working, state | changes |
| `trades` | open and today's single-leg trades | state changes |
| `receipts` | today's single-leg receipts | new revision |
| `spread_receipts` | today's spread receipts | new revision |
| `events` | last 150 journal events for the Health page feed | new event |
| `decisions` | last 200 decisions | new decision |
| `scanners` | scanners and OSS status | status, signal |
| `studio` | definitions with state, version and plan epoch; quota use | created, draft saved, renamed, applied, paused, resumed, retiring, archived, purged, restored, refused |
| `wealth` | active plan state | postings |
| `alerts` | unacknowledged in-app alerts | new, acked |
| `health` | readiness strip, invariants, feed ages, Doctor summary | changes |
| `latency` | histogram summaries | every 5 s |
| `config` | effective versions per section | applied, rejected |

Single-leg topics never carry a spread or a spread leg, and the spread topics never carry a single-leg trade (REQ-UI-009, REQ-SPR-008).

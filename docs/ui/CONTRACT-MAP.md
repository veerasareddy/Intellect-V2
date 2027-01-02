# Contract map: every call the UI makes today → the operation of spec 19

Audit of 2026-12-23, read from `ui/src/data/*.ts` and the two socket openers in
`ui/src/features/dashboard/` (`healthFeed.ts`, `useFlow.ts`). No UI code was changed.

**What the UI does today.** Its data layer calls V1-shaped paths under `/api/…` with `fetch`,
polls most of them on a timer (`shared/useFeed.ts`), and opens two V1-style sockets. The answers
come from the in-browser mock (`ui/src/mock`, `ui/src/engine`), which is frozen (ADR-0028).

**What replaces it.** `docs/spec/interface/19-ui-contract.md`: commands, queries and event topics
served as Tauri commands and events (ADR-0025). There are no paths and no sockets. A screen
moves to the contract when its milestone serves it (27); its mock code is deleted then.

**How the count was made.** The handoff note of 2026-12-01 counted 54 distinct `/api` path
prefixes. This table lists calls: one row per method and path, and one row for each of the six
channel commands that share a path pattern. That gives 84 calls on `/api`, 2 sockets and 1
`HEAD /` probe: **87 rows**.

**Columns.** *Kind today* is `poll` with its interval, `one-off`, or `socket`. *Replaced by* is
the operation of 19, or `no operation: not needed`, or `no operation: not in V2.0`. Where a polled call is
replaced by a query plus a topic, the query gives the first screen and the topic keeps it
current; the UI does not poll for data that a topic carries (REQ-API-004).

| UI call | Used by (page) | Kind today | Replaced by (operation) | Note |
|---|---|---|---|---|
| `POST /api/auth/login` | Login | one-off | `COMMAND session.login` | Today the reply's token is kept in `localStorage` for 12 hours (`data/session.ts`, prototype only). With the app there is nothing to store |
| — (new in the app) | Login | one-off | `COMMAND owner.recover` | The way back in with the recovery code (21 §5, M1-108): the code and a new password typed twice. It opens no session, so the card goes back to the password |
| — (new in the app) | Set-up list | one-off | `QUERY system.status` (`owner.setup_due`), `QUERY studio.templates`, `QUERY studio.definitions`, `EVENT topic.mode`, `COMMAND owner.finish_setup` | The screen after the sign-in (25 §2, M1-85, ADR-0063): the engine says whether it is due; "Go to the Dashboard" sends the choice (`show_again`); a line only opens its page. The page stores nothing about the list |
| `GET /api/config/meta` | Login | poll 2.5–5 s | `QUERY system.status`, `EVENT topic.system` | Environment and readiness for the Login screen |
| `GET /api/auth/tws-status` | Login | poll 2.5–5 s | no operation: not needed | Login no longer probes a broker port. Broker state is `QUERY venues.list` after login |
| `GET /api/system/app-version` | Login, Dashboard | one-off | `QUERY system.version` | Also carries the contract version |
| `GET /api/config/instruments` | Dashboard, Trade Story | one-off | `QUERY config.section` | Section Instruments. The registry is closed: SPX, SPY, QQQ, and VIX for analytics (REQ-G-004) |
| `GET /api/health/full` | Dashboard | one-off, when the socket has no data yet | `QUERY dashboard.summary`, `QUERY health.summary` | The V1 snapshot is one large object; the contract splits it by owner |
| `WS /ws/health/full` | Dashboard | socket | `EVENT topic.health`, `EVENT topic.system`, `EVENT topic.mode`, `EVENT topic.venues`, `EVENT topic.safety` | `EVENT topic.safety` is new (T-API-145) |
| `GET /api/health/pipeline` | Dashboard | poll 15 s | `QUERY health.summary`, `EVENT topic.health` | Component health |
| `GET /api/health/option-readiness` | Dashboard, Options | poll 30 s and 10 s | `QUERY market.history_readiness`, `EVENT topic.health` | Added to 19 as T-API-123 (REQ-UI-053, REQ-MD-022) |
| `GET /api/flow/{symbol}` | Dashboard | one-off | no operation: not in V2.0 | The 0DTE flow panel (call premium, put premium, net). No requirement names it and it needs an option trade tape; REQ-MD-010 gives only the put/call ratio, through `QUERY market.intelligence`. Not in V2.0 (ADR-0035) |
| `GET /api/flow/{symbol}/history` | Dashboard | one-off | no operation: not in V2.0 | The flow chart's history. Same decision |
| `WS /ws/flow/{symbol}` | Dashboard | socket | no operation: not in V2.0 | Live flow. Same decision |
| `POST /api/system/restart` | Dashboard | one-off | `COMMAND system.restart` | |
| `POST /api/system/stop` | Dashboard | one-off | `COMMAND system.shutdown` | Quit needs the confirmation of REQ-REL-004 |
| `POST /api/system/dry-run` | Dashboard | one-off | `COMMAND mode.set_dry_run`, `COMMAND mode.go_live` | Today the value travels in the query string; it moves into the body. Leaving the start-safe state of live is Go Live, added to 19 as T-API-120 (REQ-DRY-010) |
| `POST /api/system/kill-switch` | Dashboard | one-off | `COMMAND mode.set_kill_switch` | The value moves from the query string into the body |
| `HEAD /` | Dashboard | poll 2 s during a restart | no operation: not needed | The UI is inside the app. Restart progress arrives on `EVENT topic.system` |
| `GET /api/market/intelligence` | Options | poll 5 s | `QUERY market.intelligence` | No topic carries it; the page re-reads it on its refresh interval (REQ-UI-055) |
| `GET /api/market/context` | Trade Story | poll 5 s | `QUERY market.context` | No topic carries it |
| `GET /api/market/strikes` | Trade Story | poll 60 s | `QUERY market.strikes` | Read about once a minute; carries no bars |
| `GET /api/scanners` | Trade Story | poll 3 s | `QUERY scanners.list`, `EVENT topic.scanners` | |
| `GET /api/signals/tape` | Trade Story | poll 3 s | `QUERY signals.tape`, `EVENT topic.scanners` | Added to 19 as T-API-129 (REQ-UI-035) |
| `GET /api/decisions` | Trade Story | poll 3 s | `QUERY decisions.list`, `EVENT topic.decisions` | |
| `GET /api/decisions/{id}` | Trade Story | one-off | `QUERY decisions.get` | |
| `GET /api/trades` | Trade Story | poll 3 s | `QUERY trades.list`, `EVENT topic.trades` | |
| `GET /api/trades/{id}/story` | Trade Story | poll 3 s | `QUERY trades.get`, `QUERY trades.timeline`, `QUERY receipts.get`, `EVENT topic.trades`, `EVENT topic.receipts` | One V1 answer becomes three queries |
| `GET /api/manual/bars` | Manual, Trade Story | poll 2 s and 5 s | `QUERY market.bars`, `EVENT topic.bars` | Keyed by instrument for the underlying chart, by contract for an option chart |
| `GET /api/portfolio` | Portfolio, Dashboard | poll 2 s and 5 s | `QUERY portfolio.summary`, `QUERY portfolio.growth`, `QUERY trades.list`, `EVENT topic.venues`, `EVENT topic.trades` | Accounts, the trade-results curve and the trade log come apart |
| `GET /api/trades/{id}/study` | Portfolio | poll 15 s | `QUERY trades.study` | A closed trade's study does not change; read it once |
| `GET /api/positions` | Positions, Manual, Dashboard | poll 2 s, 1.5 s and 5 s | `QUERY positions.list`, `EVENT topic.positions`, `EVENT topic.orders`, `EVENT topic.protection` | |
| `PATCH /api/orders/{id}` | Positions, Manual | one-off | `COMMAND orders.modify` | On a working automated entry more quantity or a higher limit, each by itself, is refused with `INTENT_TERMS_CHANGED` (30 §5, ADR-0042) |
| `DELETE /api/orders/{id}` | Positions, Manual, Spreads | one-off | `COMMAND orders.cancel` | On the Spreads page the cancel of a combo order is `COMMAND spreads.cancel_order` |
| `POST /api/orders/cancel-all` | Positions, Manual | one-off | `COMMAND orders.cancel_all` | |
| `POST /api/positions/{key}/limit-exit` | Positions, Manual | one-off | `COMMAND positions.limit_exit` | Two body shapes today (a limit price, or a percent above entry); one command |
| `POST /api/positions/{key}/flatten` | Positions, Manual | one-off | `COMMAND positions.flatten` | |
| `POST /api/positions/flatten-all` | Positions, Manual | one-off | `COMMAND positions.flatten_all` | |
| `PUT /api/positions/{key}/policy` | Positions | one-off | `COMMAND positions.set_policy` | |
| `GET /api/wealth` | Wealth, Dashboard | poll 3 s and 5 s | `QUERY wealth.plans`, `QUERY wealth.ladder`, `QUERY wealth.journal`, `QUERY wealth.projection`, `EVENT topic.wealth` | The answer loses the old sizing figures and the deviation list (ADR-0024). It is given per plan and environment and gains the week in use, the milestone, the stage capital, what of it is in use and what is free, or the cause of an unknown stage (19 §4, ADR-0042). The projection is new, T-API-128 (REQ-WM-016) |
| `GET /api/wealth/reset-preview` | Wealth | one-off | no operation: not needed | The reset preview dialog is removed (ADR-0035); REQ-WM-007 names the command only |
| `POST /api/wealth/verify` | Wealth | one-off | no operation: not needed | The `wealth_drift` invariant runs on its own (15 §7). Its value is read with `QUERY health.invariants` |
| `POST /api/wealth/withdrawals` | Wealth | one-off | `COMMAND wealth.withdraw` | The body names the plan and the account (ADR-0042) |
| `POST /api/wealth/adjustments` | Wealth | one-off | `COMMAND wealth.adjust` | The body names the plan and the account and carries `reauth`. Opening a plan's book is one more kind of it. A RESET carries the new book capital and a REPAIR no amount; an opening or a RESET can be refused with `TRADES_NOT_FINAL` (15 §6, 21 §5, ADR-0042) |
| `PUT /api/wealth/active-plan` | Wealth | one-off | `COMMAND wealth.set_active_plan` | The plan the page shows and the tickets start with. It bounds no lane's entries: a lane names its own plan (15 §4) |
| `GET /api/analytics` | Analytics | poll 5 s | `QUERY stats.single` | No topic carries it; re-read when the range or the book changes |
| `GET /api/manual` | Manual | poll 1 s | `QUERY market.quotes`, `QUERY market.expiries`, `QUERY market.chain`, `QUERY mode.get`, `EVENT topic.quotes`, `EVENT topic.chain`, `EVENT topic.mode` | One V1 page-state call becomes queries and topics |
| `POST /api/orders/preflight` | Manual | one-off on each ticket change (150 ms debounce) | `COMMAND orders.preflight` | The answer carries the checks and the token. The body gains the trade's wealth plan or none, and the answer the plan's free capital as information (19 §4, ADR-0042); the same for the three calls of this table that place an order or check a spread |
| `POST /api/orders` | Manual | one-off | `COMMAND orders.place` | |
| `PUT /api/market/focus` | Manual | one-off | `COMMAND market.set_focus` | |
| `GET /api/spreads` | Spreads | poll 1 s | `QUERY spreads.state`, `EVENT topic.spreads`, `EVENT topic.spread_receipts` | |
| `POST /api/spreads/preflight` | Spreads | one-off on each ticket change (150 ms debounce) | `COMMAND spreads.preflight` | |
| `POST /api/spreads` | Spreads | one-off | `COMMAND spreads.place` | |
| `POST /api/spreads/{tradeId}/close` | Spreads | one-off | `COMMAND spreads.close` | |
| `POST /api/spreads/orders/{orderId}/modify` | Spreads | one-off | `COMMAND spreads.modify_order` | Added to 19 as T-API-124 (REQ-UI-027) |
| `POST /api/spreads/orders/{orderId}/cancel` | Spreads | one-off | `COMMAND spreads.cancel_order` | Added to 19 as T-API-125 (REQ-UI-027) |
| `POST /api/spreads/{tradeId}/exits/preview` | Spreads | one-off on each edit (200 ms debounce) | `QUERY spreads.exits_preview` | Added to 19 as T-API-126 (REQ-UI-027) |
| `POST /api/spreads/{tradeId}/exits` | Spreads | one-off | `COMMAND spreads.set_exits` | Added to 19 as T-API-127 (REQ-UI-027) |
| `GET /api/settings` | Config | poll 3 s | `QUERY config.schema`, `QUERY config.section`, `EVENT topic.config` | |
| `GET /api/settings/history` | Config | one-off | `QUERY config.versions` | |
| `GET /api/settings/export` | Config | one-off | `QUERY config.export` | One bundle with a checksum (REQ-CFG-007) |
| `POST /api/settings/validate` | Config | one-off | `COMMAND config.save_draft`, `COMMAND config.validate` | |
| `POST /api/settings/apply` | Config | one-off | `COMMAND config.apply` | |
| `POST /api/settings/restore` | Config | one-off | `COMMAND config.rollback` | |
| `POST /api/settings/import` | Config | one-off | `COMMAND config.import` | |
| `GET /api/settings/alerts` | Config (Alerts) | poll 4 s | `QUERY config.section`, `QUERY alerts.channels`, `EVENT topic.config` | The routing matrix is the Alerts section; channel state is new, T-API-141 |
| `POST /api/settings/alerts/preview` | Config (Alerts) | one-off | `QUERY alerts.preview` | Added to 19 as T-API-142 (REQ-UI-041) |
| `POST /api/settings/alerts/test` | Config (Alerts) | one-off | `COMMAND alerts.test` | |
| `GET /api/connections` | Config (Connect) | poll 2 s | `QUERY venues.list`, `QUERY alerts.channels`, `EVENT topic.venues` | No topic carries a channel's pairing state; while a pairing waits the card re-reads `QUERY alerts.channels` (REQ-UI-041) |
| `POST /api/connections/brokers/{id}/connect` | Config (Connect) | one-off | `COMMAND venues.link`, `COMMAND venues.connect` | The stage reached arrives on `EVENT topic.venues`. The id is `ibkr` or `tastytrade`; any other is refused `OUT_OF_SCOPE` |
| `POST /api/connections/brokers/{id}/disconnect` | Config (Connect) | one-off | `COMMAND venues.disconnect` | |
| `POST /api/connections/telegram/start` | Config (Connect) | one-off | `COMMAND alerts.pair_telegram` | |
| `POST /api/connections/telegram/bind` | Config (Connect) | one-off | no operation: not needed | A mock-only button that stands in for the owner's `/start` message to the bot |
| `POST /api/connections/telegram/unpair` | Config (Connect) | one-off | `COMMAND alerts.remove_recipient` | |
| `POST /api/connections/email/start` | Config (Connect) | one-off | `COMMAND alerts.enroll_recipient` | 19 has one enrolment command for every address |
| `POST /api/connections/email/verify` | Config (Connect) | one-off | `COMMAND alerts.verify_email` | |
| `POST /api/connections/email/remove` | Config (Connect) | one-off | `COMMAND alerts.remove_recipient` | |
| `GET /api/studio/definitions` | Config (Studio), Dashboard | poll 3 s and 5 s | `QUERY studio.definitions`, `EVENT topic.studio` | The answer loses the plan epoch and the quota meters (ADR-0033) |
| `GET /api/studio/definitions/{id}` | Config (Studio) | poll 3 s | `QUERY studio.definition`, `EVENT topic.studio` | |
| `GET /api/studio/catalogue` | Config (Studio) | one-off | `QUERY studio.catalogue` | |
| `POST /api/studio/definitions` | Config (Studio) | one-off | `COMMAND studio.create` | |
| `POST /api/studio/definitions/{id}/duplicate` | Config (Studio) | one-off | `COMMAND studio.duplicate` | |
| `PATCH /api/studio/definitions/{id}/name` | Config (Studio) | one-off | `COMMAND studio.rename` | |
| `PUT /api/studio/definitions/{id}/draft` | Config (Studio) | one-off after each edit (600 ms debounce) | `COMMAND studio.save_draft`, `COMMAND studio.validate` | Today the save answers with the check; the contract validates as its own step |
| `DELETE /api/studio/definitions/{id}/draft` | Config (Studio) | one-off | `COMMAND studio.discard_draft` | |
| `POST /api/studio/definitions/{id}/pause` | Config (Studio) | one-off | `COMMAND studio.pause` | |
| `POST /api/studio/definitions/{id}/resume` | Config (Studio) | one-off | `COMMAND studio.resume` | |
| `POST /api/studio/definitions/{id}/preview` | Config (Studio) | one-off | `COMMAND studio.preview` | Always the Rust replay engine |
| `POST /api/studio/definitions/{id}/apply` | Config (Studio) | one-off | `COMMAND studio.apply` | |

## Moved to the engine

A page that has moved asks the engine inside the app and calls nothing on `/api`; in a plain
browser it says that it needs the app. The rows above stay as the audit found them.

| Page | Task | Asks | No longer calls |
|---|---|---|---|
| Options | M1-73 | `QUERY market.intelligence` every 5 s, `QUERY market.history_readiness` every 10 s, `EVENT quotes:<symbol>` of the chosen instrument | `GET /api/market/intelligence`, `GET /api/health/option-readiness` |
| Manual, upper half | M1-79 | `EVENT quotes:<symbol>` for SPX, SPY, QQQ and VIX, `QUERY market.history_readiness` every 10 s, `QUERY market.expiries` every 30 s, `QUERY market.chain` and `QUERY market.bars` every 2 s, `QUERY market.context` every 5 s | Nothing on its own: `GET /api/manual` still feeds the ticket and the lower half (M1-80) |
| Dashboard | M1-76 | `QUERY dashboard.summary` every 5 s, `QUERY market.history_readiness` every 10 s, `EVENT topic.risk`, `topic.trades` and `topic.studio` with one call, `QUERY trades.list` and `QUERY studio.definitions` when those two have news, `EVENT topic.health` and `topic.latency` while Diagnostics is open; the safety state and the mode from the top bar's `topic.safety` and `topic.mode` | `GET /api/health/full`, `WS /ws/health/full`, `GET /api/health/pipeline`, `GET /api/health/option-readiness`, the three flow calls, `GET /api/config/instruments`, `GET /api/portfolio`, and for this page `GET /api/system/app-version`, `GET /api/positions`, `GET /api/wealth` and `GET /api/studio/definitions` |
| Config, the settings of the manifest and the Sign-in section | M1-81 | `QUERY config.schema` and `QUERY config.section` of each heading when the page is shown and when `EVENT topic.config` tells of a version or a value that took effect, `QUERY system.status` once (a played day takes Export away), `COMMAND config.save_draft`, `config.validate`, `config.apply`, `config.rollback`, `config.import` for Review & save, Restore and Import, `QUERY config.versions` and `config.export` for History and Export, `COMMAND owner.set_password` and `owner.new_recovery_code` | `GET /api/settings`, `GET /api/settings/history`, `GET /api/settings/export`, `POST /api/settings/validate`, `/apply`, `/restore` and `/import`. The alert routing and the broker and message cards stay on `/api` until M1-84 and M1-116 |

| Alert bell, standing alert and inbox (every page), the count on the Login page, and a Quit from the shell | M1-84, M1-71 | `EVENT topic.alerts`, `QUERY alerts.inbox` when the inbox opens or the topic's list changes, `COMMAND alerts.ack`; on the Login page `QUERY system.status` every 5 s while the window shows; `COMMAND system.shutdown` when the shell asks for a Quit, and `COMMAND system.answer_stop` with the `system` topic's list once the owner is asked | Nothing: the mock never had them |
## Totals

| | Rows |
|---|---|
| Calls the UI makes today | 87 |
| Mapped to an operation of 19 | 79 |
| No operation: not needed | 5 |
| No operation: not in V2.0 | 3 |

Of the 79 mapped calls, 7 are served by an operation this audit added to 19 because an accepted
requirement needs it (T-API-123, 124, 125, 126, 127, 129 and 142). Five more use a new operation
beside existing ones (T-API-120, T-API-128, T-API-141 twice, T-API-145).

Eight calls get no operation, by the owner's decision of 2026-12-23 (ADR-0035). Five are not
needed: the TWS probe, the mock's Telegram bind, the page probe, and the Wealth Verify and reset
preview dialogs, which are removed. Three belong to the 0DTE flow panel of the Dashboard, which
is not in V2.0: no requirement covers it and it needs an option trade tape.

## Operations of 19 that no UI call reaches yet

The UI as built has no call for these. Each arrives with the screen work of its milestone:
`owner.create`, `session.logout`, `owner.set_totp`, `mode.set_environment`, `safety.state`,
`safety.resume`, `venues.unlink`, `venues.accounts`, `routing.set`, `market.feed_health`,
`tracking.market_context`, `orders.owner_resolution`, `orders.trace`, `spreads.closed`,
`stats.spreads`, `risk.settings`, `studio.archive_impact`, `studio.archive`, `studio.restore`,
`studio.approve_live`, `studio.withdraw_live_approval`, `studio.live_approval`,
`studio.forward_report`, `research.start_run`, `research.runs`, `research.report`,
`recorder.status`, `player.sessions`, `player.control`, `alerts.inbox`, `alerts.ack`,
`alerts.deliveries`, `health.invariants`, `health.latency`, `doctor.run`, `doctor.report`,
`backups.create`, `backups.list`, `backups.restore`, `support.create_bundle`, `updates.status`,
`updates.apply`, and the topics `events`, `alerts`, `research` and `player`.

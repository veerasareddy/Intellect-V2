# 16 — Modes and safety states

## 1. Modes at a glance

| Setting | Values | Owner | Persisted |
|---|---|---|---|
| Environment | `paper`, `live` | ModeController | yes |
| Auto Dry Run | per environment: on / off (automated entries only) | ModeController | paper: yes. **Live: no — forced ON at every start** (DRY-10) |
| Manual route | per environment: `ACCOUNT` (the environment's broker account) or `SIM` | ModeController | paper: yes. **Live: no — forced SIM at every start** (DRY-10) |
| Kill switch | engaged / released | ModeController | yes |
| Platform mode | BOOTING, REPLAYING, RECONCILING, READY, EXIT_ONLY, HALTED, SHUTTING_DOWN | ModeController | derived, except the HALTED latch, which is journaled |
| Safety state | NORMAL, DEGRADED, HALTED (§7) | ModeController | derived from the rows above and the scoped blocks |
| Per-key entry block | ENTRY_BLOCKED(reason) per ExposureKey, instrument, account or venue; for automated entries also per wealth plan and environment (§7) | AccountAuthority, MarketHub; the invariant engine for a wealth plan | derived |
| Strategy live approval | per strategy version: approved or not (§8) | ConfigAuthority | yes, journaled |

## 2. Dry Run rules

| ID | Rule |
|---|---|
| DRY-1 | One switch per environment. The paper switch persists. Live does not: it starts ON every time (DRY-10, REQ-DRY-001). |
| DRY-2 | The Dry Run command (19) takes `{environment, enabled}`; `enabled` is required with no default. Turning it off in live requires a confirmation step in the UI (REQ-DRY-002). V1 once defaulted this parameter to true and "Go Live" silently enabled dry run. |
| DRY-3 | When ON, automated entries run the full pipeline (scanner → strategy → VOG → RiskAuthority). The approved intent goes to the SimBroker for the DRY book. The SimBroker fills it by the one fill model on live quotes (33 §2), and the simulated trade is protected, shielded and closed by the same rules as a real trade, so its result is measured (REQ-DRY-003, REQ-RSH-001). |
| DRY-4 | Dry trades are journaled in the DRY book. Analytics, Spreads and Trade Story show them with 🧪; Portfolio, wealth and broker reconciliation never include them (REQ-DRY-004). |
| DRY-5 | Auto Dry Run never blocks protection and exits of real broker exposure, or owner cancels and modifies (REQ-DRY-005, REQ-SAF-004). V1 incident M08338A8F (−$1,240) came from dry run refusing to protect a real position. Manual orders follow the **manual route**, not Auto Dry Run (DRY-9). |
| DRY-6 | Operational alerts carry a 🧪 DRY RUN badge in paper and live (REQ-DRY-006). |
| DRY-7 | Retired: V2.0 has no automated spread lane (D-05, 14 §8). |
| DRY-8 | `auto_dry_run_after_live_trade` (default off) turns Dry Run on after a live trade reaches CLOSED_FINAL (REQ-DRY-008). |
| DRY-9 | Manual route (REQ-DRY-009): a separate, persisted per-environment control. `ACCOUNT` sends manual orders to the environment's broker account; `SIM` sends them to the SimBroker DRY book. Changing to `ACCOUNT` in live needs re-authentication. The first manual order in live after install or after a route change is refused with `MANUAL_ROUTE_UNCONFIRMED` until the owner confirms the route once. The default route is owner decision D-19. |
| DRY-11 | A strategy version without a live approval (§8) runs in Dry Run whatever the switch says (REQ-RSH-006). The Dry Run switch can only make things safer than the approvals allow, never less safe. |

## 3. What runs where

| Path | Dry Run OFF | Dry Run ON |
|---|---|---|
| Automated entry, approved strategy version | Real venue | SimBroker (DRY book) |
| Automated entry, version without live approval | SimBroker (DRY book) | SimBroker (DRY book) |
| Manual order | Manual route: broker account or SimBroker | Manual route: broker account or SimBroker (Auto Dry Run does not change it) |
| Owner cancel / modify | Real venue | Real venue |
| Protection of real exposure | Real venue | Real venue |
| Shields on real positions | Real venue | Real venue |
| Alerts | normal | 🧪 badge |
| Wealth postings | LIVE/PAPER trades, each to its plan's book of that environment (15 §2) | none for DRY |
| Wealth plan book whose stage bounds an automated entry (30 §3a) | The book of the plan in the environment in force | The same book; DRY trades never move it (REQ-WM-005) |

## 4. Kill switch

Engaging the kill switch moves the platform to EXIT_ONLY: no new entries anywhere, working
**entry** orders are cancelled, protection and exits continue. Releasing it returns to READY
unless the platform is HALTED. EXIT_ONLY is a DEGRADED state with platform scope (§7).

**Engaging asks nothing (ADR-0044).** It is the safe direction, so it acts at once, in every platform mode
and from the top bar of every page (REQ-UI-003). The message comes right after it: positions stay open, and
Flatten All stands beside that sentence. **Releasing asks one confirmation** and no password. It says what
starts again: the environment, the text of the Auto chip (§6) and the number of active strategies, all
three from the engine (19 §4).

## 4a. Live starts safe, and venue environments (ADR-0015, ADR-0023)

**Venue environments (REQ-G-009).** IBKR offers a paper and a live account. tastytrade is live
for trading; its sandbox is used only to certify the adapter (31). So the paper environment
contains only IBKR paper accounts and the SimBroker, and every tastytrade account is live from
the first moment it is linked.

**DRY-10 — live always starts in Dry Run.** On every engine start, if any live account is
linked (an IBKR live account, or any tastytrade account):
1. Live Auto Dry Run is set ON and the live manual route to SIM, overriding any saved value
   (journaled `ModeChanged`, reason `START_SAFE`).
2. Automated entries run the full pipeline into the SimBroker; manual orders go to the SimBroker.
3. Protection and exits of real exposure continue as normal (REQ-DRY-005), so a restart with open
   positions never leaves them unmanaged.
4. The top bar shows `LIVE · AUTO: DRY RUN · STARTED SAFE` with a **Go Live** button (REQ-UI-051).
   An INFO alert `mode.started_safe` tells the owner that automated entries are off
   until Go Live.
5. **Go Live (REQ-DRY-010)** needs re-authentication and a typed confirmation that names every
   live account. It turns live Auto Dry Run OFF and the live manual route to the owner's choice
   (ACCOUNT or SIM). It lasts until the next engine start, or until the owner turns Dry Run ON.
   It is refused unless the safety state is NORMAL (§7).
6. A restart in the middle of the day therefore pauses automated entries until the owner goes
   live again. This is intended; it costs a missed entry, never an unprotected position.

If only paper accounts are linked, none of this applies and the paper switch persists. First run
always starts in paper, whatever it links (REQ-REL-005).

**Paper without a paper account (ADR-0044).** When first run ends and no paper account is linked, with
tastytrade alone or with no broker, the ModeController sets paper Auto Dry Run ON and the paper manual
route SIM, journaled as `ModeChanged(NO_PAPER_ACCOUNT)`. Automated entries and manual orders are then routed
to the SimBroker, and the labels of §6 say so. While no account is linked in the environment in force there
is no capital to judge an entry by, so each one is refused with `NO_EQUITY` until one is linked or a session
is played (30 §3). This is a setting the owner sees, not the fallback REQ-A-019
forbids. Turning paper Dry Run off, or setting the paper manual route to ACCOUNT, is refused with
`VENUE_NOT_READY` while no paper account is READY.

## 5. Environment switch

The environment command (19) changes paper ↔ live. It requires: no working entry orders,
explicit confirmation for live, and a READY venue in the target environment. Open positions
in the old environment keep their protection; each trade's environment is fixed at creation.

## 6. UI labels (REQ-UI-003, REQ-UI-050)

The Dry Run chip says what it covers, and the manual route is shown separately, so a
simulated-looking banner can never sit over a real manual order.

| State | Environment pill | Auto chip | Manual route badge (next to BUY / SELL and on every order row) |
|---|---|---|---|
| paper, auto dry on | `PAPER` (blue dot) | `🛡 AUTO: DRY RUN` | `PAPER ACCOUNT ····4567` (amber) or `🧪 SIM` (grey) |
| paper, auto dry off | `PAPER` (blue dot) | `AUTO: PAPER ORDERS` | `PAPER ACCOUNT ····4567` or `🧪 SIM` |
| live, auto dry on | `LIVE` (red dot) | `🛡 AUTO: DRY RUN` | `🔴 LIVE ACCOUNT ····1605 — REAL MONEY` (red) or `🧪 SIM` |
| live, auto dry off | `LIVE` (red dot, pulsing) | `🔴 AUTO: REAL ORDERS` | `🔴 LIVE ACCOUNT ····1605 — REAL MONEY` or `🧪 SIM` |

When the route is a live account, the order confirmation is red and its first line reads
`REAL ORDER · LIVE ACCOUNT ····1605 · <broker>`, whatever Auto Dry Run says.

Turning Dry Run **on** never asks for confirmation; it is the safe direction.

Each of these labels, `DEGRADED`, `HALTED` and `DRY RUN ONLY` opens one plain sentence that says what it
means. The sentences stand in the words file (18 §The words of a setting, ADR-0047).

## 7. Safety states (REQ-SAF-001 … REQ-SAF-005, ADR-0030)

The platform is in exactly one safety state. The ModeController derives it; the top bar shows it
(REQ-UI-058).

| State | When | How it ends |
|---|---|---|
| **NORMAL** | Platform mode READY and no block of any scope, except the refusals that ADR-0044 narrows below | — |
| **DEGRADED** | Any of: a scoped entry block (ExposureKey, instrument, account, venue, platform), with the same exception; the kill switch (EXIT_ONLY); platform mode BOOTING, REPLAYING, RECONCILING or SHUTTING_DOWN. It always names its scope and reason | By evidence: the block's cause is gone, the kill switch is released, the boot gate passes |
| **HALTED** | A HALT-tier invariant fired (20): journal commit failure or a commit that hangs (10 §2), database integrity (a log that a start could not read whole is a case of it, 10 §4, ADR-0056), unbalanced ledger entry, engine heartbeat | Only by the owner's re-authenticated Resume command, refused with `HALT_CONDITION_UNHEALTHY` while any HALT condition is unhealthy. Survives a restart (REQ-SAF-002) |

**Where the latch is stored.** The HALTED latch is a journal record. When the cause is that the
journal cannot commit, or that the trading core stalls, the latch is written to `emergency.log`
instead and copied into the journal at the next start (04 §6) or at the Resume. If neither can be written, the engine stays HALTED in memory and
raises a CRITICAL alert. That is a known limit: after a restart the latch is then missing, and
the boot gate of 04 §6 halts again only if the storage fault is still present.

**Resume after a journal failure (RV-11, ADR-0041).** When a commit has failed or hung since the engine
started or since the last Resume, Resume does not lead straight to READY. The platform passes through
REPLAYING, where the records of `emergency.log` and those that waited in memory are committed in
the order in which they were made (10 §2), and through RECONCILING, where they are compared with
the broker. During REPLAYING venue events are applied and the excess rule is judged, but no command is
decided or sent; it lasts at most `journal.hang_limit_ms`, and a commit that fails or hangs there leads
back to HALTED (08 §Platform mode). A latch that a stalled trading core left in `emergency.log` goes the same way. Resume is refused
while the emergency writer still owes an answer.

**Resume after a start that did not finish (ADR-0041).** When the engine was halted before its start had
finished, Resume leads back to BOOTING and the whole start runs again (04 §6). When it was halted before
the state and the shields were loaded, the table below does not help until then: Intellect knows no
position and sends nothing, and CRITICAL `safety.halted` tells the owner to watch and close positions at
the broker.

**What blocks new exposure (REQ-SAF-003).** In the smallest scope that contains the fault:

| Cause | Scope | Reason code |
|---|---|---|
| Quote of the contract not execution-qualified (REQ-MD-015) | ExposureKey | `QUOTE_NOT_QUALIFIED` |
| Feed STALE or DOWN for the instrument or its underlying (REQ-MD-002) | Instrument | `FEED_STALE` |
| Option history below the readiness gate (REQ-MD-022) | Instrument | `HISTORY_NOT_READY` |
| An order UNKNOWN, or a late-fill watch (REQ-A-026) | ExposureKey | `ORDER_UNKNOWN` |
| Reconciliation mismatch (REQ-ACC-007), an execution whose money cannot be booked (09 §3), or a fill booked twice (20) | ExposureKey | `EXPOSURE_RECONCILING` |
| Sell overlap detected (REQ-PRT-018) | ExposureKey | `SELL_OVERLAP` |
| A long without full cover above the critical limit of `unprotected_exposure_seconds_over_budget` (20, 13 §6, ADR-0060) | ExposureKey | `PROTECTION_STATE_UNKNOWN`, with `missing` = `order_unknown` |
| Spread leg exposure (REQ-SPR-007) | Account, spread entries | `LEG_EXPOSURE` |
| Broker summary older than its venue's limit (`venue.{venue}.account_summary_max_age_s`, REQ-RSK-005), or than the last correction of an execution of the account (30 §3, ADR-0057) | Account | `BROKER_SUMMARY_STALE` |
| The stage capital of a wealth plan is unknown (REQ-WM-015, 30 §3a): its `wealth_drift` is not zero; or an ACTIVE strategy names the plan and, in the environment in force, its book is not opened or its ladder is missing or failed its check | Automated entries on that plan in that environment | `PLAN_CAPITAL_UNKNOWN` |
| Venue not READY (REQ-PRT-014) | Venue | `VENUE_NOT_READY` |
| Committed risk above the risk capital of an account (30 §4, `risk_committed_over_capital` of 20) | Platform, all entries | `RISK_COMMITTED_OVER_CAPITAL` |
| Kill switch | Platform | `KILL_SWITCH` |
| Boot not finished | Platform | `PLATFORM_NOT_READY` |
| The planned stop runs (08 §Platform mode) | Platform | `PLATFORM_STOPPING` |
| Free disk space at or below the critical limit of `disk_free_mb` (20), or not measured (25 §9, ADR-0058) | Platform | `DISK_SPACE_LOW` |
| The mode UNATTENDED_ALWAYS_ON is chosen and its requirements are not met (25 §10, ADR-0058) | Platform | `UNATTENDED_REQUIREMENTS_UNMET` |
| The file under the name of the instance lock is no longer the one that this process holds (21 §3, ADR-0056); until the next start | Platform | `INSTANCE_LOCK_LOST` |

**Two causes that are narrower than they look (ADR-0044).** A quote that is not execution-qualified always
refuses an entry on its contract, but it makes the platform DEGRADED only for a contract with exposure or
a pending entry. A broker that is not linked or not enabled raises no block, unless the journal holds a
position, an order that can still fill or a late-fill watch there; an order routed to it is still refused
with `VENUE_NOT_READY` and goes nowhere else.

**The block of a wealth plan (ADR-0042).** In its scope are the automated entries on that plan in
that environment, Dry Run entries included. Exits, protection, the other plans and every manual
order go on, also when a ticket names the blocked plan. It does not refuse an update, because an
update may repair the fault. Like every other block it makes the platform DEGRADED, so Go Live stays
refused while it stands (§4a), in a paper book too, because a drift is a defect.

**Permitted actions.** One row per action, one test per cell (T-SAF-001). "In scope" means the
action touches the blocked ExposureKey, instrument, account or venue, or lies in the scope of a
wealth plan's block as stated above; outside the scope a DEGRADED platform behaves as NORMAL.

| Action | NORMAL | DEGRADED, in scope | HALTED |
|---|---|---|---|
| Automated entry | Allowed | Refused with the block's reason | Refused, `HALTED_RESUME_REQUIRED` |
| Manual entry | Allowed | Refused with the block's reason | Refused, `HALTED_RESUME_REQUIRED` |
| Modify of a working entry that adds exposure (more quantity, higher buy limit or net debit, lower net credit) | Allowed after the check of 30 §5; never on an automated entry | Refused | Refused |
| Modify of a working entry that reduces exposure | Allowed | Allowed | Allowed |
| Cancel of an entry order | Allowed | Allowed | Allowed |
| Risk-reducing exit: sell within the attributable long; buy that closes an attributable short spread leg | Allowed | Allowed; after a start or a lost link with the short wait of 08 §Venue connection (ADR-0056) | Allowed, with the same wait; through `emergency.log` if the journal cannot commit |
| Protection placement and repair | Allowed | Allowed when protection state is known; otherwise nothing is placed and `PROTECTION_STATE_UNKNOWN` is reported (REQ-PRT-005) | Allowed under the same rule; resting broker orders are never cancelled without a replacement being possible |
| Shield, liquidation-window and stop-ladder exits, with the cancel of every sell they must clear first (13 §5) | Allowed | Allowed | Allowed; through `emergency.log` if the journal cannot commit |
| The owner's cancel of a sell the engine sent (13 §5c) | Allowed | Allowed | Allowed; through `emergency.log` if the journal cannot commit |
| Cancel of a sell the engine sent that is above the long, in an exit or outside one, or that came back after its end (13 §1) | Allowed | Allowed | Allowed; through `emergency.log` if the journal cannot commit |
| The owner's flatten and limit exit, under every policy (13 §5c) | Allowed | Allowed | Allowed; through `emergency.log` if the journal cannot commit |
| The cancel of the owner's buy that closes a short (13 §5c, ADR-0053) | Allowed | Allowed | Allowed; through `emergency.log` if the journal cannot commit |
| The owner takes a position over, USER_MANAGED (13 §6, ADR-0060) | Allowed | Allowed | Allowed; through `emergency.log` if the journal cannot commit |
| Every other policy of a position, a hand-back included; the assignment of a sale or of an outcome at expiry (`positions.assign_execution`); the owner's word on an unclear order (`orders.owner_resolution`) (ADR-0060) | Allowed | Allowed | Allowed. While the journal cannot commit, the answer says 'not confirmed': it counts at once, and a restart before the Resume forgets it |
| Config apply | Allowed | Allowed | Refused, except turning Dry Run ON |
| Studio: apply and resume (ADR-0057) | Allowed | Allowed | Refused, `HALTED_RESUME_REQUIRED` |
| Every other Studio command but the live approval (ADR-0057) | Allowed | Allowed | Allowed. While the journal cannot commit, the answer to a pause, an archive or the withdrawal of a live approval says "not confirmed": it counts at once, and a restart before the Resume forgets it |
| Engaging the kill switch | Allowed | Allowed | Allowed; through `emergency.log` if the journal cannot commit (ADR-0057) |
| Releasing the kill switch | Allowed with the confirmation of §4 | Allowed with the confirmation of §4 | Refused, `HALTED_RESUME_REQUIRED` |
| The planned stop: Shutdown, Quit, Restart (08 §Platform mode) | Allowed, with the confirmation of 19 §4 where it is needed | The same | The same |
| Sign-in, sign-out, and every change of the password, the recovery code or TOTP (21 §5) | Allowed | Allowed | Allowed |
| Acknowledging an alert (17 §1a) | Allowed | Allowed | Allowed |
| Loading a session (33 §5) | Allowed when every linked account is flat | The same | Refused, `HALTED_RESUME_REQUIRED` |
| Strategy live approval | Allowed | Allowed | Refused |
| Wealth command: withdrawal, adjustment (a REPAIR included), active plan | Allowed | Allowed | Refused, `HALTED_RESUME_REQUIRED` |
| Go Live | Allowed | Refused | Refused |
| Update install | Allowed when flat or the market is closed (REQ-REL-003) | Refused; the block of a wealth plan alone does not refuse it, and the rule of NORMAL then holds | Refused |
| Resume from HALTED | — | — | Owner, re-authenticated, every HALT condition healthy |

Rules that hold in every cell:
- **Risk reduction is authorized by its own rule** (REQ-SAF-004): the account allows a sell up to
  the attributable long and a buy-to-close up to the attributable short, whatever the entry
  gates, the Dry Run switch or the safety state say. The RiskAuthority never gates an exit.
  The wait of 08 §Venue connection holds for every row of a sell that closes a long, and for no other row (ADR-0056).
- **A change of an entry that reduces exposure is never held by the comparison with the broker (ADR-0057).** Fewer contracts, a lower buy
  limit, a lower net debit or a higher net credit is allowed also while the account does not agree with the broker or nobody has asked yet. More
  contracts, a higher buy limit, a higher net debit or a lower net credit, each by itself, waits for that. "More" and "fewer" are measured as in
  08 "What counts as more". After a start or a return of the link the broker must have named this order first. An order that is UNKNOWN, or whose earlier change is unsettled, takes no change at all (08 §Order).
- **An acknowledgement is not a fill** (REQ-SAF-005): no cell of this table and no state in 08
  changes a position on an order acknowledgement.
- **No automatic relaxation:** a block is never lifted by a timer, and no rule is loosened to let
  a trade through (REQ-SIG-018, L17).

Platform mode, the scoped blocks and the invariants keep their own definitions (08, 20); this
section is the one place that says what they permit.

## 8. Strategy live approval (REQ-RSH-006, REQ-RSH-007, ADR-0027)

A strategy version sends live automated entries only while it holds an approval.

| Step | Rule |
|---|---|
| Evidence | The version names a registered study (32), its out-of-sample report (33) and a forward report generated by the engine from the journal: at least `research.forward_min_sessions` sessions and `research.forward_min_trades` trades in Dry Run or on a paper account, on live data. The report says for each trade whether a wealth plan was connected, and counts the Decisions in which the plan's quantity was zero (32 §4, ADR-0042) |
| Approval | An owner command with re-authentication, journaled as `StrategyLiveApproved{strategy_id, version, scanners, study, reports}`. No backtest, model or assistant can issue it. It is refused with `LIVE_EVIDENCE_INSUFFICIENT` when the study is not registered or the forward report is below either minimum |
| Scope | One version. Editing the strategy creates a new version, which starts unapproved. A rename is not a new version |
| Its scanners (ADR-0056) | The approval also names the version of every scanner that the strategy listens to. When another version of one of them takes effect, the approval ends, and the strategy version runs in Dry Run only until the owner approves it again. Pausing a scanner, resuming the same version, or renaming it ends nothing. The page that applies the scanner names the approvals that will end, before the owner confirms |
| Without approval | The version runs in Dry Run only; a live entry is refused with `STRATEGY_NOT_LIVE_APPROVED`. The Studio labels it `DRY RUN ONLY` (REQ-UI-059) |
| Withdrawal | The owner can withdraw an approval at any time; open trades continue under their recorded version |

**The first approval waits for the proving milestone (D-81, ADR-0060).** No strategy version is approved for live entries before
the proving milestone MP of 27 is done on the release that is to trade live. The owner gives that word; the engine does not check it.

The approval does not replace Go Live (§4a): a live automated entry needs both. It also needs a
connected wealth plan; without one it is refused with `PLAN_CAPITAL_UNKNOWN` (30 §3a, ADR-0042).

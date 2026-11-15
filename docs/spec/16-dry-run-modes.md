# 16 — Dry Run and Modes

## 1. Modes at a glance

| Setting | Values | Owner | Persisted |
|---|---|---|---|
| Environment | `paper`, `live` | ModeController | yes |
| Auto Dry Run | per environment: on / off (automated entries only) | ModeController | paper: yes. **Live: no — forced ON at every start** (DRY-10) |
| Manual route | per environment: `ACCOUNT` (the environment's broker account) or `SIM` | ModeController | paper: yes. **Live: no — forced SIM at every start** (DRY-10) |
| Kill switch | engaged / released | ModeController | yes |
| Platform mode | BOOTING, REPLAYING, RECONCILING, READY, EXIT_ONLY, HALTED, SHUTTING_DOWN | ModeController | derived |
| Per-key entry block | ENTRY_BLOCKED(reason) per ExposureKey | AccountAuthority | derived |

## 2. Dry Run rules

| ID | Rule |
|---|---|
| DRY-1 | One switch per environment. The paper switch persists. Live does not: it starts ON every time (DRY-10, REQ-DRY-001). |
| DRY-2 | `PUT /v1/mode/dry-run {environment, enabled}`; `enabled` is required with no default. Turning it off in live requires a confirmation step in the UI (REQ-DRY-002). V1 once defaulted this parameter to true and "Go Live" silently enabled dry run. |
| DRY-3 | When ON, automated entries run the full pipeline (scanner → strategy → VOG → sizing → risk rails). The intent goes to the SimBroker for the DRY book, fills instantly at the intent limit, and closes at the same price (REQ-DRY-003). |
| DRY-4 | Dry trades are journaled in the DRY book. Analytics, Spreads and Trade Story show them with 🧪; Portfolio, wealth and broker reconciliation never include them (REQ-DRY-004). |
| DRY-5 | Auto Dry Run never blocks protection and exits of real broker exposure, or owner cancels and modifies (REQ-DRY-005). V1 incident M08338A8F (−$1,240) came from dry run refusing to protect a real position. Manual orders follow the **manual route**, not Auto Dry Run (DRY-9). |
| DRY-6 | Operational alerts carry a 🧪 DRY RUN badge in paper and live (REQ-DRY-006). |
| DRY-7 | Automated spreads are simulated as combos through the SimBroker (REQ-DRY-007). |
| DRY-8 | `auto_dry_run_after_live_trade` (default off) turns Dry Run on after a live trade reaches CLOSED_FINAL (REQ-DRY-008). |
| DRY-9 | Manual route (second review R08, REQ-DRY-009): a separate, persisted per-environment control. `ACCOUNT` sends manual orders to the environment's broker account; `SIM` sends them to the SimBroker DRY book. Changing to `ACCOUNT` in live needs re-authentication. The first manual order in live after install or after a route change is refused with `MANUAL_ROUTE_UNCONFIRMED` until the owner confirms the route once. The default route is owner decision D-19. |

## 3. What runs where

| Path | Dry Run OFF | Dry Run ON |
|---|---|---|
| Automated entry | Real venue | SimBroker (DRY book) |
| Automated spread | Real venue combo | SimBroker combo (DRY book) |
| Manual order | Manual route: broker account or SimBroker | Manual route: broker account or SimBroker (Auto Dry Run does not change it) |
| Owner cancel / modify | Real venue | Real venue |
| Protection of real exposure | Real venue | Real venue |
| Shields on real positions | Real venue | Real venue |
| Alerts | normal | 🧪 badge |
| Wealth postings | LIVE/PAPER trades | none for DRY |

## 4. Kill switch

Engaging the kill switch moves the platform to EXIT_ONLY: no new entries anywhere, working
**entry** orders are cancelled, protection and exits continue. Releasing it returns to READY
when no HALT invariant is active.

## 4a. Live starts safe, and venue environments (owner rule 2026-11-14, ADR-0015)

**Venue environments (REQ-G-009).** IBKR offers a paper and a live account; Tastytrade, Schwab
and Tradier are live only. So the paper environment contains only IBKR paper accounts and the
SimBroker, and every Tastytrade, Schwab or Tradier account is live from the first moment it is
linked.

**DRY-10 — live always starts in Dry Run.** On every engine start, if any live account is
linked (an IBKR live account, or any account of a live-only venue):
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
6. A restart in the middle of the day therefore pauses automated entries until the owner goes
   live again. This is intended; it costs a missed entry, never an unprotected position.

If only paper accounts are linked, none of this applies and the paper switch persists. A
first-run wizard with no live account starts in paper.

## 5. Environment switch

`PUT /v1/mode/environment` changes paper ↔ live. It requires: no working entry orders,
explicit confirmation for live, and a READY venue in the target environment. Open positions
in the old environment keep their protection; each trade's environment is fixed at creation.

## 6. UI labels (REQ-UI-003, REQ-UI-050)

The Dry Run chip now says what it covers, and the manual route is shown separately, so a
simulated-looking banner can never sit over a real manual order (R08).

| State | Environment pill | Auto chip | Manual route badge (next to BUY / SELL and on every order row) |
|---|---|---|---|
| paper, auto dry on | `PAPER` (blue dot) | `🛡 AUTO: DRY RUN` | `PAPER ACCOUNT ····4567` (amber) or `🧪 SIM` (grey) |
| paper, auto dry off | `PAPER` (blue dot) | `AUTO: PAPER ORDERS` | `PAPER ACCOUNT ····4567` or `🧪 SIM` |
| live, auto dry on | `LIVE` (red dot) | `🛡 AUTO: DRY RUN` | `🔴 LIVE ACCOUNT ····1605 — REAL MONEY` (red) or `🧪 SIM` |
| live, auto dry off | `LIVE` (red dot, pulsing) | `🔴 AUTO: REAL ORDERS` | `🔴 LIVE ACCOUNT ····1605 — REAL MONEY` or `🧪 SIM` |

When the route is a live account, the order confirmation is red and its first line reads
`REAL ORDER · LIVE ACCOUNT ····1605 · <broker>`, whatever Auto Dry Run says.

Turning Dry Run **on** never asks for confirmation; it is the safe direction.
